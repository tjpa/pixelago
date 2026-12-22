//! The "Send a report" window (native): opened from the failure card, it shows the whole report as it would be sent,
//! takes an optional note, and sends it only on Send (`report`). After sending it shows the report's id.

use egui::{RichText, vec2};
use serde_json::Value;

use super::App;
use crate::report::{self, Facts, Send};
use crate::theme;

/// The window's id.
const WINDOW: &str = "send a report";

/// A report being looked over, sent, or sent.
pub struct Draft {
    /// the report without the note (added when it is sent)
    report: Value,
    /// what the window shows of it
    preview: String,
    note: String,
    sending: Option<Send>,
    /// the id it was given, or why it was not sent
    result: Option<Result<String, String>>,
}

impl App {
    /// What the app knows about this failure and this machine.
    fn report_facts(&self) -> Facts {
        let f = self.failure.as_ref();
        let local = self.shell.local.is_some() || f.is_some_and(|f| f.ended);
        let cuda = match (local, crate::bundle::find()) {
            (false, _) => "not known (an engine this app did not start)".to_string(),
            (true, None) => "not known (the engine is started by its own command)".to_string(),
            (true, Some(_)) => match crate::bundle::cuda() {
                crate::bundle::Cuda::System => "the system's libraries".to_string(),
                crate::bundle::Cuda::Folder(p) if p == crate::bundle::cuda_dir() => "fetched by the app".to_string(),
                crate::bundle::Cuda::Folder(p) => format!("installed at {}", p.display()),
                crate::bundle::Cuda::Missing => "missing".to_string(),
            },
        };
        // the engine's log when this app started it (its own words), else what the console holds from it
        let log: Vec<String> = match local
            .then(|| std::fs::read_to_string(crate::settings::dir().join("engine.log")).ok())
            .flatten()
        {
            Some(t) => t
                .lines()
                .map(|l| l.strip_prefix("pixelago-server: ").unwrap_or(l).to_string())
                .collect(),
            None => self.console.engine_lines(),
        };
        Facts {
            engine: self.engine.clone(),
            engine_started_here: local,
            gpu: self.shell.gpu.0.clone(),
            gpu_driver: self.shell.gpu.1.clone(),
            renderer: self.shell.renderer.clone(),
            vram_total: self.system.as_ref().and_then(|s| s.vram_total),
            ram_total: self.system.as_ref().map(|s| s.ram_total),
            cuda,
            failure_title: f.map(|f| f.title.clone()).unwrap_or_default(),
            failure_error: f.map(|f| f.error.clone()).unwrap_or_default(),
            failure_node: f.and_then(|f| f.node.clone()),
            engine_ended: f.is_some_and(|f| f.ended),
            nodes: self.tab().graph.nodes.iter().map(|n| n.kind.clone()).collect(),
            log,
        }
    }

    /// Opens the window with the report of the failure on the card.
    pub(super) fn open_report(&mut self) {
        let report = report::build(&self.report_facts(), "");
        let mut shown = report.clone();
        if let Some(o) = shown.as_object_mut() {
            o.remove("note");
        }
        let preview = serde_json::to_string_pretty(&shown).unwrap_or_default();
        self.report = Some(Draft {
            report,
            preview,
            note: String::new(),
            sending: None,
            result: None,
        });
    }

