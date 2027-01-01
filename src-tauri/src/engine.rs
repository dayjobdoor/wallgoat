use crate::{
    Shared,
    config::{Config, Look, Problem, Site, normalize_url},
    give_file,
    language::{is_japanese, text},
    log,
    page::{Folder, Folders, Page, SCHEME, is_website},
    platform, update,
};
use std::{
    env, mem,
    net::TcpStream,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, Theme, Url, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
    menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder},
    utils::platform::bundle_type,
    webview::{NewWindowResponse, Webview},
};
use tauri_plugin_wallpaper::{AttachOptions, WallpaperExt};

const TICK: Duration = Duration::from_secs(5);

/// A page that opens links in a row faster than this did not wait for the user.
const LINK_PAUSE: Duration = Duration::from_secs(5);

/// For WebView2; other systems ignore it. Behind the desktop icons Chromium can take a window for
/// covered and stop drawing it, so `CalculateNativeWinOcclusion` is off. The rest is the default of
/// wry, which this replaces. WebView2 refuses to open a window whose arguments differ.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --autoplay-policy=no-user-gesture-required";

#[derive(Clone, Debug)]
pub enum Cmd {
    Toggle,
    Browse,
    Reload,
    Next,
    Previous,
    Random,
    Select(usize),
    Add(String),
    /// The page that shows in browsing mode. Its address may hold more than the user wants to
    /// keep, so it is only suggested.
    AddPage,
    /// A link asks for this site. Anybody can make one, so the user has to agree.
    Suggest(String),
    /// The page in this window opened such a link itself.
    Follow {
        label: String,
        link: String,
    },
    Settings,
    /// Writes down what helps to find out why a wallpaper does not show.
    Diagnose,
    Update,
    /// There is this new version.
    Found(String),
    /// A thread that nobody waits for could not do its work.
    Failed(String),
    /// There is nothing to update to.
    UpToDate,
    /// With the reason.
    NotUpdated(String),
    Quit,
    /// The sender gets the result, so the settings window does not claim success too early.
    Save {
        config: Config,
        /// The fingerprint of the settings that the user edited.
        base_fingerprint: String,
        reply: Sender<Result<Option<Saved>, String>>,
    },
    /// This window is gone. While it is still in our list, we did not close it: the desktop shell
    /// restarted, its display went away, or the user closed it while browsing.
    Lost(String),
    /// The plugin gave up putting this window behind the icons. It reports that late when the
    /// desktop was not ready, for example right after login.
    NotPlaced {
        label: String,
        error: String,
    },
    /// The server of this window does not answer. It keeps trying.
    Offline(String),
    /// The server answered, at once or after a while.
    Online {
        label: String,
        at_once: bool,
    },
    /// Nobody can see this window now, or somebody can again.
    Covered {
        label: String,
        covered: bool,
    },
}

pub const USAGE: &str = "usage: wallgoat [toggle | browse | reload | next | previous | random | add <url or path> | add-page | settings | diagnose | update | quit]";

impl Cmd {
    /// For the command line, the tray menu ids and the links. A path that starts with a dot is
    /// relative to `cwd`; without the dot it would look like the name of a website.
    pub fn parse(args: &[&str], cwd: &Path) -> Result<Self, String> {
        Ok(match args {
            ["toggle"] => Self::Toggle,
            ["browse"] => Self::Browse,
            ["reload"] => Self::Reload,
            ["next"] => Self::Next,
            ["previous"] => Self::Previous,
            ["random"] => Self::Random,
            ["add-page"] => Self::AddPage,
            ["settings"] => Self::Settings,
            ["diagnose"] => Self::Diagnose,
            ["update"] => Self::Update,
            ["quit"] => Self::Quit,
            ["add", path] if path.starts_with('.') => {
                Self::Add(normalize_url(&cwd.join(path).to_string_lossy())?)
            }
            ["add", url] => Self::Add(normalize_url(url)?),
            [link] if Self::is_link(link) => Self::Suggest(suggestion(link)?),
            _ => return Err("unknown command".into()),
        })
    }

    pub fn is_link(arg: &str) -> bool {
        arg.starts_with("wallgoat:")
    }
}

/// The site in `wallgoat://add?url=…`. Only a website: a link has no business with local files,
/// and what counts as the path of one differs between systems.
fn suggestion(link: &str) -> Result<String, String> {
    let link = Url::parse(link).map_err(|e| format!("invalid link: {e}"))?;
    let mut pairs = link.query_pairs();
    let url = pairs.find(|(key, _)| key == "url").map(|(_, url)| url);
    let names_website = |url: &str| Url::parse(url).is_ok_and(|url| is_website(&url));
    match url.filter(|url| link.host_str() == Some("add") && names_website(url)) {
        Some(url) => normalize_url(&url),
        None => Err("this link names no website to add".into()),
    }
}

/// The address to suggest for the page a window shows `now`. The first page of a site may have
/// another address than the site, as with a local file or Shadertoy.
fn page_to_add(now: &Url, first: &Url, site: &str) -> Result<String, String> {
    if now == first {
        Ok(site.to_owned())
    } else if is_website(now) {
        Ok(now.to_string())
    } else {
        Err(text!(
            "only a website can be added from browsing mode",
            "操作モードから追加できるのは Web サイトだけです"
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub name: String,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
}

/// All displays from left to right.
pub fn displays(app: &AppHandle) -> tauri::Result<Vec<(Display, Monitor)>> {
    let mut monitors = app.available_monitors()?;
    monitors.sort_by_key(|monitor| (monitor.position().x, monitor.position().y));
    let names = monitors
        .iter()
        .map(|monitor| monitor.name().map_or("Display", |name| name));
    let displays: Vec<_> = distinct(names)
        .into_iter()
        .zip(&monitors)
        .map(|(name, monitor)| Display {
            name,
            position: *monitor.position(),
            size: *monitor.size(),
        })
        .collect();
    Ok(displays.into_iter().zip(monitors).collect())
}

/// On macOS and Wayland the name is the model, so two equal displays would be the same one to us.
fn distinct<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = Vec::new();
    let number = |name: &'a str| {
        seen.push(name);
        match seen.iter().filter(|other| **other == name).count() {
            1 => name.to_owned(),
            n => format!("{name} ({n})"),
        }
    };
    names.map(number).collect()
}

/// Everything that needs a new window when it changes. Other settings must stay out of here:
/// a new window loads the page again and loses its state.
#[derive(Clone, Debug, PartialEq)]
struct View {
    /// Without what only the engine and the menu use.
    site: Site,
    mute: bool,
    fps: u32,
    display: Display,
}

/// The windows the config asks for, one for each display. `None` while there is no display:
/// one will come back, so the windows wait for it.
fn wanted(config: &Config, paused: bool, displays: &[Display]) -> Option<Vec<View>> {
    if !config.enabled || paused || config.sites.is_empty() {
        return Some(Vec::new());
    }
    let view = |(i, display): (usize, &Display)| {
        let site = config.site_on(&display.name)?;
        Some(View {
            site: Site {
                title: String::new(),
                favorite: false,
                reload_minutes: 0,
                starts_at: String::new(),
                look: Look::None,
                ..site.clone()
            },
            // The same sound from several windows is never in step.
            mute: config.mute || i > 0,
            fps: config.fps,
            display: display.clone(),
        })
    };
    (!displays.is_empty()).then(|| displays.iter().enumerate().filter_map(view).collect())
}

/// The displays of these windows, with the main one first again: it has the sound, but a switch
/// puts its new window last.
fn displays_of(shown: &[View]) -> Vec<Display> {
    let mut shown: Vec<_> = shown.iter().collect();
    shown.sort_by_key(|view| view.mute);
    shown.into_iter().map(|view| view.display.clone()).collect()
}

/// Whether a switch shows anywhere. It does not while every display has a site of its own.
fn follows_switches(config: &Config, displays: &[Display]) -> bool {
    let is_pinned = |display: &Display| config.pinned.contains_key(&display.name);
    displays.is_empty() || !displays.iter().all(is_pinned)
}

fn missing(wanted: &[View], shown: &[View]) -> Vec<View> {
    let is_missing = |view: &&View| !shown.contains(view);
    wanted.iter().filter(is_missing).cloned().collect()
}

/// An old window stays until the new one on its display is up, so a switch does not flash the
/// desktop and a failure leaves the old page.
fn is_stale(view: &View, wanted: &[View], shown: &[View]) -> bool {
    let here = |other: &&View| other.display == view.display;
    let next = wanted.iter().find(here);
    next != Some(view) && next.is_none_or(|next| shown.contains(next))
}

/// The displays to use out of all of them, with the main one first. One that is unplugged falls
/// back to the primary one. Wayland has no primary.
fn used(
    mut all: Vec<Display>,
    config: &Config,
    primary: impl FnOnce() -> Option<PhysicalPosition<i32>>,
) -> Vec<Display> {
    let wanted = config.main_display.as_ref();
    let chosen = all.iter().position(|display| Some(&display.name) == wanted);
    let main = chosen.or_else(|| {
        let primary = primary()?;
        all.iter().position(|display| display.position == primary)
    });
    if let Some(main) = main {
        all.swap(0, main);
    }
    let is_pinned = |display: &Display| config.pinned.contains_key(&display.name);
    let mut is_main = true;
    all.retain(|display| mem::take(&mut is_main) || config.all_displays || is_pinned(display));
    all
}

/// Doubles up to about five minutes: each try may flash a window over the screen.
fn retry_delay(failures: u32) -> Duration {
    TICK * (1 << failures.min(6))
}

/// A window that stays this long works. The plugin may report a failure up to a minute late.
const SETTLED: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq)]
enum Load {
    Nothing,
    /// Find out first whether the server answers.
    Ask,
    /// The current page again.
    Again,
    /// `Again`, and find out along with it whether the server answers.
    AgainAndAsk,
    /// The address of the site. Reloading does nothing after a first load that failed.
    Fresh,
}

