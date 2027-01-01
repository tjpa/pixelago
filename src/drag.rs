//! Where a file dragged over the window is, and when a dropped one can be placed. Neither windowing layer tells the app
//! where the pointer is during a drag from outside: the browser sends drag events, which the app's input does not
//! read, and Linux's desktops send no pointer moves until the drop is done.
//! - In the browser, the canvas's drag events are read here (`listen`): their place is exact.
//! - On the desktop, the pointer's place is trusted once it has moved during the drag (Windows and macOS report it);
//!   otherwise a drop waits for the pointer's next move (the first after a drop on Linux) to be placed, and after
//!   half a second goes where a drop without a place goes.

use egui::{DroppedFile, Pos2};

/// How long a drop waits for the pointer to tell its place, s.
#[cfg(not(target_arch = "wasm32"))]
const WAIT: f64 = 0.5;

#[cfg(target_arch = "wasm32")]
thread_local! {
    /// The pointer's place over the canvas during the last drag event, in CSS pixels from its corner.
    static AT: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
}

/// Listens on the canvas for drag movements and drops, keeping the pointer's place (the browser).
#[cfg(target_arch = "wasm32")]
pub fn listen(canvas: &web_sys::HtmlCanvasElement) {
    use js_sys::Reflect;
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    let num = |o: &JsValue, k: &str| Reflect::get(o, &k.into()).ok().and_then(|v| v.as_f64());
    for ev in ["dragover", "drop"] {
        let c = canvas.clone();
        let f = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| {
            let rect = Reflect::get(&c, &"getBoundingClientRect".into())
                .ok()
                .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
                .and_then(|f| f.call0(&c).ok());
            if let (Some(x), Some(y), Some(r)) = (num(&e, "clientX"), num(&e, "clientY"), rect)
                && let (Some(l), Some(t)) = (num(&r, "left"), num(&r, "top"))
            {
                AT.with(|a| a.set(Some(((x - l) as f32, (y - t) as f32))));
            }
        });
        let _ = canvas.add_event_listener_with_callback(ev, f.as_ref().unchecked_ref());
        f.forget();
    }
    let f = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| AT.with(|a| a.set(None)));
    let _ = canvas.add_event_listener_with_callback("dragleave", f.as_ref().unchecked_ref());
    f.forget();
}

/// Dropped files and where they go.
#[derive(Default)]
pub struct Drops {
    /// the nodes that took a file of the last drop (by their tabs), and whether they were made for it: a node takes one file
    /// of a drop, and the others go to nodes of their own
    pub took: Vec<(u64, u32, bool)>,
    /// (the desktop) files dropped before the pointer told its place, and when
    #[cfg(not(target_arch = "wasm32"))]
    waiting: Vec<DroppedFile>,
    #[cfg(not(target_arch = "wasm32"))]
    since: f64,
    /// (the desktop) the pointer has moved during this drag, so its place is known
    #[cfg(not(target_arch = "wasm32"))]
    live: bool,
}

impl Drops {
    /// Once a frame: the files dropped that are ready to place, and where they were dropped (None: not known).
    pub fn ready(&mut self, ctx: &egui::Context) -> Option<(Vec<DroppedFile>, Option<Pos2>)> {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        #[cfg(target_arch = "wasm32")]
        {
            (!files.is_empty()).then(|| (files, browser_at(ctx)))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (now, hovering, moved, hover) = ctx.input(|i| {
                (
                    i.time,
                    !i.raw.hovered_files.is_empty(),
                    i.events.iter().any(|e| matches!(e, egui::Event::PointerMoved(_))),
                    i.pointer.hover_pos(),
                )
            });
            if hovering && moved {
                self.live = true;
            }
            if !files.is_empty() {
                if std::mem::take(&mut self.live) {
                    return Some((files, hover));
                }
                self.waiting.extend(files);
                self.since = now;
                return None;
            }
            if self.waiting.is_empty() {
                return None;
            }
            if moved {
                return Some((std::mem::take(&mut self.waiting), hover));
            }
            if now - self.since > WAIT {
                return Some((std::mem::take(&mut self.waiting), None));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            None
        }
    }

    /// Where a file being dragged over the window is now, when that is known.
    pub fn over(&self, ctx: &egui::Context) -> Option<Pos2> {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return None;
        }
        #[cfg(target_arch = "wasm32")]
        {
            browser_at(ctx)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.live {
                ctx.input(|i| i.pointer.hover_pos())
            } else {
                None
            }
        }
    }
}

/// The last drag event's place, in the app's points.
#[cfg(target_arch = "wasm32")]
fn browser_at(ctx: &egui::Context) -> Option<Pos2> {
    let z = ctx.zoom_factor();
    AT.with(|a| a.get()).map(|(x, y)| egui::pos2(x / z, y / z))
}
