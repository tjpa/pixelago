//! Pixelago's design system (DESIGN.md records it): neutral greys with no tint, so images are judged on neutral
//! ground; one blue accent for selection, focus and Run; wires and sockets coloured by what they carry; node headers
//! coloured by the node's kind (the Jewel palette, one even lightness); Inter for the interface, a monospace for
//! figures. `apply` sets egui's style from these tokens.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2,
};

// ---- neutrals (one set for each theme: Preferences, Appearance) ----
/// A theme's neutrals: the ground, the surfaces, the lines, the text, and the notes' tints.
pub struct Neutrals {
    pub canvas: Color32,
    pub dot: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub raised_hi: Color32,
    pub field: Color32,
    pub hair: Color32,
    pub hair_strong: Color32,
    pub text: Color32,
    pub text_body: Color32,
    pub muted: Color32,
    /// the quietest text that still reads (at least 4.5:1 on the panels)
    pub faint: Color32,
    /// a widget being pressed
    pub active: Color32,
    pub err_text: Color32,
    pub light: bool,
    /// the notes' colours: a name, the card and its strip (the first is the default)
    pub notes: [(&'static str, Color32, Color32); 6],
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const DARK_NOTES: [(&str, Color32, Color32); 6] = [
    ("Sand", rgb(0x2e2c25), rgb(0x3e3a2d)),
    ("Blue", rgb(0x232a36), rgb(0x2c374f)),
    ("Green", rgb(0x222e28), rgb(0x2b3d33)),
    ("Violet", rgb(0x2b2536), rgb(0x392f4a)),
    ("Rose", rgb(0x332427), rgb(0x4a2f35)),
    ("Slate", rgb(0x292a2e), rgb(0x37383e)),
];

/// The themes: a key, a name, the neutrals. Grey (the first) is the default.
pub const THEMES: [(&str, &str, Neutrals); 3] = [
    (
        "grey",
        "Grey",
        Neutrals {
            canvas: rgb(0x1b1b1e),
            dot: rgb(0x2e2e33),
            panel: rgb(0x212124),
            raised: rgb(0x2a2a2e),
            raised_hi: rgb(0x333338),
            field: rgb(0x18181b),
            hair: rgb(0x323237),
            hair_strong: rgb(0x3f3f46),
            text: rgb(0xe7e7ea),
            text_body: rgb(0xc9c9cf),
            muted: rgb(0xa1a1aa),
            faint: rgb(0x8a8a93),
            active: rgb(0x3a3a41),
            err_text: rgb(0xff8a87),
            light: false,
            notes: DARK_NOTES,
        },
    ),
    (
        "dark",
        "Dark",
        Neutrals {
            canvas: rgb(0x0a0a0b),
            dot: rgb(0x1d1d20),
            panel: rgb(0x111113),
            raised: rgb(0x19191c),
            raised_hi: rgb(0x232326),
            field: rgb(0x070708),
            hair: rgb(0x212124),
            hair_strong: rgb(0x2e2e33),
            text: rgb(0xececef),
            text_body: rgb(0xc8c8ce),
            muted: rgb(0x9d9da6),
            faint: rgb(0x85858e),
            active: rgb(0x2a2a2f),
            err_text: rgb(0xff8a87),
            light: false,
            notes: [
                ("Sand", rgb(0x1f1d17), rgb(0x2c291f)),
                ("Blue", rgb(0x161c26), rgb(0x1f283a)),
                ("Green", rgb(0x15201a), rgb(0x1e2d25)),
                ("Violet", rgb(0x1d1826), rgb(0x2a2238)),
                ("Rose", rgb(0x241719), rgb(0x362126)),
                ("Slate", rgb(0x1b1c1f), rgb(0x27282d)),
            ],
        },
    ),
    (
        "light",
        "Light",
        Neutrals {
            canvas: rgb(0xebebee),
            dot: rgb(0xcdcdd3),
            panel: rgb(0xf7f7f8),
            raised: rgb(0xffffff),
            raised_hi: rgb(0xe6e6ea),
            field: rgb(0xf0f0f3),
            hair: rgb(0xdadadf),
            hair_strong: rgb(0xc2c2c9),
            text: rgb(0x18181b),
            text_body: rgb(0x36363c),
            muted: rgb(0x55555e),
            faint: rgb(0x696972),
            active: rgb(0xd8d8de),
            err_text: rgb(0xc0302b),
            light: true,
            notes: [
                ("Sand", rgb(0xfbf4dd), rgb(0xf0e2b4)),
                ("Blue", rgb(0xe4edfb), rgb(0xcbdbf5)),
                ("Green", rgb(0xe2f3e9), rgb(0xc6e5d1)),
                ("Violet", rgb(0xeee8fa), rgb(0xdacff4)),
                ("Rose", rgb(0xfae5e8), rgb(0xf0cbd2)),
                ("Slate", rgb(0xedeef1), rgb(0xd8dbe1)),
            ],
        },
    ),
];

/// The theme in use (index into `THEMES`).
static THEME_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn n() -> &'static Neutrals {
    &THEMES[THEME_AT.load(std::sync::atomic::Ordering::Relaxed)].2
}

/// Uses the theme keyed `key` (an unknown key: the first, grey); answers whether it changed.
pub fn set_theme(key: &str) -> bool {
    let k = THEMES.iter().position(|t| t.0 == key).unwrap_or(0);
    THEME_AT.swap(k, std::sync::atomic::Ordering::Relaxed) != k
}

/// Whether the theme in use is a light one.
pub fn is_light() -> bool {
    n().light
}

pub fn canvas() -> Color32 {
    n().canvas
}
pub fn dot_color() -> Color32 {
    n().dot
}
pub fn panel() -> Color32 {
    n().panel
}
pub fn raised() -> Color32 {
    n().raised
}
pub fn raised_hi() -> Color32 {
    n().raised_hi
}
pub fn field() -> Color32 {
    n().field
}
pub fn hair() -> Color32 {
    n().hair
}
pub fn hair_strong() -> Color32 {
    n().hair_strong
}
pub fn text() -> Color32 {
    n().text
}
pub fn text_body() -> Color32 {
    n().text_body
}
pub fn muted() -> Color32 {
    n().muted
}
pub fn faint() -> Color32 {
    n().faint
}
pub fn err_text() -> Color32 {
    n().err_text
}
/// The notes' colours in this theme.
pub fn note_palette() -> &'static [(&'static str, Color32, Color32); 6] {
    &n().notes
}

