//! Visual identity: the Windows 11 (Fluent / WinUI 3) dark theme.
//!
//! Colours follow the WinUI dark resources: a Mica-like base, cards one
//! layer up, translucent white control fills, and the user's own Windows
//! accent colour.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Visuals};
use std::sync::OnceLock;

/// Window background (Mica base, `SolidBackgroundFillColorBase`).
pub const BG: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);
/// Card surface (`CardBackgroundFillColorDefault` over Mica).
pub const CARD: Color32 = Color32::from_rgb(0x2b, 0x2b, 0x2b);
/// Flyouts, menus, dialogs and toasts (`AcrylicInAppFillColorDefault`).
pub const FLYOUT: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
/// Card outline (`CardStrokeColorDefault`): darker than the card itself.
pub const BORDER: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x1c);
/// Lines between rows inside a card (`DividerStrokeColorDefault`).
pub const DIVIDER: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
/// Outline of flyouts and dialogs (`SurfaceStrokeColorFlyout`).
pub const SURFACE_STROKE: Color32 = Color32::from_rgb(0x3d, 0x3d, 0x3d);

pub const TEXT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
/// `TextFillColorSecondary`.
pub const MUTED: Color32 = Color32::from_rgb(0xc5, 0xc5, 0xc5);
/// `TextFillColorTertiary`.
pub const FAINT: Color32 = Color32::from_rgb(0x9a, 0x9a, 0x9a);
/// `TextFillColorDisabled`.
pub const DISABLED: Color32 = Color32::from_rgb(0x71, 0x71, 0x71);

/// Translucent control fills (`ControlFillColor*`), so controls read the same
/// on the window background and on cards.
pub const CONTROL: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);
pub const CONTROL_HOVER: Color32 = Color32::from_rgba_premultiplied(21, 21, 21, 21);
pub const CONTROL_PRESSED: Color32 = Color32::from_rgba_premultiplied(8, 8, 8, 8);
pub const CONTROL_STROKE: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
/// Subtle fills for list and navigation items (`SubtleFillColor*`).
pub const SUBTLE_HOVER: Color32 = Color32::from_rgba_premultiplied(15, 15, 15, 15);
pub const SUBTLE_PRESSED: Color32 = Color32::from_rgba_premultiplied(10, 10, 10, 10);

/// System status colours (`SystemFillColor*` and their backgrounds).
pub const WARN: Color32 = Color32::from_rgb(0xfc, 0xe1, 0x00);
pub const WARN_BG: Color32 = Color32::from_rgb(0x43, 0x35, 0x19);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x99, 0xa4);
pub const DANGER_BG: Color32 = Color32::from_rgb(0x44, 0x27, 0x26);
pub const DANGER_FILL: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);
pub const OK: Color32 = Color32::from_rgb(0x6c, 0xcb, 0x5f);

/// Cards and dialogs (`OverlayCornerRadius`).
pub const RADIUS: u8 = 8;
/// Buttons, inputs and list items (`ControlCornerRadius`).
pub const CONTROL_RADIUS: u8 = 4;

/// Windows 11's default accent in dark mode (`SystemAccentColorLight2`).
const DEFAULT_ACCENT: Color32 = Color32::from_rgb(0x60, 0xcd, 0xff);

static ACCENT: OnceLock<Color32> = OnceLock::new();

/// The accent colour: the user's Windows accent, or the Windows default.
pub fn accent() -> Color32 {
    *ACCENT.get_or_init(|| {
        crate::sys::shell::accent_color()
            .map_or(DEFAULT_ACCENT, |[r, g, b]| Color32::from_rgb(r, g, b))
    })
}

/// A deep shade of the accent, for selection highlights.
pub fn accent_dim() -> Color32 {
    let a = accent();
    let f = |c: u8| (f32::from(c) * 0.38 + 0x20 as f32 * 0.62).round() as u8;
    Color32::from_rgb(f(a.r()), f(a.g()), f(a.b()))
}

