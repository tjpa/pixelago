//! One node drawn: its body, header and state, sockets, rows, text or picture, frame and messages (its widgets come
//! after, in `Canvas::node_widgets`).

use std::collections::HashMap;

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use pixelago_protocol::{InputKind, NodeTypeSpec};

use super::{Canvas, Corner, End, Framed, LABEL_SHARE, NodeStatus, WIDGET_ZOOM, wire_port};
use crate::editor::{EGraph, ENode, HEADER_H, Mode, NodeLayout, ROW_H, SeedCtl, VALUE_H};
use crate::theme;
use crate::widgets::value_text;

/// How strongly a socket that cannot take the wire being dragged shows (and every output socket meanwhile).
const DIM_SOCKET: f32 = 0.5;

/// A socket to draw: where, its fill, and its ring (an unwired input's).
type Socket = (Pos2, Color32, Option<Color32>);

/// A node's problems: the input each names (if any) and its message.
type Problems<'a> = Option<&'a Vec<(Option<String>, String)>>;

/// What drawing one node at the zoom takes: its painter, the zoom and what shows at it, its corners, fonts and
/// shadow, where it is on screen, and whether it is collapsed.
struct Look {
    painter: Painter,
    z: f32,
    text: bool,
    detail: bool,
    widgets: bool,
    r: u8,
    round: CornerRadius,
    title_font: FontId,
    small: FontId,
    figures: FontId,
    shadow: egui::Shadow,
    nr: Rect,
    collapsed: bool,
}

/// The zoom from which titles (and the collapse chevron beside them) are drawn.
pub(super) const TEXT_ZOOM: f32 = 0.45;
/// The collapse chevron's part of the header, at its left end (and where the title starts after it).
pub(super) const CHEVRON_W: f32 = 22.0;

