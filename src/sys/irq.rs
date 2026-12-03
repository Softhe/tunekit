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

/// `path` (under HKLM) if that key doesn't exist. A key that couldn't be
/// read (access denied, for example) counts as existing: an export must never
/// tell a restore to delete a key whose contents TuneKit didn't see.
pub fn missing_key(path: &str) -> Option<String> {
    crate::core::export::missing_key(path, |p| !matches!(reg::open(HKLM, p), Ok(None)))
}

pub fn devices() -> io::Result<Vec<PciDevice>> {
    let mut out = Vec::new();
    for hw in reg::subkeys(HKLM, PCI_ENUM)? {
        let hw_path = format!(r"{PCI_ENUM}\{hw}");
        for inst in reg::subkeys(HKLM, &hw_path).unwrap_or_default() {
            let path = format!(r"{hw_path}\{inst}");
            let flags = reg::dword(HKLM, &path, "ConfigFlags")
                .ok()
                .flatten()
                .unwrap_or(0);
            if flags & (CONFIGFLAG_DISABLED | CONFIGFLAG_REMOVED) != 0 {
                continue;
            }
            let instance_id = format!(r"PCI\{hw}\{inst}");
            // Only list devices that are currently present.
            let Some(node) = DevNode::locate(&instance_id) else {
                continue;
            };
            let name = reg::string(HKLM, &path, "FriendlyName")
                .ok()
                .flatten()
                .or_else(|| reg::string(HKLM, &path, "DeviceDesc").ok().flatten())
                .map(|s| device_display_name(&s))
                .unwrap_or_else(|| hw.clone());
            let aff = format!("{path}{AFFINITY_SUBPATH}");
            let msi = format!("{path}{MSI_SUBPATH}");
            out.push(PciDevice {
                service: reg::string(HKLM, &path, "Service")
                    .ok()
                    .flatten()
                    .unwrap_or_default(),
                device_priority: reg::dword(HKLM, &aff, "DevicePriority").ok().flatten(),
                device_policy: reg::dword(HKLM, &aff, "DevicePolicy").ok().flatten(),
                assignment_set_override: reg::binary_mask(HKLM, &aff, "AssignmentSetOverride")
                    .ok()
                    .flatten(),
                msi_supported: reg::dword(HKLM, &msi, "MSISupported").ok().flatten(),
                message_number_limit: reg::dword(HKLM, &msi, "MessageNumberLimit").ok().flatten(),
                interrupt_support: node.u32(&DEVPKEY_PCI_INTERRUPT_SUPPORT),
                max_message_limit: node.u32(&DEVPKEY_PCI_INTERRUPT_MESSAGE_MAX),
                hardware_key: hw.clone(),
                path,
                instance_id,
                name,
            });
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    Ok(out)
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
