//! The app: connect to an engine, build a graph from the palette on the node canvas (or edit it as JSON), run it,
//! follow the job on the nodes (progress, the sampler's preview, problems at their node and input), see the image.
//! Dropping a picture (PNG, JPEG, WebP, TIFF, QOI, GIF, BMP, TGA or PNM) on the window uploads it to the engine for a Load image node; dropping a .json opens
//! it. Graph files, undo and the clipboard are in `doc`, the gallery in `gallery`. A 200-node test graph and a
//! benchmark measure the canvas.

mod agent;
mod ask;
mod bars;
mod console;
mod console_text;
mod doc;
mod fetches;
mod files;
mod find;
mod fullscreen;
mod gallery;
mod gpu;
mod left_sidebar;
mod link;
mod live;
mod mask;
mod menus;
mod messages;
mod models;
mod monitor;
mod player;
mod prefs;
mod problems;
mod properties;
mod queue;
#[cfg(not(target_arch = "wasm32"))]
mod reporting;
mod resolve;
mod right_sidebar;
mod run_errors;
mod run_modes;
mod selbar;
#[cfg(not(target_arch = "wasm32"))]
mod setup;
mod shell;
mod stats;
mod tab;
mod templates;
mod text_editor;
mod transfers;
#[cfg(not(target_arch = "wasm32"))]
mod updates;
mod variables;
mod viewer;
mod window;
mod workflows;

use std::collections::{BTreeSet, HashMap};

use egui::{TextureOptions, vec2};
use pixelago_protocol::{ClientMsg, NodeTypeSpec, ServerMsg};

use crate::canvas::{self, Picture};
use crate::conn::{Conn, Incoming};
use crate::editor::{Catalog, EGraph};
use crate::theme;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Node,
    Image,
    Queue,
    Gallery,
    Json,
}

impl Tab {
    const ALL: [Tab; 5] = [Tab::Node, Tab::Image, Tab::Queue, Tab::Gallery, Tab::Json];

    /// Its name in the settings.
    fn key(self) -> &'static str {
        match self {
            Tab::Node => "properties",
            Tab::Image => "image",
            Tab::Queue => "queue",
            Tab::Gallery => "gallery",
            Tab::Json => "json",
        }
    }

    fn from_key(k: &str) -> Tab {
        Tab::ALL.into_iter().find(|t| t.key() == k).unwrap_or(Tab::Node)
    }

    /// Its name on the rail and in View's menu.
    fn label(self) -> &'static str {
        match self {
            Tab::Node => "Properties",
            Tab::Image => "Image",
            Tab::Queue => "Queue",
            Tab::Gallery => "Outputs",
            Tab::Json => "JSON",
        }
    }
}

/// The canvas benchmark: pans the view for a number of frames, recording each frame's CPU time and interval.
struct Bench {
    frames: u32,
    cpu: Vec<f32>,
    dt: Vec<f32>,
}

pub struct App {
    url: String,
    conn: Option<Conn>,
    connected: bool,
    engine: String,
    catalog: Vec<NodeTypeSpec>,
    /// the catalog in the engine's order (a node's type is its position in it, for the graph check)
    engine_catalog: Vec<NodeTypeSpec>,
    /// the graph check while editing
    live: live::Live,
    cat: Catalog,
    /// the open workflows, in the strip's order: each one's graph, view, undo, marks of runs and so on
    tabs: Vec<tab::TabState>,
    /// the tab `tab()` is: the one shown, or while a job's message is applied, that job's (see `lend`)
    cur: usize,
    /// what every tab's canvas shares: the engine's files and ports, the canvas preferences
    shared: canvas::Shared,
    /// the right sidebar's shown tab
    right_tab: Tab,
    /// the queue, the history, this window's jobs (protocol 5)
    runs: queue::Runs,
    /// the palette's search text
    palette_query: String,
    /// the engine's protocol number (shown beside its address; an engine the app uses has every feature the app asks
    /// of one: version.rs)
    protocol: u32,
    /// what the app watches on the engine has been asked for (`subscribe`: at once, or, from another machine, once
    /// the engine has taken the access token)
    subscribed: bool,
    gallery: gallery::Gallery,
    /// folders asked for since connecting
    asked: BTreeSet<String>,
    /// uploads waiting for the engine's name: by the number of the message that sent each, the tab and the node to
    /// set
    uploads: HashMap<u64, (u64, u32)>,
    /// Paint mask: the picture it waits for (tab, Load image node, file), and the editor once open
    mask_wanted: Option<(u64, u32, String)>,
    mask_editor: Option<mask::MaskEditor>,
    /// the image viewer, while it is open
    viewer: Option<viewer::Viewer>,
    /// the large text editor, while one is open
    text_editor: Option<text_editor::TextEditor>,
    /// the graphics card's errors, lived through (`gpu`)
    gpu: gpu::Gpu,
    /// files dropped on the window, and where (`crate::drag`)
    drops: crate::drag::Drops,
    bench: Option<Bench>,
    bench_result: String,
    /// test switches (native, from the environment): PIXELAGO_AUTORUN runs the graph once connected; PIXELAGO_SAVE
    /// names a file for the received PNG and PIXELAGO_SCREENSHOT one for a screenshot of the window, then it closes;
    /// PIXELAGO_BENCH loads the 200-node test graph, benchmarks the canvas, prints the result and closes
    test: Test,
    /// settings, a local engine, file dialogs
    shell: shell::Shell,
    /// model files a run waits on (the window that fetches them)
    needs: Vec<models::Need>,
    /// what the engine and the app said (the console), and the card saying what failed
    console: console::Console,
    /// the canvas filling the screen, and the window or page with it (not kept)
    full: fullscreen::Fullscreen,
    failure: Option<console::Failure>,
    /// a report of the failure being looked over or sent (native)
    #[cfg(not(target_arch = "wasm32"))]
    report: Option<reporting::Draft>,
    /// random numbers for seeds (xorshift)
    rng: u64,
    /// the open workflows (tabs)
    wfs: workflows::Workflows,
    /// the recent frames, for the stats box
    stats: stats::Stats,
    /// the engine machine's load as last told (protocol 7)
    system: Option<pixelago_protocol::SystemStats>,
    /// the left sidebar's search fields
    left: left_sidebar::LeftSidebar,
    /// the Templates tab
    tpl: templates::Templates,
    /// the assistant's conversation
    agent: agent::Agent,
    /// what the nodes' families were last worked out from (`resolve_nodes`)
    resolving: Option<(u64, u64, usize, u64)>,
    /// the windows the menus open
    menus: menus::Menus,
    /// the panels go back to their stored widths this frame (Preferences, Reset panel widths)
    reset_panels: bool,
    /// the Preferences window's search
    prefs_query: String,
    /// the variables library the engine keeps (protocol 15): the global variables and the environments
    lib: crate::editor::vars::Library,
    /// when the library was last changed here and not yet saved to the engine
    lib_dirty: Option<f64>,
    /// the engine's files: the browsers, the trash, what this connection may do (protocol 16)
    files: files::Files,
    /// large files put on and got from the engine (protocol 17)
    transfers: crate::transfers::Transfers,
}

