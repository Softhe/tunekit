//! Reusable building blocks for the interface.

use super::theme::*;
use egui::{Color32, CornerRadius, Margin, Response, RichText, Sense, Stroke, Ui, Vec2};

/// Windows 11 toggle switch with its "On"/"Off" state text on the left, as in
/// Settings. `name` is the switch's accessible name (usually its row title).
/// Returns the response; `on` is updated when clicked.
pub fn toggle(ui: &mut Ui, on: &mut bool, enabled: bool, name: &str) -> Response {
    // Fixed text width so switches line up whatever their state.
    let label_w = 34.0;
    let size = Vec2::new(label_w + 40.0, 20.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (full, mut resp) = ui.allocate_exact_size(size, sense);
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, enabled, *on, name));
    let rect = egui::Rect::from_min_max(egui::pos2(full.left() + label_w, full.top()), full.max);
    if ui.is_rect_visible(full) {
        ui.painter().text(
            egui::pos2(rect.left() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            if *on { "On" } else { "Off" },
            egui::FontId::proportional(14.0),
            if enabled { TEXT } else { DISABLED },
        );
        let ctx = ui.ctx();
        let t = ctx.animate_bool_responsive(resp.id, *on);
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let grow = ctx.animate_bool_with_time(resp.id.with("hover"), hovered, 0.08);
        let r = rect.height() / 2.0;
        let p = ui.painter();

        // Off: outlined track with a grey knob. On: accent track, dark knob.
        let (track_off, stroke_off, knob_off) = if enabled {
            (
                if hovered {
                    Color32::from_white_alpha(10)
                } else {
                    Color32::from_black_alpha(25)
                },
                Color32::from_rgb(0x9a, 0x9a, 0x9a),
                Color32::from_rgb(0xcf, 0xcf, 0xcf),
            )
        } else {
            (Color32::TRANSPARENT, DISABLED, DISABLED)
        };
        let (track_on, knob_on) = if enabled {
            let a = accent();
            (if hovered { a.gamma_multiply(0.9) } else { a }, on_accent())
        } else {
            (
                Color32::from_white_alpha(40),
                Color32::from_rgb(0x8a, 0x8a, 0x8a),
            )
        };
        p.rect_filled(rect, r, lerp(track_off, track_on, t));
        if t < 1.0 {
            p.rect_stroke(
                rect,
                r,
                Stroke::new(1.0, stroke_off.gamma_multiply(1.0 - t)),
                egui::StrokeKind::Inside,
            );
        }
        let knob_r = 6.0 + grow;
        // Pressed: the knob stretches horizontally, as on Windows.
        let stretch = if pressed { 3.0 } else { 0.0 };
        let travel = r + 0.5 + stretch / 2.0;
        let x = egui::lerp((rect.left() + travel)..=(rect.right() - travel), t);
        let knob = egui::Rect::from_center_size(
            egui::pos2(x, rect.center().y),
            Vec2::new(knob_r * 2.0 + stretch, knob_r * 2.0),
        );
        p.rect_filled(knob, knob_r, lerp(knob_off, knob_on, t));
        focus_ring(ui, &resp, rect, 10);
    }
    resp
}

/// The keyboard focus indicator shared by the custom-painted controls: a
/// two-tone ring just outside `rect`, as on Windows 11. Shown only once the
/// keyboard is being used to move between controls (Tab or arrow keys), and
/// hidden again on the next click, so mouse users never see it.
pub fn focus_ring(ui: &Ui, resp: &Response, rect: egui::Rect, radius: u8) {
    let id = egui::Id::unique("tunekit-focus-visible");
    let ctx = ui.ctx();
    let (keyboard, pointer) = ctx.input(|i| {
        let keyboard = i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Key {
                    key: egui::Key::Tab
                        | egui::Key::ArrowUp
                        | egui::Key::ArrowDown
                        | egui::Key::ArrowLeft
                        | egui::Key::ArrowRight,
                    pressed: true,
                    ..
                }
            )
        });
        (keyboard, i.pointer.any_pressed())
    });
    if keyboard || pointer {
        ctx.data_mut(|d| d.insert_temp(id, keyboard && !pointer));
    }
    let visible = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if !visible || !resp.has_focus() {
        return;
    }
    let p = ui.painter();
    let r = f32::from(radius);
    p.rect_stroke(
        rect.expand(1.0),
        r + 1.0,
        Stroke::new(1.0, Color32::from_black_alpha(180)),
        egui::StrokeKind::Outside,
    );
    p.rect_stroke(
        rect.expand(2.0),
        r + 2.0,
        Stroke::new(2.0, TEXT),
        egui::StrokeKind::Outside,
    );
}

