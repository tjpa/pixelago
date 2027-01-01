//! The page's own video player, for the browser build: one `<video>` element laid over the canvas where the viewer
//! puts it, with the browser's controls, its sound and its decoder. The file is given to it whole, as bytes.
//!
//! The element is outside the canvas, so what is done in it does not reach the app: it says when Esc was pressed in it,
//! and when it cannot play the file (`said`).

use std::cell::{Cell, RefCell};

use wasm_bindgen::prelude::{Closure, wasm_bindgen};

/// What the player says.
#[derive(Clone, Copy, PartialEq)]
pub enum Said {
    /// Esc was pressed in it
    Close,
    /// the browser cannot play the file
    Failed,
}

/// What the player calls: whether it was closed (else the file cannot be played).
type Say = Closure<dyn FnMut(bool)>;

thread_local! {
    static SAID: Cell<Option<Said>> = const { Cell::new(None) };
    /// wakes the app when the player says something (made once)
    static WAKE: RefCell<Option<Say>> = const { RefCell::new(None) };
    static SHOWN: Cell<bool> = const { Cell::new(false) };
    /// where it was last put
    static AT: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
}

#[wasm_bindgen(inline_js = r#"
let box = null, video = null, url = null;

// Plays `bytes`; `say(true)`: closed from the player, `say(false)`: it cannot be played.
export function pixelago_video_show(bytes, type, say) {
  pixelago_video_hide();
  url = URL.createObjectURL(new Blob([bytes], { type }));
  box = document.createElement('div');
  // (only the video takes the pointer: beside it is the app's)
  box.style.cssText = 'position:fixed;display:flex;align-items:center;justify-content:center;pointer-events:none';
  const v = document.createElement('video');
  video = v;
  // (not quite opaque, so that Chrome draws it with the page: a video on a layer of its own leaves a gap over it)
  v.style.cssText = 'max-width:100%;max-height:100%;pointer-events:auto;outline:none;background:#000;opacity:.999';
  v.controls = true;
  v.loop = true;
  v.playsInline = true;
  v.addEventListener('error', () => { if (v === video) say(false); });
  v.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      say(true);
    }
  });
  v.src = url;
  box.appendChild(v);
  document.body.appendChild(box);
  // (a browser that will not start sound by itself leaves it stopped, with its controls)
  v.play().catch(() => {});
}

export function pixelago_video_place(x, y, w, h) {
  if (!box) return;
  Object.assign(box.style, { left: x + 'px', top: y + 'px', width: w + 'px', height: h + 'px' });
}

export function pixelago_video_toggle() {
  if (!video) return;
  if (video.paused) video.play().catch(() => {});
  else video.pause();
}

export function pixelago_video_hide() {
  if (!box) return;
  const v = video;
  video = null;
  v.pause();
  v.removeAttribute('src');
  v.load();
  box.remove();
  box = null;
  URL.revokeObjectURL(url);
  // (the keys are the app's again)
  const canvas = document.getElementById('pixelago');
  if (canvas) canvas.focus({ preventScroll: true });
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = pixelago_video_show)]
    fn js_show(bytes: &[u8], kind: &str, say: &Say);
    #[wasm_bindgen(js_name = pixelago_video_place)]
    fn js_place(x: f32, y: f32, w: f32, h: f32);
    #[wasm_bindgen(js_name = pixelago_video_toggle)]
    fn js_toggle();
    #[wasm_bindgen(js_name = pixelago_video_hide)]
    fn js_hide();
}

/// What a browser calls the kind of file `name` is, by its extension.
fn kind(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or_default().to_lowercase().as_str() {
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        // (an MOV is laid out as an MP4 is, and browsers play it only when told it is one)
        _ => "video/mp4",
    }
}

/// The app to wake when the player says something.
pub fn wake_with(ctx: &egui::Context) {
    WAKE.with(|w| {
        w.borrow_mut().get_or_insert_with(|| {
            let ctx = ctx.clone();
            Closure::new(move |closed| {
                SAID.set(Some(if closed { Said::Close } else { Said::Failed }));
                ctx.request_repaint();
            })
        });
    });
}

/// What the player said since the last call.
pub fn said() -> Option<Said> {
    SAID.take()
}

/// Plays the file `bytes`, named `name`, in the place of any before it.
pub fn show(bytes: &[u8], name: &str) {
    WAKE.with(|w| {
        if let Some(say) = &*w.borrow() {
            SAID.set(None);
            js_show(bytes, kind(name), say);
            SHOWN.set(true);
            AT.set([0.0; 4]);
        }
    });
}

/// Puts the player at `at` (points; `zoom`: the app's own, on top of the page's).
pub fn place(at: egui::Rect, zoom: f32) {
    let to = [at.left(), at.top(), at.width(), at.height()].map(|v| v * zoom);
    if AT.replace(to) != to {
        js_place(to[0], to[1], to[2], to[3]);
    }
}

/// Stops it, or carries on.
pub fn toggle() {
    js_toggle();
}

/// Ends it, if it is there.
pub fn hide() {
    if SHOWN.replace(false) {
        js_hide();
    }
}
