# Wallgoat verification map

What users can do with Wallgoat and how to prove that it works. Read this first, then the file of the feature.

## Baseline preconditions

- `V=.agents/skills/verify-wallgoat/scripts/verify.py`, at the root of the repository.
- `$V launch` printed `ready`, and `$V doctor` exits with 0.
- The sites are `one` (green) and `two` (purple), and `one` shows.

## Driving conventions

- Each recipe starts from the baseline unless its preconditions say otherwise. When in doubt, `$V cleanup` and `$V launch`.
- `$V check` drives most of these recipes by itself. Drive them by hand for a picture, or where your change is.
- The commands are literal. `ID` is the load that the last `wait` printed.
- Follow each `cli` with `wait` or `until`; the app acts after the command has returned.

## Proof and skip reporting

- Name the feature ID and the entry point with each proof.
- A path you could not reach is "not verified", with the reason. Another entry point does not stand in for it.
- When a step fails, keep the evidence and report it. Do not change the recipe to make it pass.

## Feature entry contract

Each file has a title, one paragraph on what the user sees, and four sections: `Sub-features`, `How to get to it (user POV)`, `Driving it with verify.py`, `Gotchas`. No implementation details.

## Features

- [Switch sites](switch-sites.md): next, previous, random, by a timer, the time of day or the look of the system, only between favorites, and the wallpaper off and on.
- [Add a site](add-a-site.md): a website, an image, a local folder that follows its files, and a link that only suggests.
- [Reload](reload.md): by hand, and while the site is offline.
- [Browsing mode](browsing-mode.md): bring the site to the front and back, and add the page that shows.
- [Settings](settings.md): open the window, what saved options do, the texts in Japanese, and the report for a problem. Its buttons are out of reach.

Not mapped yet: videos, Shadertoy, one part of a page, stopped animations, custom CSS and JavaScript, export and import, several displays and a site of their own, off while on battery, start at login.
