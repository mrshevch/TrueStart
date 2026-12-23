# docs: guide for coding agents

| File | What it is |
|---|---|
| `architecture.md` | How it works now and what must stay true |
| `manual-checks.md` | Checks on the real screen that no test covers |
| `KNOWN_ISSUES.md` | Known faults that are not repaired, and what was tried |
| `adr/` | Decisions that are hard to reverse |

- A change in behaviour updates `architecture.md` in the same commit. It describes today, not history.
- A new check goes into the section it belongs to, with what to do and what to expect. Table rows keep their numbers
  (P17, then P17a), because notes refer to them.
- What a user notices also goes into [CHANGELOG.md](../CHANGELOG.md).
- Never link to `specs/`, `spikes/` or `tools/`: they are not published.