// ---- accent and states ----
/// The accent colours (Preferences, Appearance): its name, the colour, and its text colour on dark grounds.
pub const ACCENTS: [(&str, &str, Color32, Color32); 4] = [
    (
        "blue",
        "Blue",
        Color32::from_rgb(0x4f, 0x8c, 0xff),
        Color32::from_rgb(0x9c, 0xc0, 0xff),
    ),
    (
        "violet",
        "Violet",
        Color32::from_rgb(0x8b, 0x6c, 0xff),
        Color32::from_rgb(0xbd, 0xad, 0xff),
    ),
    (
        "teal",
        "Teal",
        Color32::from_rgb(0x1f, 0xa8, 0x98),
        Color32::from_rgb(0x86, 0xdc, 0xd1),
    ),
    (
        "orange",
        "Orange",
        Color32::from_rgb(0xe8, 0x7f, 0x2e),
        Color32::from_rgb(0xf5, 0xbb, 0x8c),
    ),
];

/// The accent in use (index into `ACCENTS`).
static ACCENT_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The accent: Run, selection, focus, progress (Signal Blue unless Preferences say otherwise).
pub fn accent() -> Color32 {
    ACCENTS[ACCENT_AT.load(std::sync::atomic::Ordering::Relaxed)].2
}

/// The accent's text colour, for links and the text cursor.
pub fn accent_text() -> Color32 {
    ACCENTS[ACCENT_AT.load(std::sync::atomic::Ordering::Relaxed)].3
}

/// Uses the accent named `name` (an unknown name: the first, blue); answers whether it changed.
pub fn set_accent(name: &str) -> bool {
    let k = ACCENTS.iter().position(|a| a.0 == name).unwrap_or(0);
    ACCENT_AT.swap(k, std::sync::atomic::Ordering::Relaxed) != k
}
pub const OK: Color32 = Color32::from_rgb(0x3f, 0xb2, 0x7f);
pub const WARN: Color32 = Color32::from_rgb(0xe5, 0xa8, 0x3b);
pub const ERR: Color32 = Color32::from_rgb(0xef, 0x53, 0x50);
pub const ERR_EDGE: Color32 = Color32::from_rgb(0x7a, 0x33, 0x33);

