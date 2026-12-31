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

## Over a topmost program in full screen the menu comes without the taskbar

Found on 2026-12-30, in the version after 0.2.0. Windows 11 26100.

**What one sees.** The menu opens and works, the taskbar stays hidden.

**Whom it hits.** Programs that cover the screen and are "always on top" themselves, as some games and players are. Over any other program in
full screen the taskbar appears.

**Why.** Explorer keeps the taskbar down while such a window covers the screen, whichever window is active. Moving the taskbar up with
`SetWindowPos` reports success, and Explorer undoes it.

**How to see it.** Put a window with `WS_EX_TOPMOST` over the whole screen and press Win.

## "Aquarium" misses three of its own limits

Found on 2026-12-31, in the version after 0.2.0. Windows 11 26100, 4K at 200%, 144 Hz. The user knows them and left them.

| What | Limit | Measured | Why it stays |
|---|---|---|---|
| A video behind the menu is seen late through the glass | 2 frames | Up to 32 ms, 4 to 5 frames | Windows makes this picture; "Living light" is up to 36 ms late |
| Private memory from the 50th to the 100th opening with lists | 1 MB more, never over 30 MB | 1.9 MB more, over 30 MB for a moment | "Living light" grows in the same way; a minute after closing 0.1 MB is left |
| The first opening after the memory went back to Windows | 6 ms later than an ordinary one | 6.3 to 10.4 ms: 28 ms instead of 18 to 22 | See below |

**What was tried for the last one, without success.** Drawing a frame nobody sees right after the memory went back: as late as before, and 5 to 11 MB stay
in use. Keeping the live background from the last opening. Waking the graphics driver while the screen is copied.
