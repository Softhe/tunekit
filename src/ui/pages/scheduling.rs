use super::irq::cpu_chips;
use super::{App, Loaded, with_data};
use crate::core::export::{self, Format, KERNEL_PATH};
use crate::sys::irq::set_mask;
use crate::sys::policy::{self, KGROUP_PATH, Scheduling, processor_count};
use crate::ui::theme::*;
use crate::ui::widgets;
use egui::RichText;

#[derive(Default)]
pub struct State {
    pub data: Loaded<Scheduling>,
}

pub fn export(app: &App, f: Format) -> Option<String> {
    let s = app.sched.data.ready()?;
    Some(export::scheduling(
        s.reserved_cpu_sets,
        s.small_processor_mask,
        crate::sys::irq::missing_key(KGROUP_PATH).as_deref(),
        f,
    ))
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    if !with_data(
        ui,
        "scheduler settings",
        &mut app.sched.data,
        policy::scheduling,
    ) {
        return;
    }
    let cpus = processor_count();
    let s = *app.sched.data.ready().expect("ready");
    let fields = [
        (
            "Reserved CPU sets",
            "ReservedCpuSets",
            KERNEL_PATH,
            s.reserved_cpu_sets,
            "CPUs selected here are kept free of ordinary threads; only software that explicitly asks for \
             them (or interrupts) runs there. Useful for isolating latency-sensitive work.",
        ),
        (
            "Small processor mask",
            "SmallProcessorMask",
            KGROUP_PATH,
            s.small_processor_mask,
            "Marks CPUs as efficiency (small) cores for the scheduler on hybrid processors.",
        ),
    ];
    for (title, name, path, value, caption) in fields {
        let mut write = None;
        widgets::section(ui, title, caption, |ui| {
            let mut mask = value.unwrap_or(0);
            if cpu_chips(ui, &mut mask, cpus) {
                write = Some(mask);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("All").clicked() {
                    write = Some(if cpus >= 64 {
                        u64::MAX
                    } else {
                        (1u64 << cpus) - 1
                    });
                }
                if ui.button("None (default)").clicked() {
                    write = Some(0);
                }
                ui.label(
                    RichText::new(match value {
                        Some(m) if m != 0 => format!(
                            "{} of {cpus} CPUs selected · restart required",
                            m.count_ones()
                        ),
                        _ => "Not set (Windows default)".into(),
                    })
                    .color(FAINT),
                );
            });
        });
        if let Some(m) = write {
            let r = if name == "SmallProcessorMask" {
                policy::set_small_processor_mask(Some(m))
            } else {
                set_mask(path, name, Some(m))
            };
            if app.report(title, r) {
                if let Some(d) = app.sched.data.ready_mut() {
                    let v = (m != 0).then_some(m);
                    if name == "ReservedCpuSets" {
                        d.reserved_cpu_sets = v;
                    } else {
                        d.small_processor_mask = v;
                    }
                }
                app.needs_reboot(title);
            }
        }
    }
}
