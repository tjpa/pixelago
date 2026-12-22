//! The widget for an input's value, from its catalog entry: a number field or slider (shown with its decimals: CFG
//! 250 shows as 2.50), a drop-down of choices, a drop-down of the engine's files for a file input, a text line, or a
//! text box of several lines. The same widget draws on the nodes (scaled with the canvas) and in the Properties panel.

use std::collections::HashMap;

use egui::{DragValue, Id, TextEdit};
use pixelago_protocol::{Input, InputKind, InputSpec};

/// A number's value as shown: `v` divided by 10^decimals.
pub fn shown(v: i64, decimals: u32) -> f64 {
    v as f64 / 10f64.powi(decimals as i32)
}

/// A number's value as text, with its decimals.
pub fn num_text(v: i64, decimals: u32) -> String {
    format!("{:.*}", decimals as usize, shown(v, decimals))
}

/// The last part of a file's name (what a drop-down shows).
pub fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A value as short text: a number with its decimals, a choice's name, a file's base name, a text's first line.
pub fn value_text(spec: &InputSpec, v: &Input, max: usize) -> String {
    match (v, &spec.kind) {
        (Input::Num(n), _) if !spec.ui.choices.is_empty() => spec
            .ui
            .choices
            .get(*n as usize)
            .cloned()
            .unwrap_or_else(|| n.to_string()),
        (Input::Num(n), _) => num_text(*n, spec.ui.decimals),
        (Input::Text(t), _) if spec.ui.folder.is_some() => {
            if t.is_empty() {
                "(none)".into()
            } else {
                base_name(t).to_string()
            }
        }
        (Input::Text(t), _) => {
            let one: String = t.lines().next().unwrap_or("").chars().take(max).collect();
            if t.chars().count() > one.chars().count() {
                format!("{one}…")
            } else {
                one
            }
        }
        (Input::Wire(w), _) => format!("{w:?}"),
    }
}

/// What a value widget did.
#[derive(Default)]
pub struct Out {
    pub changed: bool,
    /// a folder whose file list it needs
    pub want_files: Option<String>,
    /// a picture is to be chosen from this computer for it
    pub choose: bool,
}

/// A drop-down's value in `color` (else the widget's), at most `width` wide: cut short with an ellipsis where it is cut
/// at 100 %, at every zoom (`steady`; on the canvas the style's sizes carry the zoom).
fn cut_choice(ui: &egui::Ui, text: String, color: Option<egui::Color32>, width: f32) -> std::sync::Arc<egui::Galley> {
    let st = ui.style();
    let z = st
        .text_styles
        .get(&egui::TextStyle::Body)
        .map_or(1.0, |f| f.size / 13.0);
    let font = st
        .override_font_id
        .clone()
        .unwrap_or_else(|| egui::TextStyle::Button.resolve(st));
    let mut job = egui::text::LayoutJob::simple_singleline(text, font, color.unwrap_or(egui::Color32::PLACEHOLDER));
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    crate::steady::layout(ui.ctx(), job, z)
}

/// A number field's − and + together, in a field `h` high (each as wide as three quarters of it, in whole points).
pub fn steps_w(h: f32) -> f32 {
    2.0 * (0.75 * h).round()
}

/// How far a drag or an arrow key moves a number, as a share of its usual pace: Shift fine (a tenth), Ctrl (⌘ on a Mac)
/// coarse (ten times).
fn pace(ui: &egui::Ui) -> f64 {
    ui.input(|i| {
        if i.modifiers.command {
            10.0
        } else if i.modifiers.shift {
            0.1
        } else {
            1.0
        }
    })
}

/// The keys an open drop-down's list takes, consumed before its filter (a text box would take them) sees them.
#[derive(Clone, Copy, Default)]
struct ListKeys {
    up: usize,
    down: usize,
    enter: bool,
}

impl ListKeys {
    fn take(ui: &egui::Ui) -> Self {
        ui.input_mut(|i| ListKeys {
            // (counted: presses quicker than the frames all count)
            up: i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            down: i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            enter: i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
        })
    }

    /// In a list of `n` rows (`at` the chosen one, where the highlight starts, or none): ↑ and ↓ move the highlight,
    /// Enter picks it (or the only row there is). Gives the highlighted row, the row picked, and whether the highlight
    /// moved (to scroll it into view). `restart` puts the highlight back to `at` (the rows changed under it).
    fn apply(
        self,
        ui: &egui::Ui,
        id: Id,
        n: usize,
        at: Option<usize>,
        restart: bool,
    ) -> (Option<usize>, Option<usize>, bool) {
        let hid = highlight_id(id);
        if n == 0 {
            return (None, None, false);
        }
        let mut h = if restart {
            None
        } else {
            ui.data(|d| d.get_temp::<usize>(hid))
        }
        .or(at)
        .map(|h| h.min(n - 1));
        for _ in 0..self.down {
            h = Some(h.map_or(0, |h| (h + 1).min(n - 1)));
        }
        for _ in 0..self.up {
            h = Some(h.map_or(0, |h| h.saturating_sub(1)));
        }
        if let Some(h) = h {
            ui.data_mut(|d| d.insert_temp(hid, h));
        } else {
            ui.data_mut(|d| d.remove::<usize>(hid));
        }
        let pick = if self.enter { h.or((n == 1).then_some(0)) } else { None };
        (h, pick, self.up + self.down > 0)
    }
}

/// A list longer than this has a filter box at its top (a file list always has one): the schedulers (nine or ten)
/// have one, the samplers (seven) do not.
const FILTER_FROM: usize = 8;

/// An open list's filter box, `width` wide, with the keyboard (what it holds kept while the list is open, `filter_id`):
/// what is typed, in lower case, and whether it changed this frame.
fn filter_box(ui: &mut egui::Ui, id: Id, width: f32) -> (String, bool) {
    let fid = filter_id(id);
    let mut filter: String = ui.data_mut(|d| d.get_temp::<String>(fid).unwrap_or_default());
    let fr = ui.add(
        TextEdit::singleline(&mut filter)
            .hint_text("filter")
            .font(egui::TextStyle::Body)
            .margin(crate::theme::FIELD_MARGIN)
            .desired_width(width - 16.0),
    );
    fr.request_focus();
    ui.add_space(4.0);
    ui.data_mut(|d| d.insert_temp(fid, filter.clone()));
    (filter.to_lowercase(), fr.changed())
}

