# site: guide for coding agents

The public page in the style of Windows 11: `index.html` in English, `ru/index.html` in Russian, no build.

| File | What it is |
|---|---|
| `style.css` | The whole look. One dark look only, whatever the system is set to |
| `nav.js` | Marks the section on the screen in the taskbar and loads the pictures below on scrolling. Without it the page still works |
| `menu.js`, `menu.css` | The working copy of the menu on the first screen. It starts nothing: a notification says what would open |
| `menu.svg` | Drawings of the copy. Our own: Microsoft's icons may not be used on a site |
| `icons.svg` | The icons of the page, used as `icons.svg#name`. The copy takes a few of them |
| `wallpaper.svg` | The background behind the glass |

- Change both languages together, and keep the facts the same as in the READMEs.
- `assets/` is copied in only when the site is published. Opened from the disk, the page shows no pictures.
- Sizes are in `rem`, not `px` (lines of 1 or 2 px excepted): on 1080p, 2K and 4K the font size of `html` grows with the window and
  everything with it. A size in `px` would stay small there.
- The first screen loads no picture and stays within 90,000 bytes in all (`cargo test --test site`).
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
