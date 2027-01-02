# Technology

What Wallgoat is built on, and why. The versions are in [Cargo.toml](../src-tauri/Cargo.toml) and [package.json](../tests/package.json).

## Libraries

| Library | Does | Systems |
| --- | --- | --- |
| [Tauri](https://github.com/tauri-apps/tauri) | windows, tray, packages, and the browser engine of the system | all |
| [tauri-plugin-wallpaper](https://github.com/thembalawi/tauri-plugin-wallpaper) | puts a window behind the desktop. On Windows and X11 also reports when it is covered | macOS, Windows, X11 |
| [gtk-layer-shell](https://github.com/wmww/gtk-layer-shell) | the same on Wayland | Linux |
| [tauri-plugin-updater](https://github.com/tauri-apps/plugins-workspace) | downloads, checks and installs an update | all |
| [tauri-plugin-autostart](https://github.com/tauri-apps/plugins-workspace) | starts at login | Windows, Linux |
| [tauri-plugin-single-instance](https://github.com/tauri-apps/plugins-workspace) | hands a command to the Wallgoat that already runs, and on Windows and Linux a link | all |
| [serde](https://github.com/serde-rs/serde), [serde_json](https://github.com/serde-rs/json) | the settings file | all |
| [gtk](https://github.com/gtk-rs/gtk3-rs) | the window that gtk-layer-shell places, and the language of the system | Linux |
| [webkit2gtk](https://github.com/tauri-apps/webkit2gtk-rs) | ends the process of a page that hangs | Linux |
| [objc2, objc2-app-kit, objc2-foundation, objc2-service-management](https://github.com/madsmtm/objc2) | opacity of a window, the language of the system, the start at login, and the end of a page that hangs | macOS |
| [windows-sys](https://github.com/microsoft/windows-rs) | opacity, battery, clock, console and the language of the system | Windows |
| [libc](https://github.com/rust-lang/libc) | local time, which the standard library does not know | macOS, Linux |
| [Playwright](https://github.com/microsoft/playwright) | the browser tests, not part of the app | |

## Constraints

- WebKit keeps the process of a page that hangs after its window is gone. On macOS only `_killWebContentProcessAndResetState` ends it, which is not public; `_killWebContentProcess` does not.
- gtk-layer-shell is called through our own declarations. Its crate needs an older gtk than Tauri does, and only one may link GTK.
- macOS 13.3 is the oldest that works. Its WebKit, the one of Safari 16.4, is the first with `adoptedStyleSheets`. Before that `inject.js` stops at its first lines, and with it every option of a site that it applies.
- The updater uses the TLS of the system on macOS and Windows. On Linux it brings its own, because OpenSSL differs between distributions.
- On macOS the autostart plugin writes a launch agent, and cannot tell when the user has turned it off in the system settings. Wallgoat asks the system itself, through `SMAppService`. That only works from the app bundle, not from a plain `cargo` build.
- On Linux the autostart plugin always writes to `~/.config`. Wallgoat moves the file when `XDG_CONFIG_HOME` points elsewhere.
- A release build must not abort on a panic: WebKit throws when a page cancels a request, and only unwinding catches that.

## Rejected

- **A browser engine of our own.** See [Not planned](../ROADMAP.md#not-planned).
- **A frontend framework or build step.** The settings are one form.
- **A crate for temporary folders.** Only the tests need one, and a few lines do.
