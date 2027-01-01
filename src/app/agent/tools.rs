//! The assistant's tools: what the model is told it may call (`TOOLS`, each a JSON text in the order it is written,
//! and `SYSTEM`, its instructions), and what each call does to the workflow the conversation works on. A call's result
//! is the JSON text the model reads back in the tool's turn.
//!
//! Values are the graph's own: numbers as the node keeps them (a percent input in hundredths), a choice by its name, a
//! file as "folder/file", a wire as [node id, output index].

use pixelago_protocol::{Input, InputKind, InputSpec, NodeTypeSpec, Problem};
use serde_json::{Value, json};

use crate::app::App;
use crate::editor::{choice_index, input_of};

/// The assistant's instructions, after the tools in its system turn.
pub const SYSTEM: &str = "You are the workflow assistant in Pixelago, a node-based app that makes images on the user's own GPU. You build, edit and run the user's workflow with the tools. Start from a template when one fits. Change only what the user asks and keep the rest of the graph. Check the graph before you run it and fix what the check reports.\n\nWhen the user says what to change but not by how much, choose a sensible amount, make the change and say what you chose. Ask a short question only when a request could mean very different things. Run the workflow when the user asks for a picture, a run or a look at a result; after other changes, say the workflow is ready instead of running it. If the user names a model that is not on disk, say so and name the ones that are; do not use another model without asking. Pixelago makes still pictures: if the user asks for something else, such as a video, say so and offer a picture, and make one only if they agree. Describe only pictures you have viewed with view_image.\n\nA wire is [node id, output index]. Steps, seed, cfg, denoise, sampler and scheduler are Sample's inputs. Percent inputs are in hundredths: cfg 100 is 1.0, denoise 60 is 0.6, scale_by 200 is 2x. Sizes are in pixels, each side a multiple of 16. A picture the user names is a file in the input folder: Load image's `image`.";

/// The tools, as the model is shown them (each one's text as written: its key order is kept).
pub const TOOLS: &[&str] = &[
    r#"{"type": "function", "function": {"name": "list_templates", "description": "The workflow templates: each one's family, name and what it does.", "parameters": {"type": "object", "properties": {}, "required": []}}}"#,
    r#"{"type": "function", "function": {"name": "load_template", "description": "Replaces the workflow with a template's graph.", "parameters": {"type": "object", "properties": {"family": {"type": "string"}, "name": {"type": "string"}}, "required": ["family", "name"]}}}"#,
    r#"{"type": "function", "function": {"name": "list_node_kinds", "description": "The kinds of node, each with its inputs and outputs; `search` filters by name or words.", "parameters": {"type": "object", "properties": {"search": {"type": "string"}}, "required": []}}}"#,
    r#"{"type": "function", "function": {"name": "describe_node_kind", "description": "A kind of node in full: each input's type, range, choices and default, and its outputs.", "parameters": {"type": "object", "properties": {"kind": {"type": "string"}}, "required": ["kind"]}}}"#,
    r#"{"type": "function", "function": {"name": "list_models", "description": "The model files on disk under a folder (diffusion_models, text_encoders, vae, loras, ...), each with the family it belongs to; `input` lists the user's pictures.", "parameters": {"type": "object", "properties": {"folder": {"type": "string"}}, "required": []}}}"#,
    r#"{"type": "function", "function": {"name": "get_graph", "description": "The workflow: its nodes and their inputs (a wire is [node id, output index]).", "parameters": {"type": "object", "properties": {}, "required": []}}}"#,
    r#"{"type": "function", "function": {"name": "add_node", "description": "Adds a node and returns its id. `inputs` sets values and wires ([node id, output index]).", "parameters": {"type": "object", "properties": {"kind": {"type": "string"}, "inputs": {"type": "object"}}, "required": ["kind"]}}}"#,
    r#"{"type": "function", "function": {"name": "set_inputs", "description": "Sets a node's inputs: values, or wires as [node id, output index].", "parameters": {"type": "object", "properties": {"node": {"type": "integer"}, "inputs": {"type": "object"}}, "required": ["node", "inputs"]}}}"#,
    r#"{"type": "function", "function": {"name": "remove_nodes", "description": "Removes nodes and their wires. The user is asked to confirm.", "parameters": {"type": "object", "properties": {"nodes": {"type": "array", "items": {"type": "integer"}}}, "required": ["nodes"]}}}"#,
    r#"{"type": "function", "function": {"name": "check_graph", "description": "The problems the workflow has before it runs: unwired inputs, values out of range, models that do not fit, no output.", "parameters": {"type": "object", "properties": {}, "required": []}}}"#,
    r#"{"type": "function", "function": {"name": "run_graph", "description": "Runs the workflow and waits for it; returns each output node's result and the time taken.", "parameters": {"type": "object", "properties": {}, "required": []}}}"#,
    r#"{"type": "function", "function": {"name": "view_image", "description": "Shows you a picture: the one a node produced in the last run, or by `file` any picture a run in this conversation made.", "parameters": {"type": "object", "properties": {"node": {"type": "integer"}, "file": {"type": "string"}}, "required": []}}}"#,
];

