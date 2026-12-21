//! Blocking the system Start through the status of its package (ADR 0003).

use std::fs;
use std::io::{Error, ErrorKind, Result};
use std::path::PathBuf;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows::ApplicationModel::Package;
use windows::Management::Deployment::{PackageManager, PackageStatus};
use windows::core::{HSTRING, h, w};

use crate::system::install;
use crate::ui::strings;

/// Whether the menu offers to restore Start. Asked again by `refresh` each time the menu opens.
pub static BLOCKED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, PartialEq)]
pub enum Status {
    Off,
    Blocked,
    /// The block was asked for, but a Windows update installed a package without it.
    Undone,
}

fn classify(marker: bool, disabled: &[bool]) -> Status {
    match (!disabled.is_empty() && disabled.iter().all(|d| *d), marker) {
        (true, _) => Status::Blocked,
        (false, true) => Status::Undone,
        (false, false) => Status::Off,
    }
}

/// Remembers that the block was asked for.
pub(super) fn marker() -> Result<PathBuf> {
    Ok(install::installed_exe()?.with_file_name("start-blocked"))
}

fn manager() -> Result<PackageManager> {
    static COM: Once = Once::new();
    // Once per process, for whichever thread asks. If it fails, the call below reports it.
    COM.call_once(|| { let _ = windows::core::init_mta(); });
    Ok(PackageManager::new()?)
}

/// Full name of every Start package on the PC and whether it is disabled. Administrators only.
fn every() -> Result<Vec<(HSTRING, bool)>> {
    read(manager()?.FindPackagesByPackageFamilyName(family())?)
}

fn family() -> &'static HSTRING {
    h!("Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy")
}

fn read(found: impl IntoIterator<Item = Package>) -> Result<Vec<(HSTRING, bool)>> {
    found.into_iter().map(|p| Ok((p.Id()?.FullName()?, p.Status()?.Disabled()?))).collect()
}

/// Blocks or unblocks one package. The status afterwards decides, not the answer of the call.
fn set(name: &HSTRING, disabled: bool) -> Result<()> {
    let m = manager()?;
    let r = if disabled { m.SetPackageStatus(name, PackageStatus::Disabled) } else { m.ClearPackageStatus(name, PackageStatus::Disabled) };
    if every()?.iter().all(|(n, d)| n != name || *d == disabled) {
        return Ok(());
    }
    r?;
    Err(Error::other(strings::start_unchanged(&name.to_string_lossy())))
}

/// Tries every package even if one fails; the first error is the result.
fn unblock_all(names: &[HSTRING], set: impl Fn(&HSTRING, bool) -> Result<()>) -> Result<()> {
    names.iter().map(|n| set(n, false)).fold(Ok(()), Result::and)
}

/// All packages and the marker, or nothing: a failure takes back what this run blocked.
fn block_all(names: &[HSTRING], set: impl Fn(&HSTRING, bool) -> Result<()>, mark: impl FnOnce() -> Result<()>) -> Result<()> {
    let Err(e) = names.iter().try_for_each(|n| set(n, true)).and_then(|()| mark()) else { return Ok(()) };
    match unblock_all(names, set) {
        Ok(()) => Err(e),
        Err(undo) => Err(Error::other(strings::start_half_blocked(&e, &undo))),
    }
}

/// `--block-system-start`. Same result as `install::install`.
pub fn block(elevated: bool) -> Result<bool> {
    if !elevated {
        return install::elevate(w!("--block-system-start --elevated"));
    }
    if !install::is_installed()? {
        return Err(Error::other(strings::START_NEEDS_INSTALL.get()));
    }
    let found = every()?;
    if found.is_empty() {
        return Err(Error::new(ErrorKind::NotFound, strings::START_NOT_FOUND.get()));
    }
    let marker = marker()?;
    let open: Vec<_> = found.into_iter().filter(|(_, disabled)| !disabled).map(|(name, _)| name).collect();
    block_all(&open, set, || fs::write(marker, []))?;
    Ok(true)
}

/// `--restore-system-start`. Same result as `install::install`.
pub fn restore(elevated: bool) -> Result<bool> {
    if !elevated {
        return install::elevate(w!("--restore-system-start --elevated"));
    }
    let blocked: Vec<_> = every()?.into_iter().filter(|(_, disabled)| *disabled).map(|(name, _)| name).collect();
    unblock_all(&blocked, set)?;
    match fs::remove_file(marker()?) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(true),
    }
}

/// `--status`. Without administrator rights only the user's own package can be asked.
pub fn status() -> Result<Status> {
    let found = every().or_else(|_| read(manager()?.FindPackagesByUserSecurityIdPackageFamilyName(h!(""), family())?))?;
    let disabled: Vec<_> = found.into_iter().map(|(_, d)| d).collect();
    Ok(classify(marker()?.exists(), &disabled))
}

/// Updates `BLOCKED`; an unanswered question keeps the last answer. For a worker thread.
pub fn refresh() {
    if let Ok(s) = status() {
        BLOCKED.store(s == Status::Blocked, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn status_matrix() {
        assert_eq!(classify(false, &[]), Status::Off);
        assert_eq!(classify(false, &[false]), Status::Off);
        assert_eq!(classify(true, &[true]), Status::Blocked);
        assert_eq!(classify(false, &[true]), Status::Blocked); // blocked by hand, no marker
        assert_eq!(classify(true, &[false]), Status::Undone);
        assert_eq!(classify(true, &[true, false]), Status::Undone); // an update added a version
    }

    /// Runs `block_all` on packages a, b, c; returns the result and what is blocked afterwards.
    fn run(fails: fn(&str, bool) -> bool, mark: Result<()>) -> (Result<()>, Vec<String>) {
        let blocked = RefCell::new(Vec::new());
        let set = |n: &HSTRING, on: bool| {
            let n = n.to_string_lossy();
            if fails(&n, on) {
                return Err(Error::other(n));
            }
            blocked.borrow_mut().retain(|b| *b != n);
            if on {
                blocked.borrow_mut().push(n);
            }
            Ok(())
        };
        let r = block_all(&["a".into(), "b".into(), "c".into()], set, || mark);
        (r, blocked.into_inner())
    }

    #[test]
    fn block_is_all_or_nothing() {
        let (r, blocked) = run(|_, _| false, Ok(()));
        assert!(r.is_ok() && blocked == ["a", "b", "c"]);
        let (r, blocked) = run(|n, on| n == "b" && on, Ok(()));
        assert!(r.unwrap_err().to_string() == "b" && blocked.is_empty());
        let (r, blocked) = run(|_, _| false, Err(Error::other("marker")));
        assert!(r.unwrap_err().to_string() == "marker" && blocked.is_empty());
        // The undo fails for one: the others are still let go, and the message carries both errors.
        let (r, blocked) = run(|n, on| n == "a" && !on, Err(Error::other("marker")));
        let e = r.unwrap_err().to_string();
        assert!(e.contains("marker") && e.contains("--restore-system-start") && blocked == ["a"]);
    }

    #[test]
    fn status_can_be_read_without_administrator_rights() {
        status().unwrap();
    }
}
