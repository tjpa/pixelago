//! The console (the status bar's Console button): what the engine and the app said, newest last, over the lower part
//! of the canvas. The engine's lines come from its log file while this app runs it (native), or else over the
//! connection (protocol 10's watch_log: the browser, or an engine started elsewhere); the app adds its own (a run that
//! failed, the engine stopping, an engine it cannot reach). A failed run also puts a card over the canvas, saying
//! which node failed and why, so a failure is seen without reading either.

use std::collections::VecDeque;

use egui::{Color32, Rect, RichText, Sense, Stroke, pos2, vec2};

use super::App;
use super::console_text::{Place, Selection, slice};
use crate::theme;

/// Lines kept (the oldest go first).
const KEEP: usize = 3000;

// (in the browser the app starts no engine; the engine's lines come over the connection)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Engine,
    App,
}

pub struct Line {
    pub from: From,
    pub text: String,
    pub error: bool,
}

pub struct Console {
    pub open: bool,
    pub(super) lines: VecDeque<Line>,
    /// lines gone from the front, so a line keeps its number (this and its place in `lines`) as old ones go
    pub(super) gone: u64,
    /// the text selected in it, and whether the console was pressed last (Ctrl+C and Ctrl+A are then its own)
    pub(super) selected: Option<Selection>,
    pub(super) active: bool,
    /// errors said while it was closed (the button shows them)
    pub unseen: usize,
    /// the engine's next lines are its last ones again (the log was asked for anew), some of which may be here
    pub sent_again: bool,
    /// how far the engine's log has been read, and when to look again
    #[cfg(not(target_arch = "wasm32"))]
    read: u64,
    #[cfg(not(target_arch = "wasm32"))]
    next_read: f64,
    /// its height, a share of the canvas's
    height: f32,
    errors_only: bool,
}

/// A failed run, or an engine that stopped, as the card over the canvas says it.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[derive(Default)]
pub struct Failure {
    pub title: String,
    pub reason: String,
    pub hint: Option<&'static str>,
    /// the engine itself stopped (the card offers to start it again)
    pub ended: bool,
    /// the error as the engine or app put it, and the type of the node it failed in (for a report)
    pub error: String,
    pub node: Option<String>,
    /// the node it is about, and its tab (the card offers to go to it)
    pub at: Option<(u64, u32)>,
    /// the Load image node that lacks a picture, and its tab (the card offers to choose one)
    pub picture: Option<(u64, u32)>,
    /// problems to fix in this tab's workflow: the card follows them, and goes once they are fixed
    pub to_fix: Option<u64>,
    /// a fault worth a report (a run or the engine; not a file that is no workflow): the card offers Send Report…
    pub report: bool,
}

impl Failure {
    /// `error` from the engine, in plainer words where the app knows it (`run_errors`).
    pub fn of(title: String, error: &str, code: Option<&str>) -> Failure {
        let w = super::run_errors::in_words(error, code);
        Failure {
            title,
            reason: w.reason,
            hint: w.hint,
            error: error.to_string(),
            report: w.report,
            ..Default::default()
        }
    }

    /// A file that cannot be opened as a workflow, said plainly (the reader's words go to the console): `damaged`, one
    /// Pixelago wrote (it carries the format's mark) that no longer reads; else another program's file, or no JSON.
    pub fn not_a_workflow(name: Option<&str>, error: &str, damaged: bool) -> Failure {
        Failure {
            title: format!("Cannot open {}", name.unwrap_or("the file")),
            reason: if damaged {
                "This Pixelago workflow is damaged and can't be read. The console says where."
            } else {
                "This isn't a Pixelago workflow. Pixelago opens workflows and images it saved."
            }
            .into(),
            error: error.to_string(),
            ..Default::default()
        }
    }
}

impl Default for Console {
    fn default() -> Console {
        Console {
            open: false,
            lines: VecDeque::new(),
            gone: 0,
            selected: None,
            active: false,
            unseen: 0,
            sent_again: false,
            #[cfg(not(target_arch = "wasm32"))]
            read: 0,
            #[cfg(not(target_arch = "wasm32"))]
            next_read: 0.0,
            height: 0.45,
            errors_only: false,
        }
    }
}

/// An engine line as shown: without the program's name, which its log puts before each.
pub(super) fn bare(line: &str) -> &str {
    line.strip_prefix("pixelago-server: ").unwrap_or(line)
}

/// Whether an engine line reports something gone wrong: the engine marks its error lines (protocol 21), so its words
/// are not read.
fn is_error(line: &str) -> bool {
    pixelago_protocol::is_error_line(line)
}

