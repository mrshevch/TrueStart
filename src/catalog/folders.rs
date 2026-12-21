//! Folder cascade listing: filter, cap by recency, folders first.

#[derive(Debug, Clone, PartialEq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub modified: u64,
    pub hidden_or_system: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub dirs: Vec<DirEntry>,
    pub files: Vec<DirEntry>,
    pub truncated: bool,
}

pub fn arrange(entries: Vec<DirEntry>, cap: usize) -> Listing {
    let mut v: Vec<DirEntry> = entries
        .into_iter()
        .filter(|e| !e.hidden_or_system)
        .collect();
    let truncated = v.len() > cap;
    if truncated {
        v.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });
        v.truncate(cap);
    }
    let (mut dirs, mut files): (Vec<_>, Vec<_>) = v.into_iter().partition(|e| e.is_dir);
    let key = |a: &DirEntry, b: &DirEntry| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    };
    dirs.sort_by(key);
    files.sort_by(key);
    Listing {
        dirs,
        files,
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, is_dir: bool, modified: u64, hidden: bool) -> DirEntry {
        DirEntry {
            name: name.into(),
            is_dir,
            modified,
            hidden_or_system: hidden,
        }
    }

    fn names(v: &[DirEntry]) -> Vec<&str> {
        v.iter().map(|x| x.name.as_str()).collect()
    }

    #[test]
    fn dirs_then_files_sorted() {
        let l = arrange(
            vec![
                e("b.txt", false, 1, false),
                e("Zed", true, 1, false),
                e("a.txt", false, 1, false),
                e("alpha", true, 1, false),
            ],
            30,
        );
        assert_eq!(names(&l.dirs), ["alpha", "Zed"]);
        assert_eq!(names(&l.files), ["a.txt", "b.txt"]);
        assert!(!l.truncated);
    }

    #[test]
    fn hidden_skipped() {
        let l = arrange(vec![e("h", false, 1, true), e("v", false, 1, false)], 30);
        assert_eq!(names(&l.files), ["v"]);
    }

    #[test]
    fn cap_boundary() {
        let mk = |n: u64| {
            (0..n)
                .map(|i| e(&format!("f{i:02}"), false, 100 + i, false))
                .collect::<Vec<_>>()
        };
        let l = arrange(mk(30), 30);
        assert!(!l.truncated);
        assert_eq!(l.files.len(), 30);
        let l = arrange(mk(31), 30);
        assert!(l.truncated);
        assert_eq!(l.files.len(), 30);
        assert!(!names(&l.files).contains(&"f00"));
    }

    #[test]
    fn all_hidden_is_empty() {
        let l = arrange(vec![e("h", false, 1, true)], 30);
        assert!(l.dirs.is_empty() && l.files.is_empty() && !l.truncated);
    }

    #[test]
    fn cap_zero_truncates_to_empty() {
        let l = arrange(vec![e("a", false, 1, false)], 0);
        assert!(l.dirs.is_empty() && l.files.is_empty() && l.truncated);
    }

    #[test]
    fn recency_ties_break_by_name() {
        let l = arrange(vec![e("b", false, 5, false), e("a", false, 5, false)], 1);
        assert_eq!(names(&l.files), ["a"]);
        assert!(l.truncated);
    }
}
