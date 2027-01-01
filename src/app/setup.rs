//! The bundled engine's first start (native): a small window asks for what it needs before it can start, one thing
//! at a time. First the models folder (any found on the machine, else a new one in the home folder), then an NVIDIA driver the
//! engine can run on (it can only be named, not fetched), then, if the machine has no CUDA 13 libraries, whether to
//! fetch them (with the download's progress). Each can be put off; the engine then waits.

use super::ask::{Answer, Answers};
use std::path::{Path, PathBuf};

use egui::{RichText, vec2};

use super::App;
use super::shell::Setup;
use crate::theme;

impl App {
    /// Opens the window that asks for the models folder. The home folder is searched once, as it opens.
    pub(super) fn ask_models_folder(&mut self) {
        self.shell.found = crate::bundle::models_folders();
        self.shell.folder_error.clear();
        self.shell.setup = Setup::Models;
        self.set_status("Choose a models folder to start the engine.", false);
    }

    /// The question's contents; answers the folder chosen, and whether it was put off.
    fn models_folder_ui(&self, ui: &mut egui::Ui) -> (Option<PathBuf>, bool) {
        let mut chosen = None;
        let mut close = false;
        ui.label(
            RichText::new(
                "Models are the large files that make the images, often 10 to 50 GB for each kind. Pixelago downloads \
                 the ones you need when you first use them.",
            )
            .color(theme::text_body()),
        );
        ui.add_space(10.0);
        let path = |ui: &mut egui::Ui, p: &Path| {
            let text = RichText::new(crate::bundle::shown_path(p)).font(theme::mono(11.5));
            ui.add(egui::Label::new(text.color(theme::text())).truncate());
        };
        let new = crate::bundle::new_models_folder();
        let found = &self.shell.found;
        if found.is_empty() {
            path(ui, &new);
        } else {
            let mut row = |ui: &mut egui::Ui, p: &Path, first: bool| {
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 26.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let r = if first {
                            ui.add(theme::primary("Use this folder"))
                        } else {
                            ui.button("Use this folder")
                        };
                        if r.clicked() {
                            chosen = Some(p.to_path_buf());
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| path(ui, p));
                    },
                );
            };
            theme::section(ui, "Found on this machine");
            // (a home folder full of them scrolls, so the buttons stay on screen)
            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                for (i, p) in found.iter().enumerate() {
                    row(ui, p, i == 0);
                }
            });
            ui.label(
                RichText::new("Pixelago uses the folder as it is. Nothing in it is moved.")
                    .color(theme::faint())
                    .size(11.5),
            );
            if !found.contains(&new) {
                ui.add_space(6.0);
                theme::section(ui, "Or start a new one");
                row(ui, &new, false);
            }
        }
        if !self.shell.folder_error.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(&self.shell.folder_error).color(theme::err_text()));
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new("You can change it later in Preferences, Engine.")
                .color(theme::faint())
                .size(11.5),
        );
        let row = match found.is_empty() {
            true => Answers::new("Use this folder").cancel("Not now"),
            false => Answers::only("Not now"),
        };
        match row.other("Choose another…").show(ui) {
            Some(Answer::Main) => chosen = Some(new),
            Some(Answer::Other) => {
                let picked = rfd::FileDialog::new().set_title("Choose a models folder").pick_folder();
                chosen = picked.or(chosen.take());
            }
            Some(Answer::Cancel) => close = true,
            None => {}
        }
        (chosen, close)
    }

    /// Keeps `dir` as the models folder, made if it isn't there, and starts the engine; the window stays, saying why,
    /// if it cannot be made.
    fn use_models_folder(&mut self, dir: PathBuf, now: f64) {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.shell.folder_error = format!("Cannot make {}: {e}", crate::bundle::shown_path(&dir));
            return;
        }
        self.shell.settings.models_dir = dir.display().to_string();
        self.store_settings();
        self.shell.setup = Setup::None;
        self.start_engine(now);
    }

    /// Whether the app's own engine waits for a models folder, put off with "Not now".
    fn waits_for_models_folder(&self) -> bool {
        let s = &self.shell.settings;
        self.shell.setup == Setup::None
            && self.shell.local.is_none()
            && self.conn.is_none()
            && s.models_dir.trim().is_empty()
            && s.engine_command.trim().is_empty()
            && crate::bundle::find().is_some()
    }

    /// On an empty canvas while the engine waits for a models folder: a button to choose one.
    pub(super) fn models_folder_button(&mut self, ui: &mut egui::Ui) {
        if !self.tab().graph.nodes.is_empty() || !self.waits_for_models_folder() {
            return;
        }
        let area = ui.max_rect();
        let r = egui::Rect::from_center_size(area.center(), vec2(area.width().min(360.0), 64.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Pixelago needs a folder for its models before it can start.").color(theme::muted()),
                );
                ui.add_space(8.0);
                if ui.add(theme::primary("Choose a models folder")).clicked() {
                    self.ask_models_folder();
                }
            });
        });
    }

    pub(super) fn setup_window(&mut self, ctx: &egui::Context, now: f64) {
        // a finished fetch: start the engine, or say why it failed (the window stays, to try again)
        if let Some(f) = &self.shell.fetch {
            let p = f.progress();
            match p.result {
                Some(Ok(())) => {
                    self.shell.fetch = None;
                    self.shell.setup = Setup::None;
                    self.start_engine(now);
                }
                // (hidden meanwhile)
                Some(Err(_)) => self.shell.setup = Setup::Cuda,
                None => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        if self.shell.setup == Setup::None {
            return;
        }
        let mut close = false;
        let mut chosen: Option<PathBuf> = None;
        let mut fetch = false;
        let (mut stop, mut hide) = (false, false);
        let title = match self.shell.setup {
            Setup::Models => "Where should Pixelago keep its models?",
            Setup::Driver => "NVIDIA driver",
            _ => "NVIDIA's CUDA libraries",
        };
        let mut again = false;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                match self.shell.setup {
                    Setup::Models => {
                        let (folder, no) = self.models_folder_ui(ui);
                        chosen = folder;
                        close = no;
                    }
                    Setup::Driver => {
                        ui.label(RichText::new(&self.shell.driver).color(theme::text_body()));
                        ui.add_space(6.0);
                        let how = if cfg!(windows) {
                            "NVIDIA's driver comes from nvidia.com/drivers or the NVIDIA App."
                        } else {
                            "Your distribution's driver manager installs it; nvidia-smi in a terminal shows the driver in use."
                        };
                        ui.label(RichText::new(how).color(theme::faint()).size(11.5));
                        let answer = Answers::new("Check again").cancel("Not now").show(ui);
                        again = answer == Some(Answer::Main);
                        close = answer == Some(Answer::Cancel);
                    }
                    Setup::Cuda => {
                        let mb = |b: u64| format!("{:.0} MB", b as f64 / 1e6);
                        ui.label(RichText::new("The engine needs NVIDIA's CUDA 13 libraries (cuBLAS and NVRTC), and none were found on this machine.").color(theme::text_body()));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "Pixelago can fetch them from NVIDIA's packages on PyPI ({}), checked against their checksums, into {}. Nothing is installed system-wide; your NVIDIA driver stays as it is.",
                                mb(crate::cuda_fetch::total()),
                                crate::bundle::cuda_dir().display()
                            ))
                            .color(theme::text_body()),
                        );
                        ui.add_space(8.0);
                        match self.shell.fetch.as_ref().map(|f| f.progress()) {
                            Some(p) if p.result.is_none() => {
                                // a thin bar, nearly square-ended, with room above and below
                                let f = (p.done as f32 / p.total.max(1) as f32).clamp(0.0, 1.0);
                                ui.add_space(6.0);
                                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, 1.5, theme::hair_strong());
                                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), 1.5, theme::accent());
                                ui.add_space(10.0);
                                ui.label(RichText::new(format!("{}: {} of {}", p.stage, mb(p.done), mb(p.total))).font(theme::mono(11.0)).color(theme::muted()));
                                let answer = Answers::only("Hide")
                                    .cancel_tip("The download goes on, and the engine starts when it is there")
                                    .other("Stop")
                                    .other_tip("What has come is kept, and the download carries on from it")
                                    .show(ui);
                                stop = answer == Some(Answer::Other);
                                hide = answer == Some(Answer::Cancel);
                            }
                            Some(p) => {
                                if p.stopped {
                                    ui.label(RichText::new(format!("Stopped at {} of {}; what came is kept.", mb(p.done), mb(p.total))).color(theme::muted()));
                                    ui.add_space(4.0);
                                } else if let Some(Err(e)) = &p.result {
                                    ui.label(RichText::new(format!("The download failed: {e}")).color(theme::err_text()));
                                    ui.add_space(4.0);
                                }
                                let again = if p.stopped { "Carry on" } else { "Try again" };
                                let answer = Answers::new(again).cancel("Not now").show(ui);
                                fetch = answer == Some(Answer::Main);
                                close = answer == Some(Answer::Cancel);
                            }
                            None => {
                                ui.label(RichText::new("Or install CUDA 13 yourself and restart Pixelago.").color(theme::faint()).size(11.5));
                                let all = format!("Download {}", mb(crate::cuda_fetch::total()));
                                let answer = Answers::new(&all).cancel("Not now").show(ui);
                                fetch = answer == Some(Answer::Main);
                                close = answer == Some(Answer::Cancel);
                            }
                        }
                    }
                    Setup::None => {}
                }
            });
        if let Some(dir) = chosen {
            self.use_models_folder(dir, now);
        }
        if again {
            self.shell.setup = Setup::None;
            self.start_engine(now);
        }
        if hide {
            self.shell.setup = Setup::None;
            self.set_status(
                "NVIDIA's libraries are being downloaded; the engine starts when they are there.",
                false,
            );
        }
        if stop && let Some(f) = &self.shell.fetch {
            f.stop();
        }
        if fetch {
            self.shell.fetch = Some(crate::cuda_fetch::Fetch::start(
                crate::bundle::cuda_dir(),
                &crate::cuda_fetch::WHEELS,
            ));
        }
        if close {
            self.shell.setup = Setup::None;
            self.shell.fetch = None;
            self.set_status("The engine waits: start it from the Engine menu when ready.", false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{App, Test, shell::Shell};
    use super::Setup;
    use crate::settings::Settings;

    /// A models folder that cannot be made keeps the question open and says why; nothing is kept in the settings.
    #[test]
    fn a_folder_that_cannot_be_made_is_asked_again() {
        let mut a = App::with(
            Shell::with(Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        a.shell.setup = Setup::Models;
        let file = std::env::temp_dir().join(format!("pixelago-setup-{}", std::process::id()));
        std::fs::write(&file, "a file, not a folder").unwrap();
        a.use_models_folder(file.join("models"), 0.0);
        std::fs::remove_file(&file).unwrap();
        assert!(a.shell.setup == Setup::Models);
        assert!(a.shell.folder_error.starts_with("Cannot make "));
        assert!(a.shell.settings.models_dir.is_empty());
    }
}
