//! The app's settings, kept between runs: natively in `~/.config/pixelago/settings.json` (or `$XDG_CONFIG_HOME`; on
//! Windows `%APPDATA%\pixelago\settings.json`), in the browser in its local storage.
//!
//! The stored settings are shared: by every window of the app, and by whichever build of it runs next. So a save
//! writes what this window changed since it last read or wrote them, onto what is stored now (`merged`): a setting
//! another window changed meanwhile stays as that window left it, and one this build does not know (a newer build's)
//! stays as it is.
//!
//! The open workflows are a window's own (`session`): each window keeps them in a place no other window writes.

use serde::{Deserialize, Serialize};

/// The form of the stored settings this build writes (`Settings::version`); `migrate` brings an earlier one up to it.
pub const VERSION: u32 = 2;

/// What full screen can show (`Settings::full_shows`): its key, and its name in Preferences.
pub const FULL_SHOWS: [(&str, &str); 3] = [
    ("canvas", "Canvas only"),
    ("rails", "Canvas and sidebar rails"),
    ("app", "Whole app"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The form the settings are stored in (`VERSION`; absent, 0: before there was one).
    pub version: u32,
    /// The engine's address (ws://host:port, or wss://host:port for TLS).
    pub engine_url: String,
    /// The command that starts a local engine (native): the program and its arguments, as a shell would split them.
    pub engine_command: String,
    /// Start the engine at launch when none answers at the address (native).
    pub auto_start: bool,
    /// Check once a day whether a newer Pixelago is out (native; it only tells, nothing is downloaded unasked).
    pub check_updates: bool,
    /// The engine unloads its models (GPU memory and RAM) after this many minutes with no job; 0: never. Sent to the
    /// engine as it connects (protocol 11).
    pub unload_minutes: u32,
    /// The engine releases each text encoder after its last use in a job (protocol 11): less memory while sampling, a
    /// new prompt loads the encoder again.
    pub release_text_encoders: bool,
    /// The models folder the bundled engine reads (one another image tool already uses works); empty until chosen at first start.
    pub models_dir: String,
    /// Where the bundled engine writes images (empty: the Pictures folder's Pixelago).
    pub output_dir: String,
    /// The whole interface's scale, 1.0 is 100 %.
    pub ui_scale: f32,
    /// How fast the wheel zooms the canvas, 1.0 is the default.
    pub zoom_sensitivity: f32,
    /// The background grid shown (the key is from when it was only dots).
    pub dot_grid: bool,
    /// How the grid is drawn: "dots", "lines" or "crosses".
    pub grid_style: String,
    /// Every this many steps a stronger (major) line, dot or cross; 0, none.
    pub grid_major: u32,
    /// How strongly the grid shows against the canvas, 1.0 the theme's own.
    pub grid_strength: f32,
    /// Seeds set to change do so before each run (the seed shown is the picture's), not after it.
    pub seeds_before: bool,
    /// Live mode: an edit stops the tab's running run too (not only those waiting).
    pub live_stops: bool,
    /// Nodes, groups and notes snap to the grid while moved.
    pub snap: bool,
    /// Nodes, groups and notes snap their edges to the grid while resized.
    pub snap_size: bool,
    /// The grid's step (canvas px): the dots' spacing and what snapping keeps to.
    pub grid: f32,
    /// An overview of the graph at the canvas's bottom right.
    pub minimap: bool,
    /// The right sidebar's width, as last dragged.
    pub right_width: f32,
    /// A box of figures at the canvas's bottom left: frame rate, time a frame, the renderer.
    pub stats: bool,
    /// A bar of the engine machine's load (CPU, RAM, GPU, VRAM, temperature) beside the run bar.
    pub monitor: bool,
    /// What full screen shows: "canvas" (the canvas only), "rails" (the canvas and the sidebars' rails, and a sidebar
    /// opened from one) or "app" (the whole app: its bars and sidebars too).
    pub full_shows: String,
    /// The Templates window opens for a new workflow.
    pub templates_on_new: bool,
    /// How the Templates window orders them ("newest", "name", "family"), and whether it shows only those whose models
    /// are here.
    pub template_sort: String,
    pub templates_installed: bool,
    /// The Templates window shows only the person's own.
    pub templates_custom: bool,
    /// The left sidebar's tab ("nodes", "models", "workflows") and whether its panel is open.
    pub left_tab: String,
    pub left_open: bool,
    /// The left sidebar's width, as last dragged.
    pub left_width: f32,
    /// The graph stays where it is on screen when the left sidebar opens, closes or is resized (else it moves with the
    /// canvas's left edge).
    pub graph_stays: bool,
    /// Graphs opened or saved lately, newest first (File, Open recent).
    pub recent: Vec<String>,
    /// Seconds the pointer rests on something before its tooltip shows.
    pub tooltip_delay: f32,
    /// The keys chosen instead of the defaults, by command (keys::DEFS): "undo": "Ctrl+Z", "" for none.
    pub keys: std::collections::BTreeMap<String, String>,
    /// The theme's key (theme::THEMES): grey, dark or light.
    pub theme: String,
    /// The accent colour's name (theme::ACCENTS): Run, selection, focus, progress.
    pub accent: String,
    /// How wires are drawn (canvas::WireStyle: "curved", "straight", "angled", "rounded", "hidden"), their width
    /// (1 is the default), the selection's wires bright and the others dimmed, and a flow into a running node.
    pub wire_style: String,
    pub wire_width: f32,
    pub wire_highlight: bool,
    pub wire_flow: bool,
    /// Where Save copy puts images (native; empty: the Downloads folder).
    pub save_dir: String,
    /// The Preferences window's section, as last shown.
    pub prefs_section: String,
    /// A toolbar of actions above the selected nodes.
    pub sel_toolbar: bool,
    /// A desktop notification when a run ends while the app is in the background.
    pub notify: bool,
    /// Videos open in the desktop's own video player, not in the viewer (native).
    pub videos_outside: bool,
    /// How loud the viewer plays a video, 0 to 1 (native).
    pub video_volume: f32,
    /// The environment chosen (its name in the engine's variables library; empty: none).
    pub environment: String,
    /// The right sidebar's tab ("properties", "image", "queue", "gallery", "json") and whether it is open.
    pub right_tab: String,
    pub right_open: bool,
    /// The language model the assistant uses ("text_encoders/<file>"; empty: the largest there is).
    pub chat_model: String,
    /// The desktop's own title bar instead of Pixelago's buttons in its top bar (native; after a restart).
    pub system_title_bar: bool,
    /// The access token each engine gave (by its address): a connection from another machine changes files only with
    /// it (protocol 16).
    pub tokens: std::collections::BTreeMap<String, String>,
    /// The folders shown open in each file browser (by the engine folder it shows: "graphs").
    pub open_folders: std::collections::BTreeMap<String, Vec<String>>,
    /// How each file browser shows its folder (by the engine folder it shows), once changed from its default
    /// (`FileView::default_for`).
    pub file_views: std::collections::BTreeMap<String, FileView>,
}

/// How a file browser shows its folder: as a list (a tree) or a grid of tiles, the tiles' size, and the order.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileView {
    pub grid: bool,
    /// A tile's width in the grid, in points.
    pub tile: f32,
    pub sort: FileSort,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileSort {
    #[default]
    Name,
    Newest,
    Size,
}

impl Default for FileView {
    fn default() -> Self {
        FileView {
            grid: false,
            tile: 120.0,
            sort: FileSort::Name,
        }
    }
}

impl FileView {
    /// A browser's view until it is changed: pictures (the input and output folders) as a grid, the outputs newest
    /// first; the rest as a list by name.
    pub fn default_for(root: &str) -> FileView {
        FileView {
            grid: matches!(root, "input" | "output"),
            sort: if root == "output" {
                FileSort::Newest
            } else {
                FileSort::Name
            },
            ..FileView::default()
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: VERSION,
            engine_url: "ws://127.0.0.1:8190".into(),
            engine_command: String::new(),
            auto_start: true,
            check_updates: true,
            unload_minutes: 0,
            release_text_encoders: false,
            models_dir: String::new(),
            output_dir: String::new(),
            ui_scale: 1.0,
            zoom_sensitivity: 1.0,
            dot_grid: true,
            grid_style: "lines".into(),
            grid_major: 4,
            grid_strength: 1.0,
            snap: false,
            seeds_before: true,
            live_stops: false,
            snap_size: false,
            grid: 24.0,
            minimap: true,
            right_width: 380.0,
            stats: true,
            monitor: false,
            full_shows: "canvas".into(),
            templates_on_new: true,
            template_sort: "recommended".into(),
            templates_installed: false,
            templates_custom: false,
            left_tab: "nodes".into(),
            left_open: false,
            left_width: SIDEBAR_MIN,
            graph_stays: true,
            recent: Vec::new(),
            tooltip_delay: 0.5,
            accent: "blue".into(),
            wire_style: "curved".into(),
            wire_width: 1.0,
            wire_highlight: true,
            wire_flow: true,
            save_dir: String::new(),
            prefs_section: "interface".into(),
            sel_toolbar: true,
            notify: true,
            videos_outside: false,
            video_volume: 1.0,
            environment: String::new(),
            theme: "grey".into(),
            keys: Default::default(),
            right_tab: "properties".into(),
            chat_model: String::new(),
            right_open: false,
            system_title_bar: false,
            tokens: Default::default(),
            open_folders: Default::default(),
            file_views: Default::default(),
        }
    }
}

/// The narrowest either sidebar can be dragged to (the same on both sides: each holds tabs of forms and text).
pub const SIDEBAR_MIN: f32 = 320.0;

impl Settings {
    /// Values brought into their ranges (a hand-edited file may hold anything).
    pub fn clamped(mut self) -> Settings {
        self.ui_scale = self.ui_scale.clamp(0.75, 2.0);
        self.video_volume = self.video_volume.clamp(0.0, 1.0);
        self.zoom_sensitivity = self.zoom_sensitivity.clamp(0.25, 4.0);
        self.right_width = self.right_width.clamp(SIDEBAR_MIN, 1600.0);
        self.left_width = self.left_width.clamp(SIDEBAR_MIN, 1600.0);
        self.tooltip_delay = self.tooltip_delay.clamp(0.0, 2.0);
        self.wire_width = self.wire_width.clamp(0.5, 2.5);
        if !FULL_SHOWS.iter().any(|(k, _)| *k == self.full_shows) {
            self.full_shows = "canvas".into();
        }
        self
    }
}

/// A command line split as a shell would: words on whitespace, with single or double quotes keeping spaces and a
/// backslash escaping the next character (outside single quotes). On Windows a backslash is a path's separator, kept
/// as it is (`"C:\Program Files\..."`): only quotes group words there.
#[cfg(not(target_arch = "wasm32"))]
pub fn split_command(s: &str) -> Vec<String> {
    split_words(s, !cfg!(windows))
}

#[cfg(not(target_arch = "wasm32"))]
fn split_words(s: &str, escapes: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut any = false;
    let mut chars = s.chars();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => cur.push(c),
            (_, '\\') if escapes => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                    any = true;
                }
            }
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn path() -> std::path::PathBuf {
    // (tests keep their files in a folder of their own, never in the user's settings)
    #[cfg(test)]
    let config = std::env::temp_dir().join("pixelago-test");
    #[cfg(not(test))]
    let config = crate::dirs::config();
    config.join("pixelago").join("settings.json")
}

