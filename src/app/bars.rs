//! The bars at the window's top and bottom: the wordmark, the menus, the window's buttons and the engine's status and
//! address; the run's progress, the status line, the nodes' times, and the counts of nodes, wires and problems.

use egui::{Rect, RichText, vec2};

use super::App;
use crate::theme;

impl App {
    /// The bar at the top: the wordmark, the menus, the window's buttons and the engine.
    pub(super) fn top_bar(&mut self, root: &mut egui::Ui, ctx: &egui::Context, now: f64) {
        // (frameless, the window's close button meets its right edge)
        let right = if self.shell.frameless { 0 } else { 10 };
        // (no separator of its own: the workflow strip under it draws the one line between them, as two lines a pixel
        // apart at a fractional scale such as 125 % show a gap)
        egui::Panel::top("bar")
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(theme::panel()).inner_margin(egui::Margin {
                left: 10,
                right,
                top: 6,
                bottom: 6,
            }))
            .show(root, |ui| {
                let inner = ui.max_rect();
                let bar = Rect::from_min_max(inner.min - vec2(10.0, 6.0), inner.max + vec2(right as f32, 6.0));
                self.bar_moves_window(ui, bar);
                ui.horizontal(|ui| {
                    // centred between the window's edge and the menus: 12 px of bar each side of its letters
                    ui.add_space(1.0);
                    theme::wordmark(ui, 14.0);
                    ui.add_space(4.0);
                    self.menu_bar(ui, ctx, now);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.window_buttons(ui, bar.height());
                        self.engine_status(ui, ctx);
                    });
                });
            });
    }

    /// The engine: its status, and its address behind a click (to connect, or disconnect).
    fn engine_status(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let label = if self.connected {
            format!("{} · protocol {}", crate::conn::shown(&self.url), self.protocol)
        } else if self.conn.is_some() {
            "connecting…".to_string()
        } else {
            "not connected".to_string()
        };
        ui.menu_button(RichText::new(label).color(theme::muted()).small(), |ui| {
            ui.label(RichText::new("Engine address").color(theme::faint()).small());
            ui.add(
                egui::TextEdit::singleline(&mut self.url)
                    .margin(crate::theme::FIELD_MARGIN)
                    .desired_width(220.0),
            );
            if self.conn.is_none() {
                if ui.add(theme::primary("Connect")).clicked() {
                    self.connect(ctx);
                    ui.close();
                }
            } else if ui.button("Disconnect").clicked() {
                self.disconnect();
                self.set_status("Disconnected.", false);
                ui.close();
            }
        });
        theme::dot(
            ui,
            if self.connected {
                theme::OK
            } else if self.conn.is_some() {
                theme::WARN
            } else {
                theme::ERR
            },
            3.5,
        );
    }

    /// The bar at the bottom: the run and the status on the left, the counts and the console on the right. The right
    /// side is laid out first, so it always shows; the status takes what is left and is cut short ("…") to fit.
    pub(super) fn status_bar(&mut self, root: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .exact_size(24.0)
            .frame(
                egui::Frame::NONE
                    .fill(theme::panel())
                    .inner_margin(egui::Margin::symmetric(10, 3)),
            )
            .show(root, |ui| {
                ui.spacing_mut().interact_size.y = 16.0;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.status_right(ui);
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        self.status_left(ui);
                    });
                });
            });
    }

    /// The run's progress, the status (cut short to leave room for the buttons after it), and what to do about a
    /// stopped engine or missing models.
    fn status_left(&mut self, ui: &mut egui::Ui) {
        if let Some((step, of)) = self.tab().progress {
            let (r, _) = ui.allocate_exact_size(vec2(140.0, 4.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 2.0, theme::hair_strong());
            let f = step as f32 / of.max(1) as f32;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(r.min, vec2(r.width() * f, r.height())),
                2.0,
                theme::accent(),
            );
        }
        let color = if self.tab().error {
            theme::err_text()
        } else {
            theme::text()
        };
        let status = RichText::new(&self.tab().status).color(color).size(12.0);
        // (the buttons that may follow: Restart Engine and Open Log, Show Models)
        #[cfg(not(target_arch = "wasm32"))]
        let ended = self.shell.ended && !self.connected && self.shell.local.is_none();
        #[cfg(target_arch = "wasm32")]
        let ended = false;
        let need = self.need.as_ref().is_some_and(|n| !n.shown);
        let reserve = if ended { 200.0 } else { 0.0 } + if need { 100.0 } else { 0.0 };
        let room = (ui.available_width() - reserve).max(0.0);
        ui.allocate_ui(vec2(room, ui.available_height()), |ui| {
            ui.add(egui::Label::new(status).truncate());
        });
        #[cfg(not(target_arch = "wasm32"))]
        self.engine_ended(ui);
        if self.need.as_ref().is_some_and(|n| !n.shown)
            && ui.small_button("Show Models").clicked()
            && let Some(n) = &mut self.need
        {
            n.shown = true;
        }
    }

    /// The engine this app started stopped by itself: start it again, or read why.
    #[cfg(not(target_arch = "wasm32"))]
    fn engine_ended(&mut self, ui: &mut egui::Ui) {
        if self.shell.ended && !self.connected && self.shell.local.is_none() {
            if ui.small_button("Restart Engine").clicked() {
                let now = ui.input(|i| i.time);
                self.start_engine(now);
            }
            if ui
                .small_button("Open Log")
                .on_hover_text(crate::settings::dir().join("engine.log").display().to_string())
                .clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
                    "file://{}",
                    crate::settings::dir().join("engine.log").display()
                )));
            }
        }
    }

    /// The last run's nodes and their times, a line each: names in the interface face, only the figures in mono.
    fn run_times(&self) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::default();
        let name = egui::TextFormat {
            font_id: egui::FontId::proportional(11.5),
            color: theme::muted(),
            ..Default::default()
        };
        let fig = egui::TextFormat {
            font_id: theme::mono(11.0),
            color: theme::muted(),
            ..Default::default()
        };
        for (k, (title, secs)) in self.tab().times.iter().enumerate() {
            if k > 0 {
                job.append("\n", 0.0, name.clone());
            }
            job.append(title, 0.0, name.clone());
            match secs {
                Some(s) => job.append(&format!("{s:.2} s"), 5.0, fig.clone()),
                None => job.append("cached", 5.0, name.clone()),
            }
        }
        job
    }

    /// Right to left: the console, an update, the counts of nodes and wires, the problems, a benchmark's result, and
    /// the last run's node times (listed on hover).
    fn status_right(&mut self, ui: &mut egui::Ui) {
        self.console_button(ui);
        #[cfg(not(target_arch = "wasm32"))]
        self.update_button(ui);
        ui.label(
            RichText::new(format!(
                "{} · {}",
                crate::words::count(self.tab().graph.nodes.len(), "node", "nodes"),
                crate::words::count(self.tab().graph.wires.len(), "wire", "wires")
            ))
            .color(theme::muted())
            .size(12.0),
        );
        self.problems_label(ui);
        if !self.bench_result.is_empty() {
            ui.label(RichText::new(&self.bench_result).color(theme::muted()).size(12.0));
        }
        if !self.tab().times.is_empty() {
            let job = self.run_times();
            ui.label(RichText::new("Node times").color(theme::muted()).size(12.0))
                .on_hover_ui(|ui| {
                    ui.label(job);
                });
        }
    }
}

