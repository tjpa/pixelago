//! The "Report a problem" window (native): opened from the failure card or the Help menu, it asks what happened, shows
//! all else the report holds, and sends it only on Send Report (`report`). After sending it shows the report's id.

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
            // (a node by its type: the name it was given is the person's own words)
            failure_title: f
                .map(|f| {
                    f.node
                        .as_ref()
                        .map_or_else(|| f.title.clone(), |k| format!("{k} failed"))
                })
                .unwrap_or_default(),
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

    /// The window: a note, the rest of the report as it would be sent, Send Report; then its id.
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
        let preview = (screen.y - 400.0).clamp(60.0, 240.0);
        let shown = egui::Window::new("Report a problem")
            .id(egui::Id::new(WINDOW))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -20.0))
            .show(ctx, |ui| {
                ui.set_width(width);
                let small = |ui: &mut egui::Ui, t: &str, c| ui.add(egui::Label::new(RichText::new(t).color(c).size(12.0)).wrap());
                let head = |ui: &mut egui::Ui, t: &str| ui.label(RichText::new(t).font(theme::semibold(12.5)).color(theme::text()));
                if let Some(Ok(id)) = &d.result {
                    head(ui, "Report sent. Thank you.");
                    ui.add_space(4.0);
                    small(ui, &format!("Your reference is {id}. Mention it if you contact us about this problem."), theme::text_body());
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Copy Reference").clicked() {
                            ui.ctx().copy_text(id.clone());
                        }
                        close = ui.add(theme::primary("Close")).clicked();
                    });
                    return;
                }
                if let Some(Err(e)) = &d.result {
                    small(ui, &format!("The report wasn't sent: {e}."), theme::err_text());
                    ui.add_space(8.0);
                }
                head(ui, "What happened?");
                ui.add_space(2.0);
                // (a long note scrolls in its three rows)
                egui::ScrollArea::vertical().id_salt("note").auto_shrink(false).max_height(62.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut d.note)
                            .margin(crate::theme::FIELD_MARGIN)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .hint_text("What you were doing, and what went wrong (optional)"),
                    );
                });
                ui.add_space(10.0);
                head(ui, "Sent with your report");
                small(
                    ui,
                    "Details of your computer, the workflow's node types and the engine's recent messages, to help us find the cause. Your pictures, prompts and model file names are left out.",
                    theme::text_body(),
                );
                ui.add_space(6.0);
                egui::Frame::NONE.fill(theme::field()).corner_radius(6).inner_margin(8).show(ui, |ui| {
                    egui::ScrollArea::both().id_salt("report").max_height(preview).auto_shrink([false, true]).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&d.preview).font(theme::mono(11.5)).color(theme::text_body())).selectable(true).extend());
                    });
                });
                ui.add_space(8.0);
                small(ui, "Reports go to pixelago.com and are kept for 90 days.", theme::muted());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if d.sending.is_some() {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new("Sending…").color(theme::muted()));
                    } else {
                        send = ui.add(theme::primary(if d.result.is_some() { "Try Again" } else { "Send Report" })).clicked();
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
