#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsString;

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    truestart::app::set_language();
    match truestart::cli::parse(&args) {
        Ok(cmd) => std::process::exit(truestart::app::run(cmd)),
        Err(e) => {
            truestart::app::message(&e.to_string());
            std::process::exit(2);
        }
    }
}
