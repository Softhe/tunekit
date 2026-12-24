//! Program compatibility layers (`AppCompatFlags\Layers`) parsing and formatting.
//! Unknown flags are preserved so editing an entry never drops data.

pub const COMPAT_PATH: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";

pub struct Group {
    pub label: &'static str,
    pub options: &'static [(&'static str, &'static str)],
}

/// Option groups; at most one flag per group is active.
pub const GROUPS: &[Group] = &[
    Group {
        label: "Disable fullscreen optimizations",
        options: &[("DISABLEDXMAXIMIZEDWINDOWEDMODE", "On")],
    },
    Group {
        label: "Run as administrator",
        options: &[("RUNASADMIN", "On")],
    },
    Group {
        label: "640 × 480 resolution",
        options: &[("640X480", "On")],
    },
    Group {
        label: "Program DPI",
        // As written by the Properties dialog: "I signed in to Windows" is
        // FORCEOFF, "I open this program" is FORCEON.
        options: &[
            ("PERPROCESSSYSTEMDPIFORCEOFF", "At sign-in"),
            ("PERPROCESSSYSTEMDPIFORCEON", "At app start"),
        ],
    },
    Group {
        label: "High DPI scaling override",
        options: &[
            ("HIGHDPIAWARE", "Application"),
            ("DPIUNAWARE", "System"),
            ("GDIDPISCALING DPIUNAWARE", "System (Enhanced)"),
        ],
    },
    Group {
        label: "Reduced color (8-bit)",
        options: &[("256COLOR", "On")],
    },
    Group {
        label: "Reduced color (16-bit)",
        options: &[("16BITCOLOR", "On")],
    },
    Group {
        label: "Use legacy display ICC color management",
        options: &[("TRANSFORMLEGACYCOLORMANAGED", "On")],
    },
    Group {
        label: "Compatibility mode",
        options: &[
            ("WIN95", "Windows 95"),
            ("WIN98", "Windows 98 / ME"),
            ("WINXPSP2", "Windows XP SP2"),
            ("WINXPSP3", "Windows XP SP3"),
            ("VISTARTM", "Windows Vista"),
            ("VISTASP1", "Windows Vista SP1"),
            ("VISTASP2", "Windows Vista SP2"),
            ("WIN7RTM", "Windows 7"),
            ("WIN8RTM", "Windows 8"),
        ],
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layers {
    /// Leading `~` marker (written by the Properties dialog).
    pub tilde: bool,
    /// Selected flag per group in [`GROUPS`].
    pub selected: Vec<Option<&'static str>>,
    /// Flags kept verbatim: ones we don't model, and a second flag of a group that
    /// already has one (such as `WIN8RTM` after `WIN7RTM`), which the UI can't show.
    pub extra: Vec<String>,
}

/// The group a flag belongs to, and its canonical spelling.
fn group_of(flag: &str) -> Option<(usize, &'static str)> {
    GROUPS.iter().enumerate().find_map(|(gi, g)| {
        g.options
            .iter()
            .find(|(f, _)| f.eq_ignore_ascii_case(flag))
            .map(|(f, _)| (gi, *f))
    })
}

impl Layers {
    pub fn parse(value: &str) -> Self {
        let mut out = Layers {
            selected: vec![None; GROUPS.len()],
            ..Default::default()
        };
        let tokens: Vec<&str> = value.split_whitespace().collect();
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i];
            // The one two-word flag.
            if t.eq_ignore_ascii_case("GDIDPISCALING")
                && tokens
                    .get(i + 1)
                    .is_some_and(|n| n.eq_ignore_ascii_case("DPIUNAWARE"))
            {
                out.add_flag(&format!("{t} {}", tokens[i + 1]));
                i += 2;
                continue;
            }
            if t == "~" {
                out.tilde = true;
            } else {
                out.add_flag(t);
            }
            i += 1;
        }
        out
    }

    /// Selects a parsed flag in its group. A flag that is unknown, or whose group
    /// already has a different flag, goes to [`Layers::extra`] so it isn't lost.
    fn add_flag(&mut self, flag: &str) {
        match group_of(flag) {
            Some((gi, f)) if self.selected[gi].is_none() => self.selected[gi] = Some(f),
            // The same flag twice means nothing more than once.
            Some((gi, f)) if self.selected[gi] == Some(f) => {}
            _ => self.extra.push(flag.to_string()),
        }
    }

    /// Sets group `gi` to `flag` (or off), as the user chose it. Other flags of the
    /// same group kept in [`Layers::extra`] are dropped, since they would conflict.
    pub fn select(&mut self, gi: usize, flag: Option<&'static str>) {
        self.selected[gi] = flag;
        self.extra
            .retain(|x| group_of(x).is_none_or(|(group, _)| group != gi));
    }

    /// Whether any flag is set. Without one there is nothing to store: a value of
    /// just `~` changes nothing, so the entry is removed rather than written.
    pub fn has_flags(&self) -> bool {
        self.selected.iter().any(Option::is_some) || !self.extra.is_empty()
    }

    pub fn to_value(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.tilde {
            parts.push("~");
        }
        parts.extend(self.selected.iter().flatten().copied());
        parts.extend(self.extra.iter().map(String::as_str));
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_preserves_unknown() {
        let l = Layers::parse("~ RUNASADMIN GDIDPISCALING DPIUNAWARE WIN7RTM FOOBAR");
        assert!(l.tilde);
        assert_eq!(l.selected[1], Some("RUNASADMIN"));
        assert_eq!(l.selected[4], Some("GDIDPISCALING DPIUNAWARE"));
        assert_eq!(l.selected[8], Some("WIN7RTM"));
        assert_eq!(l.extra, vec!["FOOBAR".to_string()]);
        assert_eq!(
            l.to_value(),
            "~ RUNASADMIN GDIDPISCALING DPIUNAWARE WIN7RTM FOOBAR"
        );
    }

    #[test]
    fn keeps_second_flag_of_a_group() {
        // Two compatibility modes, two DPI overrides: the first is shown, the second
        // is kept rather than dropped on the next write.
        let l = Layers::parse("~ WIN7RTM WIN8RTM HIGHDPIAWARE gdidpiscaling dpiunaware");
        assert_eq!(l.selected[8], Some("WIN7RTM"));
        assert_eq!(l.selected[4], Some("HIGHDPIAWARE"));
        assert_eq!(l.extra, vec!["WIN8RTM", "gdidpiscaling dpiunaware"]);
        assert_eq!(
            l.to_value(),
            "~ HIGHDPIAWARE WIN7RTM WIN8RTM gdidpiscaling dpiunaware"
        );
        // A repeated flag collapses to one.
        let l = Layers::parse("RUNASADMIN runasadmin");
        assert!(l.extra.is_empty());
        assert_eq!(l.to_value(), "RUNASADMIN");
    }

    #[test]
    fn choosing_a_flag_replaces_conflicting_kept_ones() {
        let mut l = Layers::parse("WIN7RTM WIN8RTM HIGHDPIAWARE DPIUNAWARE FOOBAR");
        l.select(8, Some("WIN8RTM"));
        assert_eq!(l.selected[8], Some("WIN8RTM"));
        assert_eq!(l.extra, vec!["DPIUNAWARE", "FOOBAR"]);
        l.select(4, None);
        assert_eq!(l.selected[4], None);
        assert_eq!(l.extra, vec!["FOOBAR"]);
        assert_eq!(l.to_value(), "WIN8RTM FOOBAR");
    }

    #[test]
    fn program_dpi_labels_match_the_properties_dialog() {
        let group = GROUPS.iter().find(|g| g.label == "Program DPI").unwrap();
        let label = |flag| group.options.iter().find(|o| o.0 == flag).unwrap().1;
        assert_eq!(label("PERPROCESSSYSTEMDPIFORCEOFF"), "At sign-in");
        assert_eq!(label("PERPROCESSSYSTEMDPIFORCEON"), "At app start");
    }

    #[test]
    fn empty_round_trip() {
        assert_eq!(Layers::parse("").to_value(), "");
    }

    #[test]
    fn flags_present() {
        assert!(!Layers::parse("").has_flags());
        assert!(!Layers::parse("~").has_flags());
        assert!(Layers::parse("~ RUNASADMIN").has_flags());
        assert!(Layers::parse("FOOBAR").has_flags());
        let mut l = Layers::parse("~ RUNASADMIN");
        l.select(1, None);
        assert!(!l.has_flags());
    }
}
