//! The editor's graph: nodes with positions and literal values, and wires between them. It converts to and from the
//! protocol's `Graph` (what the engine runs), and lays out a graph that comes without positions.
//!
//! A graph file (and the clipboard's text) is the engine's graph JSON with the nodes' positions beside it:
//! `{"nodes": [...], "layout": {"<id>": [x, y]}}`, and what only the editor uses in `"editor"` (each node's mode,
//! collapse and seed controls; reroute dots and the wires through them; groups; notes). The engine ignores both, so a
//! file runs as it is; a graph without a layout is laid out. What is run is `run::to_run`'s form: bypassed and muted
//! nodes resolved, with the whole file as `"source"` (so an image reopens the graph as it was edited).

pub mod choices;
mod follow;
mod run;
pub mod values;
pub mod vars;

use std::collections::{BTreeMap, HashMap};

use egui::{Pos2, Rect, pos2, vec2};
use pixelago_protocol::{Graph, GraphNode, Input, InputKind, InputSpec, NodeTypeSpec};
use serde::{Deserialize, Serialize};

pub use run::is_seed;

/// Whether a node runs: as it is, passed through (each output takes the input of its type), or left out with what
/// needs it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Active,
    Bypass,
    Mute,
}

/// What a seed does after each run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeedCtl {
    #[default]
    Fixed,
    Random,
    Increment,
    Decrement,
}

impl SeedCtl {
    pub const ALL: [SeedCtl; 4] = [SeedCtl::Fixed, SeedCtl::Random, SeedCtl::Increment, SeedCtl::Decrement];
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ENode {
    pub id: u32,
    pub kind: String,
    /// top-left corner, in canvas units
    pub pos: Pos2,
    /// the inputs that are not wires: numbers, texts, choices
    pub lits: BTreeMap<String, Input>,
    pub mode: Mode,
    /// only the header shows
    pub collapsed: bool,
    /// seed inputs that change after each run (a seed not listed is fixed)
    pub seeds: BTreeMap<String, SeedCtl>,
    /// the size it was resized to, canvas units (None: its type's size); never smaller than its rows
    pub size: Option<egui::Vec2>,
    /// the header colour it was given (theme::NODE_COLORS; None: its kind's)
    pub color: Option<u8>,
    /// the name it was given (None: its type's title)
    pub title: Option<String>,
    /// locked: it cannot be moved, resized or deleted
    pub locked: bool,
    /// the height given to a multiline text's row by its grip, canvas units, by field (None: `MULTILINE_ROWS`)
    pub boxes: BTreeMap<String, f32>,
    /// (a generic node: Load diffusion model, Sample...) the type it resolves to now, for its family (worked out from
    /// the graph: `App::resolve_nodes`); never saved, and no part of what makes two graphs differ
    pub resolved: Derived<Option<String>>,
}

/// A value worked out from the rest, that two otherwise equal things do not differ by.
#[derive(Clone, Debug, Default)]
pub struct Derived<T>(pub T);

impl<T> PartialEq for Derived<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl ENode {
    /// Whether the value of `inp` is idle: it applies only to another choice of one of the node's inputs (Save
    /// image's quality, with PNG chosen), so it is shown greyed.
    pub fn idle(&self, inp: &pixelago_protocol::InputSpec) -> bool {
        inp.ui.only_when.as_ref().is_some_and(
            |(by, cs)| !matches!(self.lits.get(by), Some(pixelago_protocol::Input::Num(x)) if cs.iter().any(|c| *x == *c as i64)),
        )
    }

    /// Its type: the one its family resolves it to, if it is a generic node with a family, else its own.
    pub fn spec<'a>(&self, cat: &'a Catalog) -> Option<&'a NodeTypeSpec> {
        self.resolved
            .0
            .as_ref()
            .and_then(|r| cat.get(r))
            .or_else(|| cat.get(&self.kind))
    }

    /// The name shown for it: the one it was given, else its type's title (`t`), else its kind.
    pub fn title<'a>(&'a self, t: Option<&'a pixelago_protocol::NodeTypeSpec>) -> &'a str {
        self.title
            .as_deref()
            .unwrap_or_else(|| t.map_or(self.kind.as_str(), |t| t.title()))
    }
}

/// A wire from output `from.1` of node `from.0` into input `to.1` of node `to.0`, through reroute dots `via` in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EWire {
    pub from: (u32, u32),
    pub to: (u32, String),
    pub via: Vec<u32>,
}

/// A titled frame around part of the graph; moving it moves what lies inside.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: u32,
    pub title: String,
    /// in canvas units
    pub rect: Rect,
    /// an index into the group colours
    pub color: u8,
    /// locked: its frame cannot be moved, resized or deleted
    pub locked: bool,
}

/// A note on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub rect: Rect,
    pub text: String,
    /// an index into the note colours (0: the warm default)
    pub color: u8,
}

/// A point wires pass through; wires from one output can share it and fan out from it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reroute {
    pub id: u32,
    pub pos: Pos2,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EGraph {
    pub nodes: Vec<ENode>,
    pub wires: Vec<EWire>,
    pub groups: Vec<Group>,
    pub notes: Vec<Note>,
    pub reroutes: Vec<Reroute>,
    pub choices: Choices,
    /// the workflow's variables (`vars`): `{{name}}` in its texts
    pub vars: Vec<vars::Var>,
    /// the runs that used `{{$run}}` (its next value is one more)
    pub runs: u64,
}

/// How the choices in a workflow's texts (`choices`) are picked: the seed the picks are drawn from, and what it does
/// after each run (by default a new one, so each run picks again).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choices {
    pub seed: u64,
    pub ctl: SeedCtl,
}

impl Default for Choices {
    fn default() -> Self {
        Choices {
            seed: 0,
            ctl: SeedCtl::Random,
        }
    }
}

impl Choices {
    /// The largest seed (the picks' seeds stay in 32 bits, so they read and type easily).
    pub const MAX: u64 = u32::MAX as u64;
}