/// Where a drop-down keeps what its list's filter holds while it is open.
fn filter_id(id: Id) -> Id {
    id.with("filter")
}

/// Where a drop-down keeps its list's highlighted row while it is open.
fn highlight_id(id: Id) -> Id {
    id.with("list").with("highlight")
}

/// A list's row `r`, highlighted from the keyboard: an outline in the accent, scrolled into view when it has just
/// `moved` there.
fn highlight(ui: &egui::Ui, r: &egui::Response, moved: bool) {
    ui.painter().rect_stroke(
        r.rect,
        ui.visuals().widgets.hovered.corner_radius,
        egui::Stroke::new(1.0, crate::theme::accent()),
        egui::StrokeKind::Inside,
    );
    if moved {
        r.scroll_to_me(None);
    }
}

/// A text's two buttons after its label, `first` the first's square (a `seed_side` square, as a seed's mode button
/// is): ⤢, the text in a larger editor, and a copy of the whole text to the clipboard ("Copied" on hover for a moment
/// after). Painted with `p` (clipped to its node on the canvas), at a scale `z`; while `ui` is disabled, drawn but
/// taking no clicks. Whether ⤢ was clicked.
pub fn text_buttons(ui: &mut egui::Ui, id: Id, first: egui::Rect, text: &str, z: f32, p: &egui::Painter) -> bool {
    use crate::icons::Icon;
    let enabled = ui.is_enabled();
    let copied_id = id.with("copied");
    let now = ui.input(|i| i.time);
    let copied = ui.data(|d| d.get_temp::<f64>(copied_id)).is_some_and(|t| now - t < 1.5);
    let mut expand = false;
    for (k, icon) in [(0.0, Icon::Expand), (1.0, Icon::Copy)] {
        let r = first.translate(egui::vec2(k * (first.width() + 2.0 * z), 0.0));
        let tip = match icon {
            Icon::Expand => "Open in a larger editor",
            _ if copied => "Copied",
            _ => "Copy the text",
        };
        if icon_button(ui, id.with(("text button", k as u8)), r, icon, tip, enabled, z, p) {
            if icon == Icon::Expand {
                expand = true;
            } else {
                ui.ctx().copy_text(text.to_string());
                ui.data_mut(|d| d.insert_temp(copied_id, now));
            }
        }
    }
    if copied {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
    expand
}

/// A setting's number (in Preferences): the nodes' number field, as a slider over `lo..=hi` in steps of `step`, with
/// `decimals` decimals and its `unit` after it, `width` wide. Whether it changed.
#[allow(clippy::too_many_arguments)]
pub fn setting_number(
    ui: &mut egui::Ui,
    id: Id,
    v: &mut f32,
    (lo, hi): (f32, f32),
    step: f32,
    decimals: u32,
    unit: &str,
    width: f32,
) -> bool {
    let k = 10f32.powi(decimals as i32);
    let spec = InputSpec {
        name: String::new(),
        kind: InputKind::Num {
            lo: (lo * k).round() as i64,
            hi: (hi * k).round() as i64,
        },
        ui: pixelago_protocol::InputUi {
            decimals,
            step: Some((step * k).round() as u32),
            slider: true,
            ..Default::default()
        },
    };
    let mut n = Input::Num((*v * k).round() as i64);
    let none = HashMap::new();
    let out = value_widget(ui, id, &spec, &mut n, &none, &HashMap::new(), width, 1, None);
    ui.label(egui::RichText::new(unit).color(crate::theme::muted()));
    if out.changed
        && let Input::Num(x) = n
    {
        *v = x as f32 / k;
    }
    out.changed
}

/// The default to go back to, for a value `v` of `spec` changed from it: a number or a choice on one line (not a
/// seed, whose default is nothing to go back to, nor a file); none while it is at its default. Marked where its label
/// is, a double-click there putting it back.
pub fn changed_default(spec: &InputSpec, v: Option<&Input>) -> Option<Input> {
    let kinds = matches!(spec.kind, InputKind::Num { .. } | InputKind::Enum { .. });
    if !kinds || crate::editor::is_seed(spec) || spec.ui.multiline || spec.ui.folder.is_some() {
        return None;
    }
    crate::editor::default_lit(spec).filter(|d| v != Some(d))
}

/// A seed's mode button's side, beside a field `h` high.
pub fn seed_side(h: f32) -> f32 {
    (0.7 * h).max(8.0)
}

/// A field's text (a number's figures, a drop-down's value) in from the field's inset by this, in whole points, at a
/// field scale `z` (its height / 26). (A button's padding is a margin, in whole points.)
fn value_pad(z: f32) -> f32 {
    (6.0 * z).round()
}

/// Where a field's text starts: a number's figures and a drop-down's value line up at their left.
fn value_left(field: egui::Rect, z: f32) -> f32 {
    field.min.x + 2.0 * z + value_pad(z)
}

/// A drop-down `width` wide showing `text` (in `color`), laid out as a number field is: its value starting where a
/// number's figures start, its arrow (small, as the − and + are) standing where they meet. Its list (`contents`, at
/// most `height` tall, else egui's) is in the app's own sizes, not the canvas's, as wide as its widest row and at least
/// as wide as the field (`contents` is given that least width for its rows); a click inside it (on a filter) leaves it open, picking a row (`ui.close()`) or a click
/// outside closes it.
fn choice_box<R>(
    ui: &mut egui::Ui,
    id: Id,
    width: f32,
    text: String,
    color: Option<egui::Color32>,
    height: Option<f32>,
    contents: impl FnOnce(&mut egui::Ui, f32) -> R,
) -> egui::InnerResponse<Option<R>> {
    let h = ui.spacing().interact_size.y;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::click());
    let list = id.with("list");
    let open = egui::Popup::is_id_open(ui.ctx(), list);
    // (closed: its highlight and its filter gone, so it opens afresh)
    if !open {
        ui.data_mut(|d| {
            d.remove::<usize>(highlight_id(id));
            d.remove::<String>(filter_id(id));
        });
    }
    let (bw, z) = (steps_w(h) / 2.0, h / 26.0);
    let p = ui.painter();
    p.rect(
        rect,
        egui::CornerRadius::same(crate::theme::RADIUS),
        crate::theme::field(),
        egui::Stroke::new(
            1.0,
            if open {
                crate::theme::accent()
            } else {
                crate::theme::hair()
            },
        ),
        egui::StrokeKind::Inside,
    );
    let left = value_left(rect, z);
    let galley = cut_choice(ui, text, color, rect.max.x - 2.0 * bw - left);
    p.galley(
        egui::pos2(left, rect.center().y - galley.size().y / 2.0),
        galley,
        ui.visuals().widgets.inactive.text_color(),
    );
    let arrow = if open {
        crate::theme::accent()
    } else if resp.hovered() && ui.is_enabled() {
        crate::theme::text()
    } else {
        crate::theme::faint()
    };
    let c = egui::pos2(rect.max.x - bw, rect.center().y);
    let (a, b) = ((3.5 * z).round().max(3.0), (2.0 * z).max(1.5));
    p.add(egui::Shape::convex_polygon(
        vec![c + egui::vec2(-a, -b), c + egui::vec2(a, -b), c + egui::vec2(0.0, b)],
        arrow,
        egui::Stroke::NONE,
    ));
    let height = height.unwrap_or_else(|| ui.ctx().global_style().spacing.combo_height);
    let inner = egui::Popup::menu(&resp)
        .id(list)
        .layout(egui::Layout::top_down(egui::Align::Min))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            // (its rows at least the field's width, inside the list's frame and its edge: each row is given its width, as
            // rows that fill the list would keep it as wide as it last was)
            let least = rect.width() - ui.spacing().menu_margin.sum().x - 2.0 * ui.visuals().window_stroke.width;
            // (its full height whenever its rows overflow it: the list keeps the size it had, and a filter cleared, or
            // the list opened again, would otherwise leave it as short as the filter had made it)
            egui::ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    contents(ui, least)
                })
                .inner
        })
        .map(|r| r.inner);
    egui::InnerResponse { inner, response: resp }
}