/// What we know about the server of a window. Decides when to load, so that a page stays while
/// its server does not answer.
struct Server {
    /// Not a local page or video, which are always there.
    is_web: bool,
    /// It has answered once, so there is a page to lose.
    reached: bool,
    /// Somebody is waiting for an answer already.
    asking: bool,
    /// It did not answer the last time.
    offline: bool,
}

impl Server {
    /// A new window loads by itself. We ask along with it.
    fn new(is_web: bool) -> Self {
        Self {
            is_web,
            reached: !is_web,
            asking: is_web,
            offline: false,
        }
    }

    /// The user wants the page again, and does not wait for an answer: on a network with a proxy
    /// it may never come. As with a new window, the server is unknown until it answers.
    fn reload_now(&mut self) -> Load {
        if !self.is_web || !self.reached {
            return self.reload();
        }
        self.reached = false;
        if mem::replace(&mut self.asking, true) {
            Load::Again
        } else {
            Load::AgainAndAsk
        }
    }

    /// It is time for the page again. A server that never answered us may still be there for the
    /// browser, behind a proxy for example, so there we just try.
    fn reload(&mut self) -> Load {
        match (self.reached, self.is_web) {
            (false, _) => Load::Fresh,
            (true, false) => Load::Again,
            (true, true) if mem::replace(&mut self.asking, true) => Load::Nothing,
            (true, true) => Load::Ask,
        }
    }

    /// The page comes back with the answer, so a timed reload has nothing to do. A server that
    /// never answered us may never do so, see `reload`.
    fn is_waiting(&self) -> bool {
        self.asking && self.reached
    }

    fn problem(&self, url: &Url) -> Option<String> {
        let host = url.host_str().unwrap_or_default();
        self.offline.then(|| {
            text!(
                "cannot reach {host}, trying again",
                "{host} につながりません。再試行しています"
            )
        })
    }

    fn answered(&mut self, at_once: bool) -> Load {
        self.asking = false;
        self.offline = false;
        match (mem::replace(&mut self.reached, true), at_once) {
            (true, _) => Load::Again,
            // The new window was loading the page anyway.
            (false, true) => Load::Nothing,
            (false, false) => Load::Fresh,
        }
    }
}

/// Sites that take over at a time or with the look of the system. It acts on a change only, so a
/// choice by hand stays.
#[derive(Default)]
struct Schedule {
    started: Option<u32>,
    look: Look,
}

impl Schedule {
    /// The site to switch to now. `look` is `None` while it is unknown.
    fn next(&mut self, config: &Config, minute: u32, look: Option<Look>) -> Option<usize> {
        let mut next = None;
        let started = config.started(minute);
        let start = started.map(|(start, _)| start);
        if mem::replace(&mut self.started, start) != start {
            next = started.map(|(_, site)| site);
        }
        if let Some(look) = look
            && self.look != look
        {
            let site = config.sites.iter().position(|site| site.look == look);
            self.look = look;
            next = site.or(next);
        }
        next.filter(|site| *site != config.current)
    }
}

struct Shown {
    window: WebviewWindow,
    view: View,
    url: Url,
    server: Server,
    /// By the clock on the wall: `Instant` stands still while the computer sleeps, and a page is
    /// old after a night too.
    loaded_at: SystemTime,
    covered: bool,
}

impl Shown {
    fn load(&mut self, app: &AppHandle, how: Load) -> Result<(), String> {
        let done = match how {
            Load::Nothing => return Ok(()),
            Load::Ask => {
                ask(app, self.window.label(), &self.url);
                return Ok(());
            }
            Load::Again => self.window.reload(),
            Load::AgainAndAsk => {
                ask(app, self.window.label(), &self.url);
                self.window.reload()
            }
            Load::Fresh => self.window.navigate(self.url.clone()),
        };
        self.loaded_at = SystemTime::now();
        done.map_err(|e| e.to_string())
    }

    /// Kept here and not in `Engine::error`: the answer of one server says nothing about another,
    /// and the problem goes away with the window.
    fn problem(&self) -> Option<String> {
        self.server.problem(&self.url)
    }
}

/// The site a link asked for, until the settings window takes it.
#[derive(Default)]
pub struct Suggested(pub Mutex<Option<String>>);

#[derive(serde::Serialize)]
pub struct Saved {
    pub config: Config,
    pub fingerprint: String,
    /// What went wrong after the settings were saved.
    pub problem: Option<String>,
}

/// The only owner of the wallpaper windows. Runs on its own thread, one command at a time.
pub struct Engine {
    app: AppHandle,
    config: Config,
    path: PathBuf,
    /// Off after a problem that blocks saving, until the next start.
    can_save: bool,
    shared: Shared,
    shown: Vec<Shown>,
    /// For the label of the next window. A label must not come back while its window goes away.
    windows_opened: usize,
    /// Only the window on this display comes to the front. The others stay wallpapers.
    browsing: Option<Display>,
    /// The ones that the settings window lists.
    listed_displays: Vec<String>,
    switched_at: Instant,
    ticked_at: Instant,
    checked_at: Instant,
    schedule: Schedule,
    failures: u32,
    /// One of the failures was a window, not just a site that is missing.
    window_failed: bool,
    retry_at: Instant,
    /// Shown in the tray menu, because the settings window is usually closed.
    error: Option<String>,
    /// What `error` said when an update failed, so that a later success takes only that away.
    update_error: Option<String>,
    /// The same for browsing mode and `add-page`.
    browsing_error: Option<String>,
    /// Shown there too, but nothing is wrong.
    notice: Option<String>,
    new_version: Option<String>,
    is_updating: bool,
    /// When a page last opened a link to add a site.
    link_at: Option<Instant>,
}

impl Engine {
    pub fn new(app: AppHandle, path: PathBuf, shared: Shared) -> Self {
        let config = shared.lock().unwrap().clone();
        Self {
            app,
            config,
            path,
            can_save: true,
            shared,
            shown: Vec::new(),
            windows_opened: 0,
            browsing: None,
            listed_displays: Vec::new(),
            switched_at: Instant::now(),
            ticked_at: Instant::now(),
            checked_at: Instant::now(),
            schedule: Schedule::default(),
            failures: 0,
            window_failed: false,
            retry_at: Instant::now(),
            error: None,
            update_error: None,
            browsing_error: None,
            notice: None,
            new_version: None,
            is_updating: false,
            link_at: None,
        }
    }

