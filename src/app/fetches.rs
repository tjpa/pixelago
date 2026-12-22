//! Model files the engine fetches from an address itself (protocol 18): "Fetch" in the Models tab opens a window for
//! an address, a model folder and a name; the engine's fetches are shown under the Models header, each with its bar
//! and Stop, Resume and Cancel; and the models a graph needs are fetched the same way (`models`). The engine keeps the
//! queue, so a fetch carries on with the app closed, and every frontend of the engine sees the same list.

use egui::{RichText, vec2};
use pixelago_protocol::{ClientMsg, Feature, FetchItem, FetchState};

use super::App;
use super::files::{MODEL_FOLDERS, base_of, bytes};
use crate::theme;

/// The "Fetch from an address" window.
#[derive(Default)]
pub struct FetchForm {
    url: String,
    folder: String,
    name: String,
    /// the name was typed (else it follows the address)
    named: bool,
    focus: bool,
    /// the number of the fetch sent, waiting for the engine's word
    sent: Option<u64>,
    error: Option<String>,
}

/// What a click in the panel asks for.
enum Ask {
    Stop(String),
    Resume(FetchItem),
    Cancel(String),
}

/// The file name an address ends in ("" if none).
pub fn name_in(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let last = path.rsplit('/').next().unwrap_or("");
    if path.matches('/').count() < 3 {
        return String::new();
    }
    last.replace("%20", " ")
}

/// The address to fetch: a Hugging Face file page's address becomes its file's.
pub fn fetchable(url: &str) -> String {
    let url = url.trim();
    match url.strip_prefix("https://huggingface.co/") {
        Some(rest) if rest.contains("/blob/") => {
            format!("https://huggingface.co/{}", rest.replacen("/blob/", "/resolve/", 1))
        }
        _ => url.to_string(),
    }
}

/// What is wrong with an address, if anything (the engine fetches from https, or plain http on its own machine).
fn address_problem(url: &str) -> Option<&'static str> {
    if url.is_empty() {
        return Some("Paste the address of a .safetensors file.");
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let host = rest.split(['/', ':']).next().unwrap_or("");
        if !matches!(host, "127.0.0.1" | "localhost" | "[") {
            return Some("The address must start with https://");
        }
    } else if !url.starts_with("https://") {
        return Some("The address must start with https://");
    }
    None
}

/// What a fetch's bar says.
fn said(f: &FetchItem) -> String {
    let of = match f.size {
        Some(s) if s > 0 => format!("{} of {}", bytes(f.done), bytes(s)),
        _ => bytes(f.done),
    };
    match f.state {
        FetchState::Waiting => format!("Waiting · {of}"),
        FetchState::Resuming => format!("Carrying on · {of}"),
        FetchState::Fetching => match f.size {
            Some(s) if f.rate > 0 && s > f.done => {
                format!(
                    "{of} · {}/s · {}",
                    bytes(f.rate),
                    super::transfers::left((s - f.done) as f64 / f.rate as f64)
                )
            }
            _ => of,
        },
        FetchState::Stopped => format!("Stopped · {of}"),
        FetchState::Done => "Fetched".into(),
        FetchState::Failed => f.error.clone().unwrap_or_else(|| "Failed".into()),
        FetchState::Unknown => of,
    }
}

/// Under way in the engine (not stopped or ended).
pub fn under_way(f: &FetchItem) -> bool {
    matches!(
        f.state,
        FetchState::Waiting | FetchState::Resuming | FetchState::Fetching
    )
}

impl App {
    /// The engine fetches models itself (protocol 18).
    pub(super) fn fetch_supported(&self) -> bool {
        self.connected && pixelago_protocol::supports(self.protocol, Feature::Fetch)
    }

    /// The engine fetches models, and this connection may ask it to.
    pub(super) fn engine_fetches(&self) -> bool {
        self.fetch_supported() && self.files.write == Some(true)
    }

