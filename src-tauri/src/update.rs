//! Looks for a new release once a day. Installs it only when the user asks for it.

use crate::{Shared, engine::Cmd, language::text, log};
use std::{
    env,
    path::Path,
    sync::mpsc::Sender,
    thread,
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Manager, async_runtime::block_on, utils::platform::bundle_type};
use tauri_plugin_updater::{Result, Update, UpdaterExt};

const HOUR: Duration = Duration::from_secs(60 * 60);

/// A program from plain cargo counts as development: whoever built it also updates it.
pub fn is_packaged() -> bool {
    // On the Mac every program claims to be a bundle, and the update replaces the folder it is in.
    let is_in_place =
        !cfg!(target_os = "macos") || env::current_exe().is_ok_and(|exe| is_in_bundle(&exe));
    !tauri::is_dev() && bundle_type().is_some() && is_in_place
}

fn is_in_bundle(exe: &Path) -> bool {
    exe.parent()
        .is_some_and(|folder| folder.ends_with("Contents/MacOS"))
}

fn find(app: &AppHandle) -> Result<Option<Update>> {
    block_on(async { app.updater()?.check().await })
}

pub fn watch(app: AppHandle) {
    if !is_packaged() {
        return;
    }
    thread::spawn(move || {
        let mut checked_at = SystemTime::UNIX_EPOCH;
        loop {
            let is_wanted = app.state::<Shared>().lock().unwrap().check_updates;
            if is_wanted && checked_at.elapsed().is_ok_and(|age| age >= 24 * HOUR) {
                match find(&app) {
                    Ok(update) => {
                        checked_at = SystemTime::now();
                        if let Some(update) = update {
                            let _ = app.state::<Sender<Cmd>>().send(Cmd::Found(update.version));
                        }
                    }
                    // Being offline is no news. The next hour tries again.
                    Err(e) => log(format_args!("cannot look for a new version: {e}")),
                }
            }
            thread::sleep(HOUR);
        }
    });
}

/// Ends the program when there is a new version, and starts that. Otherwise the engine gets
/// `Cmd::UpToDate` or `Cmd::NotUpdated`.
pub fn install(app: AppHandle) {
    thread::spawn(move || {
        let installed = || match find(&app)? {
            Some(update) => block_on(update.download_and_install(|_, _| {}, || {})).map(|()| true),
            None => Ok(false),
        };
        let result = if is_packaged() {
            match installed() {
                Ok(true) => app.restart(),
                Ok(false) => Cmd::UpToDate,
                Err(e) => Cmd::NotUpdated(text!("cannot update: {e}", "更新できません: {e}")),
            }
        } else {
            Cmd::NotUpdated(text!(
                "a program from plain cargo does not update itself",
                "cargo で直接作ったものは自動で更新できません"
            ))
        };
        let _ = app.state::<Sender<Cmd>>().send(result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_inside_of_a_bundle_may_be_replaced() {
        let is_in_bundle = |exe: &str| is_in_bundle(Path::new(exe));
        assert!(is_in_bundle(
            "/Applications/Wallgoat.app/Contents/MacOS/wallgoat"
        ));
        assert!(!is_in_bundle("/code/target/release/wallgoat"));
    }
}