/// What a file keeps for the editor, in `"editor"`.
#[derive(Default, Serialize, Deserialize)]
struct Extras {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    nodes: BTreeMap<String, NodeExtra>,
    /// by `"<node>:<input>"`, the dots the wire into it passes through
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    wires: BTreeMap<String, Vec<u32>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    reroutes: BTreeMap<String, [f32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<GroupFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<NoteFile>,
    /// value nodes (`values`): by id, their kind, value and the rest a node keeps
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    values: BTreeMap<String, ValueFile>,
    /// the wires from value nodes: from, into node, field
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    value_wires: Vec<(u32, u32, String)>,
    /// how the texts' choices are picked (kept when a text has choices, or the setting was changed)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choices: Option<Choices>,
    /// the workflow's variables
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    vars: Vec<vars::Var>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    runs: u64,
}

fn is_zero_u64(n: &u64) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize)]
struct ValueFile {
    kind: String,
    value: Input,
    #[serde(flatten)]
    rest: NodeExtra,
}

#[derive(Default, Serialize, Deserialize)]
struct NodeExtra {
    #[serde(default, skip_serializing_if = "is_active")]
    mode: Mode,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    collapsed: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    seed: BTreeMap<String, SeedCtl>,
    /// width, height
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<[f32; 2]>,
    /// the header colour given (theme::NODE_COLORS)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<u8>,
    /// the name given
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    locked: bool,
    /// the fields shown as sockets
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sockets: Vec<String>,
    /// a multiline text's row height, by field
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    boxes: BTreeMap<String, f32>,
}

fn is_active(m: &Mode) -> bool {
    *m == Mode::Active
}

#[derive(Serialize, Deserialize)]
struct GroupFile {
    title: String,
    /// x, y, width, height
    rect: [f32; 4],
    #[serde(default)]
    color: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    locked: bool,
}

#[derive(Serialize, Deserialize)]
struct NoteFile {
    text: String,
    rect: [f32; 4],
    #[serde(default, skip_serializing_if = "is_zero")]
    color: u8,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

fn rect_file(r: Rect) -> [f32; 4] {
    [r.min.x.round(), r.min.y.round(), r.width().round(), r.height().round()]
}

fn file_rect(a: [f32; 4]) -> Rect {
    Rect::from_min_size(pos2(a[0], a[1]), vec2(a[2].max(40.0), a[3].max(30.0)))
}

/// The catalog by type name.
pub type Catalog = HashMap<String, NodeTypeSpec>;

pub fn catalog_map(list: &[NodeTypeSpec]) -> Catalog {
    list.iter().map(|t| (t.name.clone(), t.clone())).collect()
}

/// An input's value when a node is added: the catalog's default, else the low end of a number's range, an empty
/// text, the first choice.
pub fn default_lit(i: &InputSpec) -> Option<Input> {
    match &i.kind {
        InputKind::Wire { .. } => None,
        _ if i.ui.default.is_some() => i.ui.default.clone(),
        InputKind::Num { lo, .. } => Some(Input::Num(*lo)),
        InputKind::Text => Some(Input::Text(String::new())),
        InputKind::Enum { .. } => Some(Input::Num(0)),
        InputKind::Unknown => None,
    }
}

impl EGraph {
    pub fn node(&self, id: u32) -> Option<&ENode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    fn next_id(&self) -> u32 {
        self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1
    }

    /// Adds a node of `kind` at `pos` with its inputs' default values; answers its id.
    pub fn add(&mut self, kind: &str, pos: Pos2, cat: &Catalog) -> u32 {
        let id = self.next_id();
        let lits = cat
            .get(kind)
            .map(|t| {
                t.inputs
                    .iter()
                    .filter_map(|i| default_lit(i).map(|v| (i.name.clone(), v)))
                    .collect()
            })
            .unwrap_or_default();
        self.nodes.push(ENode {
            id,
            kind: kind.to_string(),
            pos,
            lits,
            ..Default::default()
        });
        id
    }

    pub fn node_mut(&mut self, id: u32) -> Option<&mut ENode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// Wires `from` into `to`, replacing any wire already into that input.
    pub fn connect(&mut self, from: (u32, u32), to: (u32, String)) {
        self.connect_via(from, to, vec![]);
    }

    /// Wires `from` into `to` through the dots `via`.
    pub fn connect_via(&mut self, from: (u32, u32), to: (u32, String), via: Vec<u32>) {
        // into a value field: the field shown as a socket
        if self.node(to.0).is_some_and(|n| {
            n.lits.contains_key(&to.1) && !values::is_value(&n.kind) && !values::sockets(&n.kind).contains(&to.1)
        }) {
            self.set_socket(to.0, &to.1, true);
        }
        self.wires.retain(|w| w.to != to);
        self.wires.push(EWire { from, to, via });
    }

    /// Removes nodes and every wire touching them (and dots no wire passes through any more). A field that had its
    /// value from one of them is a field again.
    pub fn remove(&mut self, ids: &[u32]) {
        self.free_fields(ids);
        self.nodes.retain(|n| !ids.contains(&n.id));
        self.wires
            .retain(|w| !ids.contains(&w.from.0) && !ids.contains(&w.to.0));
        self.prune_reroutes();
    }

    /// Removes the dots no wire passes through.
    pub fn prune_reroutes(&mut self) {
        let used: std::collections::BTreeSet<u32> = self.wires.iter().flat_map(|w| w.via.iter().copied()).collect();
        self.reroutes.retain(|r| used.contains(&r.id));
    }

    /// Removes a dot: the wires through it go straight on.
    pub fn remove_reroute(&mut self, id: u32) {
        self.reroutes.retain(|r| r.id != id);
        for w in &mut self.wires {
            w.via.retain(|v| *v != id);
        }
    }

    pub fn next_group_id(&self) -> u32 {
        self.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1
    }

    pub fn next_note_id(&self) -> u32 {
        self.notes.iter().map(|g| g.id).max().unwrap_or(0) + 1
    }

