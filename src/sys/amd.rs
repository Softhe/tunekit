//! AMD driver settings stored in display class profiles: ULPS, shader cache and
//! D3D UMD selection, plus the legacy RadeonSettings.exe conflict.

use super::devices::DISPLAY_CLASS_KEY;
use super::registry as reg;
use crate::core::dx::{self, Bitness, DxProfile};
pub use crate::core::model::{DxStatus, DxSwitch, ShaderCacheStatus, UlpsState};
use crate::core::shader_cache::{self, ShaderCache, Stored};
use crate::core::tweaks::Root::LocalMachine as HKLM;
use std::io;
use std::path::{Path, PathBuf};
use winreg::enums::{REG_BINARY, REG_SZ};

const CLASS_GUID_PATH: &str = r"Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
/// AMD writes some settings to both control sets; CurrentControlSet usually
/// aliases ControlSet001 but not always (e.g. after last-known-good boots).
const CONTROL_SETS: [&str; 2] = [r"SYSTEM\CurrentControlSet", r"SYSTEM\ControlSet001"];

/// Whether ControlSet001 is a separate control set from CurrentControlSet.
/// Usually it isn't (`Select\Current` is 1); counting it again would list,
/// count and write every profile twice. Unknown counts as separate.
fn control_set_001_is_separate() -> bool {
    reg::dword(HKLM, r"SYSTEM\Select", "Current")
        .ok()
        .flatten()
        .is_none_or(|current| current != 1)
}

/// Full registry paths of AMD class profiles (`...\Class\{guid}\0000`).
pub fn amd_profiles(all_control_sets: bool) -> Vec<String> {
    let sets = if all_control_sets && control_set_001_is_separate() {
        &CONTROL_SETS[..]
    } else {
        &CONTROL_SETS[..1]
    };
    let mut out = Vec::new();
    for set in sets {
        let base = format!(r"{set}\{CLASS_GUID_PATH}");
        for sub in reg::subkeys(HKLM, &base).unwrap_or_default() {
            if sub.len() != 4 || !sub.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let path = format!(r"{base}\{sub}");
            if is_amd_profile(&path) {
                out.push(path);
            }
        }
    }
    out
}

fn is_amd_profile(path: &str) -> bool {
    let matching = reg::string(HKLM, path, "MatchingDeviceId")
        .ok()
        .flatten()
        .unwrap_or_default();
    let provider = reg::string(HKLM, path, "ProviderName")
        .ok()
        .flatten()
        .unwrap_or_default();
    let matching = matching.to_ascii_lowercase();
    let provider = provider.to_ascii_lowercase();
    let amd = matching.contains("ven_1002")
        || provider.contains("advanced micro devices")
        || provider.starts_with("amd")
        || provider.starts_with("ati");
    amd && reg::key_exists(HKLM, &format!(r"{path}\UMD"))
}

// ---------------------------------------------------------------- ULPS

pub fn ulps_state() -> UlpsState {
    let values: Vec<u32> = amd_profiles(true)
        .iter()
        .filter_map(|p| reg::dword(HKLM, p, "EnableUlps").ok().flatten())
        .collect();
    if values.is_empty() {
        UlpsState::NotApplicable
    } else if values.contains(&0) {
        UlpsState::Disabled
    } else {
        UlpsState::Enabled
    }
}

