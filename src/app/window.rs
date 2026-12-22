//! The window without the desktop's title bar (native; Preferences, Window, brings the desktop's back): the top bar's
//! empty space moves the window and a double-click on it maximises; minimise, maximise (restore) and close sit at its
//! right; the window's edges and corners resize it, and a hairline outlines it while it is not maximised.

use egui::viewport::{ResizeDirection, ViewportCommand};
use egui::{Color32, Id, Rect, Sense, Stroke, pos2, vec2};

use super::App;
use crate::theme;

/// A window button's width (its height is the top bar's).
const BUTTON_W: f32 = 36.0;
/// How far in from the window's edge a press resizes it (corners: twice as far along each side).
const EDGE: f32 = 5.0;

#[derive(Clone, Copy)]
enum Button {
    Minimise,
    Maximise,
    Restore,
    Close,
}

fn maximised(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false))
}

impl App {
    /// The top bar's empty space (`bar`: the whole bar): dragged, it moves the window; double-clicked, it maximises
    /// or restores it. Called before the bar's widgets, which take the pointer before it.
    pub(super) fn bar_moves_window(&mut self, ui: &mut egui::Ui, bar: Rect) {
        if !self.shell.frameless {
            return;
        }
        let r = ui.interact(bar, Id::new("window bar"), Sense::click_and_drag());
        if r.double_clicked() {
            let max = maximised(ui.ctx());
            ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if r.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            self.shell.release_pointer = true;
            ui.ctx().request_repaint();
        }
    }

    /// Minimise, maximise or restore, and close, right to left from the bar's right edge (`full_h`: the bar's height,
    /// which their hover fills).
    pub(super) fn window_buttons(&mut self, ui: &mut egui::Ui, full_h: f32) {
        if !self.shell.frameless {
            return;
        }
        let max = maximised(ui.ctx());
        // (side by side, as a desktop's are)
        ui.spacing_mut().item_spacing.x = 0.0;
        for b in [
            Button::Close,
            if max { Button::Restore } else { Button::Maximise },
            Button::Minimise,
        ] {
            let (rect, r) = ui.allocate_exact_size(vec2(BUTTON_W, ui.spacing().interact_size.y), Sense::click());
            let tip = match b {
                Button::Minimise => "Minimise",
                Button::Maximise => "Maximise",
                Button::Restore => "Restore",
                Button::Close => "Close",
            };
            let r = r.on_hover_text(tip);
            // the hover fills the bar's height, not only the row's
            let cell = Rect::from_center_size(rect.center(), vec2(rect.width(), full_h));
            let p = ui.painter().with_clip_rect(ui.ctx().content_rect());
            let close = matches!(b, Button::Close);
            let ink = if close && r.hovered() {
                p.rect_filled(
                    cell,
                    0.0,
                    if r.is_pointer_button_down_on() {
                        Color32::from_rgb(0xc4, 0x2b, 0x1c)
                    } else {
                        Color32::from_rgb(0xe8, 0x11, 0x23)
                    },
                );
                Color32::WHITE
            } else if r.hovered() {
                p.rect_filled(
                    cell,
                    0.0,
                    if r.is_pointer_button_down_on() {
                        theme::hair_strong()
                    } else {
                        theme::raised_hi()
                    },
                );
                theme::text()
            } else {
                theme::text_body()
            };
            paint(&p, rect.center(), b, ink);
            if r.clicked() {
                let cmd = match b {
                    Button::Minimise => ViewportCommand::Minimized(true),
                    Button::Maximise => ViewportCommand::Maximized(true),
                    Button::Restore => ViewportCommand::Maximized(false),
                    Button::Close => ViewportCommand::Close,
                };
                ui.ctx().send_viewport_cmd(cmd);
            }
        }
        // set apart from what is left of them
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add_space(6.0);
        let (sep, _) = ui.allocate_exact_size(vec2(1.0, 16.0), Sense::hover());
        ui.painter()
            .vline(sep.center().x, sep.y_range(), Stroke::new(1.0, theme::hair()));
        ui.add_space(4.0);
    }

