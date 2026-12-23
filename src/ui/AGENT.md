# ui: guide for coding agents

| Path | What it does |
|---|---|
| `panel/` | The panel's window ([guide](panel/AGENT.md)) |
| `layout.rs` | Pure: the rows, their places, keyboard navigation |
| `menus.rs` | Native popup menus and cascades: what they hold, how they open and close |
| `menulook.rs` | The look of every popup menu |
| `sheet.rs` | The glass under a menu, a window of its own |
| `tray.rs` | The tray icon and its menu; the switch runs on its own thread, because UAC waits |
| `icons.rs` | Icons: a cache on the UI thread, one worker that extracts; behind an extraction of over 1 s a new one goes on |
| `searchbox.rs` | Pure: the text of the search field |
| `strings.rs` | Every text, Russian and English |

- Mouse, keyboard and drawing all use the rows from `layout.rs`. Do not compute a position anywhere else.
- While a popup menu is open the panel is borrowed. `menus.rs` keeps its own model for that reason.
- A menu gets its items through `menulook::add` while a `Dressed` lives; one built with `AppendMenuW` looks like another program's.
- What is drawn into a menu must set the alpha channel. GDI text and solid brushes leave it at 0, which shows as holes.
- A list and the row it opened from are one shape. What changes one of them (place, rim, corners, highlight) changes the other as well;
  look at the joint through a magnifier, on both sides.
- An icon handle belongs to `Bitmap`, which frees it. Do not keep a bare copy: the cache may drop it.
- Sizes are written for 100% and scaled. Look at 100%, 150% and 200%.
