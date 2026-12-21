//! Catalog I/O: Start Menu .lnk folders, AppsFolder (packaged apps), change watchers.
//!
//! Every worker thread initialises COM itself. A failure on one item skips the item, never the scan.
//! Skipped items are only reported in debug builds.

use crate::messages::{WM_APP_CATALOG, WM_APP_DEFAULTS};
use crate::win::{from_utf16z, known_folder, post_box, pwstr_to_string, wide};
use crate::catalog::{self, Folder, RawLink, RawPackaged, Root};
use crate::config::Usage;
use crate::config::frequent;
use std::collections::{BTreeMap, HashMap};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;
use windows::ApplicationModel::AppInfo;
use windows::core::{HSTRING, Interface, PCWSTR, w};

static SCAN_RUNNING: AtomicBool = AtomicBool::new(false);
static SCAN_DIRTY: AtomicBool = AtomicBool::new(false);
static RECHECK_RUNNING: AtomicBool = AtomicBool::new(false);
/// AppsFolder item count seen by the last scan; usize::MAX until the first one.
static APPS_COUNT: AtomicUsize = AtomicUsize::new(usize::MAX);
/// Start (Unix seconds) of the last count that matched `APPS_COUNT`; 0 until the first one.
static CHECKED: AtomicI64 = AtomicI64::new(0);
/// The registry changes before AppsFolder shows the app: a count this soon after a change is not the last one.
const APPS_SETTLE_S: i64 = 60;
const WATCH_DEBOUNCE_MS: u64 = 500;
fn skip(what: &str, e: impl std::fmt::Display) {
    #[cfg(debug_assertions)]
    eprintln!("truestart: skipped {what}: {e}");
    #[cfg(not(debug_assertions))]
    let _ = (what, e);
}

/// UTF-16LE with BOM, else UTF-8 with a lossy (ANSI-ish) fallback.
pub fn decode_ini(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)).into_owned()
}

/// `key=` under `section` of a desktop.ini: Windows keeps the translated names of folders and shortcuts there.
pub fn ini_value(ini: &str, section: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case(section);
        } else if in_section
            && let Some((k, v)) = line.split_once('=')
            && k.trim().to_lowercase() == key.to_lowercase()
        {
            return Some(v.trim().to_string()).filter(|v| !v.is_empty());
        }
    }
    None
}

/// Resolves `@dll,-id` through the shell; plain text passes through.
fn resolve_indirect(name: &str) -> String {
    if !name.starts_with('@') {
        return name.to_string();
    }
    let mut buf = [0u16; 260];
    // SAFETY: buffer and source are valid for the call.
    match unsafe { SHLoadIndirectString(PCWSTR(wide(name).as_ptr()), &mut buf, None) } {
        Ok(()) => from_utf16z(&buf),
        Err(_) => name.to_string(),
    }
}

/// A name from desktop.ini; None also when its '@dll,-id' does not resolve or an ANSI file did not decode.
fn localized(ini: &str, section: &str, key: &str) -> Option<String> {
    ini_value(ini, section, key).map(|n| resolve_indirect(&n)).filter(|n| !n.starts_with('@') && !n.contains('\u{FFFD}'))
}

/// What the menu needs from a .lnk.
#[derive(Default)]
pub(crate) struct Link {
    pub target: Option<PathBuf>,
    pub args: String,
    pub aumid: Option<String>,
    pub comment: String,
}

pub(crate) fn read_link(path: &Path) -> windows::core::Result<Link> {
    // SAFETY: COM is initialised on this thread; all buffers outlive their calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(PCWSTR(wide(path).as_ptr()), STGM_READ)?;
        let mut buf = [0u16; 520];
        let target = link
            .GetPath(&mut buf, std::ptr::null_mut(), 0)
            .ok()
            .map(|_| from_utf16z(&buf))
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let aumid = link.cast::<IPropertyStore>().ok().and_then(|ps| {
            let v = ps.GetValue(&PKEY_AppUserModel_ID).ok()?;
            PropVariantToStringAlloc(&v).ok().map(pwstr_to_string).filter(|s| !s.is_empty())
        });
        let mut buf = [0u16; 1024];
        let comment = link.GetDescription(&mut buf).map_or_else(
            |_| String::new(),
            |()| resolve_indirect(&from_utf16z(&buf)),
        );
        let mut buf = [0u16; 1024];
        let args = link.GetArguments(&mut buf).map_or_else(|_| String::new(), |()| from_utf16z(&buf));
        Ok(Link { target, args, aumid, comment })
    }
}

