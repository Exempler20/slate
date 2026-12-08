#![allow(dead_code)]

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Pos2, Rect, Response, Sense, Stroke, TextureHandle, Ui, Vec2,
};

use crate::theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Primary,
    Ghost,
    Danger,
    Quiet,
}

pub fn button(ui: &mut Ui, label: &str, kind: Btn, enabled: bool, min_width: f32) -> Response {
    let font = FontId::proportional(14.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let mut size = galley.size() + Vec2::new(34.0, 20.0);
    size.x = size.x.max(min_width);
    size.y = size.y.max(36.0);

    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hv"), resp.hovered() && enabled, 0.12);
    let press = resp.is_pointer_button_down_on() && enabled;

    let (base, hover_c, fg, stroke) = match kind {
        Btn::Primary => (ACCENT, mix(ACCENT, Color32::WHITE, 0.12), Color32::from_rgb(20, 17, 12), None),
        Btn::Ghost => (CARD, CARD_HI, TEXT, Some(STROKE)),
        Btn::Danger => (
            mix(CARD, RED, 0.12),
            mix(CARD, RED, 0.22),
            mix(TEXT, RED, 0.55),
            Some(mix(STROKE, RED, 0.4)),
        ),
        Btn::Quiet => (Color32::TRANSPARENT, CARD, MUTED, None),
    };

    let mut fill = if hover > 0.0 { mix(base, hover_c, hover) } else { base };
    if press {
        fill = mix(fill, Color32::BLACK, 0.18);
    }
    if !enabled {
        fill = mix(fill, BG, 0.55);
    }

    let painter = ui.painter();
    if fill.a() > 0 {
        painter.rect_filled(rect, rad(9.0), fill);
    }
    if let Some(s) = stroke {
        painter.rect_stroke(rect, rad(9.0), Stroke::new(1.0_f32, if enabled { s } else { STROKE }));
    }
    let text_color = if enabled { fg } else { DIM };
    painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    resp
}

pub fn switch(ui: &mut Ui, id: Id, on: &mut bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::hover());
    switch_at(ui, rect, id, on)
}

pub fn switch_at(ui: &mut Ui, rect: Rect, id: Id, on: &mut bool) -> Response {
    let resp = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(id, *on, 0.15);
    let track = mix(Color32::from_rgb(0x2A, 0x2A, 0x2D), ACCENT, t);
    let p = ui.painter();
    p.rect_filled(rect, rad(12.0), track);
    let r = 9.0;
    let x = egui::lerp((rect.left() + 3.0 + r)..=(rect.right() - 3.0 - r), t);
    let knob = mix(Color32::from_rgb(0xF4, 0xF4, 0xF5), Color32::from_rgb(0x14, 0x14, 0x15), t);
    p.circle_filled(Pos2::new(x, rect.center().y), r, knob);
    resp
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    if resp.clicked() {
        *checked = !*checked;
    }
    paint_checkbox(ui, rect, resp, checked)
}

/// Checkbox plus a label; the whole row is a click target.
pub fn checkbox_row(ui: &mut Ui, label: &str, checked: &mut bool) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(11.5), Color32::PLACEHOLDER);
    let size = Vec2::new(20.0 + 10.0 + galley.size().x, galley.size().y.max(20.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *checked = !*checked;
    }
    let box_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Vec2::splat(20.0),
    );
    let _ = paint_checkbox(ui, box_rect, resp.clone(), checked);
    let h = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("row"), resp.hovered(), 0.12);
    ui.painter().galley(
        Pos2::new(
            box_rect.right() + 10.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        mix(MUTED, TEXT, h),
    );
    resp
}

pub fn checkbox_at(ui: &mut Ui, rect: Rect, id: Id, checked: &mut bool) -> Response {
    let resp = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *checked = !*checked;
    }
    paint_checkbox(ui, rect, resp, checked)
}

fn paint_checkbox(ui: &mut Ui, rect: Rect, resp: Response, checked: &mut bool) -> Response {
    let t = ui.ctx().animate_bool_with_time(resp.id.with("cb"), *checked, 0.12);
    let p = ui.painter();
    let fill = mix(INSET, ACCENT, t);
    p.rect_filled(rect, rad(6.0), fill);
    p.rect_stroke(rect, rad(6.0), Stroke::new(1.0_f32, mix(STROKE_HI, ACCENT, t)));
    if t > 0.05 {
        let c = rect.center();
        let s = Stroke::new(2.0_f32, Color32::from_rgb(20, 17, 12).gamma_multiply(t));
        p.line_segment([c + Vec2::new(-4.5, 0.0), c + Vec2::new(-1.0, 3.5)], s);
        p.line_segment([c + Vec2::new(-1.0, 3.5), c + Vec2::new(5.0, -3.5)], s);
    }
    resp
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32, filled: bool) -> Response {
    let font = FontId::proportional(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let size = galley.size() + Vec2::new(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    if filled {
        p.rect_filled(rect, rad(5.0), mix(color, Color32::BLACK, 0.72));
    } else {
        p.rect_stroke(rect, rad(5.0), Stroke::new(1.0_f32, mix(color, Color32::BLACK, 0.45)));
    }
    p.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        if filled { color } else { mix(color, TEXT, 0.25) },
    );
    resp
}

pub fn dot(ui: &mut Ui, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().circle_filled(rect.center(), size * 0.42, color);
}

pub fn hairline(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, egui::Rounding::ZERO, STROKE);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Overview,
    Sliders,
    Stack,
    Crosshair,
    Terminal,
}