impl Look {
    fn new(painter: Painter, z: f32, nr: Rect, collapsed: bool) -> Look {
        let text = z >= TEXT_ZOOM;
        // (fonts only where text is drawn: a named family costs an allocation)
        let title_font = if text {
            theme::semibold(12.5 * z)
        } else {
            FontId::default()
        };
        let small = FontId::proportional(12.0 * z);
        let figures = theme::mono(11.0 * z);
        // square corners and no hairlines where they cannot be seen (the 200-node overview)
        let detail = z >= 0.35;
        let r = if detail {
            (theme::NODE_RADIUS * z).round().clamp(1.0, 8.0) as u8
        } else {
            0
        };
        let round = CornerRadius::same(r);
        let widgets = z >= WIDGET_ZOOM;
        let shadow = egui::Shadow {
            offset: [0, (6.0 * z) as i8],
            blur: (18.0 * z).min(24.0) as u8,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        Look {
            painter,
            z,
            text,
            detail,
            widgets,
            r,
            round,
            title_font,
            small,
            figures,
            shadow,
            nr,
            collapsed,
        }
    }
}

impl Canvas {
    /// One node: its body, header, state, sockets, rows and picture (its widgets come after, in `node_widgets`).
    /// `sockets` is a buffer the caller keeps from node to node.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_node(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        g: &EGraph,
        n: &crate::editor::ENode,
        rects: &HashMap<u32, (Rect, Option<&NodeTypeSpec>, NodeLayout)>,
        sh: &super::Shared,
        sockets: &mut Vec<Socket>,
    ) {
        let view = rect.expand(40.0);
        let dragging = self.wire_hand().is_some();
        let (nr, t, lay) = &rects[&n.id];
        let (nr, z) = (*nr, self.zoom);
        let problems = self.problems.get(&n.id);
        let notice = self.notices.get(&n.id).filter(|_| problems.is_none());
        // a node's problems (or notice) show under it, so they count as part of it for culling
        if !nr
            .expand2(vec2(
                0.0,
                if problems.is_some() || notice.is_some() {
                    80.0 * z
                } else {
                    0.0
                },
            ))
            .intersects(view)
        {
            return;
        }
        // (its painter and fonts only once it is known to show)
        let k = Look::new(ui.painter_at(rect), z, nr, n.collapsed);
        let Look {
            ref painter,
            text,
            round,
            ref small,
            ..
        } = k;
        let sel = self.selected.contains(&n.id);
        let status = self
            .status
            .get(&n.id)
            .copied()
            .or_else(|| self.cached.contains(&n.id).then_some(NodeStatus::Reused));
        let hr = self.node_header(ui, &k, n, t, status);
        self.node_progress(&k, n, hr, status);
        let Some(t) = t else {
            if text {
                painter.text(
                    nr.center(),
                    Align2::CENTER_CENTER,
                    "unknown type",
                    small.clone(),
                    theme::err_text(),
                );
            }
            return;
        };
        let sock_r = 4.5 * z;
        // sockets are drawn last, over the border and the selection, so no line crosses them; a wired socket is a
        // plain disc the wire runs into, an unwired one a ring
        sockets.clear();
        self.node_inputs(&k, g, n, t, lay, dragging, problems, sh, sockets);
        self.node_values(&k, g, n, t, lay, problems);
        self.node_outputs(&k, n.id, t, lay, sh, sockets);
        self.field_sockets(ui, &k, n, t, lay, sh, sockets);
        self.node_contents(&k, n, t, lay);
        self.node_frame(&k, n, problems, sel);
        for &(sp, fill, ring) in sockets.iter() {
            match ring {
                Some(c) => {
                    // (a circle's stroke is drawn outside its radius: the ring's outer edge is the disc's)
                    let w = (1.6 * z).max(1.0);
                    painter.circle(sp, (sock_r - w).max(0.5), fill, Stroke::new(w, c));
                }
                None => {
                    painter.circle_filled(sp, sock_r, fill);
                }
            }
        }
        // the socket a dragged wire has snapped onto: a halo round it, the socket filled
        let snapped = match self.wire_hand() {
            Some((_, Some(e))) if e.node() == n.id => match e {
                End::In(_, name) => t
                    .inputs
                    .iter()
                    .enumerate()
                    .find(|(_, i)| &i.name == name)
                    .and_then(|(i, inp)| {
                        let port = wire_port(&inp.kind).unwrap_or_else(|| crate::editor::values::shape_port(inp));
                        let sp = self
                            .in_socket(nr, lay, i)
                            .or_else(|| self.field_socket(nr, lay, t, i))
                            .or_else(|| self.field_socket(nr, lay, t, crate::editor::values::twin_of(t, i)?))?;
                        Some((sp, sh.port_color(port)))
                    }),
                End::Out(_, slot) => t
                    .outputs
                    .get(*slot as usize)
                    .map(|o| (self.out_socket(nr, lay, *slot as usize), theme::carrier_color(&o.name))),
            },
            _ => None,
        };
        if let Some((sp, c)) = snapped {
            let halo = (sock_r * 2.4).max(7.0);
            painter.circle(sp, halo, c.gamma_multiply(0.22), Stroke::new((1.5 * z).max(1.0), c));
            painter.circle_filled(sp, sock_r, c);
        }
        // a queued node waits, a skipped one does not run: dimmed
        if matches!(status, Some(NodeStatus::Queued | NodeStatus::Skipped)) {
            painter.rect_filled(nr, round, theme::canvas().gamma_multiply(0.35));
        }
        self.node_messages(&k, problems, notice);
    }

