//! The image viewer: a picture at full size over the whole window. Opened from a node's picture (its View button, or a
//! double-click), the Image tab, and the Inputs and Outputs browsers. It fits the window at first; scrolling zooms at
//! the pointer, a drag moves it, a double-click goes between fitted and 100 % (an image's pixel a screen's); the
//! arrow keys go through the recent runs' images. A Compare images node's two are shown together, one over the other,
//! with a line between them to drag; they zoom and move as one. Esc, or a click beside the picture, closes it. In the
//! browser a video plays in it (`super::player`), fitted, with Space to stop and start it.

use std::sync::Arc;

use egui::emath::GuiRounding as _;
use egui::{Color32, Key, Modifiers, Pos2, Rect, RichText, Sense, TextureHandle, TextureOptions, Vec2, pos2, vec2};

use super::App;
use crate::icons::Icon;
use crate::theme;

/// The bar at the top: the picture's name and size, and the buttons.
const BAR: f32 = 44.0;
/// The room kept round a fitted picture.
const MARGIN: f32 = 16.0;
/// The zoom's ends, in screen pixels an image's pixel.
const ZOOM: std::ops::RangeInclusive<f32> = 0.02..=32.0;

/// A picture decoded: its pixels, and the texture it is drawn from.
struct Pic {
    size: [usize; 2],
    rgba: Vec<u8>,
    /// whether anything shows through it
    clear: bool,
    tex: Option<(How, TextureHandle)>,
}

/// How a texture was made from the picture: shrunk by this whole factor, and whether its pixels show as squares.
type How = (usize, bool);

pub(super) struct Viewer {
    /// what is shown, or on its way: "output/<name>", "input/<name>", or the path a run saved it at
    pub(super) path: String,
    /// its file, once here
    bytes: Option<Arc<Vec<u8>>>,
    /// the picture (the one before it, while the next is on its way)
    pic: Option<Pic>,
    /// a video, in the place of the picture
    pub(super) video: Option<Clip>,
    /// the other of two compared
    other: Option<Other>,
    /// screen pixels an image's pixel (none: fitted), and the picture's centre's offset from the view's
    zoom: Option<f32>,
    pan: Vec2,
    /// the status line as it was when the viewer opened (it covers it: what is said since shows here)
    status: String,
}

/// The smaller of two compared pictures (the larger is `pic`, whose pixels the zoom counts): whether it is A, shown
/// left of the line, and where the line is, as a part of the width of what is seen of them.
struct Other {
    pic: Pic,
    is_a: bool,
    split: f32,
}

/// Where a video in the viewer is.
pub(super) enum Clip {
    /// on its way: the part of it here, 0 to 1
    Loading(f32),
    /// here, in this file: about to play
    #[cfg(not(target_arch = "wasm32"))]
    Here(std::path::PathBuf),
    Playing(super::player::Playing),
    Failed(String),
}

/// What was asked for.
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    Close,
    Download,
    Newer,
    Older,
}

/// What fits `size` in `view`, in screen pixels an image's pixel: never larger than it is.
fn fitted(size: Vec2, view: Vec2, ppp: f32) -> f32 {
    ((view.x / size.x).min(view.y / size.y) * ppp).min(1.0)
}

/// How to make the texture for a picture (its longest side `side`) shown at `zoom`: shrunk by the power of two that
/// leaves it at least as large as it shows (the card's own filter skips pixels past a half), and to what a texture
/// can be; from 200 % its pixels are squares, so detail is seen as it is.
fn how(zoom: f32, side: usize, max: usize) -> How {
    let mut k = 1;
    while (k * 2) as f32 * zoom <= 1.0 {
        k *= 2;
    }
    (k.max(side.div_ceil(max.max(1))), zoom >= 2.0)
}

/// The pan kept where the picture (`shown` large) still fills the view, or is centred where it is the smaller.
fn held(pan: Vec2, shown: Vec2, view: Vec2) -> Vec2 {
    let m = ((shown - view) / 2.0).max(Vec2::ZERO);
    pan.clamp(-m, m)
}

