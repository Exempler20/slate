use eframe::egui::{self, Color32, FontFamily, FontId, TextStyle};

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x0E, 0x0E, 0x0F);
pub const CARD: Color32 = Color32::from_rgb(0x14, 0x14, 0x15);
pub const CARD_HI: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1E);
pub const INSET: Color32 = Color32::from_rgb(0x0F, 0x0F, 0x10);
pub const STROKE: Color32 = Color32::from_rgb(0x27, 0x27, 0x2A);
pub const STROKE_HI: Color32 = Color32::from_rgb(0x3A, 0x3A, 0x3E);
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
pub const MUTED: Color32 = Color32::from_rgb(0x9A, 0x9A, 0xA0);
pub const DIM: Color32 = Color32::from_rgb(0x67, 0x67, 0x6D);
pub const ACCENT: Color32 = Color32::from_rgb(0xED, 0xED, 0xEE);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x4E, 0x4E, 0x53);
pub const GREEN: Color32 = Color32::from_rgb(0x8F, 0xBF, 0x9A);
pub const RED: Color32 = Color32::from_rgb(0xD0, 0x8C, 0x82);

pub fn rad(v: f32) -> egui::Rounding {
    egui::Rounding::same(v)
}

pub fn pad(v: f32) -> egui::Margin {
    egui::Margin::same(v)
}

pub fn pad2(x: f32, y: f32) -> egui::Margin {
    egui::Margin::symmetric(x, y)
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/Inter.ttf")),
    );
    fonts.font_data.insert(
        "manrope".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/Manrope.ttf")),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("inter".to_owned());
    fonts.families.insert(
        FontFamily::Name("display".into()),
        vec!["manrope".to_owned(), "inter".to_owned()],
    );
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Heading, display(20.0)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = INSET;
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = mix(CARD, ACCENT, 0.35);
    v.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT);
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.weak_bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, STROKE);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.bg_fill = CARD_HI;
    v.widgets.inactive.weak_bg_fill = CARD_HI;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, STROKE);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.bg_fill = mix(CARD_HI, TEXT, 0.06);
    v.widgets.hovered.weak_bg_fill = mix(CARD_HI, TEXT, 0.06);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, STROKE_HI);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    v.widgets.active.bg_fill = mix(CARD_HI, ACCENT, 0.18);
    v.widgets.active.weak_bg_fill = mix(CARD_HI, ACCENT, 0.18);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT_SOFT);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    v.widgets.open.bg_fill = CARD_HI;
    v.widgets.open.weak_bg_fill = CARD_HI;
    style.visuals = v;
    ctx.set_style(style);
}
