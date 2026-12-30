# Manual checks

The texts quoted in Russian are those of the Russian menu; the English ones stand next to them in `src/ui/strings.rs`.

Run on the installed copy. Its hooks ignore injected input, so an agent can check the panel only on a copy built without hooks.

## App skeleton and hooks

- Lone Win toggles the window and the system Start never appears.
- Win+R, Win+E, Win+X and Win+Shift+S work.
- After Win+L and unlock, the first lone Win toggles.
- Ctrl+Esc toggles once, also when held; typing works at once. Ctrl+Shift+Esc opens Task Manager, and after it a plain Esc in another program still works.
- With the menu open: Win+Ctrl+Right, Left, D and F4 close it; Win+V, Win+. and Win+Space do not.
- Bring Task Manager to the front with Win and its number on the taskbar, let go of both keys there, click an ordinary window: Ctrl+Esc opens TrueStart at the first press. The same with the right Win key, then the left one alone.

## Start-button tracking

- Start click x20 toggles, and the system Start never opens.
- After pinning or unpinning a taskbar icon, a Start click still toggles.
- After `Stop-Process -Name explorer`, Start clicks toggle again, without a Win press in between.
- Move the pointer on and off the taskbar for a minute while the PC is busy (a build, an install), then click Start: TrueStart opens. The same on a second monitor's taskbar.
- Tap Start with a finger: TrueStart opens at that taskbar; tap again: it closes and stays closed, and Windows Search is not left open. Tap ten times, slowly and quickly: open and closed take turns, Search never stays. Typing right after the first tap goes to TrueStart. The same with the system Start blocked and not blocked. Win+S and a mouse click on the taskbar's search box do not open it (a tap there does: known limit).
- Open Windows Search with Win+S, with and without text in it, then press Win; the same with Ctrl+Esc and with a click on Start: Search closes, TrueStart is in front, typing goes to it and Esc closes it.
- With a self-hiding taskbar, on each edge Windows allows, open by a click and by Win: the menu stands at the edge of the screen both times.

## Catalog scan and UserAssist seed

- After installing a program that adds a Start Menu shortcut, it appears in the catalog without restarting TrueStart.
- A system folder with a desktop.ini (e.g. Accessories) shows its translated name.
- On first run (no config.toml), frequently used apps appear, seeded from UserAssist.

## Actions

- An app launched from the menu has explorer.exe as its parent process.
- Run as administrator shows the UAC prompt.
- Open file location opens Explorer with the .lnk target selected.
- The Explorer search row opens a search for the typed query.

## Panel window and rendering

- The panel opens at the Start button, with acrylic and round corners, in < 50 ms by feel.
- Arrow navigation, Enter, Esc and click-outside work.
- The pinned standard folders open and are named in the menu's language, whatever the language of Windows.
- Explorer, Recycle Bin, Terminal, Screenshot (Snipping Tool), Settings and Run work.
- Lock and Sleep act at once; "Выключение" opens Выключить / Перезагрузить / Выйти.
- Right-click on Корзина: "Очистить корзину" asks for confirmation, and is disabled when the bin is empty; the icon follows on the next open.
- With a centred taskbar the menu opens in the middle of the monitor.
- A program started from the menu comes to the front, also when it already runs behind another window. Its open window is shown (restored if minimised), and no second one opens: Notepad, Calculator, the browser and the editor rows. Right-click > "Открыть новое окно" does open a second one, on programs and on the browser, editor and terminal rows.
- A pinned shortcut whose program is gone: the menu closes at once, Windows' box comes to the front, and Win opens and closes the menu while the box is open.
- Started by click, by Enter, from a cascade and from the search, a new program, a folder and a settings page come to the front, also after another window was in use for a while.
- Open by clicking Start while another app is focused, then press Esc; reopen and click outside — both close the panel.

## Panel regression checks

Run all of them after any change in `src/ui/`. Expected results describe the panel as of 2026-12-21. "Repeat with the CPU
renderer" means: tray icon, "Отрисовка", "Процессор (CPU)".

### Opening and closing

| # | Do | Expect |
|---|---|---|
| P1 | Press Win; press it again | The panel opens next to the Start button (centred taskbar: middle of the monitor), blurred, with round corners; the second press closes it |
| P2 | Open, press Esc | It closes |
| P3 | Open, click another window or the desktop | It closes |
| P4 | Open with the pointer already over the place where a row appears | No row is selected until the pointer moves |
| P5 | Hover a row, type "a", close, open again | Nothing is selected, the search field is empty, there is no caret |
| P6 | Close, wait over a minute, open | It opens as usual; before that Task Manager shows about 1 MB for `truestart.exe` |
| P46 | Put Firefox in full screen (F11), press Win; press it again. Repeat in each look | The taskbar comes with the menu, without a button for TrueStart, and typing goes into the search; then Firefox is in front and the taskbar is gone |
| P47 | As P46, but with the menu open click another program in the taskbar; in a new round click Start | One click brings that program to the front and closes the menu; Start closes the menu and does not open it again |

