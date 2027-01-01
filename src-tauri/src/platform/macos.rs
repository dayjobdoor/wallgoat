use objc2_app_kit::NSWindow;
use objc2_foundation::NSLocale;
use std::process::Command;
use tauri::WebviewWindow;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    safe fn IOPSGetTimeRemainingEstimate() -> f64;
}

/// `kIOPSTimeRemainingUnlimited`: the Mac has external power.
const UNLIMITED: f64 = -2.0;

pub fn prepare() {}

pub fn describe() -> String {
    let version = Command::new("sw_vers").arg("-productVersion").output();
    version.map_or_else(
        |e| e.to_string(),
        |out| String::from_utf8_lossy(&out.stdout).trim().into(),
    )
}

pub fn prefers_japanese() -> bool {
    let languages = NSLocale::preferredLanguages();
    super::is_japanese_first(languages.iter().map(|name| name.to_string()))
}

pub fn on_battery() -> bool {
    IOPSGetTimeRemainingEstimate() != UNLIMITED
}

pub fn set_opacity(window: &WebviewWindow, opacity: f64) -> tauri::Result<()> {
    // SAFETY: Tauri returns its live NSWindow, and this runs on the main thread.
    let window = unsafe { &*window.ns_window()?.cast::<NSWindow>() };
    window.setAlphaValue(opacity);
    Ok(())
}