/// Text drawn on an accent fill: black on light accents, white on dark ones
/// (`TextOnAccentFillColorPrimary`).
pub fn on_accent() -> Color32 {
    let a = accent();
    // WCAG relative luminance: linearise the sRGB channels first.
    let lin = |c: u8| {
        let s = f32::from(c) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * lin(a.r()) + 0.7152 * lin(a.g()) + 0.0722 * lin(a.b());
    // Contrast against black equals contrast against white at L ~ 0.179.
    if l > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub fn apply(ctx: &egui::Context) {
    let accent = accent();
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.panel_fill = BG;
    v.window_fill = FLYOUT;
    v.window_stroke = Stroke::new(1.0, SURFACE_STROKE);
    v.window_corner_radius = CornerRadius::same(RADIUS);
    v.menu_corner_radius = CornerRadius::same(RADIUS);
    let flyout_shadow = Shadow {
        offset: [0, 8],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.window_shadow = flyout_shadow;
    v.popup_shadow = flyout_shadow;
    v.extreme_bg_color = Color32::from_rgb(0x1c, 0x1c, 0x1c);
    v.text_edit_bg_color = Some(CONTROL);
    v.faint_bg_color = Color32::from_white_alpha(5);
    v.code_bg_color = Color32::from_white_alpha(10);
    v.hyperlink_color = accent;
    v.warn_fg_color = WARN;
    v.error_fg_color = DANGER;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = accent_dim();
    v.selection.stroke = Stroke::new(1.0, accent);
    v.striped = false;
    v.button_frame = true;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;

    let r = CornerRadius::same(CONTROL_RADIUS);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0, DIVIDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.bg_fill = CONTROL;
    w.inactive.weak_bg_fill = CONTROL;
    w.inactive.bg_stroke = Stroke::new(1.0, CONTROL_STROKE);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.bg_fill = CONTROL_HOVER;
    w.hovered.weak_bg_fill = CONTROL_HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0, CONTROL_STROKE);
    w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.expansion = 0.0;
    w.active.bg_fill = CONTROL_PRESSED;
    w.active.weak_bg_fill = CONTROL_PRESSED;
    w.active.bg_stroke = Stroke::new(1.0, CONTROL_STROKE);
    w.active.fg_stroke = Stroke::new(1.0, MUTED);
    w.active.expansion = 0.0;
    w.open.bg_fill = CONTROL_PRESSED;
    w.open.weak_bg_fill = CONTROL_PRESSED;
    w.open.bg_stroke = Stroke::new(1.0, CONTROL_STROKE);
    w.open.fg_stroke = Stroke::new(1.0, TEXT);
    for wv in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        wv.corner_radius = r;
    }

    // Always dark: following a light system theme would mix egui's light
    // visuals with this palette.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Light, v.clone());
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.menu_margin = Margin::same(4);
        s.spacing.window_margin = Margin::same(16);
        s.spacing.combo_width = 120.0;
        s.spacing.icon_width = 18.0;
        s.spacing.icon_width_inner = 10.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating_width = 3.0;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(28.0, display())),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
    });
}

pub const ICON_FAMILY: &str = "icons";
const SEMIBOLD_FAMILY: &str = "semibold";
const DISPLAY_FAMILY: &str = "display";

/// Semibold UI text (`BodyStrong` and subtitles).
pub fn semibold() -> FontFamily {
    FontFamily::Name(SEMIBOLD_FAMILY.into())
}

/// Large semibold titles, using Segoe UI Variable's display optical size.
pub fn display() -> FontFamily {
    FontFamily::Name(DISPLAY_FAMILY.into())
}

