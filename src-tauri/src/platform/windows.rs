use std::{os::windows::process::CommandExt, process::Command};
use tauri::WebviewWindow;
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    Globalization::GetUserDefaultUILanguage,
    System::{
        Console::{ATTACH_PARENT_PROCESS, AttachConsole},
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        SystemInformation::GetLocalTime,
        Threading::CREATE_NO_WINDOW,
    },
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW,
        WS_EX_LAYERED,
    },
};

/// A GUI program starts without a console, so errors on the command line would be lost.
pub fn prepare() {
    // SAFETY: takes a constant. It fails when no terminal started us, which is fine.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

pub fn describe() -> String {
    // Without a window of its own, which would flash up.
    let version = Command::new("cmd")
        .args(["/c", "ver"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    version.map_or_else(
        |e| e.to_string(),
        |out| String::from_utf8_lossy(&out.stdout).trim().into(),
    )
}

pub fn prefers_japanese() -> bool {
    /// `LANG_JAPANESE`, in the lower ten bits. The others are the region.
    const JAPANESE: u16 = 0x11;
    // SAFETY: takes nothing and only returns a number.
    unsafe { GetUserDefaultUILanguage() & 0x3ff == JAPANESE }
}

pub fn on_battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` outlives the call.
    unsafe { GetSystemPowerStatus(&mut status) != 0 && status.ACLineStatus == 0 }
}

pub fn minute_of_day() -> u32 {
    let mut time = SYSTEMTIME::default();
    // SAFETY: `time` outlives the call.
    unsafe { GetLocalTime(&mut time) };
    u32::from(time.wHour) * 60 + u32::from(time.wMinute)
}

pub fn set_opacity(window: &WebviewWindow, opacity: f64) -> tauri::Result<()> {
    let hwnd = window.hwnd()?.0;
    // SAFETY: Tauri returns its live window, and this runs on the thread that owns it.
    let done = unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as isize);
        SetLayeredWindowAttributes(hwnd, 0, (opacity * 255.0).round() as u8, LWA_ALPHA)
    };
    if done == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
