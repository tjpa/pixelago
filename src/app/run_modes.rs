//! How Run runs, kept by each tab: Once (Run queues the count's runs), Live (a run whenever what the engine would be
//! sent changes, once the graph has stood still a moment) and Repeat (the next run as soon as the tab's last one
//! ends, until stopped or the count is done). Only the shown tab's mode runs: a tab in the background waits.
//!
//! - Live looks only at the graph as the engine would be sent it, so moving a node, a note or a colour runs nothing.
//!   A change replaces the tab's runs still waiting (and, if Preferences say so, stops its running one), so runs
//!   never pile up behind an edit. It waits while the graph has problems or lacks model files.
//! - Repeat needs something to change between runs (a seed set to change, a text's choices, a sequence): with
//!   nothing, it cannot be chosen. A failed or rejected run ends it.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};

use pixelago_protocol::ClientMsg;

use super::App;

/// Seconds the graph must stand still before Live runs it.
const LIVE_SETTLE: f64 = 0.4;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum RunMode {
    #[default]
    Once,
    Live,
    Repeat,
}

impl RunMode {
    pub const ALL: [RunMode; 3] = [RunMode::Once, RunMode::Repeat, RunMode::Live];

    pub fn name(self) -> &'static str {
        match self {
            RunMode::Once => "Once",
            RunMode::Live => "Live",
            RunMode::Repeat => "Repeat",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            RunMode::Once => "Run queues the count's runs",
            RunMode::Live => "Runs after each edit",
            RunMode::Repeat => "Runs back to back until stopped",
        }
    }
}

/// A tab's run mode and where it is.
#[derive(Default)]
pub struct ModeState {
    pub mode: RunMode,
    /// (Live) the graph as last sent, by its hash
    pub sent: Option<u64>,
    /// (Live) why it waits, as last said (so it is said once)
    said: Option<&'static str>,
    /// (Repeat) the runs left; None, until stopped
    pub left: Option<u32>,
    /// (Repeat) the runs made
    pub made: u32,
}

impl ModeState {
    /// A run of the tab failed or was rejected: Repeat ends.
    pub fn failed(&mut self) {
        if self.mode == RunMode::Repeat {
            self.mode = RunMode::Once;
        }
    }
}

/// A graph's hash, the same for the same graph however it was built: its maps (hash maps, whose order changes from one
/// to the next) written out with their keys in order.
pub fn graph_hash(g: &pixelago_protocol::Graph) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // (serde_json's own map keeps its keys in order)
    serde_json::to_value(g).unwrap_or_default().to_string().hash(&mut h);
    h.finish()
}

impl App {
    /// The graph as the engine would be sent it now, by its hash; but for the date and time, which would change it with
    /// every second and have Live run without end.
    pub(super) fn engine_hash(&self) -> u64 {
        self.engine_hash_of(&self.tab().graph, &self.outer_now().without_time())
    }

    /// Whether the shown tab has a run sent that the engine has not yet numbered.
    fn tab_unnumbered(&self) -> bool {
        let here = self.here();
        self.wfs.unnumbered.values().any(|t| *t == here)
    }

    /// Whether the shown tab has a job not ended (queued, waiting or running).
    fn tab_busy(&self) -> bool {
        let here = self.here();
        self.wfs
            .jobs
            .values()
            .chain(self.wfs.unnumbered.values())
            .any(|t| *t == here)
    }

    /// Whether a run would change something for the next: a seed set to change, a text's choices, a sequence.
    pub(super) fn runs_vary(&self) -> bool {
        let outer = self.outer_now();
        let (g, _) = self.tab().graph.to_run(&self.cat, &outer);
        let ran: BTreeSet<u32> = g.nodes.iter().map(|n| n.id).collect();
        let mut trial = self.tab().graph.clone();
        // (a counter, not a random draw: Random still moves the seed)
        let mut k = 0u64;
        let mut next = || {
            k += 1;
            k
        };
        let before = self.engine_hash_of(&trial, &outer);
        trial.step_seeds(&self.cat, &ran, &mut next, &outer);
        trial.after_run(&self.cat, &ran, &mut next, &outer, true);
        self.engine_hash_of(&trial, &outer) != before || !self.tab().graph.outer_sequences(&ran, &outer).is_empty()
    }

    fn engine_hash_of(&self, g: &crate::editor::EGraph, outer: &crate::editor::vars::Outer) -> u64 {
        let (g, _) = g.to_run(&self.cat, outer);
        graph_hash(&g)
    }

    /// The shown tab's mode set to `mode`.
    pub(super) fn set_run_mode(&mut self, mode: RunMode) {
        // (Repeat from a count of one: until stopped; a count of several stays its count)
        if mode == RunMode::Repeat && self.runs.batch == 1 {
            self.runs.batch = 0;
        }
        let batch = self.runs.batch;
        let s = &mut self.tab_mut().run_mode;
        s.mode = mode;
        s.sent = None;
        s.said = None;
        s.made = 0;
        s.left = (batch > 0).then_some(batch);
        // (no count: until stopped, for Repeat alone)
        if mode != RunMode::Repeat && self.runs.batch == 0 {
            self.runs.batch = 1;
        }
        let msg = match mode {
            RunMode::Once => "Runs once.",
            RunMode::Live => "Live: runs whenever an edit changes what the engine is sent.",
            RunMode::Repeat => "Repeat: runs again as soon as the last run ends.",
        };
        self.set_status(msg, false);
    }