/// Where the picture at `path` is among `names` (the output folder's, newest first).
fn place(path: &str, names: &[String]) -> Option<usize> {
    let path = path.replace('\\', "/");
    names
        .iter()
        .position(|n| path.strip_suffix(n.as_str()).is_some_and(|p| p.ends_with('/')))
}

/// A path's last part, whichever way its slashes lean.
fn name_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl Pic {
    fn read(bytes: &[u8]) -> Option<Pic> {
        let rgba = crate::picture::decode(bytes)?.to_rgba8();
        Some(Pic {
            size: [rgba.width() as usize, rgba.height() as usize],
            clear: rgba.pixels().any(|p| p.0[3] < 255),
            rgba: rgba.into_raw(),
            tex: None,
        })
    }

    fn size(&self) -> Vec2 {
        vec2(self.size[0] as f32, self.size[1] as f32)
    }

    /// Draws it in `at`, with the texture that suits its size there; `smooth`: never with its pixels as squares.
    fn paint(&mut self, p: &egui::Painter, at: Rect, smooth: bool) {
        let ctx = p.ctx();
        let zoom = at.width() * ctx.pixels_per_point() / self.size[0].max(1) as f32;
        let side = self.size[0].max(self.size[1]);
        let (shrunk, squares) = how(zoom, side, ctx.input(|i| i.max_texture_side));
        let how = (shrunk, squares && !smooth);
        if self.tex.as_ref().is_none_or(|(h, _)| *h != how) {
            let (size, rgba) = super::shrink(self.size, &self.rgba, how.0);
            let options = if how.1 {
                TextureOptions::NEAREST
            } else {
                TextureOptions::LINEAR
            };
            let img = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
            self.tex = Some((how, ctx.load_texture("image viewer", img, options)));
        }
        if let Some((_, tex)) = &self.tex {
            // (its squares only where it is in view, however large it is, on whole screen pixels, so that they end
            // where the picture does)
            let at = at.round_to_pixels(ctx.pixels_per_point());
            if self.clear {
                super::right_sidebar::checkerboard(p, at.intersect(p.clip_rect()));
            }
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            p.image(tex.id(), at, uv, Color32::WHITE);
        }
    }
}

impl Viewer {
    /// Nothing shown: what comes is not a picture.
    pub(super) fn clear(&mut self) {
        (self.pic, self.other, self.bytes) = (None, None, None);
        (self.zoom, self.pan) = (None, Vec2::ZERO);
    }

    /// Shows one picture.
    fn set(&mut self, bytes: Arc<Vec<u8>>) -> bool {
        let Some(pic) = Pic::read(&bytes) else {
            return false;
        };
        (self.pic, self.other) = (Some(pic), None);
        self.bytes = Some(bytes);
        (self.zoom, self.pan) = (None, Vec2::ZERO);
        true
    }

    /// Shows two pictures compared.
    fn set_both(&mut self, a: &[u8], b: &[u8]) -> bool {
        let (Some(a), Some(b)) = (Pic::read(a), Pic::read(b)) else {
            return false;
        };
        let is_a = a.size[0] * a.size[1] < b.size[0] * b.size[1];
        let (small, large) = if is_a { (a, b) } else { (b, a) };
        self.pic = Some(large);
        self.other = Some(Other {
            pic: small,
            is_a,
            split: 0.5,
        });
        (self.zoom, self.pan) = (None, Vec2::ZERO);
        true
    }

    /// The picture's place in the window, after what the pointer did to it (`resp`: the whole window's).
    fn moved(&mut self, ui: &egui::Ui, resp: &egui::Response, view: Rect) -> Option<Rect> {
        let ppp = ui.ctx().pixels_per_point();
        let size = self.pic.as_ref()?.size();
        let fit = fitted(size, view.size(), ppp);
        let mut z = self.zoom.unwrap_or(fit);
        // to zoom `to`, the pixel under `p` kept where it is
        let go = |z: &mut f32, pan: &mut Vec2, to: f32, p: Pos2| {
            let to = to.clamp((*ZOOM.start()).min(fit), *ZOOM.end());
            let from = p - view.center();
            *pan = from - (from - *pan) * (to / *z);
            *z = to;
        };
        if resp.dragged() {
            self.pan += resp.drag_delta();
        }
        // (over the line between two pictures too)
        if resp.contains_pointer()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
            && p.y > resp.rect.top() + BAR
        {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let f = pinch * (scroll / 400.0).exp();
            if f != 1.0 {
                let to = z * f;
                go(&mut z, &mut self.pan, to, p);
                self.zoom = Some(z);
            }
            if resp.double_clicked() {
                if self.zoom.is_some() {
                    (self.zoom, self.pan, z) = (None, Vec2::ZERO, fit);
                } else {
                    go(&mut z, &mut self.pan, 1.0, p);
                    self.zoom = Some(z);
                }
            }
        }
        let shown = size * z / ppp;
        self.pan = held(self.pan, shown, view.size());
        Some(Rect::from_center_size(view.center() + self.pan, shown))
    }

