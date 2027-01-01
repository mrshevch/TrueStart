# input: guide for coding agents

Keys and mouse of the whole desktop.

| File | What it does |
|---|---|
| `winkey.rs` | Pure state machine: pass, swallow or mask a key; toggle or close the menu |
| `hooks.rs` | The low-level hooks, touch on Start, putting the menu in front of Search |

- A hook callback reads cached state and posts messages, nothing else. Windows silently removes a slow hook, and then the
  whole keyboard has lagged first.
- Only a lone Win press and Ctrl+Esc are ours. Every other shortcut must pass; add a test in `winkey.rs` for each change.
- A swallowed press needs its release swallowed too, and the other way round, or a key or button stays stuck.
- A key-up can be hidden from us (an administrator window in front). `release_hidden` asks Windows before each real press; do not
  replace it with `reset`, which forgets a held Win and a swallowed key.
- `set_way` keeps a press between a row and its open list from the window beneath, which would come in front and close the menu.
- `shield` keeps a press where a list of "Aquarium" runs back from the window beneath, for 0.25 s and for every button, its release too.
- The helper runs the same hooks and acts only while an administrator window is in front, where the menu's own are blind. The
  click decision is `on_left`, pure and tested.
- While the system Start is in use (`away`) everything passes; the helper reads that from a property of the menu's window.
- Injected input is ignored, our own included. So no script can test this folder: use
  [manual-checks.md](../../docs/manual-checks.md).
- The `stage2` branch of `winkey.rs` waits for the blocking of Search. Do not delete it and do not wire it up.
