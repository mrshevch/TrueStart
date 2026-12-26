//! The user's default browser (`http` handler) and text editor (`.txt` handler), for the right column.
use crate::catalog::Launch;
use crate::win::wide;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub struct Handler {
    pub name: String,
    pub launch: Launch,
    /// Also of an unpackaged program, if Windows names it: Firefox has none here.
    pub app_id: Option<String>,
}

/// Pure decision from what the association API returned. A packaged app id (`…!App`) wins;
/// otherwise an existing exe that is not the "Open with" picker; else nothing to show.
pub fn handler_from_parts(friendly: Option<String>, exe: Option<PathBuf>, app_id: Option<String>) -> Option<Handler> {
    let name = friendly.map(|n| n.trim().to_string()).filter(|n| !n.is_empty())?;
    let launch = match (app_id.clone().filter(|a| a.contains('!')), exe) {
        (Some(a), _) => Launch::Packaged(a),
        (None, Some(e)) if e.is_file() && !e.to_string_lossy().to_lowercase().ends_with("openwith.exe") => Launch::Link(e),
        _ => return None,
    };
    Some(Handler { name, launch, app_id })
}

/// `(browser, editor)` from the shell associations, which honour the user's per-user choice.
pub fn resolve() -> (Option<Handler>, Option<Handler>) {
    use windows::Win32::UI::Shell::*;
    let query = |assoc: &str, flags: ASSOCF, what: ASSOCSTR| -> Option<String> {
        let a = wide(assoc);
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        // SAFETY: NUL-terminated input; the buffer length is passed in `n` and updated on success.
        let hr = unsafe {
            AssocQueryStringW(flags | ASSOCF_INIT_IGNOREUNKNOWN, what, windows::core::PCWSTR(a.as_ptr()), None, Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut n)
        };
        hr.is_ok().then(|| String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1).min(buf.len())]))
    };
    let one = |assoc: &str, flags: ASSOCF| {
        handler_from_parts(
            query(assoc, flags, ASSOCSTR_FRIENDLYAPPNAME),
            query(assoc, flags, ASSOCSTR_EXECUTABLE).map(PathBuf::from),
            query(assoc, flags, ASSOCSTR_APPID),
        )
    };
    (one("http", ASSOCF_IS_PROTOCOL), one(".txt", ASSOCF_NONE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_is_none() {
        assert_eq!(handler_from_parts(None, std::env::current_exe().ok(), None), None);
        assert_eq!(handler_from_parts(Some(" ".into()), std::env::current_exe().ok(), None), None);
    }

    #[test]
    fn packaged_app_id_wins() {
        let h = handler_from_parts(Some("Блокнот".into()), std::env::current_exe().ok(), Some("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".into()));
        assert_eq!(h, Some(Handler { name: "Блокнот".into(), launch: Launch::Packaged("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".into()), app_id: Some("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".into()) }));
    }

    #[test]
    fn openwith_is_rejected() {
        assert_eq!(handler_from_parts(Some("Pick an app".into()), Some(r"C:\Windows\System32\OpenWith.exe".into()), None), None);
    }

    #[test]
    fn missing_exe_is_none() {
        assert_eq!(handler_from_parts(Some("Ghost".into()), Some(r"C:\nope\ghost.exe".into()), Some("308046B0AF4A39CB".into())), None);
    }

    #[test]
    fn existing_exe_is_link() {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(handler_from_parts(Some("Firefox".into()), Some(exe.clone()), Some("308046B0AF4A39CB".into())), Some(Handler { name: "Firefox".into(), launch: Launch::Link(exe), app_id: Some("308046B0AF4A39CB".into()) }));
    }
}
