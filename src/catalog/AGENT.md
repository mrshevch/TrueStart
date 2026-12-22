# catalog: guide for coding agents

The program list.

| File | What it does |
|---|---|
| `scan.rs` | All reading: Start Menu shortcuts, packaged apps, watchers, launch history of Windows |
| `mod.rs` | Pure: merges what was read into one tree without duplicates |
| `folders.rs` | Pure: sorts and caps the contents of a pinned folder |
| `defaults.rs` | The default browser and text editor |

- `identity` makes the id that pins, usage counts and duplicates rely on, and it is saved in the user's config. Changing it
  loses their pins.
- One unreadable item is skipped; it never ends the scan.
- Scans run on workers only. Each worker starts through `win::com_thread`.
- New logic goes into the pure files, where a test can reach it.
