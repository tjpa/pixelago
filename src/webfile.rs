//! The browser's own file dialogs (the browser build's counterpart of the native app's): a file chosen from the
//! machine the browser runs on, and a graph written to it. Graphs kept by the engine (File, Open and Save) are
//! another matter: these are for a file that is somewhere else, or is to go somewhere else.
//!
//! Choosing a file is the browser's file picker (an `<input type="file">`), in every browser. Writing one is its
//! Save dialog where the browser has one (`showSaveFilePicker`: Chrome and Edge, on localhost or HTTPS), and
//! otherwise a download into the browser's download folder under the name given.
//!
//! Files too large to hold (a model to put on the engine) are chosen as handles instead (`pick_blobs`): the
//! browser's `File`, kept here by number, read a piece at a time (`read`) and let go when done (`forget`). A file got
//! from the engine is written with `save_bytes`.
//!
//! Both are asked for in the frame a menu item is clicked and answered later (the person chooses, the file is
//! read): what came is kept here until the app takes it (`take`, each frame), and a repaint is asked for when it does.

use std::cell::RefCell;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::wasm_bindgen;

/// What a dialog came to.
pub enum Done {
    /// A file was chosen: its name and bytes.
    File { name: String, bytes: Vec<u8> },
    /// Files were chosen as handles (`pick_blobs`): each one's name, size and number.
    Blobs(Vec<Picked>),
    /// A graph was written, or was not: what to say, and whether it is an error.
    Said { text: String, error: bool },
}

/// A file chosen as a handle.
pub struct Picked {
    pub name: String,
    pub size: u64,
    pub handle: u32,
}

thread_local! {
    static DONE: RefCell<Vec<Done>> = const { RefCell::new(Vec::new()) };
}

/// What the dialogs came to since the last call.
pub fn take() -> Vec<Done> {
    DONE.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

fn done(ctx: &egui::Context, d: Done) {
    DONE.with(|q| q.borrow_mut().push(d));
    ctx.request_repaint();
}

#[wasm_bindgen(inline_js = r#"
// A file the person chooses: [its name, its bytes (null if it could not be read)], or null if none was chosen.
export function pixelago_pick(accept) {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.style.display = 'none';
    input.addEventListener('change', async () => {
      const f = input.files && input.files[0];
      input.remove();
      if (!f) return resolve(null);
      try {
        resolve([f.name, new Uint8Array(await f.arrayBuffer())]);
      } catch (e) {
        resolve([f.name, null]);
      }
    });
    input.addEventListener('cancel', () => {
      input.remove();
      resolve(null);
    });
    document.body.appendChild(input);
    input.click();
  });
}

// Binary frames stay ArrayBuffers: the WebSocket library switches a socket to Blobs once it has sent a binary frame,
// and Blobs are read asynchronously, so frames would come out of order, behind text sent after them and behind
// smaller frames. Receiving is all binaryType decides; sending is the same either way.
export function pixelago_keep_frames_in_order() {
  if (WebSocket.prototype.__pixelagoInOrder) return;
  const d = Object.getOwnPropertyDescriptor(WebSocket.prototype, 'binaryType');
  if (!d || !d.set) return;
  Object.defineProperty(WebSocket.prototype, 'binaryType', {
    configurable: true,
    enumerable: d.enumerable,
    get() { return d.get.call(this); },
    set(_v) { d.set.call(this, 'arraybuffer'); },
  });
  WebSocket.prototype.__pixelagoInOrder = true;
}

// Files the person chooses, kept by number and not read: [[name, size, number], ...], or null if none was chosen.
const pixelagoBlobs = new Map();
let pixelagoNextBlob = 1;
export function pixelago_pick_blobs(accept) {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.multiple = true;
    input.style.display = 'none';
    input.addEventListener('change', () => {
      const fs = Array.from(input.files || []);
      input.remove();
      if (!fs.length) return resolve(null);
      resolve(fs.map((f) => {
        const n = pixelagoNextBlob++;
        pixelagoBlobs.set(n, f);
        return [f.name, f.size, n];
      }));
    });
    input.addEventListener('cancel', () => {
      input.remove();
      resolve(null);
    });
    document.body.appendChild(input);
    input.click();
  });
}

