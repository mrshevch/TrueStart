# src: guide for coding agents

TrueStart, a Start menu replacement for Windows 11: Rust, Win32, Direct2D. What every file does and which have
tests: [architecture.md](../docs/architecture.md). This file holds what is easy to break without knowing it.

## Where things are

| Path | What lives there |
|---|---|
| `main.rs`, `cli.rs`, `ipc.rs` | Arguments; passing `--show`, `--pin`, `--unpin` to the running menu |
| `app.rs`, `messages.rs` | Start-up, the window procedure, shared state; the private `WM_APP_*` messages |
| `win.rs` | Shared Win32 helpers: wide strings, known folders, the message box, posting a value to a window |
| `config/` | `config.toml`: load, atomic save, pins, usage ranking |
| `catalog/` | The program list: reading it (`scan.rs`) and building the tree (`mod.rs`); recent files (`recent.rs`) |
| `notes.rs` | The files of the notes and lists, on a worker of its own |
| `search/` | Search index, matching, the table of Windows settings pages |
| `input/` | Keyboard and mouse hooks (`hooks.rs`) around a pure state machine (`winkey.rs`) |
| `taskbar/` | Where the Start buttons are, where the menu opens |
| `system/` | Launching, power, install and uninstall, Explorer verbs, blocking the system Start, stepping aside for it |
| `ui/` | The panel (`panel/`), its geometry (`layout.rs`), popup menus, the tray icon, icons, texts |

`system/stage2.rs` blocks the system Start through its package status (ADR 0003). Never call its `block` or `restore` from
a test: they change the PC. The `stage2` branch of `winkey.rs` is not used yet. It belongs to blocking Search, which is
postponed, not dropped: do not delete it and do not wire it up.

## One program, two processes

`truestart.exe` is the menu and runs with the user's rights. `truestart-helper.exe` is a copy of it, started with
`--keys` and administrator rights; it only watches the Win key and clicks on Start, because Windows hides
keys and mouse from ordinary programs while an administrator window is in front. Keep the helper this small, and never elevate the menu.

## Rules

**Panel and state**
- `PANEL` stays borrowed while a popup menu is open. A message that needs the panel then goes into `DEFERRED`. Never
  post it to yourself again: that loops at 100% CPU.
- Never hold a `STATE` borrow across a menu or a message box.
- The release build aborts on panic, so an index out of range closes the menu. Rebuild `rows` whenever the model or the
  results change.
- Rows must not move under a resting pointer: a background change sets `MODEL_DIRTY` and waits until the panel hides; what
  the user changed sets `MODEL_NOW`.

**Threads**
- Nothing slow on the UI thread: no scans, icon extraction or network paths. A dead network share answers after 20 s.
  Known exceptions: opening a folder cascade lists that folder, and a pin sent by Explorer reads the shortcuts once.
- `Panel::show` is the measured path to the first frame: no disk or catalog work before it is drawn.
- Hook callbacks only read cached state and post messages. Windows silently removes a slow hook.
- Workers send results as a `Box` pointer in `lParam`, through `win::post_box`. The receiver frees it exactly once; if
  posting fails, the value comes back to the sender, who must release what `Drop` does not (an `HBITMAP`).
- Every thread that uses COM initialises it itself: `win::com_thread` does.

**Windows specifics**
- What the user opens from the menu starts through Explorer (`actions::start`, `open_path`, `open_uri`), not with
  `Command` or `ShellExecuteExW`. "Run as administrator" is the one exception. Call them through `Panel::explorer`: over a
  broken shortcut the call lasts until the user closes Explorer's box.
- Drop the `PANEL` target before the process exits; otherwise Direct2D crashes.
- No UI Automation property-changed handler: in `windows` 0.101 it corrupts the heap (see `taskbar/mod.rs`).
- Timer ids 1–8 share the panel window: 1 in `taskbar/mod.rs`, 3 and 4 in `ui/menus.rs`, 2 and 5 to 8 in
  `ui/panel/mod.rs`. Take a new number.
- `notes.rs` changes files that belong to the user. Nothing but the line in question may change, a new file never replaces another, and
  what failed goes back into its field. Read the file again before each change ([ADR 0007](../docs/adr/0007-notes-are-plain-files.md)).
- `FOF_NOCONFIRMATION` deletes without a question where there is no Recycle Bin. Leave it out.
- `WM_COPYDATA` is untrusted: any program can send it. `ipc::decode` lets through only absolute paths with a drive letter.

**Texts and errors**
- UI text is Russian and English and lives in `ui/strings.rs`, both side by side in one `Text`; code, comments and docs are
  in English. A test must not call `strings::set`: the language is one for the process, and tests run in parallel (they see English).
- The program has no console, so `eprintln!` is invisible. What the user must know goes through `win::message`, on its
  own thread if the panel is involved.
- A known limit is marked with a `shortcut:` comment that says when to lift it. It is a decision, not a bug.

## Checking a change

```powershell
cargo test --lib
cargo clippy --all-targets -- -D warnings
```

- What the tests cannot see is in [manual-checks.md](../docs/manual-checks.md).
- The menu ignores injected key presses, so a script cannot test the Win key.
- One menu runs per session: a second `truestart.exe` exits at once and must stay silent (the scheduler starts one each
  minute), so a new build is not what you see while the installed one runs.
- What needs the user's yes, and what is never done: [AGENT.md](../AGENT.md) in the repository root.