### Look

| # | Do | Expect |
|---|---|---|
| P7 | Look at the header and the left column | Round account picture (an accent-coloured disc without one) and name; "Закреплённые" above the pins (absent with no pins), "Недавние" above the frequent programs, "Все программы" with an arrow to the right and no icon at the bottom; a dimmed description under a program's name when it has one. Over a white window all dimmed text is readable, and dimmer than the names |
| P8 | Look at the right column | "Недавние файлы" and the pinned folders with an arrow to the right, Проводник, Корзина; a line; Браузер, Редактор with the program's name beneath; a line; Параметры, Терминал, Скриншот, Выполнить…. The block ends level with "Все программы" |
| P9 | Look at the footer | Lock and Sleep glyph buttons, then "Выключение" with an arrow down |
| P10 | Look at the icons | Every program, folder and right-column row has one, sharp at the current scaling; Корзина shows empty or full as it is |
| P11 | Repeat P7–P10 with the CPU renderer | The same picture; switch back to the GPU afterwards |
| P12 | Change the scaling, then the resolution, with the menu open; open it again | It closes at the change; then text and icons are sharp and nothing is cut off |
| P11a | With "Живой свет" open the menu over a colourful picture, over a white window and over a black one, with a magnifier, at 100%, 150% and 200% | A clear rim as wide on all sides, in which the picture is bent; round corners without a gap or a dark pixel. Over white all text is readable, also on the row under the pointer, on "Выключение" and on a to-do. Over black nothing glows |
| P11b | Close the menu and open it at once; open it by a click on Start with its tooltip showing; switch from the system Start | No trace of the menu, of the tooltip or of the system Start in the rim |
| P11c | With the menu open restart the graphics driver (Win+Ctrl+Shift+B) | The menu is drawn again in full, with its rim |
| P12a | Pin a folder with a very long name | Its name ends with an ellipsis before the arrow |

### Mouse

| # | Do | Expect |
|---|---|---|
| P13 | Move over the rows, then out of the panel | One row at a time is highlighted; none after leaving |
| P13a | With "Живой свет": move along one row, then choose rows with the arrows, then move the mouse a little | The light is under the pointer and follows it without a visible delay; with the keys it stands at the icon, then goes back to the pointer |
| P13b | With "Живой свет" go from one folder to the next, slowly and fast, while the list of the first is open: in "Все программы", in the right column, and from a folder to an empty place of the panel | The light is on the new row at once. Nothing is left on the old one, neither colour nor edge, and it never flashes back. The list that is still open has a whole rim, and it stays open while the pointer heads for it |
| P13c | With "Живой свет" and the notes switched on, point at the search field, Lock, Sleep, "Выключение" and the icon of the notes; on the page of notes leave the pointer on a note and press only Shift | The whole control gets brighter, no part of it darker, in white. With Shift the light stays at the pointer |
| P14 | Rest on "Все программы", then on a pinned folder | The first cascade opens by itself after the system menu delay; the second at once, also when the hand drifts sideways |
| P15 | Pass quickly over "Все программы" to another row | No cascade opens (with the system menu delay at 0, `MenuShowDelay`, it may) |
| P16 | Click the search field | A blinking caret appears; before the click there is none |
| P17 | Click an empty place of the panel | Nothing happens, the panel stays |
| P17a | Press on one row, release on another; press outside, release on a row | Nothing starts |
| P17b | Double-click a program, in the panel and in a cascade | It starts once; the window beneath gets no click. A click there half a second later works |
| P17c | With a cascade or a context menu open, click another row | The popup closes and the row starts with that click |
| P17c2 | With `MenuShowDelay` 0, click a pinned folder and "Все программы" whose cascade is open, ten times each, moving a little | Every click on the folder opens it in Explorer; none is lost |
| P17d | Go diagonally from a pinned folder into its cascade over other rows, fast and slowly; also where the cascade stands to the left | The cascade stays open |
| P17e | Leave the pointer on a frequent program, install or remove another one | No row moves until the menu is closed; the next opening shows the change |
| P17f | Start the browser, the editor, Terminal, Snipping Tool, Settings and Explorer from the search, open the menu again; then choose another default browser in Windows and open the menu twice | None of them is under "Недавние". The new browser is gone from there, the old one is back at its rank |

### Keyboard

| # | Do | Expect |
|---|---|---|
| P18 | Open, press Down repeatedly, then Up | The selection walks down the left column to "Выключение" and stays there; Up goes back to the search field |
| P19 | Press Left and Right from several rows | The selection moves to the row of the other column at the same height; in the footer it moves between the three buttons |
| P20 | Select "Все программы" or a pinned folder, press Right | Its cascade opens at once |
| P21 | Select a program, press Enter | It starts and the panel closes |
| P22 | Select a row, press Shift+F10 or the Menu key | Its context menu opens at the row; with nothing selected nothing happens |

