//! The top bar's menus: File, Edit, View, Run, Engine and Help. Each item does what a key, a button or a panel already
//! does elsewhere (its key, where it has one, is shown beside it); the menus only gather them. In the browser some
//! keys belong to the browser, so the menus show only the keys the app itself takes. As in a menu bar, once a menu is
//! open, pointing at another menu's title opens that one.

use egui::{RichText, vec2};
use pixelago_protocol::ClientMsg;

use super::link::Link;
use super::{App, Bench, Tab};
use crate::canvas::{ALIGNS, Command};
use crate::editor::stress;
use crate::theme;

/// Graphs kept in File, Open recent.
const RECENT: usize = 8;

/// The windows the menus open.
#[derive(Default)]
pub struct Menus {
    about: bool,
    keys: bool,
}

/// What keys and the mouse do that cannot be changed (Help, Keyboard shortcuts; Preferences, Keymap): in groups, each
/// what, and how.
pub(super) const FIXED: [(&str, &[(&str, &str)]); 2] = [
    (
        "Mouse and clipboard",
        &[
            ("Copy, cut, paste", "Ctrl+C / X / V"),
            ("Pan, zoom", "Drag the canvas, the wheel"),
            ("Add a node", "Double-click the canvas"),
            ("Rename a node", "Double-click its header"),
            ("Add a value node", "Double-click a field's socket"),
        ],
    ),
    (
        "Fields",
        &[
            ("Change a number finely, coarsely", "Shift-drag, Ctrl-drag"),
            ("Step a number being typed", "Up / Down (with Shift or Ctrl)"),
            ("Move in a drop-down's list, pick", "Up / Down, Enter"),
            ("Put a changed value back", "Double-click its label"),
            ("Open a text in a larger editor", "The corner of its box"),
            ("Next problem, the one before", "Click the problems, Shift-click"),
        ],
    ),
];

/// The keymap as a grid (the keys in use): a Section Label for each group, its keys under it, then what is fixed.
pub(super) fn keymap_grid(ui: &mut egui::Ui, filter: &str) {
    let q = filter.to_lowercase();
    let hit = |what: &str, keys: &str, group: &str| {
        q.is_empty()
            || what.to_lowercase().contains(&q)
            || keys.to_lowercase().contains(&q)
            || group.to_lowercase().contains(&q)
    };
    let mut groups: Vec<(&str, Vec<(String, String)>)> = crate::keys::GROUPS
        .iter()
        .map(|g| {
            let rows = crate::keys::DEFS
                .iter()
                .filter(|d| d.group == *g)
                .map(|d| {
                    (
                        format!("{}{}", d.name, if d.native_only { " ¹" } else { "" }),
                        crate::keys::label(d.action),
                    )
                })
                .map(|(w, k)| (w, if k.is_empty() { "none".to_string() } else { k }))
                .filter(|(w, k)| hit(w, k, g))
                .collect();
            (*g, rows)
        })
        .collect();
    for (g, rows) in FIXED {
        groups.push((
            g,
            rows.iter()
                .filter(|(w, k)| hit(w, k, g))
                .map(|(w, k)| (w.to_string(), k.to_string()))
                .collect(),
        ));
    }
    for (group, rows) in groups {
        if rows.is_empty() {
            continue;
        }
        theme::section(ui, group);
        egui::Grid::new(("keymap", group))
            .num_columns(2)
            .min_col_width(220.0)
            .spacing([24.0, 7.0])
            .show(ui, |ui| {
                for (what, keys) in rows {
                    ui.label(RichText::new(what).color(theme::text_body()).size(12.5));
                    ui.label(RichText::new(keys).font(theme::mono(11.0)).color(theme::faint()));
                    ui.end_row();
                }
            });
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new("¹ In the app only: a browser keeps these keys.")
            .color(theme::faint())
            .size(11.5),
    );
}

/// A menu item with its key (or none) beside it; answers whether it was clicked (and closes the menu then).
fn item(ui: &mut egui::Ui, label: &str, keys: &str, enabled: bool) -> bool {
    let mut b = egui::Button::new(label);
    if !keys.is_empty() {
        b = b.shortcut_text(RichText::new(keys).font(theme::mono(11.0)).color(theme::faint()));
    }
    let clicked = ui.add_enabled(enabled, b).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Square corners for the widgets in `ui` (the menu bar's titles, a menu's items).
fn square(ui: &mut egui::Ui) {
    let w = &mut ui.style_mut().visuals.widgets;
    for v in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        v.corner_radius = egui::CornerRadius::ZERO;
    }
}

