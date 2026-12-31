//! IFEO process priorities, CPU scheduling masks and compatibility layers.

use super::registry as reg;
use crate::core::compat::{COMPAT_PATH, Layers};
use crate::core::export::{IFEO_PATH, KERNEL_PATH};
pub use crate::core::model::{
    CPU_PRIORITIES, CompatEntry, IO_PRIORITIES, IfeoEntry, KGROUP_PATH, PAGE_PRIORITIES,
    Scheduling, normalize_image,
};
use crate::core::tweaks::Root;
use crate::core::tweaks::Root::LocalMachine as HKLM;
use std::io;

// ------------------------------------------------------------------ IFEO

fn foreign_only(entry: &IfeoEntry, values: u32, subkeys: u32) -> bool {
    entry.cpu_priority.is_none()
        && entry.io_priority.is_none()
        && entry.page_priority.is_none()
        && (values > 0 || subkeys > 0)
}
pub fn ifeo_entries() -> io::Result<crate::core::model::Rows<IfeoEntry>> {
    let mut out = Vec::new();
    let mut unavailable = Vec::new();
    for image in reg::subkeys(HKLM, IFEO_PATH)? {
        let perf = format!(r"{IFEO_PATH}\{image}\PerfOptions");
        let read = || -> io::Result<Option<IfeoEntry>> {
            let Some(key) = reg::open(HKLM, &perf)? else {
                return Ok(None);
            };
            let entry = IfeoEntry {
                cpu_priority: reg::dword(HKLM, &perf, "CpuPriorityClass")?,
                io_priority: reg::dword(HKLM, &perf, "IoPriority")?,
                page_priority: reg::dword(HKLM, &perf, "PagePriority")?,
                image: image.clone(),
            };
            let info = key.query_info()?;
            if foreign_only(&entry, info.values, info.sub_keys) {
                return Ok(None);
            }
            Ok(Some(entry))
        };
        match read() {
            Ok(Some(entry)) => out.push(entry),
            Ok(None) => (),
            Err(e) => unavailable.push(format!("{perf}: {e}")),
        }
    }
    out.sort_by_cached_key(|e| e.image.to_lowercase());
    Ok(crate::core::model::Rows {
        items: out,
        unavailable,
    })
}

pub fn add_ifeo(image: &str) -> io::Result<()> {
    let perf = format!(r"{IFEO_PATH}\{image}\PerfOptions");
    for name in crate::core::export::PRIORITIES {
        if reg::dword(HKLM, &perf, name)?.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Existing priority overrides found. Refresh the list.",
            ));
        }
    }

    reg::create(HKLM, &perf).map(|_| ())
}

pub fn remove_ifeo(image: &str) -> io::Result<()> {
    let parent = format!(r"{IFEO_PATH}\{image}");
    for name in crate::core::export::PRIORITIES {
        reg::delete_value(HKLM, &format!(r"{parent}\PerfOptions"), name)?;
    }
    reg::delete_key_if_empty(HKLM, &parent, "PerfOptions")?;
    // Other IFEO settings for the image are kept; only an empty key is removed.
    reg::delete_key_if_empty(HKLM, IFEO_PATH, image)
}

pub fn set_ifeo_value(e: &IfeoEntry, name: &str, v: Option<u32>) -> io::Result<()> {
    match v {
        Some(v) => reg::set_dword(HKLM, &e.perf_path(), name, v),
        None => reg::delete_value(HKLM, &e.perf_path(), name),
    }
}

// ------------------------------------------------------------ Scheduling

pub fn scheduling() -> io::Result<Scheduling> {
    let mask =
        |path: &str, name: &str| reg::binary_mask(HKLM, path, name).map_err(|e| e.to_string());
    Ok(Scheduling {
        reserved_cpu_sets: mask(KERNEL_PATH, "ReservedCpuSets"),
        small_processor_mask: mask(KGROUP_PATH, "SmallProcessorMask"),
    })
}

/// Writes or clears `KGroups\00\SmallProcessorMask`. Setting it creates `KGroups\00`;
/// clearing it removes that key (and `KGroups`) again once they are empty.
pub fn set_small_processor_mask(mask: Option<u64>) -> io::Result<()> {
    super::irq::set_mask(KGROUP_PATH, "SmallProcessorMask", mask)?;
    if mask.is_some_and(|m| m != 0) {
        return Ok(());
    }
    let (kgroups, group) = KGROUP_PATH
        .rsplit_once('\\')
        .expect("KGROUP_PATH has a parent");
    reg::delete_key_if_empty(HKLM, kgroups, group)?;
    let (kernel, name) = kgroups.rsplit_once('\\').expect("KGroups has a parent");
    reg::delete_key_if_empty(HKLM, kernel, name)
}

// ---------------------------------------------------------- Compatibility

pub fn compat_entries() -> io::Result<Vec<CompatEntry>> {
    let mut out = Vec::new();
    for root in [Root::CurrentUser, Root::LocalMachine] {
        for (program, value) in reg::string_values(root, COMPAT_PATH)? {
            out.push(CompatEntry {
                root,
                program,
                layers: Layers::parse(&value),
            });
        }
    }
    out.sort_by_cached_key(|e| e.program.to_lowercase());
    Ok(out)
}

pub fn write_compat(e: &CompatEntry) -> io::Result<()> {
    reg::set_string(e.root, COMPAT_PATH, &e.program, &e.layers.to_value())
}

pub fn delete_compat(e: &CompatEntry) -> io::Result<()> {
    reg::delete_value(e.root, COMPAT_PATH, &e.program)?;
    // Windows ships an empty HKLM Layers key; only the per-user key, which Windows
    // creates on first use, is removed once it is empty.
    if e.root != Root::CurrentUser {
        return Ok(());
    }
    let (parent, child) = COMPAT_PATH
        .rsplit_once('\\')
        .expect("COMPAT_PATH has a parent");
    reg::delete_key_if_empty(e.root, parent, child)
}

pub fn processor_count() -> u32 {
    // SAFETY: trivial query.
    let n = unsafe { windows_sys::Win32::System::Threading::GetActiveProcessorCount(0xFFFF) };
    n.clamp(1, 64)
}

#[cfg(test)]
mod priority_tests {
    use super::*;
    #[test]
    fn managed_entries_and_empty_drafts_stay_visible() {
        let mut e = IfeoEntry {
            image: "example.exe".into(),
            cpu_priority: None,
            io_priority: None,
            page_priority: None,
        };
        assert!(!foreign_only(&e, 0, 0));
        assert!(foreign_only(&e, 1, 0));
        assert!(foreign_only(&e, 0, 1));
        e.cpu_priority = Some(3);
        assert!(!foreign_only(&e, 2, 1));
    }
}
