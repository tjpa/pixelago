//! The Preferences window: a list of sections on the left (Interface, Appearance, Canvas, Keymap, Engine, Files,
//! About) with a search field over it, the chosen section's page on the right, in labelled groups. Every change applies
//! at once and is stored; each page has Restore defaults for its own preferences. Typing in the search field shows
//! every preference whose name (or group) matches, from all sections, and dims the sections with none. Nothing in a
//! page sets the window's width: one-line values are cut at its edge (whole on hover), notes wrap.

use egui::{RichText, Sense, Stroke, pos2, vec2};

/// A number setting's field width (its unit after it).
const NUMBER_W: f32 = 160.0;

use super::App;
use super::link::Link;
use crate::settings::Settings;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sec {
    Interface,
    Appearance,
    Canvas,
    Keymap,
    Engine,
    Files,
    About,
}

impl Sec {
    const ALL: [Sec; 7] = [
        Sec::Interface,
        Sec::Appearance,
        Sec::Canvas,
        Sec::Keymap,
        Sec::Engine,
        Sec::Files,
        Sec::About,
    ];

    fn key(self) -> &'static str {
        match self {
            Sec::Interface => "interface",
            Sec::Appearance => "appearance",
            Sec::Canvas => "canvas",
            Sec::Keymap => "keymap",
            Sec::Engine => "engine",
            Sec::Files => "files",
            Sec::About => "about",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Sec::Interface => "Interface",
            Sec::Appearance => "Appearance",
            Sec::Canvas => "Canvas",
            Sec::Keymap => "Keymap",
            Sec::Engine => "Engine",
            Sec::Files => "Files",
            Sec::About => "About",
        }
    }

    /// The section kept as `k` (with the keys of the sections before they were regrouped).
    fn from_key(k: &str) -> Sec {
        match k {
            "themes" => Sec::Appearance,
            "viewport" => Sec::Canvas,
            "system" => Sec::Engine,
            "paths" => Sec::Files,
            k => Sec::ALL.into_iter().find(|s| s.key() == k).unwrap_or(Sec::Interface),
        }
    }

    /// Every preference's name in the section, for the search (with its group's); a test keeps it to the page's rows.
    fn names(self) -> &'static [&'static str] {
        match self {
            Sec::Interface => &[
                "Display",
                "Tooltip delay",
                "Window",
                "Use the desktop's title bar",
                "Templates",
                "Show templates for a new workflow",
                "Runs",
                "Change seeds before each run",
                "Tell me when a run ends while Pixelago is in the background",
                #[cfg(not(target_arch = "wasm32"))]
                "Videos",
                #[cfg(not(target_arch = "wasm32"))]
                "Play videos in",
                #[cfg(not(target_arch = "wasm32"))]
                "Pixelago",
                #[cfg(not(target_arch = "wasm32"))]
                "The system's video player",
                "Panels",
                "Panel widths",
                "Reset",
            ],
            Sec::Appearance => &[
                "Theme",
                "Grey",
                "Dark",
                "Light",
                "Accent",
                "Accent colour",
                "Blue",
                "Violet",
                "Teal",
                "Orange",
                "Size",
                "UI scale",
            ],
            Sec::Canvas => &[
                "On the canvas",
                "Stats box",
                "Monitor bar",
                "Minimap",
                "Navigation",
                "Zoom sensitivity",
                "Keep the workflow still when the left sidebar opens or closes",
                "Selection",
                "Toolbar above the selection",
                "Grid",
                "Show the grid",
                "Grid style",
                "Dots",
                "Lines",
                "Crosses",
                "Grid size",
                "Major lines",
                "Grid strength",
                "Snap to the grid while moving",
                "Snap to the grid while resizing",
                "Wires",
                "Wire style",
                "Curved",
                "Straight",
                "Right angles",
                "Rounded",
                "Cable",
                "Hidden",
                "Thickness",
                "Highlight the selection's wires",
                "Flow along the wires into a running node",
                "Fullscreen",
                "Fullscreen shows",
                "Canvas only",
                "Canvas and sidebar rails",
                "Whole app",
            ],
            Sec::Keymap => &KEY_NAMES,
            Sec::Engine => &[
                "Connection",
                "Address",
                "Connect",
                "Status",
                "Access token",
                "New access token",
                "Starting",
                "Command",
                "Start it when no engine answers at the address",
                "Start engine",
                "Stop engine",
                "Restart engine",
                "Folders",
                "Models folder",
                "Output folder",
                "Memory",
                "Unload models when idle",
                "Release text encoders after encoding",
            ],
            Sec::Files => &[
                "Deleting",
                "When deleting",
                "Move to the trash",
                "Delete at once",
                "Empty the trash after",
                "Downloads",
                "Downloads folder",
            ],
            Sec::About => &[
                "Version",
                "Updates",
                "Check for updates once a day",
                "Check now",
                "Graphics",
                "Renderer",
                "This app's files",
                "Preferences file",
                "Open workflows",
                "Engine log",
            ],
        }
    }
}

/// Other words the Keymap page is found by, beside its commands' names.
const KEY_ALIASES: [&str; 3] = ["Keymap", "Shortcuts", "Keys"];

/// The Keymap page's names, for the search.
static KEY_NAMES: std::sync::LazyLock<Vec<&'static str>> = std::sync::LazyLock::new(|| {
    let mut v = KEY_ALIASES.to_vec();
    v.extend(crate::keys::GROUPS);
    v.extend(crate::keys::DEFS.iter().map(|d| d.name));
    for (g, rows) in super::menus::FIXED {
        v.push(g);
        v.extend(rows.iter().map(|f| f.0));
    }
    v
});

/// Ctrl, Shift, Alt and the like, pressed on their own.
fn is_modifier(k: egui::Key) -> bool {
    let n = k.name();
    ["Control", "Shift", "Alt", "Meta", "Super", "Command", "Hyper", "Fn"]
        .iter()
        .any(|m| n.starts_with(m))
}

/// The command whose new key is being waited for (Preferences, Keymap), kept in egui's memory.
fn capture_id() -> egui::Id {
    egui::Id::new("keymap capture")
}

/// What the window's buttons asked for (done after the window is drawn).
#[derive(Default)]
struct Asks {
    reconnect: bool,
    start: bool,
    stop: bool,
    restart: bool,
    reset_panels: bool,
    pick_save_dir: bool,
    pick_models: bool,
    pick_output: bool,
}

/// Matches the search: `name` (or its group) holds `q`.
fn hit(q: &str, group: &str, name: &str) -> bool {
    #[cfg(test)]
    tests::SEEN.with(|s| s.borrow_mut().extend([group.to_string(), name.to_string()]));
    q.is_empty() || holds(name, q) || holds(group, q)
}

/// Whether the name a preference, group or section is known by holds `q` (already lowercased). Every search on this
/// window goes through here with the English name, which stays the same in every language: once the window is
/// translated, this is the one place that also tries the name as shown, so a search finds it either way.
fn holds(name: &str, q: &str) -> bool {
    name.to_lowercase().contains(q)
}

/// A labelled row: the label in a 150 px column, the control beside it.
fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(150.0, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(150.0);
                ui.label(RichText::new(label).color(theme::text_body()).size(12.5));
            },
        );
        add(ui);
    });
}

/// A labelled row of choices, side by side: on more lines where the page is too narrow for them on one.
fn row_choices(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    row(ui, label, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            add(ui);
        });
    });
}

