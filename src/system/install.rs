//! `--install` / `--uninstall`, for every user of the PC (ADR 0004): the copy in Program Files, the sign-in tasks and
//! the Explorer verbs.

use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, GetExitCodeProcess, INFINITE, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_System, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, SW_SHOWNORMAL, WM_CLOSE};
use windows::core::{PCWSTR, w};

use crate::system::{shellverb, stage2};
use crate::ui::strings;
use crate::win::{known_folder, wide};

/// A copy of the program under its own name, so that Task Manager tells the helper from the menu.
const HELPER: &str = "truestart-helper.exe";

/// Task name, program, arguments, privileges. The menu never runs elevated; the helper needs it to see the Win key while an
/// elevated window is in front, and does nothing else (ADR 0002).
const TASKS: [(&str, &str, &str, &str); 2] =
    [("TrueStart Keys", HELPER, "--keys", "HighestAvailable"), ("TrueStart", "truestart.exe", "--auto", "LeastPrivilege")];

/// Known folders, not %ProgramFiles% / PATH: the user's environment must not steer the elevated process.
fn folder(id: &windows::core::GUID) -> Result<PathBuf> {
    known_folder(id).ok_or_else(|| Error::other(strings::NO_SYSTEM_FOLDER.get()))
}

pub(super) fn installed_exe() -> Result<PathBuf> {
    Ok(folder(&FOLDERID_ProgramFiles)?.join("TrueStart").join("truestart.exe"))
}

fn task_xml(exe: &str, args: &str, level: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    include_str!("autostart-task.xml").replace("@ARGS@", args).replace("@LEVEL@", level).replace("@EXE@", &esc(exe))
}

/// What schtasks printed.
fn schtasks(args: &[&str]) -> Result<Vec<u8>> {
    let out = std::process::Command::new(folder(&FOLDERID_System)?.join("schtasks.exe")).args(args).creation_flags(CREATE_NO_WINDOW.0).output()?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    Err(Error::other(format!("schtasks {} ({})", args[0], out.status)))
}

/// Whether Win will open TrueStart after the next sign-in: the program is there and both its tasks are switched on.
pub(super) fn is_installed() -> Result<bool> {
    let on = |task| schtasks(&["/Query", "/TN", task, "/XML"]).is_ok_and(|xml| !String::from_utf8_lossy(&xml).contains("<Enabled>false</Enabled>"));
    Ok(installed_exe()?.exists() && TASKS.iter().all(|(task, ..)| on(task)))
}

/// Closes this session's menu and helper and waits for them: a new copy exits at once while an old one holds the mutex.
fn stop_running() -> Result<()> {
    stop(w!("TrueStart.Keys"), w!("Local\\TrueStart.Keys"))?;
    stop(w!("TrueStart.Panel"), w!("Local\\TrueStart"))
}

