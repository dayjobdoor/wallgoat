# Browsing mode

A user brings the wallpaper to the front to click, scroll or sign in, then sends it back behind the desktop icons. The page keeps its state both ways, and shows in full even when the wallpaper is transparent.

## Sub-features

- `browse-on` puts the site in front as a normal window.
- `browse-off` puts it back behind the icons.
- `browse-keep` does both without loading the page again.
- `browse-opaque` shows the site in full while it is in front.
- `browse-add` puts the page that shows into the settings, where saving adds it.
- `browse-error` says why a page cannot be added, until browsing mode works again.

## How to get to it (user POV)

- Run `wallgoat browse` in a terminal or from a keyboard shortcut, and again to leave.
- Choose `Browsing mode` in the tray menu.
- While browsing, run `wallgoat add-page` or choose `Add this page…` in the tray menu, which is there only then.

## Driving it with verify.py

Preconditions: a run with `$V launch --config '{"opacity":50}'`. `$V wait one` prints `ID`. In `$V state`, the window `Wallgoat` has a `layer` below zero and an `alpha` of `0.5`.

- **On.** `$V cli browse`, `$V until front`, `$V state`. `layer` is `0`, `alpha` is `1`, and `live` still has the load `ID`.
- **Off.** `$V cli browse`, `$V until behind`, `$V state`. `layer` is below zero again, `alpha` is `0.5`, and the load is still `ID`.
- **Error.** `$V cli add-page` while not browsing, `$V cli diagnose`. The report has `problem: turn browsing mode on first`. After `$V cli browse`, `$V until front` and `$V cli diagnose` it has `problem: none`. `$V cli browse` to leave.
- **Add the page.** `$V cleanup`, then launch with a site that leads to another page: `$V launch --config '{"sites":[{"url":"ORIGIN/one","js":"if (location.pathname === \"/one\") location.href = \"/three\""}]}' --expect three`. `$V cli browse`, `$V until front`, `$V cli add-page`, `$V until settings`, `$V shot settings added`. The status says `Save to add http://127.0.0.1:…/three`, and `config` in `$V state` has no new site.
- **Proof.** The states in `transcript.txt`, and the screenshot.

## Gotchas

- Browsing mode covers the screen of the user and takes the keyboard. Leave it soon.
- On the first page of a site, `add-page` suggests the site itself, so the status says `is in the list already`.
- Clicking and typing in the page are not verified: the script cannot send them.
