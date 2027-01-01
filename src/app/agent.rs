//! The assistant (protocol 14's chat): a conversation with a language model the engine runs, which builds, edits and
//! runs the workflow it was started on with its tools (agent::tools).
//!
//! A turn: the conversation so far goes to the engine as a chat job; its text comes as it is written (the thinking
//! and the answer, shown live); its answer's tool calls are then run one by one on the workflow, each one's result
//! added as a tool turn, and the conversation goes back for the next turn, until an answer calls no tool. A call that
//! waits (a run of the workflow, or removing nodes, which the user confirms) holds the loop until it is done. Stop ends
//! the job running (the model's, or the workflow's run) and the turn.
//!
//! The assistant's edits are the workflow's own: Undo takes them back.

// (a test switch of the native app: PIXELAGO_AGENT_EVAL)
#[cfg(not(target_arch = "wasm32"))]
pub(super) mod eval;
mod tools;

use std::collections::{BTreeMap, VecDeque};

use egui::RichText;
use pixelago_protocol::{ChatMessage, ChatOptions, ClientMsg, Feature, ServerMsg, ToolCall};

use super::App;
use crate::theme;

/// The model's turns at most for one message of the user's (a loop of calls that never ends is stopped there).
const MAX_ROUNDS: u32 = 40;

/// What the panel shows of the conversation.
enum Entry {
    User(String),
    Thinking(String),
    Answer(String),
    /// a call, and what came of it (none while it runs)
    Call {
        text: String,
        result: Option<(String, bool)>,
    },
    Note(String, bool),
}

/// The run of the workflow a run_graph call waits for: the message that asked, its job, and what it made.
pub struct RunWatch {
    sent: u64,
    job: Option<u64>,
    images: Vec<(u32, String)>,
    texts: BTreeMap<u32, String>,
    problems: Vec<String>,
}

impl RunWatch {
    pub fn new(sent: u64) -> RunWatch {
        RunWatch {
            sent,
            job: None,
            images: Vec::new(),
            texts: BTreeMap::new(),
            problems: Vec::new(),
        }
    }
}

/// The model's job: the message that asked, and its job once queued.
struct Asking {
    sent: u64,
    job: Option<u64>,
    thinking: String,
    answer: String,
    started: f64,
}

#[derive(Default)]
pub struct Agent {
    /// the conversation as the model reads it (the system turn added when it is sent)
    msgs: Vec<ChatMessage>,
    log: Vec<Entry>,
    draft: String,
    /// the tab it works on
    tab: Option<u64>,
    asking: Option<Asking>,
    /// the calls of the last answer still to run
    calls: VecDeque<ToolCall>,
    /// the call waiting for a run of the workflow
    pub run: Option<RunWatch>,
    /// the nodes a remove_nodes call waits for the user to confirm removing
    pub confirm: Option<Vec<u32>>,
    /// each node's picture from the last run, by its name in the output folder (view_image's)
    pub pictures: BTreeMap<u32, String>,
    /// every picture the runs of this conversation made (view_image's `file`)
    pub made: Vec<String>,
    rounds: u32,
    /// Stop was asked: the job's end ends the turn
    stopping: bool,
}

impl Agent {
    fn busy(&self) -> bool {
        self.asking.is_some() || self.run.is_some() || self.confirm.is_some() || !self.calls.is_empty()
    }
}

/// A call as the panel shows it: its name and arguments.
fn call_text(c: &ToolCall) -> String {
    let args: Vec<String> = c
        .arguments
        .iter()
        .map(|(k, v)| {
            let v = v.to_string();
            let v = if v.chars().count() > 80 {
                format!("{}…", v.chars().take(80).collect::<String>())
            } else {
                v
            };
            format!("{k}={v}")
        })
        .collect();
    format!("{}({})", c.name, args.join(", "))
}

/// A result as the panel shows it: short, and whether it is an error.
fn result_text(r: &str) -> (String, bool) {
    let v: serde_json::Value = serde_json::from_str(r).unwrap_or_default();
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return (e.to_string(), true);
    }
    if let Some(e) = v.get("errors") {
        return (format!("refused: {e}"), true);
    }
    let s = r.to_string();
    if s.chars().count() > 160 {
        (format!("{}…", s.chars().take(160).collect::<String>()), false)
    } else {
        (s, false)
    }
}

