//! Open workflows: a strip of tabs under the top bar, one for each open graph. Each tab keeps its own graph, view,
//! selection, undo, file name, job marks and last image, in its `TabState` (`tab.rs`); `App` keeps the tabs and the
//! index of the one it works on, so showing another tab changes the index and copies nothing. A job keeps to the tab
//! that ran it: its messages are applied to that tab's state even while another is shown (`lend`).
//!
//! Opening a graph (from the engine, a file, the history, an image, a preset) opens a tab, unless the one shown is
//! an untouched untitled one. Closing a tab with unsaved changes asks first. The open tabs, with their unsaved
//! changes, are kept between runs beside the settings (in the browser, in its local storage).

use super::ask::{self, Answer, Answers};
use std::collections::{HashMap, HashSet};

use egui::{Align, Layout, Rect, RichText, Sense, Stroke, pos2, vec2};
use serde::{Deserialize, Serialize};

use super::App;
use super::tab::TabState;
use crate::canvas::Canvas;
use crate::editor::EGraph;
use crate::theme;

/// The tab strip's own state (the tabs themselves are `App::tabs`).
pub struct Workflows {
    /// the next tab's number
    next: u64,
    /// a tab is lent for a job's message (`lend`): the shown tab is not changed meanwhile
    lent: bool,
    /// each of this window's jobs (not ended): its tab
    pub jobs: HashMap<u64, u64>,
    /// the tabs of jobs submitted and not yet numbered, by the number of the message that submitted each
    pub unnumbered: HashMap<u64, u64>,
    /// saves sent and not answered, by the number of the message that sent each: the tab and the graph as sent
    /// (later edits stay unsaved)
    saving: HashMap<u64, (u64, EGraph)>,
    /// tabs to close once saved
    pub close_after_save: HashSet<u64>,
    /// the tab whose "close without saving?" question is open
    closing: Option<u64>,
    /// the list's filter
    filter: String,
    /// a scroll of the strip to make, the strip's scroll as drawn, and how far it can scroll
    scroll: Option<f32>,
    offset: f32,
    max_offset: f32,
    /// bring the shown tab into view
    reveal: bool,
    /// the session was read (or there was none): from then on it is written
    pub restored: bool,
    session_dirty: bool,
    written: f64,
    /// the shown canvas's view as last looked at (a change is kept with the session)
    seen_view: (egui::Vec2, f32),
    /// its stacking as last looked at (`Canvas::raises`; a node raised is kept with the session too)
    seen_raises: u64,
}

impl Workflows {
    pub fn new() -> Workflows {
        Workflows {
            next: 2,
            lent: false,
            jobs: HashMap::new(),
            unnumbered: HashMap::new(),
            saving: HashMap::new(),
            close_after_save: HashSet::new(),
            closing: None,
            filter: String::new(),
            scroll: None,
            offset: 0.0,
            max_offset: 0.0,
            reveal: false,
            restored: false,
            session_dirty: false,
            written: 0.0,
            seen_view: (egui::Vec2::ZERO, 1.0),
            seen_raises: 0,
        }
    }

    pub fn lent(&self) -> bool {
        self.lent
    }

    pub fn touch(&mut self) {
        self.session_dirty = true;
    }

    /// A save of `graph` was sent for tab `tab`, in the message numbered `sent`.
    pub fn saving(&mut self, sent: u64, tab: u64, graph: EGraph) {
        self.saving.insert(sent, (tab, graph));
    }

    /// No answer will come for the saves sent (the connection ended): none waits, and no tab waits on one to close.
    pub fn forget_saves(&mut self) {
        self.saving.clear();
        self.close_after_save.clear();
    }
}

/// The form of the stored session this build writes (`Session::version`; absent, 0: before there was one). Each
/// tab's graph carries its own (the graph format's); this one is for the session's own fields, read by
/// `read_session`, should they change.
const SESSION_VERSION: u32 = 1;

/// The open tabs as stored between runs.
#[derive(Serialize, Deserialize)]
struct Session {
    #[serde(default)]
    version: u32,
    active: usize,
    tabs: Vec<SavedTab>,
}

#[derive(Serialize, Deserialize)]
struct SavedTab {
    name: Option<String>,
    graph: serde_json::Value,
    /// the graph as last saved or opened, when it differs from `graph` (unsaved changes)
    #[serde(default)]
    saved: Option<serde_json::Value>,
    /// the canvas's view as left: pan x, pan y, zoom (reopened as it was, not fitted)
    #[serde(default, deserialize_with = "finite_view")]
    view: Option<[f32; 3]>,
}

/// A stored view, if it is three numbers a canvas can show: anything else (a `null` where a number that was not
/// finite was written) is no view, and the tab fits its graph when reopened.
fn finite_view<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<[f32; 3]>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<[f32; 3]>(v)
        .ok()
        .filter(|v| v.iter().all(|x| x.is_finite())))
}

/// The stored session's tabs, each read by itself, and how many of them could not be read: one tab that does not
/// read costs that tab, not the others. None when the text is no session at all.
fn read_session(text: &str) -> Option<(usize, Vec<SavedTab>, usize)> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let stored = v.get("tabs")?.as_array()?;
    let tabs: Vec<SavedTab> = stored
        .iter()
        .filter_map(|t| serde_json::from_value(t.clone()).ok())
        .collect();
    let active = v.get("active").and_then(|a| a.as_u64()).unwrap_or(0) as usize;
    let lost = stored.len() - tabs.len();
    Some((active, tabs, lost))
}

/// What a tab shows: its name, unsaved changes, a job of it running, jobs of it waiting.
struct Look {
    id: u64,
    name: String,
    dirty: bool,
    running: bool,
    queued: bool,
}

/// A small square button with a painted icon (the fonts lack some glyphs).
#[derive(Clone, Copy)]
enum Icon {
    Plus,
    List,
}

fn icon_button(ui: &mut egui::Ui, icon: Icon, enabled: bool, tip: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), if enabled { Sense::click() } else { Sense::hover() });
    let resp = resp.on_hover_text(tip);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(r, 5.0, theme::raised());
    }
    let c = if !enabled {
        theme::hair_strong()
    } else if resp.hovered() {
        theme::text()
    } else {
        theme::muted()
    };
    let s = Stroke::new(1.5, c);
    let m = r.center();
    let p = ui.painter();
    match icon {
        Icon::Plus => {
            p.line_segment([m - vec2(5.0, 0.0), m + vec2(5.0, 0.0)], s);
            p.line_segment([m - vec2(0.0, 5.0), m + vec2(0.0, 5.0)], s);
        }
        Icon::List => {
            p.line_segment([m + vec2(-4.5, -2.0), m + vec2(0.0, 2.5)], s);
            p.line_segment([m + vec2(0.0, 2.5), m + vec2(4.5, -2.0)], s);
        }
    }
    resp
}