/// Where the native app keeps its files (the settings, the engine's log).
#[cfg(not(target_arch = "wasm32"))]
pub fn dir() -> std::path::PathBuf {
    path().parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// The settings as this window last read or stored them (JSON): what differs from them is what it changed.
static BASE: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

/// The stored settings' text, if any are stored.
fn stored() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return std::fs::read_to_string(path()).ok();
    #[cfg(target_arch = "wasm32")]
    return web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("pixelago.settings").ok().flatten());
}

/// The stored settings, or the defaults. Stored settings that cannot be read are kept aside (natively
/// `settings.json.unreadable`, in the browser "pixelago.settings.unreadable"), as the next save replaces them.
pub fn load() -> Settings {
    #[cfg(not(target_arch = "wasm32"))]
    let (s, read) = load_from(&path());
    #[cfg(target_arch = "wasm32")]
    let (s, read) = {
        let st = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
        parse(stored(), |t| {
            if let Some(s) = &st {
                let _ = s.set_item("pixelago.settings.unreadable", t);
            }
        })
    };
    // (the base is what was stored, as it was: what reading changed, a migration or a value brought into range, is
    // written by the next save)
    *BASE.lock().unwrap() = read.or_else(|| serde_json::to_value(&s).ok());
    s
}

/// Stored settings of an earlier form brought up to this build's (`VERSION`), one step per version, each kept for
/// good (a setting renamed, a value reshaped). Settings from a newer build are left as they are: what this build
/// knows of them it reads, and what it does not, a save leaves (`merged`).
fn migrate(v: &mut serde_json::Value) {
    let Some(o) = v.as_object_mut() else { return };
    let from = o.get("version").and_then(|n| n.as_u64()).unwrap_or(0) as u32;
    if from >= VERSION {
        return;
    }
    for step in from..VERSION {
        // (a step for each version; more will come)
        #[allow(clippy::single_match)]
        match step {
            // 1 to 2: full screen's rails, on or off, became one of three (the whole app added)
            1 => {
                let rails = o.remove("full_rails").and_then(|r| r.as_bool()).unwrap_or(false);
                o.insert("full_shows".into(), if rails { "rails" } else { "canvas" }.into());
            }
            // 0 to 1: the version itself; nothing else changed
            _ => {}
        }
    }
    o.insert("version".into(), VERSION.into());
}

