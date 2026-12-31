//! The Templates window: Pixelago's templates and the person's own (`crate::templates`), as cards with the picture
//! each made, its model family and name, a line about it, and whether its models are here. It opens for a new workflow
//! (unless turned off in Preferences), from the button beside the workflow tabs, the File menu and with its key (T). It
//! shows them by task (all, create, edit, upscale), searches, filters by family, to those whose models are here and to
//! the person's own (Custom), and sorts (recommended first, newest first, by name, by family). A click chooses a card
//! (as do the arrow keys); Open, a double-click or Enter opens a copy in the tab shown when it is new and empty, else in
//! a new tab; Open in current workflow adds it to the workflow shown, its outline following
//! the pointer until a click drops it there, selected (Esc lets it go). Save as template… (in the File menu) keeps the workflow shown as one of the person's own, with the
//! picture in the Image tab; their own can be deleted from a card's menu.

use std::collections::HashMap;

use egui::{Color32, CornerRadius, Rect, RichText, Sense, Stroke, pos2, vec2};

use super::App;
use crate::templates::{self, Task, Template};
use crate::theme;

/// A card's widest, and the space between cards.
const CARD_MAX: f32 = 260.0;
const GAP: f32 = 8.0;
/// The room round a card's text, over its line about it, and over what it says of its models.
const CARD_PAD: f32 = 10.0;
const ABOUT_GAP: f32 = 5.0;
const META_GAP: f32 = 6.0;
/// The most lines of a card's name, and of the line about it.
const NAME_ROWS: usize = 2;
const ABOUT_ROWS: usize = 3;

fn name_font() -> egui::FontId {
    theme::semibold(13.0)
}

fn about_font() -> egui::FontId {
    egui::FontId::proportional(12.0)
}

fn meta_font() -> egui::FontId {
    egui::FontId::proportional(11.5)
}

/// How tall the picture is on a card `w` wide.
fn picture_height(w: f32) -> f32 {
    (w * 0.56).round()
}

/// How tall a card `w` wide is: with room for the most it can say, so every card is one size, and stays it as others
/// are filtered out and as the engine's lists come.
fn card_height(ctx: &egui::Context, w: f32) -> f32 {
    let text = ctx.fonts_mut(|f| {
        NAME_ROWS as f32 * f.row_height(&name_font()).ceil()
            + ABOUT_ROWS as f32 * f.row_height(&about_font()).ceil()
            + f.row_height(&meta_font()).ceil()
    });
    (picture_height(w) + 2.0 * CARD_PAD + ABOUT_GAP + META_GAP + text).ceil()
}

/// A card's text, laid out.
struct Card {
    name: std::sync::Arc<egui::Galley>,
    meta: std::sync::Arc<egui::Galley>,
    about: std::sync::Arc<egui::Galley>,
}

/// The window's state: the templates (read when first shown), their pictures' textures, the search and the card
/// chosen with the keys, and the windows.
#[derive(Default)]
pub struct Templates {
    built_in: Vec<Template>,
    own: Vec<Template>,
    read: bool,
    pictures: HashMap<String, Option<(egui::TextureHandle, [usize; 2])>>,
    /// the Templates window is shown
    pub shown: bool,
    query: String,
    /// the task shown (None: every one)
    task: Option<Task>,
    /// the family shown ("" every one)
    family: String,
    /// the card chosen (its place in the order shown)
    sel: Option<usize>,
    /// the chosen card is scrolled into view
    reveal: bool,
    /// cards a row, as last drawn (for the arrow keys)
    cols: usize,
    /// frames until the search takes the keyboard (not in the frame of the key that opened the window, whose letter
    /// would be typed into it)
    focus: u8,
    /// the search field (the keys are the window's while it, or nothing, has them)
    search_id: Option<egui::Id>,
    save: Option<SaveDraft>,
    /// the own template a person asked to delete (asked again before it goes)
    delete: Option<String>,
    /// why the last save or delete failed
    error: String,
}

impl Templates {
    /// The pictures' textures freed (the graphics card failed: `gpu`); each is made again when shown.
    pub(super) fn free_textures(&mut self) {
        self.pictures.clear();
    }
}

/// Save as template…: what the window asks for.
struct SaveDraft {
    name: String,
    about: String,
    family: String,
    thumb: Option<Vec<u8>>,
    focus: bool,
}

/// The model family a graph uses: its diffusion model's, as the engine read it from the file (or as Pixelago's own
/// download list has it).
fn family(g: &crate::editor::EGraph, families: &HashMap<String, Result<String, String>>) -> String {
    g.nodes
        .iter()
        .filter(|n| n.kind == "LoadDiffusionModel")
        .find_map(|n| {
            let Some(pixelago_protocol::Input::Text(f)) = n.lits.get("file") else {
                return None;
            };
            families
                .get(f)
                .and_then(|r| r.clone().ok())
                .or_else(|| pixelago_protocol::models::listed_for(f).map(|l| l.1.to_string()))
        })
        .unwrap_or_default()
}