    /// Live: says why it waits, once for each reason.
    fn live_waits(&mut self, why: &'static str) {
        if self.tab().run_mode.said != Some(why) {
            self.tab_mut().run_mode.said = Some(why);
            self.set_status(why, false);
        }
    }

    /// Once a frame: the shown tab's mode runs what it should.
    pub(super) fn run_mode_frame(&mut self, ctx: &egui::Context, now: f64) {
        if !self.connected || self.tab().graph.nodes.is_empty() {
            return;
        }
        match self.tab().run_mode.mode {
            RunMode::Once => {}
            RunMode::Live => self.live_mode(ctx, now),
            RunMode::Repeat => self.repeat_mode(now),
        }
    }

    fn live_mode(&mut self, ctx: &egui::Context, now: f64) {
        let changed = self.history_changed();
        let still = now - changed;
        if still < LIVE_SETTLE || ctx.input(|i| i.pointer.any_down()) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((LIVE_SETTLE - still).max(0.05)));
            return;
        }
        // (one run in flight to the engine at a time: never a stream of them)
        if self.tab_unnumbered() {
            return;
        }
        let hash = self.engine_hash();
        if self.tab().run_mode.sent == Some(hash) {
            // (it waited, and the graph came back to what was last sent: nothing to run)
            if self.tab_mut().run_mode.said.take().is_some() {
                self.set_status("Live: up to date.", false);
            }
            return;
        }
        // (the check has looked at this graph: its problems are this graph's)
        if !self.engine_catalog.is_empty() && !self.live.checked {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        if !self.live.problems.is_empty() || !self.tab().canvas.graph_problems.is_empty() {
            self.live_waits("Live: waiting for the workflow's problems to be fixed.");
            return;
        }
        if !self.missing_models().is_empty() {
            self.live_waits("Live: waiting for model files the engine lacks (Run offers to download them).");
            return;
        }
        // the tab's runs still waiting give way to this one; its running one too, if so preferred
        let here = self.here();
        let mut stop: Vec<u64> = self
            .runs
            .waiting
            .iter()
            .map(|j| j.job)
            .filter(|j| self.wfs.jobs.get(j) == Some(&here))
            .collect();
        if self.shell.settings.live_stops
            && let Some(j) = self
                .runs
                .current
                .filter(|_| self.job_tab(self.runs.current) == Some(here))
        {
            stop.push(j);
        }
        if let Some(c) = &mut self.conn {
            for job in stop {
                c.send(&ClientMsg::Cancel { job });
            }
        }
        if self.submit_run(now).is_some() {
            let s = &mut self.tab_mut().run_mode;
            s.said = None;
            s.made += 1;
            self.set_status("Live: running the change.", false);
        }
    }

    fn repeat_mode(&mut self, now: f64) {
        if self.tab_busy() {
            return;
        }
        if !self.runs_vary() {
            self.tab_mut().run_mode.mode = RunMode::Once;
            self.set_status(
                "Repeat stopped: nothing changes between runs (set a seed to change, or use choices).",
                true,
            );
            return;
        }
        let missing = self.missing_models();
        if !missing.is_empty() {
            self.tab_mut().run_mode.mode = RunMode::Once;
            self.need_models(missing, now);
            return;
        }
        if self.submit_run(now).is_none() {
            return;
        }
        let s = &mut self.tab_mut().run_mode;
        s.made += 1;
        let made = s.made;
        let done = match &mut s.left {
            Some(l) => {
                *l = l.saturating_sub(1);
                *l == 0
            }
            None => false,
        };
        if done {
            s.mode = RunMode::Once;
            self.set_status(
                &format!(
                    "Repeat queued its {}.",
                    crate::words::count(made as usize, "run", "runs")
                ),
                false,
            );
        } else {
            self.set_status(&format!("Repeat: run {made}."), false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::graph_hash;
    use pixelago_protocol::{Graph, GraphNode, Input};

    #[test]
    fn the_same_graph_hashes_the_same_however_its_maps_were_filled() {
        let node = |rev: bool| {
            let mut keys: Vec<String> = (0..12).map(|i| format!("k{i}")).collect();
            if rev {
                keys.reverse();
            }
            GraphNode {
                id: 1,
                kind: "Sample".into(),
                inputs: keys.into_iter().map(|k| (k, Input::Num(3))).collect(),
            }
        };
        let a = Graph::new(vec![node(false)]);
        for _ in 0..20 {
            assert_eq!(graph_hash(&a), graph_hash(&Graph::new(vec![node(true)])));
        }
        let mut c = Graph::new(vec![node(false)]);
        c.nodes[0].inputs.insert("k0".into(), Input::Num(4));
        assert_ne!(graph_hash(&a), graph_hash(&c), "a changed value changes it");
    }
}
