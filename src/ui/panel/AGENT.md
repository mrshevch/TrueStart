# panel: guide for coding agents

The panel's window, one `Panel` split by job.

| File | What it does |
|---|---|
| `mod.rs` | The window, showing and hiding, the model |
| `input.rs` | Window messages: pointer, keys, typing, timers |
| `activate.rs` | What a row does |
| `draw.rs` | Direct2D drawing |
| `notes.rs` | The page of notes: its state, keys and rows; the files belong to `crate::notes` |

- `show` is the measured path to the first frame, 50 ms at most. No disk or catalog work before it is drawn.
- The order in `show` matters: cloaked, shown, in front, drawn, uncloaked. Another order gives grey instead of acrylic, or a
  menu without the keyboard.
- During a drag the model holds the program at its new place and `Drag` the old one; a recent program changes from `frequent`
  to `pinned` and back (`carry`). Whatever else replaces the model or the rows calls `end_drag` first, or a stale index
  aborts the program: call `relayout`, not `lay_out`.
- A click needs press and release on one row. No cascade opens while the left button is down: its menu would take the
  release.
- After a choice call `leave`, not `hide`: it also stops the second half of a double-click.
- Dimmed text must keep a contrast of 4.5 over a white window: `WASH` and `DIM` in `draw.rs` belong together, and so does `LIT`, the
  highlight. The menus use all three.
- `Panel::open` is the row whose list is open. It is set when the list appears, not before: a slow folder is read first.
- On the page of notes `hot` means the pointer or the keyboard; only with `notes.keys` do Enter, Space and Del mean the row. Without it the
  keys belong to the field, or a resting pointer would swallow what is typed.
- An answer for the page carries its `turn`. One of an older page must not change this one, but its text still comes back.
- Check GPU and CPU rendering after a change in `draw.rs`.
