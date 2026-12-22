//! A text box with Pixelago's own menu on a right-click: Cut, Copy, Paste and Select all, the same in every box (a
//! node's prompt, the Node tab, the large editor), natively and in the browser. A right-click keeps what is selected,
//! so the menu acts on it.

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::{TextEditOutput, TextEditState};
use egui::{Id, Ui};

/// What `before` saw, for `after`.
pub struct Before {
    kept: Option<CCursorRange>,
    pasted: bool,
}

/// Before the box `id` on `text` is shown: a paste the browser has since read put in (it reads the clipboard later),
/// and what is selected kept through a right-click (egui's box would put its cursor where the pointer is).
pub fn before(ui: &Ui, id: Id, text: &mut String) -> Before {
    let pasted = match web::take(id) {
        Some(Ok(p)) => {
            replace_selection(ui.ctx(), id, text, &p);
            true
        }
        Some(Err(())) => {
            let now = ui.input(|i| i.time);
            ui.data_mut(|d| d.insert_temp(refused_id(id), now));
            false
        }
        None => false,
    };
    let kept = ui
        .input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary))
        .then(|| TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range()))
        .flatten();
    Before { kept, pasted }
}

/// After the box (`out`, shown with `.id(id)` on `text`): its menu. What the menu changes (Cut, a paste in the
/// browser) marks the response changed, as typing does.
pub fn after(ui: &Ui, id: Id, text: &mut String, out: &mut TextEditOutput, b: Before) {
    menu(ui, id, text, out, b, true);
}

/// `after` for a box whose text is hidden (a password's dots): Cut and Copy are left out of its menu, which would
/// copy the dots, or the secret where nobody sees it go.
pub fn after_hidden(ui: &Ui, id: Id, text: &mut String, out: &mut TextEditOutput, b: Before) {
    menu(ui, id, text, out, b, false);
}

fn menu(ui: &Ui, id: Id, text: &mut String, out: &mut TextEditOutput, b: Before, copies: bool) {
    if let Some(range) = b.kept
        && let Some(mut st) = TextEditState::load(ui.ctx(), id)
    {
        st.cursor.set_char_range(Some(range));
        st.store(ui.ctx(), id);
        out.cursor_range = Some(range);
    }
    if b.pasted {
        out.response.mark_changed();
    }
    // the browser would not give its clipboard: said by the box for a few seconds
    if let Some(at) = ui.data(|d| d.get_temp::<f64>(refused_id(id))) {
        if ui.input(|i| i.time) - at < 4.0 {
            out.response
                .show_tooltip_text("The browser did not allow reading the clipboard here: press Ctrl+V to paste.");
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        } else {
            ui.data_mut(|d| d.remove::<f64>(refused_id(id)));
        }
    }
    let range = out.cursor_range.filter(|r| !r.is_empty());
    let galley = out.galley.clone();
    let selected = range.map(|r| r.slice_str(galley.text()).to_owned());
    let (mut cut, mut picked) = (false, false);
    out.response.context_menu(|ui| {
        let item = |ui: &mut Ui, label: &str, key: &str, on: bool| {
            ui.add_enabled(
                on,
                egui::Button::new(label).shortcut_text(
                    egui::RichText::new(key)
                        .font(crate::theme::mono(11.0))
                        .color(crate::theme::faint()),
                ),
            )
            .clicked()
        };
        if item(ui, "Cut", "Ctrl+X", copies && selected.is_some()) {
            cut = true;
            picked = true;
            ui.close();
        }
        if item(ui, "Copy", "Ctrl+C", copies && selected.is_some()) {
            ui.ctx().copy_text(selected.clone().unwrap_or_default());
            picked = true;
            ui.close();
        }
        if item(ui, "Paste", "Ctrl+V", true) {
            paste(ui.ctx(), id);
            picked = true;
            ui.close();
        }
        ui.separator();
        if item(ui, "Select all", "Ctrl+A", !galley.text().is_empty()) {
            let all = CCursorRange::two(CCursor::new(0), CCursor::new(galley.text().chars().count()));
            if let Some(mut st) = TextEditState::load(ui.ctx(), id) {
                st.cursor.set_char_range(Some(all));
                st.store(ui.ctx(), id);
            }
            picked = true;
            ui.close();
        }
    });
    if cut && let Some(s) = selected {
        ui.ctx().copy_text(s);
        replace_selection(ui.ctx(), id, text, "");
        out.response.mark_changed();
    }
    // (a pick: the keyboard back with the box, its selection as it was; the menu's click took it)
    if picked {
        ui.ctx().memory_mut(|m| m.request_focus(id));
    }
}

