# ui: guide for coding agents

| Path | What it does |
|---|---|
| `panel/` | The panel's window ([guide](panel/AGENT.md)) |
| `layout.rs` | Pure: the rows, their places, keyboard navigation |
| `menus.rs` | Native popup menus and cascades |
| `tray.rs` | The tray icon and its menu; the switch runs on its own thread, because UAC waits |
| `icons.rs` | Icons: a cache on the UI thread, one worker that extracts; behind an extraction of over 1 s a new one goes on |
| `searchbox.rs` | Pure: the text of the search field |
| `strings.rs` | Every text, Russian and English |

- Mouse, keyboard and drawing all use the rows from `layout.rs`. Do not compute a position anywhere else.
- While a popup menu is open the panel is borrowed. `menus.rs` keeps its own model for that reason.
- An icon handle belongs to `Bitmap`, which frees it. Do not keep a bare copy: the cache may drop it.
- Sizes are written for 100% and scaled. Look at 100%, 150% and 200%.