    fn paint(&mut self, ui: &egui::Ui, at: Rect, view: Rect) {
        let Some(pic) = &mut self.pic else { return };
        let p = ui.painter();
        let Some(o) = &mut self.other else {
            pic.paint(p, at, false);
            return;
        };
        // the line, across what is seen of them; a drag on it moves it
        let seen = at.intersect(view);
        let x = |split: f32| seen.left() + seen.width() * split;
        let grip = Rect::from_x_y_ranges(x(o.split)..=x(o.split), seen.y_range()).expand2(vec2(12.0, 0.0));
        let line = ui.interact(grip, ui.id().with("viewer line"), Sense::click_and_drag());
        if line.dragged()
            && let Some(q) = line.interact_pointer_pos()
        {
            o.split = ((q.x - seen.left()) / seen.width().max(1.0)).clamp(0.0, 1.0);
        }
        let x = x(o.split).round_to_pixels(ui.ctx().pixels_per_point());
        let clip = p.clip_rect();
        let (left, right) = (
            p.with_clip_rect(clip.with_max_x(x)),
            p.with_clip_rect(clip.with_min_x(x)),
        );
        let place = crate::canvas::over(at, pic.size(), o.pic.size());
        let (small, large) = if o.is_a { (left, right) } else { (right, left) };
        // (the smaller is enlarged more: its pixels are squares only once the larger's are, so the two are seen alike)
        let zoom = at.width() * ui.ctx().pixels_per_point() / pic.size[0].max(1) as f32;
        pic.paint(&large, at, false);
        o.pic.paint(&small, place, !how(zoom, 1, 1).1);
        crate::canvas::compare_line(p, seen, x, 1.2);
        let r = Rect::from_center_size(pos2(x, seen.center().y), vec2(10.0, 36.0));
        let fill = if line.hovered() || line.dragged() {
            theme::accent()
        } else {
            Color32::WHITE
        };
        p.rect(
            r,
            5.0,
            fill,
            egui::Stroke::new(1.0, Color32::from_black_alpha(160)),
            egui::StrokeKind::Outside,
        );
        line.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    }

    /// The name, size and zoom at the left, the buttons at the right.
    fn bar(&mut self, ui: &mut egui::Ui, at: Option<Rect>, asks: &mut Vec<Ask>) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (r, close) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
            if close.hovered() {
                ui.painter().rect_filled(r, 5.0, theme::raised_hi());
            }
            crate::icons::paint(ui.painter(), r.center(), Icon::Clear, theme::text(), 16.0);
            if close.on_hover_text("Close (Esc)").clicked() {
                asks.push(Ask::Close);
            }
            let (label, tip) = super::right_sidebar::save_words();
            // (two compared are no files of their own: each is saved where it was made)
            if self.other.is_none()
                && ui
                    .add_enabled(self.bytes.is_some() || self.video.is_some(), egui::Button::new(label))
                    .on_hover_text(tip)
                    .clicked()
            {
                asks.push(Ask::Download);
            }
            let still = self.video.is_none();
            if still
                && ui
                    .button("100%")
                    .on_hover_text("One pixel of the image to one of the screen (1)")
                    .clicked()
            {
                self.zoom = Some(1.0);
            }
            if still
                && ui
                    .button("Fit")
                    .on_hover_text("Fit the image in the window (0)")
                    .clicked()
            {
                (self.zoom, self.pan) = (None, Vec2::ZERO);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                let mut said = name_of(&self.path).to_string();
                if let (Some(pic), Some(o), Some(at)) = (&self.pic, &self.other, at) {
                    let (a, b) = if o.is_a { (&o.pic, pic) } else { (pic, &o.pic) };
                    let z = at.width() * ui.ctx().pixels_per_point() / pic.size[0].max(1) as f32;
                    said.push_str(&format!(
                        "   A {} × {}   B {} × {}   {:.0}%",
                        a.size[0],
                        a.size[1],
                        b.size[0],
                        b.size[1],
                        z * 100.0
                    ));
                } else if self.bytes.is_none() && self.video.is_none() {
                    said.push_str("   Loading…");
                } else if let (Some(pic), Some(at)) = (&self.pic, at) {
                    let z = at.width() * ui.ctx().pixels_per_point() / pic.size[0].max(1) as f32;
                    said.push_str(&format!("   {} × {}   {:.0}%", pic.size[0], pic.size[1], z * 100.0));
                }
                let text = RichText::new(said).color(theme::text_body()).size(12.5);
                ui.add(egui::Label::new(text).truncate());
            });
        });
    }
}