    /// The window: the report as it would be sent, a note, Send; then its id.
    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.report else { return };
        if let Some(r) = d.sending.as_ref().and_then(Send::poll) {
            d.sending = None;
            d.result = Some(r);
        }
        if d.sending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let mut open = true;
        let (mut send, mut close) = (false, false);
        // sizes from the screen, never from the room left in the window: a part sized by that room and the window
        // sized by its parts made each other taller with every frame drawn
        let screen = ctx.content_rect().size();
        let width = (screen.x - 48.0).clamp(280.0, 620.0);
        let preview = (screen.y - 340.0).clamp(80.0, 320.0);
        let shown = egui::Window::new("Send a report")
            .id(egui::Id::new(WINDOW))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                let small = |ui: &mut egui::Ui, t: &str, c| ui.add(egui::Label::new(RichText::new(t).color(c).size(12.0)).wrap());
                match &d.result {
                    Some(Ok(id)) => {
                        ui.label(RichText::new("Sent. Thank you.").font(theme::semibold(13.5)).color(theme::text()));
                        ui.add_space(4.0);
                        small(ui, &format!("Its id is {id}: quote it if you write about this failure."), theme::text_body());
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Copy Id").clicked() {
                                ui.ctx().copy_text(id.clone());
                            }
                            close = ui.add(theme::primary("Close")).clicked();
                        });
                        return;
                    }
                    Some(Err(e)) => {
                        small(ui, &format!("The report was not sent: {e}."), theme::err_text());
                        ui.add_space(6.0);
                    }
                    None => {}
                }
                small(
                    ui,
                    "This is everything the report holds. It goes to pixelago.com and is kept for 90 days. It has no images, prompts, model file names or IP addresses; paths in your home folder show as ~.",
                    theme::text_body(),
                );
                ui.add_space(8.0);
                egui::Frame::NONE.fill(theme::field()).corner_radius(6).inner_margin(8).show(ui, |ui| {
                    egui::ScrollArea::both().id_salt("report").max_height(preview).auto_shrink([false, true]).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&d.preview).font(theme::mono(11.5)).color(theme::text_body())).selectable(true).extend());
                    });
                });
                ui.add_space(8.0);
                small(ui, "A note, if you like: what you were doing, or anything unusual. It is sent as you write it.", theme::muted());
                // (a long note scrolls in its three rows)
                egui::ScrollArea::vertical().id_salt("note").auto_shrink(false).max_height(62.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut d.note).margin(crate::theme::FIELD_MARGIN).desired_rows(3).desired_width(f32::INFINITY).hint_text("Optional"));
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if d.sending.is_some() {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new("Sending…").color(theme::muted()));
                    } else {
                        send = ui.add(theme::primary(if d.result.is_some() { "Send Again" } else { "Send" })).clicked();
                        close = ui.add(theme::ghost("Cancel")).clicked();
                    }
                });
            });
        crate::theme::close_hover(ctx, &shown);
        if send {
            let mut r = d.report.clone();
            r["note"] = Value::String(d.note.trim().to_string());
            d.result = None;
            d.sending = Some(Send::start(&r));
        }
        if !open || close {
            self.report = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Test;
    use crate::settings::Settings;

    /// The window keeps its size however often it is drawn (each move of the mouse draws it again), and with a long
    /// note in it, and fits a small screen.
    #[test]
    fn the_report_window_keeps_its_size() {
        for size in [vec2(1400.0, 900.0), vec2(800.0, 500.0)] {
            let ctx = &egui::Context::default();
            crate::theme::apply(ctx);
            let mut a = App::with(
                crate::app::shell::Shell::with(Settings::default()),
                "ws://127.0.0.1:1".into(),
                Test::default(),
            );
            a.open_report();
            let d = a.report.as_mut().unwrap();
            d.preview = "\"a line of the log, as long as they come\"\n".repeat(200);
            let frame = |a: &mut App, k: usize| {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events: vec![egui::Event::PointerMoved(egui::pos2(300.0 + k as f32, 250.0))],
                    ..Default::default()
                };
                let _ = ctx.run_ui(raw, |ui| a.report_window(ui.ctx()));
                ctx.memory(|m| m.area_rect(egui::Id::new(WINDOW)))
                    .unwrap_or(egui::Rect::NOTHING)
            };
            let mut first = egui::Rect::NOTHING;
            for k in 0..60 {
                let r = frame(&mut a, k);
                // (the first frames measure it)
                if k == 3 {
                    first = r;
                }
                assert!(k < 3 || r == first, "frame {k}: {r:?}, was {first:?}");
            }
            a.report.as_mut().unwrap().note = "one more line\n".repeat(40);
            for k in 0..60 {
                frame(&mut a, k);
            }
            let r = frame(&mut a, 60);
            // (its scroll bar may round the width by a part of a pixel)
            let grown = (r.size() - first.size()).abs();
            assert!(
                grown.x < 1.0 && grown.y < 1.0,
                "a long note scrolls: {r:?}, was {first:?}"
            );
            assert!(r.width() <= size.x && r.height() <= size.y, "{r:?} on {size:?}");
        }
    }
}