    pub fn next_reroute_id(&self) -> u32 {
        self.reroutes.iter().map(|g| g.id).max().unwrap_or(0) + 1
    }

    pub fn reroute(&self, id: u32) -> Option<Pos2> {
        self.reroutes.iter().find(|r| r.id == id).map(|r| r.pos)
    }

    /// The graph the engine runs (positions are the editor's own).
    /// (Graph format version 1: the mark, and each choice by its name.)
    pub fn to_graph(&self, cat: &Catalog) -> Graph {
        let mut nodes: Vec<GraphNode> = self
            .nodes
            .iter()
            .map(|n| {
                let kind = values::base_kind(&n.kind);
                // (a choice is named by the node's family's type: Sample's schedulers differ by family)
                let typed = n.resolved.0.as_deref().map(values::base_kind).unwrap_or(kind);
                let inputs = n
                    .lits
                    .iter()
                    .map(|(k, v)| (k.clone(), choice_name(cat, typed, k, v)))
                    .collect();
                GraphNode {
                    id: n.id,
                    kind: kind.to_string(),
                    inputs,
                }
            })
            .collect();
        for w in &self.wires {
            if let Some(g) = nodes.iter_mut().find(|g| g.id == w.to.0) {
                g.inputs.insert(w.to.1.clone(), Input::Wire([w.from.0, w.from.1]));
            }
        }
        Graph::new(nodes)
    }

    /// A graph from the engine's form, laid out in columns by depth (sources on the left).
    pub fn from_graph(g: &Graph, cat: &Catalog) -> EGraph {
        let mut eg = EGraph::default();
        for n in &g.nodes {
            let mut lits = BTreeMap::new();
            for (name, v) in &n.inputs {
                match v {
                    Input::Wire([node, slot]) => eg.wires.push(EWire {
                        from: (*node, *slot),
                        to: (n.id, name.clone()),
                        via: vec![],
                    }),
                    other => {
                        lits.insert(name.clone(), choice_index(cat, &n.kind, name, other));
                    }
                }
            }
            // a value left out takes the catalog's default, as the engine does (graph format version 1)
            if let Some(t) = cat.get(&n.kind) {
                for i in &t.inputs {
                    if !n.inputs.contains_key(&i.name)
                        && let Some(d) = default_lit(i)
                    {
                        lits.insert(i.name.clone(), d);
                    }
                }
            }
            eg.nodes.push(ENode {
                id: n.id,
                kind: n.kind.clone(),
                pos: Pos2::ZERO,
                lits,
                ..Default::default()
            });
        }
        eg.layout(cat);
        eg
    }

    /// Whether any of the graph's texts has choices (`choices`), or a variable is picked from the choices seed.
    pub fn has_choices(&self) -> bool {
        self.vars.iter().any(|v| v.is_picked())
            || self.nodes.iter().any(|n| {
                n.lits
                    .values()
                    .any(|v| matches!(v, Input::Text(t) if choices::has_choices(t)))
            })
    }

    /// The graph as a file: the engine's graph, the layout and the editor's part (what is saved, and what a run
    /// carries as its source).
    pub fn to_file(&self, cat: &Catalog) -> Graph {
        self.clone().file(cat)
    }

    /// Some nodes as a file: those nodes, the wires between them (with their dots), their layout.
    pub fn fragment(&self, ids: &[u32], cat: &Catalog) -> Graph {
        let wires: Vec<EWire> = self
            .wires
            .iter()
            .filter(|w| ids.contains(&w.from.0) && ids.contains(&w.to.0))
            .cloned()
            .collect();
        let used: std::collections::BTreeSet<u32> = wires.iter().flat_map(|w| w.via.iter().copied()).collect();
        // (a field whose value node stays behind is a field with its value)
        let mut all = self.clone();
        let rest: Vec<u32> = self.nodes.iter().map(|n| n.id).filter(|id| !ids.contains(id)).collect();
        all.free_fields(&rest);
        EGraph {
            nodes: all.nodes.into_iter().filter(|n| ids.contains(&n.id)).collect(),
            wires,
            reroutes: self.reroutes.iter().filter(|r| used.contains(&r.id)).cloned().collect(),
            groups: vec![],
            notes: vec![],
            choices: self.choices,
            vars: vec![],
            runs: 0,
        }
        .file(cat)
    }

