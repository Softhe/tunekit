//! Declarative registry tweaks for the graphics fixes. Each tweak describes where it
//! lives, what value means "applied", and how to restore the default.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root {
    LocalMachine,
    CurrentUser,
}

impl Root {
    pub fn reg_name(self) -> &'static str {
        match self {
            Root::LocalMachine => "HKEY_LOCAL_MACHINE",
            Root::CurrentUser => "HKEY_CURRENT_USER",
        }
    }
}

/// What a value should be: a DWORD, or absent (Windows default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DwordState {
    Set(u32),
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Desktop,
    Driver,
    Gaming,
}

pub struct Toggle {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub category: Category,
    pub root: Root,
    pub path: &'static str,
    pub value: &'static str,
    /// `None`: `value` is a DWORD. `Some(name)`: `value` is a REG_SZ settings
    /// string (`Name=1;Other=0;`) and the tweak owns only the `name` field in it.
    pub field: Option<&'static str>,
    pub on: u32,
    pub off: DwordState,
    pub needs_reboot: bool,
    pub wiki: &'static str,
    /// What the system needs for this tweak to have any effect.
    pub requires: Requires,
}

/// What a tweak needs from the system to have an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requires {
    Any,
    /// At least this Windows build; the text names the release, e.g. "Windows 11 22H2".
    Build(u32, &'static str),
    /// Hardware-accelerated GPU scheduling: Windows 10 2004 or later and a GPU
    /// driver that supports it.
    GpuScheduling,
}

/// Combines each adapter's GPU-scheduling answer (`None`: its query failed).
/// Supported if any adapter supports it; unsupported only if every adapter
/// answered no; otherwise unknown, so a failed query never blocks the switch.
pub fn combine_gpu_scheduling(answers: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut any = false;
    let mut all_known = true;
    for a in answers {
        match a {
            Some(true) => return Some(true),
            Some(false) => any = true,
            None => {
                any = true;
                all_known = false;
            }
        }
    }
    (any && all_known).then_some(false)
}

/// First build with hardware-accelerated GPU scheduling (Windows 10 2004).
pub const GPU_SCHEDULING_BUILD: u32 = 19041;

/// What the running system supports. `None` means it couldn't be determined;
/// tweaks are then left available rather than blocked on a guess.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Platform {
    pub build: Option<u32>,
    /// Whether any display adapter's driver supports GPU scheduling.
    pub gpu_scheduling: Option<bool>,
}

/// What to do with a tweak's backup before turning the tweak on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backup {
    /// The tweak is already applied: whatever was saved earlier still holds.
    Keep,
    /// Save this (see [`encode_prior`]), replacing any older backup.
    Save(String),
    /// The value can't be restored later, so it must not be overwritten.
    Refuse,
}

impl Toggle {
    /// The backup to make before turning this tweak on over `current`. An older
    /// backup never survives here: the tweak being off means the value was changed
    /// outside TuneKit since, and that newer value is the one to bring back.
    pub fn backup(&self, current: Option<u32>, restorable: bool) -> Backup {
        if self.is_on(current) {
            Backup::Keep
        } else if restorable {
            Backup::Save(encode_prior(current))
        } else {
            Backup::Refuse
        }
    }

    /// Why this tweak has no effect on this system, or `None` when it does (or
    /// when support can't be determined).
    pub fn unsupported(&self, p: &Platform) -> Option<String> {
        let too_old = |min: u32| p.build.is_some_and(|b| b < min);
        match self.requires {
            Requires::Any => None,
            Requires::Build(min, release) => {
                too_old(min).then(|| format!("Needs {release} or later"))
            }
            Requires::GpuScheduling if too_old(GPU_SCHEDULING_BUILD) => {
                Some("Needs Windows 10 2004 or later".into())
            }
            Requires::GpuScheduling => {
                (p.gpu_scheduling == Some(false)).then(|| "Not supported by the GPU driver".into())
            }
        }
    }

    pub fn is_on(&self, current: Option<u32>) -> bool {
        current == Some(self.on)
    }

    pub fn target(&self, on: bool) -> DwordState {
        if on {
            DwordState::Set(self.on)
        } else {
            self.off
        }
    }

