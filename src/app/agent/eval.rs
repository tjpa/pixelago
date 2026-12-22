//! The assistant's test set, run in the app (native): PIXELAGO_AGENT_EVAL=<tasks.json> runs each task (a starting
//! workflow, the person's messages in turn) through the assistant as a person would use it, against the engine it is
//! connected to, answers its requests to remove nodes as the task says, then checks what it did; PIXELAGO_AGENT_REPORT
//! (else agent-report.json) gets each task's checks, its calls and their results, the time it took and the whole
//! conversation; then the app closes. PIXELAGO_AGENT_ONLY=<name,name> runs only those tasks, PIXELAGO_AGENT_REPEAT=<n>
//! the set n times (the model samples: a task's pass rate over runs), PIXELAGO_AGENT_MODEL=<part of a name> picks the
//! language model.
//!
//! The task set's form is described in its own `about`.

use serde_json::{Value, json};

use super::Agent;
use crate::app::App;

/// Seconds a task may take before it is stopped.
const TASK_S: f64 = 900.0;

enum Step {
    /// for the engine: connected, its catalog and its files listed
    Wait,
    Start,
    /// frames left for the app to fill in the loaded workflow (its defaults) before it is recorded as it started
    Settle(u32),
    Send,
    Busy,
}

pub struct Eval {
    tasks: Vec<Value>,
    k: usize,
    step: Step,
    out: String,
    results: Vec<Value>,
    start_graph: Value,
    msg: usize,
    started: f64,
    timed_out: bool,
}

impl Eval {
    pub fn from_env() -> Option<Eval> {
        let path = std::env::var("PIXELAGO_AGENT_EVAL").ok()?;
        let v: Value = match std::fs::read_to_string(&path).map(|t| serde_json::from_str(&t)) {
            Ok(Ok(v)) => v,
            e => {
                eprintln!("agent eval: {path}: {e:?}");
                std::process::exit(2);
            }
        };
        let only: Option<Vec<String>> = std::env::var("PIXELAGO_AGENT_ONLY")
            .ok()
            .map(|s| s.split(',').map(|x| x.trim().to_string()).collect());
        let set: Vec<Value> = v["tasks"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|t| only.as_ref().is_none_or(|o| o.iter().any(|n| t["name"] == n.as_str())))
            .collect();
        // (each round the whole set, so a task's runs are apart)
        let rounds: usize = std::env::var("PIXELAGO_AGENT_REPEAT")
            .ok()
            .and_then(|r| r.parse().ok())
            .unwrap_or(1);
        let tasks = (0..rounds.max(1)).flat_map(|_| set.iter().cloned()).collect();
        Some(Eval {
            tasks,
            k: 0,
            step: Step::Wait,
            out: std::env::var("PIXELAGO_AGENT_REPORT").unwrap_or_else(|_| "agent-report.json".into()),
            results: Vec::new(),
            start_graph: Value::Null,
            msg: 0,
            started: 0.0,
            timed_out: false,
        })
    }
}

/// Whether a node's input matches a check's matcher. An object's conditions must all hold: `contains` (text),
/// `lt` / `gt` (a number), `from` (a wire from a node of that type, or of one of those types) and `with` (the wired
/// node's own inputs match these).
fn input_matches(v: Option<&Value>, m: &Value, nodes: &[Value]) -> bool {
    let Some(v) = v else { return false };
    match m {
        Value::Object(o)
            if ["contains", "lt", "gt", "from", "with"]
                .iter()
                .any(|k| o.contains_key(*k)) =>
        {
            o.iter().all(|(k, c)| match k.as_str() {
                "contains" => {
                    let want = c.as_str().unwrap_or("").to_lowercase();
                    v.as_str().is_some_and(|s| s.to_lowercase().contains(&want))
                }
                "lt" => v.as_f64().zip(c.as_f64()).is_some_and(|(a, b)| a < b),
                "gt" => v.as_f64().zip(c.as_f64()).is_some_and(|(a, b)| a > b),
                "from" | "with" => {
                    let src = v
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(Value::as_u64)
                        .and_then(|id| nodes.iter().find(|n| n["id"].as_u64() == Some(id)));
                    let Some(src) = src else { return false };
                    if k == "with" {
                        return node_matches(src, &json!({ "inputs": c }), nodes);
                    }
                    let types: Vec<&str> = match c {
                        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                        t => t.as_str().into_iter().collect(),
                    };
                    src["type"].as_str().is_some_and(|t| types.contains(&t))
                }
                _ => false,
            })
        }
        Value::String(s) => v.as_str().is_some_and(|x| x.eq_ignore_ascii_case(s)),
        m => v == m,
    }
}

