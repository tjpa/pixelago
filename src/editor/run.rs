//! What a run sends, and what changes after it.
//!
//! A bypassed node is passed through: each wire from its output takes, instead, the source wired into the node's
//! first input of the same port (a chain of bypassed nodes is followed). Where it has no such input, the wire is
//! dropped and the engine reports the input it leaves missing. A muted node is left out, with every node that needs it
//! through a required input (a wire from it into an optional input is dropped). Ids are kept, so the engine's progress
//! and problems land on the right nodes.

use std::collections::BTreeSet;

use pixelago_protocol::{Graph, Input, InputKind, Problem};

use super::vars::{self, Builtins, Layer, Outer, Scope, VarKind};
use super::{Catalog, Choices, EGraph, EWire, Mode, SeedCtl, choices};

/// Where a wire's value comes from once bypassed and muted nodes are resolved.
enum Source {
    Node((u32, u32)),
    /// a muted node (or one left out because of one)
    Muted,
    /// a bypassed node with no input of that port
    Nothing,
}

/// The graph a run sends, as the editor's graph, and which active nodes it leaves out (because of a muted node).
pub struct Resolved {
    pub graph: EGraph,
    pub skipped: BTreeSet<u32>,
}

fn port_of(cat: &Catalog, g: &EGraph, from: (u32, u32)) -> Option<u32> {
    let n = g.node(from.0)?;
    n.spec(cat)?.outputs.get(from.1 as usize).map(|o| o.port)
}

fn wire_port(k: &InputKind) -> Option<u32> {
    match k {
        InputKind::Wire { port, .. } => Some(*port),
        _ => None,
    }
}

impl EGraph {
    fn source(&self, cat: &Catalog, from: (u32, u32), dead: &BTreeSet<u32>, hops: usize) -> Source {
        let Some(n) = self.node(from.0) else {
            return Source::Nothing;
        };
        if dead.contains(&n.id) {
            return Source::Muted;
        }
        match n.mode {
            Mode::Active => Source::Node(from),
            Mode::Mute => Source::Muted,
            Mode::Bypass => {
                // (a cycle of bypassed nodes ends here)
                if hops > self.nodes.len() {
                    return Source::Nothing;
                }
                let Some(port) = port_of(cat, self, from) else {
                    return Source::Nothing;
                };
                let Some(t) = n.spec(cat) else { return Source::Nothing };
                let through = t
                    .inputs
                    .iter()
                    .filter(|i| wire_port(&i.kind) == Some(port))
                    .find_map(|i| self.wires.iter().find(|w| w.to.0 == n.id && w.to.1 == i.name));
                match through {
                    Some(w) => self.source(cat, w.from, dead, hops + 1),
                    None => Source::Nothing,
                }
            }
        }
    }

    /// The graph with bypassed nodes passed through and muted ones (and what needs them) left out.
    pub fn resolved(&self, cat: &Catalog) -> Resolved {
        let required = |kind: &str, input: &str| {
            cat.get(kind)
                .and_then(|t| t.inputs.iter().find(|i| i.name == input))
                .is_some_and(|i| matches!(i.kind, InputKind::Wire { required: true, .. }))
        };
        // an active node is left out when a required input comes from a muted node, or from one left out
        let mut dead = BTreeSet::new();
        loop {
            let starved: Vec<u32> = self
                .nodes
                .iter()
                .filter(|n| n.mode == Mode::Active && !dead.contains(&n.id))
                .filter(|n| {
                    self.wires
                        .iter()
                        .filter(|w| w.to.0 == n.id && required(&n.kind, &w.to.1))
                        .any(|w| matches!(self.source(cat, w.from, &dead, 0), Source::Muted))
                })
                .map(|n| n.id)
                .collect();
            if starved.is_empty() {
                break;
            }
            dead.extend(starved);
        }
        let keep = |id: u32| self.node(id).is_some_and(|n| n.mode == Mode::Active) && !dead.contains(&id);
        let nodes = self.nodes.iter().filter(|n| keep(n.id)).cloned().collect();
        let wires = self
            .wires
            .iter()
            .filter(|w| keep(w.to.0))
            .filter_map(|w| match self.source(cat, w.from, &dead, 0) {
                Source::Node(from) => Some(EWire {
                    from,
                    to: w.to.clone(),
                    via: vec![],
                }),
                Source::Muted | Source::Nothing => None,
            })
            .collect();
        Resolved {
            graph: EGraph {
                nodes,
                wires,
                ..Default::default()
            },
            skipped: dead,
        }
    }

