//! Windows system access. Every function here touches the live system.

pub mod amd;
pub mod devices;
pub mod display;
pub mod irq;
pub mod memory;
pub mod policy;
pub mod power;
pub mod registry;
pub mod shell;

use crate::core::gpu::GpuSummary;
use crate::core::tweaks::{self, DwordState, Toggle};
use std::io;

/// NUL-terminated UTF-16.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn gpus() -> io::Result<GpuSummary> {
    devices::display_adapters().map(GpuSummary::new)
}

pub fn toggle_state(t: &Toggle) -> io::Result<bool> {
    registry::dword(t.root, t.path, t.value).map(|v| t.is_on(v))
}

/// Turning a tweak on first saves the value it replaces (once); turning it off
/// restores that value, or the tweak's documented default if none was saved.
pub fn set_toggle(t: &Toggle, on: bool) -> io::Result<()> {
    if on {
        let raw = registry::raw(t.root, t.path, t.value)?;
        let current = raw.as_ref().and_then(registry::value_as_u32);
        // A value of an unexpected type can't be restored faithfully; don't save it.
        let restorable = raw.is_none() || current.is_some();
        if restorable
            && !t.is_on(current)
            && registry::string(t.root, tweaks::RESTORE_PATH, t.id)?.is_none()
        {
            registry::set_string(
                t.root,
                tweaks::RESTORE_PATH,
                t.id,
                &tweaks::encode_prior(current),
            )?;
        }
        registry::apply_dword(t.root, t.path, t.value, DwordState::Set(t.on))
    } else {
        let prior = registry::string(t.root, tweaks::RESTORE_PATH, t.id)?
            .as_deref()
            .and_then(tweaks::decode_prior);
        registry::apply_dword(t.root, t.path, t.value, t.off_target(prior))?;
        registry::delete_value(t.root, tweaks::RESTORE_PATH, t.id)?;
        registry::delete_key_if_empty(t.root, tweaks::RESTORE_PARENT, "Restore")?;
        let (parent, child) = tweaks::RESTORE_PARENT
            .rsplit_once('\\')
            .expect("RESTORE_PARENT has a parent");
        registry::delete_key_if_empty(t.root, parent, child)
    }
}

pub fn tdr_level() -> io::Result<usize> {
    registry::dword(
        tweaks::Root::LocalMachine,
        tweaks::GRAPHICS_DRIVERS,
        "TdrLevel",
    )
    .map(tweaks::tdr_level_index)
}

pub fn set_tdr_level(index: usize) -> io::Result<()> {
    let state = tweaks::TDR_LEVELS
        .get(index)
        .map_or(DwordState::Absent, |(_, s)| *s);
    registry::apply_dword(
        tweaks::Root::LocalMachine,
        tweaks::GRAPHICS_DRIVERS,
        "TdrLevel",
        state,
    )
}
