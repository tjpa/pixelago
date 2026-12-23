//! The console's lines as text to select and copy: dragged over (past an edge it scrolls), a word by double-click, a
//! line by triple-click or right-click. Only the lines in view are laid out, so the selection is kept as places in the
//! lines, not in what is drawn; a line's number stays its own as old lines go and new ones come.

use std::ops::Range;

use egui::{Rect, Sense, pos2, vec2};

use super::console::{Console, From, Line};
use crate::theme;

/// The gap between two lines.
const GAP: f32 = 2.0;

/// A place between two characters: the line's number, and the characters before it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub line: u64,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub anchor: Place,
    pub head: Place,
}

impl Selection {
    /// Its two ends, the first in the text first.
    pub fn range(&self) -> (Place, Place) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    /// The characters of line `n` (`text`) in it, and whether it goes on to the next line.
    pub fn part(&self, n: u64, text: &str) -> Option<(Range<usize>, bool)> {
        let (a, b) = self.range();
        if a == b || n < a.line || n > b.line {
            return None;
        }
        let len = text.chars().count();
        let from = if n == a.line { a.col.min(len) } else { 0 };
        let to = if n == b.line { b.col.min(len) } else { len };
        Some((from..to, n < b.line))
    }

    fn holds(&self, p: Place) -> bool {
        let (a, b) = self.range();
        a <= p && p < b
    }
}

/// The characters `r` of `text`.
pub fn slice(text: &str, r: Range<usize>) -> &str {
    let at = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    &text[at(r.start)..at(r.end)]
}

/// The word at `col` (what stands between two spaces: a file's path is one).
fn word_at(text: &str, col: usize) -> Range<usize> {
    let chars: Vec<char> = text.chars().collect();
    let col = col.min(chars.len());
    let from = chars[..col]
        .iter()
        .rposition(|c| c.is_whitespace())
        .map_or(0, |i| i + 1);
    let to = chars[col..]
        .iter()
        .position(|c| c.is_whitespace())
        .map_or(chars.len(), |i| col + i);
    from..to
}

fn whole(n: u64, r: Range<usize>) -> Selection {
    Selection {
        anchor: Place { line: n, col: r.start },
        head: Place { line: n, col: r.end },
    }
}

