//! Paint mask: a Load image node's picture opened in a window to paint the part to repaint (inpainting). The mask is
//! saved as the picture's alpha (painted pixels transparent), uploaded as a new file the node then names; the file it
//! named before stays as it was.

use super::ask::{self, Answer, Answers};
use egui::{Color32, PointerButton, Pos2, Rect, RichText, TextureHandle, TextureOptions, Vec2, vec2};

use super::App;
use crate::theme;

/// The overlay's colour where the mask is painted (its alpha is the mask's, halved).
const TINT: [u8; 3] = [0x6f, 0xd8, 0xa0];
/// Undo steps kept.
const UNDO: usize = 40;
/// The largest brush, in pixels from its middle.
const MOST_RADIUS: f32 = 500.0;

pub(super) struct MaskEditor {
    /// the tab and the Load image node it paints for, and the file the node names
    tab: u64,
    node: u32,
    file: String,
    w: usize,
    h: usize,
    /// the picture (RGBA; its alpha is replaced by the mask's when saved)
    rgba: Vec<u8>,
    /// a value a pixel: 255 where painted (to repaint), 0 elsewhere
    mask: Vec<u8>,
    picture: TextureHandle,
    overlay: TextureHandle,
    /// the overlay's texture is the mask shrunk by this whole factor (a picture past the GPU's largest texture)
    k: usize,
    /// pixels changed since the overlay was last updated: (x0, y0, x1, y1), exclusive
    dirty: Option<[usize; 4]>,
    /// the brush's radius in pixels, and whether it erases
    radius: f32,
    erase: bool,
    undo: Vec<Vec<u8>>,
    redo: Vec<Vec<u8>>,
    /// asked whether what is painted may be lost
    leaving: bool,
    /// screen points a pixel, and the picture's centre's offset from the view's (none: fit when first drawn)
    zoom: Option<f32>,
    pan: Vec2,
    /// the last point of the stroke being painted, in pixels
    last: Option<Pos2>,
}

impl MaskEditor {
    /// An editor for `rgba` (`w` x `h`), the picture of node `node` (file `file`) in tab `tab`; a picture with alpha
    /// starts with its transparent part painted.
    pub(super) fn new(
        ctx: &egui::Context,
        tab: u64,
        node: u32,
        file: String,
        w: usize,
        h: usize,
        rgba: Vec<u8>,
    ) -> MaskEditor {
        let mask: Vec<u8> = rgba.as_chunks::<4>().0.iter().map(|p| 255 - p[3]).collect();
        let picture = ctx.load_texture(
            "mask editor picture",
            picture_image(ctx, w, h, &rgba),
            TextureOptions::LINEAR,
        );
        let k = w.max(h).div_ceil(ctx.input(|i| i.max_texture_side).max(1)).max(1);
        let overlay = ctx.load_texture("mask editor overlay", overlay_image(w, h, k), TextureOptions::NEAREST);
        let mut m = MaskEditor {
            tab,
            node,
            file,
            w,
            h,
            rgba,
            mask,
            picture,
            overlay,
            k,
            dirty: Some([0, 0, w, h]),
            radius: (w.max(h) as f32 / 40.0).clamp(4.0, 200.0).round(),
            erase: false,
            undo: Vec::new(),
            leaving: false,
            redo: Vec::new(),
            zoom: None,
            pan: Vec2::ZERO,
            last: None,
        };
        m.refresh();
        m
    }

    /// Both textures replaced by `blank` (the graphics card failed: `gpu`); `restore_textures` makes them again.
    pub(super) fn free_textures(&mut self, blank: fn() -> egui::ColorImage) {
        self.picture.set(blank(), TextureOptions::LINEAR);
        self.overlay.set(blank(), TextureOptions::NEAREST);
    }

