//! The document: graph files kept by the engine (Open, Save, Save as; a .json dropped on the window opens too), undo
//! and redo, and the clipboard (copy, cut, paste, duplicate, select all).
//!
//! Undo keeps whole graphs. A change is recorded once it settles: no button held and nothing changed for
//! `SETTLE` seconds, so a drag or a burst of typing is one step.

use super::ask::{self, Answer, Answers};
use crate::theme;
use egui::vec2;
use pixelago_protocol::ClientMsg;

use super::App;
use crate::editor::EGraph;

/// Seconds a graph must stay unchanged before the change is one undo step.
const SETTLE: f64 = 0.35;
/// Undo steps kept.
const DEPTH: usize = 200;

#[derive(Default)]
pub struct History {
    undo: Vec<EGraph>,
    redo: Vec<EGraph>,
    /// the graph as of the last recorded step
    committed: EGraph,
    /// the graph last frame, and when it last changed
    seen: EGraph,
    last_change: f64,
    /// the graph differs from `committed` (a change not yet a step)
    pending: bool,
}

#[derive(Default)]
pub struct Doc {
    /// the graph file's name in the engine's graphs folder, once opened or saved
    pub name: Option<String>,
    /// the graph as last opened or saved (unsaved changes are the difference)
    pub saved: EGraph,
    /// the graph differs from `saved` (worked out when the graph changes, not every frame)
    dirty: bool,
    open_window: bool,
    pub(super) save_window: bool,
    save_name: String,
    /// the name field takes the keyboard when the window opens
    focus_name: bool,
}

impl Doc {
    /// The graph differs from the one last saved or opened.
    pub fn unsaved_changes(&self) -> bool {
        self.dirty
    }

    /// The graph's file was deleted: the graph stays, untitled and unsaved, so saving asks for a name.
    pub fn orphan(&mut self) {
        self.name = None;
        self.saved = EGraph::default();
        self.dirty = true;
    }

    /// The graph's file came back (a delete undone): the tab takes its name again.
    pub fn adopt(&mut self, name: String, saved: EGraph, dirty: bool) {
        self.name = Some(name);
        self.saved = saved;
        self.dirty = dirty;
    }
}

impl App {
    /// Replaces the graph (a file opened, a preset, New): selection, job marks and pictures start afresh.
    pub(super) fn set_graph(&mut self, g: EGraph, fit: bool) {
        let t = self.tab_mut();
        t.graph = g;
        t.canvas.selected.clear();
        t.canvas.item = None;
        t.canvas.status.clear();
        t.canvas.progress.clear();
        t.canvas.problems.clear();
        t.canvas.graph_problems.clear();
        t.canvas.failed = None;
        t.canvas.pictures.clear();
        t.textures.clear();
        t.node_pic.clear();
        t.node_pic_tex.clear();
        t.node_files.clear();
        t.node_videos.clear();
        t.compared.clear();
        t.compared_tex.clear();
        t.canvas.compares.clear();
        if fit {
            self.tab_mut().canvas.fit_later();
        }
        // another graph: its nodes' families and its check are worked out afresh, whatever was worked out for the
        // one before (an opened graph's undo starts over, at the time an empty tab's did)
        self.resolving = None;
        self.live_again();
        self.sync_json();
    }

    /// Opens a graph file's contents (from the engine or dropped on the window).
    pub(super) fn open_value(&mut self, name: Option<String>, v: &serde_json::Value) {
        match EGraph::from_file(v, &self.cat) {
            Ok(g) => {
                self.set_graph(g, true);
                self.tab_mut().doc.saved = self.tab_mut().graph.clone();
                self.changed();
                self.set_status(&format!("Opened {}.", name.as_deref().unwrap_or("a workflow")), false);
                self.tab_mut().doc.name = name;
            }
            Err(e) => self.cannot_open(name.as_deref(), &e, Some(v)),
        }
    }

    /// A file that is no workflow (`v`, its JSON, if it was JSON): the card says so at the top of the canvas, telling
    /// a damaged Pixelago workflow (it carries the format's mark, `"pixelago"`) from another program's file; the
    /// console keeps the reader's words.
    pub(super) fn cannot_open(&mut self, name: Option<&str>, error: &str, v: Option<&serde_json::Value>) {
        let marked = |v: &serde_json::Value| v.get("pixelago").is_some();
        let damaged = v.is_some_and(|v| marked(v) || v.get("source").is_some_and(marked));
        let what = name.unwrap_or("the file");
        let said = if damaged {
            "a damaged Pixelago workflow"
        } else {
            "not a Pixelago workflow"
        };
        self.note(&format!("Cannot open {what}: {said} ({error})."), true);
        self.failure = Some(super::console::Failure::not_a_workflow(name, error, damaged));
    }

