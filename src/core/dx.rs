//! AMD D3D user-mode driver selection ("DX Navi switch").
//!
//! AMD drivers ship two D3D9 UMDs (`atiumd*` legacy, `amdxn*` Navi) and two
//! D3D11 UMDs (`atidxx*` legacy, `amdxx*` Navi). The class profile's
//! `D3DVendorName` (64-bit) and `D3DVendorNameWow` (32-bit) REG_MULTI_SZ values
//! hold four paths: entries 0-1 select the D3D9 UMD, entries 2-3 the D3D11 UMD.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DxProfile {
    /// Legacy D3D9 + legacy D3D11.
    Regular,
    /// Legacy D3D9 + Navi D3D11.
    NaviDx11,
    /// Navi D3D9 + legacy D3D11.
    NaviDx9,
    /// Navi D3D9 + Navi D3D11.
    FullNavi,
}

impl DxProfile {
    pub const ALL: [DxProfile; 4] = [
        DxProfile::Regular,
        DxProfile::NaviDx11,
        DxProfile::NaviDx9,
        DxProfile::FullNavi,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DxProfile::Regular => "Regular DX9 + Regular DX11",
            DxProfile::NaviDx11 => "Regular DX9 + Navi DX11",
            DxProfile::NaviDx9 => "Navi DX9 + Regular DX11",
            DxProfile::FullNavi => "Navi DX9 + Navi DX11",
        }
    }

    pub fn navi_dx9(self) -> bool {
        matches!(self, DxProfile::NaviDx9 | DxProfile::FullNavi)
    }

    pub fn navi_dx11(self) -> bool {
        matches!(self, DxProfile::NaviDx11 | DxProfile::FullNavi)
    }

    fn from_flags(dx9: bool, dx11: bool) -> Self {
        match (dx9, dx11) {
            (false, false) => DxProfile::Regular,
            (false, true) => DxProfile::NaviDx11,
            (true, false) => DxProfile::NaviDx9,
            (true, true) => DxProfile::FullNavi,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bitness {
    X64,
    X86,
}

struct Dlls {
    dx9_regular: &'static str,
    dx9_navi: &'static str,
    dx11_regular: &'static str,
    dx11_navi: &'static str,
}

const fn dlls(b: Bitness) -> Dlls {
    match b {
        Bitness::X64 => Dlls {
            dx9_regular: "atiumd64.dll",
            dx9_navi: "amdxn64.dll",
            dx11_regular: "atidxx64.dll",
            dx11_navi: "amdxx64.dll",
        },
        Bitness::X86 => Dlls {
            dx9_regular: "atiumdag.dll",
            dx9_navi: "amdxn32.dll",
            dx11_regular: "atidxx32.dll",
            dx11_navi: "amdxx32.dll",
        },
    }
}

fn contains_ci(s: &str, needle: &str) -> bool {
    s.to_ascii_lowercase().contains(needle)
}

fn replace_ci(s: &str, from: &str, to: &str) -> String {
    let lower = s.to_ascii_lowercase();
    match lower.find(from) {
        Some(pos) => format!("{}{}{}", &s[..pos], to, &s[pos + from.len()..]),
        None => s.to_string(),
    }
}

fn side_flags(values: &[String], b: Bitness) -> Option<(bool, bool)> {
    if values.len() < 4 {
        return None;
    }
    let d = dlls(b);
    let dx9 = if contains_ci(&values[0], d.dx9_navi) {
        true
    } else if contains_ci(&values[0], d.dx9_regular) {
        false
    } else {
        return None;
    };
    let dx11 = if contains_ci(&values[3], d.dx11_navi) {
        true
    } else if contains_ci(&values[3], d.dx11_regular) {
        false
    } else {
        return None;
    };
    Some((dx9, dx11))
}

/// Current profile, if both value sets agree on a known combination.
pub fn detect(x64: &[String], x86: &[String]) -> Option<DxProfile> {
    let a = side_flags(x64, Bitness::X64)?;
    let b = side_flags(x86, Bitness::X86)?;
    (a == b).then(|| DxProfile::from_flags(a.0, a.1))
}

/// `dir\file` next to `p` (registry paths always use backslashes).
fn sibling(p: &str, file: &str) -> std::path::PathBuf {
    match p.rfind(['\\', '/']) {
        Some(i) => format!("{}\\{file}", &p[..i]).into(),
        None => file.into(),
    }
}

/// Which profiles have all four UMD files present next to the current ones.
pub fn availability(x64: &[String], x86: &[String], exists: impl Fn(&Path) -> bool) -> [bool; 4] {
    let mut out = [false; 4];
    if x64.len() < 4 || x86.len() < 4 {
        return out;
    }
    let (d64, d32) = (dlls(Bitness::X64), dlls(Bitness::X86));
    for (i, p) in DxProfile::ALL.iter().enumerate() {
        let (n9_64, n11_64, n9_32, n11_32) = (
            if p.navi_dx9() {
                d64.dx9_navi
            } else {
                d64.dx9_regular
            },
            if p.navi_dx11() {
                d64.dx11_navi
            } else {
                d64.dx11_regular
            },
            if p.navi_dx9() {
                d32.dx9_navi
            } else {
                d32.dx9_regular
            },
            if p.navi_dx11() {
                d32.dx11_navi
            } else {
                d32.dx11_regular
            },
        );
        out[i] = exists(&sibling(&x64[0], n9_64))
            && exists(&sibling(&x64[3], n11_64))
            && exists(&sibling(&x86[0], n9_32))
            && exists(&sibling(&x86[3], n11_32));
    }
    out
}

/// Rewrite one value set to select `target`. Returns `None` (keep original) if
/// the result would reference files that don't exist or the input is malformed.
pub fn rewrite(
    values: &[String],
    b: Bitness,
    target: DxProfile,
    exists: impl Fn(&Path) -> bool,
) -> Option<Vec<String>> {
    if values.len() < 4 {
        return None;
    }
    let d = dlls(b);
    let mut out = values.to_vec();
    for (i, v) in out.iter_mut().enumerate().take(4) {
        let (regular, navi, want_navi) = if i < 2 {
            (d.dx9_regular, d.dx9_navi, target.navi_dx9())
        } else {
            (d.dx11_regular, d.dx11_navi, target.navi_dx11())
        };
        *v = if want_navi {
            replace_ci(v, regular, navi)
        } else {
            replace_ci(v, navi, regular)
        };
    }
    out.iter()
        .take(4)
        .all(|p| exists(Path::new(p)))
        .then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = r"C:\Windows\System32\DriverStore\FileRepository\u0400000.inf_amd64_x";

    fn set(dx9: &str, dx11: &str) -> Vec<String> {
        vec![
            format!(r"{DIR}\{dx9}"),
            format!(r"{DIR}\{dx9}"),
            format!(r"{DIR}\{dx11}"),
            format!(r"{DIR}\{dx11}"),
        ]
    }

    #[test]
    fn detects_profiles() {
        assert_eq!(
            detect(
                &set("atiumd64.dll", "atidxx64.dll"),
                &set("atiumdag.dll", "atidxx32.dll")
            ),
            Some(DxProfile::Regular)
        );
        assert_eq!(
            detect(
                &set("amdxn64.dll", "amdxx64.dll"),
                &set("amdxn32.dll", "amdxx32.dll")
            ),
            Some(DxProfile::FullNavi)
        );
        assert_eq!(
            detect(
                &set("atiumd64.dll", "amdxx64.dll"),
                &set("atiumdag.dll", "amdxx32.dll")
            ),
            Some(DxProfile::NaviDx11)
        );
        // Mismatched 32/64-bit halves are reported as unknown.
        assert_eq!(
            detect(
                &set("amdxn64.dll", "amdxx64.dll"),
                &set("atiumdag.dll", "amdxx32.dll")
            ),
            None
        );
    }

    #[test]
    fn rewrite_round_trips_every_pair() {
        let all = |_: &Path| true;
        for from in DxProfile::ALL {
            for to in DxProfile::ALL {
                let x64 = set(
                    if from.navi_dx9() {
                        "amdxn64.dll"
                    } else {
                        "atiumd64.dll"
                    },
                    if from.navi_dx11() {
                        "amdxx64.dll"
                    } else {
                        "atidxx64.dll"
                    },
                );
                let x86 = set(
                    if from.navi_dx9() {
                        "amdxn32.dll"
                    } else {
                        "atiumdag.dll"
                    },
                    if from.navi_dx11() {
                        "amdxx32.dll"
                    } else {
                        "atidxx32.dll"
                    },
                );
                let n64 = rewrite(&x64, Bitness::X64, to, all).unwrap();
                let n86 = rewrite(&x86, Bitness::X86, to, all).unwrap();
                assert_eq!(detect(&n64, &n86), Some(to), "{from:?} -> {to:?}");
            }
        }
    }

    #[test]
    fn rewrite_refuses_missing_files() {
        let x64 = set("atiumd64.dll", "atidxx64.dll");
        let only_legacy = |p: &Path| !p.to_string_lossy().contains("amdx");
        assert!(rewrite(&x64, Bitness::X64, DxProfile::FullNavi, only_legacy).is_none());
        assert!(rewrite(&x64, Bitness::X64, DxProfile::Regular, only_legacy).is_some());
    }

    #[test]
    fn availability_checks_directories() {
        let x64 = set("atiumd64.dll", "atidxx64.dll");
        let x86 = set("atiumdag.dll", "atidxx32.dll");
        let avail = availability(&x64, &x86, |p| !p.to_string_lossy().contains("amdxn"));
        assert_eq!(avail, [true, true, false, false]);
    }

    #[test]
    fn short_arrays_are_rejected() {
        assert!(detect(&[], &[]).is_none());
        assert!(rewrite(&["a".into()], Bitness::X64, DxProfile::Regular, |_| true).is_none());
    }
}
