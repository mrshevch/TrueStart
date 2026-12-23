# Known issues

Faults that are known and not repaired. One that is repaired leaves this file and goes into the [changelog](../CHANGELOG.md).

## A folder inside a list fades in when the menu animation of Windows is on

Found on 2026-12-24, in the version after 0.2.0. Windows 11 26100, 200% scaling, 144 Hz.

**What one sees.** Rest the pointer on a folder inside "All apps" or inside a pinned folder. The glass of its list is there at once,
the text and the dark tint follow within about 0.17 s. Everything works meanwhile. "All apps", the pinned folders and Power open at
once. With the menu animation off nothing fades.

**Whom it hits.** Everybody with the menu animation on, which is the default of Windows.

**Why.** Windows fades a submenu in by making its window a layered one for that time. Menus of the first level are opened with
`TPM_NOANIMATION`; submenus are opened by Windows itself and do not heed the flag. The glass is a window of our own
(`src/ui/sheet.rs`), which Windows does not fade.

**What was tried, without success** (all in `on_menu_window`, `src/ui/menulook.rs`):

| Attempt | Result |
|---|---|
| `DWMWA_TRANSITIONS_FORCEDISABLED` on the menu window | Fades as before: it is not DWM that fades |
| Take `WS_EX_LAYERED` away at the first `WM_PAINT` | Fades as before |
| Set `WS_EX_LAYERED` with full opacity at `WM_CREATE`, also with a new paint after `WM_PRINT` | No fade, but the list stays empty: Windows resets the opacity just before `WM_PRINT` |
| Take the style away at the first `WM_PAINT` and set it again with full opacity | Fades as before, and a bright frame appears around the list |

**Not tried.** Fading the glass together with the list, so that both appear as one.

**How to see it.** Turn "Animation effects" on in the accessibility settings of Windows, then check L16 in
[manual-checks.md](manual-checks.md).