    fn file(self, cat: &Catalog) -> Graph {
        // (the engine's part: value nodes' values written into the fields they feed)
        let mut g = self.with_values().to_graph(cat);
        let layout: serde_json::Map<String, serde_json::Value> = self
            .nodes
            .iter()
            .map(|n| (n.id.to_string(), serde_json::json!([n.pos.x.round(), n.pos.y.round()])))
            .collect();
        g.extra.insert("layout".into(), serde_json::Value::Object(layout));
        let extra = |n: &ENode| NodeExtra {
            mode: n.mode,
            collapsed: n.collapsed,
            seed: n.seeds.clone(),
            size: n.size.map(|v| [v.x.round(), v.y.round()]),
            color: n.color,
            title: n.title.clone(),
            locked: n.locked,
            sockets: values::kept_sockets(n, cat).into_iter().collect(),
            boxes: n.boxes.iter().map(|(k, h)| (k.clone(), h.round())).collect(),
        };
        let is_value = |id: u32| self.node(id).is_some_and(|n| values::is_value(&n.kind));
        let x = Extras {
            nodes: self
                .nodes
                .iter()
                .filter(|n| !values::is_value(&n.kind))
                .filter(|n| {
                    n.mode != Mode::Active
                        || n.collapsed
                        || !n.seeds.is_empty()
                        || n.size.is_some()
                        || n.color.is_some()
                        || n.title.is_some()
                        || n.locked
                        || !n.boxes.is_empty()
                        || n.kind.contains('\u{1}')
                })
                .map(|n| (n.id.to_string(), extra(n)))
                .collect(),
            values: self
                .nodes
                .iter()
                .filter(|n| values::is_value(&n.kind))
                .filter_map(|n| {
                    Some((
                        n.id.to_string(),
                        ValueFile {
                            kind: n.kind.clone(),
                            value: n.lits.values().next()?.clone(),
                            rest: extra(n),
                        },
                    ))
                })
                .collect(),
            value_wires: self
                .wires
                .iter()
                .filter(|w| is_value(w.from.0))
                .map(|w| (w.from.0, w.to.0, w.to.1.clone()))
                .collect(),
            wires: self
                .wires
                .iter()
                .filter(|w| !w.via.is_empty())
                .map(|w| (format!("{}:{}", w.to.0, w.to.1), w.via.clone()))
                .collect(),
            reroutes: self
                .reroutes
                .iter()
                .map(|r| (r.id.to_string(), [r.pos.x.round(), r.pos.y.round()]))
                .collect(),
            groups: self
                .groups
                .iter()
                .map(|gr| GroupFile {
                    title: gr.title.clone(),
                    rect: rect_file(gr.rect),
                    color: gr.color,
                    locked: gr.locked,
                })
                .collect(),
            notes: self
                .notes
                .iter()
                .map(|n| NoteFile {
                    text: n.text.clone(),
                    rect: rect_file(n.rect),
                    color: n.color,
                })
                .collect(),
            choices: (self.has_choices() || self.choices != Choices::default()).then_some(self.choices),
            vars: self.vars.clone(),
            runs: self.runs,
        };
        if !(x.nodes.is_empty()
            && x.wires.is_empty()
            && x.reroutes.is_empty()
            && x.groups.is_empty()
            && x.notes.is_empty()
            && x.values.is_empty()
            && x.choices.is_none()
            && x.vars.is_empty()
            && x.runs == 0)
        {
            g.extra
                .insert("editor".into(), serde_json::to_value(x).unwrap_or_default());
        }
        g
    }

    /// A graph from a file: its nodes where the layout puts them (laid out afresh if any is missing), and the
    /// editor's part. A graph that was run carries the file it was run from as `"source"`, which is read instead.
    pub fn from_file(v: &serde_json::Value, cat: &Catalog) -> Result<EGraph, String> {
        let v = match v.get("source") {
            Some(src) if src.is_object() => src,
            _ => v,
        };
        let g: Graph = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
        let mut eg = EGraph::from_graph(&g, cat);
        let pos = |id: u32| -> Option<Pos2> {
            let p = v.get("layout")?.get(id.to_string())?.as_array()?;
            // (a place no canvas can show, as a number too large for an f32, is no place: the graph is laid out)
            let at = |k: usize| Some(p.get(k)?.as_f64()? as f32).filter(|x| x.abs() <= MAX_COORD);
            Some(pos2(at(0)?, at(1)?))
        };
        if eg.nodes.iter().all(|n| pos(n.id).is_some()) {
            for n in &mut eg.nodes {
                n.pos = pos(n.id).unwrap();
            }
        }
        // the editor's part: what does not fit the graph is left out
        let x: Extras = v
            .get("editor")
            .and_then(|x| serde_json::from_value(x.clone()).ok())
            .unwrap_or_default();
        eg.choices = x.choices.unwrap_or_default();
        eg.choices.seed = eg.choices.seed.min(Choices::MAX);
        eg.vars = x.vars;
        eg.runs = x.runs;
        // value nodes (their field's name is their one value's), and the wires from them into fields shown as sockets
        for (k, vf) in &x.values {
            let Ok(id) = k.parse::<u32>() else { continue };
            if eg.node(id).is_some() || !values::is_value(&vf.kind) {
                continue;
            }
            let Some(name) = vf.kind.rsplit('\u{2}').next() else {
                continue;
            };
            let lits = BTreeMap::from([(name.to_string(), vf.value.clone())]);
            eg.nodes.push(ENode {
                id,
                kind: vf.kind.clone(),
                pos: pos(id).unwrap_or(Pos2::ZERO),
                lits,
                ..Default::default()
            });
        }
        let value_extras: BTreeMap<String, &NodeExtra> = x.values.iter().map(|(k, v)| (k.clone(), &v.rest)).collect();
        for n in &mut eg.nodes {
            let e = x
                .nodes
                .get(&n.id.to_string())
                .or_else(|| value_extras.get(&n.id.to_string()).copied());
            if let Some(e) = e {
                if !e.sockets.is_empty() && !values::is_value(&n.kind) {
                    let f = e.sockets.iter().filter(|s| n.lits.contains_key(*s)).cloned().collect();
                    n.kind = values::with_sockets(values::base_kind(&n.kind), &f);
                }
                n.mode = e.mode;
                n.collapsed = e.collapsed;
                n.size = e.size.map(|[w, h]| vec2(w.max(MIN_W), h.max(HEADER_H)));
                n.color = e.color.filter(|c| (*c as usize) < crate::theme::NODE_COLORS.len());
                n.locked = e.locked;
                n.boxes = e
                    .boxes
                    .iter()
                    .filter(|(k, h)| (n.lits.contains_key(*k) || k.as_str() == SHOWN_BOX) && h.is_finite())
                    .map(|(k, h)| (k.clone(), h.clamp(MIN_BOX, MAX_BOX)))
                    .collect();
                n.title = e
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(String::from);
                n.seeds = e
                    .seed
                    .iter()
                    .filter(|(k, c)| **c != SeedCtl::Fixed && n.lits.contains_key(*k))
                    .map(|(k, c)| (k.clone(), *c))
                    .collect();
            }
        }
        for (from, to, field) in &x.value_wires {
            let ok = eg.node(*from).is_some_and(|n| values::is_value(&n.kind))
                && eg.node(*to).is_some_and(|n| values::sockets(&n.kind).contains(field));
            if ok {
                eg.wires.retain(|w| !(w.to.0 == *to && &w.to.1 == field));
                eg.wires.push(EWire {
                    from: (*from, 0),
                    to: (*to, field.clone()),
                    via: vec![],
                });
            }
        }
        eg.reroutes = x
            .reroutes
            .iter()
            .filter_map(|(k, p)| {
                Some(Reroute {
                    id: k.parse().ok()?,
                    pos: pos2(p[0], p[1]),
                })
            })
            .collect();
        eg.reroutes.sort_by_key(|r| r.id);
        for w in &mut eg.wires {
            if let Some(via) = x.wires.get(&format!("{}:{}", w.to.0, w.to.1)) {
                w.via = via
                    .iter()
                    .copied()
                    .filter(|d| eg.reroutes.iter().any(|r| r.id == *d))
                    .collect();
            }
        }
        eg.prune_reroutes();
        eg.groups = x
            .groups
            .iter()
            .enumerate()
            .map(|(i, gr)| Group {
                id: i as u32 + 1,
                title: gr.title.clone(),
                rect: file_rect(gr.rect),
                color: gr.color,
                locked: gr.locked,
            })
            .collect();
        eg.notes = x
            .notes
            .iter()
            .enumerate()
            .map(|(i, n)| Note {
                id: i as u32 + 1,
                rect: file_rect(n.rect),
                text: n.text.clone(),
                color: n.color.min(crate::theme::note_palette().len() as u8 - 1),
            })
            .collect();
        // a prompt's wired twin, wired: the prompt's row shows its socket
        values::sync_twins(&mut eg, cat);
        Ok(eg)
    }

