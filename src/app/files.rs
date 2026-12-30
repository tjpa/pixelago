//! The engine's files (protocol 16): a browser of one of its folders, shared by the tabs that show files
//! (Workflows, Models, Inputs on the left; Outputs on the right), with the trash and the questions it asks.
//!
//! The browser shows the folder as the engine last told it (`Folder`, sent again whenever the folder changes, by this
//! app or not): as a list (a tree) or a grid of tiles (one folder at a time, a path bar above it), each tab's choice
//! kept in the settings with its tile size and order. A click selects (Ctrl adds, Shift a range; Ctrl+A all, Esc
//! none), a double click (or Enter) opens a file (a workflow in its tab, a model or input onto the canvas, a picture in
//! the Image tab); F2 renames in place; Delete deletes (to the trash, with an Undo line, or at once after asking, as
//! the engine's file settings say); dragging moves into a folder (resting on a closed one opens it), and an output
//! dragged into Inputs or onto the canvas is copied into the input folder first; a right click offers the rest. Open
//! tabs follow their files when they are moved or renamed, and keep their graph, untitled, when it is deleted.
//!
//! A connection from another machine changes files only with the engine's access token (Preferences, Engine); without
//! it the browser only reads.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2};
use pixelago_protocol::{ClientMsg, FileEntry, FileSettings, TrashItem};

use crate::settings::{FileSort, FileView};

use super::App;
use crate::icons::Icon;
use crate::theme;

/// The graphs folder's name in the protocol.
pub const GRAPHS: &str = "graphs";
/// The models folder's name in the protocol.
pub const MODELS: &str = "models";
/// The input and output folders' names in the protocol.
pub const INPUT: &str = "input";
pub const OUTPUT: &str = "output";
/// The gap between tiles, and the height of a tile's name under its picture.
const GAP: f32 = 6.0;
const LABEL: f32 = 20.0;
/// The largest upload the engine takes.
pub(super) const MAX_UPLOAD: u64 = 64 << 20;
/// Seconds the Undo line stays after a delete.
const UNDO_FOR: f64 = 12.0;
/// Seconds a drag rests on a closed folder before it opens.
const OPEN_AFTER: f64 = 0.6;
/// A row's height, and each level's indent.
const ROW: f32 = 24.0;
const INDENT: f32 = 14.0;

#[derive(Default)]
pub struct Files {
    /// This connection may change files (None: not told yet, or an engine before protocol 16), and is on the engine's
    /// own machine.
    pub write: Option<bool>,
    pub local: bool,
    /// (protocol 22) This connection may replace the engine's access token, and the new one once it has.
    pub renew: bool,
    pub new_token: Option<String>,
    pub graphs: Browser,
    pub models: Browser,
    pub input: Browser,
    pub output: Browser,
    /// Outputs being copied into the input folder, by the number of the message: where each copy goes once it is made.
    copying: BTreeMap<u64, CopyFor>,
    /// Files being uploaded into the input folder from the Inputs tab, by the number of the message.
    pub(super) uploading: BTreeSet<u64>,
    /// (the browser) the root and folder files being chosen in the browser's dialog go into
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub pick_upload: Option<(String, String)>,
    /// (the browser) the Load image node, and its tab, a picture is being chosen for in the browser's dialog
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub pick_image: Option<(u64, u32)>,
    /// The saved workflows that name each model (by its path in the models folder; None: not told yet).
    pub uses: Option<BTreeMap<String, Vec<String>>>,
    /// A move of models that saved workflows name, asked first: whether to update them.
    ask_move: Option<AskMove>,
    /// The trash, newest first, and how the engine deletes (None: not told yet).
    pub trash: Vec<TrashItem>,
    pub settings: Option<FileSettings>,
    pub trash_open: bool,
    /// The browser (by its folder) that has the keyboard: its last click was in it.
    pub focused: Option<String>,
    /// The last delete to the trash, which Undo puts back.
    undo: Option<Undo>,
    /// The numbers of the delete and new-folder messages sent, waiting for their answers.
    deleting: BTreeSet<u64>,
    making: BTreeSet<u64>,
    /// The engine's fetches of model files (protocol 18), and the window asking for one.
    pub fetches: Vec<pixelago_protocol::FetchItem>,
    pub fetch_form: Option<super::fetches::FetchForm>,
    /// Deleting at once, asked first: the folder and the paths.
    confirm: Option<(String, Vec<String>)>,
    /// Deleting trash items for good (empty: all of them), asked first.
    purge: Option<Vec<String>>,
}

/// A move or rename of models, waiting on the question whether the workflows that name them follow.
struct AskMove {
    act: Act,
    workflows: Vec<String>,
}

struct Undo {
    ids: Vec<String>,
    text: String,
    at: f64,
    /// The open tabs that lost their file: each one's number, graph name and graph as saved, given back with it.
    tabs: Vec<(u64, String, crate::editor::EGraph)>,
}

/// One folder's browser.
#[derive(Default)]
pub struct Browser {
    /// The tree as last told (None: not yet).
    pub entries: Option<Vec<FileEntry>>,
    pub sel: BTreeSet<String>,
    anchor: Option<String>,
    pub query: String,
    rename: Option<Rename>,
    /// A closed folder a drag rests on, and since when.
    hover: Option<(String, f64)>,
    /// The rows as last drawn, in order (Shift-click, Ctrl+A, the arrows).
    order: Vec<String>,
    /// Where the browser was last drawn (a click elsewhere takes the keyboard from it; files dropped from the desktop
    /// on Inputs go into its folder).
    pub area: Option<Rect>,
    /// The folder the grid shows ("": the top).
    pub at: String,
    /// The grid's columns as last drawn (the arrow keys).
    cols: usize,
    /// The bytes free on the folder's disk, as the engine last told (protocol 17).
    pub free: Option<u64>,
}

/// Where outputs copied into the input folder go once they are there.
enum CopyFor {
    /// shown, selected, in Inputs
    Inputs,
    /// onto the canvas of a tab: given to a node, or a new Load image at a point
    Canvas { tab: u64, on: Option<u32>, spot: Pos2 },
}

struct Rename {
    path: String,
    text: String,
    /// The field takes the keyboard (the first frame).
    focus: bool,
}

/// Files dragged from a browser.
#[derive(Clone)]
struct DragFiles {
    root: String,
    paths: Vec<String>,
}

/// What a browser is drawn with, shared by its rows or tiles.
struct Cx {
    root: String,
    write: bool,
    trash_on: bool,
    entries: Vec<FileEntry>,
    /// What is dragged that may be let go here: files of this folder (moved), or outputs into Inputs (copied).
    dragging: Option<DragFiles>,
    /// The tab shown.
    here: u64,
    /// The search, lower case.
    q: String,
    grid: bool,
    /// Large files may be put here (protocol 17, and the right to change files).
    put: bool,
}

impl Cx {
    /// A path that stays where it is: the models folder's own folders.
    fn fixed(&self, p: &str) -> bool {
        self.root == MODELS && !p.contains('/')
    }

    fn is_dir(&self, p: &str) -> bool {
        self.entries.iter().any(|e| e.path == p && e.dir)
    }

    /// The folder a drop onto `e` goes into: a folder itself, a file's own folder.
    fn target(&self, e: &FileEntry) -> String {
        if e.dir {
            e.path.clone()
        } else {
            parent_of(&e.path).to_string()
        }
    }

    /// What is dragged may be let go into `folder`: moved (not into itself or where it is already), or copied in.
    fn drop_into(&self, folder: &str) -> bool {
        let Some(d) = &self.dragging else { return false };
        if !self.write || (self.root == MODELS && folder.is_empty()) {
            return false;
        }
        if d.root != self.root {
            return true;
        }
        // (not into itself or what it holds; at least one goes somewhere new)
        d.paths.iter().all(|s| !within(folder, s)) && d.paths.iter().any(|s| parent_of(s) != folder)
    }

    /// What is dragged may be let go on `e` (into its folder).
    fn drop_ok(&self, e: &FileEntry) -> bool {
        self.drop_into(&self.target(e))
    }

    /// What a drop into `folder` does: a move within the folder (of those not there already), or a copy in.
    fn drop_act(&self, d: &DragFiles, folder: &str) -> Act {
        if d.root == self.root {
            let paths = d.paths.iter().filter(|s| parent_of(s) != folder).cloned().collect();
            Act::Move(paths, folder.to_string())
        } else {
            Act::CopyIn(d.paths.clone(), folder.to_string())
        }
    }

    /// What opening files does: workflows open, models and inputs go onto the canvas, a picture shows.
    fn open_act(&self, files: Vec<String>) -> Option<Act> {
        if files.is_empty() {
            return None;
        }
        Some(match self.root.as_str() {
            GRAPHS => Act::Open(files),
            MODELS => Act::AddModels(files),
            _ => Act::Show(files[0].clone()),
        })
    }
}

/// What the rows or tiles found while drawn.
#[derive(Default)]
struct Step {
    /// A folder a drag rests on.
    hovered_folder: Option<String>,
    clicked_any: bool,
}

/// What a browser's rows asked for (done after it is drawn).
enum Act {
    Open(Vec<String>),
    Move(Vec<String>, String),
    Rename(String, String),
    NewFolder(String),
    Duplicate(Vec<String>),
    Delete(Vec<String>),
    ShowTrash,
    /// Models to add to the workflow, each with its loader.
    AddModels(Vec<String>),
    /// Inputs to add to the workflow, each with its loader.
    AddInputs(Vec<String>),
    /// Outputs to add to the workflow: copied into the input folder, then loaded from there.
    AddOutputs(Vec<String>),
    /// Outputs copied into a folder of the input folder.
    CopyIn(Vec<String>, String),
    /// A picture shown in the Image tab.
    Show(String),
    /// A picture opened in the image viewer.
    View(String),
    /// Files chosen on this machine, uploaded into a folder (of the input or models folder).
    Upload(String),
    /// Files (a folder: its files) got from the engine onto this machine (protocol 17).
    Download(Vec<String>),
    /// A model fetched by the engine from an address, into a folder (protocol 18).
    Fetch(String),
}

/// The folder a path is in ("" at the top).
pub fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(p, _)| p)
}

/// A path's last part.
pub fn base_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, b)| b)
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

/// `path` is `of` or inside it.
fn within(path: &str, of: &str) -> bool {
    path == of || path.strip_prefix(of).is_some_and(|r| r.starts_with('/'))
}

/// The name people know a folder of the engine's by.
pub fn root_label(root: &str) -> &'static str {
    match root {
        GRAPHS => "Workflows",
        MODELS => "Models",
        INPUT => "Inputs",
        OUTPUT => "Outputs",
        _ => "Files",
    }
}

/// A file's name as shown: a graph's without ".json".
fn shown(root: &str, base: &str, dir: bool) -> String {
    match base.strip_suffix(".json") {
        Some(s) if root == GRAPHS && !dir => s.to_string(),
        _ => base.to_string(),
    }
}

/// The graph a graphs-folder file holds (its name as tabs use it), if it is one.
pub fn graph_of(path: &str) -> Option<&str> {
    path.strip_suffix(".json")
}

/// Where a tab's graph `name` goes when `from` moves to `to` (a file or a folder above it), if it moves.
pub fn follow(name: &str, from: &str, to: &str) -> Option<String> {
    match (graph_of(from), graph_of(to)) {
        (Some(f), Some(t)) if name == f => return Some(t.to_string()),
        _ => {}
    }
    name.strip_prefix(from)
        .filter(|r| r.starts_with('/'))
        .map(|r| format!("{to}{r}"))
}

/// A free name for a new folder in `folder`: "New folder", "New folder 2"…
fn free_folder(entries: &[FileEntry], folder: &str) -> String {
    let taken = |n: &str| {
        let p = join(folder, n).to_lowercase();
        entries.iter().any(|e| e.path.to_lowercase() == p)
    };
    (1..)
        .map(|k| {
            if k == 1 {
                "New folder".to_string()
            } else {
                format!("New folder {k}")
            }
        })
        .find(|n| !taken(n))
        .unwrap_or_default()
}

/// Only the paths not inside another of them (deleting or moving a folder takes what it holds).
fn tops(paths: &BTreeSet<String>) -> Vec<String> {
    paths
        .iter()
        .filter(|p| !paths.iter().any(|q| q != *p && within(p, q)))
        .cloned()
        .collect()
}