    /// The node's body and header: its shadow, its colour, its title (and lock) and its state; answers the header's
    /// rectangle.
    fn node_header(
        &self,
        ui: &egui::Ui,
        k: &Look,
        n: &ENode,
        t: &Option<&NodeTypeSpec>,
        status: Option<NodeStatus>,
    ) -> Rect {
        let Look {
            ref painter,
            z,
            text,
            detail,
            r,
            round,
            ref title_font,
            shadow,
            nr,
            ..
        } = *k;
        if text {
            painter.add(shadow.as_shape(nr, round));
        }
        painter.rect_filled(nr, round, theme::raised());
        let hr = Rect::from_min_size(nr.min, vec2(nr.width(), HEADER_H * z));
        let head = theme::node_color(n.color, t.and_then(|t| t.kind.as_deref()));
        // (a collapsed node is its header: rounded all round)
        let low = if n.collapsed { r } else { 0 };
        painter.rect_filled(
            hr,
            CornerRadius {
                nw: r,
                ne: r,
                sw: low,
                se: low,
            },
            head,
        );
        if detail {
            painter.line_segment(
                [hr.left_bottom(), hr.right_bottom()],
                Stroke::new(1.0, Color32::from_black_alpha(70)),
            );
        }
        if text {
            // the collapse chevron: down when open, right when collapsed; brighter under the pointer
            let over = ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| self.on_chevron(nr, p) && ui.rect_contains_pointer(ui.clip_rect()));
            let c = hr.left_center() + vec2(12.0 * z, 0.0);
            let s = 3.5 * z;
            let pts = if n.collapsed {
                vec![c + vec2(-s / 2.0, -s), c + vec2(s / 2.0, 0.0), c + vec2(-s / 2.0, s)]
            } else {
                vec![c + vec2(-s, -s / 2.0), c + vec2(0.0, s / 2.0), c + vec2(s, -s / 2.0)]
            };
            // (dimmed by mixing with the header's colour, not by transparency: the strokes meet at the point, and
            // a see-through colour would show the overlap)
            let ink = if over {
                Color32::WHITE
            } else {
                head.lerp_to_gamma(Color32::WHITE, 0.6)
            };
            painter.add(egui::Shape::line(pts, Stroke::new(1.6 * z, ink)));
            let title = n.title(*t);
            let tr = painter.text(
                hr.left_center() + vec2(CHEVRON_W * z, 0.0),
                Align2::LEFT_CENTER,
                title,
                title_font.clone(),
                Color32::WHITE,
            );
            if n.locked {
                crate::icons::paint(
                    painter,
                    pos2(tr.right() + 10.0 * z, hr.center().y),
                    crate::icons::Icon::Lock,
                    Color32::from_white_alpha(170),
                    11.0 * z,
                );
            }
            self.node_state(k, n, hr, status);
        }
        hr
    }

    /// The node's part in the job, at the header's right: running, done, cached, queued, failed or skipped; else
    /// bypassed or muted.
    fn node_state(&self, k: &Look, n: &ENode, hr: Rect, status: Option<NodeStatus>) {
        let Look {
            ref painter,
            z,
            ref figures,
            ..
        } = *k;
        // the node's part in the job, at the header's right
        let right = hr.right_center() - vec2(10.0 * z, 0.0);
        let soft = Color32::from_white_alpha(170);
        match status {
            Some(NodeStatus::Running) => {
                let s = self
                    .progress
                    .get(&n.id)
                    .map_or("running".to_string(), |(a, b)| format!("{a} / {b}"));
                painter.text(right, Align2::RIGHT_CENTER, s, figures.clone(), Color32::WHITE);
            }
            Some(NodeStatus::Done) => {
                let s = self
                    .times
                    .get(&n.id)
                    .map_or("done".to_string(), |ms| format!("{:.2} s", *ms as f64 / 1000.0));
                painter.text(right, Align2::RIGHT_CENTER, s, figures.clone(), soft);
            }
            Some(NodeStatus::Reused) => {
                let g = painter.layout_no_wrap("cached".into(), FontId::proportional(10.5 * z), soft);
                let chip = Rect::from_min_size(
                    right - vec2(g.size().x + 10.0 * z, g.size().y / 2.0 + 2.0 * z),
                    g.size() + vec2(10.0 * z, 4.0 * z),
                );
                painter.rect_filled(
                    chip,
                    CornerRadius::same((chip.height() / 2.0) as u8),
                    Color32::from_black_alpha(70),
                );
                painter.galley(chip.min + vec2(5.0 * z, 2.0 * z), g, soft);
            }
            Some(NodeStatus::Queued) => {
                painter.text(
                    right,
                    Align2::RIGHT_CENTER,
                    "queued",
                    FontId::proportional(11.0 * z),
                    soft,
                );
            }
            Some(NodeStatus::Failed) => {
                painter.text(
                    right,
                    Align2::RIGHT_CENTER,
                    "failed",
                    FontId::proportional(11.0 * z),
                    theme::err_text(),
                );
            }
            Some(NodeStatus::Skipped) => {
                painter.text(
                    right,
                    Align2::RIGHT_CENTER,
                    "skipped",
                    FontId::proportional(11.0 * z),
                    soft,
                );
            }
            None => match n.mode {
                Mode::Bypass => {
                    painter.text(
                        right,
                        Align2::RIGHT_CENTER,
                        "bypassed",
                        FontId::proportional(11.0 * z),
                        Color32::WHITE,
                    );
                }
                Mode::Mute => {
                    painter.text(
                        right,
                        Align2::RIGHT_CENTER,
                        "muted",
                        FontId::proportional(11.0 * z),
                        soft,
                    );
                }
                Mode::Active => {}
            },
        }
    }

    /// The sockets of value fields not shown as sockets: the one whose row the pointer is over, or while a wire is in
    /// hand, each that fits it (and the one it is drawn back from).
    #[allow(clippy::too_many_arguments)]
    fn field_sockets(
        &self,
        ui: &egui::Ui,
        k: &Look,
        n: &ENode,
        t: &NodeTypeSpec,
        lay: &NodeLayout,
        sh: &super::Shared,
        sockets: &mut Vec<Socket>,
    ) {
        let Look {
            z,
            detail,
            nr,
            collapsed,
            ..
        } = *k;
        if !detail || collapsed || crate::editor::values::is_value(&n.kind) {
            return;
        }
        let hover = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|_| ui.rect_contains_pointer(ui.clip_rect()));
        for (i, top, h) in &lay.values {
            // (a field with a wired twin: the twin's socket, in its row)
            let (name, port) = crate::editor::values::field_target(t, *i);
            let Some(sp) = self.field_socket(nr, lay, t, *i) else {
                continue;
            };
            let show = match &self.drag {
                super::Drag::WireBack { to, .. } if to.0 == n.id && to.1 == name => true,
                _ if self.wire_hand().is_some() => self.takes_in(sh, n.id, port),
                // (the row, and the socket's reach out past the node's edge)
                _ => hover.is_some_and(|p| {
                    Rect::from_x_y_ranges(
                        nr.min.x - 10.0 * z..=nr.max.x,
                        nr.min.y + top * z..=nr.min.y + (top + h) * z,
                    )
                    .contains(p)
                }),
            };
            if show {
                sockets.push((sp, theme::raised(), Some(sh.port_color(port))));
            }
        }
    }

    /// A running sampler's progress: a thin bar under the header.
    fn node_progress(&self, k: &Look, n: &ENode, hr: Rect, status: Option<NodeStatus>) {
        let Look { ref painter, z, .. } = *k;
        if let (Some((step, of)), Some(NodeStatus::Running)) = (self.progress.get(&n.id), status) {
            let f = *step as f32 / (*of).max(1) as f32;
            let track = Rect::from_min_max(pos2(hr.min.x, hr.max.y), pos2(hr.max.x, hr.max.y + 3.0 * z));
            painter.rect_filled(track, 0.0, Color32::from_rgb(0x2f, 0x3c, 0x57));
            painter.rect_filled(
                Rect::from_min_max(track.min, pos2(track.min.x + track.width() * f, track.max.y)),
                0.0,
                theme::accent(),
            );
        }
    }

    /// The node's wired inputs: their sockets (to draw last) and labels.
    #[allow(clippy::too_many_arguments)]
    fn node_inputs(
        &self,
        k: &Look,
        g: &EGraph,
        n: &ENode,
        t: &NodeTypeSpec,
        lay: &NodeLayout,
        dragging: bool,
        problems: Problems,
        sh: &super::Shared,
        sockets: &mut Vec<Socket>,
    ) {
        let Look {
            ref painter,
            z,
            text,
            detail,
            ref small,
            nr,
            collapsed,
            ..
        } = *k;
        let bad_input = |name: &str| problems.is_some_and(|ps| ps.iter().any(|(i, _)| i.as_deref() == Some(name)));
        for (i, y) in &lay.wires {
            let inp = &t.inputs[*i];
            let Some(port) = wire_port(&inp.kind) else { continue };
            let sp = pos2(nr.min.x, nr.min.y + y * z);
            let wired = g.wires.iter().any(|w| w.to.0 == n.id && w.to.1 == inp.name);
            let fits = !dragging || self.takes_in(sh, n.id, port);
            let pc = sh.port_color(port);
            let c = if fits { pc } else { pc.gamma_multiply(DIM_SOCKET) };
            if !detail {
                // too small to see a ring: a dot
                sockets.push((sp, if wired { c } else { c.gamma_multiply(0.5) }, None));
            } else if wired {
                sockets.push((sp, c, None));
            } else {
                sockets.push((sp, theme::raised(), Some(c)));
            }
            if text && !collapsed {
                let optional = matches!(inp.kind, InputKind::Wire { required: false, .. });
                let color = if bad_input(&inp.name) {
                    theme::err_text()
                } else if optional && !wired {
                    theme::faint()
                } else {
                    theme::text_body()
                };
                painter.text(
                    sp + vec2(10.0 * z, 0.0),
                    Align2::LEFT_CENTER,
                    inp.label(),
                    small.clone(),
                    color,
                );
            }
        }
    }

    /// The node's value rows: each label, and below widget zoom its value as text.
    fn node_values(&self, k: &Look, g: &EGraph, n: &ENode, t: &NodeTypeSpec, lay: &NodeLayout, problems: Problems) {
        let Look {
            ref painter,
            z,
            text,
            widgets,
            ref small,
            nr,
            ..
        } = *k;
        let bad_input = |name: &str| problems.is_some_and(|ps| ps.iter().any(|(i, _)| i.as_deref() == Some(name)));
        for (i, top, _) in lay.values.iter() {
            let inp = &t.inputs[*i];
            if !text {
                continue;
            }
            let color = if bad_input(&inp.name) {
                theme::err_text()
            } else {
                theme::text_body()
            };
            let ly = nr.min.y + (top + if inp.ui.multiline { ROW_H } else { VALUE_H } * 0.5) * z;
            let lx = nr.min.x + 10.0 * z;
            let bare = super::bare_file(t, lay, *i);
            let nw = nr.width() / z;
            // a seed that changes on each run says how
            // (zoomed in, its mode button after the label says it instead)
            let label = match n.seeds.get(&inp.name).filter(|_| !widgets) {
                Some(SeedCtl::Random) => format!("{} · random", inp.label()),
                Some(SeedCtl::Increment) => format!("{} · +1", inp.label()),
                Some(SeedCtl::Decrement) => format!("{} · −1", inp.label()),
                _ => inp.label().to_string(),
            };
            if !bare {
                let seed_room = widgets && crate::editor::is_seed(inp);
                let galley = value_label(
                    painter.ctx(),
                    label,
                    small.clone(),
                    color,
                    nw,
                    z,
                    inp.ui.multiline,
                    seed_room,
                );
                painter.galley(pos2(lx, ly - galley.size().y / 2.0), galley, color);
            }
            if !widgets {
                // the value as text where the widget would be
                let v = n
                    .lits
                    .get(&inp.name)
                    .map(|v| value_text(inp, v, 28))
                    .unwrap_or_default();
                // within the node, ending in an ellipsis; a prompt shows up to three lines
                let (vx, top_y, rows) = if inp.ui.multiline {
                    (lx, nr.min.y + (top + ROW_H) * z, 3)
                } else if bare {
                    (lx, ly, 1)
                } else {
                    (nr.min.x + (nw * LABEL_SHARE + 6.0) * z, ly, 1)
                };
                let v = if inp.ui.multiline {
                    n.lits
                        .get(&inp.name)
                        .map(|v| {
                            if let pixelago_protocol::Input::Text(t) = v {
                                t.clone()
                            } else {
                                String::new()
                            }
                        })
                        .unwrap_or_default()
                } else {
                    v
                };
                // a value its type ignores while a wire is in: "from the image", faint
                let unused = inp
                    .ui
                    .unused_when
                    .as_ref()
                    .filter(|by| g.wires.iter().any(|w| w.to.0 == n.id && &w.to.1 == *by));
                let (v, vc) = match unused {
                    Some(by) => (format!("from the {}", by.replace('_', " ")), theme::faint()),
                    None if n.idle(inp) => (v, theme::faint()),
                    None => (v, theme::text()),
                };
                let mut job = egui::text::LayoutJob::simple(v, small.clone(), vc, nr.max.x - 10.0 * z - vx);
                job.wrap = egui::text::TextWrapping {
                    max_width: nr.max.x - 10.0 * z - vx,
                    max_rows: rows,
                    break_anywhere: !inp.ui.multiline,
                    overflow_character: Some('…'),
                };
                let galley = crate::steady::layout(painter.ctx(), job, z);
                let y = if rows == 1 {
                    top_y - galley.size().y / 2.0
                } else {
                    top_y
                };
                painter.galley(pos2(vx, y), galley, vc);
            }
        }
    }

    /// The node's outputs: their sockets (to draw last) and names.
    fn node_outputs(
        &self,
        k: &Look,
        id: u32,
        t: &NodeTypeSpec,
        lay: &NodeLayout,
        sh: &super::Shared,
        sockets: &mut Vec<Socket>,
    ) {
        let dragging = self.wire_hand().is_some();
        let Look {
            ref painter,
            z,
            text,
            ref small,
            nr,
            collapsed,
            ..
        } = *k;
        for (j, o) in t.outputs.iter().enumerate() {
            let sp = self.out_socket(nr, lay, j);
            let oc = theme::carrier_color(&o.name);
            let c = if dragging && !self.takes_out(sh, id, j as u32, o.port) {
                oc.gamma_multiply(DIM_SOCKET)
            } else {
                oc
            };
            sockets.push((sp, c, None));
            if text && !collapsed {
                painter.text(
                    sp - vec2(10.0 * z, 0.0),
                    Align2::RIGHT_CENTER,
                    &o.name,
                    small.clone(),
                    theme::muted(),
                );
            }
        }
    }

    /// What the node shows under its rows: its text, else its picture.
    fn node_contents(&self, k: &Look, n: &ENode, t: &NodeTypeSpec, lay: &NodeLayout) {
        let lacks = self.lacks_picture(n, Some(t));
        let Look {
            ref painter,
            z,
            text,
            ref figures,
            nr,
            collapsed,
            ..
        } = *k;
        if self.shows_text(n) && !collapsed && !self.pictures.contains_key(&n.id) {
            let tr = shown_rect(nr, lay, z);
            painter.rect_filled(tr, 3.0 * z, theme::canvas().gamma_multiply(0.5));
            // (from the zoom the widgets show at, the text is a widget there, scrolling: see `shown_text`)
            if z < super::WIDGET_ZOOM
                && let Some(said) = self.texts.get(&n.id)
            {
                let font = FontId::proportional(11.5 * z);
                let wrap = shown_wrap(tr, z, painter.ctx().global_style().spacing.scroll.allocated_width());
                let job = egui::text::LayoutJob::simple(said.clone(), font, theme::text(), wrap);
                let g = crate::steady::layout(painter.ctx(), job, z);
                painter
                    .with_clip_rect(tr.shrink(2.0 * z))
                    .galley(tr.min + vec2(4.0 * z, 4.0 * z), g, theme::text());
            }
        }
        // where its picture will be: the box a picture is dropped in, its button (a widget) over it
        if lacks {
            let r = shown_rect(nr, lay, z);
            painter.rect_filled(r, 3.0 * z, theme::canvas().gamma_multiply(0.5));
            if text {
                painter.text(
                    r.center() + vec2(0.0, 16.0 * z),
                    Align2::CENTER_CENTER,
                    "or drop one here",
                    FontId::proportional(10.5 * z),
                    theme::faint(),
                );
            }
        }
        if let Some(p) = self.pictures.get(&n.id).filter(|_| !collapsed) {
            let ir = picture_rect(nr, lay, z, p);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            if let Some(c) = self.compares.get(&n.id) {
                let x = ir.left() + ir.width() * c.split;
                let clip = painter.clip_rect();
                painter
                    .with_clip_rect(clip.with_max_x(clip.max.x.min(x)))
                    .image(p.tex, ir, uv, Color32::WHITE);
                let right = painter.with_clip_rect(clip.with_min_x(clip.min.x.max(x)));
                right.image(c.other.tex, super::over(ir, p.size, c.other.size), uv, Color32::WHITE);
                super::compare_line(painter, ir, x, z);
            } else {
                painter.image(p.tex, ir, uv, Color32::WHITE);
            }
            if p.video.is_some() {
                crate::icons::play_mark(painter, ir.center(), (18.0 * z).min(ir.height() / 4.0));
            }
            painter.rect_stroke(ir, 0.0, Stroke::new(1.0, theme::hair()), StrokeKind::Outside);
            // the image's size under it; two compared, each under its side
            if let Some(said) = p.said().filter(|_| text) {
                let y = ir.max.y + 10.0 * z;
                let say = |at, align, said| painter.text(at, align, said, figures.clone(), theme::muted());
                match self.compares.get(&n.id).map(|c| c.other.full) {
                    Some(b) => {
                        say(pos2(ir.min.x, y), Align2::LEFT_CENTER, format!("A {said}"));
                        if let Some(b) = b {
                            let b = format!("B {}", crate::words::pixels(b));
                            say(pos2(ir.max.x, y), Align2::RIGHT_CENTER, b);
                        }
                    }
                    None => {
                        say(pos2(ir.center().x, y), Align2::CENTER_CENTER, said);
                    }
                }
            }
        }
    }

    /// The node switched off (tinted or dimmed), its border, the selection, and its resize grips under the pointer.
    fn node_frame(&self, k: &Look, n: &ENode, problems: Problems, sel: bool) {
        let Look {
            ref painter,
            z,
            detail,
            r,
            round,
            nr,
            ..
        } = *k;
        // switched off: bypassed nodes tinted, muted ones dimmed
        match n.mode {
            Mode::Bypass => {
                painter.rect_filled(nr, round, theme::BYPASS.gamma_multiply(0.16));
            }
            Mode::Mute => {
                painter.rect_filled(nr, round, theme::canvas().gamma_multiply(0.6));
            }
            Mode::Active => {}
        }
        // the border: a problem, the selection, bypassed, or a hairline
        if problems.is_some() {
            painter.rect_stroke(nr, round, Stroke::new(1.5, theme::ERR), StrokeKind::Inside);
        } else if n.mode == Mode::Bypass {
            painter.rect_stroke(nr, round, Stroke::new(1.5, theme::BYPASS), StrokeKind::Inside);
        } else if detail {
            painter.rect_stroke(nr, round, Stroke::new(1.0, theme::hair_strong()), StrokeKind::Inside);
        }
        if sel {
            painter.rect_stroke(
                nr.expand(1.5),
                CornerRadius::same(r + 2),
                Stroke::new(2.0, theme::accent()),
                StrokeKind::Outside,
            );
        }
        // the resize grip: at every corner, with the pointer over the node (or resizing it)
        if detail && self.framed == Some(Framed::Node(n.id)) {
            let s = z.min(1.0);
            for c in Corner::ALL {
                // (the top ones on the coloured header, in its white)
                let ink = if c.top() {
                    Color32::from_white_alpha(140)
                } else {
                    theme::faint()
                };
                c.ticks(painter, nr, 4.0, [5.0 * s, 9.0 * s], Stroke::new(1.0, ink));
            }
        }
    }

    /// The node's problems, else its notice, under it.
    fn node_messages(&self, k: &Look, problems: Problems, notice: Option<&String>) {
        let Look {
            ref painter,
            z,
            text,
            ref small,
            nr,
            ..
        } = *k;
        if let (Some(ps), true) = (problems, text) {
            let msg: Vec<&str> = ps.iter().map(|(_, m)| m.as_str()).collect();
            let at = nr.left_bottom() + vec2(0.0, 8.0 * z);
            let d = 14.0 * z;
            painter.circle_filled(at + vec2(d / 2.0, d / 2.0), d / 2.0, theme::ERR);
            painter.text(
                at + vec2(d / 2.0, d / 2.0),
                Align2::CENTER_CENTER,
                "!",
                theme::semibold(10.0 * z),
                Color32::WHITE,
            );
            let job = egui::text::LayoutJob::simple(
                msg.join("\n"),
                small.clone(),
                theme::err_text(),
                nr.width() - d - 6.0 * z,
            );
            let galley = crate::steady::layout(painter.ctx(), job, z);
            painter.galley(at + vec2(d + 6.0 * z, 0.0), galley, theme::err_text());
        }
        if let (Some(msg), true) = (notice, text) {
            let at = nr.left_bottom() + vec2(0.0, 8.0 * z);
            let d = 14.0 * z;
            painter.circle_filled(at + vec2(d / 2.0, d / 2.0), d / 2.0, theme::WARN);
            painter.text(
                at + vec2(d / 2.0, d / 2.0),
                Align2::CENTER_CENTER,
                "!",
                theme::semibold(10.0 * z),
                Color32::BLACK,
            );
            let job = egui::text::LayoutJob::simple(msg.clone(), small.clone(), theme::WARN, nr.width() - d - 6.0 * z);
            let galley = crate::steady::layout(painter.ctx(), job, z);
            painter.galley(at + vec2(d + 6.0 * z, 0.0), galley, theme::WARN);
        }
    }
}

