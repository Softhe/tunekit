//! Physical memory page lists: query and purge via the native system
//! information class used by EmptyStandbyList.exe, plus a global hotkey.

use super::wide;
use crate::core::memory::{MemoryCommand, MemoryLists};
use std::io;
use std::sync::mpsc;
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID};
use windows_sys::Win32::Security::*;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThreadId, OpenProcessToken,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
};

const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;

#[repr(C)]
#[derive(Default)]
struct SystemMemoryListInformation {
    zero_page_count: usize,
    free_page_count: usize,
    modified_page_count: usize,
    modified_no_write_page_count: usize,
    bad_page_count: usize,
    page_count_by_priority: [usize; 8],
    repurposed_pages_by_priority: [usize; 8],
    modified_page_count_page_file: usize,
}

windows_link::link!("ntdll.dll" "system" fn NtSetSystemInformation(class: i32, info: *const core::ffi::c_void, len: u32) -> i32);
windows_link::link!("ntdll.dll" "system" fn NtQuerySystemInformation(class: i32, info: *mut core::ffi::c_void, len: u32, ret: *mut u32) -> i32);

fn enable_privilege(name: &str) -> io::Result<()> {
    // SAFETY: token handle is closed; TOKEN_PRIVILEGES has room for one entry.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut luid = LUID {
            LowPart: 0,
            HighPart: 0,
        };
        let n = wide(name);
        let ok = LookupPrivilegeValueW(std::ptr::null(), n.as_ptr(), &mut luid);
        let result = if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            let tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            let adjusted =
                AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut());
            let err = io::Error::last_os_error();
            // On success the call still sets ERROR_NOT_ALL_ASSIGNED when the
            // account doesn't hold the privilege; any other failure is reported as is.
            if adjusted == 0 {
                Err(err)
            } else if err.raw_os_error() == Some(ERROR_NOT_ALL_ASSIGNED as i32) {
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("{name} is not held by this account"),
                ))
            } else {
                Ok(())
            }
        };
        CloseHandle(token);
        result
    }
}

/// The memory-list commands and query need only this privilege.
fn ensure_privileges() -> io::Result<()> {
    enable_privilege("SeProfileSingleProcessPrivilege")
}

fn ntstatus(st: i32) -> io::Result<()> {
    if st >= 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("NTSTATUS {:#010x}", st as u32)))
    }
}

pub fn run(cmd: MemoryCommand) -> io::Result<()> {
    ensure_privileges()?;
    let code = cmd.code();
    // SAFETY: the command is a single ULONG as the API expects.
    ntstatus(unsafe {
        NtSetSystemInformation(SYSTEM_MEMORY_LIST_INFORMATION, (&raw const code).cast(), 4)
    })
}

pub fn lists() -> io::Result<MemoryLists> {
    let _ = ensure_privileges();
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: dwLength initialised.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut info = SystemMemoryListInformation::default();
    let mut ret = 0u32;
    // SAFETY: buffer matches the documented layout.
    ntstatus(unsafe {
        NtQuerySystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&raw mut info).cast(),
            size_of::<SystemMemoryListInformation>() as u32,
            &mut ret,
        )
    })?;
    const PAGE: u64 = 4096;
    let pages = |n: usize| n as u64 * PAGE;
    Ok(MemoryLists {
        total: status.ullTotalPhys,
        free: pages(info.free_page_count),
        zeroed: pages(info.zero_page_count),
        modified: pages(info.modified_page_count + info.modified_no_write_page_count),
        standby_by_priority: info.page_count_by_priority.map(pages),
    })
}

/// A global hotkey running on its own message-loop thread. Dropping it unregisters.
pub struct Hotkey {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl Hotkey {
    pub fn register(
        modifiers: u32,
        vk: u32,
        on_press: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel::<io::Result<u32>>(1);
        let join = std::thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || {
                // SAFETY: thread-local message queue usage; hotkey is unregistered on exit.
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    let mods = (modifiers | MOD_NOREPEAT) as HOT_KEY_MODIFIERS;
                    if RegisterHotKey(std::ptr::null_mut(), 1, mods, vk) == 0 {
                        let _ = tx.send(Err(io::Error::last_os_error()));
                        return;
                    }
                    let _ = tx.send(Ok(GetCurrentThreadId()));
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        if msg.message == WM_HOTKEY {
                            on_press();
                        }
                    }
                    UnregisterHotKey(std::ptr::null_mut(), 1);
                }
            })?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Hotkey {
                thread_id,
                join: Some(join),
            }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(io::Error::new(
                    e.kind(),
                    format!("hotkey is unavailable (already in use?): {e}"),
                ))
            }
            Err(_) => Err(io::Error::other("hotkey thread exited")),
        }
    }
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        // SAFETY: posting WM_QUIT to our own thread's queue.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