    pub fn run(mut self, commands: Receiver<Cmd>, problem: Option<Problem>) {
        self.can_save = !problem.as_ref().is_some_and(|p| p.blocks_saving);
        // WebKit on the Mac and Wayland compositors stop a covered page by themselves. X11 does
        // not. Where the plugin cannot tell, everything keeps running.
        if cfg!(not(target_os = "macos")) {
            let _ = self.app.wallpaper().start_occlusion_monitor();
        }
        update::watch(self.app.clone());
        self.follow_schedule();
        let _ = self.report(|e| e.change(e.config.clone(), true));
        if self.config.sites.is_empty() {
            let _ = self.report(|e| e.open_settings());
        }
        if let Some(problem) = problem {
            let _ = self.report(|_| Err(problem.text));
        }
        loop {
            // Somebody who edits a local page wants to see it soon.
            let has_folder = !self.app.state::<Folders>().0.lock().unwrap().is_empty();
            let every = if has_folder {
                Duration::from_secs(1)
            } else {
                TICK
            };
            match commands.recv_timeout(every.saturating_sub(self.checked_at.elapsed())) {
                Ok(Cmd::Quit) => return self.app.exit(0),
                Ok(Cmd::Save {
                    config,
                    base_fingerprint,
                    reply,
                }) => {
                    let _ = reply.send(self.save(config, &base_fingerprint));
                }
                // Every window we close ourselves ends up here too.
                Ok(Cmd::Lost(label) | Cmd::Offline(label) | Cmd::Online { label, .. })
                    if self.find(&label).is_none() => {}
                // Sent before the window came to the front.
                Ok(Cmd::NotPlaced { label, .. } | Cmd::Covered { label, .. })
                    if self
                        .find(&label)
                        .is_none_or(|i| self.is_browsing(&self.shown[i].view.display)) => {}
                Ok(Cmd::Follow { label, link }) => {
                    // Otherwise nobody clicked, and a wallpaper must not open the settings itself.
                    let shown = self.find(&label).map(|i| &self.shown[i].view.display);
                    if shown.is_some_and(|display| self.is_browsing(display))
                        && let Ok(cmd) = Cmd::parse(&[&link], Path::new(""))
                        // Each one brings the settings to the front.
                        && self
                            .link_at
                            .replace(Instant::now())
                            .is_none_or(|last| last.elapsed() >= LINK_PAUSE)
                    {
                        let _ = self.report(|e| e.handle(cmd));
                    }
                }
                Ok(Cmd::Covered { label, covered }) => {
                    let _ = self.cover(&label, covered);
                }
                Ok(cmd) => {
                    let _ = self.report(|e| e.handle(cmd));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Not only after a timeout: a page can send links faster than that, without an end.
            let now = Instant::now();
            if now - self.checked_at >= every {
                self.checked_at = now;
                self.follow_files();
                if now - self.ticked_at >= TICK {
                    self.ticked_at = now;
                    self.tick();
                }
            }
        }
    }

    /// Always updates the menu: a click has already flipped the check mark of its item.
    fn report(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let result = action(self);
        if let Err(e) = &result {
            self.tell(e);
            self.error = Some(e.clone());
        }
        if let Err(e) = self.update_menu() {
            log(e);
        }
        result
    }

    fn tell(&self, problem: &str) {
        log(problem);
        let _ = self.app.emit("wallgoat-message", problem);
    }

    /// The one to show, because there is room for one only.
    fn problem(&self) -> Option<String> {
        let offline = || self.shown.iter().find_map(Shown::problem);
        self.error.clone().or_else(offline)
    }

    fn handle(&mut self, cmd: Cmd) -> Result<(), String> {
        let mut next = self.config.clone();
        match cmd {
            Cmd::Next | Cmd::Previous | Cmd::Random | Cmd::Select(_)
                if !follows_switches(&next, &self.used_displays()) =>
            {
                return Err(text!(
                    "every display always shows its own site, see the settings",
                    "すべての画面が固定のサイトを表示しています。設定を確認してください"
                ));
            }
            Cmd::Toggle => next.enabled = !next.enabled,
            Cmd::Next => next.go_next(),
            Cmd::Previous => next.go_previous(),
            Cmd::Random => {
                let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
                next.pick_another(now.map_or(0, |d| d.subsec_micros() as usize));
            }
            Cmd::Select(index) => next.current = index.min(next.sites.len().saturating_sub(1)),
            Cmd::Add(url) => {
                // A path with a typo should not end up in the list.
                Page::find(&url, true)?;
                next.sites.push(Site {
                    url,
                    ..Site::default()
                });
                next.current = next.sites.len() - 1;
            }
            Cmd::Suggest(url) => return self.suggest(url),
            Cmd::AddPage | Cmd::Browse => {
                // No change of the settings follows, which would clear it.
                if self.error == self.browsing_error.take() {
                    self.error = None;
                }
                let result = match cmd {
                    Cmd::AddPage => self.add_page(),
                    _ => self.toggle_browsing(),
                };
                self.browsing_error = result.clone().err();
                return result;
            }
            Cmd::Reload => return self.reload(|_| true, Server::reload_now),
            Cmd::Online { label, at_once } => return self.online(&label, at_once),
            Cmd::Offline(label) => {
                if let Some(i) = self.find(&label) {
                    self.shown[i].server.offline = true;
                    if let Some(problem) = self.shown[i].problem() {
                        self.tell(&problem);
                    }
                }
                return Ok(());
            }
            Cmd::Settings => return self.open_settings(),
            Cmd::Diagnose => return self.diagnose(),
            Cmd::Update => {
                self.notice = None;
                if !mem::replace(&mut self.is_updating, true) {
                    update::install(self.app.clone());
                }
                return Ok(());
            }
            Cmd::Failed(error) => return Err(error),
            Cmd::Found(version) => {
                self.new_version = Some(version);
                return Ok(());
            }
            Cmd::UpToDate => {
                self.is_updating = false;
                self.new_version = None;
                if self.error == self.update_error.take() {
                    self.error = None;
                }
                let version = &self.app.package_info().version;
                let notice = text!("{version} is the newest version", "{version} は最新です");
                let _ = self.app.emit("wallgoat-message", &notice);
                self.notice = Some(notice);
                return Ok(());
            }
            Cmd::NotUpdated(error) => {
                self.is_updating = false;
                self.update_error = Some(error.clone());
                return Err(error);
            }
            Cmd::Lost(label) => {
                self.close(&label);
                // Comes back at once, but not over and over while the desktop shell keeps crashing.
                let is_first = !mem::replace(&mut self.window_failed, true);
                self.back_off();
                return match self.wanted(&self.used_displays()) {
                    Some(wanted) => self.apply(&wanted, is_first),
                    None => Ok(()),
                };
            }
            Cmd::NotPlaced { label, error } => {
                self.close(&label);
                self.window_failed = true;
                self.back_off();
                return Err(error);
            }
            Cmd::Quit | Cmd::Save { .. } | Cmd::Covered { .. } | Cmd::Follow { .. } => {
                unreachable!("handled by run")
            }
        }
        self.change(next, true)
    }

    fn add_page(&self) -> Result<(), String> {
        let is_browsing = |shown: &&Shown| self.is_browsing(&shown.view.display);
        let shown = self.shown.iter().find(is_browsing);
        let shown = shown.ok_or_else(|| {
            text!(
                "turn browsing mode on first",
                "先に操作モードをオンにしてください"
            )
        })?;
        let now = shown.window.url().map_err(|e| e.to_string())?;
        self.suggest(page_to_add(&now, &shown.url, &shown.view.site.url)?)
    }

    fn suggest(&self, url: String) -> Result<(), String> {
        *self.app.state::<Suggested>().0.lock().unwrap() = Some(url);
        self.open_settings()?;
        self.app
            .emit("wallgoat-suggested", ())
            .map_err(|e| e.to_string())
    }

    /// `None` when something else changed the settings since, which the user has not seen yet.
    fn save(&mut self, config: Config, base_fingerprint: &str) -> Result<Option<Saved>, String> {
        let Some(config) = self.config.edited_to(config, base_fingerprint) else {
            return Ok(None);
        };
        match self.report(|e| e.change(config.clone(), true)) {
            Err(e) if self.config != config => Err(e),
            result => Ok(Some(Saved {
                fingerprint: config.fingerprint(),
                config,
                problem: result.err(),
            })),
        }
    }

    /// Tries again at once, except for a timer where windows fail: that would flash one over the
    /// screen each time. A site that is missing opens no window and must not hold up the next.
    fn change(&mut self, next: Config, by_hand: bool) -> Result<(), String> {
        if by_hand || !self.window_failed {
            self.failures = 0;
            self.window_failed = false;
            self.retry_at = Instant::now();
        }
        let may_open = Instant::now() >= self.retry_at;
        self.notice = None;
        if may_open {
            self.error = None;
        }
        if next != self.config {
            if !self.can_save {
                let path = self.path.display();
                return Err(text!(
                    "correct {path} and start again to save",
                    "保存するには、{path} を直して起動し直してください"
                ));
            }
            next.save(&self.path).map_err(|e| {
                text!(
                    "cannot save {}: {e}",
                    "{} を保存できません: {e}",
                    self.path.display()
                )
            })?;
            if next.current != self.config.current {
                self.switched_at = Instant::now();
            }
            if !next.check_updates {
                self.new_version = None;
            }
            self.config = next;
            *self.shared.lock().unwrap() = self.config.clone();
            let _ = self.app.emit("wallgoat-changed", ());
        }
        let result = match self.wanted(&self.used_displays()) {
            Some(wanted) => self.apply(&wanted, may_open),
            None => Ok(()),
        };
        self.shown.iter().fold(result, |result, shown| {
            let opacity = self.opacity(&shown.view.display);
            result.and(platform::set_opacity(&shown.window, opacity))
        })
    }

    fn follow_files(&mut self) {
        let folders = self.app.state::<Folders>().inner();
        let changed: Vec<_> = self
            .shown
            .iter()
            .filter(|shown| !shown.covered)
            .map(|shown| shown.window.label().to_owned())
            .filter(|label| folders.take_changed(label))
            .collect();
        if !changed.is_empty() {
            let is_changed = |shown: &Shown| changed.iter().any(|l| l == shown.window.label());
            let _ = self.report(|e| e.reload(is_changed, Server::reload));
        }
    }

    fn follow_schedule(&mut self) {
        if self.browsing.is_some() {
            return;
        }
        let window = self.shown.first().map(|shown| &shown.window);
        let theme = window.and_then(|window| window.theme().ok());
        let look = theme.map(|theme| match theme {
            Theme::Dark => Look::Dark,
            _ => Look::Light,
        });
        let minute = platform::minute_of_day();
        if let Some(current) = self.schedule.next(&self.config, minute, look) {
            let next = Config {
                current,
                ..self.config.clone()
            };
            let _ = self.report(|e| e.change(next, false));
        }
    }

    fn tick(&mut self) {
        self.follow_schedule();
        let _ = self.ask_covered();
        // Asking costs a visit to the main thread, and nobody else listens.
        if self.app.get_webview_window("settings").is_some() {
            let all = displays(&self.app).unwrap_or_default();
            let names: Vec<_> = all.into_iter().map(|(display, _)| display.name).collect();
            if names != self.listed_displays {
                self.listed_displays = names;
                let _ = self.app.emit("wallgoat-changed", ());
            }
        }
        // Following the displays while browsing would throw away what the user is doing.
        let displays = if self.browsing.is_some() {
            displays_of(&self.views())
        } else {
            self.used_displays()
        };
        if let Some(wanted) = self.wanted(&displays) {
            let shown = self.views();
            let may_open = Instant::now() >= self.retry_at;
            let is_missing = !missing(&wanted, &shown).is_empty();
            if !is_missing && self.retry_at.elapsed() >= SETTLED {
                self.failures = 0;
                self.window_failed = false;
            }
            let opens = may_open && is_missing;
            if opens {
                self.error = None;
            }
            if opens || shown.iter().any(|view| is_stale(view, &wanted, &shown)) {
                let _ = self.report(|e| e.apply(&wanted, may_open));
            }
        }

        let minutes = |minutes: u32| Duration::from_secs(60 * u64::from(minutes));
        let every = minutes(self.config.switch_minutes);
        let can_switch = self.browsing.is_none()
            && self.config.can_switch()
            && follows_switches(&self.config, &displays);
        if !every.is_zero() && can_switch && self.switched_at.elapsed() >= every {
            // Also when it cannot be saved. Otherwise it would fail again at every tick.
            self.switched_at = Instant::now();
            let mut next = self.config.clone();
            next.go_next();
            let _ = self.report(|e| e.change(next, false));
        }

        let (config, browsing) = (self.config.clone(), self.browsing.clone());
        // A covered page would start to play its videos. It gets its turn when it shows again.
        let due = |shown: &Shown| {
            let display = &shown.view.display;
            let site = config.site_on(&display.name);
            let every = minutes(site.map_or(0, |site| site.reload_minutes));
            !every.is_zero()
                && shown.loaded_at.elapsed().is_ok_and(|age| age >= every)
                && !shown.server.is_waiting()
                && !shown.covered
                && browsing.as_ref() != Some(display)
        };
        if self.shown.iter().any(due) {
            let _ = self.report(|e| e.reload(due, Server::reload));
        }
    }

    fn wanted(&self, displays: &[Display]) -> Option<Vec<View>> {
        let paused = self.config.off_on_battery && platform::on_battery();
        wanted(&self.config, paused, displays)
    }

    fn views(&self) -> Vec<View> {
        self.shown.iter().map(|shown| shown.view.clone()).collect()
    }

    /// Opens what is missing, then closes what is left over. A display that fails does not stop
    /// the others.
    fn apply(&mut self, wanted: &[View], may_open: bool) -> Result<(), String> {
        let mut result = Ok(());
        if may_open {
            for view in missing(wanted, &self.views()) {
                result = result.and(self.open(view));
            }
            if result.is_err() {
                self.back_off();
            }
        }
        let views = self.views();
        self.shown.retain(|shown| {
            let stale = is_stale(&shown.view, wanted, &views);
            if stale {
                let _ = shown.window.destroy();
            }
            !stale
        });
        self.stop_browsing_nothing();
        result
    }

    fn stop_browsing_nothing(&mut self) {
        let shown = &self.shown;
        self.browsing
            .take_if(|display| !shown.iter().any(|shown| shown.view.display == *display));
    }

    fn find(&self, label: &str) -> Option<usize> {
        self.shown
            .iter()
            .position(|shown| shown.window.label() == label)
    }

    fn cover(&mut self, label: &str, covered: bool) -> Result<(), String> {
        let Some(i) = self.find(label) else {
            return Ok(());
        };
        if mem::replace(&mut self.shown[i].covered, covered) == covered {
            return Ok(());
        }
        set_running(&self.shown[i].window, !covered)
    }

    fn close(&mut self, label: &str) {
        if let Some(i) = self.find(label) {
            let _ = self.shown.remove(i).window.destroy();
            self.stop_browsing_nothing();
        }
    }

    fn back_off(&mut self) {
        self.retry_at = Instant::now() + retry_delay(self.failures);
        self.failures = self.failures.saturating_add(1);
    }

    fn reload(
        &mut self,
        which: impl Fn(&Shown) -> bool,
        how: impl Fn(&mut Server) -> Load,
    ) -> Result<(), String> {
        let mut result = Ok(());
        for shown in self.shown.iter_mut().filter(|shown| which(shown)) {
            let how = how(&mut shown.server);
            result = result.and(shown.load(&self.app, how));
        }
        result
    }

    fn online(&mut self, label: &str, at_once: bool) -> Result<(), String> {
        let Some(i) = self.find(label) else {
            return Ok(());
        };
        let how = self.shown[i].server.answered(at_once);
        self.shown[i].load(&self.app, how)
    }

    fn open(&mut self, view: View) -> Result<(), String> {
        self.windows_opened += 1;
        let monitor = self.monitor(&view.display)?;
        let page = Page::find(&view.site.url, view.mute)?;
        let is_web = matches!(page, Page::Web(_));
        let built = self.build(&view, &monitor, page);
        let (window, url) = built.inspect_err(|_| self.window_failed = true)?;
        if let Err(e) = self.place(&window, &view.display, &monitor) {
            self.window_failed = true;
            // It would cover the whole screen.
            let _ = window.destroy();
            return Err(e);
        }
        if is_web {
            ask(&self.app, window.label(), &url);
        }
        self.shown.push(Shown {
            window,
            view,
            loaded_at: SystemTime::now(),
            covered: false,
            url,
            server: Server::new(is_web),
        });
        Ok(())
    }

    fn build(
        &self,
        view: &View,
        monitor: &Monitor,
        page: Page,
    ) -> Result<(WebviewWindow, Url), String> {
        let site = &view.site;
        let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
        let position = monitor.position().to_logical::<f64>(monitor.scale_factor());
        let label = format!("wallpaper-{}", self.windows_opened);
        let media = page.media();
        let (url, address) = match page {
            Page::Web(url) | Page::Video(url) => (url.clone(), WebviewUrl::External(url)),
            Page::Folder { root, url } => {
                let folders = self.app.state::<Folders>();
                folders
                    .0
                    .lock()
                    .unwrap()
                    .insert(label.clone(), Folder::new(root));
                (url.clone(), WebviewUrl::CustomProtocol(url))
            }
        };

        let (app, popup_label) = (self.app.clone(), label.clone());
        let (link_app, link_label) = (self.app.clone(), label.clone());
        let mut builder = WebviewWindowBuilder::new(&self.app, &label, address)
            .title("Wallgoat")
            .inner_size(size.width, size.height)
            .position(position.x, position.y)
            .decorations(false)
            // On Windows it adds an invisible edge, which moves the page to the right.
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .additional_browser_args(BROWSER_ARGS)
            .initialization_script(inject(view, media))
            .on_navigation(move |url| {
                // Except on Windows, local pages have the same scheme, but another host.
                if url.scheme() != SCHEME || url.host_str() != Some("add") {
                    return true;
                }
                let (label, link) = (link_label.clone(), url.to_string());
                let commands = link_app.state::<Sender<Cmd>>();
                let _ = commands.send(Cmd::Follow { label, link });
                false
            })
            .on_new_window(move |url, _| {
                // Not to a file: the page cannot open one by itself either.
                let is_page = ["http", "https", SCHEME].contains(&url.scheme());
                if let Some(window) = app.get_webview_window(&popup_label)
                    && is_page
                {
                    let _ = window.navigate(url);
                }
                NewWindowResponse::Deny
            });
        // The Mac saves nothing without this. With it, WebKit would no longer show a picture that
        // its server marks as a download.
        if cfg!(not(target_os = "macos")) {
            builder = builder.on_download(|_, _| false);
        }
        if !site.js.trim().is_empty() {
            // A separate script, so a syntax error in it cannot break ours.
            let js = &site.js;
            builder = builder.initialization_script(format!(
                "document.addEventListener('DOMContentLoaded', () => {{\n{js}\n}});"
            ));
        }
        let window = builder.build().map_err(|e| {
            let folders = self.app.state::<Folders>();
            folders.0.lock().unwrap().remove(&label);
            e.to_string()
        })?;
        let app = self.app.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::Destroyed = event {
                app.state::<Folders>().0.lock().unwrap().remove(&label);
                let _ = app.state::<Sender<Cmd>>().send(Cmd::Lost(label.clone()));
            }
        });
        Ok((window, url))
    }

