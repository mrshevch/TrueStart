# ui: guide for coding agents

| Path | What it does |
|---|---|
| `panel/` | The panel's window ([guide](panel/AGENT.md)) |
| `layout.rs` | Pure: the rows, their places, keyboard navigation |
| `menus.rs` | Native popup menus and cascades: what they hold, how they open and close |
| `menulook.rs` | The look of every popup menu |
| `menubbs.rs` | The lists in the look "BBS 90s": a part of `menulook.rs`, which asks `in_bbs()` |
| `light.rs` | Which look is chosen and which is in use; for "living light" the colour of an icon, the light and the lit edges; used by the panel and the menus |
| `aqua/` | The look "Aquarium": window, thread and drawing ([guide](aqua/AGENTS.md)) |
| `water.rs` | The one glass of "Aquarium" as the UI thread holds it: is it in use, open, close, what is lit |
| `menuaqua.rs` | The lists in "Aquarium": a part of `menulook.rs`, tells the glass what the empty menus of Windows hold |
| `bbs.rs` | The look "BBS 90s": colours, the pixel font, a picture for each glyph of the icon font, icons in dots |
| `sheet.rs` | The glass under a menu, a window of its own |
| `tray.rs` | The tray icon and its menu; `popup` counts its lines, those of the submenus too, so a new line moves the numbers in `mode` and `setting`; the switch runs on its own thread, because UAC waits |
| `icons.rs` | Icons: a cache on the UI thread, one worker that extracts; behind an extraction of over 1 s a new one goes on |
| `searchbox.rs` | Pure: the text of the search field |
| `strings.rs` | Every text, Russian and English |

- Mouse, keyboard and drawing all use the rows from `layout.rs`. Do not compute a position anywhere else.
- While a popup menu is open the panel is borrowed. `menus.rs` keeps its own model for that reason.
- A menu gets its items through `menulook::add` while a `Dressed` lives; one built with `AppendMenuW` looks like another program's.
- What is drawn into a menu must set the alpha channel. GDI text and solid brushes leave it at 0, which shows as holes.
- A list and the row it opened from are one shape. What changes one of them (place, rim, corners, highlight) changes the other as well;
  look at the joint through a magnifier, on both sides.
- In "BBS 90s" a list lets the blue of the panel's row through its line. A list inside a list has no line along its parent, whose own line
  stays: one line between the two.
- There are four looks: `water::on()`, `light::on()`, `bbs::on()`, and the plain one where all are false, also in a contrast theme. `light::chosen()` says
  "Aquarium" also where it could not be drawn and "Living light" is seen: ask `water::on()`. In the plain one every
  pixel stays as it was, so whatever is new asks for its look; look at all four.
- A new glyph of the icon font needs a picture in `bbs.rs`; a test names the one that has none.
- The panel hears of another look when it opens: `show` calls `light::refresh`. Nothing is sent to it when one is chosen.
- In "Aquarium" Windows is told that a pointer between a row and its list is on the row (`settle` in `menuaqua.rs`). Where the hand really is says
  `menulook::hand`: measure a direction with that. Who leaves a list is first reported as nowhere, or its line stays chosen (`leaves`).
- The light follows the pointer, not the selection, which waits while the pointer may be heading for an open list. The row it has left
  must be an ordinary row in the same frame, edge included, and the open list closes its rim there (`gone`).
- An icon handle belongs to `Bitmap`, which frees it. Do not keep a bare copy: the cache may drop it.
- Sizes are written for 100% and scaled. Look at 100%, 150% and 200%.