/// Uses the Windows 11 UI font (Segoe UI Variable, falling back to Segoe UI),
/// Cascadia Mono for code, and the icon font (Segoe Fluent Icons on Windows 11,
/// Segoe MDL2 Assets on Windows 10) when present. Returns whether an icon font
/// was installed.
pub fn install_fonts(ctx: &egui::Context) -> bool {
    use egui::epaint::text::{FontTweak, VariationCoords};
    use std::sync::Arc;
    let mut defs = egui::FontDefinitions::default();
    let dir = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
    )
    .join("Fonts");
    let read = |names: &[&str]| names.iter().find_map(|n| std::fs::read(dir.join(n)).ok());
    let fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let font = |bytes: &Arc<Vec<u8>>, wght: f32, opsz: f32| {
        egui::FontData::from_blob(bytes.clone(), 0).tweak(FontTweak {
            coords: VariationCoords::new([(b"wght", wght), (b"opsz", opsz)]),
            ..Default::default()
        })
    };
    let mut regular = None;
    let mut semibold = None;
    let mut display = None;
    if let Some(bytes) = read(&["SegUIVar.ttf"]) {
        let bytes = Arc::new(bytes);
        regular = Some(font(&bytes, 400.0, 10.5));
        semibold = Some(font(&bytes, 600.0, 10.5));
        display = Some(font(&bytes, 600.0, 28.0));
    } else {
        if let Some(bytes) = read(&["segoeui.ttf"]) {
            regular = Some(egui::FontData::from_owned(bytes));
        }
        if let Some(bytes) = read(&["seguisb.ttf"]) {
            semibold = Some(egui::FontData::from_owned(bytes));
        }
    }
    if let Some(f) = regular {
        defs.font_data.insert("segoe".into(), Arc::new(f));
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".into());
    }
    let proportional = defs.families[&FontFamily::Proportional].clone();
    let mut family = |name: &str, data: Option<egui::FontData>| {
        let mut list = match data {
            Some(f) => {
                defs.font_data.insert(name.into(), Arc::new(f));
                let mut l = vec![name.to_string()];
                l.extend(fallback.iter().cloned());
                l
            }
            None => proportional.clone(),
        };
        list.dedup();
        defs.families.insert(FontFamily::Name(name.into()), list);
    };
    let display = display.or_else(|| semibold.clone());
    family(SEMIBOLD_FAMILY, semibold);
    family(DISPLAY_FAMILY, display);

    if let Some(bytes) = read(&["CascadiaMono.ttf", "consola.ttf"]) {
        defs.font_data
            .insert("mono".into(), Arc::new(egui::FontData::from_owned(bytes)));
        defs.families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "mono".into());
    }

    let icons = read(&["SegoeIcons.ttf", "segmdl2.ttf"]);
    let found = icons.is_some();
    if let Some(bytes) = icons {
        defs.font_data.insert(
            ICON_FAMILY.into(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        defs.families.insert(
            FontFamily::Name(ICON_FAMILY.into()),
            vec![ICON_FAMILY.into()],
        );
    }
    ctx.set_fonts(defs);
    found
}

// ------------------------------------------------------------------ colour

/// Per-page hues (Fluent's vivid palette, lightened for dark backgrounds).
pub mod hue {
    use egui::Color32;
    pub const BLUE: Color32 = Color32::from_rgb(0x4c, 0xc2, 0xff);
    pub const VIOLET: Color32 = Color32::from_rgb(0xa9, 0x8b, 0xff);
    pub const RED: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);
    pub const AMBER: Color32 = Color32::from_rgb(0xff, 0xb9, 0x00);
    pub const CYAN: Color32 = Color32::from_rgb(0x2b, 0xd9, 0xe8);
    pub const GREEN: Color32 = Color32::from_rgb(0x6c, 0xcb, 0x5f);
    pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x8c, 0x42);
    pub const PINK: Color32 = Color32::from_rgb(0xf4, 0x72, 0xb6);
    pub const TEAL: Color32 = Color32::from_rgb(0x2d, 0xd4, 0xbf);
    pub const PURPLE: Color32 = Color32::from_rgb(0xc0, 0x84, 0xfc);
}

/// Scales a colour's opacity (premultiplied), e.g. `tint(hue::BLUE, 0.12)`.
pub fn tint(c: Color32, opacity: f32) -> Color32 {
    c.gamma_multiply(opacity)
}