/// A bypassed node's tint and border (it passes its inputs through).
pub const BYPASS: Color32 = Color32::from_rgb(0xa8, 0x79, 0xff);
/// A note's card and strip colours.
pub fn note_colors(i: u8) -> (Color32, Color32) {
    let notes = note_palette();
    let (_, a, b) = notes[i as usize % notes.len()];
    (a, b)
}

/// Group colours: grey, blue, green, violet, teal, pink, amber (drawn as tints over the canvas).
pub const GROUP_COLORS: [Color32; 7] = [
    Color32::from_rgb(0x8a, 0x8a, 0x93),
    Color32::from_rgb(0x5b, 0x8d, 0xef),
    Color32::from_rgb(0x3f, 0xb2, 0x7f),
    Color32::from_rgb(0xa8, 0x79, 0xff),
    Color32::from_rgb(0x3f, 0xb8, 0xc8),
    Color32::from_rgb(0xe0, 0x6c, 0xa8),
    Color32::from_rgb(0xe5, 0xa8, 0x3b),
];

pub fn group_color(i: u8) -> Color32 {
    GROUP_COLORS[i as usize % GROUP_COLORS.len()]
}

/// A wire's or socket's colour by what it carries (the name of the output that makes it).
pub fn carrier_color(name: &str) -> Color32 {
    match name {
        "text_encoder" => Color32::from_rgb(0xf0, 0xc9, 0x4b),
        "diffusion_model" => Color32::from_rgb(0xb4, 0x8c, 0xff),
        "vae" => Color32::from_rgb(0xff, 0x6b, 0x6b),
        "conditioning" | "positive" | "negative" => Color32::from_rgb(0xff, 0x9f, 0x43),
        "latent" => Color32::from_rgb(0xf4, 0x72, 0xb6),
        "image" => Color32::from_rgb(0x4f, 0xb8, 0xe8),
        "mask" => Color32::from_rgb(0x6f, 0xd8, 0xa0),
        "video" => Color32::from_rgb(0xa3, 0xd9, 0x4e),
        "audio" => Color32::from_rgb(0x7c, 0x93, 0xff),
        "latent_upscaler" => Color32::from_rgb(0x4e, 0xcd, 0xc4),
        _ => Color32::from_rgb(0xb4, 0xb4, 0xbb),
    }
}

/// A node header's colour by the node's kind (the Jewel palette: OKLCH lightness 0.44, chroma 0.10).
/// The colours a node's header may be given instead of its kind's (the selection toolbar): the kinds' own six and two
/// more, all at the kinds' lightness, so the white title reads on each.
pub const NODE_COLORS: [(&str, Color32); 8] = [
    ("Blue", Color32::from_rgb(0x28, 0x53, 0x88)),
    ("Green", Color32::from_rgb(0x00, 0x63, 0x44)),
    ("Purple", Color32::from_rgb(0x5b, 0x44, 0x81)),
    ("Teal", Color32::from_rgb(0x00, 0x5e, 0x78)),
    ("Plum", Color32::from_rgb(0x76, 0x3a, 0x64)),
    ("Red", Color32::from_rgb(0x81, 0x39, 0x35)),
    ("Amber", Color32::from_rgb(0x7a, 0x56, 0x14)),
    ("Slate", Color32::from_rgb(0x3a, 0x3a, 0x40)),
];

/// A node's header colour: the one it was given, else its kind's.
pub fn node_color(given: Option<u8>, kind: Option<&str>) -> Color32 {
    given
        .and_then(|i| NODE_COLORS.get(i as usize))
        .map_or_else(|| kind_color(kind), |c| c.1)
}

/// The header colour a node keeps (`ENode::color`) for colour `given` picked: none when it is its kind's own anyway
/// (Slate on a node whose kind is Slate), so it shows as no change, and a reset has nothing to undo.
pub fn own_color(given: Option<u8>, kind: Option<&str>) -> Option<u8> {
    given.filter(|&i| NODE_COLORS.get(i as usize).is_none_or(|c| c.1 != kind_color(kind)))
}

