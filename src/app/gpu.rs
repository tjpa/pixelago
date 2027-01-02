//! Errors from the graphics card that the app lives through instead of closing, chiefly running out of the card's
//! memory while making a picture's texture (the engine may hold most of it). A texture that failed stays broken, and
//! every frame that draws it fails too; so the device's error handler queues the error, and the next frame frees
//! every picture the app holds, says so, and makes again the ones it can: thumbnails and Load image pictures are asked
//! for again as they come into view, and the shown tab's image and the mask editor's picture are made again from
//! their copies here a moment later. A second failure soon after frees them for good.

use std::sync::{Arc, Mutex};

use eframe::wgpu;
use egui::{Color32, ColorImage, TextureOptions};

use super::App;

/// The errors kept between two frames (the first ones: the later ones are mostly the first one's consequences).
const QUEUE: usize = 16;
/// Seconds after freeing before the shown tab's image and the mask editor's picture are made again.
const RESTORE_AFTER: f64 = 1.0;
/// A failure this many seconds after the last one frees the pictures without making any again.
const SETTLE: f64 = 30.0;

/// The errors the device's handler has queued since the last frame (shared with the handler, which may run on
/// another thread).
#[derive(Clone, Default)]
pub struct Errors(Arc<Mutex<Pending>>);

#[derive(Default)]
struct Pending {
    /// each error: whether it is the card's memory running out, and what it says
    errors: Vec<(bool, String)>,
    /// the last error printed (a repeat is not printed again)
    last: String,
}

impl Errors {
    fn lock(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An error from the device: printed (once in a row), and kept for the next frame.
    fn push(&self, oom: bool, text: String) {
        let mut p = self.lock();
        if p.last != text {
            #[cfg(not(target_arch = "wasm32"))]
            eprintln!("pixelago: graphics error: {text}");
            p.last.clone_from(&text);
        }
        if p.errors.len() < QUEUE {
            p.errors.push((oom, text));
        }
    }

    fn take(&self) -> Vec<(bool, String)> {
        std::mem::take(&mut self.lock().errors)
    }
}

#[derive(Default)]
pub struct Gpu {
    errors: Errors,
    /// when the pictures were last freed (app time)
    freed: Option<f64>,
    /// when to make the freed pictures again (app time)
    restore_at: Option<f64>,
    /// the mask editor's textures were freed, to be made again
    mask_freed: bool,
}

/// Makes the device hand its errors to `errors` instead of closing the app (wgpu's own handler panics).
pub(super) fn install(cc: &eframe::CreationContext<'_>, errors: &Errors) {
    let Some(rs) = &cc.wgpu_render_state else { return };
    let errors = errors.clone();
    let ctx = cc.egui_ctx.clone();
    rs.device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        let oom = matches!(e, wgpu::Error::OutOfMemory { .. });
        errors.push(oom, describe(&e));
        ctx.request_repaint();
    }));
}

