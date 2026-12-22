//! The stats box at the canvas's bottom left (Settings: Stats): the frame rate while the app draws, the CPU time a
//! frame takes on average and at worst over the last second, and the renderer. The app draws only when something
//! changes, so with nothing happening it says "idle" rather than a rate; the box wakes it once a second to say so.
//! The figures shown change twice a second, so they can be read.

use std::collections::VecDeque;

use egui::{Align2, FontId, Rect, pos2};

use super::App;
use crate::theme;

/// The box's width (the graph's problems, written at the canvas's bottom left too, start right of it).
pub const STATS_W: f32 = 150.0;

/// Fewer frames than this in the last second: the app was idle, only woken now and then (the stats box's own
/// wake-up, the engine's once-a-second messages), and those few frames are not a rate.
const ACTIVE: usize = 10;

/// Seconds between updates of the figures shown.
const SHOW_EVERY: f64 = 0.5;

/// The figures as shown: frames a second (None: idle), and the mean and worst CPU time a frame, ms.
type Figures = (Option<f64>, Option<f32>, Option<f32>);

#[derive(Default)]
pub struct Stats {
    /// the frames of the last second: when each began, and the CPU time the one before it took (seconds)
    frames: VecDeque<(f64, Option<f32>)>,
    /// the figures shown, and when they were worked out
    shown: Figures,
    shown_at: f64,
}

impl Stats {
    /// A frame began at `now`; `cpu`: the CPU time the last frame took.
    pub fn frame(&mut self, now: f64, cpu: Option<f32>) {
        self.frames.push_back((now, cpu));
        while self.frames.front().is_some_and(|(t, _)| now - t > 1.0) {
            self.frames.pop_front();
        }
    }

    /// The figures to show at `now`: worked out again every `SHOW_EVERY` seconds, held in between.
    fn shown(&mut self, now: f64) -> Figures {
        if now - self.shown_at >= SHOW_EVERY || now < self.shown_at {
            self.shown = self.figures();
            self.shown_at = now;
        }
        self.shown
    }

    /// Frames a second over the last second (None: idle), and the mean and worst CPU time a frame, ms.
    fn figures(&self) -> Figures {
        let n = self.frames.len();
        let fps = if n < ACTIVE {
            None
        } else {
            let span = self.frames[n - 1].0 - self.frames[0].0;
            (span > 0.0).then(|| (n - 1) as f64 / span)
        };
        let cpu: Vec<f32> = self.frames.iter().filter_map(|(_, c)| *c).map(|c| c * 1000.0).collect();
        let mean = (!cpu.is_empty()).then(|| cpu.iter().sum::<f32>() / cpu.len() as f32);
        let worst = cpu.iter().cloned().reduce(f32::max);
        (fps, mean, worst)
    }
}

impl App {
    /// The stats box at the canvas's bottom left (painted: no widgets, nothing to click).
    pub(super) fn stats_box(&mut self, ui: &egui::Ui) {
        let (fps, mean, worst) = self.stats.shown(ui.input(|i| i.time));
        let backend = self.shell.renderer.split(" · ").next().unwrap_or("").to_string();
        let rows = [
            ("FPS", fps.map_or("idle".to_string(), |f| format!("{f:.0}"))),
            ("Average", mean.map_or("–".to_string(), |m| format!("{m:.1} ms"))),
            ("Worst", worst.map_or("–".to_string(), |m| format!("{m:.1} ms"))),
            ("Renderer", if backend.is_empty() { "–".to_string() } else { backend }),
        ];
        let canvas = self.tab().canvas.last_rect();
        let (row, pad) = (15.0, 7.0);
        let h = row * rows.len() as f32 + pad * 2.0 - 2.0;
        let r = Rect::from_min_max(
            pos2(canvas.left() + 12.0, canvas.bottom() - 12.0 - h),
            pos2(canvas.left() + 12.0 + STATS_W, canvas.bottom() - 12.0),
        );
        let p = ui.painter_at(canvas);
        p.rect_filled(r, 6.0, theme::panel());
        p.rect_stroke(r, 6.0, egui::Stroke::new(1.0, theme::hair()), egui::StrokeKind::Inside);
        for (k, (name, value)) in rows.iter().enumerate() {
            let y = r.top() + pad + row * k as f32 + row / 2.0 - 1.0;
            p.text(
                pos2(r.left() + 10.0, y),
                Align2::LEFT_CENTER,
                *name,
                FontId::proportional(11.5),
                theme::faint(),
            );
            // (a slow frame in the warning colour: past a 60 Hz frame's 16.7 ms)
            let color = match (k, worst) {
                (2, Some(m)) if m > 16.7 => theme::WARN,
                _ => theme::text_body(),
            };
            p.text(
                pos2(r.right() - 10.0, y),
                Align2::RIGHT_CENTER,
                value,
                theme::mono(11.0),
                color,
            );
        }
        // idle: one frame a second, so the box can say so (and drop figures older than a second)
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_wakeups_are_not_a_rate() {
        // the box's own wake-up once a second and the engine's message once a second, close together
        let mut s = Stats::default();
        let mut seen = vec![];
        for k in 0..10 {
            for t in [k as f64, k as f64 + 0.3] {
                s.frame(t, Some(0.002));
                seen.push(s.shown(t).0);
            }
        }
        assert!(seen.iter().all(|f| f.is_none()), "{seen:?}");
    }

    #[test]
    fn a_steady_60_hz_reads_steadily() {
        // 60 Hz with a little jitter in when each frame begins
        let mut s = Stats::default();
        let mut shown = vec![];
        for k in 0..300 {
            let t = k as f64 / 60.0 + if k % 2 == 0 { 0.002 } else { -0.002 };
            s.frame(t, Some(0.0015));
            if k > 60 {
                shown.push(s.shown(t).0.unwrap().round() as i64);
            }
        }
        assert!(shown.iter().all(|f| (59..=61).contains(f)), "{shown:?}");
        // and it changes at most twice a second (300 frames, 5 s: about 10 values)
        let changes = shown.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes <= 10, "{changes}");
    }
}
