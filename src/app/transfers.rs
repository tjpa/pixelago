//! The app's side of large files to and from the engine (protocol 17; the pieces are `crate::transfers`): Upload in
//! Models and Inputs, Download in the menus of Inputs, Outputs and Workflows and in the Image tab, and the panel under
//! a browser's header that shows what is under way, with Stop, Resume and Cancel.

use egui::RichText;
use pixelago_protocol::{Feature, FileEntry};

use super::App;
use super::files::{INPUT, MODELS, OUTPUT, base_of, bytes, parent_of};
use crate::theme;
use crate::transfers::{Event, Sink, Source, State, Transfer, name_of};

/// What a click in the panel asks for.
enum Ask {
    Stop(u32),
    Resume(u32),
    Cancel(u32),
}

/// "2 min left", "40 s left".
pub(super) fn left(secs: f64) -> String {
    if secs >= 5400.0 {
        format!("{:.0} h left", secs / 3600.0)
    } else if secs >= 90.0 {
        format!("{:.0} min left", secs / 60.0)
    } else {
        format!("{:.0} s left", secs.max(1.0))
    }
}

/// What a transfer's bar says.
fn said(t: &Transfer) -> String {
    let of = if t.size > 0 {
        format!("{} of {}", bytes(t.done), bytes(t.size))
    } else {
        bytes(t.done)
    };
    match &t.state {
        State::Running => match t.rate() {
            Some(r) if t.size > t.done => {
                format!("{of} · {}/s · {}", bytes(r as u64), left((t.size - t.done) as f64 / r))
            }
            _ => of,
        },
        State::Paused => format!("Stopped · {of}"),
        State::Waiting => format!("Waiting for the engine · {of}"),
        State::Failed(why) => why.clone(),
    }
}

impl App {
    /// The engine takes and gives large files in pieces (protocol 17).
    pub(super) fn transfers_supported(&self) -> bool {
        self.connected && pixelago_protocol::supports(self.protocol, Feature::Transfers)
    }

