//! The application shell: navigation, async loading, notifications and dialogs.

mod gpu;
mod pages;
mod shots;
mod theme;
mod widgets;

use crate::core::gpu::GpuSummary;
use crate::sys;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};
use std::sync::mpsc;
use theme::*;

pub fn run() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default();
    // Title bar and taskbar icon; the .exe's own icon is a resource (build.rs).
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/tunekit.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    let mut options = eframe::NativeOptions {
        viewport: viewport
            .with_title("TuneKit")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([860.0, 560.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    options.wgpu_options.wgpu_setup = gpu::setup();
    crate::trace::mark("run_native");
    eframe::run_native(
        "TuneKit",
        options,
        Box::new(|cc| {
            if crate::trace::enabled() {
                let info = cc.wgpu_render_state.as_ref().map_or_else(
                    || "no wgpu state".to_string(),
                    |rs| {
                        let i = rs.adapter.get_info();
                        format!("{:?} {:?} {}", i.backend, i.device_type, i.name)
                    },
                );
                crate::trace::mark(&format!("window + renderer ready: {info}"));
            }
            let app = App::new(cc);
            crate::trace::mark("App::new done");
            Ok(Box::new(app))
        }),
    )
}

// ------------------------------------------------------------------ loading

/// A value produced by a background thread.
#[derive(Default)]
pub enum Loaded<T> {
    #[default]
    Idle,
    Loading(mpsc::Receiver<Result<T, String>>),
    Ready(T),
    Failed(String),
}

impl<T: Send + 'static> Loaded<T> {
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        f: impl FnOnce() -> std::io::Result<T> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f().map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        *self = Loaded::Loading(rx);
    }

    pub fn ensure(
        &mut self,
        ctx: &egui::Context,
        f: impl FnOnce() -> std::io::Result<T> + Send + 'static,
    ) {
        if matches!(self, Loaded::Idle) {
            self.start(ctx, f);
        }
    }

    pub fn poll(&mut self) {
        if let Loaded::Loading(rx) = self {
            match rx.try_recv() {
                Ok(Ok(v)) => *self = Loaded::Ready(v),
                Ok(Err(e)) => *self = Loaded::Failed(e),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    *self = Loaded::Failed("loader crashed".into())
                }
            }
        }
    }

    pub fn ready(&self) -> Option<&T> {
        match self {
            Loaded::Ready(v) => Some(v),
            _ => None,
        }
    }

    pub fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Loaded::Ready(v) => Some(v),
            _ => None,
        }
    }

    pub fn reset(&mut self) {
        *self = Loaded::Idle;
    }
}

// ------------------------------------------------------------------ pages

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Overview,
    Graphics,
    Amd,
    Interrupts,
    Displays,
    Power,
    Scheduling,
    Priorities,
    Compatibility,
    Memory,
}

impl Page {
    const NAV: &[(&'static str, &'static [Page])] = &[
        ("GPU", &[Page::Overview, Page::Graphics, Page::Amd]),
        (
            "SYSTEM",
            &[
                Page::Interrupts,
                Page::Displays,
                Page::Power,
                Page::Scheduling,
            ],
        ),
        ("PROGRAMS", &[Page::Priorities, Page::Compatibility]),
        ("PERFORMANCE", &[Page::Memory]),
    ];

    fn icon(self) -> &'static str {
        match self {
            // Segoe Fluent Icons / Segoe MDL2 Assets code points.
            Page::Overview => "\u{E80F}",
            Page::Graphics => "\u{E7FC}",
            Page::Amd => "\u{E90F}",
            Page::Interrupts => "\u{E945}",
            Page::Displays => "\u{E7F4}",
            Page::Power => "\u{E7E8}",
            Page::Scheduling => "\u{E9F5}",
            Page::Priorities => "\u{EC4A}",
            Page::Compatibility => "\u{ECAA}",
            Page::Memory => "\u{E9D9}",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Page::Overview => "Overview",
            Page::Graphics => "Graphics fixes",
            Page::Amd => "AMD driver",
            Page::Interrupts => "Interrupts",
            Page::Displays => "Displays",
            Page::Power => "Power plans",
            Page::Scheduling => "CPU scheduling",
            Page::Priorities => "Process priorities",
            Page::Compatibility => "Compatibility",
            Page::Memory => "Memory",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Page::Overview => "Your graphics hardware and the state of every fix at a glance.",
            Page::Graphics => {
                "Compositor and driver settings behind flicker, stutter and driver crashes."
            }
            Page::Amd => "Radeon-specific power, shader cache and Direct3D driver selection.",
            Page::Interrupts => {
                "MSI mode, message limits, affinity and priority for every PCI device."
            }
            Page::Displays => "Active display paths, timings and multi-plane overlay support.",
            Page::Power => "Every power setting, including those hidden from Control Panel.",
            Page::Scheduling => "Reserve CPUs or mark small cores for the kernel scheduler.",
            Page::Priorities => "Default CPU, I/O and memory priority for programs by file name.",
            Page::Compatibility => {
                "Per-program compatibility layers such as fullscreen optimizations."
            }
            Page::Memory => "Inspect and release cached memory, on demand or with a hotkey.",
        }
    }
}

