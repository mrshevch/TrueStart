use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use crate::ui::strings;

#[derive(Debug, PartialEq)]
pub enum Command {
    Run,
    /// `Run` from the scheduled task: stays away after "Exit" (ADR 0006).
    Auto,
    /// The elevated helper that only watches the Win key (ADR 0002).
    Keys,
    Show,
    Pin(PathBuf),
    Unpin(PathBuf),
    BlockSystemStart { elevated: bool },
    RestoreSystemStart { elevated: bool },
    Status,
    Install { elevated: bool },
    Uninstall { elevated: bool },
}

#[derive(Debug, PartialEq)]
pub enum CliError {
    Unknown(String),
    MissingPath(&'static str),
    Conflict,
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::Unknown(a) => write!(f, "{}: {a}", strings::CLI_UNKNOWN.get()),
            CliError::MissingPath(a) => write!(f, "{} {a}", strings::CLI_MISSING_PATH.get()),
            CliError::Conflict => f.write_str(strings::CLI_CONFLICT.get()),
        }
    }
}

/// Parses command-line arguments (argv[0] excluded).
pub fn parse(args: &[OsString]) -> Result<Command, CliError> {
    let mut cmd: Option<Command> = None;
    let mut elevated = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let s = a.to_string_lossy();
        let new = match &*s {
            "--elevated" => {
                elevated = true;
                None
            }
            "--show" => Some(Command::Show),
            "--auto" => Some(Command::Auto),
            "--keys" => Some(Command::Keys),
            "--status" => Some(Command::Status),
            "--block-system-start" => Some(Command::BlockSystemStart { elevated: false }),
            "--restore-system-start" => Some(Command::RestoreSystemStart { elevated: false }),
            "--install" => Some(Command::Install { elevated: false }),
            "--uninstall" => Some(Command::Uninstall { elevated: false }),
            "--pin" => Some(Command::Pin(
                it.next().ok_or(CliError::MissingPath("--pin"))?.into(),
            )),
            "--unpin" => Some(Command::Unpin(
                it.next().ok_or(CliError::MissingPath("--unpin"))?.into(),
            )),
            _ => return Err(CliError::Unknown(s.into_owned())),
        };
        if let Some(c) = new
            && cmd.replace(c).is_some()
        {
            return Err(CliError::Conflict);
        }
    }
    match cmd {
        None if elevated => Err(CliError::Unknown("--elevated".into())),
        None => Ok(Command::Run),
        Some(c) => match (c, elevated) {
            (c, false) => Ok(c),
            (Command::BlockSystemStart { .. }, true) => Ok(Command::BlockSystemStart { elevated }),
            (Command::RestoreSystemStart { .. }, true) => {
                Ok(Command::RestoreSystemStart { elevated })
            }
            (Command::Install { .. }, true) => Ok(Command::Install { elevated }),
            (Command::Uninstall { .. }, true) => Ok(Command::Uninstall { elevated }),
            _ => Err(CliError::Unknown("--elevated".into())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<Command, CliError> {
        let v: Vec<OsString> = a.iter().map(OsString::from).collect();
        parse(&v)
    }

    #[test]
    fn no_args_is_run() {
        assert_eq!(p(&[]), Ok(Command::Run));
    }
    #[test]
    fn the_task_is_told_from_a_start_by_hand() {
        assert_eq!(p(&["--auto"]), Ok(Command::Auto));
    }
    #[test]
    fn pin_takes_path() {
        assert_eq!(
            p(&["--pin", "C:\\x\\a.lnk"]),
            Ok(Command::Pin("C:\\x\\a.lnk".into()))
        );
    }
    #[test]
    fn pin_without_path() {
        assert_eq!(p(&["--pin"]), Err(CliError::MissingPath("--pin")));
    }
    #[test]
    fn elevated_marker() {
        assert_eq!(
            p(&["--block-system-start", "--elevated"]),
            Ok(Command::BlockSystemStart { elevated: true })
        );
    }
    #[test]
    fn errors_display_readably() {
        assert_eq!(CliError::MissingPath("--pin").to_string(), "no path given for --pin");
    }
    #[test]
    fn unknown_flag() {
        assert_eq!(p(&["--nope"]), Err(CliError::Unknown("--nope".into())));
    }
    #[test]
    fn two_commands_conflict() {
        assert_eq!(p(&["--status", "--show"]), Err(CliError::Conflict));
    }
}
