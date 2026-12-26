//! The icon in the notification area and its menu: stepping aside for the system Start, coming back, exit (ADR 0006), and
//! every setting of the program.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::menulook::{self, Item};
use super::{light, menus, strings as s};
use crate::config::{Language, Render};
use crate::input::hooks;
use crate::messages::{WM_APP_LANGUAGE, WM_APP_LIGHT, WM_APP_MENUS, WM_APP_MODE, WM_APP_NOTES_ON, WM_APP_RENDER, WM_APP_TRAY};
use crate::notes;
use crate::system::away::{self, Mode};
use crate::system::stage2;
use crate::win::message;

/// Resource ids in truestart.rc.
const ICON: usize = 1;
const ICON_AWAY: usize = 2;

thread_local! {
    /// Enter on the icon sends its message twice: the second one comes while the menu is open.
    static OPEN: Cell<bool> = const { Cell::new(false) };
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

/// Shows the icon as things are now, or adds it: at the start, for a new taskbar, language, scaling or mode.
pub fn update(hwnd: HWND) {
    let (id, tip) = if hooks::away() { (ICON_AWAY, s::TRAY_AWAY.get()) } else { (ICON, "TrueStart") };
    // SAFETY: plain calls on our own window; Explorer keeps a copy of the icon.
    unsafe {
        // Without a taskbar this fails; the message about a new one brings us back.
        let Ok(bar) = FindWindowW(w!("Shell_TrayWnd"), None) else { return };
        let px = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(bar));
        let Ok(icon) = GetModuleHandleW(None).and_then(|h| LoadImageW(Some(h.into()), PCWSTR(id as _), IMAGE_ICON, px, px, LR_DEFAULTCOLOR)) else { return };
        let icon = HICON(icon.0);
        let mut d = NOTIFYICONDATAW { uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP, uCallbackMessage: WM_APP_TRAY, hIcon: icon, ..data(hwnd) };
        for (to, c) in d.szTip.iter_mut().zip(tip.encode_utf16()) {
            *to = c;
        }
        if !Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() && Shell_NotifyIconW(NIM_ADD, &d).as_bool() {
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
        let _ = DestroyIcon(icon);
    }
}

pub fn remove(hwnd: HWND) {
    // SAFETY: plain call; without an icon it fails harmlessly.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
    }
}

/// `popup` counts these lines: 0 the switch, 2 the look, 3 and 4 the renderer, 5 and 6 the language, 7 the simple menus, 8 the notes, 10 the exit.
fn items(first: s::Text, render: Render) -> Vec<Item> {
    let line = || Item { separator: true, ..Default::default() };
    let item = |text: s::Text, glyph, checked| Item { label: text.get().into(), glyph: Some(glyph), checked, ..Default::default() };
    let group = |title: &str, glyph, sub: &[(&str, bool)]| Item {
        label: title.into(),
        glyph: Some(glyph),
        sub: sub.iter().map(|&(label, checked)| Item { label: label.into(), checked, glyph: Some(""), ..Default::default() }).collect(),
        ..Default::default()
    };
    let (gpu, ru) = (render == Render::Hardware, s::russian());
    vec![
        item(first, "\u{E8AB}", false),
        line(),
        item(s::TRAY_LIGHT, "\u{E790}", light::chosen()),
        group(s::RENDERING.get(), "\u{E7F4}", &[(s::RENDER_GPU.get(), gpu), (s::RENDER_CPU.get(), !gpu)]),
        group(s::LANGUAGE, "\u{F2B7}", &[(s::LANGUAGE_RU, ru), (s::LANGUAGE_EN, !ru)]),
        item(s::TRAY_SIMPLE, "\u{E8FD}", menulook::simple()),
        group(s::EXPERIMENTAL.get(), "\u{F196}", &[(s::NOTES.get(), notes::on())]),
        line(),
        item(s::TRAY_EXIT, "\u{E711}", false),
    ]
}

/// The message that carries out a chosen setting; `None` for the other lines.
fn setting(n: usize) -> Option<(u32, usize)> {
    Some(match n {
        2 => (WM_APP_LIGHT, 0),
        3 => (WM_APP_RENDER, Render::Hardware as usize),
        4 => (WM_APP_RENDER, Render::Software as usize),
        5 => (WM_APP_LANGUAGE, Language::Ru as usize),
        6 => (WM_APP_LANGUAGE, Language::En as usize),
        7 => (WM_APP_MENUS, 0),
        8 => (WM_APP_NOTES_ON, !notes::on() as usize),
        _ => return None,
    })
}

