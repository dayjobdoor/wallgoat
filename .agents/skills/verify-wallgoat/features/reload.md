# Reload

A user loads the current site again, or lets a timer do it. When the timer is due while the site is offline, the old page stays instead of an error page, and the reload happens by itself when the site is back.

## Sub-features

- `reload-now` loads the page again.
- `reload-offline` keeps the page when the timer is due while the site is away.
- `reload-return` loads it again when the site is back, without a command.
- `reload-stuck` opens a page again that hangs for good.

## How to get to it (user POV)

- Run `wallgoat reload` in a terminal or from a keyboard shortcut.
- Choose `Reload` in the tray menu.
- Set `Reload every … minutes` for a site in the settings.

## Driving it with verify.py

Preconditions: the baseline for the first step. The others need a site with a timer: `$V cleanup`, then `$V launch --config '{"sites":[{"url":"ORIGIN/one","reloadMinutes":1}]}'`.

- **Now.** `$V wait one` prints `ID`. `$V cli reload`, then `$V wait one --not-load ID`.
- **Offline.** `$V wait one` prints `ID`. `$V server stop`, `$V until offline --timeout 120`, `$V shot wallpaper reload-offline`. `app.log` says `cannot reach 127.0.0.1, trying again`, so the timer was due. The picture still shows `one`, not an error page and not an empty one. `$V cli diagnose` reports `problem: cannot reach 127.0.0.1, trying again`.
- **Return.** `$V server start`, then `$V wait one --not-load ID --timeout 90` with the `ID` of the last `wait`. No other command in between. `$V cli diagnose` then reports `problem: none`.
- **Stuck.** `$V cleanup`, then `$V launch --config '{"sites":[{"url":"ORIGIN/one","js":"setTimeout(() => { while (true); }, 30000)"}]}'`. `$V wait one` prints `ID`, then `$V wait one --not-load ID --timeout 200`. `app.log` says `wallpaper-1 hangs, opening it again`, and `live` in `$V state` has only the new load: the process that hung is gone.
- **Proof.** The different loads in `transcript.txt`, the line in `app.log`, and the picture.

## Gotchas

- While the test server is away, `live` is empty although the page runs: it has nobody to connect to. Only the picture proves the offline state.
- The longer the site was away, the longer the app takes to notice that it is back, up to a minute.
- `until offline` only finds the line in `app.log`, which stays there. The report says whether the site is away now.
- Without `--not-load`, `wait` passes with the old page and proves nothing.
- The page has to answer once before it hangs, so give it those 30 seconds. While the computer sleeps, nothing is found to hang.
- `$V cli reload` proves nothing about the offline state: a reload by hand does not wait for the server.
- Without the line in `app.log`, the timer was not due yet and the picture proves nothing.
