//! The bundled engine's first start (native): a small window asks for what it needs before it can start, one thing
//! at a time. First the models folder (any models folder found on the machine is offered), then an NVIDIA driver the
//! engine can run on (it can only be named, not fetched), then, if the machine has no CUDA 13 libraries, whether to
//! fetch them (with the download's progress). Each can be put off; the engine then waits.

use egui::{RichText, vec2};

use super::App;
use super::shell::Setup;
use crate::theme;

impl App {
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
                Some(Err(_)) => {}
                None => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        if self.shell.setup == Setup::None {
            return;
        }
        let mut close = false;
        let mut chosen: Option<String> = None;
        let mut fetch = false;
        let mut stop = false;
        let title = match self.shell.setup {
            Setup::Models => "Your models folder",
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
                ui.set_max_width(460.0);
                match self.shell.setup {
                    Setup::Models => {
                        ui.label(RichText::new("The engine reads models from a folder on this machine, with a subfolder for each kind: diffusion_models, text_encoders, vae, loras… A models folder you already use with another image tool works as it is.").color(theme::text_body()));
                        ui.add_space(8.0);
                        let found = crate::bundle::models_folders();
                        if !found.is_empty() {
                            theme::section(ui, "Found on this machine");
                            for p in found {
                                ui.horizontal(|ui| {
                                    ui.add(egui::Label::new(RichText::new(p.display().to_string()).font(theme::mono(11.5)).color(theme::text())).truncate());
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button("Use this").clicked() {
                                            chosen = Some(p.display().to_string());
                                        }
                                    });
                                });
                            }
                            ui.add_space(6.0);
                        }
                        ui.horizontal(|ui| {
                            if ui.add(theme::primary("Choose a folder…")).clicked()
                                && let Some(d) = rfd::FileDialog::new().set_title("Your models folder").pick_folder()
                            {
                                chosen = Some(d.display().to_string());
                            }
                            if ui.add(theme::ghost("Not now")).clicked() {
                                close = true;
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new("You can change it later in Preferences, Engine.").color(theme::faint()).size(11.5));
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
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.add(theme::primary("Check again")).clicked() {
                                again = true;
                            }
                            if ui.add(theme::ghost("Not now")).clicked() {
                                close = true;
                            }
                        });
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
                                ui.add_space(6.0);
                                if ui.add(theme::ghost("Stop")).on_hover_text("What has come is kept, and the download carries on from it").clicked() {
                                    stop = true;
                                }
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
                                ui.horizontal(|ui| {
                                    if ui.add(theme::primary(again)).clicked() {
                                        fetch = true;
                                    }
                                    if ui.add(theme::ghost("Not now")).clicked() {
                                        close = true;
                                    }
                                });
                            }
                            None => {
                                ui.horizontal(|ui| {
                                    if ui.add(theme::primary(&format!("Download {}", mb(crate::cuda_fetch::total())))).clicked() {
                                        fetch = true;
                                    }
                                    if ui.add(theme::ghost("Not now")).clicked() {
                                        close = true;
                                    }
                                });
                                ui.add_space(4.0);
                                ui.label(RichText::new("Or install CUDA 13 yourself and restart Pixelago.").color(theme::faint()).size(11.5));
                            }
                        }
                    }
                    Setup::None => {}
                }
            });
        if let Some(dir) = chosen {
            self.shell.settings.models_dir = dir;
            self.store_settings();
            self.shell.setup = Setup::None;
            self.start_engine(now);
        }
        if again {
            self.shell.setup = Setup::None;
            self.start_engine(now);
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
