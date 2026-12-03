use super::{App, Loaded, ToastKind, with_data};
use crate::core::export::{self, Format};
use crate::sys::irq::{self, DEVICE_POLICIES, DEVICE_PRIORITIES, PciDevice};
use crate::sys::policy::processor_count;
use crate::ui::theme::*;
use crate::ui::widgets;
use egui::RichText;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    MsiCapable,
    Audio,
    Graphics,
}

#[derive(Default)]
pub struct State {
    pub data: Loaded<Vec<PciDevice>>,
    filter: String,
    scope: Scope,
    /// Device index whose affinity mask is being edited.
    affinity: Option<usize>,
}

pub fn export(app: &App, f: Format) -> Option<String> {
    let devs = app.irq.data.ready()?;
    // Checked now rather than at load time: writes since then may have created keys.
    let entries: Vec<_> = devs
        .iter()
        .map(|d| export::IrqExport {
            affinity_missing: irq::missing_key(&d.affinity_path()),
            msi_missing: irq::missing_key(&d.msi_path()),
            ..d.export()
        })
        .collect();
    Some(export::irq(&entries, f))
}

fn matches(d: &PciDevice, scope: Scope, filter: &str) -> bool {
    let scope_ok = match scope {
        Scope::All => true,
        Scope::MsiCapable => d.interrupt_support.is_some_and(|v| v & 0b110 != 0),
        Scope::Audio => d.service.eq_ignore_ascii_case("HDAudBus"),
        Scope::Graphics => {
            let s = d.service.to_ascii_lowercase();
            ["amdkmdag", "nvlddmkm", "igfx", "amdwddmg", "basicdisplay"]
                .iter()
                .any(|n| s.contains(n))
        }
    };
    let f = filter.trim().to_lowercase();
    scope_ok
        && (f.is_empty()
            || d.name.to_lowercase().contains(&f)
            || d.service.to_lowercase().contains(&f)
            || d.hardware_key.to_lowercase().contains(&f))
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(ui, "PCI devices", &mut app.irq.data, irq::devices) {
        return;
    }

    widgets::notice(
        ui,
        "Changes here apply after a restart. Forcing MSI on a device whose driver doesn't support it can \
         prevent Windows from booting; export a .reg backup first. HD Audio controllers (HDAudBus) with MSI \
         on are a common fix for audio-related BSODs and latency.",
    );
    ui.add_space(12.0);

    const SCOPES: [(Scope, &str); 4] = [
        (Scope::All, "All"),
        (Scope::MsiCapable, "MSI capable"),
        (Scope::Graphics, "Graphics"),
        (Scope::Audio, "HD Audio"),
    ];
    // The filter box gives up width first; in a narrow window the scopes move
    // to their own line instead of running off the edge.
    let labels = SCOPES.map(|(_, l)| l);
    let room = ui.available_width() - widgets::selector_bar_width(ui, &labels) - 8.0;
    let filter_width = room.min(280.0);
    let one_line = filter_width >= 180.0;
    let mut filter = |ui: &mut egui::Ui, width: f32| {
        widgets::text_box(
            ui,
            egui::TextEdit::singleline(&mut app.irq.filter)
                .hint_text("Filter by name, service or ID")
                .desired_width(width),
        );
    };
    if one_line {
        ui.horizontal(|ui| {
            filter(ui, filter_width);
            ui.add_space(8.0);
            widgets::selector_bar(ui, &mut app.irq.scope, &SCOPES);
        });
    } else {
        filter(ui, ui.available_width().min(280.0));
        ui.add_space(4.0);
        widgets::selector_bar(ui, &mut app.irq.scope, &SCOPES);
    }
    ui.add_space(8.0);

    let (scope, filter) = (app.irq.scope, app.irq.filter.as_str());
    let mut writes: Vec<(usize, Write)> = Vec::new();
    // Borrowed, not cloned: this runs every frame. Edits are collected in
    // `writes` and applied once the table is drawn.
    let devices = app.irq.data.ready().map_or(&[][..], Vec::as_slice);

    widgets::card(ui, |ui| {
        // A solid bar whenever the table is wider than the card: the right-hand
        // columns are then off screen, and a bar that appears only on hover
        // hides that they exist.
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
        egui::ScrollArea::horizontal().show(ui, |ui| {
            let mut hover = widgets::TableHover::new(ui, "irq");
            let grid = egui::Grid::new("irq_grid")
                .num_columns(6)
                .with_row_color(hover.row_color())
                .spacing([14.0, 10.0])
                .min_col_width(60.0)
                .show(ui, |ui| {
                    hover.row(ui);
                    for h in [
                        "Device",
                        "MSI",
                        "Message limit",
                        "Priority",
                        "Policy",
                        "Affinity",
                    ] {
                        ui.label(RichText::new(h).small().color(FAINT));
                    }
                    ui.end_row();
                    let mut shown = 0;
                    for (i, d) in devices
                        .iter()
                        .enumerate()
                        .filter(|(_, d)| matches(d, scope, filter))
                    {
                        shown += 1;
                        hover.row(ui);
                        ui.vertical(|ui| {
                            ui.set_max_width(235.0);
                            ui.add(egui::Label::new(RichText::new(&d.name)).truncate())
                                .on_hover_text(&d.instance_id);
                            let svc = if d.service.is_empty() {
                                "no driver"
                            } else {
                                d.service.as_str()
                            };
                            ui.label(
                                RichText::new(format!("{svc} · {}", d.interrupt_support_label()))
                                    .small()
                                    .color(FAINT),
                            );
                        });

                        let mut msi = d.msi_supported;
                        // "On" is offered only when the device can do MSI; an
                        // existing "On" stays visible so it can be turned off.
                        let msi_options: &[(u32, &str)] = if d.msi_possible() {
                            &[(1, "On"), (0, "Off")]
                        } else if msi == Some(1) {
                            &[(1, "On (unsupported)"), (0, "Off")]
                        } else {
                            &[(0, "Off")]
                        };
                        let combo = ui.scope(|ui| {
                            widgets::opt_combo(ui, ("msi", i), &mut msi, msi_options, 80.0)
                        });
                        if !d.msi_possible() {
                            combo.response.on_hover_text(
                                "This device reports line-based interrupts only, so MSI \
                                 can't be turned on.",
                            );
                        }
                        if combo.inner {
                            writes.push((i, Write::Msi(msi)));
                        }

                        ui.horizontal(|ui| {
                            let mut has = d.message_number_limit.is_some();
                            let mut v = d.message_number_limit.unwrap_or(1);
                            let max = d.message_limit_max();
                            if widgets::checkbox_named(
                                ui,
                                &mut has,
                                "",
                                "Override the message count",
                            )
                            .on_hover_text("Override the message count")
                            .changed()
                            {
                                writes.push((i, Write::Limit(has.then_some(v.min(max)))));
                            }
                            if d.msi_only() {
                                // MSI (without MSI-X) takes 1, 2, 4, 8 or 16 messages.
                                let before = v;
                                ui.add_enabled_ui(has, |ui| {
                                    egui::ComboBox::from_id_salt(("limit", i))
                                        .icon(widgets::chevron)
                                        .width(48.0)
                                        .selected_text(v.to_string())
                                        .show_ui(ui, |ui| {
                                            for c in (0..5).map(|s| 1u32 << s) {
                                                if c <= max {
                                                    ui.selectable_value(&mut v, c, c.to_string());
                                                }
                                            }
                                        });
                                });
                                if has && v != before {
                                    writes.push((i, Write::Limit(Some(v))));
                                }
                            } else {
                                // Never clamp the stored value while drawing: DragValue
                                // would report that as a change and the limit would be
                                // rewritten just by opening this page.
                                let r = ui.add_enabled(
                                    has,
                                    egui::DragValue::new(&mut v)
                                        .range(1..=max)
                                        .clamp_existing_to_range(false),
                                );
                                if has && r.changed() && d.message_number_limit != Some(v) {
                                    writes.push((i, Write::Limit(Some(v.clamp(1, max)))));
                                }
                            }
                            if d.max_message_limit.is_some() || d.msi_only() {
                                let invalid = d
                                    .message_number_limit
                                    .is_some_and(|v| !d.message_limit_valid(v));
                                let label =
                                    ui.label(
                                        RichText::new(format!("/ {max}"))
                                            .small()
                                            .color(if invalid { WARN } else { FAINT }),
                                    );
                                if invalid {
                                    label.on_hover_text(
                                        "The stored limit isn't valid for this device. \
                                         TuneKit leaves it unchanged unless you edit it.",
                                    );
                                }
                            }
                        });

                        let mut prio = d.device_priority;
                        if widgets::opt_combo(ui, ("prio", i), &mut prio, DEVICE_PRIORITIES, 100.0)
                        {
                            writes.push((i, Write::Priority(prio)));
                        }
                        let mut pol = d.device_policy;
                        if widgets::opt_combo(ui, ("pol", i), &mut pol, DEVICE_POLICIES, 170.0) {
                            writes.push((i, Write::Policy(pol)));
                        }
                        let label = match d.assignment_set_override {
                            Some(m) if m != 0 => format!("CPU {}", cpu_list(m)),
                            _ => "Any CPU".into(),
                        };
                        let resp = ui.button(label);
                        let resp = if d.device_policy == Some(4) {
                            resp
                        } else {
                            resp.on_hover_text("Only used when Policy is \"Specified processors\"")
                        };
                        if resp.clicked() {
                            app.irq.affinity = Some(i);
                        }
                        ui.end_row();
                    }
                    if shown == 0 {
                        ui.label(RichText::new("No devices match the filter.").color(MUTED));
                        ui.end_row();
                    }
                });
            hover.finish(ui, grid.response.rect);
        });
    });

    affinity_dialog(app, ui, &mut writes);

    for (i, w) in writes {
        apply(app, i, w);
    }
}

