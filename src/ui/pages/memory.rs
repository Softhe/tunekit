use super::{App, ToastKind};
use crate::core::memory::{MemoryCommand, MemoryLists, format_bytes};
use crate::sys::memory::{self, Hotkey};
use crate::ui::theme::*;
use crate::ui::{HotkeyBinding, widgets};
use egui::{Color32, RichText};
use std::time::{Duration, Instant};

const MOD_ALT: u32 = 0x1;
const MOD_CONTROL: u32 = 0x2;
const MOD_SHIFT: u32 = 0x4;

#[derive(Default)]
pub struct State {
    lists: Option<Result<MemoryLists, String>>,
    fetched: Option<Instant>,
    capturing: bool,
    hotkey: Option<Hotkey>,
}

impl State {
    pub fn refresh_now(&mut self) {
        self.fetched = None;
    }
}

const C_USED: Color32 = Color32::from_rgb(0x5a, 0x8d, 0xee);
const C_MODIFIED: Color32 = Color32::from_rgb(0xe0, 0x8e, 0x45);
const C_STANDBY: Color32 = Color32::from_rgb(0x3e, 0xc9, 0xb6);
const C_FREE: Color32 = Color32::from_rgb(0x4a, 0x52, 0x5e);

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if app
        .memory
        .fetched
        .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
    {
        app.memory.lists = Some(memory::lists().map_err(|e| e.to_string()));
        app.memory.fetched = Some(Instant::now());
    }
    ui.ctx().request_repaint_after(Duration::from_secs(2));

    widgets::section(
        ui,
        "Physical memory",
        "Refreshes every two seconds.",
        |ui| match &app.memory.lists {
            Some(Ok(m)) => {
                let used = m.in_use() as f32;
                widgets::stacked_bar(
                    ui,
                    &[
                        (used, C_USED),
                        (m.modified as f32, C_MODIFIED),
                        (m.standby() as f32, C_STANDBY),
                        (m.free_total() as f32, C_FREE),
                    ],
                    16.0,
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    widgets::legend(ui, C_USED, "In use", &format_bytes(m.in_use()));
                    ui.add_space(12.0);
                    widgets::legend(ui, C_MODIFIED, "Modified", &format_bytes(m.modified));
                    ui.add_space(12.0);
                    widgets::legend(ui, C_STANDBY, "Standby (cache)", &format_bytes(m.standby()));
                    ui.add_space(12.0);
                    widgets::legend(ui, C_FREE, "Free", &format_bytes(m.free_total()));
                    ui.add_space(12.0);
                    ui.label(RichText::new(format!("of {}", format_bytes(m.total))).color(FAINT));
                });
                ui.add_space(6.0);
                // Priority 0 only: that is what "Purge low-priority standby list" frees.
                ui.label(
                    RichText::new(format!(
                        "Low-priority standby (priority 0): {}",
                        format_bytes(m.standby_by_priority[0])
                    ))
                    .small()
                    .color(FAINT),
                );
                // One line that never wraps, so the buttons below don't move between
                // refreshes as the numbers change length.
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Standby by priority 0–7: {}",
                            m.standby_by_priority
                                .iter()
                                .map(|b| format_bytes(*b))
                                .collect::<Vec<_>>()
                                .join(" / ")
                        ))
                        .small()
                        .color(FAINT),
                    )
                    .truncate(),
                );
            }
            Some(Err(e)) => widgets::error_box(ui, &format!("Could not read memory lists: {e}")),
            None => {
                ui.spinner();
            }
        },
    );

    widgets::section(
        ui,
        "Release memory",
        "Windows keeps recently used file data in the standby list. Purging it helps games that hitch when \
         that cache isn't released fast enough. It's safe; the cache rebuilds as files are read again.",
        |ui| {
            let mut first = true;
            for cmd in MemoryCommand::ALL {
                if !first {
                    widgets::separator(ui);
                }
                first = false;
                let clicked = widgets::row(ui, cmd.label(), cmd.summary(), &[], |ui| {
                    ui.button("Run").clicked()
                });
                if clicked {
                    run(app, cmd);
                }
            }
        },
    );

    hotkey_section(app, ui);
}