    /// What a run submits: the resolved graph (value nodes' values written into the fields they feed, the variables in
    /// its texts put in and their choices picked), with the whole file as `"source"`.
    pub fn to_run(&self, cat: &Catalog, outer: &Outer) -> (Graph, BTreeSet<u32>) {
        let mut r = self.with_values().resolved(cat);
        let b = r.graph.builtins(cat, self.runs + 1);
        let scope = self.scope(outer, &b);
        // the names the texts use, with the value each was given (kept with the run, so it says what was put in)
        let mut used = serde_json::Map::new();
        for n in &mut r.graph.nodes {
            for (name, v) in n.lits.iter_mut() {
                if let Input::Text(t) = v {
                    for k in vars::names_in(t) {
                        if let Some(val) = scope.value(&k) {
                            used.insert(k, val.into());
                        }
                    }
                    *t = vars::resolve_text(t, &scope, n.id, name);
                }
            }
        }
        let mut g = r.graph.to_graph(cat);
        g.extra.insert(
            "source".into(),
            serde_json::to_value(self.to_file(cat)).unwrap_or_default(),
        );
        if !used.is_empty() {
            g.extra.insert("variables".into(), used.into());
        }
        (g, r.skipped)
    }

    /// The names looked up through this workflow's variables and `outer`'s layers, with the built-ins `b`.
    pub fn scope<'a>(&'a self, outer: &'a Outer, b: &'a Builtins) -> Scope<'a> {
        Scope {
            workflow: &self.vars,
            outer,
            builtins: b,
            seed: self.choices.seed,
        }
    }

    /// The built-ins the graph gives: its first seed (by node number), its model file's name, and `run`.
    pub fn builtins(&self, cat: &Catalog, run: u64) -> Builtins {
        let mut nodes: Vec<&super::ENode> = self.nodes.iter().filter(|n| n.mode != Mode::Mute).collect();
        nodes.sort_by_key(|n| n.id);
        let seed = nodes.iter().find_map(|n| match n.lits.get("seed") {
            Some(Input::Num(v)) => Some(*v),
            _ => None,
        });
        // the first file from a folder of diffusion models (else of checkpoints), as its file name's stem
        let file_in = |folders: &[&str]| {
            nodes.iter().find_map(|n| {
                let t = n.spec(cat)?;
                t.inputs.iter().find_map(|i| {
                    let f = i.ui.folder.as_deref()?;
                    if !folders.contains(&f) {
                        return None;
                    }
                    match n.lits.get(&i.name) {
                        Some(Input::Text(v)) if !v.is_empty() => Some(v.clone()),
                        _ => None,
                    }
                })
            })
        };
        let model = file_in(&["diffusion_models", "unet"])
            .or_else(|| file_in(&["checkpoints"]))
            .map(|f| {
                let base = f.rsplit(['/', '\\']).next().unwrap_or(&f).to_string();
                match base.rsplit_once('.') {
                    Some((stem, _)) if !stem.is_empty() => stem.to_string(),
                    _ => base,
                }
            })
            .unwrap_or_default();
        Builtins { seed, model, run }
    }

    /// The texts that name a variable no layer has (or a list or sequence with no items, or a built-in there is not): a
    /// problem on the text's input (muted nodes left out: they don't run).
    pub fn var_problems(&self, outer: &Outer) -> Vec<Problem> {
        let b = Builtins::default();
        let scope = self.scope(outer, &b);
        let mut out = Vec::new();
        for n in self.nodes.iter().filter(|n| n.mode != Mode::Mute) {
            for (input, v) in &n.lits {
                let Input::Text(t) = v else { continue };
                for name in vars::names_in(t) {
                    let Some(message) = scope.problem(&name) else { continue };
                    out.push(Problem {
                        node: Some(n.id),
                        input: Some(input.clone()),
                        message,
                        code: None,
                    });
                }
            }
        }
        out
    }

    /// The value nodes that fed the nodes `ran`.
    fn fed(&self, ran: &BTreeSet<u32>) -> BTreeSet<u32> {
        self.wires
            .iter()
            .filter(|w| ran.contains(&w.to.0))
            .map(|w| w.from.0)
            .filter(|id| self.node(*id).is_some_and(|n| super::values::is_value(&n.kind)))
            .collect()
    }

    /// The names the texts of the nodes `ran` use (with the value nodes feeding them).
    pub fn used_names(&self, ran: &BTreeSet<u32>) -> BTreeSet<String> {
        let fed = self.fed(ran);
        self.nodes
            .iter()
            .filter(|n| ran.contains(&n.id) || fed.contains(&n.id))
            .flat_map(|n| n.lits.values())
            .filter_map(|v| match v {
                Input::Text(t) => Some(vars::names_in(t)),
                _ => None,
            })
            .flatten()
            .collect()
    }

    /// The sequences of the environment and the global layer that a run of `ran` took an item from (and so move on):
    /// each its layer and name.
    pub fn outer_sequences(&self, ran: &BTreeSet<u32>, outer: &Outer) -> Vec<(Layer, String)> {
        let b = Builtins::default();
        let scope = self.scope(outer, &b);
        self.used_names(ran)
            .into_iter()
            .filter_map(|k| match scope.find(&k) {
                Some((l @ (Layer::Environment | Layer::Global), Some(v))) if v.kind == VarKind::Sequence => {
                    Some((l, k))
                }
                _ => None,
            })
            .collect()
    }

    /// What a sweep runs through: each list or sequence the texts that run use (from any layer, two items or more),
    /// with its items, in the order of the names.
    pub fn sweep(&self, outer: &Outer) -> Vec<(String, Vec<String>)> {
        let all: BTreeSet<u32> = self
            .nodes
            .iter()
            .filter(|n| n.mode != Mode::Mute)
            .map(|n| n.id)
            .collect();
        let b = Builtins::default();
        let scope = self.scope(outer, &b);
        self.used_names(&all)
            .into_iter()
            .filter_map(|k| match scope.find(&k) {
                Some((_, Some(v))) if v.kind != VarKind::Text && v.items().len() > 1 => {
                    Some((k, v.items().iter().map(|i| i.to_string()).collect()))
                }
                _ => None,
            })
            .collect()
    }

    /// After a run of the nodes `ran`: the sequences they used move on, the run count goes up and, with `seeds`, each of
    /// their seeds set to change does (`step_seeds`; else it was stepped before the run). `rand` gives random numbers.
    /// Answers whether a value changed.
    pub fn after_run(
        &mut self,
        cat: &Catalog,
        ran: &BTreeSet<u32>,
        rand: &mut dyn FnMut() -> u64,
        outer: &Outer,
        seeds: bool,
    ) -> bool {
        let mut changed = false;
        let used = self.used_names(ran);
        // a sequence moves on to its next item (not one a sweep set for this run)
        for v in self
            .vars
            .iter_mut()
            .filter(|v| used.contains(&v.name) && !outer.fixed.contains_key(&v.name))
        {
            if v.kind == VarKind::Sequence {
                let n = v.items().len().max(1);
                let next = (v.at + 1) % n;
                changed |= next != v.at;
                v.at = next;
            }
        }
        // the run number, when a text that ran uses it
        if used.contains("$run") {
            self.runs += 1;
            changed = true;
        }
        if seeds {
            changed |= self.step_seeds(cat, ran, rand, outer);
        }
        changed
    }

    /// The seeds of the nodes `ran` (and of the value nodes that fed them) set to change do, wrapping at the ends of
    /// their range, and the choices' seed when a text that ran picks from it. A run steps them after it is sent, or
    /// before (Preferences: Change seeds before each run), so the seed shown is the one the picture was made with.
    pub fn step_seeds(
        &mut self,
        cat: &Catalog,
        ran: &BTreeSet<u32>,
        rand: &mut dyn FnMut() -> u64,
        outer: &Outer,
    ) -> bool {
        let mut changed = false;
        let fed = self.fed(ran);
        let used = self.used_names(ran);
        // the choices' seed, when a text that ran has choices, or uses a value picked from it
        let b = Builtins::default();
        let picked = used.iter().any(|k| self.scope(outer, &b).is_picked(k))
            || self
                .nodes
                .iter()
                .filter(|n| ran.contains(&n.id) || fed.contains(&n.id))
                .any(|n| {
                    n.lits
                        .values()
                        .any(|v| matches!(v, Input::Text(t) if choices::has_choices(t)))
                });
        if picked {
            let s = self.choices.seed;
            let new = match self.choices.ctl {
                SeedCtl::Fixed => s,
                SeedCtl::Random => rand() % (Choices::MAX + 1),
                SeedCtl::Increment => {
                    if s >= Choices::MAX {
                        0
                    } else {
                        s + 1
                    }
                }
                SeedCtl::Decrement => {
                    if s == 0 {
                        Choices::MAX
                    } else {
                        s - 1
                    }
                }
            };
            changed |= new != s;
            self.choices.seed = new;
        }
        for n in self
            .nodes
            .iter_mut()
            .filter(|n| ran.contains(&n.id) || fed.contains(&n.id))
        {
            let Some(t) = n.spec(cat) else { continue };
            for (name, ctl) in &n.seeds {
                let Some(InputKind::Num { lo, hi }) = t.inputs.iter().find(|i| &i.name == name).map(|i| &i.kind) else {
                    continue;
                };
                let (lo, hi) = (*lo, *hi);
                let Some(Input::Num(v)) = n.lits.get_mut(name) else {
                    continue;
                };
                let span = (hi - lo) as u64 + 1;
                let new = match ctl {
                    SeedCtl::Fixed => *v,
                    SeedCtl::Random => lo + (rand() % span) as i64,
                    SeedCtl::Increment => {
                        if *v >= hi {
                            lo
                        } else {
                            *v + 1
                        }
                    }
                    SeedCtl::Decrement => {
                        if *v <= lo {
                            hi
                        } else {
                            *v - 1
                        }
                    }
                };
                if new != *v {
                    *v = new;
                    changed = true;
                }
            }
        }
        changed
    }
}

