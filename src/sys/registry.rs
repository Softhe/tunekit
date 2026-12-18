//! Thin, error-tolerant registry helpers. All access uses the 64-bit view.

use crate::core::tweaks::{DwordState, Root};
use std::borrow::Cow;
use std::io;
use winreg::enums::*;
use winreg::{RegKey, RegValue};

pub use winreg::enums::RegType;

fn root(r: Root) -> RegKey {
    RegKey::predef(match r {
        Root::LocalMachine => HKEY_LOCAL_MACHINE,
        Root::CurrentUser => HKEY_CURRENT_USER,
    })
}

fn not_found(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

/// Converts NotFound into `Ok(None)`.
fn opt<T>(r: io::Result<T>) -> io::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if not_found(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn open(r: Root, path: &str) -> io::Result<Option<RegKey>> {
    opt(root(r).open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY))
}

pub fn open_write(r: Root, path: &str) -> io::Result<RegKey> {
    root(r).open_subkey_with_flags(path, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY)
}

pub fn create(r: Root, path: &str) -> io::Result<RegKey> {
    root(r)
        .create_subkey_with_flags(path, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY)
        .map(|(k, _)| k)
}

pub fn key_exists(r: Root, path: &str) -> bool {
    matches!(open(r, path), Ok(Some(_)))
}

pub fn subkeys(r: Root, path: &str) -> io::Result<Vec<String>> {
    match open(r, path)? {
        Some(k) => k.enum_keys().collect(),
        None => Ok(Vec::new()),
    }
}

pub fn raw(r: Root, path: &str, name: &str) -> io::Result<Option<RegValue<'static>>> {
    match open(r, path)? {
        Some(k) => opt(k.get_raw_value(name)),
        None => Ok(None),
    }
}

/// Reads a DWORD, also accepting QWORD and numeric strings (some tools write those).
pub fn dword(r: Root, path: &str, name: &str) -> io::Result<Option<u32>> {
    raw(r, path, name)?
        .map(|v| {
            value_as_u32(&v).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(r"Unsupported number: {path}\{name}"),
                )
            })
        })
        .transpose()
}

pub fn value_as_u32(v: &RegValue) -> Option<u32> {
    match v.vtype {
        REG_DWORD if v.bytes.len() == 4 => Some(u32::from_le_bytes(v.bytes[..4].try_into().ok()?)),
        REG_QWORD if v.bytes.len() == 8 => {
            u32::try_from(u64::from_le_bytes(v.bytes[..8].try_into().ok()?)).ok()
        }
        REG_SZ | REG_EXPAND_SZ => decode_sz(&v.bytes).trim().parse().ok(),
        _ => None,
    }
}

pub fn decode_sz(bytes: &[u8]) -> String {
    let wide: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

pub fn string(r: Root, path: &str, name: &str) -> io::Result<Option<String>> {
    match open(r, path)? {
        Some(k) => opt(k.get_value::<String, _>(name)),
        None => Ok(None),
    }
}

pub fn multi_string(r: Root, path: &str, name: &str) -> io::Result<Option<Vec<String>>> {
    match open(r, path)? {
        Some(k) => opt(k.get_value::<Vec<String>, _>(name)),
        None => Ok(None),
    }
}

pub fn binary_mask(r: Root, path: &str, name: &str) -> io::Result<Option<u64>> {
    raw(r, path, name)?
        .map(|v| {
            (v.vtype == REG_BINARY)
                .then(|| crate::core::export::mask_from_bytes(&v.bytes))
                .flatten()
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!(r"Unsupported mask: {path}\{name} ({} bytes)", v.bytes.len()),
                    )
                })
        })
        .transpose()
}

pub fn set_dword(r: Root, path: &str, name: &str, v: u32) -> io::Result<()> {
    create(r, path)?.set_value(name, &v)
}

pub fn set_string(r: Root, path: &str, name: &str, v: &str) -> io::Result<()> {
    create(r, path)?.set_value(name, &v)
}

pub fn set_multi_string(r: Root, path: &str, name: &str, v: &[String]) -> io::Result<()> {
    open_write(r, path)?.set_value(name, &v.to_vec())
}

pub fn set_binary(r: Root, path: &str, name: &str, bytes: &[u8]) -> io::Result<()> {
    create(r, path)?.set_raw_value(
        name,
        &RegValue {
            bytes: Cow::Borrowed(bytes),
            vtype: REG_BINARY,
        },
    )
}

/// Deletes a value; succeeds if it (or its key) is already gone.
pub fn delete_value(r: Root, path: &str, name: &str) -> io::Result<()> {
    match root(r).open_subkey_with_flags(path, KEY_WRITE | KEY_WOW64_64KEY) {
        Ok(k) => match k.delete_value(name) {
            Err(e) if not_found(&e) => Ok(()),
            other => other,
        },
        Err(e) if not_found(&e) => Ok(()),
        Err(e) => Err(e),
    }
}

pub fn apply_dword(r: Root, path: &str, name: &str, state: DwordState) -> io::Result<()> {
    match state {
        DwordState::Set(v) => set_dword(r, path, name, v),
        DwordState::Absent => delete_value(r, path, name),
    }
}

/// Deletes `parent\child` if it exists and has no values and no subkeys, so that
/// removing an entry doesn't leave an empty key behind.
pub fn delete_key_if_empty(r: Root, parent: &str, child: &str) -> io::Result<()> {
    let Some(k) = open(r, &format!(r"{parent}\{child}"))? else {
        return Ok(());
    };
    let info = k.query_info()?;
    drop(k);
    if info.values != 0 || info.sub_keys != 0 {
        return Ok(());
    }
    match open_write(r, parent)?.delete_subkey(child) {
        Err(e) if not_found(&e) => Ok(()),
        other => other,
    }
}

/// `(name, value)` for every REG_SZ value of a key.
pub fn string_values(r: Root, path: &str) -> io::Result<Vec<(String, String)>> {
    let Some(k) = open(r, path)? else {
        return Ok(Vec::new());
    };
    Ok(k.enum_values()
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|(_, v)| v.vtype == REG_SZ)
        .map(|(n, v)| (n, decode_sz(&v.bytes)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_not_found_means_missing() {
        assert_eq!(
            opt::<u32>(Err(io::ErrorKind::NotFound.into())).unwrap(),
            None
        );
        for kind in [
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::InvalidData,
            io::ErrorKind::Other,
        ] {
            assert_eq!(opt::<u32>(Err(kind.into())).unwrap_err().kind(), kind);
        }
    }
    #[test]
    fn invalid_width_is_not_a_number() {
        for n in [0, 1, 3, 5, 8] {
            let value = RegValue {
                vtype: REG_DWORD,
                bytes: vec![0; n].into(),
            };
            assert_eq!(value_as_u32(&value), None);
        }
    }
}