fn scan_root(root: Root, programs: &Path, links: &mut Vec<RawLink>, names: &mut HashMap<PathBuf, String>) {
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let dir = programs.join(&rel);
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let ini = std::fs::read(dir.join("desktop.ini")).map_or_else(|_| String::new(), |b| decode_ini(&b));
        if !rel.as_os_str().is_empty()
            && let Some(n) = localized(&ini, "[.ShellClassInfo]", "LocalizedResourceName")
        {
            names.entry(rel.clone()).or_insert(n);
        }
        for e in rd.flatten() {
            let path = e.path();
            let rel_path = rel.join(e.file_name());
            // DirEntry metadata does not follow links: skip reparse points so a junction cycle cannot loop forever.
            let Ok(md) = e.metadata() else { continue };
            if md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                continue;
            }
            if md.is_dir() {
                stack.push(rel_path);
            } else {
                // Steam makes a .url for each game, ClickOnce programs an .appref-ms.
                let link = match path.extension().unwrap_or_default().to_ascii_lowercase().to_str() {
                    Some("lnk") => read_link(&path),
                    Some("url" | "appref-ms") => Ok(Link::default()),
                    _ => continue,
                };
                match link {
                    Ok(Link { target, args, aumid, comment }) => links.push(RawLink {
                        root,
                        display_name: localized(&ini, "[LocalizedFileNames]", &e.file_name().to_string_lossy())
                            .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
                        rel_path,
                        aumid,
                        target,
                        args,
                        comment,
                        full_path: path,
                    }),
                    Err(e) => skip(&path.to_string_lossy(), e),
                }
            }
        }
    }
}

/// Packaged apps: AppsFolder items whose AUMID contains `!`.
fn scan_appsfolder() -> Vec<RawPackaged> {
    let mut out = Vec::new();
    let mut total = 0;
    // SAFETY: COM is initialised on this thread.
    let r: windows::core::Result<()> = unsafe {
        (|| {
            let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
            loop {
                let mut item = [None];
                let mut got = 0;
                if items.Next(&mut item, Some(&mut got)).is_err() || got == 0 {
                    break;
                }
                let Some(item) = item[0].take() else { break };
                total += 1;
                let one = || -> windows::core::Result<Option<RawPackaged>> {
                    let aumid = pwstr_to_string(item.cast::<IShellItem2>()?.GetString(&PKEY_AppUserModel_ID)?);
                    if !aumid.contains('!') {
                        return Ok(None);
                    }
                    let name = pwstr_to_string(item.GetDisplayName(SIGDN_NORMALDISPLAY)?);
                    let comment = AppInfo::GetFromAppUserModelId(&HSTRING::from(&aumid)).and_then(|a| a.DisplayInfo()?.Description());
                    Ok(Some(RawPackaged { aumid, name, comment: comment.unwrap_or_default().to_string_lossy() }))
                };
                match one() {
                    Ok(Some(p)) => out.push(p),
                    Ok(None) => {}
                    Err(e) => skip("AppsFolder item", e),
                }
            }
            Ok(())
        })()
    };
    match r {
        Ok(()) => APPS_COUNT.store(total, Ordering::SeqCst),
        Err(e) => skip("AppsFolder", e),
    }
    out
}

/// AppsFolder item count, without reading any item property.
fn count_appsfolder() -> windows::core::Result<usize> {
    // SAFETY: COM is initialised on this thread.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut n = 0;
        loop {
            let mut item = [None];
            let mut got = 0;
            if items.Next(&mut item, Some(&mut got)).is_err() || got == 0 {
                return Ok(n);
            }
            n += 1;
        }
    }
}

