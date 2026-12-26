//! Recent files: the newest ones in the pinned folders and one level below. Windows keeps a history of opened files too,
//! but only where the user allows it.

use std::cmp::Reverse;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};

use crate::config::PinnedFolder;
use crate::win::{com_thread, is_network};

/// As many as the Start menus of XP to 7 showed.
const COUNT: usize = 15;
/// Browsers and Office write to these until a file is complete.
const UNFINISHED: [&str; 4] = ["crdownload", "part", "partial", "tmp"];

#[derive(Clone, Debug, PartialEq)]
pub struct RecentFile {
    pub path: PathBuf,
    /// The name of its folder, as shown.
    pub folder: String,
}

struct Search {
    /// Whose files `found` holds.
    folders: Vec<PinnedFolder>,
    found: Option<Vec<RecentFile>>,
    /// Asked for since the running search began.
    again: bool,
    running: bool,
}

static SEARCH: Mutex<Search> = Mutex::new(Search { folders: Vec::new(), found: None, again: false, running: false });
static DONE: Condvar = Condvar::new();

/// Looks for the files anew on a worker, one search at a time. `label` names a folder.
pub fn refresh(folders: Vec<PinnedFolder>, label: fn(&PinnedFolder) -> String) {
    let mut s = SEARCH.lock().unwrap();
    if s.folders != folders {
        s.found = None;
        s.folders = folders;
    }
    s.again = true;
    if std::mem::replace(&mut s.running, true) {
        return;
    }
    com_thread(move || {
        let mut s = SEARCH.lock().unwrap();
        while std::mem::take(&mut s.again) {
            let folders = s.folders.clone();
            drop(s);
            let notes = if crate::notes::on() { crate::notes::folder().unwrap_or_default() } else { PathBuf::new() };
            let found = search(&folders, &notes, label);
            s = SEARCH.lock().unwrap();
            if s.folders == folders {
                s.found = Some(found);
            }
        }
        s.running = false;
        DONE.notify_all();
    });
}

/// The newest first; waits up to 100 ms for a running search, then takes what the last one found. `None`: none has ended yet.
pub fn latest() -> Option<Vec<RecentFile>> {
    let s = SEARCH.lock().unwrap();
    DONE.wait_timeout_while(s, Duration::from_millis(100), |s| s.running).unwrap().0.found.clone()
}

/// `notes` is left out: the menu has a page for them. Empty while it has none.
fn search(folders: &[PinnedFolder], notes: &Path, label: fn(&PinnedFolder) -> String) -> Vec<RecentFile> {
    let mut found = Vec::new();
    let other = |p: &Path| p.to_string_lossy().to_lowercase() != notes.to_string_lossy().to_lowercase();
    // A dead share answers after 20 s.
    for f in folders.iter().filter(|f| other(&f.path) && !reaches_network(&f.path)) {
        for sub in read(&f.path, &mut found).into_iter().filter(|p| other(p)) {
            read(&sub, &mut found);
        }
    }
    let named = |dir: &Path| {
        let pinned = folders.iter().find(|f| f.path == dir);
        label(&pinned.cloned().unwrap_or_else(|| PinnedFolder { path: dir.into(), name: None }))
    };
    found.into_iter().map(|(_, path)| RecentFile { folder: path.parent().map(named).unwrap_or_default(), path }).collect()
}

/// Whether the folder is on a share, also through a link in its path. From the top, so that nothing behind such a link is asked.
fn reaches_network(path: &Path) -> bool {
    let mut p = PathBuf::new();
    path.components().any(|c| {
        p.push(c);
        is_network(&p) || std::fs::read_link(&p).is_ok_and(|to| network_target(&to.to_string_lossy()))
    })
}