impl App {
    /// The count of problems, in red: a click goes to the next node with one (Shift, the one before), selected and
    /// in the middle of the view, its problems in the Node tab; while one of them is selected it says which of them
    /// it is. Hovered, every problem, each with its node.
    fn problems_label(&mut self, ui: &mut egui::Ui) {
        let t = self.tab();
        let n: usize = t.canvas.problems.values().map(|v| v.len()).sum::<usize>() + t.canvas.graph_problems.len();
        if n == 0 {
            return;
        }
        let order = problem_order(&t.graph, &t.canvas.problems);
        let one = (t.canvas.selected.len() == 1)
            .then(|| t.canvas.selected.iter().next().copied())
            .flatten();
        let text = match one.and_then(|id| order.iter().position(|o| *o == id)) {
            Some(k) => format!("Problem {} of {}", k + 1, order.len()),
            None => crate::words::count(n, "problem", "problems"),
        };
        let r = ui.add(
            egui::Label::new(RichText::new(text).color(theme::err_text()).size(12.0))
                .sense(egui::Sense::click())
                // (a button, not text to select: the arrow over it, as over the app's other buttons)
                .selectable(false),
        );
        // (a click goes somewhere only with a node to go to)
        if r.hovered() && !order.is_empty() {
            ui.painter().hline(
                r.rect.x_range(),
                r.rect.bottom() - 1.0,
                egui::Stroke::new(1.0, theme::err_text()),
            );
        }
        let clicked = r.clicked();
        let back = ui.input(|i| i.modifiers.shift);
        r.on_hover_ui(|ui| {
            ui.set_max_width(420.0);
            let t = self.tab();
            for id in &order {
                let Some(node) = t.graph.node(*id) else { continue };
                let title = node.title(node.spec(&self.cat));
                for (input, m) in t.canvas.problems.get(id).into_iter().flatten() {
                    let at = input
                        .as_deref()
                        .map(|i| format!(" · {}", i.replace('_', " ")))
                        .unwrap_or_default();
                    ui.label(RichText::new(format!("{title}{at}: {m}")).size(12.5));
                }
            }
            for m in &t.canvas.graph_problems {
                ui.label(RichText::new(m).size(12.5));
            }
            if !order.is_empty() {
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Click to go to the next, Shift-click the one before")
                        .color(theme::faint())
                        .size(11.5),
                );
            }
        });
        if clicked && let Some(id) = next_problem(&order, one, back) {
            let t = &mut self.tabs[self.cur];
            t.canvas.show_node(&t.graph, &self.cat, id);
        }
    }
}

