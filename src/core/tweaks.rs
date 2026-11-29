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
        on: 2,
        off: DwordState::Set(0),
        needs_reboot: false,
        wiki: "https://github.com/RedDot-3ND7355/MPO-GPU-FIX/wiki/Force-Direct-Flip",
    },
];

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
    fn tdr_levels() {
        assert_eq!(tdr_level_index(None), 0);
        assert_eq!(tdr_level_index(Some(0)), 1);
        assert_eq!(tdr_level_index(Some(3)), 4);
        assert_eq!(tdr_level_index(Some(99)), 0);
    }
}