/// Writes EnableUlps (and the EnableUlps_NA string mirror AMD uses to restore it)
/// only where the driver already defines them.
///
/// A profile that can't be read or written doesn't stop the others, so all of
/// them end up in the same state where possible. Fails if any profile failed:
/// a partly applied change must not be reported as done.
pub fn set_ulps(enabled: bool) -> io::Result<usize> {
    let profiles = amd_profiles(true);
    let mut changed = 0;
    let mut failures = Vec::new();
    for p in &profiles {
        let index = p.rsplit_once('\\').map_or(p.as_str(), |(_, i)| i);
        let mut fail = |what: &str, e: io::Error| failures.push(format!("{index} {what}: {e}"));
        match reg::raw(HKLM, p, "EnableUlps") {
            Ok(Some(_)) => match reg::set_dword(HKLM, p, "EnableUlps", u32::from(enabled)) {
                Ok(()) => changed += 1,
                Err(e) => fail("EnableUlps", e),
            },
            Ok(None) => {}
            Err(e) => fail("EnableUlps", e),
        }
        let na = if enabled { "1" } else { "0" };
        match reg::raw(HKLM, p, "EnableUlps_NA") {
            Ok(Some(_)) => {
                if let Err(e) = reg::set_string(HKLM, p, "EnableUlps_NA", na) {
                    fail("EnableUlps_NA", e);
                }
            }
            Ok(None) => {}
            Err(e) => fail("EnableUlps_NA", e),
        }
    }
    if failures.is_empty() {
        Ok(changed)
    } else {
        Err(io::Error::other(format!(
            "changed {changed} of {} profile(s); failed: {}",
            profiles.len(),
            failures.join("; ")
        )))
    }
}

// ---------------------------------------------------------- Shader cache

fn stored(path: &str) -> io::Result<Stored> {
    Ok(
        match reg::raw(HKLM, &format!(r"{path}\UMD"), "ShaderCache")? {
            None => Stored::Missing,
            Some(v) if v.vtype == REG_BINARY => Stored::Binary(v.bytes.into_owned()),
            Some(v) if v.vtype == REG_SZ => Stored::String(reg::decode_sz(&v.bytes)),
            Some(v) => Stored::Other {
                reg_type: v.vtype as u32,
            },
        },
    )
}

pub fn shader_cache_status() -> io::Result<Option<ShaderCacheStatus>> {
    let profiles = amd_profiles(true);
    let Some(first) = profiles.first() else {
        return Ok(None);
    };
    Ok(Some(ShaderCacheStatus {
        profiles: profiles.len(),
        current: shader_cache::decode(&stored(first)?),
    }))
}

fn write_shader_cache(path: &str, v: &Stored) -> io::Result<()> {
    let umd = format!(r"{path}\UMD");
    match v {
        Stored::String(s) => reg::set_string(HKLM, &umd, "ShaderCache", s),
        Stored::Binary(b) => reg::set_binary(HKLM, &umd, "ShaderCache", b),
        Stored::Missing => reg::delete_value(HKLM, &umd, "ShaderCache"),
        Stored::Other { reg_type } => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("can't write a ShaderCache value of registry type {reg_type}"),
        )),
    }
}

fn profile_index(path: &str) -> &str {
    path.rsplit_once('\\').map_or(path, |(_, i)| i)
}

/// Sets the shader cache on every AMD profile, or on none: every profile is read
/// before anything is written, and if one write fails the profiles already
/// written get their previous value back.
pub fn set_shader_cache(mode: ShaderCache) -> io::Result<()> {
    let profiles = amd_profiles(true)
        .into_iter()
        .map(|p| stored(&p).map(|s| (p, s)))
        .collect::<io::Result<Vec<_>>>()?;
    for (i, (p, prior)) in profiles.iter().enumerate() {
        if let Err(e) = write_shader_cache(p, &shader_cache::encode(mode, prior)) {
            let undone = profiles[..i]
                .iter()
                .all(|(p, prior)| write_shader_cache(p, prior).is_ok());
            return Err(io::Error::new(
                e.kind(),
                format!(
                    "profile {}: {e}; {}",
                    profile_index(p),
                    if undone {
                        "nothing was changed"
                    } else {
                        "some profiles could not be set back and may differ"
                    }
                ),
            ));
        }
    }
    Ok(())
}

// ------------------------------------------------------------ DX / Navi

fn vendor_names(path: &str) -> Option<(Vec<String>, Vec<String>)> {
    let x64 = reg::multi_string(HKLM, path, "D3DVendorName")
        .ok()
        .flatten()?;
    let x86 = reg::multi_string(HKLM, path, "D3DVendorNameWow")
        .ok()
        .flatten()?;
    Some((x64, x86))
}

fn exists(p: &Path) -> bool {
    p.is_file()
}

