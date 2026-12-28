//! The right sidebar: its rail of icon tabs at the window's right edge, its panel (the width it is dragged to kept),
//! and its Node, Image and JSON tabs (the Gallery's and the Queue's are in `gallery` and `queue`).

use egui::{Color32, RichText, Sense, Stroke, pos2, vec2};
use pixelago_protocol::Input;

use super::{App, Tab};
use crate::editor::EGraph;
use crate::icons::Icon;
use crate::theme;

/// What the Image tab's buttons asked for, done once the image is drawn.
#[derive(Default)]
struct ImageAsks {
    view: bool,
    use_it: bool,
    open_graph: Option<serde_json::Value>,
    /// the graph the image carries, to take its seeds from
    use_seed: Option<serde_json::Value>,
    save_it: bool,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    save_as: bool,
}

impl App {
    /// The right sidebar's tabs as a rail of icons down the window's right edge (as the left sidebar's down its left):
    /// clicking the shown tab folds the right sidebar away, any other shows it there. The queue's job count rides its icon.
    pub(super) fn right_rail(&mut self, root: &mut egui::Ui) {
        use super::Tab as T;
        let (icon_px, tab_px, rail_w) = super::left_sidebar::rail_sizes();
        let open = self.shell.settings.right_open;
        let jobs = self.runs.waiting.len() + self.runs.running.is_some() as usize;
        let mut clicked = None;
        egui::Panel::right("rail right")
            .exact_size(rail_w)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(theme::panel()))
            .show(root, |ui| {
                let full = ui.max_rect();
                ui.painter()
                    .vline(full.left() + 0.5, full.y_range(), Stroke::new(1.0, theme::hair()));
                for (k, (tab, icon)) in [
                    (T::Node, Icon::Properties),
                    (T::Image, Icon::Image),
                    (T::Queue, Icon::Queue),
                    (T::Gallery, Icon::Outputs),
                    (T::Json, Icon::Json),
                ]
                .into_iter()
                .enumerate()
                {
                    let label = tab.label();
                    let r = egui::Rect::from_center_size(
                        pos2(
                            full.center().x,
                            full.top() + 10.0 + tab_px / 2.0 + k as f32 * (tab_px + 6.0),
                        ),
                        vec2(tab_px, tab_px),
                    );
                    let resp = ui.interact(r, ui.id().with(("right tab", tab.key())), Sense::click());
                    let on = open && self.right_tab == tab;
                    let p = ui.painter();
                    if on {
                        p.rect_filled(r, 6.0, theme::raised_hi());
                        // the shown tab's mark at the rail's outer edge (as the left sidebar's)
                        p.rect_filled(
                            egui::Rect::from_min_size(
                                pos2(full.right() - 3.0, r.top() + 6.0),
                                vec2(2.0, tab_px - 12.0),
                            ),
                            1.0,
                            theme::accent(),
                        );
                    } else if resp.hovered() {
                        p.rect_filled(r, 6.0, theme::raised());
                    }
                    let color = if on || resp.hovered() {
                        theme::text()
                    } else {
                        theme::muted()
                    };
                    crate::icons::paint(p, r.center(), icon, color, icon_px);
                    if tab == T::Queue && jobs > 0 {
                        let text = if jobs > 99 { "99+".to_string() } else { jobs.to_string() };
                        let g = p.layout_no_wrap(text, egui::FontId::proportional(9.5), Color32::WHITE);
                        let w = (g.size().x + 6.0).max(14.0);
                        let b = egui::Rect::from_center_size(r.right_top() + vec2(-4.0, 5.0), vec2(w, 14.0));
                        p.rect_filled(b.expand(1.5), 8.0, theme::panel());
                        p.rect_filled(b, 7.0, theme::accent());
                        p.galley(b.center() - g.size() / 2.0, g, Color32::WHITE);
                    }
                    let tip = if tab == T::Queue && jobs > 0 {
                        format!("Queue · {}", crate::words::count(jobs, "job", "jobs"))
                    } else {
                        label.to_string()
                    };
                    if resp.on_hover_text(tip).clicked() {
                        clicked = Some(tab);
                    }
                }
            });
        if let Some(tab) = clicked {
            if self.shell.settings.right_open && self.right_tab == tab {
                self.shell.settings.right_open = false;
            } else {
                self.shell.settings.right_open = true;
                self.right_tab = tab;
                self.shell.settings.right_tab = tab.key().into();
            }
            self.store_settings();
        }
    }

    /// The right sidebar's panel, when it is open, with the shown tab.
    pub(super) fn right_sidebar(&mut self, root: &mut egui::Ui, ctx: &egui::Context) {
        // (the keyboard leaves Outputs once it is not shown)
        if self.files.focused.as_deref() == Some(super::files::OUTPUT)
            && !(self.shell.settings.right_open && self.right_tab == Tab::Gallery)
        {
            self.files.focused = None;
        }
        if !self.shell.settings.right_open {
            return;
        }
        let mut side = egui::Panel::right("side")
            .resizable(true)
            .default_size(self.shell.settings.right_width);
        if self.reset_panels {
            side = side.exact_size(self.shell.settings.right_width);
        }
        let side = side
            .min_size(crate::settings::SIDEBAR_MIN)
            .frame(egui::Frame::NONE.fill(theme::panel()))
            .show(root, |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                    super::panel_body(ui, |ui| match self.right_tab {
                        Tab::Node => self.node_tab(ui, ctx),
                        Tab::Gallery if self.files_supported() => self.file_browser(ui, super::files::OUTPUT),
                        Tab::Gallery => self.gallery_ui(ui),
                        Tab::Queue => self.queue_ui(ui),
                        Tab::Image => self.image_tab(ui, ctx),
                        Tab::Json => self.json_tab(ui),
                    })
                });
            });
        // the width it was dragged to, kept for the next run (once the drag ends)
        let width = side.response.rect.width().round();
        if (width - self.shell.settings.right_width).abs() >= 1.0 && !ctx.input(|i| i.pointer.any_down()) {
            self.shell.settings.right_width = width;
            self.store_settings();
        }
    }

    /// The Node tab: the selected node's properties, a Show text node's text, a Load image node's file.
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    fn node_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.properties(ui) {
            self.sync_json();
        }
        // a Show text node's text, whole and selectable (the node clips a long one)
        let shown = (self.tab().canvas.selected.len() == 1)
            .then(|| {
                self.tab()
                    .canvas
                    .selected
                    .iter()
                    .next()
                    .and_then(|id| self.tab().canvas.texts.get(id))
                    .cloned()
            })
            .flatten();
        if let Some(text) = shown {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Text").strong());
                if ui.small_button("Copy").on_hover_text("Copy the text").clicked() {
                    ui.ctx().copy_text(text.clone());
                }
            });
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .id_salt("shown text")
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(&text).color(theme::text()))
                            .selectable(true)
                            .wrap(),
                    );
                });
        }
        // a Load image node with a picture: paint its mask (inpainting)
        if let [id] = self.tab().canvas.selected.iter().copied().collect::<Vec<_>>()[..]
            && self.tab().graph.node(id).is_some_and(|n| {
                n.kind == "LoadImage" && matches!(n.lits.get("image"), Some(Input::Text(f)) if !f.is_empty())
            })
        {
            ui.add_space(8.0);
            if ui
                .add_enabled(self.connected, egui::Button::new("Paint mask…"))
                .on_hover_text("Paint the part of the image to repaint (its mask output, for inpainting)")
                .clicked()
            {
                self.paint_mask(id);
            }
        }
        // a Load image, Load audio or Load video node: pick its file from anywhere on disk
        let one = (self.tab().canvas.selected.len() == 1)
            .then(|| self.tab().canvas.selected.iter().next().copied())
            .flatten()
            .filter(|id| {
                self.tab()
                    .graph
                    .node(*id)
                    .is_some_and(|n| crate::editor::loads(&n.kind).is_some())
            });
        if let Some(id) = one {
            let (text, tip) = match self.loads((self.here(), id)) {
                Some("audio") => (
                    "Choose Sound…",
                    "Upload a sound (or a video, for its sound) from anywhere on disk to the input folder for this node",
                ),
                Some("video") => (
                    "Choose Video…",
                    "Upload a video from anywhere on disk to the input folder for this node",
                ),
                _ => (
                    "Choose Image…",
                    "Upload an image from anywhere on disk to the input folder for this node",
                ),
            };
            ui.add_space(8.0);
            if ui
                .add_enabled(self.connected, egui::Button::new(text))
                .on_hover_text(tip)
                .clicked()
            {
                self.choose_image(ctx, (self.here(), id));
            }
        }
    }

    /// The Image tab: the last image, its buttons, then what they asked for.
    fn image_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let asks = self.image_shown(ui);
        if asks.use_it {
            self.use_as_input(ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if asks.save_as {
            self.save_image_as();
        }
        // (a picture from Inputs or Outputs: the file as the engine keeps it, not the PNG shown)
        let shown = self.tab().image.as_ref().map(|(_, _, p)| p.clone());
        let png = self.tab().image_png.as_ref().map(|(_, png)| png.clone());
        if let (Some(path), Some(png)) = (shown, png) {
            if asks.view {
                self.view_bytes(&path, png);
            } else if asks.save_it {
                self.save_picture(&path, &png);
            }
        }
        if let Some(v) = asks.use_seed {
            match EGraph::from_file(&v, &self.cat) {
                Ok(pic) => {
                    let took = self.tabs[self.cur].graph.take_seeds(&pic, &self.cat);
                    if took == 0 {
                        self.set_status("This workflow has none of the image's seeds (its nodes differ).", true);
                    } else {
                        self.sync_json();
                        self.set_status(
                            &format!(
                                "Set {} from the image, fixed.",
                                crate::words::count(took, "seed", "seeds")
                            ),
                            false,
                        );
                    }
                }
                Err(e) => self.set_status(&format!("Cannot read the image's workflow: {e}"), true),
            }
        }
        if let Some(v) = asks.open_graph {
            self.open_tab();
            self.open_value(None, &v);
            self.tab_mut().doc.saved = EGraph::default();
            self.opened_now();
        }
    }

    /// The tab's image, its size and name, and its buttons (or what to do to see one); answers what was clicked.
    fn image_shown(&self, ui: &mut egui::Ui) -> ImageAsks {
        let mut asks = ImageAsks::default();
        let Some((tex, size, path)) = &self.tab().image else {
            ui.label(
                RichText::new("Run the workflow to see its image here, or pick one in Outputs.").color(theme::faint()),
            );
            return asks;
        };
        let w = ui.available_width();
        let scale = (w / size[0] as f32).min(1.0);
        let (rect, shown) = ui.allocate_exact_size(
            vec2(size[0] as f32 * scale, size[1] as f32 * scale),
            egui::Sense::click(),
        );
        // a checkerboard under it, where a picture with an alpha lets it through
        checkerboard(ui.painter(), rect);
        egui::Image::new(tex).corner_radius(6).paint_at(ui, rect);
        let shown = shown.on_hover_cursor(egui::CursorIcon::ZoomIn).on_hover_text(path);
        asks.view = shown.clicked();
        ui.add_space(4.0);
        // the seeds that made it (read from the graph it carries, once per image)
        let seeds = self.image_seeds(ui.ctx(), path);
        let seeds = match seeds.as_slice() {
            [] => String::new(),
            [s] => format!("seed {s}   "),
            many => format!(
                "seeds {}   ",
                many.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ")
            ),
        };
        ui.label(
            RichText::new(format!(
                "{} × {}   {seeds}{}",
                size[0],
                size[1],
                path.rsplit('/').next().unwrap_or(path)
            ))
            .font(theme::mono(11.0))
            .color(theme::muted()),
        );
        ui.add_space(6.0);
        // (wrapped: the buttons never widen the panel)
        ui.horizontal_wrapped(|ui| {
            if self.tab().image_png.is_some()
                && ui
                    .button("View")
                    .on_hover_text("See the image at full size (or click it)")
                    .clicked()
            {
                asks.view = true;
            }
            let (label, tip) = save_words();
            if self.tab().image_png.is_some() && ui.button(label).on_hover_text(tip).clicked() {
                asks.save_it = true;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if self.tab().image_png.is_some()
                && ui
                    .button("Save as…")
                    .on_hover_text("Choose where to save the image")
                    .clicked()
            {
                asks.save_as = true;
            }
            if self.tab().image_png.is_some() && self.cat.contains_key("LoadImage") {
                asks.use_it = ui
                    .add_enabled(self.connected, egui::Button::new("Use as input"))
                    .on_hover_text("Upload it to the input folder for a new Load image node")
                    .clicked();
            }
            if let Some(v) = self
                .tab()
                .image_png
                .as_ref()
                .and_then(|(_, png)| crate::picture::graph(png))
            {
                if ui
                    .button("Open its workflow")
                    .on_hover_text("The workflow that made this image, as it was laid out")
                    .clicked()
                {
                    asks.open_graph = Some(v.clone());
                }
                if ui
                    .button("Use its seed")
                    .on_hover_text(
                        "Set this workflow's seeds to the ones that made this image, and keep them (fixed), to change something else and see what it does to the same image",
                    )
                    .clicked()
                {
                    asks.use_seed = Some(v);
                }
            }
        });
        asks
    }

    /// The seeds of the graph the tab's image carries (each once, in the graph's order), or none; worked out once
    /// for the image at `path`.
    fn image_seeds(&self, ctx: &egui::Context, path: &str) -> Vec<i64> {
        // (keyed by the PNG's length too: a name can come back with another picture)
        let Some((_, png)) = self.tab().image_png.as_ref() else {
            return vec![];
        };
        let key = egui::Id::new(("image seeds", path, png.len()));
        if let Some(s) = ctx.data(|d| d.get_temp::<Vec<i64>>(key)) {
            return s;
        }
        let mut seeds = vec![];
        if let Some(pic) = crate::picture::graph(png).and_then(|v| EGraph::from_file(&v, &self.cat).ok()) {
            for n in &pic.nodes {
                let Some(t) = n.spec(&self.cat) else { continue };
                for i in t.inputs.iter().filter(|i| crate::editor::is_seed(i)) {
                    if let Some(pixelago_protocol::Input::Num(v)) = n.lits.get(&i.name)
                        && !seeds.contains(v)
                    {
                        seeds.push(*v);
                    }
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(key, seeds.clone()));
        seeds
    }

    /// The JSON tab: the graph as text, edited and applied to the canvas.
    fn json_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.tab().json_dirty, egui::Button::new("Apply to canvas"))
                .clicked()
            {
                let t = self.tab().graph_text.clone();
                self.load_json(&t);
            }
            if self.tab().json_dirty {
                ui.label(RichText::new("edited").color(theme::faint()));
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            if ui
                .add(
                    egui::TextEdit::multiline(&mut self.tab_mut().graph_text)
                        .margin(crate::theme::FIELD_MARGIN)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(30),
                )
                .changed()
            {
                self.tab_mut().json_dirty = true;
            }
        });
    }
}

/// The button that saves an image out of the app, and its tooltip.
pub(super) fn save_words() -> (&'static str, &'static str) {
    if cfg!(target_arch = "wasm32") {
        ("Download", "Download the image")
    } else {
        (
            "Save copy",
            "Save a copy in the folder set in Preferences, Files (your Downloads folder unless set)",
        )
    }
}

/// Light and dark grey squares of 8 points over `rect`: what a transparent picture is seen against.
pub(super) fn checkerboard(p: &egui::Painter, rect: egui::Rect) {
    const CELL: f32 = 8.0;
    p.rect_filled(rect, 6.0, egui::Color32::from_gray(200));
    let dark = egui::Color32::from_gray(150);
    let (nx, ny) = (
        (rect.width() / CELL).ceil() as usize,
        (rect.height() / CELL).ceil() as usize,
    );
    for y in 0..ny {
        for x in (y % 2..nx).step_by(2) {
            let min = rect.min + vec2(x as f32 * CELL, y as f32 * CELL);
            p.rect_filled(
                egui::Rect::from_min_size(min, vec2(CELL, CELL)).intersect(rect),
                0.0,
                dark,
            );
        }
    }
}
