# adr: guide for coding agents

One file per decision that is hard to reverse: `NNNN-title.md` with a status, context, decision and consequences.

- Write one for a new dependency, a change of the config format, a security choice or a new way to act on Windows. The
  user chooses first; the ADR records the choice.
- Keep it short, and say what the alternatives were and why they lost.
- Do not rewrite an accepted decision. A new ADR replaces it, and the old one's status names the new one.
- Take the next number, and link the ADR from [architecture.md](../architecture.md).