    /// Asks the engine for its fetches, and to say as they change (on its hello).
    pub(super) fn watch_fetches(&mut self) {
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::WatchFetches);
        }
    }

    /// Asks the engine to fetch `path` (in the models folder) from `url`; answers the number of the message.
    pub(super) fn fetch_model(&mut self, path: &str, url: &str, size: Option<u64>, sha256: Option<String>) -> u64 {
        let Some(c) = &mut self.conn else { return 0 };
        c.send(&ClientMsg::Fetch {
            path: path.into(),
            url: url.into(),
            size,
            sha256,
        })
    }

    /// The engine's fetches: what ended is said (and a fetched one taken off the list), the window closed once its
    /// fetch is in the list.
    pub(super) fn on_fetches(&mut self, items: Vec<FetchItem>) {
        let was = std::mem::take(&mut self.files.fetches);
        for f in &items {
            let before = was.iter().find(|w| w.path == f.path);
            let new = before.is_none_or(|w| w.state != f.state);
            match f.state {
                FetchState::Done => {
                    if new {
                        self.set_status(&format!("Fetched {}.", base_of(&f.path)), false);
                    }
                    if let Some(c) = &mut self.conn
                        && self.files.write == Some(true)
                    {
                        c.send(&ClientMsg::StopFetch {
                            path: f.path.clone(),
                            forget: false,
                        });
                    }
                }
                FetchState::Failed if new && before.is_some() => {
                    let why = f.error.as_deref().unwrap_or("failed");
                    self.set_status(&format!("{}: {why}", base_of(&f.path)), true);
                }
                _ => {}
            }
        }
        if let Some(form) = &self.files.fetch_form
            && form.sent.is_some()
            && items.iter().any(|f| f.path == join(&form.folder, &form.name))
        {
            self.files.fetch_form = None;
        }
        self.files.fetches = items;
    }

    /// An error the engine answered the window's fetch with (answers whether it was that).
    pub(super) fn fetch_refused(&mut self, re: Option<u64>, message: &str) -> bool {
        match &mut self.files.fetch_form {
            Some(form) if re.is_some() && form.sent == re => {
                form.sent = None;
                form.error = Some(message.to_string());
                true
            }
            _ => false,
        }
    }

    /// Opens the "Fetch from an address" window, for the folder `to` ("" at the top).
    pub(super) fn open_fetch_form(&mut self, to: &str) {
        let folder = if MODEL_FOLDERS
            .iter()
            .any(|f| to == *f || to.starts_with(&format!("{f}/")))
        {
            to.to_string()
        } else {
            MODEL_FOLDERS[0].to_string()
        };
        self.files.fetch_form = Some(FetchForm {
            folder,
            focus: true,
            ..Default::default()
        });
    }

    /// The "Fetch from an address" window, when open.
    pub(super) fn fetch_window(&mut self, ctx: &egui::Context) {
        if self.files.fetch_form.is_none() {
            return;
        }
        // the model folders and the folders in them
        let mut folders: Vec<String> = MODEL_FOLDERS.iter().map(|f| f.to_string()).collect();
        if let Some(es) = &self.files.models.entries {
            for e in es.iter().filter(|e| e.dir) {
                if MODEL_FOLDERS.iter().any(|f| e.path.starts_with(&format!("{f}/"))) {
                    folders.push(e.path.clone());
                }
            }
        }
        folders.sort();
        let taken: Vec<String> = self
            .files
            .models
            .entries
            .iter()
            .flatten()
            .map(|e| e.path.clone())
            .collect();
        let fetching: Vec<String> = self.files.fetches.iter().map(|f| f.path.clone()).collect();
        let can = self.engine_fetches();
        let form = self.files.fetch_form.as_mut().expect("form");
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        let shown = egui::Window::new("Fetch a model from an address")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new("Address").size(11.5).color(theme::muted()));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut form.url)
                        .margin(crate::theme::FIELD_MARGIN)
                        .hint_text("https://…/model.safetensors")
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut form.focus) {
                    r.request_focus();
                }
                if r.changed() {
                    form.error = None;
                    if !form.named {
                        form.name = name_in(&fetchable(&form.url));
                    }
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Folder").size(11.5).color(theme::muted()));
                        egui::ComboBox::from_id_salt("fetch-folder")
                            .width(160.0)
                            .selected_text(form.folder.as_str())
                            .show_ui(ui, |ui| {
                                for f in &folders {
                                    if ui.add(theme::selectable(*f == form.folder, f.as_str())).clicked() {
                                        form.folder = f.clone();
                                        form.error = None;
                                    }
                                }
                            });
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Name").size(11.5).color(theme::muted()));
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut form.name)
                                .margin(crate::theme::FIELD_MARGIN)
                                .hint_text("model.safetensors")
                                .desired_width(f32::INFINITY),
                        );
                        if r.changed() {
                            form.named = !form.name.is_empty();
                            form.error = None;
                        }
                    });
                });
                // what stops it, if anything
                let url = fetchable(&form.url);
                let name = form.name.trim();
                let path = join(&form.folder, name);
                let problem: Option<String> = if !can {
                    Some("Read only: enter the engine's access token to change its files.".into())
                } else if let Some(p) = address_problem(&url) {
                    (!form.url.trim().is_empty()).then(|| p.to_string())
                } else if name.is_empty() {
                    Some("Give the file a name.".into())
                } else if !name.to_lowercase().ends_with(".safetensors") || name.contains('/') {
                    Some("Models are .safetensors files: the name must end in .safetensors.".into())
                } else if taken.contains(&path) {
                    Some(format!("{path} is there already."))
                } else if fetching.contains(&path) {
                    Some(format!("{path} is in the fetch list already."))
                } else {
                    None
                };
                ui.add_space(4.0);
                let note = form.error.clone().or(problem.clone());
                match &note {
                    Some(n) => ui.label(RichText::new(n).size(11.5).color(theme::err_text())),
                    None => ui.label(
                        RichText::new("The engine fetches it, carrying on if cut off, and checks that it is a model.")
                            .size(11.5)
                            .color(theme::faint()),
                    ),
                };
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let ready = problem.is_none() && address_problem(&url).is_none() && form.sent.is_none();
                    if ui.add_enabled(ready, theme::primary("Fetch")).clicked() || (enter && ready) {
                        go = true;
                    }
                    if ui.add(theme::ghost("Cancel")).clicked() {
                        cancel = true;
                    }
                    if form.sent.is_some() {
                        ui.spinner();
                    }
                });
            });
        crate::theme::close_hover(ctx, &shown);
        if !open || cancel {
            self.files.fetch_form = None;
            return;
        }
        if go {
            let (url, path) = (fetchable(&form.url), join(&form.folder, form.name.trim()));
            form.error = None;
            let id = self.fetch_model(&path, &url, None, None);
            if let Some(form) = &mut self.files.fetch_form {
                form.sent = Some(id);
            }
        }
    }

    /// Under the Models header: the engine's fetches, each with its bar and buttons.
    pub(super) fn fetches_panel(&mut self, ui: &mut egui::Ui) {
        if self.files.fetches.is_empty() {
            return;
        }
        let write = self.files.write == Some(true);
        let mut asks = Vec::new();
        for f in self.files.fetches.iter().filter(|f| f.state != FetchState::Done) {
            ui.horizontal(|ui| {
                let gap = ui.spacing().item_spacing.x;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.add_enabled_ui(write, |ui| {
                        if f.state == FetchState::Failed {
                            if ui
                                .add(theme::ghost("Clear"))
                                .on_hover_text("Take it off the list")
                                .clicked()
                            {
                                asks.push(Ask::Cancel(f.path.clone()));
                            }
                        } else if ui
                            .add(theme::ghost("Cancel"))
                            .on_hover_text("Stop, and delete what has come")
                            .clicked()
                        {
                            asks.push(Ask::Cancel(f.path.clone()));
                        }
                        if under_way(f) {
                            if ui
                                .add(theme::ghost("Stop"))
                                .on_hover_text("Stop for now: Resume carries on from here")
                                .clicked()
                            {
                                asks.push(Ask::Stop(f.path.clone()));
                            }
                        } else {
                            let label = if f.state == FetchState::Failed {
                                "Retry"
                            } else {
                                "Resume"
                            };
                            if ui.add(theme::ghost(label)).clicked() {
                                asks.push(Ask::Resume(f.clone()));
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.label(RichText::new("Fetching").size(11.5).color(theme::faint()));
                        ui.add(egui::Label::new(RichText::new(base_of(&f.path)).size(12.0)).truncate())
                            .on_hover_text(format!("{}\nfrom {}", f.path, f.url));
                    });
                });
            });
            let frac = match f.size {
                Some(s) if s > 0 => f.done as f32 / s as f32,
                _ => 0.0,
            };
            let text = RichText::new(said(f)).size(11.0);
            let text = if f.state == FetchState::Failed {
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
            .on_hover_text(said(f));
            ui.add_space(4.0);
        }
        for a in asks {
            match a {
                Ask::Stop(path) => self.stop_fetch(&path, false),
                Ask::Cancel(path) => self.stop_fetch(&path, true),
                Ask::Resume(f) => {
                    self.fetch_model(&f.path, &f.url, f.size, f.sha256);
                }
            }
        }
    }

    fn stop_fetch(&mut self, path: &str, forget: bool) {
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::StopFetch {
                path: path.into(),
                forget,
            });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_names_its_file() {
        assert_eq!(
            name_in("https://example.org/a/b/model.safetensors?download=true"),
            "model.safetensors"
        );
        assert_eq!(
            name_in("https://example.org/my%20lora.safetensors#x"),
            "my lora.safetensors"
        );
        assert_eq!(name_in("https://example.org"), "");
        assert_eq!(
            fetchable(" https://huggingface.co/o/r/blob/main/v/x.safetensors "),
            "https://huggingface.co/o/r/resolve/main/v/x.safetensors"
        );
        assert_eq!(fetchable("https://example.org/blob/x"), "https://example.org/blob/x");
    }

    #[test]
    fn addresses_are_https_or_this_machine() {
        assert!(address_problem("https://example.org/x.safetensors").is_none());
        assert!(address_problem("http://127.0.0.1:8000/x.safetensors").is_none());
        assert!(address_problem("http://localhost/x.safetensors").is_none());
        assert!(address_problem("http://example.org/x.safetensors").is_some());
        assert!(address_problem("ftp://example.org/x").is_some());
        assert!(address_problem("").is_some());
    }
}
