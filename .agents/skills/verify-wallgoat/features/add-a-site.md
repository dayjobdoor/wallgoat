# Add a site

A user adds a website or a local page, and it becomes the wallpaper at once. A local page loads again when one of its files changes. A link on a website can only suggest a site: nothing is added until the user saves.

## Sub-features

- `add-web` adds a website and shows it.
- `add-folder` adds a folder with an `index.html`, by a relative path.
- `add-image` shows an image that fills the display.
- `add-live` loads a local page again after a file was saved.
- `add-link` opens the settings with a suggestion and adds nothing. A site that is in the list already is only pointed at.
- `add-refuse` refuses an address that cannot be shown.

## How to get to it (user POV)

- Run `wallgoat add <url or path>` in a terminal.
- Choose `Add site` in the settings, then `Save`.
- Click a `wallgoat://add?url=…` link in a browser.

## Driving it with verify.py

Preconditions: the baseline. `RUN=$(jq -r .dir src-tauri/target/verify/current.json)` and `PORT=$(jq -r .port src-tauri/target/verify/current.json)`. The run has a page `local` in `$RUN/local-page`.

- **Website.** `$V cli add http://127.0.0.1:$PORT/three`, then `$V wait three`. `$V state` lists it last in `sites`.
- **Folder.** `(ROOT=$PWD; cd "$RUN" && "$ROOT/$V" cli add ./local-page)`, then `$V wait local`. `sites` ends with a `file://` address.
- **Live files.** `perl -pi -e 's/page=local/page=edited/' "$RUN/local-page/index.html"`, then `$V wait edited`, without any other command.
- **Link.** `$V cli 'wallgoat://add?url=https%3A%2F%2Fexample.org'`, `$V until settings`, `$V shot settings add-link`. The picture shows a site with `https://example.org` and `Save to add https://example.org`. In `$V state`, `sites` does not have it.
- **Link to a site in the list.** `$V cli "wallgoat://add?url=http%3A%2F%2F127.0.0.1%3A$PORT%2Fthree"`, `$V shot settings add-listed`. The status says `is in the list already`, and there is no second card.
- **Refuse.** `$V cli add ftp://example.org`. Exit code 2, `stderr` says `unsupported URL scheme "ftp"`, and `sites` is unchanged. `$V cli 'wallgoat://add?url=file%3A%2F%2F%2Ftmp'` ends the same way with `this link names no website to add`.
- **Refuse a missing file.** `$V cli add "$RUN/nope"`, `$V cli diagnose`. The report has `problem: cannot open …/nope`, and `sites` is unchanged.
- **Image.** `$V cli add "$PWD/docs/screenshot.jpg"`, `$V shot wallpaper add-image`. The picture shows the image without a border.
- **Proof.** The pictures, and `sites` in `$V state`.

## Gotchas

- The exit code is 0 for a file that is missing: only the app that runs looks for it.
- `wait` does not see an image, which reports to nobody. Use `shot`.
- `add` does not look for duplicates; only a suggestion does.
- `./` is needed for a relative path. A plain `local-page` is taken for a website.
- `cli` runs in the current folder, which is what the relative path starts from.
- `Save` in the settings needs a click, so taking the suggestion is not verified.
- The way from a browser to the app needs an installed `.app`, so it is not verified.
