//! The app shell: settings (stored between runs), a local engine the native app starts when none answers and stops
//! when it closes (the command in Preferences, else the engine the app carries: `bundle`), native file dialogs, and
//! which renderer draws the app.

use super::App;
use crate::settings::{self, Settings};

/// How long to keep trying to reach an engine the app started, in seconds (loading the core and the GPU takes a few;
/// a first start, compiling the GPU kernels, longer).
#[cfg(not(target_arch = "wasm32"))]
const START_TIMEOUT: f64 = 120.0;
#[cfg(not(target_arch = "wasm32"))]
const FIRST_START_TIMEOUT: f64 = 600.0;

/// What the bundled engine waits on before it can start (a window asks): a models folder, an NVIDIA driver it can
/// run on, CUDA's libraries.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Setup {
    #[default]
    None,
    Models,
    Driver,
    Cuda,
}

/// The shell's state.
pub struct Shell {
    pub settings: Settings,
    pub open: bool,
    /// where the Preferences window was last drawn: the app's area, and the window's middle in it
    pub prefs_at: Option<(egui::Rect, egui::Pos2)>,
    /// the renderer: WebGPU, WebGL2, Vulkan, ...
    pub renderer: String,
    /// the GPU drawing the window, and its driver's version (as wgpu reports them)
    pub gpu: (String, String),
    /// a local engine this app started (native)
    #[cfg(not(target_arch = "wasm32"))]
    pub local: Option<crate::engine_proc::Engine>,
    /// when to try connecting again, and until when to keep trying
    pub retry_at: Option<f64>,
    /// a connection that dropped, being tried again (`link`)
    pub(super) again: Option<super::link::Again>,
    /// when the last connection opened, and the tries made since a good one
    pub(super) opened_at: f64,
    pub(super) tries: u32,
    /// how long the engine has said nothing (s), and when that was last counted
    pub(super) quiet: f64,
    pub(super) counted_at: f64,
    /// the interface scale being dragged, in %, applied when let go
    pub scale_edit: Option<f32>,
    #[cfg(not(target_arch = "wasm32"))]
    pub retry_until: f64,
    /// a message about the local engine (why it could not start, its log)
    #[cfg(not(target_arch = "wasm32"))]
    pub note: String,
    /// what the bundled engine waits on, and CUDA's libraries being fetched
    #[cfg(not(target_arch = "wasm32"))]
    pub setup: Setup,
    /// the models folders found on this machine as the window asking for one opened
    #[cfg(not(target_arch = "wasm32"))]
    pub found: Vec<std::path::PathBuf>,
    /// why the models folder chosen could not be used
    #[cfg(not(target_arch = "wasm32"))]
    pub folder_error: String,
    #[cfg(not(target_arch = "wasm32"))]
    pub fetch: Option<crate::cuda_fetch::Fetch>,
    /// the engine this app started ended by itself: the status bar offers to start it again
    #[cfg(not(target_arch = "wasm32"))]
    pub ended: bool,
    /// why the bundled engine cannot run on this machine's NVIDIA driver (its own words)
    #[cfg(not(target_arch = "wasm32"))]
    pub driver: String,
    /// the window has no title bar (as it started): the top bar moves it and holds its buttons
    pub frameless: bool,
    /// the window as it is now, stored when the app closes so it opens the same way
    #[cfg(not(target_arch = "wasm32"))]
    pub window: crate::settings::WindowState,
    /// maximised or full screen at the last close, still to be asked for once the window is up (a desktop may ignore
    /// it at creation: GNOME on X11 does)
    #[cfg(not(target_arch = "wasm32"))]
    pub restore: Option<crate::settings::WindowState>,
    /// the check for a newer Pixelago, and what it found
    #[cfg(not(target_arch = "wasm32"))]
    pub updates: super::updates::Updates,
    /// a move or resize was handed to the desktop: egui is told the button is up before the next frame
    pub release_pointer: bool,
}

