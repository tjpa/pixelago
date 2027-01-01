//! The queue and the history (protocol 5). Run queues as many jobs as the count beside it says, each with its seeds
//! changed as they are set to after each run. The Queue tab shows the engine's queue, every window's jobs (the running
//! one, which Stop ends; those waiting, to run next, move up or down, or cancel), and the history the engine keeps,
//! newest first (each run's outcome, time and first image; its graph reopens as it was edited, its image shows in the
//! Image tab).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use egui::{RichText, vec2};
use pixelago_protocol::{ClientMsg, QueuedJob, RunSummary};

use super::App;
use super::gallery::THUMB;
use super::run_modes::RunMode;
use crate::editor::vars::Outer;
use crate::theme;

/// The most runs the history tab shows (the engine keeps 500).
const SHOWN: usize = 500;

#[derive(Default)]
pub struct Runs {
    /// the engine's queue, as last told (protocol 5)
    pub running: Option<QueuedJob>,
    pub waiting: Vec<QueuedJob>,
    /// (protocol 26) no waiting run starts until the queue is resumed
    pub paused: bool,
    /// whether the engine told its queue since the connection
    pub told: bool,
    pub history: Vec<RunSummary>,
    /// this window's jobs that have not ended, with the nodes each leaves out (needing a muted node)
    pub mine: BTreeMap<u64, BTreeSet<u32>>,
    /// the nodes left out by each job submitted and not yet numbered, by the number of the message that submitted it
    /// (the engine's "queued" carries it)
    pub unnumbered: HashMap<u64, BTreeSet<u32>>,
    /// this window's job that is running: the canvas shows its progress
    pub current: Option<u64>,
    /// how many jobs Run queues
    pub batch: u32,
    /// the run bar's width as last drawn (to centre it)
    pub bar_width: f32,
}

/// Now, in ms since the Unix epoch.
pub fn unix_ms() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    return std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    #[cfg(target_arch = "wasm32")]
    return web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.time_origin() + p.now()) as u64;
}

/// How long ago, in words.
pub(super) fn ago(then: u64, now: u64) -> String {
    let s = now.saturating_sub(then) / 1000;
    match s {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86_400 => format!("{} h ago", s / 3600),
        _ => format!("{} d ago", s / 86_400),
    }
}

fn job_name(label: &str, job: u64) -> String {
    if unnamed(label) {
        format!("Job {job}")
    } else {
        label.to_string()
    }
}

/// Whether a job's label names nothing: none, or the run of a workflow never named ("untitled"); it goes by its number.
fn unnamed(label: &str) -> bool {
    label.is_empty() || label == "untitled"
}

impl App {
    /// Queues `batch` runs of the graph.
    pub(super) fn run(&mut self, now: f64) {
        // (in the browser, permission to notify is asked on a click)
        if self.shell.settings.notify {
            crate::notify::ask();
        }
        // model files the engine's lists lack: the window to fetch them first (the run starts once they are there)
        let missing = self.missing_models();
        if !missing.is_empty() {
            self.need_models(missing, now);
            return;
        }
        let n = self.runs.batch.clamp(1, 99);
        for _ in 0..n {
            let outer = self.outer_now();
            if self.submit_run_with(now, &outer, None).is_none() {
                return;
            }
        }
        self.tab_mut().started = now;
        self.set_status(
            &if n == 1 {
                "Submitted.".into()
            } else {
                format!("Queued {n} runs.")
            },
            false,
        );
    }

    /// The seeds a run of the nodes `ran` sends, kept on the canvas: a seed changed since shows ↺ to go back to it.
    fn note_seeds(&mut self, ran: &BTreeSet<u32>) {
        let seeds: Vec<((u32, String), i64)> = self
            .tab()
            .graph
            .nodes
            .iter()
            .filter(|n| ran.contains(&n.id))
            .filter_map(|n| match n.lits.get("seed") {
                Some(pixelago_protocol::Input::Num(v)) => Some(((n.id, "seed".to_string()), *v)),
                _ => None,
            })
            .collect();
        self.tab_mut().canvas.ran_seeds.extend(seeds);
    }