pub fn nav_item(ui: &mut Ui, label: &str, icon: Icon, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = ui.ctx().animate_bool_with_time(resp.id.with("sel"), selected, 0.16);
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("hv"), resp.hovered(), 0.12);
    let p = ui.painter();
    if t > 0.01 || hov > 0.01 {
        let fill = mix(mix(SIDEBAR, CARD, hov * 0.7), CARD, t);
        p.rect_filled(rect.shrink2(Vec2::new(0.0, 1.0)), rad(9.0), fill);
    }
    if t > 0.01 {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 1.0, rect.center().y - 9.0),
            Vec2::new(2.0, 18.0),
        );
        p.rect_filled(bar, rad(1.0), ACCENT.gamma_multiply(t));
    }
    let icon_color = mix(MUTED, ACCENT, t);
    paint_icon(p, Pos2::new(rect.left() + 20.0, rect.center().y), icon, icon_color);
    p.text(
        Pos2::new(rect.left() + 40.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        mix(MUTED, TEXT, t.max(hov * 0.5)),
    );
    resp
}

fn paint_icon(p: &egui::Painter, c: Pos2, icon: Icon, color: Color32) {
    let s = Stroke::new(1.5_f32, color);
    match icon {
        Icon::Overview => {
            for (dx, dy) in [(-4.5, -4.5), (4.5, -4.5), (-4.5, 4.5), (4.5, 4.5)] {
                p.rect_stroke(
                    Rect::from_center_size(c + Vec2::new(dx, dy), Vec2::splat(5.0)),
                    rad(1.5),
                    s,
                );
            }
        }
        Icon::Sliders => {
            for (i, y) in [-5.0, 0.0, 5.0].iter().enumerate() {
                p.line_segment(
                    [c + Vec2::new(-6.0, *y), c + Vec2::new(6.0, *y)],
                    s,
                );
                let knob = if i == 1 { 2.5 } else { -2.0 };
                p.circle_filled(c + Vec2::new(knob, *y), 1.9, color);
            }
        }
        Icon::Stack => {
            for (i, y) in [-5.0, 0.0, 5.0].iter().enumerate() {
                let w = [7.0, 10.0, 5.0][i];
                p.line_segment(
                    [c + Vec2::new(-6.0, *y), c + Vec2::new(-6.0 + w, *y)],
                    s,
                );
            }
        }
        Icon::Crosshair => {
            p.circle_stroke(c, 6.0, s);
            p.line_segment([c + Vec2::new(-9.0, 0.0), c + Vec2::new(-6.5, 0.0)], s);
            p.line_segment([c + Vec2::new(6.5, 0.0), c + Vec2::new(9.0, 0.0)], s);
            p.line_segment([c + Vec2::new(0.0, -9.0), c + Vec2::new(0.0, -6.5)], s);
            p.line_segment([c + Vec2::new(0.0, 6.5), c + Vec2::new(0.0, 9.0)], s);
            p.circle_filled(c, 1.4, color);
        }
        Icon::Terminal => {
            p.line_segment(
                [c + Vec2::new(-6.0, -4.5), c + Vec2::new(-2.0, 0.0)],
                s,
            );
            p.line_segment(
                [c + Vec2::new(-2.0, 0.0), c + Vec2::new(-6.0, 4.5)],
                s,
            );
            p.line_segment([c + Vec2::new(0.0, 4.5), c + Vec2::new(6.0, 4.5)], s);
        }
    }
}

pub fn logo(ui: &mut Ui, tex: &egui::TextureHandle, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

pub fn s_mark(painter: &egui::Painter, rect: Rect, color: Color32) {
    // Same normalized geometry, stroke ratio and miter joins as assets/icon256.png.
    let pts = [
        (0.776f32, 0.284f32),
        (0.440, 0.284),
        (0.224, 0.500),
        (0.776, 0.500),
        (0.560, 0.716),
        (0.224, 0.716),
    ];
    let p: Vec<Pos2> = pts
        .iter()
        .map(|(x, y)| Pos2::new(rect.left() + x * rect.width(), rect.top() + y * rect.height()))
        .collect();
    let half = rect.width() * 0.09;
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));

    let mut dirs: Vec<Vec2> = Vec::new();
    for w in p.windows(2) {
        dirs.push((w[1] - w[0]).normalized());
    }

    // Straight sections, one quad per segment.
    for i in 0..dirs.len() {
        let n = Vec2::new(-dirs[i].y, dirs[i].x) * half;
        painter.add(egui::Shape::convex_polygon(
            vec![p[i] + n, p[i + 1] + n, p[i + 1] - n, p[i] - n],
            color,
            egui::Stroke::NONE,
        ));
    }

    // Miter joins on the outside of every bend.
    for i in 1..p.len() - 1 {
        let n0 = Vec2::new(-dirs[i - 1].y, dirs[i - 1].x);
        let n1 = Vec2::new(-dirs[i].y, dirs[i].x);
        let cross = n0.x * n1.y - n0.y * n1.x;
        if cross.abs() < 1e-6 {
            continue;
        }
        let s = if cross > 0.0 { -1.0 } else { 1.0 };
        let mid = (n0 + n1).normalized();
        let cos = mid.dot(n0);
        let len = if cos > 0.1 { half / cos } else { half * 10.0 };
        let m = p[i] + mid * (s * len);
        painter.add(egui::Shape::convex_polygon(
            vec![p[i] + n0 * (s * half), m, p[i] + n1 * (s * half)],
            color,
            egui::Stroke::NONE,
        ));
    }
}

