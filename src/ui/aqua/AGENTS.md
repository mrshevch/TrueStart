# aqua: guide for coding agents

The engine of the look "Aquarium": one click-through window over the work area shows panel, lists, words, capsule and drop. A thread of its
own draws it. Pointer and keys belong to the invisible windows beneath; their owner calls `Glass` and says what is lit.

| File | What it does |
|---|---|
| `mod.rs` | The interface `Glass`, the window, the drawing thread and what it does with each command |
| `state.rs` | What is open and lit, and how it moves from frame to frame; pure |
| `motion.rs` | Springs, the glide of the capsule, the oil, the drop that becomes a list; pure |
| `tone.rs` | Bright or dark water, chosen once per opening; how bright the live picture may get; pure |
| `view.rs` | One frame: the canvas and how it grows, the layers of glass, the copy of the screen |
| `ink.rs` | All words and signs, drawn with Direct2D into one picture |
| `gpu.rs` | Direct3D: device, pictures, shaders and what they are given |
| `live.rs` | The layers of Windows: the live picture behind the glass, our drawing above it |
| `water.hlsl`, `*.cso` | The shaders and what they are compiled to |
| `tests.rs` | Tests of all of it, drawn on the processor into a picture |

- `Glass::new` returns at once. The drawing thread makes window, device and one opening that nobody sees (`warm`); `ready` says whether it
  has. What a first real opening uses for the first time belongs into `warm`, or that opening is slow. After a failure, or when the device
  is lost, everything is made anew: there is no half of a `Pane`. The dispatcher queue alone lives as long as the thread, it cannot be made twice.
- What is late is not what is broken. `open` waits up to 1 s (`PATIENCE`) for making and drawing together; after a wait in vain 0.1 s (`HURRY`)
  until an opening was in time. After an error or a wait in vain `ready` is `AGAIN`, and nobody waits until the thread says S_OK. An opening the
  thread throws away is answered by that: its channel closes.
- The one who changes `turn` first (`claim`) decides whether an opening is shown or given up. Nothing may uncloak the window without it, or both
  looks are seen. The thread also finds openings that were given up long ago: it answers them and draws nothing.
- The canvas is kept while the menu is hidden, and a smaller menu takes it over as it is (`stretched`). Only one that has grown for a list
  is made anew at its first size.
- After a change in `water.hlsl` compile each entry (`down ground glass rims aqua last wipe word`) and check in the `.cso` too; fxc is part
  of the Windows SDK. In Git Bash:
  `MSYS2_ARG_CONV_EXCL='*' fxc.exe /nologo /O3 /Qstrip_debug /Qstrip_reflect /T ps_5_0 /E glass /Fo glass.cso water.hlsl`, and
  `/T vs_5_0 /E vs /Fo vs.cso` for the vertex shader. `Frame`, `Shape` and `Page` in `gpu.rs` have the layout of its `cbuffer`s.
- Places come in px of the screen. Inside, lengths are drawing units, 1.15 of them to a px at 100 %, from the corner of the window.
- The alpha of the working pictures is the share of the live screen that is still seen. Only the pass `last` makes window colours of it.
- While a row is dragged (`Scene::held`) the words of the panel are drawn anew for each of its places, and those under it are taken away: the
  capsule would mix them with its own.
- An error of one of the menu's own signs (`Drawn`) is let go on purpose: the row keeps its words. A test sees that all are drawn.
- `kept` holds what is at rest and is only added to. Whatever changes a layer at rest has to change its `Shape`, or it is not drawn again.
- A list shows the same while it moves and at rest: the copy of the screen without anything of ours (`dry` in `View::layer`), then the live
  picture, which Windows makes without our window. Only its first drop, the plates and the capsule bend what is drawn beneath them.
- The copy of the screen is most of what an opening costs, so before the first frame only the part behind the panel is copied (`Open::seen`).
  The room for lists follows after the answer (`complete`), and strips when the canvas grows: where we have drawn, the screen already shows
  the menu. `close` wipes the copy.
- While the canvas grows, two exist for a moment: twice the memory on the card. The old one goes after the new one is on the screen.
- At most 11 lists have a live picture, 12 plates are drawn and 24 sheets have the lamp in their rims.
- White words keep 4.5:1 and signs 3:1 through `most` in `tone.rs`, the calm colour of the liquid in `View::capsule`, and `on_water` in
  `ink.rs`. They belong together, and the reserve is small.
- The thread sleeps when `State::step` says that nothing moves: a value that never quite arrives costs a core for as long as the menu is open.
- The release build aborts on a panic: every call to Windows that can fail gives its error on. Calls that make something go through
  `attempt` or `made`, so that a test lets each of them fail once.
- No test shows a window: `fault::shown` ends every opening before it is uncloaked. The real card, the live picture and the pointer going
  through the window are seen on the screen only.
- To look at every state: `AQUA_PICTURES=<folder> cargo test --lib every_state_has_a_picture` leaves raw BGRA pictures there, the size in
  the name. Never put pictures of a real screen into the repository.
