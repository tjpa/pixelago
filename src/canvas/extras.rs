//! What the canvas holds beside nodes and wires: groups, notes and reroute dots; aligning a
//! selection; the minimap.

use std::collections::HashMap;

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use pixelago_protocol::NodeTypeSpec;

use super::{Canvas, Corner, Drag, Framed, GridStyle, Hit, Part, Prefs, WIDGET_ZOOM};
use crate::editor::{Catalog, EGraph, Group, Mode, NodeLayout, Note};
use crate::theme;

/// A group's title band, and a note's drag strip, in canvas units.
const GROUP_HEAD: f32 = 30.0;
const NOTE_HEAD: f32 = 18.0;

/// The search box's entries for a note and a group (not node types).
pub const NOTE: &str = "\u{0}note";
pub const GROUP: &str = "\u{0}group";

/// A selected group, note or dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Group(u32),
    Note(u32),
    Reroute(u32),
}

/// What the selection toolbar does to a group.
#[derive(Clone, Copy)]
pub enum GroupCmd {
    Color(u8),
    Rename,
    /// shrink or grow it around the nodes inside
    Fit,
    Remove,
    Lock,
    /// select the nodes inside (instead of the group)
    SelectNodes,
    /// bypass or mute the nodes inside, or switch them back on if they all are
    Mode(Mode),
}

/// What the selection toolbar does to a note.
#[derive(Clone, Copy)]
pub enum NoteCmd {
    Color(u8),
    Remove,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
    SpreadX,
    SpreadY,
}

pub const ALIGNS: [(Align, &str); 8] = [
    (Align::Left, "Left edges"),
    (Align::CenterX, "Centres, across"),
    (Align::Right, "Right edges"),
    (Align::Top, "Top edges"),
    (Align::CenterY, "Middles, down"),
    (Align::Bottom, "Bottom edges"),
    (Align::SpreadX, "Spread evenly across"),
    (Align::SpreadY, "Spread evenly down"),
];

/// Where a new wire from a dot starts: the source of the wires through it, its port, and the dots up to it.
pub fn dot_source(g: &EGraph, cat: &Catalog, id: u32) -> Option<((u32, u32), u32, Vec<u32>)> {
    let w = g.wires.iter().find(|w| w.via.contains(&id))?;
    let k = w.via.iter().position(|d| *d == id)?;
    let port = g.node(w.from.0)?.spec(cat)?.outputs.get(w.from.1 as usize)?.port;
    Some((w.from, port, w.via[..=k].to_vec()))
}

