use super::{App, ToastKind};
use crate::core::memory::{MemoryCommand, MemoryLists, format_bytes};
use crate::sys::memory::{self, Hotkey};
use crate::ui::theme::*;
use crate::ui::{HotkeyBinding, widgets};
use egui::{Color32, RichText};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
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
    /// Set while a command runs on its background thread.
    busy: Arc<AtomicBool>,
    was_busy: bool,
}

impl State {
    pub fn refresh_now(&mut self) {
        self.fetched = None;
    }
}

// Bar colours from the app's hue palette; Standby uses the Memory page's own
// purple, and Free is a neutral grey.
const C_USED: Color32 = hue::BLUE;
const C_MODIFIED: Color32 = hue::ORANGE;
const C_STANDBY: Color32 = hue::PURPLE;
const C_FREE: Color32 = Color32::from_rgb(0x4d, 0x4d, 0x4d);

/// Called on every frame the Memory page isn't shown. A key capture left open
/// there would otherwise keep the hotkey unregistered until the page is revisited.
pub fn leave(app: &mut App, ctx: &egui::Context) {
    if app.memory.capturing {
        app.memory.capturing = false;
        app.restore_hotkey(ctx);
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let busy = app.memory.busy.load(Ordering::Acquire);
    if app.memory.was_busy && !busy {
        app.memory.refresh_now();
    }
    app.memory.was_busy = busy;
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
                    ui.add_enabled(!busy, egui::Button::new("Run")).clicked()
                });
                if clicked {
                    run(app, ui.ctx(), cmd);
                }
            }
        },
    );

    hotkey_section(app, ui);
}

/// Runs a command on a background thread: emptying working sets or flushing the
/// modified list can take seconds, which would freeze the window.
fn run(app: &mut App, ctx: &egui::Context, cmd: MemoryCommand) {
    let before = app
        .memory
        .lists
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .map(MemoryLists::free_total);
    let busy = Arc::clone(&app.memory.busy);
    busy.store(true, Ordering::Release);
    app.background(ctx, move || {
        let result = memory::run(cmd).map(|()| {
            let after = memory::lists().ok();
            let gained = match (before, after.map(|m| m.free_total())) {
                (Some(b), Some(a)) if a > b => format!(" — freed {}", format_bytes(a - b)),
                _ => String::new(),
            };
            format!("{} done{gained}", cmd.label())
        });
        busy.store(false, Ordering::Release);
        result.map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", cmd.label())))
    });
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
                |ui| {
                    widgets::toggle(
                        ui,
                        &mut enabled,
                        binding.is_some(),
                        "Purge standby list on hotkey",
                    )
                    .changed()
                },
            );
            if changed {
                app.settings.hotkey_enabled = enabled;
                app.restore_hotkey(ui.ctx());
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if app.memory.capturing {
                    widgets::pill(ui, "Press a key combination…  (Esc cancels)", accent());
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
        if !allowed_hotkey(mods, vk) {
            app.toast(
                ToastKind::Info,
                format!(
                    "{label} alone would stop that key working in other programs. \
                     Hold Ctrl or Alt with it, or use an F key."
                ),
            );
            continue;
        }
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

/// Whether a binding is safe to register globally. A global hotkey takes the key
/// away from every other program, so a letter, digit or editing key needs Ctrl or
/// Alt (Shift alone would still swallow capital letters). F1–F24 may stand alone.
fn allowed_hotkey(modifiers: u32, vk: u32) -> bool {
    const VK_F1: u32 = 0x70;
    const VK_F24: u32 = 0x87;
    modifiers & (MOD_CONTROL | MOD_ALT) != 0 || (VK_F1..=VK_F24).contains(&vk)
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
        // Bindings saved before this check existed may be a bare letter.
        if !allowed_hotkey(b.modifiers, b.vk) {
            self.settings.hotkey_enabled = false;
            self.toast(
                ToastKind::Error,
                format!(
                    "Hotkey {} was turned off: without Ctrl or Alt it would block that key in \
                     other programs. Bind a new key.",
                    b.label
                ),
            );
            return;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_that_would_block_typing_are_refused() {
        let key = |k| vk_code(k).expect("bindable");
        assert!(!allowed_hotkey(0, key(egui::Key::A)));
        assert!(!allowed_hotkey(MOD_SHIFT, key(egui::Key::A)));
        assert!(!allowed_hotkey(0, key(egui::Key::Num5)));
        assert!(!allowed_hotkey(MOD_SHIFT, key(egui::Key::Delete)));
        assert!(allowed_hotkey(MOD_CONTROL, key(egui::Key::A)));
        assert!(allowed_hotkey(MOD_ALT | MOD_SHIFT, key(egui::Key::Home)));
        assert!(allowed_hotkey(0, key(egui::Key::F1)));
        assert!(allowed_hotkey(0, key(egui::Key::F24)));
    }
}
