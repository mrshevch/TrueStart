# 0001. How TrueStart catches the Start button

Status: **accepted** (2026-12-21): B. D is allowed by the user but not needed for the goal.

## Context

The mouse hook compares each click with a cached Start rect read through UI Automation. The cache went
stale after the taskbar alignment changed, and the system menu opened. Commit 4c9add9 re-reads it when the
cursor enters a taskbar. TrueStart is meant for other people's PCs too, so detection must not depend on
a cache being fresh.

Constraint: the low-level mouse hook may not block (the whole system's mouse waits for it).
End goal (G4): the system Start is never loaded, and TrueStart is used instead of it. The earlier ban on
DLL injection was ours, not the user's, and is withdrawn.

Finding (Windows 11 26100, read-only check): `Shell_TrayWnd` has a hidden child window of class `Start`.
Explorer keeps its rect on the XAML button: it differed from the UIA rect by 1 px and followed a 44 px move
in both directions. `GetWindowRect` on it is a plain call that does not wait for Explorer.

## Options

(A is the state before this decision.)

| | Exact at the click | Touch / pen | Risk |
|---|---|---|---|
| A. UIA cache (now) | only if fresh | probably not | stale rect: the system menu opens |
| B. Rect of Explorer's `Start` window, read in the hook at the click; UIA when it is missing | yes | probably not | undocumented window; may vanish in a later Windows, then A takes over |
| C. A or B, plus: when the system Start opens anyway, close it and show ours | n/a | yes | a short flash of the system menu |
| D. DLL inside explorer.exe | yes | yes | see below |

D in detail:
- A crash in our DLL takes the taskbar and desktop down with it.
- It would rely on private Explorer internals, which change between Windows builds.
- Similar tools were flagged by Defender and blocked Windows 11 24H2 upgrades for a time.
- Needs a separate DLL (x64, another for ARM64), code signing in practice, and a safe unload path.
- Does not free the system menu's memory: that is stage 2's job either way.

## Decision

B. Checked on screen with a wrong cached rect: a click on the centred button opened TrueStart.
C is dropped: once stage 2 blocks the system hosts, there is no system menu left to close.
D stays open for what B cannot do (touch and pen), if stage 2 shows it is needed.

## Consequences

Before stage 2, a missed click opens the system menu. After it, a missed click opens nothing, so touch and
pen must be checked before stage 2 is enabled.

## Not verified

The `Start` window on secondary taskbars and on other Windows builds; touch and pen input; how visible
the flash in C is; where exactly a DLL could intercept the click in the current taskbar.
