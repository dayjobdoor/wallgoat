//! Turns the address of a site into what its window loads, and serves local folders to it.

use crate::{config::parse_url, language::text};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};
use tauri::{
    Manager, Runtime, UriSchemeContext, UriSchemeResponder, Url,
    http::{Request, Response, StatusCode, header},
    utils::mime_type::MimeType,
};

pub const SCHEME: &str = "wallgoat";

/// WebView2 has no custom schemes, so Tauri serves them from a host there.
const ORIGIN: &str = if cfg!(windows) {
    "http://wallgoat.localhost/"
} else {
    "wallgoat://localhost/"
};

/// Whether anybody else could open this address, too.
pub fn is_website(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && !url.as_str().starts_with(ORIGIN)
}

/// The folder each wallpaper window may read, by window label. Every window can reach the scheme,
/// so without this a website could read the folder of another wallpaper.
#[derive(Default)]
pub struct Folders(pub Mutex<HashMap<String, Folder>>);

pub struct Folder {
    root: PathBuf,
    /// The files its page has loaded, as old as they were then.
    loaded: HashMap<PathBuf, SystemTime>,
}

impl Folder {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            loaded: HashMap::new(),
        }
    }
}

impl Folders {
    /// Whether to load the page again, once for each change. A file that is missing may just be on
    /// its way.
    pub fn take_changed(&self, label: &str) -> bool {
        // Not locked while it reads: a slow disk would hold up the pages of the other folders.
        let loaded = self.0.lock().unwrap().get(label).map(|f| f.loaded.clone());
        let modified = |file: &Path| fs::metadata(file).and_then(|data| data.modified());
        let is_new = |(file, then): (&PathBuf, &SystemTime)| {
            !is_data(file) && modified(file).is_ok_and(|now| now != *then)
        };
        let changed = loaded.is_some_and(|loaded| loaded.iter().any(is_new));
        if changed && let Some(folder) = self.0.lock().unwrap().get_mut(label) {
            folder.loaded.clear();
        }
        changed
    }
}

#[derive(Debug, PartialEq)]
pub enum Page {
    Web(Url),
    /// Stays a `file:` URL, so the browser streams it from the disk without us in between.
    Video(Url),
    /// Pages on `file:` cannot use `fetch` or JavaScript modules, so they get a real origin.
    Folder {
        root: PathBuf,
        url: Url,
    },
}

impl Page {
    pub fn find(address: &str, mute: bool) -> Result<Self, String> {
        let url = parse_url(address)?;
        if url.scheme() != "file" {
            return Ok(Self::Web(shadertoy(&url, mute).unwrap_or(url)));
        }
        let mut path = url.to_file_path().map_err(|()| {
            text!(
                "\"{address}\" is not on this computer",
                "「{address}」はこのコンピューターにありません"
            )
        })?;
        let cannot_open = |e: io::Error| {
            text!(
                "cannot open {}: {e}",
                "{} を開けません: {e}",
                path.display()
            )
        };
        let is_folder = fs::metadata(&path).map_err(cannot_open)?.is_dir();
        if !is_folder && is_video(&path) {
            return Ok(Self::Video(url));
        }
        if !is_folder && path.is_symlink() {
            let file = path.canonicalize().map_err(cannot_open)?;
            let folder = path.parent().unwrap_or(&path).canonicalize();
            // `respond` would refuse a file outside of the folder of the link. One inside stays
            // with the link, because its scripts and styles may be next to that.
            if !file.starts_with(folder.map_err(cannot_open)?) {
                path = file;
            }
        }
        // Chromium cannot show such a file, only download it.
        if cfg!(windows) && !is_folder && has_extension(&path, &["heic", "heif", "tif", "tiff"]) {
            return Err(text!(
                "cannot show {} on Windows, save it as JPEG or PNG",
                "{} は Windows では表示できません。JPEG か PNG で保存してください",
                path.display()
            ));
        }

        let mut page = Url::parse(ORIGIN).expect("a valid constant");
        let root = if is_folder {
            fs::metadata(path.join("index.html")).map_err(|e| {
                text!(
                    "cannot open index.html in {}: {e}",
                    "{} の index.html を開けません: {e}",
                    path.display()
                )
            })?;
            page.set_path("index.html");
            path
        } else {
            let file = Url::from_file_path(&path)
                .map_err(|()| text!("cannot open {}", "{} を開けません", path.display()))?;
            page.set_path(file.path().rsplit('/').next().unwrap_or_default());
            path.parent().unwrap_or(&path).to_owned()
        };
        page.set_query(url.query());
        page.set_fragment(url.fragment());
        Ok(Self::Folder { root, url: page })
    }