impl Console {
    /// Adds `text` (each of its lines), from `from`.
    pub fn push(&mut self, from: From, text: &str, error: bool) {
        // (the same app note twice in a row once: a status said again)
        if from == From::App && self.lines.back().is_some_and(|l| l.from == From::App && l.text == text) {
            return;
        }
        if error && !self.open {
            self.unseen += 1;
        }
        for t in text.lines() {
            self.lines.push_back(Line {
                from,
                text: t.to_string(),
                error,
            });
        }
        while self.lines.len() > KEEP {
            self.lines.pop_front();
            self.gone += 1;
        }
    }

    /// What the engine said, as the console holds it (for a report when this app did not start the engine).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn engine_lines(&self) -> Vec<String> {
        self.lines
            .iter()
            .filter(|l| l.from == From::Engine)
            .map(|l| l.text.clone())
            .collect()
    }

    /// Removes the last app note when it is an error that was not one after all (no engine answered yet, and the app
    /// is starting its own, or waiting for it to load).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn drop_last(&mut self) {
        if self.lines.back().is_some_and(|l| l.from == From::App && l.error) {
            self.lines.pop_back();
            // (the next line takes its number)
            let next = self.gone + self.lines.len() as u64;
            if self.selected.is_some_and(|s| s.range().1.line >= next) {
                self.selected = None;
            }
            self.unseen = self.unseen.saturating_sub(1);
        }
    }

    /// The engine was started again (its log begins anew).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn engine_started(&mut self) {
        self.read = 0;
        self.push(From::App, "Starting the engine…", false);
    }

    /// Lines the engine sent over the connection (protocol 10). After a reconnect the engine sends its last lines
    /// again: those up to the last one already shown are skipped.
    pub fn engine_sent(&mut self, lines: &[String]) {
        // (only then: a line the same as the last one is another line)
        let again = std::mem::take(&mut self.sent_again);
        let lines: Vec<&str> = lines.iter().map(|l| bare(l)).collect();
        let last = self
            .lines
            .iter()
            .rev()
            .find(|l| again && l.from == From::Engine)
            .map(|l| l.text.clone());
        let from = match last {
            Some(last) => lines.iter().rposition(|l| *l == last).map_or(0, |i| i + 1),
            None => 0,
        };
        for l in &lines[from..] {
            self.push(From::Engine, l, is_error(l));
        }
    }

    /// The engine's new lines now (it stopped: its last words before the app's).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_engine_now(&mut self, path: &std::path::Path, now: f64) {
        self.next_read = 0.0;
        self.read_engine(path, now);
    }

    /// The engine's new lines, from its log at `path` (every half second).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_engine(&mut self, path: &std::path::Path, now: f64) {
        use std::io::{Read, Seek, SeekFrom};
        if now < self.next_read {
            return;
        }
        self.next_read = now + 0.5;
        let Ok(len) = std::fs::metadata(path).map(|m| m.len()) else {
            return;
        };
        // (shorter than what was read: started again)
        if len < self.read {
            self.read = 0;
        }
        if len == self.read {
            return;
        }
        // (at most the last 256 KB of a long log)
        let from = self.read.max(len.saturating_sub(256 * 1024));
        let Ok(mut f) = std::fs::File::open(path) else { return };
        let mut bytes = Vec::new();
        if f.seek(SeekFrom::Start(from)).is_err() || f.take(len - from).read_to_end(&mut bytes).is_err() {
            return;
        }
        // whole lines only: a line still being written is read when it ends
        let Some(end) = bytes.iter().rposition(|b| *b == b'\n') else {
            return;
        };
        self.read = from + end as u64 + 1;
        for line in String::from_utf8_lossy(&bytes[..end]).lines() {
            let line = line.trim_end();
            if line.is_empty() {
                continue;
            }
            self.push(From::Engine, bare(line), is_error(line));
        }
    }

    /// The lines shown, with their numbers.
    pub(super) fn shown(&self) -> impl DoubleEndedIterator<Item = (u64, &Line)> {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, l)| (self.gone + i as u64, l))
            .filter(|(_, l)| !self.errors_only || l.error)
    }

    fn text(&self) -> String {
        self.shown()
            .map(|(_, l)| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The selected text, of the lines shown (None: nothing is selected).
    pub(super) fn selected_text(&self) -> Option<String> {
        let sel = self.selected?;
        let parts: Vec<&str> = self
            .shown()
            .filter_map(|(n, l)| sel.part(n, &l.text).map(|(r, _)| slice(&l.text, r)))
            .collect();
        let text = parts.join("\n");
        (!text.is_empty()).then_some(text)
    }

    /// Selects every line shown.
    pub(super) fn select_all(&mut self) {
        let first = self.shown().next().map(|(n, _)| Place { line: n, col: 0 });
        let last = self.shown().next_back().map(|(n, l)| Place {
            line: n,
            col: l.text.chars().count(),
        });
        self.selected = first.zip(last).map(|(anchor, head)| Selection { anchor, head });
    }

    pub(super) fn clear(&mut self) {
        self.gone += self.lines.len() as u64;
        self.lines.clear();
        self.selected = None;
    }
}

impl App {
    /// Once a frame: the engine's new lines, while this app runs it.
    pub(super) fn console_frame(&mut self, now: f64) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.shell.local.is_some() || self.shell.ended {
            self.console
                .read_engine(&crate::settings::dir().join("engine.log"), now);
        }
        let _ = now;
    }

    /// The status bar's Console button (with how many errors came while it was closed).
    pub(super) fn console_button(&mut self, ui: &mut egui::Ui) {
        let r = ui.add(crate::theme::selectable(
            self.console.open,
            RichText::new("Console").size(12.0),
        ));
        if self.console.unseen > 0 {
            let at = pos2(r.rect.right() - 3.0, r.rect.top() + 3.0);
            ui.painter().circle_filled(at, 3.5, theme::ERR);
        }
        if r.clicked() {
            self.toggle_console();
        }
    }

    /// Opens the console, or closes it (the Console button, View → Console, its key).
    pub(super) fn toggle_console(&mut self) {
        self.console.open = !self.console.open;
        self.console.active = false;
        self.console.unseen = 0;
    }

    /// The console over the canvas's lower part (`canvas`: the canvas's rectangle).
    pub(super) fn console_ui(&mut self, ctx: &egui::Context, canvas: Rect) {
        if !self.console.open {
            return;
        }
        let h = (canvas.height() * self.console.height)
            .clamp(120.0_f32.min(canvas.height()), (canvas.height() - 48.0).max(120.0));
        let rect = Rect::from_min_max(pos2(canvas.left(), canvas.bottom() - h), canvas.right_bottom());
        let mut close = false;
        egui::Area::new(egui::Id::new("console"))
            .order(egui::Order::Middle)
            .fixed_pos(rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(rect);
                let (_, back) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
                let _ = back;
                let p = ui.painter();
                p.add(
                    egui::Shadow {
                        offset: [0, -2],
                        blur: 12,
                        spread: 0,
                        color: Color32::from_black_alpha(60),
                    }
                    .as_shape(rect, 0),
                );
                p.rect_filled(rect, 0.0, theme::panel());
                p.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, theme::hair_strong()));
                // its top edge: dragged to make it taller or shorter
                let grip = ui.interact(
                    Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 5.0)),
                    egui::Id::new("console grip"),
                    Sense::drag(),
                );
                if grip.hovered() || grip.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if grip.dragged()
                    && let Some(y) = ui.ctx().pointer_interact_pos().map(|p| p.y)
                {
                    self.console.height = ((canvas.bottom() - y) / canvas.height()).clamp(0.15, 0.92);
                }
                let inner = rect.shrink2(vec2(12.0, 0.0));
                let head = Rect::from_min_max(
                    pos2(inner.left(), rect.top() + 4.0),
                    pos2(inner.right(), rect.top() + 34.0),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(head)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.label(
                            RichText::new("Console")
                                .font(theme::semibold(12.5))
                                .color(theme::text()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui.add(theme::ghost("Close")).clicked() {
                                close = true;
                            }
                            #[cfg(not(target_arch = "wasm32"))]
                            {
                                let log = crate::settings::dir().join("engine.log");
                                if log.is_file()
                                    && ui
                                        .add(theme::ghost("Open Log"))
                                        .on_hover_text(log.display().to_string())
                                        .clicked()
                                {
                                    ui.ctx()
                                        .open_url(egui::OpenUrl::new_tab(format!("file://{}", log.display())));
                                }
                            }
                            let selected = self.console.selected_text();
                            if ui
                                .add(theme::ghost("Copy"))
                                .on_hover_text(if selected.is_some() {
                                    "Copy the selected text"
                                } else {
                                    "Copy every line shown"
                                })
                                .clicked()
                            {
                                ui.ctx().copy_text(selected.unwrap_or_else(|| self.console.text()));
                            }
                            if ui.add(theme::ghost("Clear")).clicked() {
                                self.console.clear();
                            }
                            ui.checkbox(
                                &mut self.console.errors_only,
                                RichText::new("Errors only").size(12.0).color(theme::text_body()),
                            );
                        });
                    },
                );
                let body = Rect::from_min_max(
                    pos2(inner.left(), head.bottom() + 2.0),
                    pos2(inner.right(), rect.bottom() - 6.0),
                );
                ui.painter()
                    .hline(rect.x_range(), head.bottom() + 1.5, Stroke::new(1.0, theme::hair()));
                ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    if self.console.shown().next().is_none() {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(if self.console.errors_only {
                                "No errors."
                            } else {
                                "Nothing yet."
                            })
                            .color(theme::faint()),
                        );
                        return;
                    }
                    self.console.lines_ui(ui);
                });
            });
        if close {
            self.console.open = false;
            self.console.active = false;
        }
    }

    /// The card over the canvas saying what failed (`below`: the bars it goes under).
    pub(super) fn failure_card(&mut self, ctx: &egui::Context, canvas: Rect, below: f32) {
        let Some(f) = &self.failure else { return };
        // (it would draw over the report window, which is about it)
        #[cfg(not(target_arch = "wasm32"))]
        if self.report.is_some() {
            return;
        }
        let w = 520.0_f32.min(canvas.width() - 32.0);
        let at = pos2((canvas.center().x - w / 2.0).round(), below + 10.0);
        let (mut dismiss, mut console) = (false, false);
        let node = f.at.filter(|at| self.is_there(*at));
        let mut go = false;
        let picture = f.picture.filter(|at| self.connected && self.is_there(*at));
        let mut choose = false;
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut report = false;
        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut restart = false;
        egui::Area::new(egui::Id::new("failure"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(theme::panel())
                    .stroke(Stroke::new(1.0, theme::ERR_EDGE))
                    .corner_radius(8)
                    .shadow(egui::Shadow {
                        offset: [0, 3],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(90),
                    })
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 12,
                        top: 10,
                        bottom: 10,
                    })
                    .show(ui, |ui| {
                        ui.set_width(w - 26.0);
                        ui.horizontal(|ui| {
                            theme::dot(ui, theme::ERR, 4.0);
                            ui.label(RichText::new(&f.title).font(theme::semibold(13.5)).color(theme::text()));
                        });
                        ui.add_space(2.0);
                        ui.label(RichText::new(&f.reason).size(12.5).color(theme::text_body()));
                        if let Some(h) = f.hint {
                            ui.label(RichText::new(h).size(12.0).color(theme::muted()));
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            #[cfg(not(target_arch = "wasm32"))]
                            if f.ended && ui.add(theme::primary("Restart Engine")).clicked() {
                                restart = true;
                            }
                            if picture.is_some() && ui.add(theme::primary("Choose Image…")).clicked() {
                                choose = true;
                            }
                            if node.is_some() && ui.button("Show Node").clicked() {
                                go = true;
                            }
                            // (the console says no more of what is to fix in the workflow)
                            if !self.console.open && f.to_fix.is_none() && ui.button("Show Console").clicked() {
                                console = true;
                            }
                            #[cfg(not(target_arch = "wasm32"))]
                            if f.report
                                && ui
                                    .add(theme::ghost("Send Report…"))
                                    .on_hover_text(
                                        "Shows what a report would hold; nothing is sent until you choose to",
                                    )
                                    .clicked()
                            {
                                report = true;
                            }
                            if ui.add(theme::ghost("Dismiss")).clicked() {
                                dismiss = true;
                            }
                        });
                    });
            });
        if choose && let Some(at) = picture {
            self.choose_image(ctx, at);
        }
        if go && let Some(node) = node {
            self.go_to(node);
        }
        if console {
            self.console.open = true;
            self.console.unseen = 0;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if report {
            self.open_report();
        }
        #[cfg(target_arch = "wasm32")]
        let _ = report;
        if dismiss || restart {
            self.failure = None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if restart {
            let now = ctx.input(|i| i.time);
            self.start_engine(now);
        }
        let _ = restart;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_sent_again_after_a_reconnect_are_not_shown_twice() {
        let mut c = Console::default();
        let l = |s: &str| s.to_string();
        c.engine_sent(&[l("job 1: started"), l("job 1: done in 2.00 s")]);
        c.push(From::App, "Done in 2.10 s.", false);
        // a reconnect: the engine sends its last lines again, then the new ones
        c.sent_again = true;
        c.engine_sent(&[l("job 1: started"), l("job 1: done in 2.00 s"), l("job 2: started")]);
        c.engine_sent(&[l("pixelago-server: error: job 2: failed: out of memory")]);
        let texts: Vec<(bool, String)> = c
            .lines
            .iter()
            .map(|x| (x.from == From::Engine, x.text.clone()))
            .collect();
        assert_eq!(
            texts,
            vec![
                (true, l("job 1: started")),
                (true, l("job 1: done in 2.00 s")),
                (false, l("Done in 2.10 s.")),
                (true, l("job 2: started")),
                (true, l("error: job 2: failed: out of memory")),
            ]
        );
        assert!(c.lines.back().unwrap().error, "a failure is marked an error");
        // (sent again as it was: known, though shown without the program's name)
        c.sent_again = true;
        c.engine_sent(&[l("pixelago-server: error: job 2: failed: out of memory")]);
        assert_eq!(c.lines.len(), 5);
        // (said twice, with no reconnect between: two lines)
        c.engine_sent(&[l("pixelago-server: error: job 2: failed: out of memory")]);
        assert_eq!(c.lines.len(), 6);
        // (by the engine's mark, not by its words: a line that only says "failed" or "error" is no error)
        c.engine_sent(&[l("pixelago-server: job 3: 0 errors, nothing failed")]);
        assert!(!c.lines.back().unwrap().error);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn the_engine_log_is_read_by_whole_lines_and_from_its_start_again() {
        let dir = std::env::temp_dir().join(format!("pixelago-console-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("engine.log");
        let mut c = Console::default();
        std::fs::write(&log, "pixelago-server: listening on ws://127.0.0.1:8190\npixelago-server: error: job 1: failed in EncodeText (node 2): CUDA: out of memory\npart").unwrap();
        c.read_engine(&log, 0.0);
        let texts: Vec<&str> = c.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "listening on ws://127.0.0.1:8190",
                "error: job 1: failed in EncodeText (node 2): CUDA: out of memory"
            ]
        );
        assert!(!c.lines[0].error && c.lines[1].error);
        assert_eq!(c.unseen, 1);
        // the rest of the half-written line, once it ends
        std::fs::write(&log, "pixelago-server: listening on ws://127.0.0.1:8190\npixelago-server: error: job 1: failed in EncodeText (node 2): CUDA: out of memory\npartly\n").unwrap();
        c.read_engine(&log, 1.0);
        assert_eq!(c.lines.back().unwrap().text, "partly");
        // started again: a shorter log, read from its start
        std::fs::write(&log, "pixelago-server: x\n").unwrap();
        c.read_engine(&log, 2.0);
        assert_eq!(c.lines.back().unwrap().text, "x");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn running_out_of_gpu_memory_is_said_plainly() {
        let f = Failure::of(
            "Encode text failed".into(),
            "CUDA: DriverError(CUDA_ERROR_OUT_OF_MEMORY, \"out of memory\")",
            Some("out_of_memory"),
        );
        assert_eq!(f.reason, "The GPU ran out of memory.");
        assert!(f.hint.is_some());
        // (by its code, not its words: a message that only mentions memory is said as it is)
        let f = Failure::of("x".into(), "out of memory? no", Some("node"));
        assert_eq!(f.reason, "Out of memory? no.");
    }

    #[test]
    fn a_selection_copies_its_part_and_stays_with_its_lines() {
        let mut c = Console::default();
        c.push(From::Engine, "first line", false);
        c.push(From::Engine, "é broke", true);
        c.push(From::Engine, "third line", false);
        let at = |line, col| Place { line, col };
        // (dragged upwards: the same text)
        c.selected = Some(Selection {
            anchor: at(2, 5),
            head: at(0, 6),
        });
        assert_eq!(c.selected_text().unwrap(), "line\né broke\nthird");
        c.errors_only = true;
        assert_eq!(c.selected_text().unwrap(), "é broke", "a hidden line is not copied");
        c.errors_only = false;
        c.selected = Some(Selection {
            anchor: at(1, 0),
            head: at(1, 1),
        });
        // more lines than are kept: the old go, and the selection with its own
        for i in 0..KEEP - 2 {
            c.push(From::Engine, &format!("line {i}"), false);
        }
        assert_eq!(c.gone, 1);
        assert_eq!(c.selected_text().unwrap(), "é");
        c.push(From::Engine, "one more", false);
        assert_eq!(c.selected_text(), None);
        c.select_all();
        assert_eq!(c.selected_text().unwrap(), c.text());
        c.clear();
        c.push(From::Engine, "after", false);
        assert_eq!(c.selected_text(), None);
    }
}