    /// The window's edges and corners resize it, and a hairline outlines it (not while maximised). Once a frame.
    pub(super) fn window_edges(&mut self, ctx: &egui::Context) {
        if !self.shell.frameless || maximised(ctx) {
            return;
        }
        let r = ctx.content_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("window outline")))
            .rect_stroke(r, 0.0, Stroke::new(1.0, theme::hair_strong()), egui::StrokeKind::Inside);
        let (e, c) = (EDGE, EDGE * 2.0);
        use ResizeDirection::*;
        let zones = [
            (
                North,
                Rect::from_min_max(pos2(r.left() + c, r.top()), pos2(r.right() - c, r.top() + e)),
            ),
            (
                South,
                Rect::from_min_max(pos2(r.left() + c, r.bottom() - e), pos2(r.right() - c, r.bottom())),
            ),
            (
                West,
                Rect::from_min_max(pos2(r.left(), r.top() + c), pos2(r.left() + e, r.bottom() - c)),
            ),
            (
                East,
                Rect::from_min_max(pos2(r.right() - e, r.top() + c), pos2(r.right(), r.bottom() - c)),
            ),
            (NorthWest, Rect::from_min_size(r.left_top(), vec2(c, c))),
            (NorthEast, Rect::from_min_size(pos2(r.right() - c, r.top()), vec2(c, c))),
            (
                SouthWest,
                Rect::from_min_size(pos2(r.left(), r.bottom() - c), vec2(c, c)),
            ),
            (
                SouthEast,
                Rect::from_min_size(pos2(r.right() - c, r.bottom() - c), vec2(c, c)),
            ),
        ];
        // (over everything, so an edge wins over a panel's own handle; only the zones take the pointer)
        let mut resizing = false;
        egui::Area::new(Id::new("window edges"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.min)
            .interactable(false)
            .show(ctx, |ui| {
                for (dir, zone) in zones {
                    let z = ui.interact(zone, Id::new(("window edge", dir as u8)), Sense::drag());
                    if z.hovered() || z.is_pointer_button_down_on() {
                        ctx.set_cursor_icon(match dir {
                            North | South => egui::CursorIcon::ResizeVertical,
                            East | West => egui::CursorIcon::ResizeHorizontal,
                            NorthWest | SouthEast => egui::CursorIcon::ResizeNwSe,
                            NorthEast | SouthWest => egui::CursorIcon::ResizeNeSw,
                        });
                    }
                    if z.is_pointer_button_down_on() && ctx.input(|i| i.pointer.primary_pressed()) {
                        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
                        resizing = true;
                    }
                }
            });
        if resizing {
            self.shell.release_pointer = true;
            ctx.request_repaint();
        }
    }

    /// Before a frame's input is read: a move or resize the desktop took over leaves the button down as egui saw it
    /// (on Wayland the desktop keeps the button's release, so the next press would read as no press, and nothing
    /// would light up under the pointer). So it is released here, unless the release came after all.
    pub(super) fn release_after_move(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if !std::mem::take(&mut self.shell.release_pointer) {
            return;
        }
        let released = raw.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                }
            )
        });
        if released || !ctx.input(|i| i.pointer.primary_down()) {
            return;
        }
        let pos = ctx.input(|i| i.pointer.latest_pos()).unwrap_or_default();
        raw.events.insert(
            0,
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: raw.modifiers,
            },
        );
    }
}