/// The widget for `v`, `width` wide; a multiline text shows `rows` lines, or fills `fill` (its box's whole height, on a
/// node). A file's drop-down lists the engine's
/// `files`, each model with the family the engine read from it (`families`), or greyed with why it has none.
#[allow(clippy::too_many_arguments)]
pub fn value_widget(
    ui: &mut egui::Ui,
    id: Id,
    spec: &InputSpec,
    v: &mut Input,
    files: &HashMap<String, Vec<String>>,
    families: &HashMap<String, Result<String, String>>,
    width: f32,
    rows: usize,
    fill: Option<f32>,
) -> Out {
    let mut out = Out::default();
    let u = &spec.ui;
    match (&spec.kind, v) {
        (_, Input::Num(x)) if !u.choices.is_empty() || matches!(spec.kind, InputKind::Enum { .. }) => {
            let count = match (&spec.kind, u.choices.len()) {
                (InputKind::Enum { n }, 0) => *n as i64,
                (_, c) => c as i64,
            };
            let name = |k: i64| u.choices.get(k as usize).cloned().unwrap_or_else(|| k.to_string());
            choice_box(ui, id, width, name(*x), None, None, |ui, least| {
                let n = count.min(1000);
                let font = egui::TextStyle::Body.resolve(ui.style());
                let pad = ui.spacing().button_padding.x;
                let w = (0..n)
                    .map(|k| {
                        let g = ui
                            .ctx()
                            .fonts_mut(|f| f.layout_no_wrap(name(k), font.clone(), egui::Color32::PLACEHOLDER));
                        g.size().x + 2.0 * pad
                    })
                    .fold(least, f32::max);
                // a long list: a filter at its top (type a few letters, Enter picks the only one left)
                let keys = ListKeys::take(ui);
                let (q, typed) = if n as usize > FILTER_FROM {
                    filter_box(ui, id, w)
                } else {
                    (String::new(), false)
                };
                let rows: Vec<i64> = (0..n)
                    .filter(|k| q.is_empty() || name(*k).to_lowercase().contains(&q))
                    .collect();
                // (from the chosen row; typed, from it if still listed, else the first)
                let at = rows.iter().position(|k| k == x).or((!q.is_empty()).then_some(0));
                let (hi, pick, moved) = keys.apply(ui, id, rows.len(), at, typed);
                if rows.is_empty() {
                    ui.weak("Nothing matches.");
                }
                for (i, &k) in rows.iter().enumerate() {
                    let text = egui::RichText::new(name(k)).text_style(egui::TextStyle::Body);
                    let r = ui.add(crate::theme::selectable(*x == k, text).min_size(egui::vec2(w, 0.0)));
                    if hi == Some(i) {
                        highlight(ui, &r, moved);
                    }
                    if r.clicked() || pick == Some(i) {
                        if *x != k {
                            *x = k;
                            out.changed = true;
                        }
                        ui.close();
                    }
                }
            });
        }
        (InputKind::Num { lo, hi }, Input::Num(x)) => {
            let scale = 10f64.powi(u.decimals as i32);
            let mut f = *x as f64 / scale;
            let (flo, fhi) = (*lo as f64 / scale, *hi as f64 / scale);
            let step = u.step.unwrap_or(1).max(1) as f64 / scale;
            // one rule for every number: a field the width of the column, the figures at its left (where a
            // drop-down's value starts, `value_left`) in a fixed-width face, a − and + at its right (`steps_w`); a
            // slider's field (a small range) filled from its left to its value, a drag anywhere along it setting the
            // value there
            let h = ui.spacing().interact_size.y;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover());
            let z = h / 26.0;
            ui.painter().rect(
                rect,
                egui::CornerRadius::same(crate::theme::RADIUS),
                crate::theme::field(),
                egui::Stroke::new(1.0, crate::theme::hair()),
                egui::StrokeKind::Inside,
            );
            let bw = steps_w(h) / 2.0;
            let body = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x - 2.0 * bw, rect.max.y));
            let figures = body;
            if u.slider {
                let frac = if fhi > flo {
                    ((f - flo) / (fhi - flo)).clamp(0.0, 1.0)
                } else {
                    0.0
                } as f32;
                // (the track: the field up to its −, rounded at the field's left)
                let inner = rect.shrink(1.0);
                let track = egui::Rect::from_min_max(inner.min, egui::pos2(body.max.x, inner.max.y));
                let fill =
                    egui::Rect::from_min_max(track.min, egui::pos2(track.min.x + track.width() * frac, track.max.y));
                let round = crate::theme::RADIUS.saturating_sub(1);
                ui.painter().with_clip_rect(fill.intersect(ui.clip_rect())).rect_filled(
                    track,
                    egui::CornerRadius {
                        nw: round,
                        sw: round,
                        ne: 0,
                        se: 0,
                    },
                    crate::theme::accent().gamma_multiply(0.28),
                );
            }
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(figures.shrink2(egui::vec2(2.0 * z, 1.0 * z)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            {
                let st = child.style_mut();
                st.override_font_id = Some(crate::theme::mono(12.0 * z));
                // (typing a value: egui's text box takes the drag value's text style, not the override, so that
                // style is the same face and size too)
                let num = egui::TextStyle::Name("number".into());
                st.text_styles.insert(num.clone(), crate::theme::mono(12.0 * z));
                st.drag_value_text_style = num;
                // the figures as tall as the field holds and no wider than they are: centred in it, at its left
                // (a drag value is otherwise at least a button's size, so it sat low in the field)
                st.spacing.interact_size = egui::vec2(0.0, rect.height() - 2.0 * z);
                // in from the field's left as a drop-down's value is (`value_left`)
                st.spacing.button_padding.x = value_pad(z);
                // and no button drawn round them, hovered or pressed: the field is the frame (a press showed a box
                // the figures' size until the click let go and the text box took over)
                for w in [
                    &mut st.visuals.widgets.inactive,
                    &mut st.visuals.widgets.hovered,
                    &mut st.visuals.widgets.active,
                ] {
                    w.bg_fill = egui::Color32::TRANSPARENT;
                    w.weak_bg_fill = egui::Color32::TRANSPARENT;
                    w.bg_stroke = egui::Stroke::NONE;
                    w.expansion = 0.0;
                }
                for w in [&mut st.visuals.widgets.inactive, &mut st.visuals.widgets.hovered] {
                    w.bg_fill = egui::Color32::TRANSPARENT;
                    w.weak_bg_fill = egui::Color32::TRANSPARENT;
                    w.bg_stroke = egui::Stroke::NONE;
                }
            }
            // typing a value (a click on the figures, or on a slider's field): Pixelago's own text box where the
            // figures are, the same face and size and place (egui's, the drag value's own, sits a pixel or so off),
            // the field's edge in the accent while it has the keyboard
            let edit_id = id.with("typing");
            let typing = ui.memory(|m| m.has_focus(edit_id));
            // (the value as it shows, all of it selected, so what is typed replaces it)
            let start = |ui: &egui::Ui, f: f64| {
                let text = format!("{f:.*}", u.decimals as usize);
                let mut st = egui::text_edit::TextEditState::default();
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(text.chars().count()),
                )));
                st.store(ui.ctx(), edit_id);
                ui.data_mut(|d| d.insert_temp(edit_id, text));
                ui.memory_mut(|m| m.request_focus(edit_id));
            };
            let r = if typing {
                ui.painter().rect_stroke(
                    rect,
                    egui::CornerRadius::same(crate::theme::RADIUS),
                    egui::Stroke::new(1.0, crate::theme::accent()),
                    egui::StrokeKind::Inside,
                );
                // where the figures stand at rest, worked out afresh each frame (so a zoom while typing moves them
                // as it would at rest)
                let er = figures.shrink2(egui::vec2(2.0 * z, 1.0 * z));
                let er = egui::Rect::from_min_max(egui::pos2(value_left(rect, z), er.min.y), er.max);
                let mut text: String = ui.data_mut(|d| d.get_temp(edit_id).unwrap_or_default());
                // ↑ and ↓ step what is typed (from the value it shows, or the field's own if it is no number yet),
                // all of it selected again so typing still replaces it
                // (counted, with Shift or Ctrl as well: presses quicker than the frames all count)
                let steps = ui.input_mut(|i| {
                    let mut n = 0i32;
                    for m in [egui::Modifiers::NONE, egui::Modifiers::COMMAND] {
                        n += i.count_and_consume_key(m, egui::Key::ArrowUp) as i32;
                        n -= i.count_and_consume_key(m, egui::Key::ArrowDown) as i32;
                    }
                    n
                });
                if steps != 0 {
                    let v = text.trim().replace(',', ".").parse::<f64>().unwrap_or(f);
                    let by = step * pace(ui) * steps as f64;
                    let v = ((v + by) / (step * pace(ui))).round() * step * pace(ui);
                    let k = 10f64.powi(u.decimals as i32);
                    let v = ((v * k).round() / k).clamp(flo, fhi);
                    start(ui, v);
                    text = format!("{v:.*}", u.decimals as usize);
                }
                let font = crate::theme::mono(12.0 * z);
                let mut ed = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(er)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                ed.set_style(child.style().clone());
                // the figures centred on their row as the drag value's are (a text box's sit on its foot, a pixel off
                // at some scales)
                let mut centred = |ui: &egui::Ui, t: &dyn egui::TextBuffer, _: f32| {
                    let v = ui.visuals();
                    let color = v.override_text_color.unwrap_or_else(|| v.widgets.inactive.text_color());
                    let mut fmt = egui::TextFormat::simple(font.clone(), color);
                    fmt.valign = egui::Align::Center;
                    let job = egui::text::LayoutJob::single_section(t.as_str().to_owned(), fmt);
                    ui.ctx().fonts_mut(|fo| fo.layout_job(job))
                };
                let te = ed.add(
                    TextEdit::singleline(&mut text)
                        .id(edit_id)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .layouter(&mut centred)
                        .vertical_align(egui::Align::Center)
                        .desired_width(er.width())
                        .min_size(er.size()),
                );
                if te.lost_focus() {
                    if !ui.input(|i| i.key_pressed(egui::Key::Escape))
                        && let Ok(v) = text.trim().replace(',', ".").parse::<f64>()
                    {
                        f = v.clamp(flo, fhi);
                    }
                    ui.data_mut(|d| d.remove_temp::<String>(edit_id));
                } else {
                    ui.data_mut(|d| d.insert_temp(edit_id, text));
                }
                te
            } else {
                let r = child.add(
                    DragValue::new(&mut f)
                        .range(flo..=fhi)
                        .speed(step * 0.25)
                        .fixed_decimals(u.decimals as usize),
                );
                if r.clicked() {
                    start(ui, f);
                }
                if u.slider && ui.is_enabled() {
                    // over the whole field (the figures' drag included): a drag sets the value where the pointer is
                    // along it, in whole steps; a click types one
                    let fr = ui.interact(figures, id.with("fill"), egui::Sense::click_and_drag());
                    if (fr.dragged() || fr.drag_started())
                        && let Some(p) = fr.interact_pointer_pos()
                    {
                        let t = ((p.x - body.min.x) / body.width()).clamp(0.0, 1.0) as f64;
                        f = ((flo + t * (fhi - flo)) / step).round() * step;
                        f = f.clamp(flo, fhi);
                    }
                    if fr.clicked() {
                        start(ui, f);
                    }
                    if fr.hovered() || fr.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    r | fr
                } else if ui.is_enabled() {
                    // over the whole field up to its − (the figures' own drag included): a drag left or right moves
                    // the value from where it was, as dragging the figures does; a click types one
                    let fr = ui.interact(figures, id.with("drag"), egui::Sense::click_and_drag());
                    // (the value the drag has reached, unrounded and kept in range, so a turn back moves it at once;
                    // Shift moves it a tenth as fast, Ctrl ten times)
                    let from = id.with("drag from");
                    if fr.drag_started() {
                        ui.data_mut(|d| d.insert_temp(from, f));
                    }
                    if fr.dragged()
                        && let Some(acc) = ui.data(|d| d.get_temp::<f64>(from))
                    {
                        // (from the press on the frame the drag starts: the way to its threshold counts)
                        let dx = if fr.drag_started() {
                            fr.total_drag_delta().map_or(0.0, |d| d.x)
                        } else {
                            fr.drag_delta().x
                        } as f64;
                        let acc = (acc + dx * step * 0.25 * pace(ui)).clamp(flo, fhi);
                        ui.data_mut(|d| d.insert_temp(from, acc));
                        let k = 10f64.powi(u.decimals as i32);
                        f = ((acc * k).round() / k).clamp(flo, fhi);
                    }
                    if fr.drag_stopped() {
                        ui.data_mut(|d| d.remove_temp::<f64>(from));
                    }
                    if fr.clicked() {
                        start(ui, f);
                    }
                    if fr.hovered() || fr.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    r | fr
                } else {
                    r
                }
            };
            // − and +, a step down and up (held, again and again)
            for (i, up) in [(0.0, false), (1.0, true)] {
                let br = egui::Rect::from_min_size(egui::pos2(body.max.x + i * bw, rect.min.y), egui::vec2(bw, h));
                let at_end = if up { f >= fhi } else { f <= flo };
                let b = ui.interact(br, id.with(("step", up)), egui::Sense::click());
                // a press steps once; held, it steps on after a moment, ten times a second
                let held = ui.data(|d| d.get_temp::<f64>(id.with(("held", up))));
                let now = ui.input(|i| i.time);
                let mut go = b.is_pointer_button_down_on() && held.is_none();
                if b.is_pointer_button_down_on() {
                    match held {
                        None => {
                            ui.data_mut(|d| d.insert_temp(id.with(("held", up)), now + 0.4));
                        }
                        Some(t) if now >= t => {
                            go = true;
                            ui.data_mut(|d| d.insert_temp(id.with(("held", up)), now + 0.1));
                        }
                        Some(_) => {}
                    }
                    ui.ctx().request_repaint();
                } else if held.is_some() {
                    ui.data_mut(|d| d.remove_temp::<f64>(id.with(("held", up))));
                }
                if go && !at_end {
                    // to the next whole step that way (one off the grid lands on it)
                    let k = f / step;
                    let k = if up {
                        (k + 1e-9).floor() + 1.0
                    } else {
                        (k - 1e-9).ceil() - 1.0
                    };
                    f = (k * step).clamp(flo, fhi);
                }
                let live = ui.is_enabled() && !at_end;
                if b.hovered() && live {
                    ui.painter().rect_filled(
                        br.shrink(2.0 * z),
                        egui::CornerRadius::same(crate::theme::RADIUS.saturating_sub(1)),
                        crate::theme::hair(),
                    );
                }
                let color = if !live {
                    crate::theme::faint().gamma_multiply(0.5)
                } else if b.is_pointer_button_down_on() {
                    crate::theme::accent()
                } else if b.hovered() {
                    crate::theme::text()
                } else {
                    crate::theme::faint()
                };
                let (c, a) = (br.center(), (4.0 * z).round().max(3.0));
                let stroke = egui::Stroke::new((1.5 * z).max(1.0), color);
                ui.painter()
                    .line_segment([c - egui::vec2(a, 0.0), c + egui::vec2(a, 0.0)], stroke);
                if up {
                    ui.painter()
                        .line_segment([c - egui::vec2(0.0, a), c + egui::vec2(0.0, a)], stroke);
                }
            }
            // whole steps once a drag ends (steps are the engine's: sides in multiples of 16); a typed value too in a
            // field of whole numbers (a side, a tile), while a fraction typed (a scale of 2.1, a cfg of 3.7) stays as typed
            let snap = u.step.is_some() && (r.drag_stopped() || (r.lost_focus() && u.decimals == 0));
            let mut new = (f * scale).round().clamp(*lo as f64, *hi as f64) as i64;
            if snap {
                new = snap_to_step(new, u.step.unwrap().into(), *lo, *hi);
            }
            if new != *x {
                *x = new;
                out.changed = true;
            }
        }
        (InputKind::Text, Input::Text(t)) if u.folder.is_some() => {
            let folder = u.folder.clone().unwrap_or_default();
            let list = files.get(&folder);
            if list.is_none() {
                out.want_files = Some(folder.clone());
            }
            let shown = if t.is_empty() {
                "(choose)".to_string()
            } else {
                base_name(t).to_string()
            };
            let missing = list.is_some_and(|l| !t.is_empty() && !l.contains(t));
            let color = missing.then(crate::theme::err_text);
            let r = choice_box(ui, id, width, shown, color, Some(320.0), |ui, least| {
                // (the list is what the engine has; a picture on this computer is chosen in the system's dialog)
                if u.image {
                    // (a button as elsewhere: a list's own style leaves out the frame, and it read as a heading)
                    let clicked = ui
                        .scope(|ui| {
                            ui.set_style(ui.ctx().global_style());
                            ui.button("Choose from this computer…").clicked()
                        })
                        .inner;
                    if clicked {
                        out.choose = true;
                        ui.close();
                    }
                    ui.add_space(4.0);
                }
                match list {
                    Some(l) if !l.is_empty() => {
                        // a row: a file in a subfolder shows its path under the folder, a model's family after its
                        // name in Faint, a file that is not one Pixelago runs greyed
                        let row = |ui: &egui::Ui, name: &str| {
                            let label = name.strip_prefix(&format!("{folder}/")).unwrap_or(name);
                            let fmt = |c| egui::TextFormat {
                                font_id: egui::TextStyle::Body.resolve(ui.style()),
                                color: c,
                                ..Default::default()
                            };
                            let mut job = egui::text::LayoutJob::default();
                            let family = families.get(name);
                            job.append(
                                label,
                                0.0,
                                fmt(if matches!(family, Some(Err(_))) {
                                    crate::theme::faint()
                                } else {
                                    crate::theme::text()
                                }),
                            );
                            // (a file of several families, `|` between them, says each)
                            if let Some(Ok(f)) = family {
                                job.append(
                                    &format!("  ·  {}", f.replace('|', " or ")),
                                    0.0,
                                    fmt(crate::theme::faint()),
                                );
                            }
                            job
                        };
                        // the list as wide as its widest row, filtered or not (so it keeps its width as one types)
                        let pad = ui.spacing().button_padding.x;
                        let widest = l
                            .iter()
                            .map(|n| ui.ctx().fonts_mut(|f| f.layout_job(row(ui, n))).size().x)
                            .fold(160.0_f32, f32::max)
                            + 2.0 * pad;
                        let widest = widest.max(least);
                        // type to narrow a long list (kept while the drop-down is open)
                        let keys = ListKeys::take(ui);
                        let (q, typed) = filter_box(ui, id, widest);
                        let rows: Vec<_> = l
                            .iter()
                            .map(|name| (name, row(ui, name)))
                            // (its name or its family: "flux.2" finds a FLUX.2 file whatever its name)
                            .filter(|(_, job)| q.is_empty() || job.text.to_lowercase().contains(&q))
                            .collect();
                        let shown = rows.len();
                        // (a filter typed: the highlight starts over, on the chosen file if it is still listed)
                        let at = rows
                            .iter()
                            .position(|(name, _)| *name == t)
                            .or((!q.is_empty()).then_some(0));
                        let (hi, pick, moved) = keys.apply(ui, id, shown, at, typed);
                        for (i, (name, job)) in rows.into_iter().enumerate() {
                            let family = families.get(name);
                            let r = ui.add(crate::theme::selectable(t == name, job).min_size(egui::vec2(widest, 0.0)));
                            if hi == Some(i) {
                                highlight(ui, &r, moved);
                            }
                            let r = match family {
                                Some(Err(why)) => r.on_hover_text(why),
                                _ => r,
                            };
                            if r.clicked() || pick == Some(i) {
                                *t = name.clone();
                                out.changed = true;
                                ui.close();
                            }
                        }
                        if shown == 0 {
                            ui.weak("No file matches.");
                        }
                    }
                    Some(_) => {
                        ui.weak(if u.image {
                            "No pictures in the engine's input folder yet."
                        } else {
                            "No files in this folder."
                        });
                    }
                    None => {
                        ui.weak("Asking the engine…");
                    }
                }
            });
            // (the chosen file's whole path on hover; none while nothing is chosen, which would be an empty tooltip)
            if missing {
                r.response
                    .on_hover_text(format!("{t}\nnot in the engine's {folder} folder"));
            } else if !t.is_empty() {
                r.response.on_hover_text(t.clone());
            }
        }
        (InputKind::Text, Input::Text(t)) if u.multiline => {
            // a long text scrolls inside its box rather than growing past it
            let line = ui.text_style_height(&egui::TextStyle::Body);
            // (scaled with the canvas when on a node: the style's text sizes carry the zoom)
            let z = ui
                .style()
                .text_styles
                .get(&egui::TextStyle::Body)
                .map_or(1.0, |f| f.size / 13.0);
            // the box: its lines, or the whole height it is given; the text area inside it, less its margins and border
            let max_h = fill.unwrap_or(rows as f32 * line + 2.0 * ui.spacing().button_padding.y + 4.0 * z);
            let inner = max_h - 2.0 * (4.0 * z).round() - 2.0;
            // (filling: as many whole lines as fill the box, the whole of it but a part of a line taking a click)
            // (its text in the font the style sets for values, on a node the numbers' size; else the body's)
            let font = ui
                .style()
                .override_font_id
                .clone()
                .unwrap_or_else(|| egui::TextStyle::Body.resolve(ui.style()));
            let fill_rows = if fill.is_some() {
                ((inner / ui.fonts_mut(|f| f.row_height(&font))) as usize).max(1)
            } else {
                rows
            };
            // the box is the frame; the text scrolls inside it
            egui::Frame::NONE
                .fill(crate::theme::field())
                .stroke(egui::Stroke::new(1.0, crate::theme::hair()))
                .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS))
                .inner_margin(egui::Margin::symmetric(
                    (6.0 * z).round() as i8,
                    (4.0 * z).round() as i8,
                ))
                .show(ui, |ui| {
                    ui.set_width(width - 14.0 * z);
                    // (top down: the field's row centres what it holds, and would centre the text in its box, lower or
                    // higher as the zoom leaves a part of a line spare)
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(id.with("scroll"))
                            .max_height(inner)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                // on the canvas, its lines kept while zooming
                                let mut steady = crate::steady::text_edit(
                                    font.clone(),
                                    None,
                                    z,
                                    // (the box's text area at zoom 1, the scroll bar's room always kept)
                                    width / z - 14.0 - ui.spacing().scroll.allocated_width(),
                                );
                                // (Pixelago's own menu on a right-click: `text_box`)
                                let tid = id.with("text");
                                let before = crate::text_box::before(ui, tid, t);
                                let mut te = TextEdit::multiline(t)
                                    .id(tid)
                                    .font(font.clone())
                                    .frame(egui::Frame::NONE)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(fill_rows);
                                if fill.is_some() {
                                    te = te.layouter(&mut steady);
                                }
                                let mut shown = te.show(ui);
                                crate::text_box::after(ui, tid, t, &mut shown, before);
                                if shown.response.changed() {
                                    out.changed = true;
                                }
                            });
                    });
                });
        }
        (InputKind::Text, Input::Text(t)) => {
            let tid = id.with("text");
            let before = crate::text_box::before(ui, tid, t);
            // the field's height and its text's inset those of a number's (its figures at `value_left`)
            let h = ui.spacing().interact_size.y;
            let z = h / 26.0;
            // (the box is as tall as its text and its margin: the margin above and below makes up the rest)
            let font = ui
                .style()
                .override_font_id
                .clone()
                .unwrap_or_else(|| egui::TextStyle::Body.resolve(ui.style()));
            let line = ui.fonts_mut(|f| f.row_height(&font));
            let (mx, my) = ((2.0 * z + value_pad(z)).round(), ((h - line) / 2.0).max(0.0));
            let mut shown = TextEdit::singleline(t)
                .id(tid)
                .desired_width(width)
                .margin(egui::Margin {
                    left: mx as i8,
                    right: mx as i8,
                    top: my.floor() as i8,
                    bottom: (2.0 * my).floor() as i8 - my.floor() as i8,
                })
                .show(ui);
            crate::text_box::after(ui, tid, t, &mut shown, before);
            if shown.response.changed() {
                out.changed = true;
            }
        }
        // a value of the wrong kind (a graph loaded from JSON): reset it to the input's kind
        (_, v) => {
            if ui
                .button("reset")
                .on_hover_text("This value is not of the input's kind.")
                .clicked()
                && let Some(d) = crate::editor::default_lit(spec)
            {
                *v = d;
                out.changed = true;
            }
        }
    }
    out
}

