//! Plain data types shared by the system layer, the demo backend and the UI.
//! Nothing here touches the OS.

use crate::core::compat::Layers;
use crate::core::dx::DxProfile;
use crate::core::export::{AFFINITY_SUBPATH, IFEO_PATH, MSI_SUBPATH};
use crate::core::shader_cache::Decoded;
use crate::core::tweaks::Root;

// ------------------------------------------------------------------ AMD

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UlpsState {
    Enabled,
    Disabled,
    /// No AMD profile exposes EnableUlps (driver doesn't support it).
    NotApplicable,
}

#[derive(Debug, Clone)]
pub struct ShaderCacheStatus {
    pub profiles: usize,
    pub current: Decoded,
}

#[derive(Debug, Clone)]
pub struct DxStatus {
    pub current: Option<DxProfile>,
    pub available: [bool; 4],
    pub profiles: Vec<String>,
}

/// Outcome of a DX driver switch across AMD profiles. Each profile is switched
/// completely or not at all, so `changed` stays accurate even when a later
/// profile fails and `error` is set: those adapters still need a restart.
#[derive(Debug, Default)]
pub struct DxSwitch {
    /// Class profile indices (`0000`, ...) that now use the new driver.
    pub changed: Vec<String>,
    pub error: Option<std::io::Error>,
}

// ------------------------------------------------------------------ PCI

#[derive(Debug, Clone)]
pub struct PciDevice {
    pub search_text: std::sync::OnceLock<String>,
    /// `VEN_xxxx&DEV_xxxx&...`
    pub hardware_key: String,
    /// Full registry path of the instance key.
    pub path: String,
    pub instance_id: String,
    pub name: String,
    pub service: String,
    pub device_priority: Option<u32>,
    pub device_policy: Option<u32>,
    pub assignment_set_override: Option<u64>,
    pub msi_supported: Option<u32>,
    pub message_number_limit: Option<u32>,
    /// Bit 0 line-based, bit 1 MSI, bit 2 MSI-X.
    pub interrupt_support: Option<u32>,
    pub max_message_limit: Option<u32>,
}

impl PciDevice {
    pub fn affinity_path(&self) -> String {
        format!("{}{AFFINITY_SUBPATH}", self.path)
    }

    pub fn msi_path(&self) -> String {
        format!("{}{MSI_SUBPATH}", self.path)
    }

    /// False when Windows reports that the device supports only line-based
    /// interrupts. Forcing MSI on such a device can stop Windows from booting.
    /// Unknown support (nothing reported) is not treated as "no".
    pub fn msi_possible(&self) -> bool {
        self.interrupt_support
            .is_none_or(|v| v & 0b110 != 0 || v & 0b001 == 0)
    }

    /// MSI without MSI-X: the message count must then be 1, 2, 4, 8 or 16.
    pub fn msi_only(&self) -> bool {
        self.interrupt_support
            .is_some_and(|v| v & 0b010 != 0 && v & 0b100 == 0)
    }

    /// The highest message limit this device accepts.
    pub fn message_limit_max(&self) -> u32 {
        let reported = self.max_message_limit.unwrap_or(2048).max(1);
        if self.msi_only() {
            reported.min(16)
        } else {
            reported
        }
    }

    /// Whether `v` is a message limit this device accepts.
    pub fn message_limit_valid(&self, v: u32) -> bool {
        (1..=self.message_limit_max()).contains(&v) && (!self.msi_only() || v.is_power_of_two())
    }

    /// Checks a write to `MSISupported`. Clearing it or turning MSI off is
    /// always allowed, so an existing bad override can be undone.
    pub fn check_msi_write(&self, v: Option<u32>) -> Result<(), String> {
        if v.is_some_and(|v| v != 0) && !self.msi_possible() {
            return Err("this device reports line-based interrupts only, not MSI".into());
        }
        Ok(())
    }

    /// Checks a write to `MessageNumberLimit`; clearing it is always allowed.
    pub fn check_limit_write(&self, v: Option<u32>) -> Result<(), String> {
        match v {
            Some(v) if !self.message_limit_valid(v) => Err(if self.msi_only() {
                format!(
                    "{v} is not a valid MSI message count; use 1, 2, 4, 8 or 16 (up to {})",
                    self.message_limit_max()
                )
            } else {
                format!("{v} is outside 1-{}", self.message_limit_max())
            }),
            _ => Ok(()),
        }
    }

