# 0006. Stepping aside for the system Start, and exit

Status: **accepted** (2026-12-22, user's choice).

## Context

TrueStart starts at sign-in, and a trigger every minute brings it back, so it could only be uninstalled, not left. The user
asked for a tray icon with two items: switch to the system Start for a while and back, and exit.

## Options

- **How long "Exit" lasts.** Until the next sign-in, or until somebody starts the program by hand. The second is easy to
  lose for good.
- **A blocked system Start (ADR 0003).** A UAC prompt for each switch and each return, or the elevated helper without
  prompts. The helper would then take commands, and any program could switch the block, against ADR 0002.
- **Telling the scheduler to stay away.** Disabling its tasks needs administrator rights and concerns every user of the PC.
  So the program itself has to know that it is not wanted.

## Decision

- Both last until the next sign-in. A lifted block is not put back at that point, and nothing asks.
- `%APPDATA%\TrueStart\away` holds the mode with a stamp: the time of the sign-in and the last change of the program's
  folder. Another stamp makes it void. An install or a new block changes the folder, and TrueStart has to run after either.
- The scheduled task starts the menu with `--auto`, which ends at once after an exit. A start by hand clears the exit.
- While switched, the menu keeps running with its icon. Its hooks let everything pass, and a property of its window tells
  the helper to do the same.
- The helper ends when the menu's process ends, for whatever reason. After a crash the scheduler brings back both.
- TrueStart lets go only after the block is lifted, and is back before Start is blocked. The return does not block while
  somebody else is signed in: that person may be using the system Start.

## Consequences

- Where Start is blocked, a switch and a return cost one UAC prompt each.
- After an exit and a new sign-in Start is in memory again until it is blocked by command.
- After an exit the scheduler still starts two short processes a minute.
- `--block-system-start` still blocks for everybody. A person who has switched in another session is then without a Start
  menu until they choose "Return to TrueStart".

## Not verified

Two people signed in at once.