/// "12 KB", "3.4 MB".
pub(super) fn bytes(b: u64) -> String {
    match b {
        0..1_000 => format!("{b} B"),
        1_000..1_000_000 => format!("{:.0} KB", b as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", b as f64 / 1e6),
        _ => format!("{:.1} GB", b as f64 / 1e9),
    }
}

/// A panel's icon button, 28 × 26: lit while hovered, or held lit while `on` (a chosen view) or its menu is open; dim
/// when not `enabled` (its `tip` still shown, the caller's disabled tip, saying why, after it).
fn tool(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Icon,
    tip: &str,
    enabled: bool,
    on: bool,
) -> egui::Response {
    tool_shaped(ui, id, icon, tip, enabled, on, egui::CornerRadius::same(5))
}

/// A `tool` with its own `corners`: a toggle's halves round only their outer ones, so the two read as one.
fn tool_shaped(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Icon,
    tip: &str,
    enabled: bool,
    on: bool,
    corners: egui::CornerRadius,
) -> egui::Response {
    let (_, r) = ui.allocate_space(vec2(28.0, 26.0));
    // (made in a disabled scope when not enabled, so a caller's disabled tip shows)
    let id = ui.id().with(id);
    let resp = ui
        .scope(|ui| {
            if !enabled {
                ui.disable();
            }
            ui.interact(r, id, Sense::click())
        })
        .inner;
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let p = ui.painter();
    if on || open {
        p.rect_filled(r, corners, theme::raised_hi());
    } else if resp.hovered() && enabled {
        p.rect_filled(r, corners, theme::raised());
    }
    let ink = if !enabled {
        theme::hair_strong()
    } else if on || open || resp.hovered() {
        theme::text()
    } else {
        theme::muted()
    };
    crate::icons::paint(p, r.center(), icon, ink, 16.0);
    // (when dim, its name still shows, the caller's reason after it)
    resp.on_hover_text(tip).on_disabled_hover_text(tip)
}

/// Why a read-only connection's file actions are dim.
const LOCKED: &str = "Read only: enter the engine's access token to change its files";

/// About how wide the view controls are (the order's drop-down and the List/Grid toggle), to tell whether a panel has
/// room for them and the actions on one row.
const VIEW_W: f32 = 150.0;

/// "3 items", "1 item".
fn items(n: usize) -> String {
    crate::words::count(n, "item", "items")
}

/// A folder, painted (`k`: its scale, 1 for a row's).
fn folder_icon(p: &egui::Painter, c: Pos2, color: Color32, k: f32) {
    let r = Rect::from_center_size(c + vec2(0.0, k), vec2(14.0, 10.0) * k);
    let s = Stroke::new(1.3 * k.sqrt(), color);
    p.rect_stroke(r, 1.5 * k, s, egui::StrokeKind::Inside);
    let tl = r.left_top();
    p.line_segment([tl + vec2(0.6, 0.0) * k, tl + vec2(0.6, -2.5) * k], s);
    p.line_segment([tl + vec2(0.0, -2.5) * k, tl + vec2(5.5, -2.5) * k], s);
    p.line_segment([tl + vec2(5.5, -2.5) * k, tl + vec2(7.0, 0.0) * k], s);
}

/// A sound (bars of a waveform) or a video (a play mark in a frame), painted about `c`, `k` its scale (1: 16 px).
fn media_icon(p: &egui::Painter, c: Pos2, kind: &str, color: Color32, k: f32) {
    let s = Stroke::new(1.4 * k.sqrt(), color);
    if kind == "audio" {
        for (i, h) in [3.0, 7.0, 11.0, 6.0, 9.0, 4.0].iter().enumerate() {
            let x = c.x + (i as f32 - 2.5) * 2.6 * k;
            p.line_segment([pos2(x, c.y - h / 2.0 * k), pos2(x, c.y + h / 2.0 * k)], s);
        }
    } else {
        let r = Rect::from_center_size(c, vec2(14.0, 11.0) * k);
        p.rect_stroke(r, 2.0 * k, s, egui::StrokeKind::Inside);
        let t = [
            c + vec2(-2.0, -3.0) * k,
            c + vec2(3.5, 0.0) * k,
            c + vec2(-2.0, 3.0) * k,
        ];
        p.add(egui::Shape::convex_polygon(t.to_vec(), color, Stroke::NONE));
    }
}

/// A file that has no picture to show: a sound, a video, or a page for any other.
pub(super) fn file_icon(p: &egui::Painter, c: Pos2, name: &str, color: Color32, k: f32) {
    match pixelago_protocol::file_kind(name) {
        Some(kind @ ("audio" | "video")) => media_icon(p, c, kind, color, k),
        _ => crate::icons::paint(p, c, crate::icons::Icon::Workflows, color, 15.0 * k),
    }
}

/// A folder's chevron: down when open, right when closed.
fn chevron(p: &egui::Painter, c: Pos2, open: bool, color: Color32) {
    let s = Stroke::new(1.3, color);
    let pts = if open {
        [c + vec2(-3.5, -1.8), c + vec2(0.0, 1.8), c + vec2(3.5, -1.8)]
    } else {
        [c + vec2(-1.8, -3.5), c + vec2(1.8, 0.0), c + vec2(-1.8, 3.5)]
    };
    p.line_segment([pts[0], pts[1]], s);
    p.line_segment([pts[1], pts[2]], s);
}

/// The model folders, in the order a pipeline uses them.
pub(super) const MODEL_FOLDERS: [&str; 6] = [
    "diffusion_models",
    "text_encoders",
    "vae",
    "latent_upscale_models",
    "loras",
    "model_patches",
];

/// The order of a folder's entries: those named in `first` (top-level folders) in its order, then folders, then
/// files; folders by name, files by `sort` (then name: by the name without its extension, "fox" before "fox copy").
fn order(a: &FileEntry, b: &FileEntry, first: &[&str], sort: FileSort) -> std::cmp::Ordering {
    let rank = |e: &FileEntry| first.iter().position(|f| *f == e.path).unwrap_or(first.len());
    let name = |e: &FileEntry| {
        let base = base_of(&e.path).to_lowercase();
        let stem = match base.rsplit_once('.') {
            Some((s, _)) if !e.dir && !s.is_empty() => s.to_string(),
            _ => base.clone(),
        };
        (stem, base)
    };
    rank(a)
        .cmp(&rank(b))
        .then(b.dir.cmp(&a.dir))
        .then_with(|| match sort {
            _ if a.dir || b.dir => std::cmp::Ordering::Equal,
            FileSort::Name => std::cmp::Ordering::Equal,
            FileSort::Newest => b.modified.cmp(&a.modified),
            FileSort::Size => b.size.cmp(&a.size),
        })
        .then_with(|| name(a).cmp(&name(b)))
        .then_with(|| a.path.cmp(&b.path))
}

/// The files whose names hold `q` (lower case), wherever they are, in order.
fn found<'a>(entries: &'a [FileEntry], q: &str, sort: FileSort) -> Vec<&'a FileEntry> {
    let mut v: Vec<_> = entries
        .iter()
        .filter(|e| !e.dir && base_of(&e.path).to_lowercase().contains(q))
        .collect();
    match sort {
        FileSort::Name => v.sort_by_key(|e| e.path.to_lowercase()),
        _ => v.sort_by(|a, b| order(a, b, &[], sort)),
    }
    v
}

/// What the grid shows in the folder `at`: its folders and files in order, or (searching) the files that match.
fn tiles<'a>(entries: &'a [FileEntry], at: &str, q: &str, first: &[&str], sort: FileSort) -> Vec<&'a FileEntry> {
    if !q.is_empty() {
        return found(entries, q, sort);
    }
    let mut v: Vec<_> = entries.iter().filter(|e| parent_of(&e.path) == at).collect();
    v.sort_by(|a, b| order(a, b, first, sort));
    v
}

/// The rows to draw: each entry and its depth; the tree with its open folders, or (searching) the files that match.
/// Top-level folders named in `first` come first, in its order.
fn rows<'a>(
    entries: &'a [FileEntry],
    open: &BTreeSet<String>,
    q: &str,
    first: &[&str],
    sort: FileSort,
) -> Vec<(&'a FileEntry, usize)> {
    if !q.is_empty() {
        return found(entries, q, sort).into_iter().map(|e| (e, 0)).collect();
    }
    let mut kids: BTreeMap<&str, Vec<&FileEntry>> = BTreeMap::new();
    for e in entries {
        kids.entry(parent_of(&e.path)).or_default().push(e);
    }
    for v in kids.values_mut() {
        v.sort_by(|a, b| order(a, b, first, sort));
    }
    fn walk<'a>(
        at: &str,
        depth: usize,
        kids: &BTreeMap<&str, Vec<&'a FileEntry>>,
        open: &BTreeSet<String>,
        out: &mut Vec<(&'a FileEntry, usize)>,
    ) {
        for e in kids.get(at).into_iter().flatten() {
            out.push((e, depth));
            if e.dir && open.contains(&e.path) {
                walk(&e.path, depth + 1, kids, open, out);
            }
        }
    }
    let mut out = Vec::new();
    walk("", 0, &kids, open, &mut out);
    out
}

