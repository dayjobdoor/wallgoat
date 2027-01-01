# Roadmap

Ordered by what blocks people most. No dates. What works today is in the [README](README.md#features), and where it was tested in the [manual](docs/manual.md#platforms).

## Next

- [ ] Try it on a real PC with Windows 11. A virtual machine with one display works; still open are several displays, a real graphics card, sleep and locking.
- [ ] Try several displays on macOS. So far only sway has been tested with two.
- [ ] A Homebrew tap of our own and a winget package that point at the release files. Decide first how they get along with the built-in updater, which changes the version behind their back.
- [ ] Try `mise use -g github:dayjobdoor/wallgoat` with the published files. On macOS mise drops the outer `Wallgoat.app` folder, which may break start at login and updates. Document it only if it works.
- [ ] Scoop bucket and an AUR package.
- [ ] Sign the Windows installer. SignPath Foundation is free for open source, but wants a released project with some reputation.
- [ ] Test on Hyprland, niri, COSMIC and full KDE Plasma and GNOME desktops.

## Ideas

Worth doing once someone asks for them:

- Sign and notarize the macOS app. Needs a paid Apple Developer account, so it waits until there are enough users. The official Homebrew cask needs it too.
- An apt repository. It needs a signing key and upkeep for good, and the `.deb` in each release already installs.
- A guide for AI agents that write wallpapers. A local page loads again when its files are saved, so an agent can already draw on the desktop.
- Block ads and trackers: first a list of domains for each site, later the filter lists that the user picks. Each browser engine needs its own way, and the usual lists have other licences, so they cannot be bundled.
- Zoom, opacity and mute for each site.
- More example wallpapers to start from: the weather, activity on GitHub.
- Pick the part of a page with the mouse instead of a CSS selector.
- Attach the window before it is shown, so a failed placement cannot flash over the screen. The wallpaper plugin has to allow it.
- A button in the settings to pick a file or folder.
- Lower resolution for heavy shaders.
- Native mute for Web Audio and embedded frames.
- Trust for a self-signed certificate, for each site.

## Long term

### A character to talk to

A goat that lives on the wallpaper and answers, like the assistants of old desktops, but only when asked. The answers come from [pi](https://pi.dev), an agent that the user installs and signs in to, with the model they chose there. One step at a time, and each step is useful without the next:

- [x] An example page with an animated character of our own that reacts to the time of day: [examples/goat](examples/goat/index.html). So far it only knows a few lines.
- [ ] Talk to it in browsing mode. Wallgoat starts `pi --mode rpc` when the user first speaks, and stops it when the talk is over. A page cannot start a program, so this part belongs in the app.
- [ ] Clicks that reach the page without browsing mode, so a click on the character is enough. This helps every other page too.
- [ ] Show it in front of any site, not only on its own page.

What must stay true:

- It is off until the user turns it on, and says which provider gets the words before the first ones leave the computer.
- It only talks. pi is a coding agent, so it starts without tools, extensions, MCP servers, skills, context files or a saved session, and in an empty folder.
- A page can send words and stop an answer, nothing else. The protocol of pi also has a command that runs a shell, so its messages never pass through as they are.
- Only the page that the user allowed can talk to it, not every site on the wallpaper.
- It never reads the site behind it by itself: a site could hide instructions for it there.
- It stops moving when nobody can see it, like every other page.
- Without pi, everything else works as before.

## Not planned

- **An AI inside the app.** A model would make it many times larger, and a key of ours would cost money and send words to a company the user did not choose. The [character](#a-character-to-talk-to) uses the pi of the user instead.
- **A GNOME Shell extension.** It has to patch private functions of the shell, breaks with its updates and needs a new login. XWayland works without one.
- **Plugins.** A local page can already fetch an API and draw it. A second way to do that would need its own permissions and a stable interface. Example pages for weather or prices do more with less.
- **A marketplace.** Payments, reviews of code from strangers and takedowns are a business, not a feature. A list of links to other people's wallpapers is enough.
- **Bundled shaders.** Works on Shadertoy are CC BY-NC-SA unless they say otherwise, which does not fit an MIT app. Links to them work.
- **Rendering without a browser engine.** Each system already has one; shipping our own would make the app many times larger.