/// An error and its causes, on one line.
fn describe(e: &wgpu::Error) -> String {
    let mut text = e.to_string().trim().to_string();
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        let s_text = s.to_string();
        let s_text = s_text.trim();
        if !s_text.is_empty() && !text.contains(s_text) {
            text.push_str(": ");
            text.push_str(s_text);
        }
        source = s.source();
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A texture's stand-in while its picture is freed (one clear pixel).
fn blank() -> ColorImage {
    ColorImage::new([1, 1], vec![Color32::TRANSPARENT])
}

impl App {
    /// The errors queue that `gpu::install` hands to the device.
    pub(super) fn gpu_errors(&self) -> &Errors {
        &self.gpu.errors
    }

    /// Once a frame, before drawing: errors since the last frame free the pictures; once a moment has passed, the
    /// shown tab's image and the mask editor's picture are made again.
    pub(super) fn gpu_frame(&mut self, ctx: &egui::Context, now: f64) {
        let errors = self.gpu.errors.take();
        if !errors.is_empty() {
            self.gpu_failed(now, &errors);
        }
        match self.gpu.restore_at {
            Some(t) if now < t => ctx.request_repaint_after(std::time::Duration::from_secs_f64(t - now)),
            _ => {
                self.gpu.restore_at = None;
                self.restore_pictures(ctx);
            }
        }
    }

    /// The device failed: every picture freed, and the person told.
    fn gpu_failed(&mut self, now: f64, errors: &[(bool, String)]) {
        let again = self.gpu.freed.is_some_and(|t| now - t < SETTLE);
        self.gpu.freed = Some(now);
        let closed = self.free_pictures(!again);
        self.gpu.restore_at = (!again).then_some(now + RESTORE_AFTER);
        let oom = errors.iter().any(|e| e.0);
        let mut msg = if oom {
            "The graphics card ran out of memory (the engine may be holding most of it). Pixelago freed its images \
             to keep going."
                .to_string()
        } else {
            "A graphics error (see the console). Pixelago freed its images to keep going.".to_string()
        };
        if again {
            msg.push_str(" It happened again, so open images stay closed: open them again from the Gallery.");
        }
        if closed {
            msg.push_str(" The mask editor closed.");
        }
        // (the device's own words to the console, then the status)
        let mut seen: Vec<&str> = Vec::new();
        for (_, text) in errors {
            if !seen.contains(&text.as_str()) {
                seen.push(text);
                self.note(&format!("Graphics error: {text}"), true);
            }
        }
        self.set_status(&msg, true);
    }

    /// Frees every picture's texture: thumbnails, node pictures and template pictures go (asked for or made again
    /// when shown); each tab's image and the mask editor's picture become a blank stand-in, made again later if
    /// `restore`, else closed. Answers whether the mask editor closed.
    fn free_pictures(&mut self, restore: bool) -> bool {
        self.gallery.free_textures();
        self.tpl.free_textures();
        self.viewer = None;
        for tab in &mut self.tabs {
            tab.textures.clear();
            tab.canvas.pictures.clear();
            tab.node_pic.clear();
            tab.node_pic_tex.clear();
            tab.compared.clear();
            tab.compared_tex.clear();
            tab.canvas.compares.clear();
            if restore && tab.image_png.is_some() {
                if let Some((tex, ..)) = &mut tab.image {
                    tex.set(blank(), TextureOptions::LINEAR);
                    tab.image_freed = true;
                }
            } else {
                tab.image = None;
                tab.image_png = None;
                tab.image_freed = false;
            }
        }
        match &mut self.mask_editor {
            Some(m) if restore => {
                m.free_textures(blank);
                self.gpu.mask_freed = true;
                false
            }
            Some(_) => {
                self.mask_editor = None;
                self.gpu.mask_freed = false;
                true
            }
            None => false,
        }
    }

    /// The shown tab's image and the mask editor's picture, freed earlier, made again from their copies.
    fn restore_pictures(&mut self, ctx: &egui::Context) {
        let tab = self.tab_mut();
        if tab.image_freed {
            tab.image_freed = false;
            let img = tab.image_png.as_ref().and_then(|(_, png)| crate::picture::decode(png));
            match (img, &mut tab.image) {
                (Some(img), Some((tex, size, _))) => {
                    let rgba = img.to_rgba8();
                    *size = [rgba.width() as usize, rgba.height() as usize];
                    tex.set(super::texture_image(ctx, *size, rgba.as_raw()), TextureOptions::LINEAR);
                }
                _ => {
                    tab.image = None;
                    tab.image_png = None;
                }
            }
        }
        if std::mem::take(&mut self.gpu.mask_freed)
            && let Some(m) = &mut self.mask_editor
        {
            m.restore_textures(ctx);
        }
    }

    /// PIXELAGO_TEST_GPU_FAIL: shows an image whose texture is past the card's largest, so that making it fails as
    /// running out of memory does (the texture is left broken); the app should free it, say so, and show the image
    /// again a moment later.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn test_gpu_fail(&mut self, ctx: &egui::Context) {
        let side = ctx.input(|i| i.max_texture_side) + 1;
        // (made small first: making a texture past the largest is checked when made, not when replaced)
        let mut tex = ctx.load_texture("gpu fail test", blank(), TextureOptions::LINEAR);
        tex.set(
            ColorImage::new([side, 1], vec![Color32::RED; side]),
            TextureOptions::LINEAR,
        );
        let tab = self.tab_mut();
        tab.image = Some((tex, [side, 1], "pixelago.png".into()));
        tab.image_png = Some(("pixelago.png".into(), crate::ICON.to_vec().into()));
        self.right_tab = super::Tab::Image;
    }
}