fn node_matches(n: &Value, spec: &Value, nodes: &[Value]) -> bool {
    // (a type, or a list of types any of which will do)
    let typed = match spec.get("type") {
        None => true,
        Some(Value::Array(ts)) => ts.contains(&n["type"]),
        Some(t) => n["type"] == *t,
    };
    if !typed {
        return false;
    }
    spec.get("inputs")
        .and_then(Value::as_object)
        .is_none_or(|ins| ins.iter().all(|(k, m)| input_matches(n["inputs"].get(k), m, nodes)))
}

impl App {
    /// A frame of the test set's run.
    pub(in crate::app) fn agent_eval_frame(&mut self, ctx: &egui::Context, now: f64) {
        // (out of the app while it works on it; put back unless the set is done)
        let Some(mut e) = self.test.eval.take() else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if self.agent_eval_step(&mut e, ctx, now) {
            self.test.eval = Some(e);
        }
    }

    /// A step of the run; false once the report is written.
    fn agent_eval_step(&mut self, e: &mut Eval, ctx: &egui::Context, now: f64) -> bool {
        match e.step {
            Step::Wait => {
                let mut folders = self.model_folders();
                folders.push("input".into());
                let listed = folders.iter().all(|f| self.shared.files.contains_key(f));
                if self.connected && !listed {
                    self.shared.want_files.extend(folders);
                    self.ask_files(false);
                }
                if self.connected && !self.engine_catalog.is_empty() && listed && self.chat_model().is_some() {
                    println!(
                        "agent eval: {} tasks with {}",
                        e.tasks.len(),
                        self.chat_model().unwrap_or_default()
                    );
                    e.step = Step::Start;
                }
            }
            Step::Start => {
                if e.k >= e.tasks.len() {
                    self.agent_eval_write(e, ctx);
                    return false;
                }
                let task = e.tasks[e.k].clone();
                self.open_tab();
                let start = &task["start"];
                if let Some(t) = start["template"].as_array() {
                    let (fam, name) = (t[0].as_str().unwrap_or(""), t[1].as_str().unwrap_or(""));
                    match self
                        .all_templates()
                        .into_iter()
                        .find(|x| x.family == fam && x.name == name)
                    {
                        Some(t) => self.load_json(&t.graph.to_string()),
                        None => println!("agent eval: no template {fam} / {name}"),
                    }
                }
                for w in start["unwire"].as_array().into_iter().flatten() {
                    let (id, input) = (w[0].as_u64().unwrap_or(0) as u32, w[1].as_str().unwrap_or(""));
                    self.tab_mut()
                        .graph
                        .wires
                        .retain(|x| !(x.to.0 == id && x.to.1 == input));
                }
                for (id, ins) in start["set"].as_object().into_iter().flatten() {
                    for (k, v) in ins.as_object().into_iter().flatten() {
                        if let Err(err) = self.set_input(id.parse().unwrap_or(0), k, v) {
                            println!("agent eval: start: node {id}, {k}: {err}");
                        }
                    }
                }
                self.sync_json();
                self.agent = Agent::default();
                self.agent.tab = Some(self.here());
                e.step = Step::Settle(5);
            }
            Step::Settle(n) if n > 0 => e.step = Step::Settle(n - 1),
            Step::Settle(_) => {
                e.start_graph = self.graph_json();
                e.msg = 0;
                e.started = now;
                e.timed_out = false;
                e.step = Step::Send;
            }
            Step::Send => {
                let ask = e.tasks[e.k]["ask"][e.msg].as_str().unwrap_or("").to_string();
                e.msg += 1;
                e.step = Step::Busy;
                self.agent.draft = ask;
                self.agent_send(now);
            }
            Step::Busy => {
                let task = &e.tasks[e.k];
                let confirm = task["confirm"].as_bool().unwrap_or(true);
                let more = e.msg < task["ask"].as_array().map_or(0, Vec::len);
                if now - e.started > TASK_S && !e.timed_out {
                    e.timed_out = true;
                    self.agent_stop(now);
                    return true;
                }
                if self.agent.confirm.is_some() {
                    self.agent_confirm(confirm, now);
                    return true;
                }
                if self.agent.busy() {
                    return true;
                }
                if more && !e.timed_out {
                    e.step = Step::Send;
                    return true;
                }
                let r = self.agent_eval_score(e, now);
                println!(
                    "agent eval: {} {}: {}/{} checks, {:.0} s",
                    if r["pass"] == true { "PASS" } else { "FAIL" },
                    r["name"].as_str().unwrap_or(""),
                    r["checks"]
                        .as_array()
                        .map_or(0, |c| c.iter().filter(|c| c["ok"] == true).count()),
                    r["checks"].as_array().map_or(0, Vec::len),
                    r["seconds"].as_f64().unwrap_or(0.0)
                );
                e.results.push(r);
                // (the task's tab closed: its pictures' textures go with it)
                let here = self.here();
                self.agent = Agent::default();
                self.close_tab(here);
                e.k += 1;
                e.step = Step::Start;
            }
        }
        true
    }