impl EGraph {
    /// A picture's seeds taken back (`from`: the graph it carries): each node here with a seed takes the seed of the
    /// node of the same id and type there, and keeps it (fixed); so does the choices' seed, when a text here picks.
    /// Answers how many seeds were taken.
    pub fn take_seeds(&mut self, from: &EGraph, cat: &Catalog) -> usize {
        let mut took = 0;
        for n in self.nodes.iter_mut() {
            let Some(there) = from.nodes.iter().find(|m| m.id == n.id && m.kind == n.kind) else {
                continue;
            };
            let Some(t) = n.spec(cat) else { continue };
            for i in t.inputs.iter().filter(|i| is_seed(i)) {
                if let Some(v @ Input::Num(_)) = there.lits.get(&i.name) {
                    n.lits.insert(i.name.clone(), v.clone());
                    n.seeds.remove(&i.name);
                    took += 1;
                }
            }
        }
        let picks = self.nodes.iter().any(|n| {
            n.lits
                .values()
                .any(|v| matches!(v, Input::Text(t) if choices::has_choices(t)))
        });
        if picks {
            self.choices.seed = from.choices.seed;
            self.choices.ctl = SeedCtl::Fixed;
            took += 1;
        }
        took
    }
}

impl super::ENode {
    /// A seed's mode picked on its mode button (`widgets::seed_button`). Answers whether it changed.
    pub fn pick_seed(&mut self, inp: &pixelago_protocol::InputSpec, c: SeedCtl) -> bool {
        let was = self.seeds.get(&inp.name).copied().unwrap_or_default();
        if c == SeedCtl::Fixed {
            self.seeds.remove(&inp.name);
        } else {
            self.seeds.insert(inp.name.clone(), c);
        }
        was != c
    }
}

