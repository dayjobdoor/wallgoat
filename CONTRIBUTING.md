# Contributing

What it promises is in [docs/requirements.md](docs/requirements.md), how it works in [docs/architecture.md](docs/architecture.md), the libraries in [docs/tech.md](docs/tech.md), and what comes next in [ROADMAP.md](ROADMAP.md).

## Build

Needs Rust and the [Tauri prerequisites](https://tauri.app/start/prerequisites/). On Debian and Ubuntu, `.github/linux-deps.sh` installs everything but Rust; on another Linux, also install the development package of gtk-layer-shell. With [rustup](https://rustup.rs), `rust-toolchain.toml` brings the compiler that CI uses. Without it, `rust-version` in `src-tauri/Cargo.toml` is the oldest that works. There is no frontend build step. Node is only for the packages and the browser tests.

```console
cd src-tauri
cargo run
npx @tauri-apps/cli@2 build
```

The last command makes the packages. On Linux that also needs `rpm` and `xdg-utils`, as in `.github/linux-deps.sh rpm xdg-utils`.

While the Wallgoat you have installed runs, `cargo run` only hands its arguments to that one and ends. Otherwise it starts with the same settings file. To keep the two apart, first set the variable `TAURI_CONFIG` to `{"identifier":"dev.dayjobdoor.wallgoat.dev"}`.

## Check

In `src-tauri/`, as CI does:

```console
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

`src-tauri/src/inject.js` changes the pages, `ui/` is the settings window and `examples/` has the goat of the first start. After a change to one of them, in `tests/`:

```console
npm ci
npx playwright install webkit chromium
npm test
```

On Linux, add `--with-deps` to the second command, which also installs the libraries of the browsers.

To drive the real app on macOS or Linux, see [verify-wallgoat](.agents/skills/verify-wallgoat/SKILL.md).

Wallpaper windows show untrusted sites. Never add them to `src-tauri/capabilities/`.

## Release

Set the version in `src-tauri/Cargo.toml`, run `cargo check` to update `Cargo.lock`, and push both. Then tag that commit:

```console
tag="v$(sed -n 's/^version = "\(.*\)"/\1/p' src-tauri/Cargo.toml | head -1)"
git tag "$tag" && git push origin "$tag"
```

`release.yml` runs the tests of CI again, builds for every system and publishes once all files are there. To rehearse without publishing, run `gh workflow run release.yml`.

- **Licences.** Every package contains `THIRD-PARTY-LICENSES.txt`, which CI collects from the crates. CI fails on a licence that is not in `src-tauri/about.toml`; add one there only if the MIT licence of Wallgoat allows it.
- **Signature.** `release.yml` signs the updates with the secret `TAURI_SIGNING_PRIVATE_KEY`, which belongs to `pubkey` in `tauri.conf.json`. The key has no password. Keep a copy of it in a safe place: without it, no installed Wallgoat accepts an update any more.
- **Ways to install.** `install.sh` and the [Homebrew tap](https://github.com/dayjobdoor/homebrew-tap) always take the newest release, so they need no change. `install.yml` tries each of them.
- **winget.** It needs a request for each version, which `release.yml` sends with [Komac](https://github.com/russellbanks/Komac). For that, the environment `winget` of the repository holds the secret `WINGET_TOKEN`: a classic token with the scope `public_repo`, of the account that has the fork of `winget-pkgs`. Without the token, or before the first request is accepted, the job only warns.
- **Public repository.** The updater needs one, because it asks without an account.
