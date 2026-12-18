//! The application shell: navigation, async loading, notifications and dialogs.

mod gpu;
mod pages;
mod shots;
mod theme;
mod widgets;
#[cfg(windows)]
mod window;

use crate::core::gpu::GpuSummary;
use crate::sys;
use egui::{Color32, CornerRadius, Margin, RichText, Stroke};
use std::sync::mpsc;
use theme::*;

/// Smallest window (in points) every page must fit without clipping.
pub const MIN_WINDOW: [f32; 2] = [860.0, 560.0];

/// Navigation pane width: full width normally, narrower in small windows so
/// the page keeps room for its controls.
fn sidebar_width(window_width: f32) -> f32 {
    if window_width < 1040.0 { 216.0 } else { 248.0 }
}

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
            .with_inner_size(shots::window_size().unwrap_or([1180.0, 780.0]))
            .with_min_inner_size(MIN_WINDOW),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    options.wgpu_options.wgpu_setup = gpu::setup();
    // Screenshot runs keep their own settings file, so they start from defaults
    // at the requested size and never read or change the user's settings.
    options.persistence_path = shots::persistence_path();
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
            "System",
            &[
                Page::Interrupts,
                Page::Displays,
                Page::Power,
                Page::Scheduling,
            ],
        ),
        ("Programs", &[Page::Priorities, Page::Compatibility]),
        ("Performance", &[Page::Memory]),
    ];

    /// Each page has its own hue, used for its icon, header tile and glows.
    pub fn color(self) -> Color32 {
        match self {
            Page::Overview => hue::BLUE,
            Page::Graphics => hue::VIOLET,
            Page::Amd => hue::RED,
            Page::Interrupts => hue::AMBER,
            Page::Displays => hue::CYAN,
            Page::Power => hue::GREEN,
            Page::Scheduling => hue::ORANGE,
            Page::Priorities => hue::PINK,
            Page::Compatibility => hue::TEAL,
            Page::Memory => hue::PURPLE,
        }
    }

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
    until: Option<std::time::Instant>,
}

impl Toast {
    fn start(&mut self, now: std::time::Instant) {
        self.until.get_or_insert_with(|| {
            now + std::time::Duration::from_secs(if self.kind == ToastKind::Error { 9 } else { 4 })
        });
    }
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
    /// The app icon, shown at the top of the navigation pane.
    logo: Option<(u32, egui::TextureHandle)>,
    /// The page the navigation pane last scrolled into view, so a page chosen
    /// some other way (restored at start, a link) is never hidden below the fold.
    nav_revealed: Option<Page>,
    elevated: bool,
    /// Set when TuneKit runs as another account than the signed-in user, so
    /// per-user settings would change that other account.
    other_account: Option<sys::shell::OtherAccount>,
    toasts: Vec<Toast>,
    confirm: Option<Confirm>,
    /// Human-readable list of applied changes that need a restart.
    reboot_pending: Vec<String>,
    /// Height of the restart banner last frame, so toasts can sit above it.
    banner_height: f32,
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
        theme::set_has_icons(&cc.egui_ctx, icons);
        #[cfg(windows)]
        window::style_title_bar(cc);
        let settings: Settings = cc
            .storage
            .and_then(|s| eframe::get_value(s, SETTINGS_KEY))
            .unwrap_or_default();
        let (events_tx, events_rx) = mpsc::channel();
        let mut app = App {
            page: settings.page,
            icons,
            logo: None,
            nav_revealed: None,
            elevated: sys::shell::is_elevated(),
            other_account: sys::shell::other_account(),
            toasts: Vec::new(),
            confirm: None,
            reboot_pending: Vec::new(),
            banner_height: 0.0,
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
            until: None,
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
            body: "Windows will restart right away. Save your work first; apps with unsaved \
                   changes can hold up the restart until you close them."
                .into(),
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
        egui::Panel::top("nav_brand")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new())
            .show(ui, |ui| self.sidebar_brand(ui));
        let nav = egui::ScrollArea::vertical()
            .id_salt("nav_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| self.sidebar_nav(ui));
        // In a short window, items scrolled under the footer would otherwise look
        // cut off rather than scrollable; a divider marks where the list continues.
        if nav.inner {
            let r = nav.inner_rect;
            ui.painter().hline(
                r.x_range().shrink(6.0),
                r.bottom(),
                Stroke::new(1.0, BORDER),
            );
        }
    }