/// Whether an input is a seed (it can change after each run): a number named "seed".
pub fn is_seed(i: &pixelago_protocol::InputSpec) -> bool {
    i.name == "seed" && matches!(i.kind, InputKind::Num { .. })
}

#[cfg(test)]
mod tests {
    use super::super::vars::Outer;
    use super::super::*;
    use pixelago_protocol::{InputSpec, OutputSpec};
    use std::collections::BTreeSet;

    /// Load (model out) → Lora (model in → model out) → Sample (model, optional hint) → Save; Hint feeds Sample's hint.
    fn cat() -> Catalog {
        let t = |name: &str, inputs: Vec<(&str, InputKind)>, outputs: Vec<u32>| NodeTypeSpec {
            name: name.into(),
            inputs: inputs
                .into_iter()
                .map(|(n, k)| InputSpec {
                    name: n.into(),
                    kind: k,
                    ui: Default::default(),
                })
                .collect(),
            outputs: outputs
                .into_iter()
                .map(|p| OutputSpec {
                    name: format!("p{p}"),
                    port: p,
                })
                .collect(),
            output: false,
            title: None,
            category: None,
            help: None,
            kind: None,
            volatile: false,
            resolves: None,
            family: None,
        };
        catalog_map(&[
            t("Prompt", vec![("text", InputKind::Text)], vec![]),
            t("Load", vec![], vec![1]),
            t(
                "Lora",
                vec![
                    (
                        "model",
                        InputKind::Wire {
                            port: 1,
                            required: true,
                        },
                    ),
                    ("s", InputKind::Num { lo: -5, hi: 5 }),
                ],
                vec![1],
            ),
            t("Hint", vec![], vec![2]),
            t(
                "Sample",
                vec![
                    (
                        "model",
                        InputKind::Wire {
                            port: 1,
                            required: true,
                        },
                    ),
                    (
                        "hint",
                        InputKind::Wire {
                            port: 2,
                            required: false,
                        },
                    ),
                    ("seed", InputKind::Num { lo: 0, hi: 9 }),
                ],
                vec![3],
            ),
            t(
                "Save",
                vec![(
                    "image",
                    InputKind::Wire {
                        port: 3,
                        required: true,
                    },
                )],
                vec![],
            ),
        ])
    }

