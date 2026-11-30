#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    tunekit::trace::init();
    #[cfg(windows)]
    win::install_crash_reporting();

    let result = tunekit::ui::run();
    tunekit::trace::mark("run_native returned");
    if let Err(e) = result {
        let msg = format!(
            "TuneKit could not start its window.\n\n{e}\n\n\
             This usually means no Direct3D 12 / Vulkan capable graphics driver is available."
        );
        #[cfg(windows)]
        win::fatal(&msg);
        #[cfg(not(windows))]
        eprintln!("{msg}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod win {
    use std::io::Write;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn fatal(msg: &str) {
        let (text, title) = (wide(msg), wide("TuneKit"));
        // SAFETY: NUL-terminated buffers that outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }

    fn log_path() -> Option<std::path::PathBuf> {
        let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("TuneKit");
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir.join("crash.log"))
    }

    /// Windowed apps have no console, so panics would otherwise vanish silently.
    pub fn install_crash_reporting() {
        std::panic::set_hook(Box::new(|info| {
            let bt = std::backtrace::Backtrace::force_capture();
            let report = format!(
                "TuneKit {} crashed: {info}\n\n{bt}\n",
                env!("CARGO_PKG_VERSION")
            );
            let saved = log_path().and_then(|p| {
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&p)
                    .ok()?;
                f.write_all(report.as_bytes()).ok()?;
                Some(p)
            });
            let where_ = saved.map_or_else(String::new, |p| {
                format!("\n\nDetails were saved to {}", p.display())
            });
            fatal(&format!(
                "TuneKit hit an unexpected error and must close.\n\n{info}{where_}"
            ));
        }));
    }
}
