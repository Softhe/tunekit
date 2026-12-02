use super::{App, Loaded, with_data};
use crate::core::tweaks::{self, Category, TOGGLES};
use crate::sys;
use crate::ui::theme::*;
use crate::ui::widgets;

pub struct Data {
    /// Aligned with [`TOGGLES`]; `None` if unreadable.
    pub toggles: Vec<Option<bool>>,
    /// The stored `TdrLevel` (`None`: not set), or why it couldn't be read.
    pub tdr_level: Result<Option<u32>, String>,
    pub platform: tweaks::Platform,
}

#[derive(Default)]
pub struct State {
    pub data: Loaded<Data>,
}

pub fn load() -> std::io::Result<Data> {
    Ok(Data {
        toggles: TOGGLES.iter().map(|t| sys::toggle_state(t).ok()).collect(),
        tdr_level: sys::tdr_level().map_err(|e| e.to_string()),
        platform: sys::platform(),
    })
}

const GROUPS: &[(Category, &str, &str)] = &[
    (
        Category::Desktop,
        "Desktop compositor",
        "Multi-plane overlays let the GPU scan out windows directly. On many recent GPUs they cause flicker, alt-tab stutter and driver hangs.",
    ),
    (
        Category::Driver,
        "Driver behaviour",
        "Scheduling and timeout detection settings for the graphics kernel.",
    ),
    (
        Category::Gaming,
        "Games",
        "Per-user fullscreen and windowed-game behaviour. Takes effect the next time a game starts.",
    ),
];

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(ui, "graphics settings", &mut app.graphics.data, load) {
        return;
    }
    for (cat, title, caption) in GROUPS {
        widgets::section(ui, title, caption, |ui| {
            let mut first = true;
            for (i, t) in TOGGLES
                .iter()
                .enumerate()
                .filter(|(_, t)| t.category == *cat)
            {
                if !first {
                    widgets::separator(ui);
                }
                first = false;
                toggle_row(app, ui, i, t);
            }
            if *cat == Category::Driver {
                widgets::separator(ui);
                tdr_level_row(app, ui);
            }
        });
    }
}

fn toggle_row(app: &mut App, ui: &mut egui::Ui, i: usize, t: &'static tweaks::Toggle) {
    let state = app.graphics.data.ready().and_then(|d| d.toggles[i]);
    let unsupported = app
        .graphics
        .data
        .ready()
        .and_then(|d| t.unsupported(&d.platform));
    let disable_overlays_on = app
        .graphics
        .data
        .ready()
        .and_then(|d| {
            d.toggles[TOGGLES
                .iter()
                .position(|x| x.id == "disable_overlays")
                .unwrap_or(0)]
        })
        .unwrap_or(false);
    // A per-user setting changes the account TuneKit runs as, which may not be
    // the signed-in user.
    let other_account = app
        .other_account
        .as_ref()
        .filter(|_| t.root == tweaks::Root::CurrentUser)
        .map(|a| format!("applies to {}, not {}", a.running_as, a.signed_in));
    let mut badges: Vec<(&str, egui::Color32)> = Vec::new();
    if let Some(text) = &other_account {
        badges.push((text.as_str(), WARN));
    }
    if t.needs_reboot {
        badges.push(("restart", MUTED));
    }
    if state.is_none() {
        badges.push(("unreadable", DANGER));
    }
    if let Some(why) = &unsupported {
        badges.push((why.as_str(), WARN));
    }
    if disable_overlays_on && matches!(t.id, "mpo" | "overlay_min_fps") {
        badges.push(("redundant", WARN));
    }
    let mut on = state.unwrap_or(false);
    // An unsupported tweak can't be turned on, but one that is already applied
    // (from another Windows version, or by hand) can still be turned off.
    let enabled = state.is_some() && (unsupported.is_none() || on);
    let changed = widgets::row(ui, t.title, t.summary, &badges, |ui| {
        widgets::help(ui, t.wiki);
        let resp = widgets::toggle(ui, &mut on, enabled, t.title);
        match &unsupported {
            Some(why) if enabled => resp.on_hover_text(format!(
                "{why}. This setting has no effect on this system; turning it off removes it."
            )),
            Some(why) => {
                resp.on_hover_text(format!("{why}. This setting has no effect on this system."))
            }
            None => resp,
        }
        .changed()
    });
    if changed && app.report(t.title, sys::set_toggle(t, on)) {
        if let Some(d) = app.graphics.data.ready_mut() {
            d.toggles[i] = Some(on);
        }
        if t.needs_reboot {
            app.needs_reboot(t.title);
        }
    }
}

fn tdr_level_row(app: &mut App, ui: &mut egui::Ui) {
    let Some(stored) = app.graphics.data.ready().map(|d| d.tdr_level.clone()) else {
        return;
    };
    let readable = stored.is_ok();
    let stored = stored.unwrap_or(None);
    // `None` for a value TuneKit doesn't list: every entry, including "Windows
    // default", is then a change.
    let current = tweaks::tdr_level_index(stored);
    let mut sel = current;
    let mut badges = vec![("restart", MUTED)];
    if !readable {
        badges.push(("unreadable", DANGER));
    } else if current.is_none() {
        badges.push(("unrecognised value", WARN));
    }
    widgets::row(
        ui,
        "GPU timeout detection level",
        "What Windows does when the GPU stops responding (TdrLevel). Leave on default unless you're diagnosing TDR crashes.",
        &badges,
        |ui| {
            widgets::help(ui, tweaks::TDR_LEVEL_WIKI);
            ui.add_enabled_ui(readable, |ui| {
                egui::ComboBox::from_id_salt("tdr_level")
                    .icon(widgets::chevron)
                    .width(190.0)
                    .selected_text(tweaks::tdr_level_label(stored))
                    .show_ui(ui, |ui| {
                        for (i, (label, _)) in tweaks::TDR_LEVELS.iter().enumerate() {
                            ui.selectable_value(&mut sel, Some(i), *label);
                        }
                    });
            });
        },
    );
    let Some(i) = sel.filter(|_| sel != current) else {
        return;
    };
    let value = tweaks::tdr_level_value(i);
    if app.report("TDR level", sys::set_tdr_level(value)) {
        if let Some(d) = app.graphics.data.ready_mut() {
            d.tdr_level = Ok(value);
        }
        app.needs_reboot("TDR level");
    }
}