    /// Both textures made again from the picture and the mask kept here.
    pub(super) fn restore_textures(&mut self, ctx: &egui::Context) {
        let (w, h, k) = (self.w, self.h, self.k);
        self.picture
            .set(picture_image(ctx, w, h, &self.rgba), TextureOptions::LINEAR);
        self.overlay.set(overlay_image(w, h, k), TextureOptions::NEAREST);
        self.dirty = Some([0, 0, w, h]);
        self.refresh();
    }

    /// Whether anything is painted.
    fn any(&self) -> bool {
        self.mask.iter().any(|&v| v != 0)
    }

    /// The overlay brought up to the mask where it changed.
    fn refresh(&mut self) {
        let Some([x0, y0, x1, y1]) = self.dirty.take() else {
            return;
        };
        let k = self.k;
        let (ow, oh) = ((self.w / k).max(1), (self.h / k).max(1));
        let (ox0, oy0) = ((x0 / k).min(ow - 1), (y0 / k).min(oh - 1));
        let (ox1, oy1) = (x1.div_ceil(k).clamp(ox0 + 1, ow), y1.div_ceil(k).clamp(oy0 + 1, oh));
        let mut px = Vec::with_capacity((ox1 - ox0) * (oy1 - oy0));
        for oy in oy0..oy1 {
            for ox in ox0..ox1 {
                let v = self.mask[(oy * k).min(self.h - 1) * self.w + (ox * k).min(self.w - 1)];
                px.push(Color32::from_rgba_unmultiplied(TINT[0], TINT[1], TINT[2], v / 2));
            }
        }
        let img = egui::ColorImage::new([ox1 - ox0, oy1 - oy0], px);
        self.overlay.set_partial([ox0, oy0], img, TextureOptions::NEAREST);
    }

    fn touch(&mut self, x0: usize, y0: usize, x1: usize, y1: usize) {
        self.dirty = Some(match self.dirty {
            Some([a, b, c, d]) => [a.min(x0), b.min(y0), c.max(x1), d.max(y1)],
            None => [x0, y0, x1, y1],
        });
    }

    /// The whole mask set by `f` (Clear, Invert), as one undo step.
    fn set_all(&mut self, f: impl Fn(u8) -> u8) {
        self.remember();
        for v in &mut self.mask {
            *v = f(*v);
        }
        self.touch(0, 0, self.w, self.h);
    }

    /// The mask as it is, for Undo (a new step drops what Redo had).
    fn remember(&mut self) {
        self.undo.push(self.mask.clone());
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn step_back(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(m) = from.pop() {
            to.push(std::mem::replace(&mut self.mask, m));
            self.touch(0, 0, self.w, self.h);
        }
    }

    /// The brush a quarter larger or smaller, by a whole pixel at least.
    fn step_size(&mut self, up: bool) {
        let r = self.radius;
        self.radius = match up {
            true => (r * 1.25).round().max(r + 1.0).min(MOST_RADIUS),
            false => (r / 1.25).round().min(r - 1.0).max(1.0),
        };
    }

    /// The brush pressed at `p` (pixels).
    fn dab(&mut self, p: Pos2) {
        let r = self.radius.max(0.5);
        let v = if self.erase { 0 } else { 255 };
        let x0 = (p.x - r).floor().max(0.0) as usize;
        let y0 = (p.y - r).floor().max(0.0) as usize;
        let x1 = ((p.x + r).ceil().max(0.0) as usize + 1).min(self.w);
        let y1 = ((p.y + r).ceil().max(0.0) as usize + 1).min(self.h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - p.y;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - p.x;
                if dx * dx + dy * dy <= r * r {
                    self.mask[y * self.w + x] = v;
                }
            }
        }
        self.touch(x0, y0, x1, y1);
    }

    /// The brush drawn from `a` to `b` (pixels), dabs a quarter of its radius apart.
    fn stroke(&mut self, a: Pos2, b: Pos2) {
        let n = ((b - a).length() / (self.radius / 4.0).max(0.5)).ceil().max(1.0) as usize;
        for i in 1..=n {
            self.dab(a + (b - a) * (i as f32 / n as f32));
        }
    }

