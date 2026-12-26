# site: guide for coding agents

The public page in the style of Windows 11: `index.html` in English, `ru/index.html` in Russian, no build.

| File | What it is |
|---|---|
| `style.css` | The whole look. One dark look only, whatever the system is set to |
| `nav.js` | Marks the section on the screen in the taskbar and loads the pictures below on scrolling. Without it the page still works |
| `ocean.js` | The ocean: water, bubbles and fish on two canvases, the pointer, the presses and the button. Until it has loaded, and without it, the still ocean of `style.css` stands |
| `menu.js`, `menu.css` | The working copy of the menu on the first screen. It starts nothing, and says nothing about it: a click only closes the open lists |
| `search.js` | The search of that copy, loaded at the first letter and not counted either |
| `light.js` | The light of the sections in the taskbar, and in the rows and lists of that copy, how it goes with the pointer while a list is open, its styles and the colour of each drawing; loaded at the first touch of the pointer or a key and not counted either |
| `menu.svg` | Drawings of the copy. Our own: Microsoft's icons may not be used on a site |
| `icons.svg` | The icons of the page, used as `icons.svg#name`. The copy takes a few of them |
| `wallpaper.svg` | The still ocean behind the glass, 1920 x 1000 |
| `fish.svg` | What is in front of it: bubbles, the big fish and the school on one sheet. `style.css` cuts out three layers for the still ocean, `ocean.js` takes its fish and bubbles from it |

- What is behind "Experimental" in the program is not mentioned here, and the tray menu of the copy leaves that line out on purpose.
- Change both languages together, and keep the facts the same as in the READMEs.
- The texts tell one story: after Windows 7 Start was built like a phone's screen, TrueStart is a menu made for a PC. Short, about what
  people get; figures only that they feel. What speaks against us (no signature, memory that is not freed by itself) stays on the page.
- A line in `menu.svg` without a `stroke-width` is 1.6 wide: `menu.css` says so, to save bytes.
- `assets/` is copied in only when the site is published. Opened from the disk, the page shows no pictures.
- Sizes are in `rem`, not `px` (lines of 1 or 2 px excepted): on 1080p, 2K and 4K the font size of `html` grows with the window and
  everything with it. A size in `px` would stay small there.
- The first screen loads no picture and stays within 105,000 bytes in all, of which hardly any are left (`cargo test --test site`).
- The ocean moves whatever the animation setting of Windows says. That was decided on purpose, so the button beside the fish of the
  taskbar must be there wherever something moves, and nowhere else: `style.css` shows the button, and `ocean.js` moves only where it is
  shown.
- `ocean.js` sets the class `ocean` on `html` when everything has loaded; only then do the canvases replace the still ocean. Do not call
  the class `live`: that is the menu's, and it makes the text of the page impossible to select.
- Lengths in `ocean.js` are units of a picture of 1920 x 1000. Everything goes through `paint(dt, rest)`: `dt` is 0 while stopped, `rest`
  is not, for the small bubbles of what is pressed then.
- The costs come from the number of frames, not from what is drawn: each one makes the browser blur the glass again. So at most 64 a
  second.
- The canvases let every press through (`pointer-events: none`); `ocean.js` finds the bubble or the fish by its place. It repeats the
  places of the bubbles by reading `fish.svg`, and the test checks that they are found. A press counts, not a click: they move.
- No fish, bubble or pale disc may lie behind a line of text or be cut by the window. `measure` finds the free water, and the big fish
  gets smaller where there is little under the text (1080p at 150%). After a change look at many window sizes (SITE-13).
- A turn is finished before the next one starts (`hold`), or a frightened fish twitches at the edge.
- A change in the look, the sizes, the delays or the rules of `src/ui` is repeated by hand in `menu.js` and `menu.css`; the test
  compares only the texts. Sizes there are px of the program times `--u`, and lists are put on whole pixels of the screen.
- The recent programs of the copy are a list of their own in `layout`: seven beside the three pins, none that stands in the right column.
- The lists stand beside the panel in the page, not in it: glass inside glass would not blur what is behind both.
- The copy has two looks. The class `lit` on `html` is the new one; without it every pixel must stay as before, so its rules all begin
  with `.lit` and stand inside `forced-colors: none`. The rim is clear only because `.panel` is masked there: glass inside glass sees nothing.
- A new coloured drawing in `menu.svg` needs its colour in `light.js`: the strongest hue, as `src/ui/light.rs` finds it. The test checks
  that it is there and dark enough for white text.
- The sections in the taskbar are tiles with the look of a control, in both looks of the copy: their rules in `menu.css` stand without
  `.lit`. Each takes a coloured drawing of `menu.svg`; `light.js` finds the colour by its name. No `:hover` for the light: it would stay
  after a tap.
- Pages cache `style.css` and `menu.css` for a while: when the pages and the styles change together, raise the number behind `?v=` in both.
- One thing differs from the program: a click on a folder also opens its list, because there is no File Explorer to open.
- The picture of the menu stands in for the copy without scripts. `nav.js` must leave its `<noscript>` alone, or both are shown.
- The pictures below stand in `<noscript>`, and `nav.js` takes them out. The `aspect-ratio` around each is the size of its file:
  after a retake change it, or the page jumps.
- Glass needs a solid colour where the browser or the user has no transparency, and a border for contrast themes. Both are there.
- `cargo test --test site` compares both pages. What it cannot see is in `docs/manual-checks.md`, "Site".
- No trackers, fonts or files from other sites: the program promises that nothing is sent anywhere.
- A push to `main` that touches this folder publishes the site.
