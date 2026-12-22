# 0002. The Win key while an elevated window is in front

Status: **accepted** (2026-12-21, user's choice), after the DLL the user first chose failed its test (S4).

## Context

With an elevated window in front (Task Manager opened from Ctrl+Alt+Del) a lone Win opened the system Start.
A log of the user's own key presses showed that TrueStart's keyboard hook gets no event at all there: Windows
hides the input of elevated windows from ordinary programs. TrueStart is meant for other people's PCs too.

## Options

- **Signed uiAccess build.** Windows then shows the input. Tried: Task Scheduler refuses to start such an exe
  (error 740), so the sign-in start breaks, and other people's PCs need a purchased certificate.
- **Run TrueStart elevated.** No certificate, but the whole menu, its config and file parsing get
  administrator rights. Breaks N4.
- **A DLL in Explorer.** Open-Shell works that way. Tested on build 26100 (S4), see below.
- **A small elevated helper.** A second process, started by Task Scheduler with highest privileges, that only
  holds the keyboard hook and tells the menu to toggle. It reads one small file, `away` (ADR 0006), and takes no
  input from other programs. The menu itself stays unprivileged. No certificate and no code in Explorer.

## What S4 showed (Windows 11 26100)

- A `WH_GETMESSAGE` hook in all 53 hookable Explorer threads saw no `WM_HOTKEY` for a lone Win or Ctrl+Esc,
  while the system Start opened each time.
- The hotkey ids known from Open-Shell do not match: releasing id 1 in the thread of
  `ApplicationManager_ImmersiveShellWindow` succeeded, yet the lone Win stayed registered. Another, unidentified
  hotkey was released instead and could not be given back. It should return when Explorer restarts.
- What remains is patching Explorer's import table at its start, as Open-Shell does. That depends on the build
  and is the most fragile option.

## Decision

The elevated helper: `truestart-helper.exe --keys` (a copy of `truestart.exe`, named so that Task Manager
tells the two apart), task `TrueStart Keys` with highest privileges, installed and removed
together with the menu. It acts only when the window in front has a higher integrity level than an ordinary
program, which is exactly when the menu's own hook is blind, so no press is handled twice.

Checked on the user's PC with real keys: Ctrl+Alt+Del, Task Manager, Win opens TrueStart and not the system
Start; closing it returns to Task Manager.

**Extended on 2026-12-22 (user's choice): clicks on Start.** The mouse is hidden in the same way: with Task Manager in front an
ordinary mouse hook was called for 0 of 1071 pointer moves, with an ordinary window for 62 of 62. The helper therefore also
holds a mouse hook. It swallows a left click on a Start button, and only under the same condition; every other event passes.

## Consequences

- One more process (about 9 MB working set) that runs with administrator rights. It reads no
  config, only the file `away` (ADR 0006), and accepts no commands; its exe is in Program Files, where only
  administrators can replace it.
- If the helper stops, only this case falls back to the system Start; the scheduler restarts it within a minute.
- The signed uiAccess build is dropped, with its build script. The signing certificate is not needed any more.

## Not verified

An account without administrator rights: the task then runs without them and the helper has no effect. A real
click on Start through the helper: see the manual checks.
