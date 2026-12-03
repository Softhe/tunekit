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

    let rows: Vec<usize> = devices
        .iter()
        .enumerate()
        .filter(|(_, d)| matches(d, scope, filter))
        .map(|(i, _)| i)
        .collect();
    widgets::card(ui, |ui| {
        if rows.is_empty() {
            ui.label(RichText::new("No devices match the filter.").color(MUTED));
        } else {
            table(ui, devices, &rows, &mut app.irq.affinity, &mut writes);
        }
    });

    affinity_dialog(app, ui, &mut writes);

    for (i, w) in writes {
        apply(app, i, w);
    }
}

/// Height of a device row and of the header row.
const ROW_H: f32 = 48.0;
const HEADER_H: f32 = 30.0;
const COL_GAP: f32 = 14.0;
/// The columns right of the device name, which scroll sideways together.
const COLUMNS: [(&str, f32); 5] = [
    ("MSI", 96.0),
    ("Message limit", 140.0),
    ("Priority", 100.0),
    ("Policy", 170.0),
    ("Affinity", 150.0),
];

/// The device table. The device column stays put while the settings columns
/// scroll sideways, so in a narrow window every row still says which device
/// it is. Those columns scroll in two synced areas: the header, whose scroll
/// bar sits right under the column titles where it can be found, and the
/// rows. Rows have a fixed height so the pinned column lines up with them.
fn table(
    ui: &mut egui::Ui,
    devices: &[PciDevice],
    rows: &[usize],
    affinity: &mut Option<usize>,
    writes: &mut Vec<(usize, Write)>,
) {
    let name_w = (ui.available_width() * 0.4).clamp(160.0, 235.0);
    let cols_w = COLUMNS.iter().map(|c| c.1).sum::<f32>() + COL_GAP * (COLUMNS.len() - 1) as f32;
    let row_x = ui.max_rect().x_range();
    let scroll_id = ui.scope_id().with("irq-scroll-x");
    let x: f32 = ui.data(|d| d.get_temp(scroll_id)).unwrap_or(0.0);
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
    let painter = ui.painter().clone();

    // Header: the quiet header fill, "Device", and the scrolling column titles.
    let top = ui.cursor().top();
    let header_rect = egui::Rect::from_x_y_ranges(row_x, top..=top + HEADER_H);
    painter.rect_filled(header_rect, 4.0, egui::Color32::from_white_alpha(5));
    let header_x = ui
        .horizontal_top(|ui| {
            header_cell(ui, "Device", name_w + COL_GAP);
            egui::ScrollArea::horizontal()
                .id_salt("irq-head")
                .horizontal_scroll_offset(x)
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        for (n, (title, w)) in COLUMNS.iter().enumerate() {
                            let gap = if n + 1 < COLUMNS.len() { COL_GAP } else { 0.0 };
                            header_cell(ui, title, w + gap);
                        }
                    });
                })
                .state
                .clamped_offset()
                .x
        })
        .inner;

    // Row highlight under the pointer, across the full width, painted before
    // the rows so it sits beneath their controls.
    let body_top = ui.cursor().top();
    for k in 0..rows.len() {
        let y = body_top + k as f32 * ROW_H;
        let r = egui::Rect::from_x_y_ranges(row_x, y..=y + ROW_H);
        if ui.is_enabled() && ui.rect_contains_pointer(r) {
            painter.rect_filled(r, 4.0, egui::Color32::from_white_alpha(9));
        }
    }

    let body_x = ui
        .horizontal_top(|ui| {
            ui.vertical(|ui| {
                for &i in rows {
                    name_cell(ui, &devices[i], name_w);
                }
            });
            ui.add_space(COL_GAP);
            egui::ScrollArea::horizontal()
                .id_salt("irq-body")
                .horizontal_scroll_offset(x)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    // The area inherits the row layout of its parent; rows stack.
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        for &i in rows {
                            // Every cell gets an exact rect, clipped to it, so a wide
                            // value can't push the rest of its row out of line.
                            let size = egui::vec2(cols_w, ROW_H);
                            let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            let mut left = row.left();
                            for (n, (_, w)) in COLUMNS.iter().enumerate() {
                                let r = egui::Rect::from_x_y_ranges(left..=left + w, row.y_range());
                                left += w + COL_GAP;
                                let mut cell_ui = ui.new_child(
                                    egui::UiBuilder::new()
                                        .id_salt(("irq-cell", i, n))
                                        .max_rect(r)
                                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                );
                                cell_ui.set_clip_rect(r.intersect(ui.clip_rect()));
                                cell_ui.spacing_mut().item_spacing.x = 6.0;
                                cell(&mut cell_ui, n, i, &devices[i], affinity, writes);
                            }
                        }
                    });
                })
                .state
                .clamped_offset()
                .x
        })
        .inner;

    // Whichever area the user scrolled this frame leads; the other follows
    // next frame.
    let next = if (header_x - x).abs() > 0.5 {
        header_x
    } else {
        body_x
    };
    if (next - x).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(scroll_id, next));
        ui.ctx().request_repaint();
    }
}

