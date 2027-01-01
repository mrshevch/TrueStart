# panel: guide for coding agents

The panel's window, one `Panel` split by job.

| File | What it does |
|---|---|
| `mod.rs` | The window, showing and hiding, the model |
| `input.rs` | Window messages: pointer, keys, typing, timers |
| `activate.rs` | What a row does |
| `draw.rs` | Direct2D drawing; what every look needs to know about the rows (`shown`, `block`, `indent`) |
| `bbs.rs` | The whole picture in the look "BBS 90s", instead of `draw_content` |
| `scene.rs` | The panel in the look "Aquarium": what it tells the glass; the window itself stays empty |
| `lens.rs` | The rim that bends what lies behind the menu: a copy of the screen, taken once per opening |

- `show` is the measured path to the first frame, 50 ms at most; with the lens it takes about 24. No disk or catalog work before it is drawn.
- The order in `show` matters: cloaked, shown, in front, copied for the lens, drawn, uncloaked. Another order gives grey instead of acrylic, a
  menu without the keyboard, or a rim that shows the menu itself.
- Over a program in full screen `taskbar_caller` goes in front before the menu, or the taskbar stays away. Its styles matter: topmost or a
  tool window does not call the taskbar, without `WS_EX_NOACTIVATE` it gets a button there. `hide` destroys it before it hides the panel.
- "BBS 90s" has no glass, so it is the fast one: closed, its window stays shown but cloaked, and `show` draws and uncloaks it before it takes
  the foreground, about 1.5 ms instead of 10. So `visible`, not `IsWindowVisible`, says whether the menu is open, and `wear` hides the window
  before it takes another look. What a cloaked window owns is cloaked too: whoever opens a window of ours over the closed panel calls
  `stand_ready(false)` first, as the tray menu does, or nobody can see it.
- "Aquarium" (`Panel::wet`) stands ready like "BBS 90s". `dive` takes the keyboard while the glass is drawn; if it cannot be drawn, `show` dresses the panel as
  "Living light" for this opening. That can take 1 s: until the glass is seen the window stays cloaked, so that the pointer goes through; if the
  user has gone to another window meanwhile and the glass has failed, nothing comes up; a button pressed before the first picture (`born`) counts
  for nothing; and Win presses that piled up count together with the clicks between them (`wanted_after` in `app.rs`). What changes the picture calls `flow` as well.
- During a drag the model holds the program at its new place and `Drag` the old one; a recent program changes from `frequent`
  to `pinned` and back (`carry`). Whatever else replaces the model or the rows calls `end_drag` first, or a stale index
  aborts the program: call `relayout`, not `lay_out`.
- A new row for a program in the right column also goes into `PanelModel::on_right`, or the program stands under "Recent" as well.
- A click needs press and release on one row. No cascade opens while the left button is down: its menu would take the
  release.
- After a choice call `leave`, not `hide`: it also stops the second half of a double-click.
- Dimmed text must keep a contrast of 4.5 over a white window: `WASH` and `DIM` in `draw.rs` belong together, and so does `LIT`, the
  highlight. The menus use all three.
- `Panel::open` is the row whose list is open. It is set when the list appears, not before: a slow folder is read first.
- While a list is open `hot` stays at its row, or the next list would not open; `ahead` says where the pointer really is, and the light goes
  by that. On a movement set `hot` first and paint then, or the light jumps back for one frame.
- The panel changes its look in `wear` only, when it opens. Until then `light::on()` and `ui::bbs::on()` may already say something else:
  what draws or lays out "BBS 90s" here asks `fonts.bbs`.
- In `bbs.rs` everything begins and ends on whole pixels in one of its colours; a test looks at each pixel. Text goes through `Ink`, or a
  letter of a Windows font moves the rest off the grid.
- Check GPU and CPU rendering after a change in `draw.rs` or `bbs.rs`.