/// What a call did: its result now (and the pictures that go with it), or a result that comes later (a run, the
/// user's answer).
pub enum Out {
    Now(String, Vec<String>),
    Later,
}

fn now(v: Value) -> Out {
    Out::Now(v.to_string(), Vec::new())
}

fn error(m: impl Into<String>) -> Out {
    now(json!({ "error": m.into() }))
}

/// A call's argument `k`.
pub fn arg<'a>(args: &'a [(String, Value)], k: &str) -> Option<&'a Value> {
    args.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

/// A node id from a JSON number (or a number written as text).
fn id_of(v: &Value) -> Option<u32> {
    v.as_u64()
        .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .and_then(|n| u32::try_from(n).ok())
}

/// An input's kind as the model is told it.
fn input_json(i: &InputSpec, ports: &std::collections::HashMap<u32, String>) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("name".into(), json!(i.name));
    match &i.kind {
        InputKind::Wire { port, required } => {
            let p = ports.get(port).cloned().unwrap_or_else(|| port.to_string());
            o.insert("type".into(), json!(format!("wire from a {p} output")));
            o.insert("required".into(), json!(required));
        }
        InputKind::Num { lo, hi } => {
            o.insert("type".into(), json!("number"));
            o.insert("range".into(), json!([lo, hi]));
            if i.ui.decimals > 0 {
                o.insert(
                    "scale".into(),
                    json!(format!(
                        "in 1/{} (100 is {})",
                        10u64.pow(i.ui.decimals),
                        100.0 / 10f64.powi(i.ui.decimals as i32)
                    )),
                );
            }
        }
        InputKind::Text => {
            o.insert(
                "type".into(),
                json!(if i.ui.folder.is_some() { "file" } else { "text" }),
            );
            if let Some(f) = &i.ui.folder {
                o.insert("folder".into(), json!(f));
            }
        }
        InputKind::Enum { .. } => {
            o.insert("type".into(), json!("choice"));
            o.insert("choices".into(), json!(i.ui.choices));
        }
        InputKind::Unknown => {
            o.insert("type".into(), json!("unknown to this app (it keeps its default)"));
        }
    }
    if let Some(d) = &i.ui.default {
        let d = match (d, &i.kind) {
            (Input::Num(k), InputKind::Enum { .. }) => i.ui.choices.get(*k as usize).map_or(json!(k), |c| json!(c)),
            (Input::Num(k), _) => json!(k),
            (Input::Text(t), _) => json!(t),
            (Input::Wire(w), _) => json!(w),
        };
        o.insert("default".into(), d);
    }
    if let Some(h) = &i.ui.help {
        o.insert("help".into(), json!(h));
    }
    Value::Object(o)
}

