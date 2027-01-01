---
name: verify-wallgoat
description: Drives the real Wallgoat desktop app on macOS or Linux and captures proof. Launches an isolated build with test pages as the wallpaper, sends it commands the way a user does, and records live pages, windows, screenshots and saved config. Use after a change to src-tauri/ or ui/, before calling a feature or fix of Wallgoat verified, or when asked to run, try, reproduce or screenshot Wallgoat.
---

# Verify Wallgoat

Wallgoat shows a website as the desktop wallpaper. The user touches its command line, its tray menu and its settings window. This harness runs the real app on macOS or Linux with X11 and drives the command line. It cannot click, so the tray menu and the buttons of the settings stay out of reach (see **Limits**).

All commands start at the root of the repository:

```console
V=.agents/skills/verify-wallgoat/scripts/verify.py
```

The script needs only Python 3.8 and the [build tools](../../../CONTRIBUTING.md#build). On macOS the program that runs it also needs the Screen Recording permission. Without that, macOS hides the names of windows, so `launch` works but `state` lists no windows and `shot` finds none. On Linux it uses `xwininfo`, `xprop` and `import`. Some recipes also use `jq`. `$V --help` lists its commands.

## Check

```console
$V check
```

Start here. It launches the app, drives everything below that needs no eye, says `ok` or `FAIL` for each, and cleans up, also after a failure. Exit code 0 means that all of it works. Then drive only what your change touches and `check` does not cover.

The same on Linux from any computer with Docker, after the Rust checks of CI: `.agents/skills/verify-wallgoat/scripts/linux.sh`. It leaves its evidence in `src-tauri/target/verify/linux/`. CI runs the same check in the job `desktop`, without Docker.

## Launch

```console
$V launch
```

It builds, starts a test server, and starts the app with an empty home folder and two sites, `one` and `two`. It prints `ready: page 'one' …` once that page runs as the wallpaper, not just once the process exists. The first build takes some minutes, later ones seconds.

For another start, merge JSON into the saved config. `ORIGIN` is the test server, which answers every path with a page of that name; `--expect` names the page that shows first:

```console
$V launch --config '{"opacity":50,"sites":[{"url":"ORIGIN/two","invert":true}]}' --expect two
```

The desktop of the user shows the test pages until the cleanup. Tell them before you start.

The app speaks English whatever the system does, so pictures and messages are the same everywhere; `--language ja` for Japanese. When `launch` fails, it cleans up by itself.

Isolation: nothing opens in a program of the user. A report of `diagnose` goes to the evidence instead. The build has the identifier `dev.dayjobdoor.wallgoat.verify`, so it shares neither config nor socket with the Wallgoat of the user. Only one run at a time works on a computer; `launch` refuses a second one. Never start `target/debug/wallgoat` yourself: after a launch, that build talks to the same socket.

## Doctor

```console
$V doctor
```

Read-only. Exit code 0 means the app and the test server are ours and alive, commands reach this app, it was built from the current sources, and a page runs in a wallpaper window. Run it first when anything looks off. After an edit to the sources it fails on purpose: clean up and launch again. While the wallpaper is off, the last two checks fail as they should.

## Drive

| Command | Does |
| --- | --- |
| `$V cli next` | Runs `wallgoat next` as a second launch, which is how users control the app. Takes any arguments |
| `$V wait two` | Waits until `two` is the newest page that runs, and prints its load ID |
| `$V wait two --not-load ID` | The same, but only a new load counts. Proves a reload |
| `$V until front` | Waits until the wallpaper is in `front`, `behind` the icons or `off`, until the `settings` are open, or until the app says that a site is `offline` |
| `$V state` | Prints live pages, windows and the saved config |
| `$V shot wallpaper NAME` | Screenshot of the wallpaper window, also when other windows cover it. `settings` for the settings |
| `$V server stop` / `start` | Takes the test server away, as if the site went offline |

Exit code 0 of `cli` only means the command was handed over. The app acts on it later, so always follow with `wait` or `until`. Never with a pause: it is too short on a busy computer.

A test page holds a connection to the server for as long as it lives. That is why `live` shows what really runs, not what the config says. The newest is last. An older one must go away: at once as a rule, but WebKit may take minutes on a busy Mac while windows cover the wallpaper. `check` waits for that.

In `state`, a `layer` below zero is behind the other windows: far below on macOS, `-1` on X11. `0` is a normal window. `alpha` is the opacity.

What to drive for each feature is in [features/](features/README.md).

## Evidence

It goes to `src-tauri/target/verify/<time>/evidence/`, which git ignores: `transcript.txt` with every command and its result, `app.log` with what the app printed, and the screenshots.

A proof:

- Uses a path of a user: a command, not an edit of `config.json` while the app runs. `launch --config` only sets up the start.
- Shows the action and the state after it.
- Checks the side effect too: `config` in `state` for what must survive a restart, `app.log` for errors.
- Uses the real app. The tests in `tests/` run `inject.js` and the settings in other browsers and prove nothing about the app.

## Cleanup

```console
$V cleanup
```

Stops the two processes this run started, by ID, and deletes its home folder. The evidence stays. Run it after a failure as well. Never use `pkill wallgoat`: it would stop the Wallgoat of the user.

`cargo clean` deletes the evidence. Copy what must last.

## Limits

Report these as not verified; never replace them with another path.

- **Clicks and typing.** macOS lets only programs with the Accessibility permission do that, and this script has no code for it. That leaves out the tray menu, everything a user does inside the settings, and clicks in browsing mode.
- **Links from a browser.** macOS sends `wallgoat://` links only to an installed `.app`. `cli 'wallgoat://…'` covers what a running app does after that. A link that starts the app takes another path on macOS and needs a bundle.
- **Windows and Wayland.** Use a real desktop there. `cargo test` covers the logic only, and the Linux check runs on X11 with Openbox.
- **The release build.** This is a debug build without a bundle, signature or installer.
- **More than one display, battery, light and dark.** They need the hardware or settings of the user. Do not change those without asking.
