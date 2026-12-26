//! The app tree: Start Menu folders and packaged apps, merged and without duplicates.

pub mod defaults;
pub mod folders;
pub mod recent;
pub mod scan;

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root {
    User,
    Common,
}

#[derive(Debug, Clone)]
pub struct RawLink {
    pub root: Root,
    /// Relative to the Programs folder, including the file name.
    pub rel_path: PathBuf,
    pub display_name: String,
    pub aumid: Option<String>,
    pub target: Option<PathBuf>,
    pub args: String,
    pub comment: String,
    pub full_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct RawPackaged {
    pub aumid: String,
    pub name: String,
    pub comment: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Launch {
    Link(PathBuf),
    Packaged(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    /// Shown under the name; None when there is none or it only repeats the name.
    pub desc: Option<String>,
    pub launch: Launch,
    /// The program behind a shortcut without arguments.
    pub exe: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Folder {
    pub name: String,
    pub folders: Vec<Folder>,
    pub apps: Vec<App>,
}

/// AUMID as is; else lowercased target, with its arguments (many shortcuts share cmd.exe); else lowercased path.
pub fn identity(aumid: Option<&str>, target: Option<&Path>, args: &str, lnk: &Path) -> String {
    match (aumid, target) {
        (Some(a), _) => a.to_string(),
        (None, Some(t)) => format!("{} {args}", t.to_string_lossy().to_lowercase()).trim_end().to_string(),
        (None, None) => lnk.to_string_lossy().to_lowercase(),
    }
}

/// The Start menu shortcut that just starts `exe`: pinning either one must give the same program.
pub fn shortcut_to(links: Vec<RawLink>, exe: &Path) -> Option<PathBuf> {
    let exe = exe.to_string_lossy().to_lowercase();
    links.into_iter().find(|l| l.args.is_empty() && l.target.as_ref().is_some_and(|t| t.to_string_lossy().to_lowercase() == exe)).map(|l| l.full_path)
}

/// First line of an app's own comment, unless it says nothing beyond the name.
fn description(comment: &str, name: &str) -> Option<String> {
    let c = comment.lines().map(str::trim).find(|l| !l.is_empty())?;
    // An '@dll,-id' that could not be resolved is not text.
    (!c.starts_with('@') && c.to_lowercase() != name.trim().to_lowercase()).then(|| c.to_string())
}

/// Build-time node: `key` is the lowercased relative path used for merging folders.
#[derive(Default)]
struct Node {
    key: String,
    folder: Folder,
    children: Vec<Node>,
}

fn display_name(rel: &Path, names: &HashMap<PathBuf, String>) -> String {
    let key = rel.to_string_lossy().to_lowercase();
    names
        .iter()
        .find(|(k, _)| k.to_string_lossy().to_lowercase() == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| {
            rel.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

fn finish(mut n: Node) -> Folder {
    let mut f = n.folder;
    f.folders = n.children.drain(..).map(finish).collect();
    f.folders.sort_by_key(|x| x.name.to_lowercase());
    f.apps.sort_by_key(|x| x.name.to_lowercase());
    f
}

pub fn build_tree(
    mut links: Vec<RawLink>,
    packaged: Vec<RawPackaged>,
    folder_names: &HashMap<PathBuf, String>,
) -> Folder {
    // Stable sort: User links first, so they win duplicates.
    links.sort_by_key(|l| l.root != Root::User);
    let linked_aumids: HashSet<String> = links.iter().filter_map(|l| l.aumid.clone()).collect();

    let mut root = Node::default();
    let mut seen = HashSet::new();
    for l in links {
        let id = identity(l.aumid.as_deref(), l.target.as_deref(), &l.args, &l.full_path);
        if !seen.insert(id.clone()) {
            continue;
        }
        let mut node = &mut root;
        let mut rel = PathBuf::new();
        let parent = l.rel_path.parent().unwrap_or(Path::new(""));
        for c in parent.components() {
            let Component::Normal(c) = c else { continue };
            rel.push(c);
            let key = rel.to_string_lossy().to_lowercase();
            let i = match node.children.iter().position(|n| n.key == key) {
                Some(i) => i,
                None => {
                    node.children.push(Node {
                        key,
                        folder: Folder {
                            name: display_name(&rel, folder_names),
                            ..Folder::default()
                        },
                        children: vec![],
                    });
                    node.children.len() - 1
                }
            };
            node = &mut node.children[i];
        }
        node.folder.apps.push(App {
            id,
            desc: description(&l.comment, &l.display_name),
            name: l.display_name,
            launch: Launch::Link(l.full_path),
            exe: l.target.filter(|_| l.args.is_empty()),
        });
    }
    for p in packaged {
        if linked_aumids.contains(&p.aumid) || !seen.insert(p.aumid.clone()) {
            continue;
        }
        root.folder.apps.push(App {
            id: p.aumid.clone(),
            desc: description(&p.comment, &p.name),
            name: p.name,
            launch: Launch::Packaged(p.aumid),
            exe: None,
        });
    }
    finish(root)
}

/// Depth-first: a folder's apps first, then its subfolders.
pub fn all_apps(root: &Folder) -> Vec<&App> {
    let mut out: Vec<&App> = root.apps.iter().collect();
    for f in &root.folders {
        out.extend(all_apps(f));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(
        root: Root,
        rel: &str,
        name: &str,
        aumid: Option<&str>,
        target: Option<&str>,
    ) -> RawLink {
        let base = if root == Root::User {
            "C:\\U\\"
        } else {
            "C:\\C\\"
        };
        RawLink {
            root,
            rel_path: PathBuf::from(rel),
            display_name: name.into(),
            aumid: aumid.map(Into::into),
            target: target.map(PathBuf::from),
            args: String::new(),
            comment: String::new(),
            full_path: PathBuf::from(format!("{base}{rel}")),
        }
    }

    fn none() -> HashMap<PathBuf, String> {
        HashMap::new()
    }

    #[test]
    fn description_skips_the_name_itself() {
        assert_eq!(description("Browse the web", "Microsoft Edge"), Some("Browse the web".into()));
        assert_eq!(description("\r\n  Line one\r\nline two", "X"), Some("Line one".into()));
        assert_eq!(description(" apple music ", "Apple Music"), None);
        assert_eq!(description("", "X"), None);
        assert_eq!(description(r"@%SystemRoot%\gone.dll,-101", "X"), None);
    }

    #[test]
    fn merges_same_folder_from_both_roots() {
        let t = build_tree(
            vec![
                link(Root::User, "Games\\a.lnk", "A", None, Some("C:\\a.exe")),
                link(Root::Common, "games\\b.lnk", "B", None, Some("C:\\b.exe")),
            ],
            vec![],
            &none(),
        );
        assert_eq!(t.folders.len(), 1);
        assert_eq!(t.folders[0].name, "Games");
        assert_eq!(t.folders[0].apps.len(), 2);
    }

    #[test]
    fn user_wins_duplicate() {
        let t = build_tree(
            vec![
                link(Root::Common, "x.lnk", "X", None, Some("C:\\x.exe")),
                link(Root::User, "x.lnk", "X", None, Some("C:\\X.EXE")),
            ],
            vec![],
            &none(),
        );
        assert_eq!(t.apps.len(), 1);
        assert_eq!(
            t.apps[0].launch,
            Launch::Link(PathBuf::from("C:\\U\\x.lnk"))
        );
    }

    #[test]
    fn arguments_make_another_program() {
        let plain = link(Root::User, "Cmd.lnk", "Cmd", None, Some("C:\\cmd.exe"));
        let node = RawLink { args: "/k node.bat".into(), ..link(Root::User, "Node.lnk", "Node", None, Some("C:\\cmd.exe")) };
        assert_eq!(build_tree(vec![node.clone(), plain.clone()], vec![], &none()).apps.len(), 2);
        assert_eq!(shortcut_to(vec![node.clone(), plain.clone()], Path::new("c:\\CMD.exe")), Some(plain.full_path));
        assert_eq!(shortcut_to(vec![node], Path::new("C:\\cmd.exe")), None);
    }

    #[test]
    fn packaged_added_at_root_unless_linked() {
        let t = build_tree(
            vec![link(Root::User, "y.lnk", "Y", Some("Y!App"), None)],
            vec![
                RawPackaged {
                    aumid: "X!App".into(),
                    name: "X".into(),
                    comment: String::new(),
                },
                RawPackaged {
                    aumid: "Y!App".into(),
                    name: "Y".into(),
                    comment: String::new(),
                },
            ],
            &none(),
        );
        let ids: Vec<_> = t.apps.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&"X!App"));
        let x = t.apps.iter().find(|a| a.id == "X!App").unwrap();
        assert_eq!(x.launch, Launch::Packaged("X!App".into()));
        assert_eq!(t.apps.iter().filter(|a| a.name == "Y").count(), 1);
    }

    #[test]
    fn sorted_folders_first_then_apps() {
        let t = build_tree(
            vec![
                link(Root::User, "b.lnk", "b", None, None),
                link(Root::User, "A.lnk", "A", None, None),
                link(Root::User, "zed\\z.lnk", "z", None, None),
                link(Root::User, "Alpha\\q.lnk", "q", None, None),
            ],
            vec![],
            &none(),
        );
        let fs: Vec<_> = t.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(fs, ["Alpha", "zed"]);
        let apps: Vec<_> = t.apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(apps, ["A", "b"]);
        let all: Vec<_> = all_apps(&t).iter().map(|a| a.name.as_str()).collect();
        assert_eq!(all, ["A", "b", "q", "z"]);
    }

    #[test]
    fn localized_folder_name_used() {
        let mut names = HashMap::new();
        names.insert(PathBuf::from("Accessories"), "Стандартные".to_string());
        let t = build_tree(
            vec![link(Root::Common, "Accessories\\n.lnk", "N", None, None)],
            vec![],
            &names,
        );
        assert_eq!(t.folders[0].name, "Стандартные");
    }

    #[test]
    fn nested_folders() {
        let t = build_tree(
            vec![link(Root::User, "A\\B\\x.lnk", "x", None, None)],
            vec![],
            &none(),
        );
        assert_eq!(t.folders[0].folders[0].name, "B");
        assert_eq!(t.folders[0].folders[0].apps.len(), 1);
    }

    #[test]
    fn identity_precedence() {
        let p = Path::new("C:\\Lnk\\A.lnk");
        assert_eq!(
            identity(Some("Id!App"), Some(Path::new("C:\\T.exe")), "", p),
            "Id!App"
        );
        assert_eq!(identity(None, Some(Path::new("C:\\T.EXE")), "", p), "c:\\t.exe");
        assert_eq!(identity(None, None, "", p), "c:\\lnk\\a.lnk");
    }
}