    /// The picture with the mask as its alpha (painted pixels transparent), as a PNG.
    fn png(&self) -> Result<Vec<u8>, String> {
        let mut out = self.rgba.clone();
        for (p, m) in out.as_chunks_mut::<4>().0.iter_mut().zip(&self.mask) {
            p[3] = 255 - m;
        }
        let mut png = Vec::new();
        image::RgbaImage::from_raw(self.w as u32, self.h as u32, out)
            .ok_or("the image's size")?
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(png)
    }
}

/// Whether a node loads an image that a mask can be painted on.
pub(super) fn takes_mask(n: &crate::editor::ENode) -> bool {
    n.kind == "LoadImage" && matches!(n.lits.get("image"), Some(pixelago_protocol::Input::Text(f)) if !f.is_empty())
}

/// What the window asked for.
enum Asked {
    Nothing,
    Save,
    Close,
}

impl App {
    /// Opens Paint mask for the Load image node `node` of this tab: its picture is asked for at full size.
    pub(super) fn paint_mask(&mut self, node: u32) {
        // (the window leaves the app under it usable, so this can be asked for again)
        if self.mask_editor.as_ref().is_some_and(|m| !m.undo.is_empty()) {
            self.set_status(
                "Save the mask you are painting, or cancel it, before painting another.",
                true,
            );
            return;
        }
        let Some(pixelago_protocol::Input::Text(file)) =
            self.tab().graph.node(node).and_then(|n| n.lits.get("image")).cloned()
        else {
            self.set_status("Choose an image for the Load image node first.", true);
            return;
        };
        if file.is_empty() {
            self.set_status("Choose an image for the Load image node first.", true);
            return;
        }
        self.mask_wanted = Some((self.here(), node, file.clone()));
        self.request_full_image("input", &file);
        self.set_status(&format!("Opening {file}…"), false);
    }

    /// The picture Paint mask asked for, if `name` is it: the editor opens on it. Whether it was.
    pub(super) fn mask_picture(&mut self, ctx: &egui::Context, name: &str, img: &image::DynamicImage) -> bool {
        let Some((tab, node, file)) = self.mask_wanted.take_if(|w| w.2 == name) else {
            return false;
        };
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width() as usize, rgba.height() as usize);
        self.mask_editor = Some(MaskEditor::new(ctx, tab, node, file, w, h, rgba.into_raw()));
        self.set_status("Paint where the image is to be repainted.", false);
        true
    }

    /// The Paint mask window, while one is open.
    pub(super) fn mask_window(&mut self, ctx: &egui::Context) {
        let Some(m) = &mut self.mask_editor else { return };
        let screen = ctx.content_rect();
        let mut asked = Asked::Nothing;
        egui::Window::new(format!("Paint mask: {}", m.file.rsplit('/').next().unwrap_or(&m.file)))
            .id(egui::Id::new("paint mask"))
            .collapsible(false)
            .resizable(true)
            .default_size(screen.size() * 0.8)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                asked = toolbar(ui, m);
                ui.add_space(4.0);
                painting(ui, m);
            });
        if m.leaving {
            let answer = egui::Window::new("Close without saving the mask?")
                .id(egui::Id::new("lose the mask"))
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    ui.set_width(ask::WIDTH);
                    ui.label(RichText::new("What you painted will be lost.").color(theme::text_body()));
                    Answers::new("Don't save").deletes().show(ui)
                })
                .and_then(|w| w.inner.flatten());
            m.leaving = answer.is_none();
            asked = match answer {
                Some(Answer::Main) => Asked::Close,
                _ => Asked::Nothing,
            };
        } else if matches!(asked, Asked::Close) && !m.undo.is_empty() {
            m.leaving = true;
            ctx.request_repaint();
            return;
        }
        match asked {
            Asked::Nothing => {}
            Asked::Close => self.mask_editor = None,
            Asked::Save => {
                let Some(m) = self.mask_editor.take() else { return };
                match m.png() {
                    Ok(png) => {
                        let stem = m.file.rsplit('/').next().unwrap_or(&m.file);
                        let stem = stem.rsplit_once('.').map_or(stem, |s| s.0);
                        // (a mask that is painted on is called as it was)
                        let stem = match stem.rsplit_once("-mask") {
                            Some((s, rest)) if rest.is_empty() || rest.starts_with(" copy") => s,
                            _ => stem,
                        };
                        let name = format!("{stem}-mask.png");
                        let mut rgba = m.rgba;
                        for (p, v) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(&m.mask) {
                            p[3] = 255 - v;
                        }
                        self.upload_to(ctx, m.tab, m.node, &name, png, Some(([m.w, m.h], &rgba)));
                    }
                    Err(e) => self.set_status(&format!("Cannot save the mask: {e}"), true),
                }
            }
        }
    }
}

