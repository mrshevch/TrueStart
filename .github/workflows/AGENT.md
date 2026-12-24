# workflows: guide for coding agents

| File | Runs on | Does |
|---|---|---|
| `ci.yml` | a push to `main`, a pull request, `release.yml` | Tests of the program and the site, clippy, release build |
| `pages.yml` | a push to `main` that touches `site/` or `assets/` | Publishes the site |
| `release.yml` | a tag `v*` | Runs `ci.yml`, builds the setup and its checksum, publishes the release |

- A pushed tag publishes at once. Never push one without the user's yes. The tag must equal the version in `Cargo.toml`.
- The page of a release is that version's section of `CHANGELOG.md`, the SHA-256 of the setup and the link to all changes, from
  the changelog's last lines. Without the section or the link line `release.yml` stops before the setup is built.
- Release only what is built here: a local build carries the Windows user name in the exe.
- Actions are pinned to a commit, with the version in a comment. Update both together.
- Permissions are the smallest that work, given per job.
- `pages.yml` copies `assets/` into `site/` and deletes the guides (`AGENT.md`, `CLAUDE.md`), which are not for visitors.
