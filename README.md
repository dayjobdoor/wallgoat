<img src="src-tauri/icons/icon.svg" width="128" alt="A goat on a mountain in front of the moon">

# Wallgoat

Any website, local page, image or video as your desktop wallpaper, on macOS, Windows and Linux.

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/screenshot.jpg">
  <img src="docs/demo.webp" alt="Wallgoat at work: pages fill the desktop as the wallpaper, and the settings window in front lists them.">
</picture>

## Install

| System | Needs |
| --- | --- |
| [macOS](#macos), Apple silicon or Intel | macOS 13.3 |
| [Windows](#windows), x64 or ARM | Windows 10 22H2 or 11 |
| [Linux](#linux), x64 or ARM | Debian 13, Ubuntu 24.04, Fedora, or another with glibc 2.39 |

Afterwards, Wallgoat [updates itself](docs/manual.md#updates) when you choose so in its menu.

### macOS

The quickest way, in the Terminal. It puts Wallgoat into your applications, and there is no warning at the start:

```console
curl -fsSL https://raw.githubusercontent.com/dayjobdoor/wallgoat/main/install.sh | sh
```

With [Homebrew](https://brew.sh):

```console
brew install --cask dayjobdoor/tap/wallgoat
```

Or by hand: open [wallgoat-macos-universal.dmg](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-macos-universal.dmg) and drag Wallgoat onto **Applications**.

**"Apple could not verify…"** appears at the first start after Homebrew or the download by hand, because Wallgoat has no paid Apple certificate. The file is not broken:

1. Choose **Done**, not **Move to Trash**.
2. Open **System Settings › Privacy & Security** and scroll down.
3. Next to Wallgoat, choose **Open Anyway** and confirm.

macOS asks this again after every `brew upgrade` of Wallgoat. To avoid that, run `brew uninstall --cask wallgoat` and install with the first command above. Your settings stay.

### Windows

Download [for x64](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-windows-x64.exe), which most computers have, or [for ARM](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-windows-arm64.exe), and open the file.

**"Windows protected your PC"** appears because Wallgoat has no paid certificate. Choose **More info**, then **Run anyway**. Smart App Control, where it is on, blocks the installer.

Or in PowerShell, for x64 (on ARM, write `arm64` instead):

```powershell
irm https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-windows-x64.exe -OutFile $env:TEMP\wallgoat.exe; & $env:TEMP\wallgoat.exe
```

### Linux

This takes the package that fits your system, and asks for your password where that needs it:

```console
curl -fsSL https://raw.githubusercontent.com/dayjobdoor/wallgoat/main/install.sh | sh
```

Or download it yourself and install it, for example with `sudo apt install ./wallgoat-linux-x64.deb`:

| System | x64 | ARM |
| --- | --- | --- |
| Debian, Ubuntu | [deb](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-linux-x64.deb) | [deb](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-linux-arm64.deb) |
| Fedora | [rpm](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-linux-x64.rpm) | [rpm](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-linux-arm64.rpm) |
| Other | [AppImage](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-linux-x64.AppImage) | [AppImage](https://github.com/dayjobdoor/wallgoat/releases/latest/download/wallgoat-linux-arm64.AppImage) |

Take the `deb` or `rpm` where you can. The AppImage brings its own browser engine, so it is much larger, and only an update of Wallgoat updates that engine. Before its first start, allow it to run with `chmod +x`.

## Start

Wallgoat lives in the menu bar or the tray. On the first start it shows a goat at a lake, in the light of the hour, and opens the settings. Paste the address of a website, or the path of a folder, page, image or video, and save.

GNOME shows the tray only with the extension [AppIndicator Support](https://extensions.gnome.org/extension/615/appindicator-support/). Without it, use the [command line](docs/manual.md#command-line).

For a page of your own, change the goat: its address in the settings leads to your copy, and the wallpaper follows when you save the file. It is one file without libraries or images.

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
