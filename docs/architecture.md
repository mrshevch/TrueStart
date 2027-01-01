# Architecture

How TrueStart works today. Decisions that are hard to reverse, with their reasons, are in [adr/](adr/); checks on the real
screen are in [manual-checks.md](manual-checks.md). Keep this file true when the code changes.

## What must stay true

- **Fast and light.** The first frame comes within 50 ms of the key press, the hidden menu uses no CPU and at most 20 MB
  of private memory. No polling timers, no WebView, no XAML.
- **Windows shortcuts keep working.** Only a lone Win press belongs to TrueStart.
- **The menu never runs as administrator.** Only the small helper for the Win key and the Start button does.
- **No code in other processes**, nothing written under `C:\Windows`.
- **Nobody is left without a Start menu.** The system Start can be blocked only where TrueStart is installed, and
  uninstalling lifts the block first.
- **No ads, no web results, nothing sent anywhere.**

## Processes and threads

`truestart.exe` is the menu. `truestart-helper.exe` is a copy of it, started with `--keys` and administrator rights; it only
watches the Win key and clicks on Start while an administrator window is in front ([ADR 0002](adr/0002-win-key-over-elevated-windows.md)). It
ends when the menu ends.

The menu has these threads:

- **Hook thread:** the low-level keyboard and mouse hooks. Callbacks read cached state and post messages, nothing else:
  Windows silently removes a slow hook. If the pointer has moved without the mouse hook when the menu opens, the hook is
  installed again and `%APPDATA%\TrueStart\mouse-hook.log` gets a line; at 64 KB the file starts afresh.
- **UI thread:** the panel, popup menus, UI Automation. Nothing slow runs here.
- **Glass thread:** draws the look "Aquarium", only where that look is in use. It sleeps while nothing moves. An opening waits up to 1 s for it,
  and is "Living light" only after that or after an error ([ADR 0008](adr/0008-aquarium-window-thread-layers.md)).
- **Workers:** reading the program list, icons, folder names, saving the config, calls into Explorer that start something. They
  post their results as a boxed value. The end of the menu waits for the last save of the config, 2 s at most.

One menu runs per session, held by a mutex. A second start with `--show`, `--pin` or `--unpin` passes the command on with
`WM_COPYDATA` and exits.

## Modules

| Module | Responsibility |
|---|---|
| `main.rs`, `cli.rs`, `ipc.rs` | Arguments; passing commands to the running menu |
| `app.rs`, `messages.rs` | Start-up, the window's message handler, shared state; the private messages |
| `win.rs` | Small Win32 helpers |
| `config/` | `config.toml`, pins, ranking by use |
| `catalog/` | The program list, pinned-folder contents, recent files, the default browser and editor |
| `search/` | Index and matching, the table of Windows settings pages |
| `input/` | The hooks around a pure Win-key state machine |
| `taskbar/` | Where the Start buttons are, where the menu opens |
| `system/` | Launching, power, install, Explorer entries, blocking the system Start, stepping aside for it |
| `ui/` | The panel, its layout, popup menus, the tray icon, icons, texts |

Dependencies: `windows`, `windows-core`, `serde`, `toml`.

## Win key

`input/winkey.rs` decides from key events alone. Win goes down: passed through, so every Win+key shortcut works. Another key
follows: it was a shortcut. Win comes up alone: the hook injects an unassigned key (`0xE8`), so that Explorer sees a
shortcut and does not open the system Start, and then toggles the menu. Injected keys are ignored.

Windows hides the release of a key while an administrator window is in front. Before each real key press the hook therefore
asks Windows which of Shift, Ctrl, Alt and Win are really down, left and right, and lets go of the others.

Ctrl+Esc is swallowed and toggles the menu too; Ctrl+Shift+Esc passes. While an administrator window is in front Ctrl+Esc
stays with Windows, as the helper swallows no keys. Win+Ctrl+Left, Right, D and F4 pass and close an open menu: it would
otherwise stay on the next virtual desktop.

## Start button