    /// Adds a file's nodes (pasted) with new ids, their top-left corner at `at`; wires to nodes not in the file are
    /// left out. Answers the new ids.
    pub fn paste(&mut self, v: &serde_json::Value, at: Pos2, cat: &Catalog) -> Result<Vec<u32>, String> {
        let part = EGraph::from_file(v, cat)?;
        if part.nodes.is_empty() {
            return Ok(vec![]);
        }
        let min = part.nodes.iter().fold(pos2(f32::MAX, f32::MAX), |m, n| m.min(n.pos));
        let d = at - min;
        let mut map = HashMap::new();
        let mut ids = vec![];
        for (next, n) in (self.next_id()..).zip(part.nodes) {
            map.insert(n.id, next);
            ids.push(next);
            self.nodes.push(ENode {
                id: next,
                pos: n.pos + d,
                ..n
            });
        }
        let mut dots = HashMap::new();
        for (next_dot, r) in (self.next_reroute_id()..).zip(part.reroutes) {
            dots.insert(r.id, next_dot);
            self.reroutes.push(Reroute {
                id: next_dot,
                pos: r.pos + d,
            });
        }
        for w in part.wires {
            if let (Some(a), Some(b)) = (map.get(&w.from.0), map.get(&w.to.0)) {
                let via = w.via.iter().filter_map(|v| dots.get(v).copied()).collect();
                self.wires.push(EWire {
                    from: (*a, w.from.1),
                    to: (*b, w.to.1),
                    via,
                });
            }
        }
        for gr in part.groups {
            let id = self.next_group_id();
            self.groups.push(Group {
                id,
                rect: gr.rect.translate(d),
                ..gr
            });
        }
        for n in part.notes {
            let id = self.next_note_id();
            self.notes.push(Note {
                id,
                rect: n.rect.translate(d),
                ..n
            });
        }
        self.prune_reroutes();
        Ok(ids)
    }

