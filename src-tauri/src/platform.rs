//! What each system needs beyond Tauri and the wallpaper plugin.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

use crate::language::text;
use std::{env, path::PathBuf, process::Command, sync::mpsc::channel, thread};
use tauri::{Monitor, WebviewWindow};

/// Runs before anything else in `main`.
pub use system::prepare;

// The plugin reports the battery too, but only while a wallpaper is attached. Turning the
// wallpaper off for the battery would then look like the charger coming back.
pub use system::on_battery;

/// Ends the process of a page that hangs. WebKit keeps it after the window is gone, and a script
/// without an end would keep the processor busy.
#[cfg(unix)]
pub use system::end_page;

/// WebView2 looks after its processes itself.
#[cfg(windows)]
pub fn end_page(_: &WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

/// Whether the user reads Japanese rather than English.
pub use system::prefers_japanese;

/// `languages` as the system names them, the best one first: `ja-JP` or `ja_JP.UTF-8`.
#[cfg(unix)]
fn is_japanese_first(mut languages: impl Iterator<Item = String>) -> bool {
    languages
        .find_map(|name| match name.split(['-', '_', '.']).next() {
            Some("ja") => Some(true),
            Some("en") => Some(false),
            _ => None,
        })
        .unwrap_or(false)
}

/// Version and kind of the system, for a report.
pub use system::describe;

/// Set when we chose `GDK_BACKEND` ourselves, on Linux.
const CHOSE_BACKEND: &str = "WALLGOAT_CHOSE_BACKEND";

/// Opens the file in the program the user has for it.
pub fn open(path: PathBuf, on_error: impl FnOnce(String) + Send + 'static) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    thread::spawn(move || {
        let mut command = Command::new(program);
        if env::var_os(CHOSE_BACKEND).is_some() {
            // That choice is not for the other program.
            command.env_remove("GDK_BACKEND").env_remove(CHOSE_BACKEND);
        }
        let status = command.arg(&path).status();
        // Explorer returns 1 even when it opened the file.
        if !status.is_ok_and(|status| cfg!(windows) || status.success()) {
            on_error(text!(
                "cannot open {}, please do it yourself",
                "{} を開けません。手動で開いてください",
                path.display()
            ));
        }
    });
}

/// Minutes since midnight, local time. The standard library knows no time zones.
#[cfg(unix)]
pub fn minute_of_day() -> u32 {
    // SAFETY: both values outlive the calls, and all zeros is a valid `tm`. `tzset` reads the
    // environment, which we never change.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        // On Linux `localtime_r` keeps the time zone of the launch, also after a journey.
        libc::tzset();
        libc::localtime_r(&libc::time(std::ptr::null_mut()), &mut time);
        time
    };
    (time.tm_hour * 60 + time.tm_min) as u32
}

#[cfg(windows)]
pub use system::minute_of_day;

pub fn set_opacity(window: &WebviewWindow, percent: u32) -> Result<(), String> {
    let opacity = f64::from(percent) / 100.0;
    on_main_thread(window, move |window| system::set_opacity(window, opacity))
}

/// Lets the compositor place the window where the wallpaper plugin cannot.
/// `false` means nothing happened and the plugin has to do it.
#[cfg(target_os = "linux")]
pub fn place(window: &WebviewWindow, monitor: &Monitor, browsing: bool) -> Result<bool, String> {
    let position = monitor.position().to_logical(monitor.scale_factor());
    on_main_thread(window, move |window| {
        system::place(window, position, browsing)
    })
}

#[cfg(not(target_os = "linux"))]
pub fn place(_: &WebviewWindow, _: &Monitor, _: bool) -> Result<bool, String> {
    Ok(false)
}

/// Native window handles belong to the main thread. Never call this from it: it waits.
fn on_main_thread<T: Send + 'static>(
    window: &WebviewWindow,
    action: impl FnOnce(&WebviewWindow) -> tauri::Result<T> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = channel();
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = sender.send(action(&target));
        })
        .map_err(|e| e.to_string())?;
    receiver
        .recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_first_language_we_know_counts() {
        for (languages, expected) in [
            (&["ja-JP", "en-US"][..], true),
            (&["ja_JP.UTF-8", "ja_JP", "ja", "C"], true),
            (&["fr-FR", "ja-JP", "en-US"], true),
            (&["en-JP", "ja-JP"], false),
            (&["jam-JM"], false),
            (&["C"], false),
            (&[], false),
        ] {
            let names = languages.iter().map(|name| (*name).to_owned());
            assert_eq!(is_japanese_first(names), expected, "{languages:?}");
        }
    }
}