    /// The element that the browser puts around a file that is no page by itself.
    pub fn media(&self) -> Option<&'static str> {
        match self {
            Self::Video(_) => Some("video"),
            Self::Folder { url, .. } if is_image(Path::new(url.path())) => Some("img"),
            _ => None,
        }
    }
}

/// Not SVG: a browser shows that as a document of its own.
fn is_image(path: &Path) -> bool {
    has_extension(
        path,
        &[
            "jpg", "jpeg", "png", "gif", "webp", "avif", "heic", "heif", "tif", "tiff", "bmp",
        ],
    )
}

fn is_video(path: &Path) -> bool {
    has_extension(path, &["mp4", "m4v", "webm", "mov", "ogv"])
}

/// A page fetches these again by itself. Loading it each time would lose its state.
fn is_data(path: &Path) -> bool {
    has_extension(path, &["json", "csv", "txt", "xml"])
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .is_some_and(|own| extensions.iter().any(|one| own.eq_ignore_ascii_case(one)))
}

/// The page of a shader has an editor and comments around it. The embed is the shader alone.
fn shadertoy(url: &Url, mute: bool) -> Option<Url> {
    if !matches!(url.host_str()?, "www.shadertoy.com" | "shadertoy.com") {
        return None;
    }
    let mut path = url.path_segments()?;
    let ("view", id) = (path.next()?, path.next().filter(|id| !id.is_empty())?) else {
        return None;
    };
    let query = format!("gui=false&t=0&paused=false&muted={mute}");
    Url::parse(&format!("https://www.shadertoy.com/embed/{id}?{query}")).ok()
}

/// Handles the requests to `SCHEME`.
pub fn serve<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    let label = context.webview_label().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let range = request.headers().get(header::RANGE);
        let range = range.and_then(|value| value.to_str().ok());
        let folders = app.state::<Folders>();
        let root = folders
            .0
            .lock()
            .unwrap()
            .get(&label)
            .map(|f| f.root.clone());
        let response = root
            .ok_or_else(|| io::ErrorKind::PermissionDenied.into())
            .and_then(|root| respond(&root, request.uri().path(), range))
            .map(|(file, modified, response)| {
                if let Some(folder) = folders.0.lock().unwrap().get_mut(&label) {
                    folder.loaded.entry(file).or_insert(modified);
                }
                response
            });
        responder.respond(response.unwrap_or_else(|_| {
            let mut response = Response::new(Vec::new());
            *response.status_mut() = StatusCode::NOT_FOUND;
            response
        }));
    });
}

/// The file, when it was changed, and the answer.
type Served = (PathBuf, SystemTime, Response<Vec<u8>>);

