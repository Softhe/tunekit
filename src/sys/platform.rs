//! What the running Windows supports: its build number, and whether any GPU
//! driver supports hardware-accelerated GPU scheduling.

use super::registry;
use crate::core::tweaks::{GPU_SCHEDULING_BUILD, Platform, Root};
use windows_sys::Win32::Foundation::LUID;

const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

pub fn platform() -> Platform {
    let build = windows_build();
    Platform {
        build,
        // Windows before 2004 has no GPU scheduling, so don't ask the drivers.
        gpu_scheduling: if build.is_some_and(|b| b < GPU_SCHEDULING_BUILD) {
            Some(false)
        } else {
            gpu_scheduling_supported()
        },
    }
}

/// The real build number. Read from the registry because `GetVersionEx` lies to
/// programs without a matching compatibility manifest.
fn windows_build() -> Option<u32> {
    ["CurrentBuildNumber", "CurrentBuild"]
        .iter()
        .find_map(|name| {
            registry::string(Root::LocalMachine, CURRENT_VERSION, name)
                .ok()
                .flatten()
                .and_then(|s| s.trim().parse().ok())
        })
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AdapterInfo {
    h_adapter: u32,
    luid: LUID,
    num_sources: u32,
    precise_present_regions_preferred: i32,
}

#[repr(C)]
struct EnumAdapters2 {
    num_adapters: u32,
    adapters: *mut AdapterInfo,
}

#[repr(C)]
struct QueryAdapterInfo {
    h_adapter: u32,
    kind: i32,
    data: *mut core::ffi::c_void,
    data_size: u32,
}

#[repr(C)]
struct CloseAdapter {
    h_adapter: u32,
}

/// `KMTQAITYPE_WDDM_2_7_CAPS`; its first bit is `HwSchSupported`.
const KMTQAITYPE_WDDM_2_7_CAPS: i32 = 70;
const HW_SCH_SUPPORTED: u32 = 1;

type EnumFn = unsafe extern "system" fn(*mut EnumAdapters2) -> i32;
type QueryFn = unsafe extern "system" fn(*const QueryAdapterInfo) -> i32;
type CloseFn = unsafe extern "system" fn(*const CloseAdapter) -> i32;

/// `Some(true)` if any adapter's driver reports GPU scheduling support,
/// `Some(false)` if none does, `None` if the adapters couldn't be listed.
fn gpu_scheduling_supported() -> Option<bool> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    let name = super::wide("gdi32.dll");
    // SAFETY: gdi32 stays loaded for the process lifetime; each symbol is
    // transmuted to its documented signature, the structs match the D3DKMT
    // layouts, and every adapter handle the enumeration opened is closed.
    unsafe {
        let m = LoadLibraryW(name.as_ptr());
        if m.is_null() {
            return None;
        }
        let enumerate: EnumFn =
            std::mem::transmute(GetProcAddress(m, c"D3DKMTEnumAdapters2".as_ptr().cast())?);
        let query: QueryFn = std::mem::transmute(GetProcAddress(
            m,
            c"D3DKMTQueryAdapterInfo".as_ptr().cast(),
        )?);
        let close: CloseFn =
            std::mem::transmute(GetProcAddress(m, c"D3DKMTCloseAdapter".as_ptr().cast())?);

        let mut e = EnumAdapters2 {
            num_adapters: 0,
            adapters: std::ptr::null_mut(),
        };
        if enumerate(&mut e) != 0 || e.num_adapters == 0 {
            return None;
        }
        let mut list = vec![
            AdapterInfo {
                h_adapter: 0,
                luid: LUID {
                    LowPart: 0,
                    HighPart: 0
                },
                num_sources: 0,
                precise_present_regions_preferred: 0,
            };
            e.num_adapters as usize
        ];
        e.adapters = list.as_mut_ptr();
        if enumerate(&mut e) != 0 {
            return None;
        }
        list.truncate(e.num_adapters as usize);

        // A driver older than WDDM 2.7 fails the query; it can't schedule either.
        let mut supported = false;
        for a in &list {
            let mut caps = 0u32;
            let q = QueryAdapterInfo {
                h_adapter: a.h_adapter,
                kind: KMTQAITYPE_WDDM_2_7_CAPS,
                data: (&raw mut caps).cast(),
                data_size: size_of::<u32>() as u32,
            };
            supported |= query(&q) == 0 && caps & HW_SCH_SUPPORTED != 0;
            close(&CloseAdapter {
                h_adapter: a.h_adapter,
            });
        }
        Some(supported)
    }
}