Explorer keeps a hidden window named `Start` on the button; the mouse hook reads its place at the moment of the click
([ADR 0001](adr/0001-start-button-detection.md)). Where a Windows has no such window, UI Automation is asked, and its last
good answer is kept. A click on the button is swallowed and toggles the menu. While an
administrator window is in front the menu's hook gets no mouse event at all; the helper then swallows the click and tells the
menu. No property-changed handler is registered:
in `windows` 0.101 it corrupts the heap.

A finger tap on the button reaches no hook. It shows in the foreground window: the taskbar, then directly a window of the
system Start or of Search, with no real key or mouse button in the last second. The menu then opens; if the same tap has just
closed it, only that system window is closed. Known limit: a tap on the taskbar's search box looks the same and opens
TrueStart too.

## Tray icon

Both mouse buttons open the same menu: "Windows Start menu", which switches to it, or, while that is in use, "Return to
TrueStart"; the settings; and "Exit". The icon is grey while the system Start is in use. It is added again when a new taskbar
appears.

Every setting is in this menu, none in the panel: "Style" (the four looks, see "Aquarium", "Living light" and "BBS 90s", and "Animation", which only "Aquarium" has), "Rendering" (GPU or CPU)
and "Язык / Language", a submenu each, and "Simple menus", a mark for the look of all menus (see "Look of the menus"). A choice applies at once and is saved, also while the system Start is in use. Without a taskbar there is no icon, so the settings then wait for Explorer.

Switching keeps the menu running, but its hooks let everything pass. Both choices hold until the next sign-in, also after a
crash; a start by hand ends an exit, an install or a new block ends both
([ADR 0006](adr/0006-stepping-aside.md)). Where the system Start is blocked, a switch or an exit lifts the block first and
the return puts it back, unless somebody else is signed in. UAC asks each time; without a yes nothing changes.

## Panel

- One popup window, created at start and then only shown and hidden. Direct2D and DirectWrite on the system's acrylic. In "BBS 90s" it has
  no acrylic and opens in another order, see there; in "Aquarium" it is empty. What follows about glass and light is not true of these two.
- It takes the foreground while cloaked, before its first frame: a window first composed inactive gets solid grey instead
  of acrylic.
- While the system Start or Search is in front, Windows refuses the foreground to the menu. Every way of opening therefore
  first sends it an Esc and waits, 200 ms at most, until it is gone (measured about 20 ms).
- Over a program in full screen Explorer takes the taskbar out of the topmost windows. It brings it back when an ordinary window comes in
  front, but tool windows and topmost ones do not count, and the menu is both. So where the taskbar is not topmost (`TaskbarInfo::covered`)
  an ordinary window of 1 px that is never drawn takes the foreground just before the menu and goes when the menu closes. Median of the first
  frame there about 27 ms instead of 21. A program that is itself topmost keeps the taskbar below it, see [known issues](KNOWN_ISSUES.md).
- The render target stays alive while hidden: releasing it saves memory but makes opening slower. After a minute hidden
  the resident memory goes back to Windows.
- It opens against the work area, so under a self-hiding taskbar it stands at the edge of the screen. A new resolution or
  scaling closes an open menu.
- A click counts only if the button goes down and up on the same row. After a click that closes the menu, the second half of a
  double-click is swallowed, or it would land in the window beneath.
- A pinned program is dragged with the left button: from 8 px (at 100%) up or down on, the press is no click any more. The
  panel's model holds the new order at once; the config gets it on release. Esc, a closing menu, a lost release or a new
  model bring the old order back.
- A recent program is dragged the same way. From 20 px up on, and nearer to the pinned ones than to the first recent row, it
  moves over to them in the model and the rows are laid out anew; a release there pins it at that place. With nothing pinned
  that place is the drop zone: it shows from one row below on, and a release pins once half the row is in it. Where a release
  leads elsewhere, the program goes back.
- While the menu is open, a new program list or new usage counts wait until it closes: no row moves under the pointer. The
  first list and what the user changes in the menu show at once.
- A dark wash (0.40) over the acrylic and an opacity of 0.83 keep dimmed text at a contrast of 4.5 or more over white.
- Without "Living light", what the pointer is on, and a row whose list is open, is clearer glass: it lets 62%
  through instead of 60%, plus 11% white, with a rim of 24% white. It replaces what is under it instead of lying on top (`LIT`, `EDGE` in `draw.rs`); the menus use the same.