pub fn kind_color(kind: Option<&str>) -> Color32 {
    match kind {
        Some("loader") => Color32::from_rgb(0x28, 0x53, 0x88),
        Some("conditioning") => Color32::from_rgb(0x00, 0x63, 0x44),
        Some("sampling") => Color32::from_rgb(0x5b, 0x44, 0x81),
        Some("image") => Color32::from_rgb(0x00, 0x5e, 0x78),
        Some("modifier") => Color32::from_rgb(0x76, 0x3a, 0x64),
        Some("output") => Color32::from_rgb(0x81, 0x39, 0x35),
        Some("value") => Color32::from_rgb(0x4a, 0x4f, 0x2a),
        _ => Color32::from_rgb(0x3a, 0x3a, 0x40),
    }
}

// ---- type ----
pub const SEMIBOLD: &str = "semibold";

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

// ---- spacing (a 4 px base) ----
pub const RADIUS: u8 = 5;
pub const NODE_RADIUS: f32 = 7.0;

fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    f.font_data.insert(
        "inter".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-Regular.otf"
        ))),
    );
    f.font_data.insert(
        "inter-semibold".into(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Inter-SemiBold.otf"
        ))),
    );
    // Inter first; egui's own fonts after it for the glyphs Inter lacks
    f.families
        .get_mut(&FontFamily::Proportional)
        .expect("a proportional family")
        .insert(0, "inter".into());
    let mut semi = vec!["inter-semibold".to_string()];
    semi.extend(f.families[&FontFamily::Proportional].iter().skip(1).cloned());
    f.families.insert(FontFamily::Name(SEMIBOLD.into()), semi);
    // the wordmark's face only: Geist Bold (SIL Open Font License, assets/fonts/Geist-OFL.txt)
    f.font_data.insert(
        "geist-bold".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Geist-Bold.ttf"))),
    );
    f.families
        .insert(FontFamily::Name(BRAND.into()), vec!["geist-bold".into()]);
    f
}

/// The wordmark's font family (Geist Bold).
pub const BRAND: &str = "brand";

/// The wordmark: PIXELAGO in Geist Bold capitals, tracked at 0.12 of its size.
pub fn wordmark(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    let fmt = egui::TextFormat {
        font_id: FontId::new(size, FontFamily::Name(BRAND.into())),
        color: text(),
        extra_letter_spacing: size * 0.12,
        ..Default::default()
    };
    job.append("PIXELAGO", 0.0, fmt);
    // (not text to select: the arrow over it, and a drag on it moves the window as the bar does)
    ui.add(egui::Label::new(job).selectable(false))
}

/// Sets the app's fonts and style.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    style(ctx);
}