#[derive(Default)]
struct Test {
    autorun: bool,
    save: Option<String>,
    screenshot: Option<String>,
    bench: bool,
    /// frames left before the screenshot (the image is shown first)
    shoot_in: Option<u32>,
    /// take the screenshot at this sampler step instead of after the job
    shot_at_step: Option<u32>,
    /// a graph file to open instead of the first preset
    open: Option<String>,
    /// a node to select (and show in Properties)
    select: Option<u32>,
    /// a zoom to set once the graph is fitted, about the selected node (or the view's middle)
    zoom: Option<f32>,
    /// PIXELAGO_SETTINGS: open Settings
    settings: bool,
    /// PIXELAGO_COMPARE: print the check's problems, then submit the graph and print the engine's (a valid graph is
    /// not run), then close
    compare: bool,
    /// PIXELAGO_MARKS: run, then change Save image's prefix, print the nodes marked cached once the check answers,
    /// run again and print the nodes the engine reused, then close. The stage: 1 first run, 2 edited, 3 marked (run
    /// next), 4 second run asked, 5 accepted
    marks: u8,
    /// a screenshot without a run has been planned
    shot_planned: bool,
    /// PIXELAGO_AGENT_EVAL: run the assistant's test set (agent::eval), write the report, then close
    #[cfg(not(target_arch = "wasm32"))]
    eval: Option<agent::eval::Eval>,
    /// PIXELAGO_TEST_GPU_FAIL: make a texture fail on the first frame (`App::test_gpu_fail`)
    #[cfg(not(target_arch = "wasm32"))]
    gpu_fail: bool,
}

impl Test {
    /// A test switch is on: the stored workflows are neither read nor written.
    fn any(&self) -> bool {
        self.autorun
            || self.save.is_some()
            || self.screenshot.is_some()
            || self.bench
            || self.open.is_some()
            || self.compare
            || self.marks > 0
            || self.settings
            || self.evaluating()
    }

    /// The assistant's test set is running (PIXELAGO_AGENT_EVAL; native only).
    fn evaluating(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.eval.is_some();
        #[cfg(target_arch = "wasm32")]
        false
    }

    fn from_env() -> Test {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Test {
                autorun: std::env::var("PIXELAGO_AUTORUN").is_ok() || std::env::var("PIXELAGO_MARKS").is_ok(),
                marks: std::env::var("PIXELAGO_MARKS").is_ok() as u8,
                save: std::env::var("PIXELAGO_SAVE").ok(),
                screenshot: std::env::var("PIXELAGO_SCREENSHOT").ok(),
                bench: std::env::var("PIXELAGO_BENCH").is_ok(),
                shoot_in: None,
                shot_at_step: std::env::var("PIXELAGO_SHOT_AT_STEP").ok().and_then(|v| v.parse().ok()),
                open: std::env::var("PIXELAGO_OPEN").ok(),
                select: std::env::var("PIXELAGO_SELECT").ok().and_then(|v| v.parse().ok()),
                zoom: std::env::var("PIXELAGO_ZOOM").ok().and_then(|v| v.parse().ok()),
                settings: std::env::var("PIXELAGO_SETTINGS").is_ok(),
                compare: std::env::var("PIXELAGO_COMPARE").is_ok(),
                shot_planned: false,
                eval: agent::eval::Eval::from_env(),
                gpu_fail: std::env::var("PIXELAGO_TEST_GPU_FAIL").is_ok(),
            }
        }
        // in the browser: `?bench` in the page's address
        #[cfg(target_arch = "wasm32")]
        Test {
            bench: web_sys::window()
                .and_then(|w| w.location().search().ok())
                .is_some_and(|q| q.contains("bench")),
            ..Test::default()
        }
    }
}

/// A start for the seeds' random numbers: the clock.
fn entropy() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    #[cfg(target_arch = "wasm32")]
    let t = web_sys::window()
        .and_then(|w| w.performance())
        .map_or(1.0, |p| (p.time_origin() + p.now()) * 1000.0) as u64;
    // (never zero: xorshift stays at zero)
    (t ^ 0x9e37_79b9_7f4a_7c15).max(1)
}

impl App {
    /// `url`: the engine to connect to; None takes the address in Settings.
    pub fn new(cc: &eframe::CreationContext<'_>, url: Option<String>) -> App {
        crate::theme::apply(&cc.egui_ctx);
        #[allow(unused_mut)]
        let mut shell = shell::Shell::new();
        let url = url.unwrap_or_else(|| shell.settings.engine_url.clone());
        // the browser always talks to the engine that served the page: Settings shows that address
        #[cfg(target_arch = "wasm32")]
        {
            shell.settings.engine_url = url.clone();
        }
        let mut app = App::with(shell, url, Test::from_env());
        // (the graphics card's errors, as running out of its memory, are lived through rather than closing the app)
        gpu::install(cc, app.gpu_errors());
        app.apply_settings(&cc.egui_ctx);
        // (on X11, the part of the window a resize uncovers shows the panel's colour until the app draws it)
        #[cfg(target_os = "linux")]
        window::x11_background(cc, theme::panel());
        app.connect(&cc.egui_ctx);
        app
    }

