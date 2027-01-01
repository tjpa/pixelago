//! The buttons under a window that asks something, the same in all of them: at the right the way out (Cancel, Not now)
//! and then what the window is for, and a third choice by itself at the left. Such a window has no ×, as it would do
//! the same as Cancel. Esc is Cancel, and Enter the main button unless that deletes something.

use crate::theme;
use eframe::egui::{self, Key, Modifiers, RichText};

/// How wide a window with a plain question is.
pub const WIDTH: f32 = 380.0;

/// Which of the buttons was chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Answer {
    Main,
    Cancel,
    Other,
}

/// The buttons of a window that asks something.
#[derive(Default)]
pub struct Answers<'a> {
    main: Option<&'a str>,
    deletes: bool,
    disabled: bool,
    tip: &'a str,
    cancel: Option<&'a str>,
    cancel_tip: &'a str,
    other: Option<&'a str>,
    other_loses: bool,
    other_tip: &'a str,
    busy: Option<&'a str>,
    holds_text: bool,
    holds_tools: bool,
}

impl<'a> Answers<'a> {
    /// `main` is what the window is for; Cancel is beside it.
    pub fn new(main: &'a str) -> Self {
        Self {
            main: Some(main),
            cancel: Some("Cancel"),
            ..Default::default()
        }
    }

    /// Nothing but a way out.
    pub fn only(cancel: &'a str) -> Self {
        Self {
            cancel: Some(cancel),
            ..Default::default()
        }
    }

    /// The main button alone, as after something is done; Esc is that one too.
    pub fn done(main: &'a str) -> Self {
        Self {
            main: Some(main),
            ..Default::default()
        }
    }

    /// The main button deletes something: it is red, and Enter does not press it.
    pub fn deletes(mut self) -> Self {
        self.deletes = true;
        self
    }

    pub fn enabled(mut self, on: bool) -> Self {
        self.disabled = !on;
        self
    }

    /// What is said over the main button, also while it is disabled.
    pub fn tip(mut self, tip: &'a str) -> Self {
        self.tip = tip;
        self
    }

    /// Other words for Cancel: an offer is put off ("Not now"), not called off.
    pub fn cancel(mut self, text: &'a str) -> Self {
        self.cancel = Some(text);
        self
    }

    pub fn cancel_tip(mut self, tip: &'a str) -> Self {
        self.cancel_tip = tip;
        self
    }

    /// The third choice, at the left.
    pub fn other(mut self, text: &'a str) -> Self {
        self.other = Some(text);
        self
    }

    /// The third choice, in red: it loses something.
    pub fn other_loses(mut self, text: &'a str) -> Self {
        self.other_loses = true;
        self.other(text)
    }

    pub fn other_tip(mut self, tip: &'a str) -> Self {
        self.other_tip = tip;
        self
    }

    /// There is a text in the window that Esc should not lose: pressed in a field, it leaves only that.
    pub fn holds_text(mut self) -> Self {
        self.holds_text = true;
        self
    }

    /// Its fields are settings of a tool: Enter in one only ends the typing there.
    pub fn holds_tools(mut self) -> Self {
        self.holds_tools = true;
        self
    }

    /// Something is under way, which is said at the left.
    pub fn busy(mut self, text: Option<&'a str>) -> Self {
        self.busy = text;
        self
    }

    /// The row at the bottom of a window; what was clicked, or chosen by a key.
    pub fn show(self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.add_space(10.0);
        ui.horizontal(|ui| self.inline(ui)).inner
    }

    /// The same in a row that is there already (the mask's tools).
    pub fn inline(self, ui: &mut egui::Ui) -> Option<Answer> {
        self.buttons(ui).or_else(|| self.by_key(ui))
    }

    /// A question in a panel, which takes no keys.
    pub fn in_panel(self, ui: &mut egui::Ui) -> Option<Answer> {
        ui.horizontal(|ui| self.buttons(ui)).inner
    }

    fn buttons(&self, ui: &mut egui::Ui) -> Option<Answer> {
        let mut answer = None;
        let tipped = |r: egui::Response, tip: &str| match tip {
            "" => r,
            t => r.on_hover_text(t).on_disabled_hover_text(t),
        };
        if let Some(text) = self.other {
            let b = match self.other_loses {
                true => theme::danger(text),
                false => egui::Button::new(text),
            };
            if tipped(ui.add(b), self.other_tip).clicked() {
                answer = Some(Answer::Other);
            }
        }
        if let Some(text) = self.busy {
            ui.spinner();
            ui.label(RichText::new(text).color(theme::muted()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(text) = self.main {
                let b = match self.deletes {
                    true => theme::danger(text),
                    false => theme::primary(text),
                };
                if tipped(ui.add_enabled(!self.disabled, b), self.tip).clicked() {
                    answer = Some(Answer::Main);
                }
            }
            if let Some(text) = self.cancel
                && tipped(ui.add(theme::ghost(text)), self.cancel_tip).clicked()
            {
                answer = Some(Answer::Cancel);
            }
        });
        answer
    }

    /// What the keys say. Of several such windows the one drawn last has them.
    fn by_key(&self, ui: &egui::Ui) -> Option<Answer> {
        let (ctx, me) = (ui.ctx(), ui.layer_id());
        let mut s = ctx.data(|d| d.get_temp::<Shown>(shown_id())).unwrap_or_default();
        let has_keys = s.top == Some(me);
        // (a field of this window that Enter was pressed in lets the keyboard go by itself; one over several lines, or a
        // button, keeps it)
        let focus = ctx.memory(|m| m.focused());
        let from_field = has_keys && s.mine && focus.is_none();
        let enter = s.enter
            || (from_field && !self.holds_tools && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)));
        let escape = s.escape && !(self.holds_text && s.typing);
        s.last = Some(me);
        s.typing = focus.is_some();
        s.pass = ctx.cumulative_pass_nr();
        s.mine = focus.is_none_or(|id| ctx.read_response(id).is_some_and(|r| r.layer_id == me));
        if has_keys {
            (s.escape, s.enter) = (false, false);
        }
        ctx.data_mut(|d| d.insert_temp(shown_id(), s));
        if !has_keys {
            return None;
        }
        if escape {
            return Some(if self.cancel.is_some() {
                Answer::Cancel
            } else {
                Answer::Main
            });
        }
        (enter && self.main.is_some() && !self.deletes && !self.disabled).then_some(Answer::Main)
    }
}

