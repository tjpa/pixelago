//! The monitor bar (protocol 7): the engine machine's load as five small percentage bars, CPU, RAM, GPU, VRAM and the
//! GPU's temperature, floating left of the run bar at the canvas's top (below it when there is no room beside it).
//! The engine sends the figures once a second; each bar's tooltip has them in full. A figure the engine cannot read
//! (no NVIDIA management library) shows as a dash on an empty bar.

use egui::{Align2, Color32, FontId, Rect, Sense, pos2, vec2};

use super::App;
use crate::theme;

/// Each bar's size, the gap between bars, the bar's padding, and the gap to the run bar.
const CELL: egui::Vec2 = egui::vec2(84.0, 26.0);
const GAP: f32 = 4.0;
const PAD: f32 = 4.0;
const BESIDE: f32 = 12.0;

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

/// One bar: its label, how full (0 to 1; None: not known), the figure written on it, its tooltip, and the levels
/// past which it shows Warning and Problem colours.
struct Cell {
    label: &'static str,
    fill: Option<f32>,
    figure: String,
    tip: String,
    warn: f32,
    err: f32,
}

/// A memory bar; `warn` and `err`: the levels past which it turns amber and red.
fn mem_cell(label: &'static str, used: Option<u64>, total: Option<u64>, warn: f32, err: f32) -> Cell {
    match (used, total) {
        (Some(u), Some(t)) if t > 0 => {
            let f = u as f32 / t as f32;
            Cell {
                label,
                fill: Some(f),
                figure: format!("{:.0}%", f * 100.0),
                tip: format!("{label}: {:.1} of {:.1} GB in use", u as f64 / GB, t as f64 / GB),
                warn,
                err,
            }
        }
        _ => Cell {
            label,
            fill: None,
            figure: "–".into(),
            tip: format!("{label}: not known"),
            warn: 2.0,
            err: 2.0,
        },
    }
}

/// The bar's width with `n` cells.
const fn width(n: usize) -> f32 {
    if n == 0 {
        0.0
    } else {
        CELL.x * n as f32 + GAP * (n - 1) as f32 + PAD * 2.0
    }
}

/// The bar's width (five bars).
const WIDTH: f32 = width(5);

/// The cells left out first when the canvas is too narrow for all five (by index: Temp, CPU, GPU, then RAM), so
/// VRAM, what a run most often runs short of, stays longest.
const DROP_ORDER: [usize; 4] = [4, 0, 2, 1];

/// Which of the five cells fit in `room`, in their order.
fn cells_that_fit(room: f32) -> Vec<usize> {
    match (0..=5).rev().find(|&n| width(n) <= room).unwrap_or(0) {
        0 => Vec::new(),
        n => (0..5).filter(|k| !DROP_ORDER[..5 - n].contains(k)).collect(),
    }
}

impl App {
    /// The room the monitor bar takes left of the run bar (its width and the gap), or 0 when it does not show.
    pub(super) fn monitor_room(&self) -> f32 {
        if self.shows_monitor() { WIDTH + BESIDE } else { 0.0 }
    }

    /// The monitor bar shows: switched on, and an engine is connected (from that moment, with dashes until the first
    /// figures come, so nothing moves when they do).
    fn shows_monitor(&self) -> bool {
        self.shell.settings.monitor && self.connected
    }

