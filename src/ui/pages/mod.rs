pub mod amd;
pub mod compat;
pub mod displays;
pub mod graphics;
pub mod irq;
pub mod memory;
pub mod overview;
pub mod power;
pub mod priorities;
pub mod scheduling;

use super::{App, Loaded, Page, ToastKind, widgets};
use crate::core::export::Format;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    match app.page {
        Page::Overview => overview::show(app, ui),
        Page::Graphics => graphics::show(app, ui),
        Page::Amd => amd::show(app, ui),
        Page::Interrupts => irq::show(app, ui),
        Page::Displays => displays::show(app, ui),
        Page::Power => power::show(app, ui),
        Page::Scheduling => scheduling::show(app, ui),
        Page::Priorities => priorities::show(app, ui),
        Page::Compatibility => compat::show(app, ui),
        Page::Memory => memory::show(app, ui),
    }
}

type Exporter = Box<dyn Fn(&App, Format) -> Option<String>>;

/// Page-specific buttons in the header (laid out right-to-left).
pub fn header_actions(app: &mut App, ui: &mut egui::Ui) {
    let export: Option<(&str, Exporter)> = match app.page {
        Page::Interrupts => Some(("pci_irqs", Box::new(irq::export))),
        Page::Scheduling => Some(("scheduling", Box::new(scheduling::export))),
        Page::Priorities => Some(("ifeo", Box::new(priorities::export))),
        Page::Compatibility => Some(("compatibility", Box::new(compat::export))),
        _ => None,
    };
    if let Some((name, make)) = export {
        widgets::command_menu(
            ui,
            crate::ui::theme::glyph::SAVE,
            "Export",
            "Save the current settings as a .reg file or .bat script",
            |ui| {
                for f in [Format::Reg, Format::Bat] {
                    let label = match f {
                        Format::Reg => "Registry file (.reg)",
                        Format::Bat => "Batch script (.bat)",
                    };
                    if ui.button(label).clicked() {
                        ui.close();
                        if let Some(text) = make(app, f) {
                            save_export(app, name, f, &text);
                        }
                    }
                }
            },
        );
    }
    if app.page == Page::Power {
        power::header(app, ui);
    }
}

fn save_export(app: &mut App, name: &str, f: Format, text: &str) {
    let ext = f.extension();
    let filter = if f == Format::Reg {
        "Registry file"
    } else {
        "Batch file"
    };
    let Some(path) = crate::sys::shell::save_file_dialog(&format!("{name}.{ext}"), filter, ext)
    else {
        return;
    };
    match std::fs::write(&path, f.encode(text)) {
        Ok(()) => app.toast(ToastKind::Success, format!("Saved {}", path.display())),
        Err(e) => app.toast(ToastKind::Error, format!("Could not save: {e}")),
    }
}

/// Shows loading / error states; calls `body` only once data is ready.
pub fn with_data<T: Send + 'static>(
    ui: &mut egui::Ui,
    what: &str,
    data: &mut Loaded<T>,
    load: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> bool {
    data.ensure(ui.ctx(), load);
    data.poll();
    match data {
        Loaded::Ready(_) => true,
        Loaded::Failed(e) => {
            widgets::error_box(ui, &format!("Could not read {what}: {e}"));
            false
        }
        _ => {
            widgets::loading(ui, what);
            false
        }
    }
}
