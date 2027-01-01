//! Value nodes, and fields shown as sockets: the editor's own, never sent to the engine (as a Primitive node is elsewhere).
//!
//! - A node's field (a number, a text, a choice) can be shown as an input socket instead of a widget. The node's kind
//!   then names those fields after its type: `Sample\u{1}seed\u{1}steps`; the catalog gets a variant of the type
//!   with those inputs turned into optional wires (`ensure`), so the canvas lays it out and draws it as any node.
//! - A value node holds one value shaped as a field of a type: its kind is `\u{0}value:Sample\u{2}seed` and its type,
//!   made from that field, has the field as its one input and one output. Its output's port is the field's shape
//!   (kind, range, choices), so it wires into any socket of the same shape, on any node.
//! - When a graph runs or is saved, each value node's value is written into the fields it is wired to, and the value
//!   nodes and their wires are left out (`with_values`): the engine sees plain values. A file keeps them in its
//!   editor part.

use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use pixelago_protocol::{InputKind, InputSpec, NodeTypeSpec, OutputSpec};

use super::{Catalog, EGraph, ENode, EWire, Mode};

/// The start of a value node's kind.
pub const VALUE: &str = "\u{0}value:";
/// Between a type and the fields shown as sockets, in a node's kind.
const SOCKET: char = '\u{1}';
/// Between the type and the field, in a value node's kind.
const FIELD: char = '\u{2}';

/// The engine's type of a node's kind (a kind with fields as sockets names its type first).
pub fn base_kind(kind: &str) -> &str {
    kind.split(SOCKET).next().unwrap_or(kind)
}

/// Whether a kind is the editor's own (a value node's, or a type's variant with sockets): not in the palette.
pub fn is_made(kind: &str) -> bool {
    kind.contains(SOCKET) || kind.starts_with(VALUE)
}

pub fn is_value(kind: &str) -> bool {
    kind.starts_with(VALUE)
}

/// A value node's kind: shaped as `field` of the type `base`.
pub fn value_kind(base: &str, field: &str) -> String {
    format!("{VALUE}{base}{FIELD}{field}")
}

/// The type and the field a value node's kind is shaped as (None: it is not a value node's).
pub fn value_field(kind: &str) -> Option<(&str, &str)> {
    kind.strip_prefix(VALUE)?.split_once(FIELD)
}

/// The fields a kind shows as sockets.
pub fn sockets(kind: &str) -> BTreeSet<String> {
    kind.split(SOCKET).skip(1).map(String::from).collect()
}

/// A node's kind with `fields` shown as sockets.
pub fn with_sockets(base: &str, fields: &BTreeSet<String>) -> String {
    let mut k = base.to_string();
    for f in fields {
        k.push(SOCKET);
        k.push_str(f);
    }
    k
}

/// The port a field's values travel on: its shape (what it is, its range, its choices), so only a field of the same
/// shape takes the wire. Kept clear of the engine's ports (the top bit set).
pub fn shape_port(i: &InputSpec) -> u32 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match &i.kind {
        InputKind::Num { lo, hi } => (0u8, lo, hi, i.ui.decimals).hash(&mut h),
        InputKind::Text => (1u8, i.ui.multiline).hash(&mut h),
        InputKind::Enum { n } => (2u8, n, &i.ui.choices).hash(&mut h),
        InputKind::Wire { port, .. } => (3u8, port).hash(&mut h),
        InputKind::Unknown => 4u8.hash(&mut h),
    }
    0x8000_0000 | (h.finish() as u32 & 0x7fff_ffff)
}

/// A value field of a type: a number, a text or a choice.
fn field<'a>(cat: &'a Catalog, base: &str, name: &str) -> Option<&'a InputSpec> {
    cat.get(base)?
        .inputs
        .iter()
        .find(|i| i.name == name && !matches!(i.kind, InputKind::Wire { .. }))
}

/// A text field's wired twin: the wire input its type takes instead when it is wired (the field's `unused_when`), as
/// a prompt's "prompt (wired)". The two share one row: the field, and while the twin is wired, a socket in its place.
pub fn twin(t: &NodeTypeSpec, f: usize) -> Option<usize> {
    let field = t.inputs.get(f)?;
    if !matches!(field.kind, InputKind::Text) {
        return None;
    }
    let by = field.ui.unused_when.as_deref()?;
    t.inputs
        .iter()
        .position(|i| i.name == by && matches!(i.kind, InputKind::Wire { .. }))
}