// ------------------------------------------------------------------ app state

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

struct Toast {
    kind: ToastKind,
    text: String,
    until: f64,
}

pub type ConfirmAction = Box<dyn FnOnce(&mut App, &egui::Context)>;

pub struct Confirm {
    pub title: String,
    pub body: String,
    pub confirm: String,
    pub danger: bool,
    pub action: ConfirmAction,
}

#[derive(Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct HotkeyBinding {
    pub modifiers: u32,
    pub vk: u32,
    pub label: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    page: Page,
    hotkey: Option<HotkeyBinding>,
    hotkey_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            page: Page::Overview,
            hotkey: None,
            hotkey_enabled: false,
        }
    }
}

pub struct App {
    page: Page,
    /// Whether an icon font was found (Windows ships one).
    icons: bool,
    elevated: bool,
    /// Set when TuneKit runs as another account than the signed-in user, so
    /// per-user settings would change that other account.
    other_account: Option<sys::shell::OtherAccount>,
    toasts: Vec<Toast>,
    confirm: Option<Confirm>,
    /// Human-readable list of applied changes that need a restart.
    reboot_pending: Vec<String>,
    events_tx: mpsc::Sender<(ToastKind, String)>,
    events_rx: mpsc::Receiver<(ToastKind, String)>,
    settings: Settings,

    pub gpus: Loaded<GpuSummary>,
    pub graphics: pages::graphics::State,
    pub amd: pages::amd::State,
    pub irq: pages::irq::State,
    pub displays: pages::displays::State,
    pub power: pages::power::State,
    pub sched: pages::scheduling::State,
    pub ifeo: pages::priorities::State,
    pub compat: pages::compat::State,
    pub memory: pages::memory::State,
    shots: Option<shots::Shots>,
    /// Frames drawn so far (for the opt-in timing trace).
    frames: u64,
}

