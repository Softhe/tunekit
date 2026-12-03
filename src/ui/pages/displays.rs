use super::{App, Loaded, with_data};
use crate::sys::display::{self, Display, MPO_CAP_NAMES};
use crate::ui::theme::*;
use crate::ui::widgets;
use egui::RichText;

#[derive(Default)]
pub struct State {
    pub data: Loaded<Vec<Display>>,
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(
        ui,
        "display configuration",
        &mut app.displays.data,
        display::displays,
    ) {
        return;
    }
    let list = app.displays.data.ready().cloned().unwrap_or_default();
    if list.is_empty() {
        widgets::empty_state(
            ui,
            "No active displays",
            "Windows reported no active display paths.",
        );
    }
    for d in &list {
        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&d.monitor_name).size(17.0).family(semibold()));
                widgets::pill(ui, display::output_label(d.output), accent());
                if !d.gdi_name.is_empty() {
                    widgets::pill(ui, d.gdi_name.trim_start_matches(r"\\.\"), MUTED);
                }
            });
            ui.add_space(8.0);
            ui.columns(2, |c| {
                egui::Grid::new(("disp", &d.monitor_path))
                    .num_columns(2)
                    .spacing([20.0, 5.0])
                    .show(&mut c[0], |ui| {
                        if let Some((w, h)) = d.resolution {
                            widgets::kv(ui, "Resolution", format!("{w} × {h}"));
                        }
                        widgets::kv(
                            ui,
                            "Refresh rate",
                            crate::core::model::plausible_refresh_hz(d.refresh_hz).map_or_else(
                                || "Not reported by driver".into(),
                                |hz| format!("{hz:.3} Hz"),
                            ),
                        );
                        if let Some(h) = d.hsync_khz {
                            widgets::kv(ui, "Horizontal frequency", format!("{h:.3} kHz"));
                        }
                        if let Some(p) = d.pixel_rate_mhz {
                            widgets::kv(ui, "Pixel clock", format!("{p:.2} MHz"));
                        }
                        if let Some(f) = d.pixel_format {
                            widgets::kv(ui, "Pixel format", display::pixel_format_label(f));
                        }
                        widgets::kv(ui, "Rotation", display::rotation_label(d.rotation));
                        widgets::kv(ui, "Scaling", display::scaling_label(d.scaling));
                    });
                let ui = &mut c[1];
                ui.label(RichText::new("Multi-plane overlay").family(semibold()));
                match &d.mpo {
                    Ok(m) => {
                        // What the driver offers, not whether an overlay is in use now.
                        let status = if m.max_planes > 1 {
                            ("MPO available on this output", WARN)
                        } else {
                            ("No overlay planes (MPO off or unsupported)", OK)
                        };
                        ui.horizontal(|ui| {
                            widgets::pill(ui, status.0, status.1).on_hover_text(
                                "How many overlay planes the driver offers on this output. \
                                 Windows uses them when a window can benefit, so this doesn't \
                                 show whether an overlay is in use right now.",
                            )
                        });
                        egui::Grid::new(("mpo", &d.monitor_path))
                            .num_columns(2)
                            .spacing([20.0, 4.0])
                            .show(ui, |ui| {
                                widgets::kv(
                                    ui,
                                    "Planes (RGB / YUV)",
                                    format!(
                                        "{}  ({} / {})",
                                        m.max_planes, m.max_rgb_planes, m.max_yuv_planes
                                    ),
                                );
                                widgets::kv(
                                    ui,
                                    "Stretch / shrink",
                                    format!("{:.2}× / {:.2}×", m.max_stretch, m.max_shrink),
                                );
                            });
                        ui.horizontal_wrapped(|ui| {
                            for (b, name) in MPO_CAP_NAMES.iter().enumerate() {
                                if m.has(b) {
                                    widgets::pill(ui, name, MUTED);
                                }
                            }
                        });
                    }
                    Err(e) => {
                        ui.label(RichText::new(format!("Unavailable: {e}")).color(FAINT));
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(RichText::new(&d.monitor_path).small().color(FAINT));
        });
        ui.add_space(12.0);
    }
}