    /// Columns by depth (the longest path from a node without wired inputs), stacked by height within a column, with
    /// room left under a node for the picture or text it will show (`picture_room`).
    pub fn layout(&mut self, cat: &Catalog) {
        let mut depth: HashMap<u32, usize> = self.nodes.iter().map(|n| (n.id, 0)).collect();
        // relax along wires; a cycle stops after as many rounds as nodes
        for _ in 0..self.nodes.len() {
            let mut changed = false;
            for w in &self.wires {
                let d = depth.get(&w.from.0).copied().unwrap_or(0) + 1;
                if let Some(t) = depth.get_mut(&w.to.0)
                    && *t < d
                {
                    *t = d;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut y_at: HashMap<usize, f32> = HashMap::new();
        for n in &mut self.nodes {
            let d = depth[&n.id];
            let y = y_at.entry(d).or_insert(0.0);
            n.pos = pos2(d as f32 * (NODE_W + 80.0), *y);
            *y += node_height(n.spec(cat)) + picture_room(n.spec(cat)) + 40.0;
        }
    }
}

/// An input of `kind` named `input`: its own, or (a generic node) that of a type resolving it for a family.
/// The input `input` of type `kind`; for a generic node's input that only its families' types have (Sample's
/// sampler), the families' input when they all give it the same choices, and none when they differ (its family must be
/// known to read a choice: `App::resolve_nodes` reads it then).
pub fn input_of<'a>(cat: &'a Catalog, kind: &str, input: &str) -> Option<&'a InputSpec> {
    if let Some(i) = cat.get(kind).and_then(|t| t.inputs.iter().find(|i| i.name == input)) {
        return Some(i);
    }
    let mut found = cat
        .values()
        .filter(|t| t.resolves.as_deref() == Some(kind))
        .filter_map(|t| t.inputs.iter().find(|i| i.name == input));
    let first = found.next()?;
    found.all(|i| i.ui.choices == first.ui.choices).then_some(first)
}

/// A choice's value as a file writes it: its name (graph format version 1).
pub fn choice_name(cat: &Catalog, kind: &str, input: &str, v: &Input) -> Input {
    let choices = input_of(cat, kind, input).map(|i| &i.ui.choices);
    match (v, choices) {
        (Input::Num(k), Some(c)) if *k >= 0 && (*k as usize) < c.len() => Input::Text(c[*k as usize].clone()),
        _ => v.clone(),
    }
}

/// A choice's value as the editor keeps it: its index (a file may give the name, or in draft 0 the index).
pub fn choice_index(cat: &Catalog, kind: &str, input: &str, v: &Input) -> Input {
    let choices = input_of(cat, kind, input).map(|i| &i.ui.choices);
    match (v, choices) {
        (Input::Text(name), Some(c)) => c
            .iter()
            .position(|x| x == name)
            .map_or_else(|| v.clone(), |k| Input::Num(k as i64)),
        _ => v.clone(),
    }
}

/// The farthest from the origin a file's layout may put a node, on either axis: past it (or not a number) the place is
/// not taken, so no canvas is asked to show a graph at infinity.
pub const MAX_COORD: f32 = 1.0e7;
pub const NODE_W: f32 = 250.0;
/// The narrowest a node can be made.
pub const MIN_W: f32 = 180.0;
pub const HEADER_H: f32 = 26.0;
pub const ROW_H: f32 = 22.0;
/// The room between the header and the first socket row.
pub const TOP_PAD: f32 = 6.0;
/// A one-line value's row, and a socket's: its widget (`VALUE_H - 4`) and 4 px between it and the next.
pub const VALUE_H: f32 = 24.0;
/// Lines a multiline text takes (its label's and the text's).
pub const MULTILINE_ROWS: usize = 5;
/// The least and most a multiline text's row can be given by its grip (its label's line and two lines of text; its
/// label's and 20 lines).
pub const MIN_BOX: f32 = 3.0 * ROW_H;
pub const MAX_BOX: f32 = 22.0 * ROW_H;
/// The key in a node's `boxes` for the box that shows a run's text (Show text's), never a field's name.
pub const SHOWN_BOX: &str = "\u{0}shown";
/// That box's height by default, its margins included: about six lines.
pub const SHOWN_H: f32 = 96.0;

pub fn is_wire(i: &InputSpec) -> bool {
    matches!(i.kind, InputKind::Wire { .. })
}

/// Where a node's parts go, in canvas units from its top: first the socket rows (wired inputs on the left, outputs
/// on the right, side by side), then a row for each value input (a multiline text takes several), as node editors for image models do.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeLayout {
    /// each wired input: its index in the type's inputs and the middle of its row
    pub wires: Vec<(usize, f32)>,
    /// each output's row middle
    pub outs: Vec<f32>,
    /// each value input: its index, its row's top and height
    pub values: Vec<(usize, f32, f32)>,
    /// the whole node's height, its picture's box included
    pub height: f32,
    pub width: f32,
    /// the height of the box for a picture (a preview, an image) at the bottom, its margins included
    pub picture: f32,
}

pub fn node_layout(t: Option<&NodeTypeSpec>) -> NodeLayout {
    let Some(t) = t else {
        return NodeLayout {
            wires: vec![],
            outs: vec![],
            values: vec![],
            height: HEADER_H + ROW_H + 8.0,
            width: NODE_W,
            picture: 0.0,
        };
    };
    // a socket row as tall as a value's, so a field turned into a socket takes the same room
    let row = |k: usize| HEADER_H + TOP_PAD + (k as f32 + 0.5) * VALUE_H;
    // (a field's wired twin has no row of its own: it takes the field's place while wired, see `values::twin`)
    let wires: Vec<(usize, f32)> = t
        .inputs
        .iter()
        .enumerate()
        .filter(|(j, i)| is_wire(i) && values::twin_of(t, *j).is_none())
        .enumerate()
        .map(|(k, (i, _))| (i, row(k)))
        .collect();
    let outs: Vec<f32> = (0..t.outputs.len()).map(row).collect();
    let mut y = HEADER_H + TOP_PAD + wires.len().max(outs.len()) as f32 * VALUE_H;
    let mut values = vec![];
    for (i, inp) in t.inputs.iter().enumerate().filter(|(_, i)| !is_wire(i)) {
        let h = if inp.ui.multiline {
            MULTILINE_ROWS as f32 * ROW_H
        } else {
            VALUE_H
        };
        values.push((i, y, h));
        y += h;
    }
    NodeLayout {
        wires,
        outs,
        values,
        height: y.max(HEADER_H + VALUE_H) + 8.0,
        width: NODE_W,
        picture: 0.0,
    }
}

pub fn node_height(t: Option<&NodeTypeSpec>) -> f32 {
    node_layout(t).height
}

/// The kind of file from the input folder a node of this type loads ("image", "audio" or "video"), if it is one of the
/// nodes that load them.
pub fn loads(kind: &str) -> Option<&'static str> {
    match kind {
        "LoadImage" => Some("image"),
        "LoadAudio" => Some("audio"),
        "LoadVideo" => Some("video"),
        _ => None,
    }
}

/// The kind of file from the input folder an input takes ("image", "audio" or "video"), which the app uploads for it.
pub fn takes_file(i: &pixelago_protocol::InputSpec) -> Option<&'static str> {
    if i.ui.image {
        Some("image")
    } else if i.ui.folder.as_deref() == Some(pixelago_protocol::SOUNDS) {
        Some("audio")
    } else if i.ui.folder.as_deref() == Some(pixelago_protocol::VIDEOS) {
        Some("video")
    } else {
        None
    }
}

/// The room a node laid out at its own width leaves under its rows for what it will show once run: a picture chosen
/// on an input that names an image, as Load image's (its picture is not there yet when the graph is laid out), the
/// tallest it shows one, as wide as the node and 1.5 times that (canvas::layout_of); Show text's box for its text
/// (`SHOWN_H`, of a height of its own whatever the text). So nothing it shows reaches the node below.
pub fn picture_room(t: Option<&NodeTypeSpec>) -> f32 {
    let shows = t.is_some_and(|t| t.inputs.iter().any(|i| i.ui.image));
    if shows {
        (NODE_W - 16.0) * 1.5 + 8.0
    } else if t.is_some_and(|t| {
        t.inputs
            .iter()
            .any(|i| matches!(takes_file(i), Some("audio" | "video")))
    }) {
        crate::canvas::PICK_H
    } else if t.is_some_and(|t| values::base_kind(&t.name) == "ShowText") {
        SHOWN_H
    } else {
        0.0
    }
}