/// Linear blend that keeps alpha, for animating between translucent fills.
fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

/// A settings card: the raised surface Windows 11 puts groups of options on,
/// lit by a soft glow of the page's colour from its top-left corner.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let color = page_color(ui.ctx());
    tinted_card(ui, color, 0.05, 560.0, add)
}

/// A card with a stronger colour wash, for featured items such as GPUs.
pub fn hero_card<R>(ui: &mut Ui, color: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    tinted_card(ui, color, 0.26, 720.0, add)
}

fn tinted_card<R>(
    ui: &mut Ui,
    color: Color32,
    strength: f32,
    radius: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    // Reserve a slot under the frame's content for the fill and glow, which
    // can only be painted once the card's size is known.
    let bg = ui.painter().add(egui::Shape::Noop);
    let out = egui::Frame::new()
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(18, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let rect = out.response.rect;
    let p = ui.painter();
    let glow = glow(
        p,
        rect,
        RADIUS,
        rect.left_top(),
        radius,
        tint(color, strength),
    );
    // A thin highlight along the top edge, as on lit Fluent surfaces.
    let top = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 1.0))
        .shrink2(Vec2::new(f32::from(RADIUS), 0.0));
    p.set(
        bg,
        egui::Shape::Vec(vec![
            egui::Shape::rect_filled(rect, RADIUS, CARD),
            glow,
            egui::Shape::rect_filled(top, 0.0, Color32::from_white_alpha(10)),
        ]),
    );
    out.inner
}

/// A rounded square with a gradient in `color` and a white icon glyph, like
/// the app tiles in Windows 11 Settings.
pub fn icon_tile(ui: &mut Ui, icon: &str, color: Color32, size: f32, icons: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = (size * 0.24).round() as u8;
        p.rect_filled(rect, r, darken(color, 0.62));
        p.add(glow(p, rect, r, rect.left_top(), size * 1.5, color));
        p.add(glow(
            p,
            rect,
            r,
            rect.right_bottom(),
            size * 0.9,
            tint(Color32::BLACK, 0.35),
        ));
        p.rect_stroke(
            rect,
            r,
            Stroke::new(1.0, Color32::from_white_alpha(28)),
            egui::StrokeKind::Inside,
        );
        if icons {
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                icon,
                egui::FontId::new(size * 0.46, egui::FontFamily::Name(ICON_FAMILY.into())),
                Color32::WHITE,
            );
        }
    }
    resp
}