/// An arrow at the view's left or right edge, to the image beside this one; answers whether it was clicked.
fn arrow(ui: &egui::Ui, view: Rect, left: bool, tip: &str) -> bool {
    let c = if left {
        view.left_center() + vec2(28.0, 0.0)
    } else {
        view.right_center() - vec2(28.0, 0.0)
    };
    let resp = ui
        .interact(
            Rect::from_center_size(c, vec2(40.0, 56.0)),
            ui.id().with(("viewer arrow", left)),
            Sense::click(),
        )
        .on_hover_text(tip);
    let fill = if resp.hovered() {
        theme::raised_hi()
    } else {
        theme::panel().gamma_multiply(0.85)
    };
    ui.painter().rect(
        resp.rect,
        8.0,
        fill,
        egui::Stroke::new(1.0, theme::hair()),
        egui::StrokeKind::Inside,
    );
    let d = if left { 4.0 } else { -4.0 };
    ui.painter().add(egui::Shape::line(
        vec![c + vec2(d, -8.0), c - vec2(d, 0.0), c + vec2(d, 8.0)],
        egui::Stroke::new(1.5, theme::text()),
    ));
    resp.clicked()
}

impl App {
    pub(super) fn viewer_on(&mut self, path: String) -> &mut Viewer {
        let status = self.tab().status.clone();
        let v = self.viewer.get_or_insert(Viewer {
            path: String::new(),
            bytes: None,
            pic: None,
            video: None,
            other: None,
            zoom: None,
            pan: Vec2::ZERO,
            status,
        });
        v.path = path;
        (v.bytes, v.video) = (None, None);
        v
    }

    /// Opens the viewer on a picture whose file is here.
    pub(super) fn view_bytes(&mut self, path: &str, bytes: Arc<Vec<u8>>) {
        if !self.viewer_on(path.to_string()).set(bytes) {
            self.viewer = None;
            self.set_status("Cannot decode the image.", true);
        }
    }

    /// Opens the viewer on a file of the input or output folder: it shows once the engine has sent it. A video plays.
    pub(super) fn view_file(&mut self, folder: &str, name: &str) {
        match pixelago_protocol::file_kind(name) {
            Some("video") => return self.play_video(folder, name),
            Some("audio" | "text") => return self.open_outside(folder, name),
            _ => {}
        }
        if !self.connected {
            self.set_status("Not connected: the image cannot be opened.", true);
            return;
        }
        self.viewer_on(format!("{folder}/{name}"));
        self.request_full_image(folder, name);
    }

    /// Opens the viewer on node `id`'s picture: the file its last run saved, or the one a Load image node names.
    pub(super) fn view_node(&mut self, id: u32) {
        if let Some(name) = self.tab().node_videos.get(&id).cloned() {
            self.play_video("output", &name);
        } else if let Some((path, bytes)) = self.tab().node_files.get(&id).cloned() {
            self.view_bytes(&path, bytes);
        } else if let Some([Some(a), Some(b)]) = self.tab().compared.get(&id).cloned() {
            if !self.viewer_on("Compare images".into()).set_both(&a, &b) {
                self.viewer = None;
                self.set_status("Cannot decode the image.", true);
            }
        } else if let Some(file) = self.tab().node_pic.get(&id).cloned() {
            self.view_file("input", &file);
        }
    }