    pub fn interrupt_support_label(&self) -> String {
        let Some(v) = self.interrupt_support else {
            return "—".into();
        };
        let mut parts = Vec::new();
        if v & 1 != 0 {
            parts.push("Line");
        }
        if v & 2 != 0 {
            parts.push("MSI");
        }
        if v & 4 != 0 {
            parts.push("MSI-X");
        }
        if parts.is_empty() {
            "—".into()
        } else {
            parts.join(", ")
        }
    }
}

pub const DEVICE_POLICIES: &[(u32, &str)] = &[
    (0, "Machine default"),
    (1, "All close processors"),
    (2, "One close processor"),
    (3, "All processors in machine"),
    (4, "Specified processors"),
    (5, "Spread messages across all processors"),
    (6, "All processors in machine when steered"),
];

pub const DEVICE_PRIORITIES: &[(u32, &str)] =
    &[(0, "Undefined"), (1, "Low"), (2, "Normal"), (3, "High")];

// ------------------------------------------------------------- Displays

pub const MPO_CAP_NAMES: [&str; 12] = [
    "Rotation",
    "Rotation without independent flip",
    "Vertical flip",
    "Horizontal flip",
    "Stretch RGB",
    "Stretch YUV",
    "Bilinear filter",
    "High filter",
    "Shared",
    "Immediate",
    "Plane 0 for virtual mode only",
    "Version 3 DDI support",
];

#[derive(Debug, Clone)]
pub struct MpoCaps {
    pub max_planes: u32,
    pub max_rgb_planes: u32,
    pub max_yuv_planes: u32,
    pub max_stretch: f32,
    pub max_shrink: f32,
    pub flags: u32,
}

impl MpoCaps {
    pub fn has(&self, bit: usize) -> bool {
        self.flags & (1 << bit) != 0
    }
}

#[derive(Debug, Clone)]
pub struct Display {
    pub monitor_name: String,
    pub monitor_path: String,
    pub adapter_path: String,
    pub gdi_name: String,
    pub output: u32,
    pub rotation: u32,
    pub scaling: u32,
    pub refresh_hz: f64,
    pub hsync_khz: Option<f64>,
    pub pixel_rate_mhz: Option<f64>,
    pub resolution: Option<(u32, u32)>,
    pub pixel_format: Option<u32>,
    pub mpo: Result<MpoCaps, String>,
}

// Drivers that don't know the real signal timing (virtual GPUs, some docks) report
// placeholders such as 0xFFFFFFFF for the pixel rate or 1/1 Hz for frequencies.
// Treat values no real display signal can have as "not reported".

/// Pixel clock in MHz from `DISPLAYCONFIG_VIDEO_SIGNAL_INFO::pixelRate` (Hz).
/// `timing_known` is false when the same signal info's horizontal frequency is a
/// placeholder: the driver then doesn't know the timing, so the clock is not real
/// either.
pub fn plausible_pixel_rate_mhz(raw_hz: u64, timing_known: bool) -> Option<f64> {
    // All-ones in the low 32 bits (give or take rounding by the driver) is a sentinel.
    let sentinel = (0xFFFF_0000..=u64::from(u32::MAX)).contains(&raw_hz) || raw_hz == u64::MAX;
    (timing_known && !sentinel && raw_hz >= 1_000_000).then_some(raw_hz as f64 / 1e6)
}

/// Horizontal frequency in kHz; real signals are well above 1 kHz.
pub fn plausible_hsync_khz(numerator: u32, denominator: u32) -> Option<f64> {
    if denominator == 0 {
        return None;
    }
    let hz = f64::from(numerator) / f64::from(denominator);
    (hz >= 1000.0).then_some(hz / 1000.0)
}

/// Vertical refresh in Hz; anything at or below 1 Hz is a placeholder.
pub fn plausible_refresh_hz(hz: f64) -> Option<f64> {
    (hz > 1.0).then_some(hz)
}