impl Shell {
    /// The shell with the stored settings and window.
    pub fn new() -> Shell {
        #[allow(unused_mut)]
        let mut shell = Shell::with(settings::load());
        #[cfg(not(target_arch = "wasm32"))]
        {
            shell.window = crate::settings::load_window();
            shell.restore = Some(shell.window).filter(|w| w.maximized || w.fullscreen);
        }
        shell
    }

    /// The shell with these settings and the default window (nothing is read).
    pub fn with(settings: settings::Settings) -> Shell {
        Shell {
            frameless: cfg!(not(target_arch = "wasm32")) && !settings.system_title_bar,
            #[cfg(not(target_arch = "wasm32"))]
            window: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            restore: None,
            #[cfg(not(target_arch = "wasm32"))]
            updates: Default::default(),
            release_pointer: false,
            settings,
            open: false,
            prefs_at: None,
            renderer: String::new(),
            gpu: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            local: None,
            retry_at: None,
            again: None,
            opened_at: 0.0,
            tries: 0,
            quiet: 0.0,
            counted_at: 0.0,
            scale_edit: None,
            #[cfg(not(target_arch = "wasm32"))]
            retry_until: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            note: String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            setup: Setup::None,
            #[cfg(not(target_arch = "wasm32"))]
            found: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            folder_error: String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            fetch: None,
            #[cfg(not(target_arch = "wasm32"))]
            ended: false,
            #[cfg(not(target_arch = "wasm32"))]
            driver: String::new(),
        }
    }
}

impl App {
    /// The settings that act on the interface and the canvas, applied.
    pub(super) fn apply_settings(&mut self, ctx: &egui::Context) {
        let s = &self.shell.settings;
        ctx.set_zoom_factor(s.ui_scale);
        let prefs = crate::canvas::Prefs::of(s);
        let delay = s.tooltip_delay;
        let accent_changed = crate::theme::set_accent(&s.accent);
        let theme_changed = crate::theme::set_theme(&s.theme);
        crate::keys::load(&s.keys);
        if accent_changed || theme_changed {
            crate::theme::style(ctx);
        }
        ctx.all_styles_mut(|st| st.interaction.tooltip_delay = delay);
        self.shared.prefs = prefs;
    }

    pub(super) fn store_settings(&mut self) {
        if let Err(e) = settings::save(&self.shell.settings) {
            self.set_status(&format!("Cannot save the preferences: {e}"), true);
        }
    }