fn stop(class: PCWSTR, mutex: PCWSTR) -> Result<()> {
    // SAFETY: plain window and mutex calls; the handle is closed.
    unsafe {
        let Ok(hwnd) = FindWindowW(class, None) else { return Ok(()) };
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        for _ in 0..50 {
            // Not a process handle: if another administrator answered UAC, Windows refuses it. A refused mutex still exists.
            match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, mutex) {
                Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(()),
                Err(_) => {}
                Ok(h) => {
                    let _ = CloseHandle(h);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Err(Error::new(ErrorKind::TimedOut, strings::DID_NOT_CLOSE.get()))
}

/// Renames a file that cannot be deleted because it runs, here or in another user's session. The new name is never
/// used for a program, so deleting it later cannot hit a newer install.
fn move_aside(file: &Path) -> Result<PathBuf> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let old = (0..).map(|n| file.with_file_name(format!("{name}.{n}.old"))).find(|p| !p.exists()).unwrap();
    fs::rename(file, &old)?;
    Ok(old)
}

/// Puts `new` in the place of `target`. Returns the old file if it had to be moved aside; it is back in place after an error.
fn replace(new: &Path, target: &Path) -> Result<Option<PathBuf>> {
    let Err(e) = fs::rename(new, target) else { return Ok(None) };
    let Ok(old) = move_aside(target) else { return Err(e) };
    match fs::rename(new, target) {
        Ok(()) => Ok(Some(old)),
        Err(e) => fs::rename(old, target).and(Err(e)),
    }
}

fn delete_at_restart(path: &Path) -> Result<()> {
    // SAFETY: the path outlives the call.
    unsafe { Ok(MoveFileExW(PCWSTR(wide(path).as_ptr()), None, MOVEFILE_DELAY_UNTIL_REBOOT)?) }
}

/// Runs this exe again as administrator and waits. Ok(false) = the user declined UAC.
pub(super) fn elevate(arg: PCWSTR) -> Result<bool> {
    elevate_exe(&std::env::current_exe()?, arg)
}

/// The same for another program. Ok(false) also if it failed: it has shown its error itself.
fn elevate_exe(exe: &Path, arg: PCWSTR) -> Result<bool> {
    let exe = wide(exe);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: arg,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` and `exe` outlive the call; the process handle is closed.
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            return if e.code() == ERROR_CANCELLED.to_hresult() { Ok(false) } else { Err(e.into()) };
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        let r = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        r?;
        Ok(code == 0)
    }
}

/// Ok(false) = nothing more to tell the user (declined, or the elevated process reported the error).
pub fn install(elevated: bool) -> Result<bool> {
    let exe = installed_exe()?;
    if !elevated {
        if !elevate(w!("--install --elevated"))? {
            return Ok(false);
        }
        // Versions before ADR 0004 registered them per user.
        shellverb::unregister(HKEY_CURRENT_USER)?;
        return Ok(true);
    }
    let source = std::env::current_exe()?;
    let dir = exe.parent().unwrap();
    fs::create_dir_all(dir)?;
    // The running menu is closed last: the minute trigger may start one at any moment, and by then it must be the new one.
    let new = dir.join("truestart.new");
    for target in [&dir.join(HELPER), &exe] {
        fs::copy(&source, &new)?;
        if let Some(old) = replace(&new, target)? {
            // Not worth failing for: `--uninstall` deletes what is left.
            let _ = delete_at_restart(&old);
        }
    }
    // Written here, not to %TEMP%: another process of the user could swap it there before it is read.
    let xml = dir.join("truestart-task.xml");
    for (task, program, args, level) in TASKS {
        let text: Vec<u8> = task_xml(&dir.join(program).to_string_lossy(), args, level).encode_utf16().flat_map(u16::to_le_bytes).collect();
        fs::write(&xml, [&[0xFF, 0xFE], &text[..]].concat())?;
        let created = schtasks(&["/Create", "/TN", task, "/XML", &xml.to_string_lossy(), "/F"]);
        let _ = fs::remove_file(&xml);
        created?;
    }
    shellverb::register(&exe)?;
    stop_running()?;
    for (task, ..) in TASKS {
        // Through the task: with the same rights as at sign-in. The windows below tell whether it worked.
        let _ = schtasks(&["/Run", "/TN", task]);
    }
    // Longer than a minute: if another administrator answered UAC, /Run may miss this session, and the minute trigger starts them.
    for _ in 0..700 {
        // SAFETY: plain window lookups.
        if unsafe { FindWindowW(w!("TrueStart.Panel"), None).is_ok() && FindWindowW(w!("TrueStart.Keys"), None).is_ok() } {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(Error::new(ErrorKind::TimedOut, strings::DID_NOT_START.get()))
}

/// Same result as `install`. Keeps every user's config.
pub fn uninstall(elevated: bool) -> Result<bool> {
    if !elevated {
        // Put there by TrueStart-Setup.exe. It runs `--uninstall --elevated` and also removes itself and its entry in Settings.
        let setup = installed_exe()?.with_file_name("unins000.exe");
        let done = if setup.exists() { elevate_exe(&setup, w!("/VERYSILENT /NORESTART"))? } else { elevate(w!("--uninstall --elevated"))? };
        if done {
            shellverb::unregister(HKEY_CURRENT_USER)?;
        }
        return Ok(done);
    }
    // First, and nothing is removed if it fails where Start was blocked: a PC must not be left without any Start menu.
    if let Err(e) = stage2::restore(true)
        && stage2::marker()?.try_exists()?
    {
        return Err(e);
    }
    for (task, ..) in TASKS {
        if schtasks(&["/Query", "/TN", task]).is_ok() {
            schtasks(&["/Delete", "/TN", task, "/F"])?;
        }
    }
    shellverb::unregister(HKEY_LOCAL_MACHINE)?;
    stop_running()?;
    let exe = installed_exe()?;
    let dir = exe.parent().unwrap();
    if !dir.exists() {
        return Ok(true);
    }
    // Collected first: moving a file aside changes the listing. Leftovers of updates and interrupted installs go too.
    for file in fs::read_dir(dir)?.collect::<Result<Vec<_>>>()? {
        if file.file_name().to_string_lossy().starts_with("truestart") && fs::remove_file(file.path()).is_err() {
            delete_at_restart(&move_aside(&file.path())?)?;
        }
    }
    if fs::remove_dir(dir).is_err() {
        // Windows leaves it if a new install is in it by then.
        delete_at_restart(dir)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_xml_fills_and_escapes() {
        let x = task_xml(r"C:\A & B\truestart.exe", "--keys", "HighestAvailable");
        assert!(x.contains(r"<Command>C:\A &amp; B\truestart.exe</Command>"));
        assert!(!x.contains('@'));
    }

    #[test]
    fn a_running_program_is_replaced_and_put_back_on_failure() {
        let dir = std::env::temp_dir().join(format!("truestart-replace-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (exe, new) = (dir.join("a.exe"), dir.join("a.new"));
        fs::copy(folder(&FOLDERID_System).unwrap().join("cmd.exe"), &exe).unwrap();
        // It runs until its input closes.
        let mut child = std::process::Command::new(&exe).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).spawn().unwrap();
        // Taken, as by an earlier install.
        fs::write(dir.join("a.exe.0.old"), "earlier").unwrap();

        let failed = replace(&new, &exe).is_err() && exe.exists() && !dir.join("a.exe.1.old").exists();
        fs::write(&new, "new").unwrap();
        let old = replace(&new, &exe);
        let kept = fs::read(dir.join("a.exe.0.old")).unwrap();
        let now = fs::read(&exe).unwrap();
        fs::write(&new, "newer").unwrap();
        let idle = replace(&new, &exe);

        drop(child.stdin.take());
        child.wait().unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(failed);
        assert_eq!(old.unwrap(), Some(dir.join("a.exe.1.old")));
        assert_eq!((&kept[..], &now[..]), (&b"earlier"[..], &b"new"[..]));
        assert_eq!(idle.unwrap(), None);
    }
}
