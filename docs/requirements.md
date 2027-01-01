# Requirements

What Wallgoat promises, and how to see that it keeps the promise. The features are in the [README](../README.md#features), and how it works is in [architecture.md](architecture.md).

## A wallpaper, not a window

- A site shows behind the other windows. If placing it there fails, its window closes: it would cover the screen.
- A switch leaves the old page up until the window of the new one is open.
- A site that cannot be shown does not hold up the next one. The tray menu says what is wrong, and Wallgoat tries again by itself.
- A page that has loaded stays while its server does not answer, and loads again once it does.

## Light

- It uses the browser engine of the system and ships none, except in the AppImage.
- A page that other windows cover completely stops drawing, where the system can tell.

## The settings belong to the user

- No version, crash or typing mistake costs the list of sites. A broken file is put aside before anything is saved, and nothing is saved if that fails. A file that cannot be read right now stays where it is, and nothing is saved until the next start.
- Going back to an older version keeps what the newer one saved.
- Unsaved edits in the settings window are never dropped because something else changed the settings, and saving them never replaces that change without asking.

## Sites are untrusted

- A site cannot read or change the settings, reach the commands of the app, or read local files.
- A local page reads only its own folder, also through links on the disk.
- A link can suggest a site. Only the user can add it, by saving.

## Nothing behind the user's back

- An update installs only when the user asks for it, and only with the signature of this project.
- The report for a problem has no list of the sites and does not name other apps. It can name a site or a file in the last problem, and says so in its first line.

## Out of scope

See [Not planned](../ROADMAP.md#not-planned). The exceptions to the promises above are the [known limits](manual.md#known-limits).