/// What a card says of the model files a template lacks: the size Pixelago downloads, and how many the person has to
/// get (a licence to accept first, or no address known).
fn models_line(missing: &[&str]) -> String {
    use pixelago_protocol::models::fetchable;
    if missing.is_empty() {
        return "Installed".into();
    }
    let bytes: u64 = missing.iter().filter_map(|f| fetchable(f)).map(|d| d.size).sum();
    let by_hand = missing.iter().filter(|f| fetchable(f).is_none()).count();
    let hand = format!("{} by hand", crate::words::count(by_hand, "file", "files"));
    match (bytes, by_hand) {
        (0, _) => hand,
        (b, 0) => format!("{} to download", gb(b)),
        (b, _) => format!("{} to download + {hand}", gb(b)),
    }
}

/// GB, for a card.
fn gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / 1e9)
}

impl App {
    /// Every template: the built-in ones, then the person's own.
    pub(super) fn all_templates(&mut self) -> Vec<Template> {
        self.templates_read();
        self.tpl.built_in.iter().chain(&self.tpl.own).cloned().collect()
    }

    fn templates_read(&mut self) {
        if !self.tpl.read {
            self.tpl.read = true;
            self.tpl.built_in = templates::built_in();
            self.tpl.own = templates::load_own();
        }
    }

    /// A template's picture as a texture (made once).
    fn template_picture(&mut self, ctx: &egui::Context, t: &Template) -> Option<(egui::TextureId, [usize; 2])> {
        let e = self.tpl.pictures.entry(t.key()).or_insert_with(|| {
            let img = image::load_from_memory_with_format(t.thumb.as_deref()?, image::ImageFormat::Png)
                .ok()?
                .to_rgb8();
            let size = [img.width() as usize, img.height() as usize];
            Some((
                ctx.load_texture(
                    format!("template {}", t.key()),
                    egui::ColorImage::from_rgb(size, img.as_raw()),
                    egui::TextureOptions::LINEAR,
                ),
                size,
            ))
        });
        e.as_ref().map(|(h, s)| (h.id(), *s))
    }

    /// What a card says of a template's models: here, or how much there is to download and how many files the person
    /// has to get themselves (once the engine's lists are known; nothing before). With whether all are here.
    fn models_state(&mut self, t: &Template) -> Option<(String, bool)> {
        let mut missing = Vec::new();
        let files = t.models();
        for f in &files {
            let folder = f.split('/').next().unwrap_or_default().to_string();
            self.shared.want_files.insert(folder.clone());
            let list = self.shared.files.get(&folder)?;
            if !list.iter().any(|n| n == f) {
                missing.push(f.as_str());
            }
        }
        if files.is_empty() || !self.connected {
            return None;
        }
        Some((models_line(&missing), missing.is_empty()))
    }

    /// Each model file a template names: its name, its size (where known), whether it is here (None while the engine's
    /// list is not known), and whether Pixelago can download it.
    fn model_lines(&mut self, t: &Template) -> Vec<(String, Option<String>, Option<bool>, bool)> {
        t.models()
            .into_iter()
            .map(|f| {
                let folder = f.split('/').next().unwrap_or_default().to_string();
                let here = self
                    .shared
                    .files
                    .get(&folder)
                    .filter(|_| self.connected)
                    .map(|l| l.contains(&f));
                // (its size on the engine, else as Pixelago's download list has it)
                let on_engine = self
                    .files
                    .models
                    .entries
                    .iter()
                    .flatten()
                    .find(|e| e.path == f && !e.dir)
                    .map(|e| e.size);
                let size = on_engine
                    .or_else(|| pixelago_protocol::models::known(&f).map(|d| d.size))
                    .map(gb);
                let can = pixelago_protocol::models::fetchable(&f).is_some();
                (f.rsplit('/').next().unwrap_or(&f).to_string(), size, here, can)
            })
            .collect()
    }

    /// Opens a copy of `t` in a new tab (or the untitled, untouched one shown).
    fn open_template(&mut self, t: &Template) {
        self.open_tab();
        self.load_json(&t.graph.to_string());
        // (a template as it comes has nothing to save)
        self.tab_mut().doc.saved = self.tab_mut().graph.clone();
        self.opened_now();
        self.set_status(&format!("Opened the template {}.", t.name), false);
    }