/// The field whose wired twin input `j` is (it has no row of its own while the field shows).
pub fn twin_of(t: &NodeTypeSpec, j: usize) -> Option<usize> {
    (0..t.inputs.len()).find(|&f| twin(t, f) == Some(j))
}

/// What a value field's socket takes: its wired twin's name and port, else its own name and its shape.
pub fn field_target(t: &NodeTypeSpec, f: usize) -> (String, u32) {
    match twin(t, f) {
        Some(j) => {
            let port = match t.inputs[j].kind {
                InputKind::Wire { port, .. } => port,
                _ => unreachable!("a twin is a wire"),
            };
            (t.inputs[j].name.clone(), port)
        }
        None => (t.inputs[f].name.clone(), shape_port(&t.inputs[f])),
    }
}

/// The type a made kind stands for, from the engine's types.
fn make(cat: &Catalog, kind: &str) -> Option<NodeTypeSpec> {
    if let Some(rest) = kind.strip_prefix(VALUE) {
        let (base, name) = rest.split_once(FIELD)?;
        let i = field(cat, base, name)?;
        let owner = cat.get(base)?;
        let label = i.label().to_string();
        let mut title: Vec<char> = label.chars().collect();
        if let Some(c) = title.first_mut() {
            *c = c.to_ascii_uppercase();
        }
        return Some(NodeTypeSpec {
            name: kind.to_string(),
            inputs: vec![i.clone()],
            outputs: vec![OutputSpec {
                name: label,
                port: shape_port(i),
            }],
            output: false,
            title: Some(title.into_iter().collect()),
            category: None,
            help: Some(format!(
                "A value for {}'s {}, or any field of the same kind: wire it to their sockets.",
                owner.title(),
                i.label()
            )),
            kind: Some("value".into()),
            volatile: false,
            resolves: None,
            family: None,
        });
    }
    let base = base_kind(kind);
    let mut t = cat.get(base)?.clone();
    let fields = sockets(kind);
    // a field with a wired twin: the twin takes its place, under its name (the field's text waits, unused)
    let twins: Vec<(String, String)> = (0..t.inputs.len())
        .filter(|&f| fields.contains(&t.inputs[f].name))
        .filter_map(|f| Some((t.inputs[f].name.clone(), t.inputs[twin(&t, f)?].name.clone())))
        .collect();
    for (field, wire) in &twins {
        let (Some(f), Some(j)) = (
            t.inputs.iter().position(|i| &i.name == field),
            t.inputs.iter().position(|i| &i.name == wire),
        ) else {
            continue;
        };
        let mut w = t.inputs.remove(j);
        let f = if j < f { f - 1 } else { f };
        w.ui.label = Some(t.inputs[f].label().to_string());
        w.ui.help = t.inputs[f].ui.help.clone().or(w.ui.help);
        t.inputs[f] = w;
    }
    for i in t.inputs.iter_mut().filter(|i| fields.contains(&i.name)) {
        if !matches!(i.kind, InputKind::Wire { .. }) {
            let port = shape_port(i);
            i.kind = InputKind::Wire { port, required: false };
        }
    }
    Some(t)
}

/// Adds to the catalog the made types the graph's nodes need, and their ports' names (for their colours).
pub fn ensure(cat: &mut Catalog, g: &EGraph, port_names: &mut HashMap<u32, String>) {
    // (a generic node's resolved type with fields as sockets too)
    for kind in g
        .nodes
        .iter()
        .flat_map(|n| std::iter::once(&n.kind).chain(n.resolved.0.as_ref()))
    {
        if !cat.contains_key(kind)
            && is_made(kind)
            && let Some(t) = make(cat, kind)
        {
            if is_value(kind) {
                for o in &t.outputs {
                    port_names.entry(o.port).or_insert_with(|| o.name.clone());
                }
            }
            cat.insert(kind.clone(), t);
        }
    }
}