    /// No engine answered at the address. Natively, with a command set and auto start on, start one (once) and keep
    /// trying to reach it while it loads.
    pub(super) fn on_connect_failed(&mut self, now: f64) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.shell.local.is_some() {
                // ours, still loading: try again shortly
                if now < self.shell.retry_until {
                    self.console.drop_last();
                    self.shell.retry_at = Some(now + 1.0);
                    self.set_status("Starting the engine…", false);
                }
                return;
            }
            if self.shell.settings.auto_start
                && self.can_start_engine()
                && self.shell.setup == Setup::None
                && !self.shell.ended
            {
                self.console.drop_last();
                self.start_engine(now);
            }
        }
        let _ = now;
    }

    /// Whether there is an engine to start: the command in Preferences, or the one the app carries.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn can_start_engine(&self) -> bool {
        !self.shell.settings.engine_command.trim().is_empty() || crate::bundle::find().is_some()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_engine(&mut self, now: f64) {
        self.shell.ended = false;
        self.shell.again = None;
        self.shell.retry_at = None;
        if self.shell.settings.engine_command.trim().is_empty() {
            self.start_bundled(now);
            return;
        }
        let started = crate::engine_proc::Engine::start(&self.shell.settings.engine_command);
        self.engine_started(started, now, START_TIMEOUT);
    }

    /// Starts the engine the app carries, once it has what it needs (else a window asks for it): a models folder,
    /// CUDA 13's libraries, a free port on this machine (its address is changed to it when the usual one is taken).
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn start_bundled(&mut self, now: f64) {
        use crate::bundle;
        let Some(b) = bundle::find() else { return };
        if self.shell.settings.models_dir.trim().is_empty() {
            self.ask_models_folder();
            return;
        }
        // the driver before CUDA's libraries: without one they would be fetched for nothing
        if let Err(why) = bundle::driver(&b) {
            self.shell.driver = why;
            self.shell.setup = Setup::Driver;
            self.set_status("The engine cannot run on this machine's NVIDIA driver.", true);
            return;
        }
        let cuda = match bundle::cuda() {
            bundle::Cuda::Missing => {
                self.shell.setup = Setup::Cuda;
                self.set_status("The engine needs NVIDIA's CUDA 13 libraries.", false);
                return;
            }
            c => c,
        };
        // the address: the bundled engine is on this machine
        let rest = crate::conn::authority(&self.url);
        let (host, port) = rest
            .rsplit_once(':')
            .map_or((rest, 8190), |(h, p)| (h, p.parse().unwrap_or(8190)));
        if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
            self.set_status(
                &format!(
                    "No engine answers at {rest}; the built-in engine runs on this machine only (Preferences, Engine)."
                ),
                true,
            );
            return;
        }
        let port = bundle::free_port(port);
        self.url = format!("ws://127.0.0.1:{port}/");
        let s = &self.shell.settings;
        let out = if s.output_dir.trim().is_empty() {
            bundle::pictures_dir()
        } else {
            std::path::PathBuf::from(s.output_dir.trim())
        };
        let data = bundle::data_dir();
        let path = |p: std::path::PathBuf| p.display().to_string();
        let mut args: Vec<String> = vec![
            // (it ends with the app, even a killed one)
            "--exit-with-parent".into(),
            "--listen".into(),
            format!("127.0.0.1:{port}"),
            "--models".into(),
            s.models_dir.trim().to_string(),
            "--out".into(),
            path(out.clone()),
            "--input".into(),
            path(data.join("input")),
            "--graphs".into(),
            path(data.join("graphs")),
        ];
        for d in [&out, &data.join("input"), &data.join("graphs")] {
            let _ = std::fs::create_dir_all(d);
        }
        if let Some(web) = b.web() {
            args.extend(["--web".into(), path(web)]);
        }
        // (the engine sets its memory budget from the GPU's own memory)
        let mut env = vec![];
        // the CUDA folder goes first on the engine's library path (LD_LIBRARY_PATH; on Windows PATH, which the DLL
        // loader searches, for cuBLASLt and NVRTC's builtins as well)
        if let bundle::Cuda::Folder(dir) = cuda {
            let old = std::env::var_os(bundle::LIBRARY_PATH).unwrap_or_default();
            let all = std::iter::once(dir).chain(std::env::split_paths(&old).filter(|p| !p.as_os_str().is_empty()));
            if let Ok(joined) = std::env::join_paths(all) {
                env.push((bundle::LIBRARY_PATH.to_string(), joined.to_string_lossy().into_owned()));
            }
        }
        let first = !bundle::kernels_cached();
        let started = crate::engine_proc::Engine::start_with(&path(b.server()), &args, &env);
        self.engine_started(started, now, if first { FIRST_START_TIMEOUT } else { START_TIMEOUT });
        if first && self.shell.local.is_some() {
            self.set_status(
                "Starting the engine (its first start compiles the GPU kernels: a few minutes)…",
                false,
            );
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn engine_started(&mut self, started: Result<crate::engine_proc::Engine, String>, now: f64, timeout: f64) {
        match started {
            Ok(e) => {
                self.console.engine_started();
                self.shell.note = format!("Started; its output goes to {}", e.log_path().display());
                self.shell.local = Some(e);
                self.shell.retry_at = Some(now + 1.0);
                self.shell.retry_until = now + timeout;
                self.set_status("Starting the engine…", false);
            }
            Err(e) => {
                self.shell.note = e.clone();
                self.set_status(&format!("Cannot start the engine: {e}"), true);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn stop_engine(&mut self) {
        if let Some(mut e) = self.shell.local.take() {
            e.stop();
            self.let_go();
            self.shell.note = "Stopped.".into();
            self.set_status("The engine was stopped.", false);
        }
    }

    /// Follows the window: maximised, full screen, and its size while it is neither (what un-maximising returns to).
    #[cfg(not(target_arch = "wasm32"))]
    fn track_window(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.shell.restore.take() {
            if r.fullscreen {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            return;
        }
        // (full screen for the canvas's sake: the window is kept as it was before)
        if self.full.on && !self.full.was_full {
            return;
        }
        let w = &mut self.shell.window;
        ctx.input(|i| {
            let v = i.viewport();
            // (not reported yet on the first frames: what was stored stands)
            w.maximized = v.maximized.unwrap_or(w.maximized);
            w.fullscreen = v.fullscreen.unwrap_or(w.fullscreen);
            if !w.maximized
                && !w.fullscreen
                && let Some(r) = v.inner_rect
                && r.width() >= crate::settings::WindowState::MIN[0]
                && r.height() >= crate::settings::WindowState::MIN[1]
            {
                (w.width, w.height) = (r.width(), r.height());
            }
        });
    }

    /// An engine this app started that ended, and a lost connection's next try.
    pub(super) fn watch_engine(&mut self, ctx: &egui::Context, now: f64) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(e) = &mut self.shell.local
            && let crate::engine_proc::State::Ended(why) = e.state()
        {
            self.shell.local = None;
            self.shell.again = None;
            self.shell.retry_at = None;
            self.shell.ended = true;
            self.shell.note = why.clone();
            // (its last lines first, then why it stopped)
            self.console
                .read_engine_now(&crate::settings::dir().join("engine.log"), now);
            self.set_status(&why, true);
            self.failure = Some(super::console::Failure {
                title: "The engine stopped".into(),
                error: why.clone(),
                reason: why,
                ended: true,
                report: true,
                ..Default::default()
            });
        }
        if let Some(t) = self.shell.retry_at {
            if self.conn.is_none() && now >= t {
                self.shell.retry_at = None;
                if self.went_elsewhere() {
                    self.let_go();
                    self.set_status("Disconnected.", false);
                } else {
                    self.connect(ctx);
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }

    /// Once a frame: reconnect when due, watch a local engine, note the renderer, the Settings shortcut and window.
    pub(super) fn shell_frame(&mut self, ctx: &egui::Context, now: f64, frame: &eframe::Frame) {
        #[cfg(not(target_arch = "wasm32"))]
        self.track_window(ctx);
        if self.shell.renderer.is_empty() {
            self.shell.renderer = match frame.wgpu_render_state() {
                Some(rs) => {
                    let info = rs.adapter.get_info();
                    self.shell.gpu = (info.name.clone(), info.driver_info.clone());
                    let backend = match info.backend {
                        eframe::egui_wgpu::wgpu::Backend::BrowserWebGpu => "WebGPU".to_string(),
                        eframe::egui_wgpu::wgpu::Backend::Gl if cfg!(target_arch = "wasm32") => "WebGL2".to_string(),
                        b => format!("{b:?}"),
                    };
                    if info.name.is_empty() {
                        backend
                    } else {
                        format!("{backend} · {}", info.name)
                    }
                }
                None => "unknown".into(),
            };
        }
        if ctx.input_mut(|i| crate::keys::pressed(i, crate::keys::Action::Prefs)) {
            self.shell.open = !self.shell.open;
        }
        if ctx.input_mut(|i| crate::keys::pressed(i, crate::keys::Action::Console)) {
            self.toggle_console();
        }
        // (T: the templates; not while a text field has the keys, nor in the mask editor)
        if !ctx.egui_wants_keyboard_input()
            && self.mask_editor.is_none()
            && ctx.input_mut(|i| crate::keys::pressed(i, crate::keys::Action::Templates))
        {
            let on = !self.tpl.shown;
            self.show_templates(on);
        }
        self.prefs_window(ctx, now);
        self.templates_window(ctx);
        self.template_windows(ctx);
        self.mask_window(ctx);
        self.text_window(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.report_window(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.updates_frame(ctx, now);
            self.update_window(ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.setup_window(ctx, now);
    }

    // ---- native file dialogs ----

    /// Asks where to save the shown image, and saves it there.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_image_as(&mut self) {
        let Some((name, png)) = self.tab().image_png.clone() else {
            return;
        };
        let dir = crate::save::imp::save_dir(&self.shell.settings.save_dir);
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Save the image")
            .set_directory(dir)
            .set_file_name(&name)
            .add_filter(crate::picture::kind_name(&png), &[crate::picture::ext(&png)])
            .save_file()
        {
            match std::fs::write(&path, png.as_slice()) {
                Ok(()) => self.set_status(&format!("Saved {}", path.display()), false),
                Err(e) => self.set_status(&format!("Cannot save {}: {e}", path.display()), true),
            }
        }
    }

    /// Opens a graph (.json) or a picture from anywhere on disk, as if dropped on the window.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn open_file_dialog(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open a workflow or an image")
            .add_filter(
                "Workflow or image",
                &[&["json"][..], &crate::picture::EXTENSIONS[..]].concat(),
            )
            .pick_file()
        {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            match std::fs::read(&path) {
                Ok(bytes) => {
                    self.drops.took.clear();
                    self.open_file(ctx, &name, bytes, None);
                }
                Err(e) => self.set_status(&format!("Cannot read {}: {e}", path.display()), true),
            }
        }
    }

    /// Chooses a picture for the Load image node `at` (its tab, its number), or a sound or a video for a
    /// node that loads one, and uploads it. In the browser the dialog
    /// answers later: `browser_files` takes what comes.
    pub(super) fn choose_image(&mut self, ctx: &egui::Context, at: (u64, u32)) {
        let (_title, _filter, kinds): (_, _, &[&str]) = match self.loads(at) {
            Some("audio") => ("Choose a sound", "Sounds", &pixelago_protocol::SOUND_FILES),
            Some("video") => ("Choose a video", "Videos", &pixelago_protocol::VIDEO_FILES),
            _ => ("Choose an image", "Images", &crate::picture::EXTENSIONS),
        };
        #[cfg(target_arch = "wasm32")]
        {
            let accept: Vec<String> = kinds.iter().map(|e| format!(".{e}")).collect();
            self.files.pick_upload = None;
            self.files.pick_image = Some(at);
            crate::webfile::pick(ctx, &accept.join(","));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = rfd::FileDialog::new()
            .set_title(_title)
            .add_filter(_filter, kinds)
            .pick_file()
        {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            match std::fs::read(&path) {
                Ok(bytes) => self.take_image(ctx, at, &name, bytes),
                Err(e) => self.set_status(&format!("Cannot read {}: {e}", path.display()), true),
            }
        }
    }

    /// The kind of file the node `at` (its tab, its number) loads.
    pub(super) fn loads(&self, at: (u64, u32)) -> Option<&'static str> {
        let tab = self.tabs.iter().find(|t| t.id == at.0)?;
        crate::editor::loads(&tab.graph.node(at.1)?.kind)
    }

    /// The file `name` chosen for the node `at`, which loads pictures, sounds or videos: uploaded for it, if it is one
    /// and the node is still there.
    pub(super) fn take_image(&mut self, ctx: &egui::Context, at: (u64, u32), name: &str, bytes: Vec<u8>) {
        if !self.is_there(at) {
            return;
        }
        let media = match self.loads(at) {
            Some("audio") => Some((
                pixelago_protocol::is_sound_file(name),
                "a sound Load audio reads (WAV, MP3, FLAC, Ogg Vorbis, M4A, MP4 or MOV)",
            )),
            Some("video") => Some((
                pixelago_protocol::is_video_file(name),
                "a video Load video reads (MP4 or MOV)",
            )),
            _ => None,
        };
        if let Some((read, what)) = media {
            match read {
                true => self.upload_to(ctx, at.0, at.1, name, bytes, None),
                false => self.set_status(&format!("{name} is not {what}."), true),
            }
            return;
        }
        let Some(img) = crate::picture::decode(&bytes) else {
            self.set_status(&format!("{name} is not a {}.", crate::picture::KINDS), true);
            return;
        };
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        self.upload_to(ctx, at.0, at.1, name, bytes, Some((size, rgba.as_raw())));
    }

    /// Opens a graph (.json) or a picture from the machine the browser runs on, as if dropped on the
    /// window: the browser's file dialog is asked for it, and `browser_files` takes what comes.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn open_file_dialog(&mut self, ctx: &egui::Context) {
        let accept: String = std::iter::once(".json".to_string())
            .chain(crate::picture::EXTENSIONS.iter().map(|e| format!(".{e}")))
            .collect::<Vec<_>>()
            .join(",");
        // (a file chosen opens; it is not one for Inputs, or for a node)
        self.files.pick_upload = None;
        self.files.pick_image = None;
        crate::webfile::pick(ctx, &accept);
    }

    /// Writes the graph (with its layout) to a .json file on the machine the browser runs on: through the
    /// browser's Save dialog where it has one, else as a download.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn export_graph(&mut self, ctx: &egui::Context) {
        let name = format!(
            "{}.json",
            self.tab().doc.name.clone().unwrap_or_else(|| "workflow".into())
        );
        let text = serde_json::to_string_pretty(&self.stacked().to_file(&self.cat)).unwrap_or_default();
        crate::webfile::save(ctx, &name, &text);
    }

    /// What the browser's file dialogs came to since the last frame: a file chosen opens as one dropped on the
    /// window does (or, chosen for Inputs or a Load image node, is uploaded there); a graph written, or not, is said.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn browser_files(&mut self, ctx: &egui::Context) {
        for d in crate::webfile::take() {
            match d {
                crate::webfile::Done::File { name, bytes } => {
                    match (self.files.pick_image.take(), self.files.pick_upload.take()) {
                        (Some(at), _) => self.take_image(ctx, at, &name, bytes),
                        (None, Some((_, to))) => self.upload_input(&name, bytes, &to),
                        (None, None) => {
                            self.drops.took.clear();
                            self.open_file(ctx, &name, bytes, None);
                        }
                    }
                }
                crate::webfile::Done::Blobs(picked) => match self.files.pick_upload.take() {
                    Some((root, to)) => self.upload_blobs(&root, &to, picked),
                    None => picked.iter().for_each(|p| crate::webfile::forget(p.handle)),
                },
                crate::webfile::Done::Said { text, error } => self.set_status(&text, error),
            }
        }
    }

    /// Writes the graph (with its layout) to a .json file anywhere on disk.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn export_graph(&mut self, _ctx: &egui::Context) {
        let name = format!(
            "{}.json",
            self.tab().doc.name.clone().unwrap_or_else(|| "workflow".into())
        );
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Export the workflow")
            .set_file_name(&name)
            .add_filter("Workflow", &["json"])
            .save_file()
        {
            let text = serde_json::to_string_pretty(&self.stacked().to_file(&self.cat)).unwrap_or_default();
            match std::fs::write(&path, text) {
                Ok(()) => self.set_status(&format!("Exported {}", path.display()), false),
                Err(e) => self.set_status(&format!("Cannot write {}: {e}", path.display()), true),
            }
        }
    }
}
