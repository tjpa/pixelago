//! Problems while editing (V5): once the graph has stood still for a moment, the graph Run would send (bypass and mute
//! resolved) is checked by the graph core's check (the engine's own core, pixelago_protocol::graph_core, called here
//! directly), and its problems are marked on the nodes as the engine would mark them after Run. A request the same as
//! the last checked one (a node only moved) is not checked again. Run is not held back: the engine stays the judge.
//!
//! Cache marks (protocol 6): the request carries the engine's cache keys as it last shared them (`watch_cache`), and
//! the core's `reuse` names the nodes the planner would take from the cache (law reuse_agrees), marked "cached" as the
//! engine marks them once a run is accepted. Once the graph is edited after a run, the run's marks give way to these.

use pixelago_protocol::graph_core::{Answer, Marks, Request, check, check_problems, marks_request, reuse};
use pixelago_protocol::{CacheKeys, Problem};

use super::App;

/// Seconds the graph must stand still before it is checked.
const SETTLE: f64 = 0.25;

#[derive(Default)]
pub struct Live {
    /// the last request checked, with the problems reading the graph found (which a request does not carry: a file
    /// chosen on a loader changes those, not the request), and the graph it was made from
    sent: Option<(Request, Vec<Problem>)>,
    graph: Option<pixelago_protocol::Graph>,
    /// the change of the graph last looked at (the history's time of its last change)
    looked: Option<f64>,
    /// the problems the check found, and whether it has looked at the shown graph
    pub problems: Vec<Problem>,
    pub checked: bool,
    /// the engine's cache as it last told it, and the nodes the check found a run would reuse from it
    pub cache: CacheKeys,
    pub reused: Vec<u32>,
}

impl App {
    /// Another tab is shown: its graph is looked at afresh.
    pub(super) fn live_forget(&mut self) {
        self.live.looked = None;
        self.live.sent = None;
        self.live.graph = None;
        self.live.checked = false;
    }

    /// This window's running job is the shown tab's.
    fn running_here(&self) -> bool {
        self.job_tab(self.runs.current) == Some(self.here())
    }

    /// Something the check reads changed outside the graph (the files' families): the graph is checked again.
    pub(super) fn live_again(&mut self) {
        self.live.looked = None;
        self.live.sent = None;
    }

    /// The engine's cache changed (a run ended, anyone's): the graph is checked again against it.
    pub(super) fn on_cache(&mut self, cache: CacheKeys) {
        self.live.cache = cache;
        self.live.looked = None;
        self.live.sent = None;
    }