/// An answer's text as the panel lays it out: **bold** and `code` spans as such, the marks dropped (the models write
/// Markdown).
/// A model file as the drop-down shows it: its name, without its folder or ".safetensors".
fn model_name(path: &str) -> &str {
    let base = crate::widgets::base_name(path);
    base.strip_suffix(".safetensors").unwrap_or(base)
}

fn answer_job(text: &str, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let body = egui::TextFormat {
        color,
        font_id: egui::FontId::proportional(13.0),
        ..Default::default()
    };
    let bold = egui::TextFormat {
        color: theme::text(),
        font_id: theme::semibold(13.0),
        ..Default::default()
    };
    let code = egui::TextFormat {
        color,
        font_id: theme::mono(12.0),
        background: theme::raised(),
        ..Default::default()
    };
    let (mut in_bold, mut in_code) = (false, false);
    let mut rest = text;
    loop {
        // the next mark: in code only its end; else a bold mark or a code span's start, whichever comes first
        let next = if in_code {
            rest.find('`').map(|i| (i, 1))
        } else {
            match (rest.find("**"), rest.find('`')) {
                (Some(a), Some(b)) => Some(if a <= b { (a, 2) } else { (b, 1) }),
                (Some(a), None) => Some((a, 2)),
                (None, Some(b)) => Some((b, 1)),
                (None, None) => None,
            }
        };
        let (i, len) = next.unwrap_or((rest.len(), 0));
        let f = if in_code {
            code.clone()
        } else if in_bold {
            bold.clone()
        } else {
            body.clone()
        };
        if i > 0 {
            job.append(&rest[..i], 0.0, f);
        }
        match len {
            0 => break,
            2 => in_bold = !in_bold,
            _ => in_code = !in_code,
        }
        rest = &rest[i + len..];
    }
    job
}