/// WM_APP_TRAY: the event is in the low word of lParam, the point in wParam. `render` is the current choice.
pub fn on_message(hwnd: HWND, wp: WPARAM, lp: LPARAM, render: Render) {
    if ![WM_CONTEXTMENU, NIN_SELECT, NIN_SELECT | NINF_KEY].contains(&(lp.0 as u32 & 0xFFFF)) || OPEN.replace(true) {
        return;
    }
    let at = POINT { x: wp.0 as i16 as i32, y: (wp.0 >> 16) as i16 as i32 };
    let first = if hooks::away() { s::TRAY_RETURN } else { s::TRAY_SWITCH };
    // SAFETY: plain window calls on our own window.
    let chosen = unsafe {
        // Without the foreground a click elsewhere would not close the menu.
        let front = GetForegroundWindow();
        let _ = SetForegroundWindow(hwnd);
        let n = menus::popup(hwnd, items(first, render), TPM_RIGHTALIGN | TPM_BOTTOMALIGN, at);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        // Not after a choice that may ask: UAC comes to the front only for the program that is there.
        if n.is_none_or(|n| setting(n).is_some()) && GetForegroundWindow() == hwnd {
            let _ = SetForegroundWindow(front);
        }
        n
    };
    OPEN.set(false);
    match chosen {
        Some(0) if hooks::away() => go(hwnd, || change(Mode::Active)),
        Some(0) => go(hwnd, || change(Mode::Switched { blocked: false })),
        Some(10) => go(hwnd, || change(Mode::Exited)),
        n => {
            if let Some((msg, choice)) = n.and_then(setting) {
                // SAFETY: posting to our own window.
                let _ = unsafe { PostMessageW(Some(hwnd), msg, WPARAM(choice), LPARAM(0)) };
            }
        }
    }
}

/// On its own thread, as UAC may wait for minutes. One at a time: a choice made meanwhile is dropped.
fn go(hwnd: HWND, change: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let ui = hwnd.0 as isize;
    std::thread::spawn(move || {
        let r = change();
        BUSY.store(false, Relaxed);
        // Also when nothing changed: a declined return has to step aside again.
        // SAFETY: posting to our own window.
        let _ = unsafe { PostMessageW(Some(HWND(ui as _)), WM_APP_MODE, WPARAM(0), LPARAM(0)) };
        if let Err(e) = r {
            message(&s::failed(&e));
        }
    });
}

/// TrueStart lets go only once the system Start can open, and is back before that is blocked: somebody always answers Win.
fn change(to: Mode) -> std::io::Result<()> {
    if to != Mode::Active {
        let blocked = stage2::is_blocked()?;
        // Ok(false): UAC was declined, or the elevated half has shown its error.
        if blocked && !stage2::restore(false)? {
            return Ok(());
        }
        return away::save(if to == Mode::Exited { to } else { Mode::Switched { blocked } });
    }
    // The block is for the whole PC: another person may be using the system Start.
    if away::load() == (Mode::Switched { blocked: true }) && !away::others_signed_in() {
        hooks::set_away(false);
        if !stage2::block(false)? {
            return Ok(());
        }
    }
    away::save(Mode::Active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_of_the_menu_does_what_it_says() {
        let lines: Vec<Item> = items(s::TRAY_SWITCH, Render::Software).into_iter().flat_map(|mut i| if i.sub.is_empty() { vec![i] } else { std::mem::take(&mut i.sub) }).collect();
        let at = |label: &str| lines.iter().position(|i| i.label == label).unwrap();
        assert_eq!((at(s::TRAY_SWITCH.get()), at(s::TRAY_EXIT.get()), lines.len()), (0, 10, 11));
        for (label, msg, choice) in [
            (s::TRAY_LIGHT.get(), WM_APP_LIGHT, 0),
            (s::RENDER_GPU.get(), WM_APP_RENDER, Render::Hardware as usize),
            (s::RENDER_CPU.get(), WM_APP_RENDER, Render::Software as usize),
            (s::LANGUAGE_RU, WM_APP_LANGUAGE, Language::Ru as usize),
            (s::LANGUAGE_EN, WM_APP_LANGUAGE, Language::En as usize),
            (s::TRAY_SIMPLE.get(), WM_APP_MENUS, 0),
        ] {
            assert_eq!(setting(at(label)), Some((msg, choice)), "{label}");
        }
        assert!(lines[at(s::RENDER_CPU.get())].checked && !lines[at(s::RENDER_GPU.get())].checked);
        // Its choice depends on a switch that another test turns.
        assert_eq!(setting(at(s::NOTES.get())).unwrap().0, WM_APP_NOTES_ON);
        assert_eq!([0, 10].map(setting), [None, None]);
    }

    #[test]
    fn a_declined_change_brings_the_saved_mode_back() {
        // SAFETY: a plain hidden window of this thread and its message queue.
        unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            go(h, || Ok(()));
            let mut m = MSG::default();
            let told = (0..200).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                PeekMessageW(&mut m, Some(h), WM_APP_MODE, WM_APP_MODE, PM_REMOVE).as_bool()
            });
            assert!(told);
        }
    }
}
