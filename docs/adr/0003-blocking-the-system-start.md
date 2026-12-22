# 0003. Blocking the system Start menu

Status: **accepted** (2026-12-21, user's choice), after four probes on the user's PC.

## Context

The end goal is that the system Start menu is never loaded. TrueStart covers it, but `StartMenuExperienceHost` still
runs (about 90 MB private). The design preferred an IFEO `Debugger` key, with SRP as the second choice.

## Options

- **IFEO `Debugger`.** Tried on SearchHost: Windows starts packaged apps past it. An ordinary start of the same exe
  was redirected, the packaged one was not.
- **SRP.** Deprecated; reported as not enforced on Windows 11 22H2 and later. Not tried.
- **Package status `Disabled`** (`PackageManager.SetPackageStatus`). Documented by Microsoft: ends the package's
  processes and refuses new starts, for the whole PC, administrators only; `ClearPackageStatus` undoes it.
- **App Control policy.** Can deny a single exe, but Windows then checks every program that starts, and the policy file
  lives under `C:\Windows`. Kept as a candidate for Search only, to be tried in a VM.

## Decision

Start is blocked through the package status. Search is not blocked yet: its package also holds the emoji panel and
clipboard history, so it cannot be disabled as a whole.

- `--block-system-start` and `--restore-system-start` ask for administrator rights once and work on every version of
  the package `Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy`. Off by default.
- Blocking needs an installed TrueStart: without its sign-in task Win would open nothing after a restart.
- A marker file next to the installed exe remembers that the block was asked for. A Windows update installs a new
  package version without the status; "marker present, status Ok" is how `--status` recognises that. It is not kept in
  config.toml: the block is per PC, the config is per user, and a running menu would overwrite the change.
- `--uninstall` lifts the block first. If that fails and the marker is there, it stops, so that nobody is left without any
  Start menu. Without the marker TrueStart never blocked anything, and a PC whose package query fails can still uninstall.
- While Start is blocked, the power menu offers "Вернуть стандартный Пуск". (Replaced by the tray icon,
  [ADR 0006](0006-stepping-aside.md).)
- Win+S and Win+Q stay with Windows as long as Search runs.

## Checked (Windows 11 26100.4652, Atlas build)

The process stays away for 10 minutes and after a restart. Explorer tries to start it once per Win press or Explorer
start and does not retry. Win+X, Quick Settings, notifications, Alt+Tab, the taskbar and sign-in work. Clearing the
status brings Start back at the next Win press, without signing out.

## Consequences

- If TrueStart does not run, Win and the Start button open nothing. Left are Win+X, Win+R, Ctrl+Shift+Esc and
  `"%ProgramFiles%\TrueStart\truestart.exe" --restore-system-start` (the program is not on PATH; Win+R takes this line).
- Key presses made by programs (on-screen keyboard, remappers) open nothing: TrueStart ignores them by design
  (ADR 0001) and the system Start is gone.
- A Windows update can bring Start back into memory. TrueStart keeps working; the block has to be asked for again.

## Not verified

An ordinary Windows build, touch and pen on the Start button, a cumulative update or several accounts on one PC (ADR 0004).
