//! Models a workflow needs that are not in the engine's models folder: a window lists each missing file (its folder,
//! the node using it, its size), with a box to tick for each file Pixelago should fetch, a choice of the other files
//! Pixelago knows for that input (another size or variant), a file already there to use instead, and a link to copy
//! for a file the user fetches themselves. A gated file (its model's licence is accepted on Hugging Face, signed in) is
//! never fetched, and no sign-in is asked for: its row says what to do, with links to the licence and the file. The list is asked of the engine again every few seconds, so a file put in
//! the folder by hand is ticked off as it arrives, however it got there; once all are there, the run it was opened for
//! starts (unless "Run when ready" is unticked).
//!
//! It opens when a workflow or template that lacks some is opened, when Run finds a file missing from the engine's
//! lists, or when the engine refuses a job for one. Each open workflow has its own: a run it was opened for starts in
//! that workflow, whichever is shown by then. An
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
    /// the other nodes' inputs that name the same file
    also: Vec<(u32, String)>,
    /// Pixelago fetches it (else the user puts it there)
    fetch: bool,
}

/// What one open workflow lacks.
pub struct Need {
    /// the workflow's tab
    pub(super) tab: u64,
    rows: Vec<Row>,
    /// run the graph once every file is there
    run_after: bool,
    /// the window is shown (else it waits behind the status line)
    pub shown: bool,
    next_poll: f64,
    #[cfg(not(target_arch = "wasm32"))]
    fetch: Option<crate::model_fetch::Fetch>,
}

impl Need {
    /// Adds `r`: a file already listed takes its input too, an input already listed is left as it is.
    fn add(&mut self, r: Row) {
        let has = |x: &Row| {
            (x.node, &x.input) == (r.node, &r.input) || x.also.iter().any(|(n, i)| (*n, i) == (r.node, &r.input))
        };
        if self.rows.iter().any(has) {
            return;
        }
        match self.rows.iter_mut().find(|x| x.file == r.file) {
            Some(x) => x.also.push((r.node, r.input)),
            None => self.rows.push(r),
        }
    }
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

    /// What the workflow shown lacks.
    pub(super) fn need(&self) -> Option<&Need> {
        self.needs.iter().find(|n| n.tab == self.here())
    }

    pub(super) fn need_mut(&mut self) -> Option<&mut Need> {
        let here = self.here();
        self.needs.iter_mut().find(|n| n.tab == here)
    }

    /// The model files the graph Run would send names that the engine's lists (as it last sent them) lack. A
    /// folder not listed yet is asked for, and the engine judges it.
    pub(super) fn missing_models(&mut self) -> Vec<Row> {
        self.missing_and_listed().0
    }

