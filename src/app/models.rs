//! Models a graph needs that are not in the engine's models folder: a window lists each missing file (its folder,
//! the node using it, its size), with a box to tick for each file Pixelago should fetch, a choice of the other files
//! Pixelago knows for that input (another size or variant), a file already there to use instead, and a link to copy
//! for a file the user fetches themselves. A gated file (its model's licence is accepted on Hugging Face, signed in) is
//! never fetched, and no sign-in is asked for: its row says what to do, with links to the licence and the file. The list is asked of the engine again every few seconds, so a file put in
//! the folder by hand is ticked off as it arrives, however it got there; once all are there, the run it was opened for
//! starts (unless "Run when all are here" is unticked).
//!
//! It opens when Run finds a file missing from the engine's lists, or when the engine refuses a job for one. An
//! engine of protocol 18 fetches the files itself, wherever it runs (`fetches`); with an older one the fetch is the
//! native app's, and only where it knows the engine's models folder (its own engine, or an engine command with
//! `--models`); elsewhere each file has its link to copy.

use egui::{RichText, vec2};
use pixelago_protocol::models::{Download, alternatives, fetchable, known};
use pixelago_protocol::{ClientMsg, Input, Problem};

use super::App;
use crate::theme;

/// A missing file, as a node's input names it.
pub struct Row {
    pub(super) node: u32,
    pub(super) input: String,
    folder: String,
    title: String,
    pub(super) file: String,
    /// Pixelago fetches it (else the user puts it there)
    fetch: bool,
}

pub struct Need {
    rows: Vec<Row>,
    /// run the graph once every file is there
    run_after: bool,
    /// the window is shown (else it waits behind the status line)
    pub shown: bool,
    next_poll: f64,
    #[cfg(not(target_arch = "wasm32"))]
    fetch: Option<crate::model_fetch::Fetch>,
}

/// "15.4 GB", "249 MB".
fn size(b: u64) -> String {
    let gb = b as f64 / 1e9;
    if gb >= 10.0 {
        format!("{gb:.1} GB")
    } else if gb >= 1.0 {
        format!("{gb:.2} GB")
    } else {
        format!("{:.0} MB", b as f64 / 1e6)
    }
}

/// The file a missing-file problem from the engine names ("<file> is not in the models folder").
fn missing_in(p: &Problem) -> Option<&str> {
    p.message.strip_suffix(" is not in the models folder")
}

/// What to do for a file Hugging Face gives only to people who accepted its licence there.
fn gated_help(d: &Download) -> String {
    format!(
        "Pixelago can't download this one: Hugging Face gives it only to people who have accepted its licence. Sign in there and accept it, then download the file and put it in the {} folder.",
        d.file.split('/').next().unwrap_or_default()
    )
}

/// A file of `there` (the engine's list for the folder) that can be used where `file` is named: one that Pixelago
/// lists for the same use, or the same file kept in another subfolder.
fn stand_in(file: &str, there: &[String]) -> Option<String> {
    let base = |f: &str| f.rsplit('/').next().unwrap_or(f).to_string();
    alternatives(file)
        .iter()
        .map(|o| o.file)
        .filter(|o| *o != file)
        .find(|o| there.iter().any(|f| f == o))
        .map(str::to_string)
        .or_else(|| there.iter().find(|f| *f != file && base(f) == base(file)).cloned())
}

impl App {
    /// The folder the engine reads models from, when this app knows it and can write there: its own engine's, or
    /// the `--models` of the engine command in Preferences.
    #[cfg(not(target_arch = "wasm32"))]
    fn models_dir(&self) -> Option<std::path::PathBuf> {
        let s = &self.shell.settings;
        let dir = if s.engine_command.trim().is_empty() {
            s.models_dir.trim().to_string()
        } else {
            let w = crate::settings::split_command(&s.engine_command);
            w.iter()
                .position(|x| x == "--models")
                .and_then(|i| w.get(i + 1))
                .cloned()
                .unwrap_or_default()
        };
        (!dir.is_empty()).then(|| std::path::PathBuf::from(dir))
    }