    /// The engine saved `name`. `sent` is the graph as it was sent: edits made since stay unsaved.
    pub(super) fn on_saved(&mut self, name: String, sent: Option<EGraph>) {
        self.set_status(&format!("Saved {name}."), false);
        self.tab_mut().doc.name = Some(name);
        self.tab_mut().doc.saved = sent.unwrap_or_else(|| self.tab_mut().graph.clone());
        self.changed();
        self.shared.want_files.insert("graphs".into());
        self.ask_files(true);
    }

    fn save_as(&mut self, name: &str) {
        let graph = serde_json::to_value(self.stacked().to_file(&self.cat)).unwrap_or_default();
        if let Some(c) = &mut self.conn {
            let id = c.send(&ClientMsg::SaveGraph {
                name: name.trim().to_string(),
                graph,
            });
            let (here, sent) = (self.here(), self.tab().graph.clone());
            self.wfs.saving(id, here, sent);
        }
    }

    pub(super) fn save(&mut self) {
        match self.tab().doc.name.clone() {
            // (a named graph that was never the engine's, as a file dropped on the window: asked first when the
            // engine has, or may have, another graph of that name, which saving would replace unseen)
            Some(n) if self.never_stored() && self.engine_may_have(&n) => self.show_save_window(),
            Some(n) => self.save_as(&n),
            None => self.show_save_window(),
        }
    }

    /// Nothing of the tab's graph is in the engine's folder: it was not opened from there, nor saved there (its
    /// saved state is the empty one a dropped file starts with).
    fn never_stored(&self) -> bool {
        self.tab().doc.saved == EGraph::default() && self.tab().graph != EGraph::default()
    }

    /// Whether the engine has a graph named `name`, as far as its list of them says (not listed yet: it may).
    fn engine_may_have(&self, name: &str) -> bool {
        self.shared
            .files
            .get("graphs")
            .is_none_or(|names| names.iter().any(|n| n == name.trim()))
    }

    pub(super) fn show_save_window(&mut self) {
        self.tab_mut().doc.save_name = self.tab_mut().doc.name.clone().unwrap_or_default();
        self.tab_mut().doc.save_window = true;
        self.tab_mut().doc.focus_name = true;
    }

    pub(super) fn show_open_window(&mut self) {
        self.shared.want_files.insert("graphs".into());
        self.ask_files(true);
        self.tab_mut().doc.open_window = true;
    }

    /// Works out what depends on the graph after it changed (the undo state, unsaved changes).
    pub(super) fn changed(&mut self) {
        let t = self.tab_mut();
        t.history.pending = t.graph != t.history.committed;
        t.doc.dirty = t.graph != t.doc.saved;
        self.wfs.touch();
    }

    /// The graph was filled in from itself (`resolve_nodes`: its nodes' families' settings at their defaults), which
    /// is no edit: the graph as saved, and as undo last saw and kept it, take what was filled in wherever they were
    /// the graph `before` it. An edit not yet seen or kept, or a change not saved, stays one.
    pub(super) fn worked_out(&mut self, before: &EGraph) {
        let t = self.tab_mut();
        let now = t.graph.clone();
        for was in [&mut t.doc.saved, &mut t.history.committed, &mut t.history.seen] {
            if was == before {
                *was = now.clone();
            }
        }
        self.changed();
    }

    /// Undo starts from the graph as it is (a graph opened in its own tab has nothing before it).
    pub(super) fn reset_history(&mut self) {
        self.tab_mut().history = History {
            committed: self.tab().graph.clone(),
            seen: self.tab().graph.clone(),
            ..Default::default()
        };
        self.changed();
    }

