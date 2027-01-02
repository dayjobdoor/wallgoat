#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg_attr(target_os = "macos", path = "autostart_macos.rs")]
mod autostart;
mod config;
mod engine;
mod language;
mod page;
mod platform;
#[cfg(test)]
mod temp;
mod update;

use config::{Config, Site};
use engine::{Cmd, Engine, Saved, Suggested, USAGE};
use page::{Folders, Page};
use std::{
    env,
    ffi::OsString,
    fmt::Display,
    fs::{self, File},
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{Sender, channel},
    },
};
use tauri::{AppHandle, Env, Listener, Manager, RunEvent, State, Url, tray::TrayIconBuilder};

type Shared = Arc<Mutex<Config>>;

/// Not `eprintln!`: that panics once the terminal that started us is closed.
fn log(problem: impl Display) {
    let _ = writeln!(io::stderr(), "wallgoat: {problem}");
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UiState {
    config: Config,
    fingerprint: String,
    displays: Vec<String>,
    autostart: bool,
    autostart_blocked: bool,
}

#[tauri::command]
fn get_state(app: AppHandle, shared: State<Shared>) -> Result<UiState, String> {
    let displays = engine::displays(&app).map_err(|e| e.to_string())?;
    let config = shared.lock().unwrap().clone();
    Ok(UiState {
        fingerprint: config.fingerprint(),
        config,
        displays: displays
            .into_iter()
            .map(|(display, _)| display.name)
            .collect(),
        autostart: autostart::is_enabled(&app),
        autostart_blocked: autostart::is_blocked(),
    })
}

/// Saves nothing and returns `None` when the settings are no longer the ones that the user edited.
/// Not on the main thread: it waits for the engine, which needs the main thread.
#[tauri::command(async)]
fn save_config(
    app: AppHandle,
    commands: State<Sender<Cmd>>,
    shared: State<Shared>,
    config: Config,
    base_fingerprint: String,
    autostart: bool,
) -> Result<Option<Saved>, String> {
    let config = config.checked()?;
    // Not locked during the check: a disk on the network can take long to answer.
    let saved = shared.lock().unwrap().clone();
    check_new_sites(&config, &saved)?;
    let (reply, result) = channel();
    commands
        .send(Cmd::Save {
            config,
            base_fingerprint,
            reply,
        })
        .map_err(|e| e.to_string())?;
    let Some(mut saved) = result.recv().map_err(|e| e.to_string())?? else {
        return Ok(None);
    };
    // Also after a problem: a wallpaper that cannot show now has nothing to do with the login.
    if autostart::is_enabled(&app) != autostart
        && let Err(e) = autostart::set(&app, autostart)
    {
        saved.problem.get_or_insert_with(|| {
            language::text!(
                "saved, but cannot change the start at login: {e}",
                "保存しましたが、ログイン時の起動を変更できません: {e}"
            )
        });
    }
    Ok(Some(saved))
}

/// Refuses a path with a typo. A site that was there before may be on a disk that is away now,
/// which is no reason to refuse the other changes.
fn check_new_sites(next: &Config, saved: &Config) -> Result<(), String> {
    let is_new = |url: &str| saved.sites.iter().all(|site| site.url != url);
    let mut new = next.sites.iter().filter(|site| is_new(&site.url));
    new.try_for_each(|site| Page::find(&site.url, true).map(|_| ()))
}

#[tauri::command]
fn open_login_settings() {
    autostart::open_system_settings();
}

/// Only once: closing the settings without saving is a no.
#[tauri::command]
fn take_suggested(suggested: State<Suggested>) -> Option<String> {
    suggested.0.lock().unwrap().take()
}

/// Returns the path. Not on the main thread: a slow disk would freeze every window.
#[tauri::command(async)]
fn export_settings(app: AppHandle, text: String) -> Result<String, String> {
    Ok(give_file(&app, "wallgoat", "json", &text)?
        .display()
        .to_string())
}

/// Puts a file where the user finds it. A small Linux desktop may not have a folder for downloads.
fn give_file(app: &AppHandle, name: &str, extension: &str, text: &str) -> Result<PathBuf, String> {
    let paths = app.path();
    let folder = paths.download_dir().or_else(|_| paths.home_dir());
    let folder = folder.map_err(|e| e.to_string())?;
    write_new(&folder, name, extension, text).map_err(|e| {
        language::text!(
            "cannot write to {}: {e}",
            "{} に書き込めません: {e}",
            folder.display()
        )
    })
}

/// Never overwrites an older one.
fn write_new(folder: &Path, name: &str, extension: &str, text: &str) -> io::Result<PathBuf> {
    let mut n = 1;
    loop {
        let path = folder.join(match n {
            1 => format!("{name}.{extension}"),
            n => format!("{name}-{n}.{extension}"),
        });
        match File::create_new(&path) {
            Ok(mut file) => return file.write_all(text.as_bytes()).map(|()| path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Tauri follows `XDG_CONFIG_HOME` on Linux, but not on the Mac.
fn config_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    let path = app.path().app_config_dir()?.join("config.json");
    if !cfg!(target_os = "macos") {
        return Ok(path);
    }
    let xdg = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let home = app.path().home_dir()?;
    Ok(config::mac_path(path, xdg, &home, &app.config().identifier))
}

/// The goat, for the first start. A copy in the folder of the user: the one of the AppImage would
/// move with each start, and this one is theirs to change.
fn first_site(data: &Path) -> io::Result<Site> {
    let folder = data.join("goat");
    fs::create_dir_all(&folder)?;
    let page = folder.join("index.html");
    if !page.exists() {
        let mut html = include_str!("../../examples/goat/index.html").to_string();
        // WebKit on the Mac does not always tell a page the language of the system.
        if language::is_japanese() {
            html = html.replacen(r#"<html lang="en">"#, r#"<html lang="ja">"#, 1);
        }
        // Not in place: on a full disk half a page would stay there for good.
        let unfinished = folder.join("index.html.tmp");
        fs::write(&unfinished, html)?;
        fs::rename(unfinished, &page)?;
    }
    let url = Url::from_directory_path(&folder).map_err(|()| io::ErrorKind::InvalidInput)?;
    Ok(Site {
        url: url.into(),
        title: "Goat".into(),
        ..Site::default()
    })
}

/// The command to start with, if there is one.
fn first_cmd(args: impl Iterator<Item = OsString>, cwd: &Path) -> Result<Option<Cmd>, String> {
    let args = args
        .map(OsString::into_string)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|arg| format!("{arg:?} is not valid UTF-8"))?;
    if args.is_empty() {
        return Ok(None);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let cmd = Cmd::parse(&args, cwd);
    // The system starts the program with a link from a website, where nobody sees an error.
    if Cmd::is_link(args[0]) {
        return Ok(Some(cmd.unwrap_or(Cmd::Settings)));
    }
    cmd.map(Some)
}

fn main() {
    platform::prepare();

    let cwd = env::current_dir().unwrap_or_default();
    let first = first_cmd(env::args_os().skip(1), &cwd).unwrap_or_else(|e| {
        log(format_args!("{e}\n{USAGE}"));
        std::process::exit(2);
    });

    // Tauri starts a new version with the arguments of the old one, but those are done: `add`
    // would add its site again.
    let mut on_restart = Env::default();
    on_restart.args_os.truncate(1);

    let (sender, receiver) = channel::<Cmd>();
    let from_cli = sender.clone();

    let builder = tauri::Builder::default()
        // Must be the first plugin: a second launch hands its arguments over here and exits.
        .plugin(tauri_plugin_single_instance::init(move |_, argv, cwd| {
            let args: Vec<&str> = argv.iter().skip(1).map(String::as_str).collect();
            let _ = from_cli.send(Cmd::parse(&args, Path::new(&cwd)).unwrap_or(Cmd::Settings));
        }));
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_autostart::init(Default::default(), None));
    builder
        .plugin(tauri_plugin_wallpaper::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(on_restart)
        .manage(Folders::default())
        .manage(Suggested::default())
        // Not in `setup`: on the Mac the link that starts the app arrives before that.
        .manage(sender.clone())
        .register_asynchronous_uri_scheme_protocol(page::SCHEME, page::serve)
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_config,
            open_login_settings,
            take_suggested,
            export_settings
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                if let Err(e) = autostart::migrate(app.handle()) {
                    log(format_args!("cannot take over the start at login: {e}"));
                }
            }

            let path = config_path(app.handle())?;
            let is_first_start = !path.exists();
            // Somebody who says what to show needs neither the goat nor the settings.
            let is_adding = matches!(first, Some(Cmd::Add(_)));
            let (mut config, mut problem) = Config::load(&path);
            if is_first_start && problem.is_none() && !is_adding {
                let saved = first_site(&app.path().app_local_data_dir()?).and_then(|site| {
                    config.sites.push(site);
                    // The engine only saves changes. Without a file, each start would be the first.
                    config.save(&path)
                });
                problem = saved.err().map(|e| config::Problem {
                    text: language::text!(
                        "cannot keep the first wallpaper: {e}",
                        "最初の壁紙を保存できません: {e}"
                    ),
                    blocks_saving: false,
                });
            }
            // A wallpaper alone would not tell where to go from here.
            if (is_first_start || config.sites.is_empty()) && !is_adding {
                sender.send(Cmd::Settings)?;
            }
            let shared: Shared = Arc::new(Mutex::new(config));
            app.manage(shared.clone());

            let from_menu = sender.clone();
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip("Wallgoat")
                .on_menu_event(move |_, event| {
                    let id = event.id().as_ref();
                    let site = id
                        .strip_prefix("site:")
                        .and_then(|i| i.parse().ok())
                        .map(Cmd::Select);
                    if let Some(cmd) = site.or_else(|| Cmd::parse(&[id], Path::new("")).ok()) {
                        let _ = from_menu.send(cmd);
                    }
                });
            // The Mac draws it in the color of the menu bar.
            if cfg!(target_os = "macos") {
                let icon = tauri::include_image!("./icons/tray.png");
                tray = tray.icon_templated(icon);
            } else if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            for name in [
                "wallpaper://lost",
                "wallpaper://attach-failed",
                "wallpaper://occlusion",
            ] {
                let commands = sender.clone();
                app.listen_any(name, move |event| {
                    let payload: serde_json::Value =
                        serde_json::from_str(event.payload()).unwrap_or_default();
                    if let Some(label) = payload["windowLabel"].as_str() {
                        let label = label.into();
                        let error = payload["error"].as_str().map(Into::into);
                        let covered = payload["occluded"].as_bool();
                        let _ = commands.send(match (error, covered) {
                            (Some(error), _) => Cmd::NotPlaced { label, error },
                            (_, Some(covered)) => Cmd::Covered { label, covered },
                            _ => Cmd::Lost(label),
                        });
                    }
                });
            }

            if let Some(cmd) = first {
                sender.send(cmd)?;
            }
            // Not the main thread: creating a window there can deadlock on Windows.
            let engine = Engine::new(app.handle().clone(), path, shared);
            let app = app.handle().clone();
            std::thread::spawn(move || {
                // Without the engine nothing answers any more, not even Quit.
                if catch_unwind(AssertUnwindSafe(|| engine.run(receiver, problem))).is_err() {
                    app.exit(1);
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("cannot start Wallgoat")
        .run(|_app, event| {
            // The other systems start the program again with the link.
            #[cfg(target_os = "macos")]
            if let RunEvent::Opened { urls } = &event {
                for url in urls {
                    let cmd = Cmd::parse(&[url.as_str()], Path::new(""));
                    let _ = _app
                        .state::<Sender<Cmd>>()
                        .send(cmd.unwrap_or(Cmd::Settings));
                }
            }
            // Without a code it is the last window closing; the app lives on in the tray.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use temp::Temp;

    #[test]
    fn only_a_new_site_has_to_exist() {
        let folder = Temp::new("missing");
        let missing = folder.join("missing");
        let config = Config {
            sites: vec![Site {
                url: config::normalize_url(&missing.to_string_lossy()).unwrap(),
                ..Site::default()
            }],
            ..Config::default()
        };
        assert!(check_new_sites(&config, &Config::default()).is_err());
        assert_eq!(check_new_sites(&config, &config), Ok(()));
    }

    #[test]
    fn the_first_wallpaper_can_be_shown_and_keeps_changes() {
        let folder = Temp::new("first");
        let site = first_site(&folder).unwrap();
        assert!(matches!(
            Page::find(&site.url, true),
            Ok(Page::Folder { .. })
        ));
        let page = folder.join("goat").join("index.html");
        fs::write(&page, "mine").unwrap();
        assert_eq!(first_site(&folder).unwrap(), site);
        assert_eq!(fs::read_to_string(page).unwrap(), "mine");
    }

    #[test]
    fn an_export_keeps_the_older_ones() {
        let folder = Temp::new("export");
        let old = write_new(&folder, "wallgoat", "json", "old").unwrap();
        let new = write_new(&folder, "wallgoat", "json", "new").unwrap();
        assert_eq!(old, folder.join("wallgoat.json"));
        assert_eq!(new, folder.join("wallgoat-2.json"));
        assert_eq!(fs::read_to_string(old).unwrap(), "old");
        assert_eq!(fs::read_to_string(new).unwrap(), "new");
        assert!(write_new(&folder.join("missing"), "wallgoat", "json", "").is_err());
    }

    #[test]
    fn a_link_always_starts_the_app() {
        let first = |arg: &str| first_cmd([arg.into()].into_iter(), Path::new("/"));
        let good = first("wallgoat://add?url=https%3A%2F%2Fa.test");
        assert!(matches!(good, Ok(Some(Cmd::Suggest(_)))));
        let bad = first("wallgoat://add?url=file:///x");
        assert!(matches!(bad, Ok(Some(Cmd::Settings))));
        assert!(first("nope").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn an_argument_that_is_no_text_is_refused() {
        use std::os::unix::ffi::OsStringExt;

        let first = |args: Vec<OsString>| first_cmd(args.into_iter(), Path::new("/"));
        assert!(matches!(first(vec![]), Ok(None)));
        assert!(matches!(first(vec!["next".into()]), Ok(Some(Cmd::Next))));
        let name = OsString::from_vec(b"./caf\xe9".into());
        assert!(first(vec!["add".into(), name]).is_err());
    }
}