    fn is_browsing(&self, display: &Display) -> bool {
        self.browsing.as_ref() == Some(display)
    }

    fn opacity(&self, display: &Display) -> u32 {
        if self.is_browsing(display) {
            100
        } else {
            self.config.opacity
        }
    }

    /// Puts the window behind the desktop icons, or in front of them while browsing.
    fn place(
        &self,
        window: &WebviewWindow,
        display: &Display,
        monitor: &Monitor,
    ) -> Result<(), String> {
        let browsing = self.is_browsing(display);
        platform::set_opacity(window, self.opacity(display))?;
        if platform::place(window, monitor, browsing)? {
            return Ok(());
        }
        let wallpaper = self.app.wallpaper();
        if browsing {
            if wallpaper.is_attached(window.label()) {
                wallpaper.detach_window(window).map_err(|e| e.to_string())?;
            }
            window
                .show()
                .and_then(|()| window.set_focus())
                .map_err(|e| e.to_string())
        } else {
            window.show().map_err(|e| e.to_string())?;
            let options = AttachOptions {
                monitor: monitor.name().cloned(),
                ..AttachOptions::default()
            };
            wallpaper
                .attach_window_with(window, options)
                .map_err(|e| e.to_string())
        }
    }

    fn toggle_browsing(&mut self) -> Result<(), String> {
        let display = self.browsing.take();
        let shown = if let Some(display) = &display {
            self.shown.iter().find(|s| s.view.display == *display)
        } else {
            let main = self.used_displays().into_iter().next();
            let on_main = |shown: &&Shown| Some(&shown.view.display) == main.as_ref();
            self.shown.iter().find(on_main).or(self.shown.first())
        };
        let shown = shown.ok_or_else(|| {
            text!(
                "turn the wallpaper on and add a site first",
                "先に壁紙をオンにして、サイトを追加してください"
            )
        })?;
        let window = shown.window.clone();
        let here = shown.view.display.clone();
        let monitor = self.monitor(&here);
        if display.is_none() {
            self.browsing = Some(here.clone());
        }
        let placed = monitor.and_then(|monitor| {
            if self.browsing.is_some() {
                // Once it is no wallpaper any more, nothing reports that it can be seen.
                self.cover(window.label(), false)?;
            }
            self.place(&window, &here, &monitor)?;
            if self.browsing.is_none() {
                self.ask_covered()?;
            }
            Ok(())
        });
        if placed.is_err() {
            // It would cover the whole screen. A later tick opens a new one.
            self.close(window.label());
            self.window_failed = true;
            self.back_off();
        }
        placed
    }