/// A group of settings: a semibold header (and optional caption) above a card,
/// as in the Windows 11 Settings app, marked with a bar in the page's colour.
pub fn section<R>(ui: &mut Ui, title: &str, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(4.0);
    let color = page_color(ui.ctx());
    ui.scope(|ui| {
        // Rows here are text, not controls: don't pad them to control height.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 2.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
            ui.painter().rect_filled(r, 1.5, color);
            ui.label(RichText::new(title).size(14.0).family(semibold()));
        });
        if !caption.is_empty() {
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 11,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(caption).color(MUTED).size(13.0)).wrap());
                });
        }
    });
    ui.add_space(2.0);
    let r = card(ui, add);
    ui.add_space(20.0);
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
            .rect_filled(rect, rect.height() / 2.0, fg.gamma_multiply(0.22));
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
    // The controls take the width they needed last frame, so a short control
    // doesn't leave the description wrapping beside empty space.
    let measure_id = ui.scope_id().with(("row-controls", title));
    let measured: Option<f32> = ui.data(|d| d.get_temp(measure_id));
    let right_w = (measured.unwrap_or(200.0) + 4.0).clamp(60.0, total * 0.6);
    let gap = 16.0;
    // When the text would be squeezed too narrow, the controls go on their
    // own line under it instead.
    let stacked = total - right_w - gap < 220.0;
    let left_w = if stacked {
        total
    } else {
        total - right_w - gap
    };
    let top = ui.cursor().min;
    // Slot for the hover highlight, painted under the row once its size is known.
    let hover_bg = ui.painter().add(egui::Shape::Noop);
    let left = ui.allocate_ui_with_layout(
        Vec2::new(left_w, 0.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(left_w);
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(title).size(14.0));
                for (b, c) in badges {
                    pill(ui, b, *c);
                }
            });
            if !summary.is_empty() {
                ui.add(egui::Label::new(RichText::new(summary).color(MUTED).size(12.5)).wrap());
            }
        },
    );
    let min_h = ui.spacing().interact_size.y;
    let h = left.response.rect.height();
    let rect = if stacked {
        ui.add_space(4.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(total, min_h), Sense::hover());
        r
    } else {
        if h < min_h {
            ui.add_space(min_h - h);
        }
        egui::Rect::from_min_size(
            egui::pos2(top.x + total - right_w, top.y),
            Vec2::new(right_w, h.max(min_h)),
        )
    };
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let out = controls(&mut child);
    let used = child.min_rect().width();
    if measured.is_none_or(|m| (m - used).abs() > 1.0) {
        ui.data_mut(|d| d.insert_temp(measure_id, used));
        // Lay the row out again with the real width before it is shown.
        ui.ctx().request_discard("settings row controls measured");
    }
    // Windows 11 settings rows lighten under the pointer.
    let bottom = rect.bottom().max(left.response.rect.bottom());
    let area = egui::Rect::from_min_max(
        egui::pos2(top.x - 10.0, top.y - 4.0),
        egui::pos2(top.x + total + 10.0, bottom + 4.0),
    );
    if ui.is_enabled() && ui.rect_contains_pointer(area) {
        ui.painter().set(
            hover_bg,
            egui::Shape::rect_filled(area, CONTROL_RADIUS, Color32::from_white_alpha(6)),
        );
    }
    out
}

/// A dialog on the flyout surface with ContentDialog padding, matching the
/// app's confirmation dialog.
pub fn dialog(id: &str) -> egui::Modal {
    egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(Color32::from_black_alpha(77))
        .frame(
            egui::Frame::new()
                .fill(FLYOUT)
                .stroke(Stroke::new(1.0, SURFACE_STROKE))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::same(24))
                .shadow(egui::Shadow {
                    offset: [0, 16],
                    blur: 48,
                    spread: 0,
                    color: Color32::from_black_alpha(140),
                }),
        )
}

pub fn separator(ui: &mut Ui) {
    ui.add_space(4.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, DIVIDER);
    ui.add_space(4.0);
}

/// Small "?" button that opens documentation.
pub fn help(ui: &mut Ui, url: &str) {
    let b = egui::Button::new(RichText::new("?").color(MUTED))
        .frame_when_inactive(false)
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .min_size(Vec2::splat(28.0));
    if ui.add(b).on_hover_text("Open documentation").clicked() {
        crate::sys::shell::open_url(url);
    }
}

/// Accent button (`AccentButtonStyle`).
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    accent_like_button(ui, text, accent(), on_accent(), 0.0)
}

/// A primary or destructive button of a fixed width (dialog footers).
pub fn wide_button(ui: &mut Ui, text: &str, danger: bool, width: f32) -> Response {
    let (fill, fg) = if danger {
        (DANGER_FILL, Color32::WHITE)
    } else {
        (accent(), on_accent())
    };
    let size = Vec2::new(width, ui.spacing().interact_size.y);
    let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        accent_like_button(ui, text, fill, fg, width)
    })
    .inner
}

/// A filled button that dims on hover and press, like Windows accent buttons.
fn accent_like_button(ui: &mut Ui, text: &str, fill: Color32, fg: Color32, width: f32) -> Response {
    let id = ui.next_auto_id();
    let state = ui.ctx().read_response(id);
    let (hovered, pressed) = state.map_or((false, false), |r| {
        (r.hovered(), r.is_pointer_button_down_on())
    });
    let fill = if pressed {
        fill.gamma_multiply(0.8)
    } else if hovered {
        fill.gamma_multiply(0.9)
    } else {
        fill
    };
    ui.add(
        egui::Button::new(RichText::new(text).color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0, Color32::from_white_alpha(14)))
            .corner_radius(CornerRadius::same(CONTROL_RADIUS))
            .min_size(Vec2::new(width, 0.0)),
    )
}

