use super::{App, Page, graphics};
use crate::core::gpu::{Adapter, Vendor};
use crate::core::tweaks::TOGGLES;
use crate::sys;
use crate::ui::theme::*;
use crate::ui::{Loaded, widgets};
use egui::RichText;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    match &app.gpus {
        Loaded::Ready(_) => {}
        Loaded::Failed(e) => {
            widgets::error_box(ui, &format!("Could not enumerate display adapters: {e}"));
            return;
        }
        _ => {
            widgets::loading(ui, "graphics adapters");
            return;
        }
    }
    let gpus = app.gpus.ready().expect("checked above").clone();

    if gpus.adapters.is_empty() {
        widgets::empty_state(
            ui,
            "No display adapters found",
            "Windows reported no present display devices.",
        );
    }
    for (i, a) in gpus.adapters.iter().enumerate() {
        adapter_card(ui, a, gpus.primary == Some(i));
        ui.add_space(12.0);
    }

    ui.horizontal(|ui| {
        if let Some(url) = gpus.download_vendor().and_then(Vendor::driver_url) {
            let v = gpus.download_vendor().map_or("", Vendor::label);
            if widgets::primary_button(ui, &format!("Get latest {v} drivers")).clicked() {
                sys::shell::open_url(url);
            }
        }
        if ui.button("Troubleshooting guide").clicked() {
            sys::shell::open_url(
                "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/Still-getting-issues%3F",
            );
        }
    });
    ui.add_space(16.0);

    // Fix status summary.
    app.graphics.data.ensure(ui.ctx(), graphics::load);
    app.graphics.data.poll();
    widgets::section(
        ui,
        "Fix status",
        "Current state of the graphics fixes. Open Graphics fixes to change them.",
        |ui| {
            let Some(d) = app.graphics.data.ready() else {
                ui.spinner();
                return;
            };
            egui::Grid::new("fix_status")
                .num_columns(2)
                .spacing([24.0, 8.0])
                .show(ui, |ui| {
                    for (t, s) in TOGGLES.iter().zip(&d.toggles) {
                        ui.label(t.title);
                        let unsupported = t.unsupported(&d.platform);
                        let pill = match (s, &unsupported) {
                            (None, _) => widgets::pill(ui, "Unreadable", DANGER),
                            (Some(true), None) => widgets::pill(ui, "Applied", OK),
                            (Some(true), Some(_)) => widgets::pill(ui, "Applied, no effect", WARN),
                            (Some(false), None) => widgets::pill(ui, "Windows default", FAINT),
                            (Some(false), Some(_)) => widgets::pill(ui, "Not supported", FAINT),
                        };
                        if let Some(why) = unsupported {
                            pill.on_hover_text(why);
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
            if ui.button("Open Graphics fixes").clicked() {
                app.page = Page::Graphics;
            }
        },
    );

    if gpus.has_amd() {
        widgets::section(
            ui,
            "AMD Radeon detected",
            "ULPS, shader cache and DX9/DX11 driver selection are available.",
            |ui| {
                if ui.button("Open AMD driver settings").clicked() {
                    app.page = Page::Amd;
                }
            },
        );
    }
}

fn adapter_card(ui: &mut egui::Ui, a: &Adapter, primary: bool) {
    widgets::hero_card(ui, vendor_color(a.vendor), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&a.facts.name).size(17.0).family(semibold()));
            if primary {
                widgets::pill(ui, "Primary", accent());
            }
            widgets::pill(ui, a.vendor.label(), vendor_color(a.vendor));
            // A virtual vendor already says "Virtual"; don't repeat it as the kind.
            if a.vendor.label() != a.kind_label() {
                widgets::pill(ui, a.kind_label(), MUTED);
            }
            if !a.enabled {
                widgets::pill(
                    ui,
                    &format!("Problem code {}", a.facts.problem_code),
                    DANGER,
                );
            }
        });
        ui.add_space(6.0);
        egui::Grid::new(("adapter", &a.facts.instance_id))
            .num_columns(2)
            .spacing([24.0, 4.0])
            .show(ui, |ui| {
                let version = a.driver_version_label();
                if version == a.facts.driver_version {
                    widgets::kv(ui, "Driver version", &version);
                } else {
                    // Vendor release number first; the Windows form is what
                    // Device Manager shows.
                    ui.label(RichText::new("Driver version").color(MUTED));
                    ui.horizontal(|ui| {
                        ui.label(&version);
                        ui.label(
                            RichText::new(format!("Windows {}", a.facts.driver_version))
                                .small()
                                .color(FAINT),
                        );
                    });
                    ui.end_row();
                }
                if a.facts.memory_bytes > 0 {
                    widgets::kv(
                        ui,
                        "Dedicated memory",
                        crate::core::memory::format_bytes(a.facts.memory_bytes),
                    );
                }
                if let (Some(v), Some(d)) = (a.vendor_id, a.device_id) {
                    widgets::kv(ui, "PCI ID", format!("{v:04X}:{d:04X}"));
                }
                ui.label(RichText::new("Instance").color(MUTED));
                // Long IDs are shortened to fit the card; the full ID is on hover,
                // and the Copy button (or a click on the ID) copies all of it.
                ui.horizontal(|ui| {
                    let copy_id = ui.scope_id().with("copied");
                    let copied_at: Option<f64> = ui.data(|d| d.get_temp(copy_id));
                    let now = ui.input(|i| i.time);
                    let recently = copied_at.is_some_and(|t| now - t < 1.5);
                    if recently {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(300));
                    }
                    let button = ui
                        .add(
                            egui::Button::new(
                                RichText::new(if recently { "Copied" } else { "Copy" }).small(),
                            )
                            .frame_when_inactive(false),
                        )
                        .on_hover_text("Copy the full instance ID");
                    let id = ui
                        .add(
                            egui::Label::new(
                                RichText::new(&a.facts.instance_id).small().color(FAINT),
                            )
                            .truncate()
                            .sense(egui::Sense::click()),
                        )
                        .on_hover_text(format!("{}\n\nClick to copy", a.facts.instance_id));
                    if button.clicked() || id.clicked() {
                        ui.ctx().copy_text(a.facts.instance_id.clone());
                        ui.data_mut(|d| d.insert_temp(copy_id, now));
                    }
                });
                ui.end_row();
            });
    });
}

fn vendor_color(v: Vendor) -> egui::Color32 {
    match v {
        Vendor::Amd => egui::Color32::from_rgb(0xed, 0x5a, 0x55),
        Vendor::Nvidia => egui::Color32::from_rgb(0x8b, 0xc3, 0x4a),
        Vendor::Intel => egui::Color32::from_rgb(0x5a, 0xa9, 0xe6),
        _ => MUTED,
    }
}