- GPU rendering by default, CPU on request or when the GPU target cannot be created.
- `ui/layout.rs` builds a flat list of rows; mouse, keyboard and drawing all use it.
- For screen readers the panel is one control named after the selected row.

### Aquarium

The look to start with, also for whoever comes from a version without it; `look = "aquarium"`. One window over the work area, through which the
pointer goes, shows the panel, all lists and the capsule (`ui/aqua/`, reasons in [ADR 0008](adr/0008-aquarium-window-thread-layers.md)). The
panel's window and the menus of Windows lie under it, empty, and still get pointer, keys and clicks and speak to screen readers. `ui/water.rs`
is what the UI thread knows of the glass, `ui/panel/scene.rs` and `ui/menuaqua.rs` tell it what to show.

- Glass at rest shows the live picture behind it, blurred and coloured by Windows, which is a few frames late as in every look. The capsule and
  a drop in motion bend a still copy of the screen instead, taken once per opening before the menu is seen, never saved, and wiped at closing.
- The water is dark or bright, chosen at each opening from what lies behind the panel. The live picture is limited in brightness, so white words
  keep a contrast of 4.5 also when something white appears behind an open menu.
- The capsule is on what Enter would start; where nothing is chosen there is none. A list can be read after 0.38 s and is at rest after 1 s. A click
  or a key works on a list from its first moment. The gap between a row and its list counts as the row: lists stay while the pointer is there, and a click
  or the wheel does nothing, whatever window lies beneath (`hooks::set_way`). A pointer that leaves a list takes its line along. For 0.25 s a press where a list runs back is kept from what lies beneath (`hooks::shield`).
- A list shows what lies behind the menu in the same way from the first frame that can be read until it rests, over the panel and over other lists too.
- "Animation" (`animation = "off"`) puts everything at its goal at once. Windows' own switch does not count. Three slow frames in a row do the same
  until the menu closes.
- The first frame comes after 18 ms (worst of 40: 26), the first one after the start after 28 ms, and the first one after the memory went back
  after 28 ms. At rest nothing is drawn; in motion there is a frame for each refresh, about 17% of a core at 144 Hz.
- Without a graphics card, with "Rendering: CPU", and whenever a call fails, that opening is "Living light"; the next one tries again. A glass
  that is merely late is waited for, up to 1 s in all, with nothing on the screen; after a wait in vain the next openings wait 0.1 s until one is in time.
  Meanwhile a click starts nothing, and Win presses and clicks count together, in their order. If the device is
  lost while the menu is open, the menu closes. With transparency effects off the water is opaque. A contrast theme gets the plain look, "Simple
  menus" win in the lists.
- Compared with the other looks there is one row less on some screens, because the lowest plates need 4 px more.

### Living light

`look = "light"`. `look = "frosted"` brings back the plain one, in which every pixel is as it was before. Both are drawn by the same
code. `ui/light.rs` knows which look is chosen and which is in use: a contrast theme always gets the plain one. The panel asks when it opens.

- The rim of the panel is a lens, 10 px at 100% (`ui/panel/lens.rs`). `show` copies the screen behind the menu once, when the menu has the
  keyboard but is not visible yet: earlier, letters typed at once would go to another window; later, the menu would see itself. Only the four sides are
  kept, bent on the CPU, and freed on closing. So a video behind the menu stands still in the rim.
- The first frame comes after 24 ms (worst of 40: 28); with the plain look, which copies nothing, after 10 ms (worst: 15).
- With transparency effects off, or in battery saver, there is no lens; the light stays.
- A row glows in the strongest hue of its icon, limited so that white text on it keeps a contrast of 4.9. The colour is found once, with the
  icon, and kept beside it in the cache. Controls and icons without a colour get white light.
- The light stands at the pointer, after a key at the icon. It moves with the pointer itself, not with the selection: while the pointer may be
  heading for an open list, `menus::filter` holds its movements back, and the selection stays on the old row for
  60 ms or more. The row the pointer has left
  is an ordinary row at once, and the list that is still open closes its rim there. In a list `menulook::follow` does this, in
  the panel `Panel::ahead`, which `menulook::pointer_moved` feeds.
- Towards its list the light of the open row fades on the last 64 px, so that both meet without a step in colour.
- The lists have the light and the lit edges, but no lens: glass over glass is hard to read.