/// Sets the app's style (again after the accent changes).
pub fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Body, FontId::proportional(13.0)),
            (TextStyle::Button, FontId::proportional(12.5)),
            (TextStyle::Heading, semibold(15.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        let sp = &mut s.spacing;
        sp.item_spacing = Vec2::new(8.0, 6.0);
        sp.button_padding = Vec2::new(10.0, 4.0);
        sp.interact_size = Vec2::new(40.0, 26.0);
        sp.window_margin = Margin::same(12);
        sp.menu_margin = Margin::same(6);
        sp.icon_spacing = 6.0;
        sp.combo_width = 120.0;
        // scroll bars in a column of their own beside what scrolls (egui's default floats them over it), the handle in
        // the widget fills (Raised, Raised Hi on hover, the pressed fill while dragged) on a Field track
        sp.scroll = egui::style::ScrollStyle::solid();

        let v = &mut s.visuals;
        *v = if is_light() {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        v.panel_fill = panel();
        v.window_fill = panel();
        v.window_stroke = Stroke::new(1.0, hair_strong());
        v.window_corner_radius = CornerRadius::same(8);
        // menus and popups square, as the menu bar's are
        v.menu_corner_radius = CornerRadius::ZERO;
        let shade = if is_light() { 40 } else { 110 };
        v.window_shadow = Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(shade),
        };
        v.popup_shadow = Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            // (nine tenths, without leaving u8: `shade * 9` would overflow)
            color: Color32::from_black_alpha(shade - shade / 10),
        };
        v.extreme_bg_color = field();
        v.text_edit_bg_color = Some(field());
        v.faint_bg_color = raised();
        v.code_bg_color = field();
        v.hyperlink_color = accent_text();
        v.warn_fg_color = WARN;
        v.error_fg_color = err_text();
        v.selection.bg_fill = {
            let a = accent();
            Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 90)
        };
        v.selection.stroke = Stroke::new(1.0, accent());
        v.text_cursor.stroke = Stroke::new(1.5, accent_text());
        let r = CornerRadius::same(RADIUS);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = panel();
        w.noninteractive.weak_bg_fill = panel();
        w.noninteractive.bg_stroke = Stroke::new(1.0, hair());
        w.noninteractive.fg_stroke = Stroke::new(1.0, text_body());
        w.noninteractive.corner_radius = r;
        w.inactive.bg_fill = raised();
        w.inactive.weak_bg_fill = raised();
        w.inactive.bg_stroke = Stroke::new(1.0, hair());
        w.inactive.fg_stroke = Stroke::new(1.0, text());
        w.inactive.corner_radius = r;
        w.hovered.bg_fill = raised_hi();
        w.hovered.weak_bg_fill = raised_hi();
        w.hovered.bg_stroke = Stroke::new(1.0, hair_strong());
        w.hovered.fg_stroke = Stroke::new(1.0, text());
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = n().active;
        w.active.weak_bg_fill = n().active;
        w.active.bg_stroke = Stroke::new(1.0, accent());
        w.active.fg_stroke = Stroke::new(1.0, text());
        w.active.corner_radius = r;
        w.active.expansion = 0.0;
        w.open = w.active;
        w.open.bg_stroke = Stroke::new(1.0, hair_strong());
    });
}

/// A primary button (Run): the accent filled, white semibold text.
pub fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text.to_string())
            .font(semibold(12.5))
            .color(Color32::WHITE),
    )
    .fill(accent())
    .stroke(Stroke::NONE)
}

/// A window's × lit while hovered. egui draws it in the widgets' text colour, which is the same at rest and hovered
/// here, so it never showed it could be clicked: under the pointer it gets a raised backdrop, the × drawn again on it.
/// `shown`: what the window's `show` gave (a window with `open`, so with a ×).
pub fn close_hover<T>(ctx: &egui::Context, shown: &Option<egui::InnerResponse<T>>) {
    let Some(w) = shown.as_ref().map(|s| &s.response) else {
        return;
    };
    let st = ctx.global_style();
    // (where egui puts it: the title row's height square, in the window's top right corner inside its margin and
    // edge, the icon's size in the middle of that)
    let h = ctx.fonts_mut(|f| f.row_height(&egui::TextStyle::Heading.resolve(&st)));
    let (m, edge) = (st.spacing.window_margin, st.visuals.window_stroke.width);
    let cell = egui::Rect::from_min_size(
        egui::pos2(
            w.rect.max.x - edge - m.right as f32 - h,
            w.rect.min.y + edge + m.top as f32,
        ),
        egui::Vec2::splat(h),
    );
    let icon = cell.shrink((h - st.spacing.icon_width) / 2.0);
    // (under the pointer, with nothing over the window there)
    if !ctx.rect_contains_pointer(w.layer_id, icon) {
        return;
    }
    let p = ctx.layer_painter(w.layer_id);
    p.rect_filled(icon.expand(3.0), CornerRadius::same(4), raised_hi());
    let x = icon.shrink(2.0);
    let line = Stroke::new(1.0, text());
    p.line_segment([x.left_top(), x.right_bottom()], line);
    p.line_segment([x.right_top(), x.left_bottom()], line);
}

/// A quiet button: no fill or edge until hovered. egui leaves a frameless button's 1 px edge out at rest and adds it
/// on hover, which moves the text a pixel; so this one is framed always, invisibly at rest (the state read as egui's
/// button reads it, from the last frame), and keeps its place.
pub fn ghost(text: &str) -> impl egui::Widget + use<> {
    let b = egui::Button::new(egui::RichText::new(text.to_string()).color(text_body()));
    move |ui: &mut egui::Ui| {
        let lit = ui
            .ctx()
            .read_response(ui.next_auto_id())
            .is_some_and(|r| r.hovered() || r.is_pointer_button_down_on());
        if lit {
            ui.add(b)
        } else {
            ui.add(
                b.fill(Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0, Color32::TRANSPARENT)),
            )
        }
    }
}