    fn graph(c: &Catalog) -> EGraph {
        let mut g = EGraph::default();
        for k in ["Load", "Lora", "Lora", "Sample", "Save", "Hint"] {
            g.add(k, Pos2::ZERO, c);
        }
        g.connect((1, 0), (2, "model".into()));
        g.connect((2, 0), (3, "model".into()));
        g.connect((3, 0), (4, "model".into()));
        g.connect((4, 0), (5, "image".into()));
        g.connect((6, 0), (4, "hint".into()));
        g
    }

    fn ids(g: &EGraph) -> Vec<u32> {
        g.nodes.iter().map(|n| n.id).collect()
    }

    #[test]
    fn bypass_passes_through() {
        let c = cat();
        let mut g = graph(&c);
        let r = g.resolved(&c);
        assert_eq!(r.graph.wires.len(), 5, "nothing switched off: the same graph");
        // both LoRAs bypassed: the sampler takes the loader's model
        g.node_mut(2).unwrap().mode = Mode::Bypass;
        g.node_mut(3).unwrap().mode = Mode::Bypass;
        let r = g.resolved(&c);
        assert_eq!(ids(&r.graph), vec![1, 4, 5, 6]);
        assert!(
            r.graph
                .wires
                .iter()
                .any(|w| w.from == (1, 0) && w.to == (4, "model".into()))
        );
        assert!(r.skipped.is_empty());
        // a bypassed node with no input of the port: the wire is dropped, the engine reports the missing input
        g.node_mut(2).unwrap().mode = Mode::Active;
        g.node_mut(1).unwrap().mode = Mode::Bypass;
        let r = g.resolved(&c);
        assert!(!r.graph.wires.iter().any(|w| w.to.0 == 2), "{:?}", r.graph.wires);
        assert!(r.graph.node(4).is_some());
    }

    #[test]
    fn mute_leaves_out_what_needs_it() {
        let c = cat();
        let mut g = graph(&c);
        // the hint is optional: muting it only drops its wire
        g.node_mut(6).unwrap().mode = Mode::Mute;
        let r = g.resolved(&c);
        assert_eq!(ids(&r.graph), vec![1, 2, 3, 4, 5]);
        assert!(!r.graph.wires.iter().any(|w| w.to == (4, "hint".into())));
        // the loader is required all the way down (through a bypassed LoRA too)
        g.node_mut(1).unwrap().mode = Mode::Mute;
        g.node_mut(3).unwrap().mode = Mode::Bypass;
        let r = g.resolved(&c);
        assert!(
            r.graph.nodes.is_empty(),
            "the hint is still muted, the rest needs the loader"
        );
        assert_eq!(r.skipped.into_iter().collect::<Vec<_>>(), vec![2, 4, 5]);
        // what is run carries the file, which reopens with the modes
        let (run, _) = g.to_run(&c, &Outer::default());
        let back = EGraph::from_file(&serde_json::to_value(&run).unwrap(), &c).unwrap();
        assert_eq!(back.node(1).unwrap().mode, Mode::Mute);
        assert_eq!(back.node(3).unwrap().mode, Mode::Bypass);
    }