/// Mixes `c` toward black by `amount` (0 = unchanged, 1 = black).
pub fn darken(c: Color32, amount: f32) -> Color32 {
    let f = |x: u8| (f32::from(x) * (1.0 - amount)).round() as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn page_color_id() -> egui::Id {
    egui::Id::unique("tunekit-page-color")
}

/// Sets the colour of the page being drawn, used by cards and section headers.
pub fn set_page_color(ctx: &egui::Context, c: Color32) {
    ctx.data_mut(|d| d.insert_temp(page_color_id(), c));
}

/// The current page's colour (the accent when none is set).
pub fn page_color(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp(page_color_id()))
        .unwrap_or_else(accent)
}

/// A soft radial glow (white, alpha falling off from the centre), tinted when
/// painted. Created once per context.
fn glow_texture(ctx: &egui::Context) -> egui::TextureId {
    let id = egui::Id::unique("tunekit-glow-texture");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t.id();
    }
    const N: usize = 128;
    let pixels = (0..N * N)
        .map(|i| {
            let (x, y) = ((i % N) as f32 + 0.5, (i / N) as f32 + 0.5);
            let h = N as f32 / 2.0;
            let d = (((x - h) / h).powi(2) + ((y - h) / h).powi(2)).sqrt();
            let a = (1.0 - d).clamp(0.0, 1.0);
            // Smooth falloff without a visible edge.
            let a = a * a * (3.0 - 2.0 * a);
            Color32::from_white_alpha((a * 255.0).round() as u8)
        })
        .collect();
    let t = ctx.load_texture(
        "glow",
        egui::ColorImage::new([N, N], pixels),
        egui::TextureOptions::LINEAR,
    );
    let tid = t.id();
    ctx.data_mut(|d| d.insert_temp(id, t));
    tid
}

/// Paints a glow of `color` centred on `center` with `radius`, clipped to
/// `rect` with rounded corners.
pub fn glow(
    painter: &egui::Painter,
    rect: egui::Rect,
    corner: impl Into<CornerRadius>,
    center: egui::Pos2,
    radius: f32,
    color: Color32,
) -> egui::Shape {
    let tex = glow_texture(painter.ctx());
    let d = 2.0 * radius;
    let uv = egui::Rect::from_min_max(
        egui::pos2(
            (rect.min.x - center.x) / d + 0.5,
            (rect.min.y - center.y) / d + 0.5,
        ),
        egui::pos2(
            (rect.max.x - center.x) / d + 0.5,
            (rect.max.y - center.y) / d + 0.5,
        ),
    );
    egui::epaint::RectShape::filled(rect, corner, color)
        .with_texture(tex, uv)
        .into()
}

/// The window backdrop: the Mica base with soft colour washes, like Mica
/// picking up the wallpaper. Painted behind all panels.
pub fn paint_backdrop(ctx: &egui::Context, page: Color32) {
    let rect = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::background());
    p.rect_filled(rect, 0.0, BG);
    let (w, h) = (rect.width(), rect.height());
    let big = w.max(h);
    p.add(glow(
        &p,
        rect,
        0,
        rect.left_bottom() + egui::vec2(w * 0.08, -h * 0.05),
        big * 0.65,
        tint(accent(), 0.06),
    ));
    p.add(glow(
        &p,
        rect,
        0,
        rect.right_top() + egui::vec2(-w * 0.02, h * 0.5),
        big * 0.5,
        tint(page, 0.049),
    ));
}

fn icons_id() -> egui::Id {
    egui::Id::unique("tunekit-has-icons")
}

/// Records whether the icon font was installed, for widgets that draw glyphs.
pub fn set_has_icons(ctx: &egui::Context, found: bool) {
    ctx.data_mut(|d| d.insert_temp(icons_id(), found));
}

pub fn has_icons(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(icons_id())).unwrap_or(false)
}

/// A FontId in the icon font.
pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICON_FAMILY.into()))
}

/// Segoe Fluent Icons / MDL2 code points used by widgets.
pub mod glyph {
    pub const REFRESH: &str = "\u{E72C}";
    pub const SAVE: &str = "\u{E74E}";
}