/// A menu (or, inside one, a submenu) whose items are square.
fn menu<R>(
    ui: &mut egui::Ui,
    title: impl Into<egui::WidgetText>,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    ui.menu_button(title.into(), |ui| {
        square(ui);
        add(ui)
    })
}

/// A switch in a menu: answers whether it was flipped (the menu stays open).
fn check(ui: &mut egui::Ui, on: &mut bool, label: &str) -> bool {
    ui.checkbox(on, label).changed()
}

impl App {
    /// A graph was opened or saved: it heads File, Open recent.
    pub(super) fn remember_recent(&mut self, name: &str) {
        let r = &mut self.shell.settings.recent;
        r.retain(|n| n != name);
        r.insert(0, name.to_string());
        r.truncate(RECENT);
        self.store_settings();
    }

    /// The menus, in the top bar after the wordmark.
    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, now: f64) {
        ui.scope(|ui| self.menus_in(ui, ctx, now));
    }

    fn menus_in(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, now: f64) {
        square(ui);
        ui.spacing_mut().item_spacing.x = 2.0;
        let label = |t: &str| RichText::new(t).color(theme::text_body());
        let on = self.connected;
        let sel = self.tab().canvas.has_selection();
        let nodes = !self.selection().is_empty();
        let mut command: Option<Command> = None;
        let mut tops: Vec<egui::Response> = Vec::new();

        tops.push(
            menu(ui, label("File"), |ui| {
                if item(
                    ui,
                    "New workflow",
                    &if cfg!(target_arch = "wasm32") {
                        String::new()
                    } else {
                        crate::keys::label(crate::keys::Action::New)
                    },
                    true,
                ) {
                    self.new_workflow();
                }
                if item(
                    ui,
                    "Templates…",
                    &crate::keys::label(crate::keys::Action::Templates),
                    true,
                ) {
                    let on = !self.tpl.shown;
                    self.show_templates(on);
                }
                if item(ui, "Open…", &crate::keys::label(crate::keys::Action::Open), on) {
                    self.show_open_window();
                }
                let recent = self.shell.settings.recent.clone();
                ui.add_enabled_ui(on && !recent.is_empty(), |ui| {
                    menu(ui, "Open recent", |ui| {
                        for name in &recent {
                            if item(ui, name, "", true) {
                                match self.tab_named(name) {
                                    Some(id) => self.activate(id),
                                    None => {
                                        if let Some(c) = &mut self.conn {
                                            c.send(&ClientMsg::LoadGraph { name: name.clone() });
                                        }
                                    }
                                }
                            }
                        }
                        ui.separator();
                        if item(ui, "Clear the list", "", true) {
                            self.shell.settings.recent.clear();
                            self.store_settings();
                        }
                    });
                });
                ui.separator();
                if item(ui, "Save", &crate::keys::label(crate::keys::Action::Save), on) {
                    self.save();
                }
                if item(ui, "Save as…", "", on) {
                    self.show_save_window();
                }
                if item(ui, "Save as template…", "", !self.tab().graph.nodes.is_empty()) {
                    self.show_save_template();
                }
                if item(
                    ui,
                    "Close workflow",
                    &if cfg!(target_arch = "wasm32") {
                        String::new()
                    } else {
                        crate::keys::label(crate::keys::Action::Close)
                    },
                    true,
                ) {
                    let id = self.here();
                    self.ask_close(id);
                }
                // (a browser keeps Ctrl+Tab: the keys are the app's only)
                let key = |a| {
                    if cfg!(target_arch = "wasm32") {
                        String::new()
                    } else {
                        crate::keys::label(a)
                    }
                };
                let many = self.tabs.len() > 1;
                if item(ui, "Next workflow", &key(crate::keys::Action::NextTab), many) {
                    self.next_workflow(true);
                }
                if item(ui, "Previous workflow", &key(crate::keys::Action::PrevTab), many) {
                    self.next_workflow(false);
                }
                // (a file from this machine, and the graph to one: the system's dialogs, or the browser's)
                ui.separator();
                if item(ui, "Import a file…", "", true) {
                    self.open_file_dialog(ctx);
                }
                if item(ui, "Export workflow…", "", !self.tab().graph.nodes.is_empty()) {
                    self.export_graph(ctx);
                }
                ui.separator();
                if item(
                    ui,
                    "Preferences…",
                    &crate::keys::label(crate::keys::Action::Prefs),
                    true,
                ) {
                    self.shell.open = true;
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.separator();
                    if item(ui, "Quit", &crate::keys::label(crate::keys::Action::Quit), true) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            })
            .response,
        );

        tops.push(
            menu(ui, label("Edit"), |ui| {
                let can_undo = self.can_undo();
                if item(ui, "Undo", &crate::keys::label(crate::keys::Action::Undo), can_undo) {
                    self.undo();
                }
                if item(
                    ui,
                    "Redo",
                    &crate::keys::label(crate::keys::Action::Redo),
                    self.can_redo(),
                ) {
                    self.redo();
                }
                ui.separator();
                // the clipboard goes through egui's own copy, cut and paste (as the keys do)
                if item(ui, "Cut", "Ctrl+X", nodes) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestCut);
                }
                if item(ui, "Copy", "Ctrl+C", nodes) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestCopy);
                }
                if item(ui, "Paste", "Ctrl+V", true) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                if item(
                    ui,
                    "Duplicate",
                    &crate::keys::label(crate::keys::Action::Duplicate),
                    nodes,
                ) {
                    self.duplicate();
                }
                if item(ui, "Delete", &crate::keys::label(crate::keys::Action::Delete), sel) {
                    command = Some(Command::Delete);
                }
                if item(
                    ui,
                    "Select all",
                    &crate::keys::label(crate::keys::Action::SelectAll),
                    !self.tab().graph.nodes.is_empty(),
                ) {
                    self.select_all();
                }
                if item(
                    ui,
                    "Find a node…",
                    &crate::keys::label(crate::keys::Action::Find),
                    !self.tab().graph.nodes.is_empty(),
                ) {
                    Self::open_find(ctx);
                }
                ui.separator();
                if item(ui, "Bypass", &crate::keys::label(crate::keys::Action::Bypass), nodes) {
                    command = Some(Command::Bypass);
                }
                if item(ui, "Mute", &crate::keys::label(crate::keys::Action::Mute), nodes) {
                    command = Some(Command::Mute);
                }
                if item(
                    ui,
                    "Collapse",
                    &crate::keys::label(crate::keys::Action::Collapse),
                    nodes,
                ) {
                    command = Some(Command::Collapse);
                }
                if item(
                    ui,
                    "Group the selection",
                    &crate::keys::label(crate::keys::Action::Group),
                    nodes,
                ) {
                    command = Some(Command::Group);
                }
                ui.add_enabled_ui(self.selection().len() >= 2, |ui| {
                    menu(ui, "Align", |ui| {
                        for (a, name) in ALIGNS {
                            if item(ui, name, "", true) {
                                command = Some(Command::Align(a));
                            }
                        }
                    });
                });
            })
            .response,
        );

        tops.push(
            menu(ui, label("View"), |ui| {
                if item(
                    ui,
                    "Fit the workflow",
                    &crate::keys::label(crate::keys::Action::Fit),
                    !self.tab().graph.nodes.is_empty(),
                ) {
                    command = Some(Command::Fit);
                }
                if item(ui, "Zoom in", &crate::keys::label(crate::keys::Action::ZoomIn), true) {
                    command = Some(Command::ZoomIn);
                }
                if item(ui, "Zoom out", &crate::keys::label(crate::keys::Action::ZoomOut), true) {
                    command = Some(Command::ZoomOut);
                }
                if item(
                    ui,
                    "Zoom to 100%",
                    &crate::keys::label(crate::keys::Action::ZoomReset),
                    true,
                ) {
                    command = Some(Command::ZoomReset);
                }
                ui.separator();
                if item(
                    ui,
                    if self.console.open {
                        "Hide console"
                    } else {
                        "Show console"
                    },
                    &crate::keys::label(crate::keys::Action::Console),
                    true,
                ) {
                    self.toggle_console();
                }
                if item(
                    ui,
                    "Fullscreen",
                    &crate::keys::label(crate::keys::Action::Fullscreen),
                    true,
                ) {
                    self.toggle_fullscreen(ui.ctx());
                }
                ui.separator();
                let mut changed = false;
                menu(ui, "Left sidebar", |ui| {
                    let s = &mut self.shell.settings;
                    // (the rail's tabs, in its order)
                    for t in super::left_sidebar::Tab::ALL {
                        let (key, name) = (t.key(), t.label());
                        if ui.radio(s.left_open && s.left_tab == key, name).clicked() {
                            s.left_open = true;
                            s.left_tab = key.into();
                            changed = true;
                            ui.close();
                        }
                    }
                    if ui.radio(!s.left_open, "Hidden").clicked() {
                        s.left_open = false;
                        changed = true;
                        ui.close();
                    }
                });
                menu(ui, "Right sidebar", |ui| {
                    for tab in Tab::ALL {
                        let name = tab.label();
                        if ui
                            .radio(self.shell.settings.right_open && self.right_tab == tab, name)
                            .clicked()
                        {
                            self.right_tab = tab;
                            self.shell.settings.right_open = true;
                            self.shell.settings.right_tab = tab.key().into();
                            changed = true;
                            ui.close();
                        }
                    }
                    if ui.radio(!self.shell.settings.right_open, "Hidden").clicked() {
                        self.shell.settings.right_open = false;
                        changed = true;
                        ui.close();
                    }
                });
                ui.separator();
                let s = &mut self.shell.settings;
                changed |= check(ui, &mut s.minimap, "Minimap");
                changed |= check(ui, &mut s.stats, "Stats box");
                changed |= check(ui, &mut s.monitor, "Monitor bar");
                changed |= check(ui, &mut s.dot_grid, "Grid");
                changed |= check(ui, &mut s.snap, "Snap to the grid while moving");
                changed |= check(ui, &mut s.snap_size, "Snap to the grid while resizing");
                if changed {
                    self.apply_settings(ctx);
                    self.store_settings();
                }
            })
            .response,
        );

        tops.push(
            menu(ui, label("Run"), |ui| {
                let can_run = self.connected && !self.tab().graph.nodes.is_empty();
                let runs = self.runs.batch.clamp(1, 99);
                if item(
                    ui,
                    &if runs > 1 { format!("Run {runs}") } else { "Run".into() },
                    &crate::keys::label(crate::keys::Action::Run),
                    can_run,
                ) {
                    self.run(now);
                }
                // how Run runs, as the run bar's menu chooses it (Repeat only when something changes between runs)
                ui.separator();
                let mode = self.tab().run_mode.mode;
                let vary = mode == super::run_modes::RunMode::Repeat || self.runs_vary();
                for m in super::run_modes::RunMode::ALL {
                    let ok = self.connected && (m != super::run_modes::RunMode::Repeat || vary);
                    let r = ui
                        .add_enabled_ui(ok, |ui| ui.radio(mode == m, m.name()))
                        .inner
                        .on_hover_text(m.about())
                        .on_disabled_hover_text(if self.connected {
                            "Nothing changes between runs: set a seed to change, or use choices"
                        } else {
                            "Not connected to an engine"
                        });
                    if r.clicked() && mode != m {
                        self.set_run_mode(m);
                        ui.close();
                    }
                }
                ui.separator();
                let target = self.stoppable();
                if item(
                    ui,
                    "Stop",
                    "",
                    target.is_some() || mode != super::run_modes::RunMode::Once,
                ) {
                    if let (Some(c), Some(job)) = (&mut self.conn, target) {
                        c.send(&ClientMsg::Cancel { job });
                    }
                    // (as the run bar's Stop: Live or Repeat ends too)
                    if mode != super::run_modes::RunMode::Once {
                        self.set_run_mode(super::run_modes::RunMode::Once);
                    }
                }
                ui.separator();
                if item(ui, "Show the queue", "", true) {
                    self.right_tab = Tab::Queue;
                    self.shell.settings.right_open = true;
                    self.shell.settings.right_tab = Tab::Queue.key().into();
                    self.store_settings();
                }
            })
            .response,
        );

        tops.push(
            menu(ui, label("Engine"), |ui| {
                // (while a dropped connection is tried again, either)
                let link = self.link();
                if matches!(link, Link::Off | Link::Reconnecting | Link::Silent) && item(ui, "Connect", "", true) {
                    self.connect_now(ctx);
                }
                if link != Link::Off && item(ui, "Disconnect", "", true) {
                    self.let_go();
                    self.set_status("Disconnected.", false);
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.separator();
                    let ours = self.shell.local.is_some();
                    if item(ui, "Start engine", "", !ours && self.can_start_engine()) {
                        self.start_engine(now);
                    }
                    if item(ui, "Stop engine", "", ours) {
                        self.stop_engine();
                    }
                    if item(ui, "Restart engine", "", ours) {
                        self.stop_engine();
                        self.start_engine(now);
                    }
                }
                ui.separator();
                let paused = self.runs.paused;
                let name = if paused { "Resume queue" } else { "Pause queue" };
                if item(ui, name, "", self.can_pause()) {
                    self.pause_queue(!paused);
                }
                if item(ui, "Free memory", "", self.connected) {
                    self.free_memory();
                }
                ui.separator();
                if item(ui, "Engine preferences…", "", true) {
                    self.shell.settings.prefs_section = "engine".into();
                    self.prefs_query.clear();
                    self.shell.open = true;
                }
            })
            .response,
        );

        tops.push(
            menu(ui, label("Help"), |ui| {
                if item(ui, "Keyboard shortcuts", "", true) {
                    self.menus.keys = true;
                }
                #[cfg(not(target_arch = "wasm32"))]
                if item(ui, "Report a problem…", "", true) {
                    self.open_report();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if item(ui, "Check for updates…", "", true) {
                    self.shell.updates.check_now();
                    self.shell.settings.prefs_section = "about".into();
                    self.prefs_query.clear();
                    self.shell.open = true;
                }
                ui.separator();
                // (for working on Pixelago itself)
                menu(ui, "Developer", |ui| {
                    if item(ui, "Every node, in a grid", "", !self.catalog.is_empty()) {
                        // one of each kind, by section, to look them all over
                        self.open_tab();
                        self.tab_mut().graph = crate::editor::every_node(&self.catalog, &self.cat);
                        self.tab_mut().canvas.fit_later();
                        self.sync_json();
                    }
                    if item(ui, "200-node test workflow", "", !self.cat.is_empty()) {
                        self.open_tab();
                        self.tab_mut().graph = stress(&self.cat, 200, 7);
                        self.tab_mut().canvas.fit_later();
                        self.sync_json();
                    }
                    if item(
                        ui,
                        "Benchmark the canvas",
                        "",
                        self.bench.is_none() && !self.tab().graph.nodes.is_empty(),
                    ) {
                        self.bench = Some(Bench {
                            frames: 0,
                            cpu: vec![],
                            dt: vec![],
                        });
                        self.bench_result = "Benchmarking…".into();
                    }
                });
                ui.separator();
                if item(ui, "About Pixelago", "", true) {
                    self.menus.about = true;
                }
            })
            .response,
        );

        // as a menu bar does: with one menu open, pointing at another title opens that one instead
        let ids: Vec<egui::Id> = tops.iter().map(egui::Popup::default_response_id).collect();
        if ids.iter().any(|id| egui::Popup::is_id_open(ctx, *id)) {
            for (r, id) in tops.iter().zip(&ids) {
                if r.hovered() && !egui::Popup::is_id_open(ctx, *id) {
                    egui::Popup::open_id(ctx, *id);
                    ctx.request_repaint();
                }
            }
        }

        if let Some(c) = command
            && let t = &mut self.tabs[self.cur]
            && t.canvas.command(&mut t.graph, &self.cat, c)
        {
            self.sync_json();
        }
    }

    /// The windows the menus open: About, and the keyboard shortcuts.
    pub(super) fn menu_windows(&mut self, ctx: &egui::Context) {
        if self.menus.keys {
            let mut open = true;
            let shown = egui::Window::new("Keyboard shortcuts")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                // (longer than a small screen is tall: it scrolls inside, its title and × in view)
                // (a scrolling window keeps no height of its own: as tall as there is room for, up to its list's)
                .vscroll(true)
                .min_height((ctx.content_rect().height() - 140.0).min(900.0))
                .max_height((ctx.content_rect().height() - 140.0).min(900.0))
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    keymap_grid(ui, "");
                });
            crate::theme::close_hover(ctx, &shown);
            self.menus.keys = open;
        }
        if self.menus.about {
            let mut open = true;
            let shown = egui::Window::new("About Pixelago")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("Pixelago")
                            .font(theme::semibold(15.0))
                            .color(theme::text()),
                    );
                    ui.label(
                        RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                            .color(theme::muted())
                            .size(12.5),
                    );
                    ui.add_space(8.0);
                    egui::Grid::new("about")
                        .num_columns(2)
                        .spacing([20.0, 6.0])
                        .show(ui, |ui| {
                            let engine = if self.engine.is_empty() {
                                "not connected".to_string()
                            } else {
                                self.engine.clone()
                            };
                            for (k, v) in [
                                ("Engine", engine),
                                ("Address", self.url.clone()),
                                ("Renderer", self.shell.renderer.clone()),
                            ] {
                                ui.label(RichText::new(k).color(theme::faint()).size(12.0));
                                ui.label(RichText::new(v).color(theme::text_body()).size(12.5));
                                ui.end_row();
                            }
                        });
                });
            crate::theme::close_hover(ctx, &shown);
            self.menus.about = open;
        }
    }
}
