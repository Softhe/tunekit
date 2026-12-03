use super::{App, Loaded, ToastKind, with_data};
use crate::core::dx::DxProfile;
use crate::core::gpu::Vendor;
use crate::core::shader_cache::{Decoded, ShaderCache};
use crate::sys::amd::{self, DxStatus, ShaderCacheStatus, UlpsState};
use crate::ui::theme::*;
use crate::ui::{Confirm, widgets};
use egui::RichText;

pub struct Data {
    ulps: UlpsState,
    shader: Result<Option<ShaderCacheStatus>, String>,
    dx: Option<DxStatus>,
    legacy_radeon: bool,
}

#[derive(Default)]
pub struct State {
    pub data: Loaded<Data>,
}

fn load() -> std::io::Result<Data> {
    Ok(Data {
        ulps: amd::ulps_state(),
        shader: amd::shader_cache_status().map_err(|e| e.to_string()),
        dx: amd::dx_status(),
        legacy_radeon: amd::legacy_radeon_settings_present(),
    })
}

const WIKI_ULPS: &str =
    "https://github.com/Softhe/tunekit/wiki/AMD-driver#ultra-low-power-state-ulps";
const WIKI_SHADER: &str = "https://github.com/Softhe/tunekit/wiki/AMD-driver#shader-cache-mode";
const WIKI_DX: &str = "https://github.com/Softhe/tunekit/wiki/AMD-driver#direct3d-driver-selection";

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(ui, "AMD driver settings", &mut app.amd.data, load) {
        return;
    }
    let rdna4 = app.gpus.ready().is_some_and(|g| g.has_rdna4());

    if app.amd.data.ready().is_some_and(|d| d.legacy_radeon) {
        widgets::notice(
            ui,
            "A leftover RadeonSettings.exe from a pre-Adrenalin driver is installed next to RadeonSoftware.exe. \
             It overwrites driver registry values, including the settings on this page.",
        );
        ui.add_space(6.0);
        if ui.button("Disable legacy RadeonSettings.exe").clicked() {
            app.ask(Confirm {
                title: "Disable legacy RadeonSettings.exe?".into(),
                body:
                    "The old control panel will be closed and renamed to RadeonSettings.exe.bak. \
                       Rename it back to undo."
                        .into(),
                confirm: "Disable".into(),
                danger: false,
                action: Box::new(|app, _| {
                    if app.report(
                        "Legacy RadeonSettings",
                        amd::neutralize_legacy_radeon_settings(),
                    ) {
                        app.toast(
                            ToastKind::Success,
                            "Legacy RadeonSettings.exe renamed to .bak",
                        );
                        app.amd.data.reset();
                    }
                }),
            });
        }
        ui.add_space(12.0);
    }

    widgets::section(ui, "Power", "", |ui| ulps_row(app, ui, rdna4));
    widgets::section(ui, "Shader cache", "", |ui| shader_row(app, ui));
    widgets::section(
        ui,
        "Direct3D driver selection",
        "AMD ships a legacy and a Navi user-mode driver for both DX9 and DX11. Switching can fix crashes or \
         performance in specific games. The graphics adapter restarts to apply, so the screen will go black briefly.",
        |ui| dx_picker(app, ui),
    );
}

fn ulps_row(app: &mut App, ui: &mut egui::Ui, rdna4: bool) {
    let state = app
        .amd
        .data
        .ready()
        .map_or(UlpsState::NotApplicable, |d| d.ulps);
    let applicable = state != UlpsState::NotApplicable;
    let mut on = state == UlpsState::Enabled;
    let mut badges = vec![("restart", MUTED)];
    if !applicable {
        badges.push(("not supported by driver", FAINT));
    }
    let changed = widgets::row(
        ui,
        "Ultra Low Power State (ULPS)",
        "Lets idle AMD GPUs power down. Turning it off can fix black screens, multi-monitor wake problems and \
         driver crashes on older Radeon cards. Never turn it off on RDNA4 (Radeon RX 9000 series, AI PRO R9700).",
        &badges,
        |ui| {
            widgets::help(ui, WIKI_ULPS);
            widgets::toggle(ui, &mut on, applicable, "Ultra Low Power State (ULPS)").changed()
        },
    );
    if !changed {
        return;
    }
    if !on && rdna4 {
        app.toast(
            ToastKind::Error,
            "ULPS stays on: disabling it on RDNA4 GPUs (RX 9000 series, AI PRO R9700) causes instability and crashes.",
        );
        return;
    }
    let result = amd::set_ulps(on).map_err(|e| {
        app.toast(ToastKind::Error, format!("ULPS: {e}"));
        // Some profiles may have changed; show what is stored now.
        app.amd.data.reset();
    });
    if let Ok(n) = result {
        app.toast(
            ToastKind::Success,
            format!(
                "ULPS {} on {n} driver profile(s)",
                if on { "enabled" } else { "disabled" }
            ),
        );
        if let Some(d) = app.amd.data.ready_mut() {
            d.ulps = if on {
                UlpsState::Enabled
            } else {
                UlpsState::Disabled
            };
        }
        app.needs_reboot("ULPS");
    }
}