    /// The plugin only reports changes, and none for a window that is browsing. Right after that it
    /// may still answer that our own window covers the display, and then nothing says that it does
    /// not. So `tick` asks again.
    fn ask_covered(&mut self) -> Result<(), String> {
        // Where `run` started no occlusion monitor, nothing would ever show the page again.
        let wallpaper = self.app.wallpaper();
        if cfg!(target_os = "macos") || !wallpaper.capabilities().occlusion {
            return Ok(());
        }
        for one in wallpaper.visibility().unwrap_or_default() {
            for label in &one.window_labels {
                let is_wallpaper = |i: usize| !self.is_browsing(&self.shown[i].view.display);
                if self.find(label).is_some_and(is_wallpaper) {
                    self.cover(label, !one.visible)?;
                }
            }
        }
        Ok(())
    }

    fn used_displays(&self) -> Vec<Display> {
        let all = displays(&self.app).unwrap_or_default();
        let all = all.into_iter().map(|(display, _)| display).collect();
        used(all, &self.config, || {
            let primary = self.app.primary_monitor().ok()??;
            Some(*primary.position())
        })
    }

    fn monitor(&self, wanted: &Display) -> Result<Monitor, String> {
        let all = displays(&self.app).map_err(|e| e.to_string())?;
        all.into_iter()
            .find_map(|(display, monitor)| (display == *wanted).then_some(monitor))
            .ok_or_else(|| text!("the display is gone", "画面が見つかりません"))
    }

    fn open_settings(&self) -> Result<(), String> {
        let window = match self.app.get_webview_window("settings") {
            Some(window) => window,
            None => WebviewWindowBuilder::new(&self.app, "settings", settings_page())
                .title(text!("Wallgoat Settings", "Wallgoat の設定"))
                .inner_size(640.0, 720.0)
                .additional_browser_args(BROWSER_ARGS)
                .build()
                .map_err(|e| e.to_string())?,
        };
        window
            .show()
            .and_then(|()| window.set_focus())
            .map_err(|e| e.to_string())
    }

    /// The text is meant for a public issue. Only the last problem can name a site or a file.
    fn diagnose(&self) -> Result<(), String> {
        let kind = bundle_type().filter(|_| update::is_packaged());
        let package = kind.map_or("no package".into(), |kind| format!("{kind:?}"));
        let mut lines = vec![
            text!(
                "Read this before you share it. A problem can name a website or a file.",
                "共有する前に読んでください。「problem」の行には、サイトやファイルの名前が入ることがあります。"
            ),
            format!(
                "Wallgoat {} for {} {}, {package}",
                self.app.package_info().version,
                env::consts::OS,
                env::consts::ARCH
            ),
            format!("system: {}", platform::describe()),
            format!("web view: {}", tauri::webview_version().unwrap_or_default()),
        ];
        match displays(&self.app) {
            Ok(displays) => lines.extend(displays.into_iter().map(|(display, monitor)| {
                format!("display: {display:?}, scale {}", monitor.scale_factor())
            })),
            Err(e) => lines.push(format!("display: {e}")),
        }
        let config = &self.config;
        lines.push(format!(
            "settings: {} sites, shown {}, opacity {}, frames {}, all displays {}, {} pinned, \
             off on battery {}",
            config.sites.len(),
            config.enabled,
            config.opacity,
            config.fps,
            config.all_displays,
            config.pinned.len(),
            config.off_on_battery,
        ));
        let wallpaper = self.app.wallpaper();
        for shown in &self.shown {
            let label = shown.window.label();
            let is_attached = wallpaper.is_attached(label);
            lines.push(format!(
                "window: {label} on {:?}, attached {is_attached}, browsing {}, covered {}, {}, \
                 answered {}",
                shown.view.display.name,
                self.is_browsing(&shown.view.display),
                shown.covered,
                if shown.server.is_web {
                    "website"
                } else {
                    "local"
                },
                shown.server.reached,
            ));
        }
        lines.push(format!("plugin: {:?}", wallpaper.capabilities()));
        lines.push(format!("failures: {}", self.failures));
        lines.push(format!(
            "problem: {}",
            self.problem().as_deref().unwrap_or("none")
        ));
        let dump = wallpaper.dump_desktop().unwrap_or_else(|e| e.to_string());
        lines.push(without_other_apps(&dump));

        let text = lines.join("\n") + "\n";
        let path = give_file(&self.app, "wallgoat-report", "txt", &text)?;
        let commands = self.app.state::<Sender<Cmd>>().inner().clone();
        platform::open(path, move |error| {
            let _ = commands.send(Cmd::Failed(error));
        });
        Ok(())
    }

    fn update_menu(&self) -> Result<(), String> {
        let tray = self
            .app
            .tray_by_id("main")
            .ok_or_else(|| text!("the tray icon is missing", "トレイアイコンがありません"))?;
        let menu = self.menu().map_err(|e| e.to_string())?;
        tray.set_menu(Some(menu)).map_err(|e| e.to_string())
    }

