//! How the window's GPU device is created.
//!
//! eframe's default setup starts every backend wgpu has (Vulkan, DX12 and OpenGL),
//! enumerates the adapters of all of them, then enumerates again to pick one, and
//! prefers the high-performance GPU. On Windows that costs about a third of the
//! start-up time: the Vulkan loader also loads every implicit layer installed on
//! the machine (Steam, OBS, RTSS…), and on a laptop the discrete GPU is woken up
//! for a settings window.
//!
//! On Windows, TuneKit instead creates the device itself on DX12 alone, which every
//! Windows 10/11 install has (the software "Basic Render Driver" included), with one
//! adapter enumeration and a preference for the power-saving GPU. If that fails it
//! falls back to eframe's automatic selection. Setting `WGPU_BACKEND` (and
//! `WGPU_POWER_PREF`) still forces eframe's own setup, for troubleshooting.

use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew, wgpu};

pub fn setup() -> WgpuSetup {
    let mut create_new = WgpuSetupCreateNew::without_display_handle();
    let power = wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
    create_new.power_preference = power;
    if cfg!(windows) && wgpu::Backends::from_env().is_none() {
        match dx12(&create_new, power) {
            Ok(existing) => return WgpuSetup::Existing(existing),
            Err(e) => crate::trace::mark(&format!("DX12 setup failed ({e}); automatic selection")),
        }
    }
    WgpuSetup::CreateNew(create_new)
}

fn dx12(
    create_new: &WgpuSetupCreateNew,
    power_preference: wgpu::PowerPreference,
) -> Result<eframe::egui_wgpu::WgpuSetupExisting, String> {
    let base = &create_new.instance_descriptor;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        flags: base.flags,
        backend_options: base.backend_options.clone(),
        memory_budget_thresholds: base.memory_budget_thresholds,
        display: None,
    });
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .map_err(|e| e.to_string())?;
    let (device, queue) =
        block_on(adapter.request_device(&(create_new.device_descriptor)(&adapter)))
            .map_err(|e| e.to_string())?;
    crate::trace::mark("DX12 device created");
    Ok(eframe::egui_wgpu::WgpuSetupExisting {
        instance,
        adapter,
        device,
        queue,
    })
}

/// wgpu's native futures complete immediately; this just drives them.
fn block_on<F: std::future::Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::yield_now();
    }
}
