//! Pixelago's frontend: native (this binary) and in the browser (WebAssembly, `start` below), one codebase on egui
//! and wgpu: a node editor that builds and runs an engine's graphs.

// (a release build on Windows is a windowed program: no console window opens beside it)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
#[cfg(not(target_arch = "wasm32"))]
mod bundle;
mod canvas;
#[cfg(not(target_arch = "wasm32"))]
mod clip;
mod conn;
#[cfg(not(target_arch = "wasm32"))]
mod cuda_fetch;
#[cfg(not(target_arch = "wasm32"))]
mod dirs;
#[cfg(not(target_arch = "wasm32"))]
mod download;
mod drag;
mod editor;
#[cfg(not(target_arch = "wasm32"))]
mod engine_proc;
mod icons;
#[cfg(not(target_arch = "wasm32"))]
mod installer;
mod keys;
#[cfg(not(target_arch = "wasm32"))]
mod model_fetch;
mod notify;
mod picture;
#[cfg(not(target_arch = "wasm32"))]
mod report;
mod save;
mod settings;
mod steady;
mod templates;
mod text_box;
mod theme;
mod transfers;
#[cfg(not(target_arch = "wasm32"))]
mod update;
mod version;
#[cfg(target_arch = "wasm32")]
mod webfile;
#[cfg(target_arch = "wasm32")]
mod webvideo;
mod widgets;
mod words;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    // a panic's message and where it happened, kept in crash.log beside the settings: a windowed program (Windows, or
    // one started from a desktop menu) has nowhere else to say why it closed
    std::panic::set_hook(Box::new(|info| {
        let text = format!(
            "Pixelago {} closed: {info}\n{}\n",
            update::VERSION,
            std::backtrace::Backtrace::force_capture()
        );
        eprintln!("{text}");
        let dir = settings::dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("crash.log"), text);
    }));
    // (which update key this build trusts: kept in the program for the release to check, and said by a test build)
    if std::hint::black_box(update::KEY_MARK).ends_with("test") {
        eprintln!(
            "Pixelago: this build trusts a test update key, not the release key ({})",
            update::KEY_MARK
        );
    }
    // (a copy started as the app quits, to put an update in place: installer.rs)
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == installer::APPLY) {
        if let Some(f) = args.next() {
            installer::apply_pending(std::path::Path::new(&f));
        }
        return Ok(());
    }
    // the engine to connect to: the first argument, or the address in Settings
    let url = std::env::args().nth(1);
    // the window's icon (X11, Windows); on Wayland the desktop finds it from the app id, through a desktop entry
    let icon = image::load_from_memory(ICON).ok().map(|i| {
        let i = i.to_rgba8();
        std::sync::Arc::new(egui::IconData {
            width: i.width(),
            height: i.height(),
            rgba: i.into_raw(),
        })
    });
    #[cfg(target_os = "linux")]
    desktop_entry();
    // (no title bar: the top bar holds the window's buttons, unless Preferences ask for the desktop's)
    let decorated = settings::load().system_title_bar;
    // as it was last closed: its size, and maximised or full screen
    let w = settings::load_window();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([w.width, w.height])
        .with_min_inner_size(settings::WindowState::MIN)
        .with_maximized(w.maximized)
        .with_fullscreen(w.fullscreen)
        .with_title("Pixelago")
        .with_app_id("pixelago")
        .with_decorations(decorated);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let r = eframe::run_native(
        "Pixelago",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, url)))),
    );
    // (the window's own failure, as a lost graphics device: kept in crash.log as a panic is)
    if let Err(e) = &r {
        let dir = settings::dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            dir.join("crash.log"),
            format!("Pixelago {} closed: the window failed: {e}\n", update::VERSION),
        );
    }
    r
}

#[cfg(not(target_arch = "wasm32"))]
const ICON: &[u8] = include_bytes!("../assets/icons/pixelago.png");

/// Run from the AppImage (which installs nothing): a desktop entry for the app id, hidden from the menus, so a
/// Wayland desktop shows Pixelago's icon on its window instead of a generic one. Written once, and again when the
/// AppImage has moved; an entry the user installed (the tarball's install.sh) is left as it is.
#[cfg(target_os = "linux")]
fn desktop_entry() {
    // (only this program's own AppImage: `$APPIMAGE` may be one inherited from the program that started it)
    if let Some(appimage) = installer::appimage() {
        desktop_entry_for(&appimage);
    }
}

/// The hidden desktop entry for the AppImage at `appimage` (also written when an update moves it).
#[cfg(target_os = "linux")]
pub fn desktop_entry_for(appimage: &std::path::Path) {
    let Some(home) = std::env::var_os("HOME") else { return };
    let data = std::env::var_os("XDG_DATA_HOME").map_or_else(
        || std::path::Path::new(&home).join(".local/share"),
        std::path::PathBuf::from,
    );
    let entry = data.join("applications/pixelago.desktop");
    let icon = data.join("pixelago/pixelago.png");
    let old = std::fs::read_to_string(&entry).ok();
    if old.as_ref().is_some_and(|t| !t.contains("X-Pixelago-AppImage=true")) {
        return;
    }
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Pixelago\nComment=Node-based image generation\nExec=\"{}\"\nIcon={}\nTerminal=false\nNoDisplay=true\nStartupWMClass=pixelago\nX-Pixelago-AppImage=true\n",
        appimage.display(),
        icon.display()
    );
    if old.as_deref() == Some(text.as_str()) && icon.is_file() {
        return;
    }
    let _ = std::fs::create_dir_all(data.join("applications"))
        .and_then(|()| std::fs::create_dir_all(data.join("pixelago")));
    let _ = std::fs::write(&icon, ICON);
    let _ = std::fs::write(&entry, text);
}

#[cfg(target_arch = "wasm32")]
fn main() {}

/// The browser's entry point: draws into the page's canvas `#pixelago` and connects to the engine that served the
/// page (same host and port).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use wasm_bindgen::JsCast;
    let window = web_sys::window().expect("a window");
    let host = window.location().host().unwrap_or_else(|_| "127.0.0.1:8190".into());
    // (a page over https may only connect with TLS)
    let https = window.location().protocol().is_ok_and(|p| p == "https:");
    let scheme = if https { "wss" } else { "ws" };
    let canvas = window
        .document()
        .expect("a document")
        .get_element_by_id("pixelago")
        .expect("a canvas #pixelago")
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .expect("#pixelago is a canvas");
    drag::listen(&canvas);
    no_browser_menu(&window);
    wasm_bindgen_futures::spawn_local(async move {
        let url = format!("{scheme}://{host}/");
        eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| Ok(Box::new(app::App::new(cc, Some(url))))),
            )
            .await
            .expect("the app starts");
    });
}

/// No browser menu on a right-click anywhere in the page: the app has its own where it has one (a text box's). (The
/// browser's would show over the hidden box the browser types into, now and then, and act on that box, not the
/// app's text.)
#[cfg(target_arch = "wasm32")]
fn no_browser_menu(window: &web_sys::Window) {
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    let Some(doc) = window.document() else { return };
    let f = Closure::<dyn FnMut(JsValue)>::new(|e: JsValue| {
        if let Some(stop) = js_sys::Reflect::get(&e, &"preventDefault".into())
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            let _ = stop.call0(&e);
        }
    });
    let _ = doc.add_event_listener_with_callback("contextmenu", f.as_ref().unchecked_ref());
    f.forget();
}
