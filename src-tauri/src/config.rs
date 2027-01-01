use crate::language::text;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    env,
    fmt::Display,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tauri::Url;

/// The variable cannot decide alone: a shell has it, but Finder and the login do not pass it on, and
/// the same app would then have two lists of sites. So a file that exists goes first.
pub fn mac_path(library: PathBuf, xdg: Option<PathBuf>, home: &Path, identifier: &str) -> PathBuf {
    let file = |folder: PathBuf| folder.join(identifier).join("config.json");
    // The specification says to ignore a relative path.
    let xdg = xdg.filter(|folder| folder.is_absolute()).map(file);
    let dotfile = file(home.join(".config"));
    let is_there = |path: &&PathBuf| path.exists() || dangling_link(path).is_some();
    if let Some(found) = xdg.iter().chain([&dotfile, &library]).find(is_there) {
        return found.clone();
    }
    xdg.unwrap_or(library)
}

/// When the system changes to this look, a site takes over.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Look {
    #[default]
    None,
    Light,
    Dark,
    /// Only a newer version knows it. An error would drop the whole list.
    #[serde(untagged)]
    Unknown(Value),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Site {
    pub url: String,
    pub title: String,
    /// Comes first in the tray menu.
    pub favorite: bool,
    pub css: String,
    pub js: String,
    pub invert: bool,
    /// Ends the animations of the page. Its data stays live.
    pub still: bool,
    /// CSS selector of the only part to show, or empty.
    pub only: String,
    /// 0 turns automatic reloading off.
    pub reload_minutes: u32,
    /// "HH:MM", when this site takes over, or empty.
    pub starts_at: String,
    pub look: Look,
    /// What a newer version saved, so that going back to this one does not lose it.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Site {
    pub fn label(&self) -> &str {
        if self.title.is_empty() {
            &self.url
        } else {
            &self.title
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub sites: Vec<Site>,
    pub current: usize,
    pub enabled: bool,
    pub mute: bool,
    pub off_on_battery: bool,
    /// Asks GitHub once a day for a new version.
    pub check_updates: bool,
    /// 0 keeps the current site.
    pub switch_minutes: u32,
    /// Next, previous, random and the timer pass over the other sites, unless there is no favorite.
    pub only_favorites: bool,
    /// Frames per second for animations that a page draws itself. 0 is no limit.
    pub fps: u32,
    /// Percent. Browsing mode always shows the site in full.
    pub opacity: u32,
    /// The display with the sound and the browsing mode. `None` is the primary one.
    pub main_display: Option<String>,
    /// Off: only on `main_display` and the displays in `pinned`.
    pub all_displays: bool,
    /// The index of the site a display always shows, by the name of the display.
    pub pinned: BTreeMap<String, usize>,
    /// As in `Site`.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sites: Vec::new(),
            current: 0,
            enabled: true,
            mute: true,
            off_on_battery: false,
            check_updates: true,
            switch_minutes: 0,
            only_favorites: false,
            fps: 0,
            opacity: 100,
            main_display: None,
            all_displays: false,
            pinned: BTreeMap::new(),
            unknown: Map::new(),
        }
    }
}

/// What is wrong with the saved settings, to tell the user.
#[derive(Debug, PartialEq)]
pub struct Problem {
    pub text: String,
    /// A save would destroy the only copy, or replace a link: the file could not be read or put
    /// aside, or a link on the way to it leads nowhere.
    pub blocks_saving: bool,
}

