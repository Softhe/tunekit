use super::{App, Loaded, ToastKind, with_data};
use crate::core::export::{self, Format};
use crate::sys::policy::{self, CPU_PRIORITIES, IO_PRIORITIES, IfeoEntry, PAGE_PRIORITIES};
use crate::ui::theme::*;
use crate::ui::{Confirm, widgets};
use egui::RichText;

#[derive(Default)]
pub struct State {
    pub data: Loaded<Vec<IfeoEntry>>,
    new_name: String,
}

pub fn export(app: &App, f: Format) -> Option<String> {
    let e = app.ifeo.data.ready()?;
    Some(export::ifeo(
        &e.iter().map(IfeoEntry::export).collect::<Vec<_>>(),
        f,
    ))
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(
        ui,
        "process priorities",
        &mut app.ifeo.data,
        policy::ifeo_entries,
    ) {
        return;
    }

    widgets::section(
        ui,
        "Add a program",
        "Windows applies these priorities every time a process with this file name starts (Image File \
         Execution Options \\ PerfOptions). Takes effect on the next launch.",
        |ui| {
            ui.horizontal(|ui| {
                let r = widgets::text_box(
                    ui,
                    egui::TextEdit::singleline(&mut app.ifeo.new_name)
                        .hint_text("game.exe")
                        .desired_width(260.0),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if widgets::primary_button(ui, "Add").clicked() || enter {
                    add(app);
                }
            });
        },
    );

    let entries = app.ifeo.data.ready().cloned().unwrap_or_default();
    if entries.is_empty() {
        widgets::empty_state(
            ui,
            "No programs configured",
            "Add a program above to set its default priorities.",
        );
        return;
    }
    let mut writes = Vec::new();
    let mut remove = None;
    widgets::card(ui, |ui| {
        let mut hover = widgets::TableHover::new(ui, "ifeo");
        let grid = egui::Grid::new("ifeo")
            .num_columns(5)
            .with_row_color(hover.row_color())
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                hover.row(ui);
                for h in [
                    "Program",
                    "CPU priority",
                    "I/O priority",
                    "Memory priority",
                    "",
                ] {
                    ui.label(RichText::new(h).small().color(FAINT));
                }
                ui.end_row();
                for (i, e) in entries.iter().enumerate() {
                    hover.row(ui);
                    ui.label(RichText::new(&e.image).family(semibold()));
                    for (name, val, opts) in [
                        ("CpuPriorityClass", e.cpu_priority, CPU_PRIORITIES),
                        ("IoPriority", e.io_priority, IO_PRIORITIES),
                        ("PagePriority", e.page_priority, PAGE_PRIORITIES),
                    ] {
                        let mut v = val;
                        if widgets::opt_combo(ui, (name, i), &mut v, opts, 140.0) {
                            writes.push((i, name, v));
                        }
                    }
                    if ui.button(RichText::new("Remove").color(DANGER)).clicked() {
                        remove = Some(e.clone());
                    }
                    ui.end_row();
                }
            });
        hover.finish(ui, grid.response.rect);
    });

    for (i, name, v) in writes {
        let e = entries[i].clone();
        if app.report(&e.image, policy::set_ifeo_value(&e, name, v)) {
            if let Some(e) = app.ifeo.data.ready_mut().and_then(|l| l.get_mut(i)) {
                match name {
                    "CpuPriorityClass" => e.cpu_priority = v,
                    "IoPriority" => e.io_priority = v,
                    _ => e.page_priority = v,
                }
            }
        }
    }
    if let Some(e) = remove {
        app.ask(Confirm {
            title: format!("Remove {}?", e.image),
            body: "Its priority overrides (PerfOptions) are deleted. Other Image File Execution Options for \
                   this program are left untouched."
                .into(),
            confirm: "Remove".into(),
            danger: true,
            action: Box::new(move |app, _| {
                if app.report(&e.image, policy::remove_ifeo(&e.image)) {
                    if let Some(l) = app.ifeo.data.ready_mut() {
                        l.retain(|x| x.image != e.image);
                    }
                }
            }),
        });
    }
}

fn add(app: &mut App) {
    let image = match policy::normalize_image(&app.ifeo.new_name) {
        Ok(n) => n,
        Err(msg) => {
            app.toast(ToastKind::Error, msg);
            return;
        }
    };
    if app
        .ifeo
        .data
        .ready()
        .is_some_and(|l| l.iter().any(|e| e.image.eq_ignore_ascii_case(&image)))
    {
        app.toast(ToastKind::Info, format!("{image} is already listed"));
        return;
    }
    if app.report(&image, policy::add_ifeo(&image)) {
        if let Some(l) = app.ifeo.data.ready_mut() {
            l.push(IfeoEntry {
                image,
                cpu_priority: None,
                io_priority: None,
                page_priority: None,
            });
            l.sort_by_key(|e| e.image.to_lowercase());
        }
        app.ifeo.new_name.clear();
    }
}
