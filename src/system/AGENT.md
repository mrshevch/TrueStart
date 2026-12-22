# system: guide for coding agents

What TrueStart does to Windows. The most dangerous folder: most of it cannot be tried without changing the PC.

| File | What it does |
|---|---|
| `actions.rs` | Starting programs, folders and settings; power; the Recycle Bin |
| `running.rs` | Finds a program's open window |
| `install.rs`, `autostart-task.xml` | `--install`, `--uninstall`, the sign-in tasks |
| `shellverb.rs` | "Pin to TrueStart" in Explorer |
| `away.rs` | Whether TrueStart has stepped aside or exited, for this sign-in ([ADR 0006](../../docs/adr/0006-stepping-aside.md)) |
| `stage2.rs` | Blocking the system Start ([ADR 0003](../../docs/adr/0003-blocking-the-system-start.md)) |

- Never call install, uninstall, `block`, `restore` or a power action from a test, and never run them without the user's yes.
- A saved "away" is void after an install or a new block. Keep it so, or Win opens nothing.
- Uninstalling lifts the block first. Nobody may be left without a Start menu.
- Programs start through Explorer. Such a call can last until the user closes an error box, so it goes through
  `Panel::explorer`, never on the UI thread.
- Install and the Explorer entries are for every user of the PC ([ADR 0004](../../docs/adr/0004-install-for-all-users.md)).
- What install adds, uninstall removes, also after a half-finished install.