    /// The app's state before a window or an engine: one empty tab, not connected (`new`; tests build it alone).
    fn with(shell: shell::Shell, url: String, test: Test) -> App {
        let mut app = App {
            url,
            conn: None,
            connected: false,
            engine: String::new(),
            catalog: Vec::new(),
            engine_catalog: Vec::new(),
            live: Default::default(),
            cat: Catalog::new(),
            tabs: vec![tab::TabState::new(1)],
            cur: 0,
            shared: Default::default(),
            right_tab: Tab::Node,
            runs: queue::Runs {
                batch: 1,
                ..Default::default()
            },
            palette_query: String::new(),
            protocol: 0,
            subscribed: false,
            gallery: Default::default(),
            asked: BTreeSet::new(),
            uploads: HashMap::new(),
            mask_wanted: None,
            mask_editor: None,
            viewer: None,
            text_editor: None,
            gpu: Default::default(),
            drops: Default::default(),
            bench: None,
            bench_result: String::new(),
            test,
            needs: Vec::new(),
            console: Default::default(),
            full: Default::default(),
            failure: None,
            #[cfg(not(target_arch = "wasm32"))]
            report: None,
            shell,
            rng: entropy(),
            wfs: workflows::Workflows::new(),
            stats: Default::default(),
            system: None,
            left: Default::default(),
            tpl: Default::default(),
            agent: Default::default(),
            resolving: None,
            menus: Default::default(),
            reset_panels: false,
            prefs_query: String::new(),
            lib: Default::default(),
            lib_dirty: None,
            files: Default::default(),
            transfers: Default::default(),
        };
        app.right_tab = Tab::from_key(&app.shell.settings.right_tab);
        app.tabs[0].status = "Not connected.".into();
        app.shared.prefs = canvas::Prefs::of(&app.shell.settings);
        app
    }

    fn connect(&mut self, ctx: &egui::Context) {
        let ctx2 = ctx.clone();
        match Conn::open(&self.url, move || ctx2.request_repaint()) {
            Ok(c) => {
                self.conn = Some(c);
                self.shell.quiet = 0.0;
                self.asked.clear();
                self.shared.files.clear();
                self.gallery = Default::default();
                // (getting a dropped connection back: that is what the status says already)
                if self.shell.again.is_none() {
                    self.set_status("Connecting…", false);
                }
            }
            Err(e) => {
                self.set_status(&format!("Cannot connect: {e}"), true);
                self.on_connect_failed(ctx.input(|i| i.time));
            }
        }
    }

    fn set_status(&mut self, s: &str, error: bool) {
        let t = self.tab_mut();
        t.status = s.to_string();
        t.error = error;
        // (an error stays in the console after the status moves on)
        if error {
            self.note(s, true);
        }
    }

    /// Tells the engine this app's memory settings: when to unload its models (seconds; 0 never), and whether to
    /// release text encoders after encoding.
    pub(crate) fn send_memory_settings(&mut self) {
        let s = &self.shell.settings;
        let m = ClientMsg::MemorySettings {
            idle_unload: s.unload_minutes.saturating_mul(60),
            release_text_encoders: s.release_text_encoders,
        };
        if let Some(c) = &mut self.conn {
            c.send(&m);
        }
    }