/// The nodes with problems in reading order: top to bottom, then left to right (by their top left corners).
fn problem_order(
    g: &crate::editor::EGraph,
    problems: &std::collections::HashMap<u32, Vec<(Option<String>, String)>>,
) -> Vec<u32> {
    let mut at: Vec<(f32, f32, u32)> = problems
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .filter_map(|(id, _)| g.node(*id).map(|n| (n.pos.y, n.pos.x, *id)))
        .collect();
    at.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    at.into_iter().map(|(.., id)| id).collect()
}

/// The node to go to from `now` (the one node selected, if any): the next in `order`, or the one before (`back`),
/// round from the end to the start; with none of them selected, the first (or the last).
fn next_problem(order: &[u32], now: Option<u32>, back: bool) -> Option<u32> {
    if order.is_empty() {
        return None;
    }
    let n = order.len();
    let k = match (now.and_then(|id| order.iter().position(|o| *o == id)), back) {
        (Some(k), false) => (k + 1) % n,
        (Some(k), true) => (k + n - 1) % n,
        (None, false) => 0,
        (None, true) => n - 1,
    };
    Some(order[k])
}

#[cfg(test)]
mod tests {
    use super::{next_problem, problem_order};
    use std::collections::HashMap;

    /// Top to bottom, then left to right; a node with no problems left (an empty list) is not one.
    #[test]
    fn problems_go_in_reading_order() {
        let cat = Default::default();
        let mut g = crate::editor::EGraph::default();
        let at = |g: &mut crate::editor::EGraph, x, y| g.add("X", egui::pos2(x, y), &cat);
        let (low, right, left, clear) = (
            at(&mut g, 0.0, 500.0),
            at(&mut g, 400.0, 0.0),
            at(&mut g, 0.0, 0.0),
            at(&mut g, 0.0, 250.0),
        );
        let p = |m: &str| vec![(None, m.to_string())];
        let problems = HashMap::from([(low, p("a")), (right, p("b")), (left, p("c")), (clear, vec![])]);
        assert_eq!(problem_order(&g, &problems), vec![left, right, low]);
    }

    #[test]
    fn problems_are_gone_through_in_turn_and_round_again() {
        let order = [7, 3, 9];
        assert_eq!(next_problem(&order, None, false), Some(7), "the first");
        assert_eq!(next_problem(&order, Some(7), false), Some(3));
        assert_eq!(next_problem(&order, Some(9), false), Some(7), "round to the start");
        assert_eq!(next_problem(&order, None, true), Some(9), "back: the last");
        assert_eq!(next_problem(&order, Some(7), true), Some(9), "back round to the end");
        assert_eq!(
            next_problem(&order, Some(42), false),
            Some(7),
            "another node selected: the first"
        );
        assert_eq!(next_problem(&[], None, false), None);
    }
}