### Search

| # | Do | Expect |
|---|---|---|
| P23 | Open and type "пар" | The first letter is not lost; up to 10 results, the first one selected, "Искать «пар» в Проводнике" last; Settings pages are marked "Параметр" on the right |
| P24 | Press Down past the end, then Up past the start | The selection stops at the last row and at the first result; it never reaches the field |
| P25 | Backspace, Ctrl+Backspace, Ctrl+A then a letter | Deletes a letter, a word; Ctrl+A paints the text selected and the letter replaces it |
| P25a | Copy several lines of text, press Ctrl+V, then Shift+Insert | The first line is pasted each time; with a picture in the clipboard nothing happens |
| P26 | Type only spaces | The ordinary panel stays, no results |
| P27 | With text typed press Esc, then Esc again | The first clears the text and brings the ordinary panel back, the second closes it |
| P28 | Type something that matches nothing | Only the Explorer row is left, and it is selected |
| P29 | Enter on an application, a Settings page, the Explorer row | It starts; the page opens; Explorer searches for the text |

### Rows and menus

| # | Do | Expect |
|---|---|---|
| P30 | Click each row of the right column | It opens what it names and the panel closes |
| P31 | Click a pinned folder | It opens in Explorer; a missing one is dimmed, marked "(не найдена)" and offers "Открепить" instead |
| P31b | Save a file into a pinned folder, download one, change one in a folder inside; open the menu and rest on "Недавние файлы" | The three are on top, the last one first, each with the name of its folder at the right edge, dimmed. A click opens the file and closes the menu |
| P31c | Unpin a folder and open the list again; unpin all folders | Its files are gone; then one line "Здесь появятся новые и изменённые файлы" |
| P31d | Pin a folder of OneDrive with files that are only in the cloud, open "Недавние файлы" | The files are listed, none is downloaded before a click |
| P32 | Right-click a pinned program | Open new window, file location and run as administrator (both absent for Store apps), unpin, move up/down (grey when impossible); each works, and moving keeps the panel open |
| P32a | Drag a pinned program up or down, also past the ends of the list and out of the panel; release | Its row is lifted and follows the pointer, the neighbours make room; it stays in the nearest place, the panel stays open, nothing starts. The order survives a restart |
| P32b | During such a drag press Esc and hold it; again, but press Win; again, but press Ctrl+Alt+Del and release there | The old order is back. Esc leaves the panel open, Win closes it; no row sticks to the pointer afterwards |
| P32c | Click each pinned and each recent program with an unsteady hand | It starts; nothing gets pinned |
| P32d | Drag a recent program up between two pinned ones, release; again, but go back down before the release | Its row is lifted and covers the captions, the pinned ones make room, "Недавние" begins one row lower. It is pinned at that place and gone from the recent ones, the panel stays open; the second time nothing changes. The order survives a restart |
| P32e | Unpin everything, then drag a recent program to the top of the column, also the first and the last one | "Закреплённые" and a dashed frame "Перетащите сюда, чтобы закрепить" appear, the recent rows move down; the frame gets brighter once a release pins. Esc, Win or a release below it bring the old picture back |
| P33 | Right-click a frequent program and an application in the results | The same menu with "Закрепить", or "Открепить" if it is pinned |
| P34 | Right-click Браузер, Редактор, Терминал, Скриншот | "Открыть новое окно" only |
| P35 | Right-click Проводник, Параметры, Выполнить…, "Все программы", a Settings result | No menu |
| P36 | Right-click Корзина | "Открыть" and "Очистить корзину", the latter grey when the bin is empty |
| P37 | "Запуск от имени администратора", then decline UAC | Nothing starts |
| P38 | Click "Выключение" | One shape with the button, which is its last row: "Выключить", "Перезагрузить", "Выйти". Icon and text of the button do not move, its arrow points up. Esc, a click on the last row or Enter there closes only this list; a double-click leaves it open. After Esc the button is still selected, Enter opens the list again |
| P38b | Open the list of "Выключение", press В several times; in English S | The selection goes between "Выключить" and "Выйти", in English between "Shut down" and "Sign out"; nothing happens before Enter. П and R restart at once |
| P39 | Right-click Lock, Sleep and "Выключение"; select each with the arrows and press Shift+F10 | No menu, the panel stays open |
| P40 | Open any of these menus, click another window | The menu and the panel both close |
| P41 | Click Lock; Sleep; an item of "Выключение" | The panel closes and the action follows. Last, as they interrupt the session |
| P42 | Open, press Alt+F4 | The panel closes; `truestart.exe` keeps running |
| P42-1 | Notes off (as after the installation): open the menu, type a letter, press Tab, Shift+Tab and hold Tab; rest, click and right-click in the top right corner | No icon, no tip, no highlight; the selection stays, Enter starts it, `Documents\Notes` is not made |
| P42-2 | Tray icon > "Эксперименты" > "Заметки"; open the menu; restart TrueStart; choose it again | Marked, the icon is there at the first opening and after the restart; then unmarked and gone, the files in `Documents\Notes` untouched |
| P42-3 | Save a file in `Documents\Notes`, open "Недавние файлы" with the notes off, then on | Off: it is in the list. On: it is not |
| P42-4 | Begin a note and a to-do, switch the notes off, open and close the menu, switch them on | Both texts are back |
| P42-5 | Make the folder of the notes unreachable, press Enter on a note, close the menu and switch the notes off at once | A box: "Не удалось сохранить: …" with the reason and no word of Enter; the text is back after switching on |
| P42-6 | Walk to "Эксперименты" > "Заметки" with Narrator, notes on and off | It says whether the line is marked |
| P42a | The rows P42a to P42k need the notes switched on. Press Win, Tab, write a thought, press Enter; look into `Documents\Notes` | "Ещё заметка" in the empty field, the note is on top of its section and opened, its file is there |
| P42b | Tab again, write a to-do, Enter; click it twice; close the menu, open the page | It stands above "Ещё дело"; the click strikes it through, the second one takes that back. A ticked one is gone from the next page, `+ ` stands before it in the file |
| P42c | Click the arrow at the right of a list, then of a note; write a note and press Shift+Enter | The program for `.txt` opens each file, Windows asks nothing; the menu closes |
| P42d | Begin a note, close the menu with Win, with Esc, by a click elsewhere; open the page each time | The text is still there |
| P42e | Select a note with the arrows, hold Del; delete a list by right-click | One note is gone, the menu stays open; both are in the Recycle Bin |
| P42f | Open a list in an editor, add a line at the top and save, tick a to-do in the menu | The right one is ticked, the new line stays |
| P42g | Fill the disk, press Enter on a note | "на диске нет места" above the lists, the text is back in the field |
| P42h | Rest the pointer on the icon, on the programs and on the page | "Заметки и дела (Tab)"; "К программам (Shift+Tab)" |
| P42i | On the page choose a note of several lines and one with a word longer than a line; select "Открыть папку" with the arrows, press PgUp | All lines are there, the long word is broken; the selection goes up the list, the text on the right does not move |
| P42j | Walk through the lists and notes with the arrows, in the end after a failed save (a read-only list) | The row with the keyboard has a brighter rim than the open one; the error goes with the first arrow, and Narrator reads each row |
| P42k | Put Documents on a share, delete a note there | Windows asks; "Нет" keeps the file |
| P43 | With Narrator on, open, press Down a few times, type a letter | Narrator reads the search field, then each selected row, then the first result. In the list of "Выключение" it reads the three actions and "Закрыть список" |
| P44 | Start Task Manager, minimise it, start it from the menu | Its window comes back, and no second one opens |
| P45 | With a second user signed in, choose "Выключить", then "Перезагрузить"; answer "Нет", and last of all "Да" | The panel closes and a warning about the other users' unsaved work appears, "Нет" preselected; "Нет" keeps everything as is, with no error; "Да" shuts down or restarts, and your own programs can still ask to save |

