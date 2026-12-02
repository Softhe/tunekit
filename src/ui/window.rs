//! Windows 11 window chrome: a dark title bar that blends into the app.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::UI::Controls::{
    SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION, WTNCA_NODRAWICON,
};

/// Makes the title bar dark and the same colour as the window background,
/// hides its icon and text, and asks for rounded corners. Each attribute is
/// best effort: Windows 10 ignores the caption colour and corner preference.
pub fn style_title_bar(cc: &eframe::CreationContext<'_>) {
    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    let hwnd = h.hwnd.get() as *mut core::ffi::c_void;
    let bg = super::theme::BG;
    let colorref =
        |c: egui::Color32| u32::from(c.r()) | u32::from(c.g()) << 8 | u32::from(c.b()) << 16;
    let set = |attr: i32, value: u32| {
        // SAFETY: hwnd is this process's live top-level window and the value
        // is a 4-byte DWORD/COLORREF/enum, as each attribute expects.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attr as u32,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            );
        }
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
    set(DWMWA_CAPTION_COLOR, colorref(bg));
    set(DWMWA_TEXT_COLOR, colorref(super::theme::TEXT));
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32);

    // The navigation pane already shows the logo and name, so the title bar
    // keeps only the caption buttons. The window still has its title and icon,
    // so the taskbar and Alt+Tab show them as before.
    let flags = WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON;
    let options = WTA_OPTIONS {
        dwFlags: flags,
        dwMask: flags,
    };
    // SAFETY: hwnd is this process's live top-level window and `options` is
    // the WTA_OPTIONS struct WTA_NONCLIENT expects, passed with its size.
    unsafe {
        SetWindowThemeAttribute(
            hwnd,
            WTA_NONCLIENT,
            (&raw const options).cast(),
            size_of::<WTA_OPTIONS>() as u32,
        );
    }
}
