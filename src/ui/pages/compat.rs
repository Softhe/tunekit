use super::{App, Loaded, ToastKind, with_data};
use crate::core::compat::{GROUPS, Layers};
use crate::core::export::{self, Format};
use crate::core::tweaks::Root;
use crate::sys::policy::{self, CompatEntry};
use crate::ui::theme::*;
use crate::ui::{Confirm, widgets};
use egui::RichText;

#[derive(Default)]
pub struct State {
    pub data: Loaded<Vec<CompatEntry>>,
    all_users: bool,
}

pub fn export(app: &App, f: Format) -> Option<String> {
    let entries = app.compat.data.ready()?;
    let hive = |r: Root| -> Vec<(String, String)> {
        entries
            .iter()
            .filter(|e| e.root == r && e.layers.has_flags())
            .map(|e| (e.program.clone(), e.layers.to_value()))
            .collect()
    };
    Some(export::compat(
        &[
            (Root::LocalMachine.reg_name(), hive(Root::LocalMachine)),
            (Root::CurrentUser.reg_name(), hive(Root::CurrentUser)),
        ],
        f,
    ))
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(
        ui,
        "compatibility settings",
        &mut app.compat.data,
        policy::compat_entries,
    ) {
        return;
    }

    widgets::section(
        ui,
        "Add a program",
        "Pick an executable to configure the same options as its Properties > Compatibility tab.",
        |ui| {
            ui.horizontal(|ui| {
                if widgets::primary_button(ui, "Choose program…").clicked() {
                    if let Some(path) = crate::sys::shell::pick_program_dialog() {
                        add(app, path.to_string_lossy().into_owned());
                    }
                }
                widgets::checkbox(ui, &mut app.compat.all_users, "For all users");
            });
            if let Some(a) = &app.other_account {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Current-user entries belong to {}, not to {} who is signed in. \
                         Tick \"For all users\" to affect {}.",
                        a.running_as, a.signed_in, a.signed_in
                    ))
                    .small()
                    .color(WARN),
                );
            }
        },
    );
    let user_pill = app.other_account.as_ref().map_or_else(
        || "Current user".to_string(),
        |a| format!("User {}", a.running_as),
    );

    let entries = app.compat.data.ready().cloned().unwrap_or_default();
    if entries.is_empty() {
        widgets::empty_state(
            ui,
            "No compatibility settings",
            "No program has compatibility layers set.",
        );
        return;
    }

    let mut write: Option<(usize, Layers)> = None;
    let mut remove = None;
    for (i, e) in entries.iter().enumerate() {
        widgets::card(ui, |ui| {
            let file = e.program.rsplit('\\').next().unwrap_or(&e.program);
            ui.horizontal(|ui| {
                ui.label(RichText::new(file).size(15.5).family(semibold()));
                if e.root == Root::LocalMachine {
                    widgets::pill(ui, "All users", MUTED);
                } else if app.other_account.is_some() {
                    widgets::pill(ui, &user_pill, WARN);
                } else {
                    widgets::pill(ui, &user_pill, MUTED);
                }
                let active = e.layers.selected.iter().flatten().count();
                if active > 0 {
                    widgets::pill(ui, &format!("{active} option(s)"), accent());
                } else if !e.layers.has_flags() {
                    widgets::pill(ui, "Not saved until an option is on", FAINT);
                }
            });
            ui.label(RichText::new(&e.program).small().color(FAINT));
            ui.add_space(4.0);
            widgets::expander(ui, ("compat", i), "Options", false, |ui| {
                let mut layers = e.layers.clone();
                let mut changed = false;
                egui::Grid::new(("cg", i))
                    .num_columns(2)
                    .spacing([20.0, 8.0])
                    .show(ui, |ui| {
                        for (gi, g) in GROUPS.iter().enumerate() {
                            ui.label(g.label);
                            if g.options.len() == 1 {
                                let mut on = layers.selected[gi].is_some();
                                if widgets::toggle(ui, &mut on, true, g.label).changed() {
                                    layers.select(gi, on.then_some(g.options[0].0));
                                    changed = true;
                                }
                            } else {
                                let cur = layers.selected[gi];
                                let text = cur
                                    .and_then(|f| g.options.iter().find(|o| o.0 == f))
                                    .map_or("Off", |o| o.1);
                                let mut sel = cur;
                                egui::ComboBox::from_id_salt(("cc", i, gi))
                                    .icon(widgets::chevron)
                                    .width(200.0)
                                    .selected_text(text)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut sel, None, "Off");
                                        for (flag, label) in g.options {
                                            ui.selectable_value(&mut sel, Some(*flag), *label);
                                        }
                                    });
                                if sel != cur {
                                    layers.select(gi, sel);
                                    changed = true;
                                }
                            }
                            ui.end_row();
                        }
                    });
                if !layers.extra.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "Other flags kept as-is: {}",
                            layers.extra.join(" ")
                        ))
                        .small()
                        .color(FAINT),
                    );
                }
                ui.add_space(6.0);
                if ui
                    .button(RichText::new("Remove entry").color(DANGER))
                    .clicked()
                {
                    remove = Some(e.clone());
                }
                if changed {
                    // The Properties dialog always writes a leading "~".
                    layers.tilde = true;
                    write = Some((i, layers));
                }
            });
        });
        ui.add_space(10.0);
    }

    if let Some((i, layers)) = write {
        let mut e = entries[i].clone();
        e.layers = layers;
        // With every option off there is nothing to store; a lone "~" would be
        // an empty entry. The card stays so options can be turned back on.
        let r = if e.layers.has_flags() {
            policy::write_compat(&e)
        } else {
            policy::delete_compat(&e)
        };
        if app.report(&e.program, r) {
            if let Some(slot) = app.compat.data.ready_mut().and_then(|l| l.get_mut(i)) {
                *slot = e;
            }
        }
    }
    if let Some(e) = remove {
        app.ask(Confirm {
            title: "Remove compatibility settings?".into(),
            body: format!("All compatibility options for {} are cleared.", e.program),
            confirm: "Remove".into(),
            danger: true,
            action: Box::new(move |app, _| {
                if app.report(&e.program, policy::delete_compat(&e)) {
                    if let Some(l) = app.compat.data.ready_mut() {
                        l.retain(|x| !(x.program == e.program && x.root == e.root));
                    }
                }
            }),
        });
    }
}

fn add(app: &mut App, program: String) {
    let root = if app.compat.all_users {
        Root::LocalMachine
    } else {
        Root::CurrentUser
    };
    if app.compat.data.ready().is_some_and(|l| {
        l.iter()
            .any(|e| e.root == root && e.program.eq_ignore_ascii_case(&program))
    }) {
        app.toast(ToastKind::Info, "That program is already listed");
        return;
    }
    // Listed only: nothing is written until an option is turned on, so adding a
    // program and leaving it doesn't store an empty "~" entry.
    let mut layers = Layers::parse("");
    layers.tilde = true;
    if let Some(l) = app.compat.data.ready_mut() {
        l.push(CompatEntry {
            root,
            program,
            layers,
        });
    }
}