    /// Queues one run of the graph: the number of the message that asked (none when not connected).
    pub(super) fn submit_run(&mut self, now: f64) -> Option<u64> {
        let outer = self.outer_now();
        self.submit_run_with(now, &outer, None)
    }

    /// Queues one run of the graph with its names looked up through `outer` (`also`: what its label adds, as a
    /// sweep's values).
    pub(super) fn submit_run_with(&mut self, now: f64, outer: &Outer, also: Option<String>) -> Option<u64> {
        let mut label = self.tab().doc.name.clone().unwrap_or_else(|| "untitled".into());
        if let Some(a) = also {
            label = format!("{label} · {a}");
        }
        self.conn.as_ref()?;
        // seeds set to change: before the run (the seed shown is then the picture's), or after it
        let mut state = self.rng;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let before = self.shell.settings.seeds_before;
        if before {
            let (graph, _) = self.tab().graph.to_run(&self.cat, outer);
            let ran: BTreeSet<u32> = graph.nodes.iter().map(|n| n.id).collect();
            if self.tabs[self.cur].graph.step_seeds(&self.cat, &ran, &mut next, outer) {
                self.sync_json();
            }
        }
        // bypassed and muted nodes resolved; the whole file rides along as its source, so a saved image reopens the
        // graph as it was edited
        let (graph, skipped) = self.tab().graph.to_run(&self.cat, outer);
        let ran: BTreeSet<u32> = graph.nodes.iter().map(|n| n.id).collect();
        let c = self.conn.as_mut()?;
        let sent = c.send(&ClientMsg::Submit { graph, label });
        self.note_seeds(&ran);
        self.runs.unnumbered.insert(sent, skipped);
        self.wfs.unnumbered.insert(sent, self.here());
        // the environment's and the global sequences this run took an item from move on too
        let seqs = self.tab().graph.outer_sequences(&ran, outer);
        self.advance_library(&seqs, now);
        if self.tabs[self.cur]
            .graph
            .after_run(&self.cat, &ran, &mut next, outer, !before)
        {
            self.sync_json();
        }
        self.rng = next();
        self.tab_mut().started = now;
        // (Live takes the graph as it is now, its seeds moved on, as sent: no edit of its own)
        if self.tab().run_mode.mode == RunMode::Live {
            let hash = self.engine_hash();
            self.tab_mut().run_mode.sent = Some(hash);
        }
        Some(sent)
    }