/// Each text field with a wired twin shown as a socket exactly while the twin is wired (`twin`): one row, the field or
/// the wire in its place. Answers whether a node changed.
pub fn sync_twins(g: &mut EGraph, cat: &Catalog) -> bool {
    let mut changed = false;
    for k in 0..g.nodes.len() {
        let n = &g.nodes[k];
        if is_value(&n.kind) {
            continue;
        }
        let Some(t) = cat.get(base_kind(n.resolved.0.as_deref().unwrap_or(&n.kind))) else {
            continue;
        };
        let mut f = sockets(&n.kind);
        for i in 0..t.inputs.len() {
            let Some(j) = twin(t, i) else { continue };
            let wired = g.wires.iter().any(|w| w.to.0 == n.id && w.to.1 == t.inputs[j].name);
            if wired {
                f.insert(t.inputs[i].name.clone());
            } else {
                f.remove(&t.inputs[i].name);
            }
        }
        if f != sockets(&n.kind) {
            let n = &mut g.nodes[k];
            n.kind = with_sockets(base_kind(&n.kind), &f);
            // (its resolved type keeps the same fields as sockets)
            if let Some(r) = &n.resolved.0 {
                n.resolved.0 = Some(with_sockets(base_kind(r), &f));
            }
            changed = true;
        }
    }
    changed
}

/// The fields a node shows as sockets that a file keeps: not those with a wired twin (they follow its wire).
pub fn kept_sockets(n: &ENode, cat: &Catalog) -> BTreeSet<String> {
    let mut f = sockets(&n.kind);
    if let Some(t) = cat.get(base_kind(n.resolved.0.as_deref().unwrap_or(&n.kind))) {
        for i in 0..t.inputs.len() {
            if twin(t, i).is_some() {
                f.remove(&t.inputs[i].name);
            }
        }
    }
    f
}

impl EGraph {
    /// The graph with each active value node's value written into the fields it is wired to, and the value nodes
    /// (and their wires) left out: what the engine sees.
    pub fn with_values(&self) -> EGraph {
        let mut g = self.clone();
        for w in &self.wires {
            let Some(v) = self
                .node(w.from.0)
                .filter(|n| is_value(&n.kind) && n.mode == Mode::Active)
            else {
                continue;
            };
            let Some(value) = v.lits.values().next().cloned() else {
                continue;
            };
            if let Some(n) = g.node_mut(w.to.0) {
                n.lits.insert(w.to.1.clone(), value);
            }
        }
        let values: Vec<u32> = self.nodes.iter().filter(|n| is_value(&n.kind)).map(|n| n.id).collect();
        g.nodes.retain(|n| !values.contains(&n.id));
        g.wires
            .retain(|w| !values.contains(&w.from.0) && !values.contains(&w.to.0));
        g.prune_reroutes();
        g
    }

    /// Writes what the value node `from` holds into the field `name` of node `id`, which then keeps it once the wire
    /// between them goes. A value node that is off feeds nothing, so the field keeps its own value.
    pub fn take_value(&mut self, from: u32, id: u32, name: &str) {
        let value = self
            .node(from)
            .filter(|n| is_value(&n.kind) && n.mode == Mode::Active)
            .and_then(|n| n.lits.values().next().cloned());
        if let (Some(value), Some(n)) = (value, self.node_mut(id)) {
            n.lits.insert(name.to_string(), value);
        }
    }

    /// The fields that nodes other than `gone` have from value nodes among `gone`: each a field again, with the value
    /// it had from there.
    pub fn free_fields(&mut self, gone: &[u32]) {
        let fed: Vec<(u32, String)> = self
            .wires
            .iter()
            .filter(|w| gone.contains(&w.from.0) && !gone.contains(&w.to.0))
            .filter(|w| self.node(w.to.0).is_some_and(|n| sockets(&n.kind).contains(&w.to.1)))
            .map(|w| w.to.clone())
            .collect();
        for (id, name) in fed {
            self.set_socket(id, &name, false);
        }
    }

