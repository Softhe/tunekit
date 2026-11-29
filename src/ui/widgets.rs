//! Reusable building blocks for the interface.

use super::theme::*;
use egui::{Color32, CornerRadius, Margin, Response, RichText, Sense, Stroke, Ui, Vec2};

/// iOS-style switch. Returns the response; `on` is updated when clicked.
pub fn toggle(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let size = Vec2::new(40.0, 22.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(size, sense);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let off_bg = Color32::from_rgb(0x34, 0x3c, 0x47);
        let mut bg = lerp(off_bg, ACCENT, t);
        let mut knob = Color32::WHITE;
        if !enabled {
            bg = bg.gamma_multiply(0.4);
            knob = knob.gamma_multiply(0.5);
        }
        let r = rect.height() / 2.0;
        ui.painter().rect_filled(rect, r, bg);
        if resp.hovered() && enabled {
            ui.painter().rect_stroke(
                rect,
                r,
                Stroke::new(1.0, Color32::from_white_alpha(40)),
                egui::StrokeKind::Inside,
            );
        }
        let x = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
        ui.painter()
            .circle_filled(egui::pos2(x, rect.center().y), r - 3.0, knob);
    }
    resp
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Card with a title, optional caption and body.
pub fn section<R>(ui: &mut Ui, title: &str, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let r = card(ui, |ui| {
        ui.label(RichText::new(title).size(16.5).strong());
        if !caption.is_empty() {
            ui.label(RichText::new(caption).color(MUTED));
        }
        ui.add_space(6.0);
        add(ui)
    });
    ui.add_space(12.0);
    r
}

/// A rounded status badge. Allocated as one widget so it wraps correctly.
pub fn pill(ui: &mut Ui, text: &str, fg: Color32) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_string(), egui::FontId::proportional(11.5), fg);
    let pad = Vec2::new(8.0, 3.0);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + pad * 2.0, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, rect.height() / 2.0, fg.gamma_multiply(0.16));
        ui.painter().galley(rect.min + pad, galley, fg);
    }
    resp
}

/// A labelled row: title, wrapped summary and badges on the left; controls are
/// laid out right-to-left and vertically centred against the text block.
pub fn row<R>(
    ui: &mut Ui,
    title: &str,
    summary: &str,
    badges: &[(&str, Color32)],
    controls: impl FnOnce(&mut Ui) -> R,
) -> R {
    let total = ui.available_width();
    let right_w = 240.0_f32.min(total * 0.45);
    let left_w = (total - right_w - 16.0).max(120.0);
    let top = ui.cursor().min;
    let left = ui.allocate_ui_with_layout(
        Vec2::new(left_w, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(left_w);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(title).size(15.0));
                for (b, c) in badges {
                    pill(ui, b, *c);
                }
            });
            if !summary.is_empty() {
                ui.add(egui::Label::new(RichText::new(summary).color(MUTED).size(13.0)).wrap());
            }
        },
    );
    let min_h = ui.spacing().interact_size.y;
    let h = left.response.rect.height();
    if h < min_h {
        ui.add_space(min_h - h);
    }
    let rect = egui::Rect::from_min_size(
        egui::pos2(top.x + total - right_w, top.y),
        Vec2::new(right_w, h.max(min_h)),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    controls(&mut child)
}

/// Lays out `add` right-aligned on the current line (safe inside scroll areas).
pub fn right_aligned<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Sides::new().show(ui, |_| {}, add).1
}

pub fn separator(ui: &mut Ui) {
    ui.add_space(4.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, BORDER);
    ui.add_space(4.0);
}

/// Small "?" button that opens documentation.
pub fn help(ui: &mut Ui, url: &str) {
    let b = egui::Button::new(RichText::new("?").color(MUTED))
        .corner_radius(CornerRadius::same(255))
        .min_size(Vec2::splat(24.0));
    if ui.add(b).on_hover_text("Open documentation").clicked() {
        crate::sys::shell::open_url(url);
    }
}

pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .color(Color32::from_rgb(0x06, 0x1f, 0x1c))
                .strong(),
        )
        .fill(ACCENT)
        .corner_radius(CornerRadius::same(8)),
    )
}

pub fn danger_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(Color32::from_rgb(0xb8, 0x3f, 0x3d))
            .corner_radius(CornerRadius::same(8)),
    )
}

pub fn empty_state(ui: &mut Ui, title: &str, body: &str) {
    card(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(18.0);
            ui.label(RichText::new(title).size(16.0).strong());
            ui.label(RichText::new(body).color(MUTED));
            ui.add_space(18.0);
        });
    });
}

pub fn loading(ui: &mut Ui, what: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.spinner();
        ui.label(RichText::new(format!("Reading {what}…")).color(MUTED));
    });
}

pub fn error_box(ui: &mut Ui, msg: &str) {
    egui::Frame::new()
        .fill(DANGER.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0, DANGER.gamma_multiply(0.5)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(msg).color(DANGER));
        });
}

pub fn notice(ui: &mut Ui, msg: &str) {
    egui::Frame::new()
        .fill(WARN_BG)
        .stroke(Stroke::new(1.0, WARN.gamma_multiply(0.4)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(msg).color(WARN));
        });
}

/// Optional-value combo: `None` means the value is absent (Windows default).
pub fn opt_combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut Option<u32>,
    options: &[(u32, &str)],
    width: f32,
) -> bool {
    let text = match value {
        None => "Default".to_string(),
        Some(v) => options
            .iter()
            .find(|(o, _)| o == v)
            .map_or_else(|| format!("Custom ({v})"), |(_, l)| (*l).to_string()),
    };
    let before = *value;
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(text)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, "Default");
            for (o, l) in options {
                ui.selectable_value(value, Some(*o), *l);
            }
        });
    before != *value
}

/// A horizontal stacked bar for proportions, with rounded ends.
pub fn stacked_bar(ui: &mut Ui, parts: &[(f32, Color32)], height: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
    let total: f32 = parts.iter().map(|p| p.0).sum::<f32>().max(1.0);
    let p = ui.painter();
    p.rect_filled(rect, height / 2.0, Color32::from_rgb(0x23, 0x29, 0x32));
    let visible: Vec<_> = parts.iter().filter(|(v, _)| *v > 0.0).collect();
    let r = (height / 2.0) as u8;
    let mut x = rect.left();
    for (i, (v, c)) in visible.iter().enumerate() {
        let pw = rect.width() * (v / total);
        let seg = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(pw, height));
        let first = i == 0;
        let last = i == visible.len() - 1;
        let cr = CornerRadius {
            nw: if first { r } else { 0 },
            sw: if first { r } else { 0 },
            ne: if last { r } else { 0 },
            se: if last { r } else { 0 },
        };
        p.rect_filled(seg, cr, *c);
        x += pw;
    }
}

/// A square, always-framed toggle chip (used for CPU selection).
pub fn chip(ui: &mut Ui, on: bool, text: &str) -> Response {
    let (fill, stroke, fg) = if on {
        (ACCENT_DIM, Stroke::new(1.0, ACCENT), TEXT)
    } else {
        (
            Color32::from_rgb(0x20, 0x26, 0x2e),
            Stroke::new(1.0, BORDER),
            MUTED,
        )
    };
    ui.add(
        egui::Button::new(RichText::new(text).monospace().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(38.0, 30.0)),
    )
}

pub fn legend(ui: &mut Ui, color: Color32, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().rect_filled(r, 3.0, color);
        ui.label(RichText::new(label).color(MUTED));
        ui.label(RichText::new(value).strong());
    });
}

pub fn kv(ui: &mut Ui, k: &str, v: impl Into<egui::WidgetText>) {
    ui.label(RichText::new(k).color(MUTED));
    ui.label(v);
    ui.end_row();
}