## Cascades, icons and item context menu

- The All programs cascade matches the system list, folders come first, and the menus look like the panel (Power too).
- Every folder in the All programs cascade, at every level, has the yellow folder icon.
- A file with a 250-letter name: the cascade fits the screen and the name ends with an ellipsis; "&" in a name is shown.
- A folder with more than 30 entries shows "Открыть папку…".
- Each context-menu item works, and pins survive a restart.
- Resting the pointer on "All programs" or a pinned folder opens its cascade; Right arrow opens it at once; clicking a subfolder in a folder cascade opens it in Explorer.
- Icons appear in the panel rows and in cascade items (possibly a moment after the menu opens).
- Pin a program on a share, disconnect the network, start TrueStart and open it at once: all other rows have their icons within 1.5 s, and the menu answers all the time.
- Right-click on an app inside All programs offers Pin, and the app appears in the pinned list.
- Clicking a missing (dimmed) pinned folder offers Unpin.

### Look of the menus

"Every kind" is: "Все программы" with a subfolder, a pinned folder, right-click on a program, a folder, the bin and Браузер, "Выключение", the tray icon with its four submenus.

| # | Do | Expect |
|---|---|---|
| L1 | Open every kind of menu over a colourful window | Blurred and translucent like the panel, round corners except where a list meets its row; every text is whole |
| L2 | Move over the rows with the mouse and with the arrow keys, fast as well | One highlight of clearer glass with a thin light edge, over the whole row, also on an unavailable item; no traces on the rows left behind |
| L2a | With "Живой свет" move over the rows of every kind of menu, along the row of an open folder up to its list, and over the four rows of "Выключение" | The light has the colour of the icon, white without one, and follows the pointer. No step in colour where a row meets its list |
| L3 | Over a white window: a list, an empty folder, "Выше" of the first program | All of it is readable; "Выше" is clearly dimmer than the other items |
| L4 | With another program in front open the tray menu ten times: left click, right click, Enter | Blurred each time, never flat grey. A click elsewhere closes it, after Esc the earlier window is in front |
| L5 | Right-click a program inside "Все программы", press Esc | Only the small menu closes, the list goes on working |
| L6 | Open a folder for the first time after the start and rest on a row | Icons appear; the text gets no bolder, nothing flashes |
| L7 | Turn a contrast theme on, open every kind; turn it off | On: opaque, only the theme's colours, the selected row in its selection colour. Off: translucent again at the next opening |
| L8 | Turn "Эффекты прозрачности" off, or start battery saver; open the panel, a list with a submenu and a right-click menu; turn it on | Off: one even dark colour, no rim of glass, no black or see-through areas; the light in the rows stays. On: blurred again, with the rim |
| L9 | Text size of Windows at 150%, then scaling at 100% and 150% | Text and rows grow with both, nothing is cut. Where "Все программы" would be wider than the screen, its text is just small enough to show every column |
| L10 | Two monitors with different scaling: the panel on one, the tray menu on the other | Text and rows fit the monitor the menu is on |
| L11 | Tray icon > "Простые меню"; open every kind; restart TrueStart; choose it again | Marked, and all menus opaque, dark and square at once and after the restart; then unmarked and translucent again |
| L12 | The same while switched to the system Start, and with `config.toml` read-only | It works; read-only, a box says that the settings were not saved |
| L13 | In a contrast theme go to a grey item with the arrow keys | A frame in the selection colour around it, the text stays grey on the background |
| L14 | "Выключение": rest the pointer on each of the four rows, at 100%, 150% and 200%, with a magnifier | Red, green, amber, and a lighter grey on the last row. The colour reaches the thin rim on every side, corners included, and stays with the pointer on the outermost pixel; nothing of the button sticks out from under the list, and there is no line between list and button |
| L15 | Open "Все программы", a folder inside it, and folders of the right column with one file and with many, to the right and at the right edge of the screen, at 100%, 150% and 200%, with a magnifier | Row and list are one shape with one thin rim: no gap, no line and no round corner where they meet, the other corners round. The row stays lit. A list of the right column lies on the edge of its block, and its rows are as high as the folders |
| L16 | L15 with the animations of Windows on, and with a folder on a slow share | The row opens together with its list, never before it. Only a list inside a list fades in, within 0.2 s |

