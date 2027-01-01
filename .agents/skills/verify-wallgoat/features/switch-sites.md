# Switch sites

A user keeps a list of sites and changes which one is the wallpaper, by hand or at a time of day. They can also turn the wallpaper off. The choice survives a restart.

## Sub-features

- `switch-next` and `switch-previous` go through the list and around its ends.
- `switch-random` never picks the site that shows.
- `switch-time` changes to a site when its time comes.
- `switch-off` removes the wallpaper, and a second time brings it back.
- `switch-refuse` answers an unknown command with the usage.

## How to get to it (user POV)

- Run `wallgoat next`, `previous`, `random` or `toggle` in a terminal or from a keyboard shortcut.
- Choose the site, `Next site`, `Previous site`, `Random site` or `Show wallpaper` in the tray menu.
- Set `Switch to it at` or `Switch to it when the system turns` for a site in the settings.
- Set `Next site every … minutes` in the settings. `Next, previous, random and the timer use only favorites` leaves out the other sites.

## Driving it with verify.py

Preconditions: the baseline.

- **Next.** `$V cli next`, then `$V wait two`. In `$V state`, `current` is `1`.
- **Around the end.** `$V cli next`, then `$V wait one`. `current` is `0`.
- **Previous.** `$V cli previous`, then `$V wait two`.
- **Random.** `$V cli random`, then `$V wait one`: with two sites it must be the other one.
- **Off.** `$V cli toggle`, `$V until off`, `$V state`. `windows` is empty and `enabled` is `false`.
- **On.** `$V cli toggle`, then `$V wait one`.
- **Refuse.** `$V cli bogus`. Exit code 2, `stderr` says `unknown command` and shows the usage, and `$V wait one` still passes.
- **Proof.** `$V shot wallpaper switch-sites`. The picture shows the name of the page.
- **Time.** Needs a run of its own. `one` starts at midnight and `two` at `SOON`, which is 20 to 80 seconds after the app starts:

  ```console
  $V cleanup
  $V launch --config '{"sites":[{"url":"ORIGIN/one","startsAt":"00:00"},{"url":"ORIGIN/two","startsAt":"SOON"}]}'
  $V wait two --timeout 120
  ```

- **Timer and favorites.** Needs a run of its own. `two` is no favorite, so both steps pass over it:

  ```console
  $V cleanup
  $V launch --config '{"switchMinutes":1,"onlyFavorites":true,"sites":[{"url":"ORIGIN/one","favorite":true},{"url":"ORIGIN/two"},{"url":"ORIGIN/three","favorite":true}]}'
  $V cli next
  $V wait three
  $V wait one --timeout 120
  ```

  The last step takes a minute and needs no command.
- **Look.** Needs a run of its own. Give `two` the look that the system has now, `dark` here. It shows from the start:

  ```console
  $V cleanup
  $V launch --config '{"sites":[{"url":"ORIGIN/one"},{"url":"ORIGIN/two","look":"dark"}]}' --expect two
  ```

## Gotchas

- `defaults read -g AppleInterfaceStyle` prints `Dark` on a Mac that is dark, and fails on a light one. Do not change the look of the user: that `two` shows when the system turns is not verified.
- When only one site has a time, it shows from the start: its turn of yesterday still lasts. This is why `one` has a time as well.
- The recipe for the time fails right before midnight. Launch it again.
- The tray menu needs clicks, so it is not verified. That includes choosing a site and the `★` of a favorite.