fn header_cell(ui: &mut egui::Ui, title: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, HEADER_H), egui::Sense::hover());
    ui.painter().text(
        rect.left_center() + egui::vec2(if title == "Device" { 8.0 } else { 0.0 }, 0.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::TextStyle::Small.resolve(ui.style()),
        FAINT,
    );
}

/// The pinned device name and its driver, centred in a fixed-height row.
fn name_cell(ui: &mut egui::Ui, d: &PciDevice, width: f32) {
    let body = ui.text_style_height(&egui::TextStyle::Body);
    let small = ui.text_style_height(&egui::TextStyle::Small);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_H), egui::Sense::hover());
    // Two lines, centred as a block; each is placed in an exact rect so the row
    // keeps its fixed height and lines up with the scrolling columns.
    let text = rect.shrink2(egui::vec2(8.0, 0.0));
    let top = rect.center().y - (body + 2.0 + small) / 2.0;
    let line = |y: f32, h: f32| egui::Rect::from_x_y_ranges(text.x_range(), y..=y + h);
    let mut put = |r: egui::Rect, label: egui::Label| {
        ui.new_child(
            egui::UiBuilder::new()
                .max_rect(r)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        )
        .add(label.truncate())
    };
    put(line(top, body), egui::Label::new(RichText::new(&d.name))).on_hover_text(&d.instance_id);
    let svc = if d.service.is_empty() {
        "no driver"
    } else {
        d.service.as_str()
    };
    put(
        line(top + body + 2.0, small),
        egui::Label::new(
            RichText::new(format!("{svc} · {}", d.interrupt_support_label()))
                .small()
                .color(FAINT),
        ),
    );
}

/// One settings cell: `column` indexes [`COLUMNS`].
fn cell(
    ui: &mut egui::Ui,
    column: usize,
    i: usize,
    d: &PciDevice,
    affinity: &mut Option<usize>,
    writes: &mut Vec<(usize, Write)>,
) {
    match column {
        0 => {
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
            let combo =
                ui.scope(|ui| widgets::opt_combo(ui, ("msi", i), &mut msi, msi_options, 80.0));
            if !d.msi_possible() {
                combo.response.on_hover_text(
                    "This device reports line-based interrupts only, so MSI \
                                 can't be turned on.",
                );
            }
            if combo.inner {
                writes.push((i, Write::Msi(msi)));
            }
        }
        1 => {
            let mut has = d.message_number_limit.is_some();
            let mut v = d.message_number_limit.unwrap_or(1);
            let max = d.message_limit_max();
            if widgets::checkbox_named(ui, &mut has, "", "Override the message count")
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
                let label = ui.label(RichText::new(format!("/ {max}")).small().color(if invalid {
                    WARN
                } else {
                    FAINT
                }));
                if invalid {
                    label.on_hover_text(
                        "The stored limit isn't valid for this device. \
                                         TuneKit leaves it unchanged unless you edit it.",
                    );
                }
            }
        }
        2 => {
            let mut prio = d.device_priority;
            if widgets::opt_combo(ui, ("prio", i), &mut prio, DEVICE_PRIORITIES, 100.0) {
                writes.push((i, Write::Priority(prio)));
            }
        }
        3 => {
            let mut pol = d.device_policy;
            if widgets::opt_combo(ui, ("pol", i), &mut pol, DEVICE_POLICIES, 170.0) {
                writes.push((i, Write::Policy(pol)));
            }
        }
        _ => {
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
                *affinity = Some(i);
            }
        }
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