    /// What the assistant did in the task just run, against its checks.
    fn agent_eval_score(&mut self, e: &Eval, now: f64) -> Value {
        let task = e.tasks[e.k].clone();
        let (start_graph, seconds, timed_out) = (e.start_graph.clone(), now - e.started, e.timed_out);
        let graph = self.graph_json();
        let problems = self.check_json();
        let nodes: Vec<Value> = graph["nodes"].as_array().cloned().unwrap_or_default();
        // each call with its result (the tool turns after an answer, in its calls' order)
        let mut calls: Vec<(String, Value, String)> = Vec::new();
        let msgs = &self.agent.msgs;
        let mut i = 0;
        while i < msgs.len() {
            let m = &msgs[i];
            i += 1;
            if m.role != "assistant" {
                continue;
            }
            for c in &m.calls {
                let result = match msgs.get(i) {
                    Some(t) if t.role == "tool" => {
                        i += 1;
                        t.content.clone()
                    }
                    _ => String::new(),
                };
                let args: serde_json::Map<String, Value> = c.arguments.iter().cloned().collect();
                calls.push((c.name.clone(), Value::Object(args), result));
            }
        }
        let answer = msgs
            .iter()
            .rev()
            .find(|m| m.role == "assistant")
            .map(|m| m.content.clone())
            .unwrap_or_default();
        let count = |name: &str| calls.iter().filter(|c| c.0 == name).count();
        let checks: Vec<Value> = task["expect"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|c| {
                let ok = if let Some(s) = c.get("has") {
                    nodes.iter().any(|n| node_matches(n, s, &nodes))
                } else if let Some(s) = c.get("lacks") {
                    !nodes.iter().any(|n| node_matches(n, s, &nodes))
                } else if let Some(t) = c.get("called").and_then(Value::as_str) {
                    count(t) >= c["at_least"].as_u64().unwrap_or(1) as usize
                } else if let Some(t) = c.get("not_called").and_then(Value::as_str) {
                    count(t) == 0
                } else if let Some(o) = c.get("run").and_then(Value::as_str) {
                    calls
                        .iter()
                        .rev()
                        .find(|c| c.0 == "run_graph")
                        .and_then(|c| serde_json::from_str::<Value>(&c.2).ok())
                        .is_some_and(|r| r["outcome"] == o)
                } else if let Some(s) = c.get("count") {
                    let n = nodes.iter().filter(|n| node_matches(n, s, &nodes)).count() as u64;
                    c.get("n").and_then(Value::as_u64).is_none_or(|k| n == k)
                        && c.get("at_least").and_then(Value::as_u64).is_none_or(|k| n >= k)
                } else if let Some(n) = c.get("problems").and_then(Value::as_u64) {
                    problems.len() as u64 == n
                } else if c.get("asked").is_some() {
                    answer.contains('?')
                } else if let Some(ws) = c.get("answer_has").and_then(Value::as_array) {
                    let a = answer.to_lowercase();
                    ws.iter()
                        .filter_map(Value::as_str)
                        .any(|w| a.contains(&w.to_lowercase()))
                } else if c.get("unchanged").is_some() {
                    graph == start_graph
                } else {
                    false
                };
                json!({"check": c, "ok": ok})
            })
            .collect();
        let pass = !timed_out && checks.iter().all(|c| c["ok"] == true);
        let tool_errors = calls
            .iter()
            .filter(|c| {
                serde_json::from_str::<Value>(&c.2).is_ok_and(|r| r.get("error").is_some() || r.get("errors").is_some())
            })
            .count();
        json!({
            "name": task["name"],
            "pass": pass,
            "timed_out": timed_out,
            "seconds": (seconds * 10.0).round() / 10.0,
            "model_turns": msgs.iter().filter(|m| m.role == "assistant").count(),
            "tool_errors": tool_errors,
            "checks": checks,
            "calls": calls.iter().map(|(n, a, r)| {
                let r = if r.chars().count() > 600 { format!("{}…", r.chars().take(600).collect::<String>()) } else { r.clone() };
                json!({"name": n, "arguments": a, "result": r})
            }).collect::<Vec<_>>(),
            "problems": problems,
            "answer": answer,
            "graph": graph,
            "start_graph": start_graph,
            "messages": self.agent.msgs,
        })
    }

