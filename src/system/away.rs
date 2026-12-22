//! Whether TrueStart has stepped aside for the system Start (ADR 0006). Holds for this sign-in only, also after a crash.

use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::PathBuf;

use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::FOLDERID_RoamingAppData;
use windows::core::PWSTR;

use crate::system::install;
use crate::ui::strings;
use crate::win::known_folder;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Active,
    /// `blocked`: the switch lifted the block of the system Start, so the return puts it back.
    Switched { blocked: bool },
    Exited,
}

const WORDS: [(Mode, &str); 3] =
    [(Mode::Switched { blocked: false }, "switched"), (Mode::Switched { blocked: true }, "switched, was blocked"), (Mode::Exited, "exited")];

fn file() -> Result<PathBuf> {
    known_folder(&FOLDERID_RoamingAppData).map(|d| d.join("TrueStart").join("away")).ok_or_else(|| Error::other(strings::NO_SYSTEM_FOLDER.get()))
}

/// What a saved mode belongs to: this sign-in and this state of the program's folder. An install or a new block changes the
/// folder, and after either of them TrueStart has to run, whoever answered UAC.
fn stamp() -> Result<String> {
    let mut p = PWSTR::null();
    let mut n = 0;
    // SAFETY: Windows allocates a WTSINFOW, which is read once and freed.
    let signed_in = unsafe {
        WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfo, &mut p, &mut n)?;
        let t = (*(p.0 as *const WTSINFOW)).LogonTime;
        WTSFreeMemory(p.0 as _);
        t
    };
    let exe = install::installed_exe()?;
    Ok(format!("{signed_in} {:?}", fs::metadata(exe.parent().unwrap()).and_then(|m| m.modified()).ok()))
}

fn parse(text: &str, stamp: &str) -> Mode {
    let word = text.split_once('\n').filter(|(_, s)| *s == stamp).map(|(w, _)| w);
    WORDS.iter().find(|(_, w)| Some(*w) == word).map_or(Mode::Active, |(m, _)| *m)
}

pub fn load() -> Mode {
    let read = || Ok::<_, Error>(parse(&fs::read_to_string(file()?)?, &stamp()?));
    read().unwrap_or(Mode::Active)
}

pub fn save(mode: Mode) -> Result<()> {
    let file = file()?;
    let Some((_, word)) = WORDS.iter().find(|(m, _)| *m == mode) else {
        return fs::remove_file(file).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) });
    };
    fs::create_dir_all(file.parent().unwrap())?;
    fs::write(file, format!("{word}\n{}", stamp()?))
}

/// Is somebody else signed in to this PC? Also true if Windows does not tell.
pub fn others_signed_in() -> bool {
    let (mut list, mut n, mut mine) = (std::ptr::null_mut(), 0, 0);
    // SAFETY: Windows allocates `n` entries, which are read and freed.
    unsafe {
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut mine).is_err() || WTSEnumerateSessionsW(None, 0, 1, &mut list, &mut n).is_err() {
            return true;
        }
        // Session 0 belongs to the services.
        let others = std::slice::from_raw_parts(list, n as usize).iter().any(|s| ![0, mine].contains(&s.SessionId) && [WTSActive, WTSDisconnected].contains(&s.State));
        WTSFreeMemory(list as _);
        others
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_holds_until_the_next_sign_in_or_install() {
        for (mode, word) in WORDS {
            assert_eq!(parse(&format!("{word}\n1 a"), "1 a"), mode);
            assert_eq!(parse(&format!("{word}\n1 a"), "2 a"), Mode::Active);
            assert_eq!(parse(&format!("{word}\n1 a"), "1 b"), Mode::Active);
        }
        assert_eq!(parse("", "1 a"), Mode::Active);
    }

    #[test]
    fn windows_tells_when_the_user_signed_in() {
        assert!(!stamp().unwrap().starts_with("0 "));
    }
}
