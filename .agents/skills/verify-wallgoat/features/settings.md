# Settings

A user opens a window with the list of sites and the options of the wallpaper, changes them and saves. Saved options work at once and after a restart.

## Sub-features

- `settings-open` opens the window with the current config.
- `settings-follow` shows a change that was made from the command line.
- `settings-saved` starts with the options that were saved.
- `settings-ja` speaks Japanese where the system does.
- `settings-report` writes a report for a problem and opens it.
- `settings-edit` changes, saves, exports and imports, and asks before it drops an edit or replaces a change from elsewhere. Not verified, see Gotchas.

## How to get to it (user POV)

- Run `wallgoat settings` in a terminal, or `wallgoat` alone while it runs.
- Choose `Settings…` in the tray menu.
- For the report, run `wallgoat diagnose` or choose `Report for a problem` in the tray menu.

## Driving it with verify.py

Preconditions: a run with `$V launch --config '{"opacity":50,"sites":[{"url":"ORIGIN/one","invert":true},{"url":"ORIGIN/two"}]}'`.

- **Saved options.** `$V state` shows an `alpha` of `0.5`. `$V shot wallpaper settings-saved` shows the page `one` with gray letters on pale green instead of white on green: inverting swaps light and dark but keeps the hue, and the opacity makes both paler.
- **Open.** `$V cli settings`, `$V until settings`, `$V shot settings settings-open`. The window `Wallgoat Settings` lists `one` with `Show this site` and `Invert colors` checked.
- **Follow.** `$V cli next`, `$V wait two`, `$V shot settings settings-follow`. The mark at `Show this site` has left `one`.
- **Report.** `$V cli diagnose` prints the path of a copy in the evidence. It says `settings: 2 sites, shown true, opacity 50` and `problem: none`.
- **Wallgoat alone.** `$V cleanup`, `$V launch`, then `$V cli` without arguments and `$V until settings`.
- **Japanese.** `$V cleanup`, `$V launch --language ja`, `$V cli settings`, `$V until settings`, `$V shot settings settings-ja`. The title is `Wallgoat の設定` and no label is in English but `CSS` and `JavaScript`.
- **Proof.** The pictures and the report.

## Gotchas

- Buttons and fields need the Accessibility permission of macOS, which the script does not use. Report `settings-edit` as not verified, or ask the user to click while you watch `$V state`. `tests/settings.spec.js` covers it with a stand-in for the app.
- Editing `config.json` is no substitute for `Save`. The app reads that file only when it starts.
- Never turn on `Start at login` in a test: it would register the test build.
- An export goes to `Downloads` in the home folder of the run, which the cleanup deletes.
