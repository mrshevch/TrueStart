# catalog: guide for coding agents

The program list, and the files of the pinned folders.

| File | What it does |
|---|---|
| `scan.rs` | All reading: Start Menu shortcuts, packaged apps, watchers, launch history of Windows |
| `mod.rs` | Pure: merges what was read into one tree without duplicates |
| `folders.rs` | Pure: sorts and caps the contents of a pinned folder |
| `recent.rs` | "Recent files": the search on a worker, the last result |
| `defaults.rs` | The default browser and text editor |

- `identity` makes the id that pins, usage counts and duplicates rely on, and it is saved in the user's config. Changing it
  loses their pins.
- `App::exe` is empty for a shortcut with arguments: many share cmd.exe, so the file alone does not name the program.
- One unreadable item is skipped; it never ends the scan.
- Scans run on workers only. Each worker starts through `win::com_thread`.
- `recent.rs` reads nothing that may lie on the network: a dead share would hold up all files. Ask `reaches_network` first.
- `recent.rs` leaves out the folder of the notes while they are switched on.
- New logic goes into the pure files, where a test can reach it.