pub fn empty_state(ui: &mut Ui, title: &str, body: &str) {
    card(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(18.0);
            ui.label(RichText::new(title).size(16.0).family(semibold()));
            ui.label(RichText::new(body).color(MUTED));
            ui.add_space(18.0);
        });
    });
}

pub fn loading(ui: &mut Ui, what: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        ui.add(egui::Spinner::new().size(28.0).color(accent()));
        ui.label(RichText::new(format!("Reading {what}…")).color(MUTED));
    });
}

/// The glyph inside a round status icon.
#[derive(Clone, Copy)]
pub enum StatusGlyph {
    Info,
    Success,
    Warning,
    Error,
}

/// A 16 px round status icon (InfoBar style), drawn as shapes so it doesn't
/// depend on which fonts are installed. Allocates 16×18 in the current row.
pub fn status_icon(ui: &mut Ui, color: Color32, glyph: StatusGlyph) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, 18.0), Sense::hover());
    let c = r.center();
    let p = ui.painter();
    p.circle_filled(c, 8.0, color);
    let ink = Stroke::new(1.5, Color32::BLACK);
    let v = |x: f32, y: f32| c + Vec2::new(x, y);
    match glyph {
        StatusGlyph::Success => {
            p.line(vec![v(-3.5, 0.0), v(-1.0, 2.5), v(3.5, -2.5)], ink);
        }
        StatusGlyph::Error => {
            p.line_segment([v(-2.75, -2.75), v(2.75, 2.75)], ink);
            p.line_segment([v(2.75, -2.75), v(-2.75, 2.75)], ink);
        }
        StatusGlyph::Warning | StatusGlyph::Info => {
            let (line, dot) = if matches!(glyph, StatusGlyph::Warning) {
                ((-4.0, 1.0), 3.5)
            } else {
                ((-1.0, 4.0), -3.5)
            };
            p.line_segment([v(0.0, line.0), v(0.0, line.1)], ink);
            p.circle_filled(v(0.0, dot), 0.9, Color32::BLACK);
        }
    }
}

/// Windows 11 InfoBar: tinted background, a round status icon and plain text.
fn info_bar(ui: &mut Ui, bg: Color32, icon: Color32, glyph: StatusGlyph, msg: &str) {
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, Color32::from_black_alpha(40)))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                status_icon(ui, icon, glyph);
                ui.add(egui::Label::new(RichText::new(msg).color(TEXT)).wrap());
            });
        });
}

pub fn error_box(ui: &mut Ui, msg: &str) {
    info_bar(ui, DANGER_BG, DANGER, StatusGlyph::Error, msg);
}

pub fn notice(ui: &mut Ui, msg: &str) {
    info_bar(ui, WARN_BG, WARN, StatusGlyph::Warning, msg);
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
        .icon(chevron)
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
    p.rect_filled(rect, height / 2.0, Color32::from_white_alpha(15));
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
        (
            accent(),
            Stroke::new(1.0, Color32::from_white_alpha(14)),
            on_accent(),
        )
    } else {
        (CONTROL, Stroke::new(1.0, CONTROL_STROKE), MUTED)
    };
    ui.add(
        egui::Button::new(RichText::new(text).monospace().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(CONTROL_RADIUS))
            .min_size(Vec2::new(38.0, 30.0)),
    )
}

/// A colour swatch, label and value. Drawn as one widget of known size, so a
/// row of them in `horizontal_wrapped` wraps between entries instead of
/// running off the edge (a nested `horizontal` group can't be wrapped).
pub fn legend(ui: &mut Ui, color: Color32, label: &str, value: &str) {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let label = ui
        .painter()
        .layout_no_wrap(label.to_string(), body.clone(), MUTED);
    let value = ui.painter().layout_no_wrap(
        value.to_string(),
        egui::FontId::new(body.size, semibold()),
        ui.visuals().text_color(),
    );
    let gap = ui.spacing().item_spacing.x;
    let size = Vec2::new(
        10.0 + gap + label.size().x + gap + value.size().x,
        label.size().y.max(value.size().y),
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let swatch = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 5.0),
        Vec2::splat(10.0),
    );
    p.rect_filled(swatch, 2.0, color);
    let x = swatch.right() + gap;
    let y = |h: f32| rect.center().y - h / 2.0;
    let value_x = x + label.size().x + gap;
    let (lh, vh) = (label.size().y, value.size().y);
    p.galley(egui::pos2(x, y(lh)), label, MUTED);
    p.galley(egui::pos2(value_x, y(vh)), value, TEXT);
}

