//! The node canvas, drawn with egui's painter. Controls: wheel or pinch zooms at the cursor; right- or middle-drag
//! pans; left-drag on empty space box-selects (Shift adds); dragging a node moves the selection; Delete or Backspace
//! removes it; F fits the graph in view. Wires: drag from an output socket onto an input socket of the same port type
//! (others dim and refuse), its end snapping onto a fitting input near the pointer (or the one a drop on the node under
//! it takes) and holding it until dragged clearly away, a label naming it; dragging out of a wired input picks its wire
//! up, out of an empty one draws a wire back to an output; Shift-dragging a wired output moves all its wires to another
//! output (they hold on to the one they leave until dragged clearly away, and snap back onto it); a wire near the canvas's edge pans the view; dropping on empty space opens the search with the node types
//! that take that port, wired on choice. Double-click or right-click empty space to add a node.
//! Values are edited on the nodes (widgets scaled with the view, from zoom 0.6) or in the Properties panel. A running
//! node shows its progress, a sampler its preview, an image node its image; the engine's problems mark their node
//! and input in red, with the message under the node.
//!
//! Beside the nodes (`extras`): groups (drag the title to move what is inside, the corner to resize, double-click the
//! title to rename), notes, reroute dots (double-click a wire to add one, drag to move, Shift+drag for another wire
//! from it, double-click to remove), and the minimap; a right-click selects (the selection toolbar holds the rest).

mod extras;
mod input;
mod node;

pub use extras::{ALIGNS, Align, GroupCmd, Item, NoteCmd};

/// What the app's menus can ask of the canvas (the keys and its own menus do the same).
#[derive(Clone, Copy)]
pub enum Command {
    Bypass,
    Mute,
    Collapse,
    Group,
    Align(Align),
    Delete,
    /// lock the selection, or unlock it if it all is locked
    Lock,
    Fit,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

use std::collections::{BTreeSet, HashMap, HashSet};

use egui::epaint::CubicBezierShape;
use egui::{
    Align2, Color32, CornerRadius, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureId, Vec2, pos2, vec2,
};
use pixelago_protocol::{InputKind, NodeTypeSpec};

use crate::editor::{
    Catalog, EGraph, ENode, HEADER_H, MAX_BOX, MIN_BOX, MIN_W, MULTILINE_ROWS, NODE_W, NodeLayout, ROW_H, SHOWN_BOX,
    SHOWN_H, VALUE_H, node_layout,
};
use crate::theme;
use crate::widgets::value_widget;

/// From this zoom on, values are edited on the nodes; below it they are drawn as text.
const WIDGET_ZOOM: f32 = 0.6;

/// The height of the box with the button to choose a picture, on a node that lacks one.
pub const PICK_H: f32 = 60.0;
/// The size, at zoom 1, of a one-line value's text: a number's figures' (12 px in a field 26 high, so in a value
/// row's field, `VALUE_H - 4` high, a little smaller).
const ONE_LINE: f32 = 12.0 * (VALUE_H - 4.0) / 26.0;
/// The share of a node's width a value row's label takes.
const LABEL_SHARE: f32 = 0.40;

/// What the app tells the canvas about a node's part in the current job.
/// A polyline with each inner corner replaced by a short arc of radius up to `r` (half the shorter side at most).
fn round_corners(pts: &[Pos2], r: f32) -> Vec<Pos2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for k in 1..pts.len() - 1 {
        let (p, c, n) = (pts[k - 1], pts[k], pts[k + 1]);
        let (din, dout) = ((c - p).length(), (n - c).length());
        let rr = r.min(din / 2.0).min(dout / 2.0);
        if rr < 0.5 {
            out.push(c);
            continue;
        }
        let a = c - (c - p).normalized() * rr;
        let b = c + (n - c).normalized() * rr;
        // a quadratic curve from a to b about the corner
        for i in 0..=6 {
            let t = i as f32 / 6.0;
            let q = a.to_vec2() * (1.0 - t) * (1.0 - t) + c.to_vec2() * 2.0 * t * (1.0 - t) + b.to_vec2() * t * t;
            out.push(q.to_pos2());
        }
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// A cable's swing: its middle (canvas units) as last seen, and how far its sag hangs off rest and how fast it moves
/// (canvas units). A node moving drags the middle along late; a spring pulls it back, damped, so it settles.
#[derive(Clone, Copy)]
struct Swing {
    mid: Pos2,
    off: Vec2,
    vel: Vec2,
    seen: bool,
}

/// The spring's stiffness and damping (about half of critical: a swing or two, settled in about a second), how much of
/// a move the cable's middle lags by, and the most it hangs off rest.
const SWING_K: f32 = 70.0;
const SWING_C: f32 = 8.0;
const SWING_LAG: f32 = 0.6;
const SWING_MAX: f32 = 90.0;

/// How wires are drawn (Preferences, Canvas, Wires).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum WireStyle {
    /// a curve leaving and arriving sideways
    #[default]
    Curved,
    /// a straight line between short sideways stubs
    Straight,
    /// right angles: out, across at the middle, in
    Angled,
    /// right angles with their corners rounded
    Rounded,
    /// hanging like a cable: a sag between its ends, deeper the longer it is
    Cable,
    /// not drawn (only the sockets show what is connected)
    Hidden,
}

impl WireStyle {
    /// The style for a wire that must show (the one being dragged): hidden wires drag as curves.
    fn max_visible(self) -> WireStyle {
        if self == WireStyle::Hidden {
            WireStyle::Curved
        } else {
            self
        }
    }

    pub const ALL: [(WireStyle, &'static str, &'static str); 6] = [
        (WireStyle::Curved, "curved", "Curved"),
        (WireStyle::Straight, "straight", "Straight"),
        (WireStyle::Angled, "angled", "Right angles"),
        (WireStyle::Rounded, "rounded", "Rounded"),
        (WireStyle::Cable, "cable", "Cable"),
        (WireStyle::Hidden, "hidden", "Hidden"),
    ];

    pub fn from_key(k: &str) -> WireStyle {
        Self::ALL.iter().find(|w| w.1 == k).map_or(WireStyle::Curved, |w| w.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeStatus {
    Queued,
    Running,
    Done,
    Reused,
    Failed,
    /// left out of the run: it needs a muted node
    Skipped,
}

enum Drag {
    None,
    Pan,
    Move,
    Box(Pos2),
    Wire {
        from: (u32, u32),
        port: u32,
        via: Vec<u32>,
        /// the input its loose end has snapped onto: see `wire_snap`
        snap: Option<End>,
    },
    /// a wire drawn backwards, out of an empty input (and its port) toward an output
    WireBack {
        to: (u32, String),
        port: u32,
        snap: Option<End>,
    },
    /// (Shift-drag from a wired output) all its wires moved together to another output: the inputs they go into, each
    /// with its port
    Fan {
        from: (u32, u32),
        tos: Vec<((u32, String), u32)>,
        snap: Option<End>,
    },
    Reroute(u32),
    /// a group and what it carries: nodes, notes, dots, groups inside it
    Group {
        id: u32,
        nodes: Vec<u32>,
        notes: Vec<u32>,
        dots: Vec<u32>,
        groups: Vec<u32>,
    },
    GroupSize(u32, Corner),
    Note(u32),
    NoteSize(u32, Corner),
    /// moving the view from the minimap
    Minimap,
    NodeSize(u32, Corner),
}

/// Where what a drag holds started: the moved nodes' places, or the rectangle of the node, group or note moved or
/// resized; and the pointer's way since (canvas units).
#[derive(Default)]
struct DragFrom {
    nodes: HashMap<u32, Pos2>,
    rect: Option<Rect>,
    gone: Vec2,
}

/// A socket a dragged wire's loose end can snap onto: a node's input (by name) or output (by slot).
#[derive(Clone, Debug, PartialEq)]
enum End {
    In(u32, String),
    Out(u32, u32),
}

impl End {
    fn node(&self) -> u32 {
        match self {
            End::In(n, _) | End::Out(n, _) => *n,
        }
    }
}

/// Which part of a group or note is under the pointer.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Title,
    Size(Corner),
    Body,
}

/// What the pointer is over that can be resized: all its corners show their grips.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Framed {
    Node(u32),
    Group(u32),
    Note(u32),
}

/// A corner of a node, group or note, by which it is resized.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    const ALL: [Corner; 4] = [
        Corner::BottomRight,
        Corner::BottomLeft,
        Corner::TopRight,
        Corner::TopLeft,
    ];

    fn left(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::BottomLeft)
    }

    fn top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }

    /// This corner of `r`.
    fn of(self, r: Rect) -> Pos2 {
        pos2(
            if self.left() { r.min.x } else { r.max.x },
            if self.top() { r.min.y } else { r.max.y },
        )
    }

    /// The corner of `r` whose square of `size` (inside `r`) holds `p`.
    fn at(r: Rect, p: Pos2, size: f32) -> Option<Corner> {
        Corner::ALL.into_iter().find(|c| {
            let q = c.of(r);
            let inward = vec2(if c.left() { size } else { -size }, if c.top() { size } else { -size });
            Rect::from_two_pos(q, q + inward).contains(p)
        })
    }

    /// Its grip: two short diagonal lines across the corner, `inset` in from it, `lens` long.
    fn ticks(self, painter: &egui::Painter, r: Rect, inset: f32, lens: [f32; 2], stroke: Stroke) {
        // (outward, along each axis)
        let (sx, sy) = (
            if self.left() { -1.0 } else { 1.0 },
            if self.top() { -1.0 } else { 1.0 },
        );
        let k = self.of(r) - vec2(sx * inset, sy * inset);
        for d in lens {
            painter.line_segment([k - vec2(sx * d, 0.0), k - vec2(0.0, sy * d)], stroke);
        }
    }

    /// The pointer over it: arrows along its diagonal.
    fn cursor(self) -> egui::CursorIcon {
        if self.left() == self.top() {
            egui::CursorIcon::ResizeNwSe
        } else {
            egui::CursorIcon::ResizeNeSw
        }
    }

    /// `r0` with this corner taken `gone` along (through `snap`), the opposite corner kept where it was, and never
    /// smaller than `min`.
    fn resize(self, r0: Rect, gone: Vec2, min: Vec2, snap: impl Fn(Pos2) -> Pos2) -> Rect {
        let p = snap(self.of(r0) + gone);
        let (mut a, mut b) = (r0.min, r0.max);
        if self.left() {
            a.x = p.x.min(b.x - min.x);
        } else {
            b.x = p.x.max(a.x + min.x);
        }
        if self.top() {
            a.y = p.y.min(b.y - min.y);
        } else {
            b.y = p.y.max(a.y + min.y);
        }
        Rect::from_min_max(a, b)
    }
}

struct Search {
    /// where the node goes, in canvas units, and where the box shows, on screen
    at: Pos2,
    screen: Pos2,
    text: String,
    /// a wire being dropped: its source and port, and the dots it passes
    from: Option<((u32, u32), u32)>,
    via: Vec<u32>,
    first: bool,
}

enum Hit {
    Out(u32, u32, u32),
    In(u32, String, u32),
    Node(u32),
    /// a node's collapse chevron
    Collapse(u32),
    /// a node's resize corner
    NodeSize(u32, Corner),
    Reroute(u32),
    Note(u32, Part),
    Group(u32, Part),
    Empty,
}

/// A picture on a node: a sampler's preview, an image node's image.
#[derive(Clone, Copy)]
pub struct Picture {
    pub tex: TextureId,
    pub size: Vec2,
    /// the size in pixels of the image it is a small copy of, said under it (none for a preview)
    pub full: Option<[u32; 2]>,
    /// it is a video's first frame: the video's length in seconds
    pub video: Option<f32>,
}

/// The room for an image's size under it, at zoom 1.
const CAPTION_H: f32 = 16.0;

impl Picture {
    fn caption(&self) -> f32 {
        if self.full.is_some() { CAPTION_H } else { 0.0 }
    }

    /// What is said under it: the image's size, and a video's length.
    pub fn said(&self) -> Option<String> {
        let size = crate::words::pixels(self.full?);
        Some(match self.video {
            Some(s) => format!("{size} · {s:.1} s"),
            None => size,
        })
    }
}

/// The second of a Compare images node's two pictures (the first is the node's own), and where the line between them
/// is, as a part of the picture's width: the first shows left of it, the second right of it.
#[derive(Clone, Copy)]
pub struct Compared {
    pub other: Picture,
    pub split: f32,
}

/// Where a picture `other` large is drawn over one of `size` drawn in `at`: over all of it where their shapes are the
/// same (within 3 %: a model's sizes are rounded), else whole inside it.
pub fn over(at: Rect, size: Vec2, other: Vec2) -> Rect {
    let shape = |s: Vec2| s.x.max(1.0) / s.y.max(1.0);
    if (shape(other) / shape(size) - 1.0).abs() < 0.03 {
        return at;
    }
    let s = (at.width() / other.x.max(1.0)).min(at.height() / other.y.max(1.0));
    Rect::from_center_size(at.center(), other * s)
}

/// The line between two compared pictures at `x`, down `at`, and which is which at the bottom on either side of it.
pub fn compare_line(p: &egui::Painter, at: Rect, x: f32, z: f32) {
    p.vline(x, at.y_range(), Stroke::new(3.0, Color32::from_black_alpha(120)));
    p.vline(x, at.y_range(), Stroke::new(1.0, Color32::WHITE));
    let side = 16.0 * z;
    for (name, c, fits) in [
        (
            "A",
            at.left_bottom() + vec2(1.0, -1.0) * (side / 2.0 + 5.0 * z),
            x - at.left(),
        ),
        (
            "B",
            at.right_bottom() - Vec2::splat(side / 2.0 + 5.0 * z),
            at.right() - x,
        ),
    ] {
        // (gone once the line reaches it: that picture no longer shows there)
        if fits > side + 10.0 * z && z > 0.4 {
            p.rect_filled(
                Rect::from_center_size(c, Vec2::splat(side)),
                3.0 * z,
                Color32::from_black_alpha(160),
            );
            let font = egui::FontId::proportional(11.0 * z);
            p.text(c, egui::Align2::CENTER_CENTER, name, font, Color32::WHITE);
        }
    }
}

/// What a node's picture offers under the pointer: to view it at full size (whether it can be now), and, for one a run
/// saved, to save it out of the app.
#[derive(Clone, Copy)]
pub struct View {
    pub view: bool,
    pub download: bool,
    /// it is a video: viewing it plays it
    pub video: bool,
    /// the kind of file the node loads, of which another can be chosen on this computer ("image" or "video")
    pub loads: Option<&'static str>,
    /// a mask can be painted on it
    pub mask: bool,
}

/// What every workflow's canvas shares, kept once by the app and lent to the canvas shown: the engine's file lists
/// and what it read from model files, the ports' names, and the canvas preferences.
#[derive(Default)]
pub struct Shared {
    /// the engine's files by folder (for file inputs)
    pub files: HashMap<String, Vec<String>>,
    /// folders a widget needs listed (the app asks the engine)
    pub want_files: BTreeSet<String>,
    /// a multiline value whose ⤢ was clicked (node, input): the app opens it in its large editor
    pub expand: Option<(u32, String)>,
    /// a Load image node to choose a picture for from this computer: the app opens the dialog
    pub choose: Option<u32>,
    /// one to paint a mask on its picture for
    pub mask: Option<u32>,
    /// a node whose picture is to be viewed at full size, and one whose picture is to be saved out of the app
    pub view: Option<u32>,
    pub download: Option<u32>,
    /// each port's carrier name (what its outputs are called), for its colour
    pub port_names: HashMap<u32, String>,
    /// each model file's family as the engine read it from the file (protocol 9), or why it has none
    pub families: HashMap<String, Result<String, String>>,
    /// changes whenever `families` does
    pub families_stamp: u64,
    /// (generic loader, family): the type that resolves it (the catalog's `resolves`)
    pub resolved: HashMap<(String, String), String>,
    /// each generic node's "any" port (a wire before its family is known), and the families' ports it stands for
    pub covers: HashMap<u32, HashSet<u32>>,
    pub prefs: Prefs,
    /// the canvas is full screen (the zoom bar's button shows the way out)
    pub fullscreen: bool,
    /// the shown workflow's names beyond its own variables (environment, global, the time) and its built-ins, as of
    /// this frame: for what a text's hover says the next run sends
    pub outer: crate::editor::vars::Outer,
    pub builtins: crate::editor::vars::Builtins,
}

impl Shared {
    /// Whether a wire from an output of port `out` may go into an input of port `inp`: the same port, or ports a
    /// generic node's "any" port stands for (a node with no family yet takes, or gives, any family's; the check says
    /// so once the families are known, if they differ).
    pub fn fits(&self, out: u32, inp: u32) -> bool {
        fits_in(&self.covers, out, inp)
    }

    /// A port's colour: what it carries, by the name of the outputs that make it.
    pub fn port_color(&self, port: u32) -> Color32 {
        self.port_names
            .get(&port)
            .map_or(theme::carrier_color(""), |n| theme::carrier_color(n))
    }
}

/// A painted icon in the zoom bar (the fonts lack these glyphs).
#[derive(Clone, Copy)]
enum BarIcon {
    /// four corners pointing outward
    Fit,
    /// a folded map
    Map,
    /// four arrows out to the corners (into full screen)
    Expand,
    /// four arrows in from the corners (out of full screen)
    Shrink,
}

/// An icon button the size of the bar's text buttons, lit on hover as they are (nothing moves); `on` draws the icon in
/// the text's colour, else dimmed (the minimap hidden).
fn bar_icon(ui: &mut egui::Ui, icon: BarIcon, on: bool) -> egui::Response {
    let h = ui.spacing().interact_size.y;
    let (r, resp) = ui.allocate_exact_size(vec2(h + 4.0, h), Sense::click());
    let p = ui.painter();
    if resp.hovered() || resp.is_pointer_button_down_on() {
        let w = &ui.visuals().widgets.hovered;
        p.rect(r, w.corner_radius, w.weak_bg_fill, w.bg_stroke, StrokeKind::Inside);
    }
    let c = if resp.hovered() {
        theme::text()
    } else if on {
        theme::text_body()
    } else {
        theme::muted()
    };
    let s = Stroke::new(1.3, c);
    let m = r.center();
    match icon {
        BarIcon::Fit => {
            let (a, k) = (5.5, 3.0);
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = m + vec2(sx * a, sy * a);
                p.line(vec![corner - vec2(0.0, sy * k), corner, corner - vec2(sx * k, 0.0)], s);
            }
        }
        BarIcon::Map => {
            // three panels folded in a zigzag
            let (w, t) = (5.5, 4.5);
            let x = [-w, -w / 3.0, w / 3.0, w];
            let top = [-t + 1.0, -t, -t + 1.0, -t];
            let pts: Vec<Pos2> = (0..4).map(|i| m + vec2(x[i], top[i])).collect();
            let bot: Vec<Pos2> = (0..4).map(|i| m + vec2(x[i], top[i] + 2.0 * t - 1.0)).collect();
            p.line(pts.clone(), s);
            p.line(bot.clone(), s);
            for i in 0..4 {
                p.line_segment([pts[i], bot[i]], s);
            }
        }
        BarIcon::Expand | BarIcon::Shrink => {
            // a diagonal to each corner, each with its head at its outer end (Expand) or its inner end (Shrink)
            let (inner, outer, k) = (2.0, 6.0, 2.5);
            for d in [vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0)] {
                let (a, b) = (m + d * inner, m + d * outer);
                p.line_segment([a, b], s);
                let (tip, sx, sy) = match icon {
                    BarIcon::Expand => (b, -d.x, -d.y),
                    _ => (a, d.x, d.y),
                };
                p.line(vec![tip + vec2(sx * k, 0.0), tip, tip + vec2(0.0, sy * k)], s);
            }
        }
    }
    resp
}

/// The canvas preferences (Preferences, Settings): how fast the wheel zooms (1 is the default), the dot grid,
/// snapping moved nodes to it, the minimap; whether the graph stays where it is on screen when the canvas's left or
/// top edge moves; how wires are drawn, their width (1 is the default), the selection's wires bright and the others
/// dimmed, and a flow along the wires into a running node.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefs {
    pub zoom_sensitivity: f32,
    pub dot_grid: bool,
    pub grid_style: GridStyle,
    pub grid_major: u32,
    pub grid_strength: f32,
    pub snap: bool,
    pub snap_size: bool,
    pub grid: f32,
    pub minimap: bool,
    pub graph_stays: bool,
    pub wire_style: WireStyle,
    pub wire_width: f32,
    pub wire_highlight: bool,
    pub wire_flow: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            zoom_sensitivity: 1.0,
            dot_grid: true,
            grid_style: GridStyle::Lines,
            grid_major: 4,
            grid_strength: 1.0,
            snap: false,
            snap_size: false,
            grid: GRID,
            minimap: true,
            graph_stays: true,
            wire_style: WireStyle::Curved,
            wire_width: 1.0,
            wire_highlight: true,
            wire_flow: true,
        }
    }
}

