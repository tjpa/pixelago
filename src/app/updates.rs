//! Newer versions of Pixelago (native): a check a few seconds after start and then once a day (unless Preferences,
//! System, Updates turns it off), an "Update available" button in the status bar when there is one, and a window with
//! its notes. Where the app can replace itself (an AppImage, the tarball's folder, or the Windows zip's: `installer`),
//! Install downloads the new version, checks it, puts it in place (on Windows as the app quits), and offers to restart
//! into it; Preferences can go back to the version before. Elsewhere (a build run from its folder) the window links to
//! the package to download.
//! Nothing is downloaded unless the person asks, and nothing is replaced while a job runs.

use std::path::PathBuf;

use egui::{RichText, vec2};

use super::App;
use crate::installer::{self, Download, Install};
use crate::theme;
use crate::update::{self, Available, Check};

/// How long after start the first check runs (the app's own start comes first), and between checks.
const FIRST: f64 = 5.0;
const EVERY: f64 = 24.0 * 3600.0;

/// The update check's state, and an install under way.
#[derive(Default)]
pub struct Updates {
    check: Option<Check>,
    /// when the next check runs (0: not set yet)
    next: f64,
    /// a newer version there is a package of for this installation
    pub available: Option<Available>,
    /// the window about it is open
    pub open: bool,
    /// what the last check found, in words (shown in Preferences)
    pub said: String,
    /// the new version downloading
    download: Option<Download>,
    /// installed and waiting for a restart: the program to start, and its version
    pub ready: Option<(PathBuf, String)>,
    /// why the last install or going back failed
    pub error: String,
}

impl Updates {
    /// Asks for a check now (Preferences' "Check now").
    pub fn check_now(&mut self) {
        self.next = f64::MIN_POSITIVE;
    }
}

/// MB, for the window.
fn mb(b: u64) -> f64 {
    b as f64 / (1024.0 * 1024.0)
}

