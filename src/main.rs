#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsString;

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let cmd = truestart::cli::parse(&args);
    // The elevated helper shows no text and must not read the user's settings (ADR 0002).
    if cmd != Ok(truestart::cli::Command::Keys) {
        truestart::app::set_language();
    }
    match cmd {
        Ok(cmd) => std::process::exit(truestart::app::run(cmd)),
        Err(e) => {
            truestart::app::message(&e.to_string());
            std::process::exit(2);
        }
    }
}