    /// Adds a copy of `t` to the workflow shown: its outline follows the pointer on the canvas until a click drops it
    /// there (`placed`), selected; Esc lets it go. Into an empty, untouched workflow it simply opens.
    pub(super) fn open_template_here(&mut self, t: &Template) {
        if self.tab().graph.nodes.is_empty() {
            self.open_template(t);
            return;
        }
        let mut part = match crate::editor::EGraph::from_file(&t.graph, &self.cat) {
            Ok(p) if !p.nodes.is_empty() => p,
            Ok(_) => return,
            Err(e) => {
                self.set_status(&format!("Cannot add the template: {e}"), true);
                return;
            }
        };
        let min = part.nodes.iter().fold(pos2(f32::MAX, f32::MAX), |m, n| m.min(n.pos));
        // (as large as they will be: with the inputs their models' families give them, and measured on a canvas of their
        // own, since the pictures and texts of the one shown are kept by its nodes' numbers, which these share)
        self.resolve_in(&mut part);
        let canvas = crate::canvas::Canvas::default();
        let mut boxes: Vec<Rect> = part
            .nodes
            .iter()
            .map(|n| Rect::from_min_size(n.pos, canvas.size(n, &self.cat)))
            .collect();
        boxes.extend(part.groups.iter().map(|g| g.rect));
        boxes.extend(part.notes.iter().map(|n| n.rect));
        let boxes = boxes.into_iter().map(|r| r.translate(-min.to_vec2())).collect();
        self.tab_mut().canvas.placing = Some(crate::canvas::Placing {
            name: t.name.clone(),
            boxes,
            file: t.graph.clone(),
        });
        self.set_status(
            &format!("Click on the canvas where {} goes (Esc to cancel).", t.name),
            false,
        );
    }

    /// A template dropped on the canvas: its nodes added there, selected (one step to undo).
    pub(super) fn place_template(&mut self, at: egui::Pos2, pl: crate::canvas::Placing) {
        match self.tabs[self.cur].graph.paste(&pl.file, at, &self.cat) {
            Ok(ids) if !ids.is_empty() => {
                self.tab_mut().canvas.selected = ids.iter().copied().collect();
                self.set_status(&format!("Added the template {} ({} nodes).", pl.name, ids.len()), false);
                self.sync_json();
                self.tab_mut().look_for_models = true;
            }
            Ok(_) => {}
            Err(e) => self.set_status(&format!("Cannot add the template: {e}"), true),
        }
    }

    /// The workflow a test run opens when it names none: MOSS-Image's text to image.
    pub(super) fn first_template(&mut self) -> String {
        templates::built_in()
            .iter()
            .find(|t| t.family == "MOSS-Image")
            .map(|t| t.graph.to_string())
            .unwrap_or_default()
    }

    /// Save as template…: opens the window for the workflow shown.
    pub(super) fn show_save_template(&mut self) {
        self.templates_read();
        let thumb = self
            .tab()
            .image_png
            .as_ref()
            .and_then(|(_, png)| templates::thumbnail(png));
        self.tpl.error.clear();
        self.tpl.save = Some(SaveDraft {
            name: self.tab().doc.name.clone().unwrap_or_default(),
            about: String::new(),
            family: family(&self.tab().graph, &self.shared.families),
            thumb,
            focus: true,
        });
    }

    /// Shows the Templates window, or hides it.
    pub(super) fn show_templates(&mut self, on: bool) {
        if on && !self.tpl.shown {
            self.tpl.sel = None;
            self.tpl.focus = 2;
        }
        self.tpl.shown = on;
    }

    /// A new workflow (the tabs' +, New workflow, its key): an empty tab, and the templates to start from (unless
    /// turned off in Preferences).
    pub(super) fn new_workflow(&mut self) {
        self.new_tab();
        if self.shell.settings.templates_on_new {
            self.show_templates(true);
        }
    }

    /// Whether a template's models are all here (true where it names none; false while the engine's lists are not
    /// known).
    fn installed(&mut self, t: &Template) -> bool {
        t.models().is_empty() || self.models_state(t).is_some_and(|(_, ok)| ok)
    }

    /// The templates the window shows, in its order: Pixelago's and the person's own together (only their own with
    /// Custom), as searched, filtered and sorted.
    fn templates_shown(&mut self) -> Vec<Template> {
        let q = squashed(&self.tpl.query);
        let (family, task) = (self.tpl.family.clone(), self.tpl.task);
        let only = self.shell.settings.templates_installed && self.connected;
        let custom = self.shell.settings.templates_custom;
        let sort = self.shell.settings.template_sort.clone();
        let list: Vec<Template> = if custom {
            self.tpl.own.clone()
        } else {
            self.tpl.built_in.iter().chain(&self.tpl.own).cloned().collect()
        };
        let mut v: Vec<(usize, Template)> = Vec::new();
        for (k, t) in list.into_iter().enumerate() {
            if found(&q, &format!("{} {} {}", t.title(), t.about, t.details))
                && task.is_none_or(|k| t.task == k)
                && (family.is_empty() || t.family == family)
                && (!only || self.installed(&t))
            {
                v.push((k, t));
            }
        }
        match sort.as_str() {
            "name" => v.sort_by_key(|(_, t)| t.name.to_lowercase()),
            "family" => v.sort_by_key(|(_, t)| (t.family.to_lowercase(), t.name.to_lowercase())),
            // (of those added at once, in the recommended order)
            "newest" => v.sort_by_key(|(k, t)| (std::cmp::Reverse(t.added), *k)),
            // the person's own (the newest first), then Pixelago's as it lists them
            _ => v.sort_by_key(|(k, t)| (!t.own, std::cmp::Reverse(if t.own { t.added } else { 0 }), *k)),
        }
        // (searched: those whose title has the words before those that only mention them)
        v.sort_by_key(|(_, t)| !found(&q, &t.title()));
        v.into_iter().map(|(_, t)| t).collect()
    }