/// A danger button (Stop while a job runs): outlined in red.
pub fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.to_string()).color(err_text()))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, ERR_EDGE))
}

/// A section label: small caps-ish, faint.
pub fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .font(semibold(10.5))
            .color(faint())
            .extra_letter_spacing(0.6),
    );
    ui.add_space(2.0);
}

/// A small filled dot (a status light, a port's colour).
pub fn dot(ui: &mut egui::Ui, color: Color32, r: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(r * 2.0 + 2.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), r, color);
}

/// A selectable button (a toggle, a choice) that keeps its size and place on hover: no border in any state, its fill
/// alone showing hover and selection. (egui gives an unselected one a 1 px border on hover, and the border counts in
/// its size, so it grew and its text moved a pixel.) Selected, its text is the strongest ink: egui's own is the accent,
/// which is hard to read on a fill of the accent.
pub fn selectable<'a>(selected: bool, atoms: impl egui::IntoAtoms<'a>) -> egui::Button<'a> {
    let mut atoms = atoms.into_atoms();
    if selected {
        atoms.map_texts(|t| t.color(text()));
    }
    egui::Button::selectable(selected, atoms).stroke(Stroke::NONE)
}

/// `selectable` choosing `value` for `current` when clicked (as egui's `selectable_value`).
pub fn choose<'a, V: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut V,
    value: V,
    atoms: impl egui::IntoAtoms<'a>,
) -> egui::Response {
    let mut r = ui.add(selectable(*current == value, atoms));
    if r.clicked() && *current != value {
        *current = value;
        r.mark_changed();
    }
    r
}

/// A text field's room round its text, in the panels and windows (egui's own is 4 × 2, cramped). Fields on a node keep
/// the node's own sizes.
pub const FIELD_MARGIN: egui::Margin = egui::Margin::symmetric(8, 6);

/// A search field across the width, the magnifier painted inside it before the text, with room round both.
pub fn search(ui: &mut egui::Ui, text: &mut String, hint: &str) -> egui::Response {
    // (room at the right for the clear button, kept whether or not it shows, so the text never reflows)
    let mut r = ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin {
                left: 32,
                right: 28,
                top: 7,
                bottom: 7,
            }),
    );
    magnifier(ui.painter(), r.rect.left_center() + Vec2::new(16.0, 0.0), faint());
    // an x to clear it, while it holds something
    if !text.is_empty() {
        let x = egui::Rect::from_center_size(r.rect.right_center() - Vec2::new(15.0, 0.0), Vec2::splat(20.0));
        let p = ui.painter().clone();
        if crate::widgets::icon_button(
            ui,
            r.id.with("clear"),
            x,
            crate::icons::Icon::Clear,
            "Clear the search",
            true,
            1.0,
            &p,
        ) {
            text.clear();
            r.mark_changed();
            r.request_focus();
        }
    }
    r
}

/// A magnifier icon, drawn (for search fields).
pub fn magnifier(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    p.circle_stroke(c + Vec2::new(-1.0, -1.0), 4.5, Stroke::new(1.4, color));
    p.line_segment(
        [c + Vec2::new(2.3, 2.3), c + Vec2::new(5.5, 5.5)],
        Stroke::new(1.6, color),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_that_is_the_kinds_own_is_kept_as_none() {
        let slate = NODE_COLORS.iter().position(|c| c.0 == "Slate").unwrap() as u8;
        let blue = NODE_COLORS.iter().position(|c| c.0 == "Blue").unwrap() as u8;
        // Slate on a kind with no colour of its own (Slate): no change
        assert_eq!(own_color(Some(slate), None), None);
        // Blue on a loader (Blue): no change; on a sampler, kept
        assert_eq!(own_color(Some(blue), Some("loader")), None);
        assert_eq!(own_color(Some(blue), Some("sampling")), Some(blue));
        assert_eq!(own_color(None, Some("loader")), None);
    }
}
