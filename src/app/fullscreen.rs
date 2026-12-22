//! Full screen (View, "Fullscreen"; its key, F11 or Shift+F; the zoom bar's button): the window (natively) or the page
//! (in a browser) goes full screen, and as Preferences, Canvas, Fullscreen shows says, the canvas fills it alone (the
//! bars, rails and sidebars left out), with the sidebars' rails (a rail's tab opens its sidebar beside the canvas, as
//! it does outside full screen), or the whole app stays as it was. What floats on the canvas stays every way: the run
//! bar, the monitor, the zoom bar and the minimap. Esc, the key again or the button leaves; so does leaving the window's or page's full screen another way
//! (a browser's own Esc). Not kept: the app always starts with its bars.

use super::App;
use crate::keys::{Action, pressed};

#[derive(Default)]
pub(super) struct Fullscreen {
    /// the canvas is full screen
    pub on: bool,
    /// the window or page was full screen already when the canvas went full screen (it stays so after)
    pub was_full: bool,
    /// the window or page has been seen full screen since: once it is not, the canvas leaves full screen too
    seen: bool,
}

impl App {
    /// The canvas full screen, or back.
    pub(super) fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let on = !self.full.on;
        let was_full = if on { window_full(ctx) } else { self.full.was_full };
        if !was_full {
            set_window_full(ctx, on);
        }
        // (the sidebars' file browsers, out of sight, leave the keyboard and the files dropped from the desktop)
        if on {
            self.files.focused = None;
            self.files.input.area = None;
        }
        self.full = Fullscreen {
            on,
            was_full,
            ..Default::default()
        };
        ctx.request_repaint();
    }

    /// Once a frame: the key, Esc, and the window's or page's full screen
    /// followed.
    pub(super) fn fullscreen_frame(&mut self, ctx: &egui::Context) {
        let free = !ctx.egui_wants_keyboard_input() && self.mask_editor.is_none();
        // (Esc leaves, when nothing else takes it: a menu, Find)
        let esc = |ctx: &egui::Context| {
            !egui::Popup::is_any_open(ctx)
                && !Self::find_open(ctx)
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        };
        // (Esc lets a template being placed go first)
        let placing = self.tab().canvas.placing.is_some();
        if free && (ctx.input_mut(|i| pressed(i, Action::Fullscreen)) || (self.full.on && !placing && esc(ctx))) {
            self.toggle_fullscreen(ctx);
        }
        // left another way (the desktop's key, a browser's Esc): the bars come back
        if self.full.on {
            let full = window_full(ctx);
            if full {
                self.full.seen = true;
            } else if self.full.seen {
                self.full = Fullscreen::default();
            }
        }
    }
}

/// Whether the window (natively) or the page (in a browser) is full screen.
fn window_full(ctx: &egui::Context) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        web_sys::window()
            .and_then(|w| w.document())
            .is_some_and(|d| d.fullscreen_element().is_some())
    }
    #[cfg(not(target_arch = "wasm32"))]
    ctx.input(|i| i.viewport().fullscreen.unwrap_or(false))
}

/// The window (natively) or the page (in a browser) full screen, or back.
fn set_window_full(ctx: &egui::Context, on: bool) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        let Some(d) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        if on {
            // (refused without a key press or click just before: the canvas is full screen in the page then)
            if let Some(e) = d.document_element() {
                let _ = e.request_fullscreen();
            }
        } else if d.fullscreen_element().is_some() {
            d.exit_fullscreen();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
}
