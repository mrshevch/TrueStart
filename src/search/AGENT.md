# search: guide for coding agents

| File | What it does |
|---|---|
| `mod.rs` | The index and the ranking, pure code |
| `settings_pages.rs` | The table of Windows settings pages, kept by hand |

- Names and queries both go through `fold`. Whatever one side gets, the other must get too.
- The order of the ranks is the order of `Tier`. The other keyboard layout ranks after the same rank as typed.
- It runs on every keystroke on the UI thread: no disk, no COM.
- A new settings page needs its `ms-settings:` address, both names and the words people look for. Open the address once: a
  wrong one shows the start page of Settings without an error.
