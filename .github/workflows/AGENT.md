# workflows: guide for coding agents

| File | Runs on | Does |
|---|---|---|
| `ci.yml` | a push to `main`, a pull request, `release.yml` | Tests, clippy, release build |
| `pages.yml` | a push to `main` that touches `site/` or `assets/` | Publishes the site |
| `release.yml` | a tag `v*` | Runs `ci.yml`, builds the setup and its checksum, publishes the release |

- A pushed tag publishes at once. Never push one without the user's yes. The tag must equal the version in `Cargo.toml`.
- Release only what is built here: a local build carries the Windows user name in the exe.
- Actions are pinned to a commit, with the version in a comment. Update both together.
- Permissions are the smallest that work, given per job.
- `pages.yml` copies `assets/` into `site/` and deletes the guides (`AGENT.md`, `CLAUDE.md`), which are not for visitors.
