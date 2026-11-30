//! Declarative registry tweaks (from MPO-GPU-FIX). Each tweak describes where it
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
}

impl Toggle {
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
const WIKI: &str = "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki";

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
        wiki: "https://github.com/RedDot-3ND7355/AMD-GPU-FIX/wiki/MPO",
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
        wiki: "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/OverlayMinFPS",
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
        wiki: "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/Disable-Overlays",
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
        wiki: "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/HAGS",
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
        wiki: "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/TDR",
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
        wiki: "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/Force-Direct-Flip",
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
        wiki: "https://support.microsoft.com/topic/3f006843-2c7e-4ed0-9a5e-f9389e535952",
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
pub const TDR_LEVEL_WIKI: &str = "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/TDRLevel";

pub fn tdr_level_index(current: Option<u32>) -> usize {
    TDR_LEVELS
        .iter()
        .position(|(_, s)| *s == current.map_or(DwordState::Absent, DwordState::Set))
        .unwrap_or(0)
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
        assert_eq!(tdr_level_index(None), 0);
        assert_eq!(tdr_level_index(Some(0)), 1);
        assert_eq!(tdr_level_index(Some(3)), 4);
        assert_eq!(tdr_level_index(Some(99)), 0);
    }
}