/// Display text of a device's `FriendlyName` / `DeviceDesc` registry value.
///
/// These are often indirect strings: `@oem.inf,%desc%;Friendly Name`, or a resource
/// reference followed by a `%1`-style template and its arguments in parentheses, e.g.
/// `@usbxhci.sys,#1073807361;%1 USB %2 eXtensible Host Controller - %3 (Microsoft);(Standard,3.20,1.20)`.
pub fn device_display_name(raw: &str) -> String {
    let raw = raw.trim();
    let Some(rest) = raw.strip_prefix('@') else {
        return raw.to_string();
    };
    let parts: Vec<&str> = rest.split(';').collect();
    if parts.len() < 2 {
        return raw.to_string();
    }
    let last = parts[parts.len() - 1].trim();
    let args = last
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .filter(|_| parts.len() >= 3);
    let Some(args) = args else {
        return parts[1..].join(";").trim().to_string();
    };
    let mut text = parts[1..parts.len() - 1].join(";");
    let args: Vec<&str> = args.split(',').map(str::trim).collect();
    // Highest index first so that %1 doesn't match the start of %10.
    for (i, a) in args.iter().enumerate().rev() {
        text = text.replace(&format!("%{}", i + 1), a);
    }
    text.trim().to_string()
}

pub fn output_label(v: u32) -> &'static str {
    match v as i32 {
        -1 => "Other",
        0 => "VGA (HD-15)",
        1 => "S-Video",
        2 => "Composite",
        3 => "Component",
        4 => "DVI",
        5 => "HDMI",
        6 => "LVDS",
        8 => "D-Terminal",
        9 => "SDI",
        10 => "DisplayPort",
        11 => "Embedded DisplayPort",
        12 => "UDI",
        13 => "Embedded UDI",
        14 => "SDTV dongle",
        15 => "Miracast",
        16 => "Indirect (wired)",
        17 => "Indirect (virtual)",
        18 => "DisplayPort over USB tunnel",
        _ if v == 0x8000_0000 => "Internal",
        _ => "Unknown",
    }
}

pub fn rotation_label(v: u32) -> &'static str {
    match v {
        1 => "0°",
        2 => "90°",
        3 => "180°",
        4 => "270°",
        _ => "Unknown",
    }
}

pub fn scaling_label(v: u32) -> &'static str {
    match v {
        1 => "Identity",
        2 => "Centered",
        3 => "Stretched",
        4 => "Aspect ratio centered",
        5 => "Custom",
        128 => "Preferred",
        _ => "Unknown",
    }
}

pub fn pixel_format_label(v: u32) -> &'static str {
    match v {
        1 => "8 bpp",
        2 => "16 bpp",
        3 => "24 bpp",
        4 => "32 bpp",
        5 => "Non-GDI",
        _ => "Unknown",
    }
}

// ---------------------------------------------------------------- Power

/// Hashable, comparable GUID (windows-sys' `GUID` is neither).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Guid(pub u128);

impl std::fmt::Display for Guid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let v = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            (v >> 96) as u32,
            (v >> 80) as u16,
            (v >> 64) as u16,
            (v >> 48) as u16,
            v & 0xffff_ffff_ffff
        )
    }
}

pub const NO_SUBGROUP: Guid = Guid(0xfea3413e_7e05_4911_9a71_700331f1c294);

#[derive(Debug, Clone)]
pub enum Kind {
    Options(Vec<(u32, String, String)>),
    Range {
        min: u32,
        max: u32,
        increment: u32,
        unit: String,
    },
}

#[derive(Debug, Clone)]
pub struct Setting {
    pub search_text: std::sync::OnceLock<String>,
    pub guid: Guid,
    pub subgroup: Guid,
    pub subgroup_name: String,
    pub name: String,
    pub description: String,
    pub kind: Kind,
    pub ac: u32,
    pub dc: u32,
}