### BBS 90s

`look = "bbs"`: a bulletin board of the 1990s, black, opaque, in the 16 colours of DOS and one grey for what is unavailable. The rows and their
places are those of the other looks; `ui/panel/bbs.rs` draws the panel, `ui/menubbs.rs` the lists, `ui/bbs.rs` has the colours, the font and the pictures.
"Simple menus" and a contrast theme win over it. An older TrueStart reads the value as "Living light".

- The letters are those of DOS. Nothing foreign is shipped: `vga850.fon`, `vga866.fon`, `app850.fon` and `app866.fon` of Windows are read when first
  needed and turned into an outline font in memory, a box for each run of pixels. Where they are missing or broken it is Consolas.
- The font is used in whole multiples only, the nearest to 12 px times the scaling, so its size jumps where the layout grows evenly. At 175% on a low screen
  "Выключение" is as wide as its button, and the word moves to the left (`button_text`).
- Everything begins and ends on a whole pixel, without smoothing. Letters of another font keep whole widths, or the rest of the line would leave the grid.
- Program icons become dots of 2 px (at 100%) in the 16 colours, line icons are pictures of 8 x 8 dots. The account picture keeps its colours.
- It is the fastest look. Showing a window takes Windows about 8 ms, and here they are paid when the menu closes: the closed window stays shown but
  cloaked (`Panel::stand_ready`). Opening draws one frame, uncloaks it and only then takes the foreground, which glass does not allow. First frame after
  1.6 to 2.2 ms (worst: 2.7), against 10 to 13 in the plain look on the same days; seen from another program 1.2 to 1.8 ms.
- What a cloaked window owns is cloaked too. The tray menu belongs to this window, so while it is open the closed panel is hidden the ordinary way.
- "All apps" with 97 programs is seen after 19 to 25 ms, as fast as in the plain look or faster; about one opening in twenty takes up to 41 ms. The cause
  is not known.

## Cascades and icons

A pinned folder on a share or a mapped drive counts as missing at each opening until a worker has reached it: a dead one
answers after 20 s. Its list is still read on the UI thread, so one that dies while the menu is open can freeze it once.

Popup menus are native and owner-drawn, filled when they open. A pinned folder shows at most 30 entries, the most recent
ones. A name wider than 480 px (at 100%) ends with an ellipsis. A cascade opens after the system menu delay. Over other
rows it stays open only while the pointer moves towards it, and closes 60 ms after that; the row the pointer went to then
opens its own cascade at once. None opens while the left button is down: it would swallow the click.

"Recent files" lists the 15 newest files of the pinned folders and of the folders right inside them (`catalog/recent.rs`). Windows' own
history is not used: it is off for people who do not want it, and TrueStart must not need it.

- A file counts from the later of its two dates, created or changed, so a download with an old date is new. A date more than a minute
  ahead does not count. Hidden and system files, unfinished downloads (`UNFINISHED`) and links are left out.
- A worker searches at the start and at each opening, one search at a time; what is asked for meanwhile gives one more. The list waits
  100 ms at most, then shows what the last search found: with 50,000 files in a folder it is there after 141 ms (worst of 20).
- Nothing on the network is read, also not where a pinned folder is a link to a share or lies behind one: one dead share would hold up
  the files of all folders for 20 s.
- The row stands above the folders. On a low screen the folders go first, then this row, never the rows below.

Icons are extracted on a worker, the last asked for first, and appear when ready. If one takes over a second, as on a dead
share, a new worker goes on with the rest; the late icon still shows when it comes, and is not asked for twice meanwhile.
The top level of "All apps" is requested as soon as the panel is shown and waits behind everything else. Folders there are
merged from two places and have no path of their own, so they share the plain folder icon. Icons stay cached while hidden,
512 at most. A folder cascade shows the cached ones and extracts them again for the next opening; the first open after a
new scan empties the cache, because an update may have changed an icon.

### Look of the menus

Every popup menu, also that of the tray icon, is the system's own menu dressed by `ui/menulook.rs`. So keys,
submenus and screen readers work as in any Windows menu, and each item keeps its text as the item's string for them.