    #[test]
    fn seeds_change_after_a_run() {
        let c = cat();
        let mut g = graph(&c);
        g.node_mut(4).unwrap().lits.insert("seed".into(), Input::Num(9));
        let ran: BTreeSet<u32> = [4].into();
        let mut r = || 7u64;
        assert!(
            !g.after_run(&c, &ran, &mut r, &Outer::default(), true),
            "a fixed seed stays"
        );
        g.node_mut(4).unwrap().seeds.insert("seed".into(), SeedCtl::Increment);
        assert!(g.after_run(&c, &ran, &mut r, &Outer::default(), true));
        assert_eq!(
            g.node(4).unwrap().lits["seed"],
            Input::Num(0),
            "incrementing wraps at the top"
        );
        g.node_mut(4).unwrap().seeds.insert("seed".into(), SeedCtl::Decrement);
        g.after_run(&c, &ran, &mut r, &Outer::default(), true);
        assert_eq!(
            g.node(4).unwrap().lits["seed"],
            Input::Num(9),
            "decrementing wraps at the bottom"
        );
        g.node_mut(4).unwrap().seeds.insert("seed".into(), SeedCtl::Random);
        let mut r = || 23u64;
        g.after_run(&c, &ran, &mut r, &Outer::default(), true);
        assert_eq!(
            g.node(4).unwrap().lits["seed"],
            Input::Num(3),
            "a random seed stays in its range"
        );
        assert!(
            !g.after_run(&c, &BTreeSet::new(), &mut r, &Outer::default(), true),
            "a node that did not run keeps its seed"
        );
        // stepped before the run instead: the run itself leaves it alone
        g.node_mut(4).unwrap().seeds.insert("seed".into(), SeedCtl::Increment);
        let at = g.node(4).unwrap().lits["seed"].clone();
        assert!(!g.after_run(&c, &ran, &mut r, &Outer::default(), false));
        assert_eq!(g.node(4).unwrap().lits["seed"], at);
        assert!(g.step_seeds(&c, &ran, &mut r, &Outer::default()));
        assert_ne!(g.node(4).unwrap().lits["seed"], at);
    }

    /// A picture's seed taken back: the node of the same id and type gives it, and it stays (fixed).
    #[test]
    fn a_pictures_seed_is_taken_back() {
        let c = cat();
        let mut g = graph(&c);
        let mut pic = g.clone();
        pic.node_mut(4).unwrap().lits.insert("seed".into(), Input::Num(7));
        g.node_mut(4).unwrap().seeds.insert("seed".into(), SeedCtl::Random);
        assert_eq!(g.take_seeds(&pic, &c), 1);
        assert_eq!(g.node(4).unwrap().lits["seed"], Input::Num(7));
        assert!(!g.node(4).unwrap().seeds.contains_key("seed"), "kept: fixed");
        // a node of another type under that id gives nothing
        pic.node_mut(4).unwrap().kind = "Other".into();
        assert_eq!(g.take_seeds(&pic, &c), 0);
    }

    /// The seed button: a mode set (fixed takes the entry away), or a new seed once, in the seed's range.
    #[test]
    fn the_seed_button_sets_a_mode_or_a_new_seed() {
        let c = cat();
        let mut g = graph(&c);
        let spec = g
            .node(4)
            .unwrap()
            .spec(&c)
            .unwrap()
            .inputs
            .iter()
            .find(|i| is_seed(i))
            .unwrap()
            .clone();
        let n = g.node_mut(4).unwrap();
        assert!(n.pick_seed(&spec, SeedCtl::Random));
        assert_eq!(n.seeds.get("seed"), Some(&SeedCtl::Random));
        assert!(
            !n.pick_seed(&spec, SeedCtl::Random),
            "the same mode again changes nothing"
        );
        assert!(n.pick_seed(&spec, SeedCtl::Fixed));
        assert!(!n.seeds.contains_key("seed"));
    }

    #[test]
    fn choices_are_picked_when_a_run_is_sent() {
        let c = cat();
        let mut g = EGraph::default();
        let p = g.add("Prompt", Pos2::ZERO, &c);
        let text = "a {red|green|blue} car";
        g.node_mut(p)
            .unwrap()
            .lits
            .insert("text".into(), Input::Text(text.into()));
        g.choices = Choices {
            seed: 5,
            ctl: SeedCtl::Fixed,
        };
        let sent = |g: &EGraph| {
            let (run, _) = g.to_run(&c, &Outer::default());
            match &run.nodes[0].inputs["text"] {
                Input::Text(t) => t.clone(),
                other => panic!("{other:?}"),
            }
        };
        // what is sent holds the pick, the same for the same seed
        let first = sent(&g);
        assert_eq!(first, choices::resolve(text, choices::text_seed(5, p, "text")));
        assert_eq!(sent(&g), first);
        // the source keeps the choices and the seed, so the image reopens the workflow as it was
        let (run, _) = g.to_run(&c, &Outer::default());
        let back = EGraph::from_file(&serde_json::to_value(&run).unwrap(), &c).unwrap();
        assert_eq!(back.node(p).unwrap().lits["text"], Input::Text(text.into()));
        assert_eq!(back.choices, g.choices);
        // after the run: a fixed seed stays, the others move on; a graph without choices keeps its seed
        let ran: BTreeSet<u32> = [p].into();
        let mut r = || 4_000_000_123u64;
        assert!(!g.after_run(&c, &ran, &mut r, &Outer::default(), true));
        g.choices.ctl = SeedCtl::Increment;
        assert!(g.after_run(&c, &ran, &mut r, &Outer::default(), true));
        assert_eq!(g.choices.seed, 6);
        g.choices.ctl = SeedCtl::Random;
        g.after_run(&c, &ran, &mut r, &Outer::default(), true);
        assert_eq!(g.choices.seed, 4_000_000_123);
        g.node_mut(p)
            .unwrap()
            .lits
            .insert("text".into(), Input::Text("a car".into()));
        assert!(!g.after_run(&c, &ran, &mut r, &Outer::default(), true));
        // a workflow with no choices saves no setting for them
        let f = serde_json::to_value(EGraph::default().to_file(&c)).unwrap();
        assert!(f.get("editor").is_none());
    }