fn run(app: &mut App, cmd: MemoryCommand) {
    let before = app
        .memory
        .lists
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .map(MemoryLists::free_total);
    match memory::run(cmd) {
        Ok(()) => {
            let after = memory::lists().ok();
            let gained = match (before, after.map(|m| m.free_total())) {
                (Some(b), Some(a)) if a > b => format!(" — freed {}", format_bytes(a - b)),
                _ => String::new(),
            };
            app.toast(ToastKind::Success, format!("{} done{gained}", cmd.label()));
            app.memory.refresh_now();
        }
        Err(e) => app.toast(ToastKind::Error, format!("{}: {e}", cmd.label())),
    }
}

fn hotkey_section(app: &mut App, ui: &mut egui::Ui) {
    widgets::section(
        ui,
        "Hotkey",
        "Purge the standby list from anywhere, e.g. while a game is running. TuneKit must stay open \
         (minimized is fine).",
        |ui| {
            let binding = app.settings.hotkey.clone();
            let mut enabled = app.settings.hotkey_enabled;
            let changed = widgets::row(
                ui,
                "Purge standby list on hotkey",
                binding
                    .as_ref()
                    .map_or("No key bound yet.", |b| b.label.as_str()),
                &[],
                |ui| widgets::toggle(ui, &mut enabled, binding.is_some()).changed(),
            );
            if changed {
                app.settings.hotkey_enabled = enabled;
                app.restore_hotkey(ui.ctx());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if app.memory.capturing {
                    widgets::pill(ui, "Press a key combination…  (Esc cancels)", ACCENT);
                    capture(app, ui);
                } else if ui
                    .button(if binding.is_some() {
                        "Change key…"
                    } else {
                        "Bind key…"
                    })
                    .clicked()
                {
                    // Release the current hotkey so it can be pressed while capturing.
                    app.memory.hotkey = None;
                    app.memory.capturing = true;
                }
                if binding.is_some() && !app.memory.capturing && ui.button("Clear").clicked() {
                    app.settings.hotkey = None;
                    app.settings.hotkey_enabled = false;
                    app.memory.hotkey = None;
                }
            });
        },
    );
}

fn capture(app: &mut App, ui: &mut egui::Ui) {
    let events = ui.input(|i| i.events.clone());
    for e in events {
        let egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = e
        else {
            continue;
        };
        if key == egui::Key::Escape {
            app.memory.capturing = false;
            app.restore_hotkey(ui.ctx());
            return;
        }
        let Some(vk) = vk_code(key) else { continue };
        let mut mods = 0;
        let mut label = String::new();
        if modifiers.ctrl {
            mods |= MOD_CONTROL;
            label.push_str("Ctrl+");
        }
        if modifiers.alt {
            mods |= MOD_ALT;
            label.push_str("Alt+");
        }
        if modifiers.shift {
            mods |= MOD_SHIFT;
            label.push_str("Shift+");
        }
        label.push_str(key.name());
        app.settings.hotkey = Some(HotkeyBinding {
            modifiers: mods,
            vk,
            label,
        });
        app.settings.hotkey_enabled = true;
        app.memory.capturing = false;
        app.restore_hotkey(ui.ctx());
        return;
    }
}

/// Virtual-key code for keys that make sensible global hotkeys.
fn vk_code(key: egui::Key) -> Option<u32> {
    let name = key.name();
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x6F + n);
        }
    }
    Some(match key {
        egui::Key::Insert => 0x2D,
        egui::Key::Delete => 0x2E,
        egui::Key::Home => 0x24,
        egui::Key::End => 0x23,
        egui::Key::PageUp => 0x21,
        egui::Key::PageDown => 0x22,
        _ => return None,
    })
}

impl App {
    /// (Re)registers the configured hotkey, or releases it if disabled.
    pub fn restore_hotkey(&mut self, ctx: &egui::Context) {
        self.memory.hotkey = None;
        let Some(b) = self
            .settings
            .hotkey
            .clone()
            .filter(|_| self.settings.hotkey_enabled)
        else {
            return;
        };
        let tx = self.events_sender();
        let ctx2 = ctx.clone();
        let on_press = move || {
            let msg = match memory::run(MemoryCommand::PurgeStandbyList) {
                Ok(()) => (
                    ToastKind::Success,
                    "Standby list purged (hotkey)".to_string(),
                ),
                Err(e) => (ToastKind::Error, format!("Hotkey purge failed: {e}")),
            };
            let _ = tx.send(msg);
            ctx2.request_repaint();
        };
        match Hotkey::register(b.modifiers, b.vk, on_press) {
            Ok(h) => self.memory.hotkey = Some(h),
            Err(e) => {
                self.settings.hotkey_enabled = false;
                self.toast(ToastKind::Error, format!("{}: {e}", b.label));
            }
        }
    }
}