    /// The arrow keys move the chosen card (Up from the top row goes back to the search), Enter opens it (or the
    /// first card), Esc closes the window. Answers the template to open.
    fn template_keys(
        &mut self,
        ctx: &egui::Context,
        n: usize,
        first: Option<&Template>,
        all: &[Template],
    ) -> Option<Template> {
        use egui::{Key, Modifiers};
        let focused = ctx.memory(|m| m.focused());
        if egui::Popup::is_any_open(ctx)
            || self.tpl.save.is_some()
            || self.tpl.delete.is_some()
            || (focused.is_some() && focused != self.tpl.search_id)
        {
            return None;
        }
        let cols = self.tpl.cols.max(1);
        let take = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let mut moved = true;
        let sel = self.tpl.sel;
        if take(Key::ArrowDown) && n > 0 {
            self.tpl.sel = Some(match sel {
                None => 0,
                Some(k) if k + cols < n => k + cols,
                Some(k) => k,
            });
        } else if take(Key::ArrowUp) {
            self.tpl.sel = match sel {
                Some(k) if k >= cols => Some(k - cols),
                _ => None,
            };
        } else if sel.is_some() && take(Key::ArrowRight) {
            self.tpl.sel = sel.map(|k| (k + 1).min(n.saturating_sub(1)));
        } else if sel.is_some() && take(Key::ArrowLeft) {
            self.tpl.sel = sel.map(|k| k.saturating_sub(1));
        } else {
            moved = false;
        }
        if moved {
            self.tpl.reveal = true;
        }
        if take(Key::Enter) {
            return match self.tpl.sel {
                Some(k) => all.get(k).cloned(),
                None => first.cloned(),
            };
        }
        if take(Key::Escape) {
            self.show_templates(false);
        }
        None
    }