impl Prefs {
    /// The canvas preferences as the settings have them.
    pub fn of(s: &crate::settings::Settings) -> Prefs {
        Prefs {
            zoom_sensitivity: s.zoom_sensitivity,
            dot_grid: s.dot_grid,
            grid_style: GridStyle::from_key(&s.grid_style),
            grid_major: s.grid_major,
            grid_strength: s.grid_strength.clamp(0.2, 2.5),
            snap: s.snap,
            snap_size: s.snap_size,
            grid: if s.grid >= 4.0 { s.grid } else { GRID },
            minimap: s.minimap,
            graph_stays: s.graph_stays,
            wire_style: WireStyle::from_key(&s.wire_style),
            wire_width: s.wire_width,
            wire_highlight: s.wire_highlight,
            wire_flow: s.wire_flow,
        }
    }
}

pub struct Canvas {
    pan: Vec2,
    zoom: f32,
    /// each seed's value as the last run of its node sent it, by (node, input): a seed changed since shows ↺ to go
    /// back to it
    pub ran_seeds: HashMap<(u32, String), i64>,
    pub selected: BTreeSet<u32>,
    pub status: HashMap<u32, NodeStatus>,
    /// the nodes the next run would take from the engine's cache (the check's marks), shown "cached" where the
    /// node has no status of a run
    pub cached: std::collections::HashSet<u32>,
    /// a running sampler's step and steps
    pub progress: HashMap<u32, (u32, u32)>,
    pub pictures: HashMap<u32, Picture>,
    /// the second picture on each Compare images node
    pub compares: HashMap<u32, Compared>,
    /// what those that are files offer (a sampler's preview is none)
    pub views: HashMap<u32, View>,
    /// The text a node shows (Show text's, from the engine's Text message), under its rows as a picture would be.
    pub texts: HashMap<u32, String>,
    /// What the engine said about a node's run while it ran (a slow generation, and why): under it, in amber.
    pub notices: HashMap<u32, String>,
    /// the engine's problems by node: the input each names (if any) and its message
    pub problems: HashMap<u32, Vec<(Option<String>, String)>>,
    /// problems that name no node
    pub graph_problems: Vec<String>,
    /// the node the last run failed at, and why: marked with the problems until the graph is edited or run again
    pub failed: Option<(u32, String)>,
    /// each finished node's time, ms
    pub times: HashMap<u32, u64>,
    /// stacking: a node raised later is drawn above (and hit before) one raised earlier
    z: HashMap<u32, u64>,
    z_next: u64,
    /// the selection as of the last frame (newly selected nodes are raised)
    raised: BTreeSet<u32>,
    drag: Drag,
    /// the node, group or note under the pointer (or being resized), whose corners show their grips
    framed: Option<Framed>,
    /// where what a drag holds started (`DragFrom`) and how far the pointer has gone since (canvas units), so it
    /// snaps to the grid as it goes, not only once let go
    drag_from: DragFrom,
    search: Option<Search>,
    /// fit the graph in view after this many frames (after a load: the panels settle first)
    fit: AutoFit,
    /// where the canvas was drawn last
    last_rect: Rect,
    /// each cable's swing (Cable wires), by the input it ends at and its segment
    swing: std::cell::RefCell<HashMap<(u32, String, usize), Swing>>,
    /// a selected group, note or dot (nodes are in `selected`)
    pub item: Option<Item>,
    /// a group whose title is being edited, and whether its field still has to take the keyboard
    rename: Option<(u32, bool)>,
    /// a node whose name is being edited, and whether its field still has to take the keyboard
    rename_node: Option<(u32, bool)>,
    /// a field's socket was double-clicked: the app makes a value node for it (node, field)
    pub make_value: Option<(u32, String)>,
    /// a field shown as a socket whose wire is being dragged away: back to a field unless the wire is put back
    unplugged: Option<(u32, String)>,
    /// the minimap's button under it was clicked: the app turns the minimap on or off in the settings
    pub toggle_minimap: bool,
    /// the full screen button beside it was clicked: the app puts the canvas full screen, or back
    pub toggle_fullscreen: bool,
    /// a template being placed: its outline follows the pointer until a click drops it (`placed`) or Esc
    pub placing: Option<Placing>,
    /// a template dropped, and where (its nodes' top-left corner, canvas units): the app adds it there
    pub placed: Option<(Pos2, Placing)>,
    /// the name of a template whose placing Esc let go (taken by the app for the status line)
    pub unplaced: Option<String>,
    /// a new note whose text takes the keyboard
    focus_note: Option<u32>,
    /// where the minimap was drawn last
    mm: Option<Minimap>,
    /// where the zoom controls were last drawn: the minimap sits on them, as wide
    bar: Option<Rect>,
    /// drawn before (`last_rect` is where): a move of its corner is kept off the graph
    drawn: bool,
    /// Space held over the canvas (not typed into a text field): a left-drag anywhere pans
    space: bool,
    /// a Space-drag panning now (it goes on if Space is let go first)
    space_pan: bool,
}

/// A template being placed on the canvas: its name, and the rectangles of its nodes, groups and notes (canvas units,
/// from its nodes' top-left corner), drawn as an outline at the pointer.
#[derive(Clone, Debug)]
pub struct Placing {
    pub name: String,
    pub boxes: Vec<Rect>,
    /// the template's graph, as a file
    pub file: serde_json::Value,
}

impl Placing {
    /// The outline's bounds (from its nodes' top-left corner).
    fn bounds(&self) -> Rect {
        self.boxes.iter().fold(Rect::NOTHING, |b, r| b.union(*r))
    }
}

/// Room a fit leaves at the canvas's top, for the run bar floating there.
const FIT_TOP: f32 = 46.0;
/// How far from the view's edges a node is that was brought into view.
const REVEAL_EDGE: f32 = 16.0;

/// Seconds the canvas must keep its size after a fit before the fit is done with.
const SETTLE_FIT: f64 = 0.5;

/// A fit of the graph that is due: on until the view is moved or the canvas keeps its size for `SETTLE_FIT`; the last
/// fit's canvas size, pan, zoom and time.
#[derive(Default)]
struct AutoFit {
    on: bool,
    done: Option<(Vec2, Vec2, f32, f64)>,
}

/// Where the minimap is on screen and how it maps the graph: its frame, its drawing area, the graph's bounds (canvas
/// units), the scale and the offset inside the area.
struct Minimap {
    frame: Rect,
    inner: Rect,
    bounds: Rect,
    scale: f32,
    off: Vec2,
}

/// Whether ports `out` and `inp` meet: the same, or one or both an "any" port standing for the other (`covers`).
pub fn fits_in(covers: &HashMap<u32, HashSet<u32>>, out: u32, inp: u32) -> bool {
    let of = |p: u32| covers.get(&p);
    out == inp
        || of(out).is_some_and(|c| c.contains(&inp))
        || of(inp).is_some_and(|c| c.contains(&out))
        || of(out).zip(of(inp)).is_some_and(|(a, b)| !a.is_disjoint(b))
}

/// What each generic node's "any" ports stand for: the ports of the types resolving it, input by name and output by
/// slot (from the catalog).
pub fn covers_of(catalog: &[NodeTypeSpec]) -> HashMap<u32, HashSet<u32>> {
    let mut c: HashMap<u32, HashSet<u32>> = HashMap::new();
    for r in catalog {
        let Some(g) = r.resolves.as_ref().and_then(|g| catalog.iter().find(|t| &t.name == g)) else {
            continue;
        };
        for (a, b) in g.outputs.iter().zip(&r.outputs) {
            if a.port != b.port {
                c.entry(a.port).or_default().insert(b.port);
            }
        }
        for i in &g.inputs {
            if let (InputKind::Wire { port: a, .. }, Some(InputKind::Wire { port: b, .. })) =
                (&i.kind, r.inputs.iter().find(|j| j.name == i.name).map(|j| &j.kind))
                && a != b
            {
                c.entry(*a).or_default().insert(*b);
            }
        }
    }
    c
}

/// The grid's step, in canvas units: the dots, and where snapped nodes land.
pub const GRID: f32 = 24.0;
/// How the background grid is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridStyle {
    Dots,
    Lines,
    Crosses,
}

impl GridStyle {
    /// Each style: its key in the settings and its name.
    pub const ALL: [(GridStyle, &str, &str); 3] = [
        (GridStyle::Dots, "dots", "Dots"),
        (GridStyle::Lines, "lines", "Lines"),
        (GridStyle::Crosses, "crosses", "Crosses"),
    ];
    pub fn from_key(k: &str) -> GridStyle {
        Self::ALL.iter().find(|s| s.1 == k).map_or(GridStyle::Dots, |s| s.0)
    }
}

/// The major-line counts offered in Preferences (0: none).
pub const GRID_MAJORS: [u32; 4] = [0, 4, 5, 8];

/// The grid steps offered in Preferences.
pub const GRIDS: [f32; 7] = [8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 48.0];

/// `p` on the nearest grid point, `step` apart.
fn on_grid(p: Pos2, step: f32) -> Pos2 {
    pos2((p.x / step).round() * step, (p.y / step).round() * step)
}

const SOCKET_R: f32 = 5.5;
/// The zoom controls' bounds (as a fraction).
const ZOOM_MIN: f32 = 0.08;
const ZOOM_MAX: f32 = 3.0;
/// The zoom figure's width in the zoom controls: "300%" with room either side.
const ZOOM_FIELD_W: f32 = 48.0;

/// A dragged wire's loose end snaps onto a fitting input this close to the pointer (screen pixels, at any zoom)...
const SNAP_ON: f32 = 22.0;
/// ...and lets go of it only once the pointer is this far from it (or nearer another fitting input).
const SNAP_OFF: f32 = 46.0;

/// Within this far of the canvas's edge (screen pixels), a dragged wire pans the view...
const EDGE: f32 = 40.0;
/// ...at up to this many pixels a second, faster the nearer the edge (or past it).
const EDGE_SPEED: f32 = 900.0;

/// Which socket a dragged wire's loose end holds, given the fitting sockets' distances from the pointer (screen
/// pixels), the socket a drop on the node under the pointer would take (`body`), and the one it holds now with its
/// distance: the nearest within `SNAP_ON`, else `body`, else the one it holds while within `SNAP_OFF`, else none.
fn pick_snap<K: Clone + PartialEq>(
    near: impl IntoIterator<Item = (K, f32)>,
    body: Option<K>,
    held: Option<(K, f32)>,
) -> Option<K> {
    let nearest = near
        .into_iter()
        .filter(|(_, d)| *d <= SNAP_ON)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let held = held.filter(|(_, d)| *d <= SNAP_OFF).map(|(k, _)| k);
    nearest.map(|(k, _)| k).or(body).or(held)
}

/// How the view pans with a wire dragged to `p` near (or past) the edge of the canvas `rect`: each axis from -1 to 1,
/// toward revealing what lies beyond that edge (multiplied by `EDGE_SPEED` and the frame's time).
fn edge_pan(rect: Rect, p: Pos2) -> Vec2 {
    let inner = rect.shrink(EDGE);
    let axis = |v: f32, lo: f32, hi: f32| {
        if v < lo {
            ((lo - v) / EDGE).min(1.0)
        } else if v > hi {
            -((v - hi) / EDGE).min(1.0)
        } else {
            0.0
        }
    };
    vec2(
        axis(p.x, inner.left(), inner.right()),
        axis(p.y, inner.top(), inner.bottom()),
    )
}

fn wire_port(k: &InputKind) -> Option<u32> {
    match k {
        InputKind::Wire { port, .. } => Some(*port),
        _ => None,
    }
}

/// Whether value row `i` is a loader's file and the node's only value: then it has no label, its dropdown the
/// row's whole width (the node's title says what the file is).
pub(crate) fn bare_file(t: &NodeTypeSpec, lay: &NodeLayout, i: usize) -> bool {
    let inp = &t.inputs[i];
    inp.name == "file" && inp.ui.folder.is_some() && lay.values.len() == 1
}

/// Where a value input's widget goes on a node (screen), and how many lines a multiline text shows; `bare`, a row
/// without a label (`bare_file`).
fn value_rect(nr: Rect, top: f32, h: f32, multiline: bool, bare: bool, z: f32) -> (Rect, usize) {
    let w = nr.width() / z;
    if multiline {
        let r = Rect::from_min_size(
            pos2(nr.min.x + 8.0 * z, nr.min.y + (top + ROW_H) * z),
            vec2(w - 16.0, h - ROW_H - 2.0) * z,
        );
        (r, ((h / ROW_H) as usize).saturating_sub(2).max(1))
    } else {
        let x0 = if bare { 8.0 } else { w * LABEL_SHARE };
        (
            Rect::from_min_size(
                pos2(nr.min.x + x0 * z, nr.min.y + (top + 2.0) * z),
                vec2(w - x0 - 8.0, VALUE_H - 4.0) * z,
            ),
            1,
        )
    }
}

/// A resizable box on a node: its height now (canvas units), the height it has by default, and the most it can be
/// given (the least is `MIN_BOX`).
struct BoxSize {
    now: f32,
    own: f32,
    max: f32,
}

/// A box's grip, at the bottom right of the box `r` on screen (shown with the pointer over the box): a drag makes the
/// box taller or shorter, the node with it, and the node wider or narrower; a double-click fits the box to its text
/// (`fit`: the height that shows it all), and again gives it back its own height. The height given is kept in the
/// node's `boxes` under `key`. Answers whether the node changed (a drag let go, a double-click).
#[allow(clippy::too_many_arguments)]
fn box_grip(
    ui: &mut egui::Ui,
    id: egui::Id,
    n: &mut ENode,
    key: &str,
    r: Rect,
    lay: &NodeLayout,
    z: f32,
    b: BoxSize,
    fit: impl FnOnce(&egui::Ui) -> f32,
) -> bool {
    let grip = ui.interact(
        Rect::from_min_max(r.max - vec2(14.0, 14.0) * z, r.max),
        id.with("grip"),
        Sense::click_and_drag(),
    );
    let mut want = None;
    if grip.dragged() {
        let d = grip.drag_delta() / z;
        want = Some(b.now + d.y);
        if d.x != 0.0 {
            let s = n.size.get_or_insert(vec2(lay.width, lay.height));
            s.x = (s.x.max(MIN_W) + d.x).max(MIN_W);
        }
    }
    if grip.double_clicked() {
        let fit = fit(ui).clamp(MIN_BOX, b.max);
        want = Some(if (b.now - fit).abs() < 1.0 { b.own } else { fit });
    }
    if let Some(h) = want {
        let h = h.clamp(MIN_BOX, b.max);
        if let Some(s) = &mut n.size {
            s.y = s.y.max(lay.height) + (h - b.now);
        }
        if (h - b.own).abs() < 0.5 {
            n.boxes.remove(key);
        } else {
            n.boxes.insert(key.to_string(), h);
        }
    }
    let active = grip.dragged() || grip.hovered();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
    }
    if active || ui.rect_contains_pointer(r) {
        Corner::BottomRight.ticks(
            ui.painter(),
            r,
            3.0 * z,
            [4.0 * z, 8.0 * z],
            Stroke::new(1.0, theme::faint()),
        );
    }
    grip.drag_stopped() || grip.double_clicked()
}

/// A multiline field's grip (`box_grip`): its row is the box with its label's line above it.
fn text_box_grip(
    ui: &mut egui::Ui,
    id: egui::Id,
    n: &mut ENode,
    name: &str,
    r: Rect,
    lay: &NodeLayout,
    z: f32,
) -> bool {
    let own = MULTILINE_ROWS as f32 * ROW_H;
    let now = n.boxes.get(name).copied().unwrap_or(own);
    let text = match n.lits.get(name) {
        Some(pixelago_protocol::Input::Text(t)) => t.clone(),
        _ => String::new(),
    };
    let fit = |ui: &egui::Ui| {
        // (the box's own font: the numbers' size)
        let font = egui::FontId::proportional(ONE_LINE * z);
        // (as the box lays it out: inside its margins, a scroll bar's width spared)
        let wrap = r.width() - (14.0 + ui.spacing().scroll.allocated_width()) * z;
        let job = egui::text::LayoutJob::simple(text, font, Color32::WHITE, wrap);
        let text_h = crate::steady::layout(ui.ctx(), job, z).size().y / z;
        ROW_H + 2.0 + text_h + 2.0 * 4.0 + 2.0 + 4.0
    };
    let b = BoxSize { now, own, max: MAX_BOX };
    box_grip(ui, id, n, name, r, lay, z, b, fit)
}

/// A node's layout at its size: its type's rows and its picture's box; a collapsed node, its header with every socket
/// at its middle; a resized node, its width and height, the room it gains going to its picture, else to its text boxes.
/// `shown` is the height of the box for a run's text (`Canvas::lay`), placed as a picture is.
pub fn layout_of(n: &ENode, t: Option<&NodeTypeSpec>, pic: Option<&Picture>, shown: Option<f32>) -> NodeLayout {
    let mut l = node_layout(t);
    let w = n.size.map_or(NODE_W, |s| s.x.max(MIN_W));
    l.width = w;
    if n.collapsed {
        let y = HEADER_H / 2.0;
        for v in &mut l.wires {
            v.1 = y;
        }
        l.outs.fill(y);
        l.values.clear();
        l.height = HEADER_H;
        return l;
    }
    // each multiline text's row as tall as its grip made it
    if let Some(t) = t {
        let mut shift = 0.0;
        for v in &mut l.values {
            v.1 += shift;
            if let Some(h) = n.boxes.get(&t.inputs[v.0].name).filter(|_| t.inputs[v.0].ui.multiline) {
                shift += h - v.2;
                v.2 = *h;
            }
        }
        l.height += shift;
    }
    let rows = l.height;
    // the picture as wide as the node, no taller than 1.5 times that
    let fit = |p: &Picture| (w - 16.0) * (p.size.y / p.size.x.max(1.0)).min(1.5) + 8.0 + p.caption();
    let Some(size) = n.size else {
        l.picture = pic.map_or(shown.unwrap_or(0.0), fit);
        l.height = rows + l.picture;
        return l;
    };
    if pic.is_some() || shown.is_some() {
        // the room below the rows, a picture never less than its width's worth (a node sized before it had one, or
        // sized for a picture of another shape, would show it narrower than the node)
        l.picture = (size.y - rows).max(pic.map_or(56.0, fit));
    } else {
        let multi = l.values.iter().filter(|v| v.2 > VALUE_H).count();
        if multi > 0 {
            let add = (size.y - rows).max(0.0) / multi as f32;
            let mut shift = 0.0;
            for v in &mut l.values {
                v.1 += shift;
                if v.2 > VALUE_H {
                    v.2 += add;
                    shift += add;
                }
            }
        }
    }
    l.height = (rows + l.picture).max(size.y);
    l
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas {
            pan: vec2(40.0, 40.0),
            zoom: 1.0,
            ran_seeds: HashMap::new(),
            selected: BTreeSet::new(),
            status: HashMap::new(),
            cached: Default::default(),
            progress: HashMap::new(),
            pictures: HashMap::new(),
            compares: HashMap::new(),
            views: HashMap::new(),
            texts: HashMap::new(),
            notices: HashMap::new(),
            problems: HashMap::new(),
            graph_problems: Vec::new(),
            failed: None,
            times: HashMap::new(),
            z: HashMap::new(),
            z_next: 0,
            raised: BTreeSet::new(),
            drag: Drag::None,
            framed: None,
            drag_from: DragFrom::default(),
            search: None,
            fit: AutoFit::default(),
            last_rect: Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)),
            swing: Default::default(),
            item: None,
            rename: None,
            rename_node: None,
            make_value: None,
            unplugged: None,
            toggle_minimap: false,
            toggle_fullscreen: false,
            placing: None,
            placed: None,
            unplaced: None,
            focus_note: None,
            mm: None,
            bar: None,
            drawn: false,
            space: false,
            space_pan: false,
        }
    }
}

impl Canvas {
    /// A new canvas placed where `other` was drawn (a new tab's, until it is drawn itself).
    pub fn placed_like(other: &Canvas) -> Canvas {
        Canvas {
            last_rect: other.last_rect,
            ..Canvas::default()
        }
    }

