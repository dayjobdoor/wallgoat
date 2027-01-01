# Wallgoat

Any website, local page, image or video as the desktop wallpaper: a Tauri app without a frontend build step.

## Read

Only what the task needs:

- What it promises: [docs/requirements.md](docs/requirements.md)
- Who does what, and the threading rules: [docs/architecture.md](docs/architecture.md)
- Which libraries, and why: [docs/tech.md](docs/tech.md)
- Features and installing: [README.md](README.md)
- Use and known limits: [docs/manual.md](docs/manual.md)
- Build, check, release: [CONTRIBUTING.md](CONTRIBUTING.md)
- What is next, and what is not planned: [ROADMAP.md](ROADMAP.md)

Intent is in `docs/`, facts are in the code. Where they disagree the code wins: correct the document in the same change. Only a human adds or removes a requirement.

## Check

Run what [CONTRIBUTING.md](CONTRIBUTING.md#check) lists for the files you changed.

To see a change in the real app on macOS or Linux, use the skill [verify-wallgoat](.agents/skills/verify-wallgoat/SKILL.md). Never start `target/debug/wallgoat` yourself: depending on the last build, it talks to the Wallgoat that the user runs or to the one of a running check.

## Never

- Add a wallpaper window to `src-tauri/capabilities/`. They show untrusted sites.
- Use `eprintln!` in the running app. It panics once the terminal is closed; use `log` in `main.rs`.
- Wait for the engine on the main thread.