/// A value moved to the nearest whole multiple of `step` (stored units), kept within `lo..=hi`. Multiples count from
/// zero, not from the minimum: 2.00 stays 2.00 in steps of 0.25 even when the minimum is 0.01.
pub fn snap_to_step(v: i64, step: i64, lo: i64, hi: i64) -> i64 {
    let s = step.max(1);
    ((v as f64 / s as f64).round() as i64 * s).clamp(lo, hi)
}

/// ↺ at `r` (a seed's mode button's side, just after it): the seed the last run sent, `last`, while the field shows
/// another; a click (when `enabled`) asks to go back to it. Painted with `p` (clipped to its node on the canvas).
pub fn last_seed_button(
    ui: &mut egui::Ui,
    id: Id,
    r: egui::Rect,
    last: i64,
    enabled: bool,
    z: f32,
    p: &egui::Painter,
) -> bool {
    let tip = format!("The last run used {last}: click to go back to it (fixed)");
    icon_button(
        ui,
        id.with("last seed"),
        r,
        crate::icons::Icon::Reset,
        &tip,
        enabled,
        z,
        p,
    )
}

/// A small icon button beside a label (a seed's ↺, a text's ⤢ and copy, the choices' dice), on the square `r`: the
/// icon faint, on hover a backdrop, the icon in the text's colour and the arrow cursor; while not `enabled`, drawn but
/// taking no click. Painted with `p`, at a scale `z`. Whether it was clicked.
#[allow(clippy::too_many_arguments)]
pub fn icon_button(
    ui: &mut egui::Ui,
    id: Id,
    r: egui::Rect,
    icon: crate::icons::Icon,
    tip: &str,
    enabled: bool,
    z: f32,
    p: &egui::Painter,
) -> bool {
    let resp = ui.interact(r, id, egui::Sense::click());
    let lit = resp.hovered() && enabled;
    if lit {
        p.rect_filled(r, egui::CornerRadius::same((4.0 * z) as u8), crate::theme::raised_hi());
        ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
    }
    let ink = if lit {
        crate::theme::text()
    } else {
        crate::theme::faint()
    };
    crate::icons::paint(p, r.center(), icon, ink, 11.0 * z);
    resp.on_hover_text(tip).clicked() && enabled
}

