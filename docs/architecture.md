# Architecture

Who does what, and the rules that keep it working. What it has to achieve is in [requirements.md](requirements.md).

```mermaid
flowchart LR
  inputs[Tray, command line, links] -->|command| engine[Engine]
  settings[Settings window] -->|save, waits for the result| engine
  system[Wallpaper plugin, updater] -->|event as a command| engine
  engine -->|opens, places, reloads| pages[Wallpaper windows]
  engine -->|writes| file[(Settings file)]
  engine -->|changed, error| settings
  pages -->|files of a local site| server[Local pages]
```

## Duties

- **Engine.** The only owner of the wallpaper windows and the only writer of the settings file. It runs on its own thread and takes one command at a time. In between it looks at the clock, the displays, the battery and the files of local pages.
- **Settings window.** Edits a copy of the settings and sends all of it back. The engine refuses that when something else has changed the settings since, and the window asks the user. It is the only window that may call the app.
- **Wallpaper windows.** At most one for each display. They show untrusted sites, so they get no access to the app, only an injected script that applies the options of the site.
- **Local pages.** Serves the folder of a local site through a scheme of our own, because pages on `file:` cannot use `fetch` or modules. Each window may read one folder.
- **Platform.** What each system needs beyond Tauri and the wallpaper plugin. On Wayland the compositor places the window, everywhere else the plugin does.
- **Updater.** Looks for a release and installs it on request. It tells the engine how that ended.

## Rules

- The engine waits for the main thread, so the main thread must never wait for the engine. Saving therefore runs on another thread.
- Everything that happens to a window reaches the engine as a command with the label of that window. A command about a window that is gone is ignored.
- When the engine dies, the app ends. Nothing else could answer the tray, not even Quit.

## From settings to windows

The engine works out which windows the settings ask for, compares them with the ones that are open, opens what is missing and then closes what is left over. Every change takes this way: a command, a timer, a display that comes or goes.

Two windows count as the same when the site, its display, the sound and the frame rate are equal. A setting that needs no new window must stay out of this comparison, because a new window loads the page again and loses its state.

A page can hang for good inside the browser engine, which only notes that. So the engine asks each page every 20 seconds to run a script, and opens a new window after three questions without an answer. It does not ask covered pages and the one in browsing mode, and a page that never answered may still be loading.

Failures of windows back off up to about five minutes, since each try can flash over the screen. A command from the user tries again at once.

## Settings

- The sites are a list, and other settings refer to a site by its place in it: the current one, and the one that a display always shows.
- A display is known by its name.
- Values the app does not know are kept and written back.
- Mistakes that can be corrected are, on loading. An address or a time that cannot be read stays as it is and is reported, so the user can fix it.
- The file is replaced as a whole. A link to it stays a link, and its permissions stay. While the link leads nowhere, or the file cannot be read, nothing is saved and nothing is moved. A file that can be read but is broken is kept next to it as a backup, unless the file itself is a link.
- A new file can only be read by its user, because an address may hold a token.
