# Changelog

What changed for the people who use TrueStart. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- A new look, "Aquarium", and the one to start with: whoever has not chosen a look gets it. The menu is frosted glass filled with deep blue
  water, bright blue over something bright, and what moves behind it is seen through it. One clear capsule with oil in it glides to the row under
  the pointer, and the oil has the colour of the icon. A list grows out of the glass like a drop of water and can be read after 0.38 s.
- "Animation" in "Style" turns the motion of "Aquarium" off, and lists are there at once. Windows' own switch for animations does not count here.
- Where "Aquarium" cannot be drawn, for example without a graphics card, the menu opens in "Living light". On a busy PC it waits for "Aquarium", for
  a second at most.
- A second look, "Living light". The rim of the menu bends what lies behind it like a lens, and the row under the pointer glows in the colour of
  its icon. The light follows the pointer, in the menu and in all its lists. Text, layout and sizes are as before.
- "BBS 90s", a look like the bulletin boards of the 1990s: black, the 16 colours of DOS, its pixel font, and every icon in dots. It is also
  the fastest one: the menu is there after about 2 ms, instead of 12 with frosted glass.
- "Style" in the menu of the icon near the clock chooses between "Aquarium", "Living light", "Frosted glass", the
  earlier look, and "BBS 90s". The choice is kept.
- "Recent files" stands above the folders in the right column: the 15 newest files of the pinned folders and of the folders right inside
  them, new and changed ones, each with the name of its folder. TrueStart looks for them itself when the menu opens; the history of
  Windows is neither needed nor switched on.
- "Simple menus" in the menu of the icon near the clock brings back opaque, dark menus with square corners. The choice is kept.
- The website has a menu to try instead of a picture: a working copy in both languages, with its lists, pinning, dragging, search, Power
  and settings. It starts nothing.

### Changed

- "Recent" no longer repeats programs that have their own row in the right column: the default browser and editor, Terminal, Snipping Tool,
  Settings, File Explorer and Run. The next programs take their places. Launches still count, so a program that loses its row comes back
  at its old rank. The copy of the menu on the website does the same.
- A folder with more than 30 entries no longer ends with "Open folder…". A click on the folder itself opens it.
- With "Recent files" in place, a menu on a low screen shows one folder fewer.
- The website says in fewer words why TrueStart exists: a Start menu made for a PC, not for a phone. The copy of the menu there no longer
  brings up notifications.
- TrueStart has a new icon: a goldfish on blue water, near the clock, on the program and its setup, and on the website. It is still grey
  while the Windows Start menu is in use.
- The website shows a living ocean behind the glass instead of the dark wallpaper: light and currents move, bubbles rise, and goldfish
  swim about freely. The school darts away from the pointer, and the big fish comes to look at it. A click on the big fish sends it off,
  and it is back after a while; a click pops a bubble. In wide windows it moves, and a button in the taskbar of the page stops it.
- The sections in the taskbar of the website look like the minimized programs of Windows 7, in the style of the menu: tiles of one width
  with a coloured icon. The tile under the pointer glows in the colour of its icon, and the light follows the pointer.
- The Russian website has a shorter headline.
- A list is one shape with what opened it, as Power's already was: "All apps", the pinned folders and the folders inside a list open
  without a gap, a line or a round corner between them, and the row stays lit while its list is open. A list always touches its row,
  also at the edge of the screen.
- Lists and menus open at once, without the fade of Windows. Only a folder inside a list still fades in where that animation is on.
- What the pointer is on turns into clearer glass with a thin light edge, in the menu and in all its lists; in Power's list the glass is
  coloured. "Living light" shows it as light under the pointer instead.
- The right-click menus and the menu of the icon near the clock have icons, and rows as high as Power's. The rows of lists are as high
  as the folders in the right column.
- Icons are drawn at their own size and are sharp, also at 125% and 175%. Arrows and check marks come from the icon font of Windows,
  and small text uses its cut for small sizes.
- Power opens a list that grows out of its button: both are one shape of the same width, with icons. The row under the pointer turns
  into coloured glass: red to shut down, green to restart, amber to sign out. The arrow points up while the list is open.
- In Russian its items are called "Выключить", "Перезагрузить" and "Выйти". The key В now goes between the first and the last
  instead of signing out at once.
- All settings are in the menu of the icon near the clock. The language and the rendering were behind a right-click on the
  buttons at the bottom of the menu, which now does nothing.
- The menu of the icon near the clock is about half as wide. Its first item is now called "Windows Start menu".
- All menus look like the panel: "All apps", the folders, the right-click menus, Power and the menu of
  the icon near the clock are translucent with round corners, and their text is as large as the panel's.