/// A seed's mode button, at `at` (screen; on a node, just after the seed's label, a `seed_side` square): its icon
/// the mode, in the accent (an equals sign, fixed; a wiggly arrow, random; an arrow up or down, increment or
/// decrement), a click a menu of the modes. `z`: the zoom (1 in a panel).
pub fn seed_button(
    ui: &mut egui::Ui,
    id: Id,
    at: egui::Rect,
    now: crate::editor::SeedCtl,
    z: f32,
) -> Option<crate::editor::SeedCtl> {
    use crate::editor::SeedCtl;
    let (r, side) = (at, at.height());
    let resp = ui.interact(r, id.with("seed mode"), egui::Sense::click());
    let p = ui.painter();
    if resp.hovered() || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp)) {
        p.rect_filled(r, egui::CornerRadius::same((4.0 * z) as u8), crate::theme::raised_hi());
    }
    let c = crate::theme::accent();
    let s = egui::Stroke::new((1.4 * z).max(1.0), c);
    // the icon in a box 60 % of the button's side
    let (m, u) = (r.center(), side * 0.3);
    let at = |x: f32, y: f32| m + egui::vec2(x * u, y * u);
    let head = |tip: egui::Pos2, dir: egui::Vec2| {
        let (a, b) = (dir.rot90() * 0.45 * u, -dir * 0.45 * u);
        p.line_segment([tip, tip + b + a], s);
        p.line_segment([tip, tip + b - a], s);
    };
    match now {
        SeedCtl::Fixed => {
            // an equals sign: it stays the same
            p.line_segment([at(-0.85, -0.4), at(0.85, -0.4)], s);
            p.line_segment([at(-0.85, 0.4), at(0.85, 0.4)], s);
        }
        SeedCtl::Random => {
            // a wiggly arrow: up over a hook at the top, down to the bottom left, a swoop up to the right ending
            // level in an arrowhead (a little larger than the other icons: it has more to show)
            let w = |x: f32, y: f32| m + egui::vec2(x, y) * side * 0.36;
            let cubic = |a: [f32; 8]| {
                (0..=10).map(move |i| {
                    let t = i as f32 / 10.0;
                    let k = [
                        (1.0 - t).powi(3),
                        3.0 * (1.0 - t).powi(2) * t,
                        3.0 * (1.0 - t) * t * t,
                        t.powi(3),
                    ];
                    let x = k[0] * a[0] + k[1] * a[2] + k[2] * a[4] + k[3] * a[6];
                    let y = k[0] * a[1] + k[1] * a[3] + k[2] * a[5] + k[3] * a[7];
                    w(x, y)
                })
            };
            let pts: Vec<egui::Pos2> = cubic([-0.85, 0.15, -0.95, -1.0, 0.15, -1.0, -0.05, -0.3])
                .chain(cubic([-0.05, -0.3, -0.25, 0.1, -0.6, 0.85, 0.05, 0.8]).skip(1))
                .chain(cubic([0.05, 0.8, 0.35, 0.8, 0.25, 0.0, 0.5, 0.0]).skip(1))
                // (level before the arrowhead, so the turn stays clear of its arms)
                .chain([w(0.88, 0.0)])
                .collect();
            p.add(egui::Shape::line(pts, s));
            let tip = w(0.95, 0.0);
            let arm = side * 0.36 * 0.4;
            p.line_segment([tip, tip + egui::vec2(-arm, -arm)], s);
            p.line_segment([tip, tip + egui::vec2(-arm, arm)], s);
        }
        SeedCtl::Increment | SeedCtl::Decrement => {
            let up = now == SeedCtl::Increment;
            let (tip, tail) = if up {
                (at(0.0, -1.0), at(0.0, 1.0))
            } else {
                (at(0.0, 1.0), at(0.0, -1.0))
            };
            p.line_segment([tail, tip], s);
            head(
                tip,
                if up {
                    egui::vec2(0.0, -1.0)
                } else {
                    egui::vec2(0.0, 1.0)
                },
            );
        }
    }
    let name = |c: SeedCtl| match c {
        SeedCtl::Fixed => "Fixed",
        SeedCtl::Random => "Random",
        SeedCtl::Increment => "Increment",
        SeedCtl::Decrement => "Decrement",
    };
    let resp = resp.on_hover_text(format!("Seed: {} on each run", name(now).to_lowercase()));
    let mut pick = None;
    egui::Popup::menu(&resp).id(id.with("seed menu")).show(|ui| {
        ui.label(
            egui::RichText::new("On each run")
                .color(crate::theme::faint())
                .size(11.5),
        );
        for c in SeedCtl::ALL {
            if ui.add(crate::theme::selectable(now == c, name(c))).clicked() {
                pick = Some(c);
                ui.close();
            }
        }
    });
    pick
}