    /// Shows the field `name` of node `id` as a socket, or as a widget again (dropping the wire into it, whose value it
    /// keeps).
    pub fn set_socket(&mut self, id: u32, name: &str, on: bool) {
        if !on && let Some(w) = self.wires.iter().find(|w| w.to.0 == id && w.to.1 == name) {
            self.take_value(w.from.0, id, name);
        }
        let Some(n) = self.node_mut(id) else { return };
        let mut f = sockets(&n.kind);
        if on {
            f.insert(name.to_string());
        } else {
            f.remove(name);
        }
        n.kind = with_sockets(base_kind(&n.kind), &f);
        if !on {
            self.wires.retain(|w| !(w.to.0 == id && w.to.1 == name));
        }
    }

    /// A value node for the field `name` of node `id`, holding the field's value and wired into the field (shown as a
    /// socket), its corner at `pos`. Answers its id.
    pub fn make_value(&mut self, id: u32, name: &str, pos: egui::Pos2) -> Option<u32> {
        let n = self.node(id)?;
        // (a field of its family's type: the value node is shaped by that type's field)
        let base = base_kind(n.resolved.0.as_deref().unwrap_or(&n.kind)).to_string();
        let value = n.lits.get(name).cloned()?;
        let new = self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        let mut lits = std::collections::BTreeMap::new();
        lits.insert(name.to_string(), value);
        self.nodes.push(ENode {
            id: new,
            kind: value_kind(&base, name),
            pos,
            lits,
            ..Default::default()
        });
        self.set_socket(id, name, true);
        self.wires.retain(|w| !(w.to.0 == id && w.to.1 == name));
        self.wires.push(EWire {
            from: (new, 0),
            to: (id, name.to_string()),
            via: vec![],
        });
        Some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelago_protocol::Input;

    fn cat() -> Catalog {
        let num = |name: &str| InputSpec {
            name: name.into(),
            kind: InputKind::Num { lo: 0, hi: 99 },
            ui: Default::default(),
        };
        let t = |name: &str, inputs: Vec<InputSpec>| NodeTypeSpec {
            name: name.into(),
            inputs,
            outputs: vec![],
            output: true,
            title: None,
            category: None,
            help: None,
            kind: None,
            volatile: false,
            resolves: None,
            family: None,
        };
        let small = InputSpec {
            name: "seed".into(),
            kind: InputKind::Num { lo: 0, hi: 9 },
            ui: Default::default(),
        };
        super::super::catalog_map(&[
            t("A", vec![num("seed"), num("steps")]),
            t("B", vec![num("seed")]),
            t("C", vec![small]),
        ])
    }

    #[test]
    fn a_wire_into_a_field_shows_it_as_a_socket() {
        let c = cat();
        let mut g = EGraph::default();
        let a = g.add("A", egui::Pos2::ZERO, &c);
        let b = g.add("B", egui::Pos2::ZERO, &c);
        let v = g.make_value(a, "seed", egui::Pos2::ZERO).unwrap();
        g.connect_via((v, 0), (b, "seed".into()), vec![]);
        assert!(
            sockets(&g.node(b).unwrap().kind).contains("seed"),
            "the field is a socket"
        );
        assert!(g.wires.iter().any(|w| w.from == (v, 0) && w.to == (b, "seed".into())));
        // the value node's own field never turns into one
        g.connect_via((a, 0), (v, "seed".into()), vec![]);
        assert!(sockets(&g.node(v).unwrap().kind).is_empty());
    }

    #[test]
    fn a_value_feeds_fields_and_never_reaches_the_engine() {
        let mut c = cat();
        let mut g = EGraph::default();
        let a = g.add("A", egui::Pos2::ZERO, &c);
        let b = g.add("B", egui::Pos2::ZERO, &c);
        let v = g.make_value(a, "seed", egui::Pos2::ZERO).unwrap();
        let mut names = HashMap::new();
        ensure(&mut c, &g, &mut names);
        assert!(
            matches!(
                c[&g.node(a).unwrap().kind].inputs[0].kind,
                InputKind::Wire { required: false, .. }
            ),
            "the field is a socket"
        );
        assert!(
            matches!(c[&g.node(a).unwrap().kind].inputs[1].kind, InputKind::Num { .. }),
            "the others stay"
        );
        // the same shape on another type takes the same wire; another range does not
        g.set_socket(b, "seed", true);
        ensure(&mut c, &g, &mut names);
        fn port(c: &Catalog, kind: &str, i: usize) -> u32 {
            match c[kind].inputs[i].kind {
                InputKind::Wire { port, .. } => port,
                _ => 0,
            }
        }
        let out = c[&g.node(v).unwrap().kind].outputs[0].port;
        assert_eq!(port(&c, &g.node(b).unwrap().kind, 0), out);
        let x = g.add("C", egui::Pos2::ZERO, &c);
        g.set_socket(x, "seed", true);
        ensure(&mut c, &g, &mut names);
        assert_ne!(
            port(&c, &g.node(x).unwrap().kind, 0),
            out,
            "a seed of 0..9 is another shape"
        );
        g.connect((v, 0), (b, "seed".into()));
        g.node_mut(v).unwrap().lits.insert("seed".into(), Input::Num(42));
        let (run, _) = g.to_run(&c, &crate::editor::vars::Outer::default());
        assert_eq!(run.nodes.len(), 3, "the value node is not sent");
        for id in [a, b] {
            let n = run.nodes.iter().find(|n| n.id == id).unwrap();
            assert_eq!(
                n.inputs["seed"],
                Input::Num(42),
                "its value is written into each field it feeds"
            );
            assert!(!n.kind.contains('\u{1}'), "the engine's type is sent");
        }
        // a muted value node feeds nothing: the field keeps its own value
        g.node_mut(v).unwrap().mode = Mode::Mute;
        let (run, _) = g.to_run(&c, &crate::editor::vars::Outer::default());
        assert_eq!(
            run.nodes.iter().find(|n| n.id == a).unwrap().inputs["seed"],
            Input::Num(0)
        );
        g.node_mut(v).unwrap().mode = Mode::Active;
        // a file keeps the value node, its wires and the sockets
        let f = serde_json::to_value(g.to_file(&c)).unwrap();
        assert_eq!(f["nodes"].as_array().unwrap().len(), 3);
        let back = EGraph::from_file(&f, &c).unwrap();
        let sorted = |mut g: EGraph| {
            g.nodes.sort_by_key(|n| n.id);
            g.wires.sort_by(|a, b| (a.to.0, &a.to.1).cmp(&(b.to.0, &b.to.1)));
            g
        };
        // (a wired field is saved holding its value node's value: the engine's part of a file has real values)
        let mut want = g.clone();
        for id in [a, b] {
            want.node_mut(id).unwrap().lits.insert("seed".into(), Input::Num(42));
        }
        let back = sorted(back);
        assert_eq!(back.nodes, sorted(want.clone()).nodes);
        assert_eq!(back.wires, sorted(want).wires, "the value node's wires come back");
        // a field shown as a widget again loses its wire
        g.set_socket(b, "seed", false);
        assert!(!g.wires.iter().any(|w| w.to.0 == b));
        assert_eq!(g.node(b).unwrap().kind, "B");
    }

    #[test]
    fn a_field_is_back_with_its_value_when_its_value_node_goes() {
        let c = cat();
        let mut g = EGraph::default();
        let a = g.add("A", egui::Pos2::ZERO, &c);
        let b = g.add("B", egui::Pos2::ZERO, &c);
        let v = g.make_value(a, "seed", egui::Pos2::ZERO).unwrap();
        g.connect((v, 0), (b, "seed".into()));
        g.node_mut(v).unwrap().lits.insert("seed".into(), Input::Num(42));
        // a copy of the node without its value node has the field, too
        let part = g.fragment(&[a], &c);
        let part = EGraph::from_file(&serde_json::to_value(part).unwrap(), &c).unwrap();
        assert_eq!(part.nodes[0].kind, "A");
        assert_eq!(part.nodes[0].lits["seed"], Input::Num(42));
        g.remove(&[v]);
        for (id, kind) in [(a, "A"), (b, "B")] {
            let n = g.node(id).unwrap();
            assert_eq!(n.kind, kind, "a field again, not an empty socket");
            assert_eq!(n.lits["seed"], Input::Num(42), "with the value it was fed");
        }
        assert!(g.wires.is_empty());
        // one that is off fed nothing, so the field keeps its own; a field made a socket by hand stays one
        let v = g.make_value(a, "seed", egui::Pos2::ZERO).unwrap();
        g.set_socket(b, "seed", true);
        let n = g.node_mut(v).unwrap();
        n.lits.insert("seed".into(), Input::Num(7));
        n.mode = Mode::Mute;
        g.remove(&[v]);
        assert_eq!(g.node(a).unwrap().lits["seed"], Input::Num(42));
        assert!(sockets(&g.node(b).unwrap().kind).contains("seed"));
    }

    /// A text encoder's prompt with a wired twin, and a node making text on the twin's port.
    fn twin_cat() -> Catalog {
        let mut prompt = InputSpec {
            name: "prompt".into(),
            kind: InputKind::Text,
            ui: Default::default(),
        };
        prompt.ui.multiline = true;
        prompt.ui.unused_when = Some("prompt_text".into());
        let mut wired = InputSpec {
            name: "prompt_text".into(),
            kind: InputKind::Wire {
                port: 7,
                required: false,
            },
            ui: Default::default(),
        };
        wired.ui.label = Some("prompt (wired)".into());
        let t = |name: &str, inputs: Vec<InputSpec>, outputs: Vec<OutputSpec>| NodeTypeSpec {
            name: name.into(),
            inputs,
            outputs,
            output: false,
            title: None,
            category: None,
            help: None,
            kind: None,
            volatile: false,
            resolves: None,
            family: None,
        };
        super::super::catalog_map(&[
            t("Enc", vec![prompt, wired], vec![]),
            t(
                "Gen",
                vec![],
                vec![OutputSpec {
                    name: "text".into(),
                    port: 7,
                }],
            ),
        ])
    }

    #[test]
    fn a_prompt_and_its_wired_twin_share_one_row() {
        let mut c = twin_cat();
        let t = c["Enc"].clone();
        assert_eq!(twin(&t, 0), Some(1));
        assert_eq!(twin_of(&t, 1), Some(0));
        assert_eq!(
            field_target(&t, 0),
            ("prompt_text".into(), 7),
            "the field's socket takes the twin's wire"
        );
        let lay = super::super::node_layout(Some(&t));
        assert!(lay.wires.is_empty(), "the twin has no row of its own");
        assert_eq!(lay.values.len(), 1);

        let mut g = EGraph::default();
        let gen_ = g.add("Gen", egui::Pos2::ZERO, &c);
        let enc = g.add("Enc", egui::Pos2::ZERO, &c);
        g.node_mut(enc)
            .unwrap()
            .lits
            .insert("prompt".into(), Input::Text("a cat".into()));
        g.connect((gen_, 0), (enc, "prompt_text".into()));
        assert!(sync_twins(&mut g, &c));
        assert!(!sync_twins(&mut g, &c), "settled");
        let kind = g.node(enc).unwrap().kind.clone();
        assert!(
            sockets(&kind).contains("prompt"),
            "wired: the field's row is the twin's socket"
        );
        ensure(&mut c, &g, &mut HashMap::new());
        let made = &c[&kind];
        assert_eq!(made.inputs.len(), 1, "the field gives way to its twin");
        assert_eq!(made.inputs[0].name, "prompt_text");
        assert_eq!(made.inputs[0].label(), "prompt", "under the field's name");
        assert_eq!(super::super::node_layout(Some(made)).wires.len(), 1);

        // the engine gets the twin's wire, and the typed prompt kept
        let (run, _) = g.to_run(&c, &crate::editor::vars::Outer::default());
        let n = run.nodes.iter().find(|n| n.id == enc).unwrap();
        assert_eq!(n.kind, "Enc");
        assert_eq!(n.inputs["prompt"], Input::Text("a cat".into()));

        // a file keeps the wire, not the socket; read back, the row is the socket again
        let f = serde_json::to_value(g.to_file(&c)).unwrap();
        assert!(
            !f.to_string().contains("\"sockets\""),
            "a twin's socket follows its wire, not the file"
        );
        let back = EGraph::from_file(&f, &c).unwrap();
        assert_eq!(back.node(enc).unwrap().kind, kind);

        // unwired: the field again, its text as it was
        g.wires.clear();
        assert!(sync_twins(&mut g, &c));
        assert_eq!(g.node(enc).unwrap().kind, "Enc");
        assert_eq!(g.node(enc).unwrap().lits["prompt"], Input::Text("a cat".into()));
    }
}
