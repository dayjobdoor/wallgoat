# Manual

What the [README](../README.md) leaves out.

## Command line

While Wallgoat runs, a second launch controls it. Bind these to keys in the shortcut settings of your system:

```console
wallgoat toggle | browse | reload | next | previous | random | add-page | settings | diagnose | update | quit
wallgoat add https://example.com
wallgoat add ./my-wallpaper
wallgoat add ~/Movies/waves.mp4
```

Start a relative path with `./` or `../`; a plain `name` is taken for a website with `https://`. For a server on your own computer, write `http://localhost:3000` in full. In the settings, use an absolute path, or one that starts with `~/`.

The `deb` and `rpm` packages put `wallgoat` on the `PATH`. Elsewhere, use the full path:

- macOS: `/Applications/Wallgoat.app/Contents/MacOS/wallgoat`. The `curl` command installs into `~/Applications` when you may not write to `/Applications`.
- Windows: `%LOCALAPPDATA%\Wallgoat\wallgoat.exe`
- AppImage: the file you downloaded, or `~/.local/bin/wallgoat` from the `curl` command

## Pages made for Wallgoat

`<html>` gets the class `is-wallgoat`, so a page can adapt.

The goat of the first start is such a page, and a copy of your own to change. In browsing mode it answers a click. An update of Wallgoat leaves it as it is. It is in the folder `dev.dayjobdoor.wallgoat/goat` in:

- Linux: `$XDG_DATA_HOME`, or `~/.local/share`
- macOS: `~/Library/Application Support`
- Windows: `%LOCALAPPDATA%`

A website can offer a wallpaper with a link. Wallgoat shows it in the settings, and only saving adds it. The AppImage does not register these links, the other packages do.

```html
<a href="wallgoat://add?url=https%3A%2F%2Fexample.com">Use as wallpaper</a>
```

A local page can read every file in its folder and send it to the internet, so keep a downloaded wallpaper in a folder of its own. All local pages share one origin, and with it `localStorage`.

## Settings file

`config.json` is in the folder `dev.dayjobdoor.wallgoat` in:

- Linux: `$XDG_CONFIG_HOME`, or `~/.config`. Start at login uses the same place.
- macOS: `~/Library/Application Support`. To keep it with your dotfiles, quit Wallgoat and move `config.json` to the folder of the same name in `$XDG_CONFIG_HOME` or `~/.config`; a file there goes first. Leave the folder `goat` where it is, because the settings name its place. Without any file, Wallgoat starts one in `$XDG_CONFIG_HOME` if that is set.
- Windows: `%APPDATA%`

The file can be a symbolic link. On macOS, Finder and the login do not know the variables of your shell, so they only find `~/.config`. To keep the file anywhere else, make `~/.config/dev.dayjobdoor.wallgoat` a link to its folder.

## Updates

Once a day Wallgoat asks GitHub for the newest version. That can be turned off in the settings. It never installs by itself: the tray menu offers the update, and `wallgoat update` does the same. Only files signed with the key of this project are accepted. The `deb` and `rpm` packages ask for your password.

A program you build with plain `cargo` is never updated, but a package you build with the Tauri CLI is: the update replaces it with the official one.

## Problems

When the wallpaper cannot be shown, the tray menu says why, and Wallgoat tries again by itself.

When Wallgoat does not start at login on macOS although you chose so, allow it in **System Settings › General › Login Items & Extensions**. Its own settings say when that is missing, and have a button that leads there.

A page that hangs is opened again after a minute or two. In browsing mode that waits until you turn the mode off. When a page hangs before it has loaded, start Wallgoat again.

**Report for a problem** in the tray menu, or `wallgoat diagnose`, writes `wallgoat-report.txt` to your downloads, or your home folder where there is none, and opens it. An older one stays, and the new one gets a number. It has the versions, the displays and the state of the wallpaper. It has no list of your sites and does not name your other apps, but the last problem can name a website or a file. Read it, then add it to an [issue](https://github.com/dayjobdoor/wallgoat/issues/new/choose).

## Platforms

| System | Desktop icons | Tested |
| --- | --- | --- |
| macOS | stay visible | macOS 27 on Apple silicon. Not yet: an older macOS, an Intel Mac |
| Windows | stay visible | Windows 11 24H2 on ARM in a virtual machine with one display, also with the x64 build. Not yet: a real PC, Windows 10 |
| Linux, Wayland with layer-shell | covered | sway, and KWin without the Plasma desktop. Not yet: Hyprland, niri, COSMIC |
| Linux, GNOME on Wayland, through XWayland | depend on the icon extension | Mutter without the GNOME desktop |
| Linux, X11 | depend on the desktop | Openbox |

On Wayland, Wallgoat asks the compositor for layer-shell and restarts itself on XWayland when that is missing. Set `GDK_BACKEND` to choose yourself. Clicks go through the wallpaper to the desktop below it.

## Known limits

### Sound, video and images

- Mute covers `<audio>` and `<video>` in the page itself, not Web Audio or embedded frames.
- When a page loads while it is covered, videos in embedded frames, or ones a script plays without adding them to the page, may still play.
- Which formats work depends on the system. H.264 in MP4 is the safest for videos, JPEG and PNG for images. Windows cannot show HEIC and TIFF.
- A video or image fills the display and is cropped. To see all of it, give its site the CSS `video, img { object-fit: contain }`. An SVG file keeps its own size.
- On Linux, a video inside a local page is read into memory whole. A video that is a site by itself is not.

### Animations

- Stopping animations does not reach videos, animated images, embedded frames, web components and what a script starts with `animate()`. What a page draws itself goes down to one frame per second.
- The frame rate limit covers what a page draws with `requestAnimationFrame`, as most shaders and canvas animations do. CSS animations, videos and embedded frames keep their own rate.

### Websites

- A sign-in that needs a separate popup window opens in the same window instead, and may not finish.
- A site cannot save files to your computer, also not in browsing mode. Open it in your browser for that.
- Shadertoy may first ask whether you are human. Answer once in browsing mode.
- `@import` does nothing in the CSS of a site. Put the rules themselves there.

### Network

- On Windows and Linux, choosing **Reload** while you are offline can replace the page with an error. It comes back with the connection.
- Behind a proxy that blocks direct connections, the menu says a site cannot be reached although it shows, and an automatic reload does not wait for the server. There, a page that failed to load only comes back with an automatic reload or **Reload** in the menu.
- When you move to such a network while a site shows, its automatic reload waits until you choose **Reload** once.

### Displays

- Sound and browsing mode stay on the main display.
- When a display changes, for example its resolution, the page loads again. While you are offline, an error replaces it until the connection is back.
- On macOS and Wayland a display is known by its model. Equal ones are numbered from left to right, so swapping them swaps their sites.

### Two Wallgoats at once

- Wallgoat cannot see that it runs already on Linux without a D-Bus session, and on a Mac where another user runs it too. A second launch then starts a second Wallgoat, and each overwrites the settings of the other.