fn lit_json(v: &Input) -> Value {
    match v {
        Input::Num(k) => json!(k),
        Input::Text(t) => json!(t),
        Input::Wire(w) => json!(w),
    }
}

impl App {
    /// Runs a call on the current tab's workflow.
    pub(super) fn tool(&mut self, name: &str, args: &[(String, Value)], now_s: f64) -> Out {
        match name {
            "list_templates" => self.tool_list_templates(),
            "load_template" => self.tool_load_template(args),
            "list_node_kinds" => self.tool_list_kinds(arg(args, "search").and_then(Value::as_str).unwrap_or("")),
            "describe_node_kind" => self.tool_describe(arg(args, "kind").and_then(Value::as_str).unwrap_or("")),
            "list_models" => self.tool_list_models(arg(args, "folder").and_then(Value::as_str).unwrap_or("")),
            "get_graph" => now(self.graph_json()),
            "add_node" => self.tool_add_node(args),
            "set_inputs" => {
                let Some(id) = arg(args, "node").and_then(id_of) else {
                    return error("set_inputs needs `node`, a node id");
                };
                match arg(args, "inputs") {
                    Some(Value::Object(m)) => {
                        let r = self.set_inputs(id, m);
                        now(r)
                    }
                    _ => error("set_inputs needs `inputs`, an object of input names and values"),
                }
            }
            "remove_nodes" => self.tool_remove(args),
            "check_graph" => now(json!({ "problems": self.check_json() })),
            "run_graph" => self.tool_run(now_s),
            "view_image" => self.tool_view(args),
            n => error(format!("there is no tool {n}")),
        }
    }

    fn tool_list_templates(&mut self) -> Out {
        let ts: Vec<Value> = self
            .all_templates()
            .iter()
            .map(|t| json!({"family": t.family, "name": t.name, "about": t.about, "details": t.details}))
            .collect();
        now(json!({ "templates": ts }))
    }

