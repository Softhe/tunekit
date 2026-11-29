//! Visual identity: a calm graphite dark theme with a single teal accent.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x0f, 0x12, 0x16);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x13, 0x17, 0x1c);
pub const CARD: Color32 = Color32::from_rgb(0x19, 0x1e, 0x25);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x1f, 0x25, 0x2d);
pub const BORDER: Color32 = Color32::from_rgb(0x27, 0x2e, 0x38);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe9, 0xee);
pub const MUTED: Color32 = Color32::from_rgb(0x8b, 0x95, 0xa3);
pub const FAINT: Color32 = Color32::from_rgb(0x5d, 0x66, 0x73);
pub const ACCENT: Color32 = Color32::from_rgb(0x3e, 0xc9, 0xb6);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(0x1b, 0x4a, 0x45);
pub const WARN: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x4c);
pub const WARN_BG: Color32 = Color32::from_rgb(0x33, 0x28, 0x15);
pub const DANGER: Color32 = Color32::from_rgb(0xef, 0x6f, 0x6c);
pub const OK: Color32 = Color32::from_rgb(0x6f, 0xd0, 0x8c);

pub const RADIUS: u8 = 10;

pub fn apply(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(RADIUS);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = Color32::from_rgb(0x0c, 0x0f, 0x13);
    v.faint_bg_color = Color32::from_rgb(0x16, 0x1b, 0x21);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = WARN;
    v.error_fg_color = DANGER;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.striped = true;

    let r = CornerRadius::same(7);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.bg_fill = Color32::from_rgb(0x23, 0x29, 0x32);
    w.inactive.weak_bg_fill = Color32::from_rgb(0x23, 0x29, 0x32);
    w.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.hovered.bg_fill = Color32::from_rgb(0x2b, 0x33, 0x3d);
    w.hovered.weak_bg_fill = Color32::from_rgb(0x2b, 0x33, 0x3d);
    w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x3a, 0x44, 0x51));
    w.active.bg_fill = ACCENT_DIM;
    w.active.weak_bg_fill = ACCENT_DIM;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.open.weak_bg_fill = Color32::from_rgb(0x2b, 0x33, 0x3d);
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
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.menu_margin = Margin::same(8);
        s.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(24.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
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

/// Uses the Windows UI font (Segoe UI) and icon font (Segoe Fluent Icons on
/// Windows 11, Segoe MDL2 Assets on Windows 10) when present. Returns whether
/// an icon font was installed.
pub fn install_fonts(ctx: &egui::Context) -> bool {
    use std::sync::Arc;
    let mut defs = egui::FontDefinitions::default();
    let dir = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
    )
    .join("Fonts");
    let read = |names: &[&str]| names.iter().find_map(|n| std::fs::read(dir.join(n)).ok());

    if let Some(bytes) = read(&["segoeui.ttf"]) {
        defs.font_data
            .insert("segoe".into(), Arc::new(egui::FontData::from_owned(bytes)));
        defs.families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".into());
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