enum Write {
    Msi(Option<u32>),
    Limit(Option<u32>),
    Priority(Option<u32>),
    Policy(Option<u32>),
    Mask(Option<u64>),
}

fn apply(app: &mut App, i: usize, w: Write) {
    let Some(d) = app.irq.data.ready().and_then(|v| v.get(i)).cloned() else {
        return;
    };
    // The page only offers valid values; this guards every write regardless.
    let check = match &w {
        Write::Msi(v) => d.check_msi_write(*v),
        Write::Limit(v) => d.check_limit_write(*v),
        _ => Ok(()),
    };
    if let Err(e) = check {
        app.toast(ToastKind::Error, format!("{}: {e}", d.name));
        return;
    }
    let r = match &w {
        Write::Msi(v) => irq::set_optional_dword(&d.msi_path(), "MSISupported", *v),
        Write::Limit(v) => irq::set_optional_dword(&d.msi_path(), "MessageNumberLimit", *v),
        Write::Priority(v) => irq::set_optional_dword(&d.affinity_path(), "DevicePriority", *v),
        Write::Policy(v) => irq::set_optional_dword(&d.affinity_path(), "DevicePolicy", *v),
        Write::Mask(m) => irq::set_mask(&d.affinity_path(), "AssignmentSetOverride", *m),
    };
    if !app.report(&d.name, r) {
        return;
    }
    if let Some(d) = app.irq.data.ready_mut().and_then(|v| v.get_mut(i)) {
        match w {
            Write::Msi(v) => d.msi_supported = v,
            Write::Limit(v) => d.message_number_limit = v,
            Write::Priority(v) => d.device_priority = v,
            Write::Policy(v) => d.device_policy = v,
            Write::Mask(m) => d.assignment_set_override = m.filter(|m| *m != 0),
        }
    }
    app.needs_reboot("Interrupt settings");
}