    /// The Open and Save as windows.
    pub(super) fn file_windows(&mut self, ctx: &egui::Context) {
        if self.tab().doc.open_window {
            let mut open = true;
            let mut pick = None;
            // (in the middle, as the app's other windows are: left to itself it opens over the menu bar)
            let shown = egui::Window::new("Open a workflow")
                .open(&mut open)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .default_size(vec2(320.0, 360.0))
                .show(ctx, |ui| {
                    match self.shared.files.get("graphs") {
                        Some(names) if !names.is_empty() => {
                            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                                for n in names {
                                    if ui
                                        .add(crate::theme::selectable(
                                            self.tab().doc.name.as_deref() == Some(n.as_str()),
                                            n,
                                        ))
                                        .clicked()
                                    {
                                        pick = Some(n.clone());
                                    }
                                }
                            });
                        }
                        Some(_) => {
                            ui.weak("No workflows saved yet.");
                        }
                        None => {
                            ui.weak("Asking the engine…");
                        }
                    }
                    ui.small("It opens in its own tab (one already open is shown).");
                });
            crate::theme::close_hover(ctx, &shown);
            if let Some(name) = pick {
                match self.tab_named(&name) {
                    Some(id) => self.activate(id),
                    None => {
                        if let Some(c) = &mut self.conn {
                            c.send(&ClientMsg::LoadGraph { name });
                        }
                    }
                }
                open = false;
            }
            self.tab_mut().doc.open_window = open;
        }
        if self.tab().doc.save_window {
            let mut open = true;
            let taken = self
                .shared
                .files
                .get("graphs")
                .is_some_and(|names| names.iter().any(|n| n == self.tab().doc.save_name.trim()));
            let named = !self.tab().doc.save_name.trim().is_empty();
            let answer = egui::Window::new("Save the workflow as")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    ui.set_width(ask::WIDTH);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.tab_mut().doc.save_name)
                            .margin(theme::FIELD_MARGIN)
                            .hint_text("Name")
                            .desired_width(f32::INFINITY),
                    );
                    if std::mem::take(&mut self.tab_mut().doc.focus_name) {
                        r.request_focus();
                    }
                    ui.add_space(2.0);
                    let (said, color) = match taken {
                        true => ("You have a workflow of this name: saving replaces it.", theme::WARN),
                        false => (
                            "Letters, digits, spaces, - _ and . (not first). A / puts it in a folder.",
                            theme::muted(),
                        ),
                    };
                    ui.label(egui::RichText::new(said).size(12.0).color(color));
                    Answers::new(if taken { "Replace" } else { "Save" })
                        .enabled(named)
                        .show(ui)
                })
                .and_then(|w| w.inner.flatten());
            if answer == Some(Answer::Main) {
                let n = self.tab().doc.save_name.clone();
                self.save_as(&n);
                open = false;
            } else if answer == Some(Answer::Cancel) {
                open = false;
                // not saved after all: a close waiting on it is called off
                let here = self.here();
                self.wfs.close_after_save.remove(&here);
            }
            self.tab_mut().doc.save_window = open;
        }
    }

    /// Records a settled change as an undo step.
    /// (The one comparison of the whole graph a frame: the rest is worked out only when it changed.)
    /// When the graph last changed (app time).
    pub(super) fn history_changed(&self) -> f64 {
        self.tab().history.last_change
    }

    pub(super) fn track_history(&mut self, ctx: &egui::Context, now: f64) {
        if self.tab().graph != self.tab().history.seen {
            self.tab_mut().history.seen = self.tab_mut().graph.clone();
            self.tab_mut().history.last_change = now;
            self.changed();
        }
        let held = ctx.input(|i| i.pointer.any_down());
        if self.tab().history.pending && !held && now - self.tab().history.last_change >= SETTLE {
            self.commit();
        } else if self.tab().history.pending {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(SETTLE));
        }
    }

    fn commit(&mut self) {
        let t = self.tab_mut();
        let h = &mut t.history;
        if t.graph == h.committed {
            h.pending = false;
            return;
        }
        h.pending = false;
        let prev = std::mem::replace(&mut h.committed, t.graph.clone());
        h.undo.push(prev);
        if h.undo.len() > DEPTH {
            h.undo.remove(0);
        }
        h.redo.clear();
    }

    pub(super) fn undo(&mut self) {
        self.commit();
        let t = self.tab_mut();
        let Some(g) = t.history.undo.pop() else { return };
        let cur = std::mem::replace(&mut t.graph, g);
        t.history.redo.push(cur);
        t.history.committed = t.graph.clone();
        // (`seen` left as it was: the next frame sees the change, so the check looks at the graph again)
        self.changed();
        let t = self.tab_mut();
        t.canvas.selected.retain(|id| t.graph.node(*id).is_some());
        self.sync_json();
    }

    pub(super) fn redo(&mut self) {
        self.commit();
        let t = self.tab_mut();
        let Some(g) = t.history.redo.pop() else { return };
        let cur = std::mem::replace(&mut t.graph, g);
        t.history.undo.push(cur);
        t.history.committed = t.graph.clone();
        // (`seen` left as it was: the next frame sees the change, so the check looks at the graph again)
        self.changed();
        let t = self.tab_mut();
        t.canvas.selected.retain(|id| t.graph.node(*id).is_some());
        self.sync_json();
    }

    /// Pastes a file's nodes (the clipboard's text) at the pointer, or beside the view's middle; selects them.
    fn paste_text(&mut self, ctx: &egui::Context, text: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
            return;
        };
        if v.get("nodes").is_none() {
            return;
        }
        let at = ctx
            .input(|i| i.pointer.hover_pos())
            .filter(|p| self.tab().canvas.last_rect().contains(*p))
            .map(|p| self.tab().canvas.to_canvas(p))
            .unwrap_or(self.tab().canvas.center());
        match self.tabs[self.cur].graph.paste(&v, at, &self.cat) {
            Ok(ids) if !ids.is_empty() => {
                self.tab_mut().canvas.selected = ids.iter().copied().collect();
                self.set_status(&format!("Pasted {} node(s).", ids.len()), false);
                self.sync_json();
            }
            Ok(_) => {}
            Err(e) => self.set_status(&format!("Cannot paste: {e}"), true),
        }
    }

    pub(super) fn selection(&self) -> Vec<u32> {
        self.tab()
            .canvas
            .selected
            .iter()
            .copied()
            .filter(|id| self.tab().graph.node(*id).is_some())
            .collect()
    }

    /// Undo has something to take back (a step, or a change not yet a step).
    pub(super) fn can_undo(&self) -> bool {
        !self.tab().history.undo.is_empty() || self.tab().history.pending
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.tab().history.redo.is_empty()
    }

    pub(super) fn select_all(&mut self) {
        self.tab_mut().canvas.selected = self.tab_mut().graph.nodes.iter().map(|n| n.id).collect();
    }

    /// A copy of the selected nodes, 40 px down and right, selected.
    pub(super) fn duplicate(&mut self) {
        let ids = self.selection();
        if ids.is_empty() {
            return;
        }
        let f = serde_json::to_value(self.tab().graph.fragment(&ids, &self.cat)).unwrap_or_default();
        let min = self
            .tab()
            .graph
            .nodes
            .iter()
            .filter(|n| ids.contains(&n.id))
            .fold(egui::pos2(f32::MAX, f32::MAX), |m, n| m.min(n.pos));
        if let Ok(new) = self.tabs[self.cur].graph.paste(&f, min + vec2(40.0, 40.0), &self.cat) {
            self.tab_mut().canvas.selected = new.into_iter().collect();
            self.sync_json();
        }
    }

    /// Keyboard shortcuts and the clipboard, when no text field has the keyboard.
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        // the clipboard arrives as events (Ctrl+C, X, V on every platform, and the browser's own copy and paste)
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                // (the console's text, when the console was pressed last)
                egui::Event::Copy if self.console.active => {
                    if let Some(text) = self.console.selected_text() {
                        ctx.copy_text(text);
                    }
                }
                egui::Event::Copy | egui::Event::Cut => {
                    let ids = self.selection();
                    if ids.is_empty() {
                        continue;
                    }
                    let text =
                        serde_json::to_string_pretty(&self.tab().graph.fragment(&ids, &self.cat)).unwrap_or_default();
                    ctx.copy_text(text);
                    if matches!(e, egui::Event::Cut) {
                        // (a locked node is copied but stays)
                        let t = self.tab_mut();
                        t.canvas.delete_selected(&mut t.graph);
                        self.sync_json();
                        self.set_status(&format!("Cut {} node(s).", ids.len()), false);
                    } else {
                        self.set_status(&format!("Copied {} node(s).", ids.len()), false);
                    }
                }
                egui::Event::Paste(text) => self.paste_text(ctx, &text),
                _ => {}
            }
        }
        // (the redo shortcuts first: Ctrl+Shift+Z also matches Ctrl+Z's logical keys otherwise)
        use crate::keys::{Action, pressed};
        if ctx.input_mut(|i| pressed(i, Action::Redo)) {
            self.redo();
        } else if ctx.input_mut(|i| pressed(i, Action::Undo)) {
            self.undo();
        }
        if ctx.input_mut(|i| pressed(i, Action::Save)) && self.connected {
            self.save();
        }
        if ctx.input_mut(|i| pressed(i, Action::Open)) && self.connected {
            self.show_open_window();
        }
        if self.console.active && ctx.input_mut(|i| pressed(i, Action::SelectAll)) {
            self.console.select_all();
        }
        // (the file browser's own, while it has the keyboard)
        if self.files.focused.is_some() {
            return;
        }
        if ctx.input_mut(|i| pressed(i, Action::SelectAll)) {
            self.select_all();
        }
        if ctx.input_mut(|i| pressed(i, Action::Duplicate)) {
            self.duplicate();
        }
    }
}