pub fn kv(ui: &mut Ui, k: &str, v: impl Into<egui::WidgetText>) {
    ui.label(RichText::new(k).color(MUTED));
    ui.label(v);
    ui.end_row();
}

/// Windows 11 drop-down chevron, for `ComboBox::icon`.
pub fn chevron(ui: &Ui, rect: egui::Rect, _visuals: &egui::style::WidgetVisuals, _open: bool) {
    let c = rect.center();
    let (w, h) = (4.5, 2.5);
    ui.painter().line(
        vec![
            c + Vec2::new(-w, -h + 0.5),
            c + Vec2::new(0.0, h + 0.5),
            c + Vec2::new(w, -h + 0.5),
        ],
        Stroke::new(1.3, MUTED),
    );
}

/// Windows 11 check box: an accent-filled square with a dark check mark when
/// checked, an outlined square otherwise.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: &str) -> Response {
    checkbox_named(ui, checked, text, text)
}

/// A check box whose accessible name differs from its visible text, e.g. one
/// with no visible text at all.
pub fn checkbox_named(ui: &mut Ui, checked: &mut bool, text: &str, name: &str) -> Response {
    let size = 20.0;
    let galley = (!text.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(text.to_string(), egui::FontId::proportional(14.0), TEXT)
    });
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let (rect, mut resp) = ui.allocate_exact_size(
        Vec2::new(size + text_w, ui.spacing().interact_size.y),
        Sense::click(),
    );
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *checked, name));
    if ui.is_rect_visible(rect) {
        let enabled = ui.is_enabled();
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let b = egui::Rect::from_center_size(
            egui::pos2(rect.left() + size / 2.0, rect.center().y),
            Vec2::splat(size),
        );
        let p = ui.painter();
        if *checked {
            let a = if enabled {
                accent()
            } else {
                Color32::from_white_alpha(40)
            };
            let fill = if pressed {
                a.gamma_multiply(0.8)
            } else if hovered {
                a.gamma_multiply(0.9)
            } else {
                a
            };
            p.rect_filled(b, CONTROL_RADIUS, fill);
            let c = b.center();
            p.line(
                vec![
                    c + Vec2::new(-4.5, 0.0),
                    c + Vec2::new(-1.5, 3.0),
                    c + Vec2::new(4.5, -3.5),
                ],
                Stroke::new(1.5, if enabled { on_accent() } else { DISABLED }),
            );
        } else {
            let fill = if pressed {
                CONTROL_PRESSED
            } else if hovered {
                Color32::from_white_alpha(10)
            } else {
                Color32::from_black_alpha(25)
            };
            p.rect_filled(b, CONTROL_RADIUS, fill);
            p.rect_stroke(
                b,
                CONTROL_RADIUS,
                Stroke::new(1.0, if enabled { FAINT } else { DISABLED }),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(g) = galley {
            let pos = egui::pos2(b.right() + 8.0, rect.center().y - g.size().y / 2.0);
            p.galley(pos, g, TEXT);
        }
        focus_ring(ui, &resp, b, CONTROL_RADIUS);
    }
    resp
}

/// The width [`selector_bar`] takes for `labels` (measured with every tab
/// semibold, so it never comes out short), for laying out the controls beside it.
pub fn selector_bar_width(ui: &Ui, labels: &[&str]) -> f32 {
    let tabs: f32 = labels
        .iter()
        .map(|l| {
            let font = egui::FontId::new(14.0, semibold());
            ui.painter()
                .layout_no_wrap((*l).to_string(), font, TEXT)
                .size()
                .x
                + 24.0
        })
        .sum();
    tabs + 2.0 * labels.len().saturating_sub(1) as f32
}

/// Windows 11 SelectorBar: text tabs, the selected one semibold with a short
/// accent underline. Returns true when the selection changed.
pub fn selector_bar<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, items: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (v, label) in items {
            let selected = *value == *v;
            let family = if selected {
                semibold()
            } else {
                egui::FontFamily::Proportional
            };
            let galley = ui.painter().layout_no_wrap(
                (*label).to_string(),
                egui::FontId::new(14.0, family),
                TEXT,
            );
            let size = Vec2::new(galley.size().x + 24.0, 32.0);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), selected, *label)
            });
            let p = ui.painter();
            if resp.is_pointer_button_down_on() {
                p.rect_filled(rect, CONTROL_RADIUS, SUBTLE_PRESSED);
            } else if resp.hovered() {
                p.rect_filled(rect, CONTROL_RADIUS, SUBTLE_HOVER);
            }
            let fg = if selected || resp.hovered() {
                TEXT
            } else {
                MUTED
            };
            let pos = rect.center() - galley.size() / 2.0 - Vec2::new(0.0, 1.0);
            p.galley(pos, galley, fg);
            let t = ui
                .ctx()
                .animate_bool_with_time(resp.id.with("sel"), selected, 0.15);
            if t > 0.0 {
                let bar = egui::Rect::from_center_size(
                    egui::pos2(rect.center().x, rect.bottom() - 2.0),
                    Vec2::new(16.0 * t, 3.0),
                );
                p.rect_filled(bar, 1.5, accent());
            }
            focus_ring(ui, &resp, rect, CONTROL_RADIUS);
            if resp.clicked() && !selected {
                *value = *v;
                changed = true;
            }
        }
    });
    changed
}