    /// What can be done with each picture on the shown workflow's nodes: for the canvas's buttons.
    pub(super) fn node_views(&mut self) {
        let connected = self.connected;
        let t = self.tab_mut();
        let saved = t.node_files.keys().map(|id| (*id, (true, true)));
        let videos = t.node_videos.keys().map(|id| (*id, (connected, connected)));
        let two = t.compared.iter().filter(|(_, c)| c.iter().all(Option::is_some));
        let two = two.map(|(id, _)| (*id, (true, false)));
        let named = t.node_pic.keys().map(|id| (*id, (connected, false)));
        t.canvas.views = named
            .chain(saved)
            .chain(videos)
            .chain(two)
            .filter(|(id, _)| t.canvas.pictures.contains_key(id))
            .map(|(id, (view, download))| {
                let video = t.node_videos.contains_key(&id);
                let node = t.graph.node(id);
                let view = crate::canvas::View {
                    view,
                    download,
                    video,
                    loads: node.and_then(|n| crate::editor::loads(&n.kind)),
                    mask: node.is_some_and(super::mask::takes_mask),
                };
                (id, view)
            })
            .collect();
    }

    /// An image the viewer waits for has come; answers whether it was that.
    pub(super) fn viewer_image(&mut self, folder: &str, name: &str, png: &[u8]) -> bool {
        let Some(v) = &mut self.viewer else { return false };
        if v.bytes.is_some() || v.path != format!("{folder}/{name}") {
            return false;
        }
        if !v.set(Arc::new(png.to_vec())) {
            self.viewer = None;
        }
        true
    }

    /// Saves a picture out of the app: a file of the engine's folders as the engine keeps it, else its bytes here.
    pub(super) fn save_picture(&mut self, path: &str, bytes: &[u8]) {
        if self.connected && self.download_original(path) {
            return;
        }
        match crate::save::save_png(name_of(path), bytes, &self.shell.settings.save_dir) {
            Ok(at) => self.set_status(&format!("Saved: {at}"), false),
            Err(e) => self.set_status(&format!("Cannot save the image: {e}"), true),
        }
    }

    /// The recent runs' images (names in the output folder), newest first; where videos play in the viewer, theirs too.
    fn recent_images(&self) -> Vec<String> {
        let videos = |r: &pixelago_protocol::RunSummary| match self.plays_here() {
            true => r.videos.clone(),
            false => vec![],
        };
        let all = (self.runs.history.iter()).flat_map(|r| r.images.iter().cloned().chain(videos(r)));
        let mut seen = std::collections::HashSet::new();
        all.filter(|n| seen.insert(n.clone())).collect()
    }

