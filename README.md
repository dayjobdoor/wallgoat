<img src="src-tauri/icons/icon.svg" width="128" alt="A goat on a mountain in front of the moon">

# Wallgoat

Any website, local page, image or video as your desktop wallpaper, on macOS, Windows and Linux.

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/screenshot.jpg">
  <img src="docs/demo.webp" alt="Wallgoat at work: pages fill the desktop as the wallpaper, and the settings window in front lists them.">
</picture>

## Install

Download the file for your system from the [newest release](https://github.com/dayjobdoor/wallgoat/releases/latest):

| System | Needs | File |
| --- | --- | --- |
| macOS, Apple silicon and Intel | macOS 13.3 | `wallgoat-macos-universal.dmg` |
| Windows, x64 or ARM | Windows 10 22H2 or 11 | `wallgoat-windows-x64.exe`, `wallgoat-windows-arm64.exe` |
| Debian, Ubuntu | Debian 13 or Ubuntu 24.04 | `wallgoat-linux-x64.deb`, `wallgoat-linux-arm64.deb` |
| Fedora | glibc 2.39 | `wallgoat-linux-x64.rpm`, `wallgoat-linux-arm64.rpm` |
| Other Linux | glibc 2.39 | `wallgoat-linux-x64.AppImage`, `wallgoat-linux-arm64.AppImage` |

Take the `deb` or `rpm` where you can. The AppImage brings its own browser engine, so it is much larger, and only an update of Wallgoat updates that engine.

The files are not signed with a paid certificate yet, so the first start shows a warning:

- macOS: says that Apple could not verify that Wallgoat is free of malware. Choose **Done**, not the trash. Then open **System Settings › Privacy & Security**, scroll down, and choose **Open Anyway** next to Wallgoat. Only the first start needs this.
- Windows: SmartScreen says "Windows protected your PC". Choose **More info**, then **Run anyway**. Smart App Control, where it is on, blocks the installer.

## Start

Wallgoat lives in the menu bar or the tray. On the first start it opens the settings. Paste the address of a website, or the path of a folder, page, image or video, and save.

GNOME shows the tray only with the extension [AppIndicator Support](https://extensions.gnome.org/extension/615/appindicator-support/). Without it, use the [command line](docs/manual.md#command-line).

For a page of your own, start from an example: [aurora](examples/aurora/index.html), a clock under northern lights, or [goat](examples/goat/index.html), a goat at a lake in the light of the hour. Each is one file without libraries or images.

## Features

What it shows:

- Websites, local folders and pages, images (also animated GIFs) and videos. Videos loop and are muted by default
- [Shadertoy](https://www.shadertoy.com) links as the shader alone, without the page around it
- One display, all of them, or a site of its own for each

Switching:

- To the next, the previous or a random site, by menu, command or timer
- At a time of day, or when the system turns light or dark
- Favorites come first in the tray menu, and switching can stay with them

For each site:

- Custom CSS and JavaScript, inverted colors, or only one part of the page, enlarged
- Stopped animations to save power, while the data stays live
- Automatic reload. It waits for the server, so a page stays while you are offline

Using it:

- Browsing mode brings the site to the front to click, scroll and sign in. **Add this page** in the tray menu puts the page you found into the settings
- Opacity, mute, a frame rate limit, off while on battery, start at login
- Export and import the list of sites, without the other settings and without local files
- A local page loads again when you save one of its files, except data it can fetch itself (JSON, CSV, TXT, XML)
- Light: except in the AppImage, it uses the browser engine of the system. It stops drawing when windows cover the wallpaper
- English and Japanese, following the language of the system

## More

- [Manual](docs/manual.md): command line, settings file, updates, where it was tested, and the [known limits](docs/manual.md#known-limits)
- [Report a problem](docs/manual.md#problems), or a security hole [in private](SECURITY.md)
- [Build it and work on it](CONTRIBUTING.md)
- [What comes next, and what does not](ROADMAP.md)

An independent project, inspired by [Plash](https://sindresorhus.com/plash) (macOS only). It shares no code with Plash. [MIT licensed](LICENSE).