// The bytes [start, end) of a file chosen as a handle.
export async function pixelago_slice(n, start, end) {
  const f = pixelagoBlobs.get(n);
  if (!f) throw new Error('the file is no longer at hand');
  return new Uint8Array(await f.slice(start, end).arrayBuffer());
}

export function pixelago_forget(n) {
  pixelagoBlobs.delete(n);
}

// Writes `bytes` as the file `name`, as pixelago_save writes a graph.
export async function pixelago_save_bytes(name, bytes) {
  if (window.showSaveFilePicker) {
    try {
      const handle = await window.showSaveFilePicker({ suggestedName: name });
      const w = await handle.createWritable();
      await w.write(bytes);
      await w.close();
      return 'saved:' + handle.name;
    } catch (e) {
      if (e && e.name === 'AbortError') return 'cancelled';
    }
  }
  const url = URL.createObjectURL(new Blob([bytes], { type: 'application/octet-stream' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
  return 'downloaded:' + name;
}

// Writes `text` as the file `name`: through the browser's Save dialog where it has one ("saved:<name>", or
// "cancelled"), else as a download ("downloaded:<name>"). A dialog the browser refuses to show (not a secure
// page, no click it counts as recent) gives way to the download.
export async function pixelago_save(name, text) {
  if (window.showSaveFilePicker) {
    try {
      const handle = await window.showSaveFilePicker({
        suggestedName: name,
        types: [{ description: 'Pixelago graph', accept: { 'application/json': ['.json'] } }],
      });
      const w = await handle.createWritable();
      await w.write(text);
      await w.close();
      return 'saved:' + handle.name;
    } catch (e) {
      if (e && e.name === 'AbortError') return 'cancelled';
    }
  }
  const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
  return 'downloaded:' + name;
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = pixelago_pick)]
    fn js_pick(accept: &str) -> js_sys::Promise;
    #[wasm_bindgen(js_name = pixelago_save)]
    fn js_save(name: &str, text: &str) -> js_sys::Promise;
    #[wasm_bindgen(js_name = pixelago_keep_frames_in_order)]
    fn js_keep_frames_in_order();
    #[wasm_bindgen(js_name = pixelago_pick_blobs)]
    fn js_pick_blobs(accept: &str) -> js_sys::Promise;
    #[wasm_bindgen(js_name = pixelago_slice)]
    fn js_slice(n: u32, start: f64, end: f64) -> js_sys::Promise;
    #[wasm_bindgen(js_name = pixelago_forget)]
    fn js_forget(n: u32);
    #[wasm_bindgen(js_name = pixelago_save_bytes)]
    fn js_save_bytes(name: &str, bytes: &[u8]) -> js_sys::Promise;
}

/// Keeps the engine's binary frames coming in order, as ArrayBuffers, after this app has sent one (see the JS above):
/// called before connecting.
pub fn keep_frames_in_order() {
    js_keep_frames_in_order();
}

/// Asks for files with one of the extensions `accept` lists, kept as handles, not read; they come as a
/// `Done::Blobs`.
pub fn pick_blobs(ctx: &egui::Context, accept: &str) {
    let (ctx, promise) = (ctx.clone(), js_pick_blobs(accept));
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(v) = wasm_bindgen_futures::JsFuture::from(promise).await else {
            return done(
                &ctx,
                Done::Said {
                    text: "The browser could not open its file dialog.".into(),
                    error: true,
                },
            );
        };
        let Some(list) = v.dyn_ref::<js_sys::Array>() else {
            return;
        };
        let picked = list
            .iter()
            .filter_map(|e| {
                let e = e.dyn_into::<js_sys::Array>().ok()?;
                Some(Picked {
                    name: e.get(0).as_string()?,
                    size: e.get(1).as_f64()? as u64,
                    handle: e.get(2).as_f64()? as u32,
                })
            })
            .collect();
        done(&ctx, Done::Blobs(picked));
    });
}