/// When a packaged app was last installed, updated or removed, in Unix seconds.
fn packages_changed() -> Option<i64> {
    // Undocumented path, but reading it is far cheaper than AppsFolder; if it goes away, every show counts again.
    let path = w!(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages");
    let (mut key, mut t) = (HKEY::default(), FILETIME::default());
    // SAFETY: valid out pointers; the key is closed.
    unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_QUERY_VALUE, &mut key).ok().ok()?;
        let r = RegQueryInfoKeyW(key, None, None, None, None, None, None, None, None, None, None, Some(&mut t));
        let _ = RegCloseKey(key);
        r.ok().ok()?;
    }
    // FILETIME: 100 ns steps since 1601.
    Some(((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) / 10_000_000 - 11_644_473_600)
}

/// No packaged app came or went since the count at `checked`. A `checked` in the future means the clock was set back.
fn still_valid(changed: Option<i64>, checked: i64, now: i64) -> bool {
    checked <= now && changed.is_some_and(|c| c + APPS_SETTLE_S <= checked)
}

/// Menu open: packaged-app installs fire no file watcher, so rescan when the
/// AppsFolder count changed; it is counted only after a change in the registry. Runs on a worker; at most one check at a time.
pub fn spawn_recheck(ui: HWND) {
    if SCAN_RUNNING.load(Ordering::SeqCst) || RECHECK_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let ui = ui.0 as isize;
    std::thread::spawn(move || {
        // SAFETY: balanced with CoUninitialize below.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        // The defaults change in Settings without touching any watched folder: re-read them on every show.
        post_defaults(ui);
        let now = UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64);
        if !still_valid(packages_changed(), CHECKED.load(Ordering::SeqCst), now)
            && let Ok(n) = count_appsfolder()
        {
            if n == APPS_COUNT.load(Ordering::SeqCst) {
                CHECKED.store(now, Ordering::SeqCst);
            } else {
                spawn_scan(HWND(ui as _));
            }
        }
        if com {
            // SAFETY: this thread initialised COM.
            unsafe { CoUninitialize() };
        }
        RECHECK_RUNNING.store(false, Ordering::SeqCst);
    });
}

/// The shortcuts of both Start menu roots and the display names of their folders.
pub(crate) fn links() -> (Vec<RawLink>, HashMap<PathBuf, String>) {
    let (mut links, mut names) = (Vec::new(), HashMap::new());
    for (root, id) in [(Root::User, &FOLDERID_Programs), (Root::Common, &FOLDERID_CommonPrograms)] {
        if let Some(dir) = known_folder(id) {
            scan_root(root, &dir, &mut links, &mut names);
        }
    }
    (links, names)
}

fn scan() -> Folder {
    let (links, names) = links();
    catalog::build_tree(links, scan_appsfolder(), &names)
}

/// Resolves the default browser and editor and posts them as `WM_APP_DEFAULTS`.
fn post_defaults(ui: isize) {
    let _ = post_box(HWND(ui as _), WM_APP_DEFAULTS, crate::catalog::defaults::resolve());
}

fn post_catalog(ui: isize, tree: Folder) {
    let _ = post_box(HWND(ui as _), WM_APP_CATALOG, tree);
}

/// Worker: scan both roots and AppsFolder, then post `WM_APP_CATALOG`.
/// At most one scan runs at a time; the last posted tree always comes from the latest request.
// Protocol (all SeqCst): a requester sets DIRTY *before* trying to claim RUNNING; the worker clears RUNNING
// *then* re-reads DIRTY and re-claims RUNNING. Either the worker sees DIRTY or the requester sees RUNNING=false.
pub fn spawn_scan(ui: HWND) {
    SCAN_DIRTY.store(true, Ordering::SeqCst);
    if SCAN_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let ui = ui.0 as isize;
    std::thread::spawn(move || {
        // SAFETY: balanced with CoUninitialize below.
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        loop {
            SCAN_DIRTY.store(false, Ordering::SeqCst);
            post_catalog(ui, scan());
            post_defaults(ui);
            SCAN_RUNNING.store(false, Ordering::SeqCst);
            // Loop only if a request arrived meanwhile and nobody else took over the scan.
            if !SCAN_DIRTY.load(Ordering::SeqCst) || SCAN_RUNNING.swap(true, Ordering::SeqCst) {
                break;
            }
        }
        if com {
            // SAFETY: this thread initialised COM.
            unsafe { CoUninitialize() };
        }
    });
}

