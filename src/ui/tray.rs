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
use crate::config::{Animation, Language, Look, Render};
use crate::input::hooks;
use crate::messages::{WM_APP_ANIMATION, WM_APP_LANGUAGE, WM_APP_LIGHT, WM_APP_MENUS, WM_APP_MODE, WM_APP_RENDER, WM_APP_TRAY};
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

/// `popup` counts these lines: 0 the switch, 2 to 5 the look, 7 the animation, 8 and 9 the renderer, 10 and 11 the language, 12 the
/// simple menus, 14 the exit.
fn items(first: s::Text, render: Render, ru: bool) -> Vec<Item> {
    let say = |text: s::Text| if ru { text.0 } else { text.1 };
    let line = || Item { separator: true, ..Default::default() };
    let item = |text, glyph, checked| Item { label: say(text).into(), glyph: Some(glyph), checked, ..Default::default() };
    let group = |title: &str, glyph, sub: &[(&str, bool)]| Item {
        label: title.into(),
        glyph: Some(glyph),
        sub: sub.iter().map(|&(label, checked)| Item { label: label.into(), checked, glyph: Some(""), ..Default::default() }).collect(),
        ..Default::default()
    };
    let (gpu, look) = (render == Render::Hardware, light::chosen());
    let looks = [(s::TRAY_AQUARIUM, Look::Aquarium), (s::TRAY_LIGHT, Look::Light), (s::TRAY_FROSTED, Look::Frosted), (s::TRAY_BBS, Look::Bbs)];
    let mut style = group(say(s::TRAY_LOOK), "\u{E790}", &looks.map(|(text, l)| (say(text), l == look)));
    // Only this look moves.
    style.sub.extend([line(), Item { grayed: look != Look::Aquarium, ..item(s::TRAY_ANIMATION, "", light::animation() == Animation::On) }]);
    vec![
        item(first, "\u{E8AB}", false),
        line(),
        style,
        group(say(s::RENDERING), "\u{E7F4}", &[(say(s::RENDER_GPU), gpu), (say(s::RENDER_CPU), !gpu)]),
        group(s::LANGUAGE, "\u{F2B7}", &[(s::LANGUAGE_RU, ru), (s::LANGUAGE_EN, !ru)]),
        item(s::TRAY_SIMPLE, "\u{E8FD}", menulook::simple()),
        line(),
        item(s::TRAY_EXIT, "\u{E711}", false),
    ]
}

/// The mode a chosen line changes to; `None` for the other lines.
fn mode(n: usize, away: bool) -> Option<Mode> {
    match n {
        0 if away => Some(Mode::Active),
        0 => Some(Mode::Switched { blocked: false }),
        14 => Some(Mode::Exited),
        _ => None,
    }
}

/// The message that carries out a chosen setting; `None` for the other lines.
fn setting(n: usize) -> Option<(u32, usize)> {
    Some(match n {
        2 => (WM_APP_LIGHT, Look::Aquarium as usize),
        3 => (WM_APP_LIGHT, Look::Light as usize),
        4 => (WM_APP_LIGHT, Look::Frosted as usize),
        5 => (WM_APP_LIGHT, Look::Bbs as usize),
        7 => (WM_APP_ANIMATION, 0),
        8 => (WM_APP_RENDER, Render::Hardware as usize),
        9 => (WM_APP_RENDER, Render::Software as usize),
        10 => (WM_APP_LANGUAGE, Language::Ru as usize),
        11 => (WM_APP_LANGUAGE, Language::En as usize),
        12 => (WM_APP_MENUS, 0),
        _ => return None,
    })
}