### BBS 90s

| # | Do | Expect |
|---|---|---|
| B1 | Tray icon > "Стиль" > "BBS 90-х", open the menu with Win; restart TrueStart | Black, square, pixel letters, at once and after the restart. The account picture is square, in its own colours |
| B2 | In this look, with the menu closed, open the tray menu and each of its four lists, by mouse and by keys; choose "Матовое стекло" and open the list "Стиль" again before the menu | Every list can be seen beside its row |
| B3 | Win ten times quickly, typing at once; Alt+Tab, Win+D and Win+Tab with the menu closed | Each letter arrives. The closed menu appears in none of them and gets no key and no click |
| B4 | A game or a video in full screen, the menu closed; then Win | Nothing of the menu is seen before Win |
| B5 | Two monitors with different scaling, the menu on one and then on the other | Sharp on both, no smoothed letters |
| B6 | "Все программы" with about 100 programs, twenty times | No later than in "Матовое стекло". Known: about one in twenty comes one or two frames of the screen later, up to 41 ms |
| B7 | Every kind of menu at 125%, 175% and 200%, with a magnifier | One line between two lists, none between a row and its list, no word cut on a button |

## Search

- Typing focuses the search box at once (the first character after opening appears in it). No caret is drawn until the field is clicked; then it blinks.
- Change the taskbar alignment (left/centre) while TrueStart runs, then click Start: TrueStart opens, not the system menu. The same with a centred taskbar after opening and closing a few programs, and on a second monitor's taskbar.
- Click the empty taskbar (then the desktop), then the Start button: the background is blurred, not solid grey, and typing works, both with and without a click on the search field.
- "vd" finds Virtual Desktop and "сеть" finds the network settings page, "учетные" the "Учётные записи" pages. On the Russian layout, pressing P, A finds Paint.
- The Explorer row opens Explorer search.

## Rendering switch

- Tray icon: each line does what it says, "Стандартный Пуск" and "Выход" included. "Эксперименты" stands right under "Простые меню" and has one line.
- Tray icon > "Отрисовка" has "Видеокарта (GPU)" and "Процессор (CPU)", the current one marked.
- Picking the other choice switches the rendering at once, without a restart, and the panel redraws correctly.
- After a restart the saved choice is used (config.toml `render` matches).
- Picking "Видеокарта (GPU)" while it is already selected is harmless.
- Change the rendering 20 times without opening the menu: the private memory of `truestart.exe` stops growing after the first few changes.