    /// Fits the graph in view from the next frame drawn, and again whenever the canvas changes size while it
    /// settles (the panels, the window, the screen's scale), until the view is moved or it has settled.
    pub fn fit_later(&mut self) {
        self.fit = AutoFit { on: true, done: None };
    }

    /// The view: the pan (screen points from the canvas's corner) and the zoom.
    pub fn view(&self) -> (Vec2, f32) {
        (self.pan, self.zoom)
    }

    /// Sets the view (a tab reopened as it was left): no fit.
    pub fn set_view(&mut self, pan: Vec2, zoom: f32) {
        // (a view that is not numbers is none: the canvas stays as it is, fitting its graph if it was going to)
        if !(pan.x.is_finite() && pan.y.is_finite() && zoom.is_finite()) {
            return;
        }
        self.pan = pan;
        self.zoom = zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        self.fit = AutoFit::default();
    }

    /// Fits the graph while a fit is due (see `fit_later`), before the frame is drawn.
    fn auto_fit(&mut self, ui: &egui::Ui, rect: Rect, g: &EGraph, cat: &Catalog) {
        if !self.fit.on || cat.is_empty() {
            return;
        }
        // an empty canvas has nothing to fit (and its first node must not be zoomed to)
        if g.nodes.is_empty() {
            self.fit = AutoFit::default();
            return;
        }
        let now = ui.input(|i| i.time);
        match self.fit.done {
            // moved since: the view is the user's
            Some((_, pan, zoom, _)) if pan != self.pan || zoom != self.zoom => self.fit = AutoFit::default(),
            // the canvas is as large as when fitted: settled once it stays so
            Some((size, _, _, at)) if size == rect.size() => {
                if now - at >= SETTLE_FIT {
                    self.fit = AutoFit::default();
                    // one more frame: what waits for the fit (a test's zoom or screenshot) sees it done
                    ui.ctx().request_repaint();
                } else {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs_f64(SETTLE_FIT - (now - at)));
                }
            }
            _ => {
                self.fit(rect, g, cat);
                self.fit.done = Some((rect.size(), self.pan, self.zoom, now));
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(SETTLE_FIT));
            }
        }
    }

    /// The middle of the view, in canvas units (where the palette adds nodes).
    pub fn center(&self) -> Pos2 {
        self.world(self.last_rect, self.last_rect.center()) - vec2(NODE_W / 2.0, 60.0)
    }

    /// Where the canvas was drawn last, on screen.
    pub fn last_rect(&self) -> Rect {
        self.last_rect
    }

    /// The node under a screen point (as last drawn).
    pub fn node_at(&self, p: Pos2, g: &EGraph, cat: &Catalog) -> Option<u32> {
        match self.hit(self.last_rect, g, cat, p) {
            Hit::Node(id) | Hit::NodeSize(id, _) | Hit::Out(id, ..) | Hit::In(id, ..) => Some(id),
            _ => None,
        }
    }

    /// A node's rectangle on the screen (as last drawn).
    pub fn node_screen_rect(&self, id: u32, g: &EGraph, cat: &Catalog) -> Option<Rect> {
        let n = g.node(id)?;
        Some(self.node_rect(self.last_rect, n.pos, &self.lay(n, n.spec(cat))))
    }

    /// A screen point in canvas units (where a node's corner goes).
    pub fn to_canvas(&self, p: Pos2) -> Pos2 {
        self.world(self.last_rect, p) - vec2(NODE_W / 2.0, 20.0)
    }

    fn raise(&mut self, id: u32) {
        self.z_next += 1;
        self.z.insert(id, self.z_next);
    }

    /// How many times a node was raised: a change is a change of the stacking, kept with the session.
    pub fn raises(&self) -> u64 {
        self.z_next
    }

    /// `g` with its nodes bottom to top, as they are drawn: stored so, a graph reopened stacks as it was left (its
    /// order is the stacking of nodes never raised).
    pub fn stacked(&self, g: &EGraph) -> EGraph {
        let mut s = g.clone();
        s.nodes = self.order(g).into_iter().map(|i| g.nodes[i].clone()).collect();
        s
    }

    /// The nodes' indices bottom to top: by when each was last raised, then by their order in the graph.
    fn order(&self, g: &EGraph) -> Vec<usize> {
        let mut o: Vec<usize> = (0..g.nodes.len()).collect();
        o.sort_by_key(|&i| (self.z.get(&g.nodes[i].id).copied().unwrap_or(0), i));
        o
    }

    /// Does `c` (from the app's menus); answers whether the graph changed.
    pub fn command(&mut self, g: &mut EGraph, cat: &Catalog, c: Command) -> bool {
        let rect = self.last_rect;
        let zoom_by = |cv: &mut Canvas, f: f32| {
            let at = rect.center();
            let w = cv.world(rect, at);
            cv.zoom = (cv.zoom * f).clamp(ZOOM_MIN, ZOOM_MAX);
            cv.pan = at - rect.min - w.to_vec2() * cv.zoom;
        };
        match c {
            Command::Bypass => self.toggle_mode(g, crate::editor::Mode::Bypass),
            Command::Mute => self.toggle_mode(g, crate::editor::Mode::Mute),
            Command::Collapse => self.toggle_collapse(g),
            Command::Group => self.group_selection(g, cat),
            Command::Align(a) => self.align(g, cat, a),
            Command::Lock => self.toggle_lock(g),
            Command::Delete => {
                if !self.selected.is_empty() {
                    self.delete_selected(g)
                } else {
                    self.item.is_some() && self.remove_item(g)
                }
            }
            Command::Fit => {
                self.fit(rect, g, cat);
                false
            }
            Command::ZoomIn => {
                zoom_by(self, 1.25);
                false
            }
            Command::ZoomOut => {
                zoom_by(self, 1.0 / 1.25);
                false
            }
            Command::ZoomReset => {
                let f = 1.0 / self.zoom;
                zoom_by(self, f);
                false
            }
        }
    }

    /// The selected nodes' box on screen (as last drawn), if any are selected.
    pub fn selection_rect(&self, g: &EGraph, cat: &Catalog) -> Option<Rect> {
        let rect = self.last_rect;
        g.nodes
            .iter()
            .filter(|n| self.selected.contains(&n.id))
            .map(|n| self.node_rect(rect, n.pos, &self.lay(n, n.spec(cat))))
            .reduce(|a, b| a.union(b))
    }

    /// A drag is under way (moving nodes, drawing a box or a wire, panning): floating tools keep out of the way.
    /// A node, group or note being resized is not one: the selection toolbar stays with it.
    pub fn busy(&self) -> bool {
        !matches!(
            self.drag,
            Drag::None | Drag::NodeSize(..) | Drag::GroupSize(..) | Drag::NoteSize(..)
        )
    }

    /// Something is selected (nodes, or a group, note or dot).
    pub fn has_selection(&self) -> bool {
        !self.selected.is_empty() || self.item.is_some()
    }

    /// Whether a pending fit has been done.
    pub fn settled(&self) -> bool {
        !self.fit.on
    }

    /// Zooms to `z` about the point `at` (screen), as the zoom controls do.
    pub fn zoom_to(&mut self, z: f32, at: Pos2) {
        let w = self.world(self.last_rect, at);
        self.zoom = z.clamp(ZOOM_MIN, ZOOM_MAX);
        self.pan = at - self.last_rect.min - w.to_vec2() * self.zoom;
    }

    /// Moves the view (the benchmark's panning).
    pub fn nudge(&mut self, d: Vec2) {
        self.pan += d;
    }

    fn screen(&self, rect: Rect, p: Pos2) -> Pos2 {
        rect.min + self.pan + p.to_vec2() * self.zoom
    }

    fn world(&self, rect: Rect, s: Pos2) -> Pos2 {
        ((s - rect.min - self.pan) / self.zoom).to_pos2()
    }

    /// Whether a node has a box for the text a run shows: Show text always (an empty box before its first run), any
    /// other node once a run has sent it a text.
    pub fn shows_text(&self, n: &ENode) -> bool {
        self.texts.contains_key(&n.id) || crate::editor::values::base_kind(&n.kind) == "ShowText"
    }

    /// Whether a node takes a picture, a sound or a video from the input folder and has none chosen: it shows a button to choose
    /// one, where the picture will be.
    pub fn lacks_picture(&self, n: &ENode, t: Option<&NodeTypeSpec>) -> bool {
        let empty = |i: &pixelago_protocol::InputSpec| {
            crate::editor::takes_file(i).is_some()
                && !matches!(n.lits.get(&i.name), Some(pixelago_protocol::Input::Text(f)) if !f.is_empty())
        };
        !n.collapsed && !self.pictures.contains_key(&n.id) && t.is_some_and(|t| t.inputs.iter().any(empty))
    }

    /// A node's layout at its size, with its picture or its text.
    pub fn lay(&self, n: &ENode, t: Option<&NodeTypeSpec>) -> NodeLayout {
        // (a box under the rows for the text a run shows, of its own height, the text scrolling inside it; a node
        // sized by hand gives it the room below its rows)
        let shown = (self.shows_text(n) && !n.collapsed && !self.pictures.contains_key(&n.id))
            .then(|| n.boxes.get(SHOWN_BOX).copied().unwrap_or(SHOWN_H))
            .or(self.lacks_picture(n, t).then_some(PICK_H));
        layout_of(n, t, self.pictures.get(&n.id), shown)
    }

    /// A node's size in canvas units.
    pub fn size(&self, n: &ENode, cat: &Catalog) -> Vec2 {
        let l = self.lay(n, n.spec(cat));
        vec2(l.width, l.height)
    }

    fn node_rect(&self, rect: Rect, pos: Pos2, lay: &NodeLayout) -> Rect {
        Rect::from_min_size(self.screen(rect, pos), vec2(lay.width, lay.height) * self.zoom)
    }

    /// The socket of input `i` (its index in the type's inputs), if it is wired.
    fn in_socket(&self, nr: Rect, lay: &NodeLayout, i: usize) -> Option<Pos2> {
        lay.wires
            .iter()
            .find(|(k, _)| *k == i)
            .map(|(_, y)| pos2(nr.min.x, nr.min.y + y * self.zoom))
    }

    /// Where value field `i` (its index in the type's inputs) has its socket while it shows (the pointer over its
    /// row, or a wire in hand that fits it): its row's left edge, level with its label.
    fn field_socket(&self, nr: Rect, lay: &NodeLayout, t: &NodeTypeSpec, i: usize) -> Option<Pos2> {
        let (_, top, _) = lay.values.iter().find(|(k, ..)| *k == i)?;
        let mid = if t.inputs[i].ui.multiline { ROW_H } else { VALUE_H } * 0.5;
        Some(pos2(nr.min.x, nr.min.y + (top + mid) * self.zoom))
    }

    fn out_socket(&self, nr: Rect, lay: &NodeLayout, j: usize) -> Pos2 {
        pos2(
            nr.max.x,
            nr.min.y + lay.outs.get(j).copied().unwrap_or(HEADER_H) * self.zoom,
        )
    }

    /// Where a socket is on screen (None when it has none; a collapsed node's share its header's middle).
    fn end_pos(&self, rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>, e: &End) -> Option<Pos2> {
        let (nr, t, lay) = rects.get(&e.node())?;
        match e {
            End::In(_, name) => {
                let t = (*t)?;
                let i = t.inputs.iter().position(|i| &i.name == name)?;
                self.in_socket(*nr, lay, i)
                    .or_else(|| self.field_socket(*nr, lay, t, i))
                    .or_else(|| self.field_socket(*nr, lay, t, crate::editor::values::twin_of(t, i)?))
            }
            End::Out(_, slot) => Some(self.out_socket(*nr, lay, *slot as usize)),
        }
    }

    /// The wire in hand: whether it looks for inputs (`Some(true)`, drawn from an output) or outputs (`Some(false)`,
    /// drawn back from an input, or a fan of wires), and the socket it has snapped onto.
    fn wire_hand(&self) -> Option<(bool, Option<&End>)> {
        match &self.drag {
            Drag::Wire { snap, .. } => Some((true, snap.as_ref())),
            Drag::WireBack { snap, .. } | Drag::Fan { snap, .. } => Some((false, snap.as_ref())),
            _ => None,
        }
    }

    /// Whether the wire in hand may go into input port `port` of node `node`.
    fn takes_in(&self, sh: &Shared, node: u32, port: u32) -> bool {
        matches!(&self.drag, Drag::Wire { from, port: p, .. } if from.0 != node && sh.fits(*p, port))
    }

    /// Whether the wire in hand may come from output `slot` (port `port`) of node `node`: drawn back from an input, an
    /// output whose port fits it; a fan, the output it was taken from, or another fitting every input it goes into (on
    /// none of their nodes).
    fn takes_out(&self, sh: &Shared, node: u32, slot: u32, port: u32) -> bool {
        match &self.drag {
            Drag::WireBack { to, port: ip, .. } => to.0 != node && sh.fits(port, *ip),
            Drag::Fan { from, tos, .. } => {
                *from == (node, slot) || tos.iter().all(|(to, ip)| to.0 != node && sh.fits(port, *ip))
            }
            _ => false,
        }
    }

    /// The socket of node `id` a drop of the wire in hand on its body takes: its first input that fits, a free one
    /// first; or its first output that fits (a fan's own output before any other of its node).
    fn body_end(&self, g: &EGraph, cat: &Catalog, sh: &Shared, id: u32, inputs: bool) -> Option<End> {
        let t = g.node(id)?.spec(cat)?;
        if inputs {
            let names: Vec<&String> = t
                .inputs
                .iter()
                .filter(|i| wire_port(&i.kind).is_some_and(|p| self.takes_in(sh, id, p)))
                .map(|i| &i.name)
                .collect();
            let free = names
                .iter()
                .find(|n| !g.wires.iter().any(|w| w.to.0 == id && &&w.to.1 == *n));
            free.or(names.first()).map(|n| End::In(id, (*n).clone()))
        } else if let Drag::Fan { from, .. } = &self.drag
            && from.0 == id
        {
            Some(End::Out(id, from.1))
        } else {
            (0..t.outputs.len())
                .find(|&j| self.takes_out(sh, id, j as u32, t.outputs[j].port))
                .map(|j| End::Out(id, j as u32))
        }
    }

    /// The socket's name as the label by the pointer gives it: the node's title, then the input's or output's.
    fn end_name(&self, g: &EGraph, cat: &Catalog, e: &End) -> Option<String> {
        let n = g.node(e.node())?;
        let t = n.spec(cat)?;
        let part = match e {
            End::In(_, name) => t.inputs.iter().find(|i| &i.name == name)?.label().to_string(),
            End::Out(_, slot) => t.outputs.get(*slot as usize)?.name.clone(),
        };
        Some(format!("{} · {part}", n.title(Some(t))))
    }

    /// A wire being dragged: its loose end snaps onto the nearest socket that fits within `SNAP_ON` screen pixels of
    /// the pointer, else onto the one a drop on the node under the pointer takes, and holds it until the pointer is
    /// `SNAP_OFF` away or nearer another (so it neither flickers at the edge nor needs aiming at the socket itself).
    /// Inputs for a wire from an output; outputs for one drawn back from an input, or a fan. A drop while snapped
    /// connects there.
    fn wire_snap(&mut self, rect: Rect, g: &EGraph, cat: &Catalog, sh: &Shared, pointer: Option<Pos2>) {
        let (Some((inputs, snap)), Some(p)) = (self.wire_hand(), pointer) else {
            return;
        };
        let rects = self.rects(rect, g, cat);
        let mut near = Vec::new();
        for n in g.nodes.iter().filter(|n| !n.collapsed) {
            let Some((nr, Some(t), lay)) = rects.get(&n.id) else {
                continue;
            };
            if !nr.expand(SNAP_ON).contains(p) {
                continue;
            }
            if inputs {
                for (i, inp) in t.inputs.iter().enumerate() {
                    if let (Some(ip), Some(sp)) = (wire_port(&inp.kind), self.in_socket(*nr, lay, i))
                        && self.takes_in(sh, n.id, ip)
                    {
                        near.push((End::In(n.id, inp.name.clone()), sp.distance(p)));
                    }
                }
                // a value field a wire of its shape fits: its socket shows, and a drop there turns it into one
                if !crate::editor::values::is_value(&n.kind) {
                    for (i, ..) in &lay.values {
                        let (name, port) = crate::editor::values::field_target(t, *i);
                        if let Some(sp) = self.field_socket(*nr, lay, t, *i)
                            && self.takes_in(sh, n.id, port)
                        {
                            near.push((End::In(n.id, name), sp.distance(p)));
                        }
                    }
                }
            } else {
                for (j, o) in t.outputs.iter().enumerate() {
                    if self.takes_out(sh, n.id, j as u32, o.port) {
                        near.push((End::Out(n.id, j as u32), self.out_socket(*nr, lay, j).distance(p)));
                    }
                }
            }
        }
        let held = snap.and_then(|e| Some((e.clone(), self.end_pos(&rects, e)?.distance(p))));
        // the node under the pointer: the socket a drop there takes (unless it holds one of that node's already)
        let body = match self.hit(rect, g, cat, p) {
            Hit::Node(id) | Hit::Collapse(id) | Hit::NodeSize(id, _) => {
                let keep = held.as_ref().is_some_and(|(e, d)| e.node() == id && *d <= SNAP_OFF);
                if keep {
                    None
                } else {
                    self.body_end(g, cat, sh, id, inputs)
                }
            }
            _ => None,
        };
        let picked = pick_snap(near, body, held);
        if let Drag::Wire { snap, .. } | Drag::WireBack { snap, .. } | Drag::Fan { snap, .. } = &mut self.drag {
            *snap = picked;
        }
    }

    /// A wire dragged near the canvas's edge pans the view that way (the nearer the edge, the faster).
    fn wire_edge_pan(&mut self, ui: &egui::Ui, rect: Rect, pointer: Option<Pos2>) {
        let (Some(_), Some(p)) = (self.wire_hand(), pointer) else {
            return;
        };
        let v = edge_pan(rect, p);
        if v != Vec2::ZERO {
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            self.pan += v * EDGE_SPEED * dt;
            ui.ctx().request_repaint();
        }
    }

    /// By the pointer, while a dragged wire has snapped: where it goes ("→ Sample · negative"), or where it comes from
    /// ("← Load VAE · vae", with how many wires a fan moves).
    fn draw_wire_label(&self, ui: &egui::Ui, rect: Rect, g: &EGraph, cat: &Catalog, pointer: Option<Pos2>) {
        let (Some((inputs, Some(e))), Some(p)) = (self.wire_hand(), pointer) else {
            return;
        };
        let Some(name) = self.end_name(g, cat, e) else {
            return;
        };
        let text = match &self.drag {
            Drag::Fan { tos, .. } if tos.len() > 1 => format!("← {name} · {} wires", tos.len()),
            _ if inputs => format!("→ {name}"),
            _ => format!("← {name}"),
        };
        let painter = ui
            .ctx()
            .layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("wire-label")))
            .with_clip_rect(rect);
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), theme::text());
        let at = p + vec2(16.0, 14.0);
        let bg = Rect::from_min_size(at, galley.size()).expand2(vec2(6.0, 3.0));
        painter.rect(
            bg,
            theme::RADIUS,
            theme::raised(),
            Stroke::new(1.0, theme::hair_strong()),
            StrokeKind::Outside,
        );
        painter.galley(at, galley, theme::text());
    }

    /// Every node's layout and screen rectangle.
    fn rects<'a>(
        &self,
        rect: Rect,
        g: &EGraph,
        cat: &'a Catalog,
    ) -> HashMap<u32, (Rect, Option<&'a NodeTypeSpec>, NodeLayout)> {
        g.nodes
            .iter()
            .map(|n| {
                let t = n.spec(cat);
                let lay = self.lay(n, t);
                (n.id, (self.node_rect(rect, n.pos, &lay), t, lay))
            })
            .collect()
    }

    /// The run ended: the nodes it did not get to, or was at, are waiting for nothing any more.
    pub fn end_run(&mut self) {
        self.status
            .retain(|_, s| !matches!(s, NodeStatus::Queued | NodeStatus::Running));
    }

    /// Moves the view just as far as it takes to show all of the node `id` at the zoom there is, with the room its picture
    /// may take when it comes. One larger than the view shows its top left corner.
    pub fn reveal(&mut self, g: &EGraph, cat: &Catalog, id: u32) {
        let Some(n) = g.node(id) else { return };
        let spec = n.spec(cat);
        let mut size = self.size(n, cat);
        size.y = size
            .y
            .max(crate::editor::node_height(spec) + crate::editor::picture_room(spec));
        let rect = self.last_rect;
        let node = Rect::from_min_size(self.screen(rect, n.pos), size * self.zoom);
        let room = rect.with_min_y(rect.min.y + FIT_TOP).shrink(REVEAL_EDGE);
        let way = |from: f32, to: f32, low: f32, high: f32| {
            if from < low || to - from > high - low {
                low - from
            } else {
                (high - to).min(0.0)
            }
        };
        self.pan += vec2(
            way(node.min.x, node.max.x, room.min.x, room.max.x),
            way(node.min.y, node.max.y, room.min.y, room.max.y),
        );
    }

    /// Selects the node `id` alone and centres the view on it (zoomed in to 100% if it was far out).
    pub fn show_node(&mut self, g: &EGraph, cat: &Catalog, id: u32) {
        let Some(n) = g.node(id) else { return };
        self.item = None;
        self.selected = [id].into_iter().collect();
        let rect = self.last_rect;
        if self.zoom < 0.6 {
            self.zoom = 1.0;
        }
        let c = Rect::from_min_size(n.pos, self.size(n, cat)).center();
        let room = rect.with_min_y(rect.min.y + FIT_TOP);
        self.pan = room.center() - rect.min - c.to_vec2() * self.zoom;
    }

    /// Fits every node in view.
    fn fit(&mut self, rect: Rect, g: &EGraph, cat: &Catalog) {
        if g.nodes.is_empty() {
            return;
        }
        let mut b = Rect::NOTHING;
        for n in &g.nodes {
            b = b.union(Rect::from_min_size(n.pos, self.size(n, cat)));
        }
        for gr in &g.groups {
            b = b.union(gr.rect);
        }
        for note in &g.notes {
            b = b.union(note.rect);
        }
        let b = b.expand(30.0);
        // (a graph with a part at no finite place has no bounds to fit)
        if !b.is_finite() {
            return;
        }
        // (below the run bar floating at the top)
        let room = rect.with_min_y(rect.min.y + FIT_TOP);
        self.zoom = (room.width() / b.width())
            .min(room.height() / b.height())
            .clamp(0.08, 1.5);
        self.pan = (room.size() - b.size() * self.zoom) / 2.0 + (room.min - rect.min) - b.min.to_vec2() * self.zoom;
    }

    /// What is under the screen point `p`: sockets first, then nodes, topmost first.
    fn hit(&self, rect: Rect, g: &EGraph, cat: &Catalog, p: Pos2) -> Hit {
        let r = (SOCKET_R + 4.0) * self.zoom.max(0.6);
        for i in self.order(g).into_iter().rev() {
            let n = &g.nodes[i];
            let t = n.spec(cat);
            let lay = self.lay(n, t);
            let nr = self.node_rect(rect, n.pos, &lay);
            if !nr.expand(r).contains(p) {
                continue;
            }

            if let Some(t) = t {
                for (j, o) in t.outputs.iter().enumerate() {
                    if self.out_socket(nr, &lay, j).distance(p) <= r {
                        return Hit::Out(n.id, j as u32, self.out_port(n, cat, j).unwrap_or(o.port));
                    }
                }
                // a collapsed node's inputs share one point: a wire dropped on the node finds its input
                for (i, inp) in t.inputs.iter().enumerate().filter(|_| !n.collapsed) {
                    if let (Some(port), Some(sp)) = (wire_port(&inp.kind), self.in_socket(nr, &lay, i))
                        && sp.distance(p) <= r
                    {
                        return Hit::In(n.id, inp.name.clone(), port);
                    }
                }
                // a value field's socket, shown while the pointer is over its row: a wire drawn back from it
                if !n.collapsed && !crate::editor::values::is_value(&n.kind) {
                    for (i, ..) in &lay.values {
                        if self.field_socket(nr, &lay, t, *i).is_some_and(|sp| sp.distance(p) <= r) {
                            // (a field with a wired twin: the twin's socket)
                            let (name, port) = crate::editor::values::field_target(t, *i);
                            return Hit::In(n.id, name, port);
                        }
                    }
                }
            }
            // (after the sockets) a corner resizes it (its very corner: the chevron is next to the top left), the
            // chevron collapses it
            if !n.collapsed
                && let Some(c) = Corner::at(nr, p, if p.y < nr.center().y { 8.0 } else { 12.0 })
            {
                return Hit::NodeSize(n.id, c);
            }
            if self.on_chevron(nr, p) {
                return Hit::Collapse(n.id);
            }
            if nr.contains(p) {
                return Hit::Node(n.id);
            }
        }
        self.hit_extras(rect, g, p)
    }

    /// Whether `p` is on the collapse chevron of the node at `nr`: the header's left end, where titles are drawn.
    fn on_chevron(&self, nr: Rect, p: Pos2) -> bool {
        let z = self.zoom;
        z >= node::TEXT_ZOOM
            && Rect::from_min_size(nr.min, vec2(node::CHEVRON_W * z, crate::editor::HEADER_H * z)).contains(p)
    }

    /// Draws the canvas and handles its input; answers whether the graph changed.
    pub fn show(&mut self, ui: &mut egui::Ui, g: &mut EGraph, cat: &Catalog, sh: &mut Shared) -> bool {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        // the canvas's corner moved (the left sidebar opened, closed or was resized): the graph stays where it was on
        // screen, as it does when the right edge moves (the view is kept relative to the corner)
        let moved = rect.min - self.last_rect.min;
        if self.drawn && sh.prefs.graph_stays && moved != Vec2::ZERO {
            self.pan -= moved;
            if let Some(d) = &mut self.fit.done {
                d.1 -= moved;
            }
        }
        self.drawn = true;
        self.last_rect = rect;
        self.auto_fit(ui, rect, g, cat);
        let mut changed = false;
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let shift = ui.input(|i| i.modifiers.shift);

        // (zoom at the cursor only when the canvas itself is under the pointer, not a drop-down or window above it)
        let on_top = pointer.is_some_and(|p| ui.ctx().layer_id_at(p) == Some(ui.layer_id()));
        // Space held, pressed over the canvas while no text field has the keyboard and Space is no command's key
        let space_down = ui.input(|i| i.key_down(egui::Key::Space));
        self.space =
            space_down && (self.space || on_top && !ui.ctx().egui_wants_keyboard_input() && crate::keys::space_free());
        self.wheel_zoom(ui, &resp, rect, pointer, on_top, sh);

        // a template being placed: a click drops it where its outline is, Esc lets it go; the view still moves
        let placing = self.placing.is_some();
        if placing {
            changed |= self.place(ui, rect, pointer, on_top);
        }

        // drags (while placing, only the view's)
        let primary = resp.dragged_by(egui::PointerButton::Primary);
        if resp.drag_started() && !(placing && primary) {
            changed |= self.drag_start(ui, &resp, rect, g, cat, shift);
        }
        if resp.dragged() && !(placing && primary) {
            changed |= self.drag_on(resp.drag_delta(), rect, g, cat, sh, pointer);
        }
        self.wire_edge_pan(ui, rect, pointer);
        self.wire_snap(rect, g, cat, sh, pointer);
        if resp.drag_stopped() && !(placing && primary) {
            changed |= self.drag_end(rect, g, cat, sh, pointer);
        }

        // clicks (in the minimap, they only move the view)
        let on_map = pointer.is_some_and(|p| self.mm.as_ref().is_some_and(|m| m.frame.contains(p)));
        if on_map
            && resp.clicked()
            && let Some(p) = pointer
        {
            self.minimap_go(rect, p);
        }
        if resp.clicked()
            && !on_map
            && !placing
            && let Some(p) = pointer
        {
            changed |= self.click(rect, g, cat, p, shift);
        }
        if resp.double_clicked()
            && !on_map
            && !placing
            && let Some(p) = pointer
        {
            changed |= self.double_click(rect, g, cat, sh, p);
        }
        if resp.secondary_clicked()
            && !on_map
            && !placing
            && let Some(p) = pointer
        {
            self.secondary_click(rect, g, cat, p);
        }

        // keys, when no text field has the keyboard
        if resp.hovered() && self.search.is_none() && !ui.ctx().egui_wants_keyboard_input() {
            changed |= self.keys(ui, rect, g, cat);
        }
        self.raise_selected();

        let rects = self.rects(rect, g, cat);
        self.resize_cursor(ui, &resp, rect, g, cat, pointer, on_top);
        if on_top && let Some(p) = pointer {
            self.compare_follow(rect, g, cat, &rects, p);
        }
        self.draw_backdrop(ui, rect, g, &rects, pointer, sh);
        changed |= self.notes_ui(ui, rect, g, &rects);
        changed |= self.draw_nodes(ui, rect, g, &rects, sh);
        self.draw_wire_label(ui, rect, g, cat, pointer);
        self.draw_box(ui, rect, pointer);
        self.draw_placing(ui, rect, pointer);
        self.draw_minimap(ui, rect, g, &rects, sh);
        self.zoom_controls(ui, rect, g, cat, sh);
        changed |= self.rename_ui(ui, rect, g);
        changed |= self.rename_node_ui(ui, rect, g, cat);
        if self.search_ui(ui, rect, g, cat, sh) {
            changed = true;
        }
        self.space_drag(ui, &resp, rect);
        changed
    }

    /// The line between a node's two compared pictures goes where the pointer is over them, and stays there after.
    fn compare_follow(
        &mut self,
        rect: Rect,
        g: &EGraph,
        cat: &Catalog,
        rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>,
        p: Pos2,
    ) {
        if self.compares.is_empty() || !matches!(self.drag, Drag::None) || !rect.contains(p) {
            return;
        }
        let Hit::Node(id) = self.hit(rect, g, cat, p) else {
            return;
        };
        if g.node(id).is_none_or(|n| n.collapsed) {
            return;
        }
        let (Some((nr, _, lay)), Some(pic)) = (rects.get(&id), self.pictures.get(&id)) else {
            return;
        };
        let at = node::picture_rect(*nr, lay, self.zoom, pic);
        if at.contains(p)
            && let Some(c) = self.compares.get_mut(&id)
        {
            c.split = (p.x - at.left()) / at.width();
        }
    }

    /// With Space held, a cover over the whole canvas (above its nodes' fields, groups, notes and controls) takes
    /// the pointer: a drag pans, a click does nothing.
    fn space_drag(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect) {
        if !self.space && !self.space_pan {
            return;
        }
        let cover = ui.interact(rect, resp.id.with("space_pan"), Sense::drag());
        if cover.dragged() {
            if !self.space_pan {
                self.space_pan = true;
                self.drag = Drag::Pan;
            }
            self.pan += cover.drag_delta();
        }
        if self.space_pan && !cover.dragged() {
            self.space_pan = false;
            self.drag = Drag::None;
        }
    }

    /// Where a template being placed goes with the pointer at `p`: its top-left corner, the outline's top middle a
    /// little above the pointer.
    fn place_corner(&self, rect: Rect, p: Pos2, pl: &Placing) -> Pos2 {
        let b = pl.bounds();
        self.world(rect, p) - vec2(b.center().x, b.top() + 12.0)
    }

    /// A template being placed: Esc lets it go; a click on the canvas (not the minimap) drops it (`placed`).
    fn place(&mut self, ui: &egui::Ui, rect: Rect, pointer: Option<Pos2>, on_top: bool) -> bool {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.unplaced = self.placing.take().map(|pl| pl.name);
            return false;
        }
        let Some(p) = pointer.filter(|p| rect.contains(*p) && on_top) else {
            return false;
        };
        let on_map = self.mm.as_ref().is_some_and(|m| m.frame.contains(p));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        if !on_map && ui.input(|i| i.pointer.primary_clicked()) {
            let pl = self.placing.take().expect("placing");
            self.placed = Some((self.place_corner(rect, p, &pl), pl));
        }
        false
    }

    /// The outline of a template being placed, at the pointer: each node, group and note as a faint box with an
    /// accent edge, and the template's name over it.
    fn draw_placing(&self, ui: &egui::Ui, rect: Rect, pointer: Option<Pos2>) {
        let (Some(pl), Some(p)) = (&self.placing, pointer.filter(|p| rect.contains(*p))) else {
            return;
        };
        let at = self.place_corner(rect, p, pl);
        let painter = ui.painter().with_clip_rect(rect);
        let edge = Stroke::new(1.5, theme::accent());
        let fill = theme::accent().gamma_multiply(0.08);
        for b in &pl.boxes {
            let r = Rect::from_min_max(
                self.screen(rect, at + b.min.to_vec2()),
                self.screen(rect, at + b.max.to_vec2()),
            );
            painter.rect(r, 6.0 * self.zoom, fill, edge, egui::StrokeKind::Inside);
        }
        let top = self.screen(rect, at + pl.bounds().left_top().to_vec2());
        painter.text(
            top - vec2(0.0, 6.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{} · click to place, Esc to cancel", pl.name),
            egui::FontId::proportional(12.0),
            theme::text(),
        );
        ui.ctx().request_repaint();
    }

    /// Newly selected nodes come to the front (a click, a drag, a paste, a node added).
    fn raise_selected(&mut self) {
        let fresh: Vec<u32> = self
            .selected
            .iter()
            .copied()
            .filter(|id| !self.raised.contains(id))
            .collect();
        for id in fresh {
            self.raise(id);
        }
        self.raised = self.selected.clone();
    }

    /// Over a corner of a node, group or note (or resizing one): arrows along that corner's diagonal; over a node's
    /// collapse chevron, a pointing hand; over what a drag moves (a node, a group's title band, a note, a dot), an open
    /// hand, closed while it moves; panning (the minimap's view too), a closed hand.
    #[allow(clippy::too_many_arguments)]
    fn resize_cursor(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        rect: Rect,
        g: &EGraph,
        cat: &Catalog,
        pointer: Option<Pos2>,
        on_top: bool,
    ) {
        let node_free = |id: u32| g.node(id).is_some_and(|n| !n.locked && !n.collapsed);
        let group_free = |id: u32| g.groups.iter().any(|gr| gr.id == id && !gr.locked);
        let unlocked = |id: u32| g.node(id).is_some_and(|n| !n.locked);
        let grab = Some(egui::CursorIcon::Grab);
        let (icon, framed) = match self.drag {
            // Space held: the open hand, whatever is under it
            Drag::None if self.space => (on_top.then_some(egui::CursorIcon::Grab), None),
            // moving something: the closed hand (not over locked nodes, which stay put)
            Drag::Move if !self.drag_from.nodes.is_empty() => (Some(egui::CursorIcon::Grabbing), None),
            // (panning, on the canvas or the minimap, holds the view itself)
            Drag::Pan | Drag::Minimap | Drag::Reroute(_) | Drag::Group { .. } | Drag::Note(_) => {
                (Some(egui::CursorIcon::Grabbing), None)
            }
            Drag::NodeSize(id, c) => (Some(c.cursor()), Some(Framed::Node(id))),
            Drag::GroupSize(id, c) => (Some(c.cursor()), Some(Framed::Group(id))),
            Drag::NoteSize(id, c) => (Some(c.cursor()), Some(Framed::Note(id))),
            // (a widget on the canvas, a note's text say, takes the hover: the grips still show, without the cursor)
            Drag::None if on_top && pointer.is_some_and(|p| rect.contains(p)) => {
                let p = pointer.unwrap_or_default();
                match self.hit(rect, g, cat, p) {
                    Hit::NodeSize(id, c) if node_free(id) => (Some(c.cursor()), Some(Framed::Node(id))),
                    // what a drag moves: the open hand
                    Hit::Node(id) => (
                        unlocked(id).then_some(egui::CursorIcon::Grab),
                        node_free(id).then_some(Framed::Node(id)),
                    ),
                    Hit::NodeSize(id, _) | Hit::Out(id, ..) | Hit::In(id, ..) => {
                        (None, node_free(id).then_some(Framed::Node(id)))
                    }
                    Hit::Collapse(id) => (
                        Some(egui::CursorIcon::PointingHand),
                        node_free(id).then_some(Framed::Node(id)),
                    ),
                    Hit::Group(id, Part::Size(c)) if group_free(id) => (Some(c.cursor()), Some(Framed::Group(id))),
                    Hit::Group(id, Part::Title) if group_free(id) => (grab, Some(Framed::Group(id))),
                    Hit::Group(id, _) => (None, group_free(id).then_some(Framed::Group(id))),
                    Hit::Note(id, Part::Size(c)) => (Some(c.cursor()), Some(Framed::Note(id))),
                    Hit::Note(id, _) => (grab, Some(Framed::Note(id))),
                    Hit::Reroute(_) => (grab, None),
                    // inside a group is empty canvas, but still the group's
                    Hit::Empty => (
                        None,
                        g.groups
                            .iter()
                            .rev()
                            .find(|gr| self.screen_rect(rect, gr.rect).contains(p))
                            .filter(|gr| !gr.locked)
                            .map(|gr| Framed::Group(gr.id)),
                    ),
                }
            }
            _ => (None, None),
        };
        self.framed = framed;
        // (the open hand only where nothing else is under the pointer: a node's field or drop-down takes its own drag
        // or click, though the canvas still counts as hovered beneath it)
        let alone = || {
            let ctx = ui.ctx();
            let hovered: Vec<egui::Id> = ctx.interaction_snapshot(|s| s.hovered.iter().copied().collect());
            // (what only senses hover, such as the panel the canvas is in, does not count)
            hovered
                .into_iter()
                .filter(|id| *id != resp.id)
                .all(|id| ctx.read_response(id).is_none_or(|r| !r.sense.interactive()))
        };
        let icon = icon.filter(|i| self.space || *i != egui::CursorIcon::Grab || alone());
        if let Some(i) = icon.filter(|_| resp.hovered() || self.space || !matches!(self.drag, Drag::None)) {
            ui.ctx().set_cursor_icon(i);
        }
    }

    /// Each node in view, then its widgets, bottom to top: a node above covers the one below, widgets included;
    /// answers whether a value changed.
    fn draw_nodes(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        g: &mut EGraph,
        rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>,
        sh: &mut Shared,
    ) -> bool {
        let mut changed = false;
        // the nodes in view, bottom to top (the order of `order`: sorted after the cull, so only those in view are)
        let view = rect.expand(80.0);
        let mut shown: Vec<(usize, u32)> = g
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| rects.get(&n.id).is_some_and(|(nr, ..)| nr.intersects(view)))
            .map(|(i, n)| (i, n.id))
            .collect();
        shown.sort_by_key(|&(i, id)| (self.z.get(&id).copied().unwrap_or(0), i));
        let widgets = self.zoom >= WIDGET_ZOOM;
        let style = if widgets { Some(self.node_style(ui)) } else { None };
        // (one buffer for every node's sockets)
        let mut sockets = Vec::new();
        for (k, &(i, id)) in shown.iter().enumerate() {
            // (asked only at widget zoom, where few nodes are in view)
            let covered = |r: Rect| {
                shown[k + 1..]
                    .iter()
                    .any(|(_, id)| rects.get(id).is_some_and(|(a, ..)| a.intersects(r)))
            };
            self.draw_node(ui, rect, g, &g.nodes[i], rects, sh, &mut sockets);
            if let Some(style) = &style {
                let (nr, t, lay) = &rects[&id];
                if let Some(t) = t
                    && self.node_widgets(
                        ui,
                        rect,
                        &mut g.nodes[i],
                        t,
                        *nr,
                        lay,
                        style,
                        &covered,
                        (&g.wires, &g.vars, g.choices.seed),
                        sh,
                    )
                {
                    changed = true;
                }
            }
        }
        changed
    }

    /// The port a node's output `slot` carries: its type's, a generic node's for its family once it has one.
    pub fn out_port(&self, n: &ENode, cat: &Catalog, slot: usize) -> Option<u32> {
        n.spec(cat)?.outputs.get(slot).map(|o| o.port)
    }

    /// The canvas behind the nodes: the ground, the grid, the wires.
    fn draw_backdrop(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        g: &EGraph,
        rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>,
        pointer: Option<Pos2>,
        sh: &Shared,
    ) {
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, theme::canvas());
        if sh.prefs.dot_grid {
            self.draw_grid(&painter, rect, &sh.prefs);
        }
        let view = rect.expand(40.0);
        self.draw_groups(&painter, rect, g);
        let width = (2.8 * self.zoom).clamp(1.0, 4.0) * sh.prefs.wire_width;
        // with nodes selected, their wires stay bright and the others dim
        let highlight = sh.prefs.wire_highlight && !self.selected.is_empty();
        let now = painter.ctx().input(|i| i.time);
        let mut flowing = false;
        let dt = painter.ctx().input(|i| i.stable_dt).min(1.0 / 30.0);
        let mut swinging = false;
        let cables = sh.prefs.wire_style == WireStyle::Cable;
        if cables {
            for s in self.swing.borrow_mut().values_mut() {
                s.seen = false;
            }
        }
        // wires, each through its dots
        let mut dot_color: HashMap<u32, Color32> = HashMap::new();
        // (a fan's wires are drawn below, from the pointer)
        let fan = match &self.drag {
            Drag::Fan { from, tos, .. } => Some((*from, tos)),
            _ => None,
        };
        let in_fan =
            |w: &crate::editor::EWire| fan.is_some_and(|(f, tos)| w.from == f && tos.iter().any(|t| t.0 == w.to));
        for w in &g.wires {
            if in_fan(w) {
                continue;
            }
            let Some((pts, color)) = self.wire_path(rect, g, w, rects) else {
                continue;
            };
            for d in &w.via {
                dot_color.insert(*d, color);
            }
            if sh.prefs.wire_style == WireStyle::Hidden {
                continue;
            }
            let lit = !highlight || self.selected.contains(&w.from.0) || self.selected.contains(&w.to.0);
            let color = if lit {
                color
            } else {
                color.gamma_multiply(if theme::is_light() { 0.5 } else { 0.3 })
            };
            // into a running node: dashes moving along it, toward the node
            let flow = sh.prefs.wire_flow && self.status.get(&w.to.0) == Some(&NodeStatus::Running);
            for (k, seg) in pts.windows(2).enumerate() {
                // a cable: its swing, then its points hanging off rest by it
                let shape = if cables {
                    let off = self.swing_of((w.to.0, w.to.1.clone(), k), seg[0], seg[1], rect, dt, &mut swinging);
                    let pts = self.cable_points(seg[0], seg[1], off);
                    Rect::from_points(&pts)
                        .expand(width)
                        .intersects(view)
                        .then(|| egui::Shape::line(pts, Stroke::new(width, color)))
                } else {
                    self.wire_shape_as(sh.prefs.wire_style, seg[0], seg[1], Stroke::new(width, color), view)
                };
                if let Some(shape) = shape {
                    painter.add(shape);
                    if flow {
                        let path = self.wire_points_as(sh.prefs.wire_style, seg[0], seg[1]);
                        let dash = (10.0 * self.zoom).max(4.0);
                        let offset = -((now as f32 * 40.0 * self.zoom.max(0.3)) % (dash * 2.5));
                        painter.extend(egui::Shape::dashed_line_with_offset(
                            &path,
                            Stroke::new(width * 0.55, Color32::from_white_alpha(170)),
                            &[dash],
                            &[dash * 1.5],
                            offset,
                        ));
                        flowing = true;
                    }
                }
            }
        }
        if cables {
            // (cables gone, or not drawn this frame, are forgotten)
            self.swing.borrow_mut().retain(|_, s| s.seen);
        }
        if flowing || swinging {
            painter.ctx().request_repaint();
        }
        // the wire in hand (drawn even with wires hidden), its loose end on the socket it has snapped onto, else at
        // the pointer
        if let Some(p) = pointer {
            let p = self.wire_hand().and_then(|(_, e)| self.end_pos(rects, e?)).unwrap_or(p);
            let mut segs: Vec<(Pos2, Pos2, Color32)> = Vec::new();
            match &self.drag {
                // from its output (or its last dot) to the pointer
                Drag::Wire { from, port, via, .. } => {
                    let start = match via.last().and_then(|d| g.reroute(*d)) {
                        Some(d) => Some(self.screen(rect, d)),
                        None => rects
                            .get(&from.0)
                            .map(|(fr, _, fl)| self.out_socket(*fr, fl, from.1 as usize)),
                    };
                    segs.extend(start.map(|a| (a, p, sh.port_color(*port))));
                }
                // from the pointer to its input
                Drag::WireBack { to, port, .. } => {
                    segs.extend(
                        self.end_pos(rects, &End::In(to.0, to.1.clone()))
                            .map(|b| (p, b, sh.port_color(*port))),
                    );
                }
                // each wire from the pointer, through its dots, to its input
                Drag::Fan { .. } => {
                    for w in g.wires.iter().filter(|w| in_fan(w)) {
                        if let Some((mut pts, color)) = self.wire_path(rect, g, w, rects) {
                            pts[0] = p;
                            segs.extend(pts.windows(2).map(|s| (s[0], s[1], color)));
                        }
                    }
                }
                _ => {}
            }
            for (a, b, color) in segs {
                if let Some(shape) = self.wire_shape_as(
                    sh.prefs.wire_style.max_visible(),
                    a,
                    b,
                    Stroke::new(width, color),
                    Rect::EVERYTHING,
                ) {
                    painter.add(shape);
                }
            }
        }
        self.draw_dots(&painter, rect, g, &dot_color);
    }

    /// A wire segment's points on screen, as `style` draws it.
    fn wire_points_as(&self, style: WireStyle, a: Pos2, b: Pos2) -> Vec<Pos2> {
        let stub = 16.0 * self.zoom;
        // right angles: out to the right, across at the middle, in from the left; a wire going back runs between
        // the rows
        let corners = || {
            if b.x - a.x >= 2.0 * stub {
                let mx = (a.x + b.x) / 2.0;
                vec![a, pos2(mx, a.y), pos2(mx, b.y), b]
            } else {
                let my = (a.y + b.y) / 2.0;
                vec![
                    a,
                    pos2(a.x + stub, a.y),
                    pos2(a.x + stub, my),
                    pos2(b.x - stub, my),
                    pos2(b.x - stub, b.y),
                    b,
                ]
            }
        };
        match style {
            WireStyle::Curved | WireStyle::Hidden => {
                let c = self.curve(a, b);
                (0..=24).map(|i| extras::bezier(&c, i as f32 / 24.0)).collect()
            }
            WireStyle::Straight => vec![a, a + vec2(stub, 0.0), b - vec2(stub, 0.0), b],
            WireStyle::Angled => corners(),
            WireStyle::Rounded => round_corners(&corners(), 10.0 * self.zoom),
            WireStyle::Cable => self.cable_points(a, b, Vec2::ZERO),
        }
    }

    /// A cable's points on screen: a parabola hanging below the line between its ends (a cable's catenary, near
    /// enough), the sag a quarter of the span (at most 160 canvas units), moved by `off` (screen units) most at the
    /// middle (its swing).
    fn cable_points(&self, a: Pos2, b: Pos2, off: Vec2) -> Vec<Pos2> {
        let sag = ((b - a).length() * 0.25).min(160.0 * self.zoom).max(6.0 * self.zoom);
        (0..=24)
            .map(|i| {
                let t = i as f32 / 24.0;
                let bell = 4.0 * t * (1.0 - t);
                a + (b - a) * t + (vec2(0.0, sag) + off) * bell
            })
            .collect()
    }

    /// A cable's swing this frame (screen units): its middle's move since the last frame (in canvas units, so panning
    /// and zooming do not swing it) drags its sag along late, and the spring pulls it back. Sets `moving` while it has
    /// not settled.
    fn swing_of(&self, key: (u32, String, usize), a: Pos2, b: Pos2, rect: Rect, dt: f32, moving: &mut bool) -> Vec2 {
        let mid = self.world(rect, a + (b - a) * 0.5);
        let mut all = self.swing.borrow_mut();
        let s = all.entry(key).or_insert(Swing {
            mid,
            off: Vec2::ZERO,
            vel: Vec2::ZERO,
            seen: true,
        });
        s.seen = true;
        let moved = mid - s.mid;
        s.mid = mid;
        // a jump (a graph opened, a node pasted far away) does not swing
        if moved.length() < 400.0 {
            s.off -= moved * SWING_LAG;
        }
        let acc = -s.off * SWING_K - s.vel * SWING_C;
        s.vel += acc * dt;
        s.off += s.vel * dt;
        if s.off.length() > SWING_MAX {
            s.off = s.off.normalized() * SWING_MAX;
        }
        if s.off.length() < 0.05 && s.vel.length() < 0.05 {
            s.off = Vec2::ZERO;
            s.vel = Vec2::ZERO;
        } else {
            *moving = true;
        }
        s.off * self.zoom
    }

    /// A wire segment's shape in `style` (None when it lies outside `view`, or wires are hidden).
    fn wire_shape_as(&self, style: WireStyle, a: Pos2, b: Pos2, stroke: Stroke, view: Rect) -> Option<egui::Shape> {
        match style {
            WireStyle::Hidden => None,
            WireStyle::Curved => {
                let c = self.curve(a, b);
                Rect::from_points(&c)
                    .intersects(view)
                    .then(|| CubicBezierShape::from_points_stroke(c, false, Color32::TRANSPARENT, stroke).into())
            }
            _ => {
                let pts = self.wire_points_as(style, a, b);
                Rect::from_points(&pts)
                    .expand(stroke.width)
                    .intersects(view)
                    .then(|| egui::Shape::line(pts, stroke))
            }
        }
    }

    /// A wire segment's curve: it leaves and arrives horizontally. Its handles reach at least 40 px (at 100 %),
    /// less for ends close together, so a short wire (one just pulled out of a socket) does not fold into an S.
    fn curve(&self, a: Pos2, b: Pos2) -> [Pos2; 4] {
        let least = (40.0 * self.zoom).min(a.distance(b) * 0.3);
        let dx = ((b.x - a.x).abs() * 0.5).max(least);
        [a, a + vec2(dx, 0.0), b - vec2(dx, 0.0), b]
    }

    /// A wire's points on screen (its output, its dots, its input) and its colour.
    fn wire_path(
        &self,
        rect: Rect,
        g: &EGraph,
        w: &crate::editor::EWire,
        rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>,
    ) -> Option<(Vec<Pos2>, Color32)> {
        let (Some((fr, ft, fl)), Some((tr, tt, tl))) = (rects.get(&w.from.0), rects.get(&w.to.0)) else {
            return None;
        };
        let (ft, tt) = ((*ft)?, (*tt)?);
        let i = tt.inputs.iter().position(|i| i.name == w.to.1)?;
        let to = self.in_socket(*tr, tl, i)?;
        let color = ft
            .outputs
            .get(w.from.1 as usize)
            .map_or(theme::carrier_color(""), |o| theme::carrier_color(&o.name));
        let mut pts = vec![self.out_socket(*fr, fl, w.from.1 as usize)];
        pts.extend(w.via.iter().filter_map(|d| g.reroute(*d)).map(|d| self.screen(rect, d)));
        pts.push(to);
        Some((pts, color))
    }

    /// The selection box being drawn, over everything.
    fn draw_box(&self, ui: &egui::Ui, rect: Rect, pointer: Option<Pos2>) {
        let painter = ui.painter_at(rect);
        if let (Drag::Box(start), Some(p)) = (&self.drag, pointer) {
            let b = Rect::from_two_pos(*start, p);
            painter.rect_filled(b, 2.0, {
                let a = theme::accent();
                Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 26)
            });
            painter.rect_stroke(b, 2.0, Stroke::new(1.0, theme::accent()), StrokeKind::Inside);
        }
    }

    /// Fit, zoom out, the zoom, zoom in, the minimap on or off, and full screen, at the canvas's bottom right (under the
    /// minimap).
    fn zoom_controls(&mut self, ui: &mut egui::Ui, rect: Rect, g: &EGraph, cat: &Catalog, sh: &Shared) {
        let minimap = sh.prefs.minimap;
        let mut by = None;
        let mut fit = false;
        // a box the size of its buttons, pinned to the canvas's bottom right
        let bar = egui::Area::new(ui.id().with("zoom controls"))
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(rect.right_bottom() - vec2(12.0, 12.0))
            .constrain(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(theme::panel())
                    .stroke(Stroke::new(1.0, theme::hair()))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if bar_icon(ui, BarIcon::Fit, true)
                                .on_hover_text("Fit the workflow in view (F)")
                                .clicked()
                            {
                                fit = true;
                            }
                            if ui.add(theme::ghost("−")).on_hover_text("Zoom out").clicked() {
                                by = Some(1.0 / 1.25);
                            }
                            // the zoom: typed after a click, dragged sideways, or picked on a right-click; a fixed
                            // width, so the bar keeps its size whatever the figure
                            let mut pct = (self.zoom * 100.0).round() as f64;
                            let was = pct;
                            let h = ui.spacing().interact_size.y;
                            let r = ui
                                .scope(|ui| {
                                    let w = &mut ui.visuals_mut().widgets.inactive;
                                    w.weak_bg_fill = Color32::TRANSPARENT;
                                    w.bg_fill = Color32::TRANSPARENT;
                                    w.bg_stroke = Stroke::NONE;
                                    // (its place taken first, the field fitting it exactly both at rest and typed in)
                                    ui.spacing_mut().interact_size.x = ZOOM_FIELD_W;
                                    let (at, _) = ui.allocate_exact_size(vec2(ZOOM_FIELD_W, h), Sense::hover());
                                    // (in a child that never widens the bar, whatever the field draws: a button
                                    // at rest, a text box while typed in)
                                    let mut cell =
                                        ui.new_child(egui::UiBuilder::new().max_rect(at).layout(
                                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                        ));
                                    cell.add(
                                        egui::DragValue::new(&mut pct)
                                            .range(ZOOM_MIN as f64 * 100.0..=ZOOM_MAX as f64 * 100.0)
                                            .speed(1.0)
                                            .max_decimals(0)
                                            .suffix("%")
                                            .update_while_editing(false),
                                    )
                                })
                                .inner
                                .on_hover_text("Click to type a zoom, drag to zoom, right-click for sizes");
                            if r.changed() && pct != was {
                                by = Some(pct as f32 / 100.0 / self.zoom);
                            }
                            r.context_menu(|ui| {
                                for p in [25.0, 50.0, 75.0, 100.0, 150.0, 200.0, 300.0] {
                                    if ui.button(format!("{p:.0}%")).clicked() {
                                        by = Some(p / 100.0 / self.zoom);
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui.button("Fit the workflow").clicked() {
                                    fit = true;
                                    ui.close();
                                }
                            });
                            if ui.add(theme::ghost("+")).on_hover_text("Zoom in").clicked() {
                                by = Some(1.25);
                            }
                            let tip = if minimap {
                                "Hide the minimap"
                            } else {
                                "Show the minimap"
                            };
                            if bar_icon(ui, BarIcon::Map, minimap).on_hover_text(tip).clicked() {
                                self.toggle_minimap = true;
                            }
                            let key = crate::keys::label(crate::keys::Action::Fullscreen);
                            let key = if key.is_empty() {
                                String::new()
                            } else {
                                format!(" ({key})")
                            };
                            let (icon, tip) = if sh.fullscreen {
                                (BarIcon::Shrink, format!("Leave full screen{key}"))
                            } else {
                                (BarIcon::Expand, format!("Fullscreen{key}"))
                            };
                            if bar_icon(ui, icon, true).on_hover_text(tip).clicked() {
                                self.toggle_fullscreen = true;
                            }
                        });
                    });
            });
        self.bar = Some(bar.response.rect);
        if let Some(f) = by {
            let c = rect.center();
            let w = self.world(rect, c);
            self.zoom = (self.zoom * f).clamp(ZOOM_MIN, ZOOM_MAX);
            self.pan = c - rect.min - w.to_vec2() * self.zoom;
        }
        if fit {
            self.fit(rect, g, cat);
        }
    }

    /// The egui style for widgets on nodes: sizes scaled to the zoom.
    fn node_style(&self, ui: &egui::Ui) -> std::sync::Arc<egui::Style> {
        let mut style = (**ui.style()).clone();
        let z = self.zoom;
        for f in style.text_styles.values_mut() {
            f.size *= z;
        }
        style.spacing.interact_size *= z;
        // a value's widget as tall as its box, so none is cut short
        style.spacing.interact_size.y = (VALUE_H - 4.0) * z;
        style.spacing.button_padding *= z;
        // (a drop-down's text with 2 px above and below fits the value's 20 px box)
        style.spacing.button_padding.y = 2.0 * z;
        style.spacing.item_spacing *= z;
        style.spacing.icon_width *= z;
        style.spacing.icon_width_inner *= z;
        style.spacing.icon_spacing *= z;
        std::sync::Arc::new(style)
    }

    /// One node's value widgets (those no node above covers); answers whether a value changed.
    #[allow(clippy::too_many_arguments)]
    fn node_widgets(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        n: &mut crate::editor::ENode,
        t: &NodeTypeSpec,
        nr: Rect,
        lay: &NodeLayout,
        style: &std::sync::Arc<egui::Style>,
        covered: &dyn Fn(Rect) -> bool,
        (wires, vars, seed): (&[crate::editor::EWire], &[crate::editor::vars::Var], u64),
        sh: &mut Shared,
    ) -> bool {
        let z = self.zoom;
        let mut changed = false;
        if !nr.intersects(rect) {
            return false;
        }
        for (i, top, h) in &lay.values {
            let inp = &t.inputs[*i];
            let idle = n.idle(inp);
            let Some(v) = n.lits.get_mut(&inp.name) else { continue };
            let (r, rows) = value_rect(nr, *top, *h, inp.ui.multiline, bare_file(t, lay, *i), z);
            if !r.intersects(rect) {
                continue;
            }
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(r)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            child.set_style(style.clone());
            // every value's text (drop-downs, file pickers, short texts, a prompt's box) the size the numbers'
            // figures are
            child.style_mut().override_font_id = Some(egui::FontId::proportional(ONE_LINE * z));
            // a node above covers it: the same widget, drawn the same, but taking no input (the node on top gets it)
            if covered(r) {
                // (the style first: disabling fades the painter by the alpha in force at that moment)
                let st = child.style_mut();
                st.visuals.disabled_alpha = 1.0;
                st.visuals.widgets.noninteractive = st.visuals.widgets.inactive;
                child.disable();
            }
            // a value its type ignores while a wire is in (Empty latent's size, with an image wired): greyed, untouchable
            if inp
                .ui
                .unused_when
                .as_ref()
                .is_some_and(|by| wires.iter().any(|w| w.to.0 == n.id && &w.to.1 == by))
                || idle
            {
                child.disable();
            }
            // a widget keeps to its row (and to the canvas)
            child.set_clip_rect(r.expand(1.0).intersect(rect));
            let id = egui::Id::new(("value", n.id, &inp.name));
            // (a multiline text fills its box, down to its row's end)
            let fill = inp.ui.multiline.then_some(r.height());
            let out = value_widget(&mut child, id, inp, v, &sh.files, &sh.families, r.width(), rows, fill);
            // a text with choices or variables: hovered, what the next run sends
            if let pixelago_protocol::Input::Text(t) = v
                && !crate::editor::values::is_value(&n.kind)
                && child.rect_contains_pointer(r)
                && !child.ctx().is_being_dragged(id)
                && (crate::editor::choices::has_choices(t) || crate::editor::vars::has_refs(t))
            {
                let scope = crate::editor::vars::Scope {
                    workflow: vars,
                    outer: &sh.outer,
                    builtins: &sh.builtins,
                    seed,
                };
                let next = crate::editor::vars::resolve_text(t, &scope, n.id, &inp.name);
                egui::Tooltip::always_open(
                    child.ctx().clone(),
                    child.layer_id(),
                    id.with("next run"),
                    egui::PopupAnchor::Pointer,
                )
                .gap(12.0)
                .show(|ui| {
                    ui.set_max_width(360.0);
                    ui.label(RichText::new("Next run").color(theme::faint()).size(11.5));
                    ui.label(next);
                });
            }
            if out.changed {
                changed = true;
            }
            if let Some(f) = out.want_files {
                sh.want_files.insert(f);
            }
            if inp.ui.multiline && !n.locked && !covered(r) {
                changed |= text_box_grip(&mut child, id, n, &inp.name, r, lay, z);
            }
            let seed = crate::editor::is_seed(inp);
            // the label as it is drawn (`value_label`): where what follows it goes
            let label = node::value_label(
                ui.ctx(),
                inp.label().to_string(),
                egui::FontId::proportional(12.0 * z),
                theme::text(),
                nr.width() / z,
                z,
                inp.ui.multiline,
                seed,
            );
            let lx = nr.min.x + 10.0 * z;
            let row_y = if inp.ui.multiline {
                nr.min.y + (top + crate::editor::ROW_H * 0.5) * z
            } else {
                r.center().y
            };
            // a number or a choice not at its default: a dot after its label; a double-click on the label puts the
            // default back (a seed's is no default worth going back to: it has ↺ instead)
            let default = crate::widgets::changed_default(inp, n.lits.get(&inp.name));
            let marked = default.is_some();
            if marked {
                ui.painter_at(rect)
                    .circle_filled(pos2(lx + label.size().x + 5.0 * z, row_y), 2.0 * z, theme::accent());
            }
            if !seed && child.is_enabled() && !covered(r) && !bare_file(t, lay, *i) {
                let lr = Rect::from_min_size(
                    pos2(lx, row_y - label.size().y / 2.0),
                    vec2(label.size().x + 9.0 * z, label.size().y),
                );
                // hover only: a click on the label still selects the node; the double-click is read off the input
                let lresp = ui.interact(lr, id.with("label"), egui::Sense::hover());
                if marked {
                    let shown = default
                        .as_ref()
                        .map(|d| crate::widgets::value_text(inp, d, 28))
                        .unwrap_or_default();
                    let twice = ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
                    if twice && lresp.contains_pointer() {
                        n.lits.insert(inp.name.clone(), default.clone().unwrap());
                        changed = true;
                    }
                    lresp.on_hover_text(format!("Changed (default {shown}): double-click to reset"));
                }
            }
            // a seed: its mode button just after its label, then ↺ while it differs from what its last run used
            // a text box: ⤢ and copy after its label, as a seed's mode button is
            if inp.ui.multiline {
                let side = crate::widgets::seed_side((VALUE_H - 4.0) * z);
                let first = Rect::from_min_size(
                    pos2(lx + label.size().x + 4.0 * z, row_y - side / 2.0),
                    vec2(side, side),
                );
                let both = first.union(first.translate(vec2(side + 2.0 * z, 0.0)));
                let mut bc = ui.new_child(egui::UiBuilder::new().max_rect(both));
                bc.set_clip_rect(both.expand(1.0).intersect(rect));
                if covered(both) {
                    bc.disable();
                }
                let text = match n.lits.get(&inp.name) {
                    Some(pixelago_protocol::Input::Text(t)) => t.clone(),
                    _ => String::new(),
                };
                let p = ui.painter_at(rect);
                if crate::widgets::text_buttons(&mut bc, id, first, &text, z, &p) {
                    sh.expand = Some((n.id, inp.name.clone()));
                }
            }
            if seed {
                let now = n.seeds.get(&inp.name).copied().unwrap_or_default();
                let h = r.height();
                let side = crate::widgets::seed_side(h);
                let br = Rect::from_min_size(
                    pos2(
                        nr.min.x + 10.0 * z + label.size().x + 4.0 * z,
                        r.center().y - side / 2.0,
                    ),
                    vec2(side, side),
                );
                let mut sc = ui.new_child(egui::UiBuilder::new().max_rect(br));
                sc.set_style(style.clone());
                sc.set_clip_rect(br.expand(1.0).intersect(rect));
                if !child.is_enabled() || covered(br) {
                    sc.disable();
                }
                changed |= match crate::widgets::seed_button(&mut sc, id, br, now, z) {
                    Some(c) => n.pick_seed(inp, c),
                    None => false,
                };
                // ↺: the seed the last run sent, while the field shows another (a seed set to change always moves
                // on after a run: then only while the row is hovered)
                let ran = self.ran_seeds.get(&(n.id, inp.name.clone())).copied();
                let shows = match n.lits.get(&inp.name) {
                    Some(pixelago_protocol::Input::Num(v)) => ran.filter(|r| r != v),
                    _ => None,
                };
                let row = Rect::from_min_max(pos2(nr.min.x, r.min.y), pos2(nr.max.x, r.max.y));
                let hovered = ui.rect_contains_pointer(row);
                if let Some(last) = shows
                    && (now == crate::editor::SeedCtl::Fixed || hovered)
                {
                    let rr = br.translate(vec2(side + 2.0 * z, 0.0));
                    let p = ui.painter_at(rect);
                    if crate::widgets::last_seed_button(ui, id, rr, last, sc.is_enabled(), z, &p) {
                        n.lits.insert(inp.name.clone(), pixelago_protocol::Input::Num(last));
                        n.seeds.remove(&inp.name);
                        changed = true;
                    }
                }
            }
        }
        if self.shows_text(n) && lay.picture > 0.0 && !self.pictures.contains_key(&n.id) {
            changed |= self.shown_text(ui, rect, n, nr, lay, style, covered);
        }
        if self.lacks_picture(n, Some(t)) && self.pick_box(ui, rect, n, nr, lay, style, covered) {
            sh.choose = Some(n.id);
        }
        self.picture_buttons(ui, rect, n, nr, lay, covered, sh);
        changed
    }

    /// Over a node's picture, with the pointer on it, at its top right: for one the node loads, to choose another and to
    /// paint a mask; View; and for one a run saved, Download. A picture too small for all has only the last two.
    #[allow(clippy::too_many_arguments)]
    fn picture_buttons(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        n: &ENode,
        nr: Rect,
        lay: &NodeLayout,
        covered: &dyn Fn(Rect) -> bool,
        sh: &mut Shared,
    ) {
        const SIDE: f32 = 26.0;
        let (Some(p), Some(v)) = (self.pictures.get(&n.id), self.views.get(&n.id)) else {
            return;
        };
        let at = node::picture_rect(nr, lay, self.zoom, p);
        let own = v.loads.is_some() as usize + v.mask as usize;
        let always = 1 + v.download as usize;
        let own = match at.width() >= SIDE * (own + always) as f32 + 12.0 {
            true => own,
            false => 0,
        };
        let count = own + always;
        let all = Rect::from_min_size(
            at.right_top() + vec2(-6.0 - SIDE * count as f32, 6.0),
            vec2(SIDE * count as f32, SIDE),
        );
        if n.collapsed
            || !matches!(self.drag, Drag::None)
            || !at.contains_rect(all)
            || !rect.contains_rect(all)
            || !ui.rect_contains_pointer(at.intersect(rect))
            || covered(all)
        {
            return;
        }
        let painter = ui.painter_at(rect);
        painter.rect(
            all,
            6.0,
            theme::panel().gamma_multiply(0.92),
            Stroke::new(1.0, theme::hair_strong()),
            StrokeKind::Outside,
        );
        let button = |k: usize, icon, tip: &str, on: bool| {
            let r = Rect::from_min_size(all.min + vec2(k as f32 * SIDE, 0.0), Vec2::splat(SIDE));
            let resp = ui.interact(r, egui::Id::new(("picture button", n.id, k)), Sense::click());
            let lit = on && resp.hovered();
            if lit {
                painter.rect_filled(r.shrink(2.0), 4.0, theme::raised_hi());
            }
            let ink = match (on, lit) {
                (false, _) => theme::faint(),
                (true, true) => theme::text(),
                _ => theme::text_body(),
            };
            crate::icons::paint(&painter, r.center(), icon, ink, 14.0);
            let clicked = resp.clicked();
            resp.on_hover_cursor(egui::CursorIcon::Default).on_hover_text(tip);
            on && clicked
        };
        use crate::icons::Icon;
        let (icon, tip, save) = if v.video {
            (Icon::Play, "Play (or double-click the picture)", "Download the video")
        } else {
            (
                Icon::Expand,
                "View at full size (or double-click the image)",
                "Download the image",
            )
        };
        let tip = if v.view { tip } else { "Not connected to an engine" };
        if own > 0 {
            let offline = "Not connected to an engine";
            let choose = match v.loads {
                Some("video") => "Choose another video on this computer",
                _ => "Choose another image on this computer",
            };
            let choose = if v.view { choose } else { offline };
            if v.loads.is_some() && button(0, Icon::Upload, choose, v.view) {
                sh.choose = Some(n.id);
            }
            let paint = if v.view {
                "Paint the part of the image to repaint"
            } else {
                offline
            };
            if v.mask && button(own - 1, Icon::Brush, paint, v.view) {
                sh.mask = Some(n.id);
            }
        }
        if button(own, icon, tip, v.view) {
            sh.view = Some(n.id);
        }
        if v.download && button(own + 1, Icon::Fetch, save, true) {
            sh.download = Some(n.id);
        }
    }

    /// The button on a node that lacks its picture, in the box where the picture will be; answers whether it was
    /// clicked.
    #[allow(clippy::too_many_arguments)]
    fn pick_box(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        n: &ENode,
        nr: Rect,
        lay: &NodeLayout,
        style: &std::sync::Arc<egui::Style>,
        covered: &dyn Fn(Rect) -> bool,
    ) -> bool {
        let z = self.zoom;
        let r = node::shown_rect(nr, lay, z);
        if !r.intersects(rect) {
            return false;
        }
        let at = Rect::from_center_size(r.center() - vec2(0.0, 9.0 * z), vec2(116.0, VALUE_H) * z);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt(("choose picture", n.id)));
        child.set_style(style.clone());
        child.set_clip_rect(r.intersect(rect));
        if covered(r) {
            child.style_mut().visuals.disabled_alpha = 1.0;
            child.disable();
        }
        let (text, tip) = match n.kind.as_str() {
            "LoadAudio" => (
                "Choose Sound…",
                "Choose a sound on this computer, or a video for its sound",
            ),
            "LoadVideo" => ("Choose Video…", "Choose a video on this computer"),
            _ => ("Choose Image…", "Choose an image on this computer"),
        };
        let text = egui::RichText::new(text).size(11.5 * z);
        child.put(at, egui::Button::new(text)).on_hover_text(tip).clicked()
    }

    /// The text a run shows, in its box under the node's rows: selectable, scrolling inside the box, with its grip
    /// (`box_grip`; a double-click fits the box to the text). Answers whether the node changed.
    #[allow(clippy::too_many_arguments)]
    fn shown_text(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        n: &mut ENode,
        nr: Rect,
        lay: &NodeLayout,
        style: &std::sync::Arc<egui::Style>,
        covered: &dyn Fn(Rect) -> bool,
    ) -> bool {
        let z = self.zoom;
        let tr = node::shown_rect(nr, lay, z);
        if !tr.intersects(rect) {
            return false;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(tr.shrink(4.0 * z)));
        child.set_style(style.clone());
        child.set_clip_rect(tr.shrink(2.0 * z).intersect(rect));
        if covered(tr) {
            child.disable();
        }
        let id = egui::Id::new(("shown", n.id));
        let text = self.texts.get(&n.id).cloned().unwrap_or_default();
        let color = theme::text();
        let font = egui::FontId::proportional(11.5 * z);
        egui::ScrollArea::vertical()
            .id_salt(id.with("scroll"))
            .max_height(tr.height() - 8.0 * z)
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                // (its lines kept while zooming, as the text drawn zoomed out keeps them: `steady`)
                let wrap = node::shown_wrap(tr, z, ui.spacing().scroll.allocated_width());
                let job = egui::text::LayoutJob::simple(text.clone(), font.clone(), color, wrap);
                ui.add(
                    egui::Label::new(crate::steady::layout(ui.ctx(), job, z))
                        .selectable(self.texts.contains_key(&n.id)),
                );
            });
        if n.locked || covered(tr) {
            return false;
        }
        let b = BoxSize {
            now: lay.picture,
            own: SHOWN_H,
            max: MAX_BOX,
        };
        // (all of it, wrapped as the box wraps it, with the box's margins)
        let fit = |ui: &egui::Ui| {
            let wrap = node::shown_wrap(tr, z, ui.spacing().scroll.allocated_width());
            let job = egui::text::LayoutJob::simple(text, font, Color32::WHITE, wrap);
            crate::steady::layout(ui.ctx(), job, z).size().y / z + 10.0
        };
        box_grip(&mut child, id, n, SHOWN_BOX, tr, lay, z, b, fit)
    }

    /// The search box for adding a node; answers whether a node was added.
    fn search_ui(&mut self, ui: &mut egui::Ui, rect: Rect, g: &mut EGraph, cat: &Catalog, sh: &Shared) -> bool {
        let covers = sh.covers.clone();
        let fits = |out: u32, inp: u32| fits_in(&covers, out, inp);
        let Some(s) = &mut self.search else { return false };
        let mut pick: Option<String> = None;
        let mut close = false;
        let mut names: Vec<&NodeTypeSpec> = cat
            .iter()
            // (not the editor's own types: value nodes come from a field's socket)
            .filter(|(k, _)| !crate::editor::values::is_made(k))
            .map(|(_, t)| t)
            // (nor a loader's resolved types: a graph names the generic loader)
            .filter(|t| t.resolves.is_none())
            .filter(|t| {
                s.from.is_none_or(|(_, port)| {
                    t.inputs
                        .iter()
                        .any(|i| wire_port(&i.kind).is_some_and(|p| fits(port, p)))
                })
            })
            .filter(|t| {
                let q = s.text.to_lowercase();
                q.is_empty()
                    || t.name.to_lowercase().contains(&q)
                    || t.title().to_lowercase().contains(&q)
                    || t.category.as_deref().is_some_and(|c| c.to_lowercase().contains(&q))
            })
            .collect();
        names.sort_by(|a, b| (a.category.as_deref(), a.title()).cmp(&(b.category.as_deref(), b.title())));
        // (not when dropping a wire) a note or a group too
        let extra: Vec<(&str, &str, &str)> = if s.from.is_some() {
            vec![]
        } else {
            let q = s.text.to_lowercase();
            [
                (extras::NOTE, "Note", "A note on the canvas"),
                (
                    extras::GROUP,
                    "Group",
                    "A frame around the selected nodes (Ctrl+G), or here",
                ),
            ]
            .into_iter()
            .filter(|(_, label, _)| q.is_empty() || label.to_lowercase().contains(&q))
            .collect()
        };
        egui::Area::new(egui::Id::new("node search"))
            .fixed_pos(s.screen.min(rect.max - vec2(240.0, 260.0)))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(220.0);
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut s.text)
                            .margin(crate::theme::FIELD_MARGIN)
                            .hint_text("Add a node…"),
                    );
                    if s.first {
                        te.request_focus();
                        s.first = false;
                    }
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        close = true;
                    }
                    if te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        pick = names
                            .first()
                            .map(|t| t.name.clone())
                            .or_else(|| extra.first().map(|e| e.0.to_string()));
                    }
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for (name, label, tip) in &extra {
                            if ui
                                .add(crate::theme::selectable(
                                    false,
                                    RichText::new(*label).color(theme::accent_text()),
                                ))
                                .on_hover_text(*tip)
                                .clicked()
                            {
                                pick = Some(name.to_string());
                            }
                        }
                        for t in &names {
                            let label = match &t.category {
                                Some(c) => format!("{}  ·  {c}", t.title()),
                                None => t.title().to_string(),
                            };
                            if ui
                                .add(crate::theme::selectable(false, label))
                                .on_hover_text(t.help.clone().unwrap_or_default())
                                .clicked()
                            {
                                pick = Some(t.name.clone());
                            }
                        }
                        if names.is_empty() && extra.is_empty() {
                            ui.weak("No node type fits.");
                        }
                    });
                });
            });
        if close {
            self.search = None;
            let before = g.reroutes.len();
            g.prune_reroutes();
            return g.reroutes.len() != before;
        }
        let Some(kind) = pick else { return false };
        let (at, from, via) = (s.at, s.from, std::mem::take(&mut s.via));
        // a note or a group, not a node
        if kind == extras::NOTE || kind == extras::GROUP {
            self.search = None;
            self.add_extra(g, cat, &kind, at);
            return true;
        }
        let id = g.add(&kind, at, cat);
        if let (Some((src, port)), Some(t)) = (from, cat.get(&kind))
            && let Some(inp) = t
                .inputs
                .iter()
                .find(|i| wire_port(&i.kind).is_some_and(|p| sh.fits(port, p)))
        {
            g.connect_via(src, (id, inp.name.clone()), via);
        }
        self.selected.clear();
        self.selected.insert(id);
        self.search = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelago_protocol::{InputSpec, InputUi, OutputSpec};

    #[test]
    fn a_corner_resizes_against_the_opposite_one() {
        let r0 = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let same = |p: Pos2| p;
        // the top left taken up and left: the bottom right stays
        let r = Corner::TopLeft.resize(r0, vec2(-20.0, -10.0), vec2(50.0, 50.0), same);
        assert_eq!(r, Rect::from_min_max(pos2(80.0, 90.0), pos2(300.0, 200.0)));
        // the top right taken past the bottom left: held at the least size, the bottom left kept
        let r = Corner::TopRight.resize(r0, vec2(-500.0, 500.0), vec2(50.0, 40.0), same);
        assert_eq!(r, Rect::from_min_max(pos2(100.0, 160.0), pos2(150.0, 200.0)));
        // the bottom left on the grid
        let grid = |p: Pos2| on_grid(p, 16.0);
        let r = Corner::BottomLeft.resize(r0, vec2(5.0, 9.0), vec2(50.0, 50.0), grid);
        assert_eq!((r.min.x, r.max.y, r.max.x, r.min.y), (112.0, 208.0, 300.0, 100.0));
    }

    #[test]
    fn each_corner_is_found_inside_its_square() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 60.0));
        assert_eq!(Corner::at(r, pos2(2.0, 2.0), 10.0), Some(Corner::TopLeft));
        assert_eq!(Corner::at(r, pos2(98.0, 3.0), 10.0), Some(Corner::TopRight));
        assert_eq!(Corner::at(r, pos2(4.0, 57.0), 10.0), Some(Corner::BottomLeft));
        assert_eq!(Corner::at(r, pos2(95.0, 55.0), 10.0), Some(Corner::BottomRight));
        assert_eq!(Corner::at(r, pos2(50.0, 30.0), 10.0), None);
        assert_eq!(Corner::TopLeft.cursor(), egui::CursorIcon::ResizeNwSe);
        assert_eq!(Corner::BottomLeft.cursor(), egui::CursorIcon::ResizeNeSw);
    }

    fn t(multiline: bool) -> NodeTypeSpec {
        NodeTypeSpec {
            name: "T".into(),
            inputs: vec![
                InputSpec {
                    name: "a".into(),
                    kind: InputKind::Num { lo: 0, hi: 9 },
                    ui: InputUi::default(),
                },
                InputSpec {
                    name: "p".into(),
                    kind: InputKind::Text,
                    ui: InputUi {
                        multiline,
                        ..Default::default()
                    },
                },
                InputSpec {
                    name: "b".into(),
                    kind: InputKind::Num { lo: 0, hi: 9 },
                    ui: InputUi::default(),
                },
            ],
            outputs: vec![OutputSpec {
                name: "o".into(),
                port: 1,
            }],
            output: false,
            title: None,
            category: None,
            help: None,
            kind: None,
            volatile: false,
            resolves: None,
            family: None,
        }
    }

    /// A generic loader (port 11) and its types for families A (port 1) and B (port 7); a generic sampler (model 11,
    /// latent 15) and its types (A: 1, latent 4; B: 7, latent 10, with a CFG); and a canvas fitting wires by them.
    fn loaders() -> (Catalog, Canvas, Shared) {
        let ty = |name: &str,
                  inputs: Vec<(&str, InputKind)>,
                  outputs: Vec<(&str, u32)>,
                  resolves: Option<&str>,
                  family: Option<&str>| NodeTypeSpec {
            name: name.into(),
            inputs: inputs
                .into_iter()
                .map(|(n, kind)| InputSpec {
                    name: n.into(),
                    kind,
                    ui: InputUi::default(),
                })
                .collect(),
            outputs: outputs
                .into_iter()
                .map(|(n, port)| OutputSpec { name: n.into(), port })
                .collect(),
            output: false,
            title: None,
            category: None,
            help: None,
            kind: None,
            volatile: false,
            resolves: resolves.map(|s| s.into()),
            family: family.map(|s| s.into()),
        };
        let w = |port| InputKind::Wire { port, required: true };
        let list = vec![
            ty(
                "LoadDiffusionModel",
                vec![("file", InputKind::Text)],
                vec![("diffusion_model", 11)],
                None,
                None,
            ),
            ty(
                "LoadDiffusionModel·A",
                vec![("file", InputKind::Text)],
                vec![("diffusion_model", 1)],
                Some("LoadDiffusionModel"),
                Some("A"),
            ),
            ty(
                "LoadDiffusionModel·B",
                vec![("file", InputKind::Text)],
                vec![("diffusion_model", 7)],
                Some("LoadDiffusionModel"),
                Some("B"),
            ),
            ty(
                "Sample",
                vec![
                    ("diffusion_model", w(11)),
                    ("latent", w(15)),
                    ("seed", InputKind::Num { lo: 0, hi: 9 }),
                ],
                vec![("latent", 15)],
                None,
                None,
            ),
            ty(
                "Sample·A",
                vec![
                    ("diffusion_model", w(1)),
                    ("latent", w(4)),
                    ("seed", InputKind::Num { lo: 0, hi: 9 }),
                ],
                vec![("latent", 4)],
                Some("Sample"),
                Some("A"),
            ),
            ty(
                "Sample·B",
                vec![
                    ("diffusion_model", w(7)),
                    ("latent", w(10)),
                    ("seed", InputKind::Num { lo: 0, hi: 9 }),
                    ("cfg", InputKind::Num { lo: 0, hi: 9 }),
                ],
                vec![("latent", 10)],
                Some("Sample"),
                Some("B"),
            ),
        ];
        let sh = Shared {
            covers: covers_of(&list),
            ..Shared::default()
        };
        (
            list.into_iter().map(|t| (t.name.clone(), t)).collect(),
            Canvas::default(),
            sh,
        )
    }

    fn node(kind: &str, resolved: Option<&str>) -> ENode {
        ENode {
            kind: kind.into(),
            resolved: crate::editor::Derived(resolved.map(str::to_string)),
            ..ENode::default()
        }
    }

    /// A dragged wire's end snaps on near a socket, holds it out to the larger radius, moves to a nearer one, and
    /// takes the socket a drop on the node under the pointer would.
    #[test]
    fn wire_snap_hysteresis() {
        let (a, b) = ("a", "b");
        // nothing near: no snap; one within reach: it
        assert_eq!(pick_snap([(a, SNAP_ON + 1.0)], None, None), None);
        assert_eq!(pick_snap([(a, SNAP_ON - 1.0), (b, 3.0)], None, None), Some(b));
        // held: kept past the snap radius, let go past the larger one
        let between = (SNAP_ON + SNAP_OFF) / 2.0;
        assert_eq!(pick_snap([(a, between)], None, Some((a, between))), Some(a));
        assert_eq!(pick_snap([(a, SNAP_OFF + 1.0)], None, Some((a, SNAP_OFF + 1.0))), None);
        // held, but another fitting socket comes within reach: that one
        assert_eq!(pick_snap([(a, between), (b, 4.0)], None, Some((a, between))), Some(b));
        // over a node's body: its socket, unless a socket is within reach
        assert_eq!(pick_snap([(a, SNAP_ON + 1.0)], Some(b), Some((a, between))), Some(b));
        assert_eq!(pick_snap([(a, 3.0)], Some(b), None), Some(a));
    }

    /// A dragged wire pans the view only near the edge, toward that edge, faster nearer it, at most full speed.
    #[test]
    fn a_wire_near_the_edge_pans() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0));
        assert_eq!(edge_pan(r, pos2(500.0, 300.0)), Vec2::ZERO);
        assert_eq!(edge_pan(r, pos2(0.0, 300.0)), vec2(1.0, 0.0));
        assert_eq!(edge_pan(r, pos2(1000.0 - EDGE / 2.0, 300.0)), vec2(-0.5, 0.0));
        assert_eq!(edge_pan(r, pos2(-500.0, 900.0)), vec2(1.0, -1.0));
    }

    /// Two A loaders (1 wired into the sampler 3, 2 not) and the sampler, with a canvas and its screen rectangle.
    fn three_nodes() -> (Catalog, Canvas, Shared, EGraph, Rect) {
        let (cat, c, sh) = loaders();
        let mut g = EGraph::default();
        for (id, kind, resolved, pos) in [
            (1, "LoadDiffusionModel", "LoadDiffusionModel·A", pos2(0.0, 0.0)),
            (2, "LoadDiffusionModel", "LoadDiffusionModel·A", pos2(0.0, 300.0)),
            (3, "Sample", "Sample·A", pos2(500.0, 0.0)),
        ] {
            g.nodes.push(ENode {
                id,
                pos,
                ..node(kind, Some(resolved))
            });
        }
        g.connect_via((1, 0), (3, "diffusion_model".into()), vec![]);
        (cat, c, sh, g, Rect::from_min_size(Pos2::ZERO, vec2(2000.0, 1000.0)))
    }

    /// Snapping keeps to the grid while the drag goes on: moved nodes land on grid points (at the step chosen),
    /// resized ones keep their right and bottom edges on it, and without snapping they follow the pointer exactly.
    #[test]
    fn snapping_follows_the_drag() {
        let (cat, mut c, mut sh, mut g, rect) = three_nodes();
        sh.prefs.snap = true;
        sh.prefs.snap_size = true;
        sh.prefs.grid = 16.0;
        c.selected = [1].into_iter().collect();
        c.drag = Drag::Move;
        c.drag_from = c.held(&g, &cat);
        // 10 px: nearer 16 than 0, on each frame as it goes
        c.drag_on(vec2(5.0, 3.0), rect, &mut g, &cat, &sh, None);
        assert_eq!(g.nodes[0].pos, pos2(0.0, 0.0));
        c.drag_on(vec2(5.0, 7.0), rect, &mut g, &cat, &sh, None);
        assert_eq!(g.nodes[0].pos, pos2(16.0, 16.0));
        // a resize: the right edge on the grid (the node at x 500, a grid point at 16 px)
        c.drag = Drag::NodeSize(3, Corner::BottomRight);
        c.drag_from = c.held(&g, &cat);
        let w0 = c.drag_from.rect.unwrap().width();
        c.drag_on(vec2(37.0, 0.0), rect, &mut g, &cat, &sh, None);
        let right = 500.0 + g.nodes[2].size.unwrap().x;
        assert_eq!(right % 16.0, 0.0);
        assert!((right - (500.0 + w0 + 37.0)).abs() <= 8.0);
        // without snapping, exactly where the pointer took it
        sh.prefs.snap = false;
        c.drag = Drag::Move;
        c.drag_from = c.held(&g, &cat);
        c.drag_on(vec2(3.0, 5.0), rect, &mut g, &cat, &sh, None);
        assert_eq!(g.nodes[0].pos, pos2(19.0, 21.0));
    }

    /// A wire snaps onto the input a drop on a node's body takes; one drawn back from an empty input snaps onto an
    /// output and connects it; a fan moves every wire of an output to another.
    #[test]
    fn wires_snap_onto_bodies_outputs_and_fans() {
        let (cat, mut c, sh, mut g, rect) = three_nodes();
        let rects = c.rects(rect, &g, &cat);
        let (body1, body3) = (rects[&1].0.center(), rects[&3].0.center());
        let out2 = c.out_socket(rects[&2].0, &rects[&2].2, 0) + vec2(5.0, 5.0);
        drop(rects);

        // from loader 2's output, over the sampler's body: its model input
        c.drag = Drag::Wire {
            from: (2, 0),
            port: 1,
            via: vec![],
            snap: None,
        };
        c.wire_snap(rect, &g, &cat, &sh, Some(body3));
        assert_eq!(c.wire_hand().unwrap().1, Some(&End::In(3, "diffusion_model".into())));

        // a fan of loader 1's wires, let go near loader 2's output: the sampler fed by 2
        c.drag = Drag::Fan {
            from: (1, 0),
            tos: vec![((3, "diffusion_model".into()), 1)],
            snap: None,
        };
        c.wire_snap(rect, &g, &cat, &sh, Some(out2));
        assert!(c.drag_end(rect, &mut g, &cat, &sh, Some(out2)));
        assert_eq!(g.wires.len(), 1);
        assert_eq!(g.wires[0].from, (2, 0));

        // a fan holds on to the output it is taken from until dragged clearly away, snaps back onto it when brought
        // near again, and let go there changes nothing
        let rects = c.rects(rect, &g, &cat);
        let own = c.out_socket(rects[&2].0, &rects[&2].2, 0);
        drop(rects);
        c.drag = Drag::Fan {
            from: (2, 0),
            tos: vec![((3, "diffusion_model".into()), 1)],
            snap: None,
        };
        let held = Some(End::Out(2, 0));
        for (right, snap) in [
            (6.0, held.clone()),
            (SNAP_OFF - 2.0, held.clone()),
            (SNAP_OFF + 2.0, None),
            (SNAP_ON + 6.0, None),
            (SNAP_ON - 2.0, held),
        ] {
            c.wire_snap(rect, &g, &cat, &sh, Some(own + vec2(right, 0.0)));
            assert_eq!(c.wire_hand().unwrap().1, snap.as_ref(), "{right} px away");
        }
        assert!(!c.drag_end(rect, &mut g, &cat, &sh, Some(own)));
        assert_eq!(g.wires[0].from, (2, 0));

        // drawn back from the sampler's empty model input, over loader 1's body: connected from loader 1
        g.wires.clear();
        c.drag = Drag::WireBack {
            to: (3, "diffusion_model".into()),
            port: 1,
            snap: None,
        };
        c.wire_snap(rect, &g, &cat, &sh, Some(body1));
        assert!(c.drag_end(rect, &mut g, &cat, &sh, Some(body1)));
        assert_eq!(g.wires[0].from, (1, 0));

        // drawn back and let go on nothing: nothing changes
        c.drag = Drag::WireBack {
            to: (3, "latent".into()),
            port: 4,
            snap: None,
        };
        let far = pos2(1500.0, 900.0);
        c.wire_snap(rect, &g, &cat, &sh, Some(far));
        assert!(!c.drag_end(rect, &mut g, &cat, &sh, Some(far)));
        assert_eq!(g.wires.len(), 1);
    }

    #[test]
    fn a_node_carries_its_familys_ports() {
        let (cat, c, sh) = loaders();
        // a loader of family A: A's port, which an A input takes and a B input does not
        let p = c
            .out_port(&node("LoadDiffusionModel", Some("LoadDiffusionModel·A")), &cat, 0)
            .unwrap();
        assert_eq!(p, 1);
        assert!(sh.fits(p, 1) && !sh.fits(p, 7));
        // no family yet: the "any" port, which fits any family's input of its carrier and nothing else
        let p = c.out_port(&node("LoadDiffusionModel", None), &cat, 0).unwrap();
        assert_eq!(p, 11);
        assert!(sh.fits(p, 1) && sh.fits(p, 7) && !sh.fits(p, 4) && !sh.fits(p, 15));
        // a sampler with no family takes any family's model and latent, and gives a latent any family's decoder takes
        assert!(sh.fits(1, 11) && sh.fits(7, 11) && sh.fits(4, 15) && sh.fits(15, 10) && !sh.fits(1, 15));
        // two nodes with no family yet meet (any to any)
        assert!(sh.fits(15, 15));
    }

    #[test]
    fn the_chevron_collapses_its_node() {
        let (cat, mut c, _) = loaders();
        let mut g = EGraph::default();
        for (id, x) in [(1, 0.0), (2, 400.0)] {
            g.nodes.push(ENode {
                id,
                pos: pos2(x, 0.0),
                ..node("Sample", Some("Sample·A"))
            });
        }
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(2000.0, 1000.0));
        // (screen = rect.min + pan + world * zoom; the header's middle)
        let at = |c: &Canvas, x: f32, dx: f32| pos2(c.pan.x + (x + dx) * c.zoom, c.pan.y + 13.0 * c.zoom);
        // on the chevron: that node collapses, nothing is selected
        assert!(c.click(rect, &mut g, &cat, at(&c, 0.0, 8.0), false));
        assert!(g.nodes[0].collapsed && !g.nodes[1].collapsed && c.selected.is_empty());
        // again: open
        assert!(c.click(rect, &mut g, &cat, at(&c, 0.0, 8.0), false));
        assert!(!g.nodes[0].collapsed);
        // the rest of the header selects, and collapses nothing
        assert!(!c.click(rect, &mut g, &cat, at(&c, 0.0, 60.0), false));
        assert!(!g.nodes[0].collapsed && c.selected.contains(&1));
        // with both selected, one chevron collapses both (as Alt+C)
        c.selected.insert(2);
        assert!(c.click(rect, &mut g, &cat, at(&c, 400.0, 8.0), false));
        assert!(g.nodes.iter().all(|n| n.collapsed));
        // zoomed out past the titles there is no chevron: the header selects
        c.zoom = 0.3;
        c.selected.clear();
        assert!(!c.click(rect, &mut g, &cat, at(&c, 0.0, 8.0), false));
        assert!(g.nodes[0].collapsed && c.selected.contains(&1));
    }

    #[test]
    fn a_resolved_node_shows_its_familys_type() {
        let (cat, _, _) = loaders();
        let mut n = node("Sample", Some("Sample·B"));
        assert_eq!(
            n.spec(&cat)
                .unwrap()
                .inputs
                .iter()
                .map(|i| i.name.as_str())
                .collect::<Vec<_>>(),
            ["diffusion_model", "latent", "seed", "cfg"]
        );
        n.resolved.0 = None;
        assert_eq!(n.spec(&cat).unwrap().name, "Sample");
        // the type it resolves to is no part of what makes two graphs differ (it is worked out, never saved)
        assert_eq!(node("Sample", Some("Sample·B")), node("Sample", None));
    }

    /// Where a number field's figures are drawn (the first glyph's left, the last's right, the first's top, all
    /// on screen) on a node at zoom `z`, on a screen of `ppp` pixels a point: at rest, held pressed, and once clicked
    /// to type at zoom `z0` and zoomed to `z`.
    fn figures_at(z0: f32, z: f32, ppp: f32, value: i64, hi: i64) -> [[f32; 3]; 3] {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let zoom = std::cell::Cell::new(z);
        let spec = InputSpec {
            name: "n".into(),
            kind: InputKind::Num { lo: 0, hi },
            ui: InputUi::default(),
        };
        let mut v = pixelago_protocol::Input::Num(value);
        let files = HashMap::new();
        let families = HashMap::new();
        let field = |z: f32| Rect::from_min_size(pos2(40.3, 60.7), vec2(140.0 * z, (VALUE_H - 4.0) * z));
        let text = value.to_string();
        let mut frame = |events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..Default::default()
            };
            ctx.set_pixels_per_point(ppp);
            let z = zoom.get();
            let c = Canvas {
                zoom: z,
                ..Canvas::default()
            };
            let r = field(z);
            let out = ctx.run_ui(raw, |ui| {
                let style = c.node_style(ui);
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                child.set_style(style);
                child.style_mut().override_font_id = Some(egui::FontId::proportional(ONE_LINE * z));
                crate::widgets::value_widget(
                    &mut child,
                    egui::Id::new("v"),
                    &spec,
                    &mut v,
                    &files,
                    &families,
                    r.width(),
                    1,
                    None,
                );
            });
            let mut at = None;
            let mut boxes = 0;
            for cs in &out.shapes {
                match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == text => {
                        let row = &t.galley.rows[0];
                        let (a, b) = (row.glyphs.first().unwrap(), row.glyphs.last().unwrap());
                        let o = t.pos + row.pos.to_vec2();
                        at = Some([o.x + a.pos.x, o.x + b.pos.x + b.advance_width, o.y + a.pos.y]);
                    }
                    // (the − and + light up hovered: only the figures' part of the field counts)
                    egui::Shape::Rect(b)
                        if b.rect.width() < r.width() - 8.0 * z
                            && b.fill.a() > 0
                            && b.rect.max.x < r.max.x - 1.5 * r.height() =>
                    {
                        boxes += 1
                    }
                    _ => {}
                }
            }
            assert_eq!(boxes, 0, "no box drawn round the figures alone");
            at
        };
        frame(vec![]); // (the scale takes hold from the next frame)
        let rest = frame(vec![]).expect("the figures at rest");
        zoom.set(z0);
        let r = field(z0);
        // (on the figures, at the field's left)
        let p = pos2(r.min.x + 20.0 * z0, r.center().y);
        let press = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(p)]);
        frame(vec![press(true)]);
        let mut pressed = frame(vec![]).expect("the figures pressed");
        if z0 != z {
            // (pressed at another zoom: nothing to set beside the rest)
            pressed = rest;
        }
        frame(vec![press(false)]);
        frame(vec![]);
        zoom.set(z);
        frame(vec![]);
        let typing = frame(vec![]).expect("the figures typed");
        [rest, pressed, typing]
    }

    #[test]
    fn a_drop_downs_value_starts_where_a_numbers_figures_do_and_its_arrow_stands_where_minus_meets_plus() {
        for z in [0.8, 1.0, 1.37, 2.1] {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let c = Canvas {
                zoom: z,
                ..Canvas::default()
            };
            let r = Rect::from_min_size(pos2(40.3, 60.7), vec2(140.0 * z, (VALUE_H - 4.0) * z));
            let (files, families) = (HashMap::new(), HashMap::new());
            // the left of `text`'s first letter, and the shapes drawn
            let drawn = |kind: InputKind, choices: Vec<String>, value: i64, text: &str| {
                let spec = InputSpec {
                    name: "n".into(),
                    kind,
                    ui: InputUi {
                        choices,
                        ..InputUi::default()
                    },
                };
                let mut v = pixelago_protocol::Input::Num(value);
                let mut out = None;
                for _ in 0..2 {
                    out = Some(ctx.run_ui(Default::default(), |ui| {
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(r)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        child.set_style(c.node_style(ui));
                        child.style_mut().override_font_id = Some(egui::FontId::proportional(ONE_LINE * z));
                        crate::widgets::value_widget(
                            &mut child,
                            egui::Id::new("v"),
                            &spec,
                            &mut v,
                            &files,
                            &families,
                            r.width(),
                            1,
                            None,
                        );
                    }));
                }
                let shapes = out.unwrap().shapes;
                let end = shapes
                    .iter()
                    .find_map(|cs| match &cs.shape {
                        egui::Shape::Text(t) if t.galley.text() == text => {
                            let row = &t.galley.rows[0];
                            let g = row.glyphs.first().unwrap();
                            Some(t.pos.x + row.pos.x + g.pos.x)
                        }
                        _ => None,
                    })
                    .expect("the text drawn");
                (end, shapes)
            };
            let (figures, _) = drawn(InputKind::Num { lo: 0, hi: 999_999 }, vec![], 48, "48");
            let (value, shapes) = drawn(
                InputKind::Enum { n: 2 },
                vec!["sample".into(), "greedy".into()],
                0,
                "sample",
            );
            assert!(
                (figures - value).abs() < 0.1,
                "zoom {z}: figures start at {figures}, the value at {value}"
            );
            let bw = (0.75 * ((VALUE_H - 4.0) * z)).round();
            let arrow = shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Path(p) if p.points.len() == 3 => {
                        Some(p.points.iter().map(|q| q.x).sum::<f32>() / 3.0)
                    }
                    _ => None,
                })
                .expect("the arrow drawn");
            assert!(
                (arrow - (r.max.x - bw)).abs() < 0.1,
                "zoom {z}: the arrow at {arrow}, not {} ({r:?}, {bw})",
                r.max.x - bw
            );
        }
    }

    #[test]
    fn a_number_field_drags_anywhere_up_to_its_minus() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let z = 1.3;
        let c = Canvas {
            zoom: z,
            ..Canvas::default()
        };
        let spec = InputSpec {
            name: "n".into(),
            kind: InputKind::Num { lo: 16, hi: 1024 },
            ui: InputUi {
                step: Some(16),
                ..InputUi::default()
            },
        };
        let (files, families) = (HashMap::new(), HashMap::new());
        let r = Rect::from_min_size(pos2(40.3, 60.7), vec2(140.0 * z, (VALUE_H - 4.0) * z));
        let mut v = pixelago_protocol::Input::Num(32);
        let mut frame = |events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui(raw, |ui| {
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                child.set_style(c.node_style(ui));
                crate::widgets::value_widget(
                    &mut child,
                    egui::Id::new("v"),
                    &spec,
                    &mut v,
                    &files,
                    &families,
                    r.width(),
                    1,
                    None,
                );
            });
        };
        // from the empty part of the field, well right of the figures and left of the −, 40 points right
        let a = pos2(r.max.x - crate::widgets::steps_w(r.height()) - 10.0, r.center().y);
        let press = |pressed, pos| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(a)]);
        frame(vec![press(true, a)]);
        for dx in [10.0, 20.0, 30.0, 40.0] {
            frame(vec![egui::Event::PointerMoved(a + vec2(dx, 0.0))]);
        }
        frame(vec![press(false, a + vec2(40.0, 0.0))]);
        frame(vec![]);
        // (a step of 16 moves 4 a point: 32 + 160, on the steps)
        assert_eq!(v, pixelago_protocol::Input::Num(192));
    }

    #[test]
    fn a_drop_downs_list_is_as_wide_as_its_field_at_every_zoom_and_stays_open_on_a_click_inside() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let spec = InputSpec {
            name: "n".into(),
            kind: InputKind::Enum { n: 2 },
            ui: InputUi {
                choices: vec!["any text".into(), "a JSON object".into()],
                ..InputUi::default()
            },
        };
        let (files, families) = (HashMap::new(), HashMap::new());
        let mut v = pixelago_protocol::Input::Num(0);
        let field = |z: f32| Rect::from_min_size(pos2(40.3, 60.7), vec2(140.0 * z, (VALUE_H - 4.0) * z));
        let mut frame = |z: f32, events: Vec<egui::Event>| {
            let c = Canvas {
                zoom: z,
                ..Canvas::default()
            };
            let r = field(z);
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui(raw, |ui| {
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                child.set_style(c.node_style(ui));
                crate::widgets::value_widget(
                    &mut child,
                    egui::Id::new("v"),
                    &spec,
                    &mut v,
                    &files,
                    &families,
                    r.width(),
                    1,
                    None,
                );
            });
        };
        let click = |at: Pos2| {
            let b = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)]]
        };
        let list = egui::Id::new("v").with("list");
        let open = |ctx: &egui::Context| egui::Popup::is_id_open(ctx, list);
        let size = |ctx: &egui::Context| egui::AreaState::load(ctx, list).and_then(|s| s.size);
        for e in click(field(1.0).center()) {
            frame(1.0, e);
        }
        for _ in 0..3 {
            frame(1.0, vec![]);
        }
        assert!(open(&ctx), "a click opens the list");
        // (its options narrower than the field: the list the field's width)
        let wide = |z: f32| (size(&ctx).expect("the list's size").x - field(z).width()).abs() < 1.0;
        assert!(
            wide(1.0),
            "as wide as the field: {:?} against {}",
            size(&ctx),
            field(1.0).width()
        );
        for _ in 0..3 {
            frame(2.3, vec![]);
        }
        assert!(open(&ctx), "a zoom leaves it open");
        assert!(
            wide(2.3),
            "as wide as the field zoomed in: {:?} against {}",
            size(&ctx),
            field(2.3).width()
        );
        for _ in 0..3 {
            frame(1.0, vec![]);
        }
        assert!(
            wide(1.0),
            "and back again zoomed out: {:?} against {}",
            size(&ctx),
            field(1.0).width()
        );
        for _ in 0..3 {
            frame(2.3, vec![]);
        }
        let at_1 = size(&ctx).unwrap();
        // a click inside the list, below its rows (on its frame): still open
        let state = egui::AreaState::load(&ctx, list).unwrap();
        let inside = state.left_top_pos() + vec2(at_1.x / 2.0, at_1.y - 2.0);
        for e in click(inside) {
            frame(2.3, e);
        }
        frame(2.3, vec![]);
        assert!(open(&ctx), "a click inside leaves it open");
    }

    #[test]
    fn a_number_fields_minus_and_plus_step_to_the_next_whole_step_and_stop_at_the_ends() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let z = 1.3;
        let c = Canvas {
            zoom: z,
            ..Canvas::default()
        };
        let spec = InputSpec {
            name: "n".into(),
            kind: InputKind::Num { lo: 16, hi: 64 },
            ui: InputUi {
                step: Some(16),
                ..InputUi::default()
            },
        };
        let (files, families) = (HashMap::new(), HashMap::new());
        let r = Rect::from_min_size(pos2(40.3, 60.7), vec2(140.0 * z, (VALUE_H - 4.0) * z));
        let bw = (0.75 * ((VALUE_H - 4.0) * z)).round();
        let (minus, plus) = (
            pos2(r.max.x - 1.5 * bw, r.center().y),
            pos2(r.max.x - 0.5 * bw, r.center().y),
        );
        let click = |v: i64, at: Pos2| {
            let mut v = pixelago_protocol::Input::Num(v);
            let mut frame = |events: Vec<egui::Event>| {
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                    events,
                    ..Default::default()
                };
                let _ = ctx.run_ui(raw, |ui| {
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(r)
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    child.set_style(c.node_style(ui));
                    crate::widgets::value_widget(
                        &mut child,
                        egui::Id::new("v"),
                        &spec,
                        &mut v,
                        &files,
                        &families,
                        r.width(),
                        1,
                        None,
                    );
                });
            };
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(at)]);
            frame(vec![press(true)]);
            frame(vec![press(false)]);
            frame(vec![egui::Event::PointerGone]);
            match v {
                pixelago_protocol::Input::Num(n) => n,
                _ => unreachable!(),
            }
        };
        assert_eq!(click(32, plus), 48, "a step up");
        assert_eq!(click(32, minus), 16, "a step down");
        assert_eq!(click(40, plus), 48, "one off the steps: up onto the next");
        assert_eq!(click(40, minus), 32, "and down onto the last");
        assert_eq!(click(64, plus), 64, "not past the top");
        assert_eq!(click(16, minus), 16, "nor the bottom");
    }

    #[test]
    fn a_number_field_typed_in_keeps_its_figures_where_they_were() {
        for ppp in [1.0, 1.5, 2.0] {
            for z in [0.8, 1.0, 1.04, 1.37, 1.57, 2.1] {
                for (value, hi) in [(48, 999_999), (2048, 8192)] {
                    for z0 in [z, 0.9, 1.6] {
                        let [rest, pressed, typing] = figures_at(z0, z, ppp, value, hi);
                        // (a tenth of a point: under a pixel at any scale)
                        for (what, at) in [("pressed", pressed), ("typed in", typing)] {
                            let moved = rest.iter().zip(at).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                            assert!(
                                moved < 0.1,
                                "scale {ppp}, zoom {z} (clicked at {z0}), {value}: at rest {rest:?}, {what} {at:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Two compared pictures line up where their shapes agree (a model's sizes are rounded); one of another shape is
    /// whole, not stretched.
    #[test]
    fn compared_pictures_line_up() {
        let at = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 100.0));
        assert_eq!(over(at, vec2(200.0, 100.0), vec2(800.0, 400.0)), at);
        assert_eq!(over(at, vec2(300.0, 150.0), vec2(1216.0, 600.0)), at);
        let square = Rect::from_center_size(at.center(), vec2(100.0, 100.0));
        assert_eq!(over(at, vec2(200.0, 100.0), vec2(50.0, 50.0)), square);
    }

    /// A node that lacks its picture has a box with a button for one, gone once a picture is named or the node folded.
    #[test]
    fn a_node_without_its_sound_or_video_has_a_box_to_choose_one() {
        for (kind, input, folder) in [("LoadAudio", "sound", "sounds"), ("LoadVideo", "video", "videos")] {
            let t: NodeTypeSpec = serde_json::from_value(serde_json::json!({
                "type": kind, "output": false, "outputs": [],
                "inputs": [{"name": input, "kind": "text", "folder": folder}]
            }))
            .unwrap();
            let mut n = ENode {
                kind: kind.into(),
                ..Default::default()
            };
            let c = Canvas::default();
            assert!(c.lacks_picture(&n, Some(&t)));
            n.lits.insert(input.into(), pixelago_protocol::Input::Text("a".into()));
            assert!(!c.lacks_picture(&n, Some(&t)));
        }
    }

    #[test]
    fn a_node_without_its_picture_has_a_box_to_choose_one() {
        let t: NodeTypeSpec = serde_json::from_str(
            r#"{"type":"LoadImage","output":false,"outputs":[],
                "inputs":[{"name":"image","kind":"text","folder":"input","image":true}]}"#,
        )
        .unwrap();
        let c = Canvas::default();
        let mut n = ENode {
            id: 1,
            kind: "LoadImage".into(),
            ..ENode::default()
        };
        let rows = crate::editor::node_height(Some(&t));
        let l = c.lay(&n, Some(&t));
        assert_eq!((l.picture, l.height), (PICK_H, rows + PICK_H));
        n.collapsed = true;
        assert!(!c.lacks_picture(&n, Some(&t)));
        n.collapsed = false;
        n.lits
            .insert("image".into(), pixelago_protocol::Input::Text("fox.png".into()));
        assert_eq!(c.lay(&n, Some(&t)).picture, 0.0);
    }

    #[test]
    fn a_graph_is_stored_bottom_to_top_and_reopens_stacked_as_left() {
        let mut g = EGraph::default();
        for id in 1..=3 {
            g.nodes.push(ENode { id, ..ENode::default() });
        }
        let mut c = Canvas::default();
        c.raise(1);
        let s = c.stacked(&g);
        let ids = |g: &EGraph| g.nodes.iter().map(|n| n.id).collect::<Vec<_>>();
        assert_eq!(ids(&s), [2, 3, 1], "the node raised last, on top");
        assert_eq!(ids(&g), [1, 2, 3], "the graph itself as it was");
        // reopened (a canvas that has raised none): drawn as it was left
        let fresh = Canvas::default();
        let drawn: Vec<u32> = fresh.order(&s).into_iter().map(|i| s.nodes[i].id).collect();
        assert_eq!(drawn, [2, 3, 1]);
    }

    #[test]
    fn a_shown_text_has_a_box_of_its_own_height_whatever_its_text() {
        let mut c = Canvas::default();
        let n = ENode {
            id: 1,
            kind: "ShowText".into(),
            ..ENode::default()
        };
        let rows = layout_of(&n, Some(&t(false)), None, None).height;
        let before = c.lay(&n, Some(&t(false)));
        assert_eq!(before.picture, SHOWN_H, "an empty box before its first run");
        assert_eq!(before.height, rows + SHOWN_H);
        // a long text or a short one: the same box (the text scrolls inside it)
        for text in ["a cat", &"a long answer ".repeat(200)] {
            c.texts.insert(1, text.to_string());
            assert_eq!(c.lay(&n, Some(&t(false))), before);
        }
        // given a height by its grip
        let tall = ENode {
            boxes: [(SHOWN_BOX.to_string(), 200.0)].into(),
            ..n.clone()
        };
        assert_eq!(c.lay(&tall, Some(&t(false))).height, rows + 200.0);
        // sized by hand: the box takes the room below the rows
        let sized = ENode {
            size: Some(vec2(NODE_W, rows + 300.0)),
            ..tall.clone()
        };
        let l = c.lay(&sized, Some(&t(false)));
        assert_eq!((l.picture, l.height), (300.0, rows + 300.0));
        // another node: a box once a run sends it a text
        let other = ENode {
            id: 2,
            kind: "T".into(),
            ..ENode::default()
        };
        assert_eq!(c.lay(&other, Some(&t(false))).picture, 0.0);
        c.texts.insert(2, "hi".into());
        assert_eq!(c.lay(&other, Some(&t(false))).picture, SHOWN_H);
    }

    #[test]
    fn a_text_box_given_a_height_takes_it_and_the_node_grows() {
        let base = layout_of(&ENode::default(), Some(&t(true)), None, None);
        let tall = ENode {
            boxes: [("p".to_string(), base.values[1].2 + 60.0)].into(),
            ..ENode::default()
        };
        let l = layout_of(&tall, Some(&t(true)), None, None);
        assert_eq!(
            l.values[1].2,
            base.values[1].2 + 60.0,
            "the box's row is as tall as given"
        );
        assert_eq!(l.values[2].1, base.values[2].1 + 60.0, "the rows below it move down");
        assert_eq!(l.height, base.height + 60.0, "the node grows with it");
        // a one-line field keeps its row whatever is given
        let l = layout_of(&tall, Some(&t(false)), None, None);
        assert_eq!(l, layout_of(&ENode::default(), Some(&t(false)), None, None));
    }

    #[test]
    fn a_resized_node_lays_out_at_its_size() {
        let n = ENode::default();
        let base = layout_of(&n, Some(&t(true)), None, None);
        assert_eq!((base.width, base.picture), (NODE_W, 0.0));
        // taller: the room goes to the text box, and the rows below it move down
        let big = ENode {
            size: Some(vec2(400.0, base.height + 100.0)),
            ..ENode::default()
        };
        let l = layout_of(&big, Some(&t(true)), None, None);
        assert_eq!(l.width, 400.0);
        assert_eq!(l.height, base.height + 100.0);
        assert_eq!(l.values[1].2, base.values[1].2 + 100.0);
        assert_eq!(l.values[2].1, base.values[2].1 + 100.0);
        // never narrower than the least, nor shorter than its rows
        let small = ENode {
            size: Some(vec2(10.0, 10.0)),
            ..ENode::default()
        };
        let l = layout_of(&small, Some(&t(false)), None, None);
        assert_eq!(
            (l.width, l.height),
            (MIN_W, layout_of(&n, Some(&t(false)), None, None).height)
        );
        // with a picture, the room goes to the picture
        let pic = Picture {
            tex: TextureId::Managed(0),
            size: vec2(100.0, 100.0),
            full: None,
            video: None,
        };
        let l = layout_of(&big, Some(&t(false)), Some(&pic), None);
        let rows = node_layout(Some(&t(false))).height;
        assert_eq!(
            l.picture,
            (400.0 - 16.0) + 8.0,
            "no less than the node's width: a square picture"
        );
        // taller than that: the room below the rows
        let taller = ENode {
            size: Some(vec2(400.0, rows + 500.0)),
            ..ENode::default()
        };
        assert_eq!(layout_of(&taller, Some(&t(false)), Some(&pic), None).picture, 500.0);
        // sized before it had a picture (no room below its rows): the picture as wide as the node all the same, the
        // node taller to hold it
        let short = ENode {
            size: Some(vec2(400.0, rows)),
            ..ENode::default()
        };
        let l = layout_of(&short, Some(&t(false)), Some(&pic), None);
        assert_eq!(l.picture, (400.0 - 16.0) + 8.0, "a square picture, the node's width");
        assert_eq!(l.height, rows + l.picture);
        // an image whose size is known: room for it under the picture, which is as large as without
        let sized = Picture {
            full: Some([1024, 1024]),
            ..pic
        };
        let c = layout_of(&short, Some(&t(false)), Some(&sized), None);
        assert_eq!(c.picture, l.picture + CAPTION_H);
        let at =
            |l: &NodeLayout, p| node::picture_rect(Rect::from_min_size(Pos2::ZERO, vec2(l.width, l.height)), l, 1.0, p);
        assert_eq!(at(&c, &sized), at(&l, &pic));
        assert_eq!(
            l.values,
            node_layout(Some(&t(false))).values,
            "the rows stay as they are"
        );
    }

    /// A value widget for `spec` in a field 140 points wide at zoom 1.3, run one frame per event list with `mods` held.
    fn field_frames(spec: &InputSpec, v: i64) -> (Rect, impl FnMut(Vec<egui::Event>, egui::Modifiers) -> i64 + use<>) {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let z = 1.3;
        let c = Canvas {
            zoom: z,
            ..Canvas::default()
        };
        let spec = spec.clone();
        let r = Rect::from_min_size(pos2(40.3, 60.7), vec2(140.0 * z, (VALUE_H - 4.0) * z));
        let mut v = pixelago_protocol::Input::Num(v);
        let frame = move |events: Vec<egui::Event>, modifiers: egui::Modifiers| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                modifiers,
                ..Default::default()
            };
            let (files, families) = (HashMap::new(), HashMap::new());
            let _ = ctx.run_ui(raw, |ui| {
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                child.set_style(c.node_style(ui));
                crate::widgets::value_widget(
                    &mut child,
                    egui::Id::new("v"),
                    &spec,
                    &mut v,
                    &files,
                    &families,
                    r.width(),
                    1,
                    None,
                );
            });
            match v {
                pixelago_protocol::Input::Num(n) => n,
                _ => unreachable!(),
            }
        };
        (r, frame)
    }

    fn button(pos: Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        }
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }
    }

    fn sixteens() -> InputSpec {
        InputSpec {
            name: "n".into(),
            kind: InputKind::Num { lo: 16, hi: 1024 },
            ui: InputUi {
                step: Some(16),
                ..InputUi::default()
            },
        }
    }

    #[test]
    fn a_number_field_drags_a_tenth_as_far_with_shift_and_ten_times_with_ctrl() {
        let drag = |m: egui::Modifiers| {
            let (r, mut frame) = field_frames(&sixteens(), 32);
            let a = pos2(r.max.x - crate::widgets::steps_w(r.height()) - 10.0, r.center().y);
            frame(vec![egui::Event::PointerMoved(a)], m);
            frame(vec![button(a, true, m)], m);
            for dx in [10.0, 20.0, 30.0, 40.0] {
                frame(vec![egui::Event::PointerMoved(a + vec2(dx, 0.0))], m);
            }
            frame(vec![button(a + vec2(40.0, 0.0), false, m)], m);
            frame(vec![], m)
        };
        // (4 a point: 160 over 40 points; a tenth, 16; ten times, past the top)
        assert_eq!(drag(egui::Modifiers::NONE), 192);
        assert_eq!(drag(egui::Modifiers::SHIFT), 48);
        assert_eq!(drag(egui::Modifiers::COMMAND), 1024);
    }

    #[test]
    fn arrow_keys_step_a_number_being_typed() {
        let (r, mut frame) = field_frames(&sixteens(), 32);
        let none = egui::Modifiers::NONE;
        let at = pos2(r.min.x + 12.0, r.center().y);
        frame(vec![egui::Event::PointerMoved(at)], none);
        frame(vec![button(at, true, none)], none);
        frame(vec![button(at, false, none)], none);
        frame(vec![], none);
        // (two presses in one frame count twice)
        frame(vec![key(egui::Key::ArrowUp), key(egui::Key::ArrowUp)], none);
        frame(vec![key(egui::Key::ArrowDown)], none);
        frame(vec![key(egui::Key::ArrowUp)], none);
        frame(vec![key(egui::Key::Enter)], none);
        assert_eq!(frame(vec![], none), 64, "two steps up of 16 from 32");
    }

    #[test]
    fn a_drop_downs_list_takes_the_arrow_keys_and_enter() {
        let spec = InputSpec {
            name: "n".into(),
            kind: InputKind::Enum { n: 3 },
            ui: InputUi {
                choices: vec!["a".into(), "b".into(), "c".into()],
                ..InputUi::default()
            },
        };
        let (r, mut frame) = field_frames(&spec, 0);
        let none = egui::Modifiers::NONE;
        frame(vec![egui::Event::PointerMoved(r.center())], none);
        frame(vec![button(r.center(), true, none)], none);
        frame(vec![button(r.center(), false, none)], none);
        frame(vec![], none);
        // (from the chosen row: down twice, past the end stays on the last, then up one)
        for k in [
            egui::Key::ArrowDown,
            egui::Key::ArrowDown,
            egui::Key::ArrowDown,
            egui::Key::ArrowUp,
        ] {
            frame(vec![key(k)], none);
        }
        assert_eq!(frame(vec![key(egui::Key::Enter)], none), 1);
    }

    /// A long list has a filter: a few letters typed narrow it, and Enter picks the only one left.
    /// A one-line text on a node (a file name's prefix, a text to find) is as tall as a number's field at any zoom,
    /// its text in from the left as far as a number's figures.
    #[test]
    fn a_one_line_text_is_as_tall_as_a_number() {
        for z in [1.0, 1.3, 1.91] {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            let c = Canvas {
                zoom: z,
                ..Canvas::default()
            };
            let spec = InputSpec {
                name: "find".into(),
                kind: InputKind::Text,
                ui: InputUi::default(),
            };
            let mut v = pixelago_protocol::Input::Text("cat".into());
            let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, (VALUE_H - 4.0) * z));
            let id = egui::Id::new("x");
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                let mut ch = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(r)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                ch.set_style(c.node_style(ui));
                ch.style_mut().override_font_id = Some(egui::FontId::proportional(ONE_LINE * z));
                let (f, fam) = (HashMap::new(), HashMap::new());
                crate::widgets::value_widget(&mut ch, id, &spec, &mut v, &f, &fam, r.width(), 1, None);
            });
            let got = ctx.read_response(id.with("text")).expect("the field").rect;
            assert!(
                (got.height() - r.height()).abs() <= 1.0 && got.min.y >= r.min.y - 0.5 && got.max.y <= r.max.y + 0.5,
                "zoom {z}: {got:?} in {r:?}"
            );
        }
    }

    #[test]
    fn a_long_drop_down_filters_as_one_types_and_enter_picks_the_only_match() {
        let names = [
            "euler",
            "euler a",
            "heun",
            "dpm 2",
            "dpm 2 a",
            "lms",
            "dpm fast",
            "dpm adaptive",
            "dpm++ 2s a",
            "dpm++ 2m",
            "dpm++ sde",
            "uni pc",
        ];
        let spec = InputSpec {
            name: "sampler".into(),
            kind: InputKind::Enum { n: names.len() as u32 },
            ui: InputUi {
                choices: names.iter().map(|n| n.to_string()).collect(),
                ..InputUi::default()
            },
        };
        let (r, mut frame) = field_frames(&spec, 0);
        let none = egui::Modifiers::NONE;
        frame(vec![egui::Event::PointerMoved(r.center())], none);
        frame(vec![button(r.center(), true, none)], none);
        frame(vec![button(r.center(), false, none)], none);
        frame(vec![], none);
        frame(vec![egui::Event::Text("uni".into())], none);
        frame(vec![], none);
        assert_eq!(frame(vec![key(egui::Key::Enter)], none), 11, "uni pc");
    }
}