    #[test]
    fn variables_are_put_in_when_a_run_is_sent() {
        use crate::editor::vars::{Var, VarKind};
        let c = cat();
        let mut g = EGraph::default();
        let p = g.add("Prompt", Pos2::ZERO, &c);
        let q = g.add("Prompt", Pos2::ZERO, &c);
        let set = |g: &mut EGraph, id: u32, t: &str| {
            g.node_mut(id)
                .unwrap()
                .lits
                .insert("text".into(), Input::Text(t.into()));
        };
        set(&mut g, p, "a {{colour}} {{thing}}");
        set(&mut g, q, "{{colour}} again, {{missing}}");
        g.vars = vec![
            Var {
                name: "colour".into(),
                kind: VarKind::List,
                value: "red\ngreen\nblue".into(),
                at: 0,
            },
            Var {
                name: "thing".into(),
                kind: VarKind::Sequence,
                value: "car\nboat".into(),
                at: 0,
            },
        ];
        let sent = |g: &EGraph| {
            let (run, _) = g.to_run(&c, &Outer::default());
            let text = |id: u32| match &run.nodes.iter().find(|n| n.id == id).unwrap().inputs["text"] {
                Input::Text(t) => t.clone(),
                other => panic!("{other:?}"),
            };
            (text(p), text(q))
        };
        // the list's pick is the same in both texts; the undefined one is left, and is a problem on its text
        let (a, b) = sent(&g);
        let colour = a.strip_prefix("a ").unwrap().strip_suffix(" car").unwrap().to_string();
        assert_eq!(b, format!("{colour} again, {{{{missing}}}}"));
        let probs = g.var_problems(&Outer::default());
        assert_eq!(probs.len(), 1);
        assert_eq!((probs[0].node, probs[0].input.as_deref()), (Some(q), Some("text")));
        // the variables are saved with the workflow
        let (run, _) = g.to_run(&c, &Outer::default());
        let back = EGraph::from_file(&serde_json::to_value(&run).unwrap(), &c).unwrap();
        assert_eq!(back.vars, g.vars);
        // after a run the sequence moves on, and (the list being picked) the seed too
        g.choices.ctl = SeedCtl::Increment;
        assert!(g.after_run(&c, &[p].into(), &mut || 0, &Outer::default(), true));
        assert_eq!(g.vars[1].at, 1);
        assert_eq!(g.choices.seed, 1);
        assert!(sent(&g).0.ends_with(" boat"));
        g.after_run(&c, &[p].into(), &mut || 0, &Outer::default(), true);
        assert_eq!(g.vars[1].at, 0);
        // a node that names no variable leaves the sequence alone
        set(&mut g, q, "plain");
        g.after_run(&c, &[q].into(), &mut || 0, &Outer::default(), true);
        assert_eq!(g.vars[1].at, 0);
    }

