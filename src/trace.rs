//! Opt-in startup/shutdown timing. With `TUNEKIT_TRACE=1` set, each [`mark`]
//! appends a line to `%LOCALAPPDATA%\TuneKit\timing.log` (the temp folder off
//! Windows) with the milliseconds since `main` started.

use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct Trace {
    start: Instant,
    file: Mutex<std::fs::File>,
}

static TRACE: OnceLock<Option<Trace>> = OnceLock::new();

fn trace() -> Option<&'static Trace> {
    TRACE
        .get_or_init(|| {
            std::env::var_os("TUNEKIT_TRACE")?;
            let dir = std::env::var_os("LOCALAPPDATA")
                .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
                .join("TuneKit");
            std::fs::create_dir_all(&dir).ok()?;
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("timing.log"))
                .ok()?;
            Some(Trace {
                start: Instant::now(),
                file: Mutex::new(file),
            })
        })
        .as_ref()
}

/// Starts the clock; call first thing in `main`.
pub fn init() {
    if trace().is_some() {
        mark(&format!(
            "main ({} ms after process start)",
            since_process_start()
        ));
    }
}

pub fn enabled() -> bool {
    trace().is_some()
}

pub fn mark(what: &str) {
    if let Some(t) = trace() {
        let ms = t.start.elapsed().as_secs_f64() * 1000.0;
        if let Ok(mut f) = t.file.lock() {
            let _ = writeln!(f, "{ms:9.1}  {what}");
        }
    }
}

#[cfg(windows)]
fn since_process_start() -> String {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let ft = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut a, mut b, mut c, mut now) = (zero, zero, zero, zero, zero);
    // SAFETY: valid out-pointers; the pseudo handle needs no closing.
    let ok = unsafe {
        GetSystemTimeAsFileTime(&mut now);
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut a, &mut b, &mut c)
    };
    if ok == 0 {
        return "?".into();
    }
    format!(
        "{:.1}",
        ft(now).saturating_sub(ft(created)) as f64 / 10_000.0
    )
}

#[cfg(not(windows))]
fn since_process_start() -> String {
    "?".into()
}
