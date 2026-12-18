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

pub use crate::core::model::OtherAccount;

/// The account TuneKit runs as, if it isn't the one signed in to this Windows
/// session. `None` when they match or either can't be determined.
pub fn other_account() -> Option<OtherAccount> {
    let (sid, running_as) = process_account()?;
    let signed_in = session_account()?;
    if running_as.eq_ignore_ascii_case(&signed_in) {
        return None;
    }
    // Names can be spelled differently for one account (a renamed account keeps
    // its sign-in name for the session); the SIDs settle it.
    if account_sid(&signed_in).is_some_and(|s| s == sid) {
        return None;
    }
    Some(OtherAccount {
        running_as,
        signed_in,
    })
}

fn wstr(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn qualified(domain: &str, user: &str) -> String {
    if domain.is_empty() {
        user.to_string()
    } else {
        format!(r"{domain}\{user}")
    }
}

/// The SID bytes and `DOMAIN\user` of the account this process runs as.
fn process_account() -> Option<(Vec<u8>, String)> {
    use windows_sys::Win32::Security::{
        GetLengthSid, LookupAccountSidW, SID_NAME_USE, TOKEN_USER, TokenUser,
    };
    // SAFETY: the token is closed; the buffer is sized by the first call and
    // 8-byte aligned for TOKEN_USER; the SID points into that buffer, which
    // outlives every use of it.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut len = 0u32;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        let ok = len != 0
            && GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) != 0;
        CloseHandle(token);
        if !ok {
            return None;
        }
        let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let sid_bytes =
            std::slice::from_raw_parts(sid.cast::<u8>(), GetLengthSid(sid) as usize).to_vec();
        let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
        let (mut n, mut d) = (name.len() as u32, domain.len() as u32);
        let mut kind: SID_NAME_USE = 0;
        if LookupAccountSidW(
            std::ptr::null(),
            sid,
            name.as_mut_ptr(),
            &mut n,
            domain.as_mut_ptr(),
            &mut d,
            &mut kind,
        ) == 0
        {
            return None;
        }
        Some((sid_bytes, qualified(&wstr(&domain), &wstr(&name))))
    }
}

/// `DOMAIN\user` signed in to this process's Windows session.
fn session_account() -> Option<String> {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_INFO_CLASS, WTSDomainName,
        WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName,
    };
    let query = |class: WTS_INFO_CLASS| {
        let mut buf: *mut u16 = std::ptr::null_mut();
        let mut bytes = 0u32;
        // SAFETY: WTS allocates the string; it is copied and then freed.
        unsafe {
            if WTSQuerySessionInformationW(
                WTS_CURRENT_SERVER_HANDLE,
                WTS_CURRENT_SESSION,
                class,
                &mut buf,
                &mut bytes,
            ) == 0
                || buf.is_null()
            {
                return None;
            }
            let s = wstr(std::slice::from_raw_parts(buf, bytes as usize / 2));
            WTSFreeMemory(buf.cast());
            Some(s)
        }
    };
    // No user (a service session): nothing to compare with.
    let user = query(WTSUserName).filter(|u| !u.is_empty())?;
    Some(qualified(&query(WTSDomainName).unwrap_or_default(), &user))
}

/// The SID bytes of a `DOMAIN\user` account.
fn account_sid(account: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::{GetLengthSid, LookupAccountNameW, SID_NAME_USE};
    let name = super::wide(account);
    let mut sid = vec![0u8; 256];
    let mut domain = [0u16; 256];
    let (mut cb, mut d) = (sid.len() as u32, domain.len() as u32);
    let mut kind: SID_NAME_USE = 0;
    // SAFETY: buffers and their sizes are passed together; 256 bytes hold any SID.
    // On success the size isn't updated, so the SID's own length is used.
    unsafe {
        if LookupAccountNameW(
            std::ptr::null(),
            name.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut cb,
            domain.as_mut_ptr(),
            &mut d,
            &mut kind,
        ) == 0
        {
            return None;
        }
        let len = GetLengthSid(sid.as_mut_ptr().cast()) as usize;
        sid.truncate(len);
    }
    Some(sid)
}

/// Runs a system tool hidden and returns an error with its output on failure.
pub fn run_hidden(exe: &str, args: &[&str]) -> io::Result<Output> {
    let out = Command::new(super::system32_dir().join(exe))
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
    let _ = Command::new(super::windows_dir().join("explorer.exe"))
        .arg(url)
        .spawn();
}

/// Restarts Windows without forcing apps closed. `shutdown` treats any timeout
/// above 0 as `/f`, which closes apps with unsaved work without asking; with
/// `/t 0` apps can still hold the restart up so the user can save.
pub fn reboot() -> io::Result<()> {
    run_hidden(
        "shutdown.exe",
        &[
            "/r",
            "/t",
            "0",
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
pub fn save_file_dialog(
    _frame: &eframe::Frame,
    file_name: &str,
    filter: &str,
    ext: &str,
) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_parent(_frame)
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

/// The user's Windows accent colour as the light shade Windows 11 uses for
/// accent fills in dark mode (`AccentFillColorDefault`, palette entry 1 of
/// `AccentPalette`). `None` when the palette is missing or malformed.
pub fn accent_color() -> Option<[u8; 3]> {
    use crate::core::tweaks::Root;
    let v = super::registry::raw(
        Root::CurrentUser,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
        "AccentPalette",
    )
    .ok()??;
    let b = v.bytes.get(4..7)?;
    Some([b[0], b[1], b[2]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_name_and_sid_agree() {
        let (sid, name) = process_account().expect("process account");
        assert!(!name.is_empty());
        // Looking the name back up gives the same SID, which is what
        // `other_account` relies on when the two names are spelled differently.
        assert_eq!(account_sid(&name), Some(sid));
    }
}