## Languages

- With no `language` in config.toml: Russian on a Russian Windows, English on any other.
- Tray icon > "Язык / Language" > the other language: every row, caption, folder name and popup, the icon's tooltip too, changes at once, without a restart, and the current choice is marked. After a restart the choice stays.
- In English: "All apps", "File Explorer", "Recycle Bin", "Power" and the search hint are not cut off, also at 200% and on a low screen; P7-P9, P23, P31 and P38 show the English texts.
- In both languages "звук" and "sound" find the sound settings page.
- `--nope` and `--status` show their box in the chosen language, with the menu running or not.
- `--install` in either language: "Show more options" in Explorer has "Закрепить в TrueStart" or "Pin to TrueStart", in the language of the account that confirmed UAC. Switching later does not change it; installing again does.
- A clean Windows (Sandbox) without the Visual C++ runtime starts the program.

## Single instance, commands, Explorer verbs

- Run `truestart.exe --install` (asks for UAC once). Right-click a program (.exe or .lnk) and a folder, then "Show more options": "Закрепить в TrueStart" appears and pins it; the panel shows it at once.
- After `--install`: TrueStart runs from `C:\Program Files\TrueStart`, not elevated; it runs again after sign-out and sign-in; ending it in Task Manager brings it back within about a minute.
- Ctrl+Alt+Del, Task Manager, Win: only TrueStart opens. Then the same with a click on the Start button: it opens at that button and takes typing, a second click closes it. Clicks elsewhere on the taskbar and in Task Manager work as usual.
- `truestart.exe --uninstall` removes the entries, the tasks and the program, and keeps the config; running it twice is harmless.
- Starting `truestart.exe` a second time does not create a second instance (one `truestart.exe` in Task Manager; `truestart-helper.exe` is the Win-key helper).
- `truestart.exe --show` while the instance runs toggles the panel.
- `truestart.exe --pin <path>` / `--unpin <path>` with the instance running updates the panel; with no instance running it edits config.toml directly.
- Pin a folder on a share, open the menu, disconnect the network, open it again: no freeze, the folder says "(не найдена)", the other icons appear. Reconnect, open: its list opens.
- Remove one Store app and install another, open the menu twice: the new one is there, the old one gone.
- Pinning a .txt file (`--pin C:\x\a.txt`) shows a message box and changes nothing.
- A bad flag (`--nope`) shows a readable message box in the menu's language, in the release build too.
- `--show` with no instance running shows a message box.

## All users and files in use (ADR 0004)

- Install over a version that had tasks for one account: Task Scheduler shows both tasks for the group Users, and the Explorer entry appears once.
- A second account signs in: its menu and helper start, with its own pins; "Закрепить в TrueStart" is there.
- Switch between two signed-in accounts (Win+L > other user): Win and the Start button work in both.
- End `truestart.exe` in the second account, then in the first: each comes back within about a minute, in its own session.
- Leave it running for ten minutes: Task Manager still shows one `truestart.exe` and one `truestart-helper.exe` per session.
- Uninstall from the installed exe, install again without a restart, then restart: TrueStart is still there and starts; no `*.old` files are left in `C:\Program Files\TrueStart`.
- Uninstall from the installed exe, then restart: the folder is gone.
- Update (`--install` from a new build) while another user is signed in: it succeeds; that user keeps the old menu until they sign in again, then gets the new one; the `*.old` files are gone after a restart.
- `--install` from an account without administrator rights, UAC answered by another administrator: note how long the success box takes (up to about a minute) and that the menu belongs to the account in front, not to the administrator.
- As a user without administrator rights: Win opens the menu, except with an administrator window in front.

## Setup (ADR 0005)

Build: `cargo build --release`, then `ISCC.exe installer\truestart.iss`. Run these in a VM where possible.

- **Install**, box unticked: UAC and one page with the box are the only questions; the last page says to press Win, and Win opens TrueStart. Settings > Apps shows it with icon, version and publisher. The box's text is not cut off, in both languages and at 200%.
- Windows in Russian: Russian wizard. Windows in English or German: English.
- Windows 10, Windows 11 before 24H2, an ARM PC: a clear message, nothing is installed.
- **Update** with a newer version, and **repair** with the same one, while TrueStart runs: one entry in Settings with the new version, pins are kept, no request to restart Windows. The same over an earlier `--install`, which had no entry.
- **Box ticked**: Start is blocked at the end. Run Setup again: the box is not offered, and Start stays blocked.
- Box ticked where blocking fails (a VM whose Start package was removed): the last page says so.
- **Install fails** (keep `C:\Program Files\TrueStart\truestart.new` open without sharing): one box with the reason, then Setup's page says that it is not complete; no new entry in Settings.
- **Uninstall** from Settings: menu, helper, tasks, Explorer entries, `C:\Program Files\TrueStart` and the entry are gone without a restart; Win opens the system Start; the settings in `%APPDATA%` stay.
- **Uninstall with Start blocked**: Start is back. If the program returns an error, its box appears, and the program and the entry stay.
- `truestart.exe --uninstall` by hand after Setup: one UAC prompt, one result box, no entry left. With `--uninstall --elevated` from an administrator prompt the entry stays, and Uninstall in Settings removes it.
- From an account without administrator rights, another administrator answering UAC: Setup finishes within about a minute, the menu belongs to the account in front.
- **Silent**, from an administrator prompt: `TrueStart-Setup.exe /VERYSILENT` and `unins000.exe /VERYSILENT` show nothing and return 0; `/TASKS=blockstart` also blocks Start.
- Task Manager still shows `truestart.exe` and `truestart-helper.exe` under these names.