/// What a save writes: the settings stored now (`stored`), with each of this window's (`mine`) that it changed since
/// `base` (what it last read or wrote), or that is not stored at all. So what another window stored meanwhile stays,
/// unless this window changed that very setting; and a key this build has no setting for stays as it is. Stored
/// settings that are not an object (unreadable: kept aside as they were read) give way to this window's whole.
fn merged(stored: Option<&str>, base: Option<&serde_json::Value>, mine: &serde_json::Value) -> serde_json::Value {
    let stored = stored.and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok());
    let (Some(serde_json::Value::Object(mut out)), Some(mine)) = (stored, mine.as_object()) else {
        return mine.clone();
    };
    for (k, v) in mine {
        let changed = base.and_then(|b| b.get(k)) != Some(v);
        if changed || !out.contains_key(k) {
            out.insert(k.clone(), v.clone());
        }
    }
    serde_json::Value::Object(out)
}

/// Settings from stored text (`migrate`d to this build's form), and what was stored as it was read: the defaults when
/// there is none, or (after `keep` is given it) when it cannot be read.
fn parse(text: Option<String>, keep: impl FnOnce(&str)) -> (Settings, Option<serde_json::Value>) {
    let Some(t) = text else {
        return (Settings::default(), None);
    };
    // (only an object: serde would read a list as the fields in order)
    let read = serde_json::from_str::<serde_json::Value>(&t)
        .ok()
        .filter(|v| v.is_object());
    let s = read.clone().and_then(|mut v| {
        migrate(&mut v);
        serde_json::from_value::<Settings>(v).ok()
    });
    match s {
        Some(s) => (s.clamped(), read),
        None => {
            keep(&t);
            (Settings::default(), None)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_from(p: &std::path::Path) -> (Settings, Option<serde_json::Value>) {
    parse(std::fs::read_to_string(p).ok(), |t| {
        let _ = std::fs::write(p.with_extension("json.unreadable"), t);
    })
}

/// Writes `text` to `p` whole, then renames it into place: a crash mid-write leaves the file as it was.
#[cfg(not(target_arch = "wasm32"))]
fn write_atomic(p: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Stores the settings (what this window changed, onto what is stored now: `merged`); answers an error to show.
pub fn save(s: &Settings) -> Result<(), String> {
    let mine = serde_json::to_value(s).map_err(|e| e.to_string())?;
    let mut base = BASE.lock().unwrap();
    let text =
        serde_json::to_string_pretty(&merged(stored().as_deref(), base.as_ref(), &mine)).map_err(|e| e.to_string())?;
    #[cfg(not(target_arch = "wasm32"))]
    write_atomic(&path(), &text)?;
    #[cfg(target_arch = "wasm32")]
    {
        let st = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or("no local storage")?;
        st.set_item("pixelago.settings", &text)
            .map_err(|_| "the browser refused to store the preferences".to_string())?;
    }
    *base = Some(mine);
    Ok(())
}

/// The open workflows as this window last stored them (JSON), if any.
///
/// Each window keeps its own: two windows writing one place would each replace the other's, and the next start
/// would open one window's workflows and lose the other's unsaved work. Natively a window takes the first place no
/// running window holds (`session.json`, then `session-1.json`...; held by a lock on a file beside it, which the
/// system lets go when the window's process ends however it ends), and the first window also takes in what windows
/// that have since gone left in the other places, so closing every window and starting one brings every workflow
/// back. In the browser a tab keeps its own in the tab's session storage (which a reload keeps and no other tab
/// sees); a new tab starts from what a tab last stored in the local storage.
pub fn load_session() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return PLACE
        .lock()
        .unwrap()
        .get_or_insert_with(|| session::Place::take(&dir(), session::PATIENCE))
        .load();
    #[cfg(target_arch = "wasm32")]
    {
        let w = web_sys::window()?;
        let get = |s: Option<web_sys::Storage>| s.and_then(|s| s.get_item("pixelago.session").ok().flatten());
        get(w.session_storage().ok().flatten()).or_else(|| get(w.local_storage().ok().flatten()))
    }
}

/// This window's place for its open workflows (taken when they are first read).
#[cfg(not(target_arch = "wasm32"))]
static PLACE: std::sync::Mutex<Option<session::Place>> = std::sync::Mutex::new(None);

#[cfg(not(target_arch = "wasm32"))]
static HANDED_OVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Lets go of this window's place, for the program this one is about to start in its stead (a restart into a new
/// version) to take: started while this window still holds it, the new one would take another place and open with
/// none of these workflows. Store the session first; nothing more is stored after. `take_session_back` undoes it
/// (the program did not start).
#[cfg(not(target_arch = "wasm32"))]
pub fn hand_session_over() {
    HANDED_OVER.store(true, std::sync::atomic::Ordering::Relaxed);
    *PLACE.lock().unwrap() = None;
}

#[cfg(not(target_arch = "wasm32"))]
pub fn take_session_back() {
    HANDED_OVER.store(false, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(not(target_arch = "wasm32"))]
mod session {
    use std::fs::File;
    use std::path::{Path, PathBuf};

    /// The places there are (windows open at once that each keep their workflows; one more shares the last).
    const PLACES: usize = 16;

    /// How long a window waits for the first place before taking another: a window closed and opened again at once
    /// starts while the last one's process is still ending, and is to find its workflows, not an empty second place.
    pub const PATIENCE: std::time::Duration = std::time::Duration::from_millis(400);

    /// A window's place among the stored sessions, held while the window lives.
    pub struct Place {
        dir: PathBuf,
        n: usize,
        _held: Option<File>,
        /// the places of windows that have gone, whose workflows `load` took in: held until a write has kept them
        /// in this window's own place, then emptied
        taken_in: Vec<(usize, File)>,
    }

    fn file(dir: &Path, n: usize) -> PathBuf {
        dir.join(if n == 0 {
            "session.json".to_string()
        } else {
            format!("session-{n}.json")
        })
    }

    /// The lock on place `n`, if no running window holds it.
    fn hold(dir: &Path, n: usize) -> Option<File> {
        let _ = std::fs::create_dir_all(dir);
        let path = file(dir, n).with_extension("lock");
        let mut open = std::fs::OpenOptions::new();
        open.read(true).write(true).create(true).truncate(false);
        // (Windows: opened sharing with no one, so a second open fails while the first is held)
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 0);
        let f = open.open(path).ok()?;
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            // (an advisory lock on the open file: let go when the file is closed, as when the process ends)
            if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                return None;
            }
        }
        Some(f)
    }

    impl Place {
        /// The first place no running window holds (the last one, shared, when every place is held), after waiting
        /// up to `patience` for the first of all.
        pub fn take(dir: &Path, patience: std::time::Duration) -> Place {
            let until = std::time::Instant::now() + patience;
            let first = loop {
                match hold(dir, 0) {
                    Some(f) => break Some(f),
                    None if std::time::Instant::now() >= until => break None,
                    None => std::thread::sleep(std::time::Duration::from_millis(25)),
                }
            };
            let (n, held) = first
                .map(|f| (0, Some(f)))
                .or_else(|| (1..PLACES).find_map(|n| hold(dir, n).map(|f| (n, Some(f)))))
                .unwrap_or((PLACES - 1, None));
            Place {
                dir: dir.to_path_buf(),
                n,
                _held: held,
                taken_in: Vec::new(),
            }
        }

        /// This place's stored session; for the first place, with the workflows of the places no window holds now
        /// added after its own (`with_tabs_of`).
        pub fn load(&mut self) -> Option<String> {
            let mut text = std::fs::read_to_string(file(&self.dir, self.n)).ok();
            if self.n != 0 {
                return text;
            }
            for n in 1..PLACES {
                let Ok(other) = std::fs::read_to_string(file(&self.dir, n)) else {
                    continue;
                };
                let Some(lock) = hold(&self.dir, n) else { continue };
                // (one that cannot be added stays where it is, for a window that takes that place)
                if let Some(both) = with_tabs_of(text.as_deref(), &other) {
                    text = Some(both);
                    self.taken_in.push((n, lock));
                }
            }
            text
        }

        /// Stores this window's session; the places taken in are emptied once it is stored (their workflows are in
        /// it now).
        pub fn save(&mut self, text: &str) -> Result<(), String> {
            super::write_atomic(&file(&self.dir, self.n), text)?;
            for (n, _lock) in self.taken_in.drain(..) {
                let _ = std::fs::remove_file(file(&self.dir, n));
            }
            Ok(())
        }
    }

    /// The session `mine` (none: no workflows yet) with the workflows of the session `other` after its own; None
    /// when either is not a session that can be read (then nothing is taken in, and nothing lost).
    pub fn with_tabs_of(mine: Option<&str>, other: &str) -> Option<String> {
        let mut out: serde_json::Value = match mine {
            Some(t) => serde_json::from_str(t).ok()?,
            None => serde_json::json!({"active": 0, "tabs": []}),
        };
        let other: serde_json::Value = serde_json::from_str(other).ok()?;
        let more = other.get("tabs")?.as_array()?;
        out.get_mut("tabs")?.as_array_mut()?.extend(more.iter().cloned());
        Some(out.to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn tabs(text: &str) -> Vec<String> {
            let v: serde_json::Value = serde_json::from_str(text).unwrap();
            v["tabs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect()
        }

        /// The place a window starting now takes. (`want`: the place it is to get. Another test starting a program
        /// at that moment holds a copy of every open file for an instant, a lock just let go among them: asked
        /// again until it has gone.)
        fn take(dir: &Path, want: usize) -> Place {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                let p = Place::take(dir, std::time::Duration::ZERO);
                if p.n == want || std::time::Instant::now() >= until {
                    return p;
                }
                drop(p);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }

        fn session(names: &[&str]) -> String {
            let tabs: Vec<_> = names
                .iter()
                .map(|n| serde_json::json!({"name": n, "graph": {}}))
                .collect();
            serde_json::json!({"active": 0, "tabs": tabs}).to_string()
        }

        /// Two windows open at once each keep their own workflows: neither's writes replace the other's, each
        /// reopens its own, and a window started when the others have gone has every workflow.
        #[test]
        fn each_window_keeps_its_own_workflows() {
            let dir = std::env::temp_dir().join(format!("pixelago-places-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let mut first = take(&dir, 0);
            assert_eq!((first.n, first.load()), (0, None));
            first.save(&session(&["a"])).unwrap();
            // a second window, while the first is open: its own place, with nothing of the first's
            let mut second = take(&dir, 1);
            assert_eq!((second.n, second.load()), (1, None));
            second.save(&session(&["b", "c"])).unwrap();
            first.save(&session(&["a", "a2"])).unwrap();
            assert_eq!(tabs(&std::fs::read_to_string(file(&dir, 0)).unwrap()), ["a", "a2"]);
            assert_eq!(tabs(&std::fs::read_to_string(file(&dir, 1)).unwrap()), ["b", "c"]);
            // the second window closes and opens again beside the first: it has its own workflows back
            drop(second);
            let mut second = take(&dir, 1);
            assert_eq!(second.n, 1);
            assert_eq!(tabs(&second.load().unwrap()), ["b", "c"]);
            // a third takes the next place
            assert_eq!(take(&dir, 2).n, 2);
            // both close; the next window is the first again, and has every workflow
            drop(first);
            drop(second);
            let mut only = take(&dir, 0);
            assert_eq!(only.n, 0);
            assert_eq!(tabs(&only.load().unwrap()), ["a", "a2", "b", "c"]);
            // (until it has stored them, the other place keeps its copy: a crash now loses nothing)
            assert!(file(&dir, 1).exists());
            assert!(take(&dir, 2).n >= 2, "and its place is held meanwhile");
            only.save(&session(&["a", "a2", "b", "c"])).unwrap();
            assert!(!file(&dir, 1).exists());
            drop(only);
            assert_eq!(tabs(&take(&dir, 0).load().unwrap()), ["a", "a2", "b", "c"]);
            std::fs::remove_dir_all(&dir).unwrap();
        }

        /// A window started while the last one is still ending waits for the first place, and finds its workflows.
        #[test]
        fn a_window_reopened_at_once_waits_for_its_place() {
            let dir = std::env::temp_dir().join(format!("pixelago-places-wait-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let mut first = take(&dir, 0);
            first.save(&session(&["a"])).unwrap();
            let ending = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(120));
                drop(first);
            });
            let mut next = Place::take(&dir, std::time::Duration::from_secs(5));
            assert_eq!(next.n, 0);
            assert_eq!(tabs(&next.load().unwrap()), ["a"]);
            ending.join().unwrap();
            // (and with no patience, a window beside one that stays takes the next place at once)
            assert_eq!(take(&dir, 1).n, 1);
            std::fs::remove_dir_all(&dir).unwrap();
        }

        #[test]
        fn a_session_that_cannot_be_read_is_not_taken_in() {
            assert_eq!(tabs(&with_tabs_of(None, &session(&["b"])).unwrap()), ["b"]);
            assert_eq!(
                tabs(&with_tabs_of(Some(&session(&["a"])), &session(&["b"])).unwrap()),
                ["a", "b"]
            );
            assert!(with_tabs_of(Some("{\"tabs\": ["), &session(&["b"])).is_none());
            assert!(with_tabs_of(Some(&session(&["a"])), "{}").is_none());
            assert!(with_tabs_of(Some(&session(&["a"])), "not json").is_none());
            // a window whose own place holds a session it cannot read does not lose another's to it
            let dir = std::env::temp_dir().join(format!("pixelago-places-bad-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(file(&dir, 0), "{\"tabs\": [").unwrap();
            std::fs::write(file(&dir, 1), session(&["b"])).unwrap();
            let mut only = take(&dir, 0);
            assert_eq!(only.load().as_deref(), Some("{\"tabs\": ["));
            only.save(&session(&[])).unwrap();
            assert!(file(&dir, 1).exists());
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

/// Where `keep_session_aside` keeps a session, as the person is told: a file beside the settings, in the browser an
/// entry of its local storage.
pub const SESSION_ASIDE: &str = if cfg!(target_arch = "wasm32") {
    "the browser's storage (pixelago.session.unreadable)"
} else {
    "session.json.unreadable, beside the settings"
};

/// Keeps a stored session that could not be read whole beside the session, before the next write replaces it (as
/// unreadable settings are kept): the workflows in it may hold work that was not saved.
pub fn keep_session_aside(text: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = std::fs::write(dir().join("session.json.unreadable"), text);
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = st.set_item("pixelago.session.unreadable", text);
    }
}

/// Stores this window's open workflows (JSON; see `load_session`); answers an error to show.
pub fn save_session(text: &str) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // (handed to the version this one is restarting into: no longer this window's to write)
        if HANDED_OVER.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        PLACE
            .lock()
            .unwrap()
            .get_or_insert_with(|| session::Place::take(&dir(), session::PATIENCE))
            .save(text)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let w = web_sys::window().ok_or("no window")?;
        let refused = |_| "the browser refused to store the open workflows".to_string();
        // (the tab's own, which its reload reads; and the one a new tab starts from)
        if let Some(own) = w.session_storage().ok().flatten() {
            own.set_item("pixelago.session", text).map_err(refused)?;
        }
        w.local_storage()
            .ok()
            .flatten()
            .ok_or("no local storage")?
            .set_item("pixelago.session", text)
            .map_err(refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn commands_split_like_a_shell() {
        assert_eq!(split_command("a  b\tc"), ["a", "b", "c"]);
        assert_eq!(
            split_command(r#"server --out "/my dir/out" --x 'it''s'"#),
            ["server", "--out", "/my dir/out", "--x", "its"]
        );
        assert_eq!(split_words(r"a\ b ''", true), ["a b", ""]);
        assert!(split_command("   ").is_empty());
        assert_eq!(
            split_words(r#""C:\Program Files\Pixelago\engine.exe" --out D:\out"#, false),
            [r"C:\Program Files\Pixelago\engine.exe", "--out", r"D:\out"]
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn unreadable_settings_are_kept_aside_and_writes_are_whole() {
        let d = std::env::temp_dir().join(format!("pixelago-settings-{}", std::process::id()));
        let p = d.join("settings.json");
        // none stored: the defaults, nothing kept
        assert!(load_from(&p).0.snap == Settings::default().snap && !d.exists());
        let s = Settings {
            snap: !Settings::default().snap,
            ..Settings::default()
        };
        write_atomic(&p, &serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(load_from(&p).0.snap, s.snap);
        assert!(!p.with_extension("json.tmp").exists());
        // unreadable: the defaults, and the text kept beside it for the next save not to lose it
        std::fs::write(&p, "{\"snap\": tru").unwrap();
        assert_eq!(load_from(&p).0.snap, Settings::default().snap);
        assert_eq!(
            std::fs::read_to_string(p.with_extension("json.unreadable")).unwrap(),
            "{\"snap\": tru"
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// A save writes what this window changed onto what is stored: another window's change meanwhile stays, and so
    /// does a setting this build does not know.
    #[test]
    fn a_save_keeps_what_it_did_not_change() {
        let json = |s: &Settings| serde_json::to_value(s).unwrap();
        let base = Settings::default();
        // this window changed the theme; meanwhile another stored snapping on, and a newer build a setting of its own
        let mine = Settings {
            theme: "light".into(),
            ..base.clone()
        };
        let mut other = json(&Settings {
            snap: !base.snap,
            theme: "dark".into(),
            ..base.clone()
        });
        other["a_newer_builds_setting"] = serde_json::json!({"kept": [1, 2]});
        let out = merged(Some(&other.to_string()), Some(&json(&base)), &json(&mine));
        assert_eq!(out["theme"], "light", "what this window changed is stored");
        assert_eq!(out["snap"], !base.snap, "what the other window changed stays");
        assert_eq!(out["a_newer_builds_setting"], serde_json::json!({"kept": [1, 2]}));
        // and it reads back as settings, the unknown one aside
        let back: Settings = serde_json::from_value(out.clone()).unwrap();
        assert_eq!((back.theme.as_str(), back.snap), ("light", !base.snap));
        // a window that changed nothing stores what is there
        assert_eq!(
            merged(Some(&other.to_string()), Some(&json(&base)), &json(&base)),
            other
        );
        // a setting changed back to what is stored elsewhere as something else is still this window's change
        let back_to_default = merged(Some(&other.to_string()), Some(&json(&mine)), &json(&base));
        assert_eq!(back_to_default["theme"], base.theme);
        // an older file without a setting takes this window's for it; none stored, or unreadable ones: this window's
        let old = r#"{"snap": true, "theme": "dark"}"#;
        let out = merged(Some(old), Some(&json(&base)), &json(&base));
        assert_eq!(
            (&out["snap"], &out["theme"], &out["minimap"]),
            (&true.into(), &"dark".into(), &base.minimap.into())
        );
        assert_eq!(merged(None, Some(&json(&base)), &json(&mine)), json(&mine));
        assert_eq!(merged(Some("{\"snap\": tru"), None, &json(&mine)), json(&mine));
        assert_eq!(merged(Some("[1]"), None, &json(&mine)), json(&mine));
        // a window that never read them (no base) stores all of its own, and still leaves what it does not know
        let out = merged(Some(&other.to_string()), None, &json(&mine));
        assert_eq!((&out["theme"], &out["snap"]), (&"light".into(), &base.snap.into()));
        assert!(out.get("a_newer_builds_setting").is_some());
    }

    /// Settings stored before they had a version read as version 0, are brought up to this build's, and the next save
    /// writes the version (and what the migration changed) though this window changed nothing; a newer build's are
    /// read as they are and keep their version.
    #[test]
    fn stored_settings_are_brought_up_to_this_builds_form() {
        let old = r#"{"snap": true, "theme": "dark"}"#;
        let (s, read) = parse(Some(old.into()), |_| panic!("readable"));
        assert_eq!((s.version, s.snap, s.theme.as_str()), (VERSION, true, "dark"));
        let out = merged(Some(old), read.as_ref(), &serde_json::to_value(&s).unwrap());
        assert_eq!((&out["version"], &out["snap"]), (&VERSION.into(), &true.into()));
        // what reading brought into range is written too
        let (s, read) = parse(Some(r#"{"ui_scale": 9.0}"#.into()), |_| {});
        let out = merged(
            Some(r#"{"ui_scale": 9.0}"#),
            read.as_ref(),
            &serde_json::to_value(&s).unwrap(),
        );
        assert_eq!(out["ui_scale"], 2.0);
        // a newer build's: read as far as this build knows them, its version and settings left for the save
        let newer = format!(r#"{{"version": {}, "snap": true, "a_newer_setting": 1}}"#, VERSION + 1);
        let (s, read) = parse(Some(newer.clone()), |_| panic!("readable"));
        assert_eq!((s.version, s.snap), (VERSION + 1, true));
        let out = merged(Some(&newer), read.as_ref(), &serde_json::to_value(&s).unwrap());
        assert_eq!(
            (&out["version"], &out["a_newer_setting"]),
            (&(VERSION + 1).into(), &1.into())
        );
        // settings that are not an object at all are unreadable: kept aside, the defaults taken
        let mut kept = None;
        assert_eq!(
            parse(Some("[1]".into()), |t| kept = Some(t.to_string())).0,
            Settings::default()
        );
        assert_eq!(kept.as_deref(), Some("[1]"));
    }

    /// Version 1's full screen rails (on or off) read as version 2's choice of what full screen shows.
    #[test]
    fn full_screens_rails_become_what_it_shows() {
        for (rails, shows) in [(true, "rails"), (false, "canvas")] {
            let old = format!(r#"{{"version": 1, "full_rails": {rails}}}"#);
            assert_eq!(parse(Some(old), |_| panic!("readable")).0.full_shows, shows);
        }
        let (s, _) = parse(Some(r#"{"full_shows": "nonsense"}"#.into()), |_| {});
        assert_eq!(s.full_shows, "canvas");
    }

    #[test]
    fn settings_round_trip_and_clamp() {
        let s = Settings {
            ui_scale: 9.0,
            ..Settings::default()
        };
        let t = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&t).unwrap().clamped().ui_scale, 2.0);
        // a file missing fields takes the defaults for them
        let partial: Settings = serde_json::from_str(r#"{"snap": true}"#).unwrap();
        assert!(partial.snap && partial.dot_grid && partial.engine_url == Settings::default().engine_url);
    }
}

/// How the window was when the app last closed (native): its size while neither maximised nor full screen, and
/// whether it was either, so it opens again the same way. Kept in `window.json` beside the settings, apart from the
/// preferences (which Preferences saves whole).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
    pub fullscreen: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for WindowState {
    fn default() -> Self {
        WindowState {
            width: 1400.0,
            height: 900.0,
            maximized: false,
            fullscreen: false,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl WindowState {
    /// The smallest window the app allows (its minimum size).
    pub const MIN: [f32; 2] = [720.0, 480.0];

    /// A stored size the window can take: at least the minimum, and not absurdly large (a file edited by hand).
    fn clamped(mut self) -> Self {
        self.width = if self.width.is_finite() {
            self.width.clamp(Self::MIN[0], 16384.0)
        } else {
            1400.0
        };
        self.height = if self.height.is_finite() {
            self.height.clamp(Self::MIN[1], 16384.0)
        } else {
            900.0
        };
        self
    }
}

/// The window as it was last closed, or the default.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_window() -> WindowState {
    std::fs::read_to_string(dir().join("window.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<WindowState>(&t).ok())
        .unwrap_or_default()
        .clamped()
}

/// Stores the window's state; answers an error to show.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_window(w: &WindowState) -> Result<(), String> {
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let text = serde_json::to_string_pretty(w).map_err(|e| e.to_string())?;
    std::fs::write(d.join("window.json"), text).map_err(|e| format!("{}: {e}", d.display()))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod window_tests {
    use super::WindowState;

    #[test]
    fn a_stored_window_is_kept_within_bounds() {
        let w: WindowState = serde_json::from_str(r#"{"width": 100, "height": 1e9, "maximized": true}"#).unwrap();
        assert_eq!(
            w.clamped(),
            WindowState {
                width: 720.0,
                height: 16384.0,
                maximized: true,
                fullscreen: false
            }
        );
        let old: WindowState = serde_json::from_str("{}").unwrap();
        assert_eq!(old, WindowState::default());
    }
}