/// The windows that ask something, from one frame to the next.
#[derive(Clone, Copy, Default)]
struct Shown {
    /// the one drawn last in the frame before, which has the keys
    top: Option<egui::LayerId>,
    /// the one drawn last so far, when, and whether nothing outside it had the keyboard then
    last: Option<egui::LayerId>,
    pass: u64,
    mine: bool,
    /// whether something had the keyboard then
    typing: bool,
    /// the keys kept for `top`
    escape: bool,
    enter: bool,
}

fn shown_id() -> egui::Id {
    egui::Id::new("windows that ask")
}

/// At the beginning of a frame: while a window asks something, Esc and Enter are kept for it, so nothing under it takes
/// them. A menu that is open has them first, and what has the keyboard has Enter.
pub fn keep_keys(ctx: &egui::Context) {
    let Some(mut s) = ctx.data(|d| d.get_temp::<Shown>(shown_id())) else {
        return;
    };
    s.top = s.last.filter(|_| s.pass + 1 >= ctx.cumulative_pass_nr());
    (s.escape, s.enter) = (false, false);
    if s.top.is_some() && !egui::Popup::is_any_open(ctx) {
        let free = ctx.memory(|m| m.focused()).is_none();
        ctx.input_mut(|i| {
            s.escape = i.consume_key(Modifiers::NONE, Key::Escape);
            s.enter = free && i.consume_key(Modifiers::NONE, Key::Enter);
        });
    }
    ctx.data_mut(|d| d.insert_temp(shown_id(), s));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window drawn twice, with `keys` pressed the second time; what it answers then, and what is left of the keys.
    fn press(row: impl Fn() -> Answers<'static>, many_lines: Option<bool>, key: Key) -> (Option<Answer>, bool) {
        let ctx = &egui::Context::default();
        theme::apply(ctx);
        let (mut text, mut answer, mut left) = (String::new(), None, false);
        for k in 0..4 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))),
                ..Default::default()
            };
            if k == 3 {
                raw.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
            }
            let _ = ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                keep_keys(&ctx);
                left = ctx.input(|i| i.key_pressed(key));
                egui::Window::new("Ask").show(&ctx, |ui| {
                    ui.set_width(WIDTH);
                    match many_lines {
                        Some(true) => ui.text_edit_multiline(&mut text).request_focus(),
                        Some(false) if k < 3 => ui.text_edit_singleline(&mut text).request_focus(),
                        Some(false) => drop(ui.text_edit_singleline(&mut text)),
                        None => {}
                    }
                    answer = row().show(ui);
                });
            });
        }
        (answer, left)
    }

    #[test]
    fn escape_is_cancel_and_enter_the_main_button() {
        let save = || Answers::new("Save");
        assert_eq!(press(save, None, Key::Escape), (Some(Answer::Cancel), false));
        assert_eq!(press(save, None, Key::Enter), (Some(Answer::Main), false));
        assert_eq!(
            press(save, Some(false), Key::Enter).0,
            Some(Answer::Main),
            "from a field"
        );
        assert_eq!(press(save, Some(true), Key::Enter).0, None, "a new line in a text");
        assert_eq!(
            press(|| Answers::new("Delete").deletes(), None, Key::Enter),
            (None, false)
        );
        assert_eq!(press(|| Answers::new("Save").enabled(false), None, Key::Enter).0, None);
        assert_eq!(
            press(|| Answers::done("Close"), None, Key::Escape).0,
            Some(Answer::Main)
        );
        let text = || Answers::new("Send").holds_text();
        assert_eq!(press(text, Some(true), Key::Escape).0, None, "only the field is left");
        assert_eq!(press(text, None, Key::Escape).0, Some(Answer::Cancel));
        let tools = || Answers::new("Save").holds_tools();
        assert_eq!(press(tools, Some(false), Key::Enter).0, None, "a size that was typed");
        assert_eq!(press(tools, None, Key::Enter).0, Some(Answer::Main));
        assert_eq!(press(|| Answers::only("Hide"), None, Key::Enter).0, None);
    }
}