    /// Lets the engine go, however the connection ends (Engine > Disconnect, another address, the engine stopped or
    /// too old, the connection closed or never made): what waited on its answers is forgotten with it, as no answer
    /// will come: the jobs this window had queued or running, saves not yet answered (and tabs waiting on one to
    /// close), and uploads on their way.
    pub(crate) fn disconnect(&mut self) {
        self.conn = None;
        self.connected = false;
        self.system = None;
        self.forget_jobs();
        self.agent_forget();
        self.wfs.forget_saves();
        // (an image on its way did not get there: its node shows it no more)
        for (tab, node) in std::mem::take(&mut self.uploads).into_values() {
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab) {
                t.canvas.pictures.remove(&node);
            }
        }
        self.files = Default::default();
        self.subscribed = false;
        self.transfers.on_closed();
    }

    /// Asks the engine to unload its models now (Engine > Free memory); its answer goes to the status bar.
    fn free_memory(&mut self) {
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::FreeMemory);
            self.set_status("Freeing memory…", false);
        }
    }

    /// Whether this app started the engine it uses (native), and so reads the engine's log file.
    fn reads_engine_log(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.shell.local.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// Adds an app note to the console, after what the engine has logged so far (the engine logs a job's end before
    /// it says so to the app, so its last lines come first).
    fn note(&mut self, s: &str, error: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.shell.local.is_some() {
            self.console
                .read_engine_now(&crate::settings::dir().join("engine.log"), 0.0);
        }
        self.console.push(console::From::App, s, error);
    }

    /// The shown graph with its nodes bottom to top, as they are drawn (`Canvas::stacked`): as it is saved, exported
    /// or kept as a template, so it stacks as it was left when opened again.
    fn stacked(&self) -> crate::editor::EGraph {
        self.tab().canvas.stacked(&self.tab().graph)
    }

    fn sync_json(&mut self) {
        let t = &mut self.tabs[self.cur];
        t.graph_text = serde_json::to_string_pretty(&t.graph.to_file(&self.cat)).unwrap_or_default();
        t.json_dirty = false;
    }

    fn load_json(&mut self, json: &str) {
        // the file form: a layout, if it has one, is kept
        match serde_json::from_str::<serde_json::Value>(json)
            .map_err(|e| e.to_string())
            .and_then(|v| EGraph::from_file(&v, &self.cat))
        {
            Ok(g) => self.set_graph(g, true),
            Err(e) => self.set_status(&format!("Invalid Pixelago workflow: {e}"), true),
        }
    }

    /// Where a new node of `kind` goes: `at`, or the first place right of it (then in rows below) that no node covers.
    fn free_spot(&self, at: egui::Pos2, kind: &str) -> egui::Pos2 {
        use crate::editor::{NODE_W, node_height, picture_room};
        let h = node_height(self.cat.get(kind)) + picture_room(self.cat.get(kind));
        let covered = |p: egui::Pos2| {
            let r = egui::Rect::from_min_size(p, vec2(NODE_W, h)).expand(10.0);
            self.tab()
                .graph
                .nodes
                .iter()
                .any(|n| r.intersects(egui::Rect::from_min_size(n.pos, self.tab().canvas.size(n, &self.cat))))
        };
        for row in 0..20 {
            for col in 0..4 {
                let p = at + vec2(col as f32 * (NODE_W + 40.0), row as f32 * 60.0);
                if !covered(p) {
                    return p;
                }
            }
        }
        at
    }

    /// Where a value node for a field goes: 60 px left of its node, its socket level with the field's, or as far below
    /// that as it takes to cover no other node.
    fn value_spot(&self, id: u32, name: &str) -> egui::Pos2 {
        use crate::editor::{HEADER_H, NODE_W, TOP_PAD, VALUE_H};
        let t = self.tab();
        let Some(n) = t.graph.node(id) else {
            return egui::Pos2::ZERO;
        };
        let spec = n.spec(&self.cat);
        let lay = t.canvas.lay(n, spec);
        // (the field's row, or its socket's if it is shown as one)
        let place = spec.and_then(|s| s.inputs.iter().position(|i| i.name == name));
        let value = |k: usize| lay.values.iter().find(|v| v.0 == k).map(|v| v.1 + VALUE_H / 2.0);
        let socket = |k: usize| lay.wires.iter().find(|w| w.0 == k).map(|w| w.1);
        let first = HEADER_H + TOP_PAD + VALUE_H / 2.0;
        let row = place.and_then(|k| value(k).or_else(|| socket(k))).unwrap_or(first);
        let mut at = n.pos + vec2(-NODE_W - 60.0, (row - first).round());
        // (a head, its output's row and its field's)
        let size = vec2(NODE_W, HEADER_H + TOP_PAD + 2.0 * VALUE_H + 8.0);
        let others: Vec<egui::Rect> = t
            .graph
            .nodes
            .iter()
            .map(|n| egui::Rect::from_min_size(n.pos, t.canvas.size(n, &self.cat)))
            .collect();
        while others
            .iter()
            .any(|o| egui::Rect::from_min_size(at, size).expand(10.0).intersects(*o))
        {
            at.y += 10.0;
        }
        at
    }

    /// Shows an RGBA picture on a node (and keeps its texture). `full`: the size of the image it is, said under it
    /// (none for a preview).
    fn picture(&mut self, ctx: &egui::Context, node: u32, size: [usize; 2], rgba: &[u8], full: Option<[u32; 2]>) {
        let img = texture_image(ctx, size, rgba);
        let tab = self.tab_mut();
        match tab.textures.get_mut(&node) {
            Some(t) => t.set(img, TextureOptions::LINEAR),
            None => {
                let t = ctx.load_texture(format!("node {node}"), img, TextureOptions::LINEAR);
                tab.textures.insert(node, t);
            }
        }
        let tex = tab.textures[&node].id();
        tab.canvas.pictures.insert(
            node,
            Picture {
                tex,
                size: vec2(size[0] as f32, size[1] as f32),
                full,
                video: None,
            },
        );
    }

    /// Asks the engine for the folders' file lists the widgets need (each once a connection, unless `again`).
    fn ask_files(&mut self, again: bool) {
        let want: Vec<String> = std::mem::take(&mut self.shared.want_files).into_iter().collect();
        let Some(c) = &mut self.conn else { return };
        if !self.connected {
            return;
        }
        for f in want {
            if again || self.asked.insert(f.clone()) {
                c.send(&ClientMsg::ListFiles { folder: f });
            }
        }
    }

    /// Files dropped on the window: each picture is uploaded for the Load image node it was dropped on, else the
    /// selected one, else a new one (where it was dropped is `crate::drag`'s); dropped on Inputs, each is kept in the
    /// input folder under its own name.
    fn dropped(&mut self, ctx: &egui::Context) {
        let Some((files, pointer)) = self.drops.ready(ctx) else {
            return;
        };
        self.drops.took.clear();
        // (dropped on Inputs: uploaded into its folder under their own names)
        let inputs = self.drop_on_inputs(pointer).then(|| self.inputs_folder());
        // (natively, where the engine takes files in pieces: put a piece at a time, never read whole; on Models, models)
        #[cfg(not(target_arch = "wasm32"))]
        if self.transfers_supported() {
            let to = match &inputs {
                Some(to) => Some((files::INPUT, to.clone())),
                None if self.drop_on(files::MODELS, pointer) => Some((files::MODELS, self.drop_folder(files::MODELS))),
                None => None,
            };
            let paths: Vec<std::path::PathBuf> = files.iter().filter_map(|f| f.path.clone()).collect();
            if let Some((root, to)) = to
                && paths.len() == files.len()
            {
                self.upload_paths(root, &to, paths);
                return;
            }
        }
        for f in files {
            #[allow(unused_mut)]
            let mut bytes = f.bytes.as_ref().map(|b| b.to_vec());
            #[cfg(not(target_arch = "wasm32"))]
            if bytes.is_none() {
                bytes = f.path.as_ref().and_then(|p| std::fs::read(p).ok());
            }
            let name = if f.name.is_empty() {
                f.path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            } else {
                f.name.clone()
            };
            let Some(bytes) = bytes else {
                self.set_status(&format!("Cannot read the dropped file {name}."), true);
                continue;
            };
            match &inputs {
                Some(to) => self.upload_input(&name, bytes, to),
                None => self.open_file(ctx, &name, bytes, pointer),
            }
        }
    }

    /// A file dropped on the window or chosen in an Open dialog: a .json opens as the graph; a picture Pixelago
    /// or a video saved (dropped anywhere but on a Load image node) opens the graph that made it; any other picture is uploaded for a Load
    /// image node.
    fn open_file(&mut self, ctx: &egui::Context, name: &str, bytes: Vec<u8>, pointer: Option<egui::Pos2>) {
        {
            if name.to_lowercase().ends_with(".json") {
                let stem = name.trim_end_matches(".json").trim_end_matches(".JSON").to_string();
                // (read first: a file that is no workflow opens no tab)
                let read = serde_json::from_slice::<serde_json::Value>(&bytes)
                    .map_err(|e| e.to_string())
                    .map(|v| (EGraph::from_file(&v, &self.cat).err(), v));
                match read {
                    Err(e) => self.cannot_open(Some(&stem), &e, None),
                    Ok((Some(e), v)) => self.cannot_open(Some(&stem), &e, Some(&v)),
                    Ok((None, v)) => {
                        self.open_tab();
                        self.open_value(Some(stem), &v);
                        // a dropped file is not in the engine's folder yet: Save puts it there
                        self.tab_mut().doc.saved = EGraph::default();
                        self.opened_now();
                    }
                }
                return;
            }
            let kind = pixelago_protocol::file_kind(name);
            // (not one that an earlier file of this drop made here)
            let on = pointer
                .and_then(|p| self.tab().canvas.node_at(p, &self.tab().graph, &self.cat))
                .filter(|id| !self.drops.took.contains(&(self.here(), *id, true)))
                .and_then(|id| self.loads((self.here(), id)));
            // a video dropped on a Load audio node is there for its sound, and on a Load video node for itself; else one
            // Pixelago saved opens the graph that made it, and another is for a new Load video node
            if kind == Some("video") && on != Some("audio") {
                let made = (on != Some("video"))
                    .then(|| crate::picture::video_graph(&bytes))
                    .flatten();
                if let Some(v) = made {
                    self.open_made(name, &v, " (drop it on a Load video node to use the video)");
                } else if pixelago_protocol::is_video_file(name) {
                    self.upload_file(ctx, name, bytes, "LoadVideo", None, pointer);
                } else {
                    self.set_status(&format!("{name}: Load video reads MP4 and MOV files."), true);
                }
                return;
            }
            if kind == Some("audio")
                && on != Some("audio")
                && let Some(v) = crate::picture::sound_graph(&bytes)
            {
                self.open_made(name, &v, " (drop it on a Load audio node to use the sound)");
                return;
            }
            if matches!(kind, Some("audio" | "video")) {
                match pixelago_protocol::is_sound_file(name) {
                    true => self.upload_file(ctx, name, bytes, "LoadAudio", None, pointer),
                    false => self.set_status(
                        &format!("{name}: Load audio reads WAV, MP3, FLAC, Ogg Vorbis, M4A, MP4 and MOV files."),
                        true,
                    ),
                }
                return;
            }
            let Some(img) = crate::picture::decode(&bytes) else {
                self.set_status(
                    &format!("{name} is not a {}, or a workflow (.json).", crate::picture::KINDS),
                    true,
                );
                return;
            };
            // an image Pixelago saved, dropped anywhere but on a Load image node, opens the graph that made it
            if on != Some("image")
                && let Some(v) = crate::picture::graph(&bytes)
            {
                self.open_made(name, &v, " (drop it on a Load image node to use the image)");
                return;
            }
            self.upload_file(ctx, name, bytes, "LoadImage", Some(img), pointer);
        }
    }

    /// Opens the workflow found inside the file `name` in a tab of its own; `more`: said after that.
    fn open_made(&mut self, name: &str, graph: &serde_json::Value, more: &str) {
        self.open_tab();
        self.open_value(None, graph);
        self.tab_mut().doc.saved = EGraph::default();
        self.opened_now();
        self.set_status(&format!("Opened the workflow that made {name}{more}."), false);
    }

    /// Uploads a file for the node of type `kind` (one that loads such files) under `pointer`, else the selected one,
    /// else a new one. `img`: the picture, where it is one.
    #[allow(clippy::too_many_arguments)]
    fn upload_file(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        bytes: Vec<u8>,
        kind: &str,
        img: Option<image::DynamicImage>,
        pointer: Option<egui::Pos2>,
    ) {
        {
            let is_load = |g: &EGraph, id: u32| g.node(id).is_some_and(|n| n.kind == kind);
            let has_one = |id: u32| self.drops.took.iter().any(|t| (t.0, t.1) == (self.here(), id));
            // Where the drop's place is known, the Load image node under it takes the picture, and a drop elsewhere
            // makes a new one; where it isn't, a selected Load image node takes it.
            let target = match pointer {
                Some(p) => self
                    .tab()
                    .canvas
                    .node_at(p, &self.tab().graph, &self.cat)
                    .filter(|id| is_load(&self.tab().graph, *id) && !has_one(*id)),
                None => self
                    .tab()
                    .canvas
                    .selected
                    .iter()
                    .copied()
                    .find(|id| is_load(&self.tab().graph, *id) && !has_one(*id)),
            };
            let node = match target {
                Some(id) => id,
                None => {
                    if !self.cat.contains_key(kind) {
                        let what = crate::editor::loads(kind).unwrap_or("file");
                        self.set_status(&format!("This engine has no Load {what} node."), true);
                        return;
                    }
                    let at = self.free_spot(
                        pointer
                            .map(|p| self.tab().canvas.to_canvas(p))
                            .unwrap_or(self.tab().canvas.center()),
                        kind,
                    );
                    let id = self.tabs[self.cur].graph.add(kind, at, &self.cat);
                    self.tab_mut().canvas.selected.clear();
                    self.tab_mut().canvas.selected.insert(id);
                    id
                }
            };
            self.drops.took.push((self.here(), node, target.is_none()));
            // (it may have gone where it covers nothing, out of sight)
            if target.is_none() {
                let tab = &mut self.tabs[self.cur];
                tab.canvas.reveal(&tab.graph, &self.cat, node);
            }
            let rgba = img.map(|i| i.to_rgba8());
            let shown = rgba
                .as_ref()
                .map(|p| ([p.width() as usize, p.height() as usize], p.as_raw().as_slice()));
            self.upload_to(ctx, self.here(), node, name, bytes, shown);
        }
    }

    /// Uploads `bytes` (a file named `name`; a picture's size and RGBA in `shown`) for the Load image or Load audio node
    /// `node` of tab `tab`, which shows a picture at once and names the file when the engine has stored it. Not connected, the node keeps what
    /// it has: it would seem to hold an image it does not.
    fn upload_to(
        &mut self,
        ctx: &egui::Context,
        tab: u64,
        node: u32,
        name: &str,
        bytes: Vec<u8>,
        shown: Option<([usize; 2], &[u8])>,
    ) {
        let large = bytes.len() as u64 > files::MAX_UPLOAD;
        // (under its own name; one that no file there can have, or from who may not change files, is named by its content)
        let own = self.files.write == Some(true)
            && pixelago_protocol::file_kind(name).is_some()
            && pixelago_protocol::plain_name(name)
            && !name.starts_with('.')
            && !name.contains('/')
            && name.chars().count() <= 100;
        let beside = pixelago_protocol::supports(self.protocol, pixelago_protocol::Feature::PutBeside);
        if large && self.connected {
            if own && beside {
                self.put_for((tab, node), name, bytes);
                if let Some((size, rgba)) = shown.filter(|_| tab == self.here()) {
                    self.picture(ctx, node, size, rgba, Some([size[0] as u32, size[1] as u32]));
                }
            } else if own {
                self.set_status(
                    &format!("This engine takes no file over 64 MB for a node: update it to use {name}."),
                    true,
                );
            } else {
                self.set_status(&format!("{name} was not uploaded: files over 64 MB need the right to change files, and a name of at most 100 characters."), true);
            }
            return;
        }
        match &mut self.conn {
            Some(c) if self.connected => {
                let sent = c.upload(name, bytes, own.then(String::new));
                self.uploads.insert(sent, (tab, node));
                self.set_status(&format!("Uploading {name}…"), false);
                if let Some((size, rgba)) = shown.filter(|_| tab == self.here()) {
                    self.picture(ctx, node, size, rgba, Some([size[0] as u32, size[1] as u32]));
                }
            }
            _ => self.set_status(
                &format!("{name} was not uploaded: the engine is not connected. Connect, then choose it again."),
                true,
            ),
        }
        self.sync_json();
    }

    /// The engine's messages. A job's go to the tab that ran it, shown or not.
    fn handle(&mut self, ctx: &egui::Context, now: f64) {
        let Some(conn) = &mut self.conn else { return };
        let incoming = conn.poll();
        for inc in incoming {
            let (job, ends) = match &inc {
                Incoming::Msg(m, _) => (m.job(), m.ends_job()),
                Incoming::Image { .. } | Incoming::Preview { .. } => (self.runs.current, false),
                _ => (None, false),
            };
            let stop = match inc {
                // (the assistant's model's job: the assistant's, not a tab's)
                Incoming::Msg(m, re) if self.agent_owns(&m, re) => {
                    self.agent_msg(now, m, re);
                    false
                }
                Incoming::Msg(ServerMsg::Saved { name }, re) => {
                    self.on_saved_routed(name, re);
                    false
                }
                inc => match self.job_tab(job) {
                    Some(tab) => self.lend(tab, |a| a.handle_one(ctx, now, inc)),
                    None => self.handle_one(ctx, now, inc),
                },
            };
            if let (true, Some(j)) = (ends, job) {
                self.wfs.jobs.remove(&j);
            }
            if stop {
                return;
            }
        }
    }

    /// One benchmark frame: pans the view in a circle and records the last frame's CPU time and interval.
    fn bench_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(b) = &mut self.bench else { return };
        const FRAMES: u32 = 180;
        if b.frames > 0 {
            if let Some(c) = frame.info().cpu_usage {
                b.cpu.push(c * 1000.0);
            }
            b.dt.push(ctx.input(|i| i.unstable_dt) * 1000.0);
        }
        b.frames += 1;
        let a = b.frames as f32 * 0.07;
        self.tabs[self.cur].canvas.nudge(vec2(a.cos(), a.sin()) * 6.0);
        ctx.request_repaint();
        if b.frames > FRAMES {
            let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
            let max = |v: &[f32]| v.iter().cloned().fold(0.0, f32::max);
            // the first frames include warm-up (fonts, buffers): the last 150
            let tail = |v: &[f32]| v[v.len().saturating_sub(150)..].to_vec();
            let (cpu, dt) = (tail(&b.cpu), tail(&b.dt));
            self.bench_result = format!(
                "{} nodes, {} wires: CPU {:.2} ms a frame (max {:.2}), {:.1} frames a second, on {}",
                self.tab().graph.nodes.len(),
                self.tab().graph.wires.len(),
                mean(&cpu),
                max(&cpu),
                1000.0 / mean(&dt).max(0.001),
                self.shell.renderer
            );
            self.bench = None;
            #[cfg(not(target_arch = "wasm32"))]
            if self.test.bench {
                println!("benchmark: {}", self.bench_result);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            #[cfg(target_arch = "wasm32")]
            if self.test.bench {
                web_sys::console::log_1(&format!("benchmark: {}", self.bench_result).into());
            }
        }
    }

    /// The test switches' screenshot and close, a few frames after the job ended.
    fn test_frame(&mut self, ctx: &egui::Context) {
        if self.test.settings {
            self.test.settings = false;
            self.shell.open = true;
        }
        // a screenshot without a run: once the catalog is in and the graph fitted
        let runs = std::env::var_os("PIXELAGO_AUTORUN").is_some();
        if self.test.screenshot.is_some()
            && !runs
            && self.test.shot_at_step.is_none()
            && !self.cat.is_empty()
            && self.tab().canvas.settled()
            && self.test.shoot_in.is_none()
            && !self.test.shot_planned
        {
            self.test.shot_planned = true;
            self.test.shoot_in = Some(10);
        }
        let Some(n) = self.test.shoot_in else { return };
        ctx.request_repaint();
        if n > 0 {
            self.test.shoot_in = Some(n - 1);
            if n == 1 {
                if self.test.screenshot.is_some() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            return;
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = &self.test.screenshot {
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(buf) = image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, rgba) {
                    let _ = buf.save_with_format(p, image::ImageFormat::Png);
                }
            }
            let _ = img;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The canvas and what floats on it: the run bar, the monitor, the console, a failure, the selection's toolbar,
    /// find, the stats, and the notes along its edges.
    fn canvas_panel(&mut self, root: &mut egui::Ui, now: f64, can_run: bool) {
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(root, |ui| {
            self.shared.fullscreen = self.full.on;
            self.node_views();
            let t = &mut self.tabs[self.cur];
            if t.canvas.show(ui, &mut t.graph, &self.cat, &mut self.shared) {
                self.sync_json();
            }
            // a picture to choose for a node (its button, its drop-down, or the Node tab's)
            if let Some(id) = self.shared.choose.take() {
                self.choose_image(ui.ctx(), (self.here(), id));
            }
            if let Some(id) = self.shared.mask.take() {
                self.paint_mask(id);
            }
            // a node's picture to view, or to save
            if let Some(id) = self.shared.view.take() {
                self.view_node(id);
            }
            if let Some(id) = self.shared.download.take() {
                if let Some(name) = self.tab().node_videos.get(&id).cloned() {
                    self.download_video(&format!("{}/{name}", files::OUTPUT));
                } else if let Some((path, bytes)) = self.tab().node_files.get(&id).cloned() {
                    self.save_picture(&path, &bytes);
                }
            }
            // the minimap's button under it: one setting for every tab, kept
            if std::mem::take(&mut self.tab_mut().canvas.toggle_minimap) {
                self.shell.settings.minimap = !self.shell.settings.minimap;
                self.apply_settings(ui.ctx());
                self.store_settings();
            }
            // the full screen button beside it
            if std::mem::take(&mut self.tab_mut().canvas.toggle_fullscreen) {
                self.toggle_fullscreen(ui.ctx());
            }
            // a template dropped where it goes
            if let Some((at, pl)) = self.tab_mut().canvas.placed.take() {
                self.place_template(at, pl);
            }
            if let Some(name) = self.tab_mut().canvas.unplaced.take() {
                self.set_status(&format!("Did not add the template {name}."), false);
            }
            // a field's socket double-clicked: a value node for it
            let wanted = self.tab_mut().canvas.make_value.take();
            let spot = wanted.map(|(id, name)| (self.value_spot(id, &name), id, name));
            if let Some((at, id, name)) = spot
                && let Some(v) = self.tab_mut().graph.make_value(id, &name, at)
            {
                crate::editor::values::ensure(&mut self.cat, &self.tabs[self.cur].graph, &mut self.shared.port_names);
                self.tab_mut().canvas.selected = [v].into_iter().collect();
                self.sync_json();
            }
            let run_bar = self.run_bar(ui, now, can_run);
            let mut below = run_bar.bottom();
            if self.shell.settings.monitor {
                below = below.max(self.monitor_bar(ui, run_bar).bottom());
            }
            let canvas = ui.max_rect();
            self.console_ui(ui.ctx(), canvas);
            self.failure_card(ui.ctx(), canvas, below);
            self.selection_toolbar(ui);
            self.find_ui(ui);
            if self.shell.settings.stats {
                self.stats_box(ui);
            }
            if let (Some(z), true) = (
                self.test.zoom,
                self.tab().canvas.settled() && !self.tab().graph.nodes.is_empty(),
            ) {
                self.test.zoom = None;
                let at = self.tab().canvas.last_rect().center();
                self.tab_mut().canvas.zoom_to(z, at);
            }
            self.canvas_notes(ui, below);
            #[cfg(not(target_arch = "wasm32"))]
            self.models_folder_button(ui);
        });
    }

    /// Along the canvas's edges: where a dragged file can go (the node under it that loads such files outlined), and the
    /// problems of the graph as a whole. `below`: where the bars at its top end.
    fn canvas_notes(&self, ui: &mut egui::Ui, below: f32) {
        if let Some(p) = self.drops.over(ui.ctx()) {
            let (t, g) = (&self.tab().canvas, &self.tab().graph);
            if let Some(r) = t
                .node_at(p, g, &self.cat)
                .filter(|id| g.node(*id).is_some_and(|n| crate::editor::loads(&n.kind).is_some()))
                .and_then(|id| t.node_screen_rect(id, g, &self.cat))
            {
                ui.painter().rect_stroke(
                    r.expand(4.0),
                    8.0,
                    egui::Stroke::new(2.5, theme::accent()),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if ui.input(|i| !i.raw.hovered_files.is_empty()) {
            let r = ui.max_rect();
            ui.painter().rect_stroke(
                r.shrink(6.0),
                8.0,
                egui::Stroke::new(2.0, theme::accent()),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                egui::pos2(r.center().x, below + 18.0),
                egui::Align2::CENTER_CENTER,
                "Drop an image on a Load image node, anywhere for a new one, or a workflow (.json)",
                theme::semibold(14.0),
                theme::text(),
            );
        }
        if !self.tab().canvas.graph_problems.is_empty() {
            let r = ui.max_rect();
            // (right of the stats box, when it shows)
            let x = if self.shell.settings.stats {
                12.0 + stats::STATS_W + 14.0
            } else {
                12.0
            };
            ui.painter().text(
                r.left_bottom() + vec2(x, -14.0),
                egui::Align2::LEFT_BOTTOM,
                self.tab().canvas.graph_problems.join("\n"),
                egui::FontId::proportional(14.0),
                theme::err_text(),
            );
        }
    }
}

/// What a frame does besides drawing, also while the window is minimised.
impl App {
    /// What the engine sent, and what follows from it for the workflow shown.
    fn hear(&mut self, ctx: &egui::Context, now: f64) {
        self.handle(ctx, now);
        self.watch_link(ctx, now);
        #[cfg(not(target_arch = "wasm32"))]
        if std::mem::take(&mut self.test.gpu_fail) {
            self.test_gpu_fail(ctx);
        }
        // (errors from the graphics card since the last frame: pictures freed, and made again)
        self.gpu_frame(ctx, now);
        // (gallery and history thumbnails out of view for longest go past a limit: see gallery::KEEP)
        self.trim_thumbs();
        // a field's wired twin wired or not (`values::twin`), the generic nodes' families, then the editor's own types
        // (value nodes, fields as sockets) the graph needs
        crate::editor::values::sync_twins(&mut self.tabs[self.cur].graph, &self.cat);
        self.resolve_nodes();
        crate::editor::values::ensure(&mut self.cat, &self.tabs[self.cur].graph, &mut self.shared.port_names);
    }

    /// What goes on by itself: the workflow checked, run modes, files asked for and sent, the engine looked after.
    fn work(&mut self, ctx: &egui::Context, now: f64) {
        self.track_history(ctx, now);
        self.vars_frame(ctx, now);
        self.live_frame(ctx, now);
        self.run_mode_frame(ctx, now);
        self.models_frame(ctx, now);
        self.input_pictures();
        self.ask_files(false);
        self.transfers_frame(ctx, now);
        self.watch_engine(ctx, now);
        self.console_frame(now);
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.release_after_move(ctx, raw_input);
    }

    /// Stops an engine this app started (one it only connected to keeps running).
    fn on_exit(&mut self) {
        self.write_session(None, f64::MAX, true);
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(e) = crate::settings::save_window(&self.shell.window) {
            eprintln!("pixelago: the window's state was not stored: {e}");
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.stop_engine();
            // (Windows: an update waiting for the quit is put in place now; a restart has already started this)
            if crate::installer::DEFERRED
                && let Err(e) = crate::installer::apply_after_exit(false)
            {
                eprintln!("pixelago: the update was not put in place: {e}");
            }
        }
    }

    /// While the window is minimised nothing is drawn and `ui` is not called. The engine is heard all the same: a run's
    /// end is told of, the next of a repeated one starts, files go on being sent, a lost connection is made anew.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().visible()) != Some(false) {
            return;
        }
        let now = ctx.input(|i| i.time);
        self.hear(ctx, now);
        self.work(ctx, now);
        self.write_session(Some(ctx), now, false);
        gpu::keep_textures(ctx, frame);
    }

    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        if self.viewer.is_none() {
            ask::keep_keys(ctx);
        }
        let now = ctx.input(|i| i.time);
        self.stats.frame(now, frame.info().cpu_usage);
        self.hear(ctx, now);
        self.dropped(ctx);
        #[cfg(target_arch = "wasm32")]
        self.browser_files(ctx);
        self.viewer_keys(ctx);
        if self.mask_editor.is_none() {
            self.shortcuts(ctx);
        }
        self.work(ctx, now);
        self.file_windows(ctx);
        self.file_manager_windows(ctx);
        self.player_frame(ctx);
        self.fetch_window(ctx);
        self.menu_windows(ctx);
        self.test_frame(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.agent_eval_frame(ctx, now);
        self.bench_frame(ctx, frame);
        self.shell_frame(ctx, now, frame);
        self.window_edges(ctx);
        self.tab_keys(ctx);
        self.write_session(Some(ctx), now, false);

        // Ctrl+Enter runs
        let can_run = self.connected && !self.tab().graph.nodes.is_empty();
        if can_run && ctx.input_mut(|i| crate::keys::pressed(i, crate::keys::Action::Run)) {
            self.run(now);
        }

        self.fullscreen_frame(ctx);
        // (full screen: as the preference says, the canvas alone, the canvas and the sidebars' rails, or the whole app)
        let full = self.full.on;
        let shows = self.shell.settings.full_shows.as_str();
        let bars = !full || shows == "app";
        let sides = !full || shows != "canvas";
        if bars {
            self.top_bar(root, ctx, now);
            self.workflow_strip(root);
            self.status_bar(root);
        }
        if sides {
            self.left_sidebar(root);
        }
        if sides {
            // the right sidebar's tabs on a rail at the right edge; clicking the shown one folds the right sidebar away
            self.right_rail(root);
            self.right_sidebar(root, ctx);
        }
        if sides {
            self.reset_panels = false;
        }
        self.canvas_panel(root, now, can_run);
        // (a file dragged from a browser and let go over the canvas)
        self.files_dropped_on_canvas(ctx);
        self.viewer_ui(ctx);
    }
}

/// An RGBA picture (`size`: width, height; alpha not premultiplied, as a PNG has it) as a texture's image. A GPU's textures have a longest side
/// (`max_texture_side`, 8192 on the GPUs the app asks for), and a larger one closes the app: a picture past it on
/// either side is shown from a smaller copy (the picture itself, its file and the size it is said to have are as they
/// were).
fn texture_image(ctx: &egui::Context, size: [usize; 2], rgba: &[u8]) -> egui::ColorImage {
    let (size, rgba) = fit_texture(size, rgba, ctx.input(|i| i.max_texture_side));
    egui::ColorImage::from_rgba_unmultiplied(size, &rgba)
}

/// `rgba` as it is when neither side is past `max`; else shrunk by the least whole factor that brings both within it,
/// each pixel the mean of the pixels it stands for.
fn fit_texture(size: [usize; 2], rgba: &[u8], max: usize) -> ([usize; 2], std::borrow::Cow<'_, [u8]>) {
    let [w, h] = size;
    let k = w.max(h).div_ceil(max.max(1));
    shrink(size, rgba, k)
}

/// `rgba` shrunk by the whole factor `k`, each pixel the mean of the pixels it stands for.
fn shrink(size: [usize; 2], rgba: &[u8], k: usize) -> ([usize; 2], std::borrow::Cow<'_, [u8]>) {
    let [w, h] = size;
    if k <= 1 || rgba.len() != w * h * 4 {
        return (size, rgba.into());
    }
    let (nw, nh) = ((w / k).max(1), (h / k).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for yy in y * k..((y + 1) * k).min(h) {
                for xx in x * k..((x + 1) * k).min(w) {
                    let p = &rgba[(yy * w + xx) * 4..][..4];
                    for c in 0..4 {
                        sum[c] += p[c] as u32;
                    }
                    n += 1;
                }
            }
            out.extend(sum.map(|s| ((s + n / 2) / n.max(1)) as u8));
        }
    }
    ([nw, nh], out.into())
}

/// A sidebar's tab, laid out at exactly the panel's width: the panel keeps the width it is dragged to. (A tab whose rows
/// are narrower would pull it back to its minimum; one whose rows are wider would push it out, a little more each
/// frame, and past its minimum leave a strip the panel does not fill. What is wider is cut off at the panel's edge.)
fn panel_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let rect = ui.available_rect_before_wrap();
    let mut body = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    body.set_clip_rect(ui.clip_rect().intersect(rect));
    body.set_min_width(rect.width());
    add(&mut body);
    let height = body.min_rect().height();
    ui.allocate_rect(
        egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), height)),
        egui::Sense::hover(),
    );
}
