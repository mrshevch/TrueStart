//! The saved state (config.toml): pins, usage counts and options; atomic load and save.

pub mod frequent;
pub mod pins;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub folder_cascade_cap: usize,
    pub pinned_programs: Vec<PinnedProgram>,
    pub pinned_folders: Vec<PinnedFolder>,
    pub usage: BTreeMap<String, Usage>,
    pub render: Render,
    pub language: Language,
    pub menus: Menus,
    pub look: Look,
    pub animation: Animation,
}

/// Direct2D render target type. Hardware falls back to software if creation fails.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Render {
    Software,
    // Unknown values mean hardware, so a typo never makes the whole config corrupt.
    #[default]
    #[serde(other)]
    Hardware,
}

/// Look of the popup menus.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Menus {
    /// Opaque and square, as up to 0.2.0.
    Simple,
    // Also what an unknown value means, for the same reason as in `Render`.
    #[default]
    #[serde(other)]
    Glass,
}

/// Look of the panel, and of the menus that are not simple.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Plain dark acrylic, as up to 0.2.0.
    Frosted,
    /// A bulletin board of the 1990s: black, 16 colours, the pixel font of DOS.
    Bbs,
    /// "Living light".
    Light,
    // Also what an unknown value means, for the same reason as in `Render`.
    #[default]
    #[serde(other)]
    Aquarium,
}

/// Does the look "Aquarium" move? Windows' own setting is not asked: some want only this menu to move.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Animation {
    Off,
    // Also what an unknown value means, for the same reason as in `Render`.
    #[default]
    #[serde(other)]
    On,
}

/// Language of the menu and its messages.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ru,
    En,
    // As Windows. Also what an unknown value means, for the same reason as in `Render`.
    #[default]
    #[serde(other)]
    Auto,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct PinnedProgram {
    pub id: String,
    pub name: String,
    pub target: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct PinnedFolder {
    pub path: PathBuf,
    pub name: Option<String>,
}

/// `count`: the launches as they weighed at `last_launch` (unix seconds). Versions up to 0.1.1 wrote whole numbers.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(default)]
pub struct Usage {
    pub count: f64,
    pub last_launch: i64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: 3,
            folder_cascade_cap: 30,
            pinned_programs: Vec::new(),
            pinned_folders: Vec::new(),
            usage: BTreeMap::new(),
            render: Render::default(),
            language: Language::default(),
            menus: Menus::default(),
            look: Look::default(),
            animation: Animation::default(),
        }
    }
}

pub fn first_run(standard: Vec<PathBuf>) -> Config {
    Config { pinned_folders: standard.into_iter().map(|path| PinnedFolder { path, name: None }).collect(), ..Config::default() }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

#[derive(Debug, PartialEq)]
pub enum LoadOutcome {
    Loaded(Config),
    Missing,
    Corrupt { backup: PathBuf },
}

fn parse(text: &[u8]) -> Option<Config> {
    // Invalid UTF-8 counts as corrupt too.
    let t = std::str::from_utf8(text).ok().filter(|t| !t.trim().is_empty())?; // zero-length file = post-crash artifact
    toml::from_str(t).ok()
}

/// The language alone. Unlike `load` it leaves a corrupt file where it is, for the menu to report.
pub fn language(path: &Path) -> Language {
    std::fs::read(path).ok().and_then(|b| parse(&b)).map_or(Language::Auto, |c| c.language)
}

pub fn load(path: &Path, now_unix: i64) -> io::Result<LoadOutcome> {
    let text = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(LoadOutcome::Missing),
        Err(e) => return Err(e),
    };
    match parse(&text) {
        Some(cfg) => Ok(LoadOutcome::Loaded(cfg)),
        None => {
            let backup = with_suffix(path, &format!(".bad-{now_unix}"));
            std::fs::rename(path, &backup)?;
            Ok(LoadOutcome::Corrupt { backup })
        }
    }
}