    /// What to write when the tweak is turned off: the value that was there before
    /// TuneKit first turned it on, if that was saved, otherwise [`Toggle::off`].
    pub fn off_target(&self, prior: Option<DwordState>) -> DwordState {
        match prior {
            Some(DwordState::Set(v)) if v == self.on => self.off,
            Some(p) => p,
            None => self.off,
        }
    }
}

/// Key, under the tweak's own root, where TuneKit saves each tweaked value's prior
/// state (value name = tweak id) so that turning the tweak off restores it.
pub const RESTORE_PATH: &str = r"Software\TuneKit\Restore";
pub const RESTORE_PARENT: &str = r"Software\TuneKit";

/// Saved form of a prior value: the number, or `absent` if there was none.
pub fn encode_prior(v: Option<u32>) -> String {
    v.map_or_else(|| "absent".into(), |v| v.to_string())
}

pub fn decode_prior(s: &str) -> Option<DwordState> {
    match s.trim() {
        "absent" => Some(DwordState::Absent),
        n => n.parse().ok().map(DwordState::Set),
    }
}

const DWM: &str = r"SOFTWARE\Microsoft\Windows\DWM";
pub const GRAPHICS_DRIVERS: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
/// TuneKit's GitHub wiki, where the "?" buttons point.
const WIKI: &str = "https://github.com/Softhe/tunekit/wiki";

pub const TOGGLES: &[Toggle] = &[
    Toggle {
        id: "mpo",
        title: "Disable Multi-Plane Overlay (MPO)",
        summary: "Sets OverlayTestMode=5. Fixes flicker, stutter when alt-tabbing and driver \
                  hangs with hardware-accelerated browsers or streaming.",
        category: Category::Desktop,
        root: Root::LocalMachine,
        path: DWM,
        value: "OverlayTestMode",
        field: None,
        on: 5,
        off: DwordState::Absent,
        needs_reboot: true,
        wiki: "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#disable-multi-plane-overlay-mpo",
        requires: Requires::Any,
    },
    Toggle {
        id: "overlay_min_fps",
        title: "Remove overlay minimum FPS",
        summary: "Sets OverlayMinFPS=0. Helps with a 60 FPS cap or poor performance while \
                  overlays are shown.",
        category: Category::Desktop,
        root: Root::LocalMachine,
        path: DWM,
        value: "OverlayMinFPS",
        field: None,
        on: 0,
        off: DwordState::Absent,
        needs_reboot: true,
        wiki: "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#remove-overlay-minimum-fps",
        requires: Requires::Build(22000, "Windows 11"),
    },
    Toggle {
        id: "disable_overlays",
        title: "Disable hardware overlays entirely",
        summary: "Sets DisableOverlays=1. Last resort if overlays still misbehave; makes the two \
                  settings above redundant and can upset some DX12 games.",
        category: Category::Desktop,
        root: Root::LocalMachine,
        path: GRAPHICS_DRIVERS,
        value: "DisableOverlays",
        field: None,
        on: 1,
        off: DwordState::Absent,
        needs_reboot: true,
        wiki: "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#disable-hardware-overlays-entirely",
        requires: Requires::Any,
    },
    Toggle {
        id: "hags_off",
        title: "Disable hardware-accelerated GPU scheduling",
        summary: "Sets HwSchMode=1 (off); turning this back off restores the previous setting. \
                  Try it when HAGS causes frame drops.",
        category: Category::Driver,
        root: Root::LocalMachine,
        path: GRAPHICS_DRIVERS,
        value: "HwSchMode",
        field: None,
        on: 1,
        off: DwordState::Absent,
        needs_reboot: true,
        wiki: "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#disable-hardware-accelerated-gpu-scheduling",
        requires: Requires::GpuScheduling,
    },
    Toggle {
        id: "tdr_delay",
        title: "Extend GPU timeout (TDR delay)",
        summary: "Sets TdrDelay=10 seconds so long GPU work isn't reset as a hang.",
        category: Category::Driver,
        root: Root::LocalMachine,
        path: GRAPHICS_DRIVERS,
        value: "TdrDelay",
        field: None,
        on: 10,
        off: DwordState::Absent,
        needs_reboot: true,
        wiki: "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#extend-gpu-timeout-tdr-delay",
        requires: Requires::Any,
    },
    Toggle {
        id: "force_direct_flip",
        title: "Force fullscreen direct flip",
        summary: "Sets GameDVR_FSEBehaviorMode=2 for the current user so games use direct flip \
                  instead of fullscreen optimizations.",
        category: Category::Gaming,
        root: Root::CurrentUser,
        path: r"System\GameConfigStore",
        value: "GameDVR_FSEBehaviorMode",
        field: None,
        on: 2,
        off: DwordState::Set(0),
        needs_reboot: false,
        wiki: "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#force-fullscreen-direct-flip",
        requires: Requires::Any,
    },
    Toggle {
        id: "windowed_opt_off",
        title: "Disable optimizations for windowed games",
        summary: "Sets SwapEffectUpgradeEnable=0 in the per-user DirectX settings (Settings > \
                  Display > Graphics). Try it when windowed or borderless DX10/DX11 games \
                  stutter, tear or misbehave with overlays and capture tools. Auto HDR turns \
                  the optimizations back on.",
        category: Category::Gaming,
        root: Root::CurrentUser,
        path: DIRECTX_USER_GPU_PREFERENCES,
        value: "DirectXUserGlobalSettings",
        field: Some("SwapEffectUpgradeEnable"),
        on: 0,
        off: DwordState::Absent,
        needs_reboot: false,
        wiki: "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#disable-optimizations-for-windowed-games",
        requires: Requires::Build(22621, "Windows 11 22H2"),
    },
];