    /// `missing_models`, and whether every folder it looked in is listed.
    fn missing_and_listed(&mut self) -> (Vec<Row>, bool) {
        let mut listed = true;
        let (g, _) = self.tab().graph.to_run(&self.cat, &self.shared.outer);
        let mut out = vec![];
        for n in &g.nodes {
            let Some(spec) = self.catalog.iter().find(|t| t.name == n.kind) else {
                continue;
            };
            for inp in &spec.inputs {
                let Some(folder) = inp.ui.folder.as_deref().filter(|f| !pixelago_protocol::in_input(f)) else {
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
                        listed = false;
                    }
                }
            }
        }
        (out, listed)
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
            also: vec![],
            fetch: fetchable(file).is_some(),
        }
    }

    /// Shows the window for `rows`, which a run waits on, keeping a fetch under way.
    pub(super) fn need_models(&mut self, rows: Vec<Row>, now: f64) {
        self.show_need(rows, true, now);
    }

    /// Shows the window for `rows`; `run`: once they are here the workflow runs (left as it is when a run already
    /// waits).
    fn show_need(&mut self, rows: Vec<Row>, run: bool, now: f64) {
        let tab = self.here();
        if self.need().is_none() {
            self.needs.push(Need {
                tab,
                rows: vec![],
                run_after: false,
                shown: true,
                next_poll: now,
                #[cfg(not(target_arch = "wasm32"))]
                fetch: None,
            });
        }
        let Some(need) = self.need_mut() else { return };
        for r in rows {
            need.add(r);
        }
        need.shown = true;
        need.run_after |= run;
        let n = need.rows.len();
        self.set_status(
            &format!(
                "This workflow needs {} you don't have.",
                crate::words::count(n, "model", "models")
            ),
            false,
        );
    }

    /// A workflow just opened is looked over once the engine's lists are known: what it lacks is offered.
    fn look_over_opened(&mut self, now: f64) {
        if !self.tab().look_for_models || !self.connected || self.catalog.is_empty() {
            return;
        }
        let (rows, listed) = self.missing_and_listed();
        if !listed {
            return;
        }
        self.tab_mut().look_for_models = false;
        if !rows.is_empty() {
            self.show_need(rows, false, now);
        }
    }

    fn present(&self, r: &Row) -> bool {
        self.shared.files.get(&r.folder).is_some_and(|l| l.contains(&r.file))
    }

    /// Once a frame: a workflow just opened looked over; the lists asked again while files are awaited; what waited on
    /// them once all are there; the window.
    pub(super) fn models_frame(&mut self, ctx: &egui::Context, now: f64) {
        self.look_over_opened(now);
        // (a workflow closed needs nothing, nor does a node deleted or given another file)
        let tabs = &self.tabs;
        self.needs.retain_mut(|n| {
            let Some(t) = tabs.iter().find(|t| t.id == n.tab) else {
                return false;
            };
            let names = |id: u32, input: &str, file: &str| {
                t.graph.node(id).is_some_and(|n| match n.lits.get(input) {
                    Some(Input::Text(f)) => f == file,
                    // (it comes from elsewhere: a wire, a name)
                    _ => true,
                })
            };
            n.rows.retain_mut(|r| {
                let file = r.file.clone();
                r.also.retain(|(id, i)| names(*id, i, &file));
                if names(r.node, &r.input, &file) {
                    return true;
                }
                // (another node still names it)
                let Some((id, i)) = r.also.pop() else { return false };
                (r.node, r.input) = (id, i);
                true
            });
            !n.rows.is_empty()
        });
        if self.needs.is_empty() {
            return;
        }
        let mut folders = std::collections::BTreeSet::new();
        for need in self.needs.iter_mut().filter(|n| now >= n.next_poll) {
            need.next_poll = now + 2.0;
            folders.extend(need.rows.iter().map(|r| r.folder.clone()));
        }
        if let Some(c) = &mut self.conn
            && self.connected
        {
            for f in folders {
                c.send(&ClientMsg::ListFiles { folder: f });
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let ready: Vec<(u64, bool)> = self
            .needs
            .iter()
            .filter(|n| n.rows.iter().all(|r| self.present(r)) && !self.fetching(n))
            .map(|n| (n.tab, n.run_after))
            .collect();
        for (tab, run) in ready {
            self.needs.retain(|n| n.tab != tab);
            // (in its own workflow, whichever is shown)
            self.lend(tab, |a| {
                if run {
                    a.set_status("The models are in place: running.", false);
                    a.run(now);
                } else {
                    a.set_status("The models are in place: ready to run.", false);
                }
            });
        }
        let Some(need) = self.need() else { return };
        if !need.shown {
            let engine: Vec<&pixelago_protocol::FetchItem> = self
                .engine_fetches_of(need)
                .filter(|f| super::fetches::under_way(f))
                .collect();
            if !engine.is_empty() {
                let (done, total) = engine
                    .iter()
                    .fold((0, 0), |(d, t), f| (d + f.done, t + f.size.unwrap_or(0)));
                self.tab_mut().status = format!("Downloading models: {} of {}", size(done), size(total));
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

    /// The engine's fetches of the files `need` lists (protocol 18).
    fn engine_fetches_of(&self, need: &Need) -> impl Iterator<Item = &pixelago_protocol::FetchItem> {
        let paths: Vec<&'static str> = need
            .rows
            .iter()
            .filter_map(|r| fetchable(&r.file))
            .map(|d| d.file)
            .collect();
        self.files
            .fetches
            .iter()
            .filter(move |f| paths.contains(&f.path.as_str()))
    }

    /// Files `need` lists are being fetched (by the engine, or by this app).
    fn fetching(&self, need: &Need) -> bool {
        if self.engine_fetches_of(need).any(super::fetches::under_way) {
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        return need.fetch.as_ref().is_some_and(|f| !f.progress().finished);
        #[cfg(target_arch = "wasm32")]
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
                    format!("carrying on from {} downloaded before", size(f.done)),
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
            let p = self.need()?.fetch.as_ref()?.progress();
            let f = p.files.iter().find(|f| f.file == r.file)?;
            let frac = (f.done as f32 / f.total.max(1) as f32).clamp(0.0, 1.0);
            let (text, color) = match &f.state {
                State::Waiting => (format!("waiting · {}", size(f.total)), theme::faint()),
                State::Resuming => (
                    format!("carrying on from {} downloaded before", size(f.done)),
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
        let Some(need) = self.need() else { return };
        let fetching = self.fetching(need);
        let progress: Vec<Option<(f32, String, egui::Color32)>> =
            need.rows.iter().map(|r| self.row_progress(r)).collect();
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
        let shown = egui::Window::new("Models this workflow needs")
            .collapsible(false)
            .resizable(false)
            .default_width(500.0)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_max_width(500.0);
                let hand = missing.iter().filter(|k| fetchable(&need.rows[**k].file).is_none()).count();
                let intro = if !can_fetch {
                    "You don't have the models below yet. Put them in the engine's models folder (each has its link); they are ticked off here as they arrive.".to_string()
                } else if hand == 0 {
                    "You don't have the models below yet. Pixelago can download them into your models folder. You only need to do this once.".to_string()
                } else if hand == missing.len() {
                    "You don't have the models below yet, and have to get them yourself. They are ticked off here as they arrive.".to_string()
                } else {
                    format!("You don't have the models below yet. Pixelago can download them into your models folder, except for {} you have to get yourself.", crate::words::count(hand, "file", "files"))
                };
                ui.label(RichText::new(intro).color(theme::text_body()));
                ui.add_space(10.0);
                // (a long list scrolls, so the buttons stay on screen)
                let tall = (ctx.content_rect().height() - 340.0).max(140.0);
                egui::ScrollArea::vertical().max_height(tall).auto_shrink([false, true]).show(ui, |ui| {
                for (k, r) in need.rows.iter().enumerate() {
                    if k > 0 {
                        ui.separator();
                    }
                    let d: Option<&Download> = known(&r.file);
                    let gated = d.is_some_and(|d| d.gated);
                    // the files that can stand in for the one the workflow names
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
                                                ui.label(small("Pixelago has no download for this file: add it yourself".into()));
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
                });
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
                        ui.label(RichText::new("From Hugging Face, each checked once downloaded. Licences:").size(11.5).color(theme::faint()));
                        for d in &repos {
                            ui.hyperlink_to(RichText::new(d.repo.trim_start_matches("Comfy-Org/")).size(11.5), d.page());
                        }
                    }
                });
                if can_fetch {
                    ui.horizontal(|ui| {
                        // (said before the download fails for it)
                        let (text, color) = match free {
                            Some(b) if b < to_fetch && !fetching => (
                                format!("Not enough space: {} to download, {} free", size(to_fetch), size(b)),
                                theme::err_text(),
                            ),
                            Some(b) => (format!("{} to download · {} free", size(to_fetch), size(b)), theme::faint()),
                            None => (format!("{} to download", size(to_fetch)), theme::faint()),
                        };
                        ui.label(RichText::new(text).size(11.5).color(color));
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
                        ui.checkbox(&mut run_after, RichText::new("Run when ready").size(11.5).color(theme::muted()));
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
            let Some(need) = self.need_mut() else { break };
            let r = &mut need.rows[k];
            r.file = file.clone();
            r.fetch = fetchable(&file).is_some();
            let inputs: Vec<(u32, String)> = std::iter::once((r.node, r.input.clone()))
                .chain(r.also.clone())
                .collect();
            for (node, input) in inputs {
                if let Some(n) = self.tab_mut().graph.node_mut(node) {
                    n.lits.insert(input, Input::Text(file.clone()));
                }
            }
            self.sync_json();
        }
        let Some(need) = self.need_mut() else { return };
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
            let wanted: Vec<&'static Download> = self
                .need()
                .iter()
                .flat_map(|n| &n.rows)
                .filter(|r| r.fetch && !self.present(r))
                .filter_map(|r| fetchable(&r.file))
                .collect();
            if start {
                if let Some(need) = self.need_mut() {
                    need.next_poll = now;
                }
                for d in &wanted {
                    self.fetch_model(d.file, &d.url(), Some(d.size), Some(d.sha256.to_string()));
                }
            }
            if stop {
                let under: Vec<String> = self
                    .need()
                    .into_iter()
                    .flat_map(|n| self.engine_fetches_of(n))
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
            let items: Vec<crate::model_fetch::Item> = self
                .need()
                .iter()
                .flat_map(|n| &n.rows)
                .filter(|r| r.fetch && !self.present(r))
                .filter_map(|r| fetchable(&r.file))
                .map(crate::model_fetch::Item::of)
                .collect();
            let Some(need) = self.need_mut() else { return };
            if stop && let Some(f) = &need.fetch {
                f.stop();
            }
            if start && let Some(dir) = dir {
                need.fetch = Some(crate::model_fetch::Fetch::start(dir, items));
                need.next_poll = now;
            }
        }
        let _ = (start, stop, now);
        if close {
            let here = self.here();
            self.needs.retain(|n| n.tab != here);
            self.set_status("Some models are missing: Run offers to download them again.", false);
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

    /// An app connected to an engine of file loaders, whose models folder is empty but for `have`.
    fn connected(have: &[&str]) -> App {
        use pixelago_protocol::{InputKind, InputSpec, NodeTypeSpec};
        let loader = |name: &str, folder: &str| NodeTypeSpec {
            name: name.into(),
            inputs: vec![InputSpec {
                name: "file".into(),
                kind: InputKind::Text,
                ui: pixelago_protocol::InputUi {
                    folder: Some(folder.into()),
                    ..Default::default()
                },
            }],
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
        let mut a = App::with(
            super::super::shell::Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:1".into(),
            super::super::Test::default(),
        );
        a.catalog = vec![loader("LoadVAE", "vae"), loader("Lora", "loras")];
        a.cat = crate::editor::catalog_map(&a.catalog);
        a.connected = true;
        for f in ["vae", "loras"] {
            let there = have.iter().filter(|h| h.starts_with(f)).map(|h| h.to_string());
            a.shared.files.insert(f.into(), there.collect());
        }
        a
    }

    fn open(a: &mut App, files: &[&str]) {
        let nodes: Vec<_> = files
            .iter()
            .enumerate()
            .map(|(k, f)| {
                let kind = if f.starts_with("vae") { "LoadVAE" } else { "Lora" };
                serde_json::json!({"id": k + 1, "type": kind, "inputs": {"file": f}})
            })
            .collect();
        a.open_tab();
        a.open_value(Some("w".into()), &serde_json::json!({"nodes": nodes}));
        a.opened_now();
    }

    const VAE: &str = "vae/ae.safetensors";
    const LORA: &str = "loras/krea2_style_reference.safetensors";

    /// Opening a workflow that lacks models shows them, each file once, without asking for a run; one that lacks
    /// none shows nothing, and neither does one whose folders are not listed yet.
    #[test]
    fn opening_a_workflow_shows_the_models_it_lacks() {
        let ctx = egui::Context::default();
        let mut a = connected(&[VAE]);
        open(&mut a, &[VAE]);
        a.models_frame(&ctx, 0.0);
        assert!(a.need().is_none());

        let mut a = connected(&[]);
        a.shared.files.remove("vae");
        open(&mut a, &[VAE, VAE]);
        a.look_over_opened(0.0);
        assert!(a.need().is_none(), "the engine has not said what it has");
        a.shared.files.insert("vae".into(), vec![]);
        a.look_over_opened(0.0);
        let need = a.need().unwrap();
        assert!(need.shown && !need.run_after);
        assert_eq!((need.rows.len(), need.rows[0].also.len()), (1, 1));
        // put off, it is not shown again by itself
        a.needs.clear();
        a.look_over_opened(1.0);
        assert!(a.need().is_none());
    }

    /// The list follows the workflow: another one opened in its tab has its own, and a file changed on its node is no
    /// longer asked for.
    #[test]
    fn the_list_follows_the_workflow() {
        let ctx = egui::Context::default();
        let mut a = connected(&[]);
        open(&mut a, &[VAE, LORA, LORA]);
        a.look_over_opened(0.0);
        assert_eq!(a.need().unwrap().rows.len(), 2);
        let pick = |a: &mut App, id: u32| {
            let n = a.tab_mut().graph.node_mut(id).unwrap();
            n.lits
                .insert("file".into(), Input::Text("loras/other.safetensors".into()));
        };
        let left = |a: &App| -> Vec<(u32, String)> {
            let rows = &a.need().unwrap().rows;
            rows.iter().map(|r| (r.node, r.file.clone())).collect()
        };
        a.need_mut().unwrap().shown = false;
        pick(&mut a, 2);
        a.models_frame(&ctx, 1.0);
        assert_eq!(left(&a), [(1, VAE.to_string()), (3, LORA.to_string())]);
        pick(&mut a, 3);
        a.models_frame(&ctx, 2.0);
        assert_eq!(left(&a), [(1, VAE.to_string())]);
        // another workflow in the same tab
        a.open_value(
            None,
            &serde_json::json!({"nodes": [{"id": 1, "type": "Lora", "inputs": {"file": LORA}}]}),
        );
        a.opened_now();
        a.look_over_opened(3.0);
        assert_eq!(left(&a), [(1, LORA.to_string())]);
        assert!(!a.need().unwrap().run_after);
    }

    /// Each workflow has its own list, and what waits on it happens there, whichever workflow is shown.
    #[test]
    fn each_workflow_waits_for_its_own_models() {
        let ctx = egui::Context::default();
        let mut a = connected(&[]);
        open(&mut a, &[VAE]);
        a.look_over_opened(0.0);
        let first = a.here();
        // (Run asked, and hidden to wait)
        a.run(0.0);
        assert!(a.need().unwrap().run_after);
        a.need_mut().unwrap().shown = false;
        open(&mut a, &[LORA]);
        a.look_over_opened(0.0);
        let second = a.here();
        assert_ne!(first, second);
        assert_eq!(a.need().unwrap().rows[0].file, LORA);
        assert!(!a.need().unwrap().run_after);
        a.need_mut().unwrap().shown = false;
        // the first one's file arrives: the first one runs, the second still waits and stays the one shown
        a.shared.files.insert("vae".into(), vec![VAE.into()]);
        a.models_frame(&ctx, 1.0);
        assert_eq!(a.needs.iter().map(|n| n.tab).collect::<Vec<_>>(), [second]);
        assert_eq!(a.here(), second);
        let of = |a: &App, id: u64| a.tabs[a.tab_index(id).unwrap()].status.clone();
        assert_eq!(of(&a, first), "The models are in place: running.");
        // a workflow closed waits for nothing
        a.tab_mut().doc.saved = a.tab().graph.clone();
        a.close_tab(second);
        a.models_frame(&ctx, 2.0);
        assert!(a.needs.is_empty());
    }
}
