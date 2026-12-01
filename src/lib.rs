//! TuneKit: graphics fixes, interrupt and device tuning, power plans, CPU
//! scheduling, process priorities, compatibility layers and memory tools in one
//! native Windows application.

pub mod core;

/// Live system access on Windows.
#[cfg(windows)]
pub mod sys;

/// Demo backend with sample data, so the interface can be developed and
/// previewed on any OS. Mirrors the public API of the Windows `sys` module.
#[cfg(not(windows))]
#[path = "mock/mod.rs"]
pub mod sys;

pub mod trace;
pub mod ui;