const SETTINGS_KEY: &str = "tunekit-settings";

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let icons = theme::install_fonts(&cc.egui_ctx);
        let settings: Settings = cc
            .storage
            .and_then(|s| eframe::get_value(s, SETTINGS_KEY))
            .unwrap_or_default();
        let (events_tx, events_rx) = mpsc::channel();
        let mut app = App {
            page: settings.page,
            icons,
            elevated: sys::shell::is_elevated(),
            other_account: sys::shell::other_account(),
            toasts: Vec::new(),
            confirm: None,
            reboot_pending: Vec::new(),
            events_tx,
            events_rx,
            settings,
            gpus: Loaded::Idle,
            graphics: Default::default(),
            amd: Default::default(),
            irq: Default::default(),
            displays: Default::default(),
            power: Default::default(),
            sched: Default::default(),
            ifeo: Default::default(),
            compat: Default::default(),
            memory: Default::default(),
            shots: shots::Shots::from_env(),
            frames: 0,
        };
        app.gpus.start(&cc.egui_ctx, sys::gpus);
        app.restore_hotkey(&cc.egui_ctx);
        app
    }

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        self.toasts.push(Toast {
            kind,
            text: text.into(),
            until: f64::NAN,
        });
    }

    /// Reports the outcome of a write, returning whether it succeeded.
    pub fn report<T>(&mut self, what: &str, r: std::io::Result<T>) -> bool {
        match r {
            Ok(_) => true,
            Err(e) => {
                self.toast(ToastKind::Error, format!("{what}: {e}"));
                false
            }
        }
    }

    pub fn needs_reboot(&mut self, what: &str) {
        if !self.reboot_pending.iter().any(|w| w == what) {
            self.reboot_pending.push(what.to_string());
        }
    }

    pub fn ask(&mut self, c: Confirm) {
        self.confirm = Some(c);
    }

    /// Runs slow work (external tools) off the UI thread and toasts the result.
    pub fn background(
        &self,
        ctx: &egui::Context,
        f: impl FnOnce() -> std::io::Result<String> + Send + 'static,
    ) {
        let tx = self.events_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let msg = match f() {
                Ok(m) => (ToastKind::Success, m),
                Err(e) => (ToastKind::Error, e.to_string()),
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    pub fn events_sender(&self) -> mpsc::Sender<(ToastKind, String)> {
        self.events_tx.clone()
    }

    pub fn ask_reboot(&mut self) {
        self.ask(Confirm {
            title: "Restart now?".into(),
            body: "Windows will restart in 5 seconds. Save your work first.".into(),
            confirm: "Restart".into(),
            danger: true,
            action: Box::new(|app, ctx| {
                app.background(ctx, || {
                    sys::shell::reboot().map(|_| "Restarting…".to_string())
                });
            }),
        });
    }

    // ---------------------------------------------------------- chrome

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        // The footer gets its own panel and the navigation scrolls above it, so that in
        // a short window the footer can't cover nav items (Memory was unreachable).
        egui::Panel::bottom("nav_footer")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 0,
                right: 0,
                top: 8,
                bottom: 14,
            }))
            .show(ui, |ui| self.sidebar_footer(ui));
        egui::ScrollArea::vertical()
            .id_salt("nav_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| self.sidebar_nav(ui));
    }

    fn sidebar_footer(&mut self, ui: &mut egui::Ui) {
        if self.elevated {
            widgets::pill(ui, "Administrator", OK);
        } else {
            widgets::pill(ui, "Not elevated — read only", WARN);
        }
        if let Some(a) = &self.other_account {
            ui.add_space(4.0);
            widgets::pill(ui, &format!("Running as {}", a.running_as), WARN)
                .on_hover_text(a.per_user_warning());
        }
        ui.add_space(4.0);
        if ui
            .add_sized(
                [ui.available_width(), 32.0],
                egui::Button::new("Restart Windows…"),
            )
            .clicked()
        {
            self.ask_reboot();
        }
    }

    fn sidebar_nav(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            let c = r.center();
            let pts = vec![
                c + egui::vec2(0.0, -8.0),
                c + egui::vec2(8.0, 0.0),
                c + egui::vec2(0.0, 8.0),
                c + egui::vec2(-8.0, 0.0),
            ];
            ui.painter()
                .add(egui::Shape::convex_polygon(pts, ACCENT, Stroke::NONE));
            ui.label(RichText::new("TuneKit").size(19.0).strong());
        });
        ui.add_space(14.0);
        let has_amd = self.gpus.ready().is_some_and(GpuSummary::has_amd);
        for (group, pages) in Page::NAV {
            ui.add_space(6.0);
            ui.label(RichText::new(*group).size(11.0).color(FAINT));
            for &p in *pages {
                if p == Page::Amd && !has_amd {
                    continue;
                }
                self.nav_item(ui, p);
            }
        }
        ui.add_space(8.0);
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, p: Page) {
        let selected = self.page == p;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 34.0), egui::Sense::click());
        let fill = if selected {
            ACCENT_DIM.gamma_multiply(0.7)
        } else if resp.hovered() {
            CARD_HOVER
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 8.0, fill);
        if selected {
            let bar = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(0.0, 8.0),
                egui::vec2(3.0, 18.0),
            );
            ui.painter().rect_filled(bar, 2.0, ACCENT);
        }
        let color = if selected { TEXT } else { MUTED };
        let text_x = if self.icons {
            ui.painter().text(
                rect.left_center() + egui::vec2(14.0, 0.0),
                egui::Align2::LEFT_CENTER,
                p.icon(),
                egui::FontId::new(15.0, egui::FontFamily::Name(theme::ICON_FAMILY.into())),
                if selected { ACCENT } else { color },
            );
            40.0
        } else {
            16.0
        };
        ui.painter().text(
            rect.left_center() + egui::vec2(text_x, 0.0),
            egui::Align2::LEFT_CENTER,
            p.title(),
            egui::FontId::proportional(14.5),
            color,
        );
        if resp.clicked() {
            self.page = p;
        }
    }

    fn reboot_banner(&mut self, ui: &mut egui::Ui) {
        if self.reboot_pending.is_empty() {
            return;
        }
        egui::Frame::new()
            .fill(WARN_BG)
            .stroke(Stroke::new(1.0, WARN.gamma_multiply(0.4)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let pending = self.reboot_pending.join(" · ");
                let (_, (later, now)) = egui::Sides::new().shrink_left().truncate().show(
                    ui,
                    |ui| {
                        ui.label(RichText::new("Restart required").color(WARN).strong());
                        ui.label(RichText::new(pending).color(MUTED));
                    },
                    |ui| {
                        let later = ui.button("Later").clicked();
                        let now = widgets::primary_button(ui, "Restart now").clicked();
                        (later, now)
                    },
                );
                if later {
                    self.reboot_pending.clear();
                }
                if now {
                    self.ask_reboot();
                }
            });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let page = self.page;
        egui::Sides::new().height(52.0).shrink_left().show(
            ui,
            |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(page.title()).heading().strong());
                    ui.label(RichText::new(page.subtitle()).color(MUTED));
                });
            },
            |ui| {
                if ui
                    .button("Refresh")
                    .on_hover_text("Re-read the current state from the system")
                    .clicked()
                {
                    self.refresh_page(ui.ctx());
                }
                pages::header_actions(self, ui);
            },
        );
        ui.add_space(14.0);
    }

    fn refresh_page(&mut self, ctx: &egui::Context) {
        match self.page {
            Page::Overview => {
                self.gpus.start(ctx, sys::gpus);
                self.graphics.data.reset();
            }
            Page::Graphics => self.graphics.data.reset(),
            Page::Amd => self.amd.data.reset(),
            Page::Interrupts => self.irq.data.reset(),
            Page::Displays => self.displays.data.reset(),
            Page::Power => self.power.data.reset(),
            Page::Scheduling => self.sched.data.reset(),
            Page::Priorities => self.ifeo.data.reset(),
            Page::Compatibility => self.compat.data.reset(),
            Page::Memory => self.memory.refresh_now(),
        }
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        for t in &mut self.toasts {
            if t.until.is_nan() {
                t.until = now + if t.kind == ToastKind::Error { 9.0 } else { 4.0 };
            }
        }
        self.toasts.retain(|t| t.until > now);
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                for t in &self.toasts {
                    let color = match t.kind {
                        ToastKind::Info => ACCENT,
                        ToastKind::Success => OK,
                        ToastKind::Error => DANGER,
                    };
                    egui::Frame::new()
                        .fill(CARD_HOVER)
                        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 10))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 16,
                            spread: 0,
                            color: Color32::from_black_alpha(90),
                        })
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 18.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(r.center(), 4.0, color);
                                ui.add(egui::Label::new(&t.text).wrap());
                            });
                        });
                    ui.add_space(6.0);
                }
            });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.confirm else { return };
        let mut decision = None;
        egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(&c.title).size(18.0).strong());
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(&c.body).color(MUTED)).wrap());
            ui.add_space(14.0);
            widgets::right_aligned(ui, |ui| {
                let confirm = if c.danger {
                    widgets::danger_button(ui, &c.confirm)
                } else {
                    widgets::primary_button(ui, &c.confirm)
                };
                if confirm.clicked() {
                    decision = Some(true);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    decision = Some(false);
                }
            });
        });
        match decision {
            Some(true) => {
                let c = self.confirm.take().expect("dialog open");
                (c.action)(self, ctx);
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        let traced = crate::trace::enabled() && self.frames <= 4;
        if traced {
            crate::trace::mark(&format!("frame {} start", self.frames));
        }
        if crate::trace::enabled() && ctx.input(|i| i.viewport().close_requested()) {
            crate::trace::mark("close requested");
        }
        while let Ok((kind, text)) = self.events_rx.try_recv() {
            self.toast(kind, text);
        }
        let gpus_were_loading = matches!(self.gpus, Loaded::Loading(_));
        self.gpus.poll();
        if gpus_were_loading && !matches!(self.gpus, Loaded::Loading(_)) {
            crate::trace::mark("adapter list loaded");
        }
        if self.page == Page::Amd && self.gpus.ready().is_some_and(|g| !g.has_amd()) {
            self.page = Page::Overview;
        }
        if self.page != Page::Memory {
            pages::memory::leave(self, &ctx);
        }

        egui::Panel::left("nav")
            .exact_size(214.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(12, 0))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show(ui, |ui| self.sidebar(ui));

        // Pinned below the page rather than above it, so that appearing after the
        // first change doesn't push the page down under the cursor.
        if !self.reboot_pending.is_empty() {
            egui::Panel::bottom("reboot_banner")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(BG).inner_margin(Margin {
                    left: 28,
                    right: 28,
                    top: 10,
                    bottom: 14,
                }))
                .show(ui, |ui| self.reboot_banner(ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin {
                left: 28,
                right: 28,
                top: 22,
                bottom: 0,
            }))
            .show(ui, |ui| {
                self.header(ui);
                egui::ScrollArea::vertical()
                    .id_salt(self.page)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(1100.0));
                        pages::show(self, ui);
                        ui.add_space(28.0);
                    });
            });

        self.toasts(&ctx);
        self.confirm_dialog(&ctx);
        shots::step(self, &ctx);
        if traced {
            crate::trace::mark(&format!("frame {} ui done", self.frames));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        crate::trace::mark("save");
        self.settings.page = self.page;
        eframe::set_value(storage, SETTINGS_KEY, &self.settings);
    }

    fn on_exit(&mut self) {
        crate::trace::mark("on_exit");
    }
}
