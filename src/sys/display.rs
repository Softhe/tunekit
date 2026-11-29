//! Active display paths and their multi-plane overlay capabilities.

pub use crate::core::model::{
    Display, MPO_CAP_NAMES, MpoCaps, output_label, pixel_format_label, rotation_label,
    scaling_label,
};
use crate::core::model::{plausible_hsync_khz, plausible_pixel_rate_mhz};
use std::io;
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, LUID};

#[repr(C)]
struct D3dkmtOpenAdapterFromLuid {
    adapter_luid: LUID,
    h_adapter: u32,
}

#[repr(C)]
struct D3dkmtCloseAdapter {
    h_adapter: u32,
}

#[repr(C)]
#[derive(Default)]
struct D3dkmtGetMultiPlaneOverlayCaps {
    h_adapter: u32,
    vid_pn_source_id: u32,
    max_planes: u32,
    max_rgb_planes: u32,
    max_yuv_planes: u32,
    overlay_caps: u32,
    max_stretch_factor: f32,
    max_shrink_factor: f32,
}

type OpenFn = unsafe extern "system" fn(*mut D3dkmtOpenAdapterFromLuid) -> i32;
type CloseFn = unsafe extern "system" fn(*const D3dkmtCloseAdapter) -> i32;
type CapsFn = unsafe extern "system" fn(*mut D3dkmtGetMultiPlaneOverlayCaps) -> i32;

/// D3DKMT entry points resolved at runtime: they are missing on some Windows
/// builds (and in Wine), and a static import would abort the whole process.
struct Kmt {
    open: OpenFn,
    close: CloseFn,
    caps: CapsFn,
}

fn kmt() -> Option<&'static Kmt> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    static KMT: std::sync::OnceLock<Option<Kmt>> = std::sync::OnceLock::new();
    KMT.get_or_init(|| {
        let name = super::wide("gdi32.dll");
        // SAFETY: gdi32 stays loaded for the process lifetime; each symbol is
        // transmuted to its documented signature.
        unsafe {
            let m = LoadLibraryW(name.as_ptr());
            if m.is_null() {
                return None;
            }
            let open = GetProcAddress(m, c"D3DKMTOpenAdapterFromLuid".as_ptr().cast())?;
            let close = GetProcAddress(m, c"D3DKMTCloseAdapter".as_ptr().cast())?;
            let caps = GetProcAddress(m, c"D3DKMTGetMultiPlaneOverlayCaps".as_ptr().cast())?;
            Some(Kmt {
                open: std::mem::transmute::<unsafe extern "system" fn() -> isize, OpenFn>(open),
                close: std::mem::transmute::<unsafe extern "system" fn() -> isize, CloseFn>(close),
                caps: std::mem::transmute::<unsafe extern "system" fn() -> isize, CapsFn>(caps),
            })
        }
    })
    .as_ref()
}

