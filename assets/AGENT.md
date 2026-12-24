# assets: guide for coding agents

| File | Used by |
|---|---|
| `truestart.ico` | `truestart.rc` (the program), `installer/truestart.iss` |
| `tray.ico`, `tray-away.ico` | `truestart.rc`: the tray icon, green and grey. The same mark simplified for 16 to 48 px |
| `logo.svg` | Both READMEs, the site |
| `screenshots/` | Both READMEs, the site. `avatar.svg` in it is only drawn into the pictures |

- The icon and the logo show the same mark: change them together.
- Nothing here is loaded at run time. Files are published with the site, so nothing private goes in.
