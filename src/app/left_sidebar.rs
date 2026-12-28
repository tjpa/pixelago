//! The left sidebar: a rail of icon tabs (Nodes, Models, Inputs, Workflows, Variables, Assistant) beside a panel showing the chosen one. Clicking
//! the shown tab folds the panel away (the rail stays); clicking any tab opens it again. The tab and whether the panel
//! is open are kept in the settings.
//!
//! - Nodes: the engine's catalog, searchable; a click adds the node.
//! - Models: the model files the engine can load, a section for each folder its nodes name (diffusion models, text
//!   encoders, VAE, LoRAs), searchable; for browsing.
//! - Workflows: the graphs saved in the engine's graphs folder, searchable; the open ones are marked, and a click
//!   opens one in its own tab (or shows its tab when it is open).
//!
//! The Templates window is not here: File, Templates… and T show it.

use egui::{Color32, Pos2, RichText, Sense, Stroke, pos2, vec2};
use pixelago_protocol::ClientMsg;

use super::App;
use crate::icons::Icon;
use crate::theme;

/// The rails' sizes: the icon, the square of each tab, the rail's width.
pub(super) fn rail_sizes() -> (f32, f32, f32) {
    (24.0, 40.0, 52.0)
}

#[derive(Default)]
pub struct LeftSidebar {
    models_query: String,
    graphs_query: String,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tab {
    Nodes,
    Models,
    Inputs,
    Workflows,
    Variables,
    Assistant,
}

impl Tab {
    pub(super) const ALL: [Tab; 6] = [
        Tab::Nodes,
        Tab::Models,
        Tab::Inputs,
        Tab::Workflows,
        Tab::Variables,
        Tab::Assistant,
    ];

    pub(super) fn key(self) -> &'static str {
        match self {
            Tab::Nodes => "nodes",
            Tab::Models => "models",
            Tab::Inputs => "inputs",
            Tab::Workflows => "workflows",
            Tab::Variables => "variables",
            Tab::Assistant => "assistant",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Tab::Nodes => "Nodes",
            Tab::Models => "Models",
            Tab::Inputs => "Inputs",
            Tab::Workflows => "Workflows",
            Tab::Variables => "Variables",
            Tab::Assistant => "Assistant",
        }
    }

    /// The panel shown for a kept key.
    fn from_key(k: &str) -> Tab {
        Tab::ALL.into_iter().find(|t| t.key() == k).unwrap_or(Tab::Nodes)
    }
}

/// A tab's icon.
fn icon(p: &egui::Painter, c: Pos2, tab: Tab, color: Color32, size: f32) {
    let i = match tab {
        Tab::Nodes => Icon::Nodes,
        Tab::Models => Icon::Models,
        Tab::Inputs => Icon::Inputs,
        Tab::Workflows => Icon::Workflows,
        Tab::Variables => Icon::Variables,
        Tab::Assistant => Icon::Assistant,
    };
    crate::icons::paint(p, c, i, color, size);
}

/// A model folder's name for people.
pub(super) fn folder_label(f: &str) -> String {
    match f {
        "diffusion_models" => "Diffusion models".into(),
        "text_encoders" => "Text encoders".into(),
        "vae" => "VAE".into(),
        "latent_upscale_models" => "Latent upscalers".into(),
        "loras" => "LoRAs".into(),
        other => {
            let s = other.replace('_', " ");
            let mut c = s.chars();
            c.next()
                .map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        }
    }
}

/// A search field with the magnifier, as the node list has.
pub(super) fn search(ui: &mut egui::Ui, text: &mut String, hint: &str) {
    theme::search(ui, text, hint);
}

/// A list row: 26 px, Raised on hover; answers its rect and response.
fn row(ui: &mut egui::Ui) -> (egui::Rect, egui::Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 5.0, theme::raised());
    }
    (r, resp)
}

