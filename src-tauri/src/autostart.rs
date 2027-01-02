//! Start at login.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

pub fn is_enabled(app: &AppHandle) -> bool {
    match other_place(app) {
        Some((_, read)) => read.exists(),
        None => app.autolaunch().is_enabled().unwrap_or(false),
    }
}

/// Only macOS has a permission for it.
pub fn is_blocked() -> bool {
    false
}

pub fn open_system_settings() {}

pub fn set(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    let changed = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    changed.map_err(|e| e.to_string())?;
    match other_place(app) {
        Some((written, read)) => move_login_file(&written, &read).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// The plugin always writes to `~/.config`, but a Linux desktop reads from `XDG_CONFIG_HOME`.
/// Where the plugin writes and where the desktop reads, if they differ.
fn other_place(app: &AppHandle) -> Option<(PathBuf, PathBuf)> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let file = Path::new("autostart").join(format!("{}.desktop", app.package_info().name));
    let written = env::home_dir()?.join(".config").join(&file);
    let read = app.path().config_dir().ok()?.join(file);
    (read != written).then_some((written, read))
}

/// Moves the file, or removes the one moved earlier when there is none any more.
fn move_login_file(written: &Path, read: &Path) -> io::Result<()> {
    if written.exists() {
        if let Some(folder) = read.parent() {
            fs::create_dir_all(folder)?;
        }
        // Not a rename: the two places may be on different disks.
        fs::copy(written, read)?;
        fs::remove_file(written)
    } else if read.exists() {
        fs::remove_file(read)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;

    #[test]
    fn the_login_file_is_only_where_the_desktop_reads_it() {
        let folder = Temp::new("autostart");
        let written = folder.join("written.desktop");
        let read = folder.join("xdg/autostart/read.desktop");

        fs::write(&written, "on").unwrap();
        move_login_file(&written, &read).unwrap();
        assert_eq!(fs::read_to_string(&read).unwrap(), "on");
        assert!(!written.exists(), "one is left where nobody reads it");

        move_login_file(&written, &read).unwrap();
        assert!(!read.exists(), "it still starts at login");
        move_login_file(&written, &read).expect("turning it off twice");
    }
}