/// Hands the pictures made in a frame that is not drawn to the graphics card, and lets go of those dropped: only a
/// drawn frame does so by itself, and what was made in any other would stay blank.
pub(super) fn keep_textures(ctx: &egui::Context, frame: &eframe::Frame) {
    let Some(gpu) = frame.wgpu_render_state() else { return };
    let delta = ctx.tex_manager().write().take_delta();
    if delta.is_empty() {
        return;
    }
    let mut renderer = gpu.renderer.write();
    for (id, image) in &delta.set {
        renderer.update_texture(&gpu.device, &gpu.queue, *id, image);
    }
    for id in &delta.free {
        renderer.free_texture(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oom() -> wgpu::Error {
        wgpu::Error::OutOfMemory {
            source: Box::new(std::io::Error::other("no room for the texture")),
        }
    }

    #[test]
    fn describe_names_the_cause() {
        assert_eq!(describe(&oom()), "Out of Memory: no room for the texture");
    }

    /// A failure frees the tab's image (a blank stand-in) and the node pictures, says so, and a moment later makes
    /// the image again from its PNG; a second failure soon after closes the image instead.
    #[test]
    fn a_failure_frees_pictures_then_makes_the_image_again() {
        use super::super::{Test, shell::Shell};
        let mut app = App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |_| {});
        let tex = ctx.load_texture(
            "image",
            ColorImage::new([4, 4], vec![Color32::RED; 16]),
            TextureOptions::LINEAR,
        );
        let id = tex.id();
        let node = ctx.load_texture("node", blank(), TextureOptions::LINEAR);
        let tab = app.tab_mut();
        tab.image = Some((tex, [4, 4], "output/a.png".into()));
        tab.image_png = Some(("a.png".into(), crate::ICON.to_vec().into()));
        tab.textures.insert(7, node);

        app.gpu.errors.push(true, describe(&oom()));
        app.gpu_frame(&ctx, 10.0);
        let tab = app.tab();
        assert!(tab.textures.is_empty() && tab.image_freed);
        assert_eq!(tab.image.as_ref().unwrap().0.size(), [1, 1]);
        assert!(tab.error && tab.status.contains("ran out of memory"), "{}", tab.status);

        // (not yet: made again a moment later, with the same texture)
        app.gpu_frame(&ctx, 10.5);
        assert!(app.tab().image_freed);
        app.gpu_frame(&ctx, 11.5);
        let (tex, size, path) = app.tab().image.as_ref().unwrap();
        assert!(!app.tab().image_freed && tex.id() == id && path == "output/a.png");
        assert_eq!(tex.size(), *size);
        assert!(size[0] > 1);

        app.gpu.errors.push(true, describe(&oom()));
        app.gpu_frame(&ctx, 12.0);
        assert!(app.tab().image.is_none() && app.tab().status.contains("again"));
        app.gpu_frame(&ctx, 20.0);
        assert!(app.tab().image.is_none());
    }

    #[test]
    fn queue_is_bounded() {
        let e = Errors::default();
        for i in 0..100 {
            e.push(false, format!("error {i}"));
        }
        assert_eq!(e.take().len(), QUEUE);
        assert!(e.take().is_empty());
    }
}