    /// Draws the monitor bar beside `run_bar` (the run bar's rect), if the engine sends its load.
    pub(super) fn monitor_bar(&mut self, ui: &mut egui::Ui, run_bar: Rect) -> Rect {
        if !self.shows_monitor() {
            return run_bar;
        }
        let Some(s) = &self.system else {
            let dash = |label: &'static str| Cell {
                label,
                fill: None,
                figure: "–".into(),
                tip: format!("{label}: waiting for the engine"),
                warn: 2.0,
                err: 2.0,
            };
            return self.draw_monitor(
                ui,
                run_bar,
                [dash("CPU"), dash("RAM"), dash("GPU"), dash("VRAM"), dash("Temp")],
            );
        };
        let cells = [
            Cell {
                label: "CPU",
                fill: Some(s.cpu / 100.0),
                figure: format!("{:.0}%", s.cpu),
                tip: format!("CPU: {:.0}% busy (all cores, the last second)", s.cpu),
                warn: 0.85,
                err: 0.95,
            },
            mem_cell("RAM", Some(s.ram_used), Some(s.ram_total), 0.85, 0.95),
            match s.gpu {
                Some(g) => Cell {
                    label: "GPU",
                    fill: Some(g / 100.0),
                    figure: format!("{g:.0}%"),
                    tip: format!("GPU: {g:.0}% busy"),
                    warn: 2.0,
                    err: 2.0,
                },
                None => Cell {
                    label: "GPU",
                    fill: None,
                    figure: "–".into(),
                    tip: "GPU: not known (no NVIDIA management library on the engine's machine)".into(),
                    warn: 2.0,
                    err: 2.0,
                },
            },
            // (the engine keeps models in GPU memory on purpose: a full VRAM is normal while it works)
            mem_cell("VRAM", s.vram_used, s.vram_total, 0.90, 0.97),
            match s.gpu_temp {
                Some(t) => Cell {
                    label: "Temp",
                    fill: Some(t as f32 / 100.0),
                    figure: format!("{t}°C"),
                    tip: format!("GPU temperature: {t} °C"),
                    warn: 0.80,
                    err: 0.90,
                },
                None => Cell {
                    label: "Temp",
                    fill: None,
                    figure: "–".into(),
                    tip: "GPU temperature: not known".into(),
                    warn: 2.0,
                    err: 2.0,
                },
            },
        ];
        self.draw_monitor(ui, run_bar, cells)
    }

    /// Draws the bar's cells beside `run_bar`.
    fn draw_monitor(&self, ui: &mut egui::Ui, run_bar: Rect, cells: [Cell; 5]) -> Rect {
        // as tall as the run bar (its buttons set its height), so the two read as one row
        let canvas = ui.max_rect();
        let cell = vec2(CELL.x, run_bar.height() - PAD * 2.0);
        // left of the run bar, its top level with it; with no room there, under it, centred, with only the cells
        // the canvas has room for
        let beside = pos2(run_bar.left() - BESIDE - WIDTH, run_bar.top());
        let (at, shown) = if beside.x >= canvas.left() + 12.0 {
            (beside, (0..5).collect())
        } else {
            let shown = cells_that_fit(canvas.width() - 24.0);
            let w = width(shown.len());
            (
                pos2((canvas.center().x - w / 2.0).round(), run_bar.bottom() + 8.0),
                shown,
            )
        };
        if shown.is_empty() {
            return run_bar;
        }
        let size = vec2(width(shown.len()), run_bar.height());
        let frame = Rect::from_min_size(at, size);
        // (takes the pointer, so nothing reaches the canvas under it)
        ui.interact(frame, ui.id().with("monitor bar"), Sense::click_and_drag());
        let p = ui.painter_at(canvas);
        p.add(
            egui::Shadow {
                offset: [0, 2],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(70),
            }
            .as_shape(frame, 8),
        );
        p.rect_filled(frame, 8.0, theme::panel());
        p.rect_stroke(
            frame,
            8.0,
            egui::Stroke::new(1.0, theme::hair()),
            egui::StrokeKind::Inside,
        );
        for (i, &k) in shown.iter().enumerate() {
            let c = &cells[k];
            let r = Rect::from_min_size(frame.min + vec2(PAD + i as f32 * (CELL.x + GAP), PAD), cell);
            p.rect_filled(r, 5.0, theme::field());
            if let Some(f) = c.fill {
                let f = f.clamp(0.0, 1.0);
                // stepped, not blended: green while normal, amber, then red past the bar's own levels
                let color = if f >= c.err {
                    theme::ERR
                } else if f >= c.warn {
                    theme::WARN
                } else {
                    theme::OK
                };
                if f > 0.0 {
                    let fr = Rect::from_min_size(r.min, vec2((r.width() * f).max(3.0), r.height()));
                    // rounded on the left like the track; the right edge straight, rounding only over the track's
                    // last 5 px so it meets the track's corner exactly at 100%
                    let left = (5.0f32).min(fr.width() / 2.0) as u8;
                    let right = (5.0 - (r.right() - fr.right())).clamp(0.0, 5.0) as u8;
                    let corners = egui::CornerRadius {
                        nw: left,
                        sw: left,
                        ne: right,
                        se: right,
                    };
                    p.rect_filled(fr, corners, color.gamma_multiply(0.45));
                }
            }
            // the run bar's text: its buttons' 12.5 px, figures in the 12 px mono
            p.text(
                pos2(r.left() + 8.0, r.center().y),
                Align2::LEFT_CENTER,
                c.label,
                FontId::proportional(12.5),
                theme::text_body(),
            );
            p.text(
                pos2(r.right() - 8.0, r.center().y),
                Align2::RIGHT_CENTER,
                &c.figure,
                theme::mono(12.0),
                theme::text(),
            );
            ui.interact(r, ui.id().with(("monitor", k)), Sense::hover())
                .on_hover_text(&c.tip);
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_canvas_keeps_vram_longest() {
        assert_eq!(cells_that_fit(WIDTH), vec![0, 1, 2, 3, 4]);
        assert_eq!(cells_that_fit(WIDTH - 1.0), vec![0, 1, 2, 3]);
        assert_eq!(cells_that_fit(width(3)), vec![1, 2, 3]);
        assert_eq!(cells_that_fit(width(2)), vec![1, 3]);
        assert_eq!(cells_that_fit(width(1)), vec![3]);
        assert!(cells_that_fit(width(1) - 1.0).is_empty());
    }
}
