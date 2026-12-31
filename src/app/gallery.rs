//! Images by name from the engine: the Gallery tab (the output folder, newest first, as thumbnails; a click shows the
//! image in the Image tab, from where it can become a Load image node's input), and the picture on each Load image
//! node of the file it names.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use egui::{TextureHandle, TextureOptions, vec2};
use pixelago_protocol::{ClientMsg, Input};

use super::{App, Tab};
use crate::canvas::Picture;

/// The longest side of a gallery thumbnail and of a Load image node's picture, as the engine sends them.
pub const THUMB: u32 = 256;
pub const NODE_PIC: u32 = 512;
/// Thumbnails shown before "More".
const PAGE: usize = 48;
/// The gallery and history thumbnails kept (about 256 KB each); past it, those longest out of view go (and are asked
/// for again if they come back into view). Load image nodes' pictures are kept while their nodes show them.
const KEEP: usize = 150;
/// The narrowest a gallery cell is, and the gap between cells.
const MIN_CELL: f32 = 120.0;
const GAP: f32 = 6.0;

type ImageKey = (String, String, u32);

#[derive(Default)]
pub struct Gallery {
    /// thumbnails and node pictures by (folder, name, longest side)
    thumbs: HashMap<ImageKey, (TextureHandle, [usize; 2])>,
    requested: HashSet<ImageKey>,
    /// the images' own sizes in pixels, by (folder, name), as far as they were sent
    pub sizes: HashMap<(String, String), [u32; 2]>,
    /// the frame each thumbnail was last drawn in (marked while drawing, so through a shared borrow)
    used: RefCell<HashMap<ImageKey, u64>>,
    /// frames drawn so far
    frame: u64,
    shown: usize,
    /// the image asked for at full size, to show when it comes
    pub wanted: Option<(String, String)>,
}

impl App {
    /// A thumbnail or picture already here (marked as drawn this frame: kept).
    pub(super) fn thumb(&self, folder: &str, name: &str, max: u32) -> Option<(egui::TextureId, [usize; 2])> {
        let key = (folder.to_string(), name.to_string(), max);
        let t = self.gallery.thumbs.get(&key).map(|(t, s)| (t.id(), *s));
        if t.is_some() {
            self.gallery.used.borrow_mut().insert(key, self.gallery.frame);
        }
        t
    }

    /// Once a frame, after drawing: past KEEP gallery and history thumbnails, those drawn longest ago go (down to three
    /// quarters of it), their textures freed; one that comes back into view is asked for again.
    pub(super) fn trim_thumbs(&mut self) {
        self.gallery.trim();
    }
}

impl Gallery {
    /// `App::trim_thumbs`.
    fn trim(&mut self) {
        let g = self;
        g.frame += 1;
        let count = g.thumbs.keys().filter(|k| k.2 == THUMB).count();
        if count <= KEEP {
            return;
        }
        let used = g.used.get_mut();
        let mut old: Vec<(u64, ImageKey)> = g
            .thumbs
            .keys()
            .filter(|k| k.2 == THUMB)
            .map(|k| (used.get(k).copied().unwrap_or(0), k.clone()))
            .collect();
        old.sort();
        for (_, k) in old.into_iter().take(count - KEEP * 3 / 4) {
            g.thumbs.remove(&k);
            g.requested.remove(&k);
            used.remove(&k);
        }
    }
}

impl Gallery {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(super) fn asked_for(&self, folder: &str, name: &str) -> bool {
        self.requested.iter().any(|k| k.0 == folder && k.1 == name)
    }

    /// Every thumbnail and picture's texture freed (the graphics card failed: `gpu`); those shown are asked for again.
    pub(super) fn free_textures(&mut self) {
        self.thumbs.clear();
        self.requested.clear();
        self.used.get_mut().clear();
    }
}

impl App {
    /// An output image at full size, shown in the Image tab when it comes.
    pub(super) fn open_output_image(&mut self, name: &str) {
        self.gallery.wanted = Some(("output".into(), name.to_string()));
        self.gallery
            .requested
            .remove(&("output".to_string(), name.to_string(), 0));
        self.request_image("output", name, 0);
        self.set_status(&format!("Opening {name}…"), false);
    }

    /// An image at full size, asked for again even if it was before (it is not kept: whoever asked takes it).
    pub(super) fn request_full_image(&mut self, folder: &str, name: &str) {
        self.gallery
            .requested
            .remove(&(folder.to_string(), name.to_string(), 0));
        self.request_image(folder, name, 0);
    }

