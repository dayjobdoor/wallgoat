//! Start at login on the Mac. The plugin writes a launch agent instead, and cannot tell when the
//! user has turned that off in the system settings.

use objc2_foundation::{NSString, NSURL};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use std::{env, fs};
use tauri::AppHandle;

fn status() -> SMAppServiceStatus {
    // SAFETY: neither call has a precondition, and macOS 13 has both.
    unsafe { SMAppService::mainAppService().status() }
}

/// What the user chose here, also when macOS does not allow it.
pub fn is_enabled(_: &AppHandle) -> bool {
    status() == SMAppServiceStatus::Enabled || is_blocked()
}

/// Only the user can allow it again, in the system settings.
pub fn is_blocked() -> bool {
    status() == SMAppServiceStatus::RequiresApproval
}

pub fn open_system_settings() {
    // SAFETY: no precondition.
    unsafe { SMAppService::openSystemSettingsLoginItems() }
}

pub fn set(_: &AppHandle, enabled: bool) -> Result<(), String> {
    // SAFETY: no call has a precondition.
    let changed = unsafe {
        let service = SMAppService::mainAppService();
        if enabled {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        }
    };
    match changed {
        // Registered all the same. The settings window says what is missing.
        Err(_) if enabled && is_blocked() => Ok(()),
        changed => changed.map_err(|e| e.localizedDescription().to_string()),
    }
}

/// Takes over from the launch agent of version 0.1.2 and older.
pub fn migrate(app: &AppHandle) -> Result<(), String> {
    let Some(home) = env::home_dir() else {
        return Ok(());
    };
    let agent = home
        .join("Library/LaunchAgents")
        .join(format!("{}.plist", app.package_info().name));
    if !agent.exists() {
        return Ok(());
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&agent.to_string_lossy()));
    // SAFETY: it only reads the URL.
    let old = unsafe { SMAppService::statusForLegacyURL(&url) };
    // Who turned the old one off in the system settings does not want the new one either.
    if old != SMAppServiceStatus::RequiresApproval {
        set(app, true)?;
    }
    fs::remove_file(agent).map_err(|e| e.to_string())
}
