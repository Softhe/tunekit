//! Process, elevation and shell helpers.

use std::io;
use std::os::windows::process::CommandExt;
use std::process::{Command, Output};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn is_elevated() -> bool {
    // SAFETY: token handle is closed; buffer matches TOKEN_ELEVATION.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

fn system32(exe: &str) -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{root}\System32\{exe}")
}

/// Runs a system tool hidden and returns an error with its output on failure.
pub fn run_hidden(exe: &str, args: &[&str]) -> io::Result<Output> {
    let out = Command::new(system32(exe))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if out.status.success() {
        Ok(out)
    } else {
        let text = String::from_utf8_lossy(if out.stderr.is_empty() {
            &out.stdout
        } else {
            &out.stderr
        });
        Err(io::Error::other(format!(
            "{exe} failed ({}): {}",
            out.status,
            text.trim()
        )))
    }
}

/// Opens a URL in the user's (non-elevated) default browser via Explorer.
pub fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let _ = Command::new(format!(r"{root}\explorer.exe"))
        .arg(url)
        .spawn();
}

pub fn reboot() -> io::Result<()> {
    run_hidden(
        "shutdown.exe",
        &[
            "/r",
            "/t",
            "5",
            "/d",
            "p:2:4",
            "/c",
            "Restarting to apply TuneKit changes",
        ],
    )
    .map(|_| ())
}

pub fn restart_device(instance_id: &str) -> io::Result<()> {
    run_hidden("pnputil.exe", &["/restart-device", instance_id]).map(|_| ())
}

pub fn kill_process_by_name(image: &str) {
    let _ = run_hidden("taskkill.exe", &["/F", "/IM", image]);
}

pub fn export_power_scheme(guid: &str, path: &std::path::Path) -> io::Result<()> {
    let p = path.to_string_lossy();
    run_hidden("powercfg.exe", &["/export", &p, guid]).map(|_| ())
}

/// Native "Save as" dialog. Returns `None` if cancelled.
pub fn save_file_dialog(file_name: &str, filter: &str, ext: &str) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_file_name(file_name)
        .add_filter(filter, &[ext])
        .save_file()
}

/// Native "Open" dialog for an executable.
pub fn pick_program_dialog() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Programs", &["exe"])
        .pick_file()
}
