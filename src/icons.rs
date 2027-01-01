//! Icons, painted with the painter (the bundled fonts have none of these): the left sidebar's tabs and the right sidebar's.
//! Each is drawn in a 16 x 16 box about its centre and scaled to the size asked for, its strokes about 1.5 px.

use egui::{Color32, Pos2, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    /// two nodes joined by a wire
    Nodes,
    /// an isometric cube
    Models,
    /// a page with a folded corner
    Workflows,
    /// a layout: a picture over two lines, and a card behind it
    /// three sliders
    Properties,
    /// a framed picture: a mountain and a sun
    Image,
    /// a list, its first row playing
    Queue,
    /// a pair of braces
    Json,
    /// a bin with a lid
    Trash,
    /// an i in a circle
    Info,
    /// two corners pointing in
    Collapse,
    /// an arrow arching over a bar
    Bypass,
    /// two arrows pointing out, to the top right and the bottom left (open larger)
    Expand,
    /// two sheets, one over the other (copy)
    Copy,
    /// a die showing five (new picks)
    Dice,
    /// three dots, down
    More,
    /// a dashed frame
    Group,
    /// three bars lined up on the left
    Align,
    /// a pencil
    Rename,
    /// a paintbrush, its bristles at the lower left (paint a mask)
    Brush,
    /// a frame's corners closing in on a box
    Fit,
    /// a closed padlock
    Lock,
    /// an arrow coming round in a circle, back to where it began (reset)
    Reset,
    /// a circle struck through
    Mute,
    /// a dashed frame round two small boxes
    SelectNodes,
    /// a speech bubble with three dots
    Assistant,
    /// an x between two parentheses: a variable
    Variables,
    /// a door frame, an arrow going in through its opening
    Inputs,
    /// a door frame, an arrow coming out through its opening
    Outputs,
    /// an eye, open (show what is hidden)
    Eye,
    /// an eye crossed out (hide it again)
    EyeShut,
    /// a tray, an arrow rising out of it (send files up to the engine)
    Upload,
    /// a tray, an arrow coming down into it (have the engine fetch a file)
    Fetch,
    /// a folder with a plus at its lower right
    NewFolder,
    /// three rows, each a dot and a line (a list)
    List,
    /// four squares (a grid of tiles)
    Grid,
    /// an x (clear a field)
    Clear,
    /// a triangle pointing right
    Play,
    /// two upright bars
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Pause,
    /// a loudspeaker, waves coming from it
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Loud,
    /// a loudspeaker and an x
    Silent,
}

/// The mark on a video's first frame: a white triangle on a dark disc of radius `r`.
pub fn play_mark(p: &egui::Painter, c: Pos2, r: f32) {
    p.circle(
        c,
        r,
        Color32::from_black_alpha(150),
        Stroke::new((r / 12.0).max(0.5), Color32::from_white_alpha(200)),
    );
    let t = [vec2(-0.3, -0.48), vec2(0.52, 0.0), vec2(-0.3, 0.48)].map(|v| c + v * r);
    p.add(Shape::convex_polygon(t.to_vec(), Color32::WHITE, Stroke::NONE));
}

