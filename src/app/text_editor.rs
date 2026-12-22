//! The large text editor: a node's multiline value (a prompt, a system prompt) opened in a window of its own, at the
//! app's own text size whatever the canvas's zoom. What is typed goes straight into the node, as in its box; the
//! canvas stays in view and in use beside it.

use egui::{RichText, vec2};
use pixelago_protocol::Input;

use super::{App, properties};
use crate::editor::{choices, vars};
use crate::theme;

/// The text's size: larger than the app's own, for reading and writing at length.
const FONT: f32 = 16.0;

/// The size of what the next run sends, under the text.
const PREVIEW_FONT: f32 = 14.0;

/// What the editor has open: the tab and the node, and the input's name.
pub(super) struct TextEditor {
    tab: u64,
    node: u32,
    input: String,
    /// the keyboard given to the text once, as it opens
    focused: bool,
}

impl App {
    /// The large text editor: opened on the value whose ⤢ was clicked (on a node or in the Node tab), and while open,
    /// its window. It closes itself when its node or value goes, or another workflow's tab is shown.
    pub(super) fn text_window(&mut self, ctx: &egui::Context) {
        if let Some((node, input)) = self.shared.expand.take() {
            self.text_editor = Some(TextEditor {
                tab: self.here(),
                node,
                input,
                focused: false,
            });
        }
        let Some(e) = &mut self.text_editor else { return };
        if e.tab != self.tabs[self.cur].id {
            self.text_editor = None;
            return;
        }
        let tab = &mut self.tabs[self.cur];
        let g = &mut tab.graph;
        let picks = &mut g.choices;
        let scope = vars::Scope {
            workflow: &g.vars,
            outer: &self.shared.outer,
            builtins: &self.shared.builtins,
            seed: picks.seed,
        };
        let Some(n) = g.nodes.iter_mut().find(|n| n.id == e.node) else {
            self.text_editor = None;
            return;
        };
        let spec = n.spec(&self.cat);
        let label = spec
            .and_then(|t| t.inputs.iter().find(|i| i.name == e.input))
            .map_or(e.input.clone(), |i| i.label().to_string());
        let title = format!("{} · {label}", n.title(spec));
        let locked = n.locked;
        let value_node = crate::editor::values::is_value(&n.kind);
        let Some(Input::Text(text)) = n.lits.get_mut(&e.input) else {
            self.text_editor = None;
            return;
        };
        let screen = ctx.content_rect();
        let mut open = true;
        let mut changed = false;
        let mut escaped = false;
        let shown = egui::Window::new(title)
            // (one window for every value: its place and size kept from one to the next)
            .id(egui::Id::new("text editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size(vec2(320.0, 200.0))
            .default_size((screen.size() * 0.66).min(vec2(1100.0, 900.0)))
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(screen.center())
            .show(ctx, |ui| {
                let foot = ui.text_style_height(&egui::TextStyle::Small) + ui.spacing().item_spacing.y + 4.0;
                // a text with choices or variables: what the next run sends, under the box (at most a quarter of the
                // window, scrolling past that)
                let preview = !value_node && (choices::has_choices(text) || vars::has_refs(text));
                let (node, input) = (e.node, e.input.clone());
                let next = |text: &str, seed: u64| vars::resolve_text(text, &scope.with_seed(seed), node, &input);
                let pfont = egui::FontId::proportional(PREVIEW_FONT);
                let cap = (ui.available_height() * 0.25).max(PREVIEW_FONT * 3.0);
                let strip = if preview {
                    let wrap = ui.available_width() - 2.0 * 14.0;
                    let sent = next(text, picks.seed);
                    let g = ui.fonts_mut(|f| f.layout(sent, pfont.clone(), theme::muted(), wrap));
                    // (its heading row, the text, the frame's margins, and the gap above it)
                    26.0 + g.size().y.min(cap) + 2.0 * 10.0 + 2.0 + 2.0 * ui.spacing().item_spacing.y
                } else {
                    0.0
                };
                let h = (ui.available_height() - foot - strip).max(80.0);
                // the box: the field's fill and hairline (no accent while it has the keyboard: it always has), room
                // round the text; the text scrolls inside it
                let pad = vec2(14.0, 12.0);
                let font = egui::FontId::proportional(FONT);
                egui::Frame::NONE
                    .fill(theme::field())
                    .stroke(egui::Stroke::new(1.0, theme::hair()))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS))
                    .inner_margin(egui::Margin::symmetric(pad.x as i8, pad.y as i8))
                    .show(ui, |ui| {
                        let inner = (h - 2.0 * pad.y - 2.0).max(40.0);
                        egui::ScrollArea::vertical()
                            .max_height(inner)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                // (as many rows as fill the box: a short text's box still fills it, to click anywhere
                                // in)
                                let row = ui.fonts_mut(|f| f.row_height(&font));
                                let rows = (inner / row).floor().max(1.0) as usize;
                                let tid = egui::Id::new(("text editor", e.node, &e.input));
                                let before = crate::text_box::before(ui, tid, text);
                                let mut shown = egui::TextEdit::multiline(text)
                                    .id(tid)
                                    .font(font.clone())
                                    .frame(egui::Frame::NONE)
                                    .margin(egui::Margin::ZERO)
                                    .interactive(!locked)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(rows)
                                    .show(ui);
                                crate::text_box::after(ui, tid, text, &mut shown, before);
                                let te = shown.response;
                                if !e.focused {
                                    te.request_focus();
                                    e.focused = true;
                                }
                                changed |= te.changed();
                                // Esc in the text: it gives up the keyboard, and the window closes
                                escaped = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
                            });
                    });
                if preview {
                    ui.add_space(ui.spacing().item_spacing.y);
                    egui::Frame::NONE
                        .fill(theme::raised())
                        .corner_radius(egui::CornerRadius::same(theme::RADIUS))
                        .inner_margin(egui::Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Next run").color(theme::faint()).size(12.0))
                                    .on_hover_text(
                                        "The text the next run sends: its choices picked, its variables filled in",
                                    );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    changed |= properties::new_picks(ui, picks, node, &input);
                                });
                            });
                            egui::ScrollArea::vertical()
                                .id_salt("next run")
                                .max_height(cap)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(next(text, picks.seed)).font(pfont).color(theme::muted()),
                                        )
                                        .selectable(true)
                                        .wrap(),
                                    );
                                });
                        });
                }
                let lines = text.lines().count().max(1);
                let chars = text.chars().count();
                let mut foot = format!(
                    "{} · {}",
                    crate::words::count(chars, "character", "characters"),
                    crate::words::count(lines, "line", "lines")
                );
                if locked {
                    foot.push_str(" · the node is locked");
                }
                ui.label(RichText::new(foot).small().color(theme::faint()));
            });
        theme::close_hover(ctx, &shown);
        if changed {
            self.sync_json();
        }
        if !open || escaped {
            self.text_editor = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, pos2, vec2};
    use pixelago_protocol::Input;

    use super::super::{App, Test, shell::Shell};
    use crate::settings::Settings;

    fn frame(a: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(raw, |ui| a.text_window(ui.ctx()));
    }

    fn text(a: &App, node: u32) -> Option<String> {
        match a.tabs[a.cur].graph.node(node)?.lits.get("text") {
            Some(Input::Text(t)) => Some(t.clone()),
            _ => None,
        }
    }

    /// A ⤢ clicked opens its value in the editor, with the keyboard; what is typed there is the node's at once. Esc
    /// closes it, and so does its node going.
    #[test]
    fn the_large_editor_edits_the_nodes_text_and_closes_with_esc_or_its_node() {
        let mut a = App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        let ctx = egui::Context::default();
        let id = a.tabs[a.cur].graph.add("X", pos2(0.0, 0.0), &a.cat);
        let n = a.tabs[a.cur].graph.node_mut(id).unwrap();
        n.lits.insert("text".into(), Input::Text("a cat".into()));
        a.shared.expand = Some((id, "text".into()));
        frame(&mut a, &ctx, vec![]);
        assert!(a.text_editor.is_some(), "open");
        frame(&mut a, &ctx, vec![egui::Event::Text(" on a mat".into())]);
        assert_eq!(text(&a, id).as_deref(), Some("a cat on a mat"), "typed into the node");
        assert!(
            a.tabs[a.cur].graph_text.contains("a cat on a mat"),
            "and the JSON kept in step"
        );
        let esc = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&mut a, &ctx, vec![esc]);
        assert!(a.text_editor.is_none(), "Esc closes it");
        // open again, then the node goes
        a.shared.expand = Some((id, "text".into()));
        frame(&mut a, &ctx, vec![]);
        assert!(a.text_editor.is_some());
        a.tabs[a.cur].graph.nodes.retain(|n| n.id != id);
        frame(&mut a, &ctx, vec![]);
        assert!(a.text_editor.is_none(), "closed with its node");
    }

    /// A text with choices: under its box, what the next run sends, the box shorter to make room for it.
    #[test]
    fn a_text_with_choices_shows_the_next_run_under_its_box() {
        let box_h = |t: &str| {
            let mut a = App::with(
                Shell::with(Settings::default()),
                "ws://127.0.0.1:1".into(),
                Test::default(),
            );
            let ctx = egui::Context::default();
            let id = a.tabs[a.cur].graph.add("X", pos2(0.0, 0.0), &a.cat);
            let n = a.tabs[a.cur].graph.node_mut(id).unwrap();
            n.lits.insert("text".into(), Input::Text(t.into()));
            a.shared.expand = Some((id, "text".into()));
            frame(&mut a, &ctx, vec![]);
            frame(&mut a, &ctx, vec![]);
            ctx.read_response(egui::Id::new(("text editor", id, "text")))
                .expect("the box")
                .rect
                .height()
        };
        let (plain, picked) = (box_h("a red car"), box_h("a {red|blue} car"));
        assert!(picked < plain - 30.0, "room for the next run: {picked} against {plain}");
    }
}