/// One thread per root: block on `ReadDirectoryChangesW`, then rescan.
// shortcut: a fixed 500 ms sleep per event batch is the only debounce and every rescan is full (no incremental diff); add both if installs make scans costly.
pub fn spawn_watchers(ui: HWND) {
    for id in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
        let Some(dir) = known_folder(id) else { continue };
        let ui_raw = ui.0 as isize;
        std::thread::spawn(move || {
            // SAFETY: handle is owned by this thread; buffer outlives each call.
            unsafe {
                let h = match CreateFileW(
                    PCWSTR(wide(&dir).as_ptr()),
                    FILE_LIST_DIRECTORY.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS,
                    None,
                ) {
                    Ok(h) => h,
                    Err(e) => return skip("watcher", e),
                };
                let mut buf = [0u32; 1024];
                let mut ret = 0u32;
                while ReadDirectoryChangesW(
                    h,
                    buf.as_mut_ptr() as _,
                    std::mem::size_of_val(&buf) as u32,
                    true,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    Some(&mut ret),
                    None,
                    None,
                )
                .is_ok()
                {
                    std::thread::sleep(std::time::Duration::from_millis(WATCH_DEBOUNCE_MS));
                    spawn_scan(HWND(ui_raw as _));
                }
                let _ = CloseHandle(h);
            }
        });
    }
}

/// First-run seed: the starter set, resolved against the catalog's app ids.
pub fn seed_usage(tree: &Folder, now_unix: i64) -> BTreeMap<String, Usage> {
    let ids: Vec<&str> = catalog::all_apps(tree).into_iter().map(|a| a.id.as_str()).collect();
    frequent::starter(&ids, now_unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16_bom(s: &str) -> Vec<u8> {
        let mut v = vec![0xFF, 0xFE];
        v.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
        v
    }

    const INI: &str = "[LocalizedFileNames]\r\nRun.lnk=Выполнить\r\n[.ShellClassInfo]\r\nLocalizedResourceName=Игры\r\n";

    #[test]
    fn scan_lists_url_and_appref_with_translated_names() {
        let d = std::env::temp_dir().join(format!("truestart-scan-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["Game.url", "Click.APPREF-MS", "Ansi.url", "notes.txt"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        std::fs::write(d.join("desktop.ini"), b"[LocalizedFileNames]\r\nGame.url=\xD0\x98\xD0\xB3\xD1\x80\xD0\xB0\r\nAnsi.url=\xC8\xE3\r\n").unwrap();
        let (mut links, mut names) = (Vec::new(), HashMap::new());
        scan_root(Root::User, &d, &mut links, &mut names);
        std::fs::remove_dir_all(&d).unwrap();
        let mut got: Vec<_> = links.iter().map(|l| l.display_name.as_str()).collect();
        got.sort();
        assert_eq!(got, ["Ansi", "Click", "Игра"]);
    }

    #[test]
    fn apps_are_counted_again_after_a_change() {
        assert!(still_valid(Some(1000), 1060, 1060));
        assert!(!still_valid(Some(1000), 1059, 2000), "counted too soon after the change");
        assert!(!still_valid(Some(1000), 1060, 1059), "clock set back");
        assert!(!still_valid(None, 1060, 2000), "key not readable");
        assert!(!still_valid(Some(1000), 0, 2000), "never counted");
    }

    #[test]
    fn decode_ini_utf16_bom() {
        assert_eq!(decode_ini(&utf16_bom(INI)), INI);
    }

    #[test]
    fn ini_value_by_section() {
        assert_eq!(ini_value(INI, "[.ShellClassInfo]", "LocalizedResourceName"), Some("Игры".to_string()));
        assert_eq!(ini_value(INI, "[LocalizedFileNames]", "RUN.lnk"), Some("Выполнить".to_string()));
        assert_eq!(ini_value(INI, "[LocalizedFileNames]", "LocalizedResourceName"), None);
    }
}