/// Where the text a run shows goes on a node (screen): a box right under its rows, 8 px in from its sides and its end.
pub(super) fn shown_rect(nr: Rect, lay: &NodeLayout, z: f32) -> Rect {
    // (right under the socket row, as a prompt's box is under its label: in the rows' bottom margin, 8 from the node's
    // sides and bottom)
    Rect::from_min_size(
        pos2(nr.min.x + 8.0 * z, nr.min.y + (lay.height - lay.picture - 8.0) * z),
        vec2(nr.width() - 16.0 * z, lay.picture * z),
    )
}

/// Where a node's picture is drawn: fitted in the box under its rows (the line for its size left under it), its aspect
/// kept.
pub(super) fn picture_rect(nr: Rect, lay: &NodeLayout, z: f32, p: &super::Picture) -> Rect {
    let size = p.size;
    let pr = Rect::from_min_size(
        pos2(nr.min.x + 8.0 * z, nr.min.y + (lay.height - lay.picture) * z + 4.0 * z),
        vec2(nr.width() - 16.0 * z, (lay.picture - 8.0 - p.caption()) * z),
    );
    let s = (pr.width() / size.x).min(pr.height() / size.y);
    Rect::from_center_size(pr.center(), size * s)
}

/// The width the text in that box wraps at: inside its margins, a scroll bar's room (`bar`) kept, all of it zooming.
pub(super) fn shown_wrap(tr: Rect, z: f32, bar: f32) -> f32 {
    tr.width() - (8.0 + bar) * z
}

/// The room after a seed's label for its mode button (`seed_button`) and its ↺, at zoom 1: their sides and gaps.
pub(super) const SEED_ROOM: f32 = 2.0 * 0.7 * (VALUE_H - 4.0) + 10.0;

/// A value row's label in `font` and `color`, on a node `nw` wide at zoom 1, at zoom `z`: within its share of the row
/// (a prompt's, the row), a long one ending in an ellipsis where it ends at 100 % (`steady`); a seed's (`seed_room`)
/// leaving room after it for its mode button.
#[allow(clippy::too_many_arguments)]
pub(super) fn value_label(
    ctx: &egui::Context,
    label: String,
    font: FontId,
    color: Color32,
    nw: f32,
    z: f32,
    multiline: bool,
    seed_room: bool,
) -> std::sync::Arc<egui::Galley> {
    let label_w = if multiline { nw - 16.0 } else { nw * LABEL_SHARE - 12.0 } - if seed_room { SEED_ROOM } else { 0.0 };
    let mut job = egui::text::LayoutJob::simple_singleline(label, font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: label_w.max(1.0) * z,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    crate::steady::layout(ctx, job, z)
}
