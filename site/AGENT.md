# site: guide for coding agents

The public page in the style of Windows 11: `index.html` in English, `ru/index.html` in Russian, one stylesheet, no build.

| File | What it is |
|---|---|
| `style.css` | The whole look. One dark look only, whatever the system is set to |
| `nav.js` | Marks the section on the screen in the taskbar and loads the pictures below on scrolling. Without it the page still works |
| `icons.svg` | All icons, used as `icons.svg#name` |
| `wallpaper.svg` | The background behind the glass |

- Change both languages together, and keep the facts the same as in the READMEs.
- `assets/` is copied in only when the site is published. Opened from the disk, the page shows no pictures.
- Sizes are in `rem`, not `px` (lines of 1 or 2 px excepted): on 1080p, 2K and 4K the font size of `html` grows with the window and
  everything with it. A size in `px` would stay small there.
- The first screen loads one picture, up to 300 KB, and everything else together stays within 30,200 bytes. The Russian page is
  a few bytes below that (`cargo test --test site`).
- The pictures below stand in `<noscript>`, and `nav.js` takes them out. The `aspect-ratio` around each is the size of its file:
  after a retake change it, or the page jumps.
- Glass needs a solid colour where the browser or the user has no transparency, and a border for contrast themes. Both are there.
- `cargo test --test site` compares both pages. What it cannot see is in `docs/manual-checks.md`, "Site".
- No trackers, fonts or files from other sites: the program promises that nothing is sent anywhere.
- A push to `main` that touches this folder publishes the site.