/// Per-user DirectX graphics settings (Settings > Display > Graphics).
pub const DIRECTX_USER_GPU_PREFERENCES: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

/// Reads one field of a DirectX settings string such as `SwapEffectUpgradeEnable=1;VRROptimizeEnable=0;`.
pub fn settings_field<'a>(settings: &'a str, name: &str) -> Option<&'a str> {
    settings
        .split(';')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}

/// Returns `settings` with field `name` set to `value`, or removed when `value` is
/// `None`. Every other field keeps its text and order; the result uses the
/// `Name=value;` form Windows writes.
pub fn with_settings_field(settings: &str, name: &str, value: Option<&str>) -> String {
    let mut out = String::new();
    let mut done = false;
    for part in settings.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let is_field = part
            .split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(name));
        if !is_field {
            out.push_str(part);
            out.push(';');
        } else if let (Some(v), false) = (value, done) {
            out.push_str(&format!("{name}={v};"));
            done = true;
        }
    }
    if let (Some(v), false) = (value, done) {
        out.push_str(&format!("{name}={v};"));
    }
    out
}

pub fn toggle(id: &str) -> &'static Toggle {
    TOGGLES
        .iter()
        .find(|t| t.id == id)
        .expect("unknown tweak id")
}

/// `GraphicsDrivers\TdrLevel` choices.
pub const TDR_LEVELS: &[(&str, DwordState)] = &[
    ("Windows default", DwordState::Absent),
    ("Off — no detection", DwordState::Set(0)),
    ("Bugcheck on timeout", DwordState::Set(1)),
    ("Recover to VGA", DwordState::Set(2)),
    ("Recover (driver default)", DwordState::Set(3)),
];
pub const TDR_LEVEL_WIKI: &str =
    "https://github.com/Softhe/tunekit/wiki/Graphics-fixes#gpu-timeout-detection-level";

/// The [`TDR_LEVELS`] entry for a stored `TdrLevel`, `None` for a value that
/// isn't one of them (so the UI can show it as is, and any choice changes it).
pub fn tdr_level_index(current: Option<u32>) -> Option<usize> {
    let state = current.map_or(DwordState::Absent, DwordState::Set);
    TDR_LEVELS.iter().position(|(_, s)| *s == state)
}

/// What a dropdown shows for a stored `TdrLevel`.
pub fn tdr_level_label(current: Option<u32>) -> String {
    match (tdr_level_index(current), current) {
        (Some(i), _) => TDR_LEVELS[i].0.to_string(),
        (None, Some(v)) => format!("Custom ({v})"),
        (None, None) => unreachable!("absent is the Windows default"),
    }
}

/// The stored `TdrLevel` value of a [`TDR_LEVELS`] entry.
pub fn tdr_level_value(index: usize) -> Option<u32> {
    match TDR_LEVELS.get(index).map(|(_, s)| *s) {
        Some(DwordState::Set(v)) => Some(v),
        _ => None,
    }
}