/// Windows 11 TextBox: a filled box whose bottom edge turns into a thick
/// accent line when focused.
pub fn text_box(ui: &mut Ui, edit: egui::TextEdit<'_>) -> Response {
    let bg = ui.painter().add(egui::Shape::Noop);
    let resp = ui.add(
        // The frame carries the padding; the box itself is painted below.
        edit.frame(egui::Frame::new().inner_margin(Margin::symmetric(10, 7)))
            .min_size(Vec2::new(0.0, 32.0)),
    );
    let r = resp.rect;
    let focused = resp.has_focus();
    let fill = if focused {
        Color32::from_rgb(0x1e, 0x1e, 0x1e)
    } else if resp.hovered() {
        CONTROL_HOVER
    } else {
        CONTROL
    };
    // Bottom edge: a hairline at rest, a 2 px accent line when focused,
    // rounded to match the box.
    let (h, c) = if focused {
        (2.0, accent())
    } else {
        (1.0, Color32::from_white_alpha(70))
    };
    let line = egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - h), r.max);
    let bottom = CornerRadius {
        nw: 0,
        ne: 0,
        sw: CONTROL_RADIUS,
        se: CONTROL_RADIUS,
    };
    ui.painter().set(
        bg,
        egui::Shape::Vec(vec![
            egui::Shape::rect_filled(r, CONTROL_RADIUS, fill),
            egui::epaint::RectShape::stroke(
                r,
                CONTROL_RADIUS,
                Stroke::new(1.0, CONTROL_STROKE),
                egui::StrokeKind::Inside,
            )
            .into(),
            egui::Shape::rect_filled(line, bottom, c),
        ]),
    );
    resp
}

/// Hover highlighting for an `egui::Grid` table. Row positions are recorded
/// while the grid is drawn and used on the next frame to find the row under
/// the pointer, which the grid then colours through `with_row_color`.
pub struct TableHover {
    id: egui::Id,
    tops: Vec<f32>,
    hovered: Option<usize>,
}

#[derive(Clone, Default)]
struct TableRows {
    tops: Vec<f32>,
    rect: Option<egui::Rect>,
}

impl TableHover {
    pub fn new(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug) -> Self {
        let id = ui.scope_id().with(("table-hover", id));
        let rows: TableRows = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        // `rect_contains_pointer` respects clipping and layers, so rows under an
        // open menu or dialog, or scrolled out of view, aren't highlighted.
        let hovered = match (ui.ctx().pointer_hover_pos(), rows.rect) {
            (Some(p), Some(rect)) if ui.is_enabled() && ui.rect_contains_pointer(rect) => {
                rows.tops.windows(2).position(|w| p.y >= w[0] && p.y < w[1])
            }
            _ => None,
        };
        TableHover {
            id,
            tops: Vec::new(),
            hovered,
        }
    }