fn wstr(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn ratio(n: u32, d: u32) -> f64 {
    if d == 0 {
        0.0
    } else {
        f64::from(n) / f64::from(d)
    }
}

fn mpo_caps(adapter: LUID, source_id: u32) -> Result<MpoCaps, String> {
    let Some(k) = kmt() else {
        return Err("not supported by this version of Windows".into());
    };
    // SAFETY: plain D3DKMT calls with correctly laid out structs; the adapter is closed.
    unsafe {
        let mut open = D3dkmtOpenAdapterFromLuid {
            adapter_luid: adapter,
            h_adapter: 0,
        };
        let st = (k.open)(&mut open);
        if st != 0 {
            return Err(format!("open adapter failed (NTSTATUS {st:#x})"));
        }
        let mut caps = D3dkmtGetMultiPlaneOverlayCaps {
            h_adapter: open.h_adapter,
            vid_pn_source_id: source_id,
            ..Default::default()
        };
        let st = (k.caps)(&mut caps);
        (k.close)(&D3dkmtCloseAdapter {
            h_adapter: open.h_adapter,
        });
        if st != 0 {
            return Err(format!("query failed (NTSTATUS {st:#x})"));
        }
        Ok(MpoCaps {
            max_planes: caps.max_planes,
            max_rgb_planes: caps.max_rgb_planes,
            max_yuv_planes: caps.max_yuv_planes,
            max_stretch: caps.max_stretch_factor,
            max_shrink: caps.max_shrink_factor,
            flags: caps.overlay_caps,
        })
    }
}

pub fn displays() -> io::Result<Vec<Display>> {
    let (mut paths, mut modes);
    loop {
        let (mut np, mut nm) = (0u32, 0u32);
        // SAFETY: out pointers are valid; buffers are sized from the query.
        let r = unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) };
        if r != 0 {
            return Err(io::Error::from_raw_os_error(r as i32));
        }
        paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let r = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut np,
                paths.as_mut_ptr(),
                &mut nm,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        if r == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if r != 0 {
            return Err(io::Error::from_raw_os_error(r as i32));
        }
        paths.truncate(np as usize);
        modes.truncate(nm as usize);
        break;
    }

    let mode = |idx: u32, kind: DISPLAYCONFIG_MODE_INFO_TYPE| {
        modes.get(idx as usize).filter(|m| m.infoType == kind)
    };

    let mut out = Vec::new();
    for p in &paths {
        let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        target.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
        target.header.adapterId = p.targetInfo.adapterId;
        target.header.id = p.targetInfo.id;
        let mut adapter = DISPLAYCONFIG_ADAPTER_NAME::default();
        adapter.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME;
        adapter.header.size = size_of::<DISPLAYCONFIG_ADAPTER_NAME>() as u32;
        adapter.header.adapterId = p.targetInfo.adapterId;
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
        source.header.adapterId = p.sourceInfo.adapterId;
        source.header.id = p.sourceInfo.id;
        // SAFETY: each packet starts with a correctly sized header.
        unsafe {
            DisplayConfigGetDeviceInfo(&mut target.header);
            DisplayConfigGetDeviceInfo(&mut adapter.header);
            DisplayConfigGetDeviceInfo(&mut source.header);
        }

        // SAFETY: union fields are plain integers; modes are checked by infoType.
        let (src_idx, tgt_idx) = unsafe {
            (
                p.sourceInfo.Anonymous.modeInfoIdx,
                p.targetInfo.Anonymous.modeInfoIdx,
            )
        };
        let src_mode = mode(src_idx, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
            .map(|m| unsafe { m.Anonymous.sourceMode });
        let tgt_mode = mode(tgt_idx, DISPLAYCONFIG_MODE_INFO_TYPE_TARGET)
            .map(|m| unsafe { m.Anonymous.targetMode.targetVideoSignalInfo });

        let name = wstr(&target.monitorFriendlyDeviceName);
        out.push(Display {
            monitor_name: if name.is_empty() {
                "Unnamed display".into()
            } else {
                name
            },
            monitor_path: wstr(&target.monitorDevicePath),
            adapter_path: wstr(&adapter.adapterDevicePath),
            gdi_name: wstr(&source.viewGdiDeviceName),
            output: p.targetInfo.outputTechnology as u32,
            rotation: p.targetInfo.rotation as u32,
            scaling: p.targetInfo.scaling as u32,
            refresh_hz: ratio(
                p.targetInfo.refreshRate.Numerator,
                p.targetInfo.refreshRate.Denominator,
            ),
            hsync_khz: tgt_mode
                .and_then(|s| plausible_hsync_khz(s.hSyncFreq.Numerator, s.hSyncFreq.Denominator)),
            pixel_rate_mhz: tgt_mode.and_then(|s| {
                let timing_known =
                    plausible_hsync_khz(s.hSyncFreq.Numerator, s.hSyncFreq.Denominator).is_some();
                plausible_pixel_rate_mhz(s.pixelRate, timing_known)
            }),
            resolution: src_mode.map(|s| (s.width, s.height)),
            pixel_format: src_mode.map(|s| s.pixelFormat as u32),
            mpo: mpo_caps(p.sourceInfo.adapterId, p.sourceInfo.id),
        });
    }
    Ok(out)
}