## Tray icon (ADR 0006)

"Switched" means: the icon is grey, its menu begins with "Вернуть TrueStart". Do the first three with the system Start blocked and not blocked.

- "Стандартный Пуск", then Win, Ctrl+Esc, a click and a finger tap on Start, ten times each: the system Start opens every time, TrueStart never. "Вернуть TrueStart": the other way round. UAC asks only where Start is or was blocked, also right after signing in.
- Decline UAC at the switch, at "Выход" and at the return: nothing changes, no box.
- The icon's menu: the switch, a line, "Стиль", "Отрисовка" and "Язык / Language" with an arrow to the right, "Простые меню", "Эксперименты" with an arrow, a line, "Выход". Every item has an icon, and the texts begin in one line, as in the right-click menu of a program; the mark of "Простые меню" is on the right, under the arrows, and moves nothing.
- "Стиль" > "Матовое стекло", a restart of TrueStart, "Стиль" > "Живой свет": one mark, at the look in use; panel and menus look plain and dark, also after the restart; then the light is back. In every look "Простые меню" changes only the menus.
- With another program in front choose a rendering, a language and "Простые меню": that program is in front again each time, also after Esc. In a submenu the first Esc closes only the submenu.
- Without the mouse: Win+B, to the icon, Enter, arrows, Right, Enter: a rendering can be chosen.
- Open the icon's menu, press Esc, then Down, Down, Enter; the same after "Стандартный Пуск": no program starts.
- Switched from a blocked Start: choose "Вернуть TrueStart", let UAC wait, end Explorer and start it again, then decline: the icon is grey again and Win does not open TrueStart.
- "Выход": the icon and both processes are gone within 5 s and stay away for three minutes; Win opens the system Start. After signing out and in, after a restart, and after shutting down and starting: TrueStart is back, nothing asks.
- "Выход", then start `truestart.exe` by hand: Win opens TrueStart at once, `truestart-helper.exe` follows within a minute.
- Switched, with Task Manager opened from Ctrl+Alt+Del in front: Win and a click on Start open the system Start.
- Switched, end `truestart.exe`: the grey icon is back within a minute, and the return blocks Start again if it was blocked.
- End Explorer and start it again, in both states: one icon within 5 s, with the right colour and menu.
- "Выход" or switched, then run Setup again: no error, the icon in colour, Win opens TrueStart.
- Two people signed in, Start was blocked, one returns: no UAC, and the other one's system Start still opens.
- ICON-1: The icon at 100%, 150% and 200% scaling is sharp: a goldfish on a blue tile, on a grey one while switched. Its corners are transparent on a dark and on a light taskbar.
- ICON-2: `truestart.exe`, `truestart-helper.exe`, `TrueStart-Setup.exe` in Explorer and TrueStart in Settings > Installed apps show the same goldfish at every icon size.

## Site

Copy `assets/` into a copy of `site/` and serve that folder. Both languages.