impl App {
    /// The engine manages files (protocol 16).
    pub(super) fn files_supported(&self) -> bool {
        self.connected && pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::Files)
    }

    /// The browser of `root` (the graphs folder's, the one there is so far).
    pub(super) fn browser_mut(&mut self, root: &str) -> &mut Browser {
        match root {
            MODELS => &mut self.files.models,
            INPUT => &mut self.files.input,
            OUTPUT => &mut self.files.output,
            _ => &mut self.files.graphs,
        }
    }

    /// The browser of `root`, to read.
    fn browser(&self, root: &str) -> &Browser {
        match root {
            MODELS => &self.files.models,
            INPUT => &self.files.input,
            OUTPUT => &self.files.output,
            _ => &self.files.graphs,
        }
    }

    /// The saved workflows that name a model at or under one of `paths`.
    fn workflows_naming(&self, paths: &[String]) -> Vec<String> {
        let mut v: Vec<String> = self
            .files
            .uses
            .iter()
            .flatten()
            .filter(|(m, _)| paths.iter().any(|p| within(m, p)))
            .flat_map(|(_, w)| w.iter().cloned())
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// The models a saved workflow names that the models folder does not hold (none until both are known).
    fn absent_models(&self, workflow: &str) -> Vec<String> {
        let (Some(uses), Some(models)) = (&self.files.uses, &self.files.models.entries) else {
            return vec![];
        };
        uses.iter()
            .filter(|(m, w)| w.iter().any(|w| w == workflow) && !models.iter().any(|e| &e.path == *m))
            .map(|(m, _)| m.clone())
            .collect()
    }

    /// Asks the engine what this connection may do, and to watch the folders and the trash (on its hello).
    pub(super) fn watch_files(&mut self) {
        self.files = Files::default();
        self.send_access();
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::WatchFolder { root: GRAPHS.into() });
            c.send(&ClientMsg::WatchFolder { root: MODELS.into() });
            c.send(&ClientMsg::WatchFolder { root: INPUT.into() });
            c.send(&ClientMsg::WatchFolder { root: OUTPUT.into() });
            c.send(&ClientMsg::WatchTrash);
            c.send(&ClientMsg::ModelUses);
        }
    }

    /// Sends the access token again (changed in Preferences).
    pub(super) fn send_token(&mut self) {
        if !self.files_supported() {
            return;
        }
        self.send_access();
    }

    /// Asks the engine for a new access token in place of its own (protocol 22); answered `Token`.
    pub(super) fn renew_token(&mut self) {
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::NewToken);
        }
    }

    /// Shows the engine this address's access token (none kept: an empty one); answered `Access`.
    pub(super) fn send_access(&mut self) {
        let token = self.shell.settings.tokens.get(&self.url).cloned().unwrap_or_default();
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::Access { token });
        }
    }

    pub(super) fn on_access(&mut self, write: bool, local: bool) {
        // (protocol 19) not yet watching anything: the engine on another machine waits for its token
        if !self.subscribed {
            if write || local {
                if let Some(c) = &mut self.conn {
                    c.release();
                }
                self.subscribe();
                if !local {
                    self.set_status("The engine accepted the access token.", false);
                }
            } else {
                let kept = self.shell.settings.tokens.contains_key(&self.url);
                self.set_status(
                    if kept {
                        "The engine refused this access token: check it in Preferences > Engine > Access token."
                    } else {
                        "This engine needs its access token: enter it in Preferences > Engine > Access token."
                    },
                    true,
                );
            }
            return;
        }
        let was = self.files.write;
        self.files.write = Some(write);
        self.files.local = local;
        if was == Some(false) && write {
            self.set_status(
                "The engine accepted the access token: this app can change the engine's files.",
                false,
            );
        } else if was.is_some() && !write && !local {
            self.set_status("The engine refused this access token.", true);
        }
    }

    pub(super) fn on_folder(&mut self, root: String, entries: Vec<FileEntry>, free: Option<u64>) {
        self.browser_mut(&root).free = free;
        if root == GRAPHS {
            // (the graph names every other part of the app lists: the Open window, the save's question)
            let names = entries
                .iter()
                .filter(|e| !e.dir)
                .filter_map(|e| graph_of(&e.path).map(str::to_string))
                .collect();
            self.shared.files.insert(GRAPHS.into(), names);
        }
        if root == MODELS {
            // (each model folder's list, as the loaders' drop-downs read it, and the families)
            let mut by_folder: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for e in &entries {
                let top = e.path.split('/').next().unwrap_or_default();
                if e.dir {
                    by_folder.entry(top.to_string()).or_default();
                } else {
                    by_folder.entry(top.to_string()).or_default().push(e.path.clone());
                    if let Some(f) = &e.family {
                        self.shared.families.insert(e.path.clone(), Ok(f.clone()));
                    }
                }
            }
            for (f, mut names) in by_folder {
                names.sort();
                self.shared.files.insert(f, names);
            }
            self.shared.families_stamp += 1;
            self.live_again();
        }
        if root == INPUT || root == OUTPUT {
            // (the pictures the rest of the app lists: Load image's picker; the outputs newest first)
            let mut pics: Vec<&FileEntry> = entries
                .iter()
                .filter(|e| !e.dir && pixelago_protocol::file_kind(&e.path) == Some("image"))
                .collect();
            if root == OUTPUT {
                pics.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.path.cmp(&a.path)));
            } else {
                pics.sort_by(|a, b| a.path.cmp(&b.path));
            }
            self.shared
                .files
                .insert(root.clone(), pics.into_iter().map(|e| e.path.clone()).collect());
        }
        // (which workflows name which models may have changed)
        if (root == GRAPHS || root == MODELS)
            && let Some(c) = &mut self.conn
        {
            c.send(&ClientMsg::ModelUses);
        }
        let b = self.browser_mut(&root);
        let have: BTreeSet<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        b.sel.retain(|p| have.contains(p.as_str()));
        if b.anchor.as_ref().is_some_and(|a| !have.contains(a.as_str())) {
            b.anchor = None;
        }
        if b.rename.as_ref().is_some_and(|r| !have.contains(r.path.as_str())) {
            b.rename = None;
        }
        // (the grid's folder, gone: the nearest folder above it that is there)
        while !b.at.is_empty() && !have.contains(b.at.as_str()) {
            b.at = parent_of(&b.at).to_string();
        }
        b.entries = Some(entries);
    }

    /// Files moved or renamed (here or by another frontend): the selection, open folders, tabs and recent list follow.
    pub(super) fn on_moved(
        &mut self,
        root: String,
        moves: Vec<[String; 2]>,
        rewritten: Option<Vec<String>>,
        re: Option<u64>,
    ) {
        // models: with the workflows updated, the open tabs name them where they went too (an edit, undone as one);
        // a tab of a workflow updated takes the update as saved
        if root == MODELS
            && let Some(changed) = &rewritten
        {
            let moved = |t: &str| {
                let [from, to] = moves.iter().find(|[f, _]| within(t, f))?;
                Some(format!("{to}{}", &t[from.len()..]))
            };
            for t in &mut self.tabs {
                t.graph.follow_models(&self.cat, &MODEL_FOLDERS, moved);
                if t.doc.name.as_ref().is_some_and(|n| changed.contains(n)) {
                    t.doc.saved.follow_models(&self.cat, &MODEL_FOLDERS, moved);
                }
            }
            self.sync_json();
            self.live_again();
            if re.is_some() && !changed.is_empty() {
                self.note(
                    &format!("Updated the workflows that use it: {}.", changed.join(", ")),
                    false,
                );
            }
        }
        let b = self.browser_mut(&root);
        for [from, to] in &moves {
            b.sel = std::mem::take(&mut b.sel)
                .into_iter()
                .map(|p| {
                    if within(&p, from) {
                        format!("{to}{}", &p[from.len()..])
                    } else {
                        p
                    }
                })
                .collect();
            if b.anchor.as_deref() == Some(from.as_str()) {
                b.anchor = Some(to.clone());
            }
        }
        let open = self.shell.settings.open_folders.entry(root.clone()).or_default();
        for [from, to] in &moves {
            for p in open.iter_mut() {
                if within(p, from) {
                    *p = format!("{to}{}", &p[from.len()..]);
                }
            }
        }
        if root == GRAPHS {
            for [from, to] in &moves {
                for t in &mut self.tabs {
                    if let Some(n) = t.doc.name.as_deref().and_then(|n| follow(n, from, to)) {
                        t.doc.name = Some(n);
                    }
                }
                for n in &mut self.shell.settings.recent {
                    if let Some(m) = follow(n, from, to) {
                        *n = m;
                    }
                }
            }
            self.wfs.touch();
        }
        self.store_settings();
        if re.is_some()
            && let [[from, to]] = moves.as_slice()
        {
            let s = if parent_of(from) == parent_of(to) {
                format!(
                    "Renamed {} to {}.",
                    shown(&root, base_of(from), false),
                    shown(&root, base_of(to), false)
                )
            } else {
                format!(
                    "Moved {} to {}.",
                    shown(&root, base_of(from), false),
                    if parent_of(to).is_empty() {
                        "the top"
                    } else {
                        parent_of(to)
                    }
                )
            };
            self.set_status(&s, false);
        } else if re.is_some() && !moves.is_empty() {
            self.set_status(&format!("Moved {}.", items(moves.len())), false);
        }
    }

    /// A folder or a copy was made: shown and selected; a new folder asked for here is renamed at once.
    pub(super) fn on_made(&mut self, root: String, path: String, re: Option<u64>) {
        let mine = re.is_some_and(|r| self.files.making.remove(&r));
        let open = self.shell.settings.open_folders.entry(root.clone()).or_default();
        let mut at = parent_of(&path);
        while !at.is_empty() {
            if !open.iter().any(|p| p == at) {
                open.push(at.to_string());
            }
            at = parent_of(at);
        }
        self.store_settings();
        let b = self.browser_mut(&root);
        b.sel = [path.clone()].into();
        b.anchor = Some(path.clone());
        b.query.clear();
        if mine {
            b.rename = Some(Rename {
                text: base_of(&path).to_string(),
                path,
                focus: true,
            });
        }
        self.files.focused = Some(root);
    }

    /// Files deleted (here or by another frontend): open tabs of them keep their graph, untitled; a delete asked for
    /// here can be undone while it is in the trash.
    pub(super) fn on_deleted(
        &mut self,
        root: String,
        paths: Vec<String>,
        trash: Vec<String>,
        now: f64,
        re: Option<u64>,
    ) {
        let mut orphans = Vec::new();
        if root == GRAPHS {
            let mut lost = 0;
            for t in &mut self.tabs {
                let gone = t
                    .doc
                    .name
                    .as_deref()
                    .is_some_and(|n| paths.iter().any(|p| graph_of(p) == Some(n) || within(n, p)));
                if gone {
                    orphans.push((t.id, t.doc.name.clone().unwrap_or_default(), t.doc.saved.clone()));
                    t.doc.orphan();
                    lost += 1;
                }
            }
            if lost > 0 {
                self.wfs.touch();
                self.note(
                    &format!("{} open workflow(s) lost their file: they stay open, untitled.", lost),
                    false,
                );
            }
        }
        let b = self.browser_mut(&root);
        b.sel.retain(|s| !paths.iter().any(|p| within(s, p)));
        let n = paths.len();
        let what = if n == 1 {
            shown(&root, base_of(&paths[0]), false)
        } else {
            items(n)
        };
        if re.is_some_and(|r| self.files.deleting.remove(&r)) {
            if trash.is_empty() {
                self.set_status(&format!("Deleted {what}."), false);
                self.files.undo = None;
            } else {
                let text = format!("Moved {what} to the trash.");
                self.set_status(&text, false);
                self.files.undo = Some(Undo {
                    ids: trash,
                    text,
                    at: now,
                    tabs: orphans,
                });
            }
        }
    }

    pub(super) fn on_model_uses(&mut self, uses: BTreeMap<String, Vec<String>>) {
        self.files.uses = Some(uses);
    }

    pub(super) fn on_trash(&mut self, items: Vec<TrashItem>, settings: FileSettings) {
        // (the last delete is undone no more once part of it has left the trash, restored or deleted)
        if let Some(u) = &self.files.undo
            && !u.ids.iter().all(|id| items.iter().any(|t| &t.id == id))
        {
            self.files.undo = None;
        }
        self.files.trash = items;
        self.files.settings = Some(settings);
    }

    /// The browser of `root`, with its header (the search, New folder or Upload, the trash; the view, the order).
    pub(super) fn file_browser(&mut self, ui: &mut egui::Ui, root: &str) {
        let mut b = std::mem::take(self.browser_mut(root));
        let mut open: BTreeSet<String> = self
            .shell
            .settings
            .open_folders
            .get(root)
            .map(|v| v.iter().cloned().collect())
            .unwrap_or_default();
        let was_open = open.clone();
        let mut view = self.file_view(root);
        let was_view = view;
        let mut acts = Vec::new();
        self.browser_ui(ui, root, &mut b, &mut open, &mut view, &mut acts);
        *self.browser_mut(root) = b;
        if open != was_open {
            self.shell
                .settings
                .open_folders
                .insert(root.into(), open.into_iter().collect());
            self.store_settings();
        }
        if view != was_view {
            self.shell.settings.file_views.insert(root.into(), view);
            self.store_settings();
        }
        for a in acts {
            match a {
                Act::Upload(to) => self.pick_uploads(ui.ctx(), root, to),
                Act::Download(paths) => self.download(root, paths),
                Act::Fetch(to) => self.open_fetch_form(&to),
                a => self.file_act(root, a),
            }
        }
    }

    /// How the browser of `root` shows its folder.
    fn file_view(&self, root: &str) -> FileView {
        self.shell
            .settings
            .file_views
            .get(root)
            .copied()
            .unwrap_or_else(|| FileView::default_for(root))
    }

    /// The header's second row: List or Grid, the order, and the grid's tile size.
    /// The view controls, in a row: the order, then List and Grid as one toggle (in the grid, Ctrl+scroll over the
    /// tiles sets their size).
    fn view_controls(ui: &mut egui::Ui, root: &str, view: &mut FileView) {
        {
            let sorts = [
                (FileSort::Name, "Name"),
                (FileSort::Newest, "Newest"),
                (FileSort::Size, "Largest"),
            ];
            let shown = sorts.iter().find(|(s, _)| *s == view.sort).map_or("Name", |(_, l)| l);
            egui::ComboBox::from_id_salt(("file sort", root))
                .selected_text(RichText::new(shown).size(12.0))
                .width(78.0)
                .show_ui(ui, |ui| {
                    for (s, l) in sorts {
                        crate::theme::choose(ui, &mut view.sort, s, l);
                    }
                })
                .response
                .on_hover_text("Sort order");
            ui.add_space(4.0);
            // List and Grid as one toggle: no gap between them, only the outer corners rounded, on a shared track
            ui.spacing_mut().item_spacing.x = 0.0;
            // (the track drawn under the two once their place is known)
            let track = ui.painter().add(egui::Shape::Noop);
            let (l, r) = (
                egui::CornerRadius {
                    nw: 5,
                    sw: 5,
                    ne: 0,
                    se: 0,
                },
                egui::CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 5,
                    se: 5,
                },
            );
            let mut both = egui::Rect::NOTHING;
            for (grid, icon, tip, corners) in [
                (false, Icon::List, "List view", l),
                (
                    true,
                    Icon::Grid,
                    "Grid view\nCtrl+scroll over the tiles to resize them",
                    r,
                ),
            ] {
                let resp = tool_shaped(
                    ui,
                    ("file view", root, grid),
                    icon,
                    tip,
                    true,
                    view.grid == grid,
                    corners,
                );
                both = both.union(resp.rect);
                if resp.clicked() {
                    view.grid = grid;
                }
            }
            ui.painter()
                .set(track, egui::Shape::rect_filled(both, 5.0, theme::field()));
            ui.spacing_mut().item_spacing.x = 4.0;
        }
    }

    /// A panel's actions, together at the right of its row (so they stay together as the panel is resized): Upload
    /// and Fetch, then New folder and the trash.
    fn actions(&mut self, ui: &mut egui::Ui, root: &str, here: &str, write: bool, acts: &mut Vec<Act>) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.folder_actions(ui, root, here, write, acts);
            self.transfer_actions(ui, root, here, write, acts);
        });
    }

    /// The actions at the left of a panel's row: Upload (inputs and models) and Fetch (models).
    fn transfer_actions(&mut self, ui: &mut egui::Ui, root: &str, here: &str, write: bool, acts: &mut Vec<Act>) {
        let models = root == MODELS;
        let here = here.to_string();
        let locked = LOCKED;
        if root == INPUT {
            if tool(ui, ("upload", root), Icon::Upload, "Upload files", write, false)
                .on_disabled_hover_text(locked)
                .clicked()
            {
                acts.push(Act::Upload(here.clone()));
            }
        } else if models {
            if self.fetch_supported()
                && tool(
                    ui,
                    ("fetch", root),
                    Icon::Fetch,
                    "Fetch a model from an address",
                    write,
                    false,
                )
                .on_disabled_hover_text(locked)
                .clicked()
            {
                acts.push(Act::Fetch(here.clone()));
            }
            let can = write && self.transfers_supported();
            let why = if self.transfers_supported() {
                locked
            } else {
                "Update the engine to upload models"
            };
            let tip = if here.is_empty() {
                "Upload models".to_string()
            } else {
                format!("Upload models to {here}")
            };
            let up = tool(ui, ("upload", root), Icon::Upload, &tip, can, false).on_disabled_hover_text(why);
            if here.is_empty() {
                // (at the top: which model folder they go into)
                egui::Popup::menu(&up).show(|ui| {
                    ui.label(RichText::new("Upload to").color(theme::faint()).size(11.5));
                    for f in MODEL_FOLDERS {
                        if ui.button(f).clicked() {
                            acts.push(Act::Upload(f.to_string()));
                            ui.close();
                        }
                    }
                });
            } else if up.clicked() {
                acts.push(Act::Upload(here.clone()));
            }
        }
    }

    /// The trash, then New folder, laid out right to left.
    fn folder_actions(&mut self, ui: &mut egui::Ui, root: &str, here: &str, write: bool, acts: &mut Vec<Act>) {
        let models = root == MODELS;
        let here = here.to_string();
        let locked = LOCKED;
        let n = self.files.trash.len();
        let tip = if n == 0 {
            "Trash (empty)".to_string()
        } else {
            format!("Trash ({})", items(n))
        };
        let t = tool(ui, ("trash", root), Icon::Trash, &tip, true, false);
        if n > 0 {
            // how many, small at its upper right
            ui.painter().text(
                t.rect.right_top() + vec2(-3.0, 3.0),
                egui::Align2::RIGHT_TOP,
                n.to_string(),
                egui::FontId::proportional(9.5),
                theme::text(),
            );
        }
        if t.clicked() {
            acts.push(Act::ShowTrash);
        }
        if models && here.is_empty() {
            // (a folder at the top of the models would hold nothing the engine looks for: it goes in one of
            // theirs)
            let f = tool(
                ui,
                ("new folder", root),
                Icon::NewFolder,
                "New folder in a model folder",
                write,
                false,
            )
            .on_disabled_hover_text(locked);
            egui::Popup::menu(&f).show(|ui| {
                ui.label(RichText::new("New folder in").color(theme::faint()).size(11.5));
                for m in MODEL_FOLDERS {
                    if ui.button(m).clicked() {
                        acts.push(Act::NewFolder(m.to_string()));
                        ui.close();
                    }
                }
            });
        } else if tool(ui, ("new folder", root), Icon::NewFolder, "New folder", write, false)
            .on_disabled_hover_text(locked)
            .clicked()
        {
            acts.push(Act::NewFolder(here.clone()));
        }
    }

    fn browser_ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &str,
        b: &mut Browser,
        open: &mut BTreeSet<String>,
        view: &mut FileView,
        acts: &mut Vec<Act>,
    ) {
        let write = self.files.write == Some(true);
        let now = ui.input(|i| i.time);
        let models = root == MODELS;
        // the header: the search on its own row; under it one row: the order, List and Grid, then the actions, the same
        // in every panel, together at the right: Upload (inputs and models), Fetch (models), New folder and the trash.
        // A panel too narrow for the row puts the actions on a row of their own above.
        let hint = format!("Search {}", root_label(root).to_lowercase());
        super::left_sidebar::search(ui, &mut b.query, &hint);
        let here = if view.grid { b.at.clone() } else { String::new() };
        let left_n = match root {
            INPUT => 1,
            MODELS => 1 + usize::from(self.fetch_supported()),
            _ => 0,
        };
        let one_row = ui.available_width() >= VIEW_W + 6.0 + (left_n + 2) as f32 * 30.0 + 8.0;
        if one_row {
            ui.horizontal(|ui| {
                Self::view_controls(ui, root, view);
                self.actions(ui, root, &here, write, acts);
            });
        } else {
            ui.horizontal(|ui| self.actions(ui, root, &here, write, acts));
            ui.horizontal(|ui| Self::view_controls(ui, root, view));
        }
        if self.files.write == Some(false) {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(
                        "Read only: this engine is on another machine, and changing its files needs its access token.",
                    )
                    .color(theme::faint())
                    .size(11.5),
                );
                if ui.link(RichText::new("Enter it…").size(11.5)).clicked() {
                    // (the access token is on the Engine page, under Connection)
                    self.shell.settings.prefs_section = "engine".into();
                    self.prefs_query.clear();
                    self.shell.open = true;
                }
            });
        }
        self.undo_line(ui);
        self.transfers_panel(ui, root);
        if models {
            self.fetches_panel(ui);
        }
        let Some(entries) = b.entries.clone() else {
            ui.label(RichText::new("Asking the engine…").color(theme::faint()).size(12.0));
            return;
        };
        let q = b.query.trim().to_lowercase();
        let first: &[&str] = if models { &MODEL_FOLDERS[..] } else { &[] };
        let dragging = egui::DragAndDrop::payload::<DragFiles>(ui.ctx())
            .map(|d| (*d).clone())
            .filter(|d| d.root == root || (root == INPUT && d.root == OUTPUT));
        let cx = Cx {
            root: root.to_string(),
            write,
            trash_on: self.files.settings.is_none_or(|s| s.trash),
            entries,
            dragging,
            here: self.here(),
            q,
            grid: view.grid,
            put: write && self.transfers_supported(),
        };
        let list: Vec<(FileEntry, usize)> = if view.grid {
            tiles(&cx.entries, &b.at, &cx.q, first, view.sort)
                .into_iter()
                .map(|e| (e.clone(), 0))
                .collect()
        } else {
            rows(&cx.entries, open, &cx.q, first, view.sort)
                .into_iter()
                .map(|(e, d)| (e.clone(), d))
                .collect()
        };
        b.order = list.iter().map(|(e, _)| e.path.clone()).collect();
        if self.files.focused.as_deref() == Some(root) && b.rename.is_none() && !ui.ctx().egui_wants_keyboard_input() {
            self.browser_keys(ui, &cx, b, acts);
        }
        if cx.entries.is_empty() {
            let said = match root {
                MODELS => "The engine has none of its model folders.",
                INPUT => "Upload images, or drop them here, to use them in a workflow.",
                OUTPUT => "What workflows save shows here.",
                _ => "Save a workflow to list it here.",
            };
            ui.label(RichText::new(said).color(theme::faint()).size(12.5));
        } else if list.is_empty() && !cx.q.is_empty() {
            ui.label(RichText::new("Nothing matches.").color(theme::faint()).size(12.5));
        }
        let mut st = Step::default();
        let area = if view.grid {
            let area = self.grid_view(ui, &cx, b, open, view, acts, &list, &mut st);
            // Ctrl+scroll (or a pinch) over the tiles sizes them
            if ui.rect_contains_pointer(area) {
                let z = ui.input(|i| i.zoom_delta());
                if z != 1.0 {
                    view.tile = (view.tile * z).clamp(64.0, 256.0);
                }
            }
            area
        } else {
            self.list_view(ui, &cx, b, open, acts, &list, &mut st)
        };
        // a drag resting on a closed folder opens it (in the grid: goes into it)
        match st.hovered_folder {
            Some(f) if (view.grid && b.at != f) || (!view.grid && !open.contains(&f)) => match &b.hover {
                Some((h, since)) if *h == f => {
                    if now - since >= OPEN_AFTER {
                        if view.grid {
                            b.at = f;
                        } else {
                            open.insert(f);
                        }
                        b.hover = None;
                    } else {
                        ui.ctx().request_repaint();
                    }
                }
                _ => b.hover = Some((f, now)),
            },
            _ => b.hover = None,
        }
        // what is dragged, by the pointer
        if let Some(d) = egui::DragAndDrop::payload::<DragFiles>(ui.ctx()).filter(|d| d.root == root)
            && let Some(at) = ui.ctx().pointer_latest_pos()
        {
            let p = ui
                .ctx()
                .layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("file drag")));
            let text = if d.paths.len() == 1 {
                shown(root, base_of(&d.paths[0]), false)
            } else {
                items(d.paths.len())
            };
            let g = p.layout_no_wrap(text, egui::FontId::proportional(12.5), theme::text());
            let r = Rect::from_min_size(at + vec2(14.0, 10.0), g.size() + vec2(16.0, 8.0));
            p.rect_filled(r, 4.0, theme::raised_hi());
            p.rect_stroke(r, 4.0, Stroke::new(1.0, theme::hair_strong()), egui::StrokeKind::Inside);
            p.galley(r.min + vec2(8.0, 4.0), g, theme::text());
        }
        // the keyboard: the browser's after a click in it, gone after a click elsewhere
        b.area = Some(area);
        if st.clicked_any {
            self.files.focused = Some(root.to_string());
        } else if self.files.focused.as_deref() == Some(root)
            && ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.contains(p)))
        {
            self.files.focused = None;
        }
        // the last delete, undoable for a while
        if let Some(u) = &self.files.undo {
            if now - u.at > UNDO_FOR {
                self.files.undo = None;
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(0.5));
            }
        }
    }

    /// The browser's keys, while it has the keyboard.
    fn browser_keys(&mut self, ui: &mut egui::Ui, cx: &Cx, b: &mut Browser, acts: &mut Vec<Act>) {
        use crate::keys::{Action, pressed};
        let (all, del, dup, f2, esc, enter, back, up, down, left, right) = ui.input_mut(|i| {
            let k = |i: &mut egui::InputState, key| i.consume_key(egui::Modifiers::NONE, key);
            (
                pressed(i, Action::SelectAll),
                pressed(i, Action::Delete),
                pressed(i, Action::Duplicate),
                k(i, egui::Key::F2),
                k(i, egui::Key::Escape),
                k(i, egui::Key::Enter),
                cx.grid && k(i, egui::Key::Backspace),
                k(i, egui::Key::ArrowUp),
                k(i, egui::Key::ArrowDown),
                cx.grid && k(i, egui::Key::ArrowLeft),
                cx.grid && k(i, egui::Key::ArrowRight),
            )
        });
        if all {
            b.sel = b.order.iter().cloned().collect();
        }
        if esc {
            b.sel.clear();
            self.files.focused = None;
        }
        let changeable: Vec<String> = tops(&b.sel).into_iter().filter(|p| !cx.fixed(p)).collect();
        if del && cx.write && !changeable.is_empty() {
            acts.push(Act::Delete(changeable.clone()));
        }
        if dup && cx.write && cx.root != MODELS && !changeable.is_empty() {
            acts.push(Act::Duplicate(changeable));
        }
        if f2
            && cx.write
            && let Some(p) = b.anchor.clone().filter(|a| b.sel.contains(a) && !cx.fixed(a))
        {
            b.rename = Some(Rename {
                text: base_of(&p).to_string(),
                path: p,
                focus: true,
            });
        }
        if enter {
            let files: Vec<String> = b.sel.iter().filter(|p| !cx.is_dir(p)).cloned().collect();
            // (in the grid, Enter on a folder goes into it)
            match b.sel.iter().find(|p| cx.is_dir(p)) {
                Some(d) if cx.grid && files.is_empty() => b.at = d.clone(),
                _ => {
                    if let Some(a) = cx.open_act(files) {
                        acts.push(a);
                    }
                }
            }
        }
        if back && !b.at.is_empty() {
            let was = std::mem::take(&mut b.at);
            b.at = parent_of(&was).to_string();
            b.sel = [was.clone()].into();
            b.anchor = Some(was);
        }
        let step: isize = if up {
            -(if cx.grid { b.cols.max(1) as isize } else { 1 })
        } else if down {
            if cx.grid { b.cols.max(1) as isize } else { 1 }
        } else if left {
            -1
        } else if right {
            1
        } else {
            0
        };
        if step != 0 && !b.order.is_empty() {
            let at = b.anchor.as_ref().and_then(|a| b.order.iter().position(|p| p == a));
            let k = match at {
                None => 0,
                Some(k) => (k as isize + step).clamp(0, b.order.len() as isize - 1) as usize,
            };
            b.sel = [b.order[k].clone()].into();
            b.anchor = Some(b.order[k].clone());
        }
    }

    /// The list: the tree, a row each. Answers where it was drawn.
    #[allow(clippy::too_many_arguments)]
    fn list_view(
        &mut self,
        ui: &mut egui::Ui,
        cx: &Cx,
        b: &mut Browser,
        open: &mut BTreeSet<String>,
        acts: &mut Vec<Act>,
        list: &[(FileEntry, usize)],
        st: &mut Step,
    ) -> Rect {
        let models = cx.root == MODELS;
        let scroll = egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (e, depth) in list {
                let path = &e.path;
                // (an id of its own: the rows' order changes under a drag)
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                if !ui.is_rect_visible(r) && b.rename.as_ref().is_none_or(|rn| &rn.path != path) {
                    continue;
                }
                let resp = ui.interact(r, ui.id().with(("file", path)), Sense::click_and_drag());
                let p = ui.painter().clone();
                let selected = b.sel.contains(path);
                let drop_here = cx.drop_ok(e) && resp.dnd_hover_payload::<DragFiles>().is_some();
                if drop_here {
                    p.rect_stroke(
                        r.shrink(1.0),
                        4.0,
                        Stroke::new(1.5, theme::accent()),
                        egui::StrokeKind::Inside,
                    );
                } else if selected {
                    p.rect_filled(r, 4.0, theme::accent().gamma_multiply(0.22));
                } else if resp.hovered() {
                    p.rect_filled(r, 4.0, theme::raised());
                }
                let x0 = r.left() + 4.0 + *depth as f32 * INDENT;
                let cy = r.center().y;
                let tint = if selected { theme::text() } else { theme::faint() };
                if e.dir {
                    chevron(&p, pos2(x0 + 5.0, cy), open.contains(path), tint);
                    folder_icon(&p, pos2(x0 + 20.0, cy), tint, 1.0);
                } else {
                    match pixelago_protocol::file_kind(path) {
                        Some(k @ ("audio" | "video")) => media_icon(&p, pos2(x0 + 20.0, cy), k, tint, 0.85),
                        kind => {
                            let icon = match (models, kind) {
                                (true, _) => crate::icons::Icon::Models,
                                (false, Some("image")) => crate::icons::Icon::Image,
                                _ => crate::icons::Icon::Workflows,
                            };
                            crate::icons::paint(&p, pos2(x0 + 20.0, cy), icon, tint, 15.0);
                        }
                    }
                }
                let nx = x0 + 32.0;
                let name_rect =
                    Rect::from_min_max(pos2(nx - 4.0, r.top() + 1.0), pos2(r.right() - 2.0, r.bottom() - 1.0));
                if b.rename.as_ref().is_none_or(|rn| &rn.path != path) {
                    let tab = self.tab_of(cx, e);
                    let room = r.right() - nx - if tab.is_some() { 18.0 } else { 6.0 };
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        shown(&cx.root, base_of(path), e.dir),
                        egui::FontId::proportional(12.5),
                        self.name_color(cx, e),
                    );
                    let small = egui::TextFormat::simple(egui::FontId::proportional(11.5), theme::faint());
                    if e.dir && cx.q.is_empty() {
                        let n = cx.entries.iter().filter(|f| !f.dir && within(&f.path, path)).count();
                        job.append(&format!("  {n}"), 0.0, small.clone());
                    }
                    if !cx.q.is_empty() && !parent_of(path).is_empty() {
                        job.append(&format!("  {}", parent_of(path)), 0.0, small);
                    }
                    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(10.0));
                    let g = p.layout_job(job);
                    let gw = g.size().x;
                    p.galley(pos2(nx, cy - g.size().y / 2.0), g, theme::text());
                    if let Some(id) = tab {
                        p.circle_filled(
                            pos2(nx + gw + 8.0, cy),
                            3.0,
                            if id == cx.here { theme::accent() } else { theme::muted() },
                        );
                    }
                }
                self.item(ui, cx, b, open, acts, e, &resp, name_rect, st);
            }
            // the room below the rows: a drop there goes to the top; a click there selects nothing
            let rest = ui.available_rect_before_wrap();
            let rest = Rect::from_min_size(rest.min, vec2(rest.width(), rest.height().max(ROW * 2.0)));
            let resp = ui.allocate_rect(rest, Sense::click());
            self.background(ui, cx, b, acts, &resp, "", st);
        });
        scroll.inner_rect
    }

    /// The grid: the path bar, then the folder's tiles (or the files found). Answers where it was drawn.
    #[allow(clippy::too_many_arguments)]
    fn grid_view(
        &mut self,
        ui: &mut egui::Ui,
        cx: &Cx,
        b: &mut Browser,
        open: &mut BTreeSet<String>,
        view: &FileView,
        acts: &mut Vec<Act>,
        list: &[(FileEntry, usize)],
        st: &mut Step,
    ) -> Rect {
        if cx.q.is_empty() {
            self.path_bar(ui, cx, b, acts);
        }
        let full = ui.available_rect_before_wrap();
        // (behind the tiles: a drop between them goes into the folder shown; a click there selects nothing)
        let bg = ui.interact(full, ui.id().with(("files bg", &cx.root)), Sense::click());
        let width = full.width() - 8.0;
        let tile = view.tile.clamp(64.0, 256.0);
        let cols = (((width + GAP) / (tile + GAP)).floor() as usize).max(1);
        let cell = ((width - GAP * (cols - 1) as f32) / cols as f32).floor();
        b.cols = cols;
        let row_h = cell + LABEL + GAP;
        let n_rows = list.len().div_ceil(cols);
        let mut need: Vec<String> = Vec::new();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show_rows(ui, row_h, n_rows, |ui, range| {
                    for row in range {
                        let (rr, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
                        for (k, (e, _)) in list.iter().skip(row * cols).take(cols).enumerate() {
                            let path = &e.path;
                            let r = Rect::from_min_size(
                                rr.min + vec2(k as f32 * (cell + GAP), 0.0),
                                vec2(cell, cell + LABEL),
                            );
                            let resp = ui.interact(r, ui.id().with(("tile", path)), Sense::click_and_drag());
                            let p = ui.painter().clone();
                            let selected = b.sel.contains(path);
                            let drop_here = cx.drop_ok(e) && e.dir && resp.dnd_hover_payload::<DragFiles>().is_some();
                            let pic = Rect::from_min_size(r.min, vec2(cell, cell));
                            p.rect_filled(
                                pic,
                                6.0,
                                if resp.hovered() {
                                    theme::raised()
                                } else {
                                    theme::field()
                                },
                            );
                            let tint = if selected { theme::text() } else { theme::faint() };
                            match pixelago_protocol::file_kind(path) {
                                _ if e.dir => folder_icon(&p, pic.center(), tint, (cell / 40.0).clamp(1.4, 3.5)),
                                Some(kind @ ("image" | "video")) => {
                                    match self.thumb(&cx.root, path, super::gallery::THUMB) {
                                        Some((tex, size)) => {
                                            let inner = pic.shrink(4.0);
                                            let s =
                                                (inner.width() / size[0] as f32).min(inner.height() / size[1] as f32);
                                            let ir = Rect::from_center_size(
                                                inner.center(),
                                                vec2(size[0] as f32, size[1] as f32) * s,
                                            );
                                            egui::Image::new((tex, ir.size())).corner_radius(3).paint_at(ui, ir);
                                            if kind == "video" {
                                                crate::icons::play_mark(&p, ir.center(), (cell / 9.0).clamp(7.0, 16.0));
                                            }
                                        }
                                        // (a video made elsewhere has no picture to show, and keeps this)
                                        None if kind == "video" => {
                                            need.push(path.clone());
                                            media_icon(&p, pic.center(), kind, tint, (cell / 48.0).clamp(1.0, 3.0));
                                        }
                                        None => {
                                            need.push(path.clone());
                                            crate::icons::paint(
                                                &p,
                                                pic.center(),
                                                crate::icons::Icon::Image,
                                                theme::hair_strong(),
                                                24.0,
                                            );
                                        }
                                    }
                                }
                                Some(_) => file_icon(&p, pic.center(), path, tint, (cell / 48.0).clamp(1.0, 3.0)),
                                None if cx.root == MODELS => crate::icons::paint(
                                    &p,
                                    pic.center(),
                                    crate::icons::Icon::Models,
                                    tint,
                                    (cell / 3.0).min(48.0),
                                ),
                                None => crate::icons::paint(
                                    &p,
                                    pic.center(),
                                    crate::icons::Icon::Workflows,
                                    tint,
                                    (cell / 3.0).min(48.0),
                                ),
                            }
                            if drop_here {
                                p.rect_stroke(pic, 6.0, Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
                            } else if selected {
                                p.rect_stroke(pic, 6.0, Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
                                p.rect_filled(pic, 6.0, theme::accent().gamma_multiply(0.12));
                            }
                            let name_rect =
                                Rect::from_min_max(pos2(r.left(), pic.bottom() + 2.0), pos2(r.right(), r.bottom()));
                            if b.rename.as_ref().is_none_or(|rn| &rn.path != path) {
                                let mut job = egui::text::LayoutJob::simple_singleline(
                                    shown(&cx.root, base_of(path), e.dir),
                                    egui::FontId::proportional(12.0),
                                    if selected {
                                        theme::text()
                                    } else {
                                        self.name_color(cx, e)
                                    },
                                );
                                if e.dir {
                                    let n = cx.entries.iter().filter(|f| !f.dir && within(&f.path, path)).count();
                                    job.append(
                                        &format!("  {n}"),
                                        0.0,
                                        egui::TextFormat::simple(egui::FontId::proportional(11.0), theme::faint()),
                                    );
                                }
                                job.wrap = egui::text::TextWrapping::truncate_at_width(cell - 4.0);
                                job.halign = egui::Align::Center;
                                let g = p.layout_job(job);
                                p.galley(
                                    pos2(name_rect.center().x, name_rect.center().y - g.size().y / 2.0),
                                    g,
                                    theme::text(),
                                );
                            }
                            self.item(ui, cx, b, open, acts, e, &resp, name_rect, st);
                        }
                    }
                });
        });
        // thumbnails for the tiles in view (each asked for once while it is here)
        for path in need {
            self.request_image(&cx.root, &path, super::gallery::THUMB);
        }
        let at = if cx.q.is_empty() { b.at.clone() } else { String::new() };
        self.background(ui, cx, b, acts, &bg, &at, st);
        full
    }

    /// The grid's path bar: the folder's name and each folder above it, a click going there (a drop there moves into
    /// it).
    fn path_bar(&mut self, ui: &mut egui::Ui, cx: &Cx, b: &mut Browser, acts: &mut Vec<Act>) {
        let mut parts = vec![(String::new(), root_label(&cx.root).to_string())];
        let mut at = String::new();
        for part in b.at.split('/').filter(|p| !p.is_empty()) {
            at = join(&at, part);
            parts.push((at.clone(), part.to_string()));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let last = parts.len() - 1;
            for (k, (path, label)) in parts.into_iter().enumerate() {
                if k > 0 {
                    ui.label(RichText::new("›").color(theme::faint()).size(12.0));
                }
                let color = if k == last { theme::text() } else { theme::muted() };
                let resp = ui.add(egui::Button::new(RichText::new(label).color(color).size(12.0)).frame(false));
                let ok = cx.drop_into(&path);
                if ok && resp.dnd_hover_payload::<DragFiles>().is_some() {
                    ui.painter().rect_stroke(
                        resp.rect.expand(1.0),
                        3.0,
                        Stroke::new(1.5, theme::accent()),
                        egui::StrokeKind::Inside,
                    );
                }
                if ok && let Some(d) = resp.dnd_release_payload::<DragFiles>() {
                    acts.push(cx.drop_act(&d, &path));
                }
                if resp.clicked() && k != last {
                    b.at = path;
                }
            }
        });
        ui.add_space(2.0);
    }

    /// Behind the rows or tiles: a drop goes into `at` (the folder shown); a click selects nothing; a right click
    /// offers a new folder, an upload and the trash.
    #[allow(clippy::too_many_arguments)]
    fn background(
        &mut self,
        ui: &mut egui::Ui,
        cx: &Cx,
        b: &mut Browser,
        acts: &mut Vec<Act>,
        resp: &egui::Response,
        at: &str,
        st: &mut Step,
    ) {
        let models = cx.root == MODELS;
        let ok = cx.drop_into(at) && !(models && at.is_empty());
        if ok && !cx.grid && resp.dnd_hover_payload::<DragFiles>().is_some() {
            ui.painter().rect_stroke(
                resp.rect.shrink(1.0),
                4.0,
                Stroke::new(1.5, theme::accent()),
                egui::StrokeKind::Inside,
            );
        }
        if ok && let Some(d) = resp.dnd_release_payload::<DragFiles>() {
            let act = cx.drop_act(&d, at);
            if !matches!(&act, Act::Move(p, _) if p.is_empty()) {
                acts.push(act);
            }
        }
        if resp.clicked() {
            st.clicked_any = true;
            b.sel.clear();
        }
        resp.context_menu(|ui| {
            if !(models && at.is_empty()) {
                ui.add_enabled_ui(cx.write, |ui| {
                    if ui
                        .button(if at.is_empty() { "New folder" } else { "New folder here" })
                        .clicked()
                    {
                        acts.push(Act::NewFolder(at.to_string()));
                        ui.close();
                    }
                    if (cx.root == INPUT || cx.put) && ui.button("Upload…").clicked() {
                        acts.push(Act::Upload(at.to_string()));
                        ui.close();
                    }
                });
            }
            if ui.button("Show the trash").clicked() {
                acts.push(Act::ShowTrash);
                ui.close();
            }
        });
    }

    /// The open tab of a workflow's file.
    fn tab_of(&self, cx: &Cx, e: &FileEntry) -> Option<u64> {
        if e.dir || cx.root != GRAPHS {
            return None;
        }
        graph_of(&e.path).and_then(|n| self.tab_named(n))
    }

    /// A name's colour: a workflow whose models are not all there in the error colour; a model no saved workflow
    /// names muted.
    fn name_color(&self, cx: &Cx, e: &FileEntry) -> Color32 {
        if e.dir {
            return theme::text();
        }
        match cx.root.as_str() {
            GRAPHS if graph_of(&e.path).is_some_and(|n| !self.absent_models(n).is_empty()) => theme::err_text(),
            MODELS
                if self
                    .files
                    .uses
                    .as_ref()
                    .is_some_and(|u| u.get(&e.path).is_none_or(|w| w.is_empty())) =>
            {
                theme::muted()
            }
            _ => theme::text(),
        }
    }

    /// A row's or tile's clicks, drag, drop, tooltip, menu and rename (its name in place, at `name_rect`).
    #[allow(clippy::too_many_arguments)]
    fn item(
        &mut self,
        ui: &mut egui::Ui,
        cx: &Cx,
        b: &mut Browser,
        open: &mut BTreeSet<String>,
        acts: &mut Vec<Act>,
        e: &FileEntry,
        resp: &egui::Response,
        name_rect: Rect,
        st: &mut Step,
    ) {
        let path = &e.path;
        let selected = b.sel.contains(path);
        let target = cx.target(e);
        if cx.drop_ok(e) && resp.dnd_hover_payload::<DragFiles>().is_some() && e.dir {
            st.hovered_folder = Some(path.clone());
        }
        if b.rename.as_ref().is_some_and(|rn| &rn.path == path) {
            Self::rename_field(ui, b, e, name_rect, acts);
        }
        // dragging: what is selected goes (this one joins it, or alone if it was not selected): into a folder (when
        // this connection may change files), into Inputs (an output), or onto the canvas
        if resp.drag_started() && !cx.fixed(path) {
            if !selected {
                b.sel = [path.clone()].into();
                b.anchor = Some(path.clone());
            }
            resp.dnd_set_drag_payload(DragFiles {
                root: cx.root.clone(),
                paths: tops(&b.sel),
            });
        }
        if cx.drop_ok(e)
            && let Some(d) = resp.dnd_release_payload::<DragFiles>()
        {
            acts.push(cx.drop_act(&d, &target));
        }
        let mods = ui.input(|i| i.modifiers);
        if resp.clicked() {
            st.clicked_any = true;
            if mods.command {
                if !b.sel.remove(path) {
                    b.sel.insert(path.clone());
                }
                b.anchor = Some(path.clone());
            } else if mods.shift
                && let Some(a) = b.anchor.clone()
            {
                let ka = b.order.iter().position(|p| *p == a);
                let kb = b.order.iter().position(|p| p == path);
                if let (Some(ka), Some(kb)) = (ka, kb) {
                    b.sel = b.order[ka.min(kb)..=ka.max(kb)].iter().cloned().collect();
                }
            } else {
                b.sel = [path.clone()].into();
                b.anchor = Some(path.clone());
                // a folder: in the list, a click opens or closes it (a double click's second click leaves it so); in
                // the grid, a double click goes into it. A file opens at a double click.
                if e.dir && cx.grid {
                    if resp.double_clicked() {
                        b.at = path.clone();
                        b.sel.clear();
                    }
                } else if e.dir && !resp.double_clicked() {
                    if !open.remove(path) {
                        open.insert(path.clone());
                    }
                } else if !e.dir
                    && resp.double_clicked()
                    && let Some(a) = cx.open_act(vec![path.clone()])
                {
                    acts.push(a);
                }
            }
        }
        if resp.secondary_clicked() {
            st.clicked_any = true;
            if !selected {
                b.sel = [path.clone()].into();
                b.anchor = Some(path.clone());
            }
        }
        let resp = match self.item_tip(cx, e) {
            Some(tip) if cx.dragging.is_none() && b.rename.is_none() => resp.clone().on_hover_text(tip),
            _ => resp.clone(),
        };
        self.item_menu(cx, b, acts, e, &resp);
    }

    /// A row's or tile's tooltip: what there is to know about it (none for a folder, or a workflow with nothing to
    /// say). How to use the browser is the help's to tell, not the tooltips'.
    fn item_tip(&self, cx: &Cx, e: &FileEntry) -> Option<String> {
        let path = &e.path;
        if e.dir {
            return None;
        }
        match cx.root.as_str() {
            MODELS => {
                let mut tip = match &e.family {
                    Some(f) => format!("{f} · {}", bytes(e.size)),
                    None => bytes(e.size),
                };
                if let Some(u) = &self.files.uses {
                    let used_by = u.get(path).cloned().unwrap_or_default();
                    tip.push_str(&match used_by.len() {
                        0 => "\nNo saved workflow uses it".to_string(),
                        n => format!(
                            "\nUsed by {}: {}",
                            crate::words::count(n, "saved workflow", "saved workflows"),
                            used_by.join(", ")
                        ),
                    });
                }
                Some(tip)
            }
            INPUT | OUTPUT => {
                let kind = pixelago_protocol::file_kind(path).unwrap_or("file");
                let size = self.gallery.sizes.get(&(cx.root.clone(), path.clone()));
                let size = size.map_or(String::new(), |s| format!(" · {}", crate::words::pixels(*s)));
                Some(format!(
                    "{path}\n{kind}{size} · {} · {}",
                    bytes(e.size),
                    super::queue::ago(e.modified, super::queue::unix_ms())
                ))
            }
            _ => {
                let absent = graph_of(path).map(|n| self.absent_models(n)).unwrap_or_default();
                (!absent.is_empty()).then(|| {
                    format!(
                        "{} not in the models folder: {}",
                        crate::words::plural(absent.len(), "Its model is", "Its models are"),
                        absent.join(", ")
                    )
                })
            }
        }
    }

    /// A row's or tile's right-click menu.
    fn item_menu(&mut self, cx: &Cx, b: &mut Browser, acts: &mut Vec<Act>, e: &FileEntry, resp: &egui::Response) {
        let path = &e.path;
        let any_fixed = b.sel.iter().any(|p| cx.fixed(p));
        let get = self.transfers_supported() && cx.root != MODELS;
        resp.context_menu(|ui| {
            let sel = tops(&b.sel);
            let one = (sel.len() == 1).then(|| sel[0].clone());
            let files: Vec<String> = b.sel.iter().filter(|p| !cx.is_dir(p)).cloned().collect();
            let pics: Vec<String> = files
                .iter()
                .filter(|p| pixelago_protocol::file_kind(p) == Some("image"))
                .cloned()
                .collect();
            let n = files.len();
            match cx.root.as_str() {
                GRAPHS if n > 0 => {
                    if ui.button(if n == 1 { "Open" } else { "Open all" }).clicked() {
                        acts.push(Act::Open(files.clone()));
                        ui.close();
                    }
                }
                MODELS if n > 0 => {
                    if ui
                        .button(if n == 1 {
                            "Add to the workflow"
                        } else {
                            "Add them to the workflow"
                        })
                        .clicked()
                    {
                        acts.push(Act::AddModels(files.clone()));
                        ui.close();
                    }
                }
                INPUT | OUTPUT => {
                    if let [p] = files.as_slice()
                        && pixelago_protocol::file_kind(p) == Some("video")
                        && ui.button("Play").clicked()
                    {
                        acts.push(Act::View(p.clone()));
                        ui.close();
                    }
                    if let [p] = files.as_slice()
                        && matches!(pixelago_protocol::file_kind(p), Some("audio" | "text"))
                        && self.connected
                        && ui.button("Open").clicked()
                    {
                        acts.push(Act::View(p.clone()));
                        ui.close();
                    }
                    if let [p] = pics.as_slice()
                        && ui.button("View").clicked()
                    {
                        acts.push(Act::View(p.clone()));
                        ui.close();
                    }
                    if let [p] = pics.as_slice()
                        && ui.button("Show in the Image tab").clicked()
                    {
                        acts.push(Act::Show(p.clone()));
                        ui.close();
                    }
                    if !pics.is_empty() {
                        let label = if pics.len() == 1 {
                            "Add to the workflow"
                        } else {
                            "Add them to the workflow"
                        };
                        let add = ui
                            .add_enabled_ui(cx.root == INPUT || cx.write, |ui| ui.button(label))
                            .inner;
                        if add.clicked() {
                            acts.push(if cx.root == INPUT {
                                Act::AddInputs(pics.clone())
                            } else {
                                Act::AddOutputs(pics.clone())
                            });
                            ui.close();
                        }
                    }
                    if cx.root == OUTPUT
                        && !sel.is_empty()
                        && ui.add_enabled(cx.write, egui::Button::new("Copy to Inputs")).clicked()
                    {
                        acts.push(Act::CopyIn(sel.clone(), String::new()));
                        ui.close();
                    }
                }
                _ => {}
            }
            if get && !sel.is_empty() && ui.button("Download…").clicked() {
                acts.push(Act::Download(sel.clone()));
                ui.close();
            }
            ui.add_enabled_ui(cx.write, |ui| {
                if let Some(p) = &one
                    && !any_fixed
                    && ui.button("Rename").clicked()
                {
                    b.rename = Some(Rename {
                        text: base_of(p).to_string(),
                        path: p.clone(),
                        focus: true,
                    });
                    ui.close();
                }
                // (a model is large: copied only by hand)
                if cx.root != MODELS && ui.button("Duplicate").clicked() {
                    acts.push(Act::Duplicate(sel.clone()));
                    ui.close();
                }
                let inside = if e.dir {
                    path.clone()
                } else {
                    parent_of(path).to_string()
                };
                if !(cx.root == MODELS && inside.is_empty())
                    && ui
                        .button(if inside.is_empty() {
                            "New folder"
                        } else {
                            "New folder here"
                        })
                        .clicked()
                {
                    acts.push(Act::NewFolder(inside));
                    ui.close();
                }
                if any_fixed {
                    return;
                }
                ui.menu_button("Move to", |ui| {
                    let mut dests = if cx.root == MODELS { vec![] } else { vec![String::new()] };
                    dests.extend(cx.entries.iter().filter(|e| e.dir).map(|e| e.path.clone()));
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for d in dests {
                            let ok = sel.iter().all(|s| !within(&d, s) && parent_of(s) != d);
                            let label = match d.as_str() {
                                "" => "The top".to_string(),
                                d => d.to_string(),
                            };
                            if ui.add_enabled(ok, egui::Button::new(label)).clicked() {
                                acts.push(Act::Move(sel.clone(), d));
                                ui.close();
                            }
                        }
                    });
                });
                ui.separator();
                let del = if cx.trash_on { "Move to the trash" } else { "Delete…" };
                if ui.button(del).clicked() {
                    acts.push(Act::Delete(sel.clone()));
                    ui.close();
                }
            });
        });
    }

    /// The name of `e`, being renamed in place at `field`.
    fn rename_field(ui: &mut egui::Ui, b: &mut Browser, e: &FileEntry, field: Rect, acts: &mut Vec<Act>) {
        let path = &e.path;
        let rn = b.rename.as_mut().unwrap();
        let id = ui.id().with(("rename", path));
        let out = ui
            .scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
                egui::TextEdit::singleline(&mut rn.text)
                    .id(id)
                    .desired_width(field.width())
                    .margin(egui::Margin::symmetric(4, 2))
                    .show(ui)
            })
            .inner;
        if rn.focus {
            rn.focus = false;
            out.response.request_focus();
            // the name chosen, not its extension
            let stem = match rn.text.rfind('.') {
                Some(k) if k > 0 && !e.dir => k,
                _ => rn.text.chars().count(),
            };
            let mut st = out.state;
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(stem),
            )));
            st.store(ui.ctx(), id);
        }
        let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if esc {
            b.rename = None;
        } else if out.response.lost_focus() || enter && out.response.has_focus() {
            let name = rn.text.trim().to_string();
            let from = rn.path.clone();
            b.rename = None;
            if !name.is_empty() && name != base_of(&from) {
                acts.push(Act::Rename(from, name));
            }
        }
    }

    /// The Undo line under the browser's header, while the last delete can be undone.
    fn undo_line(&mut self, ui: &mut egui::Ui) {
        let Some(u) = &self.files.undo else { return };
        let (text, ids) = (u.text.clone(), u.ids.clone());
        let tabs = u.tabs.clone();
        let mut undo = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(text).color(theme::text_body()).size(12.0));
            undo = ui.link(RichText::new("Undo").size(12.0)).clicked();
        });
        if undo {
            if let Some(c) = &mut self.conn {
                c.send(&ClientMsg::RestoreTrash { ids });
            }
            self.files.undo = None;
            self.set_status("Put back.", false);
            // the tabs that lost their file take it back (unless another file has its place now: it is put back
            // beside, under another name)
            let taken: BTreeSet<String> = self
                .files
                .graphs
                .entries
                .iter()
                .flatten()
                .filter_map(|e| graph_of(&e.path).map(str::to_string))
                .collect();
            for (id, name, saved) in tabs {
                if let Some(k) = self.tab_index(id)
                    && self.tabs[k].doc.name.is_none()
                    && !taken.contains(&name)
                {
                    let t = &mut self.tabs[k];
                    let dirty = t.graph != saved;
                    t.doc.adopt(name, saved, dirty);
                }
            }
            self.wfs.touch();
        }
    }

    fn file_act(&mut self, root: &str, a: Act) {
        let send = |app: &mut App, m: ClientMsg| app.conn.as_mut().map(|c| c.send(&m));
        match a {
            Act::Open(paths) => {
                for p in paths {
                    let Some(name) = graph_of(&p).map(str::to_string) else {
                        continue;
                    };
                    match self.tab_named(&name) {
                        Some(id) => self.activate(id),
                        None => {
                            send(self, ClientMsg::LoadGraph { name });
                        }
                    }
                }
            }
            Act::Move(paths, _) if paths.is_empty() => {}
            Act::Rename(path, mut name) => {
                // (a file's extension stays when the name is typed without it)
                let dir = self
                    .browser(root)
                    .entries
                    .iter()
                    .flatten()
                    .any(|e| e.path == path && e.dir);
                let ext = match root {
                    GRAPHS => ".json".to_string(),
                    MODELS => ".safetensors".to_string(),
                    // (a picture, a sound or a video keeps its extension unless another of a kind is typed)
                    _ => match base_of(&path).rsplit_once('.') {
                        Some((_, x)) if pixelago_protocol::file_kind(&name).is_none() => format!(".{x}"),
                        _ => String::new(),
                    },
                };
                if !dir && !name.to_lowercase().ends_with(&ext.to_lowercase()) {
                    name.push_str(&ext);
                }
                if name != base_of(&path) {
                    self.ask_or_move(root, Act::Rename(path, name));
                }
            }
            a @ Act::Move(..) => self.ask_or_move(root, a),
            Act::AddModels(paths) => {
                for p in paths {
                    self.add_model(&p, None);
                }
            }
            Act::NewFolder(inside) => {
                let entries = self.browser_mut(root).entries.clone().unwrap_or_default();
                let path = join(&inside, &free_folder(&entries, &inside));
                if let Some(id) = send(
                    self,
                    ClientMsg::NewFolder {
                        root: root.into(),
                        path,
                    },
                ) {
                    self.files.making.insert(id);
                }
            }
            Act::Duplicate(paths) => {
                for path in paths {
                    send(
                        self,
                        ClientMsg::DuplicateFile {
                            root: root.into(),
                            path,
                        },
                    );
                }
            }
            Act::Delete(paths) if paths.is_empty() => {}
            Act::Delete(paths) => {
                if self.files.settings.is_none_or(|s| s.trash) {
                    self.delete_files(root, paths);
                } else {
                    self.files.confirm = Some((root.into(), paths));
                }
            }
            Act::ShowTrash => self.files.trash_open = true,
            Act::AddInputs(paths) => {
                for p in paths {
                    self.add_input(&p, None, None);
                }
            }
            Act::AddOutputs(paths) => {
                let spot = self.tab().canvas.center();
                self.copy_in(paths, String::new(), |tab| CopyFor::Canvas { tab, on: None, spot });
            }
            Act::CopyIn(paths, to) => self.copy_in(paths, to, |_| CopyFor::Inputs),
            Act::View(path) => self.view_file(root, &path),
            Act::Show(path) => match pixelago_protocol::file_kind(&path) {
                Some("image") => self.open_image(root, &path),
                Some(_) => self.view_file(root, &path),
                None => {}
            },
            // (asked for by `file_browser`, which has the context a dialog needs)
            Act::Upload(_) | Act::Download(_) | Act::Fetch(_) => {}
        }
    }

    /// Copies outputs into the folder `to` of the input folder; once there, each goes where `then` says (given the
    /// tab shown).
    fn copy_in(&mut self, paths: Vec<String>, to: String, then: impl Fn(u64) -> CopyFor) {
        if paths.is_empty() {
            return;
        }
        let here = self.here();
        if let Some(c) = &mut self.conn {
            let id = c.send(&ClientMsg::CopyFiles {
                from_root: OUTPUT.into(),
                paths,
                root: INPUT.into(),
                to,
            });
            self.files.copying.insert(id, then(here));
        }
    }

    /// Outputs copied into the input folder: selected in Inputs, or loaded where they were dropped.
    pub(super) fn on_copied(&mut self, copies: Vec<[String; 2]>, re: Option<u64>) {
        let Some(why) = re.and_then(|r| self.files.copying.remove(&r)) else {
            return;
        };
        let n = copies.len();
        match why {
            CopyFor::Inputs => {
                let b = &mut self.files.input;
                b.sel = copies.iter().map(|[_, to]| to.clone()).collect();
                b.anchor = copies.first().map(|[_, to]| to.clone());
                let what = match copies.as_slice() {
                    [[_, to]] => base_of(to).to_string(),
                    _ => items(n),
                };
                self.set_status(&format!("Copied {what} into Inputs."), false);
            }
            CopyFor::Canvas { tab, on, spot } => {
                let pics: Vec<String> = copies
                    .into_iter()
                    .map(|[_, to]| to)
                    .filter(|p| pixelago_protocol::file_kind(p) == Some("image"))
                    .collect();
                if self.tab_index(tab).is_none() {
                    return;
                }
                self.lend(tab, |a| {
                    for (k, p) in pics.iter().enumerate() {
                        // (the first takes the node it was dropped on; the rest go beside)
                        a.add_input(
                            p,
                            if k == 0 { on } else { None },
                            Some(spot + vec2(0.0, 40.0) * k as f32),
                        );
                    }
                });
            }
        }
    }

    /// Files chosen on this machine, uploaded into the folder `to` of `root` (the input or models folder): in pieces
    /// where the engine takes them (protocol 17), else (inputs) whole.
    fn pick_uploads(&mut self, _ctx: &egui::Context, root: &str, to: String) {
        let exts: Vec<&str> = if root == MODELS {
            vec!["safetensors"]
        } else {
            pixelago_protocol::IMAGE_EXTENSIONS
                .iter()
                .chain(pixelago_protocol::AUDIO_EXTENSIONS.iter())
                .chain(pixelago_protocol::VIDEO_EXTENSIONS.iter())
                .copied()
                .collect()
        };
        let pieces = self.transfers_supported();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (title, kinds) = if root == MODELS {
                ("Upload models to the engine", "Models")
            } else {
                ("Upload to the engine's inputs", "Images, sounds and videos")
            };
            let Some(paths) = rfd::FileDialog::new()
                .set_title(title)
                .add_filter(kinds, &exts)
                .pick_files()
            else {
                return;
            };
            if pieces {
                self.upload_paths(root, &to, paths);
                return;
            }
            for path in paths {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                match std::fs::read(&path) {
                    Ok(bytes) => self.upload_input(&name, bytes, &to),
                    Err(e) => self.set_status(&format!("Cannot read {}: {e}", path.display()), true),
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let accept: Vec<String> = exts.iter().map(|e| format!(".{e}")).collect();
            self.files.pick_upload = Some((root.to_string(), to));
            self.files.pick_image = None;
            if pieces {
                crate::webfile::pick_blobs(_ctx, &accept.join(","));
            } else {
                crate::webfile::pick(_ctx, &accept.join(","));
            }
        }
    }

    /// Uploads a file into the folder `to` of the input folder, under its own name.
    pub(super) fn upload_input(&mut self, name: &str, bytes: Vec<u8>, to: &str) {
        if pixelago_protocol::file_kind(name).is_none() {
            self.set_status(&format!("{name} is not an image, a sound or a video."), true);
            return;
        }
        if bytes.len() as u64 > MAX_UPLOAD {
            self.set_status(&format!("{name} is larger than an upload may be (64 MB)."), true);
            return;
        }
        if let Some(c) = &mut self.conn {
            let id = c.upload(name, bytes, Some(to.to_string()));
            self.files.uploading.insert(id);
            self.set_status(&format!("Uploading {name}…"), false);
        }
    }

    /// An upload into the input folder has come (answers false for another upload's).
    pub(super) fn on_input_uploaded(&mut self, file: &str, re: Option<u64>) -> bool {
        if !re.is_some_and(|r| self.files.uploading.remove(&r)) {
            return false;
        }
        let b = &mut self.files.input;
        if self.files.uploading.is_empty() {
            b.sel.clear();
        }
        b.sel.insert(file.to_string());
        b.anchor = Some(file.to_string());
        self.set_status(&format!("Uploaded {}.", base_of(file)), false);
        true
    }

    /// Files from this machine dropped on Inputs (shown, and may change files) go into its folder: answers those
    /// it took.
    pub(super) fn drop_on_inputs(&mut self, at: Option<Pos2>) -> bool {
        self.drop_on(INPUT, at)
    }

    /// Files from this machine dropped on the browser of `root` (shown, and may change files).
    pub(super) fn drop_on(&mut self, root: &str, at: Option<Pos2>) -> bool {
        let b = self.browser_mut(root);
        let on = at.is_some_and(|p| b.area.is_some_and(|r| r.contains(p)));
        on && self.files.write == Some(true) && self.files_supported()
    }

    /// The folder files dropped on Inputs go into: the grid's, else the top.
    pub(super) fn inputs_folder(&self) -> String {
        self.drop_folder(INPUT)
    }

    /// The folder files dropped on the browser of `root` go into: the grid's, else the top.
    pub(super) fn drop_folder(&self, root: &str) -> String {
        let b = match root {
            MODELS => &self.files.models,
            _ => &self.files.input,
        };
        if self.file_view(root).grid {
            b.at.clone()
        } else {
            String::new()
        }
    }

    /// A picture of the input or output folder at full size, shown in the Image tab when it comes.
    pub(super) fn open_image(&mut self, folder: &str, name: &str) {
        self.gallery.wanted = Some((folder.into(), name.to_string()));
        self.request_full_image(folder, name);
        self.set_status(&format!("Opening {}…", base_of(name)), false);
    }

    /// A move or rename: of models that saved workflows name, asked first whether those follow; else sent.
    fn ask_or_move(&mut self, root: &str, a: Act) {
        let paths = match &a {
            Act::Move(p, _) => p.clone(),
            Act::Rename(p, _) => vec![p.clone()],
            _ => return,
        };
        let workflows = if root == MODELS {
            self.workflows_naming(&paths)
        } else {
            vec![]
        };
        if workflows.is_empty() {
            self.send_move(root, a, false);
        } else {
            self.files.ask_move = Some(AskMove { act: a, workflows });
        }
    }

    /// Sends a move or rename (`rewrite`: the saved workflows naming the models follow them).
    fn send_move(&mut self, root: &str, a: Act, rewrite: bool) {
        let m = match a {
            Act::Move(paths, to) => ClientMsg::MoveFiles {
                root: root.into(),
                paths,
                to,
                rewrite,
            },
            Act::Rename(path, name) => ClientMsg::RenameFile {
                root: root.into(),
                path,
                name,
                rewrite,
            },
            _ => return,
        };
        if let Some(c) = &mut self.conn {
            c.send(&m);
        }
    }

    /// Adds the loader of the model `path` (a path in the models folder) to the workflow, its file set: at `at` (a
    /// screen point on the canvas), or where the user is looking; dropped on a loader of its folder, that loader takes
    /// it instead.
    pub(super) fn add_model(&mut self, path: &str, at: Option<Pos2>) {
        let folder = path.split('/').next().unwrap_or_default().to_string();
        let on = at.and_then(|p| self.tab().canvas.node_at(p, &self.tab().graph, &self.cat));
        let spot = at.map(|p| self.tab().canvas.to_canvas(p));
        self.put_file(&folder, path, on, spot, None);
    }

    /// Adds Load image (Load audio for a sound, Load video for a video) for the input `path` (a path in the input folder), its file set: the
    /// node `on` takes it if it loads that kind, else a new one goes at `spot` (canvas points; None: where the user is looking).
    pub(super) fn add_input(&mut self, path: &str, on: Option<u32>, spot: Option<Pos2>) {
        // (a video, for its sound: only where it is dropped on a node that takes one; else for itself)
        let hears = |id: u32| self.tab().graph.node(id).is_some_and(|n| n.kind == "LoadAudio");
        let sound = pixelago_protocol::is_sound_file(path)
            && (pixelago_protocol::file_kind(path) == Some("audio") || on.is_some_and(hears));
        if sound && self.cat.contains_key("LoadAudio") {
            self.shared.want_files.insert(pixelago_protocol::SOUNDS.into());
            self.put_file(pixelago_protocol::SOUNDS, path, on, spot, Some("LoadAudio"));
            return;
        }
        if pixelago_protocol::is_video_file(path) && self.cat.contains_key("LoadVideo") {
            self.shared.want_files.insert(pixelago_protocol::VIDEOS.into());
            self.put_file(pixelago_protocol::VIDEOS, path, on, spot, Some("LoadVideo"));
            return;
        }
        if pixelago_protocol::file_kind(path) != Some("image") {
            let kind = pixelago_protocol::file_kind(path).unwrap_or("file");
            self.set_status(&format!("No node of this engine loads this kind of {kind} yet."), true);
            return;
        }
        self.put_file(INPUT, path, on, spot, Some("LoadImage"));
    }

    /// Gives the file `value` (listed from the folder `folder`) to the node `on` if it has an input listing from that
    /// folder, else to a new loader of it (`prefer` first) at `spot` (canvas points; None: where the user is looking).
    fn put_file(&mut self, folder: &str, value: &str, on: Option<u32>, spot: Option<Pos2>, prefer: Option<&str>) {
        let path = value;
        // the loader: the palette's type with a file input listed from this folder ("file" first)
        let input_of = |t: &pixelago_protocol::NodeTypeSpec| {
            let mut ins: Vec<&pixelago_protocol::InputSpec> = t
                .inputs
                .iter()
                .filter(|i| i.ui.folder.as_deref() == Some(folder))
                .collect();
            ins.sort_by_key(|i| i.name != "file");
            ins.first().map(|i| i.name.clone())
        };
        let on = on.and_then(|id| {
            let kind = &self.tab().graph.node(id)?.kind;
            let t = self.engine_catalog.iter().find(|t| &t.name == kind)?;
            Some((id, input_of(t)?))
        });
        let (id, input) = match on {
            Some(x) => x,
            None => {
                let Some((kind, input)) = self
                    .catalog
                    .iter()
                    .filter(|t| Some(t.name.as_str()) == prefer)
                    .chain(
                        self.catalog
                            .iter()
                            .filter(|t| t.kind.as_deref() == Some("loader") || t.inputs.len() == 1),
                    )
                    .chain(self.catalog.iter())
                    .find_map(|t| Some((t.name.clone(), input_of(t)?)))
                else {
                    self.set_status(&format!("No node of this engine loads from {folder}."), true);
                    return;
                };
                let spot = spot.unwrap_or(self.tab().canvas.center());
                let spot = self.free_spot(spot, &kind);
                let id = self.tabs[self.cur].graph.add(&kind, spot, &self.cat);
                (id, input)
            }
        };
        if let Some(n) = self.tabs[self.cur].graph.node_mut(id) {
            n.lits.insert(input, pixelago_protocol::Input::Text(path.to_string()));
        }
        self.tab_mut().canvas.selected.clear();
        self.tab_mut().canvas.selected.insert(id);
        self.sync_json();
        self.live_again();
        self.set_status(&format!("Loads {}.", base_of(path)), false);
    }

    /// What was dragged from a browser and let go over the canvas: workflows open in their own tabs, models and
    /// inputs are added (or given to the loader they are dropped on), outputs are copied into the inputs and added.
    pub(super) fn files_dropped_on_canvas(&mut self, ctx: &egui::Context) {
        let Some(d) = egui::DragAndDrop::payload::<DragFiles>(ctx) else {
            return;
        };
        let canvas = self.tab().canvas.last_rect();
        let at = ctx.input(|i| (i.pointer.any_released()).then(|| i.pointer.interact_pos()).flatten());
        let Some(at) = at.filter(|p| canvas.contains(*p)) else {
            return;
        };
        egui::DragAndDrop::clear_payload(ctx);
        match d.root.as_str() {
            GRAPHS => self.file_act(GRAPHS, Act::Open(d.paths.clone())),
            MODELS => {
                let files: Vec<String> = d
                    .paths
                    .iter()
                    .filter(|p| p.to_lowercase().ends_with(".safetensors"))
                    .cloned()
                    .collect();
                for p in files {
                    self.add_model(&p, Some(at));
                }
            }
            INPUT | OUTPUT => {
                // (pictures; a folder dragged gives none)
                let pics: Vec<String> = d
                    .paths
                    .iter()
                    .filter(|p| pixelago_protocol::file_kind(p) == Some("image"))
                    .cloned()
                    .collect();
                let on = self.tab().canvas.node_at(at, &self.tab().graph, &self.cat);
                let spot = self.tab().canvas.to_canvas(at);
                if pics.is_empty() {
                    self.set_status("Only images can be loaded onto the canvas yet.", true);
                } else if d.root == INPUT {
                    for (k, p) in pics.iter().enumerate() {
                        self.add_input(
                            p,
                            if k == 0 { on } else { None },
                            Some(spot + vec2(0.0, 40.0) * k as f32),
                        );
                    }
                } else if self.files.write != Some(true) {
                    self.set_status(
                        "An output is copied into the inputs to be loaded, and this connection may not change files.",
                        true,
                    );
                } else {
                    self.copy_in(pics, String::new(), |tab| CopyFor::Canvas { tab, on, spot });
                }
            }
            _ => {}
        }
    }

    fn delete_files(&mut self, root: &str, paths: Vec<String>) {
        if let Some(c) = &mut self.conn {
            let id = c.send(&ClientMsg::DeleteFiles {
                root: root.into(),
                paths,
            });
            self.files.deleting.insert(id);
        }
    }

    /// The trash window, and the questions before deleting for good.
    pub(super) fn file_manager_windows(&mut self, ctx: &egui::Context) {
        if let Some(ask) = &self.files.ask_move {
            let (mut update, mut only, mut cancel) = (false, false, false);
            let n = ask.workflows.len();
            let title = if n == 1 {
                "Update the workflow that uses it?".to_string()
            } else {
                format!("Update the {n} workflows that use it?")
            };
            let shown: Vec<&str> = ask.workflows.iter().take(8).map(String::as_str).collect();
            let more = n.saturating_sub(shown.len());
            egui::Window::new(title)
                .id(egui::Id::new("ask model move"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    ui.set_max_width(380.0);
                    ui.label(
                        RichText::new("Saved workflows name this model by where it is. Updated, they name it where it goes; moved only, they will not find it.")
                            .color(theme::text_body()),
                    );
                    ui.add_space(6.0);
                    for w in &shown {
                        ui.label(RichText::new(format!("• {w}")).color(theme::text()).size(12.5));
                    }
                    if more > 0 {
                        ui.label(RichText::new(format!("and {more} more")).color(theme::faint()).size(12.0));
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        update = ui.add(theme::primary("Update")).clicked();
                        only = ui.add(theme::ghost("Move only")).clicked();
                        cancel = ui.add(theme::ghost("Cancel")).clicked();
                    });
                });
            if update || only {
                let ask = self.files.ask_move.take().unwrap();
                self.send_move(MODELS, ask.act, update);
            } else if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.files.ask_move = None;
            }
        }
        if let Some((root, paths)) = self.files.confirm.clone() {
            let (mut yes, mut no) = (false, false);
            let what = if paths.len() == 1 {
                format!("“{}”", shown(&root, base_of(&paths[0]), false))
            } else {
                items(paths.len())
            };
            egui::Window::new("Delete for good?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{what} will be deleted at once, not moved to the trash. This cannot be undone."
                        ))
                        .color(theme::text_body()),
                    );
                    ui.label(
                        RichText::new("Preferences, Files chooses between the trash and deleting at once.")
                            .color(theme::faint())
                            .size(11.5),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        yes = ui.add(theme::danger("Delete")).clicked();
                        no = ui.add(theme::ghost("Cancel")).clicked();
                    });
                });
            if yes {
                self.delete_files(&root, paths);
            }
            if yes || no || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.files.confirm = None;
            }
        }
        if let Some(ids) = self.files.purge.clone() {
            let (mut yes, mut no) = (false, false);
            let what = if ids.is_empty() {
                format!("Everything in the trash ({})", items(self.files.trash.len()))
            } else if ids.len() == 1 {
                let p = self
                    .files
                    .trash
                    .iter()
                    .find(|t| t.id == ids[0])
                    .map(|t| shown(&t.root, base_of(&t.path), t.dir));
                format!("“{}”", p.unwrap_or_default())
            } else {
                items(ids.len())
            };
            egui::Window::new("Delete for good?")
                .id(egui::Id::new("purge trash"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!("{what} will be deleted. This cannot be undone."))
                            .color(theme::text_body()),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        yes = ui.add(theme::danger("Delete")).clicked();
                        no = ui.add(theme::ghost("Cancel")).clicked();
                    });
                });
            if yes && let Some(c) = &mut self.conn {
                c.send(&ClientMsg::EmptyTrash { ids });
            }
            if yes || no || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.files.purge = None;
            }
        }
        if !self.files.trash_open {
            return;
        }
        let mut open = true;
        let write = self.files.write == Some(true);
        let now = super::queue::unix_ms();
        let (mut restore, mut purge) = (None, None);
        let shown = egui::Window::new("Trash")
            .open(&mut open)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .default_size(vec2(460.0, 360.0))
            .show(ctx, |ui| {
                let keep = self.files.settings.map_or(0, |s| s.keep_days);
                let said = match (self.files.settings.is_none_or(|s| s.trash), keep) {
                    (false, _) => "Deleting skips the trash now (Preferences, Files).".to_string(),
                    (true, 0) => "Things stay here until the trash is emptied.".to_string(),
                    (true, d) => format!("Things here are deleted for good after {d} days."),
                };
                ui.label(RichText::new(said).color(theme::faint()).size(11.5));
                ui.add_space(4.0);
                if self.files.trash.is_empty() {
                    ui.label(RichText::new("The trash is empty.").color(theme::faint()));
                }
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for t in &self.files.trash {
                        ui.horizontal(|ui| {
                            let r = ui.available_rect_before_wrap();
                            ui.allocate_ui_with_layout(
                                vec2(r.width(), 30.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add_enabled_ui(write, |ui| {
                                        if ui
                                            .add(theme::ghost("Delete"))
                                            .on_hover_text("Delete it for good")
                                            .clicked()
                                        {
                                            purge = Some(vec![t.id.clone()]);
                                        }
                                        if ui
                                            .add(theme::ghost("Restore"))
                                            .on_hover_text("Put it back where it was")
                                            .clicked()
                                        {
                                            restore = Some(vec![t.id.clone()]);
                                        }
                                    });
                                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                        let name = shown(&t.root, base_of(&t.path), t.dir);
                                        ui.add(
                                            egui::Label::new(RichText::new(name).color(theme::text()).size(12.5))
                                                .truncate(),
                                        );
                                        let from = if parent_of(&t.path).is_empty() {
                                            t.root.clone()
                                        } else {
                                            format!("{}/{}", t.root, parent_of(&t.path))
                                        };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{from} · {} · {}",
                                                    super::queue::ago(t.trashed, now),
                                                    bytes(t.size)
                                                ))
                                                .color(theme::faint())
                                                .size(11.0),
                                            )
                                            .truncate(),
                                        );
                                    });
                                },
                            );
                        });
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(write && !self.files.trash.is_empty(), theme::danger("Empty the trash"))
                        .clicked()
                    {
                        purge = Some(vec![]);
                    }
                    if ui
                        .add_enabled(write && !self.files.trash.is_empty(), theme::ghost("Restore all"))
                        .clicked()
                    {
                        restore = Some(self.files.trash.iter().map(|t| t.id.clone()).collect());
                    }
                });
            });
        crate::theme::close_hover(ctx, &shown);
        if let Some(ids) = restore
            && let Some(c) = &mut self.conn
        {
            c.send(&ClientMsg::RestoreTrash { ids });
        }
        if purge.is_some() {
            self.files.purge = purge;
        }
        self.files.trash_open = open;
    }

    /// Sends the file settings chosen in Preferences.
    pub(super) fn set_file_settings(&mut self, settings: FileSettings) {
        self.files.settings = Some(settings);
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::SetFileSettings { settings });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(path: &str, dir: bool) -> FileEntry {
        FileEntry {
            path: path.into(),
            dir,
            ..Default::default()
        }
    }

    /// (protocol 19) An engine on another machine: nothing is watched until it takes the token; refused, the status
    /// says where the token goes (or that the one kept was not taken); taken, the app watches what it does.
    #[test]
    fn an_engine_on_another_machine_is_watched_once_it_takes_the_token() {
        use super::super::{Test, shell::Shell};
        let mut a = App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://192.0.2.1:8190".into(),
            Test::default(),
        );
        a.protocol = pixelago_protocol::Feature::TokenForAll.since();
        a.on_access(false, false);
        assert!(!a.subscribed);
        assert!(
            a.tab().error && a.tab().status.contains("needs its access token"),
            "{}",
            a.tab().status
        );
        a.shell.settings.tokens.insert(a.url.clone(), "wrong".into());
        a.on_access(false, false);
        assert!(
            !a.subscribed && a.tab().status.contains("refused this access token"),
            "{}",
            a.tab().status
        );
        a.on_access(true, false);
        assert!(a.subscribed && !a.tab().error, "{}", a.tab().status);
        // this machine: watched at once, with no word about a token
        let mut b = App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:8190".into(),
            Test::default(),
        );
        b.protocol = a.protocol;
        let before = b.tab().status.clone();
        b.on_access(true, true);
        assert!(b.subscribed && b.tab().status == before);
    }

    /// Models moved, the workflows with them: an open tab follows where it names a model and nowhere else, as the
    /// engine changed its file, so the tab has nothing unsaved.
    #[test]
    fn only_model_fields_of_open_tabs_follow_a_move() {
        use super::super::{Test, shell::Shell};
        use crate::editor::EGraph;
        use pixelago_protocol::{InputKind, InputSpec, NodeTypeSpec};
        let field = |name: &str, folder: Option<&str>| {
            let mut i = InputSpec {
                name: name.into(),
                kind: InputKind::Text,
                ui: Default::default(),
            };
            i.ui.folder = folder.map(String::from);
            i
        };
        let t = |name: &str, inputs: Vec<InputSpec>| NodeTypeSpec {
            name: name.into(),
            inputs,
            outputs: vec![],
            output: false,
            title: None,
            category: None,
            help: None,
            kind: None,
            volatile: false,
            resolves: None,
            family: None,
        };
        let mut a = App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:8190".into(),
            Test::default(),
        );
        a.cat = crate::editor::catalog_map(&[
            t("Lora", vec![field("lora", Some("loras"))]),
            t("LoadImage", vec![field("image", Some("input"))]),
            t("EncodeText", vec![field("prompt", None)]),
            t("SaveImage", vec![field("filename_prefix", None)]),
        ]);
        // the workflow with its models in `dir`; what names no model stays in loras/old
        let file = |dir: &str| {
            let m = format!("loras/{dir}/m.safetensors");
            let old = "loras/old/m.safetensors";
            serde_json::json!({
                "nodes": [
                    {"id": 1, "type": "Lora", "inputs": {"lora": m}},
                    {"id": 2, "type": "EncodeText", "inputs": {"prompt": old}},
                    {"id": 3, "type": "SaveImage", "inputs": {"filename_prefix": "loras/old/x"}},
                    {"id": 4, "type": "Lora", "inputs": {"lora": "{{ mine }}"}},
                    {"id": 5, "type": "some-plugin/Blend",
                        "inputs": {"first": m, "second": "loras/old/x", "third": format!("like\n{old}")}},
                    {"id": 6, "type": "LoadImage", "inputs": {"image": "loras/old/x.png"}}
                ],
                "editor": {
                    "nodes": {"1": {"sockets": ["lora"]}, "3": {"sockets": ["filename_prefix"]}},
                    "values": {
                        "20": {"kind": "\u{0}value:Lora\u{2}lora", "value": m},
                        "21": {"kind": "\u{0}value:SaveImage\u{2}filename_prefix", "value": m},
                        "22": {"kind": "\u{0}value:Lora\u{2}lora", "value": "loras/old/x"}
                    },
                    "value_wires": [[21, 1, "lora"], [22, 3, "filename_prefix"]],
                    "vars": [
                        {"name": "mine", "kind": "list", "value": format!("{m}\nloras/other.safetensors")},
                        {"name": "style", "value": old}
                    ]
                }
            })
        };
        let open = |a: &App, dir: &str| EGraph::from_file(&file(dir), &a.cat).unwrap();
        let (before, after) = (open(&a, "old"), open(&a, "new"));
        assert_eq!(before.wires.len(), 2, "the value nodes are wired");
        a.tabs[0].graph = before.clone();
        a.tabs[0].doc.name = Some("fox".into());
        a.tabs[0].doc.saved = before;
        a.on_moved(
            MODELS.into(),
            vec![["loras/old".into(), "loras/new".into()]],
            Some(vec!["fox".into()]),
            None,
        );
        assert_eq!(a.tabs[0].graph, after);
        assert_eq!(a.tabs[0].doc.saved, after);
        assert!(!a.tabs[0].doc.unsaved_changes());
    }

    #[test]
    fn tabs_follow_moved_files_and_folders() {
        assert_eq!(
            follow("fox", "fox.json", "animals/fox.json"),
            Some("animals/fox".into())
        );
        assert_eq!(
            follow("animals/fox", "animals", "pets/animals"),
            Some("pets/animals/fox".into())
        );
        assert_eq!(follow("animalsfox", "animals", "x"), None);
        assert_eq!(follow("fox", "foxes.json", "x.json"), None);
    }

    #[test]
    fn the_tree_shows_open_folders_first_and_search_finds_files() {
        let es = vec![
            e("b", true),
            e("b/x.json", false),
            e("fox copy.json", false),
            e("fox.json", false),
            e("A", true),
        ];
        let open: BTreeSet<String> = ["b".to_string()].into();
        let r: Vec<_> = rows(&es, &open, "", &[], FileSort::Name)
            .into_iter()
            .map(|(e, d)| (e.path.as_str(), d))
            .collect();
        assert_eq!(
            r,
            [
                ("A", 0),
                ("b", 0),
                ("b/x.json", 1),
                ("fox.json", 0),
                ("fox copy.json", 0)
            ]
        );
        // (a file in a closed folder too)
        let r: Vec<_> = rows(&es, &BTreeSet::new(), "x", &[], FileSort::Name)
            .into_iter()
            .map(|(e, _)| e.path.as_str())
            .collect();
        assert_eq!(r, ["b/x.json", "fox copy.json", "fox.json"]);
        // model folders in the order a pipeline uses them
        let es = [
            e("model_patches", true),
            e("loras", true),
            e("latent_upscale_models", true),
            e("vae", true),
            e("diffusion_models", true),
            e("text_encoders", true),
        ];
        let r: Vec<_> = rows(&es, &BTreeSet::new(), "", &MODEL_FOLDERS, FileSort::Name)
            .into_iter()
            .map(|(e, _)| e.path.as_str())
            .collect();
        assert_eq!(r, MODEL_FOLDERS);
    }

    #[test]
    fn the_grid_shows_one_folder_in_the_order_chosen() {
        let f = |path: &str, size: u64, modified: u64| FileEntry {
            path: path.into(),
            size,
            modified,
            ..Default::default()
        };
        let es = vec![
            f("a.png", 30, 1),
            f("b.png", 10, 3),
            f("c.png", 20, 2),
            e("z", true),
            f("z/d.png", 99, 9),
        ];
        let paths = |v: Vec<&FileEntry>| v.into_iter().map(|e| e.path.clone()).collect::<Vec<_>>();
        // folders first, then files: by name, newest first, largest first
        assert_eq!(
            paths(tiles(&es, "", "", &[], FileSort::Name)),
            ["z", "a.png", "b.png", "c.png"]
        );
        assert_eq!(
            paths(tiles(&es, "", "", &[], FileSort::Newest)),
            ["z", "b.png", "c.png", "a.png"]
        );
        assert_eq!(
            paths(tiles(&es, "", "", &[], FileSort::Size)),
            ["z", "a.png", "c.png", "b.png"]
        );
        // a folder's own; searching finds files anywhere
        assert_eq!(paths(tiles(&es, "z", "", &[], FileSort::Name)), ["z/d.png"]);
        assert_eq!(paths(tiles(&es, "", "d", &[], FileSort::Name)), ["z/d.png"]);
    }

    #[test]
    fn a_drop_moves_within_a_folder_and_copies_outputs_into_inputs() {
        let cx = |root: &str, from: &str, paths: &[&str]| Cx {
            root: root.into(),
            write: true,
            trash_on: true,
            entries: vec![],
            dragging: Some(DragFiles {
                root: from.into(),
                paths: paths.iter().map(|p| p.to_string()).collect(),
            }),
            here: 0,
            q: String::new(),
            grid: true,
            put: true,
        };
        let c = cx(INPUT, INPUT, &["a/x.png", "y.png"]);
        assert!(c.drop_into("b"));
        assert!(!c.drop_into("a/x.png/z"), "not into itself");
        assert!(c.drop_into("a"), "y.png goes; x.png is there already");
        match c.drop_act(c.dragging.as_ref().unwrap(), "a") {
            Act::Move(p, to) => assert_eq!((p, to.as_str()), (vec!["y.png".to_string()], "a")),
            _ => panic!("a move"),
        }
        let c = cx(INPUT, OUTPUT, &["a/x.png"]);
        assert!(c.drop_into("a"), "a copy goes anywhere");
        assert!(matches!(c.drop_act(c.dragging.as_ref().unwrap(), ""), Act::CopyIn(..)));
        // nothing goes to the models folder's top
        assert!(!cx(MODELS, MODELS, &["vae/a.safetensors"]).drop_into(""));
    }

    #[test]
    fn new_folders_get_free_names_and_nested_paths_go_once() {
        let es = vec![e("New folder", true), e("New folder 2", true)];
        assert_eq!(free_folder(&es, ""), "New folder 3");
        assert_eq!(free_folder(&es, "New folder"), "New folder");
        let sel: BTreeSet<String> = ["a".into(), "a/b.json".into(), "c.json".into()].into();
        assert_eq!(tops(&sel), ["a", "c.json"]);
    }
}