pub(super) fn bezier(c: &[Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    let v = c[0].to_vec2() * (u * u * u)
        + c[1].to_vec2() * (3.0 * u * u * t)
        + c[2].to_vec2() * (3.0 * u * t * t)
        + c[3].to_vec2() * (t * t * t);
    v.to_pos2()
}

fn seg_distance(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

impl Canvas {
    /// Selects a group, note or dot (and no nodes).
    pub(super) fn pick(&mut self, item: Item) {
        self.selected.clear();
        self.item = Some(item);
    }

    pub(super) fn screen_rect(&self, rect: Rect, r: Rect) -> Rect {
        Rect::from_min_max(self.screen(rect, r.min), self.screen(rect, r.max))
    }

    /// Dots, then notes, then groups (their title band and corner; inside, a group is empty canvas).
    pub(super) fn hit_extras(&self, rect: Rect, g: &EGraph, p: Pos2) -> Hit {
        let z = self.zoom;
        let dr = (5.0 * z).clamp(3.0, 7.0) + 4.0;
        for d in g.reroutes.iter().rev() {
            if self.screen(rect, d.pos).distance(p) <= dr {
                return Hit::Reroute(d.id);
            }
        }
        for n in g.notes.iter().rev() {
            let r = self.screen_rect(rect, n.rect);
            if !r.contains(p) {
                continue;
            }
            if let Some(c) = Corner::at(r, p, 14.0) {
                return Hit::Note(n.id, Part::Size(c));
            }
            return Hit::Note(
                n.id,
                if p.y < r.min.y + NOTE_HEAD * z {
                    Part::Title
                } else {
                    Part::Body
                },
            );
        }
        for gr in g.groups.iter().rev() {
            let r = self.screen_rect(rect, gr.rect);
            if let Some(c) = Corner::at(r, p, 16.0) {
                return Hit::Group(gr.id, Part::Size(c));
            }
            if Rect::from_min_size(r.min, vec2(r.width(), (GROUP_HEAD * z).max(12.0))).contains(p) {
                return Hit::Group(gr.id, Part::Title);
            }
        }
        Hit::Empty
    }

    /// Moving a group carries what lies wholly inside it.
    pub(super) fn group_drag(&self, g: &EGraph, cat: &Catalog, id: u32) -> Drag {
        let Some(gr) = g.groups.iter().find(|gr| gr.id == id) else {
            return Drag::None;
        };
        let r = gr.rect;
        Drag::Group {
            id,
            // (a locked node inside stays where it is)
            nodes: g
                .nodes
                .iter()
                .filter(|n| !n.locked && r.contains_rect(Rect::from_min_size(n.pos, self.size(n, cat))))
                .map(|n| n.id)
                .collect(),
            notes: g
                .notes
                .iter()
                .filter(|n| r.contains_rect(n.rect))
                .map(|n| n.id)
                .collect(),
            dots: g.reroutes.iter().filter(|d| r.contains(d.pos)).map(|d| d.id).collect(),
            groups: g
                .groups
                .iter()
                .filter(|o| o.id != id && r.contains_rect(o.rect))
                .map(|o| o.id)
                .collect(),
        }
    }

    /// The wire under a screen point, and which of its segments (between its output, dots and input).
    pub(super) fn wire_at(
        &self,
        rect: Rect,
        g: &EGraph,
        cat: &Catalog,
        p: Pos2,
        sh: &super::Shared,
    ) -> Option<(usize, usize)> {
        let rects = self.rects(rect, g, cat);
        let tol = 6.0;
        let mut best: Option<(f32, usize, usize)> = None;
        // (hidden wires cannot be picked)
        if sh.prefs.wire_style == super::WireStyle::Hidden {
            return None;
        }
        for (wi, w) in g.wires.iter().enumerate() {
            let Some((pts, _)) = self.wire_path(rect, g, w, &rects) else {
                continue;
            };
            for (k, seg) in pts.windows(2).enumerate() {
                let samples = self.wire_points_as(sh.prefs.wire_style, seg[0], seg[1]);
                if !Rect::from_points(&samples).expand(tol).contains(p) {
                    continue;
                }
                let d = samples
                    .windows(2)
                    .map(|s| seg_distance(p, s[0], s[1]))
                    .fold(f32::MAX, f32::min);
                if d <= tol && best.is_none_or(|(b, ..)| d < b) {
                    best = Some((d, wi, k));
                }
            }
        }
        best.map(|(_, w, k)| (w, k))
    }

    /// Removes the selected group (not what is inside it), note or dot.
    pub(super) fn remove_item(&mut self, g: &mut EGraph) -> bool {
        // (a locked group stays, still selected)
        if let Some(Item::Group(id)) = self.item
            && g.groups.iter().any(|gr| gr.id == id && gr.locked)
        {
            return false;
        }
        match self.item.take() {
            Some(Item::Group(id)) => g.groups.retain(|gr| gr.id != id),
            Some(Item::Note(id)) => g.notes.retain(|n| n.id != id),
            Some(Item::Reroute(id)) => g.remove_reroute(id),
            None => return false,
        }
        true
    }

    fn selection(&self) -> Vec<u32> {
        self.selected.iter().copied().collect()
    }

    /// Deletes the selected nodes but the locked ones, which stay selected; answers whether any went.
    pub fn delete_selected(&mut self, g: &mut EGraph) -> bool {
        let ids: Vec<u32> = self
            .selection()
            .into_iter()
            .filter(|id| g.node(*id).is_some_and(|n| !n.locked))
            .collect();
        if ids.is_empty() {
            return false;
        }
        g.remove(&ids);
        self.selected.retain(|id| !ids.contains(id));
        true
    }

    /// Locks the selected nodes, or unlocks them if they all are locked.
    pub(super) fn toggle_lock(&self, g: &mut EGraph) -> bool {
        let ids = self.selection();
        if ids.is_empty() {
            return false;
        }
        let all = ids.iter().all(|id| g.node(*id).is_some_and(|n| n.locked));
        for id in ids {
            if let Some(n) = g.node_mut(id) {
                n.locked = !all;
            }
        }
        true
    }

    /// Switches the selection to `mode`, or back on if it all is already.
    pub(super) fn toggle_mode(&self, g: &mut EGraph, mode: Mode) -> bool {
        let ids = self.selection();
        if ids.is_empty() {
            return false;
        }
        let all = ids.iter().all(|id| g.node(*id).is_some_and(|n| n.mode == mode));
        for id in ids {
            if let Some(n) = g.node_mut(id) {
                n.mode = if all { Mode::Active } else { mode };
            }
        }
        true
    }

    pub(super) fn toggle_collapse(&self, g: &mut EGraph) -> bool {
        let ids = self.selection();
        if ids.is_empty() {
            return false;
        }
        let all = ids.iter().all(|id| g.node(*id).is_some_and(|n| n.collapsed));
        for id in ids {
            if let Some(n) = g.node_mut(id) {
                n.collapsed = !all;
            }
        }
        true
    }

    /// Bypass, mute, collapse, group (Ctrl+B, Ctrl+M, Alt+C, Ctrl+G unless rebound): on the selection.
    pub(super) fn shortcuts(&mut self, ui: &egui::Ui, g: &mut EGraph, cat: &Catalog) -> bool {
        use crate::keys::{Action, pressed};
        let (b, m, c, gr) = ui.input_mut(|i| {
            (
                pressed(i, Action::Bypass),
                pressed(i, Action::Mute),
                pressed(i, Action::Collapse),
                pressed(i, Action::Group),
            )
        });
        let mut changed = false;
        if b {
            changed |= self.toggle_mode(g, Mode::Bypass);
        }
        if m {
            changed |= self.toggle_mode(g, Mode::Mute);
        }
        if c {
            changed |= self.toggle_collapse(g);
        }
        if gr {
            changed |= self.group_selection(g, cat);
        }
        changed
    }

    /// The selection's boxes, in canvas units.
    fn boxes(&self, g: &EGraph, cat: &Catalog, ids: &[u32]) -> Vec<(u32, Rect)> {
        ids.iter()
            .filter_map(|id| {
                g.node(*id)
                    .map(|n| (*id, Rect::from_min_size(n.pos, self.size(n, cat))))
            })
            .collect()
    }

    /// Lines up the selected nodes, or spreads them evenly (at least 20 apart).
    pub(super) fn align(&self, g: &mut EGraph, cat: &Catalog, how: Align) -> bool {
        let mut boxes = self.boxes(g, cat, &self.selection());
        if boxes.len() < 2 {
            return false;
        }
        let b = boxes.iter().fold(Rect::NOTHING, |b, (_, r)| b.union(*r));
        let mut to: Vec<(u32, Pos2)> = Vec::new();
        let spread = |boxes: &mut Vec<(u32, Rect)>, across: bool| -> Vec<(u32, Pos2)> {
            boxes.sort_by(|a, c| {
                if across {
                    a.1.min.x.total_cmp(&c.1.min.x)
                } else {
                    a.1.min.y.total_cmp(&c.1.min.y)
                }
            });
            let total: f32 = boxes
                .iter()
                .map(|(_, r)| if across { r.width() } else { r.height() })
                .sum();
            let room = if across { b.width() } else { b.height() };
            let gap = ((room - total) / (boxes.len() - 1) as f32).max(20.0);
            let mut at = if across { b.min.x } else { b.min.y };
            boxes
                .iter()
                .map(|(id, r)| {
                    let p = if across { pos2(at, r.min.y) } else { pos2(r.min.x, at) };
                    at += if across { r.width() } else { r.height() } + gap;
                    (*id, p)
                })
                .collect()
        };
        match how {
            Align::SpreadX => to = spread(&mut boxes, true),
            Align::SpreadY => to = spread(&mut boxes, false),
            _ => {
                for (id, r) in &boxes {
                    let p = match how {
                        Align::Left => pos2(b.min.x, r.min.y),
                        Align::Right => pos2(b.max.x - r.width(), r.min.y),
                        Align::CenterX => pos2(b.center().x - r.width() / 2.0, r.min.y),
                        Align::Top => pos2(r.min.x, b.min.y),
                        Align::Bottom => pos2(r.min.x, b.max.y - r.height()),
                        _ => pos2(r.min.x, b.center().y - r.height() / 2.0),
                    };
                    to.push((*id, p));
                }
            }
        }
        let mut changed = false;
        for (id, p) in to {
            if let Some(n) = g.node_mut(id).filter(|n| !n.locked)
                && n.pos != p
            {
                n.pos = p;
                changed = true;
            }
        }
        changed
    }

    /// A frame around `r` (canvas units) with room for the title.
    fn frame_around(r: Rect) -> Rect {
        Rect::from_min_max(r.min - vec2(20.0, 20.0 + GROUP_HEAD), r.max + vec2(20.0, 20.0))
    }

    /// A group around the selected nodes; its title is edited at once.
    pub(super) fn group_selection(&mut self, g: &mut EGraph, cat: &Catalog) -> bool {
        let boxes = self.boxes(g, cat, &self.selection());
        if boxes.is_empty() {
            return false;
        }
        let b = boxes.iter().fold(Rect::NOTHING, |b, (_, r)| b.union(*r));
        self.new_group(g, Self::frame_around(b));
        true
    }

    fn new_group(&mut self, g: &mut EGraph, rect: Rect) {
        let id = g.next_group_id();
        g.groups.push(Group {
            id,
            title: "Group".into(),
            rect,
            color: 0,
            locked: false,
        });
        self.pick(Item::Group(id));
        self.rename = Some((id, true));
    }

    /// A note or a group chosen in the search box, at `at`.
    pub(super) fn add_extra(&mut self, g: &mut EGraph, cat: &Catalog, kind: &str, at: Pos2) {
        if kind == NOTE {
            let id = g.next_note_id();
            g.notes.push(Note {
                id,
                rect: Rect::from_min_size(at, vec2(260.0, 140.0)),
                text: String::new(),
                color: 0,
            });
            self.pick(Item::Note(id));
            self.focus_note = Some(id);
        } else if !self.group_selection(g, cat) {
            self.new_group(g, Rect::from_min_size(at, vec2(520.0, 340.0)));
        }
    }

    /// The background grid, as dots, lines or crosses, one every `grid` canvas px, every `grid_major`-th stronger.
    /// Steps closer than 9 px on screen are left out (faded under 14 px); with major lines, those still show once
    /// the steps between them are left out, so a zoomed-out view keeps something to line up against.
    pub(super) fn draw_grid(&self, painter: &Painter, rect: Rect, p: &Prefs) {
        let z = self.zoom;
        let step = p.grid * z;
        let major = p.grid_major.max(1) as f32 * step;
        let minors = step >= 9.0;
        let majors = p.grid_major > 1 && major >= 9.0;
        if !minors && !majors {
            return;
        }
        // the theme's grid colour moved from the canvas's by the strength (more than 1 goes past it); majors twice as far
        let (bg, dot) = (theme::canvas(), theme::dot_color());
        let mix = |k: f32| {
            let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round().clamp(0.0, 255.0) as u8;
            Color32::from_rgb(m(bg.r(), dot.r()), m(bg.g(), dot.g()), m(bg.b(), dot.b()))
        };
        let minor_c = mix(p.grid_strength * if step < 14.0 { 0.6 } else { 1.0 });
        // (alone, zoomed far out, a little softer: they are then the whole grid)
        let major_c = mix(p.grid_strength * if minors { 2.0 } else { 1.4 });
        let o = rect.min + self.pan;
        // with only the majors shown, they are the step
        let (every, n) = if minors {
            (step, p.grid_major.max(1) as i64)
        } else {
            (major, 1)
        };
        let is_major = |k: i64| p.grid_major > 1 && k.rem_euclid(n) == 0;
        let first = |o: f32, lo: f32| ((lo - o) / every).floor() as i64;
        let (kx0, ky0) = (first(o.x, rect.min.x), first(o.y, rect.min.y));
        let (kx1, ky1) = (first(o.x, rect.max.x) + 1, first(o.y, rect.max.y) + 1);
        let at = |o: f32, k: i64| o + k as f32 * every;
        let color = |k: i64| if is_major(k) { major_c } else { minor_c };
        // on whole screen pixels: a dot or a 1 px line at a fractional place is rounded (or blurred) by the
        // painter, and a dot whose edges round to the same pixel row is lost (rows of dots went missing)
        let ppp = painter.pixels_per_point();
        let line_at = |v: f32| painter.round_to_pixel_center(v);
        let px = 1.0 / ppp;
        match p.grid_style {
            GridStyle::Lines => {
                // minor lines first, so a major one crossing them is drawn over
                for pass_major in [false, true] {
                    for k in kx0..=kx1 {
                        if is_major(k) == pass_major {
                            let x = line_at(at(o.x, k));
                            painter.line_segment([pos2(x, rect.min.y), pos2(x, rect.max.y)], Stroke::new(px, color(k)));
                        }
                    }
                    for k in ky0..=ky1 {
                        if is_major(k) == pass_major {
                            let y = line_at(at(o.y, k));
                            painter.line_segment([pos2(rect.min.x, y), pos2(rect.max.x, y)], Stroke::new(px, color(k)));
                        }
                    }
                }
            }
            GridStyle::Dots | GridStyle::Crosses => {
                let d = (1.6 * z.sqrt()).clamp(1.0, 2.2);
                let arm = (3.0 * z.sqrt()).clamp(2.0, 5.0);
                for ky in ky0..=ky1 {
                    let y = at(o.y, ky);
                    for kx in kx0..=kx1 {
                        let x = at(o.x, kx);
                        let big = is_major(kx) && is_major(ky);
                        let c = if big { major_c } else { minor_c };
                        if p.grid_style == GridStyle::Dots {
                            // a whole number of pixels, at least one, its corner on a pixel
                            let n = ((if big { d * 1.5 } else { d }) * ppp).round().max(1.0);
                            let min = ((pos2(x, y).to_vec2() * ppp - vec2(n, n) * 0.5).round() / ppp).to_pos2();
                            painter.rect_filled(Rect::from_min_size(min, vec2(n, n) / ppp), 0.0, c);
                        } else {
                            let (x, y) = (line_at(x), line_at(y));
                            let a = if big { arm * 1.6 } else { arm };
                            let s = Stroke::new(px, c);
                            painter.line_segment([pos2(x - a, y), pos2(x + a, y)], s);
                            painter.line_segment([pos2(x, y - a), pos2(x, y + a)], s);
                        }
                    }
                }
            }
        }
    }

    /// Groups: a tinted frame, a title band (dragged to move it), a corner to resize it.
    pub(super) fn draw_groups(&self, painter: &Painter, rect: Rect, g: &EGraph) {
        let z = self.zoom;
        let view = rect.expand(40.0);
        // square corners: a group is a region of the canvas, not a card
        let round = CornerRadius::ZERO;
        for gr in &g.groups {
            let r = self.screen_rect(rect, gr.rect);
            if !r.intersects(view) {
                continue;
            }
            let c = theme::group_color(gr.color);
            painter.rect_filled(r, round, c.gamma_multiply(0.07));
            let head = Rect::from_min_size(r.min, vec2(r.width(), GROUP_HEAD * z));
            painter.rect_filled(
                head,
                CornerRadius {
                    nw: round.nw,
                    ne: round.ne,
                    sw: 0,
                    se: 0,
                },
                c.gamma_multiply(0.24),
            );
            let sel = self.item == Some(Item::Group(gr.id));
            painter.rect_stroke(
                r,
                round,
                Stroke::new(
                    if sel { 1.5 } else { 1.0 },
                    if sel { theme::accent() } else { c.gamma_multiply(0.45) },
                ),
                StrokeKind::Inside,
            );
            // titles stay readable zoomed out: they name whole regions
            let size = (15.0 * z).max(9.0);
            if head.height() >= 8.0 && self.rename.is_none_or(|(id, _)| id != gr.id) {
                let font = theme::semibold(size);
                let mut job = egui::text::LayoutJob::simple_singleline(gr.title.clone(), font, theme::text());
                // (cut where it is cut at 100 %, at every zoom its size follows: `steady`)
                let zf = size / 15.0;
                job.wrap = egui::text::TextWrapping {
                    max_width: (r.width() - 20.0 * zf).max(10.0),
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                };
                let galley = crate::steady::layout(painter.ctx(), job, zf);
                let y = if size > head.height() {
                    head.min.y - galley.size().y - 2.0
                } else {
                    head.center().y - galley.size().y / 2.0
                };
                let at = pos2(head.min.x + 10.0 * z.max(0.5), y);
                let w = galley.size();
                painter.galley(at, galley, theme::text());
                if gr.locked {
                    crate::icons::paint(
                        painter,
                        at + vec2(w.x + size * 0.75, w.y / 2.0),
                        crate::icons::Icon::Lock,
                        theme::muted(),
                        size,
                    );
                }
            }
            // the resize grip: at every corner, with the pointer over the group (or resizing it)
            if z >= 0.35 && self.framed == Some(Framed::Group(gr.id)) {
                for k in Corner::ALL {
                    k.ticks(painter, r, 5.0, [6.0, 10.0], Stroke::new(1.0, c.gamma_multiply(0.6)));
                }
            }
        }
    }

    /// Reroute dots, in the colour of what passes through them.
    pub(super) fn draw_dots(&self, painter: &Painter, rect: Rect, g: &EGraph, colors: &HashMap<u32, Color32>) {
        let rad = (5.0 * self.zoom).clamp(3.0, 7.0);
        for d in &g.reroutes {
            let p = self.screen(rect, d.pos);
            if !rect.expand(10.0).contains(p) {
                continue;
            }
            let c = colors.get(&d.id).copied().unwrap_or(theme::faint());
            let sel = self.item == Some(Item::Reroute(d.id));
            painter.circle(
                p,
                rad,
                c,
                Stroke::new(
                    if sel { 2.0 } else { 1.5 },
                    if sel { theme::accent() } else { theme::canvas() },
                ),
            );
        }
    }

    /// Notes: a strip to drag, the text (edited in place from 60% zoom), a corner to resize. Answers whether a text
    /// changed.
    pub(super) fn notes_ui(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        g: &mut EGraph,
        rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>,
    ) -> bool {
        if g.notes.is_empty() {
            return false;
        }
        let z = self.zoom;
        let painter = ui.painter_at(rect);
        let round = CornerRadius::same((5.0 * z).clamp(0.0, 5.0) as u8);
        let style = (z >= WIDGET_ZOOM).then(|| self.node_style(ui));
        let focus = self.focus_note.take();
        let mut changed = false;
        for note in &mut g.notes {
            let r = Rect::from_min_max(self.screen(rect, note.rect.min), self.screen(rect, note.rect.max));
            if !r.intersects(rect.expand(40.0)) {
                continue;
            }
            let (card, strip) = theme::note_colors(note.color);
            painter.rect_filled(r, round, card);
            let head = Rect::from_min_size(r.min, vec2(r.width(), NOTE_HEAD * z));
            painter.rect_filled(
                head,
                CornerRadius {
                    nw: round.nw,
                    ne: round.ne,
                    sw: 0,
                    se: 0,
                },
                strip,
            );
            let sel = self.item == Some(Item::Note(note.id));
            painter.rect_stroke(
                r,
                round,
                Stroke::new(
                    if sel { 1.5 } else { 1.0 },
                    if sel { theme::accent() } else { theme::hair_strong() },
                ),
                StrokeKind::Inside,
            );
            if z >= 0.45 {
                painter.text(
                    head.left_center() + vec2(8.0 * z, 0.0),
                    Align2::LEFT_CENTER,
                    "Note",
                    FontId::proportional(10.5 * z),
                    theme::faint(),
                );
            }
            let body = Rect::from_min_max(
                pos2(r.min.x + 8.0 * z, head.max.y + 4.0 * z),
                r.max - vec2(8.0 * z, 8.0 * z),
            );
            if body.height() <= 4.0 {
                continue;
            }
            if let Some(style) = &style {
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(body)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_style(style.clone());
                // a node over the note takes the pointer there
                if rects.values().any(|(nr, ..)| nr.intersects(body)) {
                    let st = child.style_mut();
                    st.visuals.disabled_alpha = 1.0;
                    st.visuals.widgets.noninteractive = st.visuals.widgets.inactive;
                    child.disable();
                }
                child.set_clip_rect(body.intersect(rect));
                // (its lines kept while zooming, as the text drawn zoomed far out keeps them: `steady`)
                let font = FontId::proportional(13.0 * z);
                let mut steady = crate::steady::text_edit(font.clone(), Some(theme::text()), z, body.width() / z);
                let te = egui::TextEdit::multiline(&mut note.text)
                    .font(font)
                    .layouter(&mut steady)
                    .id(egui::Id::new(("note", note.id)))
                    .frame(egui::Frame::NONE)
                    .desired_width(body.width())
                    .desired_rows(((body.height() / (16.0 * z)) as usize).max(1))
                    .text_color(theme::text())
                    .hint_text("Write a note…");
                let resp = child.add(te);
                if focus == Some(note.id) {
                    resp.request_focus();
                }
                changed |= resp.changed();
            } else if z >= 0.3 {
                let mut job = egui::text::LayoutJob::simple(
                    note.text.clone(),
                    FontId::proportional(13.0 * z),
                    theme::text(),
                    body.width(),
                );
                job.wrap.max_rows = ((body.height() / (16.0 * z)) as usize).max(1);
                job.wrap.overflow_character = Some('…');
                let galley = crate::steady::layout(painter.ctx(), job, z);
                painter.with_clip_rect(body).galley(body.min, galley, theme::text());
            }
            // the resize grip: at every corner, with the pointer over the note (or resizing it)
            if z >= 0.35 && self.framed == Some(Framed::Note(note.id)) {
                for k in Corner::ALL {
                    k.ticks(&painter, r, 4.0, [5.0, 9.0], Stroke::new(1.0, theme::faint()));
                }
            }
        }
        changed
    }

    /// Starts editing a node's name in place, over its header.
    pub fn rename_node(&mut self, id: u32) {
        self.rename_node = Some((id, true));
    }

    /// A node's name, edited in place over its header; left empty, it goes back to its type's title.
    pub(super) fn rename_node_ui(&mut self, ui: &egui::Ui, rect: Rect, g: &mut EGraph, cat: &Catalog) -> bool {
        let Some((id, first)) = self.rename_node else {
            return false;
        };
        let Some(n) = g.node(id) else {
            self.rename_node = None;
            return false;
        };
        let t = n.spec(cat);
        let nr = self.node_rect(rect, n.pos, &self.lay(n, t));
        let z = self.zoom;
        let mut text = n.title(t).to_string();
        let lead = (super::node::CHEVRON_W - 6.0) * z;
        let at = nr.min + vec2(lead, ((crate::editor::HEADER_H * z) - 22.0).max(0.0) / 2.0);
        let width = (nr.width() - lead - 4.0 * z).max(120.0);
        let mut done = false;
        let mut edited = false;
        egui::Area::new(egui::Id::new("node title"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ui.ctx(), |ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .desired_width(width)
                        .font(theme::semibold(12.5)),
                );
                if first {
                    r.request_focus();
                    if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(text.chars().count()),
                        )));
                        st.store(ui.ctx(), r.id);
                    }
                }
                edited = r.changed();
                done = r.lost_focus() && !first;
            });
        self.rename_node = if done { None } else { Some((id, false)) };
        if !edited {
            return false;
        }
        let kind_title = t.map_or(n.kind.clone(), |t| t.title().to_string());
        let Some(n) = g.node_mut(id) else { return false };
        let name = text.trim();
        n.title = if name.is_empty() || name == kind_title {
            None
        } else {
            Some(text.clone())
        };
        true
    }

    /// A group's title, edited in place (double-click the title, or a new group).
    pub(super) fn rename_ui(&mut self, ui: &egui::Ui, rect: Rect, g: &mut EGraph) -> bool {
        let Some((id, first)) = self.rename else { return false };
        let z = self.zoom;
        let Some(gr) = g.groups.iter_mut().find(|gr| gr.id == id) else {
            self.rename = None;
            return false;
        };
        let at = self.screen(rect, gr.rect.min) + vec2(6.0, ((GROUP_HEAD * z) - 24.0).max(0.0) / 2.0);
        let width = (gr.rect.width() * z - 20.0).clamp(140.0, 420.0);
        let mut changed = false;
        let mut done = false;
        egui::Area::new(egui::Id::new("group title"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ui.ctx(), |ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut gr.title)
                        .desired_width(width)
                        .font(theme::semibold(14.0)),
                );
                if first {
                    r.request_focus();
                    if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(gr.title.chars().count()),
                        )));
                        st.store(ui.ctx(), r.id);
                    }
                }
                changed = r.changed();
                done = r.lost_focus() && !first;
            });
        self.rename = if done { None } else { Some((id, false)) };
        changed
    }

    /// The selected group, if a group is what is selected.
    pub fn picked_group(&self) -> Option<u32> {
        match self.item {
            Some(Item::Group(id)) => Some(id),
            _ => None,
        }
    }

    /// Where a group is on screen, as last drawn.
    pub fn group_screen_rect(&self, g: &EGraph, id: u32) -> Option<Rect> {
        g.groups
            .iter()
            .find(|gr| gr.id == id)
            .map(|gr| self.screen_rect(self.last_rect, gr.rect))
    }

    /// The nodes inside the group `id` (wholly inside its frame).
    pub fn group_nodes(&self, g: &EGraph, cat: &Catalog, id: u32) -> Vec<u32> {
        let Some(r) = g.groups.iter().find(|gr| gr.id == id).map(|gr| gr.rect) else {
            return vec![];
        };
        g.nodes
            .iter()
            .filter(|n| r.contains_rect(Rect::from_min_size(n.pos, self.size(n, cat))))
            .map(|n| n.id)
            .collect()
    }

    /// The selected note, if a note is what is selected.
    pub fn picked_note(&self) -> Option<u32> {
        match self.item {
            Some(Item::Note(id)) => Some(id),
            _ => None,
        }
    }

    /// Where a note is on screen, as last drawn.
    pub fn note_screen_rect(&self, g: &EGraph, id: u32) -> Option<Rect> {
        g.notes
            .iter()
            .find(|n| n.id == id)
            .map(|n| self.screen_rect(self.last_rect, n.rect))
    }

    /// Does `c` to the note `id`; answers whether the graph changed.
    pub fn note_command(&mut self, g: &mut EGraph, id: u32, c: NoteCmd) -> bool {
        match c {
            NoteCmd::Color(i) => {
                let Some(n) = g.notes.iter_mut().find(|n| n.id == id) else {
                    return false;
                };
                n.color = i;
                true
            }
            NoteCmd::Remove => {
                self.item = Some(Item::Note(id));
                self.remove_item(g)
            }
        }
    }

    /// Does `c` to the group `id`; answers whether the graph changed.
    pub fn group_command(&mut self, g: &mut EGraph, cat: &Catalog, id: u32, c: GroupCmd) -> bool {
        match c {
            GroupCmd::Lock => {
                let Some(gr) = g.groups.iter_mut().find(|gr| gr.id == id) else {
                    return false;
                };
                gr.locked = !gr.locked;
                true
            }
            GroupCmd::SelectNodes => {
                let ids = self.group_nodes(g, cat, id);
                if !ids.is_empty() {
                    self.item = None;
                    self.selected = ids.into_iter().collect();
                }
                false
            }
            GroupCmd::Mode(m) => {
                let ids = self.group_nodes(g, cat, id);
                if ids.is_empty() {
                    return false;
                }
                let all = ids.iter().all(|i| g.node(*i).is_some_and(|n| n.mode == m));
                for i in ids {
                    if let Some(n) = g.node_mut(i) {
                        n.mode = if all { Mode::Active } else { m };
                    }
                }
                true
            }
            GroupCmd::Color(i) => {
                let Some(gr) = g.groups.iter_mut().find(|gr| gr.id == id) else {
                    return false;
                };
                gr.color = i;
                true
            }
            GroupCmd::Rename => {
                self.rename = Some((id, true));
                false
            }
            GroupCmd::Fit => {
                let Some(r) = g.groups.iter().find(|gr| gr.id == id).map(|gr| gr.rect) else {
                    return false;
                };
                let inside: Vec<u32> = g
                    .nodes
                    .iter()
                    .filter(|n| r.contains(Rect::from_min_size(n.pos, self.size(n, cat)).center()))
                    .map(|n| n.id)
                    .collect();
                let b = self
                    .boxes(g, cat, &inside)
                    .iter()
                    .fold(Rect::NOTHING, |b, (_, r)| b.union(*r));
                if !b.is_positive() {
                    return false;
                }
                if let Some(gr) = g.groups.iter_mut().find(|gr| gr.id == id) {
                    gr.rect = Self::frame_around(b);
                }
                true
            }
            GroupCmd::Remove => {
                self.item = Some(Item::Group(id));
                self.remove_item(g)
            }
        }
    }

    /// An overview of the whole graph at the canvas's bottom right, with the view outlined, drawn on the canvas
    /// (clicks and drags in it move the view: `minimap_go`). Keeps where it was drawn for the next frame's input.
    pub(super) fn draw_minimap(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        g: &EGraph,
        rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>,
        sh: &super::Shared,
    ) {
        self.mm = None;
        if !sh.prefs.minimap || g.nodes.is_empty() {
            return;
        }
        // as wide as the zoom controls under it, 8 px above them (last frame's place: the bar keeps its size)
        let bar = self.bar.unwrap_or(Rect::from_min_max(
            rect.right_bottom() - vec2(212.0, 46.0),
            rect.right_bottom() - vec2(12.0, 12.0),
        ));
        let w = bar.width() - 8.0;
        let size = vec2(w, w * 0.64);
        let frame = Rect::from_min_size(
            pos2(bar.right(), bar.top() - 8.0) - size - vec2(8.0, 8.0),
            size + vec2(8.0, 8.0),
        );
        let r = frame.shrink(4.0);
        // each node's box in canvas units, from this frame's screen boxes (no layout worked out again)
        let mut b = Rect::NOTHING;
        for n in &g.nodes {
            if let Some((nr, ..)) = rects.get(&n.id) {
                b = b.union(Rect::from_min_size(n.pos, nr.size() / self.zoom));
            }
        }
        for gr in &g.groups {
            b = b.union(gr.rect);
        }
        let b = b.expand(60.0);
        let s = (size.x / b.width()).min(size.y / b.height());
        let off = (size - b.size() * s) / 2.0;
        let map = |p: Pos2| r.min + off + (p - b.min) * s;
        let painter = ui.painter_at(rect);
        painter.rect_filled(frame, 6.0, theme::panel());
        painter.rect_stroke(frame, 6.0, Stroke::new(1.0, theme::hair()), StrokeKind::Inside);
        painter.rect_filled(r, 3.0, theme::canvas());
        for gr in &g.groups {
            painter.rect_filled(
                Rect::from_min_max(map(gr.rect.min), map(gr.rect.max)).intersect(r),
                1.0,
                theme::group_color(gr.color).gamma_multiply(0.18),
            );
        }
        for n in &g.nodes {
            let Some((nr, t, _)) = rects.get(&n.id) else { continue };
            let c = theme::node_color(n.color, t.and_then(|t| t.kind.as_deref()));
            let c = if self.selected.contains(&n.id) {
                theme::accent()
            } else if n.mode == Mode::Active {
                c
            } else {
                c.gamma_multiply(0.4)
            };
            painter.rect_filled(Rect::from_min_size(map(n.pos), nr.size() / self.zoom * s), 0.0, c);
        }
        let view = Rect::from_min_max(self.world(rect, rect.min), self.world(rect, rect.max));
        painter.rect_stroke(
            Rect::from_min_max(map(view.min), map(view.max)).intersect(r),
            1.0,
            Stroke::new(1.0, theme::text_body()),
            StrokeKind::Inside,
        );
        self.mm = Some(super::Minimap {
            frame,
            inner: r,
            bounds: b,
            scale: s,
            off,
        });
    }

    /// The pointer at `p` (screen) in the minimap: the view centres there.
    pub(super) fn minimap_go(&mut self, rect: Rect, p: Pos2) {
        let Some(m) = &self.mm else { return };
        let w = m.bounds.min + (p.clamp(m.inner.min, m.inner.max) - m.inner.min - m.off) / m.scale;
        self.pan = rect.center() - rect.min - w.to_vec2() * self.zoom;
    }
}
