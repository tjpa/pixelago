//! Text that keeps its lines while the canvas zooms.
//!
//! egui lays text out afresh at each size, in whole pixels: each line's height is rounded, and each letter's advance.
//! So the same text, laid out at a zoom a little larger or smaller, can break its lines at other words, and its line
//! spacing grows in steps; zooming, words hop between lines and the lines jump. `layout` breaks a text's lines once,
//! as they are at zoom 1, and sets each of them at the zoom asked for, each line at its own place scaled (to the
//! nearest pixel, each on its own: the steps do not add up). What a zoom changes is then the size, smoothly.

use std::sync::Arc;

use egui::text::{ByteIndex, Galley, LayoutJob, TextWrapping};
use egui::{Context, Rect, pos2};

/// `job` (its sizes and its width at zoom `z`) laid out with the lines it has at zoom 1. (Its width is best `z` times
/// a width at zoom 1, not one rounded to pixels or with a part that does not zoom, or its lines would still move.) A text with no line, or at
/// zoom 1, is laid out as egui lays it out.
pub fn layout(ctx: &Context, job: LayoutJob, z: f32) -> Arc<Galley> {
    if (z - 1.0).abs() < 1e-4 || job.sections.is_empty() || !z.is_finite() || z <= 0.0 {
        return ctx.fonts_mut(|f| f.layout_job(job));
    }
    // the lines, at zoom 1
    let mut flat = job.clone();
    for s in &mut flat.sections {
        s.leading_space /= z;
        s.format.font_id.size /= z;
        s.format.extra_letter_spacing /= z;
        s.format.line_height = s.format.line_height.map(|h| h / z);
    }
    flat.wrap.max_width /= z;
    flat.first_row_min_height /= z;
    let flat = ctx.fonts_mut(|f| f.layout_job(flat));
    // each line at the zoom, unwrapped (the letters of the text it holds, and the overflow character of one cut
    // short, each in its section's format)
    let mut chars = job.text.char_indices().peekable();
    let mut last = ByteIndex(0);
    let lines: Vec<Arc<Galley>> = flat
        .rows
        .iter()
        .map(|r| {
            let mut line = LayoutJob {
                halign: job.halign,
                keep_trailing_whitespace: true,
                wrap: TextWrapping::default(),
                ..Default::default()
            };
            for g in &r.row.glyphs {
                let at = match chars.peek() {
                    Some(&(b, c)) if c == g.chr => {
                        chars.next();
                        ByteIndex(b)
                    }
                    _ => last,
                };
                last = at;
                line.append(g.chr.encode_utf8(&mut [0; 4]), 0.0, job.format_at_byte(at).clone());
            }
            if r.ends_with_newline {
                chars.next_if(|&(_, c)| c == '\n');
            }
            if line.sections.is_empty() {
                // (an empty line: its height in its format)
                line.append("", 0.0, job.format_at_byte(last).clone());
            }
            ctx.fonts_mut(|f| f.layout_job(line))
        })
        .collect();
    let ppp = ctx.pixels_per_point();
    let mut g = Galley::concat(Arc::new(job.clone()), &lines, ppp);
    if g.rows.len() != flat.rows.len() {
        return ctx.fonts_mut(|f| f.layout_job(job));
    }
    g.elided = flat.elided;
    let (mut rect, mut mesh) = (Rect::NOTHING, Rect::NOTHING);
    for (p, r) in g.rows.iter_mut().zip(&flat.rows) {
        p.pos = pos2(p.pos.x, (r.pos.y * z * ppp).round() / ppp);
        p.ends_with_newline = r.ends_with_newline;
        rect |= p.rect();
        mesh |= p.row.visuals.mesh_bounds.translate(p.pos.to_vec2());
    }
    g.rect = rect;
    g.mesh_bounds = mesh;
    Arc::new(g)
}