    pub(super) fn request_image(&mut self, folder: &str, name: &str, max: u32) {
        // (not marked as asked for when it can't be: it is once connected)
        if !self.connected || !self.has_picture(name) {
            return;
        }
        let key = (folder.to_string(), name.to_string(), max);
        if self.gallery.thumbs.contains_key(&key) || !self.gallery.requested.insert(key) {
            return;
        }
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::GetImage {
                folder: folder.into(),
                name: name.into(),
                max,
            });
        }
    }

    /// An image asked for by name has come.
    pub(super) fn on_image_data(&mut self, ctx: &egui::Context, folder: String, name: String, max: u32, png: Vec<u8>) {
        if max == 0 && self.viewer_image(&folder, &name, &png) {
            return;
        }
        let Some(img) = crate::picture::decode(&png) else {
            self.set_status(&format!("Cannot decode {folder}/{name}."), true);
            return;
        };
        if max == 0 && folder == "input" && self.mask_picture(ctx, &name, &img) {
            return;
        }
        let rgb = img.to_rgba8();
        let size = [rgb.width() as usize, rgb.height() as usize];
        let color = super::texture_image(ctx, size, rgb.as_raw());
        if max == 0 && self.gallery.wanted.as_ref() == Some(&(folder.clone(), name.clone())) {
            self.gallery.wanted = None;
            let tex = ctx.load_texture(format!("{folder}/{name}"), color, TextureOptions::LINEAR);
            self.tab_mut().image = Some((tex, size, format!("{folder}/{name}")));
            self.tab_mut().image_png = Some((name, png.into()));
            self.right_tab = Tab::Image;
            // (asked for by name, so shown even with the sidebar closed)
            if !self.shell.settings.right_open {
                self.shell.settings.right_open = true;
                self.store_settings();
            }
            return;
        }
        let tex = ctx.load_texture(format!("{folder}/{name}@{max}"), color, TextureOptions::LINEAR);
        self.gallery.thumbs.insert((folder, name, max), (tex, size));
    }

    /// Each Load image node shows the file it names (asked for once).
    pub(super) fn input_pictures(&mut self) {
        let here = self.here();
        let uploading: HashSet<u32> = self
            .uploads
            .values()
            .chain(
                self.transfers
                    .list
                    .iter()
                    .filter(|t| t.is_under_way())
                    .flat_map(|t| &t.nodes),
            )
            .filter(|(t, _)| *t == here)
            .map(|(_, n)| *n)
            .collect();
        let wanted: Vec<(u32, String)> = self
            .tab()
            .graph
            .nodes
            .iter()
            .filter(|n| n.kind == "LoadImage" && !uploading.contains(&n.id))
            .filter_map(|n| match n.lits.get("image") {
                Some(Input::Text(f)) if !f.is_empty() && self.tab().node_pic.get(&n.id) != Some(f) => {
                    Some((n.id, f.clone()))
                }
                _ => None,
            })
            .collect();
        for (id, file) in wanted {
            let key = ("input".to_string(), file.clone(), NODE_PIC);
            let full = self.gallery.sizes.get(&("input".to_string(), file.clone())).copied();
            match self.gallery.thumbs.get(&key) {
                Some((tex, size)) => {
                    let tab = &mut self.tabs[self.cur];
                    tab.node_pic_tex.insert(id, tex.clone());
                    tab.canvas.pictures.insert(
                        id,
                        Picture {
                            tex: tex.id(),
                            size: vec2(size[0] as f32, size[1] as f32),
                            full,
                            video: None,
                        },
                    );
                    self.tab_mut().node_pic.insert(id, file);
                }
                None => self.request_image("input", &file, NODE_PIC),
            }
        }
    }

    /// The Gallery tab.
    pub(super) fn gallery_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Refresh").clicked() || !self.shared.files.contains_key("output") {
                self.shared.want_files.insert("output".into());
                self.ask_files(true);
                self.shared.files.entry("output".into()).or_default();
            }
            let n = self.shared.files.get("output").map_or(0, |v| v.len());
            // (wrapped on a narrow sidebar, rather than widening it)
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{n} image(s) in the output folder, newest first")).weak(),
                )
                .wrap(),
            );
        });
        ui.separator();
        let names: Vec<String> = self.shared.files.get("output").cloned().unwrap_or_default();
        if self.gallery.shown == 0 {
            self.gallery.shown = PAGE;
        }
        let mut open = None;
        // the cells in view with no thumbnail yet
        let mut need: Vec<String> = Vec::new();
        egui::ScrollArea::vertical().show(ui, |ui| {
            // as many columns of at least MIN_CELL as fit, every cell widened so a row spans the panel exactly (like
            // CSS grid's repeat(auto-fill, minmax(MIN_CELL, 1fr))); each image fitted whole in its square (contain)
            let width = ui.available_width();
            let cols = (((width + GAP) / (MIN_CELL + GAP)).floor() as usize).max(1);
            let cell = ((width - GAP * (cols - 1) as f32) / cols as f32).floor();
            let shown: Vec<&String> = names.iter().take(self.gallery.shown).collect();
            for row in shown.chunks(cols) {
                let (row_rect, _) = ui.allocate_exact_size(vec2(width, cell), egui::Sense::hover());
                for (k, name) in row.iter().enumerate() {
                    let r =
                        egui::Rect::from_min_size(row_rect.min + vec2(k as f32 * (cell + GAP), 0.0), vec2(cell, cell));
                    let resp = ui.interact(r, ui.id().with(("gallery cell", name.as_str())), egui::Sense::click());
                    let key = ("output".to_string(), (*name).clone(), THUMB);
                    // the cell, then the image inside it, its aspect kept
                    ui.painter().rect_filled(r, 4.0, crate::theme::field());
                    let here = self.gallery.thumbs.get(&key);
                    if ui.is_rect_visible(r) {
                        match here {
                            Some(_) => {
                                self.gallery.used.borrow_mut().insert(key.clone(), self.gallery.frame);
                            }
                            None => need.push((*name).clone()),
                        }
                    }
                    if let Some((tex, size)) = here {
                        let inner = r.shrink(4.0);
                        let s = (inner.width() / size[0] as f32).min(inner.height() / size[1] as f32);
                        let ir = egui::Rect::from_center_size(inner.center(), vec2(size[0] as f32, size[1] as f32) * s);
                        egui::Image::new((tex.id(), ir.size()))
                            .corner_radius(3)
                            .paint_at(ui, ir);
                    }
                    if resp.hovered() {
                        ui.painter().rect_stroke(
                            r,
                            4.0,
                            egui::Stroke::new(1.5, crate::theme::accent()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if resp.on_hover_text(name.as_str()).clicked() {
                        open = Some((*name).clone());
                    }
                }
                ui.add_space(GAP - ui.spacing().item_spacing.y);
            }
            if names.len() > self.gallery.shown && ui.button("More").clicked() {
                self.gallery.shown += PAGE;
            }
        });
        // thumbnails for the cells in view (each asked for once while it is here)
        for name in need {
            self.request_image("output", &name, THUMB);
        }
        if let Some(name) = open {
            self.open_output_image(&name);
        }
    }

    /// The image shown in the Image tab, uploaded as a new Load image node's input.
    pub(super) fn use_as_input(&mut self, ctx: &egui::Context) {
        let Some((name, png)) = self.tab().image_png.clone() else {
            return;
        };
        let Some(img) = crate::picture::decode(&png) else {
            return;
        };
        self.upload_file(ctx, &name, png.to_vec(), "LoadImage", Some(img), None);
        self.right_tab = super::Tab::Node;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_out_of_view_longest_go_past_the_limit() {
        let ctx = egui::Context::default();
        let mut g = Gallery::default();
        let tex = |i: usize| {
            ctx.load_texture(
                format!("t{i}"),
                egui::ColorImage::filled([2, 2], egui::Color32::RED),
                TextureOptions::LINEAR,
            )
        };
        // 200 thumbnails drawn over 200 frames (thumbnail i last in frame i), and a node's picture never drawn
        for i in 0..200 {
            let k = ("output".to_string(), format!("{i}.png"), THUMB);
            g.thumbs.insert(k.clone(), (tex(i), [2, 2]));
            g.requested.insert(k.clone());
            g.used.get_mut().insert(k, i as u64);
        }
        let pic = ("input".to_string(), "a.png".to_string(), NODE_PIC);
        g.thumbs.insert(pic.clone(), (tex(999), [2, 2]));
        g.trim();
        // down to three quarters of the limit: the newest kept, the oldest gone (and to be asked for again)
        let kept: Vec<usize> = (0..200)
            .filter(|i| {
                g.thumbs
                    .contains_key(&("output".to_string(), format!("{i}.png"), THUMB))
            })
            .collect();
        assert_eq!(kept.len(), KEEP * 3 / 4);
        assert_eq!(kept[0], 200 - KEEP * 3 / 4);
        assert!(
            !g.requested
                .contains(&("output".to_string(), "0.png".to_string(), THUMB))
        );
        assert!(
            g.requested
                .contains(&("output".to_string(), "199.png".to_string(), THUMB))
        );
        assert!(g.thumbs.contains_key(&pic), "a node's picture stays");
        // under the limit: nothing goes
        g.trim();
        assert_eq!(g.thumbs.len(), KEEP * 3 / 4 + 1);
    }
}