#[cfg(test)]
mod tests {
    use super::snap_to_step;

    #[test]
    fn steps_count_from_zero() {
        // scale by: 0.01..8.00 in steps of 0.25
        assert_eq!(snap_to_step(200, 25, 1, 800), 200);
        assert_eq!(snap_to_step(210, 25, 1, 800), 200);
        assert_eq!(snap_to_step(213, 25, 1, 800), 225);
        // below the first step: the minimum, above the last: the maximum
        assert_eq!(snap_to_step(5, 25, 1, 800), 1);
        assert_eq!(snap_to_step(799, 25, 1, 790), 790);
        // sides in multiples of 16
        assert_eq!(snap_to_step(1000, 16, 0, 16384), 1008);
    }

    /// A text's buttons after its label: ⤢ asks for the large editor, copy puts the whole text on the clipboard
    /// (and says so on hover); neither takes a click while disabled (a node over them).
    #[test]
    fn a_texts_buttons_open_the_large_editor_and_copy_it() {
        use egui::{Pos2, Rect, pos2, vec2};
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let first = Rect::from_min_size(pos2(100.0, 50.0), vec2(18.0, 18.0));
        let copy = first.translate(vec2(20.0, 0.0));
        let frame = |events: Vec<egui::Event>, off: bool| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut expand = false;
            let out = ctx.run_ui(raw, |ui| {
                if off {
                    ui.disable();
                }
                let p = ui.painter().clone();
                expand = super::text_buttons(ui, egui::Id::new("t"), first, "a cat", 1.0, &p);
            });
            let copied = out
                .platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == "a cat"));
            (expand, copied)
        };
        let click = |at: Pos2, off: bool| {
            let b = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            [vec![egui::Event::PointerMoved(at)], vec![b(true)], vec![b(false)]]
                .into_iter()
                .map(|e| frame(e, off))
                .fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1))
        };
        assert_eq!(click(first.center(), false), (true, false), "⤢");
        assert_eq!(click(copy.center(), false), (false, true), "copy");
        assert_eq!(click(first.center(), true), (false, false), "disabled: ⤢");
        assert_eq!(click(copy.center(), true), (false, false), "disabled: copy");
    }

    /// A number or a choice on one line, away from its default, is marked with the default to go back to; at its
    /// default, or a seed, a text or a file, it is not.
    #[test]
    fn a_changed_number_or_choice_has_its_default_to_go_back_to() {
        use pixelago_protocol::{Input, InputKind, InputSpec, InputUi};
        let spec = |name: &str, kind, ui| InputSpec {
            name: name.into(),
            kind,
            ui,
        };
        let num = spec("cfg", InputKind::Num { lo: 0, hi: 100 }, InputUi::default());
        let d = crate::editor::default_lit(&num).expect("a default");
        assert_eq!(super::changed_default(&num, Some(&d)), None, "at its default");
        let away = match &d {
            Input::Num(v) => Input::Num(v + 1),
            _ => unreachable!(),
        };
        assert_eq!(super::changed_default(&num, Some(&away)), Some(d.clone()));
        let seed = spec("seed", InputKind::Num { lo: 0, hi: 100 }, InputUi::default());
        assert!(crate::editor::is_seed(&seed));
        assert_eq!(super::changed_default(&seed, Some(&away)), None, "a seed");
        let text = spec("text", InputKind::Text, InputUi::default());
        assert_eq!(
            super::changed_default(&text, Some(&Input::Text("x".into()))),
            None,
            "a text"
        );
    }
}