/// The tools: Brush and Eraser, the size, Clear, Invert, Undo and Redo, Cancel and Save.
fn toolbar(ui: &mut egui::Ui, m: &mut MaskEditor) -> Asked {
    let mut asked = Asked::Nothing;
    // (keys, while the window has them: B brush, E eraser, [ and ] the size, Ctrl+Z undo, Ctrl+Shift+Z redo)
    if !ui.ctx().egui_wants_keyboard_input() {
        ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::B) {
                m.erase = false;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::E) {
                m.erase = true;
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::OpenBracket) {
                m.step_size(false);
            }
            if i.consume_key(egui::Modifiers::NONE, egui::Key::CloseBracket) {
                m.step_size(true);
            }
            if i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Z) {
                m.step_back(true);
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z) {
                m.step_back(false);
            }
        });
    }
    ui.horizontal(|ui| {
        crate::theme::choose(ui, &mut m.erase, false, "Brush").on_hover_text("Paint the part to repaint (B)");
        crate::theme::choose(ui, &mut m.erase, true, "Eraser").on_hover_text("Take paint off (E)");
        ui.add_space(8.0);
        ui.label(RichText::new("Size").color(theme::muted()));
        ui.add(
            egui::Slider::new(&mut m.radius, 1.0..=MOST_RADIUS)
                .logarithmic(true)
                .integer(),
        )
        .on_hover_text("The brush's radius in pixels ([ and ])");
        ui.add_space(8.0);
        if ui.button("Clear").on_hover_text("Take all the paint off").clicked() {
            m.set_all(|_| 0);
        }
        if ui
            .button("Invert")
            .on_hover_text("Paint what is not painted, and the reverse")
            .clicked()
        {
            m.set_all(|v| 255 - v);
        }
        if ui
            .add_enabled(!m.undo.is_empty(), egui::Button::new("Undo"))
            .on_hover_text("Ctrl+Z")
            .clicked()
        {
            m.step_back(false);
        }
        if ui
            .add_enabled(!m.redo.is_empty(), egui::Button::new("Redo"))
            .on_hover_text("Ctrl+Shift+Z")
            .clicked()
        {
            m.step_back(true);
        }
        let tip = if m.any() {
            "Save the image with this mask as a new file in the input folder, for this node"
        } else {
            "Save the image with no mask as a new file in the input folder, for this node"
        };
        match Answers::new("Save").tip(tip).holds_tools().inline(ui) {
            Some(Answer::Main) => asked = Asked::Save,
            Some(_) => asked = Asked::Close,
            None => {}
        }
    });
    ui.label(
        RichText::new(
            "Paint where the image is to be repainted. Scroll to zoom; drag with the right or middle button to move.",
        )
        .color(theme::faint()),
    );
    asked
}

