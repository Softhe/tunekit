use super::Page;
use crate::core::export::{Format, Snapshot};
use std::io;

#[cfg(any(windows, test))]
fn include_key(format: Format, exists: bool) -> bool {
    exists || format == Format::Bat
}

#[cfg(windows)]
pub(super) fn capture(page: Page, format: Format) -> io::Result<String> {
    use crate::core::{
        compat::COMPAT_PATH,
        export::{AFFINITY_SUBPATH, IFEO_PATH, KERNEL_PATH, MSI_SUBPATH, PRIORITIES},
        tweaks::Root::{CurrentUser, LocalMachine},
    };
    use crate::sys::{irq, policy::KGROUP_PATH, registry};
    let mut snapshot = Snapshot::new(format);
    let mut capture = |path: &str, names: &[&str]| -> io::Result<()> {
        // A .reg section creates its key even when every operation deletes a value.
        if !include_key(
            format,
            registry::open(LocalMachine, path)
                .map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?
                .is_some(),
        ) {
            return Ok(());
        }
        for name in names {
            let value = registry::raw(LocalMachine, path, name)
                .map_err(|e| io::Error::new(e.kind(), format!(r"{path}\{name}: {e}")))?;
            snapshot.push(
                LocalMachine,
                path,
                name,
                value
                    .as_ref()
                    .map(|v| (v.vtype.clone() as u32, v.bytes.as_ref())),
            )?;
        }
        Ok(())
    };
    match page {
        Page::Interrupts => {
            for (_, path, _, _) in irq::present_devices(Err)? {
                capture(
                    &format!("{path}{AFFINITY_SUBPATH}"),
                    &["DevicePriority", "DevicePolicy", "AssignmentSetOverride"],
                )?;
                capture(
                    &format!("{path}{MSI_SUBPATH}"),
                    &["MSISupported", "MessageNumberLimit"],
                )?;
            }
        }
        Page::Scheduling => {
            capture(KERNEL_PATH, &["ReservedCpuSets"])?;
            capture(KGROUP_PATH, &["SmallProcessorMask"])?;
        }
        Page::Priorities => {
            for image in registry::subkeys(LocalMachine, IFEO_PATH)? {
                let key = format!(r"{IFEO_PATH}\{image}\PerfOptions");
                if registry::open(LocalMachine, &key)
                    .map_err(|e| io::Error::new(e.kind(), format!("{key}: {e}")))?
                    .is_some()
                {
                    capture(&key, &PRIORITIES)?;
                }
            }
        }
        Page::Compatibility => {
            for root in [LocalMachine, CurrentUser] {
                if let Some(key) = registry::open(root, COMPAT_PATH)? {
                    for entry in key.enum_values() {
                        let (name, value) = entry?;
                        snapshot.push(
                            root,
                            COMPAT_PATH,
                            &name,
                            Some((value.vtype as u32, &value.bytes)),
                        )?;
                    }
                }
            }
        }
        _ => unreachable!(),
    }
    Ok(snapshot.finish())
}

#[cfg(not(windows))]
pub(super) fn capture(page: Page, format: Format) -> io::Result<String> {
    use crate::core::{compat::COMPAT_PATH, export::KERNEL_PATH, tweaks::Root::LocalMachine};
    use crate::sys::{irq, policy};
    let mut s = Snapshot::new(format);
    let number = |s: &mut Snapshot, key: &str, name: &str, v: Option<u32>| {
        s.push(
            LocalMachine,
            key,
            name,
            v.as_ref()
                .map(|n| n.to_le_bytes())
                .as_ref()
                .map(|b| (4, b.as_slice())),
        )
    };
    match page {
        Page::Interrupts => {
            for d in irq::devices()? {
                number(
                    &mut s,
                    &d.affinity_path(),
                    "DevicePriority",
                    d.device_priority,
                )?;
                number(&mut s, &d.affinity_path(), "DevicePolicy", d.device_policy)?;
                s.push(
                    LocalMachine,
                    &d.affinity_path(),
                    "AssignmentSetOverride",
                    d.assignment_set_override
                        .map(u64::to_le_bytes)
                        .as_ref()
                        .map(|b| (3, b.as_slice())),
                )?;
                number(&mut s, &d.msi_path(), "MSISupported", d.msi_supported)?;
                number(
                    &mut s,
                    &d.msi_path(),
                    "MessageNumberLimit",
                    d.message_number_limit,
                )?;
            }
        }
        Page::Scheduling => {
            let v = policy::scheduling()?;
            for (key, name, value) in [
                (KERNEL_PATH, "ReservedCpuSets", v.reserved_cpu_sets),
                (
                    policy::KGROUP_PATH,
                    "SmallProcessorMask",
                    v.small_processor_mask,
                ),
            ] {
                s.push(
                    LocalMachine,
                    key,
                    name,
                    value
                        .map_err(io::Error::other)?
                        .map(u64::to_le_bytes)
                        .as_ref()
                        .map(|b| (3, b.as_slice())),
                )?;
            }
        }
        Page::Priorities => {
            for e in policy::ifeo_entries()? {
                number(&mut s, &e.perf_path(), "CpuPriorityClass", e.cpu_priority)?;
                number(&mut s, &e.perf_path(), "IoPriority", e.io_priority)?;
                number(&mut s, &e.perf_path(), "PagePriority", e.page_priority)?;
            }
        }
        Page::Compatibility => {
            for e in policy::compat_entries()? {
                let bytes = e
                    .layers
                    .to_value()
                    .encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>();
                s.push(e.root, COMPAT_PATH, &e.program, Some((1, &bytes)))?;
            }
        }
        _ => unreachable!(),
    }
    Ok(s.finish())
}

pub(super) fn save(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    use std::{
        fs,
        io::Write,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let temp = path.with_file_name(format!(
        ".tunekit-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::File::create_new(&temp)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_key_policy() {
        assert!(!include_key(Format::Reg, false));
        assert!(include_key(Format::Bat, false));
        for f in [Format::Reg, Format::Bat] {
            assert!(include_key(f, true));
        }
    }
    #[test]
    fn replace_and_cleanup() {
        let dir = std::env::temp_dir().join(format!("TuneKit-save-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("José.reg");
        save(&file, b"old").unwrap();
        save(&file, b"new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        let blocked = dir.join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        assert!(save(&blocked, b"data").is_err());
        assert_eq!(dir.read_dir().unwrap().count(), 2);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(blocked).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn locked_backup_survives_failed_replacement() {
        use std::{fs, os::windows::fs::OpenOptionsExt};
        let path = std::env::temp_dir().join(format!("TuneKit-locked-{}.reg", std::process::id()));
        let mut options = fs::OpenOptions::new();
        let lock = options
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        std::io::Write::write_all(&mut &lock, b"previous").unwrap();
        assert!(save(&path, b"new").is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), b"previous");
        fs::remove_file(path).unwrap();
    }
}
