//! Device enumeration via SetupAPI / cfgmgr32 (no WMI dependency).

use super::wide;
use crate::core::gpu::AdapterFacts;
use crate::core::tweaks::Root;
use std::io;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use windows_sys::Win32::Devices::Properties::*;
use windows_sys::Win32::Foundation::{DEVPROPKEY, INVALID_HANDLE_VALUE};
use windows_sys::core::GUID;

const PCI_PROPS: GUID = GUID::from_u128(0x3ab22e31_8264_4b4e_9af5_a8d2d8e33e62);
pub const DEVPKEY_PCI_INTERRUPT_SUPPORT: DEVPROPKEY = DEVPROPKEY {
    fmtid: PCI_PROPS,
    pid: 14,
};
pub const DEVPKEY_PCI_INTERRUPT_MESSAGE_MAX: DEVPROPKEY = DEVPROPKEY {
    fmtid: PCI_PROPS,
    pid: 15,
};

/// A located device node.
pub struct DevNode(u32);

impl DevNode {
    pub fn locate(instance_id: &str) -> Option<Self> {
        let id = wide(instance_id);
        let mut inst = 0u32;
        // SAFETY: valid out pointer and NUL-terminated id.
        let cr = unsafe { CM_Locate_DevNodeW(&mut inst, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
        (cr == CR_SUCCESS).then_some(DevNode(inst))
    }

    fn raw(&self, key: &DEVPROPKEY) -> Option<(u32, Vec<u8>)> {
        let mut ty = 0u32;
        let mut size = 0u32;
        // SAFETY: size query with null buffer, then a correctly sized buffer.
        unsafe {
            let cr =
                CM_Get_DevNode_PropertyW(self.0, key, &mut ty, std::ptr::null_mut(), &mut size, 0);
            if cr != CR_BUFFER_SMALL || size == 0 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            let cr = CM_Get_DevNode_PropertyW(self.0, key, &mut ty, buf.as_mut_ptr(), &mut size, 0);
            (cr == CR_SUCCESS).then(|| {
                buf.truncate(size as usize);
                (ty, buf)
            })
        }
    }

    pub fn string(&self, key: &DEVPROPKEY) -> Option<String> {
        let (ty, buf) = self.raw(key)?;
        (ty == DEVPROP_TYPE_STRING).then(|| super::registry::decode_sz(&buf))
    }

    pub fn u32(&self, key: &DEVPROPKEY) -> Option<u32> {
        let (ty, buf) = self.raw(key)?;
        (matches!(ty, DEVPROP_TYPE_UINT32 | DEVPROP_TYPE_INT32) && buf.len() >= 4)
            .then(|| u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
    }

    /// PnP problem code (0 = working).
    pub fn problem(&self) -> u32 {
        let (mut status, mut problem) = (0u32, 0u32);
        // SAFETY: valid out pointers.
        let cr = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, self.0, 0) };
        if cr != CR_SUCCESS {
            return u32::MAX;
        }
        if status & DN_HAS_PROBLEM != 0 {
            problem
        } else {
            0
        }
    }
}

/// Instance ids of present devices in a setup class.
pub fn class_instance_ids(class: &GUID) -> io::Result<Vec<String>> {
    // SAFETY: standard SetupAPI enumeration; the set is destroyed before returning.
    unsafe {
        let set =
            SetupDiGetClassDevsW(class, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT);
        if set == INVALID_HANDLE_VALUE as HDEVINFO {
            return Err(io::Error::last_os_error());
        }
        let mut ids = Vec::new();
        let mut index = 0;
        loop {
            let mut data: SP_DEVINFO_DATA = std::mem::zeroed();
            data.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, index, &mut data) == 0 {
                break;
            }
            index += 1;
            let mut buf = [0u16; 512];
            let mut needed = 0u32;
            if SetupDiGetDeviceInstanceIdW(
                set,
                &data,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut needed,
            ) != 0
            {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                ids.push(String::from_utf16_lossy(&buf[..end]));
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        Ok(ids)
    }
}

pub const DISPLAY_CLASS_KEY: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// Facts about every present display adapter.
pub fn display_adapters() -> io::Result<Vec<AdapterFacts>> {
    let mut out = Vec::new();
    for id in class_instance_ids(&GUID_DEVCLASS_DISPLAY)? {
        let Some(node) = DevNode::locate(&id) else {
            continue;
        };
        let name = node
            .string(&DEVPKEY_Device_FriendlyName)
            .or_else(|| node.string(&DEVPKEY_Device_DeviceDesc))
            .unwrap_or_default();
        let driver_key = node.string(&DEVPKEY_Device_Driver).unwrap_or_default();
        let (driver_files, memory_bytes) = driver_key
            .rsplit_once('\\')
            .map(|(_, profile)| {
                let path = format!(r"{DISPLAY_CLASS_KEY}\{profile}");
                let files = super::registry::multi_string(
                    Root::LocalMachine,
                    &path,
                    "InstalledDisplayDrivers",
                )
                .ok()
                .flatten()
                .map(|v| v.join(","))
                .unwrap_or_default();
                let mem = super::registry::raw(
                    Root::LocalMachine,
                    &path,
                    "HardwareInformation.qwMemorySize",
                )
                .ok()
                .flatten()
                .filter(|v| v.bytes.len() >= 8)
                .map(|v| u64::from_le_bytes(v.bytes[..8].try_into().unwrap()))
                .unwrap_or(0);
                (files, mem)
            })
            .unwrap_or_default();
        out.push(AdapterFacts {
            name: name.trim().to_string(),
            driver_version: node
                .string(&DEVPKEY_Device_DriverVersion)
                .unwrap_or_else(|| "?".into()),
            instance_id: id,
            driver_files,
            problem_code: node.problem(),
            memory_bytes,
            driver_key,
        });
    }
    Ok(out)
}