- While a `Dressed` lives, a hook catches each new menu window, takes away its frame and keeps the transparency of what is drawn
  in it. What follows about glass is not true of "BBS 90s", whose lists are opaque and square, nor of "Aquarium", whose lists stay empty and are shown by the glass above them. Under it lies a window of ours with the glass (`ui/sheet.rs`): the picture behind it, blurred by DWM and coloured by the
  compositor just as DWM colours the panel, cut to the menu's outline. DWM's own acrylic can round all corners of a window or none, and
  a list needs both kinds. With transparency effects off, or in battery saver, the glass is plain dark grey; if the compositor is not
  to be had, the menus are the simple ones.
- A list is one shape with the row it opened from: beside it, top to top, else bottom to bottom, else at the edge of the screen but
  still along the whole row. Its side at the joint is straight, there is no rim between them and one around both, and the row stays
  lit while the pointer is not on another one beside it. The panel's row opens when the first row of the list is drawn, so that both
  appear together. In the right column the list lies
  on the rim of the block, and the open row reaches it (`layout::opened`). Where neither side has room the list stands alone.
- Menus open without the animation of Windows (`TPM_NOANIMATION`): it faded a list in after its row had opened. A submenu does not
  heed that flag. Where the menu animation of Windows is on, its default, a list inside a list still fades in within 0.2 s over glass
  that is there at once ([KNOWN_ISSUES.md](KNOWN_ISSUES.md)).
- Rows are drawn with Direct2D into one 32-bit buffer and copied, because the menu's own DC has no transparency. The wash
  is the panel's. The highlight is the panel's, in every look, and fills the whole row, unavailable items are 50% white.
- Drawing is on the CPU and through a WIC bitmap: "All apps" with 97 programs is seen after 23 ms (worst of 22: 32)
  and complete after 43 ms. With 54 rows the GPU took 102 ms, the CPU straight into a DC 37 ms, this way 29 ms.
- In a contrast theme, and with `menus = "simple"`, the menus are opaque with square corners: in the theme's colours, or as
  they were up to 0.2.0. A theme's grey is made for its background, so a selected unavailable item gets a frame there.
- Text and rows follow the scaling of the monitor the menu opens on and the text size set in Windows. A menu does not
  scroll sideways, so "All apps" gets smaller text, 100% at the least, where its columns would not fit on the screen. The panel follows
  neither the text size nor contrast themes.
- The power list lies exactly on its button and draws it as its last row, so that both are one shape. Its window therefore gets its place and size from the button, not from Windows, which would
  add a column for check marks and a frame of 3 px. Without the frame, which no menu has, the colour of a row reaches the edge; the rim is drawn
  on top of it. Windows still ignores the pointer on those 3 px, so a hook moves it inwards in the mouse
  messages. The highlights are red, green and amber, as light or, in the plain look, as glass that lets 45% through; in a contrast theme they
  have the theme's colour.
- With a larger text size the power list grows to the left. Where the button is narrow, on a low screen, its text shrinks to 12 px
  at the least. A choice of the last row closes the list, except within the double-click time after opening, when it opens again.
- The frame of the menus is dark thanks to two undocumented `uxtheme` functions; without them it is light.

## Program list

- The two Start Menu folders, merged, plus packaged apps. File watchers trigger a new scan. Packaged apps have no watcher:
  when the menu opens the list is read again, but only if an undocumented registry key says that one was installed, updated or
  removed since the last scan (or less than 60 s before it). If the key cannot be read, it is read again on every open.
- Recent programs are ranked by launches that lose half their weight every 30 days. A launch ages the old weight, then adds 1.
- A program with a row of its own, pinned or in the right column (`PanelModel::on_right`), does not stand among the recent ones, but its
  launches count. The default browser and editor are known by their id or by the program that a shortcut without arguments starts,
  because Windows does not name an id for every one.
- A program is identified by its AppUserModelID, else its target and arguments, else its path. Pins, usage and duplicates
  use that id. A pin starts what the list has under its id, because an update may rename the shortcut.
- Programs start through Explorer, so they are its children, as with the system Start. If a program already has a window,
  that window is shown instead.
- The menu passes its foreground right on and hides first; the call to Explorer then runs on its own thread, because it lasts
  as long as Explorer's own error box.