    /// The report, then the app closes.
    fn agent_eval_write(&mut self, e: &mut Eval, ctx: &egui::Context) {
        let passed = e.results.iter().filter(|r| r["pass"] == true).count();
        let checks: Vec<&Value> = e
            .results
            .iter()
            .flat_map(|r| r["checks"].as_array().into_iter().flatten())
            .collect();
        let (n_checks, checks_ok) = (checks.len(), checks.iter().filter(|c| c["ok"] == true).count());
        // each task's runs: how many passed, and their mean time and model turns
        let mut by_task = serde_json::Map::new();
        for r in &e.results {
            let name = r["name"].as_str().unwrap_or("").to_string();
            let t = by_task
                .entry(name)
                .or_insert_with(|| json!({"runs": 0, "passed": 0, "seconds": 0.0, "model_turns": 0}));
            t["runs"] = json!(t["runs"].as_u64().unwrap_or(0) + 1);
            t["passed"] = json!(t["passed"].as_u64().unwrap_or(0) + (r["pass"] == true) as u64);
            t["seconds"] = json!(t["seconds"].as_f64().unwrap_or(0.0) + r["seconds"].as_f64().unwrap_or(0.0));
            t["model_turns"] = json!(t["model_turns"].as_u64().unwrap_or(0) + r["model_turns"].as_u64().unwrap_or(0));
        }
        for t in by_task.values_mut() {
            let n = t["runs"].as_f64().unwrap_or(1.0).max(1.0);
            t["seconds"] = json!((t["seconds"].as_f64().unwrap_or(0.0) / n * 10.0).round() / 10.0);
            t["model_turns"] = json!((t["model_turns"].as_f64().unwrap_or(0.0) / n * 10.0).round() / 10.0);
        }
        let report = json!({
            "model": self.chat_model(),
            "by_task": by_task,
            "tasks": e.results.len(),
            "passed": passed,
            "checks": n_checks,
            "checks_passed": checks_ok,
            "seconds": e.results.iter().filter_map(|r| r["seconds"].as_f64()).sum::<f64>().round(),
            "tool_errors": e.results.iter().filter_map(|r| r["tool_errors"].as_u64()).sum::<u64>(),
            "results": std::mem::take(&mut e.results),
        });
        match std::fs::write(&e.out, serde_json::to_string_pretty(&report).unwrap_or_default()) {
            Ok(()) => println!(
                "agent eval: {passed}/{} tasks passed, {checks_ok}/{} checks; report in {}",
                report["tasks"], n_checks, e.out
            ),
            Err(err) => eprintln!("agent eval: {}: {err}", e.out),
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matchers() {
        let nodes = vec![
            json!({"id": 1, "type": "LoadVAE", "inputs": {"file": "flux2-vae.safetensors"}}),
            json!({"id": 2, "type": "Decode", "inputs": {"vae": [1, 0], "denoise": 40}}),
        ];
        let d = &nodes[1];
        assert!(node_matches(
            d,
            &json!({"type": "Decode", "inputs": {"vae": {"from": "LoadVAE"}}}),
            &nodes
        ));
        assert!(node_matches(
            d,
            &json!({"inputs": {"vae": {"from": ["X", "LoadVAE"]}}}),
            &nodes
        ));
        assert!(!node_matches(d, &json!({"inputs": {"vae": {"from": "Lora"}}}), &nodes));
        assert!(node_matches(d, &json!({"inputs": {"denoise": {"lt": 60}}}), &nodes));
        assert!(!node_matches(d, &json!({"inputs": {"denoise": {"gt": 60}}}), &nodes));
        assert!(!node_matches(d, &json!({"inputs": {"missing": 1}}), &nodes));
        assert!(node_matches(
            &nodes[0],
            &json!({"inputs": {"file": {"contains": "VAE"}}}),
            &nodes
        ));
        assert!(node_matches(
            &nodes[0],
            &json!({"inputs": {"file": "FLUX2-VAE.safetensors"}}),
            &nodes
        ));
        assert!(!node_matches(&nodes[0], &json!({"type": "Decode"}), &nodes));
        assert!(node_matches(&nodes[0], &json!({"type": ["Decode", "LoadVAE"]}), &nodes));
        // conditions together, and the wired node's own inputs
        assert!(node_matches(
            d,
            &json!({"inputs": {"denoise": {"gt": 30, "lt": 60}}}),
            &nodes
        ));
        assert!(!node_matches(
            d,
            &json!({"inputs": {"denoise": {"gt": 45, "lt": 60}}}),
            &nodes
        ));
        let with = |f: &str| json!({"inputs": {"vae": {"from": "LoadVAE", "with": {"file": {"contains": f}}}}});
        assert!(node_matches(d, &with("flux2"), &nodes));
        assert!(!node_matches(d, &with("sdxl"), &nodes));
    }
}