    /// Each frame: sends what is ready to go, and says what ended.
    pub(super) fn transfers_frame(&mut self, ctx: &egui::Context, now: f64) {
        #[cfg(target_arch = "wasm32")]
        for (name, bytes) in crate::transfers::take_saves() {
            crate::webfile::save_bytes(ctx, &name, &bytes);
        }
        if !self.transfers_supported() || self.transfers.list.is_empty() {
            return;
        }
        let Some(c) = &mut self.conn else { return };
        let wake = ctx.clone();
        let events = self.transfers.tick(now, c, move || wake.request_repaint());
        // (a get asked for again after a while if its piece never came: looked at again then)
        if self
            .transfers
            .list
            .iter()
            .any(|t| !t.is_put() && t.state == State::Running)
        {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
        for e in events {
            self.transfer_event(e);
        }
    }

    fn transfer_event(&mut self, e: Event) {
        match e {
            Event::Put { root, path } => {
                if root == INPUT
                    && let Some(at) = self.putting.remove(&path)
                {
                    self.give_file(at, &path);
                    let lists = [pixelago_protocol::SOUNDS, pixelago_protocol::VIDEOS].map(String::from);
                    self.shared.want_files.extend(lists);
                    self.ask_files(true);
                }
                self.set_status(&format!("Uploaded {}.", base_of(&path)), false);
                let b = self.browser_mut(&root);
                b.sel = [path].into();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Event::Got { to, .. } => self.set_status(&format!("Saved {to}"), false),
            // (the browser says where it went once it has saved it)
            #[cfg(target_arch = "wasm32")]
            Event::Got { .. } => {}
            Event::Failed { name, why } => self.set_status(&format!("{name}: {why}"), true),
            #[cfg(not(target_arch = "wasm32"))]
            Event::Play { path, at } => self.play_file(&path, &at),
            #[cfg(target_arch = "wasm32")]
            Event::Play { path, bytes } => self.play_here(&path, bytes),
            Event::PlayFailed { path, why } => self.play_failed(&path, why),
        }
    }

    pub(super) fn on_put_at(&mut self, now: f64, root: String, path: String, offset: u64, done: bool) {
        if let Some(e) = self.transfers.on_put_at(now, &root, &path, offset, done) {
            self.transfer_event(e);
        }
    }

    pub(super) fn on_file_data(&mut self, now: f64, root: String, path: String, size: u64, offset: u64, b: Vec<u8>) {
        if let Some(e) = self.transfers.on_file_data(now, &root, &path, size, offset, b) {
            self.transfer_event(e);
        }
    }

    /// An error the engine answered a transfer's message with (answers whether it was one's).
    pub(super) fn transfer_refused(&mut self, re: Option<u64>, message: &str) -> bool {
        match self.transfers.on_error(re, message) {
            Some(e) => {
                self.transfer_event(e);
                true
            }
            None => false,
        }
    }

    /// Sends a sound or a video too large for one message in pieces, for the node (of the tab) that loads it. Its name
    /// there is made from its content, so the same file is sent once.
    pub(super) fn put_for(&mut self, at: (u64, u32), name: &str, bytes: Vec<u8>) {
        const END: usize = 1 << 20;
        let ends = [
            &bytes[..END.min(bytes.len())],
            &bytes[bytes.len().saturating_sub(END)..],
        ]
        .concat();
        let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
        let sha = crate::transfers::hex_sha256(&ends);
        let path = format!("uploads/{}-{:x}.{ext}", &sha[..16], bytes.len());
        let lists = [pixelago_protocol::SOUNDS, pixelago_protocol::VIDEOS];
        let there = |l: &&str| self.shared.files.get(*l).is_some_and(|f| f.contains(&path));
        if lists.iter().any(there) {
            self.give_file(at, &path);
            self.set_status(&format!("{name} is in the input folder already."), false);
            return;
        }
        self.putting.insert(path.clone(), at);
        let size = bytes.len() as u64;
        self.transfers
            .put(INPUT, &path, size, Source::Bytes(std::sync::Arc::new(bytes)));
        self.set_status(
            &format!("Uploading {name}: Inputs in the Files tab shows how far it is."),
            false,
        );
    }

    /// Whether a file named `name` may be put in `root`, said if not.
    fn may_put(&mut self, root: &str, to: &str, name: &str) -> bool {
        let why = if root == MODELS && !name.to_lowercase().ends_with(".safetensors") {
            Some(format!("{name} is not a model: models are .safetensors files."))
        } else if root == MODELS && to.is_empty() {
            Some("Models go into one of the model folders.".to_string())
        } else if root == INPUT && pixelago_protocol::file_kind(name).is_none() {
            Some(format!("{name} is not an image, a sound or a video."))
        } else {
            let path = join(to, name);
            let there = self
                .browser_mut(root)
                .entries
                .as_ref()
                .is_some_and(|es| es.iter().any(|e| e.path == path));
            there.then(|| format!("{path} is there already: rename or delete it first."))
        };
        match why {
            Some(w) => {
                self.set_status(&w, true);
                false
            }
            None => true,
        }
    }

    /// Files on this machine put into the folder `to` of `root`, a piece at a time.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn upload_paths(&mut self, root: &str, to: &str, paths: Vec<std::path::PathBuf>) {
        for p in paths {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let size = match std::fs::metadata(&p) {
                Ok(m) if m.is_file() => m.len(),
                Ok(_) => continue,
                Err(e) => {
                    self.set_status(&format!("Cannot read {}: {e}", p.display()), true);
                    continue;
                }
            };
            if self.may_put(root, to, &name) {
                self.transfers.put(root, &join(to, &name), size, Source::Path(p));
            }
        }
    }

    /// Files chosen in the browser put into the folder `to` of `root`, a piece at a time.
    #[cfg(target_arch = "wasm32")]
    pub(super) fn upload_blobs(&mut self, root: &str, to: &str, picked: Vec<crate::webfile::Picked>) {
        for p in picked {
            if self.may_put(root, to, &p.name) {
                self.transfers
                    .put(root, &join(to, &p.name), p.size, Source::Blob(p.handle));
            } else {
                crate::webfile::forget(p.handle);
            }
        }
    }

    /// Files (a folder: the files in it) got from `root` onto this machine: natively one into the file chosen in a
    /// Save dialog, several into a folder chosen (keeping their folders); in the browser each given to it to save.
    pub(super) fn download(&mut self, root: &str, paths: Vec<String>) {
        let entries: Vec<FileEntry> = self.browser_mut(root).entries.clone().unwrap_or_default();
        // each file, with the path it keeps below where it goes
        let mut files: Vec<(String, String)> = Vec::new();
        for p in &paths {
            let top = parent_of(p);
            let below = |f: &str| f.strip_prefix(top).map_or(f, |r| r.trim_start_matches('/')).to_string();
            match entries.iter().find(|e| &e.path == p) {
                Some(e) if e.dir => files.extend(
                    entries
                        .iter()
                        .filter(|f| !f.dir && f.path.starts_with(&format!("{p}/")))
                        .map(|f| (f.path.clone(), below(&f.path))),
                ),
                _ => files.push((p.clone(), below(p))),
            }
        }
        if files.is_empty() {
            self.set_status("Nothing to download: the folder is empty.", false);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = crate::save::imp::save_dir(&self.shell.settings.save_dir);
            if let [(path, _)] = files.as_slice() {
                let Some(to) = rfd::FileDialog::new()
                    .set_title("Download from the engine")
                    .set_directory(dir)
                    .set_file_name(name_of(path))
                    .save_file()
                else {
                    return;
                };
                self.transfers.get(
                    root,
                    path,
                    Sink::Path {
                        to,
                        free: false,
                        file: None,
                    },
                );
            } else {
                let Some(into) = rfd::FileDialog::new()
                    .set_title("Download into a folder")
                    .set_directory(dir)
                    .pick_folder()
                else {
                    return;
                };
                for (path, below) in files {
                    let to = below.split('/').fold(into.clone(), |p, part| p.join(part));
                    self.transfers.get(
                        root,
                        &path,
                        Sink::Path {
                            to,
                            free: true,
                            file: None,
                        },
                    );
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        for (path, _) in files {
            self.transfers.get(root, &path, Sink::Memory(Vec::new()));
        }
    }

    /// The Image tab's Download (or Save copy): the original file, as the engine keeps it, into the folder Save copy
    /// uses (in the browser, given to it to save). Answers false where the picture is not a file the engine can give
    /// (not from Inputs or Outputs, or an engine before protocol 17).
    pub(super) fn download_original(&mut self, shown: &str) -> bool {
        let Some((root, path)) = shown.split_once('/') else {
            return false;
        };
        if !(root == INPUT || root == OUTPUT) || !self.transfers_supported() {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let sink = Sink::Path {
            to: crate::save::imp::save_dir(&self.shell.settings.save_dir).join(name_of(path)),
            free: true,
            file: None,
        };
        #[cfg(target_arch = "wasm32")]
        let sink = Sink::Memory(Vec::new());
        self.transfers.get(root, path, sink);
        true
    }

    /// Under a browser's header: the transfers of its folder under way, each with its bar and buttons.
    pub(super) fn transfers_panel(&mut self, ui: &mut egui::Ui, root: &str) {
        let mut asks = Vec::new();
        for t in self.transfers.list.iter().filter(|t| t.root == root) {
            ui.horizontal(|ui| {
                let verb = match t.is_put() {
                    true => "Uploading",
                    false if t.play => "Loading",
                    false => "Downloading",
                };
                let gap = ui.spacing().item_spacing.x;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let cancel = if t.is_put() {
                        "Stop, and delete what has come"
                    } else {
                        "Stop, and delete what has been saved"
                    };
                    if ui.add(theme::ghost("Cancel")).on_hover_text(cancel).clicked() {
                        asks.push(Ask::Cancel(t.id));
                    }
                    match t.state {
                        State::Running => {
                            if ui
                                .add(theme::ghost("Stop"))
                                .on_hover_text("Stop for now: Resume carries on from here")
                                .clicked()
                            {
                                asks.push(Ask::Stop(t.id));
                            }
                        }
                        State::Paused | State::Failed(_) => {
                            if ui.add(theme::ghost("Resume")).clicked() {
                                asks.push(Ask::Resume(t.id));
                            }
                        }
                        State::Waiting => {}
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.label(RichText::new(verb).size(11.5).color(theme::faint()));
                        ui.add(egui::Label::new(RichText::new(name_of(&t.path)).size(12.0)).truncate())
                            .on_hover_text(&t.path);
                    });
                });
            });
            let frac = if t.size > 0 { t.done as f32 / t.size as f32 } else { 0.0 };
            let text = RichText::new(said(t)).size(11.0);
            let text = if matches!(t.state, State::Failed(_)) {
                text.color(theme::err_text())
            } else {
                text
            };
            ui.add(
                egui::ProgressBar::new(frac)
                    .desired_width(ui.available_width())
                    .desired_height(16.0)
                    .text(text),
            )
            .on_hover_text(said(t));
            ui.add_space(4.0);
        }
        for a in asks {
            match a {
                Ask::Stop(id) => self.transfers.pause(id),
                Ask::Resume(id) => self.transfers.resume(id),
                Ask::Cancel(id) => self.transfers.cancel(id, self.conn.as_mut()),
            }
        }
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}