#[derive(Debug, Clone)]
pub struct Scheme {
    pub guid: Guid,
    pub name: String,
    pub settings: Vec<Setting>,
    /// Settings (or whole subgroups) that couldn't be read, as `what: error`.
    /// They are left out of `settings` instead of failing the whole page.
    pub unreadable: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PowerState {
    pub active: Guid,
    pub schemes: Vec<Scheme>,
}

// ------------------------------------------------------ Program policies

#[derive(Debug, Clone)]
pub struct IfeoEntry {
    pub image: String,
    pub cpu_priority: Option<u32>,
    pub io_priority: Option<u32>,
    pub page_priority: Option<u32>,
}

impl IfeoEntry {
    pub fn perf_path(&self) -> String {
        format!(r"{IFEO_PATH}\{}\PerfOptions", self.image)
    }
}

pub const CPU_PRIORITIES: &[(u32, &str)] = &[
    (1, "Idle"),
    (5, "Below normal"),
    (2, "Normal"),
    (6, "Above normal"),
    (3, "High"),
];
pub const IO_PRIORITIES: &[(u32, &str)] = &[
    (0, "Very low"),
    (1, "Low"),
    (2, "Normal"),
    (3, "High"),
    (4, "Critical"),
];
pub const PAGE_PRIORITIES: &[(u32, &str)] = &[
    (1, "Very low"),
    (2, "Low"),
    (3, "Medium"),
    (4, "Below normal"),
    (5, "Normal"),
];

/// Normalizes a user-entered name to `name.exe` and validates it.
pub fn normalize_image(name: &str) -> Result<String, &'static str> {
    let n = name.trim().to_lowercase();
    if n.is_empty() {
        return Err("Enter a program file name");
    }
    if n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("Use just the file name, e.g. game.exe");
    }
    Ok(if n.ends_with(".exe") {
        n
    } else {
        format!("{n}.exe")
    })
}

pub const KGROUP_PATH: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel\KGroups\00";

/// CPU masks, each on its own: `Err` says why one couldn't be read, so that it
/// doesn't hide the other.
#[derive(Debug, Clone)]
pub struct Scheduling {
    pub reserved_cpu_sets: Result<Option<u64>, String>,
    pub small_processor_mask: Result<Option<u64>, String>,
}

/// The mask with every one of `cpus` CPUs selected (at most 64).
pub fn all_cpus(cpus: u32) -> u64 {
    if cpus >= 64 {
        u64::MAX
    } else {
        (1u64 << cpus) - 1
    }
}

/// TuneKit runs as a different account from the one signed in to the Windows
/// session: someone typed another administrator's password into the UAC prompt.
/// Per-user (HKCU) settings then change `running_as`, not `signed_in`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherAccount {
    /// `DOMAIN\user` of the process.
    pub running_as: String,
    /// `DOMAIN\user` signed in to the session.
    pub signed_in: String,
}

impl OtherAccount {
    pub fn per_user_warning(&self) -> String {
        format!(
            "TuneKit runs as {}, but {} is signed in. Per-user settings (fullscreen direct \
             flip, windowed games, current-user compatibility entries) change {} and don't \
             affect {}. To change them for {}, sign in as an administrator, or use \
             all-users settings where there are some.",
            self.running_as, self.signed_in, self.running_as, self.signed_in, self.signed_in
        )
    }
}

#[derive(Debug, Clone)]
pub struct CompatEntry {
    pub root: Root,
    pub program: String,
    pub layers: Layers,
}

/// Rows that could be decoded, plus diagnostics for unavailable entries.
pub struct Rows<T> {
    pub items: Vec<T>,
    pub unavailable: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_names_are_normalized() {
        assert_eq!(normalize_image(" Game "), Ok("game.exe".into()));
        assert_eq!(normalize_image("CS2.EXE"), Ok("cs2.exe".into()));
        assert!(normalize_image(r"C:\x\game.exe").is_err());
        assert!(normalize_image("").is_err());
    }

    #[test]
    fn all_cpus_mask() {
        assert_eq!(all_cpus(1), 1);
        assert_eq!(all_cpus(24), 0xFF_FFFF);
        assert_eq!(all_cpus(64), u64::MAX);
    }

    #[test]
    fn display_placeholders_are_hidden() {
        // Values seen from VMware SVGA 3D.
        assert_eq!(plausible_pixel_rate_mhz(0xFFFF_FFFF, true), None);
        assert_eq!(plausible_pixel_rate_mhz(0xFFFF_FFF0, true), None);
        assert_eq!(plausible_hsync_khz(1, 1), None);
        assert_eq!(plausible_refresh_hz(1.0), None);
        assert_eq!(plausible_pixel_rate_mhz(0, true), None);
        assert_eq!(plausible_hsync_khz(5, 0), None);
        // Unknown timing hides any clock value.
        assert_eq!(plausible_pixel_rate_mhz(148_500_000, false), None);
        // 1080p60 CEA timing.
        assert_eq!(plausible_pixel_rate_mhz(148_500_000, true), Some(148.5));
        assert_eq!(plausible_hsync_khz(67_500, 1), Some(67.5));
        assert_eq!(plausible_refresh_hz(59.94), Some(59.94));
    }

