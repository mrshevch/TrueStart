# installer: guide for coding agents

`truestart.iss` is the Inno Setup script of `TrueStart-Setup.exe`.

- It only wraps `truestart.exe --install` and `--uninstall`. The real work belongs in `src/system/install.rs`, so that there
  is one implementation.
- Every text exists in Russian and English.
- The box that turns off the system Start stays unticked by default.
- Compiling is fine: `cargo build --release`, then `ISCC.exe installer\truestart.iss`. Running the setup or `unins000.exe`
  needs the user's yes: it replaces the menu they are working with.
- The version comes from `Cargo.toml` through the exe. Do not write it here.