    fn menu(&self) -> tauri::Result<Menu<tauri::Wry>> {
        let app = &self.app;
        let check = |id: &str, text: &str, checked: bool, enabled: bool| {
            CheckMenuItemBuilder::with_id(id, menu_text(text))
                .checked(checked)
                .enabled(enabled)
                .build(app)
        };
        let item = |id: &str, text: &str, enabled: bool| {
            MenuItemBuilder::with_id(id, menu_text(text))
                .enabled(enabled)
                .build(app)
        };
        let can_select = follows_switches(&self.config, &self.used_displays());
        let can_switch = can_select && self.config.can_switch();
        let has_window = !self.shown.is_empty();

        let mut menu = MenuBuilder::new(app);
        if let Some(error) = self.problem() {
            menu = menu
                .item(&item("error", &format!("⚠ {error}"), false)?)
                .separator();
        }
        if let Some(notice) = &self.notice {
            menu = menu.item(&item("notice", notice, false)?).separator();
        }
        if let Some(version) = &self.new_version {
            let text = match self.is_updating {
                true => text!("Updating to {version}…", "{version} に更新しています…"),
                false => text!(
                    "Update to {version} and restart",
                    "{version} に更新して再起動"
                ),
            };
            menu = menu
                .item(&item("update", &text, !self.is_updating)?)
                .separator();
        }
        menu = menu
            .item(&check(
                "toggle",
                &text!("Show wallpaper", "壁紙を表示"),
                self.config.enabled,
                true,
            )?)
            .item(&check(
                "browse",
                &text!("Browsing mode", "操作モード"),
                self.browsing.is_some(),
                has_window,
            )?);
        if self.browsing.is_some() {
            menu = menu.item(&item(
                "add-page",
                &text!("Add this page…", "このページを追加…"),
                true,
            )?);
        }
        menu = menu
            .item(&item("reload", &text!("Reload", "再読み込み"), has_window)?)
            .separator();
        let sites = self.config.sites.iter().enumerate();
        let (favorites, others): (Vec<_>, Vec<_>) = sites.partition(|(_, site)| site.favorite);
        for (i, site) in favorites.into_iter().chain(others) {
            let star = if site.favorite { "★ " } else { "" };
            menu = menu.item(&check(
                &format!("site:{i}"),
                &format!("{star}{}", site.label()),
                i == self.config.current,
                can_select,
            )?);
        }
        menu.item(&item(
            "next",
            &text!("Next site", "次のサイト"),
            can_switch,
        )?)
        .item(&item(
            "previous",
            &text!("Previous site", "前のサイト"),
            can_switch,
        )?)
        .item(&item(
            "random",
            &text!("Random site", "ランダムなサイト"),
            can_switch,
        )?)
        .separator()
        .item(&item("settings", &text!("Settings…", "設定…"), true)?)
        .item(&item(
            "diagnose",
            &text!("Report for a problem", "問題のレポートを作成"),
            true,
        )?)
        .item(&item(
            "quit",
            &text!("Quit Wallgoat", "Wallgoat を終了"),
            true,
        )?)
        .build()
    }
}

/// The desktop of Windows, and what our own window is made of.
const WINDOWS_CLASSES: [&str; 6] = [
    "Progman",
    "WorkerW",
    "SHELLDLL_DefView",
    "SysListView32",
    "Tauri Window",
    "WRY_WEBVIEW",
];

/// What draws the desktop or places windows on X11. Anything else there can be another wallpaper.
const X11_DESKTOPS: [&str; 12] = [
    "caja",
    "compton",
    "gnome-shell",
    "kwin",
    "mutter",
    "nautilus",
    "nemo",
    "pcmanfm",
    "picom",
    "plasmashell",
    "xfdesktop",
    "xfwm4",
];

