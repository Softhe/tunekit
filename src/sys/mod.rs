//! Windows system access. Every function here touches the live system.

pub mod amd;
pub mod devices;
pub mod display;
pub mod irq;
pub mod memory;
mod platform;
pub mod policy;
pub mod power;
pub mod registry;
pub mod shell;

use crate::core::gpu::GpuSummary;
use crate::core::tweaks::{self, DwordState, Toggle};
use std::io;
use std::path::PathBuf;

/// NUL-terminated UTF-16.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub use platform::platform;

/// Reads a directory path from a `Get*DirectoryW`-style call.
fn os_dir(get: unsafe extern "system" fn(*mut u16, u32) -> u32, fallback: &str) -> PathBuf {
    let mut buf = [0u16; 260];
    // SAFETY: the buffer and its length in characters are passed together.
    let n = unsafe { get(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return PathBuf::from(fallback);
    }
    PathBuf::from(String::from_utf16_lossy(&buf[..n]))
}

/// `System32`, asked of Windows rather than built from `%SystemRoot%`: TuneKit
/// runs elevated, and the environment it inherits can be set by any program the
/// user runs, so it must not decide which system tools get launched.
pub(crate) fn system32_dir() -> PathBuf {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    os_dir(GetSystemDirectoryW, r"C:\Windows\System32")
}

/// The Windows directory; see [`system32_dir`] for why it isn't `%SystemRoot%`.
pub(crate) fn windows_dir() -> PathBuf {
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    os_dir(GetSystemWindowsDirectoryW, r"C:\Windows")
}

pub fn gpus() -> io::Result<GpuSummary> {
    devices::display_adapters().map(GpuSummary::new)
}

/// The settings string a field tweak lives in, `None` if the value doesn't exist.
/// Errors on a value that isn't a string, so it's never overwritten.
fn settings_string(t: &Toggle) -> io::Result<Option<String>> {
    match registry::raw(t.root, t.path, t.value)? {
        None => Ok(None),
        Some(v) if v.vtype == registry::RegType::REG_SZ => Ok(Some(registry::decode_sz(&v.bytes))),
        Some(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not a string value", t.value),
        )),
    }
}

/// The tweak's current number, and whether that state can be saved and restored
/// faithfully. A value can be restored only if it is absent or a DWORD, because
/// restoring writes a DWORD: a numeric string or QWORD would come back as a
/// different type, and anything else can't be saved at all.
fn read_tweak(t: &Toggle) -> io::Result<(Option<u32>, bool)> {
    match t.field {
        None => {
            let raw = registry::raw(t.root, t.path, t.value)?;
            let current = raw.as_ref().and_then(registry::value_as_u32);
            let restorable = raw
                .as_ref()
                .is_none_or(|v| v.vtype == registry::RegType::REG_DWORD && current.is_some());
            Ok((current, restorable))
        }
        Some(field) => {
            let s = settings_string(t)?;
            let text = s.as_deref().and_then(|s| tweaks::settings_field(s, field));
            let current = text.and_then(|v| v.parse().ok());
            Ok((current, text.is_none() || current.is_some()))
        }
    }
}

fn apply_tweak(t: &Toggle, state: DwordState) -> io::Result<()> {
    let Some(field) = t.field else {
        return registry::apply_dword(t.root, t.path, t.value, state);
    };
    let current = settings_string(t)?;
    let value = match state {
        DwordState::Set(v) => Some(v.to_string()),
        DwordState::Absent if current.is_none() => return Ok(()),
        DwordState::Absent => None,
    };
    let new =
        tweaks::with_settings_field(current.as_deref().unwrap_or(""), field, value.as_deref());
    if !new.is_empty() {
        return registry::set_string(t.root, t.path, t.value, &new);
    }
    registry::delete_value(t.root, t.path, t.value)?;
    match t.path.rsplit_once('\\') {
        Some((parent, child)) => registry::delete_key_if_empty(t.root, parent, child),
        None => Ok(()),
    }
}

pub fn toggle_state(t: &Toggle) -> io::Result<bool> {
    read_tweak(t).map(|(v, _)| t.is_on(v))
}

/// Turning a tweak on first saves the value it replaces (once); turning it off
/// restores that value, or the tweak's documented default if none was saved.
pub fn set_toggle(t: &Toggle, on: bool) -> io::Result<()> {
    if on {
        let (current, restorable) = read_tweak(t)?;
        if !t.is_on(current) && registry::string(t.root, tweaks::RESTORE_PATH, t.id)?.is_none() {
            // Never overwrite a value that turning the tweak off couldn't bring back.
            if !restorable {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "{} holds a value TuneKit can't back up (not a plain number), so it \
                         was left unchanged. Change or delete it in Registry Editor first.",
                        t.field.unwrap_or(t.value)
                    ),
                ));
            }
            registry::set_string(
                t.root,
                tweaks::RESTORE_PATH,
                t.id,
                &tweaks::encode_prior(current),
            )?;
        }
        apply_tweak(t, DwordState::Set(t.on))
    } else {
        let prior = registry::string(t.root, tweaks::RESTORE_PATH, t.id)?
            .as_deref()
            .and_then(tweaks::decode_prior);
        apply_tweak(t, t.off_target(prior))?;
        registry::delete_value(t.root, tweaks::RESTORE_PATH, t.id)?;
        registry::delete_key_if_empty(t.root, tweaks::RESTORE_PARENT, "Restore")?;
        let (parent, child) = tweaks::RESTORE_PARENT
            .rsplit_once('\\')
            .expect("RESTORE_PARENT has a parent");
        registry::delete_key_if_empty(t.root, parent, child)
    }
}

/// The stored `GraphicsDrivers\TdrLevel` value; `None` when it isn't set.
pub fn tdr_level() -> io::Result<Option<u32>> {
    registry::dword(
        tweaks::Root::LocalMachine,
        tweaks::GRAPHICS_DRIVERS,
        "TdrLevel",
    )
}

/// Writes `TdrLevel`, or deletes it (Windows default) for `None`.
pub fn set_tdr_level(value: Option<u32>) -> io::Result<()> {
    registry::apply_dword(
        tweaks::Root::LocalMachine,
        tweaks::GRAPHICS_DRIVERS,
        "TdrLevel",
        value.map_or(DwordState::Absent, DwordState::Set),
    )
}