    /// Once a frame: a check of the graph once it has settled.
    pub(super) fn live_frame(&mut self, ctx: &egui::Context, now: f64) {
        if self.test.marks == 3 {
            self.test.marks = 4;
            self.run(ctx.input(|i| i.time));
        }
        if self.engine_catalog.is_empty() || self.live.looked == Some(self.history_changed()) {
            return;
        }
        let still = now - self.history_changed();
        if still < SETTLE || ctx.input(|i| i.pointer.any_down()) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((SETTLE - still).max(0.05)));
            return;
        }
        self.live.looked = Some(self.history_changed());
        // an empty canvas (a new workflow) has nothing wrong with it yet
        if self.tab().graph.nodes.is_empty() {
            self.live.problems.clear();
            self.live.reused.clear();
            self.live.checked = true;
            self.show_live();
            return;
        }
        let (g, _) = self.tab().graph.to_run(&self.cat, &self.shared.outer);
        // each loader resolved by its file's family, as the engine resolves it (what the engine said of each file)
        let families = &self.shared.families;
        let (g, resolved) =
            pixelago_protocol::graph_core::resolve(&self.engine_catalog, &g, &|_, file| families.get(file).cloned());
        let (req, mut read) = marks_request(&self.engine_catalog, &g, &self.live.cache);
        read.splice(0..0, resolved);
        // (texts naming no variable: with the problems read from the graph, so they count only on nodes that run)
        read.extend(self.tab().graph.var_problems(&self.shared.outer));
        let Some(req) = req else {
            self.live.problems = read;
            self.live.reused.clear();
            self.live.checked = true;
            self.show_live();
            self.compare_step(ctx);
            return;
        };
        if self.live.sent.as_ref().is_some_and(|(r, p)| *r == req && *p == read) {
            return;
        }
        let read_then = read.clone();
        let m = Marks {
            answer: Answer::Errors(check(&req)),
            reused: reuse(&req),
        };
        self.live.problems = check_problems(&self.engine_catalog, &g, &req, read, &m.answer);
        self.live.sent = Some((req, read_then));
        self.live.reused = m.reused_ids(&g);
        self.live.graph = Some(g);
        self.live.checked = true;
        self.show_live();
        self.compare_step(ctx);
    }

    /// The check's problems for the graph as it is now (as `live_frame` finds them, without waiting for it to stand
    /// still).
    pub(super) fn check_now(&self) -> Vec<Problem> {
        if self.engine_catalog.is_empty() || self.tab().graph.nodes.is_empty() {
            return Vec::new();
        }
        let (g, _) = self.tab().graph.to_run(&self.cat, &self.shared.outer);
        let families = &self.shared.families;
        let (g, resolved) =
            pixelago_protocol::graph_core::resolve(&self.engine_catalog, &g, &|_, file| families.get(file).cloned());
        let (req, mut read) = marks_request(&self.engine_catalog, &g, &self.live.cache);
        read.splice(0..0, resolved);
        // (texts naming no variable: with the problems read from the graph, so they count only on nodes that run)
        read.extend(self.tab().graph.var_problems(&self.shared.outer));
        let Some(req) = req else { return read };
        let answer = Answer::Errors(check(&req));
        check_problems(&self.engine_catalog, &g, &req, read, &answer)
    }

    /// (test switch PIXELAGO_COMPARE) The check has answered: print its problems, then let the engine judge the graph.
    fn compare_step(&mut self, ctx: &egui::Context) {
        if !self.test.compare || !self.connected {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        println!(
            "check: {}",
            serde_json::to_string(&self.live.problems).unwrap_or_default()
        );
        if self.live.problems.is_empty() {
            #[cfg(not(target_arch = "wasm32"))]
            println!("engine: not asked (a valid graph would run)");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.run(ctx.input(|i| i.time));
        }
    }

    /// (test switch PIXELAGO_MARKS) A job ended: after the first, Save image's prefix changes; after the second, the
    /// app closes.
    pub(super) fn marks_step(&mut self, ctx: &egui::Context) {
        if self.test.marks == 1 && self.runs.mine.is_empty() {
            let saves: Vec<u32> = self
                .tab()
                .graph
                .nodes
                .iter()
                .filter(|n| n.kind == "SaveImage")
                .map(|n| n.id)
                .collect();
            for id in saves {
                if let Some(n) = self.tab_mut().graph.node_mut(id) {
                    n.lits.insert(
                        "filename_prefix".into(),
                        pixelago_protocol::Input::Text("marks-test".into()),
                    );
                }
            }
            self.sync_json();
            self.test.marks = 2;
        } else if self.test.marks == 5 && self.runs.mine.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The check's problems, marked on the canvas (they replace those marked before), and the nodes a run would reuse.
    /// The last run's marks stay until the graph is edited after it ended; then they describe another graph, and give
    /// way to what the next run would do.
    pub(super) fn show_live(&mut self) {
        // (the check is about the shown tab's graph, not one whose state is lent for a job's message)
        if !self.live.checked || self.wfs.lent() {
            return;
        }
        // while this window's job runs, its own marks say what reuses
        let edited = self.live.graph.as_ref().is_some_and(|g| {
            g.nodes
                .iter()
                .any(|n| n.inputs.get("filename_prefix") == Some(&pixelago_protocol::Input::Text("marks-test".into())))
        });
        if self.test.marks == 2 && edited && self.runs.current.is_none() {
            #[cfg(not(target_arch = "wasm32"))]
            println!("marked cached: {:?}", self.live.reused);
            self.test.marks = 3;
        }
        let running = self.running_here();
        self.tab_mut().canvas.cached = if !running {
            self.live.reused.iter().copied().collect()
        } else {
            Default::default()
        };
        if !running && self.history_changed() > self.tab().ended && !self.tab().canvas.status.is_empty() {
            let t = self.tab_mut();
            t.canvas.status.clear();
            t.canvas.progress.clear();
            t.canvas.times.clear();
        }
        self.tab_mut().canvas.problems.clear();
        self.tab_mut().canvas.graph_problems.clear();
        for p in &self.live.problems {
            match p.node {
                Some(n) => self.tabs[self.cur]
                    .canvas
                    .problems
                    .entry(n)
                    .or_default()
                    .push((p.input.clone(), p.message.clone())),
                None => self.tabs[self.cur].canvas.graph_problems.push(p.message.clone()),
            }
        }
    }
}
