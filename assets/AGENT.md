# assets: guide for coding agents

| File | Used by |
|---|---|
| `truestart.ico` | `truestart.rc` (the program and its tray icon), `installer/truestart.iss`. 16 to 48 px from `logo-small.svg`, 64 and 256 px from `logo.svg` |
| `tray-away.ico` | `truestart.rc`: the tray icon while the system Start is in use. `logo-small.svg` in grey, 16 to 48 px |
| `logo.svg` | Both READMEs. The goldfish of `screenshots/avatar.svg` on a tile |
| `logo-small.svg` | The site. The same mark with fewer details and a larger eye |
| `screenshots/` | Both READMEs, the site. `avatar.svg` in it is only drawn into the pictures |

- The icons and the logos show the same mark: change them together. The tray needs every size from 16 to 48 px as its own picture.
- Browsers dither gradients, which makes a PNG large: `truestart.ico` was drawn 8 times larger for 64 and 256 px and averaged.
- Nothing here is loaded at run time. Files are published with the site, so nothing private goes in.