    /// The Templates window, when shown.
    pub(super) fn templates_window(&mut self, ctx: &egui::Context) {
        if !self.tpl.shown {
            return;
        }
        self.templates_read();
        let all = self.templates_shown();
        if self.tpl.sel.is_some_and(|k| k >= all.len()) {
            self.tpl.sel = None;
        }
        // the template to open, and whether into the workflow shown
        let mut go: Option<(Template, bool)> = self
            .template_keys(ctx, all.len(), all.first(), &all)
            .map(|t| (t, false));
        let mut families: Vec<String> = self
            .tpl
            .built_in
            .iter()
            .chain(&self.tpl.own)
            .map(|t| t.family.clone())
            .filter(|f| !f.is_empty())
            .collect();
        families.sort_by_key(|f| f.to_lowercase());
        families.dedup();
        let screen = ctx.content_rect();
        let size = vec2(
            (screen.width() - 80.0).clamp(360.0, 1100.0),
            (screen.height() - 100.0).clamp(300.0, 780.0),
        );
        let mut open = self.tpl.shown;
        let connected = self.connected;
        let shown = egui::Window::new("Templates")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(size)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                // the tasks, and the search at the right
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 32.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let tasks = std::iter::once((None, "All")).chain(Task::ALL.map(|(t, _, n)| (Some(t), n)));
                        for (task, name) in tasks {
                            let text = RichText::new(name).font(theme::semibold(13.0));
                            let b = theme::selectable(self.tpl.task == task, text).min_size(vec2(0.0, 28.0));
                            if ui.add(b).clicked() && self.tpl.task != task {
                                self.tpl.task = task;
                                self.tpl.sel = None;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let before = self.tpl.query.clone();
                            let w = ui.available_width().min(280.0);
                            let r = ui
                                .allocate_ui(vec2(w, 32.0), |ui| {
                                    theme::search(ui, &mut self.tpl.query, "Search templates")
                                })
                                .inner;
                            self.tpl.search_id = Some(r.id);
                            if self.tpl.focus > 0 {
                                self.tpl.focus -= 1;
                                if self.tpl.focus == 0 {
                                    r.request_focus();
                                }
                            }
                            if self.tpl.query != before {
                                self.tpl.sel = None;
                            }
                        });
                    },
                );
                // the family, the order, only those whose models are here, the person's own
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 32.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let shown = if self.tpl.family.is_empty() {
                            "Every family".to_string()
                        } else {
                            self.tpl.family.clone()
                        };
                        egui::ComboBox::from_id_salt("template family")
                            .selected_text(shown)
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .add(theme::selectable(self.tpl.family.is_empty(), "Every family"))
                                    .clicked()
                                {
                                    self.tpl.family.clear();
                                    self.tpl.sel = None;
                                }
                                for f in &families {
                                    if ui.add(theme::selectable(self.tpl.family == *f, f.as_str())).clicked() {
                                        self.tpl.family = f.clone();
                                        self.tpl.sel = None;
                                    }
                                }
                            });
                        let s = &mut self.shell.settings;
                        let sorts = [("recommended", "Recommended"), ("newest", "Newest"), ("name", "Name"), ("family", "Family")];
                        let cur = sorts
                            .iter()
                            .find(|(k, _)| *k == s.template_sort)
                            .map_or("Recommended", |(_, n)| n);
                        let mut changed = false;
                        egui::ComboBox::from_id_salt("template sort")
                            .selected_text(cur)
                            .width(120.0)
                            .show_ui(ui, |ui| {
                                for (k, n) in sorts {
                                    if ui.add(theme::selectable(s.template_sort == k, n)).clicked() {
                                        s.template_sort = k.into();
                                        changed = true;
                                    }
                                }
                            });
                        ui.add_space(4.0);
                        changed |= ui
                            .add_enabled(
                                connected,
                                egui::Checkbox::new(&mut s.templates_installed, "Only installed"),
                            )
                            .on_hover_text("Only the templates whose models are all in the engine's models folder")
                            .on_disabled_hover_text("Connect to an engine to know which models it has")
                            .changed();
                        changed |= ui
                            .checkbox(&mut s.templates_custom, "Custom")
                            .on_hover_text("Only your own templates (File, Save as template… keeps one)")
                            .changed();
                        if changed {
                            self.tpl.sel = None;
                            self.store_settings();
                        }
                    },
                );
                ui.add_space(4.0);
                // the cards, then the buttons for the one chosen
                let cards_h = (ui.available_height() - 46.0).max(100.0);
                // (the scroll bar's room is kept whether or not it shows: it slides in and out, and the cards would
                // change size with it)
                let cards_w = ui.available_width() - ui.spacing().scroll.allocated_width();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(cards_h)
                    .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = GAP;
                    if let Some((k, open)) = self.template_grid(ui, &all, cards_w) {
                        self.tpl.sel = Some(k);
                        if open {
                            go = Some((all[k].clone(), false));
                        }
                    }
                    if all.is_empty() {
                        let why = if self.shell.settings.templates_custom && self.tpl.own.is_empty() {
                            "You have no templates of your own yet: File, Save as template… keeps the workflow shown as one."
                        } else {
                            "No template matches."
                        };
                        ui.label(RichText::new(why).color(theme::faint()).size(12.0));
                    }
                });
                ui.separator();
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 32.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let chosen = self.tpl.sel.and_then(|k| all.get(k));
                        let why = "Choose a template first (click it)";
                        if ui
                            .add_enabled(chosen.is_some(), theme::primary("Open"))
                            .on_hover_text("Open a copy in a new workflow (double-click or Enter does too)")
                            .on_disabled_hover_text(why)
                            .clicked()
                            && let Some(t) = chosen
                        {
                            go = Some((t.clone(), false));
                        }
                        if ui
                            .add_enabled(chosen.is_some(), theme::ghost("Open in current workflow"))
                            .on_hover_text("Add it to the workflow shown: it follows the pointer until you click where it goes")
                            .on_disabled_hover_text(why)
                            .clicked()
                            && let Some(t) = chosen
                        {
                            go = Some((t.clone(), true));
                        }
                        if let Some(t) = chosen {
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t.title())
                                            .color(theme::muted())
                                            .size(12.0),
                                    )
                                    .truncate(),
                                );
                            });
                        }
                    },
                );
            });
        crate::theme::close_hover(ctx, &shown);
        self.tpl.reveal = false;
        if !open {
            self.show_templates(false);
        }
        if let Some((t, here)) = go {
            self.show_templates(false);
            if here {
                self.open_template_here(&t);
            } else {
                self.open_template(&t);
            }
        }
    }

    /// Cards in rows, as the Gallery's cells: as many as fit at most CARD_MAX wide each, widened so a row spans
    /// `width`; every card one size, whichever are shown. Answers the card clicked (its place in the window), and
    /// whether it was double-clicked (to open it).
    fn template_grid(&mut self, ui: &mut egui::Ui, list: &[Template], width: f32) -> Option<(usize, bool)> {
        let cols = (((width + GAP) / (CARD_MAX + GAP)).ceil() as usize).max(1);
        self.tpl.cols = cols;
        let w = ((width - GAP * (cols - 1) as f32) / cols as f32).floor();
        let h = card_height(ui.ctx(), w);
        let mut open = None;
        for (n, row) in list.chunks(cols).enumerate() {
            let cards: Vec<Card> = row.iter().map(|t| self.card(ui, t, w)).collect();
            let (rr, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
            let at = n * cols;
            let chosen = self.tpl.sel.filter(|k| (at..at + row.len()).contains(k));
            if chosen.is_some() && self.tpl.reveal {
                ui.scroll_to_rect(rr, None);
            }
            if !ui.is_rect_visible(rr) {
                continue;
            }
            for (k, (t, c)) in row.iter().zip(cards).enumerate() {
                let r = Rect::from_min_size(rr.min + vec2(k as f32 * (w + GAP), 0.0), vec2(w, h));
                if let Some(twice) = self.paint_card(ui, t, c, r, chosen == Some(at + k)) {
                    open = Some((at + k, twice));
                }
            }
        }
        open
    }

    /// A card's text laid out at width `w`: cut to the lines `card_height` has room for.
    fn card(&mut self, ui: &egui::Ui, t: &Template, w: f32) -> Card {
        let pad = CARD_PAD;
        let state = self.models_state(t);
        let p = ui.painter();
        let mut job = egui::text::LayoutJob::simple(t.title(), name_font(), theme::text(), w - 2.0 * pad);
        job.wrap.max_rows = NAME_ROWS;
        let name = p.layout_job(job);
        let mut job = egui::text::LayoutJob::single_section(
            t.about.clone(),
            egui::TextFormat {
                font_id: about_font(),
                color: theme::text_body(),
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping {
            max_width: w - 2.0 * pad,
            max_rows: ABOUT_ROWS,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        let about = p.layout_job(job);
        let mut meta = egui::text::LayoutJob::default();
        let small = |c: Color32| egui::TextFormat {
            font_id: meta_font(),
            color: c,
            ..Default::default()
        };
        if let Some((s, here)) = &state {
            meta.append(s, 0.0, small(if *here { theme::OK } else { theme::muted() }));
        }
        meta.wrap = egui::text::TextWrapping::truncate_at_width(w - 2.0 * pad);
        let meta = p.layout_job(meta);
        Card { name, meta, about }
    }

    /// Paints a card in `r`: the picture, the name, the family and its models' state, the line about it. Answers
    /// the template when it is clicked.
    fn paint_card(&mut self, ui: &mut egui::Ui, t: &Template, c: Card, r: Rect, chosen: bool) -> Option<bool> {
        let resp = ui.interact(r, ui.id().with(("template card", t.key())), Sense::click());
        let p = ui.painter().clone();
        let hover = resp.hovered();
        let edge = if chosen {
            Stroke::new(2.0, theme::accent())
        } else if hover {
            Stroke::new(1.0, theme::hair_strong())
        } else {
            Stroke::new(1.0, theme::hair())
        };
        p.rect(
            r,
            8.0,
            if hover || chosen {
                theme::raised()
            } else {
                theme::field()
            },
            edge,
            egui::StrokeKind::Inside,
        );
        // the picture, filling its band (cut to it, centred), its top corners rounded with the card's
        let band = Rect::from_min_size(r.min, vec2(r.width(), picture_height(r.width()))).shrink(1.0);
        let corners = CornerRadius {
            nw: 7,
            ne: 7,
            sw: 0,
            se: 0,
        };
        match self.template_picture(ui.ctx(), t) {
            Some((id, [tw, th])) => {
                let (tw, th) = (tw as f32, th as f32);
                let (want, have) = (band.width() / band.height(), tw / th);
                let uv = if have > want {
                    let f = want / have;
                    Rect::from_min_max(pos2((1.0 - f) / 2.0, 0.0), pos2((1.0 + f) / 2.0, 1.0))
                } else {
                    let f = have / want;
                    Rect::from_min_max(pos2(0.0, (1.0 - f) / 2.0), pos2(1.0, (1.0 + f) / 2.0))
                };
                p.add(egui::epaint::RectShape::filled(band, corners, Color32::WHITE).with_texture(id, uv));
            }
            None => {
                p.rect_filled(band, corners, theme::raised_hi());
                crate::icons::paint(&p, band.center(), crate::icons::Icon::Image, theme::faint(), 28.0);
            }
        }
        let mut y = band.bottom() + CARD_PAD;
        let x = r.left() + CARD_PAD;
        let (nh, mh) = (c.name.size().y, c.meta.size().y);
        p.galley(pos2(x, y), c.name, theme::text());
        y += nh + ABOUT_GAP;
        p.galley(pos2(x, y), c.about, theme::text_body());
        // (along the card's foot, so a row's line up)
        p.galley(pos2(x, r.bottom() - CARD_PAD - mh), c.meta, theme::muted());
        let models = self.model_lines(t);
        let resp = if !t.own && models.is_empty() && t.details.is_empty() {
            resp
        } else {
            resp.on_hover_ui(|ui| {
                if t.own {
                    ui.label("Right-click to delete");
                }
                if !t.details.is_empty() {
                    ui.set_max_width(420.0);
                    ui.label(&t.details);
                }
                if !models.is_empty() {
                    if t.own || !t.details.is_empty() {
                        ui.add_space(4.0);
                    }
                    ui.label(RichText::new("Models").size(11.5).color(theme::muted()));
                    for (file, size, here, can) in &models {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new(file).font(theme::mono(11.0)).color(theme::text()));
                            if let Some(s) = size {
                                ui.label(RichText::new(s).size(11.0).color(theme::faint()));
                            }
                            match here {
                                Some(true) => ui.label(RichText::new("installed").size(11.0).color(theme::OK)),
                                Some(false) if !can => {
                                    ui.label(RichText::new("to get by hand").size(11.0).color(theme::WARN))
                                }
                                Some(false) => ui.label(RichText::new("to download").size(11.0).color(theme::muted())),
                                None => ui.label(""),
                            };
                        });
                    }
                }
            })
        };
        if t.own {
            resp.context_menu(|ui| {
                if ui.button("Delete…").clicked() {
                    self.tpl.delete = Some(t.name.clone());
                    ui.close();
                }
            });
        }
        if resp.double_clicked() {
            Some(true)
        } else {
            resp.clicked().then_some(false)
        }
    }

    /// The Save as template window, and the question before deleting one.
    pub(super) fn template_windows(&mut self, ctx: &egui::Context) {
        if let Some(name) = self.tpl.delete.clone() {
            let (mut yes, mut no) = (false, false);
            egui::Window::new("Delete the template?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "“{name}” and its image go for good. Workflows opened from it are not changed."
                        ))
                        .color(theme::text_body()),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        yes = ui.add(theme::primary("Delete")).clicked();
                        no = ui.add(theme::ghost("Cancel")).clicked();
                    });
                });
            if yes {
                match templates::delete_own(&name) {
                    Ok(()) => {
                        for t in self.tpl.own.iter().filter(|t| t.name == name) {
                            self.tpl.pictures.remove(&t.key());
                        }
                        self.tpl.own.retain(|t| t.name != name);
                        self.set_status(&format!("Deleted the template {name}."), false);
                    }
                    Err(e) => self.set_status(&format!("Cannot delete the template: {e}"), true),
                }
            }
            if yes || no {
                self.tpl.delete = None;
            }
        }
        let Some(d) = &mut self.tpl.save else { return };
        let mut open = true;
        let (mut save, mut cancel) = (false, false);
        let taken = self.tpl.own.iter().any(|t| t.name == d.name.trim());
        let error = self.tpl.error.clone();
        let shown = egui::Window::new("Save as template")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                let small = |ui: &mut egui::Ui, t: &str, c| {
                    ui.add(egui::Label::new(RichText::new(t).color(c).size(12.0)).wrap())
                };
                small(
                    ui,
                    "Keeps this workflow in Templates, to open copies of. The template stays as it is now.",
                    theme::text_body(),
                );
                ui.add_space(8.0);
                egui::Grid::new("template fields")
                    .num_columns(2)
                    .spacing(vec2(10.0, 8.0))
                    .show(ui, |ui| {
                        ui.label("Name");
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut d.name)
                                .margin(crate::theme::FIELD_MARGIN)
                                .desired_width(280.0)
                                .hint_text("Portrait with a LoRA"),
                        );
                        if d.focus {
                            r.request_focus();
                            d.focus = false;
                        }
                        save = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.end_row();
                        ui.label("Models");
                        ui.add(
                            egui::TextEdit::singleline(&mut d.family)
                                .margin(crate::theme::FIELD_MARGIN)
                                .desired_width(280.0)
                                .hint_text("MOSS-Image"),
                        );
                        ui.end_row();
                        ui.label("About");
                        ui.add(
                            egui::TextEdit::multiline(&mut d.about)
                                .margin(crate::theme::FIELD_MARGIN)
                                .desired_rows(2)
                                .desired_width(280.0)
                                .hint_text("What it makes, what to change first (optional)"),
                        );
                        ui.end_row();
                    });
                ui.add_space(6.0);
                small(
                    ui,
                    if d.thumb.is_some() {
                        "It uses the image in the Image tab."
                    } else {
                        "There is no image in the Image tab: the template is kept without one (run it first to have one)."
                    },
                    theme::muted(),
                );
                if taken {
                    small(ui, "You have a template of this name: saving replaces it.", theme::WARN);
                }
                if !error.is_empty() {
                    small(ui, &format!("It was not saved: {error}."), theme::err_text());
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let label = if taken { "Replace" } else { "Save" };
                    save |= ui
                        .add_enabled(!d.name.trim().is_empty(), theme::primary(label))
                        .clicked();
                    cancel = ui.add(theme::ghost("Cancel")).clicked();
                });
            });
        crate::theme::close_hover(ctx, &shown);
        if save && !d.name.trim().is_empty() {
            let t = &self.tabs[self.cur];
            let graph = serde_json::to_value(t.canvas.stacked(&t.graph).to_file(&self.cat)).unwrap_or_default();
            let t = Template {
                name: d.name.trim().to_string(),
                family: d.family.trim().to_string(),
                about: d.about.trim().to_string(),
                details: String::new(),
                task: Task::of(&graph),
                graph,
                thumb: d.thumb.clone(),
                own: true,
                added: templates::now_secs(),
            };
            match templates::save_own(&t) {
                Ok(()) => {
                    self.tpl.pictures.remove(&t.key());
                    self.tpl.own.retain(|o| o.name != t.name);
                    self.tpl.own.push(t.clone());
                    self.tpl.own.sort_by_key(|t| t.name.to_lowercase());
                    self.tpl.save = None;
                    self.set_status(&format!("Saved the template {}.", t.name), false);
                }
                Err(e) => self.tpl.error = e,
            }
            return;
        }
        if !open || cancel {
            self.tpl.save = None;
        }
    }
}

