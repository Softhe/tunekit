use super::irq::cpu_chips;
use super::{App, Loaded, with_data};
use crate::core::export::KERNEL_PATH;
use crate::core::model::all_cpus;
use crate::sys::irq::set_mask;
use crate::sys::policy::{self, Scheduling, processor_count};
use crate::ui::theme::*;
use crate::ui::widgets;
use egui::RichText;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Reserved,
    Small,
}

impl Field {
    const ALL: [Field; 2] = [Field::Reserved, Field::Small];

    fn title(self) -> &'static str {
        match self {
            Field::Reserved => "Reserved CPU sets",
            Field::Small => "Small processor mask",
        }
    }

    fn caption(self) -> &'static str {
        match self {
            Field::Reserved => {
                "CPUs selected here are kept free of ordinary threads; only software that explicitly asks for \
                 them (or interrupts) runs there. Useful for isolating latency-sensitive work."
            }
            Field::Small => {
                "Marks CPUs as efficiency (small) cores for the scheduler on hybrid processors."
            }
        }
    }

    fn write(self, mask: u64) -> std::io::Result<()> {
        match self {
            Field::Reserved => set_mask(KERNEL_PATH, "ReservedCpuSets", Some(mask)),
            Field::Small => policy::set_small_processor_mask(Some(mask)),
        }
    }

    /// Why `mask` must not be written, if it mustn't: ordinary threads need at
    /// least one CPU that isn't reserved.
    fn refusal(self, mask: u64, cpus: u32) -> Option<&'static str> {
        let all = all_cpus(cpus);
        (self == Field::Reserved && mask & all == all)
            .then_some("Leave at least one CPU unreserved for Windows and ordinary programs.")
    }
}

#[derive(Default)]
pub struct State {
    pub data: Loaded<Scheduling>,
    /// Masks being edited, per [`Field::ALL`]; written only when applied.
    drafts: [Option<u64>; 2],
}

impl State {
    pub fn reset(&mut self) {
        self.data.reset();
        self.drafts = [None; 2];
    }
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
    for (i, field) in Field::ALL.into_iter().enumerate() {
        let data = app.sched.data.ready().expect("ready");
        let stored = match field {
            Field::Reserved => data.reserved_cpu_sets.clone(),
            Field::Small => data.small_processor_mask.clone(),
        };
        let draft = &mut app.sched.drafts[i];
        let mut apply = None;
        widgets::section(ui, field.title(), field.caption(), |ui| match stored {
            Ok(stored) => apply = editor(ui, field, stored.unwrap_or(0), draft, cpus),
            Err(e) => widgets::error_box(ui, &format!("Unavailable for editing: {e}")),
        });
        let Some(mask) = apply else { continue };
        if app.report(field.title(), field.write(mask)) {
            app.sched.drafts[i] = None;
            if let Some(d) = app.sched.data.ready_mut() {
                let v = Ok((mask != 0).then_some(mask));
                match field {
                    Field::Reserved => d.reserved_cpu_sets = v,
                    Field::Small => d.small_processor_mask = v,
                }
            }
            app.needs_reboot(field.title());
        }
    }
}

/// CPU chips editing a draft of the mask. Returns the mask to write on Apply.
fn editor(
    ui: &mut egui::Ui,
    field: Field,
    stored: u64,
    draft: &mut Option<u64>,
    cpus: u32,
) -> Option<u64> {
    let mut mask = draft.unwrap_or(stored);
    let mut apply = None;
    cpu_chips(ui, &mut mask, cpus);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        // Reserving every CPU is refused, so "All" is only offered for the other mask.
        if field != Field::Reserved && ui.button("All").clicked() {
            mask = all_cpus(cpus);
        }
        if ui.button("None (default)").clicked() {
            mask = 0;
        }
        let changed = mask != stored;
        let refusal = field.refusal(mask, cpus).filter(|_| changed);
        if changed {
            ui.add_enabled_ui(refusal.is_none(), |ui| {
                if widgets::primary_button(ui, "Apply").clicked() {
                    apply = Some(mask);
                }
            });
            if ui.button("Cancel").clicked() {
                mask = stored;
            }
        }
        let (text, color) = match refusal {
            Some(why) => (why.to_string(), WARN),
            None if changed => (
                format!("{} of {cpus} CPUs selected · not saved", mask.count_ones()),
                FAINT,
            ),
            None if stored != 0 => (
                format!(
                    "{} of {cpus} CPUs selected · restart required",
                    stored.count_ones()
                ),
                FAINT,
            ),
            None => ("Not set (Windows default)".into(), FAINT),
        };
        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
    });
    *draft = (mask != stored).then_some(mask);
    apply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_least_one_cpu_stays_unreserved() {
        assert!(Field::Reserved.refusal(0b1111, 4).is_some());
        // Bits past the last CPU don't make up for a missing one.
        assert!(Field::Reserved.refusal(0b1_1111, 4).is_some());
        assert!(Field::Reserved.refusal(u64::MAX, 64).is_some());
        assert!(Field::Reserved.refusal(0b0111, 4).is_none());
        assert!(Field::Reserved.refusal(0, 4).is_none());
        // Marking every CPU as small isn't blocked.
        assert!(Field::Small.refusal(0b1111, 4).is_none());
    }
}