impl Config {
    pub fn load(path: &Path) -> (Self, Option<Problem>) {
        let left_alone = |e: &dyn Display| {
            text!(
                "cannot read {}: {e}. Correct it and start again, nothing is saved until then",
                "{} を読めません: {e}。直して起動し直すまで、設定は保存されません",
                path.display()
            )
        };
        let text = match fs::read_to_string(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // Once the target is back, a save would overwrite the user's list with nothing.
                let problem = dangling_link(path).map(|link| Problem {
                    text: text!(
                        "{} is a link to nothing. Correct it and start again, nothing is saved until then",
                        "{} のリンク先がありません。直して起動し直すまで、設定は保存されません",
                        link.display()
                    ),
                    blocks_saving: true,
                });
                return (Self::default(), problem);
            }
            // Nothing says that the file is broken: the disk may be back at the next start.
            Err(e) if e.kind() != io::ErrorKind::InvalidData => {
                let problem = Problem {
                    text: left_alone(&e),
                    blocks_saving: true,
                };
                return (Self::default(), Some(problem));
            }
            text => text.map_err(|e| e.to_string()),
        };
        let parse = |text: String| {
            // Some editors on Windows put a mark in front, which JSON does not allow.
            let json = text.strip_prefix('\u{feff}').unwrap_or(&text);
            serde_json::from_str::<Self>(json).map_err(|e| e.to_string())
        };
        match text.and_then(parse) {
            Ok(config) => {
                let problem = config.problem().map(|text| Problem {
                    text,
                    blocks_saving: false,
                });
                (config.repaired(), problem)
            }
            Err(e) => {
                // The next save would overwrite the user's list, so keep the unreadable file.
                let backup = unused_backup(path);
                let kept = if path.is_symlink() {
                    // A rename would move the link, and the next save would leave the dotfiles.
                    Err(io::ErrorKind::Unsupported.into())
                } else {
                    fs::rename(path, &backup).or_else(|_| fs::copy(path, &backup).map(|_| ()))
                };
                let text = match &kept {
                    Ok(()) => text!(
                        "cannot read the settings, now in {}: {e}",
                        "設定を読めないため、{} に移しました: {e}",
                        backup.display()
                    ),
                    Err(_) => left_alone(&e),
                };
                let problem = Problem {
                    text,
                    blocks_saving: kept.is_err(),
                };
                (Self::default(), Some(problem))
            }
        }
    }

    /// To see whether anything else changed. The current site does not count, because the timer
    /// switches it too. Text, because a number may not come back from JavaScript as it was.
    pub fn fingerprint(&self) -> String {
        let config = Self {
            current: 0,
            ..self.clone()
        };
        serde_json::to_string(&config).expect("only text and numbers")
    }

    /// `next`, unless these are no longer the settings it was made from.
    pub fn edited_to(&self, next: Self, base_fingerprint: &str) -> Option<Self> {
        (self.fingerprint() == base_fingerprint).then_some(next)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(link) = dangling_link(path) {
            let text = text!(
                "{} is a link to nothing",
                "{} のリンク先がありません",
                link.display()
            );
            return Err(io::Error::new(io::ErrorKind::NotFound, text));
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        // A rename would replace a link into the user's dotfiles with a file.
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.into());
        let tmp = path.with_extension("json.tmp");
        let mut file = fs::File::create(&tmp)?;
        // An address may hold a token, so a new file is closed to others.
        let permissions = fs::metadata(&path).map(|old| old.permissions());
        #[cfg(unix)]
        let permissions = permissions
            .or_else(|_| io::Result::Ok(std::os::unix::fs::PermissionsExt::from_mode(0o600)));
        if let Ok(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        // Without it a power cut can leave an empty file. Some network disks cannot do it, which
        // is no reason not to save.
        match file.sync_all().map_err(|e| (e.kind(), e)) {
            Ok(()) | Err((io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput, _)) => {}
            Err((_, e)) => return Err(e),
        }
        drop(file);
        fs::rename(tmp, path)
    }

    /// Rejects a config with a URL we cannot show.
    pub fn checked(self) -> Result<Self, String> {
        for site in &self.sites {
            normalize_url(&site.url)?;
        }
        Ok(self.repaired())
    }

    /// The first site value that has no effect because we cannot read it.
    fn problem(&self) -> Option<String> {
        self.sites.iter().find_map(|site| {
            let start = &site.starts_at;
            let is_time = start.is_empty() || minute(start).is_some();
            let bad_time = (!is_time).then(|| {
                text!(
                    "\"{start}\" is not a time like 07:30",
                    "「{start}」は 07:30 のような時刻ではありません"
                )
            });
            normalize_url(&site.url).err().or(bad_time)
        })
    }

    /// Leaves what it cannot read as it is, so the user can correct it.
    fn repaired(mut self) -> Self {
        // The form in the settings has the same limits. It refuses to save anything above them.
        const WEEK: u32 = 7 * 24 * 60;
        self.switch_minutes = self.switch_minutes.min(WEEK);
        self.fps = self.fps.min(240);
        for site in &mut self.sites {
            site.reload_minutes = site.reload_minutes.min(WEEK);
            if let Ok(url) = normalize_url(&site.url) {
                site.url = url;
            }
            if let Some(start) = minute(&site.starts_at) {
                // The time field in the settings stays empty for "7:30".
                site.starts_at = format!("{:02}:{:02}", start / 60, start % 60);
            }
        }
        // Below this the wallpaper looks switched off.
        self.opacity = self.opacity.clamp(10, 100);
        self.current = self.current.min(self.sites.len().saturating_sub(1));
        self.pinned.retain(|_, site| *site < self.sites.len());
        self
    }

    pub fn site_on(&self, display: &str) -> Option<&Site> {
        let pinned = self.pinned.get(display);
        self.sites.get(*pinned.unwrap_or(&self.current))
    }

    /// The site that took over last at this minute of the day, and when. Before the first one it
    /// is still the last one of yesterday.
    pub fn started(&self, minute_of_day: u32) -> Option<(u32, usize)> {
        let starts = || {
            let sites = self.sites.iter().enumerate();
            sites.filter_map(|(i, site)| Some((minute(&site.starts_at)?, i)))
        };
        starts()
            .filter(|(start, _)| *start <= minute_of_day)
            .max()
            .or_else(|| starts().max())
    }

    /// The sites that a switch can lead to, without the current one.
    fn others(&self) -> Vec<usize> {
        let only_favorites = self.only_favorites && self.sites.iter().any(|site| site.favorite);
        let sites = self.sites.iter().enumerate();
        sites
            .filter(|(i, site)| *i != self.current && (site.favorite || !only_favorites))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn can_switch(&self) -> bool {
        !self.others().is_empty()
    }

    pub fn go_next(&mut self) {
        let others = self.others();
        let next = others.iter().find(|i| **i > self.current);
        self.current = *next.or(others.first()).unwrap_or(&self.current);
    }

    pub fn go_previous(&mut self) {
        let others = self.others();
        let previous = others.iter().rfind(|i| **i < self.current);
        self.current = *previous.or(others.last()).unwrap_or(&self.current);
    }

    pub fn pick_another(&mut self, seed: usize) {
        let others = self.others();
        if !others.is_empty() {
            self.current = others[seed % others.len()];
        }
    }
}

/// The link on the way to a file that leads nowhere, as when a disk is away.
fn dangling_link(path: &Path) -> Option<&Path> {
    path.ancestors()
        .find(|path| path.is_symlink() && !path.exists())
}

/// An older backup may hold the only copy of a list.
fn unused_backup(path: &Path) -> PathBuf {
    let mut backup = path.with_extension("json.bak");
    let mut n = 2;
    while backup.exists() {
        backup = path.with_extension(format!("json.{n}.bak"));
        n += 1;
    }
    backup
}

fn minute(time: &str) -> Option<u32> {
    let (hour, minute) = time.split_once(':')?;
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// Also takes the path of a file or a folder. Windows puts quotes around a path it copies.
pub fn normalize_url(input: &str) -> Result<String, String> {
    let input = input.trim().trim_matches('"');
    let path = match input.strip_prefix("~/").zip(env::home_dir()) {
        Some((rest, home)) => home.join(rest),
        None => PathBuf::from(input),
    };
    if path.is_absolute() {
        let url = Url::from_file_path(&path).map_err(|()| {
            text!(
                "invalid path \"{input}\"",
                "パス「{input}」が正しくありません"
            )
        })?;
        // Parsing it again removes the "..".
        return parse_url(url.as_str()).map(Into::into);
    }
    // A "://" further on belongs to a query, as in `example.com/?to=https://a.test`.
    let has_scheme = input
        .split_once("://")
        .is_some_and(|(scheme, _)| !scheme.contains(['/', '?', '#']));
    let url = if has_scheme {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    parse_url(&url).map(|_| url)
}

pub fn parse_url(url: &str) -> Result<Url, String> {
    let parsed = Url::parse(url).map_err(|e| {
        text!(
            "invalid URL \"{url}\": {e}",
            "URL「{url}」が正しくありません: {e}"
        )
    })?;
    match parsed.scheme() {
        "http" | "https" | "file" => Ok(parsed),
        scheme => Err(text!(
            "unsupported URL scheme \"{scheme}\" in \"{url}\"",
            "「{url}」の「{scheme}」には対応していません"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;

    fn config(n: usize) -> Config {
        let site = |i| Site {
            url: format!("https://{i}.test"),
            ..Site::default()
        };
        Config {
            sites: (0..n).map(site).collect(),
            ..Config::default()
        }
    }

    #[test]
    fn an_address_becomes_a_url_or_is_refused() {
        assert_eq!(
            normalize_url(" example.com ").unwrap(),
            "https://example.com"
        );
        assert_eq!(
            normalize_url("file:///tmp/a.html").unwrap(),
            "file:///tmp/a.html"
        );
        assert_eq!(
            normalize_url("example.com/?to=https://a.test").unwrap(),
            "https://example.com/?to=https://a.test"
        );
        let dir = env::temp_dir();
        let path = dir.join("a b").join("..").join("c#.html");
        let url = normalize_url(&format!("\"{}\"", path.display())).unwrap();
        assert_eq!(
            Url::parse(&url).unwrap().to_file_path(),
            Ok(dir.join("c#.html"))
        );
        assert!(normalize_url("~/a").unwrap().starts_with("file:///"));
        for bad in [
            "",
            "javascript://x/%0aalert(1)",
            "tauri://localhost",
            "https://",
        ] {
            assert!(normalize_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn switching_wraps_around() {
        let mut c = config(3);
        c.go_previous();
        assert_eq!(c.current, 2);
        c.go_previous();
        assert_eq!(c.current, 1);
        c.go_next();
        c.go_next();
        assert_eq!(c.current, 0);

        let mut empty = config(0);
        empty.go_next();
        empty.go_previous();
        assert_eq!(empty.current, 0);
    }

    #[test]
    fn a_switch_can_stay_with_the_favorites() {
        let mut c = config(5);
        c.only_favorites = true;
        c.go_next();
        assert_eq!(c.current, 1, "without a favorite all sites count");

        c.sites[0].favorite = true;
        c.sites[3].favorite = true;
        // From a site that is none, chosen by hand.
        c.go_next();
        assert_eq!(c.current, 3);
        c.go_next();
        assert_eq!(c.current, 0);
        c.go_previous();
        assert_eq!(c.current, 3);
        for seed in 0..4 {
            c.current = 0;
            c.pick_another(seed);
            assert_eq!(c.current, 3, "{seed}");
        }

        c.sites[0].favorite = false;
        assert!(!c.can_switch(), "the only favorite shows");
        c.go_next();
        assert_eq!(c.current, 3);
        c.only_favorites = false;
        assert!(c.can_switch());
    }

    #[test]
    fn a_random_site_is_never_the_current_one() {
        let mut c = config(3);
        for seed in 0..10 {
            let before = c.current;
            c.pick_another(seed);
            assert_ne!(c.current, before);
        }

        let mut empty = config(0);
        empty.pick_another(7);
        assert_eq!(empty.current, 0);
    }

    #[test]
    fn an_edit_replaces_no_change_from_elsewhere_except_the_current_site() {
        let mut now = config(2);
        let base = now.fingerprint();
        now.current = 1;
        assert_eq!(now.edited_to(config(3), &base), Some(config(3)));
        now.enabled = !now.enabled;
        assert_eq!(now.edited_to(config(3), &base), None);
    }

    #[test]
    fn an_address_that_cannot_show_is_not_accepted() {
        let mut c = config(2);
        c.sites[1].url = "ftp://a.test".into();
        assert!(c.checked().unwrap_err().contains("ftp"));
    }

    #[test]
    fn a_site_takes_over_at_its_time() {
        let mut c = config(3);
        assert_eq!(c.started(0), None);
        c.sites[2].starts_at = "07:30".into();
        c.sites[0].starts_at = "22:00".into();
        for (now, site) in [(0, 0), (449, 0), (450, 2), (1319, 2), (1320, 0)] {
            assert_eq!(c.started(now).map(|(_, site)| site), Some(site), "{now}");
        }
        for bad in ["24:00", "7", "7:60", "noon"] {
            c.sites[1].starts_at = bad.into();
            assert_eq!(c.started(0), Some((1320, 0)), "{bad}");
        }
        c.sites[1].starts_at = "7:05".into();
        assert_eq!(c.checked().unwrap().sites[1].starts_at, "07:05");
    }

    #[test]
    fn on_the_mac_a_saved_file_decides_before_the_variable() {
        let folder = Temp::new("xdg");
        let path = |xdg: Option<&Path>| {
            let library = folder.join("Library/config.json");
            mac_path(library, xdg.map(Into::into), &folder, "app")
        };
        let library = folder.join("Library/config.json");
        let dotfile = folder.join(".config/app/config.json");
        let custom = folder.join("custom");

        assert_eq!(path(None), library);
        assert_eq!(path(Some(Path::new("relative"))), library);
        assert_eq!(path(Some(&custom)), custom.join("app/config.json"));

        config(1).save(&library).unwrap();
        assert_eq!(path(Some(&custom)), library, "the old list is lost");

        config(1).save(&dotfile).unwrap();
        assert_eq!(path(None), dotfile);
        assert_eq!(
            path(Some(&custom)),
            dotfile,
            "Finder and the shell disagree"
        );

        config(1).save(&custom.join("app/config.json")).unwrap();
        assert_eq!(path(Some(&custom)), custom.join("app/config.json"));
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_a_link_into_the_dotfiles() {
        let folder = Temp::new("link");
        let (link, target) = (folder.join("config.json"), folder.join("dotfiles.json"));
        fs::write(&target, "{}").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        config(2).save(&link).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(Config::load(&target).0, config(2));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_nothing_is_reported_and_stays() {
        use std::os::unix::fs::symlink;

        let folder = Temp::new("dangling");
        let away = folder.join("away");
        symlink(away.join("file.json"), folder.join("config.json")).unwrap();
        symlink(&away, folder.join("app")).unwrap();
        for path in [folder.join("config.json"), folder.join("app/config.json")] {
            let (_, problem) = Config::load(&path);
            assert!(problem.unwrap().blocks_saving, "{}", path.display());
            config(1).save(&path).unwrap_err();
        }
        assert!(folder.join("config.json").is_symlink());

        let library = folder.join("library.json");
        fs::write(&library, "{}").unwrap();
        let chosen = mac_path(library, Some(folder.to_path_buf()), &folder, "app");
        assert_eq!(chosen, folder.join("app/config.json"), "a second list");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_opens_the_file_to_others() {
        use std::os::unix::fs::PermissionsExt;

        let folder = Temp::new("mode");
        let path = folder.join("config.json");
        let mode = || fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        config(1).save(&path).unwrap();
        assert_eq!(mode(), 0o600, "new");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        config(1).save(&path).unwrap();
        assert_eq!(mode(), 0o640, "opened by the user");
        assert_eq!(Config::load(&path).0, config(1));
    }

    #[cfg(unix)]
    #[test]
    fn a_broken_file_behind_a_link_stays_in_place() {
        let folder = Temp::new("broken link");
        let (link, target) = (folder.join("config.json"), folder.join("dotfiles.json"));
        fs::write(&target, "{ broken").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let (_, problem) = Config::load(&link);
        assert!(problem.unwrap().blocks_saving);
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(target).unwrap(), "{ broken");
    }

    #[test]
    fn a_plain_config_is_the_one_of_the_browser_tests() {
        let mut plain = config(1);
        plain.sites[0].url = "https://a.test".into();
        plain.sites[0].title = "A".into();
        let tested: Value = serde_json::from_str(include_str!("../../tests/config.json")).unwrap();
        assert_eq!(serde_json::to_value(plain).unwrap(), tested);
    }

    #[test]
    fn loading_repairs_values_out_of_range() {
        let folder = Temp::new("range");
        let path = folder.join("config.json");
        let saved = Config {
            current: 9,
            opacity: 0,
            pinned: [("a".into(), 1), ("b".into(), 2)].into(),
            ..config(2)
        };
        saved.save(&path).unwrap();
        let (loaded, problem) = Config::load(&path);
        assert_eq!(problem, None);
        assert_eq!(loaded.current, 1);
        assert_eq!(loaded.opacity, 10);
        assert_eq!(loaded.pinned, [("a".into(), 1)].into());

        let mut too_much = Config {
            opacity: 200,
            fps: 500,
            switch_minutes: 20_000,
            ..config(1)
        };
        too_much.sites[0].reload_minutes = 20_000;
        too_much.save(&path).unwrap();
        let loaded = Config::load(&path).0;
        assert_eq!(loaded.opacity, 100);
        assert_eq!(loaded.fps, 240);
        assert_eq!(loaded.switch_minutes, 10_080);
        assert_eq!(loaded.sites[0].reload_minutes, 10_080);

        // From a version without the other settings.
        fs::write(&path, r#"{"sites":[]}"#).unwrap();
        assert_eq!(Config::load(&path).0, Config::default());
    }

    #[test]
    fn one_unreadable_value_does_not_cost_the_list() {
        let folder = Temp::new("value");
        let path = folder.join("config.json");
        let mut saved = config(2);
        saved.sites[0].starts_at = "sunset".into();
        saved.save(&path).unwrap();
        let (loaded, problem) = Config::load(&path);
        assert_eq!(loaded, saved);
        assert!(problem.unwrap().text.contains("sunset"));

        saved.sites[0].url = "ftp://a.test".into();
        saved.save(&path).unwrap();
        let (loaded, problem) = Config::load(&path);
        assert_eq!(loaded, saved);
        let problem = problem.unwrap();
        assert!(problem.text.contains("ftp"));
        assert!(!problem.blocks_saving);
    }

    #[test]
    fn what_a_newer_version_saved_survives() {
        let folder = Temp::new("newer");
        let path = folder.join("config.json");
        let newer = r#"{"zoom":2,"sites":[{"url":"https://a.test","look":"sepia","tags":["x"]}]}"#;
        fs::write(&path, newer).unwrap();
        let (loaded, _) = Config::load(&path);
        loaded.save(&path).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["zoom"], 2);
        assert_eq!(saved["sites"][0]["tags"][0], "x");
        assert_eq!(saved["sites"][0]["look"], "sepia");
    }

    #[test]
    fn a_byte_order_mark_does_not_cost_the_list() {
        let folder = Temp::new("mark");
        let path = folder.join("config.json");
        let json = serde_json::to_string(&config(2)).unwrap();
        fs::write(&path, format!("\u{feff}{json}")).unwrap();
        let (loaded, problem) = Config::load(&path);
        assert_eq!(loaded, config(2));
        assert!(problem.is_none());
    }

    #[test]
    fn a_file_that_cannot_be_read_now_stays_where_it_is() {
        let folder = Temp::new("unreadable");
        let path = folder.join("config.json");
        // Fails on every system and also for root, unlike a file without permissions.
        fs::create_dir(&path).unwrap();
        let (loaded, problem) = Config::load(&path);
        assert_eq!(loaded, Config::default());
        assert!(problem.unwrap().blocks_saving);
        assert!(path.exists(), "moved away");
    }

    #[test]
    fn a_broken_file_is_kept_as_a_backup() {
        let folder = Temp::new("broken");
        let path = folder.join("config.json");
        // The second one is not UTF-8, as when an editor saves UTF-16.
        let broken = [&b"{ broken"[..], b"\xff\xfe{\0}\0"];
        for content in broken {
            fs::write(&path, content).unwrap();
            let (loaded, problem) = Config::load(&path);
            assert_eq!(loaded, Config::default());
            let problem = problem.unwrap();
            assert!(problem.text.contains("config.json."));
            assert!(!problem.blocks_saving);
        }
        let backup = |name: &str| fs::read(folder.join(name)).unwrap();
        assert_eq!(backup("config.json.bak"), broken[0]);
        assert_eq!(backup("config.json.2.bak"), broken[1]);
    }

    /// In a folder we may not write to.
    #[cfg(unix)]
    #[test]
    fn a_broken_file_without_a_backup_blocks_saving() {
        use std::os::unix::fs::PermissionsExt;

        let folder = Temp::new("no backup");
        let path = folder.join("config.json");
        fs::write(&path, "{ broken").unwrap();
        let allow = |mode| fs::set_permissions(&*folder, fs::Permissions::from_mode(mode)).unwrap();
        allow(0o555);
        // Root may write everywhere.
        let is_root = fs::write(folder.join("probe"), "").is_ok();
        let (_, problem) = Config::load(&path);
        allow(0o755);
        assert_eq!(problem.unwrap().blocks_saving, !is_root);
        assert_eq!(path.exists(), !is_root);
    }
}
