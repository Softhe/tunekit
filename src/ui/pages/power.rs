use super::{App, Loaded, ToastKind, with_data};
use crate::sys::power::{self, Guid, Kind, PowerState};
use crate::ui::theme::*;
use crate::ui::widgets;
use egui::RichText;

#[derive(Default)]
pub struct State {
    pub data: Loaded<PowerState>,
    scheme: Option<Guid>,
    filter: String,
}

pub fn header(app: &mut App, ui: &mut egui::Ui, frame: &eframe::Frame) {
    let Some(state) = app.power.data.ready() else {
        return;
    };
    let Some(scheme) = app
        .power
        .scheme
        .and_then(|g| state.schemes.iter().find(|s| s.guid == g))
    else {
        return;
    };
    let (guid, name) = (scheme.guid, scheme.name.clone());
    if widgets::command_button(
        ui,
        glyph::SAVE,
        "Export .pow",
        true,
        "Save this power plan as a .pow file",
    )
    .clicked()
        && let Some(path) =
            crate::sys::shell::save_file_dialog(frame, &format!("{name}.pow"), "Power plan", "pow")
    {
        app.background(ui.ctx(), move || {
            crate::sys::shell::export_power_scheme(&guid.to_string(), &path)
                .map(|_| format!("Exported to {}", path.display()))
        });
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(ui, "power settings", &mut app.power.data, power::load) {
        return;
    }
    let st = app.power.data.ready().expect("ready");
    if app
        .power
        .scheme
        .is_none_or(|g| !st.schemes.iter().any(|s| s.guid == g))
    {
        app.power.scheme = Some(st.active);
    }
    let active = st.active;
    let selected = app.power.scheme.expect("set above");
    let scheme_names: Vec<(Guid, String)> = st
        .schemes
        .iter()
        .map(|s| (s.guid, s.name.clone()))
        .collect();
    let unreadable: Vec<String> = st
        .schemes
        .iter()
        .find(|s| s.guid == selected)
        .map(|s| s.unreadable.clone())
        .unwrap_or_default();

    widgets::card(ui, |ui| {
        // In a narrow window search gets its own line rather than squeezing in
        // beside the plan picker.
        let search_inline = ui.available_width() >= 640.0;
        let search = |ui: &mut egui::Ui, filter: &mut String, width: f32| {
            widgets::text_box(
                ui,
                egui::TextEdit::singleline(filter)
                    .hint_text("Search settings")
                    .desired_width(width),
            );
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Plan").color(MUTED));
            let current_name = scheme_names
                .iter()
                .find(|s| s.0 == selected)
                .map_or("", |s| s.1.as_str());
            egui::ComboBox::from_id_salt("scheme")
                .icon(widgets::chevron)
                .width(260.0)
                .selected_text(current_name)
                .show_ui(ui, |ui| {
                    for (g, n) in &scheme_names {
                        let label = if *g == active {
                            format!("{n}  (active)")
                        } else {
                            n.clone()
                        };
                        ui.selectable_value(&mut app.power.scheme, Some(*g), label);
                    }
                });
            if selected == active {
                widgets::pill(ui, "Active plan", OK);
            } else if widgets::primary_button(ui, "Make active").clicked()
                && app.report("Activate plan", power::set_active(selected))
            {
                if let Some(s) = app.power.data.ready_mut() {
                    s.active = selected;
                }
                app.toast(ToastKind::Success, "Power plan activated");
            }
            if search_inline {
                ui.add_space(12.0);
                search(ui, &mut app.power.filter, 220.0);
            }
        });
        if !search_inline {
            ui.add_space(6.0);
            search(ui, &mut app.power.filter, ui.available_width().min(360.0));
            ui.add_space(2.0);
        }
        ui.label(
            RichText::new(format!(
                "GUID {selected}  ·  changes to the active plan apply immediately"
            ))
            .small()
            .color(FAINT),
        );
        if !unreadable.is_empty() {
            ui.label(
                RichText::new(
                    "Some settings of this plan couldn't be read and aren't shown (hover for details)",
                )
                .small()
                .color(WARN),
            )
            .on_hover_text(unreadable.join("\n"));
        }
    });
    ui.add_space(12.0);

    let filter = app.power.filter.trim().to_lowercase();
    let mut write: Option<(usize, bool, u32)> = None;
    {
        let st = app.power.data.ready().expect("ready");
        let Some(scheme) = st.schemes.iter().find(|s| s.guid == selected) else {
            return;
        };
        // One pass: subgroups in first-seen order, each with its matching settings.
        let mut groups: Vec<(&str, Vec<(usize, &power::Setting)>)> = Vec::new();
        for (i, s) in scheme.settings.iter().enumerate() {
            let pos = match groups.iter().position(|(g, _)| *g == s.subgroup_name) {
                Some(p) => p,
                None => {
                    groups.push((&s.subgroup_name, Vec::new()));
                    groups.len() - 1
                }
            };
            let matches = filter.is_empty()
                || s.search_text
                    .get_or_init(|| {
                        format!("{}\n{}\n{}", s.name, s.description, s.guid).to_lowercase()
                    })
                    .contains(&filter);
            if matches {
                groups[pos].1.push((i, s));
            }
        }
        if !filter.is_empty() && groups.iter().all(|(_, items)| items.is_empty()) {
            widgets::card(ui, |ui| {
                ui.label(RichText::new("No settings match the search.").color(MUTED));
            });
        }
        for (gi, (g, items)) in groups.into_iter().enumerate() {
            if items.is_empty() {
                continue;
            }
            widgets::card(ui, |ui| {
                let title = RichText::new(format!("{g}  ({})", items.len())).family(semibold());
                let mut body = |ui: &mut egui::Ui| {
                    if let Some(w) = settings_table(ui, g, &items) {
                        write = Some(w);
                    }
                };
                if filter.is_empty() {
                    widgets::expander(ui, ("pg", g), title, gi == 0, body);
                } else {
                    // While searching every match is shown, whatever groups the
                    // user collapsed earlier.
                    ui.label(title);
                    ui.add_space(6.0);
                    widgets::separator(ui);
                    ui.add_space(4.0);
                    body(ui);
                }
            });
            ui.add_space(10.0);
        }
    }

    if let Some((i, ac, v)) = write {
        let st = app.power.data.ready().expect("ready");
        let scheme = st
            .schemes
            .iter()
            .find(|s| s.guid == selected)
            .expect("selected");
        let setting = scheme.settings[i].clone();
        if app.report(&setting.name, power::write_value(selected, &setting, ac, v)) {
            // The value is stored even if applying it below fails, so show it.
            if let Some(s) = app
                .power
                .data
                .ready_mut()
                .and_then(|st| st.schemes.iter_mut().find(|s| s.guid == selected))
                .and_then(|s| s.settings.get_mut(i))
            {
                if ac {
                    s.ac = v;
                } else {
                    s.dc = v;
                }
            }
            app.report(
                &format!("{}: saved, but applying it now failed", setting.name),
                power::reapply_if_active(selected),
            );
        }
    }
}