/// Where the box `id` keeps when the browser last refused it the clipboard.
fn refused_id(id: Id) -> Id {
    id.with("paste refused")
}

/// `with` in place of what is selected in the box `id` (at its cursor, with nothing selected; at the end, with no
/// cursor yet), the cursor after it.
fn replace_selection(ctx: &egui::Context, id: Id, text: &mut String, with: &str) -> usize {
    let mut st = TextEditState::load(ctx, id).unwrap_or_default();
    let n = text.chars().count();
    let (lo, hi) = st.cursor.char_range().map_or((n, n), |r| {
        let [a, b] = r.sorted_cursors();
        (usize::from(a.index).min(n), usize::from(b.index).min(n))
    });
    let byte = |c: usize| text.char_indices().nth(c).map_or(text.len(), |(b, _)| b);
    let (blo, bhi) = (byte(lo), byte(hi));
    text.replace_range(blo..bhi, with);
    let at = lo + with.chars().count();
    st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
    st.store(ctx, id);
    at
}

/// The clipboard's text into the box `id`: natively through egui's own paste (an event the box takes, as Ctrl+V);
/// in the browser read from its clipboard, which answers later (`web::take`).
fn paste(ctx: &egui::Context, id: Id) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }
    #[cfg(target_arch = "wasm32")]
    web::read(ctx, id);
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;

    use egui::Id;

    thread_local! {
        /// the text the browser's clipboard gave, and the box it goes to
        static PASTED: RefCell<Option<(Id, Result<String, ()>)>> = const { RefCell::new(None) };
    }

    /// Asks the browser for its clipboard's text, for the box `id`; it arrives with a frame drawn after.
    pub fn read(ctx: &egui::Context, id: Id) {
        let Some(clip) = web_sys::window().map(|w| w.navigator().clipboard()) else {
            return;
        };
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            // (refused: the browser's permission for the page withheld; then the box says so)
            let read = wasm_bindgen_futures::JsFuture::from(clip.read_text()).await;
            let got = read.ok().and_then(|v| v.as_string()).ok_or(());
            PASTED.with(|p| *p.borrow_mut() = Some((id, got)));
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
        });
    }

    /// The clipboard's text, once read (or its refusal), if it is for the box `id`.
    pub fn take(id: Id) -> Option<Result<String, ()>> {
        PASTED.with(|p| {
            let mut p = p.borrow_mut();
            if p.as_ref().is_some_and(|(at, _)| *at == id) {
                p.take().map(|(_, s)| s)
            } else {
                None
            }
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod web {
    /// (natively a paste is egui's own event: nothing waits)
    pub fn take(_: egui::Id) -> Option<Result<String, ()>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use egui::text::{CCursor, CCursorRange};
    use egui::text_edit::TextEditState;
    use egui::{Pos2, Rect, pos2, vec2};

    /// A right-click in a box keeps what is selected (for the menu to act on), and the menu opens.
    #[test]
    fn a_right_click_keeps_the_selection_and_opens_the_menu() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("box");
        let mut text = String::from("a lighthouse at dusk");
        let r = Rect::from_min_size(pos2(20.0, 20.0), vec2(300.0, 80.0));
        let mut frame = |events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run_ui(raw, |ui| {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
                let b = super::before(&child, id, &mut text);
                let mut out = egui::TextEdit::multiline(&mut text).id(id).show(&mut child);
                super::after(&child, id, &mut text, &mut out, b);
            });
        };
        frame(vec![]);
        // "lighthouse" selected
        let mut st = TextEditState::load(&ctx, id).unwrap();
        st.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(2), CCursor::new(12))));
        st.store(&ctx, id);
        let at = pos2(200.0, 30.0);
        let b = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![b(true)]);
        frame(vec![b(false)]);
        frame(vec![]);
        let range = TextEditState::load(&ctx, id).unwrap().cursor.char_range().unwrap();
        assert_eq!(range.slice_str(&text), "lighthouse", "still selected");
        assert!(egui::Popup::is_any_open(&ctx), "the menu is open");
    }

    /// A paste (or a cut, with nothing) goes in place of what is selected, the cursor after it.
    #[test]
    fn a_paste_replaces_the_selection() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("box");
        let mut text = String::from("a café at dusk");
        let mut st = TextEditState::default();
        st.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(2), CCursor::new(6))));
        st.store(&ctx, id);
        assert_eq!(super::replace_selection(&ctx, id, &mut text, "lighthouse"), 12);
        assert_eq!(text, "a lighthouse at dusk");
        assert_eq!(super::replace_selection(&ctx, id, &mut text, "!"), 13, "at the cursor");
        assert_eq!(text, "a lighthouse! at dusk");
    }
}
