# 0005. How TrueStart is released to the public

Status: **accepted** (2026-12-21, user's choice).

## Context

TrueStart goes public on GitHub, for people who do not use a command line and do not all read Russian.

## Decision

- **Installer: Inno Setup.** One `TrueStart-Setup.exe` with a Russian and an English wizard, an unticked "turn off the
  system Start menu" box, and an entry in Windows Settings > Apps. It calls the program's own install and uninstall code,
  so there is one implementation of both. MSI (WiX) was the alternative: easier for company administrators, but two
  languages in one file and the extra box take much more work.
- **Languages: one program with both.** Russian on a Russian Windows, English on every other. The user can switch it in
  the menu; the choice is kept per user in `config.toml`.
- **C runtime linked statically**, so that a clean Windows needs nothing else.
- **License: MIT.**
- **The public repository starts with one clean commit.** The full history stays on the author's disk: it holds personal
  paths and an email address.
- **Specs, spikes and tools are not published.** What a contributor needs is in `docs/architecture.md` and these ADRs.

## Consequences

- Without a code signature Windows warns about an unknown publisher. SignPath signs open-source projects for free, but may
  turn down a new one; to be applied for after publication.
- Links from the public files must not point into `specs/` or `spikes/`.

## Name

The project was called OptiStart until 2026-12-21, before anything was published. The author renamed it **TrueStart** and
presents it as the Start menu that Windows 8 took away and later versions did not give back. No program looks for the old
name: it was never released.
