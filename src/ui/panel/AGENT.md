# panel: guide for coding agents

The panel's window, one `Panel` split by job.

| File | What it does |
|---|---|
| `mod.rs` | The window, showing and hiding, the model |
| `input.rs` | Window messages: pointer, keys, typing, timers |
| `activate.rs` | What a row does |
| `draw.rs` | Direct2D drawing; what every look needs to know about the rows (`shown`, `block`, `indent`) |
| `bbs.rs` | The whole picture in the look "BBS 90s", instead of `draw_content` |
| `lens.rs` | The rim that bends what lies behind the menu: a copy of the screen, taken once per opening |
| `notes.rs` | The page of notes: its state, keys and rows; the files belong to `crate::notes` |

- `show` is the measured path to the first frame, 50 ms at most; with the lens it takes about 24. No disk or catalog work before it is drawn.
- The order in `show` matters: cloaked, shown, in front, copied for the lens, drawn, uncloaked. Another order gives grey instead of acrylic, a
  menu without the keyboard, or a rim that shows the menu itself.
- Over a program in full screen `taskbar_caller` goes in front before the menu, or the taskbar stays away. Its styles matter: topmost or a
  tool window does not call the taskbar, without `WS_EX_NOACTIVATE` it gets a button there. `hide` destroys it before it hides the panel.
- "BBS 90s" has no glass, so it is the fast one: closed, its window stays shown but cloaked, and `show` draws and uncloaks it before it takes
  the foreground, about 1.5 ms instead of 10. So `visible`, not `IsWindowVisible`, says whether the menu is open, and `wear` hides the window
  before it takes another look. What a cloaked window owns is cloaked too: whoever opens a window of ours over the closed panel calls
  `stand_ready(false)` first, as the tray menu does, or nobody can see it.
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
- The notes may be switched off (`crate::notes::on`): `lay_out` then drops their icon and Tab does nothing.
- On the page of notes `hot` means the pointer or the keyboard; only with `notes.keys` do Enter, Space and Del mean the row. Without it the
  keys belong to the field, or a resting pointer would swallow what is typed.
- An answer for the page carries its `turn`. One of an older page must not change this one, but its text still comes back.
- The panel changes its look in `wear` only, when it opens. Until then `light::on()` and `ui::bbs::on()` may already say something else:
  what draws or lays out "BBS 90s" here asks `fonts.bbs`.
- In `bbs.rs` everything begins and ends on whole pixels in one of its colours; a test looks at each pixel. Text goes through `Ink`, or a
  letter of a Windows font moves the rest off the grid.
- Check GPU and CPU rendering after a change in `draw.rs` or `bbs.rs`.