    fn sidebar_footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            if self.elevated {
                widgets::pill(ui, "Administrator", OK);
            } else {
                widgets::pill(ui, "Not elevated — read only", WARN);
            }
            if let Some(a) = &self.other_account {
                widgets::pill(ui, &format!("Running as {}", a.running_as), WARN)
                    .on_hover_text(a.per_user_warning());
            }
        });
        ui.add_space(4.0);
        if self
            .nav_button(ui, "\u{E777}", "Restart Windows…", hue::RED, false)
            .clicked()
        {
            self.ask_reboot();
        }
    }

    /// The app name and logo, pinned above the navigation so it stays in view
    /// when the list scrolls.
    fn sidebar_brand(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let size = egui::vec2(20.0, 20.0);
            // Pick the icon size that matches the display scale exactly.
            let px = (size.x * ui.ctx().pixels_per_point()).round() as u32;
            if self.logo.as_ref().is_none_or(|(p, _)| *p != px) {
                self.logo = load_logo(ui.ctx(), px).map(|t| (px, t));
            }
            if let Some((_, logo)) = &self.logo {
                ui.add(egui::Image::new((logo.id(), size)));
            } else {
                let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                ui.painter().rect_filled(r.shrink(2.0), 4.0, accent());
            }
            ui.add_space(4.0);
            ui.label(RichText::new("TuneKit").size(14.0).family(semibold()));
        });
        ui.add_space(10.0);
    }

    fn sidebar_nav(&mut self, ui: &mut egui::Ui) -> bool {
        ui.add_space(4.0);
        let has_amd = self.gpus.ready().is_some_and(GpuSummary::has_amd);
        for (i, (group, pages)) in Page::NAV.iter().enumerate() {
            ui.add_space(if i == 0 { 0.0 } else { 10.0 });
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(*group)
                        .size(12.5)
                        .family(semibold())
                        .color(MUTED),
                );
            });
            ui.add_space(-2.0);
            for &p in *pages {
                if p == Page::Amd && !has_amd {
                    continue;
                }
                let resp = self.nav_button(ui, p.icon(), p.title(), p.color(), self.page == p);
                if resp.clicked() {
                    self.page = p;
                }
                if self.page == p && self.nav_revealed != Some(p) {
                    resp.scroll_to_me(None);
                    self.nav_revealed = Some(p);
                }
            }
        }
        ui.add_space(8.0);
        // Whether part of the list is scrolled out of view below.
        ui.min_rect().bottom() > ui.clip_rect().bottom() + 1.0
    }

    /// A Windows 11 navigation item: subtle fill on hover and selection, and a
    /// short accent pill on the left of the selected item.
    fn nav_button(
        &self,
        ui: &mut egui::Ui,
        icon: &str,
        title: &str,
        color: Color32,
        selected: bool,
    ) -> egui::Response {
        ui.spacing_mut().item_spacing.y = 4.0;
        let w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 36.0), egui::Sense::click());
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), selected, title)
        });
        let fill = if resp.is_pointer_button_down_on() {
            SUBTLE_PRESSED
        } else if selected && resp.hovered() {
            tint(color, 0.22)
        } else if selected {
            tint(color, 0.15)
        } else if resp.hovered() {
            SUBTLE_HOVER
        } else {
            Color32::TRANSPARENT
        };
        let p = ui.painter();
        p.rect_filled(rect, f32::from(CONTROL_RADIUS), fill);
        widgets::focus_ring(ui, &resp, rect, CONTROL_RADIUS);
        let t = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("sel"), selected, 0.12);
        if t > 0.0 {
            let h = 16.0 * t;
            let bar = egui::Rect::from_center_size(
                egui::pos2(rect.left() + 1.5, rect.center().y),
                egui::vec2(3.0, h),
            );
            p.rect_filled(bar, 1.5, color);
        }
        let text_x = if self.icons {
            p.text(
                rect.left_center() + egui::vec2(16.0, 0.0),
                egui::Align2::LEFT_CENTER,
                icon,
                egui::FontId::new(16.0, egui::FontFamily::Name(theme::ICON_FAMILY.into())),
                color,
            );
            48.0
        } else {
            16.0
        };
        p.text(
            rect.left_center() + egui::vec2(text_x, 0.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(14.0),
            TEXT,
        );
        resp
    }

    fn reboot_banner(&mut self, ui: &mut egui::Ui) {
        if self.reboot_pending.is_empty() {
            return;
        }
        egui::Frame::new()
            .fill(WARN_BG)
            .stroke(Stroke::new(1.0, Color32::from_black_alpha(40)))
            .corner_radius(CornerRadius::same(CONTROL_RADIUS))
            .inner_margin(Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let pending = self.reboot_pending.join(" · ");
                let (_, (later, now)) = egui::Sides::new().shrink_left().truncate().show(
                    ui,
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        widgets::status_icon(ui, WARN, widgets::StatusGlyph::Warning);
                        ui.label(RichText::new("Restart required").family(semibold()));
                        ui.label(RichText::new(pending).color(TEXT));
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

    fn header(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let page = self.page;
        let icons = self.icons;
        egui::Sides::new().height(64.0).shrink_left().show(
            ui,
            |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                widgets::icon_tile(ui, page.icon(), page.color(), 52.0, icons);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(page.title()).heading());
                    ui.label(RichText::new(page.subtitle()).color(MUTED));
                });
            },
            |ui| {
                if widgets::command_button(
                    ui,
                    glyph::REFRESH,
                    "Refresh",
                    false,
                    "Refresh: re-read the current state from the system",
                )
                .clicked()
                {
                    self.refresh_page(ui.ctx());
                }
                pages::header_actions(self, ui, frame);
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
            Page::Interrupts => self.irq.reset(),
            Page::Displays => self.displays.data.reset(),
            Page::Power => self.power.data.reset(),
            Page::Scheduling => self.sched.data.reset(),
            Page::Priorities => self.ifeo.data.reset(),
            Page::Compatibility => self.compat.data.reset(),
            Page::Memory => self.memory.refresh_now(),
        }
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        for t in &mut self.toasts {
            if t.until.is_none() {
                ctx.request_repaint();
                t.start(now);
            }
        }
        self.toasts
            .retain(|t| t.until.is_some_and(|deadline| deadline > now));
        if self.toasts.is_empty() {
            return;
        }
        // Toasts are static, so the only frame needed is the one that removes
        // the next one to expire.
        let next = self
            .toasts
            .iter()
            .filter_map(|t| t.until)
            .min()
            .expect("active toast");
        ctx.request_repaint_after(next - now);
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(
                egui::Align2::RIGHT_BOTTOM,
                egui::vec2(-20.0, -20.0 - self.banner_height),
            )
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                for t in &self.toasts {
                    use widgets::StatusGlyph as G;
                    let (color, glyph) = match t.kind {
                        ToastKind::Info => (accent(), G::Info),
                        ToastKind::Success => (OK, G::Success),
                        ToastKind::Error => (DANGER, G::Error),
                    };
                    egui::Frame::new()
                        .fill(FLYOUT)
                        .stroke(Stroke::new(1.0, SURFACE_STROKE))
                        .corner_radius(CornerRadius::same(RADIUS))
                        .inner_margin(Margin::symmetric(16, 12))
                        .shadow(egui::Shadow {
                            offset: [0, 8],
                            blur: 24,
                            spread: 0,
                            color: Color32::from_black_alpha(110),
                        })
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                widgets::status_icon(ui, color, glyph);
                                ui.add(egui::Label::new(&t.text).wrap());
                            });
                        });
                    ui.add_space(8.0);
                }
            });
    }

    /// A Windows 11 ContentDialog: title and body on the dialog surface, and
    /// equal-width buttons in a darker footer.
    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.confirm else { return };
        let mut decision = None;
        let frame = egui::Frame::new()
            .fill(FLYOUT)
            .stroke(Stroke::new(1.0, SURFACE_STROKE))
            .corner_radius(CornerRadius::same(RADIUS))
            .shadow(egui::Shadow {
                offset: [0, 16],
                blur: 48,
                spread: 0,
                color: Color32::from_black_alpha(140),
            });
        egui::Modal::new(egui::Id::unique("confirm"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(77))
            .show(ctx, |ui| {
                let width = 440.0;
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::Frame::new()
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_width(width - 48.0);
                        ui.label(RichText::new(&c.title).size(20.0).family(semibold()));
                        ui.add_space(12.0);
                        ui.add(egui::Label::new(RichText::new(&c.body).color(TEXT)).wrap());
                    });
                let r = CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: RADIUS,
                    se: RADIUS,
                };
                egui::Frame::new()
                    .fill(BG)
                    .corner_radius(r)
                    .inner_margin(Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_width(width - 48.0);
                        ui.columns(2, |cols| {
                            let size = [cols[0].available_width(), 32.0];
                            let confirm =
                                widgets::wide_button(&mut cols[0], &c.confirm, c.danger, size[0]);
                            if confirm.clicked() {
                                decision = Some(true);
                            }
                            if cols[1]
                                .add_sized(size, egui::Button::new("Cancel"))
                                .clicked()
                                || cols[1].input(|i| i.key_pressed(egui::Key::Escape))
                            {
                                decision = Some(false);
                            }
                        });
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

        // Cross-fade the page colour so the backdrop wash shifts smoothly.
        let target = self.page.color();
        let ch = |i: &str, v: u8| {
            ctx.animate_value_with_time(egui::Id::unique(("page-hue", i)), f32::from(v), 0.35)
                .round() as u8
        };
        let page_color = Color32::from_rgb(
            ch("r", target.r()),
            ch("g", target.g()),
            ch("b", target.b()),
        );
        theme::set_page_color(&ctx, page_color);
        theme::paint_backdrop(&ctx, page_color);

        egui::Panel::left("nav")
            .exact_size(sidebar_width(ctx.content_rect().width()))
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::symmetric(6, 0)),
            )
            .show(ui, |ui| self.sidebar(ui));

        // Pinned below the page rather than above it, so that appearing after the
        // first change doesn't push the page down under the cursor.
        self.banner_height = 0.0;
        if !self.reboot_pending.is_empty() {
            let banner = egui::Panel::bottom("reboot_banner")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(Margin {
                    left: 28,
                    right: 28,
                    top: 10,
                    bottom: 14,
                }))
                .show(ui, |ui| self.reboot_banner(ui));
            self.banner_height = banner.response.rect.height();
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 28,
                right: 28,
                top: 22,
                bottom: 0,
            }))
            .show(ui, |ui| {
                self.header(ui, _frame);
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

/// Decodes the size of the bundled app icon that best fits `px` pixels: the
/// smallest `.ico` entry at least that large, so the sidebar logo is drawn
/// from a hand-tuned size instead of a blurred downscale of the 256 px image.
fn load_logo(ctx: &egui::Context, px: u32) -> Option<egui::TextureHandle> {
    let ico: &[u8] = include_bytes!("../../assets/tunekit.ico");
    let count = usize::from(u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?));
    let mut best: Option<(u32, &[u8])> = None;
    for i in 0..count {
        let e = ico.get(6 + 16 * i..6 + 16 * (i + 1))?;
        let dim = if e[0] == 0 { 256 } else { u32::from(e[0]) };
        let len = u32::from_le_bytes(e[8..12].try_into().ok()?) as usize;
        let off = u32::from_le_bytes(e[12..16].try_into().ok()?) as usize;
        let data = ico.get(off..off + len)?;
        let better = match best {
            None => true,
            Some((b, _)) => (dim >= px && (b < px || dim < b)) || (b < px && dim > b),
        };
        if better {
            best = Some((dim, data));
        }
    }
    let icon = eframe::icon_data::from_png_bytes(best?.1).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    Some(ctx.load_texture("tunekit-logo", image, egui::TextureOptions::LINEAR))
}

#[cfg(test)]
mod toast_tests {
    use super::*;
    #[test]
    fn deadlines_start_after_blocking_dialog() {
        use std::time::{Duration, Instant};
        let before = Instant::now();
        let after = before + Duration::from_secs(60);
        for (kind, secs) in [(ToastKind::Success, 4), (ToastKind::Error, 9)] {
            let mut t = Toast {
                kind,
                text: String::new(),
                until: None,
            };
            t.start(after);
            t.start(after + Duration::from_secs(1));
            assert_eq!(t.until, Some(after + Duration::from_secs(secs)));
        }
    }
}
