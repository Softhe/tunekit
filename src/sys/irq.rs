//! PCI interrupt policy: MSI mode, message limits, affinity policy and priority.

use super::devices::{DEVPKEY_PCI_INTERRUPT_MESSAGE_MAX, DEVPKEY_PCI_INTERRUPT_SUPPORT, DevNode};
use super::registry as reg;
use crate::core::export::{AFFINITY_SUBPATH, MSI_SUBPATH};
use crate::core::model::device_display_name;
pub use crate::core::model::{DEVICE_POLICIES, DEVICE_PRIORITIES, PciDevice};
use crate::core::tweaks::Root::LocalMachine as HKLM;
use std::io;

pub const PCI_ENUM: &str = r"SYSTEM\CurrentControlSet\Enum\PCI";

const CONFIGFLAG_DISABLED: u32 = 0x1;
const CONFIGFLAG_REMOVED: u32 = 0x2;

pub(crate) fn present_devices(
    mut on_error: impl FnMut(io::Error) -> io::Result<()>,
) -> io::Result<Vec<(String, String, String, DevNode)>> {
    let mut out = Vec::new();
    for hw in reg::subkeys(HKLM, PCI_ENUM)? {
        let hw_path = format!(r"{PCI_ENUM}\{hw}");
        let instances = match reg::subkeys(HKLM, &hw_path) {
            Ok(v) => v,
            Err(e) => {
                on_error(io::Error::new(e.kind(), format!("{hw_path}: {e}")))?;
                continue;
            }
        };
        for inst in instances {
            let path = format!(r"{hw_path}\{inst}");
            let flags = match reg::dword(HKLM, &path, "ConfigFlags") {
                Ok(v) => v.unwrap_or(0),
                Err(e) => {
                    on_error(io::Error::new(e.kind(), format!("{path}: {e}")))?;
                    continue;
                }
            };
            if flags & (CONFIGFLAG_DISABLED | CONFIGFLAG_REMOVED) != 0 {
                continue;
            }
            let instance_id = format!(r"PCI\{hw}\{inst}");
            // Only list devices that are currently present.
            let Some(node) = DevNode::locate(&instance_id) else {
                continue;
            };
            out.push((hw.clone(), path, instance_id, node));
        }
    }
    Ok(out)
}
pub fn devices() -> io::Result<crate::core::model::Rows<PciDevice>> {
    let mut out = Vec::new();
    let mut unavailable = Vec::new();
    for (hw, path, instance_id, node) in present_devices(|e| {
        unavailable.push(e.to_string());
        Ok(())
    })? {
        let name = reg::string(HKLM, &path, "FriendlyName")
            .ok()
            .flatten()
            .or_else(|| reg::string(HKLM, &path, "DeviceDesc").ok().flatten())
            .map(|s| device_display_name(&s))
            .unwrap_or_else(|| hw.clone());
        let aff = format!("{path}{AFFINITY_SUBPATH}");
        let msi = format!("{path}{MSI_SUBPATH}");
        let read = || -> io::Result<PciDevice> {
            Ok(PciDevice {
                service: reg::string(HKLM, &path, "Service")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
                device_priority: at(&aff, reg::dword(HKLM, &aff, "DevicePriority"))?,
                device_policy: at(&aff, reg::dword(HKLM, &aff, "DevicePolicy"))?,
                assignment_set_override: at(
                    &aff,
                    reg::binary_mask(HKLM, &aff, "AssignmentSetOverride"),
                )?,
                msi_supported: at(&msi, reg::dword(HKLM, &msi, "MSISupported"))?,
                message_number_limit: at(&msi, reg::dword(HKLM, &msi, "MessageNumberLimit"))?,
                interrupt_support: node.u32(&DEVPKEY_PCI_INTERRUPT_SUPPORT),
                max_message_limit: node.u32(&DEVPKEY_PCI_INTERRUPT_MESSAGE_MAX),
                search_text: Default::default(),
                hardware_key: hw,
                path,
                instance_id,
                name: name.clone(),
            })
        };
        match read() {
            Ok(d) => out.push(d),
            Err(e) => unavailable.push(format!("{name}: {e}")),
        }
    }
    out.sort_by_cached_key(|a| a.name.to_lowercase());
    Ok(crate::core::model::Rows {
        items: out,
        unavailable,
    })
}

/// Names the registry key in a read error, so a blocked device shows which
/// key failed. Errors that already name it are left as they are.
fn at<T>(key: &str, r: io::Result<T>) -> io::Result<T> {
    r.map_err(|e| {
        if e.to_string().contains(key) {
            e
        } else {
            io::Error::new(e.kind(), format!("{key}: {e}"))
        }
    })
}

pub fn set_optional_dword(path: &str, name: &str, v: Option<u32>) -> io::Result<()> {
    match v {
        Some(v) => reg::set_dword(HKLM, path, name, v),
        None => reg::delete_value(HKLM, path, name),
    }
}

pub fn set_mask(path: &str, name: &str, mask: Option<u64>) -> io::Result<()> {
    match mask {
        Some(m) if m != 0 => reg::set_binary(HKLM, path, name, &crate::core::export::mask_bytes(m)),
        _ => reg::delete_value(HKLM, path, name),
    }
}

#[cfg(test)]
mod tests {
    use super::at;
    use std::io;

    #[test]
    fn read_errors_name_the_key() {
        let denied = at::<()>(
            r"SYSTEM\Dev\Affinity Policy",
            Err(io::Error::from(io::ErrorKind::PermissionDenied)),
        )
        .unwrap_err();
        assert!(
            denied
                .to_string()
                .starts_with(r"SYSTEM\Dev\Affinity Policy: ")
        );
        assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);

        let named = io::Error::new(
            io::ErrorKind::InvalidData,
            r"Unsupported mask: SYSTEM\Dev\Affinity Policy\AssignmentSetOverride (16 bytes)",
        );
        let kept = at::<()>(r"SYSTEM\Dev\Affinity Policy", Err(named)).unwrap_err();
        assert!(kept.to_string().starts_with("Unsupported mask: "));
    }
}
