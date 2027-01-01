# Security

Wallgoat shows websites it does not trust, so a report of a hole is welcome.

## Report

Use [Report a vulnerability](https://github.com/dayjobdoor/wallgoat/security/advisories/new). It is private. Please open no public issue for a hole that is not fixed yet.

Tell the version (`wallgoat diagnose` writes it down), the system, and how to see the problem. Take the addresses of your own sites out first: they may hold a token.

Only the newest release gets fixes.

## What counts

Anything that breaks a promise under [Sites are untrusted](docs/requirements.md#sites-are-untrusted) or [Nothing behind the user's back](docs/requirements.md#nothing-behind-the-users-back). For example, a site that changes the settings or reads a local file, or an update that installs without the signature of this project.

These are known and by design:

- A local page can send the files of its own folder to the internet.
- The JavaScript you enter for a site runs in that site, and so does JavaScript from a list you import.