/// A row with no label (a switch), lined up with the labelled rows' controls.
fn row_bare(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(150.0 + ui.spacing().item_spacing.x);
        // (a name longer than the page is wide goes on more lines)
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        add(ui);
    });
}

/// A note under a control, lined up with it.
fn note(ui: &mut egui::Ui, text: &str) {
    row_bare(ui, |ui| {
        ui.add(egui::Label::new(RichText::new(text).color(theme::faint()).size(11.5)).wrap());
    });
}

/// The Preferences window's own id, by which its place on the screen is kept.
fn prefs_id() -> egui::Id {
    egui::Id::new("preferences window")
}

impl App {
    /// The Preferences window, when open.
    pub(super) fn prefs_window(&mut self, ctx: &egui::Context, now: f64) {
        if !self.shell.open {
            return;
        }
        let mut open = true;
        // (a menu open as the frame starts takes this frame's Esc, to close itself, not the window)
        let menu_open = egui::Popup::is_any_open(ctx);
        let before = self.shell.settings.clone();
        let mut asks = Asks::default();
        let screen = ctx.content_rect();
        let mut window = egui::Window::new("Preferences").id(prefs_id());
        // (its place is kept in the interface's units: when they change size, or the app's window does, it goes where
        // it was in proportion, in the middle if it was in the middle)
        if let Some((was, at)) = self.shell.prefs_at
            && was != screen
        {
            window = window.current_pos(screen.min + (at - was.min) * screen.size() / was.size().max(vec2(1.0, 1.0)));
        }
        let shown = window
            // (its own title bar: egui's puts the close button against the resize edge)
            .title_bar(false)
            .collapsible(false)
            .resizable(true)
            .default_size(vec2(880.0, 640.0))
            .min_size(vec2(760.0, 360.0))
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .frame(egui::Frame::window(&ctx.global_style()).inner_margin(0))
            .show(ctx, |ui| {
                // (drawn in a part of its own of just the window's size: nothing in a page can make the window larger)
                let (room, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(room));
                // the title bar: the title at the left, the close button inset from the corner (dragging the bar moves
                // the window)
                egui::Panel::top("prefs title")
                    .exact_size(40.0)
                    .resizable(false)
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 16,
                        right: 8,
                        top: 0,
                        bottom: 0,
                    }))
                    .show(ui, |ui| {
                        let bar = ui.max_rect();
                        ui.painter().hline(
                            bar.expand2(vec2(16.0, 0.0)).x_range(),
                            bar.bottom() - 0.5,
                            Stroke::new(1.0, theme::hair()),
                        );
                        ui.painter().text(
                            pos2(bar.left(), bar.center().y),
                            egui::Align2::LEFT_CENTER,
                            "Preferences",
                            theme::semibold(14.0),
                            theme::text(),
                        );
                        let x =
                            egui::Rect::from_center_size(pos2(bar.right() - 14.0, bar.center().y), vec2(28.0, 28.0));
                        let resp = ui
                            .interact(x, ui.id().with("prefs close"), Sense::click())
                            .on_hover_text("Close (Esc)");
                        if resp.hovered() {
                            ui.painter().rect_filled(x, 0.0, theme::raised_hi());
                        }
                        let c = x.center();
                        let st = Stroke::new(1.5, if resp.hovered() { theme::text() } else { theme::muted() });
                        ui.painter()
                            .line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
                        ui.painter()
                            .line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], st);
                        if resp.clicked() {
                            open = false;
                        }
                    });
                let shown = Sec::from_key(&self.shell.settings.prefs_section);
                let q = self.prefs_query.trim().to_lowercase();
                // the sections, and the search over them
                egui::Panel::left("prefs sections")
                    .exact_size(204.0)
                    .resizable(false)
                    .frame(egui::Frame::NONE.fill(theme::field()).inner_margin(8))
                    .show(ui, |ui| {
                        theme::search(ui, &mut self.prefs_query, "Search preferences");
                        ui.add_space(6.0);
                        for sec in Sec::ALL {
                            let any =
                                q.is_empty() || sec.names().iter().any(|n| holds(n, &q)) || holds(sec.label(), &q);
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                            let on = q.is_empty() && sec == shown;
                            let p = ui.painter();
                            if on {
                                p.rect_filled(r, 0.0, theme::raised_hi());
                                p.rect_filled(
                                    egui::Rect::from_min_size(
                                        r.left_top() + vec2(0.0, 6.0),
                                        vec2(2.0, r.height() - 12.0),
                                    ),
                                    0.0,
                                    theme::accent(),
                                );
                            } else if resp.hovered() {
                                p.rect_filled(r, 0.0, theme::raised());
                            }
                            let color = if on {
                                theme::text()
                            } else if !any {
                                theme::hair_strong()
                            } else {
                                theme::muted()
                            };
                            p.text(
                                pos2(r.left() + 12.0, r.center().y),
                                egui::Align2::LEFT_CENTER,
                                sec.label(),
                                egui::FontId::proportional(13.0),
                                color,
                            );
                            if resp.clicked() {
                                self.shell.settings.prefs_section = sec.key().into();
                                self.prefs_query.clear();
                            }
                        }
                    });
                // the page (or, searching, every match)
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 18,
                        right: 18,
                        top: 12,
                        bottom: 12,
                    }))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                            if q.is_empty() {
                                self.prefs_page(ui, shown, "", &mut asks);
                            } else {
                                let mut none = true;
                                for sec in Sec::ALL {
                                    if sec.names().iter().any(|n| holds(n, &q)) || holds(sec.label(), &q) {
                                        none = false;
                                        let all = if holds(sec.label(), &q) { "" } else { q.as_str() };
                                        self.prefs_page(ui, sec, all, &mut asks);
                                        ui.add_space(14.0);
                                    }
                                }
                                if none {
                                    ui.label(RichText::new("No preference matches.").color(theme::faint()));
                                }
                            }
                        });
                    });
            });
        self.shell.prefs_at = shown.map(|w| (screen, w.response.rect.center()));
        // Esc closes it, when no field has the keyboard and no menu is open
        if !menu_open && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        self.shell.open = open;
        self.prefs_after(ctx, now, before, asks);
    }

    /// One section's page; `q` (not empty) shows only the matching preferences.
    fn prefs_page(&mut self, ui: &mut egui::Ui, sec: Sec, q: &str, asks: &mut Asks) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(sec.label())
                    .font(theme::semibold(15.0))
                    .color(theme::text()),
            );
            {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(theme::ghost("Restore defaults"))
                        .on_hover_text(format!("Put the {} preferences back as they came", sec.label()))
                        .clicked()
                    {
                        self.restore_defaults(sec);
                        if sec == Sec::Interface {
                            asks.reset_panels = true;
                        }
                    }
                });
            }
        });
        match sec {
            Sec::Interface => self.page_interface(ui, q, asks),
            Sec::Appearance => self.page_appearance(ui, q),
            Sec::Canvas => self.page_canvas(ui, q),
            Sec::Keymap => self.page_keymap(ui, q),
            Sec::Engine => self.page_engine(ui, q, asks),
            Sec::Files => self.page_files(ui, q, asks),
            Sec::About => self.page_about(ui, q),
        }
    }

    fn page_interface(&mut self, ui: &mut egui::Ui, q: &str, asks: &mut Asks) {
        let s = &mut self.shell.settings;
        let g = "Display";
        if hit(q, g, "Tooltip delay") {
            theme::section(ui, g);
        }
        if hit(q, g, "Tooltip delay") {
            row(ui, "Tooltip delay", |ui| {
                let id = egui::Id::new("pref tooltip delay");
                crate::widgets::setting_number(ui, id, &mut s.tooltip_delay, (0.0, 2.0), 0.1, 1, "s", NUMBER_W);
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let g = "Window";
            let name = "Use the desktop's title bar";
            if hit(q, g, name) {
                theme::section(ui, g);
                row_bare(ui, |ui| {
                    ui.checkbox(&mut s.system_title_bar, name)
                        .on_hover_text("The desktop's title bar and buttons instead of Pixelago's minimise, maximise and close in its top bar. Applies when Pixelago next starts.");
                });
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let g = "Videos";
            let name = "Play videos in";
            let places = [(false, "Pixelago"), (true, "The system's video player")];
            if hit(q, g, name) || places.iter().any(|p| hit(q, g, p.1)) {
                theme::section(ui, g);
                row_choices(ui, name, |ui| {
                    for (outside, name) in places {
                        if ui.add(theme::selectable(s.videos_outside == outside, name)).clicked() {
                            s.videos_outside = outside;
                        }
                    }
                });
                note(
                    ui,
                    "Pixelago plays H.264, which is what Save video makes. Any other video opens in the system's player.",
                );
            }
        }
        let g = "Templates";
        let name = "Show templates for a new workflow";
        if hit(q, g, name) {
            theme::section(ui, g);
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.templates_on_new, name).on_hover_text(
                    "The Templates window opens with each new workflow; T or the Templates button beside the workflow tabs shows it any time",
                );
            });
        }
        let g = "Runs";
        let seeds = "Change seeds before each run";
        let tell = "Tell me when a run ends while Pixelago is in the background";
        if hit(q, g, seeds) || hit(q, g, tell) {
            theme::section(ui, g);
        }
        if hit(q, g, seeds) {
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.seeds_before, seeds).on_hover_text(
                    "A seed set to random, +1 or −1 changes as a run is sent, so the seed shown is the one the image was made with. Off: it changes after, showing the next run's.",
                );
            });
        }
        if hit(q, g, tell) {
            row_bare(ui, |ui| {
                if ui
                    .checkbox(&mut s.notify, tell)
                    .on_hover_text("A desktop notification when your last queued run is done or fails")
                    .changed()
                    && s.notify
                {
                    crate::notify::ask();
                }
            });
        }
        let g = "Panels";
        if hit(q, g, "Panel widths") || hit(q, g, "Reset") {
            theme::section(ui, g);
            row(ui, "Panel widths", |ui| {
                if ui.button("Reset").clicked() {
                    let d = Settings::default();
                    s.left_width = d.left_width;
                    s.right_width = d.right_width;
                    asks.reset_panels = true;
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Left sidebar {:.0} px, right sidebar {:.0} px",
                            s.left_width, s.right_width
                        ))
                        .color(theme::faint())
                        .size(11.5),
                    )
                    .wrap(),
                );
            });
        }
    }

    fn page_appearance(&mut self, ui: &mut egui::Ui, q: &str) {
        {
            let s = &mut self.shell.settings;
            let g = "Theme";
            if theme::THEMES.iter().any(|t| hit(q, g, t.1)) {
                theme::section(ui, g);
                row(ui, "Theme", |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for (key, name, t) in &theme::THEMES {
                        // a small picture of the theme: its canvas, a panel down the left, a node with its header
                        let (r, resp) = ui.allocate_exact_size(vec2(96.0, 78.0), Sense::click());
                        let p = ui.painter();
                        let card = egui::Rect::from_min_size(r.min, vec2(96.0, 58.0));
                        p.rect_filled(card, 5.0, t.canvas);
                        p.rect_filled(
                            egui::Rect::from_min_size(card.min, vec2(18.0, card.height())),
                            egui::CornerRadius {
                                nw: 5,
                                sw: 5,
                                ne: 0,
                                se: 0,
                            },
                            t.panel,
                        );
                        let node = egui::Rect::from_min_size(card.min + vec2(32.0, 14.0), vec2(48.0, 30.0));
                        p.rect_filled(node, 3.0, t.raised);
                        p.rect_filled(
                            egui::Rect::from_min_size(node.min, vec2(node.width(), 8.0)),
                            egui::CornerRadius {
                                nw: 3,
                                ne: 3,
                                sw: 0,
                                se: 0,
                            },
                            theme::kind_color(Some("sampling")),
                        );
                        for k in 0..2 {
                            let y = node.min.y + 14.0 + k as f32 * 7.0;
                            p.line_segment(
                                [
                                    egui::pos2(node.min.x + 5.0, y),
                                    egui::pos2(node.max.x - 12.0 + k as f32 * 6.0, y),
                                ],
                                Stroke::new(1.5, t.muted),
                            );
                        }
                        p.rect_stroke(card, 5.0, Stroke::new(1.0, t.hair_strong), egui::StrokeKind::Inside);
                        let on = s.theme == *key;
                        if on {
                            p.rect_stroke(
                                card.expand(2.0),
                                7.0,
                                Stroke::new(2.0, theme::accent()),
                                egui::StrokeKind::Inside,
                            );
                        } else if resp.hovered() {
                            p.rect_stroke(
                                card.expand(2.0),
                                7.0,
                                Stroke::new(1.0, theme::muted()),
                                egui::StrokeKind::Inside,
                            );
                        }
                        p.text(
                            egui::pos2(r.center().x, card.max.y + 10.0),
                            egui::Align2::CENTER_CENTER,
                            *name,
                            egui::FontId::proportional(12.0),
                            if on { theme::text() } else { theme::text_body() },
                        );
                        if resp.clicked() {
                            s.theme = key.to_string();
                        }
                    }
                });
            }
            let g = "Accent";
            if hit(q, g, "Accent colour") || theme::ACCENTS.iter().any(|a| hit(q, g, a.1)) {
                theme::section(ui, g);
                row(ui, "Accent colour", |ui| {
                    for (key, name, color, _) in theme::ACCENTS {
                        let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(r.shrink(2.0), 4.0, color);
                        if s.accent == key {
                            p.rect_stroke(r, 5.0, Stroke::new(2.0, theme::text()), egui::StrokeKind::Inside);
                        } else if resp.hovered() {
                            p.rect_stroke(r, 5.0, Stroke::new(1.0, theme::muted()), egui::StrokeKind::Inside);
                        }
                        if resp.on_hover_text(name).clicked() {
                            s.accent = key.into();
                        }
                    }
                });
                note(ui, "Used for the Run button, selections, focus and progress bars.");
            }
        }
        let g = "Size";
        if hit(q, g, "UI scale") {
            theme::section(ui, g);
            let s = &mut self.shell.settings;
            let scale_edit = &mut self.shell.scale_edit;
            row(ui, "UI scale", |ui| {
                // applied when the slider is let go (applying it while dragging moves the slider under the pointer)
                let pct = scale_edit.get_or_insert((s.ui_scale * 100.0).round());
                let id = egui::Id::new("pref scale");
                crate::widgets::setting_number(ui, id, pct, (75.0, 200.0), 5.0, 0, "%", NUMBER_W);
                if ui.ctx().dragged_id().is_none() {
                    s.ui_scale = *pct / 100.0;
                    *scale_edit = None;
                }
            });
        }
    }

    fn page_canvas(&mut self, ui: &mut egui::Ui, q: &str) {
        let s = &mut self.shell.settings;
        let g = "On the canvas";
        let items = ["Stats box", "Monitor bar", "Minimap"];
        if items.iter().any(|n| hit(q, g, n)) {
            theme::section(ui, g);
        }
        for (name, on, tip) in [
            (
                "Stats box",
                &mut s.stats,
                "Frame rate, time a frame and the renderer, at the canvas's bottom left",
            ),
            (
                "Monitor bar",
                &mut s.monitor,
                "The engine machine's CPU, RAM, GPU, VRAM and temperature, beside the run bar",
            ),
            (
                "Minimap",
                &mut s.minimap,
                "An overview of the workflow at the canvas's bottom right",
            ),
        ] {
            if hit(q, g, name) {
                row_bare(ui, |ui| {
                    ui.checkbox(on, name).on_hover_text(tip);
                });
            }
        }
        let g = "Navigation";
        let keep = "Keep the workflow still when the left sidebar opens or closes";
        if hit(q, g, "Zoom sensitivity") || hit(q, g, keep) {
            theme::section(ui, g);
        }
        if hit(q, g, "Zoom sensitivity") {
            row(ui, "Zoom sensitivity", |ui| {
                let id = egui::Id::new("pref zoom sensitivity");
                crate::widgets::setting_number(ui, id, &mut s.zoom_sensitivity, (0.25, 4.0), 0.05, 2, "×", NUMBER_W);
            });
        }
        if hit(q, g, keep) {
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.graph_stays, keep)
                    .on_hover_text("Off: the workflow moves with the canvas's left edge");
            });
        }
        let g = "Selection";
        let tb = "Toolbar above the selection";
        if hit(q, g, tb) {
            theme::section(ui, g);
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.sel_toolbar, tb)
                    .on_hover_text("Delete, colour, collapse, bypass, mute, duplicate, and more");
            });
        }
        let g = "Grid";
        let (dots, style, size, major, strength, mv, rs) = (
            "Show the grid",
            "Grid style",
            "Grid size",
            "Major lines",
            "Grid strength",
            "Snap to the grid while moving",
            "Snap to the grid while resizing",
        );
        let grid_styles = crate::canvas::GridStyle::ALL;
        let style_hit = hit(q, g, style) || grid_styles.iter().any(|w| hit(q, g, w.2));
        if style_hit || [dots, size, major, strength, mv, rs].iter().any(|l| hit(q, g, l)) {
            theme::section(ui, g);
        }
        if hit(q, g, dots) {
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.dot_grid, dots);
            });
        }
        if style_hit {
            row_choices(ui, style, |ui| {
                for (_, key, name) in grid_styles {
                    if ui.add(crate::theme::selectable(s.grid_style == key, name)).clicked() {
                        s.grid_style = key.into();
                    }
                }
            });
        }
        if hit(q, g, size) {
            row(ui, size, |ui| {
                egui::ComboBox::from_id_salt("grid size")
                    .selected_text(format!("{} px", s.grid))
                    .show_ui(ui, |ui| {
                        for v in crate::canvas::GRIDS {
                            crate::theme::choose(ui, &mut s.grid, v, format!("{v} px"));
                        }
                    })
                    .response
                    .on_hover_text("The grid's spacing, and what snapping keeps to (at 100 % zoom)");
            });
        }
        if hit(q, g, major) {
            let name = |m: u32| match m {
                0 => "None".to_string(),
                m => format!("Every {}", crate::words::count(m as usize, "step", "steps")),
            };
            row(ui, major, |ui| {
                egui::ComboBox::from_id_salt("grid major")
                    .selected_text(name(s.grid_major))
                    .show_ui(ui, |ui| {
                        for m in crate::canvas::GRID_MAJORS {
                            crate::theme::choose(ui, &mut s.grid_major, m, name(m));
                        }
                    })
                    .response
                    .on_hover_text(
                        "A stronger line, dot or cross every so many steps; zoomed far out, only these show",
                    );
            });
        }
        if hit(q, g, strength) {
            row(ui, strength, |ui| {
                let id = egui::Id::new("pref grid strength");
                crate::widgets::setting_number(ui, id, &mut s.grid_strength, (0.25, 2.5), 0.25, 2, "×", NUMBER_W);
            });
        }
        if hit(q, g, mv) {
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.snap, mv)
                    .on_hover_text("Nodes, groups and notes keep to the grid as they are dragged");
            });
        }
        if hit(q, g, rs) {
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.snap_size, rs).on_hover_text(
                    "Nodes, groups and notes keep their right and bottom edges to the grid as they are resized",
                );
            });
        }
        let g = "Wires";
        let styles = crate::canvas::WireStyle::ALL;
        let flow = "Flow along the wires into a running node";
        let lit = "Highlight the selection's wires";
        if hit(q, g, "Wire style")
            || styles.iter().any(|w| hit(q, g, w.2))
            || hit(q, g, "Thickness")
            || hit(q, g, lit)
            || hit(q, g, flow)
        {
            theme::section(ui, g);
        }
        if hit(q, g, "Wire style") || styles.iter().any(|w| hit(q, g, w.2)) {
            row_choices(ui, "Wire style", |ui| {
                for (_, key, name) in styles {
                    if ui.add(crate::theme::selectable(s.wire_style == key, name)).clicked() {
                        s.wire_style = key.into();
                    }
                }
            });
        }
        if hit(q, g, "Thickness") {
            row(ui, "Thickness", |ui| {
                let id = egui::Id::new("pref wire width");
                crate::widgets::setting_number(ui, id, &mut s.wire_width, (0.5, 2.5), 0.25, 2, "×", NUMBER_W);
            });
        }
        if hit(q, g, lit) {
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.wire_highlight, lit)
                    .on_hover_text("With nodes selected, the other wires dim");
            });
        }
        if hit(q, g, flow) {
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.wire_flow, flow)
                    .on_hover_text("Dashes move along the wires feeding the node that is running");
            });
        }
        let g = "Fullscreen";
        let shows = crate::settings::FULL_SHOWS;
        if hit(q, g, "Fullscreen shows") || shows.iter().any(|(_, n)| hit(q, g, n)) {
            theme::section(ui, g);
            row_choices(ui, "Fullscreen shows", |ui| {
                for (key, name) in shows {
                    if ui.add(crate::theme::selectable(s.full_shows == key, name)).clicked() {
                        s.full_shows = key.into();
                    }
                }
            });
            note(
                ui,
                "The run bar, zoom bar and minimap show in each. With the rails, a tab on one opens its sidebar. Whole app keeps everything, filling the screen.",
            );
        }
    }

    fn page_engine(&mut self, ui: &mut egui::Ui, q: &str, asks: &mut Asks) {
        let g = "Connection";
        if ["Address", "Connect", "Status", "Access token", "New access token"]
            .iter()
            .any(|n| hit(q, g, n))
        {
            theme::section(ui, g);
        }
        if hit(q, g, "Address") || hit(q, g, "Connect") {
            let s = &mut self.shell.settings;
            row(ui, "Address", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut s.engine_url)
                        .margin(crate::theme::FIELD_MARGIN)
                        .desired_width(240.0)
                        .font(egui::TextStyle::Monospace),
                );
                if ui
                    .button("Connect")
                    .on_hover_text("Connect to the engine at this address")
                    .clicked()
                {
                    asks.reconnect = true;
                }
            });
        }
        if hit(q, g, "Status") {
            let (dot, text) = match self.link() {
                Link::Connected => (theme::OK, format!("Connected · {}", self.engine)),
                Link::Silent => (theme::WARN, "The engine is not responding…".to_string()),
                Link::Starting => (theme::WARN, "Starting…".to_string()),
                Link::Connecting => (theme::WARN, "Connecting…".to_string()),
                Link::Reconnecting => (theme::WARN, "Connection lost. Reconnecting…".to_string()),
                Link::Off => (theme::ERR, "Not connected".to_string()),
            };
            row(ui, "Status", |ui| {
                theme::dot(ui, dot, 3.5);
                ui.add(egui::Label::new(RichText::new(text).color(theme::text_body()).size(12.5)).truncate());
            });
        }
        if hit(q, g, "Access token") {
            let url = self.url.clone();
            let mut token = self.shell.settings.tokens.get(&url).cloned().unwrap_or_default();
            let mut send = false;
            row(ui, "Access token", |ui| {
                let tid = egui::Id::new("access token");
                let shown_id = tid.with("shown");
                let shown = ui.data(|d| d.get_temp::<bool>(shown_id)).unwrap_or(false);
                let before = crate::text_box::before(ui, tid, &mut token);
                let mut out = egui::TextEdit::singleline(&mut token)
                    .id(tid)
                    .margin(crate::theme::FIELD_MARGIN)
                    .password(!shown)
                    .desired_width(240.0)
                    .font(egui::TextStyle::Monospace)
                    .hint_text("none")
                    .show(ui);
                if shown {
                    crate::text_box::after(ui, tid, &mut token, &mut out, before);
                } else {
                    crate::text_box::after_hidden(ui, tid, &mut token, &mut out, before);
                }
                send = out.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                // the eye: shows what is typed, or hides it again
                let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                let (icon, tip) = if shown {
                    (crate::icons::Icon::EyeShut, "Hide the token")
                } else {
                    (crate::icons::Icon::Eye, "Show the token")
                };
                if crate::widgets::icon_button(ui, tid.with("eye"), r, icon, tip, true, 1.4, &ui.painter().clone()) {
                    ui.data_mut(|d| d.insert_temp(shown_id, !shown));
                }
                send |= ui
                    .add_enabled(self.files_supported(), egui::Button::new("Use token"))
                    .on_hover_text("Send it to the engine now")
                    .clicked();
            });
            let t = token.trim().to_string();
            if self.shell.settings.tokens.get(&url).map(String::as_str).unwrap_or("") != t {
                if t.is_empty() {
                    self.shell.settings.tokens.remove(&url);
                } else {
                    self.shell.settings.tokens.insert(url.clone(), t);
                }
            }
            // (protocol 19: from another machine, the token is needed for anything; before, to change files)
            let all = pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::TokenForAll);
            let said = match self.files.write {
                _ if !self.files_supported() => "Update the engine to use it.",
                // (waiting on the token: nothing watched yet, so nothing known of the files)
                None if all && self.connected && !self.subscribed => {
                    "This engine does nothing until it has its access token."
                }
                Some(_) if self.files.local => "This app is on the engine's machine: it needs no token.",
                Some(true) if all => "Accepted: this app can use the engine.",
                Some(true) => "Accepted: this app can change the engine's files.",
                Some(false) => "Without it, this app only reads the engine's files.",
                None => "Asking the engine…",
            };
            note(ui, said);
            note(
                ui,
                &format!(
                    "Kept for this address ({url}). An engine listening beyond its own machine writes its token to .token in its workflows folder, or reads it from the file given with --token."
                ),
            );
            if send {
                self.send_token();
            }
        }
        if self.connected && self.files.renew && hit(q, g, "New access token") {
            let asked_id = egui::Id::new("new access token asked");
            let asked = ui.data(|d| d.get_temp::<bool>(asked_id)).unwrap_or(false);
            let (mut now_asked, mut renew) = (asked, false);
            row(ui, "New access token", |ui| {
                if asked {
                    now_asked = !ui.add(theme::ghost("Cancel")).clicked();
                    renew = ui.add(theme::danger("Replace it")).clicked();
                    now_asked &= !renew;
                } else if let Some(t) = &self.files.new_token {
                    ui.add(egui::Label::new(RichText::new(t).monospace().color(theme::text_body())).selectable(true));
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(t.clone());
                    }
                    now_asked = ui.button("Replace again…").clicked();
                } else {
                    now_asked = ui.button("Make a new one…").clicked();
                }
            });
            note(
                ui,
                if asked {
                    "Every connection from another machine ends now, and each needs the new token to connect again."
                } else if self.files.new_token.is_some() {
                    "This is the engine's token now: enter it on the machines that use this engine."
                } else {
                    "Replaces the token other machines use this engine with, if it became known to someone it should not."
                },
            );
            ui.data_mut(|d| d.insert_temp(asked_id, now_asked));
            if renew {
                self.renew_token();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let g = "Starting";
            let auto = "Start it when no engine answers at the address";
            if ["Command", auto, "Start engine", "Stop engine", "Restart engine"]
                .iter()
                .any(|n| hit(q, g, n))
            {
                theme::section(ui, g);
            }
            let s = &mut self.shell.settings;
            if hit(q, g, "Command") {
                row(ui, "Command", |ui| {
                    // a long command scrolls inside a box of a few lines
                    egui::ScrollArea::vertical()
                        .id_salt("engine command")
                        .max_height(96.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut s.engine_command)
                                    .margin(crate::theme::FIELD_MARGIN)
                                    .desired_width(ui.available_width().max(240.0))
                                    .desired_rows(3)
                                    .font(egui::TextStyle::Monospace)
                                    .hint_text(if crate::bundle::find().is_some() {
                                        "Empty: the built-in engine"
                                    } else {
                                        "/path/to/pixelago-server --models … --input … --out …"
                                    }),
                            );
                        });
                });
            }
            if hit(q, g, auto) {
                row_bare(ui, |ui| {
                    ui.checkbox(&mut s.auto_start, auto);
                });
            }
            if hit(q, g, "Start engine") || hit(q, g, "Stop engine") || hit(q, g, "Restart engine") {
                let ours = self.shell.local.is_some();
                let connected = self.connected;
                row_bare(ui, |ui| {
                    if ui
                        .add_enabled(!ours && !connected, egui::Button::new("Start engine"))
                        .on_disabled_hover_text("An engine is already connected")
                        .clicked()
                    {
                        asks.start = true;
                    }
                    if ui
                        .add_enabled(ours, egui::Button::new("Stop engine"))
                        .on_hover_text("Only an engine this app started")
                        .clicked()
                    {
                        asks.stop = true;
                    }
                    if ui
                        .add_enabled(ours, egui::Button::new("Restart engine"))
                        .on_hover_text("Stop it and start it again, with the command and folders as they are now")
                        .clicked()
                    {
                        asks.restart = true;
                    }
                    let state = if ours {
                        "running (started here)"
                    } else if connected {
                        "connected (not started here)"
                    } else {
                        "not running"
                    };
                    ui.add(egui::Label::new(RichText::new(state).color(theme::muted()).size(12.0)).wrap());
                });
                if !self.shell.note.is_empty() {
                    let n = self.shell.note.clone();
                    note(ui, &n);
                }
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let g = "Folders";
            if hit(q, g, "Models folder") || hit(q, g, "Output folder") {
                theme::section(ui, g);
                let s = &mut self.shell.settings;
                row(ui, "Models folder", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.models_dir)
                            .margin(crate::theme::FIELD_MARGIN)
                            .desired_width(ui.available_width().max(200.0) - 90.0)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("not chosen yet"),
                    );
                    if ui.button("Choose…").clicked() {
                        asks.pick_models = true;
                    }
                });
                let pictures = crate::bundle::pictures_dir().display().to_string();
                row(ui, "Output folder", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.output_dir)
                            .margin(crate::theme::FIELD_MARGIN)
                            .desired_width(ui.available_width().max(200.0) - 90.0)
                            .font(egui::TextStyle::Monospace)
                            .hint_text(pictures),
                    );
                    if ui.button("Choose…").clicked() {
                        asks.pick_output = true;
                    }
                });
                note(
                    ui,
                    &format!(
                        "The built-in engine's: the models it reads and where it writes the images it makes. They apply when it starts; Restart engine applies them now. Workflows and uploaded inputs are kept in {}.",
                        crate::bundle::data_dir().display()
                    ),
                );
            }
        }
        let g = "Memory";
        if hit(q, g, "Unload models when idle") || hit(q, g, "Release text encoders after encoding") {
            theme::section(ui, g);
        }
        if hit(q, g, "Unload models when idle") {
            let s = &mut self.shell.settings;
            let name = |m: u32| match m {
                0 => "Never".to_string(),
                m => format!("After {}", crate::words::count(m as usize, "minute", "minutes")),
            };
            row(ui, "Unload models when idle", |ui| {
                egui::ComboBox::from_id_salt("unload minutes")
                    .selected_text(name(s.unload_minutes))
                    .show_ui(ui, |ui| {
                        for m in [0, 5, 15, 30, 60] {
                            crate::theme::choose(ui, &mut s.unload_minutes, m, name(m));
                        }
                    })
                    .response
                    .on_hover_text(
                        "The engine frees the GPU memory and RAM its models hold when no job has run for this long; the next run loads them again. Engine > Free memory does it at once.",
                    );
            });
        }
        if hit(q, g, "Release text encoders after encoding") {
            let s = &mut self.shell.settings;
            row_bare(ui, |ui| {
                ui.checkbox(&mut s.release_text_encoders, "Release text encoders after encoding")
                    .on_hover_text(
                        "Frees the text encoder's GPU memory and RAM before sampling: for a machine short of memory. Prompts already encoded are reused; a new prompt loads the encoder again, which takes a few seconds or more.",
                    );
            });
        }
    }

    /// How the engine deletes (kept by the engine, for every app that uses it), and where saved pictures go.
    fn page_files(&mut self, ui: &mut egui::Ui, q: &str, asks: &mut Asks) {
        let _ = &asks;
        let g = "Deleting";
        let names = [
            "When deleting",
            "Move to the trash",
            "Delete at once",
            "Empty the trash after",
        ];
        if names.iter().any(|n| hit(q, g, n)) {
            theme::section(ui, g);
            if !self.files_supported() {
                note(ui, "Update the engine to choose how it deletes.");
            } else {
                let write = self.files.write == Some(true);
                let mut fs = self.files.settings.unwrap_or_default();
                let was = fs;
                ui.add_enabled_ui(write, |ui| {
                    row(ui, "When deleting", |ui| {
                        let name = |t: bool| {
                            if t {
                                "Move to the trash"
                            } else {
                                "Delete at once (asks each time)"
                            }
                        };
                        egui::ComboBox::from_id_salt("when deleting")
                            .selected_text(name(fs.trash))
                            .show_ui(ui, |ui| {
                                for t in [true, false] {
                                    crate::theme::choose(ui, &mut fs.trash, t, name(t));
                                }
                            });
                    });
                    ui.add_enabled_ui(fs.trash, |ui| {
                        row(ui, "Empty the trash after", |ui| {
                            let name = |d: u32| match d {
                                0 => "Never".to_string(),
                                d => crate::words::count(d as usize, "day", "days"),
                            };
                            egui::ComboBox::from_id_salt("keep days")
                                .selected_text(name(fs.keep_days))
                                .show_ui(ui, |ui| {
                                    for d in [0, 7, 30, 90] {
                                        crate::theme::choose(ui, &mut fs.keep_days, d, name(d));
                                    }
                                })
                                .response
                                .on_hover_text(
                                    "The engine deletes what has been in the trash this long, checking hourly",
                                );
                        });
                    });
                });
                note(ui, "The engine keeps these, for every app that uses it.");
                if fs != was && write {
                    self.set_file_settings(fs);
                }
            }
        }
        let g = "Downloads";
        if hit(q, g, "Downloads folder") {
            theme::section(ui, g);
            #[cfg(not(target_arch = "wasm32"))]
            {
                let s = &mut self.shell.settings;
                let downloads = crate::save::imp::downloads().display().to_string();
                row(ui, "Downloads folder", |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.save_dir)
                            .margin(crate::theme::FIELD_MARGIN)
                            .desired_width(ui.available_width().max(200.0) - 90.0)
                            .font(egui::TextStyle::Monospace)
                            .hint_text(downloads),
                    );
                    if ui.button("Choose…").clicked() {
                        asks.pick_save_dir = true;
                    }
                });
                note(
                    ui,
                    "Where images you save and files you download from the engine go. Empty: your Downloads folder.",
                );
            }
            #[cfg(target_arch = "wasm32")]
            row(ui, "Downloads folder", |ui| {
                ui.label(
                    RichText::new("the browser's downloads")
                        .color(theme::text_body())
                        .size(12.5),
                );
            });
        }
    }

    fn page_about(&mut self, ui: &mut egui::Ui, q: &str) {
        let g = "Version";
        if hit(q, g, "Version") {
            theme::section(ui, g);
            row(ui, "Version", |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(concat!("Pixelago ", env!("CARGO_PKG_VERSION")))
                            .color(theme::text_body())
                            .size(12.5),
                    )
                    .truncate(),
                );
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let g = "Updates";
            let daily = "Check for updates once a day";
            if hit(q, g, daily) || hit(q, g, "Check now") {
                theme::section(ui, g);
                let s = &mut self.shell.settings;
                let u = &mut self.shell.updates;
                row_bare(ui, |ui| {
                    ui.checkbox(&mut s.check_updates, daily);
                    if ui
                        .add_enabled(u.said != "Checking…", egui::Button::new("Check now"))
                        .clicked()
                    {
                        u.check_now();
                    }
                });
                if !u.said.is_empty() {
                    let n = u.said.clone();
                    note(ui, &n);
                }
                let show = u.available.is_some() || u.ready.is_some();
                if !u.error.is_empty() {
                    let n = format!("The last update was not installed: {}.", u.error);
                    note(ui, &n);
                }
                let mut open = false;
                row_bare(ui, |ui| {
                    open = show && ui.add(theme::ghost("Show the update")).clicked();
                    self.go_back_ui(ui);
                });
                if open {
                    self.shell.updates.open = true;
                }
            }
        }
        let g = "Graphics";
        if hit(q, g, "Renderer") {
            theme::section(ui, g);
            let r = self.shell.renderer.clone();
            row(ui, "Renderer", |ui| {
                ui.add(egui::Label::new(RichText::new(r).color(theme::text_body()).size(12.5)).truncate());
            });
        }
        let g = "This app's files";
        if ["Preferences file", "Open workflows", "Engine log"]
            .iter()
            .any(|n| hit(q, g, n))
        {
            theme::section(ui, g);
            #[cfg(not(target_arch = "wasm32"))]
            {
                let d = crate::settings::dir();
                for (name, file) in [
                    ("Preferences file", "settings.json"),
                    ("Open workflows", "session.json"),
                    ("Engine log", "engine.log"),
                ] {
                    if hit(q, g, name) {
                        let path = d.join(file).display().to_string();
                        row(ui, name, |ui| {
                            if ui
                                .add(theme::ghost("Open folder"))
                                .on_hover_text("Show the folder it is in")
                                .clicked()
                                && let Err(e) = crate::dirs::open(&d)
                            {
                                self.set_status(&format!("Cannot open {}: {e}", d.display()), true);
                            }
                            ui.add(
                                egui::Label::new(RichText::new(path).font(theme::mono(11.5)).color(theme::muted()))
                                    .truncate(),
                            );
                        });
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            note(ui, "Kept in this browser's local storage for this address.");
        }
    }

    /// The Keymap page: each command and its key; a click on the key waits for a new one (Esc cancels), "None"
    /// leaves the command without a key, "Reset" puts its default back. Keys used twice are flagged.
    fn page_keymap(&mut self, ui: &mut egui::Ui, q: &str) {
        use crate::keys::{self, DEFS, GROUPS};
        let ctx = ui.ctx().clone();
        let mut waiting: Option<keys::Action> = ctx.data(|d| d.get_temp(capture_id())).flatten();
        // the key pressed while waiting (Escape cancels)
        if let Some(a) = waiting {
            let got = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    // (a modifier on its own is not a key: wait for the key it is held with)
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if !is_modifier(*key) => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some((key, m)) = got {
                // (taken: Esc then cancels the wait without closing the window, and no command sees the key)
                ctx.input_mut(|i| {
                    if let Some(k) = i
                        .events
                        .iter()
                        .position(|e| matches!(e, egui::Event::Key { key: k, pressed: true, .. } if *k == key))
                    {
                        i.events.remove(k);
                    }
                });
                if key != egui::Key::Escape || m.any() {
                    let sc = egui::KeyboardShortcut::new(
                        egui::Modifiers {
                            command: m.command || m.ctrl || m.mac_cmd,
                            shift: m.shift,
                            alt: m.alt,
                            ..Default::default()
                        },
                        key,
                    );
                    self.set_key(a, Some(sc));
                }
                waiting = None;
            }
        }
        let clashes = keys::clashes();
        let s = &self.shell.settings;
        let mut change: Option<(keys::Action, Option<Option<egui::KeyboardShortcut>>)> = None;
        for g in GROUPS {
            let rows: Vec<&keys::Def> = DEFS.iter().filter(|d| d.group == g && hit(q, g, d.name)).collect();
            if rows.is_empty() {
                continue;
            }
            theme::section(ui, g);
            for d in rows {
                let name = if d.native_only {
                    format!("{} ¹", d.name)
                } else {
                    d.name.to_string()
                };
                row(ui, &name, |ui| {
                    let now = keys::label(d.action);
                    let on = waiting == Some(d.action);
                    let text = if on {
                        "Press a key…".to_string()
                    } else if now.is_empty() {
                        "None".to_string()
                    } else {
                        now
                    };
                    let b = egui::Button::new(RichText::new(text).font(theme::mono(11.5)).color(if on {
                        theme::accent_text()
                    } else {
                        theme::text()
                    }))
                    .min_size(vec2(150.0, 24.0))
                    .stroke(Stroke::new(
                        1.0,
                        if on {
                            theme::accent()
                        } else if clashes.contains_key(&d.action) {
                            theme::err_text()
                        } else {
                            theme::hair()
                        },
                    ));
                    if ui
                        .add(b)
                        .on_hover_text("Click, then press the new key (Esc cancels)")
                        .clicked()
                    {
                        waiting = if on { None } else { Some(d.action) };
                    }
                    if keys::shortcut(d.action).is_some()
                        && ui
                            .add(theme::ghost("Clear"))
                            .on_hover_text("No key for this command")
                            .clicked()
                    {
                        change = Some((d.action, Some(None)));
                    }
                    if s.keys.contains_key(d.id)
                        && ui
                            .add(theme::ghost("Reset"))
                            .on_hover_text(format!(
                                "Back to {}",
                                if d.default.is_some() {
                                    keys::format(d.default)
                                } else {
                                    "none".into()
                                }
                            ))
                            .clicked()
                    {
                        change = Some((d.action, None));
                    }
                    if let Some(other) = clashes.get(&d.action) {
                        ui.label(
                            RichText::new(format!("also {other}"))
                                .color(theme::err_text())
                                .size(11.5),
                        );
                    }
                });
            }
        }
        for (g, rows) in super::menus::FIXED {
            let fixed: Vec<&(&str, &str)> = rows.iter().filter(|(w, _)| hit(q, g, w)).collect();
            if !fixed.is_empty() {
                theme::section(ui, g);
                for (w, how) in fixed {
                    row(ui, w, |ui| {
                        ui.label(RichText::new(*how).font(theme::mono(11.0)).color(theme::faint()));
                    });
                }
            }
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "¹ In the app only: a browser keeps these keys. Copy, cut, paste, the mouse and the fields' keys cannot be changed.",
            )
            .color(theme::faint())
            .size(11.5),
        );
        match change {
            Some((a, Some(sc))) => self.set_key(a, sc),
            Some((a, None)) => {
                self.shell.settings.keys.remove(keys::def_of(a).id);
                keys::load(&self.shell.settings.keys);
            }
            None => {}
        }
        keys::set_capturing(waiting.is_some());
        ctx.data_mut(|d| d.insert_temp(capture_id(), waiting));
    }

    /// Gives a command a key (None: no key); its default is kept as no entry.
    fn set_key(&mut self, a: crate::keys::Action, sc: Option<egui::KeyboardShortcut>) {
        let d = crate::keys::def_of(a);
        let keys = &mut self.shell.settings.keys;
        if sc == d.default {
            keys.remove(d.id);
        } else {
            keys.insert(d.id.to_string(), crate::keys::format(sc));
        }
        crate::keys::load(keys);
    }

    /// Puts a section's preferences back as they came.
    fn restore_defaults(&mut self, sec: Sec) {
        let d = Settings::default();
        let s = &mut self.shell.settings;
        match sec {
            Sec::Interface => {
                s.tooltip_delay = d.tooltip_delay;
                s.system_title_bar = d.system_title_bar;
                s.notify = d.notify;
                s.templates_on_new = d.templates_on_new;
                s.seeds_before = d.seeds_before;
                s.left_width = d.left_width;
                s.right_width = d.right_width;
            }
            Sec::Appearance => {
                s.accent = d.accent;
                s.theme = d.theme;
                s.ui_scale = d.ui_scale;
                self.shell.scale_edit = None;
            }
            Sec::Canvas => {
                s.stats = d.stats;
                s.monitor = d.monitor;
                s.minimap = d.minimap;
                s.zoom_sensitivity = d.zoom_sensitivity;
                s.graph_stays = d.graph_stays;
                s.dot_grid = d.dot_grid;
                s.grid_style = d.grid_style.clone();
                s.grid_major = d.grid_major;
                s.grid_strength = d.grid_strength;
                s.sel_toolbar = d.sel_toolbar;
                s.snap = d.snap;
                s.snap_size = d.snap_size;
                s.grid = d.grid;
                s.wire_style = d.wire_style;
                s.wire_width = d.wire_width;
                s.wire_highlight = d.wire_highlight;
                s.wire_flow = d.wire_flow;
                s.full_shows = d.full_shows;
            }
            Sec::Keymap => {
                s.keys.clear();
                crate::keys::load(&s.keys);
            }
            // (the models folder stays: it is where the models are, not a taste)
            Sec::Engine => {
                s.engine_url = d.engine_url;
                s.engine_command = d.engine_command;
                s.auto_start = d.auto_start;
                s.unload_minutes = d.unload_minutes;
                s.release_text_encoders = d.release_text_encoders;
                s.output_dir = d.output_dir;
            }
            Sec::Files => {
                s.save_dir = d.save_dir;
                if self.files.write == Some(true) {
                    self.set_file_settings(Default::default());
                }
            }
            Sec::About => {
                s.check_updates = d.check_updates;
            }
        }
    }

    /// After the window: store what changed, apply it, and do what its buttons asked.
    fn prefs_after(&mut self, ctx: &egui::Context, now: f64, before: Settings, asks: Asks) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if asks.pick_models
                && let Some(p) = rfd::FileDialog::new().set_title("Your models folder").pick_folder()
            {
                self.shell.settings.models_dir = p.display().to_string();
            }
            if asks.pick_output
                && let Some(p) = rfd::FileDialog::new()
                    .set_title("The engine's output folder")
                    .pick_folder()
            {
                self.shell.settings.output_dir = p.display().to_string();
            }
            if asks.pick_save_dir {
                let start = crate::save::imp::save_dir(&self.shell.settings.save_dir);
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("Your downloads folder")
                    .set_directory(start)
                    .pick_folder()
                {
                    self.shell.settings.save_dir = p.display().to_string();
                }
            }
        }
        if asks.reset_panels {
            self.reset_panels = true;
        }
        if self.shell.settings.unload_minutes != before.unload_minutes
            || self.shell.settings.release_text_encoders != before.release_text_encoders
        {
            self.send_memory_settings();
        }
        if self.shell.settings != before {
            self.shell.settings = self.shell.settings.clone().clamped();
            self.apply_settings(ctx);
            self.store_settings();
        }
        if asks.reconnect {
            self.url = self.shell.settings.engine_url.clone();
            self.let_go();
            self.connect(ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if asks.start {
                self.start_engine(now);
            }
            if asks.stop {
                self.stop_engine();
            }
            if asks.restart {
                self.stop_engine();
                self.start_engine(now);
            }
        }
        let _ = (
            now,
            asks.start,
            asks.stop,
            asks.restart,
            asks.pick_save_dir,
            asks.pick_models,
            asks.pick_output,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    thread_local! {
        /// Every group and name a page asked `hit` about, while it was drawn.
        pub(super) static SEEN: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
    }

    /// The search finds every row: each page's names and groups are all in its section's list (which lights the
    /// section up in a search, and finds it from the other sections' pages), and the list names nothing the page lacks.
    #[test]
    fn each_sections_search_list_is_its_pages_rows() {
        use super::super::{Test, shell::Shell};
        let mut a = App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:8190".into(),
            Test::default(),
        );
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for sec in Sec::ALL {
            SEEN.with(|s| s.borrow_mut().clear());
            // drawn whole (nothing searched), then searched for what matches nothing: every `hit` is then asked, none
            // passed over by an `||` or `any` that a match ends early
            for q in ["", "\u{1}"] {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900.0, 2400.0))),
                    ..Default::default()
                };
                let _ = ctx.run_ui(raw, |ui| a.prefs_page(ui, sec, q, &mut Asks::default()));
            }
            let seen = SEEN.with(|s| s.borrow().clone());
            let listed: BTreeSet<String> = sec.names().iter().map(|n| n.to_string()).collect();
            let unlisted: Vec<&String> = seen.difference(&listed).collect();
            let stale: Vec<&String> = listed
                .difference(&seen)
                .filter(|n| !(sec == Sec::Keymap && KEY_ALIASES.contains(&n.as_str())))
                .collect();
            assert!(
                unlisted.is_empty(),
                "{sec:?}: rows the search does not know: {unlisted:?}"
            );
            assert!(stale.is_empty(), "{sec:?}: names the page has no row for: {stale:?}");
        }
    }

    /// The window drawn for a few frames on a screen of this size (in the interface's units); where it is after.
    fn window_on(a: &mut App, ctx: &egui::Context, screen: egui::Vec2) -> egui::Rect {
        let mut at = None;
        for _ in 0..4 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)),
                ..Default::default()
            };
            let _ = ctx.run_ui(raw, |ui| {
                a.prefs_window(ui.ctx(), 0.0);
                at = ui.ctx().memory(|m| m.area_rect(prefs_id()));
            });
        }
        at.unwrap()
    }

    fn with_window() -> (App, egui::Context) {
        use super::super::{Test, shell::Shell};
        let mut a = App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:8190".into(),
            Test::default(),
        );
        a.shell.open = true;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        (a, ctx)
    }

    /// No section's page sets the window's size: it stays as it was, whichever is shown.
    #[test]
    fn the_window_keeps_its_size_from_section_to_section() {
        let (mut a, ctx) = with_window();
        let mut sizes = vec![];
        for sec in Sec::ALL {
            a.shell.settings.prefs_section = sec.key().into();
            sizes.push((sec, window_on(&mut a, &ctx, vec2(1600.0, 1000.0)).size()));
        }
        assert!(sizes.iter().all(|s| s.1 == sizes[0].1), "{sizes:?}");
    }

    /// Every section's page fits across the window, as it opens and at its narrowest: nothing is cut off at the right.
    #[test]
    fn every_page_fits_across_the_window() {
        let (mut a, ctx) = with_window();
        let mut wide = vec![];
        for width in [880.0, 760.0] {
            let page = width - 204.0 - 2.0 * 18.0;
            for sec in Sec::ALL {
                let mut right = 0.0;
                for _ in 0..3 {
                    let raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1600.0, 2400.0))),
                        ..Default::default()
                    };
                    let _ = ctx.run_ui(raw, |ui| {
                        let room = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(page, 2400.0));
                        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(room));
                        a.prefs_page(&mut ui, sec, "", &mut Asks::default());
                        right = ui.min_rect().right();
                    });
                }
                if right > page + 0.5 {
                    wide.push(format!("{sec:?} in a {width} px window: {right} of {page} px"));
                }
            }
        }
        assert!(wide.is_empty(), "{wide:#?}");
    }

    /// The interface's scale changed (the screen then holds fewer, larger units): the window stays where it was on it.
    #[test]
    fn the_window_stays_in_its_place_when_the_scale_changes() {
        let (mut a, ctx) = with_window();
        let screen = vec2(2600.0, 1400.0);
        for scale in [1.0, 1.25, 1.5, 1.0] {
            let r = window_on(&mut a, &ctx, screen / scale);
            let middle = (screen / scale / 2.0).to_pos2();
            assert!(
                (r.center() - middle).length() < 2.0,
                "{scale}: {r:?}, not around {middle:?}"
            );
        }
        // a small screen at twice the size: the window shrinks to what there is
        let small = vec2(960.0, 540.0);
        let r = window_on(&mut a, &ctx, small);
        let room = egui::Rect::from_min_size(egui::Pos2::ZERO, small);
        assert!(room.expand(0.5).contains_rect(r), "{r:?} in {small:?}");
    }

    #[test]
    fn a_section_kept_before_the_regrouping_opens_where_it_went() {
        assert!(Sec::from_key("themes") == Sec::Appearance);
        assert!(Sec::from_key("viewport") == Sec::Canvas);
        assert!(Sec::from_key("system") == Sec::Engine);
        assert!(Sec::from_key("paths") == Sec::Files);
        assert!(Sec::ALL.into_iter().all(|s| Sec::from_key(s.key()) == s));
    }
}