/// `len` bytes from `offset` of a file chosen as a handle.
pub async fn read(handle: u32, offset: u64, len: u64) -> Result<Vec<u8>, String> {
    let v = wasm_bindgen_futures::JsFuture::from(js_slice(handle, offset as f64, (offset + len) as f64))
        .await
        .map_err(|e| {
            e.as_string()
                .unwrap_or_else(|| "the browser could not read the file".into())
        })?;
    let bytes = v
        .dyn_into::<js_sys::Uint8Array>()
        .map_err(|_| "the browser could not read the file")?;
    Ok(bytes.to_vec())
}

/// Lets go of a file chosen as a handle.
pub fn forget(handle: u32) {
    js_forget(handle);
}

/// Writes `bytes` as the file `name` (the browser's Save dialog, or a download); what happened comes as a
/// `Done::Said`.
pub fn save_bytes(ctx: &egui::Context, name: &str, bytes: &[u8]) {
    let (ctx, promise, name) = (ctx.clone(), js_save_bytes(name, bytes), name.to_string());
    wasm_bindgen_futures::spawn_local(async move {
        let said = wasm_bindgen_futures::JsFuture::from(promise)
            .await
            .ok()
            .and_then(|v| v.as_string());
        let (text, error) = match said.as_deref().and_then(|s| s.split_once(':')) {
            Some(("saved", n)) => (format!("Saved {n}."), false),
            Some(("downloaded", n)) => (format!("Saved {n} as a download."), false),
            _ if said.as_deref() == Some("cancelled") => return,
            _ => (format!("Cannot write {name}."), true),
        };
        done(&ctx, Done::Said { text, error });
    });
}

/// Asks for a file with one of the extensions `accept` lists (".json,.png"); it comes as a `Done::File`.
pub fn pick(ctx: &egui::Context, accept: &str) {
    let (ctx, promise) = (ctx.clone(), js_pick(accept));
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(v) = wasm_bindgen_futures::JsFuture::from(promise).await else {
            return done(
                &ctx,
                Done::Said {
                    text: "The browser could not open its file dialog.".into(),
                    error: true,
                },
            );
        };
        // (null: none chosen)
        let Some(pair) = v.dyn_ref::<js_sys::Array>() else {
            return;
        };
        let name = pair.get(0).as_string().unwrap_or_default();
        match pair.get(1).dyn_into::<js_sys::Uint8Array>() {
            Ok(bytes) => done(
                &ctx,
                Done::File {
                    name,
                    bytes: bytes.to_vec(),
                },
            ),
            Err(_) => done(
                &ctx,
                Done::Said {
                    text: format!("Cannot read {name}."),
                    error: true,
                },
            ),
        }
    });
}

/// Writes `text` as the file `name` (the browser's Save dialog, or a download); what happened comes as a
/// `Done::Said`.
pub fn save(ctx: &egui::Context, name: &str, text: &str) {
    let (ctx, promise, name) = (ctx.clone(), js_save(name, text), name.to_string());
    wasm_bindgen_futures::spawn_local(async move {
        let said = wasm_bindgen_futures::JsFuture::from(promise)
            .await
            .ok()
            .and_then(|v| v.as_string());
        let (text, error) = match said.as_deref().and_then(|s| s.split_once(':')) {
            Some(("saved", n)) => (format!("Exported {n}."), false),
            Some(("downloaded", n)) => (format!("Exported {n} as a download."), false),
            _ if said.as_deref() == Some("cancelled") => return,
            _ => (format!("Cannot write {name}."), true),
        };
        done(&ctx, Done::Said { text, error });
    });
}