fn network_target(to: &str) -> bool {
    let to = to.strip_prefix(r"\\?\").unwrap_or(to);
    to.starts_with(r"UNC\") || is_network(Path::new(to))
}

/// Adds the files of `dir` to the newest ones and returns its folders. Links are neither: they may lead to a dead share.
fn read(dir: &Path, found: &mut Vec<(SystemTime, PathBuf)>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return dirs };
    // A file saved during the search counts, one from a camera with a wrong clock does not.
    let limit = SystemTime::now() + Duration::from_secs(60);
    for e in entries.flatten() {
        let Ok(md) = e.metadata() else { continue };
        if md.file_attributes() & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 {
            continue;
        }
        let path = e.path();
        if md.is_dir() {
            dirs.push(path);
        } else if md.is_file() && !path.extension().is_some_and(|x| UNFINISHED.iter().any(|u| x.eq_ignore_ascii_case(u))) {
            // A download may keep the old date of change.
            let time = [md.created(), md.modified()].into_iter().flatten().filter(|t| *t <= limit).max().unwrap_or(UNIX_EPOCH);
            found.push((time, path));
            // A folder of 50,000 files must not leave its names in memory.
            if found.len() > 1000 {
                keep_newest(found);
            }
        }
    }
    keep_newest(found);
    dirs
}

fn keep_newest(found: &mut Vec<(SystemTime, PathBuf)>) {
    let name = |p: &Path| p.to_string_lossy().to_lowercase();
    found.sort_by_cached_key(|(t, p)| (Reverse(*t), name(p)));
    // A folder may be pinned together with one inside it.
    found.dedup_by(|a, b| name(&a.1) == name(&b.1));
    found.truncate(COUNT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File, FileTimes};
    use std::os::windows::fs::FileTimesExt;

    #[test]
    fn only_a_link_to_a_share_leads_to_the_network() {
        let got = [r"\\?\UNC\server\share", r"\\server\share", r"\\?\C:\Data", r"C:\Data", r"..\Data"].map(network_target);
        assert_eq!(got, [true, true, false, false, false]);
    }

    #[test]
    fn the_newest_files_of_the_folders_and_one_level_below() {
        let root = std::env::temp_dir().join(format!("truestart-recent-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(r"sub\deep\er")).unwrap();
        fs::create_dir_all(root.join("Notes")).unwrap();
        let day = |n: u64| SystemTime::now() - Duration::from_secs(n * 86400);
        let ahead = SystemTime::now() + Duration::from_secs(365 * 86400);
        let file = |name: &str, created, modified| {
            let f = File::create(root.join(name)).unwrap();
            f.set_times(FileTimes::new().set_created(created).set_modified(modified)).unwrap();
        };
        file("changed.txt", day(9), day(1));
        file(r"Notes\milk.txt", day(0), day(0));
        file("download.zip", day(2), day(900));
        file(r"sub\below.txt", day(3), day(3));
        file("camera.jpg", day(4), ahead);
        file(r"sub\deep\er\too deep.txt", day(0), day(0));
        for x in UNFINISHED {
            file(&format!("a.{}", x.to_uppercase()), day(0), day(0));
        }
        for n in 0..20 {
            file(&format!("old{n:02}.txt"), day(100 + n), day(100 + n));
        }
        let pinned = |p: PathBuf, name: Option<&str>| PinnedFolder { path: p, name: name.map(String::from) };
        // The subfolder is pinned as well: no file twice.
        let folders = [pinned(root.clone(), Some("Root")), pinned(root.join("Notes"), None), pinned(root.join("SUB"), None), pinned(root.join("missing"), None)];
        let found = search(&folders, &root.join("notes"), |f| f.name.clone().unwrap_or_else(|| f.path.file_name().unwrap().to_string_lossy().to_lowercase()));
        let shown: Vec<_> = found.iter().map(|f| (f.path.file_name().unwrap().to_str().unwrap(), &*f.folder)).collect();
        assert_eq!(shown[..5], [("changed.txt", "Root"), ("download.zip", "Root"), ("below.txt", "sub"), ("camera.jpg", "Root"), ("old00.txt", "Root")]);
        assert_eq!(shown.len(), COUNT);
        fs::remove_dir_all(&root).unwrap();
    }
}