const EDITOR_MAX_WIDTH: f32 = 200.0;
const EDITOR_MIN_WIDTH: f32 = 130.0;
const NAME_MIN_WIDTH: f32 = 170.0;
const COL_SPACING: f32 = 16.0;

/// One subgroup's settings. Names wrap rather than being cut short, since
/// many differ only at the end ("… on battery", "… timeout"). When the two
/// value editors and a readable name don't fit side by side, each setting
/// stacks its editors under its name. Returns a value to write.
fn settings_table(
    ui: &mut egui::Ui,
    group: &str,
    items: &[(usize, &power::Setting)],
) -> Option<(usize, bool, u32)> {
    let mut write = None;
    let fixed = 2.0 * COL_SPACING + 8.0;
    let width = ui.available_width();
    let label = |s: &power::Setting| {
        if s.name.is_empty() {
            s.guid.to_string()
        } else {
            s.name.clone()
        }
    };
    let hover_text = |s: &power::Setting| format!("{}\n\n{}", s.description, s.guid);

    if width < NAME_MIN_WIDTH + 2.0 * EDITOR_MIN_WIDTH + fixed {
        for (n, (i, s)) in items.iter().enumerate() {
            if n > 0 {
                ui.add_space(6.0);
                widgets::separator(ui);
            }
            ui.add_space(6.0);
            ui.add(egui::Label::new(label(s)).wrap())
                .on_hover_text(hover_text(s));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for ac in [true, false] {
                    ui.label(
                        RichText::new(if ac { "Plugged in" } else { "On battery" })
                            .small()
                            .color(FAINT),
                    );
                    let cur = if ac { s.ac } else { s.dc };
                    if let Some(v) = value_editor(ui, (*i, ac), &s.kind, cur, EDITOR_MIN_WIDTH) {
                        write = Some((*i, ac, v));
                    }
                    ui.add_space(8.0);
                }
            });
        }
        return write;
    }

    // The value editors narrow first, down to a minimum; the name column gets
    // whatever they leave.
    let editor_w =
        ((width - NAME_MIN_WIDTH - fixed) / 2.0).clamp(EDITOR_MIN_WIDTH, EDITOR_MAX_WIDTH);
    let name_w = (width - 2.0 * editor_w - fixed).clamp(NAME_MIN_WIDTH, 420.0);
    let mut hover = widgets::TableHover::new(ui, ("pgrid", group));
    let grid = egui::Grid::new(("pgrid", group))
        .num_columns(3)
        .with_row_color(hover.row_color())
        .spacing([COL_SPACING, 8.0])
        .show(ui, |ui| {
            hover.row(ui);
            ui.label(RichText::new("Setting").small().color(FAINT));
            ui.label(RichText::new("Plugged in").small().color(FAINT));
            ui.label(RichText::new("On battery").small().color(FAINT));
            ui.end_row();
            for (i, s) in items {
                hover.row(ui);
                ui.scope(|ui| {
                    ui.set_width(name_w);
                    ui.add(egui::Label::new(label(s)).wrap())
                })
                .inner
                .on_hover_text(hover_text(s));
                for ac in [true, false] {
                    let cur = if ac { s.ac } else { s.dc };
                    if let Some(v) = value_editor(ui, (*i, ac), &s.kind, cur, editor_w) {
                        write = Some((*i, ac, v));
                    }
                }
                ui.end_row();
            }
        });
    hover.finish(ui, grid.response.rect);
    write
}