impl App {
    /// The rail and, when open, the panel of the chosen tab.
    pub(super) fn left_sidebar(&mut self, root: &mut egui::Ui) {
        let (icon_px, tab_px, rail_w) = rail_sizes();
        let shown = Tab::from_key(&self.shell.settings.left_tab);
        let open = self.shell.settings.left_open;
        let mut clicked = None;
        egui::Panel::left("rail")
            .exact_size(rail_w)
            .resizable(false)
            .frame(egui::Frame::NONE.fill(theme::panel()))
            .show(root, |ui| {
                let full = ui.max_rect();
                ui.painter()
                    .vline(full.right() - 0.5, full.y_range(), Stroke::new(1.0, theme::hair()));
                for (k, tab) in Tab::ALL.into_iter().enumerate() {
                    let r = egui::Rect::from_center_size(
                        pos2(
                            full.center().x,
                            full.top() + 10.0 + tab_px / 2.0 + k as f32 * (tab_px + 6.0),
                        ),
                        vec2(tab_px, tab_px),
                    );
                    let resp = ui.interact(r, ui.id().with(("side tab", tab.key())), Sense::click());
                    let on = open && tab == shown;
                    let p = ui.painter();
                    if on {
                        p.rect_filled(r, 6.0, theme::raised_hi());
                        // the shown tab's mark at the rail's edge
                        p.rect_filled(
                            egui::Rect::from_min_size(pos2(full.left() + 1.0, r.top() + 6.0), vec2(2.0, tab_px - 12.0)),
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
                    icon(p, r.center(), tab, color, icon_px);
                    if resp.on_hover_text(tab.label()).clicked() {
                        clicked = Some(tab);
                    }
                }
            });
        if let Some(tab) = clicked {
            let s = &mut self.shell.settings;
            if s.left_open && tab == shown {
                s.left_open = false;
            } else {
                s.left_open = true;
                s.left_tab = tab.key().into();
            }
            self.store_settings();
        }
        // (the keyboard leaves a browser that is not shown; Outputs is the right sidebar's)
        let tab = Tab::from_key(&self.shell.settings.left_tab);
        let shown_root = match tab {
            _ if !self.shell.settings.left_open => "",
            Tab::Workflows => super::files::GRAPHS,
            Tab::Models => super::files::MODELS,
            Tab::Inputs => super::files::INPUT,
            _ => "",
        };
        if self
            .files
            .focused
            .as_deref()
            .is_some_and(|r| r != shown_root && r != super::files::OUTPUT)
        {
            self.files.focused = None;
        }
        // (files from the desktop go into Inputs only while it is shown)
        if shown_root != super::files::INPUT {
            self.files.input.area = None;
        }
        if !self.shell.settings.left_open {
            return;
        }
        let mut panel = egui::Panel::left("palette")
            .resizable(true)
            .default_size(self.shell.settings.left_width);
        // (Preferences, Reset panel widths: this frame at the stored width)
        if self.reset_panels {
            panel = panel.exact_size(self.shell.settings.left_width);
        }
        let panel = panel
            .min_size(crate::settings::SIDEBAR_MIN)
            .frame(
                egui::Frame::NONE
                    .fill(theme::panel())
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(root, |ui| {
                super::panel_body(ui, |ui| match tab {
                    Tab::Nodes => self.nodes_list(ui),
                    Tab::Models => self.models_list(ui),
                    Tab::Inputs => self.inputs_list(ui),
                    Tab::Workflows => self.workflows_list(ui),
                    Tab::Variables => self.variables_tab(ui),
                    Tab::Assistant => self.agent_ui(ui),
                })
            });
        // the width it was dragged to, kept for the next run (once the drag ends)
        let width = panel.response.rect.width().round();
        let ctx = root.ctx().clone();
        if (width - self.shell.settings.left_width).abs() >= 1.0 && !ctx.input(|i| i.pointer.any_down()) {
            self.shell.settings.left_width = width;
            self.store_settings();
        }
    }

    /// The folders the catalog's file inputs name, other than the input images': the model folders.
    pub(super) fn model_folders(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for t in &self.catalog {
            for i in &t.inputs {
                if let Some(f) =
                    i.ui.folder
                        .as_ref()
                        .filter(|f| !pixelago_protocol::in_input(f) && !v.contains(f))
                {
                    v.push(f.clone());
                }
            }
        }
        // in the order a pipeline uses them; any other folder after
        let rank = |f: &String| super::files::MODEL_FOLDERS.iter().position(|k| k == f).unwrap_or(9);
        v.sort_by_key(rank);
        v
    }

    /// The Models tab: the model folders' browser (an engine before protocol 16: each folder's files, listed).
    /// The engine's input folder (protocol 16).
    fn inputs_list(&mut self, ui: &mut egui::Ui) {
        if self.files_supported() {
            self.file_browser(ui, super::files::INPUT);
        } else {
            ui.label(
                RichText::new("This engine is older than the app: update it to see its inputs here.")
                    .color(theme::faint())
                    .size(12.5),
            );
        }
    }

    fn models_list(&mut self, ui: &mut egui::Ui) {
        if self.files_supported() {
            self.file_browser(ui, super::files::MODELS);
        } else {
            self.models_flat(ui);
        }
    }

    /// Each model folder's files, searchable (for browsing).
    fn models_flat(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(self.connected, theme::ghost("Refresh"))
                    .on_hover_text("List the folders again")
                    .clicked()
                {
                    for f in self.model_folders() {
                        self.shared.want_files.insert(f);
                    }
                    self.ask_files(true);
                }
                search(ui, &mut self.left.models_query, "Search models");
            });
        });
        let folders = self.model_folders();
        if folders.is_empty() {
            ui.label(RichText::new("Connect to an engine to list its models.").color(theme::faint()));
            return;
        }
        for f in &folders {
            self.shared.want_files.insert(f.clone());
        }
        let q = self.left.models_query.to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for f in &folders {
                let names = self.shared.files.get(f);
                let prefix = format!("{f}/");
                let shown: Vec<&String> = names.map_or(vec![], |n| {
                    n.iter()
                        .filter(|n| q.is_empty() || n.strip_prefix(&prefix).unwrap_or(n).to_lowercase().contains(&q))
                        .collect()
                });
                if !q.is_empty() && shown.is_empty() {
                    continue;
                }
                let count = names.map_or(String::new(), |n| format!(" · {}", n.len()));
                theme::section(ui, &format!("{}{count}", folder_label(f)));
                match names {
                    None => {
                        ui.label(RichText::new("Asking the engine…").color(theme::faint()).size(12.0));
                    }
                    Some(n) if n.is_empty() => {
                        ui.label(RichText::new("No files.").color(theme::faint()).size(12.0));
                    }
                    Some(_) => {
                        for name in shown {
                            let (r, resp) = row(ui);
                            // the file's name; a subfolder, if any, before it in Faint (the engine names files from the
                            // models folder: the section's own folder is left out)
                            let rel = name.strip_prefix(&format!("{f}/")).unwrap_or(name);
                            let (dir, file) = rel.rsplit_once('/').map_or(("", rel), |(d, f)| (d, f));
                            let mut job = egui::text::LayoutJob::default();
                            if !dir.is_empty() {
                                job.append(
                                    &format!("{dir}/"),
                                    0.0,
                                    egui::TextFormat {
                                        font_id: egui::FontId::proportional(12.5),
                                        color: theme::faint(),
                                        ..Default::default()
                                    },
                                );
                            }
                            job.append(
                                file,
                                0.0,
                                egui::TextFormat {
                                    font_id: egui::FontId::proportional(12.5),
                                    color: theme::text(),
                                    ..Default::default()
                                },
                            );
                            job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 16.0);
                            let g = ui.painter().layout_job(job);
                            ui.painter().galley(
                                pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0),
                                g,
                                theme::text(),
                            );
                            resp.on_hover_text(name.as_str());
                        }
                    }
                }
            }
        });
    }

    /// The Workflows tab: the graphs folder's browser (an engine before protocol 16: the saved graphs, listed).
    fn workflows_list(&mut self, ui: &mut egui::Ui) {
        if self.files_supported() {
            self.file_browser(ui, super::files::GRAPHS);
        } else {
            self.workflows_flat(ui);
        }
    }

    /// The saved graphs, searchable; the open ones marked; a click opens one or shows its tab.
    fn workflows_flat(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(self.connected, theme::ghost("Refresh"))
                    .on_hover_text("List the saved workflows again")
                    .clicked()
                {
                    self.shared.want_files.insert("graphs".into());
                    self.ask_files(true);
                }
                search(ui, &mut self.left.graphs_query, "Search workflows");
            });
        });
        if !self.connected {
            ui.label(RichText::new("Connect to an engine to list its workflows.").color(theme::faint()));
            return;
        }
        self.shared.want_files.insert("graphs".into());
        let Some(names) = self.shared.files.get("graphs").cloned() else {
            ui.label(RichText::new("Asking the engine…").color(theme::faint()).size(12.0));
            return;
        };
        if names.is_empty() {
            ui.label(
                RichText::new("Save a workflow to list it here.")
                    .color(theme::faint())
                    .size(12.5),
            );
            return;
        }
        let q = self.left.graphs_query.to_lowercase();
        let here = self.here();
        let mut pick = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            theme::section(ui, &format!("Saved · {}", names.len()));
            for name in names.iter().filter(|n| q.is_empty() || n.to_lowercase().contains(&q)) {
                let open = self.tab_named(name);
                let (r, resp) = row(ui);
                let p = ui.painter();
                icon(
                    p,
                    pos2(r.left() + 13.0, r.center().y),
                    Tab::Workflows,
                    theme::faint(),
                    16.0,
                );
                // open: a dot after the name, Signal Blue for the tab shown
                let room = r.width() - 30.0 - if open.is_some() { 16.0 } else { 0.0 };
                let mut job = egui::text::LayoutJob::simple_singleline(
                    name.clone(),
                    egui::FontId::proportional(12.5),
                    theme::text(),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                let g = p.layout_job(job);
                let x = r.left() + 28.0;
                let gw = g.size().x;
                p.galley(pos2(x, r.center().y - g.size().y / 2.0), g, theme::text());
                if let Some(id) = open {
                    p.circle_filled(
                        pos2(x + gw + 8.0, r.center().y),
                        3.0,
                        if id == here { theme::accent() } else { theme::muted() },
                    );
                }
                let tip = match open {
                    Some(id) if id == here => "Open (shown)",
                    Some(_) => "Open: click to show its tab",
                    None => "Click to open it in its own tab",
                };
                if resp.on_hover_text(tip).clicked() {
                    pick = Some((name.clone(), open));
                }
            }
        });
        match pick {
            Some((_, Some(id))) => self.activate(id),
            Some((name, None)) => {
                if let Some(c) = &mut self.conn {
                    c.send(&ClientMsg::LoadGraph { name });
                }
            }
            None => {}
        }
    }

    /// The Nodes tab: the catalog, searchable; a click adds the node beside the view's middle.
    pub(super) fn nodes_list(&mut self, ui: &mut egui::Ui) {
        theme::search(ui, &mut self.palette_query, "Search nodes");
        let q = self.palette_query.to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut add = None;
            let mut group: Option<&str> = None;
            for t in &self.catalog {
                let hit = q.is_empty()
                    || t.title().to_lowercase().contains(&q)
                    || t.name.to_lowercase().contains(&q)
                    || t.category.as_deref().is_some_and(|c| c.to_lowercase().contains(&q));
                if !hit {
                    continue;
                }
                let c = t.category.as_deref().unwrap_or("other");
                if group != Some(c) {
                    group = Some(c);
                    theme::section(ui, c);
                }
                let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), egui::Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(row, 5.0, theme::raised());
                }
                // what the node makes: its outputs' colours
                for (k, o) in t.outputs.iter().enumerate() {
                    ui.painter().circle_filled(
                        row.left_center() + vec2(9.0 + 8.0 * k as f32, 0.0),
                        3.0,
                        theme::carrier_color(&o.name),
                    );
                }
                ui.painter().text(
                    row.left_center() + vec2(36.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    t.title(),
                    egui::FontId::proportional(12.5),
                    theme::text(),
                );
                let resp = match &t.help {
                    Some(h) => resp.on_hover_text(h),
                    None => resp,
                };
                if resp.clicked() {
                    add = Some(t.name.clone());
                }
            }
            if self.catalog.is_empty() {
                ui.label(RichText::new("Connect to an engine to list its nodes.").color(theme::faint()));
            }
            if let Some(kind) = add {
                // centred where the user is looking, on top of whatever is there (each click lands in the same place)
                let h = crate::editor::node_height(self.cat.get(&kind));
                let at = self.tab().canvas.center() + vec2(0.0, 60.0 - h / 2.0);
                let id = self.tabs[self.cur].graph.add(&kind, at, &self.cat);
                self.tab_mut().canvas.selected.clear();
                self.tab_mut().canvas.selected.insert(id);
                self.sync_json();
            }
        });
    }
}