/// On X11 the plugin lists every window with the name of its app, and its title at the end in
/// quotes. That says what the user runs, and can be a mail or the page in a browser. On the Mac it
/// lists the apps with a window at the level of the desktop, which can be another wallpaper. So can
/// a window inside the desktop on Windows, where the class often holds the name of the app.
fn without_other_apps(dump: &str) -> String {
    let known = ["Finder", "Dock", "Window Server", "WindowManager"];
    let is_ours = |app: &str| app.to_lowercase().contains("wallgoat");
    let is_x11_desktop = |app: &str| {
        let app = app.to_lowercase();
        X11_DESKTOPS.iter().any(|desktop| app.contains(desktop))
    };
    let line = |line: &str| {
        // Only the Mac numbers its windows like this. The title of an X11 window can hold anything.
        if line.trim_start().starts_with('#')
            && let Some((app, details)) = line.rsplit_once(" layer=")
        {
            let owner = app.trim_start().split_once(' ').map(|(_, owner)| owner);
            let is_known = owner.is_some_and(|owner| {
                known.contains(&owner) || owner.eq_ignore_ascii_case("wallgoat")
            });
            let app = if is_known { app } else { "  other app" };
            return format!("{app} layer={details}");
        }
        // X11 again, without a type: who owns a role, and the windows of the desktop.
        let mut words = line.trim_start().splitn(3, ' ');
        let (first, second) = (words.next(), words.next());
        let rest = words.next().unwrap_or_default();
        let owner = ["desktop manager: ", "compositor: "]
            .iter()
            .find_map(|role| line.strip_prefix(role))
            .and_then(|owner| owner.split_once(' '))
            .map(|(_, app)| app);
        let is_window = first.is_some_and(|id| id.starts_with("0x"))
            && second.is_some_and(|depth| depth.starts_with("depth="));
        let app = owner.or_else(|| is_window.then(|| rest.rsplit_once(' ').map_or(rest, |w| w.0)));
        if let Some(app) = app {
            // A dash stands for a window that does not say what it is.
            let is_known = ["", "-"].contains(&app) || is_ours(app) || is_x11_desktop(app);
            return if is_known {
                line.to_owned()
            } else {
                line.replacen(app, "other app", 1)
            };
        }
        let Some((app, details)) = line.split_once(" type=") else {
            // Windows. The class can hold anything, the details behind it are numbers.
            let Some((window, details)) = line.rsplit_once(" style=") else {
                return line.to_owned();
            };
            let class = window.trim_start().split_once(' ');
            let class = class.map_or(window, |(_, class)| class);
            // What is in front of the class shows which window is inside of which.
            let place = &window[..window.len() - class.len()];
            let is_known = WINDOWS_CLASSES.contains(&class.trim_end());
            let class = if is_known { class } else { "other app" };
            return format!("{place}{class} style={details}");
        };
        let details = details.split('"').next().unwrap_or_default().trim_end();
        let is_known = is_ours(app) || details.starts_with("DESKTOP") && is_x11_desktop(app);
        let app = if is_known { app } else { "  other app" };
        format!("{app} type={details}")
    };
    dump.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// Tells the engine when the server of a window takes connections, however long that lasts.
/// Loading a page while it does not would only replace it with an error.
fn ask(app: &AppHandle, label: &str, url: &Url) {
    let (app, label, url) = (app.clone(), label.to_owned(), url.clone());
    thread::spawn(move || {
        let answers = || {
            let addresses = url.socket_addrs(|| None).unwrap_or_default();
            let connects = |address| TcpStream::connect_timeout(address, TICK).is_ok();
            addresses.iter().any(connects)
        };
        let commands = app.state::<Sender<Cmd>>();
        let mut failures = 0;
        while !answers() {
            if failures == 0 {
                let _ = commands.send(Cmd::Offline(label.clone()));
            }
            thread::sleep(retry_delay(failures).min(Duration::from_secs(60)));
            failures += 1;
            if app.get_webview_window(&label).is_none() {
                return;
            }
        }
        let at_once = failures == 0;
        let _ = commands.send(Cmd::Online { label, at_once });
    });
}

/// A hidden web view stops drawing, whatever the page uses to draw. Its window stays.
fn set_running(window: &WebviewWindow, running: bool) -> Result<(), String> {
    let webview: &Webview = window.as_ref();
    let done = if running {
        webview.show()
    } else {
        webview.hide()
    };
    done.map_err(|e| e.to_string())
}

/// `media` is the element to fill the display with, see `Page::media`.
fn inject(view: &View, media: Option<&str>) -> String {
    let View {
        site, mute, fps, ..
    } = view;
    let mut css = String::new();
    if let Some(media) = media {
        css += "body { margin: 0; background: #000; }\n";
        css += media;
        // Important, because browsers write a size of their own into the element of an image.
        css += " { position: fixed; inset: 0; width: 100% !important; height: 100% !important; object-fit: cover; }\n";
    }
    if site.invert {
        css += "html { background: #fff; filter: invert(1) hue-rotate(180deg); }\n";
    }
    let options = serde_json::json!({
        "css": css + &site.css,
        "mute": mute,
        "isVideo": media == Some("video"),
        "fps": if site.still { 1 } else { *fps },
        "still": site.still,
        "only": site.only.trim(),
    });
    format!("{}({options});", include_str!("inject.js").trim_end())
}

fn settings_page() -> WebviewUrl {
    let lang = if is_japanese() { "ja" } else { "en" };
    WebviewUrl::App(format!("index.html?lang={lang}").into())
}

/// A single `&` marks the letter of a shortcut and does not show.
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_with_an_ampersand_shows_in_the_menu() {
        assert_eq!(menu_text("Tom & Jerry"), "Tom && Jerry");
    }

    #[test]
    fn a_report_names_no_other_app() {
        let dump = r#"window manager: "Openbox"
  0x40002e mail/Mail type=NORMAL state=- depth=24 640x697+1+18 "Secret \"plan\""
  0x40002f mail/Mail type=NORMAL state=- depth=24 640x697+1+18 "Secret layer=plan"
  0x500001 pcmanfm/Pcmanfm type=DESKTOP state=- depth=24 800x600+0+0 "home of Ann"
  0x600001 wallgoat/Wallgoat type=NORMAL state=- depth=32 800x600+0+0 "Wallgoat"
  0x700001 secret/Secret Paper type=DESKTOP state=- depth=24 800x600+0+0 "Secret"
desktop manager: 0x0 
compositor: 0x800001 secret/Secret
desktop windows (Some(Icons)):
  0x400001 depth=24 - 800x600+0+0
  0x500001 depth=24 pcmanfm/Pcmanfm 800x600+0+0
  0x700001 depth=24 secret/Secret Paper 800x600+0+0"#;
        let report = r#"window manager: "Openbox"
  other app type=NORMAL state=- depth=24 640x697+1+18
  other app type=NORMAL state=- depth=24 640x697+1+18
  0x500001 pcmanfm/Pcmanfm type=DESKTOP state=- depth=24 800x600+0+0
  0x600001 wallgoat/Wallgoat type=NORMAL state=- depth=32 800x600+0+0
  other app type=DESKTOP state=- depth=24 800x600+0+0
desktop manager: 0x0 
compositor: 0x800001 other app
desktop windows (Some(Icons)):
  0x400001 depth=24 - 800x600+0+0
  0x500001 depth=24 pcmanfm/Pcmanfm 800x600+0+0
  0x700001 depth=24 other app 800x600+0+0"#;
        assert_eq!(without_other_apps(dump), report);

        let dump = "desktop-layer windows:
  #12 Window Server layer=desktop pid=1 alpha=1 points=(0,0) 800x600
  #34 Secret Paper layer=desktop pid=2 alpha=1 points=(0,0) 800x600
  #56 Wallgoat layer=desktop icons pid=3 alpha=1 points=(0,0) 800x600
  #78 wallgoat layer=desktop pid=4 alpha=1 points=(0,0) 800x600
managed windows: 1";
        let report = "desktop-layer windows:
  #12 Window Server layer=desktop pid=1 alpha=1 points=(0,0) 800x600
  other app layer=desktop pid=2 alpha=1 points=(0,0) 800x600
  #56 Wallgoat layer=desktop icons pid=3 alpha=1 points=(0,0) 800x600
  #78 wallgoat layer=desktop pid=4 alpha=1 points=(0,0) 800x600
managed windows: 1";
        assert_eq!(without_other_apps(dump), report);

        let dump = "progman tree (top of z-order first):
  0x10 Progman              style=0x96000000 ex=0x08000080 visible=true rect=(0,0)-(800,600) 800x600
    0x20 Tauri Window         style=0x56000000 ex=0x00080000 visible=true rect=(0,0)-(800,600) 800x600
    0x30 HwndWrapper[Secret style=;;1] style=0x56000000 ex=0x00000000 visible=true rect=(0,0)-(800,600) 800x600
top-level WorkerW: 0 (0 visible)";
        let report = "progman tree (top of z-order first):
  0x10 Progman              style=0x96000000 ex=0x08000080 visible=true rect=(0,0)-(800,600) 800x600
    0x20 Tauri Window         style=0x56000000 ex=0x00080000 visible=true rect=(0,0)-(800,600) 800x600
    0x30 other app style=0x56000000 ex=0x00000000 visible=true rect=(0,0)-(800,600) 800x600
top-level WorkerW: 0 (0 visible)";
        assert_eq!(without_other_apps(dump), report);
    }

    #[test]
    fn a_command_is_understood_or_refused() {
        let cwd = std::env::temp_dir().join("a b");
        let parse = |args: &[&str]| Cmd::parse(args, &cwd);
        assert!(matches!(parse(&["next"]), Ok(Cmd::Next)));
        // The tray sends these too.
        assert!(matches!(parse(&["diagnose"]), Ok(Cmd::Diagnose)));
        assert!(matches!(parse(&["update"]), Ok(Cmd::Update)));
        assert!(matches!(parse(&["add-page"]), Ok(Cmd::AddPage)));
        assert!(matches!(
            parse(&["add", "example.com"]),
            Ok(Cmd::Add(url)) if url == "https://example.com"
        ));
        assert!(matches!(
            parse(&["add", "../c/index.html"]),
            Ok(Cmd::Add(url)) if url.starts_with("file:///") && url.ends_with("/c/index.html")
                && !url.contains("..") && !url.contains("a%20b")
        ));
        assert!(matches!(
            parse(&["wallgoat://add?url=https%3A%2F%2Fa.test%2F%3Fx%3D1"]),
            Ok(Cmd::Suggest(url)) if url == "https://a.test/?x=1"
        ));
        for bad in [
            &["wallgoat://add?url=file:///etc/passwd"][..],
            &["wallgoat://add?url=/etc/passwd"],
            &["wallgoat://add?url=javascript://a/%250aalert(1)"],
            &["wallgoat://add?url=example.com"],
            &["wallgoat://quit"],
            &["add"],
            &["add", "tauri://x"],
            &["nope"],
            &["next", "extra"],
            &[],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn only_a_website_is_added_while_browsing() {
        let url = |url: &str| Url::parse(url).unwrap();
        let first = url("https://a.test/");
        let add = |now: &str| page_to_add(&url(now), &first, "https://a.test");
        assert_eq!(add("https://a.test/"), Ok("https://a.test".into()));
        assert_eq!(add("https://b.test/c?d"), Ok("https://b.test/c?d".into()));
        // Local pages, except on Windows.
        for local in ["wallgoat://localhost/b.html", "about:blank"] {
            assert!(add(local).is_err(), "{local}");
        }
        if cfg!(windows) {
            assert!(add("http://wallgoat.localhost/b.html").is_err());
        }
    }

    /// JSON is JavaScript, so a value that comes back whole cannot break out of the script.
    #[test]
    fn the_css_of_a_site_reaches_the_page_unchanged() {
        let css = "a::after { content: \"');alert(1)//\\\" }\n</script>";
        let mut config = two_sites();
        config.sites[0].css = css.into();
        assert_eq!(options(&config)["css"], css);
    }

    /// The browser tests run the script with the same options, so a name that only one side
    /// knows fails here or there.
    #[test]
    fn a_plain_site_sends_the_options_of_the_browser_tests() {
        let mut config = two_sites();
        config.mute = false;
        let tested: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/options.json")).unwrap();
        assert_eq!(options(&config), tested);
    }

    #[test]
    fn a_still_site_draws_once_a_second() {
        let mut config = two_sites();
        config.fps = 30;
        config.sites[0].still = true;
        let options = options(&config);
        assert_eq!(options["still"], true);
        assert_eq!(options["fps"], 1);
    }

    /// The browser tests show that these options fill the display.
    #[test]
    fn an_image_sends_the_options_of_the_browser_tests() {
        let mut config = two_sites();
        config.mute = false;
        let tested: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/image.json")).unwrap();
        assert_eq!(options_with(&config, Some("img")), tested);
    }

    #[test]
    fn a_video_is_laid_out_like_an_image() {
        let config = two_sites();
        let video = options_with(&config, Some("video"));
        let image = options_with(&config, Some("img"));
        assert_eq!(video["isVideo"], true);
        let css = image["css"].as_str().unwrap().replace("img", "video");
        assert_eq!(video["css"], css);
    }

    fn options(config: &Config) -> serde_json::Value {
        options_with(config, None)
    }

    fn options_with(config: &Config, media: Option<&str>) -> serde_json::Value {
        let script = inject(&views(config, &[screen("one", 1920)])[0], media);
        let options = script
            .strip_prefix(include_str!("inject.js").trim_end())
            .and_then(|call| call.strip_prefix('(')?.strip_suffix(");"))
            .unwrap();
        serde_json::from_str(options).unwrap()
    }

    type Change = (&'static str, fn(&mut Config));

    fn two_sites() -> Config {
        let site = |url: &str| Site {
            url: url.into(),
            ..Site::default()
        };
        Config {
            sites: vec![site("https://a.test"), site("https://b.test")],
            ..Config::default()
        }
    }

    fn screen(name: &str, width: u32) -> Display {
        Display {
            name: name.into(),
            position: PhysicalPosition::new(0, 0),
            size: PhysicalSize::new(width, 1080),
        }
    }

    fn views(config: &Config, displays: &[Display]) -> Vec<View> {
        wanted(config, false, displays).unwrap()
    }

    #[test]
    fn only_a_visible_change_loads_the_page_again() {
        let config = two_sites();
        let one = [screen("one", 1920)];
        let shown = views(&config, &one);
        let reloads = |change: fn(&mut Config)| {
            let mut config = config.clone();
            change(&mut config);
            !missing(&views(&config, &one), &shown).is_empty()
        };
        let same: [Change; 11] = [
            ("nothing", |_| {}),
            ("opacity", |c| c.opacity = 40),
            ("reload time", |c| c.sites[0].reload_minutes = 5),
            ("start time", |c| c.sites[0].starts_at = "07:00".into()),
            ("look", |c| c.sites[0].look = Look::Dark),
            ("switch time", |c| c.switch_minutes = 5),
            ("battery", |c| c.off_on_battery = true),
            ("title", |c| c.sites[0].title = "A".into()),
            ("favorite", |c| c.sites[0].favorite = true),
            ("only favorites", |c| c.only_favorites = true),
            ("another site", |c| c.sites[1].css = "b {}".into()),
        ];
        for (what, change) in same {
            assert!(!reloads(change), "{what}");
        }
        let new: [Change; 6] = [
            ("site", |c| c.current = 1),
            ("sound", |c| c.mute = false),
            ("frame rate", |c| c.fps = 30),
            ("still", |c| c.sites[0].still = true),
            ("part", |c| c.sites[0].only = "#a".into()),
            ("css", |c| c.sites[0].css = "a {}".into()),
        ];
        for (what, change) in new {
            assert!(reloads(change), "{what}");
        }
        let resized = views(&config, &[screen("one", 1280)]);
        assert_eq!(missing(&resized, &shown), resized);
    }

    #[test]
    fn a_wallpaper_waits_for_a_display_but_not_when_it_is_off() {
        let mut config = two_sites();
        let one = [screen("one", 1920)];
        assert_eq!(wanted(&config, false, &[]), None);
        assert_eq!(wanted(&config, true, &one), Some(vec![]));
        assert_eq!(wanted(&config, true, &[]), Some(vec![]));
        assert_eq!(wanted(&Config::default(), false, &one), Some(vec![]));
        let shown = views(&config, &one);
        assert!(is_stale(&shown[0], &[], &shown));
        config.enabled = false;
        assert_eq!(wanted(&config, false, &one), Some(vec![]));
    }

    #[test]
    fn each_display_has_its_own_window() {
        let mut config = two_sites();
        config.mute = false;
        let both = [screen("one", 1920), screen("two", 1280)];
        let shown = views(&config, &both);
        assert_eq!([shown[0].mute, shown[1].mute], [false, true]);

        // Plugging in and out leaves the window on the other display alone.
        let first = views(&config, &both[..1]);
        assert_eq!(missing(&shown, &first), shown[1..]);
        assert!(!is_stale(&shown[0], &first, &shown));
        assert!(is_stale(&shown[1], &first, &shown));

        // A switch that worked on one display only closes the old window there.
        config.current = 1;
        let next = views(&config, &both);
        let half = [shown[0].clone(), shown[1].clone(), next[0].clone()];
        let stale = half.each_ref().map(|view| is_stale(view, &next, &half));
        assert_eq!(stale, [true, false, false]);

        // A pinned display does not follow the switch, and its name may be unknown.
        config.pinned = [("two".into(), 0), ("gone".into(), 1)].into();
        let urls: Vec<_> = views(&config, &both)
            .into_iter()
            .map(|view| view.site.url)
            .collect();
        assert_eq!(urls, ["https://b.test", "https://a.test"]);
    }

    #[test]
    fn browsing_after_a_switch_keeps_both_windows() {
        let mut config = two_sites();
        config.mute = false;
        let mut shown = views(&config, &[screen("main", 1920), screen("other", 1280)]);
        shown.reverse();
        let wanted = views(&config, &displays_of(&shown));
        assert_eq!(missing(&wanted, &shown), []);
    }

    #[test]
    fn a_switch_needs_a_display_without_its_own_site() {
        let mut config = two_sites();
        let both = [screen("one", 1920), screen("two", 1280)];
        config.pinned = [("one".into(), 0)].into();
        assert!(follows_switches(&config, &both));
        assert!(!follows_switches(&config, &both[..1]));
        assert!(follows_switches(&config, &[]), "none plugged in");
    }

    #[test]
    fn the_main_display_is_the_chosen_or_the_primary_one() {
        let at = |name: &str, x: i32| Display {
            position: PhysicalPosition::new(x, 0),
            ..screen(name, 1920)
        };
        let all = vec![at("left", 0), at("middle", 1920), at("right", 3840)];
        let names = |config: &Config, primary: Option<i32>| -> Vec<String> {
            let primary = primary.map(|x| PhysicalPosition::new(x, 0));
            let used = used(all.clone(), config, || primary);
            used.into_iter().map(|display| display.name).collect()
        };
        let mut config = two_sites();
        assert_eq!(names(&config, Some(1920)), ["middle"]);
        assert_eq!(names(&config, None), ["left"], "Wayland");
        config.main_display = Some("right".into());
        assert_eq!(names(&config, Some(1920)), ["right"]);
        config.pinned = [("left".into(), 1)].into();
        assert_eq!(names(&config, Some(1920)), ["right", "left"]);
        config.all_displays = true;
        assert_eq!(names(&config, Some(1920)), ["right", "middle", "left"]);
        config.main_display = Some("unplugged".into());
        assert_eq!(names(&config, Some(1920)), ["middle", "left", "right"]);
    }

    #[test]
    fn a_page_stays_until_its_server_answers() {
        let mut server = Server::new(true);
        assert_eq!(server.answered(true), Load::Nothing, "loading already");

        assert_eq!(server.reload(), Load::Ask);
        assert_eq!(server.reload(), Load::Nothing, "asking already");
        assert!(server.is_waiting());
        assert_eq!(server.answered(false), Load::Again);
        assert_eq!(server.reload(), Load::Ask, "every time");
    }

    #[test]
    fn a_page_that_never_loaded_starts_over() {
        let mut offline = Server::new(true);
        assert!(!offline.is_waiting(), "a timed reload would never come");
        assert_eq!(offline.reload(), Load::Fresh, "it may work behind a proxy");
        assert_eq!(offline.answered(false), Load::Fresh);
        assert_eq!(offline.reload(), Load::Ask);
    }

    #[test]
    fn a_site_is_a_problem_until_its_server_answers() {
        let url = Url::parse("https://a.test/page").unwrap();
        let mut server = Server::new(true);
        assert_eq!(server.problem(&url), None, "unknown yet");
        server.offline = true;
        let problem = server.problem(&url).unwrap();
        assert!(problem.contains("a.test"), "{problem}");
        server.answered(false);
        assert_eq!(server.problem(&url), None);
    }

    #[test]
    fn a_local_page_needs_no_server() {
        let mut server = Server::new(false);
        assert_eq!(server.reload(), Load::Again);
        assert_eq!(server.reload(), Load::Again);
        assert_eq!(server.reload_now(), Load::Again);
    }

    #[test]
    fn a_reload_by_hand_does_not_wait_for_the_server() {
        let mut server = Server::new(true);
        server.answered(true);
        assert_eq!(server.reload_now(), Load::AgainAndAsk);
        assert_eq!(server.answered(true), Load::Nothing, "loading already");

        assert_eq!(server.reload(), Load::Ask);
        assert_eq!(server.reload_now(), Load::Again, "asking already");
        assert!(!server.is_waiting(), "a timed reload would never come");
        assert_eq!(server.reload(), Load::Fresh, "it works behind a proxy");
        assert_eq!(server.answered(false), Load::Fresh, "it may show an error");
        assert_eq!(server.reload(), Load::Ask);
    }

    #[test]
    fn a_choice_by_hand_stays_until_the_next_start() {
        let mut config = two_sites();
        config.sites[1].starts_at = "07:00".into();
        config.sites[0].starts_at = "22:00".into();
        let mut schedule = Schedule::default();
        assert_eq!(schedule.next(&config, 480, None), Some(1), "at launch");

        config.current = 0;
        assert_eq!(schedule.next(&config, 481, None), None, "chosen by hand");
        config.current = 1;
        assert_eq!(schedule.next(&config, 1320, None), Some(0), "at 22:00");
    }

    #[test]
    fn a_site_follows_the_look_of_the_system() {
        let mut config = two_sites();
        config.sites[1].look = Look::Dark;
        let mut schedule = Schedule::default();
        assert_eq!(schedule.next(&config, 0, None), None, "unknown yet");
        assert_eq!(schedule.next(&config, 0, Some(Look::Light)), None);
        assert_eq!(schedule.next(&config, 0, Some(Look::Dark)), Some(1));
        assert_eq!(schedule.next(&config, 0, Some(Look::Dark)), None, "once");
        assert_eq!(schedule.next(&config, 0, None), None, "no window");
        assert_eq!(schedule.next(&config, 0, Some(Look::Dark)), None);
    }

    #[test]
    fn equal_displays_get_different_names() {
        let names = distinct(["U2720Q", "LG", "U2720Q"].into_iter());
        assert_eq!(names, ["U2720Q", "LG", "U2720Q (2)"]);
    }

    #[test]
    fn retries_slow_down_and_stop_growing() {
        let seconds = [0, 1, 6, 7, u32::MAX].map(|failures| retry_delay(failures).as_secs());
        assert_eq!(seconds, [5, 10, 320, 320, 320]);
    }
}