/// A graph with one node of every type in `catalog`, unwired, to look them over: in the catalog's order (the Nodes
/// tab's), each of its sections a group titled with it, the section's nodes in rows of six, each row as tall as its
/// tallest node with the room it leaves for what it shows (`picture_room`).
pub fn every_node(catalog: &[NodeTypeSpec], cat: &Catalog) -> EGraph {
    const COLS: usize = 6;
    // between nodes, inside a group's frame, under its title band, and between groups
    const GAP: f32 = 40.0;
    const PAD: f32 = 20.0;
    const HEAD: f32 = 30.0;
    const APART: f32 = 80.0;
    let mut sections: Vec<(&str, Vec<&NodeTypeSpec>)> = vec![];
    for t in catalog.iter().filter(|t| !values::is_made(&t.name)) {
        let c = t.category.as_deref().unwrap_or("other");
        match sections.last_mut() {
            Some((s, v)) if *s == c => v.push(t),
            _ => sections.push((c, vec![t])),
        }
    }
    let mut g = EGraph::default();
    let mut y = 0.0;
    for (k, (title, types)) in sections.iter().enumerate() {
        let top = y;
        y += HEAD + PAD;
        for row in types.chunks(COLS) {
            let mut tallest: f32 = 0.0;
            for (i, t) in row.iter().enumerate() {
                g.add(&t.name, pos2(PAD + i as f32 * (NODE_W + GAP), y), cat);
                tallest = tallest.max(node_height(Some(t)) + picture_room(Some(t)));
            }
            y += tallest + GAP;
        }
        let cols = types.len().min(COLS) as f32;
        let bottom = y - GAP + PAD;
        g.groups.push(Group {
            id: k as u32 + 1,
            title: title.to_string(),
            rect: Rect::from_min_max(pos2(0.0, top), pos2(2.0 * PAD + cols * (NODE_W + GAP) - GAP, bottom)),
            color: (k % crate::theme::GROUP_COLORS.len()) as u8,
            locked: false,
        });
        y = bottom + APART;
    }
    g
}