fn shader_row(app: &mut App, ui: &mut egui::Ui) {
    let Some(d) = app.amd.data.ready() else {
        return;
    };
    let status = match &d.shader {
        Ok(Some(s)) => s.clone(),
        Ok(None) => {
            ui.label(RichText::new("No AMD driver profile with a UMD key was found.").color(MUTED));
            return;
        }
        Err(e) => {
            widgets::error_box(ui, &format!("Could not read the shader cache setting: {e}"));
            return;
        }
    };
    let (current, mut badges) = match &status.current {
        Decoded::Mode(m) => (Some(*m), vec![("restart", MUTED)]),
        Decoded::Default => (
            Some(ShaderCache::AmdOptimized),
            vec![("restart", MUTED), ("driver default", FAINT)],
        ),
        Decoded::Unknown(_) => (None, vec![("restart", MUTED), ("unrecognised value", WARN)]),
    };
    if status.profiles > 1 {
        badges.push(("all profiles", FAINT));
    }
    let mut sel = current;
    widgets::row(
        ui,
        "Shader cache mode",
        "Frame-time spikes after driver updates are often fixed by forcing the cache on, or clearing it by \
         turning it off once.",
        &badges,
        |ui| {
            widgets::help(ui, WIKI_SHADER);
            egui::ComboBox::from_id_salt("shader_cache")
                .icon(widgets::chevron)
                .width(170.0)
                .selected_text(sel.map_or("Unknown", ShaderCache::label))
                .show_ui(ui, |ui| {
                    for m in ShaderCache::ALL {
                        ui.selectable_value(&mut sel, Some(m), m.label());
                    }
                });
        },
    );
    if let Decoded::Unknown(raw) = &status.current {
        ui.label(
            RichText::new(format!("Stored value: {raw}"))
                .small()
                .color(WARN),
        );
    }
    if let Some(m) = sel.filter(|_| sel != current)
        && app.report("Shader cache", amd::set_shader_cache(m))
    {
        if let Some(Ok(Some(s))) = app.amd.data.ready_mut().map(|d| &mut d.shader) {
            s.current = Decoded::Mode(m);
        }
        app.needs_reboot("Shader cache");
    }
}

fn dx_picker(app: &mut App, ui: &mut egui::Ui) {
    let Some(status) = app.amd.data.ready().and_then(|d| d.dx.clone()) else {
        ui.label(
            RichText::new("No compatible AMD Direct3D driver registration was found.").color(MUTED),
        );
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Current:").color(MUTED));
        ui.label(
            RichText::new(
                status
                    .current
                    .map_or("Unrecognised combination", DxProfile::label),
            )
            .family(semibold()),
        );
        widgets::help(ui, WIKI_DX);
    });
    ui.add_space(8.0);
    let mut pick = None;
    ui.columns(2, |cols| {
        for (i, p) in DxProfile::ALL.iter().enumerate() {
            let ui = &mut cols[i % 2];
            let available = status.available[i];
            let current = status.current == Some(*p);
            let stroke = if current { accent() } else { CONTROL_STROKE };
            let resp = egui::Frame::new()
                .fill(if current {
                    accent_dim().gamma_multiply(0.5)
                } else {
                    CONTROL
                })
                .stroke(egui::Stroke::new(1.0, stroke))
                .corner_radius(egui::CornerRadius::same(RADIUS))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(p.label())
                                .family(semibold())
                                .color(if available { TEXT } else { FAINT }),
                        );
                        if current {
                            widgets::pill(ui, "Active", accent());
                        } else if !available {
                            widgets::pill(ui, "Files missing", FAINT);
                        }
                    });
                    ui.label(
                        RichText::new(format!(
                            "DX9: {}  ·  DX11: {}",
                            if p.navi_dx9() {
                                "amdxn (Navi)"
                            } else {
                                "atiumd (legacy)"
                            },
                            if p.navi_dx11() {
                                "amdxx (Navi)"
                            } else {
                                "atidxx (legacy)"
                            }
                        ))
                        .small()
                        .color(MUTED),
                    );
                })
                .response
                .interact(egui::Sense::click());
            if available && !current {
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.clicked() {
                    pick = Some(*p);
                }
            }
            ui.add_space(8.0);
        }
    });
    if let Some(p) = pick {
        app.ask(Confirm {
            title: format!("Switch to {}?", p.label()),
            body: "The AMD graphics adapter will restart to load the new driver. Your screen goes black for a \
                   few seconds; save any unsaved work first."
                .into(),
            confirm: "Switch and restart adapter".into(),
            danger: false,
            action: Box::new(move |app, ctx| apply_dx(app, ctx, p)),
        });
    }
}

fn apply_dx(app: &mut App, ctx: &egui::Context, p: DxProfile) {
    let amd::DxSwitch { changed, error } = amd::set_dx_profile(p);
    app.amd.data.reset();
    // Profiles switched before a failure are complete, so their adapters are
    // still restarted below.
    if let Some(e) = error {
        app.toast(ToastKind::Error, format!("DX switch failed: {e}"));
        if changed.is_empty() {
            return;
        }
    } else if changed.is_empty() {
        app.toast(
            ToastKind::Info,
            "Nothing changed: the selected driver files are missing or already active.",
        );
        return;
    }
    // Restart only the AMD adapters whose class profile was modified.
    let ids: Vec<String> = app
        .gpus
        .ready()
        .map(|g| {
            g.adapters
                .iter()
                .filter(|a| a.vendor == Vendor::Amd)
                .filter(|a| {
                    a.class_profile()
                        .is_some_and(|c| changed.iter().any(|x| x == c))
                })
                .map(|a| a.facts.instance_id.clone())
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        app.toast(
            ToastKind::Info,
            "Driver selection saved. Restart Windows to apply it.",
        );
        app.needs_reboot("DX driver selection");
        return;
    }
    app.background(ctx, move || {
        for id in &ids {
            crate::sys::shell::restart_device(id)?;
        }
        Ok("Driver selection applied; adapter restarted".into())
    });
}