pub fn dx_status() -> Option<DxStatus> {
    let profiles: Vec<String> = amd_profiles(false)
        .into_iter()
        .filter(|p| vendor_names(p).is_some_and(|(a, b)| a.len() >= 4 && b.len() >= 4))
        .collect();
    let (x64, x86) = vendor_names(profiles.first()?)?;
    Some(DxStatus {
        current: dx::detect(&x64, &x86),
        available: dx::availability(&x64, &x86, exists),
        profiles,
    })
}

/// Writes both driver lists of one profile, or neither: if the 64-bit list
/// can't be written, the 32-bit list written first gets its old value back.
fn write_vendor_names(
    p: &str,
    (n64, n86): (&[String], &[String]),
    old86: &[String],
) -> io::Result<()> {
    reg::set_multi_string(HKLM, p, "D3DVendorNameWow", n86)?;
    if let Err(e) = reg::set_multi_string(HKLM, p, "D3DVendorName", n64) {
        return Err(
            match reg::set_multi_string(HKLM, p, "D3DVendorNameWow", old86) {
                Ok(()) => e,
                Err(e2) => io::Error::new(
                    e.kind(),
                    format!("{e}; setting the 32-bit driver back also failed ({e2})"),
                ),
            },
        );
    }
    Ok(())
}

/// Applies `target` to every AMD profile. Reports the class profile indices
/// (`0000`, ...) that changed so the caller can restart those adapters, even
/// when a later profile fails.
pub fn set_dx_profile(target: DxProfile) -> DxSwitch {
    let mut out = DxSwitch::default();
    for p in dx_status().map(|s| s.profiles).unwrap_or_default() {
        let Some((x64, x86)) = vendor_names(&p) else {
            continue;
        };
        let (Some(n64), Some(n86)) = (
            dx::rewrite(&x64, Bitness::X64, target, exists),
            dx::rewrite(&x86, Bitness::X86, target, exists),
        ) else {
            continue;
        };
        if n64 == x64 && n86 == x86 {
            continue;
        }
        if let Err(e) = write_vendor_names(&p, (&n64, &n86), &x86) {
            out.error = Some(io::Error::new(
                e.kind(),
                format!("profile {}: {e}", profile_index(&p)),
            ));
            break;
        }
        out.changed.push(profile_index(&p).to_string());
    }
    out
}

/// The class profile path for a `{guid}\NNNN` driver key in CurrentControlSet.
pub fn profile_path(driver_key: &str) -> Option<String> {
    driver_key
        .rsplit_once('\\')
        .map(|(_, idx)| format!(r"{DISPLAY_CLASS_KEY}\{idx}"))
}

// ---------------------------------------------------- RadeonSettings conflict

/// `Program Files\AMD\CNext\CNext`, on whichever drive Windows is installed.
/// The folder comes from the (admin-only) registry, not `%ProgramFiles%`: this
/// path is renamed with administrator rights, and the environment TuneKit
/// inherits can be set by any program the user runs.
fn cnext() -> PathBuf {
    reg::string(
        HKLM,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion",
        "ProgramFilesDir",
    )
    .ok()
    .flatten()
    .filter(|s| !s.is_empty())
    .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from)
    .join(r"AMD\CNext\CNext")
}

/// True if both modern RadeonSoftware.exe and the legacy RadeonSettings.exe are
/// installed; the old panel fights Adrenalin over registry values.
pub fn legacy_radeon_settings_present() -> bool {
    let dir = cnext();
    dir.join("RadeonSoftware.exe").is_file() && dir.join("RadeonSettings.exe").is_file()
}

/// Stops the legacy panel and renames it to `.bak`.
pub fn neutralize_legacy_radeon_settings() -> io::Result<()> {
    let dir = cnext();
    let old = dir.join("RadeonSettings.exe");
    let backup = dir.join("RadeonSettings.exe.bak");
    if backup.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} already exists; remove it first", backup.display()),
        ));
    }
    super::shell::kill_process_by_name("RadeonSettings.exe");
    std::fs::rename(old, backup)
}