    /// Row colours: a quiet header (row 0) and the hovered row.
    pub fn row_color(
        &self,
    ) -> impl Fn(usize, &egui::Style) -> Option<Color32> + Send + Sync + 'static {
        let hovered = self.hovered;
        move |row, _| {
            if row == 0 {
                Some(Color32::from_white_alpha(5))
            } else if Some(row) == hovered {
                Some(Color32::from_white_alpha(9))
            } else {
                None
            }
        }
    }

    /// Call at the start of every row, including the header.
    pub fn row(&mut self, ui: &Ui) {
        self.tops.push(ui.cursor().top());
    }

    /// Call after the grid with the grid's response rect.
    pub fn finish(mut self, ui: &Ui, rect: egui::Rect) {
        self.tops.push(rect.bottom());
        let rows = TableRows {
            tops: self.tops,
            rect: Some(rect),
        };
        ui.ctx().data_mut(|d| d.insert_temp(self.id, rows));
    }
}

/// Windows 11 Expander: a full-width clickable header (title on the left,
/// chevron on the right) that reveals its body below a divider.
pub fn expander<R>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    title: impl Into<egui::WidgetText>,
    default_open: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let id = ui.make_persistent_id(("expander", id));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        default_open,
    );
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
    if resp.clicked() {
        state.toggle(ui);
    }
    let openness = state.openness(ui.ctx());
    let galley = title.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        w - 40.0,
        egui::TextStyle::Body,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::DisclosureTriangle,
            ui.is_enabled(),
            galley.text(),
        )
    });
    let p = ui.painter();
    let hl = rect.expand2(Vec2::new(10.0, 2.0));
    if resp.is_pointer_button_down_on() {
        p.rect_filled(hl, CONTROL_RADIUS, SUBTLE_PRESSED);
    } else if resp.hovered() {
        p.rect_filled(hl, CONTROL_RADIUS, Color32::from_white_alpha(6));
    }
    p.galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        TEXT,
    );
    // Chevron on the right: points down when closed and flips up when open.
    let c = egui::pos2(rect.right() - 10.0, rect.center().y);
    let flip = 1.0 - 2.0 * openness;
    p.line(
        vec![
            c + Vec2::new(-5.0, -2.5 * flip),
            c + Vec2::new(0.0, 2.5 * flip),
            c + Vec2::new(5.0, -2.5 * flip),
        ],
        Stroke::new(1.3, if resp.hovered() { TEXT } else { MUTED }),
    );
    state
        .show_body_unindented(ui, |ui| {
            separator(ui);
            ui.add_space(4.0);
            body(ui)
        })
        .map(|r| r.inner)
}

/// A subtle command-bar button (no frame until hovered), like the toolbar
/// buttons in Windows 11 apps: an icon glyph, plus `name` as text when
/// `show_name` is set. Without the icon font the name is always shown, so an
/// icon-only button never ends up blank.
fn command_button_widget<'a>(
    ui: &Ui,
    icon: &'a str,
    name: &'a str,
    show_name: bool,
) -> egui::Button<'a> {
    let icons = has_icons(ui.ctx());
    let mut atoms = egui::Atoms::default();
    if icons {
        atoms.push_right(RichText::new(icon).font(icon_font(15.0)));
    }
    let text = show_name || !icons;
    if text {
        atoms.push_right(RichText::new(name));
    }
    let b = egui::Button::new(atoms)
        .frame_when_inactive(false)
        .corner_radius(CornerRadius::same(CONTROL_RADIUS));
    if text {
        b.gap(8.0)
    } else {
        b.min_size(Vec2::splat(32.0))
    }
}

pub fn command_button(
    ui: &mut Ui,
    icon: &str,
    name: &str,
    show_name: bool,
    tooltip: &str,
) -> Response {
    let b = command_button_widget(ui, icon, name, show_name);
    ui.add(b).on_hover_text(tooltip)
}

/// A command-bar button that opens a menu.
pub fn command_menu<R>(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    tooltip: &str,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let b = command_button_widget(ui, icon, label, true);
    let (resp, inner) = egui::containers::menu::MenuButton::from_button(b).ui(ui, add);
    resp.on_hover_text(tooltip);
    inner.map(|i| i.inner)
}