    #[test]
    fn device_names_resolve_indirect_strings() {
        // Values read from a Windows 11 LTSC 2024 VMware guest.
        assert_eq!(
            device_display_name(
                r"@System32\drivers\usbxhci.sys,#1073807361;%1 USB %2 eXtensible Host Controller - %3 (Microsoft);(Standard,3.20,1.20)"
            ),
            "Standard USB 3.20 eXtensible Host Controller - 1.20 (Microsoft)"
        );
        assert_eq!(
            device_display_name(
                r"@usbxhci.inf,%pci\cc_0c0330.devicedesc%;USB xHCI Compliant Host Controller"
            ),
            "USB xHCI Compliant Host Controller"
        );
        assert_eq!(
            device_display_name("@oem7.inf,%svga%;VMware SVGA 3D"),
            "VMware SVGA 3D"
        );
        assert_eq!(
            device_display_name("Standard NVM Express Controller"),
            "Standard NVM Express Controller"
        );
        // Text after the resource reference that isn't an argument list is kept whole.
        assert_eq!(
            device_display_name("@x.inf,%a%;Name; with (note)"),
            "Name; with (note)"
        );
        assert_eq!(
            device_display_name("@x.sys,#1;%1 and %10;(a,b,c,d,e,f,g,h,i,j)"),
            "a and j"
        );
    }

    #[test]
    fn interrupt_support_labels() {
        let mut d = PciDevice {
            search_text: Default::default(),
            hardware_key: String::new(),
            path: "P".into(),
            instance_id: String::new(),
            name: String::new(),
            service: String::new(),
            device_priority: None,
            device_policy: None,
            assignment_set_override: None,
            msi_supported: None,
            message_number_limit: None,
            interrupt_support: Some(0b111),
            max_message_limit: None,
        };
        assert_eq!(d.interrupt_support_label(), "Line, MSI, MSI-X");
        d.interrupt_support = None;
        assert_eq!(d.interrupt_support_label(), "—");
        assert!(d.msi_path().ends_with("MessageSignaledInterruptProperties"));
    }

    fn device(support: Option<u32>, max: Option<u32>) -> PciDevice {
        PciDevice {
            search_text: Default::default(),
            hardware_key: String::new(),
            path: "P".into(),
            instance_id: String::new(),
            name: String::new(),
            service: String::new(),
            device_priority: None,
            device_policy: None,
            assignment_set_override: None,
            msi_supported: None,
            message_number_limit: None,
            interrupt_support: support,
            max_message_limit: max,
        }
    }

    #[test]
    fn msi_on_needs_reported_support() {
        let line_only = device(Some(0b001), None);
        assert!(!line_only.msi_possible());
        assert!(line_only.check_msi_write(Some(1)).is_err());
        // Turning it off or clearing it stays possible.
        assert!(line_only.check_msi_write(Some(0)).is_ok());
        assert!(line_only.check_msi_write(None).is_ok());
        // Unknown support is not a "no".
        assert!(device(None, None).check_msi_write(Some(1)).is_ok());
        assert!(device(Some(0), None).check_msi_write(Some(1)).is_ok());
        assert!(device(Some(0b011), None).check_msi_write(Some(1)).is_ok());
        assert!(device(Some(0b101), None).check_msi_write(Some(1)).is_ok());
    }

    #[test]
    fn msi_only_limits_are_powers_of_two_up_to_16() {
        let msi = device(Some(0b011), Some(32));
        assert_eq!(msi.message_limit_max(), 16);
        for v in [1, 2, 4, 8, 16] {
            assert!(msi.message_limit_valid(v), "{v}");
        }
        for v in [0, 3, 6, 32] {
            assert!(!msi.message_limit_valid(v), "{v}");
        }
        assert!(msi.check_limit_write(Some(3)).is_err());
        assert!(msi.check_limit_write(None).is_ok());
        assert_eq!(device(Some(0b011), Some(4)).message_limit_max(), 4);

        let msix = device(Some(0b111), Some(64));
        assert!(msix.message_limit_valid(3));
        assert!(!msix.message_limit_valid(65));
        assert!(device(None, None).message_limit_valid(2048));
    }
}