/// A test graph of `n` nodes of the catalog's types, in rows of 20, each wired input fed by a random earlier node
/// with an output of its port (the canvas benchmark's graph; not meant to run).
pub fn stress(cat: &Catalog, n: usize, mut seed: u64) -> EGraph {
    let mut rng = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut kinds: Vec<&NodeTypeSpec> = cat
        .iter()
        .filter(|(k, _)| !values::is_made(k))
        .map(|(_, t)| t)
        .collect();
    kinds.sort_by(|a, b| a.name.cmp(&b.name));
    let mut g = EGraph::default();
    if kinds.is_empty() {
        return g;
    }
    for i in 0..n {
        let t = kinds[(rng() % kinds.len() as u64) as usize];
        let id = g.add(
            &t.name,
            pos2((i % 20) as f32 * (NODE_W + 70.0), (i / 20) as f32 * 300.0),
            cat,
        );
        for inp in &t.inputs {
            if let InputKind::Wire { port, .. } = inp.kind {
                let sources: Vec<(u32, u32)> = g
                    .nodes
                    .iter()
                    .filter(|m| m.id != id)
                    .filter_map(|m| {
                        cat.get(&m.kind)?
                            .outputs
                            .iter()
                            .position(|o| o.port == port)
                            .map(|j| (m.id, j as u32))
                    })
                    .collect();
                if !sources.is_empty() {
                    let s = sources[(rng() % sources.len() as u64) as usize];
                    g.connect(s, (id, inp.name.clone()));
                }
            }
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelago_protocol::OutputSpec;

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
        let mut c = catalog_map(&[
            t(
                "Src",
                vec![
                    ("seed", InputKind::Num { lo: 3, hi: 9 }),
                    ("mode", InputKind::Enum { n: 2 }),
                ],
                vec![1],
            ),
            t(
                "Sink",
                vec![
                    (
                        "x",
                        InputKind::Wire {
                            port: 1,
                            required: true,
                        },
                    ),
                    ("name", InputKind::Text),
                ],
                vec![],
            ),
        ]);
        c.get_mut("Src").unwrap().inputs[1].ui.choices = vec!["fast".into(), "slow".into()];
        c
    }

    #[test]
    fn every_node_is_laid_out_once_by_section_and_none_overlaps() {
        let c = cat();
        let mut list: Vec<NodeTypeSpec> = Vec::new();
        for k in 0..14 {
            let mut t = c["Src"].clone();
            t.name = format!("T{k}");
            t.category = Some(if k < 8 { "loaders" } else { "sampling" }.into());
            list.push(t);
        }
        let mut c2 = c.clone();
        for t in &list {
            c2.insert(t.name.clone(), t.clone());
        }
        let g = every_node(&list, &c2);
        let kinds: Vec<&str> = g.nodes.iter().map(|n| n.kind.as_str()).collect();
        assert_eq!(
            kinds,
            list.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            "each once, in order"
        );
        assert_eq!(
            g.groups.iter().map(|gr| gr.title.as_str()).collect::<Vec<_>>(),
            ["loaders", "sampling"]
        );
        let rect = |n: &ENode| {
            let t = c2.get(&n.kind);
            Rect::from_min_size(n.pos, vec2(NODE_W, node_height(t) + picture_room(t)))
        };
        for (i, a) in g.nodes.iter().enumerate() {
            for b in &g.nodes[i + 1..] {
                assert!(!rect(a).intersects(rect(b)), "{} over {}", a.kind, b.kind);
            }
            let k = if a.kind[1..].parse::<u32>().unwrap() < 8 { 0 } else { 1 };
            assert!(
                g.groups[k].rect.contains_rect(rect(a)),
                "{} in its section's group",
                a.kind
            );
        }
        assert!(!g.groups[0].rect.intersects(g.groups[1].rect));
    }

    #[test]
    fn a_picture_node_leaves_room_below_it_when_laid_out() {
        let mut c = cat();
        let mut pic = c["Src"].clone();
        pic.name = "Pic".into();
        pic.inputs[0] = InputSpec {
            name: "image".into(),
            kind: InputKind::Text,
            ui: pixelago_protocol::InputUi {
                image: true,
                ..Default::default()
            },
        };
        c.insert("Pic".into(), pic);
        let mut g = EGraph::default();
        let (a, b) = (g.add("Pic", Pos2::ZERO, &c), g.add("Src", Pos2::ZERO, &c));
        g.layout(&c);
        let (pa, pb) = (g.node(a).unwrap().pos, g.node(b).unwrap().pos);
        let tallest = crate::canvas::layout_of(
            g.node(a).unwrap(),
            c.get("Pic"),
            Some(&crate::canvas::Picture {
                tex: egui::TextureId::default(),
                size: vec2(100.0, 150.0),
                full: Some([1000, 1500]),
                video: None,
            }),
            None,
        )
        .height;
        assert_eq!(pa.x, pb.x, "both in the first column");
        assert!(
            pb.y >= pa.y + tallest,
            "the node below starts after the tallest picture: {pb:?}, {tallest}"
        );
        // a node that shows no picture leaves none
        let mut g = EGraph::default();
        let (a, b) = (g.add("Src", Pos2::ZERO, &c), g.add("Src", Pos2::ZERO, &c));
        g.layout(&c);
        assert_eq!(
            g.node(b).unwrap().pos.y - g.node(a).unwrap().pos.y,
            node_height(c.get("Src")) + 40.0
        );
        // Show text: its box for the text, of its own height
        let mut show = c["Src"].clone();
        show.name = "ShowText".into();
        c.insert("ShowText".into(), show);
        let mut g = EGraph::default();
        let (a, b) = (g.add("ShowText", Pos2::ZERO, &c), g.add("Src", Pos2::ZERO, &c));
        g.layout(&c);
        assert_eq!(
            g.node(b).unwrap().pos.y - g.node(a).unwrap().pos.y,
            node_height(c.get("ShowText")) + SHOWN_H + 40.0
        );
    }

    #[test]
    fn round_trip_and_editing() {
        let c = cat();
        let mut g = EGraph::default();
        let a = g.add("Src", Pos2::ZERO, &c);
        let b = g.add("Sink", Pos2::ZERO, &c);
        assert_eq!(g.node(a).unwrap().lits["seed"], Input::Num(3));
        g.connect((a, 0), (b, "x".into()));
        g.connect((a, 0), (b, "x".into()));
        assert_eq!(g.wires.len(), 1, "a second wire into an input replaces the first");
        g.nodes[0].lits.insert("mode".into(), Input::Num(1));
        let pg = g.to_graph(&c);
        assert_eq!(
            pg.nodes[0].inputs["mode"],
            Input::Text("slow".into()),
            "a choice is written by name"
        );
        assert_eq!(
            EGraph::from_graph(&pg, &c).nodes[0].lits["mode"],
            Input::Num(1),
            "and read back as its index"
        );
        let mut bare = pg.clone();
        bare.nodes[0].inputs.remove("seed");
        assert_eq!(
            EGraph::from_graph(&bare, &c).nodes[0].lits["seed"],
            Input::Num(3),
            "a value left out takes the default"
        );
        assert_eq!(pg.nodes[1].inputs["x"], Input::Wire([a, 0]));
        let back = EGraph::from_graph(&pg, &c);
        assert_eq!(back.wires, g.wires);
        assert!(
            back.node(b).unwrap().pos.x > back.node(a).unwrap().pos.x,
            "the sink is laid out right of its source"
        );
        let lay = node_layout(c.get("Sink"));
        assert_eq!(lay.wires.len(), 1);
        assert_eq!(lay.values[0].0, 1, "the value row comes after the socket rows");
        assert!(lay.values[0].1 > lay.wires[0].1);
        // a file keeps positions; pasting renumbers, keeps the wires inside, drops those to nodes left behind
        g.nodes[1].pos = pos2(300.0, 40.0);
        let f = serde_json::to_value(g.to_file(&c)).unwrap();
        assert_eq!(f["pixelago"], 1, "files carry the format's version");
        assert_eq!(EGraph::from_file(&f, &c).unwrap(), g);
        let only_b = serde_json::to_value(g.fragment(&[b], &c)).unwrap();
        assert_eq!(only_b["nodes"].as_array().unwrap().len(), 1);
        let mut h = g.clone();
        let new = h.paste(&f, pos2(1000.0, 0.0), &c).unwrap();
        assert_eq!(new, vec![3, 4]);
        assert_eq!(h.wires.len(), 2);
        assert!(h.wires.iter().any(|w| w.from == (3, 0) && w.to == (4, "x".into())));
        assert_eq!(
            h.node(3).unwrap().pos,
            pos2(1000.0, 0.0),
            "the pasted group's corner goes where asked"
        );
        let new = h.paste(&only_b, pos2(0.0, 0.0), &c).unwrap();
        assert_eq!(h.wires.len(), 2, "a wire from a node not pasted is left out");
        assert_eq!(new, vec![5]);
        let mut g2 = back.clone();
        g2.remove(&[a]);
        assert!(g2.wires.is_empty() && g2.nodes.len() == 1);
    }

    #[test]
    fn a_text_box_height_is_kept_in_the_file() {
        let mut c = cat();
        c.get_mut("Sink").unwrap().inputs[1].ui.multiline = true;
        let mut g = EGraph::default();
        let id = g.add("Sink", Pos2::ZERO, &c);
        g.node_mut(id).unwrap().boxes.insert("name".into(), 200.0);
        let f = serde_json::to_value(g.to_file(&c)).unwrap();
        let back = EGraph::from_file(&f, &c).unwrap();
        assert_eq!(back.node(id).unwrap().boxes["name"], 200.0);
        // past the most a file is read as giving: held to it
        let mut g = back;
        g.node_mut(id).unwrap().boxes.insert("name".into(), 1.0e9);
        let f = serde_json::to_value(g.to_file(&c)).unwrap();
        assert_eq!(
            EGraph::from_file(&f, &c).unwrap().node(id).unwrap().boxes["name"],
            MAX_BOX
        );
    }
}