    /// The viewer's keys, while it is open: taken before anything under it sees them, as are all the others.
    pub(super) fn viewer_keys(&mut self, ctx: &egui::Context) {
        let Some(v) = &mut self.viewer else { return };
        let mut ask = None;
        // (a field being typed in under it takes no more keys)
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        ctx.input_mut(|i| {
            let mut hit = |k| i.consume_key(Modifiers::NONE, k);
            if hit(Key::Escape) {
                ask = Some(Ask::Close);
            }
            if hit(Key::ArrowLeft) {
                ask = Some(Ask::Newer);
            }
            if hit(Key::ArrowRight) {
                ask = Some(Ask::Older);
            }
            if hit(Key::Space)
                && let Some(Clip::Playing(p)) = &v.video
            {
                p.toggle();
            }
            if hit(Key::Num0) {
                (v.zoom, v.pan) = (None, Vec2::ZERO);
            }
            if hit(Key::Num1) {
                v.zoom = Some(1.0);
            }
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Paste(_)
                )
            });
            i.keys_down.clear();
        });
        if let Some(a) = ask {
            self.viewer_do(a);
        }
    }

    fn viewer_do(&mut self, ask: Ask) {
        let Some(v) = &self.viewer else { return };
        match ask {
            Ask::Close => self.viewer = None,
            Ask::Download if v.video.is_some() => {
                let path = v.path.clone();
                self.download_video(&path);
            }
            Ask::Download => {
                if let Some(bytes) = v.bytes.clone() {
                    let path = v.path.clone();
                    self.save_picture(&path, &bytes);
                }
            }
            Ask::Newer | Ask::Older => {
                let names = self.recent_images();
                let to = place(&v.path, &names).and_then(|k| match ask {
                    Ask::Newer => k.checked_sub(1),
                    _ => Some(k + 1),
                });
                if let Some(name) = to.and_then(|k| names.get(k)) {
                    self.view_file("output", name);
                }
            }
        }
    }

    /// The viewer, while it is open: over everything in the window.
    pub(super) fn viewer_ui(&mut self, ctx: &egui::Context) {
        let names = self.recent_images();
        let status = self.tab().status.clone();
        let Some(v) = &mut self.viewer else { return };
        let here = place(&v.path, &names);
        let mut asks = Vec::new();
        let mut volume_set = false;
        let screen = ctx.content_rect();
        let area = egui::Area::new(egui::Id::new("image viewer"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(235));
                let view = rect.with_min_y(rect.top() + BAR).shrink(MARGIN);
                let at = if v.video.is_some() {
                    if resp.clicked() {
                        asks.push(Ask::Close);
                    }
                    volume_set = super::player::video_ui(ui, v, view, &mut self.shell.settings.video_volume);
                    None
                } else {
                    v.moved(ui, &resp, view)
                };
                if let Some(at) = at {
                    v.paint(ui, at, view);
                    let on = resp.hover_pos().is_some_and(|p| at.contains(p));
                    if on && (at.width() > view.width() + 0.5 || at.height() > view.height() + 0.5) {
                        ctx.set_cursor_icon(if resp.dragged() {
                            egui::CursorIcon::Grabbing
                        } else {
                            egui::CursorIcon::Grab
                        });
                    }
                    if resp.clicked() && resp.interact_pointer_pos().is_some_and(|p| !at.contains(p)) {
                        asks.push(Ask::Close);
                    }
                }
                let bar = Rect::from_min_size(rect.min, vec2(rect.width(), BAR));
                ui.painter().rect_filled(bar, 0.0, theme::panel());
                // (a press on the bar is not one beside the picture)
                ui.interact(bar, ui.id().with("viewer bar"), Sense::click_and_drag());
                let mut b = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(8.0, 0.0))));
                v.bar(&mut b, at, &mut asks);
                if let Some(k) = here {
                    if k > 0 && arrow(ui, view, true, "Newer (←)") {
                        asks.push(Ask::Newer);
                    }
                    if k + 1 < names.len() && arrow(ui, view, false, "Older (→)") {
                        asks.push(Ask::Older);
                    }
                }
                // (the status bar is covered: what is said since the viewer opened)
                if status != v.status && !status.is_empty() {
                    let g = ui
                        .painter()
                        .layout_no_wrap(status, egui::FontId::proportional(12.5), theme::text());
                    let r = Rect::from_center_size(
                        pos2(rect.center().x, rect.bottom() - 24.0),
                        g.size() + vec2(20.0, 12.0),
                    );
                    ui.painter().rect_filled(r, 6.0, theme::panel());
                    ui.painter().galley(r.center() - g.size() / 2.0, g, theme::text());
                }
            });
        ctx.move_to_top(area.response.layer_id);
        if volume_set {
            self.store_settings();
        }
        for a in asks {
            self.viewer_do(a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fits_and_is_never_enlarged_to_fit() {
        assert_eq!(fitted(vec2(2000.0, 1000.0), vec2(1000.0, 1000.0), 1.0), 0.5);
        assert_eq!(fitted(vec2(100.0, 100.0), vec2(1000.0, 1000.0), 1.0), 1.0);
        // (on a screen of two pixels a point, twice the pixels fit)
        assert_eq!(fitted(vec2(4000.0, 1000.0), vec2(1000.0, 1000.0), 2.0), 0.5);
    }

    #[test]
    fn a_texture_is_as_large_as_the_picture_shows_and_the_card_takes() {
        assert_eq!(how(1.0, 4096, 8192), (1, false));
        assert_eq!(how(0.6, 4096, 8192), (1, false));
        assert_eq!(how(0.5, 4096, 8192), (2, false));
        assert_eq!(how(0.2, 4096, 8192), (4, false));
        assert_eq!(how(3.0, 4096, 8192), (1, true));
        assert_eq!(how(1.0, 20000, 8192), (3, false), "past the card's largest");
    }

    #[test]
    fn a_picture_is_not_dragged_out_of_view() {
        let view = vec2(100.0, 100.0);
        assert_eq!(held(vec2(500.0, 500.0), vec2(300.0, 50.0), view), vec2(100.0, 0.0));
        assert_eq!(held(vec2(-30.0, 9.0), vec2(300.0, 120.0), view), vec2(-30.0, 9.0));
    }

    /// The picture a run saved is found among the runs' images by the path the engine gave, on either system, and a
    /// name that only ends alike is another file.
    #[test]
    fn a_run_picture_is_found_among_the_recent_ones() {
        let names: Vec<String> = ["b_2.png", "sub/b_1.png", "b_1.png"].map(String::from).to_vec();
        assert_eq!(place("/data/out/b_1.png", &names), Some(2));
        assert_eq!(place(r"C:\out\sub\b_1.png", &names), Some(1));
        assert_eq!(place("output/b_2.png", &names), Some(0));
        assert_eq!(place("output/ab_2.png", &names), None);
        assert_eq!(place("input/other.png", &names), None);
    }

    /// Compare images' two pictures: small on the node, and viewed together with the zoom counting the larger's pixels,
    /// whichever that is, A staying left; nothing of them is offered to save.
    #[test]
    fn two_compared_pictures_are_viewed_together() {
        use crate::app::{Test, shell::Shell};
        let png = |w, h| {
            let mut png = Vec::new();
            image::RgbaImage::new(w, h)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .unwrap();
            png
        };
        let ctx = egui::Context::default();
        for (a, b, a_is_smaller) in [((40, 30), (160, 120), true), ((160, 120), (40, 30), false)] {
            let mut app = App::with(
                Shell::with(crate::settings::Settings::default()),
                "ws://127.0.0.1:1".into(),
                Test::default(),
            );
            let send = |app: &mut App, input: &str, png| {
                let (path, input) = (String::new(), Some(input.to_string()));
                let m = crate::conn::Incoming::Image {
                    node: 3,
                    path,
                    input,
                    png,
                };
                app.handle_one(&ctx, 0.0, m);
            };
            send(&mut app, "image_a", png(a.0, a.1));
            app.node_views();
            assert!(!app.tab().canvas.views.contains_key(&3), "not before both are here");
            send(&mut app, "image_b", png(b.0, b.1));
            app.node_views();
            let v = app.tab().canvas.views[&3];
            assert!(v.view && !v.download && !v.video);
            assert!(app.tab().image.is_none(), "the Image tab keeps the last image made");
            assert_eq!(app.tab().canvas.compares[&3].other.size, vec2(b.0 as f32, b.1 as f32));
            app.view_node(3);
            let v = app.viewer.as_ref().unwrap();
            let o = v.other.as_ref().unwrap();
            assert_eq!((v.pic.as_ref().unwrap().size, o.pic.size), ([160, 120], [40, 30]));
            assert_eq!(o.is_a, a_is_smaller);
        }
    }

    /// Only the image asked for last is shown, and only while the viewer waits for it.
    #[test]
    fn the_viewer_takes_the_image_it_waits_for() {
        use crate::app::{Test, shell::Shell};
        let mut a = App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        a.view_file("output", "a.png");
        assert!(a.viewer.is_none(), "not connected: said in the status line");
        a.connected = true;
        a.view_file("output", "a.png");
        a.view_file("output", "b.png");
        assert!(!a.viewer_image("output", "a.png", crate::ICON));
        assert!(a.viewer_image("output", "b.png", crate::ICON));
        assert!(!a.viewer_image("output", "b.png", crate::ICON), "it has it");
        assert!(a.viewer.as_ref().unwrap().pic.is_some());
        a.viewer_do(Ask::Close);
        assert!(a.viewer.is_none());
    }
}