/// Paints `icon` centred on `at`, `size` px across (16 is the size it is drawn at).
pub fn paint(p: &egui::Painter, at: Pos2, icon: Icon, color: Color32, size: f32) {
    // drawn about (0, 0) in a 16 px box, then scaled to `size` and moved to `c`; the stroke stays about 1.5 px
    let scale = size / 16.0;
    let s = Stroke::new(1.5 / scale, color);
    let c = Pos2::ZERO;
    let mut out: Vec<Shape> = Vec::new();
    match icon {
        Icon::Nodes => {
            let a = egui::Rect::from_center_size(c + vec2(-4.5, -4.0), vec2(7.0, 6.0));
            let b = egui::Rect::from_center_size(c + vec2(4.5, 4.0), vec2(7.0, 6.0));
            out.push(Shape::rect_stroke(a, 1.5, s, egui::StrokeKind::Middle));
            out.push(Shape::rect_stroke(b, 1.5, s, egui::StrokeKind::Middle));
            let from = a.right_center();
            let to = b.left_center();
            let wire = egui::epaint::CubicBezierShape::from_points_stroke(
                [from, from + vec2(3.0, 0.0), to - vec2(3.0, 0.0), to],
                false,
                Color32::TRANSPARENT,
                s,
            );
            out.push(wire.into());
        }
        Icon::Models => {
            // an isometric cube: its outline and the three edges meeting at the front corner
            let (w, h) = (7.0, 4.0);
            let top = c + vec2(0.0, -8.0);
            let pts = [
                top,
                c + vec2(w, -h),
                c + vec2(w, h),
                c + vec2(0.0, 8.0),
                c + vec2(-w, h),
                c + vec2(-w, -h),
            ];
            out.push(egui::Shape::closed_line(pts.to_vec(), s));
            out.push(Shape::line_segment([c, c + vec2(0.0, 8.0)], s));
            out.push(Shape::line_segment([c, c + vec2(w, -h)], s));
            out.push(Shape::line_segment([c, c + vec2(-w, -h)], s));
        }
        Icon::Workflows => {
            let (l, r, t, b) = (c.x - 6.0, c.x + 6.0, c.y - 8.0, c.y + 8.0);
            let fold = 4.0;
            let pts = vec![pos2(l, t), pos2(r - fold, t), pos2(r, t + fold), pos2(r, b), pos2(l, b)];
            out.push(egui::Shape::closed_line(pts, s));
            out.push(Shape::line_segment([pos2(r - fold, t), pos2(r - fold, t + fold)], s));
            out.push(Shape::line_segment([pos2(r - fold, t + fold), pos2(r, t + fold)], s));
            out.push(Shape::line_segment([pos2(l + 3.0, c.y), pos2(r - 3.0, c.y)], s));
            out.push(Shape::line_segment(
                [pos2(l + 3.0, c.y + 3.5), pos2(r - 3.0, c.y + 3.5)],
                s,
            ));
        }
        Icon::Properties => {
            // three sliders, each knob a ring over its track
            for (dy, kx) in [(-5.0, -3.5), (0.0, 3.5), (5.0, -1.0)] {
                out.push(Shape::line_segment([c + vec2(-7.0, dy), c + vec2(7.0, dy)], s));
                out.push(Shape::circle_filled(c + vec2(kx, dy), 1.9, crate::theme::panel()));
                out.push(Shape::circle_stroke(c + vec2(kx, dy), 1.9, s));
            }
        }
        Icon::Brush => {
            let line = |at: &[(f32, f32)]| at.iter().map(|(x, y)| c + vec2(*x, *y)).collect::<Vec<_>>();
            out.push(Shape::closed_line(
                line(&[(5.0, -7.2), (7.2, -5.0), (0.8, 1.8), (-1.8, -0.8)]),
                s,
            ));
            let bristles = [
                (-1.8, -0.8),
                (-4.6, 0.6),
                (-5.4, 3.6),
                (-7.2, 6.4),
                (-2.6, 5.8),
                (0.0, 4.6),
                (0.8, 1.8),
            ];
            out.push(Shape::line(line(&bristles), s));
        }
        Icon::Image => {
            let r = egui::Rect::from_center_size(c, vec2(15.0, 12.0));
            out.push(Shape::rect_stroke(r, 2.0, s, egui::StrokeKind::Middle));
            let base = r.bottom() - 2.5;
            out.push(egui::Shape::line(
                vec![
                    pos2(r.left() + 2.0, base),
                    pos2(c.x - 2.0, c.y - 0.5),
                    pos2(c.x + 1.0, base - 2.5),
                    pos2(c.x + 3.0, base - 4.0),
                    pos2(r.right() - 2.0, base),
                ],
                s,
            ));
            out.push(Shape::circle_stroke(pos2(c.x + 3.5, r.top() + 3.5), 1.3, s));
        }
        Icon::Queue => {
            // a small play mark before the first row, a dot before the others
            let x0 = c.x - 7.0;
            out.push(egui::Shape::convex_polygon(
                vec![pos2(x0, c.y - 7.0), pos2(x0 + 3.5, c.y - 5.0), pos2(x0, c.y - 3.0)],
                color,
                Stroke::NONE,
            ));
            out.push(Shape::circle_filled(pos2(x0 + 1.5, c.y), 1.2, color));
            out.push(Shape::circle_filled(pos2(x0 + 1.5, c.y + 5.0), 1.2, color));
            for dy in [-5.0, 0.0, 5.0] {
                out.push(Shape::line_segment(
                    [pos2(c.x - 1.5, c.y + dy), pos2(c.x + 7.0, c.y + dy)],
                    s,
                ));
            }
        }
        Icon::Inputs | Icon::Outputs => {
            // a door: a frame open on one side, an arrow passing through the opening (into it, or out of it)
            let input = icon == Icon::Inputs;
            // (the frame's open side, and the far one; corners cut by 1.5 to soften them)
            let (open, far) = if input { (-1.5, 6.5) } else { (1.5, -6.5) };
            let d = if input { 1.5 } else { -1.5 };
            out.push(Shape::line(
                vec![
                    c + vec2(open, -2.6),
                    c + vec2(open, -5.0),
                    c + vec2(open + d, -6.5),
                    c + vec2(far - d, -6.5),
                    c + vec2(far, -5.0),
                    c + vec2(far, 5.0),
                    c + vec2(far - d, 6.5),
                    c + vec2(open + d, 6.5),
                    c + vec2(open, 5.0),
                    c + vec2(open, 2.6),
                ],
                s,
            ));
            // the arrow points right: from outside into the frame, or from inside out of it
            let (tail, tip) = if input { (-7.5, 3.0) } else { (-2.5, 7.5) };
            out.push(Shape::line_segment([c + vec2(tail, 0.0), c + vec2(tip, 0.0)], s));
            out.push(Shape::line(
                vec![c + vec2(tip - 3.0, -3.0), c + vec2(tip, 0.0), c + vec2(tip - 3.0, 3.0)],
                s,
            ));
        }
        Icon::Trash => {
            out.push(Shape::line_segment([c + vec2(-6.5, -4.5), c + vec2(6.5, -4.5)], s));
            out.push(Shape::line(
                vec![
                    c + vec2(-2.5, -4.5),
                    c + vec2(-2.5, -6.5),
                    c + vec2(2.5, -6.5),
                    c + vec2(2.5, -4.5),
                ],
                s,
            ));
            out.push(Shape::line(
                vec![
                    c + vec2(-5.0, -4.5),
                    c + vec2(-4.0, 6.5),
                    c + vec2(4.0, 6.5),
                    c + vec2(5.0, -4.5),
                ],
                s,
            ));
            out.push(Shape::line_segment([c + vec2(-1.5, -1.5), c + vec2(-1.5, 3.5)], s));
            out.push(Shape::line_segment([c + vec2(1.5, -1.5), c + vec2(1.5, 3.5)], s));
        }
        Icon::Info => {
            out.push(Shape::circle_stroke(c, 7.0, s));
            out.push(Shape::line_segment([c + vec2(0.0, -0.5), c + vec2(0.0, 4.0)], s));
            out.push(Shape::circle_filled(c + vec2(0.0, -3.5), 1.0, color));
        }
        Icon::Collapse => {
            // two corners, top-left and bottom-right, pointing at the middle
            out.push(Shape::line(
                vec![c + vec2(-6.5, -1.5), c + vec2(-1.5, -1.5), c + vec2(-1.5, -6.5)],
                s,
            ));
            out.push(Shape::line_segment([c + vec2(-1.5, -1.5), c + vec2(-6.5, -6.5)], s));
            out.push(Shape::line(
                vec![c + vec2(6.5, 1.5), c + vec2(1.5, 1.5), c + vec2(1.5, 6.5)],
                s,
            ));
            out.push(Shape::line_segment([c + vec2(1.5, 1.5), c + vec2(6.5, 6.5)], s));
        }
        Icon::Play => {
            let t = [vec2(-4.0, -6.0), vec2(6.0, 0.0), vec2(-4.0, 6.0)].map(|v| c + v);
            out.push(Shape::closed_line(t.to_vec(), s));
        }
        Icon::Pause => {
            for x in [-3.0, 3.0] {
                out.push(Shape::line_segment([c + vec2(x, -5.5), c + vec2(x, 5.5)], s));
            }
        }
        Icon::Loud | Icon::Silent => {
            let body = [
                (-6.5, -2.5),
                (-4.0, -2.5),
                (-0.5, -5.5),
                (-0.5, 5.5),
                (-4.0, 2.5),
                (-6.5, 2.5),
            ];
            out.push(Shape::closed_line(body.map(|(x, y)| c + vec2(x, y)).to_vec(), s));
            if icon == Icon::Silent {
                out.push(Shape::line_segment([c + vec2(2.5, -2.0), c + vec2(6.5, 2.0)], s));
                out.push(Shape::line_segment([c + vec2(2.5, 2.0), c + vec2(6.5, -2.0)], s));
            } else {
                for r in [3.0, 6.0f32] {
                    let arc = (-3..=3).map(|k| c + vec2(0.5, 0.0) + r * egui::Vec2::angled(k as f32 * 0.28));
                    out.push(Shape::line(arc.collect(), s));
                }
            }
        }
        Icon::Expand => {
            // a diagonal, each end an arrowhead in a corner: top right and bottom left
            out.push(Shape::line_segment([c + vec2(-6.0, 6.0), c + vec2(6.0, -6.0)], s));
            out.push(Shape::line(
                vec![c + vec2(0.5, -6.0), c + vec2(6.0, -6.0), c + vec2(6.0, -0.5)],
                s,
            ));
            out.push(Shape::line(
                vec![c + vec2(-0.5, 6.0), c + vec2(-6.0, 6.0), c + vec2(-6.0, 0.5)],
                s,
            ));
        }
        Icon::Copy => {
            // the sheet in front, down and to the right; of the one behind, only what shows above and left of it
            let front = egui::Rect::from_min_max(c + vec2(-2.5, -2.5), c + vec2(6.5, 6.5));
            out.push(Shape::rect_stroke(front, 1.5, s, egui::StrokeKind::Middle));
            out.push(Shape::line(
                vec![
                    c + vec2(-6.5, 2.5),
                    c + vec2(-6.5, -5.0),
                    c + vec2(-5.0, -6.5),
                    c + vec2(2.5, -6.5),
                ],
                s,
            ));
        }
        Icon::Dice => {
            // a rounded square, five pips: one in each corner, one in the middle
            let r = egui::Rect::from_center_size(c, vec2(13.0, 13.0));
            out.push(Shape::rect_stroke(r, 2.5, s, egui::StrokeKind::Middle));
            for d in [
                vec2(-3.2, -3.2),
                vec2(3.2, -3.2),
                vec2(0.0, 0.0),
                vec2(-3.2, 3.2),
                vec2(3.2, 3.2),
            ] {
                out.push(Shape::circle_filled(c + d, 1.1, s.color));
            }
        }
        Icon::Bypass => {
            // an arrow arching over a bar
            out.push(Shape::line_segment([c + vec2(0.0, -1.0), c + vec2(0.0, 6.5)], s));
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 - i as f32 / 12.0);
                    c + vec2(6.0 * a.cos(), 2.0 - 6.0 * a.sin())
                })
                .collect();
            out.push(Shape::line(pts, s));
            out.push(Shape::line(
                vec![c + vec2(3.5, 0.0), c + vec2(6.0, 2.5), c + vec2(8.0, -0.5)],
                s,
            ));
        }
        Icon::More => {
            for dy in [-5.0, 0.0, 5.0] {
                out.push(Shape::circle_filled(c + vec2(0.0, dy), 1.5, color));
            }
        }
        Icon::Group => {
            let r = egui::Rect::from_center_size(c, vec2(14.0, 12.0));
            for (a, b) in [
                (r.left_top(), r.right_top()),
                (r.right_top(), r.right_bottom()),
                (r.right_bottom(), r.left_bottom()),
                (r.left_bottom(), r.left_top()),
            ] {
                out.extend(Shape::dashed_line(&[a, b], s, 2.5, 2.0));
            }
        }
        Icon::Align => {
            out.push(Shape::line_segment([c + vec2(-7.0, -7.0), c + vec2(-7.0, 7.0)], s));
            for (dy, w) in [(-4.0, 10.0), (0.0, 6.0), (4.0, 12.0)] {
                out.push(Shape::line_segment([c + vec2(-4.0, dy), c + vec2(-4.0 + w, dy)], s));
            }
        }
        Icon::Rename => {
            // a pencil leaning right: its body, a band near the end, the tip
            let (a, b) = (c + vec2(-3.5, 3.5), c + vec2(5.0, -5.0));
            let d = (b - a).normalized();
            let n = vec2(-d.y, d.x) * 2.0;
            out.push(Shape::closed_line(vec![a + n, b + n, b - n, a - n], s));
            let band = b - d * 3.0;
            out.push(Shape::line_segment([band + n, band - n], s));
            out.push(Shape::line(vec![a + n, a - d * 4.0, a - n], s));
        }
        Icon::Fit => {
            // four corners round a small box
            out.push(Shape::rect_stroke(
                egui::Rect::from_center_size(c, vec2(6.0, 5.0)),
                1.0,
                s,
                egui::StrokeKind::Middle,
            ));
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let k = c + vec2(7.0 * sx, 6.5 * sy);
                out.push(Shape::line(
                    vec![k - vec2(0.0, 3.5 * sy), k, k - vec2(3.5 * sx, 0.0)],
                    s,
                ));
            }
        }
        Icon::Reset => {
            // three quarters and more of a circle, anticlockwise from the top right, its head at the top
            let r = 5.5;
            let (a0, a1) = (-0.25 * std::f32::consts::PI, 1.45 * std::f32::consts::PI);
            let at = |a: f32| c + vec2(r * a.cos(), -r * a.sin());
            let pts: Vec<Pos2> = (0..=24).map(|i| at(a0 + (a1 - a0) * i as f32 / 24.0)).collect();
            out.push(Shape::line(pts, s));
            // the head, pointing on round the circle
            let tip = at(a0);
            out.push(Shape::line(vec![tip + vec2(-3.5, -0.5), tip, tip + vec2(0.5, -3.5)], s));
        }
        Icon::Lock => {
            out.push(Shape::rect_stroke(
                egui::Rect::from_min_max(c + vec2(-5.5, -1.5), c + vec2(5.5, 7.0)),
                1.5,
                s,
                egui::StrokeKind::Middle,
            ));
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
                    c + vec2(3.5 * a.cos(), -4.5 + 3.5 * a.sin())
                })
                .collect();
            let mut arc = vec![c + vec2(-3.5, -1.5)];
            arc.extend(pts);
            arc.push(c + vec2(3.5, -1.5));
            out.push(Shape::line(arc, s));
            out.push(Shape::circle_filled(c + vec2(0.0, 2.5), 1.1, color));
        }
        Icon::Eye | Icon::EyeShut => {
            // an almond, its upper and lower lids each an arc, and the pupil a ring in it
            let lid = |up: f32| -> Vec<Pos2> {
                (0..=16)
                    .map(|i| {
                        let t = i as f32 / 16.0;
                        let x = -7.5 + 15.0 * t;
                        c + vec2(x, up * 5.0 * (std::f32::consts::PI * t).sin())
                    })
                    .collect()
            };
            out.push(Shape::line(lid(-1.0), s));
            out.push(Shape::line(lid(1.0), s));
            out.push(Shape::circle_stroke(c, 2.2, s));
            if icon == Icon::EyeShut {
                out.push(Shape::line_segment([c + vec2(-6.0, 6.0), c + vec2(6.0, -6.0)], s));
            }
        }
        Icon::Mute => {
            out.push(Shape::circle_stroke(c, 6.5, s));
            out.push(Shape::line_segment([c + vec2(-4.6, 4.6), c + vec2(4.6, -4.6)], s));
        }
        Icon::Assistant => {
            // a rounded bubble, its tail at the lower left, three dots in it
            let r = egui::Rect::from_center_size(c + vec2(0.0, -1.5), vec2(15.0, 11.0));
            out.push(Shape::rect_stroke(r, 3.0, s, egui::StrokeKind::Middle));
            out.push(Shape::line(
                vec![
                    pos2(r.left() + 3.0, r.bottom()),
                    pos2(r.left() + 2.0, r.bottom() + 4.0),
                    pos2(r.left() + 7.0, r.bottom()),
                ],
                s,
            ));
            for dx in [-4.0, 0.0, 4.0] {
                out.push(Shape::circle_filled(r.center() + vec2(dx, 0.0), 1.1, color));
            }
        }
        Icon::Variables => {
            // ( x ): the parentheses as arcs, the x slanted like a written variable
            for side in [-1.0f32, 1.0] {
                let pts: Vec<Pos2> = (0..=10)
                    .map(|i| {
                        let a = (i as f32 / 10.0 - 0.5) * 1.9;
                        c + vec2(side * (3.0 + 4.0 * a.cos()), 6.5 * a.sin() / 0.95f32.sin())
                    })
                    .collect();
                out.push(Shape::line(pts, s));
            }
            out.push(Shape::line_segment([c + vec2(-2.6, -3.0), c + vec2(2.6, 3.0)], s));
            out.push(Shape::line_segment([c + vec2(2.9, -3.0), c + vec2(-2.9, 3.0)], s));
        }
        Icon::SelectNodes => {
            let r = egui::Rect::from_center_size(c, vec2(15.0, 13.0));
            for (a, b) in [
                (r.left_top(), r.right_top()),
                (r.right_top(), r.right_bottom()),
                (r.right_bottom(), r.left_bottom()),
                (r.left_bottom(), r.left_top()),
            ] {
                out.extend(Shape::dashed_line(&[a, b], s, 2.0, 2.0));
            }
            out.push(Shape::rect_filled(
                egui::Rect::from_center_size(c + vec2(-2.5, -1.8), vec2(4.5, 3.5)),
                0.8,
                color,
            ));
            out.push(Shape::rect_filled(
                egui::Rect::from_center_size(c + vec2(2.5, 2.0), vec2(4.5, 3.5)),
                0.8,
                color,
            ));
        }
        Icon::Json => {
            // { } : each brace a column, its ends turned inward and a point outward at its middle
            for side in [-1.0f32, 1.0] {
                let x = c.x + side * 4.0;
                let pts = vec![
                    pos2(x - side * 2.0, c.y - 7.0),
                    pos2(x, c.y - 6.0),
                    pos2(x, c.y - 1.5),
                    pos2(x + side * 2.0, c.y),
                    pos2(x, c.y + 1.5),
                    pos2(x, c.y + 6.0),
                    pos2(x - side * 2.0, c.y + 7.0),
                ];
                out.push(egui::Shape::line(pts, s));
            }
        }
        Icon::Upload | Icon::Fetch => {
            // a tray open at the top, and an arrow through it: up out of it, or down into it
            out.push(Shape::line(
                vec![
                    c + vec2(-7.0, 2.0),
                    c + vec2(-7.0, 7.0),
                    c + vec2(7.0, 7.0),
                    c + vec2(7.0, 2.0),
                ],
                s,
            ));
            out.push(Shape::line_segment([c + vec2(0.0, -7.5), c + vec2(0.0, 3.5)], s));
            let (y, dy) = if icon == Icon::Upload { (-7.5, 3.5) } else { (3.5, -3.5) };
            out.push(Shape::line(
                vec![c + vec2(-3.5, y + dy), c + vec2(0.0, y), c + vec2(3.5, y + dy)],
                s,
            ));
        }
        Icon::NewFolder => {
            // a folder, its tab at the top left, its lower right corner left open for the plus
            out.push(Shape::line(
                vec![
                    c + vec2(1.5, 6.0),
                    c + vec2(-7.5, 6.0),
                    c + vec2(-7.5, -6.0),
                    c + vec2(-2.5, -6.0),
                    c + vec2(-0.5, -4.0),
                    c + vec2(7.5, -4.0),
                    c + vec2(7.5, 0.5),
                ],
                s,
            ));
            out.push(Shape::line_segment([c + vec2(5.0, 2.0), c + vec2(5.0, 8.0)], s));
            out.push(Shape::line_segment([c + vec2(2.0, 5.0), c + vec2(8.0, 5.0)], s));
        }
        Icon::List => {
            for dy in [-5.0, 0.0, 5.0] {
                out.push(Shape::circle_filled(c + vec2(-6.0, dy), 1.4, color));
                out.push(Shape::line_segment([c + vec2(-2.5, dy), c + vec2(7.5, dy)], s));
            }
        }
        Icon::Grid => {
            for (dx, dy) in [(-3.75, -3.75), (3.75, -3.75), (-3.75, 3.75), (3.75, 3.75)] {
                let r = egui::Rect::from_center_size(c + vec2(dx, dy), vec2(5.5, 5.5));
                out.push(Shape::rect_stroke(r, 1.0, s, egui::StrokeKind::Middle));
            }
        }
        Icon::Clear => {
            out.push(Shape::line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s));
            out.push(Shape::line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s));
        }
    }
    let t = egui::emath::TSTransform::new(at.to_vec2(), scale);
    for mut sh in out {
        sh.transform(t);
        p.add(sh);
    }
}