/// The picture, the mask over it and the brush: painted with the left button; zoomed by scrolling, moved by dragging
/// with the right or middle one.
fn painting(ui: &mut egui::Ui, m: &mut MaskEditor) {
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    let size = vec2(m.w as f32, m.h as f32);
    let zoom = *m
        .zoom
        .get_or_insert_with(|| (rect.width() / size.x).min(rect.height() / size.y).min(4.0) * 0.95);
    // a pixel's place on the screen, and a screen point's in pixels
    let origin = |zoom: f32, pan: Vec2| rect.center() + pan - size * zoom / 2.0;
    let to_px = |p: Pos2, zoom: f32, pan: Vec2| ((p - origin(zoom, pan)) / zoom).to_pos2();
    // zoom at the pointer
    if let Some(p) = resp.hover_pos() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let f = pinch * (scroll / 400.0).exp();
        if f != 1.0 {
            let at = to_px(p, zoom, m.pan);
            let z = (zoom * f).clamp(0.02, 64.0);
            // keep the pixel under the pointer where it is
            m.pan = p - rect.center() + size * z / 2.0 - at.to_vec2() * z;
            m.zoom = Some(z);
        }
    }
    let zoom = m.zoom.unwrap_or(zoom);
    if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) {
        m.pan += resp.drag_delta();
    }
    // paint
    // (a stroke starts where the button went down: a drag is only told once the pointer has moved from there)
    if resp.drag_started_by(PointerButton::Primary) || resp.clicked_by(PointerButton::Primary) {
        m.remember();
        if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
            let px = to_px(p, zoom, m.pan);
            m.dab(px);
            m.last = Some(px);
        }
    }
    if resp.dragged_by(PointerButton::Primary)
        && let (Some(p), Some(last)) = (resp.interact_pointer_pos(), m.last)
    {
        let px = to_px(p, zoom, m.pan);
        m.stroke(last, px);
        m.last = Some(px);
    }
    if resp.drag_stopped() || resp.clicked() {
        m.last = None;
    }
    m.refresh();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme::canvas());
    let shown = Rect::from_min_size(origin(zoom, m.pan), size * zoom);
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    p.image(m.picture.id(), shown, uv, Color32::WHITE);
    p.image(m.overlay.id(), shown, uv, Color32::WHITE);
    p.rect_stroke(shown, 0.0, (1.0, theme::hair()), egui::StrokeKind::Outside);
    // the brush
    if let Some(at) = resp.hover_pos() {
        let r = m.radius * zoom;
        p.circle_stroke(at, r, (1.5, Color32::BLACK));
        p.circle_stroke(at, r, (1.0, Color32::WHITE));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
}

/// The picture's texture: `rgba` (`w` x `h`) made opaque, shrunk to the GPU's largest texture if past it.
fn picture_image(ctx: &egui::Context, w: usize, h: usize, rgba: &[u8]) -> egui::ColorImage {
    let opaque: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2], 255])
        .collect();
    super::texture_image(ctx, [w, h], &opaque)
}

/// The overlay's texture, clear: the picture's size shrunk by `k`.
fn overlay_image(w: usize, h: usize, k: usize) -> egui::ColorImage {
    let (ow, oh) = ((w / k).max(1), (h / k).max(1));
    egui::ColorImage::new([ow, oh], vec![Color32::TRANSPARENT; ow * oh])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_node_that_names_an_image_takes_a_mask() {
        let mut n = crate::editor::ENode {
            kind: "LoadImage".into(),
            ..Default::default()
        };
        assert!(!takes_mask(&n));
        n.lits
            .insert("image".into(), pixelago_protocol::Input::Text("a.png".into()));
        assert!(takes_mask(&n));
        n.kind = "LoadVideo".into();
        assert!(!takes_mask(&n));
    }

    #[test]
    fn the_size_keys_go_through_every_small_size() {
        let mut m = MaskEditor::new(&egui::Context::default(), 1, 1, "a.png".into(), 8, 8, vec![255; 256]);
        m.radius = 1.0;
        let mut sizes = vec![];
        for _ in 0..5 {
            m.step_size(true);
            sizes.push(m.radius);
        }
        assert_eq!(sizes, [2.0, 3.0, 4.0, 5.0, 6.0]);
        for _ in 0..9 {
            m.step_size(false);
        }
        assert_eq!(m.radius, 1.0);
        m.radius = 490.0;
        m.step_size(true);
        assert_eq!(m.radius, MOST_RADIUS);
    }
}