    fn tool_load_template(&mut self, args: &[(String, Value)]) -> Out {
        let name = arg(args, "name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let family = arg(args, "family")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let all = self.all_templates();
        let found = all
            .iter()
            .find(|t| t.name.to_lowercase() == name && (family.is_empty() || t.family.to_lowercase() == family))
            .or_else(|| all.iter().find(|t| t.name.to_lowercase() == name));
        let Some(t) = found else {
            return error(format!("there is no template {name:?}; list_templates names them"));
        };
        let text = t.graph.to_string();
        self.load_json(&text);
        now(json!({"loaded": t.name, "graph": self.graph_json()}))
    }

    /// The palette's kinds (generic loaders, not the types they resolve to).
    fn tool_list_kinds(&self, search: &str) -> Out {
        let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
        let kinds: Vec<Value> = self
            .catalog
            .iter()
            .filter(|t| {
                let hay = format!(
                    "{} {} {} {}",
                    t.name,
                    t.title(),
                    t.category.as_deref().unwrap_or(""),
                    t.help.as_deref().unwrap_or("")
                )
                .to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .map(|t| {
                let mut o = json!({
                    "kind": t.name,
                    "title": t.title(),
                    "inputs": t.inputs.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
                    "outputs": t.outputs.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(),
                });
                if !words.is_empty()
                    && let Some(h) = &t.help
                {
                    o["help"] = json!(h);
                }
                o
            })
            .collect();
        now(json!({ "kinds": kinds }))
    }

    /// A kind by its type name or its title.
    fn kind_named(&self, kind: &str) -> Option<&NodeTypeSpec> {
        let k = kind.trim();
        self.cat
            .get(k)
            .or_else(|| self.catalog.iter().find(|t| t.title().eq_ignore_ascii_case(k)))
            .or_else(|| self.catalog.iter().find(|t| t.name.eq_ignore_ascii_case(k)))
    }

    fn tool_describe(&self, kind: &str) -> Out {
        let Some(t) = self.kind_named(kind) else {
            return error(format!("there is no kind of node {kind:?}; list_node_kinds names them"));
        };
        let ports = &self.shared.port_names;
        let mut o = json!({
            "kind": t.name,
            "title": t.title(),
            "inputs": t.inputs.iter().map(|i| input_json(i, ports)).collect::<Vec<_>>(),
            "outputs": t.outputs.iter().enumerate().map(|(k, o)| json!({
                "index": k,
                "name": o.name,
                "type": ports.get(&o.port).cloned().unwrap_or_else(|| o.port.to_string()),
            })).collect::<Vec<_>>(),
        });
        if let Some(h) = &t.help {
            o["help"] = json!(h);
        }
        // a generic node: the types it becomes for each model family (their own inputs, such as Sample's sampler)
        let families: Vec<Value> = self
            .cat
            .values()
            .filter(|r| r.resolves.as_deref() == Some(t.name.as_str()))
            .map(|r| {
                let own: Vec<Value> = r
                    .inputs
                    .iter()
                    .filter(|i| !t.inputs.iter().any(|g| g.name == i.name))
                    .map(|i| input_json(i, ports))
                    .collect();
                json!({"family": r.family, "inputs": own})
            })
            .filter(|f| f["inputs"].as_array().is_some_and(|a| !a.is_empty()))
            .collect();
        if !families.is_empty() {
            o["by_family"] = json!(families);
        }
        now(o)
    }

    fn tool_list_models(&mut self, folder: &str) -> Out {
        let folder = folder.trim().trim_end_matches('/');
        // (the input folder too: the user's pictures, and their sounds and videos)
        let mut known = self.model_folders();
        known.extend(["input", pixelago_protocol::SOUNDS, pixelago_protocol::VIDEOS].map(String::from));
        if !folder.is_empty() && !known.iter().any(|f| f == folder) {
            return error(format!(
                "there is no folder {folder:?}; the folders: {}",
                known.join(", ")
            ));
        }
        let folders: Vec<String> = if folder.is_empty() {
            self.model_folders()
        } else {
            vec![folder.to_string()]
        };
        let mut out = serde_json::Map::new();
        for f in folders {
            let Some(names) = self.shared.files.get(&f) else {
                self.shared.want_files.insert(f.clone());
                out.insert(f, json!("not listed yet: ask again in a moment"));
                continue;
            };
            let files: Vec<Value> = names
                .iter()
                .map(|n| match self.shared.families.get(n) {
                    Some(Ok(fam)) => json!({"file": n, "family": fam}),
                    Some(Err(why)) => json!({"file": n, "unusable": why}),
                    None => json!({ "file": n }),
                })
                .collect();
            out.insert(f, json!(files));
        }
        self.ask_files(false);
        now(Value::Object(out))
    }

    /// The workflow as the engine reads it: each node's kind and inputs, a choice by its name.
    pub(super) fn graph_json(&self) -> Value {
        let g = self.tab().graph.to_graph(&self.cat);
        let mut nodes: Vec<Value> = g
            .nodes
            .iter()
            .map(|n| {
                let mut inputs: Vec<(&String, &Input)> = n.inputs.iter().collect();
                inputs.sort_by_key(|(k, _)| k.as_str());
                let mut o = json!({
                    "id": n.id,
                    "type": n.kind,
                    "inputs": inputs.into_iter().map(|(k, v)| (k.clone(), lit_json(v))).collect::<serde_json::Map<_, _>>(),
                });
                if let Some(e) = self.tab().graph.node(n.id)
                    && e.mode != crate::editor::Mode::Active
                {
                    o["mode"] = json!(format!("{:?}", e.mode).to_lowercase());
                }
                o
            })
            .collect();
        nodes.sort_by_key(|n| n["id"].as_u64());
        json!({ "nodes": nodes })
    }

    fn tool_add_node(&mut self, args: &[(String, Value)]) -> Out {
        let kind = arg(args, "kind").and_then(Value::as_str).unwrap_or("");
        let Some(t) = self.kind_named(kind) else {
            return error(format!("there is no kind of node {kind:?}; list_node_kinds names them"));
        };
        // (a type a generic node resolves to: the generic node, which takes its family from its file)
        let kind = t.resolves.clone().unwrap_or_else(|| t.name.clone());
        let at = self.free_spot(self.tab().canvas.center(), &kind);
        let id = self.tabs[self.cur].graph.add(&kind, at, &self.cat);
        let mut r = json!({ "node": id, "kind": kind });
        if let Some(Value::Object(m)) = arg(args, "inputs") {
            let set = self.set_inputs(id, m);
            if let Some(e) = set.get("errors") {
                r["errors"] = e.clone();
            }
        }
        self.sync_json();
        now(r)
    }

    /// Sets a node's inputs, each checked against its kind: `{"ok": [...]}` and `"errors"` for those refused.
    pub(super) fn set_inputs(&mut self, id: u32, inputs: &serde_json::Map<String, Value>) -> Value {
        let mut ok = Vec::new();
        let mut errors = serde_json::Map::new();
        // the wires and files first: they decide a generic node's family, and so which inputs and choices it has
        // (worked out at once, not next frame, so the values after them find their inputs)
        let decides = |v: &Value| v.is_array() || v.is_null();
        let (first, then): (Vec<_>, Vec<_>) = inputs.iter().partition(|(n, v)| decides(v) || *n == "file");
        for (k, batch) in [first, then].into_iter().enumerate() {
            if k == 1 {
                self.sync_json();
                self.resolving = None;
                self.resolve_nodes();
            }
            for (name, v) in batch {
                match self.set_input(id, name, v) {
                    Ok(()) => ok.push(name.clone()),
                    Err(e) => {
                        errors.insert(name.clone(), json!(e));
                    }
                }
            }
        }
        self.sync_json();
        let mut r = json!({ "node": id, "set": ok });
        if !errors.is_empty() {
            r["errors"] = Value::Object(errors);
        }
        r
    }

    pub(super) fn set_input(&mut self, id: u32, name: &str, v: &Value) -> Result<(), String> {
        let Some(n) = self.tab().graph.node(id) else {
            return Err(format!("there is no node {id}"));
        };
        let kind = n.kind.clone();
        let typed = n.resolved.0.clone().unwrap_or_else(|| kind.clone());
        let Some(spec) = input_of(&self.cat, &typed, name)
            .or_else(|| input_of(&self.cat, &kind, name))
            .cloned()
        else {
            // (a file input named with its folder: a guessed `file` finds where the file goes)
            let names: Vec<String> = self
                .cat
                .get(&typed)
                .or_else(|| self.cat.get(&kind))
                .map(|t| {
                    t.inputs
                        .iter()
                        .map(|i| match &i.ui.folder {
                            Some(f) => format!("{} (a file in {f})", i.name),
                            None => i.name.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let unresolved = n.resolved.0.is_none() && self.cat.values().any(|t| t.resolves.as_deref() == Some(&kind));
            let why = if unresolved {
                format!(
                    "; {kind}'s model family is not known yet, so its family's own inputs are not: wire it first (its model, or what feeds it)"
                )
            } else {
                String::new()
            };
            return Err(format!(
                "{kind} has no input {name}; its inputs: {}{why}",
                names.join(", ")
            ));
        };
        let g = &mut self.tabs[self.cur].graph;
        match &spec.kind {
            InputKind::Wire { port, .. } => {
                if v.is_null() {
                    g.wires.retain(|w| !(w.to.0 == id && w.to.1 == name));
                    return Ok(());
                }
                // (a bare node id: its only output)
                let one_output = |n: u32| {
                    let src = g.node(n)?;
                    let k = src.resolved.0.clone().unwrap_or_else(|| src.kind.clone());
                    let t = self.cat.get(&k).or_else(|| self.cat.get(&src.kind))?;
                    (t.outputs.len() == 1).then_some((n, 0))
                };
                let from = v
                    .as_array()
                    .filter(|a| a.len() == 2)
                    .and_then(|a| Some((id_of(&a[0])?, id_of(&a[1])?)))
                    .or_else(|| v.as_array().is_none().then(|| id_of(v).and_then(one_output)).flatten())
                    .ok_or_else(|| format!("{name} is a wire: [node id, output index]"))?;
                let Some(src) = g.node(from.0) else {
                    return Err(format!("there is no node {}", from.0));
                };
                let src_kind = src.resolved.0.clone().unwrap_or_else(|| src.kind.clone());
                let outs = self
                    .cat
                    .get(&src_kind)
                    .or_else(|| self.cat.get(&src.kind))
                    .map(|t| t.outputs.clone())
                    .unwrap_or_default();
                let Some(out) = outs.get(from.1 as usize) else {
                    return Err(format!("node {} ({}) has {} outputs", from.0, src.kind, outs.len()));
                };
                if !self.shared.fits(out.port, *port) {
                    let p = |k: u32| self.shared.port_names.get(&k).cloned().unwrap_or_else(|| k.to_string());
                    return Err(format!(
                        "output {} of node {} gives a {}, and {name} takes a {}",
                        from.1,
                        from.0,
                        p(out.port),
                        p(*port)
                    ));
                }
                self.tabs[self.cur].graph.connect(from, (id, name.to_string()));
                Ok(())
            }
            InputKind::Num { lo, hi } => {
                let x = v
                    .as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                    .ok_or_else(|| format!("{name} is a number"))?;
                let k = x.round() as i64;
                if k < *lo || k > *hi {
                    return Err(format!("{name} must be from {lo} to {hi}"));
                }
                set_lit(g, id, name, Input::Num(k));
                Ok(())
            }
            InputKind::Enum { n } => {
                let lit = match v {
                    Value::String(s) => match choice_index(&self.cat, &typed, name, &Input::Text(s.clone())) {
                        Input::Num(k) => Input::Num(k),
                        _ => {
                            return Err(format!("{name} is one of: {}", spec.ui.choices.join(", ")));
                        }
                    },
                    v => match v.as_i64() {
                        Some(k) if k >= 0 && k < *n as i64 => Input::Num(k),
                        _ => return Err(format!("{name} is one of: {}", spec.ui.choices.join(", "))),
                    },
                };
                set_lit(&mut self.tabs[self.cur].graph, id, name, lit);
                Ok(())
            }
            InputKind::Unknown => Err(format!("{kind}'s input {name} is of a kind this app cannot set")),
            InputKind::Text => {
                let s = match v {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    v => v.to_string(),
                };
                // a file: as the folder lists it (a bare file name is found in its folder)
                let s = match &spec.ui.folder {
                    Some(f) if !pixelago_protocol::in_input(f) && !s.is_empty() => match self.shared.files.get(f) {
                        Some(names) => names
                            .iter()
                            .find(|n| **n == s || n.rsplit('/').next() == Some(s.as_str()))
                            .cloned()
                            .ok_or_else(|| format!("there is no {s:?} in {f}; list_models names the files there"))?,
                        None => s,
                    },
                    _ => s,
                };
                set_lit(&mut self.tabs[self.cur].graph, id, name, Input::Text(s));
                Ok(())
            }
        }
    }

    fn tool_remove(&mut self, args: &[(String, Value)]) -> Out {
        let ids: Vec<u32> = arg(args, "nodes")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(id_of).collect())
            .unwrap_or_default();
        let missing: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|i| self.tab().graph.node(*i).is_none())
            .collect();
        if ids.is_empty() {
            return error("remove_nodes needs `nodes`, a list of node ids");
        }
        if !missing.is_empty() {
            return error(format!("there are no nodes {missing:?}"));
        }
        self.agent.confirm = Some(ids);
        Out::Later
    }

    /// The check's problems, and the model files the workflow names that are not on disk.
    pub(super) fn check_json(&mut self) -> Vec<Value> {
        let mut out: Vec<Value> = self
            .check_now()
            .iter()
            .map(|p: &Problem| {
                let kind = p.node.and_then(|n| self.tab().graph.node(n)).map(|n| n.kind.clone());
                let mut o = json!({ "problem": p.message });
                if let Some(n) = p.node {
                    o["node"] = json!(n);
                }
                if let Some(k) = kind {
                    o["kind"] = json!(k);
                }
                if let Some(i) = &p.input {
                    o["input"] = json!(i);
                    // a file input: the files it can name (so a missing one can be chosen without asking)
                    let folder = p
                        .node
                        .and_then(|n| self.tab().graph.node(n))
                        .and_then(|n| {
                            let typed = n.resolved.0.clone().unwrap_or_else(|| n.kind.clone());
                            input_of(&self.cat, &typed, i).or_else(|| input_of(&self.cat, &n.kind, i))
                        })
                        .and_then(|spec| spec.ui.folder.clone());
                    if let Some(names) = folder.as_ref().and_then(|f| self.shared.files.get(f)) {
                        o["files"] = json!(names.iter().take(40).collect::<Vec<_>>());
                    }
                }
                o
            })
            .collect();
        for r in self.missing_models() {
            out.push(json!({
                "node": r.node,
                "input": r.input,
                "problem": format!("the model file {} is not on disk", r.file),
            }));
        }
        out
    }

    fn tool_run(&mut self, now_s: f64) -> Out {
        if !self.connected {
            return error("the engine is not connected");
        }
        let missing = self.missing_models();
        if !missing.is_empty() {
            let files: Vec<String> = missing.iter().map(|r| r.file.clone()).collect();
            self.need_models(missing, now_s);
            return error(format!(
                "these model files are not on disk: {}. The user has been shown the window that fetches them.",
                files.join(", ")
            ));
        }
        match self.submit_run(now_s) {
            Some(sent) => {
                self.agent.run = Some(super::RunWatch::new(sent));
                Out::Later
            }
            None => error("the engine is not connected"),
        }
    }

    fn tool_view(&mut self, args: &[(String, Value)]) -> Out {
        // (only a picture this conversation's runs made: not any file of the user's)
        if let Some(file) = arg(args, "file").and_then(Value::as_str) {
            let file = file.trim().trim_start_matches("output/");
            return match self.agent.made.iter().find(|f| f.as_str() == file) {
                Some(f) => Out::Now(json!({ "file": f }).to_string(), vec![format!("output/{f}")]),
                None => error(format!(
                    "no run in this conversation made {file:?}; the pictures they made: {:?}",
                    self.agent.made
                )),
            };
        }
        let Some(id) = arg(args, "node").and_then(id_of) else {
            return error("view_image needs `node` (a node id) or `file` (a picture a run made)");
        };
        match self.agent.pictures.get(&id) {
            Some(file) => Out::Now(
                json!({"node": id, "file": file}).to_string(),
                vec![format!("output/{file}")],
            ),
            None => error(format!(
                "node {id} made no picture in the last run_graph; the nodes that did: {:?}",
                self.agent.pictures.keys().collect::<Vec<_>>()
            )),
        }
    }
}

fn set_lit(g: &mut crate::editor::EGraph, id: u32, name: &str, v: Input) {
    // (a value replaces a wire into the same input, as the canvas does: a field again if it was shown as a socket)
    if g.wires.iter().any(|w| w.to.0 == id && w.to.1 == name) {
        g.set_socket(id, name, false);
    }
    if let Some(n) = g.node_mut(id) {
        n.lits.insert(name.to_string(), v);
    }
}