/// The words of `text` as a search compares them: in small letters, without punctuation ("FLUX.2 Klein": flux2, klein).
fn squashed(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect()
        })
        .filter(|w: &String| !w.is_empty())
        .collect()
}

/// Whether `text` has every word of the search `q` (`squashed`), in any order. A word may be part of one ("paint" in
/// "Inpaint"), or several run together ("seedvr27b" for "SeedVR2 7B").
fn found(q: &[String], text: &str) -> bool {
    let words = squashed(text);
    q.iter().all(|q| {
        words.iter().any(|w| w.contains(q.as_str()))
            || (0..words.len()).any(|i| words[i..].concat().starts_with(q.as_str()))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{App, Test, shell::Shell};
    use super::*;
    use crate::settings::Settings;

    fn app() -> App {
        let mut a = App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        a.templates_read();
        // (not the person's own, whatever the machine has)
        a.tpl.own.clear();
        a
    }

    /// What a card says of files that lack: the size Pixelago downloads, and apart from it those it cannot.
    #[test]
    fn a_card_says_what_there_is_to_download() {
        let all = templates::built_in();
        let line = |title: &str| {
            let files = all.iter().find(|t| t.title() == title).unwrap().models();
            models_line(&files.iter().map(String::as_str).collect::<Vec<_>>())
        };
        assert_eq!(models_line(&[]), "Installed");
        assert_eq!(line("Z-Image · Text to image"), "14.6 GB to download");
        assert_eq!(
            line("FLUX.2 Klein · Text to image"),
            "8.9 GB to download + 1 file by hand"
        );
        assert_eq!(models_line(&["loras/mine.safetensors"]), "1 file by hand");
    }

    /// Recommended keeps Pixelago's order, the person's own before it; a task leaves only its own.
    #[test]
    fn templates_are_shown_by_task_and_as_recommended() {
        let mut a = app();
        let mut own = templates::built_in().remove(3);
        own.own = true;
        own.name = "Mine".into();
        a.tpl.own.push(own);
        let shown = a.templates_shown();
        assert_eq!(shown[0].name, "Mine");
        assert_eq!(shown[1].title(), "Z-Image · Text to image");
        assert_eq!(shown.len(), a.tpl.built_in.len() + 1);
        for (task, _, _) in Task::ALL {
            a.tpl.task = Some(task);
            let shown = a.templates_shown();
            assert!(!shown.is_empty() && shown.iter().all(|t| t.task == task));
        }
    }

    /// Words are found in any order and however they are punctuated, those in a title first.
    #[test]
    fn the_search_finds_words_in_any_order_and_without_their_punctuation() {
        let mut a = app();
        let mut search = |q: &str| -> Vec<String> {
            a.tpl.query = q.into();
            a.templates_shown().iter().map(|t| t.title()).collect()
        };
        let qwen = search("Qwen-Image");
        assert!(
            qwen.len() >= 5 && qwen[..5].iter().all(|t| t.starts_with("Qwen-Image")),
            "{qwen:?}"
        );
        for q in [
            "qwen image",
            "image qwen",
            "  QWEN  image ",
            "qwenimage",
            "qwen image 2.1",
        ] {
            let got = search(q);
            assert_eq!(got[..5], qwen[..5], "{q}");
        }
        for (q, title) in [
            ("flux2 inpaint", "FLUX.2 Klein · Inpaint"),
            ("flux 2 klein", "FLUX.2 Klein · Inpaint"),
            ("paint klein", "FLUX.2 Klein · Inpaint"),
            ("zimage", "Z-Image · Text to image"),
            ("z image", "Z-Image · Text to image"),
            ("text z-image", "Z-Image · Text to image"),
            ("seedvr27b", "SeedVR2 · Upscale an image"),
        ] {
            assert!(search(q).iter().any(|t| t == title), "{q}");
        }
        assert!(search("qwen seedvr2").is_empty());
        let all = search("");
        assert_eq!(search(" - "), all, "punctuation alone looks for nothing");
    }

    /// A card is one size whichever others are shown: its text, at its longest, fits the height every card has.
    #[test]
    fn every_cards_text_fits_the_one_size() {
        let mut a = app();
        let mut long = templates::built_in().remove(0);
        long.name = "A name far longer than a card is wide ".repeat(6);
        long.about = "A line about it that goes on and on ".repeat(12);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            for w in [180.0, 220.0, 260.0] {
                let room = card_height(ui.ctx(), w) - picture_height(w) - 2.0 * CARD_PAD - ABOUT_GAP - META_GAP;
                for t in templates::built_in().iter().chain([&long]) {
                    let c = a.card(ui, t, w);
                    let meta = ui.ctx().fonts_mut(|f| f.row_height(&meta_font()));
                    let used = c.name.size().y + c.about.size().y + meta;
                    assert!(used <= room + 0.5, "{} at {w}: {used} in {room}", t.title());
                }
            }
        });
    }
}