pub fn save(path: &Path, cfg: &Config) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(cfg).map_err(io::Error::other)?;
    let tmp = with_suffix(path, ".tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?; // flush before rename so a crash can't leave an empty config
    drop(f);
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A folder that is deleted when the test ends.
    struct Tmp(PathBuf);

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tmp() -> Tmp {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!(
            "truestart-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }

    #[test]
    fn defaults_match_spec() {
        let c = Config::default();
        assert_eq!(
            (c.version, c.folder_cascade_cap),
            (3, 30)
        );
        assert!(c.pinned_programs.is_empty() && c.pinned_folders.is_empty());
    }

    #[test]
    fn first_run_pins_standard_folders_in_order() {
        let c = first_run(vec!["C:/d".into(), "C:/dl".into()]);
        let paths: Vec<_> = c.pinned_folders.iter().map(|f| f.path.clone()).collect();
        assert_eq!(paths, [PathBuf::from("C:/d"), PathBuf::from("C:/dl")]);
    }

    #[test]
    fn roundtrip() {
        let d = tmp();
        let p = d.0.join("config.toml");
        let mut c = first_run(vec!["D".into(), "L".into()]);
        c.pinned_programs.push(PinnedProgram {
            id: "a".into(),
            name: "A".into(),
            target: "t".into(),
        });
        c.usage.insert(
            "a".into(),
            Usage {
                count: 3.0,
                last_launch: 1700000000,
            },
        );
        save(&p, &c).unwrap();
        assert_eq!(load(&p, 0).unwrap(), LoadOutcome::Loaded(c));
    }

    #[test]
    fn missing_file() {
        assert_eq!(
            load(&tmp().0.join("nope.toml"), 0).unwrap(),
            LoadOutcome::Missing
        );
    }

    #[test]
    fn corrupt_is_backed_up() {
        let d = tmp();
        let p = d.0.join("config.toml");
        std::fs::write(&p, "not = [toml").unwrap();
        let expect = PathBuf::from(format!("{}.bad-1700000000", p.display()));
        assert_eq!(
            load(&p, 1700000000).unwrap(),
            LoadOutcome::Corrupt {
                backup: expect.clone()
            }
        );
        assert!(expect.exists());
        assert!(!p.exists());
    }

    #[test]
    fn empty_file_is_corrupt() {
        for (i, body) in ["", "  \n"].into_iter().enumerate() {
            let d = tmp();
            let p = d.0.join("config.toml");
            std::fs::write(&p, body).unwrap();
            let expect = PathBuf::from(format!("{}.bad-{i}", p.display()));
            assert_eq!(
                load(&p, i as i64).unwrap(),
                LoadOutcome::Corrupt {
                    backup: expect.clone()
                }
            );
            assert!(expect.exists());
            assert!(!p.exists());
        }
    }

    #[test]
    fn missing_fields_take_defaults() {
        let d = tmp();
        let p = d.0.join("config.toml");
        std::fs::write(&p, "version = 1\n").unwrap();
        match load(&p, 0).unwrap() {
            LoadOutcome::Loaded(c) => assert_eq!(c.folder_cascade_cap, 30),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn unknown_fields_ignored() {
        let d = tmp();
        let p = d.0.join("config.toml");
        // [stage2] was written by versions up to 2026-12-21.
        std::fs::write(&p, "version = 3\nfuture = 1\n[[pinned_programs]]\nid = \"a\"\n[usage.a]\ncount = 3\n[stage2]\nenabled = false\n").unwrap();
        match load(&p, 0).unwrap() {
            LoadOutcome::Loaded(c) => assert_eq!((c.pinned_programs[0].id.as_str(), c.usage["a"].count), ("a", 3.0)),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn the_chosen_look_is_kept_and_anything_else_is_the_aquarium() {
        for (text, want) in [("version = 3\n", Look::Aquarium), ("look = \"light\"\n", Look::Light), ("look = \"frosted\"\n", Look::Frosted), ("look = \"bbs\"\n", Look::Bbs), ("look = \"nonsense\"\n", Look::Aquarium)] {
            assert_eq!(parse(text.as_bytes()).unwrap().look, want, "{text}");
        }
        for look in [Look::Frosted, Look::Bbs, Look::Light, Look::Aquarium] {
            let c = Config { look, ..Default::default() };
            assert_eq!(parse(toml::to_string(&c).unwrap().as_bytes()).unwrap(), c);
        }
    }

    #[test]
    fn animation_is_on_until_it_is_turned_off() {
        for (text, want) in [("version = 3\n", Animation::On), ("animation = \"off\"\n", Animation::Off), ("animation = \"slow\"\n", Animation::On)] {
            assert_eq!(parse(text.as_bytes()).unwrap().animation, want, "{text}");
        }
        let c = Config { animation: Animation::Off, ..Default::default() };
        assert_eq!(parse(toml::to_string(&c).unwrap().as_bytes()), Some(c));
    }

    #[test]
    fn simple_menus_are_kept_and_anything_else_is_the_new_look() {
        for (text, want) in [("version = 3\n", Menus::Glass), ("menus = \"simple\"\n", Menus::Simple), ("menus = \"round\"\n", Menus::Glass)] {
            assert_eq!(parse(text.as_bytes()).unwrap().menus, want, "{text}");
        }
        let c = Config { menus: Menus::Simple, ..Default::default() };
        assert_eq!(parse(toml::to_string(&c).unwrap().as_bytes()), Some(c));
    }

    #[test]
    fn what_is_left_of_the_experiments_does_no_harm() {
        let pins = "[[pinned_programs]]\nid = \"a\"\n[usage.a]\ncount = 3\n";
        for text in ["[experimental]\n", "[experimental]\nfuture = 1\n", "[experimental]\nnotes = true\n", "[experimental]\nnotes = \"yes\"\n", "[experimental]\nnotes = 1\n", "[experimental.notes]\non = true\n", "experimental = true\n"] {
            let c = parse(format!("{text}{pins}").as_bytes()).expect(text);
            assert_eq!((c.pinned_programs.len(), c.usage.len()), (1, 1), "{text}");
            assert!(!toml::to_string_pretty(&c).unwrap().contains("experimental"), "{text}");
        }
    }

    #[test]
    fn render_choice() {
        let d = tmp();
        let p = d.0.join("config.toml");
        for (text, want) in [
            ("version = 1\n", Render::Hardware),
            ("render = \"software\"\n", Render::Software),
            ("render = \"hardware\"\n", Render::Hardware),
            ("render = \"gpu\"\n", Render::Hardware), // a typo must not wipe the pins
        ] {
            std::fs::write(&p, text).unwrap();
            match load(&p, 0).unwrap() {
                LoadOutcome::Loaded(c) => assert_eq!(c.render, want, "{text}"),
                o => panic!("{text}: {o:?}"),
            }
        }
    }

    #[test]
    fn language_choice() {
        let d = tmp();
        let p = d.0.join("config.toml");
        for (text, want) in [
            ("version = 3\n", Some(Language::Auto)), // written before the option existed
            ("language = \"ru\"\n", Some(Language::Ru)),
            ("language = \"en\"\n", Some(Language::En)),
            ("language = \"de\"\n", Some(Language::Auto)),
            ("not = [toml", None),
        ] {
            std::fs::write(&p, text).unwrap();
            assert_eq!(parse(text.as_bytes()).map(|c| c.language), want, "{text}");
            assert_eq!(language(&p), want.unwrap_or_default(), "{text}");
        }
        assert!(p.exists()); // asking for the language does not move a corrupt file
    }

    #[test]
    fn save_leaves_no_tmp() {
        let d = tmp();
        let p = d.0.join("sub").join("config.toml");
        save(&p, &Config::default()).unwrap();
        assert!(p.exists());
        assert!(!PathBuf::from(format!("{}.tmp", p.display())).exists());
    }
}
