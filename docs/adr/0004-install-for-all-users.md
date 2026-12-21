# 0004. TrueStart is installed for every user of the PC

Status: **accepted** (2026-12-21, user's choice).

## Context

`--install` set TrueStart up for one account, while `--block-system-start` works for the whole PC (ADR 0003). On a
shared PC everybody else would have been left with no Start menu at all.

## Options

- **Warn before blocking.** Small, but the other people still lose their menu.
- **One pair of tasks per account.** Accounts created later get nothing.
- **One pair of tasks for the group Users.** Task Scheduler starts it for whoever signs in, later accounts included.

## Decision

- Both tasks run for the group Users (`S-1-5-32-545`), at the sign-in of any user, each in that user's session and with
  that user's rights. The menu stays unprivileged; the helper gets the highest rights the user has.
- `MultipleInstancesPolicy` is `Parallel`. Whether `IgnoreNew` counts instances per user or per PC is not documented, and
  per PC would leave the second signed-in user without a menu. The program already allows one copy per session.
  Windows' own task `Microsoft-Windows-DiskDiagnosticResolver` uses the same group, trigger and policy.
- The Explorer verbs are written to `HKLM\Software\Classes` by the elevated half. The old ones in HKCU are removed.
- Pins, usage counts and options stay per user, in each user's `%APPDATA%`.
- A file that is still running (another signed-in user has it open) is renamed out of the way and deleted at the next
  start of Windows under that new name. So an update does not depend on other sessions, and a delayed deletion never hits
  a newer install.

## Consequences

- With `Parallel` the minute trigger, which brings a crashed menu back, really starts a copy each minute; it sees the
  running one and exits. That costs about 22 ms of CPU time per copy (measured 2026-12-21).
- Users signed in during an update keep the old copy until they sign in again.
- `--uninstall` removes TrueStart for everybody. Each user's settings stay.
- A user without administrator rights has no working helper: with an administrator window in front, Win does not reach
  TrueStart, and with the system Start blocked it opens nothing.

## Not verified

A second account: signing in, switching users, and whether the minute trigger reaches every session.