pub fn wiki_root() -> &'static str {
    WIKI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = TOGGLES.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), TOGGLES.len());
    }

    #[test]
    fn os_and_driver_requirements() {
        let windowed = toggle("windowed_opt_off");
        let hags = toggle("hags_off");
        let mpo = toggle("mpo");
        let p = |build, gpu| Platform {
            build,
            gpu_scheduling: gpu,
        };
        // Windows 10 21H2 (19044), driver without HAGS (e.g. VMware SVGA).
        let ltsc2021 = p(Some(19044), Some(false));
        assert_eq!(
            windowed.unsupported(&ltsc2021).as_deref(),
            Some("Needs Windows 11 22H2 or later")
        );
        assert_eq!(
            hags.unsupported(&ltsc2021).as_deref(),
            Some("Not supported by the GPU driver")
        );
        assert_eq!(mpo.unsupported(&ltsc2021), None);
        // Windows 10's dwmcore.dll never reads OverlayMinFPS; DisableOverlays is
        // read by dxgkrnl.sys on every checked build (19041 to 26200).
        assert_eq!(
            toggle("overlay_min_fps").unsupported(&ltsc2021).as_deref(),
            Some("Needs Windows 11 or later")
        );
        assert_eq!(toggle("disable_overlays").unsupported(&ltsc2021), None);
        // Windows 11 24H2 without HAGS: every overlay switch stays available.
        let ltsc2024 = p(Some(26100), Some(false));
        for id in [
            "mpo",
            "overlay_min_fps",
            "disable_overlays",
            "windowed_opt_off",
        ] {
            assert_eq!(toggle(id).unsupported(&ltsc2024), None, "{id}");
        }
        // Windows 10 1909: too old for HAGS whatever the driver reports.
        assert_eq!(
            hags.unsupported(&p(Some(18363), None)).as_deref(),
            Some("Needs Windows 10 2004 or later")
        );
        // Windows 11 24H2 with a HAGS-capable driver: everything available.
        let modern = p(Some(26100), Some(true));
        assert!(TOGGLES.iter().all(|t| t.unsupported(&modern).is_none()));
        // Exactly the minimum build counts as supported.
        assert_eq!(windowed.unsupported(&p(Some(22621), None)), None);
        // Unknown build or driver support never blocks a tweak.
        assert!(
            TOGGLES
                .iter()
                .all(|t| t.unsupported(&Platform::default()).is_none())
        );
    }

    #[test]
    fn gpu_scheduling_answers() {
        let c = |v: &[Option<bool>]| combine_gpu_scheduling(v.iter().copied());
        assert_eq!(c(&[]), None);
        assert_eq!(c(&[Some(false)]), Some(false));
        assert_eq!(c(&[Some(false), Some(false)]), Some(false));
        assert_eq!(c(&[Some(true)]), Some(true));
        // Mixed: any capable adapter wins, even next to a failed query.
        assert_eq!(c(&[Some(false), Some(true)]), Some(true));
        assert_eq!(c(&[None, Some(true)]), Some(true));
        // A failed query (driver reset…) is unknown, never "unsupported".
        assert_eq!(c(&[None]), None);
        assert_eq!(c(&[Some(false), None]), None);
    }

    #[test]
    fn hags_semantics() {
        let t = toggle("hags_off");
        assert!(t.is_on(Some(1)));
        assert!(!t.is_on(Some(2)));
        assert!(!t.is_on(None));
        assert_eq!(t.target(false), DwordState::Absent);
    }

    #[test]
    fn off_restores_prior_state() {
        let t = toggle("hags_off");
        // Value was absent before the tweak: turning it off deletes it again.
        assert_eq!(t.off_target(decode_prior("absent")), DwordState::Absent);
        // HAGS was explicitly on (2): restore 2.
        assert_eq!(t.off_target(decode_prior("2")), DwordState::Set(2));
        // Nothing saved, or the saved state equals the tweak itself: fall back.
        assert_eq!(t.off_target(None), DwordState::Absent);
        assert_eq!(t.off_target(Some(DwordState::Set(1))), DwordState::Absent);
        let fse = toggle("force_direct_flip");
        assert_eq!(fse.off_target(decode_prior("garbage")), DwordState::Set(0));
    }

    #[test]
    fn turning_on_backs_up_the_value_it_replaces() {
        let t = toggle("hags_off");
        assert_eq!(t.backup(None, true), Backup::Save("absent".into()));
        // Turned on over "absent", then set to 2 in Windows Settings: turning it on
        // again must save the 2, whatever was saved the first time.
        let Backup::Save(saved) = t.backup(Some(2), true) else {
            panic!("a changed value must be backed up again");
        };
        assert_eq!(t.off_target(decode_prior(&saved)), DwordState::Set(2));
        // Already applied: the earlier backup is still the right one.
        assert_eq!(t.backup(Some(1), true), Backup::Keep);
        // A value that can't be restored is never overwritten.
        assert_eq!(t.backup(None, false), Backup::Refuse);
        assert_eq!(t.backup(Some(2), false), Backup::Refuse);
    }

    #[test]
    fn prior_round_trip() {
        for v in [None, Some(0), Some(2), Some(u32::MAX)] {
            let want = v.map_or(DwordState::Absent, DwordState::Set);
            assert_eq!(decode_prior(&encode_prior(v)), Some(want));
        }
    }

    #[test]
    fn settings_string_fields() {
        let s = "AutoHDREnable=1;SwapEffectUpgradeEnable=1;VRROptimizeEnable=0;";
        assert_eq!(settings_field(s, "SwapEffectUpgradeEnable"), Some("1"));
        assert_eq!(settings_field(s, "swapeffectupgradeenable"), Some("1"));
        assert_eq!(settings_field(s, "Missing"), None);
        assert_eq!(settings_field("", "X"), None);
        // Replaced in place; neighbours untouched.
        assert_eq!(
            with_settings_field(s, "SwapEffectUpgradeEnable", Some("0")),
            "AutoHDREnable=1;SwapEffectUpgradeEnable=0;VRROptimizeEnable=0;"
        );
        // Removed.
        assert_eq!(
            with_settings_field(s, "SwapEffectUpgradeEnable", None),
            "AutoHDREnable=1;VRROptimizeEnable=0;"
        );
        // Appended, also to an empty string or one without a trailing ';'.
        assert_eq!(
            with_settings_field("VRROptimizeEnable=0", "SwapEffectUpgradeEnable", Some("0")),
            "VRROptimizeEnable=0;SwapEffectUpgradeEnable=0;"
        );
        assert_eq!(
            with_settings_field("", "SwapEffectUpgradeEnable", Some("0")),
            "SwapEffectUpgradeEnable=0;"
        );
        assert_eq!(
            with_settings_field(
                "SwapEffectUpgradeEnable=0;",
                "SwapEffectUpgradeEnable",
                None
            ),
            ""
        );
        // Duplicates collapse to one.
        assert_eq!(
            with_settings_field("A=1;A=2;B=3;", "A", Some("0")),
            "A=0;B=3;"
        );
    }

    #[test]
    fn windowed_optimizations_toggle() {
        let t = toggle("windowed_opt_off");
        assert!(t.is_on(Some(0)));
        assert!(!t.is_on(Some(1)));
        assert!(!t.is_on(None));
        // Restores an explicit "on" the user had before.
        assert_eq!(t.off_target(decode_prior("1")), DwordState::Set(1));
        assert_eq!(t.off_target(decode_prior("absent")), DwordState::Absent);
    }

    #[test]
    fn tdr_levels() {
        assert_eq!(tdr_level_index(None), Some(0));
        assert_eq!(tdr_level_index(Some(0)), Some(1));
        assert_eq!(tdr_level_index(Some(3)), Some(4));
        // An unlisted value isn't shown as "Windows default", which would make
        // choosing that entry a no-op that leaves the value in place.
        assert_eq!(tdr_level_index(Some(99)), None);
        assert_eq!(tdr_level_label(Some(99)), "Custom (99)");
        assert_eq!(tdr_level_label(None), "Windows default");
        assert_eq!(tdr_level_value(0), None);
        assert_eq!(tdr_level_value(2), Some(1));
        for i in 0..TDR_LEVELS.len() {
            assert_eq!(tdr_level_index(tdr_level_value(i)), Some(i));
        }
    }
}