fn respond(root: &Path, path: &str, range: Option<&str>) -> io::Result<Served> {
    let outside = || io::Error::from(io::ErrorKind::PermissionDenied);
    // The URL decodes the path. The leading "./" keeps a name like `a:b` from being a scheme.
    let file = Url::from_directory_path(root)
        .and_then(|url| {
            url.join(&format!("./{}", path.trim_start_matches('/')))
                .map_err(|_| ())
        })
        .and_then(|url| url.to_file_path())
        .map_err(|()| outside())?;
    let file = if path.ends_with('/') {
        file.join("index.html")
    } else {
        file
    };
    // Also resolves links: a downloaded wallpaper must not reach the rest of the disk.
    let file = file.canonicalize()?;
    if !file.starts_with(root.canonicalize()?) {
        return Err(outside());
    }

    let mut opened = File::open(&file)?;
    let data = opened.metadata()?;
    let (len, modified) = (data.len(), data.modified()?);
    let mut response = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        // Every folder has the same origin, so a cached file could come from another one.
        .header(header::CACHE_CONTROL, "no-store");
    let (start, count) = match range.and_then(|range| parse_range(range, len)) {
        // ponytail: reads the whole file into memory. Players ask for ranges, which are capped,
        // except on Linux; stream it there if big videos in local pages matter.
        None => (0, len),
        Some(None) => {
            let response = response
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .body(Vec::new())
                .expect("valid headers");
            return Ok((file, modified, response));
        }
        Some(Some((start, end))) => {
            response = response
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"));
            (start, end - start + 1)
        }
    };
    // The type of a video only shows at its start, not in the part that was asked for.
    let mut head = Vec::new();
    opened.by_ref().take(512).read_to_end(&mut head)?;
    let mut body = Vec::with_capacity(count as usize);
    opened.seek(SeekFrom::Start(start))?;
    opened.take(count).read_to_end(&mut body)?;
    let response = response
        .header(
            header::CONTENT_TYPE,
            MimeType::parse(&head, &file.to_string_lossy()),
        )
        .body(body)
        .expect("valid headers");
    Ok((file, modified, response))
}