/// A layouter for a multiline `TextEdit` on the canvas (`TextEdit::layouter`): its text in `font`, as egui's own
/// lays it out, its lines kept at every zoom (`layout`), `wrap` wide at zoom 1 (the width egui gives a text is in
/// whole pixels, its margins rounded and a scroll bar's room taken or not, so lines broken at it would move);
/// `color` is the text's (else egui's for a text field).
pub fn text_edit(
    font: egui::FontId,
    color: Option<egui::Color32>,
    z: f32,
    wrap: f32,
) -> impl FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> Arc<Galley> {
    move |ui, text, _| {
        let v = ui.visuals();
        let color = color.unwrap_or_else(|| v.override_text_color.unwrap_or_else(|| v.widgets.inactive.text_color()));
        let mut job = LayoutJob::simple(text.as_str().to_owned(), font.clone(), color, wrap * z);
        // (as egui's: a space typed at a line's end shows)
        job.keep_trailing_whitespace = true;
        layout(ui.ctx(), job, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, FontId};

    fn ctx() -> Context {
        let c = Context::default();
        // (fonts are loaded on a frame's start)
        let _ = c.run_ui(Default::default(), |_| {});
        c
    }

    fn lines(g: &Galley) -> Vec<String> {
        g.rows
            .iter()
            .map(|r| r.row.glyphs.iter().map(|g| g.chr).collect())
            .collect()
    }

    const TEXT: &str = "A wide horizontal poster for an underground techno night in Berlin, printed on weathered paper \
        with a black distressed border, scratched edges, stains and dust specks.\n\nUNDERGROUND TECHNO";

    #[test]
    fn a_text_keeps_its_lines_and_grows_smoothly_at_every_zoom() {
        let c = ctx();
        let job = |z: f32| LayoutJob::simple(TEXT.into(), FontId::proportional(13.0 * z), Color32::WHITE, 250.0 * z);
        let one = layout(&c, job(1.0), 1.0);
        let h1 = one.size().y;
        let mut z = 0.5;
        while z < 3.0 {
            let g = layout(&c, job(z), z);
            assert_eq!(lines(&g), lines(&one), "the lines at {z}");
            assert_eq!(g.text(), TEXT);
            // every line where it is at zoom 1, scaled, to the pixel
            for (a, b) in g.rows.iter().zip(&one.rows) {
                assert!((a.pos.y - b.pos.y * z).abs() <= 0.5, "a line's place at {z}");
                assert_eq!(a.ends_with_newline, b.ends_with_newline);
            }
            assert!(
                (g.size().y - h1 * z).abs() <= 2.0,
                "its height at {z}: {} for {}",
                g.size().y,
                h1 * z
            );
            z += 0.037;
        }
    }

    #[test]
    fn a_cursor_maps_through_it_as_through_the_text() {
        let c = ctx();
        let z = 1.37;
        let job = LayoutJob::simple(TEXT.into(), FontId::proportional(13.0 * z), Color32::WHITE, 250.0 * z);
        let g = layout(&c, job, z);
        let n = TEXT.chars().count();
        let end = g.end();
        assert_eq!(end.index.0, n, "every character, the line breaks included");
    }

    #[test]
    fn a_line_cut_short_is_cut_at_the_same_letter_at_every_zoom() {
        let c = ctx();
        let job = |z: f32| {
            let mut j = LayoutJob::simple_singleline(
                "qwen_image_2.1_turbo_int8_convrot.safetensors".into(),
                FontId::proportional(12.0 * z),
                Color32::PLACEHOLDER,
            );
            j.wrap = TextWrapping {
                max_width: 150.0 * z,
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            j
        };
        let one = lines(&layout(&c, job(1.0), 1.0));
        assert!(one[0].ends_with('…'));
        let mut z = 0.45;
        while z < 3.0 {
            assert_eq!(lines(&layout(&c, job(z), z)), one, "cut at {z}");
            z += 0.013;
        }
    }

    #[test]
    fn a_text_cut_short_keeps_its_ellipsis() {
        let c = ctx();
        let z = 0.8;
        let mut job = LayoutJob::simple(TEXT.into(), FontId::proportional(13.0 * z), Color32::WHITE, 250.0 * z);
        job.wrap.max_rows = 2;
        job.wrap.overflow_character = Some('…');
        let g = layout(&c, job, z);
        assert_eq!(g.rows.len(), 2);
        assert!(g.elided);
        assert!(lines(&g)[1].ends_with('…'));
    }
}