- SITE-1: Browser window 1920x950, 2560x1310, 3840x2030: menu, headline and windows take the same share of the width, nothing scrolls sideways.
- SITE-2: 390 and 320 px wide, and text at 200%: nothing is cut, the labels of the taskbar do not touch. From 641 to 1440 px the clock and every item stay whole.
- SITE-3: The lowest row of pixels of the taskbar: every item can be clicked there, and the right one is lit after the jump.
- SITE-4: Scroll a little: the pictures below appear and nothing moves. The same page printed, and with JavaScript blocked, shows them too.
- SITE-5: With a contrast theme, with transparency off and with animations off in Windows: everything is readable, jumps do not glide. The contrast theme shows no ocean, also when it is switched on while the page is open, and the ocean is back when it is switched off; with animations off it still moves. Printed, moving or stopped, the page has no ocean.
- SITE-6: The copy of the menu, in a wide window: rest on "All apps" and on a folder in it, go diagonally into the list, then straight down the rows. The list opens after 0.4 s without a gap or line at its row, stays on the diagonal and closes on the way down. A click on a folder opens its list at once. Turn the wheel with the pointer on a row: the row now under it is lit.
- SITE-6a: In the copy point at the field, the buttons and the rows: white light on the controls, the colour of the icon on the rows. Go from a folder to the next while its list is open: the old row is an ordinary one at once, as in the program (P13b).
- SITE-7: In the copy pin, unpin and move by right-click, drag a pinned program and a recent one, unpin all and drag one up, press Esc during a drag. Rows and drop zone behave as in the program; during a drag nothing else reacts. Nothing that stands in the right column is ever under "Recent", also not Terminal after it was unpinned.
- SITE-8: In the copy type "pa", "зф", "display", `<b>`. Paint comes first for the first two, markup appears as text. Without a click in the field the first letter goes in once.
- SITE-9: The fish in the taskbar, with both buttons: every line of the settings works. After "Exit" and after "Windows Start menu" a click on Start brings menu and fish back at once. A click on any row, Lock, Sleep and Power included, brings nothing up in the corner; with 11 programs pinned "Pin" is grey.
- SITE-10: On a phone, or emulated at 390 and 320 px: a tap opens a folder, holding opens the context menu, a swipe scrolls, the field does not zoom the page, which is as wide as the window. In Russian the arrow of Power stands in its button, and beside the word in the open list.
- SITE-11: With JavaScript blocked the picture fills the place of the menu, wide and on a phone.
- SITE-12: In a window of 1440x900 watch the ocean for a minute, also with animations off in Windows: light and currents move, bubbles rise, the school and the big fish swim about and turn without a jump. The two bars beside the fish in the taskbar stop everything where it is, bubbles of the big fish included, also from further down the page, and start it again from there; mouse, Tab with Enter and Space work, and letters typed afterwards go to the search. Stopped, change the zoom: the picture stays the same and sharp. Stopped, press a bubble inside the school, start after 10 s: no fish darts off. With JavaScript blocked nothing moves and there is no button.
- SITE-13: On 1080p, 2K and 4K, with Windows at 100 to 300%, maximized and with F11: the ocean reaches every edge, is sharp and moves, and has the school and the big fish. Drag the window from 1025 to 2000 px wide and make it low: no fish, bubble or pale disc is cut by the edge or lies behind a line of text, no fish trembles, and the button is there only where something moves. Scroll down: the ocean stays in place and goes on. At 390 and 844 px wide only calm water lies behind the text.
- SITE-14: In a wide window press on bubbles, big and small: each breaks into seven small ones that rise and fade, nothing else moves, and it rises again from below. With the ocean stopped the small ones still fly and the bubble stays away. In a window of 1100x650 the ocean stands; a pressed bubble there is back after 10 s. The pointer stays an arrow, and a double press selects no text. Right button, a drag from the menu that ends over a bubble, and a press on a window or on text pop nothing; an open list closes as before, and letters typed then go to the search.
- SITE-15: In a wide window move the pointer into the school: the fish near it dart apart and gather again within 5 s; swept through at the edge of the window, no fish turns back and forth. Rest the pointer in the water below the text, also far from the big fish: it swims there, stops in front of the pointer, and goes its way 3 s after the last movement. Press the big fish: it darts out to the right with bubbles and comes back from the right after 8 s; more presses change nothing, and stopped it does not react. Over the menu, a list or the taskbar the fish take no notice of the pointer.
- SITE-16: Compare the page with the one before the change in the task manager of the browser, a minute after opening: while the ocean moves at most 15 points of one processor core and 10 points of the graphics card more. Stopped, or in a background tab, the graphics card does nothing for it.
- SITE-17: Move the mouse over the four sections in the taskbar, with and without "Living light" in the copy: each glows in the colour of its icon up to its edges, the light follows the pointer, and nothing in it moves. Off it the light is gone at once. The section on the screen has the lighter tile with a bright rim, Start its blue line. From 641 px on all four are of one width; on a phone a tap leaves no light behind. With Tab the focus is seen on each, and Enter opens the section.

## Blocking the system Start

Install the build first (`--install`): an older installed copy's `--uninstall` does not lift the block.

- `--block-system-start`, UAC declined: no box, `--status` says the same as before.
- `--block-system-start`, UAC accepted: the box says it worked. `StartMenuExperienceHost.exe` is gone from Task Manager and stays away after a restart; Win opens TrueStart; `C:\Program Files\TrueStart\start-blocked` exists. The same on a PC that is already blocked without the file.
- `--block-system-start` with TrueStart not installed, or with one of its tasks disabled: it refuses and Start is not blocked.
- `--status` without administrator rights: blocked; off; and with the file present but Start not blocked, "undone by a Windows update".
- The "Выключение" dropdown has three items, whether Start is blocked or not.
- After restoring, Win still opens TrueStart. After `--uninstall` on a blocked PC, Win opens the system Start and `C:\Program Files\TrueStart` is gone (after a restart if it was started from there).
- Both commands with UAC answered by another administrator's account.
- The command in each result box that has one, copied into Win+R, works.
- `--uninstall` where Start was never blocked succeeds even if the package status cannot be read.
