//! A graph that follows its models where they moved: only what names a model file changes, by the rule the engine
//! changes the saved workflows by (so an open tab stays as its file is).
//!
//! A model is named by a field the catalog lists from a model folder (`InputUi::folder`); by a field the catalog does
//! not have (a newer engine's, a plugin's), if its text ends as a model file's name does; by a value node wired into
//! such a field, or if wired into nothing shaped as one; and by a variable such a field takes whole (`{{name}}`; a
//! list's items are its lines).

use std::collections::HashMap;

use pixelago_protocol::Input;

use super::values::{base_kind, value_field};
use super::{Catalog, EGraph};

/// Whether a field names a model file.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Takes {
    Other,
    /// the catalog does not have it: it does if its text ends as a model file's name does
    Unknown,
    Model,
}

impl Takes {
    /// What the field `name` of the type `base` takes.
    fn of(cat: &Catalog, folders: &[&str], base: &str, name: &str) -> Takes {
        let Some(i) = cat.get(base).and_then(|t| t.inputs.iter().find(|i| i.name == name)) else {
            return Takes::Unknown;
        };
        match &i.ui.folder {
            Some(f) if folders.contains(&f.as_str()) => Takes::Model,
            _ => Takes::Other,
        }
    }

    fn names(self, text: &str) -> bool {
        match self {
            Takes::Other => false,
            Takes::Unknown => text.to_lowercase().ends_with(".safetensors"),
            Takes::Model => true,
        }
    }
}

/// The variable a text takes whole: `{{name}}`.
fn variable(text: &str) -> Option<&str> {
    Some(text.trim().strip_prefix("{{")?.strip_suffix("}}")?.trim())
}

impl EGraph {
    /// Names the models that moved where they went: `moved` answers a model's new name (None: it stays), `folders`
    /// are the model folders.
    pub fn follow_models(&mut self, cat: &Catalog, folders: &[&str], moved: impl Fn(&str) -> Option<String>) {
        // what each value node is wired into takes (into several: a model's name if any takes one)
        let mut wired: HashMap<u32, Takes> = HashMap::new();
        for w in &self.wires {
            if let Some(to) = self.node(w.to.0) {
                let t = Takes::of(cat, folders, base_kind(&to.kind), &w.to.1);
                let was = wired.entry(w.from.0).or_insert(t);
                *was = t.max(*was);
            }
        }
        // the variables taken whole, and by what
        let mut vars: HashMap<String, Takes> = HashMap::new();
        for n in &mut self.nodes {
            for (name, v) in &mut n.lits {
                let Input::Text(text) = v else { continue };
                let takes = match value_field(&n.kind) {
                    Some((base, field)) => wired
                        .get(&n.id)
                        .copied()
                        .unwrap_or_else(|| Takes::of(cat, folders, base, field)),
                    None => Takes::of(cat, folders, base_kind(&n.kind), name),
                };
                if let Some(var) = variable(text) {
                    let was = vars.entry(var.to_string()).or_insert(takes);
                    *was = takes.max(*was);
                }
                if takes.names(text)
                    && let Some(to) = moved(text)
                {
                    *text = to;
                }
            }
        }
        for v in &mut self.vars {
            let Some(takes) = vars.get(&v.name) else { continue };
            let lines: Vec<String> = v
                .value
                .split('\n')
                .map(|line| {
                    let item = line.trim();
                    match moved(item).filter(|_| takes.names(item)) {
                        Some(to) => line.replacen(item, &to, 1),
                        None => line.to_string(),
                    }
                })
                .collect();
            v.value = lines.join("\n");
        }
    }
}
