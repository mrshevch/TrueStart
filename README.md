<div align="center">

<img src="assets/logo.svg" width="96" alt="">

# TrueStart

**The Start menu they took away in Windows 8 and never gave back.** Now on Windows 11, small and fast.

English · [Русский](README.ru.md) · [Website](https://mrshevch.github.io/TrueStart/)

[**Download TrueStart-Setup.exe**](https://github.com/MrShevch/TrueStart/releases/latest/download/TrueStart-Setup.exe)

Windows 11 24H2 or later, 64-bit Intel or AMD

<img src="assets/screenshots/menu-en.png" width="520" alt="The TrueStart menu: pinned and recent programs on the left, folders and tools on the right, a search field and power buttons">

</div>

Windows 8 took the Start menu away in 2012. Windows 10 and 11 brought back the name, with tiles, recommendations and web
results, but not the menu itself. TrueStart is that menu, made for Windows 11: your programs on the left, your folders and
tools on the right, everything else out of the way.

It is a native program: Rust, Win32 and Direct2D, no WebView, no XAML. It opens with the Win key and the Start button, in
English or Russian.

- **Pin programs and folders.** A pinned folder opens as a cascade, so a file is two clicks away.
- **Recent files.** The 15 newest files of your pinned folders, without the history of Windows.
- **Notes and to-dos.** Win, Tab, type, Enter: the thought is saved, as a plain file in Documents\Notes.
- **All programs in one cascading menu**, and the ones you use most right in front of you.
- **Type to search** installed programs and Windows settings. Files are handed to File Explorer.
- **Living light.** The rim of the menu bends what lies behind it like a lens, and each row glows in the colour of its icon. A
  plain dark look is one click away.
- **Light.** About 3 MB of memory once hidden for a minute.
- **The Windows Start menu can be turned off** and kept out of memory, if you want that. You can bring it back at any time.
- **One click back.** The icon near the clock switches to the Windows Start menu and back, or exits TrueStart until you sign in
  again. It can also make the translucent menus plain and opaque.
- **Nothing is sent anywhere.** No ads, no web results, no telemetry.

<table>
<tr>
<td><img src="assets/screenshots/programs-en.png" alt="All programs as a cascading menu"></td>
<td><img src="assets/screenshots/search-en.png" alt="Search results"></td>
<td><img src="assets/screenshots/notes-en.png" alt="The page of notes and to-dos"></td>
</tr>
</table>

## Install

1. Download [TrueStart-Setup.exe](https://github.com/MrShevch/TrueStart/releases/latest/download/TrueStart-Setup.exe) and open it.
2. The program is not signed, so Windows warns about an unknown publisher: choose "More info", then "Run anyway".
3. Decide whether to turn off the Windows Start menu too. The box is empty at first, and you can change your mind later.
4. Press Win.

It is installed for every user of the PC. To update, run the new setup. To remove it: Settings > Apps > Installed apps; the
Windows Start menu comes back, and your settings stay in `%APPDATA%\TrueStart\config.toml`.

## Compared with the built-in Start menu

Measured 2026-12-21 on one PC (Windows 11 Pro 26100, 4K at 200%) as private working set, the figure Task
Manager shows. Expect other numbers elsewhere.

| | TrueStart | Windows 11 Start + Search |
|---|---|---|
| Memory | about 15 MB in use, about 3 MB hidden | about 194 MB |
| Processes | 2 | 8 |
| Typed letter to results | 8 ms | 50 ms |
| CPU time per opening and closing | about 30 ms | about 145 ms |

TrueStart counts as hidden a minute after it closes. The time is the median of 8 tries. CPU time is the sum over the processes
of each menu, without the desktop's own drawing.

The memory is only won back once the system programs are blocked. Start can be turned off in the
setup or with `--block-system-start`; Search cannot yet. Without that, TrueStart runs **next to** them.

| | TrueStart | Windows 11 Start |
|---|---|---|
| Pinned programs | yes, in a list with descriptions | yes, in an icon grid |
| Pinned folders that open as a cascade | yes | no; a row of folder shortcuts |
| All programs | cascading menu, folders and Store apps | full-page list |
| Used programs | yes, by how often you launch them from the menu | "Recommended": recent apps and files |
| Recent files | yes, new and changed ones in the pinned folders | "Recommended", from the history of Windows |
| Notes and to-dos | yes, as plain files | no |
| Search | installed programs and Windows settings; files go to Explorer | programs, settings, files and the web |
| Ads and web results | none | possible |
| Recycle Bin with "Empty", Terminal, Run | in the menu | not in the menu |
| Jump lists, touch layout, account and phone panels | no | yes |
| Works without the Windows Search index | yes | partly |

## Use

- Open with the Win key or the Start button. Esc, a click outside or a second press closes it.
- Just type to search. Arrows and Enter work everywhere.
- Tab opens the notes: type and press Enter to save one, Shift+Enter to go on in the editor. Tab again goes to the to-dos, Shift+Tab back to
  the programs. Del deletes the selected note.
- Rest the pointer on a folder or on "All apps" to open its cascade.
- Right-click a program or folder to pin, unpin or move it, and the Recycle Bin to empty it.
- Drag a recent program up to the pinned ones to pin it there, or a pinned program up or down to change its place.
- Click the icon near the clock for the settings: the look, the language, GPU or CPU rendering, simple menus.
- In File Explorer, right-click a program or folder > "Show more options" > "Pin to TrueStart".

## Good to know

- **Search keeps running.** Only Start can be turned off; Windows Search cannot yet.
- **A Windows update can bring the Start menu back.** `--status` tells you; turn it off again with the command below.
- **If TrueStart is not running while Start is turned off, Win opens nothing.** Windows starts TrueStart again within a
  minute; Win+X, Win+R and Ctrl+Shift+Esc keep working.
- **Two processes are normal.** `truestart.exe` is the menu; `truestart-helper.exe` catches the Win key and clicks on Start while an
  administrator window such as Task Manager is in front. For users without administrator rights it cannot do that.
- **Notes are ordinary files.** They are not encrypted, and OneDrive takes them along if it syncs your Documents. In a `.todo` file `- ` is an
  open to-do and `+ ` a done one, so you can write lists in any editor.
- It puts no code into other programs and writes nothing under `C:\Windows`.

## Commands

In Win+R write the whole path: `"%ProgramFiles%\TrueStart\truestart.exe" --status`

| Command | Effect |
|---|---|
| `truestart.exe --show` | open or close the menu of the running instance |
| `truestart.exe --pin <path>` / `--unpin <path>` | pin or unpin a program or folder |
| `truestart.exe --install` / `--uninstall` | install to Program Files for every user of the PC, with start at sign-in and "Pin to TrueStart" in Explorer's context menu, or remove all of it, also for everybody (asks for administrator rights). Each user's settings stay. To update, run `--install` from the new build |
| `truestart.exe --block-system-start` / `--restore-system-start` | keep the system Start menu out of memory for the whole PC, or bring it back (asks for administrator rights). Needs an installed TrueStart |
| `truestart.exe --status` | say whether the system Start menu is blocked and whether a Windows update has undone it |

## Build from source

You need a stable Rust toolchain and the Windows SDK, and [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the setup.

```powershell
cargo test --lib
cargo build --release
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer\truestart.iss
```

How it works inside: [docs/architecture.md](docs/architecture.md). Why it was built this way: [docs/adr](docs/adr).
Coding agents start with [AGENT.md](AGENT.md).

## License

[MIT](LICENSE). Licenses of the libraries inside: [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
TrueStart is not affiliated with Microsoft.
