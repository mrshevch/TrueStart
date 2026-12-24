# site: guide for coding agents

The public page in the style of Windows 11: `index.html` in English, `ru/index.html` in Russian, no build.

| File | What it is |
|---|---|
| `style.css` | The whole look. One dark look only, whatever the system is set to |
| `nav.js` | Marks the section on the screen in the taskbar and loads the pictures below on scrolling, starts and stops the ocean, and pops the bubbles. Without it the page still works |
| `menu.js`, `menu.css` | The working copy of the menu on the first screen. It starts nothing, and says nothing about it: a click only closes the open lists |
| `menu.svg` | Drawings of the copy. Our own: Microsoft's icons may not be used on a site |
| `icons.svg` | The icons of the page, used as `icons.svg#name`. The copy takes a few of them |
| `wallpaper.svg` | The still ocean behind the glass, 1920 x 1000 |
| `fish.svg` | What moves in front of it: bubbles, the big fish and the school on one sheet. `style.css` cuts out three layers |

- Change both languages together, and keep the facts the same as in the READMEs.
- The texts tell one story: after Windows 7 Start was built like a phone's screen, TrueStart is a menu made for a PC. Short, about what
  people get; figures only that they feel. What speaks against us (no signature, memory that is not freed by itself) stays on the page.
- `assets/` is copied in only when the site is published. Opened from the disk, the page shows no pictures.
- Sizes are in `rem`, not `px` (lines of 1 or 2 px excepted): on 1080p, 2K and 4K the font size of `html` grows with the window and
  everything with it. A size in `px` would stay small there.
- The first screen loads no picture and stays within 95,000 bytes in all (`cargo test --test site`).
- The ocean moves whatever the animation setting of Windows says. That was decided on purpose, so the button beside the fish of the
  taskbar must be there wherever something moves, and nowhere else: both stand in one `@media` block, behind `.alive` of `nav.js`.
- Only `transform` is animated, and the three layers step on the same 30 ticks a second. A tempo that does not fit draws more frames
  and costs half as much again on the graphics card.
- A popped bubble is a hole in the mask of its layer, so the drawing itself stays as it is; only the small ones that fly are elements.
  `nav.js` repeats the places of the bubbles in `fish.svg`, and the test compares them. A press counts, not a click: they move.
- What waits to come back (`id: "wait"`) stops with the ocean. A rising bubble is back when its lap ends.
- No fish, bubble or pale disc may lie behind a line of text or be cut by the window. The rules above the `@media` block move or hide
  the layers for that: after a change in the first screen look at many window sizes (SITE-13).
- A change in the look, the sizes, the delays or the rules of `src/ui` is repeated by hand in `menu.js` and `menu.css`; the test
  compares only the texts. Sizes there are px of the program times `--u`, and lists are put on whole pixels of the screen.
- The lists stand beside the panel in the page, not in it: glass inside glass would not blur what is behind both.
- One thing differs from the program: a click on a folder also opens its list, because there is no File Explorer to open.
- The picture of the menu stands in for the copy without scripts. `nav.js` must leave its `<noscript>` alone, or both are shown.
- The pictures below stand in `<noscript>`, and `nav.js` takes them out. The `aspect-ratio` around each is the size of its file:
  after a retake change it, or the page jumps.
- Glass needs a solid colour where the browser or the user has no transparency, and a border for contrast themes. Both are there.
- `cargo test --test site` compares both pages. What it cannot see is in `docs/manual-checks.md`, "Site".
- No trackers, fonts or files from other sites: the program promises that nothing is sent anywhere.
- A push to `main` that touches this folder publishes the site.