## Search

Matching ignores case, takes "ё" as "е" and ranks exact names, prefixes, word starts, initials ("vd" finds Virtual Desktop) and substrings, in
this order. A query is also tried as if typed on the other keyboard layout (English/Russian). Windows has no public list of
its settings pages, so ours is kept by hand. Ctrl+V and Shift+Insert paste the first line of the clipboard, up to 256
characters. The last row hands the text to File Explorer.

## Config

`%APPDATA%\TrueStart\config.toml`, one per user, written to a temporary file and then renamed. A damaged file is kept under
another name and reported.

```toml
version = 3
folder_cascade_cap = 30
render = "hardware"   # or "software"
language = "auto"     # as Windows; or "ru", "en"
menus = "glass"       # or "simple"
look = "aquarium"     # or "light", "frosted", "bbs"
animation = "on"      # or "off"; only "aquarium" moves
```

Pins and usage counts follow in the same file.

## Languages

Every text is `Text(russian, english)` in `ui/strings.rs`, so one without the other does not compile. A process sets its
language once, after it has understood its arguments and before it shows a text. The helper started with `--keys` skips this:
it reads no settings, only the file `away`. If another administrator confirms the UAC prompt, error boxes of that
elevated half and the Explorer entry follow that administrator's language.

## Install and restart

- The program lives in `Program Files\TrueStart`, where only administrators can replace it. Two scheduled tasks for the
  group Users start the menu and the helper at sign-in, for everybody ([ADR 0004](adr/0004-install-for-all-users.md)).
- A trigger every minute brings a crashed menu back, but not after "Exit": it starts the menu with `--auto`. While one runs, the new copy finds the mutex and exits at once, silently.
- A file still in use is renamed to `*.old` and deleted at the next start of Windows.
- `installer/truestart.iss` only wraps `--install`, `--block-system-start` and `--uninstall` and adds the entry in Windows
  Settings ([ADR 0005](adr/0005-public-release.md)). If the program reports an error, the setup or the uninstaller stops.
- The exe has no file description on purpose: Task Manager would show both processes under it.

## Release and site

- Push a tag `v` + the version in Cargo.toml: `release.yml` checks, builds the setup and publishes it with its SHA-256.
  The page shows that version's section of `CHANGELOG.md`; without the section or its link line nothing is published.
- Publish only what GitHub built: a local build carries the path of your user folder, and so your account name, inside the exe.
- `pages.yml` publishes `site/` together with `assets/`. The pages find the pictures only in that published folder.
- The page has one dark look and the same proportions on 1080p, 2K and 4K. It loads nothing from other sites, and works without
  scripts. Behind the glass lies an ocean, drawn by `site/ocean.js` on two canvases. In wide windows it moves for everybody, whatever
  the animation setting of the system; a button in the taskbar of the page stops it. The fish swim freely but never behind the text;
  they notice the pointer, a press sends the big one away for 8 s, and a press pops a bubble. In narrow windows, and until the script
  has loaded, the ocean stands still. `tests/site.rs` keeps both languages alike and the pages free of other sites.
- The menu on the first screen is a working copy in JavaScript with made-up folders. It starts nothing and stores nothing. It is kept
  by hand: whoever changes the look or the behaviour of the menu changes `site/menu.js` and `site/menu.css` too. Its texts are compared with
  `strings.rs`. Without scripts a picture takes its place.
- The four sections in the taskbar of the page are controls of the menu too: `menu.css` draws them, whichever look the copy shows, and
  `light.js` lights them in the colour of their icon. Until it has loaded, and without scripts, a tile only gets lighter under the mouse.
- `THIRD-PARTY-NOTICES.txt` is made by hand. After a change in Cargo.lock compare it with
  `cargo tree -e normal,no-proc-macro`. The setup puts it next to the program.

## Blocking the system Start

`--block-system-start` disables the Start package for the whole PC and leaves the marker `start-blocked`
([ADR 0003](adr/0003-blocking-the-system-start.md)). A Windows update can undo it; `--status` tells. Search is not blocked.

## Errors

One bad item is skipped, never the whole menu. What the user must know is shown in a message box, as the release build has
no console. A dead network folder is checked on a worker: the answer can take 20 s.