impl App {
    /// The language models the engine has (Qwen3.5-family files among the text encoders).
    fn chat_models(&self) -> Vec<String> {
        self.shared
            .files
            .get("text_encoders")
            .map(|names| {
                names
                    .iter()
                    .filter(|n| matches!(self.shared.families.get(*n), Some(Ok(f)) if f == "Qwen3.5"))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The model the assistant uses: PIXELAGO_AGENT_MODEL (native), else the one chosen, else the assistant's own
    /// fine-tune ("_agent", trained on the assistant's passing conversations), else the largest-sounding of those there
    /// are that is not a prompt expander's fine-tune ("_pe").
    fn chat_model(&self) -> Option<String> {
        let models = self.chat_models();
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(m) = std::env::var("PIXELAGO_AGENT_MODEL") {
            return models.iter().find(|n| n.contains(&m)).cloned();
        }
        let chosen = &self.shell.settings.chat_model;
        if models.contains(chosen) {
            return Some(chosen.clone());
        }
        let general: Vec<&String> = models.iter().filter(|m| !m.contains("_pe")).collect();
        general
            .iter()
            .find(|m| m.contains("_agent"))
            .or_else(|| general.iter().find(|m| m.contains("27b")))
            .or_else(|| general.first())
            .map(|m| m.to_string())
            .or_else(|| models.first().cloned())
    }

    /// Whether a message is the assistant's (its model's job): it goes to `agent_msg`, not to a tab.
    pub(super) fn agent_owns(&self, m: &ServerMsg, re: Option<u64>) -> bool {
        let Some(a) = &self.agent.asking else { return false };
        match m {
            ServerMsg::Queued { .. } | ServerMsg::Error { .. } => re == Some(a.sent),
            ServerMsg::Stopping { job } | ServerMsg::Cancelled { job } => {
                Some(*job) == a.job || re.is_some() && re == Some(a.sent)
            }
            _ => m.job().is_some() && m.job() == a.job,
        }
    }

    /// A message of the assistant's model's job.
    pub(super) fn agent_msg(&mut self, now: f64, m: ServerMsg, _re: Option<u64>) {
        let Some(a) = &mut self.agent.asking else { return };
        match m {
            ServerMsg::Queued { job, .. } => {
                a.job = Some(job);
                // (Stop was asked before the job had a number)
                if self.agent.stopping {
                    self.agent_cancel(job);
                }
            }
            ServerMsg::ChatDelta { thinking, text, .. } => {
                if thinking {
                    a.thinking.push_str(&text);
                } else {
                    a.answer.push_str(&text);
                }
            }
            ServerMsg::ChatDone {
                thinking,
                content,
                calls,
                finished,
                ..
            } => {
                if !thinking.trim().is_empty() {
                    self.agent.log.push(Entry::Thinking(thinking.clone()));
                }
                if !content.trim().is_empty() {
                    self.agent.log.push(Entry::Answer(content.clone()));
                }
                if !finished {
                    self.agent
                        .log
                        .push(Entry::Note("The answer was cut short at its length.".into(), true));
                }
                self.agent.msgs.push(ChatMessage {
                    role: "assistant".into(),
                    content,
                    thinking,
                    calls: calls.clone(),
                    images: Vec::new(),
                });
                self.agent.calls = calls.into();
            }
            ServerMsg::Done { .. } => {
                let secs = now - a.started;
                self.agent.asking = None;
                if self.agent.stopping {
                    self.agent_stopped();
                } else if self.agent.calls.is_empty() {
                    self.set_status(&format!("The assistant answered in {secs:.1} s."), false);
                } else {
                    self.agent_next(now);
                }
            }
            ServerMsg::Failed { error, .. } => {
                self.agent.asking = None;
                self.agent
                    .log
                    .push(Entry::Note(format!("The model failed: {error}"), true));
                self.agent.calls.clear();
                self.agent.stopping = false;
            }
            ServerMsg::Error { message, .. } => {
                self.agent.asking = None;
                self.agent
                    .log
                    .push(Entry::Note(format!("The engine refused: {message}"), true));
                self.agent.calls.clear();
                self.agent.stopping = false;
            }
            ServerMsg::Interrupted { .. } | ServerMsg::Cancelled { .. } => {
                // (what it had written stays shown)
                let (t, ans) = (a.thinking.clone(), a.answer.clone());
                self.agent.asking = None;
                if !t.trim().is_empty() {
                    self.agent.log.push(Entry::Thinking(t));
                }
                let ans = ans.split("<tool_call>").next().unwrap_or("").trim().to_string();
                if !ans.is_empty() {
                    self.agent.log.push(Entry::Answer(ans));
                }
                self.agent_stopped();
            }
            _ => {}
        }
    }

    /// A message of a workflow run the assistant waits for (each goes on to its tab as any run's).
    pub(super) fn agent_watch(&mut self, m: &ServerMsg, re: Option<u64>, now: f64) {
        let Some(w) = &mut self.agent.run else { return };
        match m {
            // (it would wait for as long as the queue is paused: the person may resume it)
            ServerMsg::Queued { .. } if re == Some(w.sent) && self.runs.paused => {
                self.agent.run = None;
                let r = serde_json::json!({
                    "outcome": "queued",
                    "note": "The queue is paused. It runs once the person presses Resume beside Run.",
                });
                self.agent_result(r.to_string(), Vec::new(), now);
            }
            ServerMsg::Queued { job, .. } if re == Some(w.sent) => {
                w.job = Some(*job);
                if self.agent.stopping {
                    self.agent_cancel(*job);
                }
            }
            // (the engine took no job: nothing more comes)
            ServerMsg::Error { message, .. } if re == Some(w.sent) => {
                self.agent.run = None;
                let r = serde_json::json!({"outcome": "failed", "error": message, "node": null});
                self.agent_result(r.to_string(), Vec::new(), now);
            }
            _ if m.job().is_none() || m.job() != w.job => {}
            ServerMsg::Text { node, text, .. } => {
                w.texts.insert(*node, text.clone());
            }
            ServerMsg::Rejected { errors, .. } => w.problems.extend(errors.iter().cloned()),
            ServerMsg::Done { ms, .. } => {
                let w = self.agent.run.take().unwrap();
                let r = if w.problems.is_empty() {
                    self.agent.pictures = w.images.iter().cloned().collect();
                    self.agent.made.extend(w.images.iter().map(|(_, f)| f.clone()));
                    serde_json::json!({
                        "outcome": "done",
                        "seconds": (*ms as f64 / 100.0).round() / 10.0,
                        "images": w.images.iter().map(|(n, f)| serde_json::json!({"node": n, "file": f})).collect::<Vec<_>>(),
                        "texts": w.texts.iter().map(|(n, t)| serde_json::json!({"node": n, "text": t})).collect::<Vec<_>>(),
                    })
                } else {
                    serde_json::json!({"outcome": "rejected", "problems": w.problems})
                };
                self.agent_result(r.to_string(), Vec::new(), now);
            }
            ServerMsg::Failed { error, node, .. } => {
                self.agent.run = None;
                let r = serde_json::json!({"outcome": "failed", "error": error, "node": node});
                self.agent_result(r.to_string(), Vec::new(), now);
            }
            ServerMsg::Interrupted { .. } | ServerMsg::Cancelled { .. } => {
                self.agent.run = None;
                if self.agent.stopping {
                    self.agent_result(r#"{"outcome": "stopped by the user"}"#.into(), Vec::new(), now);
                } else {
                    self.agent_result(r#"{"outcome": "stopped"}"#.into(), Vec::new(), now);
                }
            }
            _ => {}
        }
    }

    /// A picture of a run the assistant waits for.
    pub(super) fn agent_image(&mut self, node: u32, file: &str) {
        if let Some(w) = &mut self.agent.run
            && w.job.is_some()
            && w.job == self.runs.current
        {
            w.images.push((node, file.to_string()));
        }
    }

    /// The connection ended: what the assistant waited for will not come.
    pub(super) fn agent_forget(&mut self) {
        if self.agent.busy() {
            self.agent.asking = None;
            self.agent.run = None;
            self.agent.confirm = None;
            self.agent.calls.clear();
            self.agent.stopping = false;
            self.agent.log.push(Entry::Note(
                "The engine's connection ended: the turn stopped.".into(),
                true,
            ));
        }
    }

    /// Sends the user's message and starts a turn.
    fn agent_send(&mut self, now: f64) {
        let text = self.agent.draft.trim().to_string();
        if text.is_empty() || self.agent.busy() {
            return;
        }
        self.agent.draft.clear();
        if self.agent.tab.is_none_or(|t| self.tab_index(t).is_none()) {
            self.agent.tab = Some(self.here());
        }
        self.agent.log.push(Entry::User(text.clone()));
        self.agent.msgs.push(ChatMessage {
            role: "user".into(),
            content: text,
            ..Default::default()
        });
        self.agent.rounds = 0;
        self.agent_ask(now);
    }

    /// Sends the conversation for the model's next turn.
    fn agent_ask(&mut self, now: f64) {
        let Some(model) = self.chat_model() else {
            self.agent
                .log
                .push(Entry::Note("There is no language model in text_encoders.".into(), true));
            return;
        };
        if self.agent.rounds >= MAX_ROUNDS {
            self.agent.log.push(Entry::Note(
                format!("Stopped after {MAX_ROUNDS} turns of the model's without an answer."),
                true,
            ));
            return;
        }
        self.agent.rounds += 1;
        let mut messages = vec![ChatMessage {
            role: "system".into(),
            content: tools::SYSTEM.into(),
            ..Default::default()
        }];
        messages.extend(self.agent.msgs.iter().cloned());
        let m = ClientMsg::Chat {
            model,
            messages,
            tools: tools::TOOLS.iter().map(|t| t.to_string()).collect(),
            options: ChatOptions {
                effort: Some("medium".into()),
                ..Default::default()
            },
            label: "Assistant".into(),
        };
        match &mut self.conn {
            Some(c) if self.connected => {
                let sent = c.send(&m);
                self.agent.asking = Some(Asking {
                    sent,
                    job: None,
                    thinking: String::new(),
                    answer: String::new(),
                    started: now,
                });
            }
            _ => self
                .agent
                .log
                .push(Entry::Note("Not connected to the engine.".into(), true)),
        }
    }

    /// Runs the answer's calls in turn, until one waits or none is left; then asks for the next turn.
    fn agent_next(&mut self, now: f64) {
        while let Some(c) = self.agent.calls.pop_front() {
            let Some(tab) = self.agent.tab.filter(|t| self.tab_index(*t).is_some()) else {
                self.agent.calls.clear();
                self.agent.log.push(Entry::Note(
                    "The workflow's tab was closed: the turn stopped.".into(),
                    true,
                ));
                return;
            };
            self.agent.log.push(Entry::Call {
                text: call_text(&c),
                result: None,
            });
            match self.lend(tab, |a| a.tool(&c.name, &c.arguments, now)) {
                tools::Out::Now(r, images) => self.agent_tool_turn(r, images),
                tools::Out::Later => return,
            }
        }
        self.agent_ask(now);
    }

    /// A call's result: the tool's turn, and what the panel shows of it.
    fn agent_tool_turn(&mut self, r: String, images: Vec<String>) {
        if let Some(Entry::Call { result, .. }) = self.agent.log.last_mut() {
            *result = Some(result_text(&r));
        }
        self.agent.msgs.push(ChatMessage {
            role: "tool".into(),
            content: r,
            images,
            ..Default::default()
        });
    }

    /// A waiting call's result: the loop goes on (or ends, if Stop was asked).
    fn agent_result(&mut self, r: String, images: Vec<String>, now: f64) {
        self.agent_tool_turn(r, images);
        if self.agent.stopping {
            self.agent_stopped();
        } else {
            self.agent_next(now);
        }
    }

    /// The turn was stopped: the calls not run get results that say so (each call needs one), and the loop ends.
    fn agent_stopped(&mut self) {
        self.agent.stopping = false;
        for c in std::mem::take(&mut self.agent.calls) {
            self.agent.msgs.push(ChatMessage {
                role: "tool".into(),
                content: format!(r#"{{"error": "not run: the user stopped the turn before {}"}}"#, c.name),
                ..Default::default()
            });
        }
        self.agent.log.push(Entry::Note("Stopped.".into(), false));
    }

    /// Stop: the job running ends (the model's or the workflow's run), then the turn.
    fn agent_stop(&mut self, now: f64) {
        let job = self
            .agent
            .asking
            .as_ref()
            .and_then(|a| a.job)
            .or_else(|| self.agent.run.as_ref().and_then(|w| w.job));
        if self.agent.confirm.take().is_some() {
            self.agent.stopping = true;
            self.agent_result(r#"{"error": "the user did not confirm"}"#.into(), Vec::new(), now);
            return;
        }
        // (a job with no number yet is stopped once it has one)
        if self.agent.busy() && !self.agent.stopping {
            self.agent.stopping = true;
            if let Some(j) = job {
                self.agent_cancel(j);
            }
        }
    }

    fn agent_cancel(&mut self, job: u64) {
        if let Some(c) = &mut self.conn {
            c.send(&ClientMsg::Cancel { job });
        }
    }

    /// The user's answer to a remove_nodes call.
    fn agent_confirm(&mut self, yes: bool, now: f64) {
        let Some(ids) = self.agent.confirm.take() else { return };
        let Some(tab) = self.agent.tab else { return };
        let r = if yes {
            self.lend(tab, |a| {
                a.tab_mut().graph.remove(&ids);
                a.sync_json();
            });
            serde_json::json!({ "removed": ids })
        } else {
            serde_json::json!({"error": "the user said no: these nodes stay. Do not ask to remove them again unless the user asks", "nodes": ids})
        };
        self.agent_result(r.to_string(), Vec::new(), now);
    }

    /// The Assistant tab.
    pub(super) fn agent_ui(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let models = self.chat_models();
        ui.horizontal(|ui| {
            theme::section(ui, "Assistant");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.agent.busy() && !self.agent.log.is_empty(),
                        theme::ghost("New chat"),
                    )
                    .on_hover_text("Start a new conversation")
                    .clicked()
                {
                    self.agent = Default::default();
                }
            });
        });
        if self.connected && !pixelago_protocol::supports(self.protocol, Feature::Chat) {
            ui.label(
                RichText::new("This engine is too old for the assistant: it needs protocol 14. Update the engine.")
                    .color(theme::err_text()),
            );
            return;
        }
        let chosen = self.chat_model();
        if models.is_empty() {
            ui.label(
                RichText::new(
                    "The assistant needs a Qwen3.5-family language model in the text_encoders folder, such as Qwen3.5-9B.",
                )
                .color(theme::muted()),
            );
        } else {
            let mut pick = chosen.clone().unwrap_or_default();
            egui::ComboBox::from_id_salt("assistant model")
                .width(ui.available_width())
                .selected_text(model_name(&pick))
                .show_ui(ui, |ui| {
                    for m in &models {
                        crate::theme::choose(ui, &mut pick, m.clone(), model_name(m));
                    }
                });
            // only a model the person picks is kept: the default is worked out again each time, so a better one on
            // disk (or a new default) takes over
            if Some(&pick) != chosen.as_ref() {
                self.shell.settings.chat_model = pick;
                self.store_settings();
            }
        }
        if let Some(t) = self.agent.tab
            && t != self.here()
            && let Some(k) = self.tab_index(t)
        {
            let name = self.tabs[k].doc.name.clone().unwrap_or_else(|| "untitled".into());
            ui.label(
                RichText::new(format!("Working on {name}"))
                    .color(theme::muted())
                    .small(),
            );
        }
        ui.add_space(6.0);
        // the log takes what the box and its buttons below leave: their height as last drawn (it grows with the
        // text), so Send is never pushed under the status bar
        let below_id = ui.id().with("assistant input height");
        let input_h = ui.ctx().data(|d| d.get_temp::<f32>(below_id)).unwrap_or(120.0);
        egui::ScrollArea::vertical()
            .id_salt("assistant log")
            .auto_shrink(false)
            .stick_to_bottom(true)
            .max_height((ui.available_height() - input_h).max(80.0))
            .show(ui, |ui| self.agent_log(ui, now));
        let top = ui.cursor().min.y;
        ui.add_space(6.0);
        let busy = self.agent.busy();
        let r = ui.add(
            egui::TextEdit::multiline(&mut self.agent.draft)
                .margin(crate::theme::FIELD_MARGIN)
                .hint_text("Ask the assistant to build, change or run the workflow")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
        if enter {
            // (the Enter that sent it is not kept as a new line)
            let t = self.agent.draft.trim_end_matches('\n').to_string();
            self.agent.draft = t;
        }
        ui.horizontal(|ui| {
            if busy {
                if ui.add(theme::danger("Stop")).clicked() {
                    self.agent_stop(now);
                }
                ui.label(RichText::new(self.agent_doing()).color(theme::muted()));
            } else if (ui
                .add_enabled(
                    chosen.is_some() && !self.agent.draft.trim().is_empty(),
                    theme::primary("Send"),
                )
                .clicked()
                || enter)
                && chosen.is_some()
            {
                self.agent_send(now);
            }
        });
        let h = ui.cursor().min.y - top + ui.spacing().item_spacing.y;
        if (h - input_h).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(below_id, h));
            ui.ctx().request_repaint();
        }
        if busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// What the assistant is doing, for the line beside Stop.
    fn agent_doing(&self) -> String {
        if let Some(a) = &self.agent.asking {
            return if a.job.is_none() {
                "Waiting for the engine…".into()
            } else if a.answer.is_empty() {
                "Thinking…".into()
            } else {
                "Writing…".into()
            };
        }
        if self.agent.run.is_some() {
            return "Running the workflow…".into();
        }
        if self.agent.confirm.is_some() {
            return "Waiting for you to confirm…".into();
        }
        String::new()
    }

    fn agent_log(&mut self, ui: &mut egui::Ui, now: f64) {
        let wrap = |ui: &mut egui::Ui, t: &str, c: egui::Color32| {
            ui.add(egui::Label::new(RichText::new(t).color(c)).selectable(true).wrap());
        };
        for (k, e) in self.agent.log.iter().enumerate() {
            match e {
                Entry::User(t) => {
                    ui.add_space(6.0);
                    egui::Frame::NONE
                        .fill(theme::raised())
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            wrap(ui, t, theme::text());
                        });
                    ui.add_space(4.0);
                }
                Entry::Thinking(t) => {
                    egui::CollapsingHeader::new(RichText::new("Thought").color(theme::muted()).small())
                        .id_salt(("assistant thought", k))
                        .show(ui, |ui| wrap(ui, t, theme::muted()));
                }
                Entry::Answer(t) => {
                    let mut job = answer_job(t, theme::text_body());
                    job.wrap.max_width = ui.available_width();
                    ui.add(egui::Label::new(job).selectable(true));
                }
                Entry::Call { text, result } => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("▸ {text}"))
                                .font(theme::mono(11.5))
                                .color(theme::muted()),
                        )
                        .wrap(),
                    );
                    if let Some((r, err)) = result {
                        let c = if *err { theme::err_text() } else { theme::faint() };
                        ui.add(
                            egui::Label::new(RichText::new(format!("   {r}")).font(theme::mono(11.0)).color(c)).wrap(),
                        );
                    }
                }
                Entry::Note(t, err) => wrap(ui, t, if *err { theme::err_text() } else { theme::muted() }),
            }
        }
        // the turn being written: the thinking's last lines, the answer up to its calls
        if let Some(a) = &self.agent.asking {
            if !a.thinking.is_empty() && a.answer.is_empty() {
                let tail: String = {
                    let t = a.thinking.trim();
                    let n = t.chars().count();
                    t.chars().skip(n.saturating_sub(400)).collect()
                };
                wrap(ui, &tail, theme::faint());
            }
            let ans = a.answer.split("<tool_call>").next().unwrap_or("").trim();
            if !ans.is_empty() {
                wrap(ui, ans, theme::text_body());
            }
        }
        if let Some(ids) = self.agent.confirm.clone() {
            ui.add_space(6.0);
            let names: Vec<String> = ids
                .iter()
                .map(|i| {
                    let kind = self
                        .agent
                        .tab
                        .and_then(|t| self.tab_index(t))
                        .and_then(|k| self.tabs[k].graph.node(*i))
                        .map(|n| n.kind.clone())
                        .unwrap_or_default();
                    format!("{kind} ({i})")
                })
                .collect();
            egui::Frame::NONE
                .fill(theme::raised())
                .corner_radius(6.0)
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    wrap(ui, &format!("Remove {}?", names.join(", ")), theme::text());
                    ui.horizontal(|ui| {
                        if ui.add(theme::danger("Remove")).clicked() {
                            self.agent_confirm(true, now);
                        }
                        if ui.add(theme::ghost("Keep")).clicked() {
                            self.agent_confirm(false, now);
                        }
                    });
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run the engine takes no job for ends the call that waits for it, and Stop is kept until the job has a number.
    #[test]
    fn a_refused_run_and_an_early_stop_end_the_turn() {
        use crate::app::{Test, shell::Shell};
        let mut a = App::with(
            Shell::with(crate::settings::Settings::default()),
            "ws://127.0.0.1:1".into(),
            Test::default(),
        );
        a.agent.run = Some(RunWatch::new(5));
        let no = ServerMsg::Error {
            message: "no".into(),
            code: None,
        };
        a.agent_watch(&no, Some(4), 0.0);
        assert!(a.agent.run.is_some());
        a.agent_watch(&no, Some(5), 0.0);
        assert!(a.agent.run.is_none());
        assert_eq!(
            a.agent.msgs.last().unwrap().content,
            r#"{"error":"no","node":null,"outcome":"failed"}"#
        );
        a.agent.run = Some(RunWatch::new(6));
        a.agent_stop(0.0);
        assert!(a.agent.stopping && a.agent.run.is_some());
        a.agent_watch(&ServerMsg::Queued { job: 7, ahead: 0 }, Some(6), 0.0);
        a.agent_watch(&ServerMsg::Cancelled { job: 7 }, None, 0.0);
        assert!(!a.agent.busy() && !a.agent.stopping);
    }

    /// Bold and code spans lose their marks and keep their text; a mark left open runs to the end.
    #[test]
    fn markdown_marks_become_formats() {
        let c = egui::Color32::WHITE;
        let job = answer_job("A **red** fox in `pixelago_00010.png`, **open", c);
        assert_eq!(job.text, "A red fox in pixelago_00010.png, open");
        let pieces: Vec<&str> = job
            .sections
            .iter()
            .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert_eq!(pieces, ["A ", "red", " fox in ", "pixelago_00010.png", ", ", "open"]);
        assert_eq!(answer_job("no marks", c).text, "no marks");
        // (a bold mark inside code is code)
        assert_eq!(answer_job("`a**b`", c).text, "a**b");
    }

    /// A refusal shows as an error; a long result is cut short.
    #[test]
    fn results_show_short() {
        assert_eq!(result_text(r#"{"error": "no node 9"}"#), ("no node 9".into(), true));
        assert!(result_text(r#"{"node": 3, "errors": {"cfg": "out of range"}}"#).1);
        let long = format!(r#"{{"text": "{}"}}"#, "x".repeat(400));
        let (t, err) = result_text(&long);
        assert!(!err && t.chars().count() == 161 && t.ends_with('…'));
        let c = ToolCall {
            name: "set_inputs".into(),
            arguments: vec![
                ("node".into(), serde_json::json!(5)),
                ("inputs".into(), serde_json::json!({"seed": 7})),
            ],
        };
        assert_eq!(call_text(&c), r#"set_inputs(node=5, inputs={"seed":7})"#);
    }
}