fn value_editor(
    ui: &mut egui::Ui,
    id: (usize, bool),
    kind: &Kind,
    current: u32,
    width: f32,
) -> Option<u32> {
    match kind {
        Kind::Options(opts) if !opts.is_empty() => {
            let mut sel = current;
            let text = opts
                .iter()
                .find(|o| o.0 == current)
                .map_or_else(|| format!("Value {current}"), |o| o.1.clone());
            egui::ComboBox::from_id_salt(("pv", id))
                .icon(widgets::chevron)
                .width(width)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for (i, n, d) in opts {
                        ui.selectable_value(&mut sel, *i, n).on_hover_text(d);
                    }
                });
            (sel != current).then_some(sel)
        }
        Kind::Options(_) => {
            ui.label(RichText::new(current.to_string()).color(MUTED));
            None
        }
        Kind::Range {
            min,
            max,
            increment,
            unit,
        } => {
            // Edit in a temporary buffer and commit once the drag or text edit ends,
            // instead of writing the power scheme on every intermediate value.
            let eid = ui.scope_id().with(("pvr", id));
            let mut v: u32 = ui.data(|d| d.get_temp(eid)).unwrap_or(current);
            let r = ui.add(
                egui::DragValue::new(&mut v)
                    .range(*min..=*max)
                    // An out-of-range stored value must not be clamped (and so
                    // written) without the user touching the control.
                    .clamp_existing_to_range(false)
                    .speed(f64::from(*increment).max(1.0) * 0.25)
                    .suffix(if unit.is_empty() {
                        String::new()
                    } else {
                        format!(" {unit}")
                    }),
            );
            if r.dragged() || r.has_focus() {
                ui.data_mut(|d| d.insert_temp(eid, v));
                None
            } else {
                ui.data_mut(|d| d.remove::<u32>(eid));
                (v != current).then_some(v)
            }
        }
    }
}