impl App {
    /// Starts a check when one is due, takes in its answer, and swaps a finished download in.
    pub(super) fn updates_frame(&mut self, ctx: &egui::Context, now: f64) {
        if self.shell.updates.next == 0.0 {
            let u = &mut self.shell.updates;
            u.next = now + FIRST;
            // (the first frame: one staged and waiting for a quit (Windows), and why the last update failed)
            u.ready = installer::waiting();
            if let Some(e) = installer::startup() {
                u.said = format!("The last update was not installed: {e}");
                u.error = e;
                // (its window opens with the reason once the check offers the version again)
                u.open = true;
                let said = u.said.clone();
                self.set_status(&said, true);
            }
        }
        let u = &mut self.shell.updates;
        if let Some(c) = &u.check
            && let Some(r) = c.poll()
        {
            u.check = None;
            match r {
                // (an update already installed and waiting for the restart is not offered again)
                Ok(Some(a)) if u.ready.as_ref().is_some_and(|(_, v)| *v == a.version) => {}
                Ok(Some(a)) => {
                    u.said = format!("Pixelago {} is available (this is {}).", a.version, update::VERSION);
                    u.available = Some(a);
                }
                Ok(None) => {
                    u.said = format!("Pixelago {} is the newest version.", update::VERSION);
                    u.available = None;
                }
                Err(e) => u.said = format!("The last check failed: {e}"),
            }
        }
        if u.check.is_none() && now >= u.next && (self.shell.settings.check_updates || u.next == f64::MIN_POSITIVE) {
            u.next = now + EVERY;
            u.said = "Checking…".into();
            u.check = Some(Check::start());
        }
        // a finished download: put it in place (the running copy keeps running from where it was moved to)
        if let Some(p) = u.download.as_ref().map(Download::progress)
            && let Some(r) = p.result
        {
            u.download = None;
            let a = u.available.clone();
            match (r, installer::installation(), a) {
                (Ok(staged), Some(inst), Some(a)) => match if installer::DEFERRED {
                    installer::defer_swap(&inst, &staged, &a.version, update::VERSION)
                } else {
                    installer::swap(&inst, &staged, &a.version, update::VERSION)
                } {
                    Ok(program) => {
                        #[cfg(target_os = "linux")]
                        if matches!(inst, Install::AppImage(_)) {
                            crate::desktop_entry_for(&program);
                        }
                        u.ready = Some((program, a.version.clone()));
                        u.available = None;
                        u.said = if installer::DEFERRED {
                            format!(
                                "Pixelago {} is ready: it is put in place when you restart or quit.",
                                a.version
                            )
                        } else {
                            format!("Pixelago {} is installed: restart to use it.", a.version)
                        };
                    }
                    Err(e) => u.error = e,
                },
                (Err(e), _, _) => u.error = e,
                _ => u.error = "the installation changed while the update downloaded".into(),
            }
        }
        // (a check or download in flight wakes the app now and then, so its progress shows)
        if u.check.is_some() || u.download.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        } else if self.shell.settings.check_updates {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64((u.next - now).clamp(1.0, 3600.0)));
        }
    }

    /// The status bar's update button: "Update available", or "Restart to update" once one is installed.
    pub(super) fn update_button(&mut self, ui: &mut egui::Ui) {
        let u = &self.shell.updates;
        let (text, tip) = match (&u.ready, &u.available) {
            (Some((_, v)), _) => (
                "Restart to update",
                format!("Pixelago {v} is installed; restart to use it"),
            ),
            (None, Some(a)) => (
                "Update available",
                format!("Pixelago {} is available (this is {})", a.version, update::VERSION),
            ),
            _ => return,
        };
        let r = ui
            .add(egui::Button::new(RichText::new(text).size(12.0).color(theme::accent_text())).frame(false))
            .on_hover_text(tip);
        if r.clicked() {
            self.shell.updates.open = !self.shell.updates.open;
        }
    }

    /// Whether a job is running (an update is not put in place, nor the app restarted, while one does).
    fn job_running(&self) -> bool {
        self.runs.running.is_some()
    }

    /// Restarts into `program`: the session and window are stored and the engine stopped first, so the new version
    /// finds them as they were and its own engine can start.
    pub(super) fn restart_into(&mut self, ctx: &egui::Context, program: PathBuf) {
        self.write_session(None, f64::MAX, true);
        // (the new version takes this window's place among the stored sessions: let go before it starts)
        crate::settings::hand_session_over();
        let _ = crate::settings::save_window(&self.shell.window);
        self.stop_engine();
        // (Windows: the swap waits for this process to end, and starts the program itself)
        let started = if installer::DEFERRED {
            installer::apply_after_exit(true)
        } else {
            installer::launch(&program)
        };
        match started {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                crate::settings::take_session_back();
                self.shell.updates.error = e
            }
        }
    }

    /// The window about the newer version: its notes, and Install (or Download), then Restart.
    pub(super) fn update_window(&mut self, ctx: &egui::Context) {
        let u = &self.shell.updates;
        if !u.open || (u.available.is_none() && u.ready.is_none()) {
            return;
        }
        let inst = installer::installation();
        let busy = self.job_running();
        let progress = u.download.as_ref().map(Download::progress);
        let (available, ready, error) = (u.available.clone(), u.ready.clone(), u.error.clone());
        let title = match (&ready, &available) {
            (Some((_, v)), _) => format!("Pixelago {v}"),
            (None, Some(a)) => format!("Pixelago {}", a.version),
            _ => return,
        };
        let mut open = true;
        let (mut close, mut install, mut restart, mut stop) = (false, false, false, false);
        let shown = egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                let body = |ui: &mut egui::Ui, t: &str| ui.add(egui::Label::new(RichText::new(t).color(theme::text_body())).wrap());
                let small = |ui: &mut egui::Ui, t: &str| ui.add(egui::Label::new(RichText::new(t).color(theme::muted()).size(12.0)).wrap());
                if let Some((_, v)) = &ready {
                    let what = if installer::DEFERRED { "is ready" } else { "is installed" };
                    body(ui, &format!("Pixelago {v} {what}. Restart to use it; this is still {} until then.", update::VERSION));
                    if busy {
                        ui.add_space(6.0);
                        small(ui, "A job is running: restart when it has finished.");
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        restart = ui.add_enabled(!busy, theme::primary("Restart now")).clicked();
                        let later = if installer::DEFERRED { "It is put in place when you quit Pixelago, and starts the next time you open it" } else { "It starts the next time you open Pixelago" };
                        close = ui.add(theme::ghost("Later")).on_hover_text(later).clicked();
                    });
                    return;
                }
                let Some(a) = &available else { return };
                let when = if a.date.is_empty() { String::new() } else { format!(", released {}", a.date) };
                body(ui, &format!("A newer Pixelago{when}. This is {}.", update::VERSION));
                if !a.notes.trim().is_empty() {
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(a.notes.trim()).color(theme::text_body()).size(12.5)).wrap());
                    });
                }
                ui.add_space(10.0);
                if let Some(p) = &progress {
                    let f = if p.total > 0 { p.done as f32 / p.total as f32 } else { 0.0 };
                    ui.add(egui::ProgressBar::new(f).desired_width(ui.available_width()).text(format!("Downloading {:.0} of {:.0} MB", mb(p.done), mb(p.total))));
                    ui.add_space(6.0);
                    if ui.add(theme::ghost("Stop")).on_hover_text("What has come is kept: Install carries on from it").clicked() {
                        stop = true;
                    }
                    return;
                }
                if !error.is_empty() {
                    ui.add(egui::Label::new(RichText::new(format!("The update was not installed: {error}.")).color(theme::err_text()).size(12.0)).wrap());
                    ui.add_space(6.0);
                }
                match &inst {
                    Some(i) => {
                        let what = match i {
                            Install::AppImage(_) => "this AppImage",
                            Install::Folder(_) => "this installation",
                        };
                        small(ui, &format!("Install downloads it ({:.0} MB), checks it, and puts it in place of {what}, keeping this version to go back to (Preferences, About, Updates).", mb(a.package.size)));
                        if busy {
                            small(ui, "A job is running: install when it has finished.");
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            install = ui.add_enabled(!busy, theme::primary("Install")).clicked();
                            if ui.add(theme::ghost("Download")).on_hover_text(&a.package.url).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(&a.package.url));
                            }
                            close = ui.add(theme::ghost("Later")).clicked();
                        });
                    }
                    None => {
                        let what = match update::kind() {
                            "linux-appimage" => "the AppImage: replace this one with it",
                            "linux-tarball" => "the package: unpack it and run its install.sh",
                            _ => "the package: unpack it over this one",
                        };
                        small(ui, &format!("Download {what} ({:.0} MB).", mb(a.package.size)));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.add(theme::primary("Download")).on_hover_text(&a.package.url).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(&a.package.url));
                            }
                            close = ui.add(theme::ghost("Later")).clicked();
                        });
                    }
                }
            });
        crate::theme::close_hover(ctx, &shown);
        let u = &mut self.shell.updates;
        if stop && let Some(d) = &u.download {
            d.stop();
        }
        if install && let (Some(i), Some(a)) = (inst, available) {
            u.error.clear();
            u.download = Some(Download::start(i, a.package.clone(), a.version.clone()));
        }
        if !open || close {
            u.open = false;
        }
        if restart && let Some((program, _)) = ready {
            self.restart_into(ctx, program);
        }
    }

    /// Preferences, About, Updates: going back to the version the last update replaced, when it is still kept.
    pub(super) fn go_back_ui(&mut self, ui: &mut egui::Ui) {
        let (Some(inst), Some(r)) = (installer::installation(), installer::record()) else {
            return;
        };
        // (only from the installation that update made, and before a newer one is waiting)
        if inst.path() != r.current || self.shell.updates.ready.is_some() {
            return;
        }
        let busy = self.job_running();
        // (after going back, the version kept is the newer one: returning to it is the same swap)
        let verb = if update::newer(&r.previous_version, &r.version) {
            "Return to"
        } else {
            "Go back to"
        };
        let b = ui
            .add_enabled(!busy, egui::Button::new(format!("{verb} {}", r.previous_version)))
            .on_hover_text(format!(
                "Puts Pixelago {} back in place of {} and restarts; {} is kept, to return to the same way",
                r.previous_version, r.version, r.version
            ));
        if b.clicked() {
            let back = if installer::DEFERRED {
                installer::defer_back(&inst, &r)
            } else {
                installer::go_back(&inst, &r)
            };
            match back {
                Ok(program) => {
                    #[cfg(target_os = "linux")]
                    if matches!(inst, Install::AppImage(_)) {
                        crate::desktop_entry_for(&program);
                    }
                    self.restart_into(ui.ctx(), program);
                }
                Err(e) => self.shell.updates.error = e,
            }
        }
    }
}