    #[test]
    fn outer_layers_sequences_and_sweeps() {
        use crate::editor::vars::{Environment, Layer, Var, VarKind};
        let c = cat();
        let mut g = EGraph::default();
        let p = g.add("Prompt", Pos2::ZERO, &c);
        g.node_mut(p)
            .unwrap()
            .lits
            .insert("text".into(), Input::Text("{{a}} {{b}} {{$run}}".into()));
        let var = |n: &str, k: VarKind, v: &str| Var {
            name: n.into(),
            kind: k,
            value: v.into(),
            at: 0,
        };
        let mut outer = Outer {
            env: Some(Environment {
                name: "E".into(),
                vars: vec![var("a", VarKind::Sequence, "1\n2\n3")],
            }),
            global: vec![var("b", VarKind::List, "x\ny")],
            ..Default::default()
        };
        let sent = |g: &EGraph, outer: &Outer| {
            let (run, _) = g.to_run(&c, outer);
            let t = match &run.nodes[0].inputs["text"] {
                Input::Text(t) => t.clone(),
                other => panic!("{other:?}"),
            };
            (t, run.extra.get("variables").cloned())
        };
        let (t, used) = sent(&g, &outer);
        assert!(t.starts_with("1 ") && t.ends_with(" 1"), "{t}");
        assert_eq!(used.unwrap()["a"], "1");
        assert!(g.var_problems(&outer).is_empty());
        // the environment's sequence is the app's to move on; $run counts
        let ran: BTreeSet<u32> = [p].into();
        assert_eq!(g.outer_sequences(&ran, &outer), [(Layer::Environment, "a".to_string())]);
        g.after_run(&c, &ran, &mut || 0, &outer, true);
        assert_eq!(g.runs, 1);
        assert!(sent(&g, &outer).0.ends_with(" 2"));
        // a sweep: both, every item; a value it fixes wins, and its sequence does not move on
        let axes = g.sweep(&outer);
        assert_eq!(axes.len(), 2);
        assert_eq!(axes[0], ("a".to_string(), vec!["1".into(), "2".into(), "3".into()]));
        outer.fixed = [("a".to_string(), "3".to_string()), ("b".to_string(), "y".to_string())].into();
        assert!(sent(&g, &outer).0.starts_with("3 y "));
        assert!(g.outer_sequences(&ran, &outer).is_empty());
        // without the environment, a is no one's: a problem
        outer.env = None;
        outer.fixed.clear();
        assert_eq!(g.var_problems(&outer).len(), 1);
    }

    #[test]
    fn the_clock_alone_is_no_change() {
        use crate::editor::vars::Now;
        let c = cat();
        let mut g = EGraph::default();
        let p = g.add("Prompt", Pos2::ZERO, &c);
        let at = |time: &str| Outer {
            now: Now {
                date: "2026-12-31".into(),
                time: time.into(),
            },
            ..Default::default()
        };
        let set = |g: &mut EGraph, t: &str| {
            let n = g.node_mut(p).unwrap();
            n.lits.insert("text".into(), Input::Text(t.into()));
        };
        let sent = |g: &EGraph, outer: &Outer| serde_json::to_value(g.to_run(&c, outer).0).unwrap();
        set(&mut g, "{{$date}} {{$time}} fox");
        assert_ne!(
            sent(&g, &at("10-00-00")),
            sent(&g, &at("10-00-01")),
            "a run has the time"
        );
        let before = sent(&g, &at("10-00-00").without_time());
        assert_eq!(before, sent(&g, &at("10-00-01").without_time()));
        set(&mut g, "{{$date}} {{$time}} hen");
        assert_ne!(before, sent(&g, &at("10-00-00").without_time()), "an edit still counts");
    }

    #[test]
    fn editor_part_round_trips() {
        let c = cat();
        let mut g = graph(&c);
        g.node_mut(2).unwrap().collapsed = true;
        g.node_mut(3).unwrap().size = Some(vec2(320.0, 140.0));
        g.node_mut(4).unwrap().seeds.insert("seed".into(), SeedCtl::Random);
        g.reroutes.push(Reroute {
            id: 1,
            pos: pos2(10.0, 20.0),
        });
        g.wires.iter_mut().find(|w| w.to.0 == 5).unwrap().via = vec![1];
        g.groups.push(Group {
            id: 1,
            title: "Models".into(),
            rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 200.0)),
            color: 2,
            locked: false,
        });
        g.notes.push(Note {
            id: 1,
            rect: Rect::from_min_size(pos2(5.0, 5.0), vec2(200.0, 100.0)),
            text: "try 30 steps".into(),
            color: 0,
        });
        let f = serde_json::to_value(g.to_file(&c)).unwrap();
        // (wires come back in the file's input order)
        let sorted = |mut g: EGraph| {
            g.wires.sort_by(|a, b| a.to.cmp(&b.to));
            g
        };
        assert_eq!(sorted(EGraph::from_file(&f, &c).unwrap()), sorted(g.clone()));
        // a dot no wire uses goes; pasting renumbers the dots
        let mut h = g.clone();
        h.remove(&[5]);
        assert!(h.reroutes.is_empty());
        let frag = serde_json::to_value(g.fragment(&[4, 5], &c)).unwrap();
        let new = g.paste(&frag, pos2(500.0, 0.0), &c).unwrap();
        let w = g.wires.iter().find(|w| w.to.0 == new[1]).unwrap();
        assert_eq!(w.via, vec![2]);
        assert_eq!(g.reroutes.len(), 2);
    }
}