    /// Stop, Run and the count of runs, floating at the top middle of the canvas (on the canvas's own layer: drawn
    /// after it, so its buttons take the pointer first).
    pub(super) fn run_bar(&mut self, ui: &mut egui::Ui, now: f64, can_run: bool) -> egui::Rect {
        let canvas = ui.max_rect();
        // with the monitor bar on its left, the two are centred together; alone (or with no room for both side by
        // side: the monitor bar then goes under it), it is centred. On its width as last drawn (the first frame, and
        // one after a change, may be off: drawn again)
        let w = self.runs.bar_width.max(1.0);
        let need = self.monitor_room();
        let pair = canvas.center().x - (need + w) / 2.0;
        let x = if need > 0.0 && pair >= canvas.left() + 12.0 {
            pair + need
        } else {
            canvas.center().x - w / 2.0
        };
        let at = egui::pos2(x.round(), canvas.top() + 12.0);
        // the bar's own area takes clicks and drags (registered before its buttons, which stay on top of it), so
        // none reach the canvas under its padding
        ui.interact(
            egui::Rect::from_min_size(at, vec2(w, 34.0)),
            ui.id().with("run bar"),
            egui::Sense::click_and_drag(),
        );
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(at, vec2(canvas.width(), 40.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Min)),
        );
        let r = egui::Frame::NONE
            .fill(theme::panel())
            .stroke(egui::Stroke::new(1.0, theme::hair()))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(4))
            .shadow(egui::Shadow {
                offset: [0, 2],
                blur: 10,
                spread: 0,
                color: egui::Color32::from_black_alpha(70),
            })
            .show(&mut bar, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let target = self.stoppable();
                    let mode = self.tab().run_mode.mode;
                    let stop = if target.is_some() {
                        ui.add(theme::danger("Stop"))
                    } else {
                        // (Live or Repeat between runs: nothing to end but the mode)
                        ui.add_enabled(mode != RunMode::Once, theme::ghost("Stop"))
                    };
                    if stop
                        .on_hover_text("Stop the running job (and Live or Repeat)")
                        .clicked()
                    {
                        if let (Some(c), Some(job)) = (&mut self.conn, target) {
                            c.send(&ClientMsg::Cancel { job });
                        }
                        if mode != RunMode::Once {
                            self.set_run_mode(RunMode::Once);
                        }
                    }
                    self.run_button(ui, now, can_run);
                    // (paused, nothing Run queues would start: said where it is pressed)
                    if self.runs.paused && self.pause_button(ui) {
                        self.pause_queue(false);
                    }
                    // (the mode as Run's menu may just have set it: its count's range follows)
                    let mode = self.tab().run_mode.mode;
                    // the count: Run's runs; Repeat's (none: until stopped)
                    let lo = if mode == RunMode::Repeat { 0 } else { 1 };
                    let tip = if mode == RunMode::Repeat {
                        "How many runs Repeat makes (∞: until stopped)"
                    } else {
                        "How many runs Run queues (seeds change between them as each is set to)"
                    };
                    let count = ui
                        .add_enabled(
                            self.connected,
                            egui::DragValue::new(&mut self.runs.batch)
                                .range(lo..=99)
                                .custom_formatter(|v, _| if v == 0.0 { "∞".into() } else { format!("{v:.0}") })
                                .prefix("× ")
                                .speed(0.1),
                        )
                        .on_hover_text(tip);
                    if count.changed() && mode == RunMode::Repeat {
                        let b = self.runs.batch;
                        let s = &mut self.tab_mut().run_mode;
                        s.left = (b > 0).then(|| b.saturating_sub(s.made).max(1));
                    }
                    // the environment, once there is one to choose
                    if !self.lib.environments.is_empty() {
                        let env = &mut self.shell.settings.environment;
                        let mut changed = false;
                        let shown = if env.is_empty() { "No environment" } else { env.as_str() }.to_string();
                        egui::ComboBox::from_id_salt("run bar environment")
                            .selected_text(RichText::new(shown).size(12.5))
                            .width(130.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .add(crate::theme::selectable(env.is_empty(), "No environment"))
                                    .clicked()
                                    && !env.is_empty()
                                {
                                    env.clear();
                                    changed = true;
                                }
                                for e in &self.lib.environments {
                                    if ui.add(crate::theme::selectable(*env == e.name, &e.name)).clicked()
                                        && *env != e.name
                                    {
                                        *env = e.name.clone();
                                        changed = true;
                                    }
                                }
                            })
                            .response
                            .on_hover_text("The environment: the set of variables every workflow's runs use");
                        if changed {
                            self.store_settings();
                            self.live_again();
                        }
                    }
                });
            })
            .response
            .rect;
        if (r.width() - self.runs.bar_width).abs() > 0.5 {
            self.runs.bar_width = r.width();
            ui.ctx().request_repaint();
        }
        r
    }

    /// The engine numbered a job this window submitted, with the message numbered `re`.
    pub(super) fn on_queued(&mut self, job: u64, ahead: u64, re: Option<u64>) {
        let skipped = re.and_then(|r| self.runs.unnumbered.remove(&r)).unwrap_or_default();
        self.runs.mine.insert(job, skipped);
        // the tab that ran it: its messages go there
        let tab = re.and_then(|r| self.wfs.unnumbered.remove(&r)).unwrap_or(self.here());
        self.wfs.jobs.insert(job, tab);
        if self.runs.current.is_none() {
            self.lend(tab, |a| {
                a.set_status(
                    &if a.runs.paused {
                        "Queued. The queue is paused: press Resume to run it.".into()
                    } else if ahead > 0 {
                        format!("Queued behind {}.", crate::words::count(ahead as usize, "job", "jobs"))
                    } else {
                        "Queued.".into()
                    },
                    false,
                )
            });
        }
    }

    /// A job of this window started: the canvas shows it from now on.
    pub(super) fn on_started(&mut self, job: u64, now: f64) {
        self.runs.current = Some(job);
        let t = self.tab_mut();
        t.started = now;
        t.times.clear();
        t.progress = None;
        t.canvas.status.clear();
        t.canvas.progress.clear();
        t.canvas.times.clear();
        t.canvas.problems.clear();
        t.canvas.graph_problems.clear();
        t.canvas.failed = None;
        for id in self.runs.mine.get(&job).cloned().unwrap_or_default() {
            self.tab_mut()
                .canvas
                .status
                .insert(id, crate::canvas::NodeStatus::Skipped);
        }
        // the check's problems stay marked while it runs
        self.show_live();
        self.set_status("Planning…", false);
    }

    /// A job of this window ended.
    pub(super) fn on_ended(&mut self, job: Option<u64>, now: f64) {
        if let Some(j) = job {
            self.runs.mine.remove(&j);
        }
        if job.is_none() || job == self.runs.current {
            self.runs.current = None;
            self.tab_mut().progress = None;
            self.tab_mut().ended = now;
            self.tab_mut().canvas.end_run();
        }
    }

    /// The connection ended: nothing of this window's is queued any more, as far as it knows.
    pub(super) fn forget_jobs(&mut self) {
        self.wfs.jobs.clear();
        self.wfs.unnumbered.clear();
        self.runs.mine.clear();
        self.runs.unnumbered.clear();
        self.runs.current = None;
        self.runs.running = None;
        self.runs.waiting.clear();
        self.runs.paused = false;
        self.runs.told = false;
        for t in &mut self.tabs {
            t.canvas.end_run();
        }
    }

    /// The engine's queue. The first told after connecting may hold runs from before the engine stopped, which wait
    /// for someone to resume them: said once.
    pub(super) fn on_queue(&mut self, running: Option<QueuedJob>, waiting: Vec<QueuedJob>, paused: bool) {
        let first = !std::mem::replace(&mut self.runs.told, true);
        self.runs.running = running;
        self.runs.waiting = waiting;
        self.runs.paused = paused;
        let n = self.runs.waiting.len();
        if first && paused && n > 0 {
            let runs = crate::words::count(n, "run is", "runs are");
            let said = format!("The queue is paused: {runs} waiting. Press Resume to go on.");
            self.note(&said, false);
            self.set_status(&said, false);
        }
    }

    /// Whether the engine can pause its queue.
    pub(super) fn can_pause(&self) -> bool {
        self.connected && pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::PauseQueue)
    }

    /// Pauses the queue once the running job ends, or resumes it.
    pub(super) fn pause_queue(&mut self, paused: bool) {
        self.send(ClientMsg::PauseQueue { paused });
        self.set_status(
            match (paused, self.runs.running.is_some()) {
                (false, _) => "Queue resumed.",
                (true, true) => "The queue pauses when the running job ends.",
                (true, false) => "Queue paused.",
            },
            false,
        );
    }

    /// Pause, or Resume while the queue is paused, and what each does.
    fn pause_button(&self, ui: &mut egui::Ui) -> bool {
        let (name, tip) = match self.runs.paused {
            true => ("Resume", "Start the waiting runs"),
            false => (
                "Pause",
                "Let the running job end and start no other, such as to use the graphics card for something else",
            ),
        };
        let button = match self.runs.paused {
            true => ui.add(theme::primary(name)),
            false => ui.add(theme::ghost(name)),
        };
        button.on_hover_text(tip).clicked()
    }

    /// Run, as the shown tab's mode makes it, and beside it ▾, the modes. Once: Run queues the count's runs. Live and
    /// Repeat: the button names the mode, a dot pulsing at its left, and a click goes back to Once.
    fn run_button(&mut self, ui: &mut egui::Ui, now: f64, can_run: bool) {
        let st = &self.tab().run_mode;
        let mode = st.mode;
        let runs = self.runs.batch.clamp(1, 99);
        let label = match mode {
            RunMode::Once if runs > 1 => format!("Run {runs}"),
            RunMode::Once => "Run".to_string(),
            RunMode::Live => "     Live".to_string(),
            RunMode::Repeat => match st.left {
                Some(l) => format!("     Repeat {}/{}", st.made, st.made + l),
                None => "     Repeat".to_string(),
            },
        };
        let r = 5u8;
        let left = egui::CornerRadius {
            nw: r,
            sw: r,
            ne: 0,
            se: 0,
        };
        let right = egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: r,
            se: r,
        };
        let tip = match mode {
            RunMode::Once => "Ctrl+Enter".to_string(),
            m => format!("{}: click to stop. Ctrl+Enter runs once", m.name()),
        };
        let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, 1.0);
        let run = ui
            .add_enabled(
                can_run,
                theme::primary(&label).corner_radius(left).min_size(vec2(72.0, 0.0)),
            )
            .on_hover_text(tip);
        if mode != RunMode::Once {
            // the mode's dot, pulsing
            let t = ui.input(|i| i.time);
            let a = 0.55 + 0.45 * (t * 3.0).sin().abs() as f32;
            let c = run.rect.left_center() + vec2(14.0, 0.0);
            ui.painter()
                .circle_filled(c, 7.0, egui::Color32::WHITE.gamma_multiply(0.18 * a));
            ui.painter()
                .circle_filled(c, 3.5, egui::Color32::WHITE.gamma_multiply(a));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        if run.clicked() {
            match mode {
                RunMode::Once => self.run(now),
                _ => self.set_run_mode(RunMode::Once),
            }
        }
        let modes = ui
            .add_enabled(
                self.connected,
                theme::primary(" ").corner_radius(right).min_size(vec2(22.0, 0.0)),
            )
            .on_hover_text("Run once, repeat, or live");
        // (a painted chevron: the fonts lack ▾)
        let c = modes.rect.center();
        ui.painter().add(egui::Shape::line(
            vec![c + vec2(-3.5, -1.5), c + vec2(0.0, 2.0), c + vec2(3.5, -1.5)],
            egui::Stroke::new(
                1.5,
                egui::Color32::WHITE.gamma_multiply(if self.connected { 1.0 } else { 0.5 }),
            ),
        ));
        ui.spacing_mut().item_spacing.x = gap;
        let mut pick = None;
        let mut stops = self.shell.settings.live_stops;
        egui::Popup::menu(&modes)
            .id(ui.id().with("run modes"))
            // (the switch can be flipped without the menu closing)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(200.0);
                let vary = mode == RunMode::Repeat || self.runs_vary();
                for m in RunMode::ALL {
                    let ok = m != RunMode::Repeat || vary;
                    let row = ui.add_enabled_ui(ok, |ui| {
                        let r = ui.add(theme::selectable(mode == m, m.name()));
                        ui.label(RichText::new(m.about()).size(11.0).color(theme::faint()));
                        r
                    });
                    let r = row
                        .inner
                        .on_disabled_hover_text("Nothing changes between runs: set a seed to change, or use choices");
                    if r.clicked() {
                        pick = Some(m);
                        ui.close();
                    }
                }
                ui.separator();
                ui.checkbox(&mut stops, "Live: an edit stops the running run")
                    .on_hover_text("Otherwise an edit only replaces runs still waiting; the running one finishes");
            });
        if stops != self.shell.settings.live_stops {
            self.shell.settings.live_stops = stops;
            self.store_settings();
        }
        if let Some(m) = pick
            && m != mode
        {
            self.set_run_mode(m);
        }
    }

    /// The job Stop ends: the engine's running job (any window's), or this window's.
    pub(super) fn stoppable(&self) -> Option<u64> {
        self.runs.running.as_ref().map(|j| j.job).or(self.runs.current)
    }

    pub(super) fn on_ran(&mut self, run: RunSummary) {
        self.runs.history.retain(|r| r.job != run.job);
        self.runs.history.insert(0, run);
        self.runs.history.truncate(SHOWN);
    }

    fn send(&mut self, m: ClientMsg) {
        if let (Some(c), true) = (&mut self.conn, self.connected) {
            c.send(&m);
        }
    }

    /// A run's graph from the history, opened as a new untitled document in its own tab: unchanged until it is edited
    /// (the engine keeps it in its history, so closing it loses nothing), and saved under a name it is asked for.
    pub(super) fn open_run(&mut self, job: u64, graph: &serde_json::Value) {
        self.open_tab();
        self.open_value(None, graph);
        self.tab_mut().doc.name = None;
        self.tab_mut().doc.saved = self.tab().graph.clone();
        self.changed();
        self.opened_now();
        self.set_status(&format!("Opened the workflow of job {job}."), false);
    }

    /// The Queue tab.
    pub(super) fn queue_ui(&mut self, ui: &mut egui::Ui) {
        let now = unix_ms();
        let mut act: Option<ClientMsg> = None;
        let mut show: Option<String> = None;
        // history rows in view with no thumbnail yet
        let mut need: Vec<String> = Vec::new();
        let mut open: Option<u64> = None;
        let mut pause = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            theme::section(ui, "Running");
            match &self.runs.running {
                Some(j) => {
                    ui.horizontal(|ui| {
                        theme::dot(ui, theme::accent(), 3.5);
                        ui.label(RichText::new(job_name(&j.label, j.job)).color(theme::text()));
                        ui.label(
                            RichText::new(format!(
                                "#{}{}",
                                j.job,
                                if j.mine { "" } else { " · not from this window" }
                            ))
                            .font(theme::mono(11.0))
                            .color(theme::faint()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(theme::danger("Stop")).clicked() {
                                act = Some(ClientMsg::Cancel { job: j.job });
                            }
                            if let (Some((step, of)), true) = (self.tab().progress, self.runs.current == Some(j.job)) {
                                ui.label(
                                    RichText::new(format!("{step} / {of}"))
                                        .font(theme::mono(11.0))
                                        .color(theme::muted()),
                                );
                            }
                        });
                    });
                }
                None => {
                    ui.label(RichText::new("Nothing is running.").color(theme::faint()).size(12.5));
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let paused = if self.runs.paused { " · paused" } else { "" };
                theme::section(ui, &format!("Waiting · {}{paused}", self.runs.waiting.len()));
                if !self.runs.waiting.is_empty() || self.can_pause() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.can_pause() {
                            pause = self.pause_button(ui);
                        }
                        if !self.runs.waiting.is_empty()
                            && ui
                                .add(theme::ghost("Cancel all"))
                                .on_hover_text("Cancel every waiting job")
                                .clicked()
                        {
                            for j in &self.runs.waiting {
                                if let Some(c) = self.conn.as_mut() {
                                    c.send(&ClientMsg::Cancel { job: j.job });
                                }
                            }
                        }
                    });
                }
            });
            if self.runs.waiting.is_empty() {
                ui.label(
                    RichText::new("No jobs are waiting. Set the count beside Run to queue several.")
                        .color(theme::faint())
                        .size(12.5),
                );
            }
            let n = self.runs.waiting.len();
            for (i, j) in self.runs.waiting.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}", i + 1))
                            .font(theme::mono(11.0))
                            .color(theme::faint()),
                    );
                    // (cut short to leave room for its number and the row's buttons)
                    ui.scope(|ui| {
                        ui.set_max_width((ui.available_width() - 180.0).max(40.0));
                        let name = RichText::new(job_name(&j.label, j.job)).color(theme::text_body());
                        ui.add(egui::Label::new(name).truncate());
                    });
                    let number = ui.label(
                        RichText::new(format!("#{}", j.job))
                            .font(theme::mono(11.0))
                            .color(theme::faint()),
                    );
                    if !j.mine {
                        number.on_hover_text("From another window, or from before this one connected");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if ui.add(theme::ghost("×")).on_hover_text("Cancel it").clicked() {
                            act = Some(ClientMsg::Cancel { job: j.job });
                        }
                        if ui
                            .add_enabled(i + 1 < n, theme::ghost("↓"))
                            .on_hover_text("Later")
                            .clicked()
                        {
                            act = Some(ClientMsg::MoveJob {
                                job: j.job,
                                to: i as u64 + 1,
                            });
                        }
                        if ui
                            .add_enabled(i > 0, theme::ghost("↑"))
                            .on_hover_text("Sooner")
                            .clicked()
                        {
                            act = Some(ClientMsg::MoveJob {
                                job: j.job,
                                to: i as u64 - 1,
                            });
                        }
                        if ui
                            .add_enabled(i > 0, theme::ghost("Next"))
                            .on_hover_text("Run it next")
                            .clicked()
                        {
                            act = Some(ClientMsg::MoveJob { job: j.job, to: 0 });
                        }
                    });
                });
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                theme::section(ui, "History");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(theme::ghost("Refresh")).clicked() {
                        act = Some(ClientMsg::ListHistory);
                    }
                });
            });
            if self.runs.history.is_empty() {
                ui.label(
                    RichText::new("Runs that end are kept here by the engine, newest first.")
                        .color(theme::faint())
                        .size(12.5),
                );
            }
            // (a row is as tall as its picture; one out of view only takes its place: up to 500 rows are not laid out,
            // and their thumbnails neither looked up nor kept, every frame)
            let side = 44.0;
            for r in &self.runs.history {
                let place = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), side));
                if !ui.is_rect_visible(place) {
                    ui.allocate_space(vec2(ui.available_width(), side));
                    continue;
                }
                // the row laid out by hand: its picture at the left, the workflow's button at the right, and its
                // two lines (name and number; outcome, time and age) between them, centred on the picture
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), side), egui::Sense::hover());
                let p = ui.painter().clone();
                // its first image, small; a click shows it
                let rect = egui::Rect::from_min_size(row.min, vec2(side, side));
                let resp = ui.interact(rect, ui.id().with(("history picture", r.job)), egui::Sense::click());
                // (looked up only in view: a lookup marks the thumbnail as drawn, which keeps it, so marking all
                // 500 rows' made the cache drop ones on screen past its limit and ask for them again, frame after
                // frame)
                let first = r.images.first().or(r.videos.first());
                let tex = first.and_then(|name| self.thumb("output", name, THUMB));
                // (a run that saved only a sound or a text shows what it is; a click opens it)
                let first = first.or(r.files.first());
                if tex.is_none()
                    && let Some(name) = first
                    && !r.files.contains(name)
                {
                    need.push(name.clone());
                }
                match tex {
                    Some((tex, size)) => {
                        let s = (side / size[0] as f32).min(side / size[1] as f32);
                        let ir = egui::Rect::from_center_size(rect.center(), vec2(size[0] as f32, size[1] as f32) * s);
                        p.image(
                            tex,
                            ir,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        if r.images.is_empty() {
                            crate::icons::play_mark(&p, ir.center(), 9.0);
                        }
                    }
                    None => {
                        p.rect_filled(rect, 4.0, theme::field());
                        // a run with no picture says how it ended: a stop for one stopped, a cross for one refused or
                        // failed (a done one's picture is on its way)
                        let file = r.files.first().filter(|_| r.outcome == "done");
                        if let Some(name) = file {
                            super::files::file_icon(&p, rect.center(), name, theme::muted(), 1.2);
                        }
                        match r.outcome.as_str() {
                            "done" => {}
                            "interrupted" => {
                                p.rect_filled(
                                    egui::Rect::from_center_size(rect.center(), vec2(10.0, 10.0)),
                                    2.0,
                                    theme::WARN,
                                );
                            }
                            _ => crate::icons::paint(
                                &p,
                                rect.center(),
                                crate::icons::Icon::Clear,
                                theme::err_text(),
                                14.0,
                            ),
                        }
                    }
                }
                if let Some(name) = first
                    && resp.on_hover_text(name).clicked()
                {
                    show = Some(name.clone());
                }
                // its workflow, behind an icon at the row's end
                let btn = egui::Rect::from_center_size(egui::pos2(row.max.x - 14.0, row.center().y), vec2(28.0, 26.0));
                if crate::widgets::icon_button(
                    ui,
                    ui.id().with(("history workflow", r.job)),
                    btn,
                    crate::icons::Icon::Workflows,
                    "Open its workflow, as it was edited, in a new tab",
                    true,
                    14.0 / 11.0,
                    &p,
                ) {
                    open = Some(r.job);
                }
                // the two lines, centred on the picture
                let name_font = egui::TextStyle::Body.resolve(ui.style());
                let gap = 2.0;
                let h =
                    ui.fonts_mut(|f| f.row_height(&name_font) + gap + f.row_height(&egui::FontId::proportional(12.0)));
                let text = egui::Rect::from_min_max(
                    egui::pos2(rect.max.x + 10.0, row.center().y - h / 2.0),
                    egui::pos2(btn.min.x - 4.0, row.center().y + h / 2.0),
                );
                let mut t = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(text)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                t.spacing_mut().item_spacing.y = gap;
                // (each line as tall as its text, not a button, so the two come out as tall as reckoned above)
                t.spacing_mut().interact_size.y = 0.0;
                // the name cut short to leave room for the job number (a sweep's labels are long); a run of a
                // workflow never named goes by its number alone, quieter, so the named ones stand out
                let named = !unnamed(&r.label);
                let id = RichText::new(format!("#{}", r.job))
                    .font(theme::mono(11.0))
                    .color(theme::faint());
                let id_w = egui::WidgetText::from(id.clone())
                    .into_galley(
                        &t,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::TextStyle::Body,
                    )
                    .size()
                    .x;
                t.horizontal(|ui| {
                    let room = ui.available_width() - id_w - ui.spacing().item_spacing.x;
                    if named {
                        ui.scope(|ui| {
                            ui.set_max_width(room.max(0.0));
                            ui.add(egui::Label::new(RichText::new(&r.label).color(theme::text())).truncate());
                        });
                        ui.label(id);
                    } else {
                        ui.label(RichText::new(job_name(&r.label, r.job)).color(theme::muted()));
                    }
                });
                t.horizontal(|ui| {
                    let (word, color) = match r.outcome.as_str() {
                        "done" => ("done", theme::OK),
                        "interrupted" => ("stopped", theme::WARN),
                        "rejected" => ("rejected", theme::err_text()),
                        _ => ("failed", theme::err_text()),
                    };
                    let l = ui.label(RichText::new(word).color(color).size(12.0));
                    if let Some(e) = &r.error {
                        l.on_hover_text(e);
                    }
                    ui.add(
                        egui::Label::new(
                            // (a refused run never ran: no time of its own)
                            RichText::new(if r.outcome == "rejected" {
                                format!("· {}", ago(r.submitted, now))
                            } else {
                                format!("{:.1} s · {}", r.ms as f64 / 1000.0, ago(r.submitted, now))
                            })
                            .font(theme::mono(11.0))
                            .color(theme::muted()),
                        )
                        .truncate(),
                    );
                });
            }
        });
        // the thumbnails in view (each asked for once while it is here)
        for name in need {
            self.request_image("output", &name, THUMB);
        }
        if let Some(m) = act {
            self.send(m);
        }
        if pause {
            self.pause_queue(!self.runs.paused);
        }
        if let Some(job) = open {
            self.send(ClientMsg::GetRun { job });
        }
        if let Some(name) = show {
            match pixelago_protocol::file_kind(&name) {
                Some("video" | "audio" | "text") => self.view_file("output", &name),
                _ => self.open_image("output", &name),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Test, shell::Shell};
    use pixelago_protocol::ServerMsg;

    /// Runs that waited when the engine stopped are told of once, as the engine first tells its queue; while it is
    /// paused, Run says that nothing starts yet.
    #[test]
    fn a_paused_queue_says_so() {
        let ctx = egui::Context::default();
        let mut a = App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        let queue = |jobs: &[u64], paused| ServerMsg::Queue {
            running: None,
            waiting: jobs
                .iter()
                .map(|j| QueuedJob {
                    job: *j,
                    label: String::new(),
                    mine: false,
                    submitted: 0,
                })
                .collect(),
            paused,
        };
        let tell = |a: &mut App, m| a.handle_one(&ctx, 0.0, crate::conn::Incoming::Msg(m, None));
        tell(&mut a, queue(&[4, 5], true));
        assert_eq!(
            a.tab().status,
            "The queue is paused: 2 runs are waiting. Press Resume to go on."
        );
        a.set_status("x", false);
        tell(&mut a, queue(&[4], true));
        assert_eq!((a.tab().status.as_str(), a.runs.paused), ("x", true));
        a.on_queued(6, 1, None);
        assert!(a.tab().status.contains("press Resume"));
        tell(&mut a, queue(&[], false));
        a.on_queued(7, 1, None);
        assert_eq!(a.tab().status, "Queued behind 1 job.");
        assert!(!a.can_pause(), "not connected");
    }
}