/// WM_APP_TRAY: the event is in the low word of lParam, the point in wParam. `render` is the current choice. `ready` tells the closed
/// panel whether it may stand ready, see `Panel::stand_ready`.
pub fn on_message(hwnd: HWND, wp: WPARAM, lp: LPARAM, render: Render, ready: impl Fn(bool)) {
    if ![WM_CONTEXTMENU, NIN_SELECT, NIN_SELECT | NINF_KEY].contains(&(lp.0 as u32 & 0xFFFF)) || OPEN.replace(true) {
        return;
    }
    let at = POINT { x: wp.0 as i16 as i32, y: (wp.0 >> 16) as i16 as i32 };
    let first = if hooks::away() { s::TRAY_RETURN } else { s::TRAY_SWITCH };
    ready(false);
    // SAFETY: plain window calls on our own window.
    let chosen = unsafe {
        // Without the foreground a click elsewhere would not close the menu.
        let front = GetForegroundWindow();
        let _ = SetForegroundWindow(hwnd);
        let n = menus::popup(hwnd, items(first, render, s::russian()), TPM_RIGHTALIGN | TPM_BOTTOMALIGN, at);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        // Not after a choice that may ask: UAC comes to the front only for the program that is there.
        if n.is_none_or(|n| setting(n).is_some()) && GetForegroundWindow() == hwnd {
            let _ = SetForegroundWindow(front);
        }
        n
    };
    ready(true);
    OPEN.set(false);
    if let Some(to) = chosen.and_then(|n| mode(n, hooks::away())) {
        go(hwnd, move || change(to));
    } else if let Some((msg, choice)) = chosen.and_then(setting) {
        // SAFETY: posting to our own window.
        let _ = unsafe { PostMessageW(Some(hwnd), msg, WPARAM(choice), LPARAM(0)) };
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
        for ru in [false, true] {
            let say = |text: s::Text| if ru { text.0 } else { text.1 };
            let lines = |first| -> Vec<Item> { items(first, Render::Software, ru).into_iter().flat_map(|mut i| if i.sub.is_empty() { vec![i] } else { std::mem::take(&mut i.sub) }).collect() };
            let away = lines(s::TRAY_RETURN);
            assert_eq!((away[0].label.as_str(), mode(0, true)), (say(s::TRAY_RETURN), Some(Mode::Active)));
            let lines = lines(s::TRAY_SWITCH);
            let does: Vec<_> = lines.iter().enumerate().map(|(n, i)| (i.label.as_str(), mode(n, false), setting(n))).collect();
            assert_eq!(does, [
                (say(s::TRAY_SWITCH), Some(Mode::Switched { blocked: false }), None),
                ("", None, None),
                (say(s::TRAY_AQUARIUM), None, Some((WM_APP_LIGHT, Look::Aquarium as usize))),
                (say(s::TRAY_LIGHT), None, Some((WM_APP_LIGHT, Look::Light as usize))),
                (say(s::TRAY_FROSTED), None, Some((WM_APP_LIGHT, Look::Frosted as usize))),
                (say(s::TRAY_BBS), None, Some((WM_APP_LIGHT, Look::Bbs as usize))),
                ("", None, None),
                (say(s::TRAY_ANIMATION), None, Some((WM_APP_ANIMATION, 0))),
                (say(s::RENDER_GPU), None, Some((WM_APP_RENDER, Render::Hardware as usize))),
                (say(s::RENDER_CPU), None, Some((WM_APP_RENDER, Render::Software as usize))),
                (s::LANGUAGE_RU, None, Some((WM_APP_LANGUAGE, Language::Ru as usize))),
                (s::LANGUAGE_EN, None, Some((WM_APP_LANGUAGE, Language::En as usize))),
                (say(s::TRAY_SIMPLE), None, Some((WM_APP_MENUS, 0))),
                ("", None, None),
                (say(s::TRAY_EXIT), Some(Mode::Exited), None),
            ]);
            assert_eq!([8, 9, 10, 11].map(|n: usize| lines[n].checked), [false, true, ru, !ru]);
        }
    }

    #[test]
    fn only_the_look_in_use_is_marked() {
        for (look, want) in [(Look::Aquarium, 0), (Look::Light, 1), (Look::Frosted, 2), (Look::Bbs, 3)] {
            light::choose(look);
            let style = items(s::TRAY_SWITCH, Render::Hardware, false).swap_remove(2);
            assert_eq!((style.label.as_str(), (0..4).filter(|&n| style.sub[n].checked).collect::<Vec<_>>()), ("Style", vec![want]));
        }
    }

    #[test]
    fn animation_can_be_chosen_in_the_aquarium_only_and_keeps_its_tick() {
        for on in [Animation::Off, Animation::On] {
            light::animate(on);
            for look in [Look::Aquarium, Look::Light, Look::Frosted, Look::Bbs] {
                light::choose(look);
                let line = items(s::TRAY_SWITCH, Render::Hardware, false).swap_remove(2).sub.pop().unwrap();
                assert_eq!((line.label.as_str(), line.checked, line.grayed), ("Animation", on == Animation::On, look != Look::Aquarium));
            }
        }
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