/// The panel's colour fading out across `r`: from its left edge (`from_left`) or its right.
fn fade(p: &egui::Painter, r: Rect, from_left: bool) {
    let solid = theme::panel();
    let clear = egui::Color32::from_rgba_premultiplied(0, 0, 0, 0);
    let (l, rt) = if from_left { (solid, clear) } else { (clear, solid) };
    let mut m = egui::Mesh::default();
    for (pos, c) in [
        (r.left_top(), l),
        (r.right_top(), rt),
        (r.right_bottom(), rt),
        (r.left_bottom(), l),
    ] {
        m.colored_vertex(pos, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

/// A cross, painted (×), in `r`.
fn cross(p: &egui::Painter, r: Rect, c: egui::Color32) {
    let m = r.center();
    let s = Stroke::new(1.4, c);
    p.line_segment([m + vec2(-3.5, -3.5), m + vec2(3.5, 3.5)], s);
    p.line_segment([m + vec2(-3.5, 3.5), m + vec2(3.5, -3.5)], s);
}

impl App {
    /// The tab worked on: the one shown, or while a job's message is applied, that job's (`lend`).
    pub(super) fn tab(&self) -> &TabState {
        &self.tabs[self.cur]
    }

    pub(super) fn tab_mut(&mut self) -> &mut TabState {
        &mut self.tabs[self.cur]
    }

    /// The number of the tab worked on.
    pub(super) fn here(&self) -> u64 {
        self.tab().id
    }

    /// Where tab `id` is in the strip.
    pub(super) fn tab_index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Runs `f` on tab `id` (a job's message for a tab not shown): `tab()` is that tab meanwhile. A tab closed since
    /// is lent an empty state, so the job's bookkeeping still happens and its marks go nowhere.
    pub(super) fn lend<R>(&mut self, id: u64, f: impl FnOnce(&mut App) -> R) -> R {
        if id == self.here() {
            return f(self);
        }
        let (back, was) = (self.here(), self.wfs.lent);
        let closed = self.tab_index(id).is_none();
        if closed {
            self.tabs.push(TabState::new(id));
        }
        self.cur = self.tab_index(id).unwrap_or(self.tabs.len() - 1);
        self.wfs.lent = true;
        let r = f(self);
        if closed && let Some(k) = self.tab_index(id) {
            self.tabs.remove(k);
        }
        self.cur = self.tab_index(back).unwrap_or(0);
        self.wfs.lent = was;
        r
    }

    /// The tab a job's message belongs to.
    pub(super) fn job_tab(&self, job: Option<u64>) -> Option<u64> {
        job.and_then(|j| self.wfs.jobs.get(&j).copied())
    }

    /// Shows tab `id`.
    pub(super) fn activate(&mut self, id: u64) {
        if id == self.here() || self.wfs.lent {
            return;
        }
        let Some(k) = self.tab_index(id) else { return };
        self.cur = k;
        // the check looks at this graph afresh
        self.live_forget();
        self.wfs.reveal = true;
        self.wfs.touch();
    }

    /// Opens an empty tab after the last one, and shows it.
    pub(super) fn new_tab(&mut self) {
        if self.wfs.lent {
            return;
        }
        let id = self.wfs.next;
        self.wfs.next += 1;
        let mut t = TabState::new(id);
        // (drawn where the shown canvas is, until it is drawn itself)
        t.canvas = Canvas::placed_like(&self.tab().canvas);
        self.tabs.push(t);
        self.activate(id);
        self.sync_json();
        self.set_status("New workflow.", false);
    }

    /// Changes would be lost by closing the tab shown.
    fn unsaved(&self) -> bool {
        self.tab().unsaved()
    }

    /// The tab shown is an untitled one with nothing to lose and no jobs: an opened graph can take its place.
    fn pristine(&self) -> bool {
        self.tab().doc.name.is_none() && !self.unsaved() && !self.wfs.jobs.values().any(|t| *t == self.here())
    }

    /// The tab shown holds a graph the person opened or made (as one opened before the engine answered): what the
    /// app opens by itself as it starts, the stored workflows or the Templates window, does not take its place.
    pub(super) fn holds_a_graph(&self) -> bool {
        !self.pristine() || !self.tab().graph.nodes.is_empty()
    }

    /// Where a graph being opened goes: a new tab, unless the one shown is pristine. Its undo starts afresh once
    /// the graph is in (`opened`).
    pub(super) fn open_tab(&mut self) {
        if !self.pristine() {
            self.new_tab();
        }
    }

    /// A workflow was opened by the person in the tab shown: undo starts from it, and the models it lacks are offered.
    pub(super) fn opened_now(&mut self) {
        self.opened();
        // (what the workflow that was here waited for goes with it)
        let here = self.here();
        self.needs.retain(|n| n.tab != here);
        self.tab_mut().look_for_models = true;
    }

    /// A graph was opened in the tab shown: undo starts from it.
    pub(super) fn opened(&mut self) {
        self.reset_history();
        self.wfs.touch();
    }

    /// The tab of a graph of this name, if one is open.
    pub(super) fn tab_named(&self, name: &str) -> Option<u64> {
        self.tabs
            .iter()
            .find(|t| t.doc.name.as_deref() == Some(name))
            .map(|t| t.id)
    }

    /// Close was asked for tab `id`: closed at once, or (with unsaved changes) shown with a question.
    pub(super) fn ask_close(&mut self, id: u64) {
        if self.tab_index(id).is_some_and(|k| self.tabs[k].unsaved()) {
            self.activate(id);
            self.wfs.closing = Some(id);
        } else {
            self.close_tab(id);
        }
    }

    /// Closes tab `id` (the last one gives way to an empty one). Its jobs go on; their marks go nowhere.
    pub(super) fn close_tab(&mut self, id: u64) {
        let Some(k) = self.tab_index(id) else { return };
        self.wfs.close_after_save.remove(&id);
        if self.wfs.closing == Some(id) {
            self.wfs.closing = None;
        }
        if self.tabs.len() == 1 {
            self.new_tab();
        } else if k == self.cur {
            let next = self.tabs.get(k + 1).or(self.tabs.get(k.wrapping_sub(1))).map(|t| t.id);
            if let Some(n) = next {
                self.activate(n);
            }
        }
        // (the tab worked on stays: while lent, nothing is closed)
        if let Some(k) = self.tab_index(id).filter(|k| *k != self.cur) {
            let here = self.here();
            self.tabs.remove(k);
            self.cur = self.tab_index(here).unwrap_or(0);
        }
        self.wfs.touch();
    }

    /// The engine answered an error to the message numbered `re`: what waited on that message's answer no longer
    /// does. A save's tab does not take the graph sent as saved, nor close on it; a job's tab and an upload's node
    /// wait for nothing.
    pub(super) fn on_refused(&mut self, re: Option<u64>) {
        let Some(re) = re else { return };
        if let Some((tab, _)) = self.wfs.saving.remove(&re) {
            self.wfs.close_after_save.remove(&tab);
        }
        self.wfs.unnumbered.remove(&re);
        self.runs.unnumbered.remove(&re);
        self.uploads.remove(&re);
    }

    /// The engine saved a graph, answering the message numbered `re`: the tab that asked takes the name (and closes,
    /// if that was waiting on it).
    pub(super) fn on_saved_routed(&mut self, name: String, re: Option<u64>) {
        self.remember_recent(&name);
        let (id, sent) = match re.and_then(|r| self.wfs.saving.remove(&r)) {
            Some((id, g)) => (id, Some(g)),
            None => (self.here(), None),
        };
        self.lend(id, |a| a.on_saved(name, sent));
        self.wfs.touch();
        if self.wfs.close_after_save.remove(&id) {
            self.close_tab(id);
        }
    }

    fn looks(&self) -> Vec<Look> {
        let running = self.job_tab(self.runs.current);
        self.tabs
            .iter()
            .map(|t| Look {
                id: t.id,
                name: t.doc.name.clone().unwrap_or_else(|| "untitled".into()),
                dirty: t.unsaved(),
                running: running == Some(t.id),
                queued: self.wfs.jobs.values().any(|j| *j == t.id),
            })
            .collect()
    }

    /// The strip of open workflows, under the top bar; and the question before closing one with unsaved changes.
    pub(super) fn workflow_strip(&mut self, root: &mut egui::Ui) {
        let looks = self.looks();
        let mut pick: Option<u64> = None;
        let mut close: Option<u64> = None;
        let mut add = false;
        let mut templates = false;
        let overflow = self.wfs.max_offset > 0.5;
        egui::Panel::top("workflows")
            .exact_size(34.0)
            .frame(egui::Frame::NONE.fill(theme::panel()).inner_margin(egui::Margin {
                left: 8,
                right: 8,
                top: 0,
                bottom: 0,
            }))
            .show(root, |ui| {
                let full = ui.max_rect();
                ui.painter().hline(
                    full.expand2(vec2(8.0, 0.0)).x_range(),
                    full.top() + 0.5,
                    Stroke::new(1.0, theme::hair()),
                );
                ui.painter().hline(
                    full.expand2(vec2(8.0, 0.0)).x_range(),
                    full.bottom() - 0.5,
                    Stroke::new(1.0, theme::hair()),
                );
                // the tabs, then + and Templates right after the last (at the strip's end once they overflow), then
                // (overflowing) the list at the right. The strip scrolls sideways with the wheel or a trackpad; a fade at an edge says
                // there are more tabs beyond it
                // (+ and Templates, with the gaps before and between them)
                const START_W: f32 = 4.0 + 24.0 + 6.0 + 84.0;
                let controls = if overflow { 26.0 + 6.0 } else { 0.0 };
                let strip = Rect::from_min_max(full.min, pos2(full.max.x - controls - START_W, full.max.y));
                let ctl = Rect::from_min_max(pos2(full.max.x - controls, full.min.y), full.max);

                // the tabs
                let mut tabs_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(strip)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                // a plain wheel scrolls it sideways (a trackpad's sideways swipe does too)
                tabs_ui.style_mut().always_scroll_the_only_direction = true;
                let mut sa = egui::ScrollArea::horizontal()
                    .id_salt("workflow tabs")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .max_width(strip.width());
                if let Some(x) = self.wfs.scroll.take() {
                    sa = sa.horizontal_scroll_offset(x);
                }
                let reveal = std::mem::take(&mut self.wfs.reveal);
                let here = self.here();
                let mut rects: Vec<Rect> = Vec::new();
                let mut dragged: Option<(usize, f32)> = None;
                let out = sa.show(&mut tabs_ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for l in &looks {
                            let on = l.id == here;
                            let font = egui::FontId::proportional(12.5);
                            let lead = (l.running || l.queued) as u8 as f32 * 14.0 + l.dirty as u8 as f32 * 12.0;
                            let text_w = ui
                                .painter()
                                .layout_no_wrap(l.name.clone(), font.clone(), theme::text())
                                .size()
                                .x;
                            let w = (10.0 + lead + text_w + 8.0 + 18.0 + 4.0).clamp(96.0, 220.0);
                            // a drag moves the tab along the strip
                            // (its id is the tab's, not its place: a drag stays with the tab as it moves)
                            let (_, r) = ui.allocate_space(vec2(w, 26.0));
                            let resp = ui.interact(r, egui::Id::new(("workflow tab", l.id)), Sense::click_and_drag());
                            rects.push(r);
                            if resp.drag_started() {
                                pick = Some(l.id);
                            }
                            // (and on release: the last move may come with it)
                            if resp.dragged() || resp.drag_stopped() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                if let Some(p) = ui.ctx().pointer_latest_pos() {
                                    dragged = Some((rects.len() - 1, p.x));
                                }
                            }
                            let xr = Rect::from_center_size(pos2(r.max.x - 13.0, r.center().y), vec2(18.0, 18.0));
                            let x = ui
                                .interact(xr, ui.id().with(("close workflow", l.id)), Sense::click())
                                .on_hover_text("Close");
                            let hover = resp.hovered() || x.hovered();
                            let p = ui.painter();
                            if on {
                                p.rect_filled(r, 5.0, theme::raised_hi());
                                p.hline(
                                    r.shrink2(vec2(8.0, 0.0)).x_range(),
                                    r.bottom() - 1.0,
                                    Stroke::new(2.0, theme::accent()),
                                );
                            } else if hover {
                                p.rect_filled(r, 5.0, theme::raised());
                            }
                            let mut cx = r.left() + 10.0;
                            if l.running {
                                egui::Spinner::new().size(10.0).color(theme::accent()).paint_at(
                                    ui,
                                    Rect::from_center_size(pos2(cx + 5.0, r.center().y), vec2(10.0, 10.0)),
                                );
                                cx += 14.0;
                            } else if l.queued {
                                p.circle_filled(pos2(cx + 4.0, r.center().y), 3.0, theme::accent());
                                cx += 14.0;
                            }
                            if l.dirty {
                                p.circle_filled(
                                    pos2(cx + 3.0, r.center().y),
                                    3.0,
                                    if on { theme::text_body() } else { theme::muted() },
                                );
                                cx += 12.0;
                            }
                            let room = (xr.left() - 4.0 - cx).max(10.0);
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                l.name.clone(),
                                font,
                                if on {
                                    theme::text()
                                } else if hover {
                                    theme::text_body()
                                } else {
                                    theme::muted()
                                },
                            );
                            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                            let g = p.layout_job(job);
                            p.galley(pos2(cx, r.center().y - g.size().y / 2.0), g, theme::text());
                            if x.hovered() {
                                p.rect_filled(xr, 4.0, theme::hair_strong());
                            }
                            cross(
                                p,
                                xr,
                                if x.hovered() {
                                    theme::text()
                                } else if on || hover {
                                    theme::muted()
                                } else {
                                    theme::faint()
                                },
                            );
                            let tip = format!(
                                "{}{}{}",
                                l.name,
                                if l.dirty { " · unsaved changes" } else { "" },
                                if l.running {
                                    " · running"
                                } else if l.queued {
                                    " · queued"
                                } else {
                                    ""
                                }
                            );
                            let resp = resp.on_hover_text(tip);
                            if x.clicked() || resp.middle_clicked() {
                                close = Some(l.id);
                            } else if resp.clicked() {
                                pick = Some(l.id);
                            }
                            if on && reveal {
                                resp.scroll_to_me(None);
                            }
                        }
                    });
                });
                self.wfs.offset = out.state.offset.x;
                self.wfs.max_offset = (out.content_size.x - out.inner_rect.width()).max(0.0);
                // the layout depends on whether the tabs overflow (last frame's answer): once it changes, or a tab was
                // brought into view, draw again
                if (self.wfs.max_offset > 0.5) != overflow || reveal {
                    ui.ctx().request_repaint();
                }
                let view = out.inner_rect;
                if self.wfs.offset > 0.5 {
                    fade(
                        ui.painter(),
                        Rect::from_min_size(view.left_top(), vec2(28.0, view.height())),
                        true,
                    );
                }
                if self.wfs.offset < self.wfs.max_offset - 0.5 {
                    fade(
                        ui.painter(),
                        Rect::from_min_max(pos2(view.right() - 28.0, view.top()), view.right_bottom()),
                        false,
                    );
                }

                // a dragged tab moves past each tab whose middle the pointer passes; near either end of the strip, the
                // strip scrolls
                if let Some((k, x)) = dragged {
                    // its place: after every other tab whose middle the pointer has passed
                    let to = rects
                        .iter()
                        .enumerate()
                        .filter(|(i, r)| *i != k && r.center().x < x)
                        .count();
                    if to != k && to < self.tabs.len() {
                        let here = self.here();
                        let t = self.tabs.remove(k);
                        self.tabs.insert(to, t);
                        self.cur = self.tab_index(here).unwrap_or(0);
                        self.wfs.touch();
                    }
                    let edge = out.inner_rect;
                    if x < edge.left() + 16.0 {
                        self.wfs.scroll = Some((self.wfs.offset - 8.0).max(0.0));
                    } else if x > edge.right() - 16.0 {
                        self.wfs.scroll = Some((self.wfs.offset + 8.0).min(self.wfs.max_offset));
                    }
                    ui.ctx().request_repaint();
                }

                // + right after the last tab, and Templates beside it: the two ways to start a workflow
                let end = rects
                    .last()
                    .map_or(full.left(), |r| r.right())
                    .min(out.inner_rect.right());
                let plus = Rect::from_min_size(pos2(end + 4.0, full.min.y), vec2(24.0, full.height()));
                let mut pu = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(plus)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                if icon_button(&mut pu, Icon::Plus, true, "New workflow").clicked() {
                    add = true;
                }
                let beside = Rect::from_min_size(pos2(plus.right() + 6.0, full.min.y), vec2(84.0, full.height()));
                let mut tu = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(beside)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                templates = tu
                    .button("Templates")
                    .on_hover_text(format!(
                        "Workflows to start from ({})",
                        crate::keys::label(crate::keys::Action::Templates)
                    ))
                    .clicked();

                // once tabs overflow: the list of every tab
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(ctl)
                        .layout(Layout::right_to_left(Align::Center)),
                );
                c.spacing_mut().item_spacing.x = 2.0;
                if overflow {
                    let list = icon_button(&mut c, Icon::List, true, "Every open workflow");
                    egui::Popup::menu(&list)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .width(280.0)
                        .show(|ui| {
                            let f = ui.add(
                                egui::TextEdit::singleline(&mut self.wfs.filter)
                                    .margin(crate::theme::FIELD_MARGIN)
                                    .hint_text("Filter")
                                    .desired_width(f32::INFINITY),
                            );
                            if list.clicked() {
                                f.request_focus();
                            }
                            ui.add_space(4.0);
                            let q = self.wfs.filter.to_lowercase();
                            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                                for l in looks
                                    .iter()
                                    .filter(|l| q.is_empty() || l.name.to_lowercase().contains(&q))
                                {
                                    let (r, resp) =
                                        ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
                                    let xr =
                                        Rect::from_center_size(pos2(r.max.x - 13.0, r.center().y), vec2(18.0, 18.0));
                                    let x = ui
                                        .interact(xr, ui.id().with(("list close", l.id)), Sense::click())
                                        .on_hover_text("Close");
                                    let p = ui.painter();
                                    if l.id == here {
                                        p.rect_filled(r, 5.0, theme::raised_hi());
                                    } else if resp.hovered() || x.hovered() {
                                        p.rect_filled(r, 5.0, theme::raised());
                                    }
                                    let mut cx = r.left() + 8.0;
                                    if l.running {
                                        egui::Spinner::new().size(10.0).color(theme::accent()).paint_at(
                                            ui,
                                            Rect::from_center_size(pos2(cx + 5.0, r.center().y), vec2(10.0, 10.0)),
                                        );
                                    } else if l.queued {
                                        p.circle_filled(pos2(cx + 4.0, r.center().y), 3.0, theme::accent());
                                    }
                                    cx += 14.0;
                                    if l.dirty {
                                        p.circle_filled(pos2(cx + 3.0, r.center().y), 3.0, theme::muted());
                                    }
                                    cx += 12.0;
                                    let mut job = egui::text::LayoutJob::simple_singleline(
                                        l.name.clone(),
                                        egui::FontId::proportional(12.5),
                                        if l.id == here {
                                            theme::text()
                                        } else {
                                            theme::text_body()
                                        },
                                    );
                                    job.wrap =
                                        egui::text::TextWrapping::truncate_at_width((xr.left() - 4.0 - cx).max(10.0));
                                    let g = p.layout_job(job);
                                    p.galley(pos2(cx, r.center().y - g.size().y / 2.0), g, theme::text());
                                    if x.hovered() {
                                        p.rect_filled(xr, 4.0, theme::hair_strong());
                                    }
                                    cross(p, xr, if x.hovered() { theme::text() } else { theme::faint() });
                                    if x.clicked() {
                                        close = Some(l.id);
                                    } else if resp.clicked() {
                                        pick = Some(l.id);
                                        ui.close();
                                    }
                                }
                            });
                        });
                }
            });
        if let Some(id) = pick {
            self.activate(id);
        }
        if let Some(id) = close {
            self.ask_close(id);
        }
        if add {
            self.new_workflow();
        }
        if templates {
            self.show_templates(!self.tpl.shown);
        }
        self.close_question(root.ctx());
    }

    /// Ctrl+Tab and Ctrl+Shift+Tab: the next and the previous tab; Ctrl+N a new one, Ctrl+W close the one shown;
    /// Ctrl+Q quit (natively; a browser keeps these keys).
    pub(super) fn tab_keys(&mut self, ctx: &egui::Context) {
        use crate::keys::{Action, pressed};
        // Ctrl+N a new workflow, Ctrl+W close the one shown (natively: a browser keeps these keys)
        #[cfg(not(target_arch = "wasm32"))]
        if !ctx.egui_wants_keyboard_input() {
            if ctx.input_mut(|i| pressed(i, Action::New)) {
                self.new_workflow();
            }
            if ctx.input_mut(|i| pressed(i, Action::Close)) {
                let id = self.here();
                self.ask_close(id);
            }
        }
        // Ctrl+Q quits (natively), even from a text field
        #[cfg(not(target_arch = "wasm32"))]
        if ctx.input_mut(|i| pressed(i, Action::Quit)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let back = ctx.input_mut(|i| pressed(i, Action::PrevTab));
        let fwd = !back && ctx.input_mut(|i| pressed(i, Action::NextTab));
        if back || fwd {
            self.next_workflow(fwd);
        }
    }

    /// The next workflow's tab shown (`fwd`), or the one before; past the last, the first.
    pub(super) fn next_workflow(&mut self, fwd: bool) {
        let n = self.tabs.len();
        let k = self.cur;
        let to = if fwd { (k + 1) % n } else { (k + n - 1) % n };
        let id = self.tabs[to].id;
        self.activate(id);
    }

    /// The question before closing a tab with unsaved changes (it is shown meanwhile).
    fn close_question(&mut self, ctx: &egui::Context) {
        let Some(id) = self.wfs.closing else { return };
        if id != self.here() {
            self.wfs.closing = None;
            return;
        }
        let name = self.tab().doc.name.clone().unwrap_or_else(|| "untitled".into());
        let away = if self.connected {
            ""
        } else {
            "Not connected to an engine"
        };
        let answer = egui::Window::new(format!("Close {name}?"))
            .id(egui::Id::new("close workflow question"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -60.0))
            .show(ctx, |ui| {
                ui.set_width(ask::WIDTH);
                ui.label(RichText::new("It has changes that are not saved.").color(theme::text_body()));
                Answers::new("Save")
                    .enabled(self.connected)
                    .tip(away)
                    .other_loses("Don't save")
                    .show(ui)
            })
            .and_then(|w| w.inner.flatten());
        match answer {
            Some(Answer::Main) => {
                self.wfs.closing = None;
                self.wfs.close_after_save.insert(id);
                self.save();
            }
            Some(Answer::Other) => self.close_tab(id),
            Some(Answer::Cancel) => self.wfs.closing = None,
            None => {}
        }
    }

    /// Reads the stored session into tabs (once the catalog is in); answers whether there was one.
    pub(super) fn restore_session(&mut self) -> bool {
        self.wfs.restored = true;
        let Some(text) = crate::settings::load_session() else {
            return false;
        };
        self.restore_from(&text)
    }

    /// `restore_session` from the stored text. A graph opened before the engine answered (a file dropped on the
    /// window while it started) stays in its tab, and stays the one shown: the stored workflows open beside it.
    fn restore_from(&mut self, text: &str) -> bool {
        let text = text.to_string();
        let mine = self.holds_a_graph().then(|| self.here());
        // (what cannot be reopened is kept beside the session before the next write replaces it: work not saved
        // may be in it)
        let Some((active, tabs, mut lost)) = read_session(&text) else {
            crate::settings::keep_session_aside(&text);
            self.set_status(
                &format!(
                    "The workflows open last time could not be read; they are kept in {}.",
                    crate::settings::SESSION_ASIDE
                ),
                true,
            );
            return false;
        };
        // (only empty tabs never named: nothing to reopen, as on a first start)
        let blank = |t: &SavedTab| {
            t.name.is_none()
                && t.saved.is_none()
                && EGraph::from_file(&t.graph, &self.cat)
                    .is_ok_and(|g| g.nodes.is_empty() && g.notes.is_empty() && g.groups.is_empty())
        };
        if lost == 0 && tabs.iter().all(blank) {
            return false;
        }
        let mut ids = Vec::new();
        for t in tabs {
            let Ok(g) = EGraph::from_file(&t.graph, &self.cat) else {
                lost += 1;
                continue;
            };
            let saved = match &t.saved {
                Some(v) => EGraph::from_file(v, &self.cat).unwrap_or_default(),
                None => g.clone(),
            };
            if !ids.is_empty() || mine.is_some() {
                self.new_tab();
            }
            self.set_graph(g, true);
            if let Some([x, y, z]) = t.view {
                self.tab_mut().canvas.set_view(egui::vec2(x, y), z);
            }
            self.tab_mut().doc.name = t.name;
            self.tab_mut().doc.saved = saved;
            self.opened();
            self.changed();
            ids.push(self.here());
        }
        if lost > 0 {
            crate::settings::keep_session_aside(&text);
        }
        let Some(&first) = ids.get(active.min(ids.len().saturating_sub(1))) else {
            if lost > 0 {
                self.set_status(
                    &format!(
                        "The workflows open last time could not be read; they are kept in {}.",
                        crate::settings::SESSION_ASIDE
                    ),
                    true,
                );
            }
            return false;
        };
        self.activate(mine.unwrap_or(first));
        if lost > 0 {
            self.set_status(
                &format!(
                    "Reopened {}; {lost} could not be read (the stored session is kept in {}).",
                    crate::words::count(ids.len(), "workflow", "workflows"),
                    crate::settings::SESSION_ASIDE
                ),
                true,
            );
        } else {
            self.set_status(
                &format!("Reopened {}.", crate::words::count(ids.len(), "workflow", "workflows")),
                false,
            );
        }
        true
    }

    /// Stores the open tabs (at most once a second, once something changed; `force` at exit).
    pub(super) fn write_session(&mut self, ctx: Option<&egui::Context>, now: f64, force: bool) {
        // the shown tab's view moved (panned, zoomed, fitted): it is kept too
        let view = self.tab().canvas.view();
        let raises = self.tab().canvas.raises();
        if view != self.wfs.seen_view || raises != self.wfs.seen_raises {
            self.wfs.seen_view = view;
            self.wfs.seen_raises = raises;
            self.wfs.touch();
        }
        if !self.wfs.restored || !self.wfs.session_dirty || self.cat.is_empty() {
            return;
        }
        let wait = 1.0 - (now - self.wfs.written);
        if !force && wait > 0.0 {
            // (a frame comes then even if nothing else happens)
            if let Some(ctx) = ctx {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            }
            return;
        }
        self.wfs.session_dirty = false;
        self.wfs.written = now;
        let file = |g: &EGraph| serde_json::to_value(g.to_file(&self.cat)).unwrap_or_default();
        let tabs = self
            .tabs
            .iter()
            .map(|t| {
                let (pan, zoom) = t.canvas.view();
                SavedTab {
                    name: t.doc.name.clone(),
                    // (its nodes bottom to top: reopened, they stack as they were left)
                    graph: file(&t.canvas.stacked(&t.graph)),
                    saved: (t.graph != t.doc.saved).then(|| file(&t.doc.saved)),
                    // (a view still being fitted is not kept: the tab fits again when reopened)
                    view: (t.canvas.settled() && pan.x.is_finite() && pan.y.is_finite() && zoom.is_finite())
                        .then_some([pan.x, pan.y, zoom]),
                }
            })
            .collect();
        let active = self.cur;
        let text = serde_json::to_string(&Session {
            version: SESSION_VERSION,
            active,
            tabs,
        })
        .unwrap_or_default();
        if let Err(e) = crate::settings::save_session(&text) {
            self.set_status(&format!("Cannot keep the open workflows: {e}"), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{pos2, vec2};

    use super::super::{App, Test, shell::Shell};
    use crate::canvas::NodeStatus;
    use crate::settings::Settings;

    /// An app with no window and no engine: one empty tab.
    fn app() -> App {
        App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        )
    }

    /// Adds a node of `kind` to the tab worked on and lets the change settle into an undo step.
    fn add(a: &mut App, ctx: &egui::Context, now: &mut f64, kind: &str) -> u32 {
        let id = a.tabs[a.cur].graph.add(kind, pos2(0.0, 0.0), &a.cat);
        a.track_history(ctx, *now);
        *now += 1.0;
        a.track_history(ctx, *now);
        id
    }

    /// One tab that does not read costs that tab: the others reopen, and a view that is not numbers is no view. And a
    /// layout that puts a node at no finite place is not taken, so no such view is stored to begin with.
    #[test]
    fn a_session_is_read_tab_by_tab() {
        let text = r#"{"active": 1, "tabs": [
            {"name": "a", "graph": {"nodes": []}, "view": [null, 3.0, 1.0]},
            {"name": "b", "graph": {"nodes": []}, "saved": {"nodes": []}, "view": [1.0, 2.0, 0.5]},
            {"name": 7},
            {"name": null, "graph": {"nodes": []}}]}"#;
        let (active, tabs, lost) = super::read_session(text).unwrap();
        assert_eq!((active, tabs.len(), lost), (1, 3, 1));
        assert_eq!(tabs[0].view, None, "a null where a number was not finite");
        assert_eq!(tabs[1].view, Some([1.0, 2.0, 0.5]));
        assert_eq!((tabs[2].name.as_deref(), tabs[2].view), (None, None));
        assert!(super::read_session("{\"tabs\": tru").is_none());
        assert!(super::read_session("{}").is_none());
        // what the app writes reads back
        let whole = serde_json::to_string(&super::Session {
            version: super::SESSION_VERSION,
            active: 0,
            tabs,
        })
        .unwrap();
        assert!(matches!(super::read_session(&whole), Some((0, t, 0)) if t.len() == 3));
        let a = app();
        let far = serde_json::json!({"nodes": [{"id": 2, "type": "X", "inputs": {}}, {"id": 3, "type": "X", "inputs": {}}],
                                     "layout": {"2": [1e39, 0], "3": [10, 20]}});
        let g = crate::editor::EGraph::from_file(&far, &a.cat).unwrap();
        assert!(
            g.nodes.iter().all(|n| n.pos.x.abs() < 1e7 && n.pos.y.abs() < 1e7),
            "laid out instead"
        );
        let near = serde_json::json!({"nodes": [{"id": 3, "type": "X", "inputs": {}}], "layout": {"3": [10, 20]}});
        assert_eq!(
            crate::editor::EGraph::from_file(&near, &a.cat).unwrap().nodes[0].pos,
            pos2(10.0, 20.0)
        );
    }

    /// A graph opened before the engine answered is still there, and still shown, once the stored workflows reopen.
    #[test]
    fn restoring_the_session_keeps_a_graph_already_open() {
        let session = r#"{"active": 0, "tabs": [{"name": "stored", "graph": {"nodes": []}},
                                               {"name": "other", "graph": {"nodes": []}}]}"#;
        // an empty app: the first stored workflow takes the empty tab
        let mut a = app();
        assert!(a.restore_from(session));
        let names = |a: &App| {
            a.tabs
                .iter()
                .map(|t| t.doc.name.clone().unwrap_or_default())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&a), ["stored", "other"]);
        assert_eq!(a.tab().doc.name.as_deref(), Some("stored"));
        // a graph dropped on the window first: kept, and shown
        let mut a = app();
        let v = serde_json::json!({"nodes": [{"id": 1, "type": "X", "inputs": {}}]});
        a.open_value(Some("dropped".into()), &v);
        assert!(a.holds_a_graph());
        assert!(a.restore_from(session));
        assert_eq!(names(&a), ["dropped", "stored", "other"]);
        assert_eq!(a.tab().doc.name.as_deref(), Some("dropped"));
        assert_eq!(a.tab().graph.nodes.len(), 1, "its graph as it was");
    }

    /// A session of nothing but an empty, unnamed tab (closed before a template was chosen) is no session to reopen;
    /// a named one is.
    #[test]
    fn an_empty_session_is_nothing_to_reopen() {
        let mut a = app();
        assert!(!a.restore_from(r#"{"active":0,"tabs":[{"name":null,"graph":{"nodes":[]}}]}"#));
        assert!(a.restore_from(r#"{"active":0,"tabs":[{"name":"plan","graph":{"nodes":[]}}]}"#));
        assert_eq!(a.tab().doc.name.as_deref(), Some("plan"));
    }

    /// A first start shows the templates over an empty tab, but not over a graph opened meanwhile, nor when they are
    /// turned off.
    #[test]
    fn a_first_start_offers_the_templates() {
        let mut a = app();
        a.offer_templates();
        assert!(a.tpl.shown && a.tab().graph.nodes.is_empty());

        let mut a = app();
        a.open_value(
            Some("dropped".into()),
            &serde_json::json!({"nodes": [{"id": 1, "type": "X", "inputs": {}}]}),
        );
        a.offer_templates();
        assert!(!a.tpl.shown);

        let mut a = app();
        a.shell.settings.templates_on_new = false;
        a.offer_templates();
        assert!(!a.tpl.shown);
    }

    /// Save on a graph that was never the engine's (a file dropped on the window, named after the file) asks before
    /// it could replace the engine's graph of that name; one opened from the engine, or of a name it does not have,
    /// is saved without a question.
    #[test]
    fn a_dropped_graph_does_not_replace_the_engines_unasked() {
        let v = serde_json::json!({"nodes": [{"id": 1, "type": "X", "inputs": {}}]});
        let dropped = |graphs: Option<&[&str]>| {
            let mut a = app();
            a.open_value(Some("portrait".into()), &v);
            // (as a dropped file is opened: nothing of it is stored)
            a.tab_mut().doc.saved = Default::default();
            if let Some(g) = graphs {
                a.shared
                    .files
                    .insert("graphs".into(), g.iter().map(|n| n.to_string()).collect());
            }
            a.save();
            a.tab().doc.save_window
        };
        assert!(
            dropped(Some(&["landscape", "portrait"])),
            "the engine has one of that name"
        );
        assert!(dropped(None), "the engine's graphs are not known: it may");
        assert!(!dropped(Some(&["landscape"])), "a new name: saved");
        // opened from the engine (its saved state is the graph): saved over itself, as ever
        let mut a = app();
        a.open_value(Some("portrait".into()), &v);
        a.tab_mut().doc.saved = a.tab().graph.clone();
        a.shared.files.insert("graphs".into(), vec!["portrait".into()]);
        a.save();
        assert!(!a.tab().doc.save_window);
    }

    /// A catalog with a generic loader and the type its family F resolves it to, which has a setting more.
    fn family_catalog() -> Vec<pixelago_protocol::NodeTypeSpec> {
        use pixelago_protocol::{Input, InputKind, InputSpec, InputUi, NodeTypeSpec, OutputSpec};
        let t = |name: &str, family: bool| {
            let mut inputs = vec![InputSpec {
                name: "file".into(),
                kind: InputKind::Text,
                ui: InputUi {
                    folder: Some("diffusion_models".into()),
                    ..Default::default()
                },
            }];
            if family {
                inputs.push(InputSpec {
                    name: "steps".into(),
                    kind: InputKind::Num { lo: 1, hi: 9 },
                    ui: InputUi {
                        default: Some(Input::Num(4)),
                        ..Default::default()
                    },
                });
            }
            NodeTypeSpec {
                name: name.into(),
                inputs,
                outputs: vec![OutputSpec {
                    name: "model".into(),
                    port: 1,
                }],
                output: false,
                title: None,
                category: None,
                help: None,
                kind: None,
                volatile: false,
                resolves: family.then(|| "Load".to_string()),
                family: family.then(|| "F".to_string()),
            }
        };
        vec![t("Load", false), t("Load·F", true)]
    }

    /// Opening a graph is not a change to it: what its nodes' families add (their settings at their defaults) leaves
    /// it as saved and gives undo no step. And a graph opened into the empty tab shown is given its families at once,
    /// though the empty tab was worked out a moment before.
    #[test]
    fn an_opened_graph_is_resolved_and_not_changed_by_it() {
        let ctx = &egui::Context::default();
        let mut a = app();
        a.take_catalog(family_catalog());
        a.shared
            .families
            .insert("diffusion_models/m.safetensors".into(), Ok("F".into()));
        // (the empty tab: nothing to work out, and that is remembered)
        a.resolve_nodes();
        let v = serde_json::json!({"nodes": [{"id": 1, "type": "Load", "inputs": {"file": "diffusion_models/m.safetensors"}}]});
        a.open_value(Some("stored".into()), &v);
        a.tab_mut().doc.saved = a.tab().graph.clone();
        a.opened();
        let mut now = 10.0;
        for _ in 0..3 {
            a.resolve_nodes();
            a.track_history(ctx, now);
            now += 1.0;
        }
        let n = &a.tab().graph.nodes[0];
        assert_eq!(n.resolved.0.as_deref(), Some("Load·F"), "its family's type");
        assert!(n.lits.contains_key("steps"), "its family's setting, at its default");
        assert!(!a.tab().unsaved(), "as saved");
        assert!(!a.can_undo(), "no undo step");
        // an edit is still one: unsaved, and one step to undo, back to the graph as opened (settings and all)
        let opened = a.tab().graph.clone();
        add(&mut a, ctx, &mut now, "Load");
        assert!(a.tab().unsaved() && a.can_undo());
        a.undo();
        assert!(
            a.tab().graph == opened && !a.tab().unsaved() && !a.can_undo(),
            "one step, back to it as opened"
        );
    }

    /// A template's outline at the pointer is as large as its nodes are once placed: with the inputs their family gives
    /// them, and without the text a node of the workflow shown has under the same number.
    #[test]
    fn a_templates_outline_is_the_size_of_its_nodes() {
        let mut a = app();
        a.take_catalog(family_catalog());
        a.shared
            .families
            .insert("diffusion_models/m.safetensors".into(), Ok("F".into()));
        let v = serde_json::json!({
            "nodes": [{"id": 1, "type": "Load", "inputs": {"file": "diffusion_models/m.safetensors"}}],
            "template": {"name": "T"},
        });
        let t = crate::templates::Template::from_value(v.clone(), None, false).unwrap();
        a.open_value(Some("stored".into()), &v);
        a.tab_mut().canvas.texts.insert(1, "said by its run".into());
        a.open_template_here(&t);
        let pl = a.tab_mut().canvas.placing.take().unwrap();
        let outline = pl.boxes[0].size();
        a.place_template(egui::pos2(500.0, 500.0), pl);
        a.resolve_nodes();
        let tab = a.tab();
        let placed = tab.graph.nodes.last().unwrap();
        assert_eq!(placed.resolved.0.as_deref(), Some("Load·F"));
        assert_eq!(outline, tab.canvas.size(placed, &a.cat));
    }

    fn kinds(a: &App) -> Vec<String> {
        a.tab().graph.nodes.iter().map(|n| n.kind.clone()).collect()
    }

    #[test]
    fn each_tab_keeps_its_graph_view_selection_undo_and_dirty_state() {
        let ctx = egui::Context::default();
        let mut now = 10.0;
        let mut a = app();
        let first = a.here();
        add(&mut a, &ctx, &mut now, "A");
        a.tab_mut().canvas.set_view(vec2(5.0, 6.0), 0.5);
        a.tab_mut().canvas.selected.insert(1);

        a.new_tab();
        let second = a.here();
        assert_ne!(first, second);
        // a new tab starts empty: nothing of the first leaks into it
        assert!(kinds(&a).is_empty() && a.tab().canvas.selected.is_empty());
        assert!(!a.unsaved());
        let b1 = add(&mut a, &ctx, &mut now, "B1");
        add(&mut a, &ctx, &mut now, "B2");
        a.tab_mut().canvas.selected.insert(b1);
        a.tab_mut().canvas.set_view(vec2(-7.0, 8.0), 2.0);

        a.activate(first);
        assert_eq!(a.here(), first);
        assert_eq!(kinds(&a), ["A"]);
        assert_eq!(a.tab().canvas.view(), (vec2(5.0, 6.0), 0.5));
        assert_eq!(a.tab().canvas.selected.iter().copied().collect::<Vec<_>>(), [1]);
        assert!(a.unsaved());
        // undo here takes back this tab's step only
        a.undo();
        assert!(kinds(&a).is_empty());
        assert!(!a.unsaved());

        a.activate(second);
        assert_eq!(kinds(&a), ["B1", "B2"]);
        assert_eq!(a.tab().canvas.view(), (vec2(-7.0, 8.0), 2.0));
        assert_eq!(a.tab().canvas.selected.iter().copied().collect::<Vec<_>>(), [b1]);
        assert!(a.unsaved());
        a.undo();
        assert_eq!(kinds(&a), ["B1"]);
        a.redo();
        assert_eq!(kinds(&a), ["B1", "B2"]);

        // and back: the first tab's undo is where it was left (one step undone, one to redo)
        a.activate(first);
        a.redo();
        assert_eq!(kinds(&a), ["A"]);
        // the strip shows each tab's own dirty mark
        let dirty: Vec<bool> = a.looks().iter().map(|l| l.dirty).collect();
        assert_eq!(dirty, [true, true]);
    }

    #[test]
    fn app_wide_canvas_state_is_shared_by_every_tab() {
        let ctx = egui::Context::default();
        let mut a = app();
        a.shared.files.insert("graphs".into(), vec!["one.json".into()]);
        a.shell.settings.snap = true;
        a.shell.settings.wire_style = "cable".into();
        a.apply_settings(&ctx);
        a.new_tab();
        a.shared.port_names.insert(3, "MODEL".into());
        assert_eq!(a.shared.files["graphs"], ["one.json"]);
        let first = a.tabs[0].id;
        a.activate(first);
        assert_eq!(a.shared.files["graphs"], ["one.json"]);
        assert_eq!(a.shared.port_names[&3], "MODEL");
        assert!(a.shared.prefs.snap);
        assert_eq!(a.shared.prefs.wire_style, crate::canvas::WireStyle::Cable);
        // a preference changed while another tab is shown holds for all of them
        a.shell.settings.snap = false;
        a.apply_settings(&ctx);
        a.new_tab();
        assert!(!a.shared.prefs.snap);
    }

    #[test]
    fn a_jobs_messages_go_to_its_tab_while_another_is_shown() {
        let ctx = egui::Context::default();
        let mut now = 10.0;
        let mut a = app();
        let first = a.here();
        let node = add(&mut a, &ctx, &mut now, "A");
        a.new_tab();
        let second = a.here();
        a.lend(first, |a| {
            assert_eq!(a.here(), first);
            a.tab_mut().canvas.status.insert(node, NodeStatus::Running);
            a.set_status("Running.", false);
        });
        assert_eq!(a.here(), second);
        assert!(a.tab().canvas.status.is_empty());
        assert_eq!(a.tab().status, "New workflow.");
        a.activate(first);
        assert_eq!(a.tab().canvas.status.get(&node), Some(&NodeStatus::Running));
        assert_eq!(a.tab().status, "Running.");
        // a tab closed since is lent an empty state, and nothing is left of it after
        a.close_tab(second);
        a.lend(second, |a| a.tab_mut().canvas.status.insert(1, NodeStatus::Done));
        assert_eq!(a.tabs.len(), 1);
        assert_eq!(a.here(), first);
    }

    #[test]
    fn a_save_answered_goes_to_the_tab_that_asked() {
        let ctx = egui::Context::default();
        let mut now = 10.0;
        let mut a = app();
        let first = a.here();
        add(&mut a, &ctx, &mut now, "A");
        let sent = a.tab().graph.clone();
        a.wfs.saving(1, first, sent);
        a.new_tab();
        add(&mut a, &ctx, &mut now, "B");
        a.on_saved_routed("mine.json".into(), Some(1));
        // the tab shown is untouched
        assert_eq!(a.tab().doc.name, None);
        assert!(a.unsaved());
        assert_eq!(a.tab_named("mine.json"), Some(first));
        a.activate(first);
        assert_eq!(a.tab().doc.name.as_deref(), Some("mine.json"));
        assert!(!a.unsaved());
    }

    /// A save the engine refused is not taken for the answer to the next one: the graph saved then is the one that
    /// was sent then. And a connection let go takes with it what waited on its answers.
    #[test]
    fn a_refused_save_no_longer_waits_for_its_answer() {
        let ctx = egui::Context::default();
        let mut now = 10.0;
        let mut a = app();
        let tab = a.here();
        add(&mut a, &ctx, &mut now, "A");
        let first = a.tab().graph.clone();
        a.wfs.saving(1, tab, first);
        a.wfs.close_after_save.insert(tab);
        // (another tab's save waits on, and an error that answers no message of this window's changes nothing)
        a.wfs.saving(2, 99, Default::default());
        a.on_refused(None);
        a.on_refused(Some(77));
        assert_eq!(a.wfs.saving.len(), 2);
        a.on_refused(Some(1));
        assert_eq!(a.wfs.saving.len(), 1);
        assert!(
            a.wfs.close_after_save.is_empty(),
            "its tab does not close on a save that failed"
        );
        // edited, and saved again: the answer is this save's
        add(&mut a, &ctx, &mut now, "B");
        let second = a.tab().graph.clone();
        a.wfs.saving(3, tab, second);
        a.on_saved_routed("mine".into(), Some(3));
        assert!(!a.unsaved(), "what was saved is what is shown");
        assert_eq!(a.tabs.len(), 1);
        a.on_refused(Some(2));
        assert!(a.wfs.saving.is_empty());
        // a job and an upload the engine refused wait for nothing either, and the next job's number goes to its own
        // tab, not to the refused one's
        a.wfs.unnumbered.insert(4, 99);
        a.runs.unnumbered.insert(4, [7].into());
        a.uploads.insert(5, (tab, 1));
        a.on_refused(Some(4));
        a.on_refused(Some(5));
        assert!(a.wfs.unnumbered.is_empty() && a.runs.unnumbered.is_empty() && a.uploads.is_empty());
        a.wfs.unnumbered.insert(6, tab);
        a.runs.unnumbered.insert(6, [8].into());
        a.on_queued(21, 0, Some(6));
        assert_eq!(a.wfs.jobs.get(&21), Some(&tab));
        assert_eq!(a.runs.mine.get(&21), Some(&[8].into()));
        a.forget_jobs();
        // the connection let go: jobs, saves and uploads that waited on it are forgotten
        a.wfs.saving(7, tab, Default::default());
        a.wfs.close_after_save.insert(tab);
        a.wfs.jobs.insert(5, tab);
        a.uploads.insert(8, (tab, 1));
        a.disconnect();
        assert!(a.wfs.saving.is_empty() && a.wfs.close_after_save.is_empty());
        assert!(a.wfs.jobs.is_empty() && a.uploads.is_empty());
    }

    /// A picture with a side past a texture's is shown from a smaller copy (a larger texture closes the app); one
    /// that fits is shown as it is.
    #[test]
    fn a_picture_too_large_for_a_texture_is_shrunk_to_show() {
        let fit = super::super::fit_texture;
        // 9000 x 3 with a limit of 8192: halved along both sides (rounded down), each pixel its block's mean
        let (w, h) = (9000usize, 3usize);
        let rgb: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                [
                    (i % w % 2 * 200) as u8,
                    10,
                    (i / w * 100) as u8,
                    (i % w % 2 * 255) as u8,
                ]
            })
            .collect();
        let (size, small) = fit([w, h], &rgb, 8192);
        assert_eq!(size, [4500, 1]);
        assert_eq!(small.len(), 4500 * 4);
        assert_eq!(&small[..4], &[100, 10, 50, 128], "columns 0 and 1 of rows 0 and 1");
        // a tall one, far past the limit
        let tall = vec![7u8; 2 * 20_000 * 4];
        let (size, small) = fit([2, 20_000], &tall, 2048);
        assert_eq!((size, small.len()), ([1, 2000], 2000 * 4));
        assert!(small.iter().all(|v| *v == 7));
        // at the limit, or under it: the same bytes
        let (size, same) = fit([8192, 1], &rgb[..8192 * 4], 8192);
        assert!(size == [8192, 1] && matches!(same, std::borrow::Cow::Borrowed(_)));
        // through a context (its limit is egui's own until a window tells it the GPU's: 2048)
        let ctx = egui::Context::default();
        assert_eq!(super::super::texture_image(&ctx, [w, h], &rgb).size, [1800, 1]);
        assert_eq!(super::super::texture_image(&ctx, [4, 2], &[9u8; 32]).size, [4, 2]);
    }

    #[test]
    fn closing_tabs_keeps_the_one_shown() {
        let mut a = app();
        let first = a.here();
        a.new_tab();
        let second = a.here();
        a.new_tab();
        let third = a.here();
        assert_eq!(a.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [first, second, third]);
        // a tab before the one shown: the shown one stays shown
        a.close_tab(first);
        assert_eq!(a.here(), third);
        // the one shown: the next (or else the one before) is shown
        a.close_tab(third);
        assert_eq!(a.here(), second);
        // the last: an empty one takes its place
        a.close_tab(second);
        assert_eq!(a.tabs.len(), 1);
        assert_ne!(a.here(), second);
    }

    #[test]
    fn closing_a_tab_with_unsaved_changes_asks_first() {
        let ctx = egui::Context::default();
        let mut now = 10.0;
        let mut a = app();
        let first = a.here();
        add(&mut a, &ctx, &mut now, "A");
        a.new_tab();
        a.ask_close(first);
        assert_eq!(a.wfs.closing, Some(first));
        assert_eq!(a.here(), first);
        assert_eq!(a.tabs.len(), 2);
    }

    /// A newer engine's node type with an input of a kind this app does not know is left out of the catalog and the
    /// palette, and named once in the status bar; the rest are taken as usual.
    #[test]
    fn a_node_type_with_an_input_this_app_does_not_know_is_left_out_and_named() {
        let mut a = app();
        let catalog: Vec<pixelago_protocol::NodeTypeSpec> = serde_json::from_str(
            r#"[{"type":"LoadVideo","title":"Load video","output":false,"outputs":[],
                 "inputs":[{"name":"clip","kind":"video_range","from":0}]},
                {"type":"Tag","output":false,"outputs":[],"inputs":[{"name":"t","kind":"text"}]}]"#,
        )
        .unwrap();
        a.take_catalog(catalog);
        assert!(!a.cat.contains_key("LoadVideo") && a.cat.contains_key("Tag"));
        assert_eq!(a.catalog.len(), 1);
        assert_eq!(
            a.tab().status,
            "Nodes this app is too old for: Load video. Update the app to use them."
        );
        assert!(!a.tab().error);
    }

    /// Pictures dropped together go to a node each: the one they are dropped on takes the first, and the others get new ones.
    #[test]
    fn pictures_dropped_together_go_to_a_node_each() {
        let ctx = &egui::Context::default();
        let mut a = app();
        let catalog: Vec<pixelago_protocol::NodeTypeSpec> = serde_json::from_str(
            r#"[{"type":"LoadImage","title":"Load image","output":false,"outputs":[],"inputs":[{"name":"image","kind":"text"}]}]"#,
        )
        .unwrap();
        a.take_catalog(catalog);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let at = Some(egui::pos2(300.0, 300.0));
        a.open_file(ctx, "a.png", png.clone(), at);
        a.open_file(ctx, "b.png", png.clone(), at);
        assert_eq!(a.tab().graph.nodes.len(), 2);
        let first = a.tab().graph.nodes[0].id;
        // another drop there, of two: the first is for the node that is there
        a.drops.took.clear();
        a.open_file(ctx, "c.png", png.clone(), at);
        assert_eq!(a.drops.took, [(a.here(), first, false)]);
        a.open_file(ctx, "d.png", png.clone(), at);
        assert_eq!(a.tab().graph.nodes.len(), 3);
        // where the place is not known, the selected node (the last one made) takes the first
        a.drops.took.clear();
        a.open_file(ctx, "e.png", png.clone(), None);
        assert_eq!(a.tab().graph.nodes.len(), 3);
        a.open_file(ctx, "f.png", png, None);
        assert_eq!(a.tab().graph.nodes.len(), 4);
    }

    /// A picture dropped where there is no room beside the nodes goes out of sight, so the view moves to it, no further
    /// than that takes; one that is seen where it lands moves nothing.
    #[test]
    fn a_dropped_pictures_node_is_brought_into_view() {
        let ctx = &egui::Context::default();
        let mut a = app();
        let catalog: Vec<pixelago_protocol::NodeTypeSpec> = serde_json::from_str(
            r#"[{"type":"LoadImage","title":"Load image","output":false,"outputs":[],"inputs":[{"name":"image","kind":"text","ui":{"image":true}}]}]"#,
        )
        .unwrap();
        a.take_catalog(catalog);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        // (the view is 800 by 600 before it was drawn, and the run bar is over its top)
        let seen = |a: &App| {
            let c = &a.tab().canvas;
            // (`to_canvas` is where a node dropped there has its corner)
            let half = egui::vec2(crate::editor::NODE_W / 2.0, 20.0);
            egui::Rect::from_min_max(
                c.to_canvas(egui::pos2(0.0, 46.0)) + half,
                c.to_canvas(egui::pos2(800.0, 600.0)) + half,
            )
        };
        let last = |a: &App| {
            let t = a.tab();
            let n = t.graph.nodes.last().unwrap();
            egui::Rect::from_min_size(n.pos, t.canvas.size(n, &a.cat))
        };
        let at_first = seen(&a);
        a.open_file(ctx, "a.png", png.clone(), Some(egui::pos2(300.0, 90.0)));
        assert_eq!(seen(&a), at_first);
        assert!(at_first.contains_rect(last(&a)));
        // the next ones go beside it, each further right, and the last is always seen
        for k in 2..5 {
            a.open_file(ctx, "b.png", png.clone(), Some(egui::pos2(300.0, 90.0)));
            assert_eq!(a.tab().graph.nodes.len(), k);
            assert!(seen(&a).contains_rect(last(&a)), "{:?} in {:?}", last(&a), seen(&a));
        }
        assert!(seen(&a).min.x > at_first.min.x && seen(&a).min.y == at_first.min.y);
        assert_eq!(seen(&a).size(), at_first.size(), "the zoom stays");
    }

    /// A file dropped or chosen that is no workflow opens no tab; the card at the top says so plainly, offers no
    /// report, and the console keeps what the reader said. Another program's JSON, or no JSON at all, is not a
    /// Pixelago workflow; one with Pixelago's mark that does not read is a damaged one.
    #[test]
    fn a_file_that_is_no_workflow_opens_nothing_and_says_so() {
        let ctx = &egui::Context::default();
        let mut a = app();
        let tabs = a.tabs.len();
        let other = "This isn't a Pixelago workflow. Pixelago opens workflows and images it saved.";
        let damaged = "This Pixelago workflow is damaged and can't be read. The console says where.";
        for (name, bytes, reason, said) in [
            (
                "image_krea2_turbo_t2i.json",
                &br#"[{"class_type": "KSampler"}]"#[..],
                other,
                "not a Pixelago workflow",
            ),
            ("broken.json", &b"{ not json"[..], other, "not a Pixelago workflow"),
            (
                "lighthouse.json",
                &br#"{"pixelago": 1, "nodes": [{"id": "one", "type": "SaveImage"}]}"#[..],
                damaged,
                "a damaged Pixelago workflow",
            ),
        ] {
            a.failure = None;
            a.open_file(ctx, name, bytes.to_vec(), None);
            assert_eq!(a.tabs.len(), tabs, "{name}: no tab");
            let f = a.failure.as_ref().expect("the card");
            let stem = name.trim_end_matches(".json");
            assert_eq!(
                (f.title.as_str(), f.reason.as_str()),
                (format!("Cannot open {stem}").as_str(), reason)
            );
            assert!(!f.report);
            assert!(
                a.console
                    .lines
                    .iter()
                    .any(|l| l.text.starts_with(&format!("Cannot open {stem}: {said} ("))),
                "{name}"
            );
        }
    }
}
