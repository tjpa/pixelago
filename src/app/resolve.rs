//! Each generic node's family, and so its type: a loader's from its file (as the engine read it), Encode text,
//! Sample and Decode from what is wired into them, Empty latent from the sampler it feeds (graph_core::families, as
//! the engine works it out). A node with a family shows its family's type: its inputs, their hints, its ports. Worked
//! out again when the graph, the files' families or the catalog change, not every frame.
//!
//! What this fills in (a family's values at their defaults, a choice read by name) is worked out from the graph, not
//! an edit of it: the graph as saved, and as undo last saw it, take it too when they were the graph it was worked out
//! from. So a graph just opened is not shown as changed, and undo has no step that only takes the defaults away.

use super::App;
use crate::editor::{EGraph, choice_index, choice_name, default_lit, is_wire, values};

impl App {
    pub(super) fn resolve_nodes(&mut self) {
        let key = (
            self.history_changed().to_bits(),
            self.shared.families_stamp,
            self.cat.len(),
            self.here(),
        );
        if self.resolving == Some(key) {
            return;
        }
        self.resolving = Some(key);
        let before = self.tab().graph.clone();
        let mut graph = before.clone();
        self.resolve_in(&mut graph);
        self.tab_mut().graph = graph;
        if self.tab().graph != before {
            self.worked_out(&before);
            // (the check reads the values just filled in)
            self.live_again();
        }
    }

    /// The same for any graph: one shown before it is in a tab, such as a template being placed.
    pub(super) fn resolve_in(&self, graph: &mut EGraph) {
        let g = graph.to_graph(&self.cat);
        let families = &self.shared.families;
        let (fam, _) =
            pixelago_protocol::graph_core::families(&self.engine_catalog, &g, &|_, file| families.get(file).cloned());
        for n in &mut graph.nodes {
            let base = values::base_kind(&n.kind);
            // (a node with fields as sockets keeps them on its resolved type)
            let r = fam
                .get(&n.id)
                .and_then(|f| self.shared.resolved.get(&(base.to_string(), f.clone())))
                .map(|r| format!("{r}{}", &n.kind[base.len()..]));
            if n.resolved.0 != r {
                // its choices by name from the type it had (or as a file named them) to the type it has now: a choice
                // the new type lacks goes back to its default
                let old = n
                    .resolved
                    .0
                    .as_deref()
                    .map(values::base_kind)
                    .unwrap_or(base)
                    .to_string();
                if let Some(new) = r.as_deref().map(values::base_kind) {
                    for (name, v) in n.lits.iter_mut() {
                        let named = choice_name(&self.cat, &old, name, v);
                        if let pixelago_protocol::Input::Text(_) = named
                            && let Some(i) = crate::editor::input_of(&self.cat, new, name)
                            && !i.ui.choices.is_empty()
                        {
                            *v = match choice_index(&self.cat, new, name, &named) {
                                pixelago_protocol::Input::Num(k) => pixelago_protocol::Input::Num(k),
                                _ => default_lit(i).unwrap_or(pixelago_protocol::Input::Num(0)),
                            };
                        }
                    }
                }
                n.resolved.0 = r;
            }
            // the values its family's type has that it has none for yet start at their defaults (their widgets show)
            let Some(t) = n.spec(&self.cat) else { continue };
            for i in t.inputs.iter().filter(|i| !is_wire(i)) {
                if !n.lits.contains_key(&i.name)
                    && let Some(d) = default_lit(i)
                {
                    n.lits.insert(i.name.clone(), d);
                }
            }
        }
    }
}