/// A window button's glyph, 10 px across, about `at`.
fn paint(p: &egui::Painter, at: egui::Pos2, b: Button, ink: Color32) {
    let s = Stroke::new(1.0, ink);
    // (on whole pixels, so the 1 px lines stay sharp)
    let at = pos2(at.x.round() + 0.5, at.y.round() + 0.5);
    match b {
        Button::Minimise => {
            p.hline((at.x - 5.0)..=(at.x + 5.0), at.y, s);
        }
        Button::Maximise => {
            p.rect_stroke(
                Rect::from_center_size(at, vec2(10.0, 10.0)),
                0.0,
                s,
                egui::StrokeKind::Middle,
            );
        }
        Button::Restore => {
            // the front square, and the back one's corner behind it
            p.rect_stroke(
                Rect::from_min_size(at + vec2(-5.0, -3.0), vec2(8.0, 8.0)),
                0.0,
                s,
                egui::StrokeKind::Middle,
            );
            p.line_segment([at + vec2(-3.0, -3.0), at + vec2(-3.0, -5.0)], s);
            p.line_segment([at + vec2(-3.0, -5.0), at + vec2(5.0, -5.0)], s);
            p.line_segment([at + vec2(5.0, -5.0), at + vec2(5.0, 3.0)], s);
            p.line_segment([at + vec2(5.0, 3.0), at + vec2(3.0, 3.0)], s);
        }
        Button::Close => {
            p.line_segment([at + vec2(-5.0, -5.0), at + vec2(5.0, 5.0)], s);
            p.line_segment([at + vec2(5.0, -5.0), at + vec2(-5.0, 5.0)], s);
        }
    }
}

/// On X11, what the X server shows where a resize uncovers the window, before the app has drawn it: the window's
/// last frame kept in place (top left), and the new part in the panel's colour. With X's defaults the new part shows
/// whatever was on screen there, smeared, while an NVIDIA card takes a few frames to present at a new size. libX11 is
/// loaded as winit loads it, at run time, so a machine without it still starts.
#[cfg(target_os = "linux")]
pub fn x11_background(cc: &eframe::CreationContext<'_>, color: Color32) {
    use eframe::wgpu::rwh::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    use std::ffi::{c_char, c_int, c_long, c_ulong, c_void};
    let (Ok(w), Ok(d)) = (cc.window_handle(), cc.display_handle()) else {
        return;
    };
    let window = match w.as_raw() {
        RawWindowHandle::Xlib(h) => h.window as c_ulong,
        RawWindowHandle::Xcb(h) => h.window.get() as c_ulong,
        _ => return,
    };
    let Some(display) = (match d.as_raw() {
        RawDisplayHandle::Xlib(h) => h.display.map(|p| p.as_ptr()),
        _ => None,
    }) else {
        return;
    };
    /// Xlib's XSetWindowAttributes.
    #[repr(C)]
    #[derive(Default)]
    struct Attributes {
        background_pixmap: c_ulong,
        background_pixel: c_ulong,
        border_pixmap: c_ulong,
        border_pixel: c_ulong,
        bit_gravity: c_int,
        win_gravity: c_int,
        backing_store: c_int,
        backing_planes: c_ulong,
        backing_pixel: c_ulong,
        save_under: c_int,
        event_mask: c_long,
        do_not_propagate_mask: c_long,
        override_redirect: c_int,
        colormap: c_ulong,
        cursor: c_ulong,
    }
    const CW_BACK_PIXEL: c_ulong = 1 << 1;
    const CW_BIT_GRAVITY: c_ulong = 1 << 4;
    const NORTH_WEST_GRAVITY: c_int = 1;
    unsafe extern "C" {
        fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    // (opaque, for a 32-bit visual too; a 24-bit one keeps the low bits)
    let pixel = 0xff00_0000 | (color.r() as c_ulong) << 16 | (color.g() as c_ulong) << 8 | color.b() as c_ulong;
    let attrs = Attributes {
        background_pixel: pixel,
        bit_gravity: NORTH_WEST_GRAVITY,
        ..Default::default()
    };
    // SAFETY: libX11's own functions, on the display and window winit made with it, from the thread that made them
    unsafe {
        let lib = dlopen(c"libX11.so.6".as_ptr(), 2);
        if lib.is_null() {
            return;
        }
        let (change, flush) = (
            dlsym(lib, c"XChangeWindowAttributes".as_ptr()),
            dlsym(lib, c"XFlush".as_ptr()),
        );
        if change.is_null() || flush.is_null() {
            return;
        }
        let change: unsafe extern "C" fn(*mut c_void, c_ulong, c_ulong, *const Attributes) -> c_int =
            std::mem::transmute(change);
        let flush: unsafe extern "C" fn(*mut c_void) -> c_int = std::mem::transmute(flush);
        change(display, window, CW_BACK_PIXEL | CW_BIT_GRAVITY, &attrs);
        flush(display);
    }
}