- The menus follow a contrast theme of Windows with its colours, and their rows grow with the text size set in Windows.
- "All apps" appears after about 0.025 s and is complete after about 0.045 s, instead of 0.013 s, and lists are a little wider. With a large text size and very
  many programs its text is smaller than elsewhere, so that all of them are on the screen.
- With the new look the menu appears after about 0.024 s instead of 0.010 s, 0.028 s at worst. With the earlier look it is as fast as before.
- About 5 MB more memory while the menu is open, about 10 MB more in "Aquarium"; hidden, no more than before. "Aquarium" also takes about
  100 MB of the memory of the graphics card on a 4K screen at 200%.
- In "Aquarium" the menu appears after about 0.018 s, and after about 0.028 s the first time after a minute.
- The [website](https://mrshevch.github.io/TrueStart/) looks like Windows 11: frosted glass, a taskbar to move between the sections, always
  dark, and the same on 1080p, 2K and 4K screens.

## [0.2.0] - 2026-12-23

### Added

- Drag a recent program up to the pinned ones to pin it at that place. With nothing pinned, a frame "Drag here to pin" appears
  near the top of the column. Esc puts the program back. A press on a recent program that moves more than 8 pixels up or down
  (at 100% scaling) is now a drag and no longer starts it.
- Drag a pinned program up or down in the left column to change its place; the new order is saved. Esc puts it back. A press
  that moves more than 8 pixels up or down (at 100% scaling) is now a drag and no longer starts the program.
- An icon near the clock. Its menu switches to the Windows Start menu for a while and back, or exits TrueStart until you sign
  in again. Where the Windows Start menu is turned off, Windows asks for permission each time. Windows may put the icon
  under the ^ arrow.
- Paste into the search with Ctrl+V or Shift+Insert.
- Ctrl+Esc opens and closes TrueStart, like the Win key. While an administrator window is in front it stays with Windows.
- A finger tap on the Start button opens and closes TrueStart. Known limits: a tap on the taskbar's search box opens it too,
  and a tap within a second of a key press or a click is not recognised.

### Changed

- "Restore the Windows Start menu" is gone from the Power menu: use the icon near the clock.
- Moving from one folder to the next in the right column shows its list in about 0.07 s. Before, it took the Windows menu
  delay twice, 0.8 s with the default setting.
- Icons in a folder's list appear about twice as fast the first time, and at once when the folder is opened again. This takes
  about 4 MB more memory.
- Dimmed text and captions are brighter and the panel is a little darker, so they stay readable over a white window.
- While the menu is open, a newly installed or removed program does not move the rows. The change shows at the next opening.
- The menu closes when you switch the virtual desktop with the keyboard, or when the resolution or the scaling changes.
- The page of a release shows what changed and the checksum of the setup.
- With a self-hiding taskbar the menu stands at the edge of the screen, not above an empty gap.

### Fixed

- Over a program in full screen the taskbar now appears together with the menu, and goes again when the menu closes.
- Win and Ctrl+Esc also work after a key was released while an administrator window was in front.
- A pinned program on a network folder that is gone no longer keeps the other icons away.
- A change made right before TrueStart ends is saved.
- The menu no longer flashes after the PC wakes up from "Sleep".
- A click on the Start button opens TrueStart also while an administrator window, such as Task Manager, is in front.
- If Windows drops the mouse hook, it is installed again when the menu opens, and `mouse-hook.log` beside the settings notes it.
  At 64 KB that file starts afresh.
- A folder on a network that is gone no longer freezes the menu. Network folders say "(not found)" for a moment at each opening.
- A Store app that was installed right after another was removed appears in the list.
- One launch no longer lifts a program that you stopped using long ago to the top of the recent ones. Version 0.1.1 cannot read
  settings saved by this version: it puts them aside and starts afresh.
- A shortcut whose program is gone no longer freezes the menu while the Windows error box is open.
- Pressing on one row and releasing on another no longer starts the second one.
- The second click of a double-click no longer lands in the window under the menu.
- A click no longer starts the wrong program when the list changed under the pointer.
- With Windows Search open, the Win key opens the menu in front of it, and typing goes to the menu.
- A folder's list stays open while the pointer moves to it diagonally, slowly or fast, also with the Windows menu delay set
  to 0.
- Search finds words with "ё" when you type "е", and the other way round.
- A very long file name no longer makes a folder's list wider than the screen.
- A long folder name no longer touches its arrow.
- Shut down and Restart ask first when other people are signed in to the PC.

## [0.1.1] - 2026-12-21

### Changed

- Opening and closing the menu takes about a tenth of the processor time it did (28 ms, was 327 ms). It opens as fast as
  before.

### Added

- README and site: a measured comparison with the Windows Start menu.

## [0.1.0] - 2026-12-21

The first public release.

[0.2.0]: https://github.com/MrShevch/TrueStart/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/MrShevch/TrueStart/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/MrShevch/TrueStart/releases/tag/v0.1.0