impl Console {
    /// The lines, scrolling both ways and keeping to the newest.
    pub(super) fn lines_ui(&mut self, ui: &mut egui::Ui) {
        let font = theme::mono(12.0);
        let row = ui.fonts_mut(|f| f.row_height(&font)) + GAP;
        let id = egui::Id::new("console text");
        // (a drag's lines stay under the pointer while new ones come)
        let dragging = ui.ctx().is_being_dragged(id);
        let shown: Vec<(u64, &Line)> = self.shown().collect();
        let mut selected = self.selected;
        let mut active = self.active;
        let (mut copy, mut select_all, mut clear) = (false, false, false);
        egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(!dragging)
            .show_viewport(ui, |ui, view| {
                let origin = ui.max_rect().min;
                ui.set_height(row * shown.len() as f32);
                let lay = |ui: &egui::Ui, l: &Line| {
                    let color = if l.error {
                        theme::err_text()
                    } else if l.from == From::App {
                        theme::accent_text()
                    } else {
                        theme::text_body()
                    };
                    ui.painter().layout_no_wrap(l.text.clone(), font.clone(), color)
                };
                let seen = view.translate(origin.to_vec2());
                // (one widget under all the lines; on a touch screen a drag scrolls)
                let sense = if ui.input(|i| i.has_touch_screen()) {
                    Sense::click()
                } else {
                    Sense::click_and_drag()
                };
                let r = ui.interact(seen, id, sense).on_hover_cursor(egui::CursorIcon::Text);

                // the place at `p`: above the lines the first's start, below them the last's end
                let place = |ui: &egui::Ui, p: egui::Pos2| {
                    let y = (p.y - origin.y) / row;
                    if y >= shown.len() as f32 {
                        let (n, l) = shown[shown.len() - 1];
                        return Place {
                            line: n,
                            col: l.text.chars().count(),
                        };
                    }
                    let (n, l) = shown[y.max(0.0) as usize];
                    let col = lay(ui, l).cursor_from_pos(vec2(p.x - origin.x, 0.0)).index.0;
                    Place { line: n, col }
                };
                // the line under `p`
                let line = |p: egui::Pos2| {
                    let y = (p.y - origin.y) / row;
                    (y >= 0.0).then(|| shown.get(y as usize).copied()).flatten()
                };
                let (pressed, secondary, shift, at) = ui.input(|i| {
                    (
                        i.pointer.any_pressed(),
                        i.pointer.secondary_pressed(),
                        i.modifiers.shift,
                        i.pointer.interact_pos(),
                    )
                });
                if pressed {
                    active = r.is_pointer_button_down_on();
                }
                if let Some(at) = at {
                    if pressed && !secondary && active {
                        let head = place(ui, at);
                        let anchor = selected.filter(|_| shift).map_or(head, |s| s.anchor);
                        selected = Some(Selection { anchor, head });
                    }
                    if r.dragged_by(egui::PointerButton::Primary)
                        && let Some(s) = &mut selected
                    {
                        s.head = place(ui, at.clamp(seen.min, seen.max));
                        // past an edge: scrolls that way, faster further out
                        let past = at - at.clamp(seen.min, seen.max);
                        if past != egui::Vec2::ZERO {
                            let dt = ui.input(|i| i.stable_dt).min(0.05);
                            ui.scroll_with_delta_animation(-past * 10.0 * dt, egui::style::ScrollAnimation::none());
                            ui.ctx().request_repaint();
                        }
                    }
                    if r.triple_clicked() {
                        if let Some((n, l)) = line(at) {
                            selected = Some(whole(n, 0..l.text.chars().count()));
                        }
                    } else if r.double_clicked()
                        && let Some((n, l)) = line(at)
                    {
                        selected = Some(whole(n, word_at(&l.text, place(ui, at).col)));
                    }
                    // a right-click outside the selection takes the line under it
                    if r.secondary_clicked() && !selected.is_some_and(|s| s.holds(place(ui, at))) {
                        selected = line(at).map(|(n, l)| whole(n, 0..l.text.chars().count()));
                    }
                }

                let first = ((view.min.y / row).max(0.0) as usize).min(shown.len());
                let last = ((view.max.y / row).ceil().max(0.0) as usize).min(shown.len());
                let space = ui.fonts_mut(|f| f.glyph_width(&font, ' '));
                for (i, (n, l)) in shown.iter().enumerate().take(last).skip(first) {
                    let galley = lay(ui, l);
                    let min = origin + vec2(0.0, i as f32 * row);
                    let rect = Rect::from_min_size(min, vec2(galley.size().x + space, row));
                    // (the widest line in view says how far it scrolls)
                    ui.expand_to_include_rect(rect);
                    if let Some((part, on)) = selected.and_then(|s| s.part(*n, &l.text)) {
                        let x = |col: usize| min.x + galley.pos_from_cursor(egui::text::CCursor::new(col)).min.x;
                        // (a line's end taken too shows as a space's width)
                        let to = x(part.end) + if on { space } else { 0.0 };
                        ui.painter().rect_filled(
                            Rect::from_min_max(pos2(x(part.start), min.y), pos2(to, min.y + row)),
                            0.0,
                            ui.visuals().selection.bg_fill,
                        );
                    }
                    ui.painter()
                        .galley(min + vec2(0.0, GAP / 2.0), galley, theme::text_body());
                }

                r.context_menu(|ui| {
                    let some = selected.is_some_and(|s| s.anchor != s.head);
                    let item = |ui: &mut egui::Ui, label: &str, key: String, on: bool| {
                        ui.add_enabled(
                            on,
                            egui::Button::new(label)
                                .shortcut_text(egui::RichText::new(key).font(theme::mono(11.0)).color(theme::faint())),
                        )
                        .clicked()
                    };
                    if item(ui, "Copy", "Ctrl+C".into(), some) {
                        copy = true;
                        ui.close();
                    }
                    if item(
                        ui,
                        "Select all",
                        crate::keys::label(crate::keys::Action::SelectAll),
                        true,
                    ) {
                        select_all = true;
                        ui.close();
                    }
                    ui.separator();
                    if item(ui, "Clear", String::new(), true) {
                        clear = true;
                        ui.close();
                    }
                });
            });
        // (a pick from its menu leaves the keys with it)
        self.active = active || copy || select_all;
        self.selected = selected;
        if copy && let Some(text) = self.selected_text() {
            ui.ctx().copy_text(text);
        }
        if select_all {
            self.select_all();
        }
        if clear {
            self.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_what_stands_between_spaces() {
        let t = "saved /out/é_1.png  now";
        let w = |col| slice(t, word_at(t, col));
        assert_eq!(w(0), "saved");
        assert_eq!(w(9), "/out/é_1.png");
        assert_eq!(w(18), "/out/é_1.png", "at its end");
        assert_eq!(w(19), "");
        assert_eq!(w(99), "now");
    }
}