/// First and last byte. `None` when the header is not one plain range and may be ignored,
/// `Some(None)` when the file has no such bytes.
fn parse_range(header: &str, len: u64) -> Option<Option<(u64, u64)>> {
    // A player asks again for the rest, except in WebKitGTK: it takes the end of an answer for
    // the end of the video.
    const MAX: u64 = if cfg!(target_os = "linux") {
        u64::MAX
    } else {
        1024 * 1024
    };
    let (first, last) = header.strip_prefix("bytes=")?.split_once('-')?;
    let (start, end) = match (first, last) {
        ("", count) => (len.saturating_sub(count.parse().ok()?), u64::MAX),
        (first, "") => (first.parse().ok()?, u64::MAX),
        (first, last) => (first.parse().ok()?, last.parse().ok()?),
    };
    if start >= len || end < start {
        return Some(None);
    }
    Some(Some((
        start,
        end.min(len - 1).min(start.saturating_add(MAX - 1)),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web(address: &str, mute: bool) -> String {
        match Page::find(address, mute).unwrap() {
            Page::Web(url) => url.into(),
            page => panic!("{page:?}"),
        }
    }

    #[test]
    fn shadertoy_shows_only_the_shader() {
        let embed = "https://www.shadertoy.com/embed/XsX3zl?gui=false&t=0&paused=false&muted=";
        assert_eq!(
            web("https://www.shadertoy.com/view/XsX3zl", true),
            format!("{embed}true")
        );
        assert_eq!(
            web("https://shadertoy.com/view/XsX3zl/?a=b", false),
            format!("{embed}false")
        );
        for same in [
            "https://www.shadertoy.com/view/",
            "https://www.shadertoy.com/browse",
            "https://a.test/view/XsX3zl",
        ] {
            assert_eq!(web(same, true), same);
        }
    }

    #[test]
    fn a_player_gets_as_much_of_a_long_video_as_its_engine_needs() {
        // WebKitGTK does not ask twice: with less than everything, the video starts over.
        #[cfg(target_os = "linux")]
        const LAST: u64 = 4_999_999;
        #[cfg(not(target_os = "linux"))]
        const LAST: u64 = 1_048_575;
        let video = 5_000_000;
        assert_eq!(parse_range("bytes=0-", video), Some(Some((0, LAST))));
        let end = Some(Some((4_999_990, 4_999_999)));
        assert_eq!(parse_range("bytes=4999990-", video), end);
    }

    /// A folder with a page, next to a file that is none of its business.
    struct Site(crate::temp::Temp);

    impl Site {
        fn new(test: &str) -> Self {
            let site = Self(crate::temp::Temp::new(test));
            fs::create_dir_all(site.root().join("sub")).unwrap();
            fs::write(site.0.join("secret.txt"), "secret").unwrap();
            for (file, text) in [
                ("index.html", "<p>home"),
                ("sub/index.html", "<p>sub"),
                ("a b#.js", "0123456789"),
                ("clip.MP4", ""),
            ] {
                fs::write(site.root().join(file), text).unwrap();
            }
            site
        }

        fn root(&self) -> PathBuf {
            self.0.join("site é")
        }

        fn find(&self, file: &str, tail: &str) -> Result<Page, String> {
            let url = Url::from_file_path(self.root().join(file)).unwrap();
            Page::find(&format!("{url}{tail}"), true)
        }

        fn get(&self, path: &str, range: Option<&str>) -> io::Result<(u16, String)> {
            let (.., response) = respond(&self.root(), path, range)?;
            let body = String::from_utf8(response.body().clone()).unwrap();
            Ok((response.status().as_u16(), body))
        }
    }

    #[test]
    fn a_path_leads_to_a_page_or_a_video() {
        let site = Site::new("find");
        let page = |url: &str| Page::Folder {
            root: site.root(),
            url: Url::parse(ORIGIN).unwrap().join(url).unwrap(),
        };
        // Joined with nothing, the folder ends in a slash.
        assert_eq!(site.find("", "?x=1#y"), Ok(page("index.html?x=1#y")));
        assert_eq!(site.find("a b#.js", ""), Ok(page("a%20b%23.js")));
        let video = site.find("clip.MP4", "");
        assert!(matches!(video, Ok(Page::Video(_))), "{video:?}");
        fs::write(site.root().join("my pic.JPG"), "").unwrap();
        let image = site.find("my pic.JPG", "").unwrap();
        assert_eq!(image.media(), Some("img"), "{image:?}");
        fs::write(site.root().join("loop.gif"), "").unwrap();
        let moving = site.find("loop.gif", "").unwrap();
        assert_eq!(moving.media(), Some("img"), "{moving:?}");
        fs::write(site.root().join("phone.HEIC"), "").unwrap();
        assert_eq!(site.find("phone.HEIC", "").is_err(), cfg!(windows));
        assert!(site.find("missing", "").is_err());
        assert!(site.find("..", "").is_err(), "no index.html");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_page_leads_to_the_folder_of_the_page() {
        let site = Site::new("linked page");
        // Next to the folder of the page, not above it: that would be a link that stays inside.
        let link = site.0.join("links/wall.html");
        fs::create_dir(site.0.join("links")).unwrap();
        std::os::unix::fs::symlink(site.root().join("sub/index.html"), &link).unwrap();
        let address = Url::from_file_path(link).unwrap();
        let Ok(Page::Folder { root, url }) = Page::find(&format!("{address}?x=1"), true) else {
            panic!("no page");
        };
        assert_eq!(root, site.root().join("sub").canonicalize().unwrap());
        assert_eq!(url.query(), Some("x=1"));
        let (.., response) = respond(&root, url.path(), None).unwrap();
        assert_eq!(response.body(), b"<p>sub");
        assert!(respond(&root, "/../../secret.txt", None).is_err());

        // Inside of its own folder, the files next to the link still belong to the page.
        let link = site.root().join("wall.html");
        std::os::unix::fs::symlink("sub/index.html", link).unwrap();
        let Ok(Page::Folder { root, url }) = site.find("wall.html", "") else {
            panic!("no page");
        };
        let (.., response) = respond(&root, url.path(), None).unwrap();
        assert_eq!(response.body(), b"<p>sub");
        assert!(respond(&root, "/a%20b%23.js", None).is_ok());
    }

    #[test]
    fn a_page_gets_the_files_of_its_folder() {
        let site = Site::new("serve");
        let ok = |body: &str| (200, body.to_owned());
        assert_eq!(site.get("/index.html", None).unwrap(), ok("<p>home"));
        assert_eq!(site.get("/sub/", None).unwrap(), ok("<p>sub"));
        let (.., script) = respond(&site.root(), "/a%20b%23.js", None).unwrap();
        assert_eq!(script.headers()[header::CONTENT_TYPE], "text/javascript");
        // The page of another site has the same address.
        assert_eq!(script.headers()[header::CACHE_CONTROL], "no-store");
    }

    #[test]
    fn a_player_can_ask_for_a_part_of_a_file() {
        let site = Site::new("range");
        for (range, status, place, body) in [
            ("bytes=2-4", 206, Some("bytes 2-4/10"), "234"),
            ("bytes=7-", 206, Some("bytes 7-9/10"), "789"),
            ("bytes=-2", 206, Some("bytes 8-9/10"), "89"),
            ("bytes=8-99", 206, Some("bytes 8-9/10"), "89"),
            ("bytes=10-", 416, Some("bytes */10"), ""),
            ("bytes=5-2", 416, Some("bytes */10"), ""),
            ("bytes=0-1,4-5", 200, None, "0123456789"),
        ] {
            let (.., part) = respond(&site.root(), "/a%20b%23.js", Some(range)).unwrap();
            let got = part.headers().get(header::CONTENT_RANGE);
            assert_eq!(got.map(|value| value.to_str().unwrap()), place, "{range}");
            assert_eq!(part.status().as_u16(), status, "{range}");
            assert_eq!(part.body(), body.as_bytes(), "{range}");
        }
    }

    #[test]
    fn every_part_of_a_video_has_its_type() {
        let site = Site::new("type");
        let mut video = b"\x1a\x45\xdf\xa3\x42\x82\x84webm".to_vec();
        video.resize(600, 0);
        fs::write(site.root().join("a.webm"), video).unwrap();
        for range in ["bytes=0-1", "bytes=6-"] {
            let (.., part) = respond(&site.root(), "/a.webm", Some(range)).unwrap();
            assert_eq!(
                part.headers()[header::CONTENT_TYPE],
                "video/webm",
                "{range}"
            );
        }
    }

    #[test]
    fn a_page_cannot_leave_its_folder() {
        let site = Site::new("outside");
        for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/..%2fsecret.txt"] {
            assert!(site.get(path, None).is_err(), "{path}");
        }
        #[cfg(unix)]
        {
            let link = site.root().join("link");
            std::os::unix::fs::symlink(site.0.join("secret.txt"), link).unwrap();
            assert!(site.get("/link", None).is_err(), "link");
        }
    }

    #[test]
    fn a_page_loads_again_once_when_its_file_changes() {
        let site = Site::new("change");
        let (file, modified, _) = respond(&site.root(), "/index.html", None).unwrap();
        let folders = Folders::default();
        let load = |file: PathBuf, modified| {
            let mut folders = folders.0.lock().unwrap();
            let folder = folders.entry("a".into());
            let folder = folder.or_insert_with(|| Folder::new(site.root()));
            folder.loaded.insert(file, modified);
        };
        load(file.clone(), modified);
        assert!(!folders.take_changed("a"), "untouched");

        let later = modified + std::time::Duration::from_secs(5);
        let opened = File::options().write(true).open(&file).unwrap();
        opened.set_modified(later).unwrap();
        assert!(folders.take_changed("a"), "saved");
        assert!(!folders.take_changed("a"), "only once");

        let data = site.root().join("data.json");
        fs::write(&data, "{}").unwrap();
        load(data, SystemTime::UNIX_EPOCH);
        assert!(!folders.take_changed("a"), "the page fetches it");
    }
}