pub fn cpu_list(mask: u64) -> String {
    let cpus: Vec<String> = (0..64)
        .filter(|b| mask & (1 << b) != 0)
        .map(|b| b.to_string())
        .collect();
    if cpus.len() > 6 {
        format!("{} CPUs", cpus.len())
    } else {
        cpus.join(", ")
    }
}

/// Grid of CPU chips editing a bitmask. Returns true if changed.
pub fn cpu_chips(ui: &mut egui::Ui, mask: &mut u64, cpus: u32) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for c in 0..cpus {
            let bit = 1u64 << c;
            let on = *mask & bit != 0;
            if widgets::chip(ui, on, &c.to_string()).clicked() {
                *mask ^= bit;
                changed = true;
            }
        }
    });
    changed
}

fn affinity_dialog(app: &mut App, ui: &mut egui::Ui, writes: &mut Vec<(usize, Write)>) {
    let Some(i) = app.irq.affinity else { return };
    let Some(d) = app.irq.data.ready().and_then(|v| v.get(i)).cloned() else {
        app.irq.affinity = None;
        return;
    };
    let cpus = processor_count();
    let mut mask = d.assignment_set_override.unwrap_or(0);
    let mut close = false;
    egui::Modal::new(egui::Id::unique("affinity")).show(ui.ctx(), |ui| {
        ui.set_width(460.0);
        ui.label(
            RichText::new("Interrupt affinity")
                .size(18.0)
                .family(semibold()),
        );
        ui.label(RichText::new(&d.name).color(MUTED));
        ui.add_space(8.0);
        if d.device_policy != Some(4) {
            widgets::notice(
                ui,
                "This mask is only used when Policy is set to \"Specified processors\".",
            );
            ui.add_space(8.0);
        }
        if cpu_chips(ui, &mut mask, cpus) {
            writes.push((i, Write::Mask(Some(mask))));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("All").clicked() {
                let all = if cpus >= 64 {
                    u64::MAX
                } else {
                    (1u64 << cpus) - 1
                };
                writes.push((i, Write::Mask(Some(all))));
            }
            if ui.button("None").clicked() {
                writes.push((i, Write::Mask(None)));
            }
            ui.add_space(ui.available_width() - 70.0);
            if widgets::primary_button(ui, "Done").clicked() {
                close = true;
            }
        });
    });
    if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.irq.affinity = None;
    }
}
