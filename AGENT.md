# TrueStart: guide for coding agents

The Start menu that Windows 8 took away, as a small Rust program for Windows 11, meant for other people's PCs too. The end
goal: the system Start menu is not covered but replaced, so that its processes are never loaded into memory. Start can be
blocked on request (ADR 0003). Search still runs next to TrueStart: blocking it (App Control, in a VM first) waits for the
user.

What it does and how to use it: [README.md](README.md). Working on the code: [src/AGENT.md](src/AGENT.md).

## Where to look

| Path | What it is |
|---|---|
| `docs/architecture.md` | How it works now and what must stay true. Keep it true when the code changes |
| `docs/manual-checks.md` | Checks on the real screen that no test covers |
| `docs/adr/` | Decisions that are hard to reverse, with their reasons |
| `installer/truestart.iss` | The setup for ordinary people; it only wraps `--install` and `--uninstall` |

Every folder has its own `AGENT.md` with what is easy to break there; `CLAUDE.md` beside it only loads it. A new folder gets
both.

`specs/`, `spikes/`, `tools/` and `TODOS.md` are git-ignored: the author's working notes, present only on
their PC. Published files must not link to them. Where `specs/start-menu/requirements.md` exists, its items tagged
**[user]** are the user's decisions: never relax them silently.

## How work goes here

- `main` holds the latest state and changes only through a pull request with green checks: a branch `feat/...`, `fix/...`,
  `chore/...` or `release/...`, merged as one commit. A local branch without such a name is private history: never push it.
- Every new bug gets a described manual test that shows it before it is repaired.
- GitHub is used through `gh`.
- A plan the user has approved is the permission to push the branch of that change and to merge it.
- Specs come first: a change in behaviour updates `docs/architecture.md` in the same commit. No issue tracker.
- A new dependency, or anything hard to reverse, needs the user's choice and an ADR.
- Files, comments and commits are in English; the menu's own texts are in Russian and English.
- Before you call something done: `cargo test --lib`, `cargo clippy --all-targets -- -D warnings` and
  `cargo build --release`. Say plainly what was not checked on the real screen.

## Never without the user's clear yes

- `--install` and `--uninstall`: they ask for administrator rights and replace the menu the user is working with.
- Running `TrueStart-Setup.exe` or its uninstaller (`unins000.exe`): they do the same. Compiling the setup is fine.
- `--block-system-start`, `--restore-system-start` and any script in `spikes/`: they change the whole PC.
- Stopping `truestart.exe` or `truestart-helper.exe` that you did not start yourself.
- Pushing to a remote or merging, except for a change whose plan the user has approved.
- Creating a release or pushing a version tag.

## Never

- Write the registry keys that block programs (IFEO `Debugger`, Safer): they do not stop packaged apps such as Start and
  Search (ADR 0003), and a mistake there can leave Windows without a Start menu.
- Run `tools/remove-cert.ps1`. It is for the user.
- Write under `C:\Windows`, inject code into other processes or change third-party programs.
