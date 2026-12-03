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

pub fn header(app: &mut App, ui: &mut egui::Ui) {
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
            crate::sys::shell::save_file_dialog(&format!("{name}.pow"), "Power plan", "pow")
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
            ui.add_space(12.0);
            widgets::text_box(
                ui,
                egui::TextEdit::singleline(&mut app.power.filter)
                    .hint_text("Search settings")
                    .desired_width(220.0),
            );
        });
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
        let mut groups: Vec<&str> = Vec::new();
        for s in &scheme.settings {
            if !groups.contains(&s.subgroup_name.as_str()) {
                groups.push(&s.subgroup_name);
            }
        }
        for (gi, g) in groups.into_iter().enumerate() {
            let items: Vec<(usize, &power::Setting)> = scheme
                .settings
                .iter()
                .enumerate()
                .filter(|(_, s)| s.subgroup_name == g)
                .filter(|(_, s)| {
                    filter.is_empty()
                        || s.name.to_lowercase().contains(&filter)
                        || s.description.to_lowercase().contains(&filter)
                        || s.guid.to_string().contains(&filter)
                })
                .collect();
            if items.is_empty() {
                continue;
            }
            widgets::card(ui, |ui| {
                let title = RichText::new(format!("{g}  ({})", items.len())).family(semibold());
                widgets::expander(ui, ("pg", g), title, gi == 0 || !filter.is_empty(), |ui| {
                    // The value editors narrow first, down to a minimum, so the table
                    // fits narrow windows; the name column gets whatever they leave,
                    // so names aren't truncated to a few letters.
                    let fixed = 2.0 * COL_SPACING + 8.0;
                    let editor_w = ((ui.available_width() - NAME_MIN_WIDTH - fixed) / 2.0)
                        .clamp(EDITOR_MIN_WIDTH, EDITOR_MAX_WIDTH);
                    let name_w = (ui.available_width() - 2.0 * editor_w - fixed)
                        .clamp(NAME_MIN_WIDTH, 420.0);
                    let mut hover = widgets::TableHover::new(ui, ("pgrid", g));
                    let grid = egui::Grid::new(("pgrid", g))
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
                                let name = if s.name.is_empty() {
                                    s.guid.to_string()
                                } else {
                                    s.name.clone()
                                };
                                ui.scope(|ui| {
                                    ui.set_width(name_w);
                                    ui.add(egui::Label::new(name).truncate())
                                })
                                .inner
                                .on_hover_text(format!("{}\n\n{}", s.description, s.guid));
                                for ac in [true, false] {
                                    let cur = if ac { s.ac } else { s.dc };
                                    if let Some(v) =
                                        value_editor(ui, (i, ac), &s.kind, cur, editor_w)
                                    {
                                        write = Some((i, ac, v));
                                    }
                                }
                                ui.end_row();
                            }
                        });
                    hover.finish(ui, grid.response.rect);
                });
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
const NAME_MIN_WIDTH: f32 = 140.0;
const COL_SPACING: f32 = 16.0;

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
