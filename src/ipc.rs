//! Forwarding a command to the running instance over WM_COPYDATA. Everything received is untrusted.

use std::path::{Path, PathBuf};

use crate::catalog;
use crate::catalog::scan;
use crate::cli::Command;
use crate::config::{Config, PinnedFolder, PinnedProgram};
use crate::config::pins::{self, PinKind};

/// `dwData` of our WM_COPYDATA ("TST1"); anything else is not ours.
pub const MAGIC: usize = 0x5453_5431;
/// Longest accepted payload; a path is at most 32 K UTF-16 units but real ones are far shorter.
pub const MAX_LEN: usize = 8192;

/// UTF-8 `"<verb>\0<path>"`. `None` for commands that are not forwarded or paths that are not UTF-8.
pub fn encode(cmd: &Command) -> Option<Vec<u8>> {
    let (verb, path) = match cmd {
        Command::Show => ("show", ""),
        Command::Pin(p) => ("pin", p.to_str()?),
        Command::Unpin(p) => ("unpin", p.to_str()?),
        _ => return None,
    };
    Some(format!("{verb}\0{path}").into_bytes())
}

pub fn decode(bytes: &[u8]) -> Option<Command> {
    if bytes.len() > MAX_LEN {
        return None;
    }
    let (verb, path) = std::str::from_utf8(bytes).ok()?.split_once('\0')?;
    if path.contains('\0') {
        return None;
    }
    // Drive letters only: a UNC path (also written //host) would stall the UI thread on SMB and leak NTLM to a remote host.
    let abs = || (Path::new(path).is_absolute() && path.as_bytes()[1] == b':').then(|| path.into());
    match verb {
        "show" if path.is_empty() => Some(Command::Show),
        "pin" => abs().map(Command::Pin),
        "unpin" => abs().map(Command::Unpin),
        _ => None,
    }
}

/// An .exe picked in Explorer becomes its Start menu shortcut, if it has one.
fn in_menu(p: &Path) -> PathBuf {
    catalog::shortcut_to(scan::links().0, p).unwrap_or_else(|| p.into())
}

/// Catalog identity of a pinned program, so a pin matches the same app in the catalog and Frequent.
fn id_of(p: &Path) -> String {
    let l = scan::read_link(p).unwrap_or_default(); // an .exe is no link: its path is the identity
    catalog::identity(l.aumid.as_deref(), l.target.as_deref(), &l.args, p)
}

/// Applies a decoded Pin/Unpin to the config; true when it changed.
pub fn apply(cfg: &mut Config, cmd: &Command) -> bool {
    match cmd {
        Command::Pin(p) => match pins::classify(p, p.is_dir()) {
            Some(PinKind::Folder) => pins::pin_folder(cfg, PinnedFolder { path: p.clone(), name: None }),
            Some(PinKind::Program) => {
                let p = &in_menu(p);
                let target = p.to_string_lossy().into_owned();
                let name = p.file_stem().map_or_else(|| target.clone(), |s| s.to_string_lossy().into_owned());
                pins::pin_program(cfg, PinnedProgram { id: id_of(p), name, target })
            }
            None => false,
        },
        Command::Unpin(p) => pins::unpin(cfg, &id_of(&in_menu(p))) || pins::unpin(cfg, &p.to_string_lossy().to_lowercase()),
        _ => false,
    }
}

/// Sends the payload to the running instance's window; true when it accepted it.
pub fn send(bytes: &[u8]) -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA};
    use windows::core::w;
    // SAFETY: the struct and payload outlive the synchronous send; the receiver only reads them.
    unsafe {
        let Ok(hwnd) = FindWindowW(w!("TrueStart.Panel"), None) else { return false };
        let cds = COPYDATASTRUCT { dwData: MAGIC, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut _ };
        let mut res = 0usize;
        let ok = SendMessageTimeoutW(hwnd, WM_COPYDATA, WPARAM(0), LPARAM(&cds as *const _ as isize), SMTO_ABORTIFHUNG, 2000, Some(&mut res));
        ok.0 != 0 && res == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for c in [Command::Show, Command::Pin("C:\\Пример\\a b.lnk".into()), Command::Unpin("C:\\x\\y".into())] {
            assert_eq!(decode(&encode(&c).unwrap()), Some(c));
        }
        assert_eq!(encode(&Command::Status), None);
    }

    #[test]
    fn decode_rejects_junk() {
        for b in [&b""[..], b"pin", b"pin\0rel\\a.exe", b"pin\0", b"show\0C:\\a", b"nope\0", b"pin\0C:\\a\0b", b"pin\0\\\\host\\s\\a.exe", b"pin\0//host/s/a.exe", &[0xff, 0, 0x43]] {
            assert_eq!(decode(b), None, "{b:?}");
        }
        assert_eq!(decode(&vec![b'a'; MAX_LEN + 1]), None);
    }

    #[test]
    fn apply_pin_and_unpin_program() {
        let mut cfg = Config::default();
        let p = Command::Pin("C:\\Apps\\Tool.EXE".into());
        assert!(apply(&mut cfg, &p));
        assert!(!apply(&mut cfg, &p));
        assert_eq!(cfg.pinned_programs[0].name, "Tool");
        assert!(apply(&mut cfg, &Command::Unpin("C:\\Apps\\Tool.EXE".into())));
        assert!(cfg.pinned_programs.is_empty());
        assert!(!apply(&mut cfg, &Command::Pin("C:\\Apps\\notes.txt".into())));
    }
}