pub fn star_texture(ctx: &egui::Context) -> TextureHandle {
    const S: usize = 64;
    const SS: u32 = 4;
    let mut pts = [(0.0f32, 0.0f32); 10];
    for i in 0..10 {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let r = if i % 2 == 0 { 30.0 } else { 13.2 };
        pts[i] = (32.0 + a.cos() * r, 32.0 + a.sin() * r);
    }
    let inside = |x: f32, y: f32| {
        let mut hit = false;
        let mut j = pts.len() - 1;
        for i in 0..pts.len() {
            let (xi, yi) = pts[i];
            let (xj, yj) = pts[j];
            if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
                hit = !hit;
            }
            j = i;
        }
        hit
    };
    let mut px = Vec::with_capacity(S * S * 4);
    for y in 0..S {
        for x in 0..S {
            let mut hits = 0u32;
            for sy in 0..SS {
                for sx in 0..SS {
                    let fx = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let fy = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    if inside(fx, fy) {
                        hits += 1;
                    }
                }
            }
            let a = (hits as f32 / (SS * SS) as f32 * 255.0).round() as u8;
            px.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    ctx.load_texture(
        "slate-star",
        egui::ColorImage::from_rgba_unmultiplied([S, S], &px),
        egui::TextureOptions::LINEAR,
    )
}

pub fn star_count(
    ui: &mut Ui,
    tex: &egui::TextureHandle,
    id: Id,
    count: Option<u32>,
) -> Response {
    let font = FontId::proportional(12.0);
    let label = count.map(|n| n.to_string()).unwrap_or_default();
    let galley = ui
        .painter()
        .layout_no_wrap(label.clone(), font, Color32::PLACEHOLDER);
    let gap = if label.is_empty() { 0.0 } else { 6.0 };
    let width = 28.0 + gap + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = ui.ctx().animate_bool_with_time(id, resp.hovered(), 0.12);
    let p = ui.painter();
    if hov > 0.01 {
        p.rect_filled(rect, rad(7.0), CARD.gamma_multiply(hov));
    }
    let c = Pos2::new(rect.left() + 13.0, rect.center().y);
    let tint = mix(MUTED, ACCENT, hov);
    p.image(
        tex.id(),
        Rect::from_center_size(c, Vec2::splat(20.0)),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
    if !label.is_empty() {
        p.galley(
            Pos2::new(
                rect.left() + 28.0 + gap,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            mix(MUTED, TEXT, hov),
        );
    }
    resp
}

pub fn tab(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let font = FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let size = galley.size() + Vec2::new(22.0, 14.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = ui.ctx().animate_bool_with_time(resp.id.with("tab"), selected, 0.14);
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("tabh"), resp.hovered(), 0.12);
    let p = ui.painter();
    if t > 0.01 || hov > 0.01 {
        let fill = mix(mix(Color32::TRANSPARENT, CARD_HI, hov), CARD, t);
        p.rect_filled(rect, rad(7.0), fill);
    }
    p.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        mix(mix(MUTED, TEXT, hov), TEXT, t),
    );
    resp
}

pub fn big_button(ui: &mut Ui, label: &str, enabled: bool, height: f32) -> Response {
    let w = ui.available_width();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), sense);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("bh"), resp.hovered() && enabled, 0.12);
    let press = resp.is_pointer_button_down_on() && enabled;
    let mut fill = mix(ACCENT, Color32::WHITE, hov);
    if press {
        fill = mix(fill, Color32::BLACK, 0.12);
    }
    if !enabled {
        fill = CARD_HI;
    }
    let p = ui.painter();
    p.rect_filled(rect, rad(11.0), fill);
    if enabled {
        p.rect_stroke(rect, rad(11.0), Stroke::new(1.0_f32, mix(ACCENT, Color32::WHITE, hov)));
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(15.0),
        if enabled {
            Color32::from_rgb(0x12, 0x12, 0x13)
        } else {
            DIM
        },
    );
    resp
}

pub fn section(ui: &mut Ui, label: &str) {
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(label.to_uppercase())
            .font(FontId::proportional(10.5))
            .color(DIM),
    );
    ui.add_space(4.0);
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(display(25.0)).color(TEXT));
}

pub fn subtitle(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(FontId::proportional(13.5)).color(MUTED));
}
