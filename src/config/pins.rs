use crate::config::{Config, PinnedFolder, PinnedProgram};
use std::path::Path;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum PinKind {
    Program,
    Folder,
}

pub fn classify(path: &Path, is_dir: bool) -> Option<PinKind> {
    if is_dir {
        return Some(PinKind::Folder);
    }
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    matches!(ext.as_str(), "exe" | "lnk").then_some(PinKind::Program)
}

fn folder_key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

pub fn pin_program(cfg: &mut Config, p: PinnedProgram) -> bool {
    if cfg.pinned_programs.iter().any(|x| x.id == p.id) {
        return false;
    }
    cfg.pinned_programs.push(p);
    true
}

pub fn pin_folder(cfg: &mut Config, f: PinnedFolder) -> bool {
    let k = folder_key(&f.path);
    if cfg.pinned_folders.iter().any(|x| folder_key(&x.path) == k) {
        return false;
    }
    cfg.pinned_folders.push(f);
    true
}

/// The pin with this program id or folder path.
fn find(cfg: &Config, key: &str) -> Option<(PinKind, usize)> {
    if let Some(i) = cfg.pinned_programs.iter().position(|p| p.id == key) {
        return Some((PinKind::Program, i));
    }
    let k = key.to_lowercase();
    cfg.pinned_folders.iter().position(|f| folder_key(&f.path) == k).map(|i| (PinKind::Folder, i))
}

pub fn unpin(cfg: &mut Config, key: &str) -> bool {
    match find(cfg, key) {
        Some((PinKind::Program, i)) => drop(cfg.pinned_programs.remove(i)),
        Some((PinKind::Folder, i)) => drop(cfg.pinned_folders.remove(i)),
        None => return false,
    }
    true
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Dir {
    Up,
    Down,
}

fn shift<T>(v: &mut [T], i: usize, dir: Dir) -> bool {
    let j = match dir {
        Dir::Up if i > 0 => i - 1,
        Dir::Down if i + 1 < v.len() => i + 1,
        _ => return false,
    };
    v.swap(i, j);
    true
}

pub fn move_pin(cfg: &mut Config, key: &str, dir: Dir) -> bool {
    match find(cfg, key) {
        Some((PinKind::Program, i)) => shift(&mut cfg.pinned_programs, i, dir),
        Some((PinKind::Folder, i)) => shift(&mut cfg.pinned_folders, i, dir),
        None => false,
    }
}

/// Moves a program to the place `to` among the pinned ones, or pins it there; the others keep their order.
pub fn place_program(cfg: &mut Config, p: PinnedProgram, to: usize) {
    let v = &mut cfg.pinned_programs;
    let p = v.iter().position(|x| x.id == p.id).map_or(p, |i| v.remove(i));
    v.insert(to.min(v.len()), p);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn prog(id: &str) -> PinnedProgram {
        PinnedProgram {
            id: id.into(),
            name: id.into(),
            target: id.into(),
        }
    }
    fn folder(p: &str) -> PinnedFolder {
        PinnedFolder {
            path: PathBuf::from(p),
            name: None,
        }
    }

    #[test]
    fn classify_cases() {
        assert_eq!(classify(Path::new("a.EXE"), false), Some(PinKind::Program));
        assert_eq!(classify(Path::new("b.lnk"), false), Some(PinKind::Program));
        assert_eq!(classify(Path::new("c.txt"), false), None);
        assert_eq!(classify(Path::new("dir"), true), Some(PinKind::Folder));
    }

    #[test]
    fn pin_twice_is_noop() {
        let mut c = Config::default();
        assert!(pin_program(&mut c, prog("a")));
        assert!(!pin_program(&mut c, prog("a")));
        assert_eq!(c.pinned_programs.len(), 1);
        assert!(pin_folder(&mut c, folder("C:/Docs")));
        assert!(!pin_folder(&mut c, folder("c:/docs")));
        assert_eq!(c.pinned_folders.len(), 1);
    }

    #[test]
    fn unpin_removes() {
        let mut c = Config::default();
        pin_program(&mut c, prog("a"));
        pin_folder(&mut c, folder("C:/Docs"));
        assert!(unpin(&mut c, "a"));
        assert!(unpin(&mut c, "c:/DOCS"));
        assert!(!unpin(&mut c, "a"));
        assert!(c.pinned_programs.is_empty() && c.pinned_folders.is_empty());
    }

    #[test]
    fn move_up_down_and_edges() {
        let mut c = Config::default();
        for id in ["a", "b", "c"] {
            pin_program(&mut c, prog(id));
        }
        let ids = |c: &Config| {
            c.pinned_programs
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<_>>()
        };
        assert!(!move_pin(&mut c, "a", Dir::Up));
        assert!(!move_pin(&mut c, "c", Dir::Down));
        assert!(!move_pin(&mut c, "zz", Dir::Up));
        assert!(move_pin(&mut c, "c", Dir::Up));
        assert_eq!(ids(&c), ["a", "c", "b"]);
        assert!(move_pin(&mut c, "a", Dir::Down));
        assert_eq!(ids(&c), ["c", "a", "b"]);
        place_program(&mut c, prog("c"), 2);
        assert_eq!(ids(&c), ["a", "b", "c"]);
        place_program(&mut c, prog("c"), 0);
        assert_eq!(ids(&c), ["c", "a", "b"]);
        place_program(&mut c, prog("c"), 9); // others were unpinned meanwhile
        assert_eq!(ids(&c), ["a", "b", "c"]);
        place_program(&mut c, prog("new"), 1);
        assert_eq!(ids(&c), ["a", "new", "b", "c"]);
    }
}