    #[cfg(target_arch = "wasm32")]
    fn models_dir(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// The model files the graph Run would send names that the engine's lists (as it last sent them) lack. A
    /// folder not listed yet is asked for, and the engine judges it.
    pub(super) fn missing_models(&mut self) -> Vec<Row> {
        let (g, _) = self.tab().graph.to_run(&self.cat, &self.shared.outer);
        let mut out = vec![];
        for n in &g.nodes {
            let Some(spec) = self.catalog.iter().find(|t| t.name == n.kind) else {
                continue;
            };
            for inp in &spec.inputs {
                let Some(folder) = inp.ui.folder.as_deref().filter(|f| *f != "input") else {
                    continue;
                };
                let Some(Input::Text(file)) = n.inputs.get(&inp.name) else {
                    continue;
                };
                match self.shared.files.get(folder) {
                    Some(list) if !file.is_empty() && !list.contains(file) => {
                        out.push(self.row(n.id, &n.kind, &inp.name, folder, file))
                    }
                    Some(_) => {}
                    None => {
                        self.shared.want_files.insert(folder.to_string());
                    }
                }
            }
        }
        out
    }

    /// The engine refused a job: its missing-model problems, as rows.
    pub(super) fn missing_from(&self, problems: &[Problem]) -> Vec<Row> {
        problems
            .iter()
            .filter_map(|p| {
                let file = missing_in(p)?;
                let (id, input) = (p.node?, p.input.as_deref()?);
                let n = self.tab().graph.node(id)?;
                let spec = self.catalog.iter().find(|t| t.name == n.kind)?;
                let folder = spec.inputs.iter().find(|i| i.name == input)?.ui.folder.clone()?;
                Some(self.row(id, &n.kind, input, &folder, file))
            })
            .collect()
    }

    fn row(&self, node: u32, kind: &str, input: &str, folder: &str, file: &str) -> Row {
        let title = self
            .tab()
            .graph
            .node(node)
            .map(|n| n.title(self.cat.get(kind)).to_string())
            .unwrap_or_else(|| kind.to_string());
        Row {
            node,
            input: input.into(),
            folder: folder.into(),
            title,
            file: file.into(),
            fetch: fetchable(file).is_some(),
        }
    }

    /// Shows the window for `rows` (a run waits on them), keeping a fetch under way.
    pub(super) fn need_models(&mut self, rows: Vec<Row>, now: f64) {
        let n = rows.len();
        match &mut self.need {
            Some(need) => {
                for r in rows {
                    if !need.rows.iter().any(|x| x.node == r.node && x.input == r.input) {
                        need.rows.push(r);
                    }
                }
                need.shown = true;
                need.run_after = true;
            }
            None => {
                self.need = Some(Need {
                    rows,
                    run_after: true,
                    shown: true,
                    next_poll: now,
                    #[cfg(not(target_arch = "wasm32"))]
                    fetch: None,
                })
            }
        }
        self.set_status(
            &format!(
                "{} missing: see the window.",
                crate::words::count(n, "model file is", "model files are")
            ),
            true,
        );
    }

    fn present(&self, r: &Row) -> bool {
        self.shared.files.get(&r.folder).is_some_and(|l| l.contains(&r.file))
    }

    /// Once a frame: the lists asked again while files are awaited; the run once all are there; the window.
    pub(super) fn models_frame(&mut self, ctx: &egui::Context, now: f64) {
        let Some(need) = &mut self.need else { return };
        if now >= need.next_poll {
            need.next_poll = now + 2.0;
            let folders: std::collections::BTreeSet<String> = need.rows.iter().map(|r| r.folder.clone()).collect();
            if let Some(c) = &mut self.conn
                && self.connected
            {
                for f in folders {
                    c.send(&ClientMsg::ListFiles { folder: f });
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let need = self.need.as_ref().expect("need");
        let all = need.rows.iter().all(|r| self.present(r));
        let fetching = self.need_fetching();
        if all && !fetching {
            let run = need.run_after;
            self.need = None;
            if run {
                self.set_status("The models are in place: running.", false);
                self.run(now);
            } else {
                self.set_status("The models are in place.", false);
            }
            return;
        }
        if !need.shown {
            let engine: Vec<&pixelago_protocol::FetchItem> = self
                .need_engine_fetches()
                .filter(|f| super::fetches::under_way(f))
                .collect();
            if !engine.is_empty() {
                let (done, total) = engine
                    .iter()
                    .fold((0, 0), |(d, t), f| (d + f.done, t + f.size.unwrap_or(0)));
                self.tab_mut().status = format!("Fetching models: {} of {}", size(done), size(total));
                self.tab_mut().error = false;
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = need.fetch.as_ref().map(|f| f.progress()) {
                let (done, total): (u64, u64) = p.files.iter().fold((0, 0), |(d, t), f| (d + f.done, t + f.total));
                if !p.finished {
                    self.tab_mut().status = format!("Downloading models: {} of {}", size(done), size(total));
                    self.tab_mut().error = false;
                }
            }
            return;
        }
        self.models_window(ctx, now);
    }

    /// The engine's fetches of the files the window lists (protocol 18).
    fn need_engine_fetches(&self) -> impl Iterator<Item = &pixelago_protocol::FetchItem> {
        let paths: Vec<&'static str> = self
            .need
            .iter()
            .flat_map(|n| &n.rows)
            .filter_map(|r| fetchable(&r.file))
            .map(|d| d.file)
            .collect();
        self.files
            .fetches
            .iter()
            .filter(move |f| paths.contains(&f.path.as_str()))
    }

    /// Files the window lists are being fetched (by the engine, or by this app).
    fn need_fetching(&self) -> bool {
        if self.need_engine_fetches().any(super::fetches::under_way) {
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(need) = &self.need {
            return need.fetch.as_ref().is_some_and(|f| !f.progress().finished);
        }
        false
    }

    /// How the fetch of `r` goes, if it is fetched: how far (0 to 1), and what to say, in what colour.
    fn row_progress(&self, r: &Row) -> Option<(f32, String, egui::Color32)> {
        let d = known(&r.file)?;
        if let Some(f) = self.files.fetches.iter().find(|f| f.path == d.file) {
            use pixelago_protocol::FetchState as S;
            let total = f.size.unwrap_or(d.size);
            let frac = (f.done as f32 / total.max(1) as f32).clamp(0.0, 1.0);
            let said = match f.state {
                S::Waiting => (format!("waiting · {}", size(total)), theme::faint()),
                S::Resuming => (
                    format!("carrying on from {} fetched before", size(f.done)),
                    theme::faint(),
                ),
                S::Fetching => {
                    let left = if f.rate > 0 {
                        format!(
                            " · about {} left",
                            eta(total.saturating_sub(f.done) as f64 / f.rate as f64)
                        )
                    } else {
                        String::new()
                    };
                    (
                        format!(
                            "{} of {} · {:.0} MB/s{left}",
                            size(f.done),
                            size(total),
                            f.rate as f64 / 1e6
                        ),
                        theme::faint(),
                    )
                }
                S::Stopped => (format!("stopped · {} of {}", size(f.done), size(total)), theme::faint()),
                S::Done => ("done · checked".into(), theme::OK),
                S::Failed => (f.error.clone().unwrap_or_else(|| "failed".into()), theme::err_text()),
                S::Unknown => (size(f.done), theme::faint()),
            };
            return Some((frac, said.0, said.1));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            use crate::model_fetch::State;
            let p = self.need.as_ref()?.fetch.as_ref()?.progress();
            let f = p.files.iter().find(|f| f.file == r.file)?;
            let frac = (f.done as f32 / f.total.max(1) as f32).clamp(0.0, 1.0);
            let (text, color) = match &f.state {
                State::Waiting => (format!("waiting · {}", size(f.total)), theme::faint()),
                State::Resuming => (
                    format!("carrying on from {} fetched before", size(f.done)),
                    theme::faint(),
                ),
                State::Fetching => {
                    let left = if p.rate > 0.0 {
                        format!(" · about {} left", eta((f.total - f.done) as f64 / p.rate))
                    } else {
                        String::new()
                    };
                    (
                        format!("{} of {} · {:.0} MB/s{left}", size(f.done), size(f.total), p.rate / 1e6),
                        theme::faint(),
                    )
                }
                State::Done => ("done · checked".into(), theme::OK),
                State::Failed(e) => (e.clone(), theme::err_text()),
            };
            return Some((frac, text, color));
        }
        #[allow(unreachable_code)]
        None
    }

    fn models_window(&mut self, ctx: &egui::Context, now: f64) {
        let engine = self.engine_fetches();
        let dir = if engine { None } else { self.models_dir() };
        let fetching = self.need_fetching();
        let progress: Vec<Option<(f32, String, egui::Color32)>> = self
            .need
            .iter()
            .flat_map(|n| &n.rows)
            .map(|r| self.row_progress(r))
            .collect();
        let Some(need) = &self.need else { return };
        let can_fetch = engine || dir.is_some();
        #[cfg(not(target_arch = "wasm32"))]
        let free = if engine {
            self.files.models.free
        } else {
            dir.as_deref().and_then(crate::model_fetch::free_space)
        };
        #[cfg(target_arch = "wasm32")]
        let free = if engine { self.files.models.free } else { None };
        let present: Vec<bool> = need.rows.iter().map(|r| self.present(r)).collect();
        let files = self.shared.files.clone();
        let mut set_file: Vec<(usize, String)> = vec![];
        let mut ticks: Vec<(usize, bool)> = vec![];
        let (mut start, mut hide, mut stop, mut close) = (false, false, false, false);
        let mut run_after = need.run_after;
        let missing: Vec<usize> = (0..need.rows.len()).filter(|k| !present[*k]).collect();
        let to_fetch: u64 = missing
            .iter()
            .filter(|k| need.rows[**k].fetch)
            .filter_map(|k| fetchable(&need.rows[*k].file))
            // (less what the engine has fetched already: it carries on from there)
            .map(|d| {
                d.size
                    - self
                        .files
                        .fetches
                        .iter()
                        .find(|f| f.path == d.file)
                        .map_or(0, |f| f.done.min(d.size))
            })
            .sum();
        let n_fetch = missing
            .iter()
            .filter(|k| need.rows[**k].fetch && fetchable(&need.rows[**k].file).is_some())
            .count();
        let mut open = true;
        let shown = egui::Window::new("Models this graph needs")
            .collapsible(false)
            .resizable(false)
            .default_width(500.0)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_max_width(500.0);
                let intro = if can_fetch {
                    "Tick the files Pixelago should fetch. Put any you leave unticked in the folder shown; this list ticks itself off as they arrive."
                } else {
                    "Put these files in the engine's models folder (each has its link); this list ticks itself off as they arrive."
                };
                ui.label(RichText::new(intro).color(theme::text_body()));
                ui.add_space(6.0);
                for (k, r) in need.rows.iter().enumerate() {
                    if k > 0 {
                        ui.separator();
                    }
                    let d: Option<&Download> = known(&r.file);
                    let gated = d.is_some_and(|d| d.gated);
                    // the files that can stand in for the one the graph names
                    let opts = alternatives(&r.file);
                    ui.horizontal_top(|ui| {
                        // the box: whether Pixelago fetches it
                        let mut tick = r.fetch && d.is_some() && !gated;
                        let enabled = can_fetch && d.is_some() && !gated && !present[k] && !fetching;
                        if present[k] {
                            ui.label(RichText::new("✔").color(theme::OK));
                        } else if ui.add_enabled(enabled, egui::Checkbox::without_text(&mut tick)).changed() {
                            ticks.push((k, tick));
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(r.file.rsplit('/').next().unwrap_or(&r.file)).font(theme::mono(12.0)).color(theme::text()));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let small = |s: String| RichText::new(s).size(11.5).color(theme::faint());
                                if present[k] {
                                    ui.label(RichText::new(format!("found in {}", r.folder)).size(11.5).color(theme::OK));
                                } else {
                                    ui.label(small(format!("{} · {}", r.folder, r.title)));
                                    if !r.fetch || !can_fetch {
                                        match d {
                                            // (its links are below)
                                            Some(_) if gated => {}
                                            Some(d) => {
                                                if ui.add(egui::Button::new(RichText::new("Copy link").size(11.5).color(theme::accent_text())).frame(false)).on_hover_text(d.url()).clicked() {
                                                    ui.ctx().copy_text(d.url());
                                                }
                                            }
                                            None => {
                                                ui.label(small("not a file Pixelago can fetch: add it yourself".into()));
                                            }
                                        }
                                    }
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    // the other files Pixelago knows for this input
                                    if opts.len() > 1 && !present[k] && !fetching {
                                        let cur = d.map_or("another file".to_string(), |d| format!("{} · {}", d.label, size(d.size)));
                                        egui::ComboBox::from_id_salt(("model-pick", r.node, r.input.as_str())).selected_text(RichText::new(cur).size(11.5)).show_ui(ui, |ui| {
                                            for o in opts {
                                                if ui.add(crate::theme::selectable(o.file == r.file, format!("{} · {}", o.label, size(o.size)))).clicked() {
                                                    set_file.push((k, o.file.to_string()));
                                                }
                                            }
                                        });
                                    } else if let Some(d) = d {
                                        ui.label(small(size(d.size)));
                                    }
                                });
                            });
                            // a gated file: where to get it, and how
                            if let Some(d) = d.filter(|_| gated && !present[k]) {
                                ui.label(RichText::new(gated_help(d)).size(11.5).color(theme::muted()));
                                // (signed out, the file's own address only says it is restricted: the licence comes first)
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    ui.hyperlink_to(RichText::new("1. Accept the licence").size(11.5), d.page()).on_hover_text(d.page());
                                    ui.hyperlink_to(RichText::new("2. Download the file").size(11.5), d.url()).on_hover_text(d.url());
                                });
                            }
                            // a file for this input that is already there
                            if !present[k]
                                && let Some(o) = files.get(&r.folder).and_then(|l| stand_in(&r.file, l))
                            {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("You have {}", o.strip_prefix(&format!("{}/", r.folder)).unwrap_or(&o))).size(11.5).color(theme::muted()));
                                    if ui.add(theme::ghost("Use it instead")).clicked() {
                                        set_file.push((k, o.clone()));
                                    }
                                });
                            }
                            if let Some((frac, text, color)) = progress[k].clone().filter(|_| !present[k]) {
                                ui.add_space(4.0);
                                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), egui::Sense::hover());
                                ui.painter().rect_filled(rect, 1.5, theme::hair_strong());
                                ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(rect.width() * frac, rect.height())), 1.5, theme::accent());
                                ui.add_space(4.0);
                                ui.label(RichText::new(text).font(theme::mono(11.0)).color(color));
                            }
                        });
                    });
                }
                ui.separator();
                // where they come from, and where they go
                let mut repos: Vec<&Download> = vec![];
                for r in &need.rows {
                    if let Some(d) = known(&r.file)
                        && !repos.iter().any(|x| x.repo == d.repo)
                    {
                        repos.push(d);
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if !repos.is_empty() {
                        ui.label(RichText::new("From Hugging Face, checked against their checksums. Licences:").size(11.5).color(theme::faint()));
                        for d in &repos {
                            ui.hyperlink_to(RichText::new(d.repo.trim_start_matches("Comfy-Org/")).size(11.5), d.page());
                        }
                    }
                });
                if can_fetch {
                    ui.horizontal(|ui| {
                        let free = free.map(|b| format!(" · {} free", size(b))).unwrap_or_default();
                        ui.label(RichText::new(format!("{} to fetch{free}", size(to_fetch))).size(11.5).color(theme::faint()));
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(dir) = &dir {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(egui::Button::new(RichText::new("Open models folder").size(11.5).color(theme::accent_text())).frame(false)).clicked() {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!("file://{}", dir.display())));
                                }
                            });
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if fetching {
                        if ui.add(theme::ghost("Hide")).clicked() {
                            hide = true;
                        }
                        if ui.add(theme::ghost("Stop download")).clicked() {
                            stop = true;
                        }
                    } else {
                        let label = if n_fetch == 0 {
                            "I'll add them myself".to_string()
                        } else if run_after && n_fetch == missing.len() {
                            format!("Download {} and run", size(to_fetch))
                        } else {
                            format!("Download {}", size(to_fetch))
                        };
                        if ui.add(theme::primary(&label)).clicked() {
                            if n_fetch == 0 {
                                hide = true;
                            } else {
                                start = true;
                            }
                        }
                        if ui.add(theme::ghost("Not now")).clicked() {
                            close = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(&mut run_after, RichText::new("Run when all are here").size(11.5).color(theme::muted()));
                    });
                });
            });
        crate::theme::close_hover(ctx, &shown);
        if !open {
            close = !fetching;
            hide = fetching;
        }
        // what was chosen
        for (k, file) in set_file {
            let Some(need) = &mut self.need else { break };
            let r = &mut need.rows[k];
            r.file = file.clone();
            r.fetch = fetchable(&file).is_some();
            let (node, input) = (r.node, r.input.clone());
            if let Some(n) = self.tab_mut().graph.node_mut(node) {
                n.lits.insert(input, Input::Text(file));
            }
            self.sync_json();
        }
        let Some(need) = &mut self.need else { return };
        need.run_after = run_after;
        for (k, t) in ticks {
            need.rows[k].fetch = t;
        }
        if hide {
            need.shown = false;
            let waiting = need.rows.len();
            self.set_status(
                &format!(
                    "Waiting for {}.",
                    crate::words::count(waiting, "model file", "model files")
                ),
                false,
            );
        }
        if engine {
            let Some(need) = &mut self.need else { return };
            let wanted: Vec<&'static Download> = need
                .rows
                .iter()
                .filter(|r| r.fetch && !self.shared.files.get(&r.folder).is_some_and(|l| l.contains(&r.file)))
                .filter_map(|r| fetchable(&r.file))
                .collect();
            if start {
                need.next_poll = now;
                for d in &wanted {
                    self.fetch_model(d.file, &d.url(), Some(d.size), Some(d.sha256.to_string()));
                }
            }
            if stop {
                let under: Vec<String> = self
                    .need_engine_fetches()
                    .filter(|f| super::fetches::under_way(f))
                    .map(|f| f.path.clone())
                    .collect();
                if let Some(c) = &mut self.conn {
                    for path in under {
                        c.send(&ClientMsg::StopFetch { path, forget: false });
                    }
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if !engine {
            let Some(need) = &mut self.need else { return };
            if stop && let Some(f) = &need.fetch {
                f.stop();
            }
            if start && let Some(dir) = dir {
                let items: Vec<crate::model_fetch::Item> = need
                    .rows
                    .iter()
                    .filter(|r| r.fetch && !self.shared.files.get(&r.folder).is_some_and(|l| l.contains(&r.file)))
                    .filter_map(|r| fetchable(&r.file))
                    .map(crate::model_fetch::Item::of)
                    .collect();
                need.fetch = Some(crate::model_fetch::Fetch::start(dir, items));
                need.next_poll = now;
            }
        }
        let _ = (start, stop, now);
        if close {
            self.need = None;
            self.set_status("The run waits for its models.", false);
        }
    }
}

/// "3 min", "45 s", "1 h 20 min".
fn eta(secs: f64) -> String {
    let s = secs.round() as u64;
    if s >= 3600 {
        format!("{} h {} min", s / 3600, s % 3600 / 60)
    } else if s >= 60 {
        format!("{} min", s.div_ceil(60))
    } else {
        format!("{s} s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every model file of every built-in template is fetched, or its page linked: none is left to the user to find.
    #[test]
    fn every_template_file_is_known() {
        let templates = crate::templates::built_in();
        assert!(templates.len() >= 26);
        for t in &templates {
            let files = t.models();
            assert!(!files.is_empty(), "{}", t.name);
            for f in files {
                assert!(known(&f).is_some(), "{} ({}): {f} is not listed", t.name, t.family);
            }
        }
    }

    /// Each file is listed for the loader that names it.
    #[test]
    fn template_files_are_listed_for_their_loader() {
        for t in crate::templates::built_in() {
            for n in t.graph["nodes"].as_array().unwrap() {
                let kind = n["kind"].as_str().or_else(|| n["type"].as_str()).unwrap();
                for v in n["inputs"].as_object().into_iter().flat_map(|o| o.values()) {
                    if let Some(d) = v.as_str().and_then(known) {
                        let (listed, _) = pixelago_protocol::models::listed_for(d.file).unwrap();
                        // (a LoRA is named by the Lora node, or by a node that runs one of its own)
                        assert!(
                            listed == kind || listed == "Lora",
                            "{}: {kind} names {}",
                            t.name,
                            d.file
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_file_already_there_stands_in() {
        let there = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let style = "loras/krea2_style_reference.safetensors";
        let kept = "loras/Krea_v2/krea2_style_reference.safetensors";
        assert_eq!(
            stand_in(style, &there(&["loras/other.safetensors", kept])).as_deref(),
            Some(kept)
        );
        assert_eq!(
            stand_in(
                "vae/flux2-vae.safetensors",
                &there(&["vae/flux2-vae_small.safetensors"])
            )
            .as_deref(),
            Some("vae/flux2-vae_small.safetensors")
        );
        // the prompt writer for editing is no stand-in for the one for text to image
        assert_eq!(
            stand_in(
                "text_encoders/qwen3.5_9b_qwen_image_2.1_pe_t2i.int8_convrot.safetensors",
                &there(&["text_encoders/qwen3.5_9b_qwen_image_2.1_pe_i2i.int8_convrot.safetensors"])
            ),
            None
        );
        assert_eq!(stand_in(style, &there(&[style])), None);
    }
}
