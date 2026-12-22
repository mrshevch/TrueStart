use std::path::PathBuf;
use std::process::Command;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", dir.join("app.manifest").display());
    // No linker-generated trustInfo: ours is the only one.
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");

    println!("cargo:rerun-if-changed=truestart.rc");
    for icon in ["truestart", "tray", "tray-away"] {
        println!("cargo:rerun-if-changed=assets/{icon}.ico");
    }
    let res = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("truestart.res");
    let var = |name: &str| std::env::var(format!("CARGO_PKG_VERSION{name}")).unwrap();
    let mut rc = Command::new(rc_exe());
    rc.arg("/nologo").arg(format!("/dVERSION=\"{}\"", var("")));
    for part in ["MAJOR", "MINOR", "PATCH"] {
        rc.arg(format!("/d{part}={}", var(&format!("_{part}"))));
    }
    assert!(rc.arg("/fo").arg(&res).arg("truestart.rc").status().unwrap().success(), "rc.exe failed");
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

/// The newest resource compiler of the Windows SDK, which the MSVC linker needs anyway.
/// shortcut: only the default SDK folder, read the registry when somebody has it elsewhere.
fn rc_exe() -> PathBuf {
    let bin = PathBuf::from(std::env::var("ProgramFiles(x86)").unwrap()).join(r"Windows Kits\10\bin");
    let found = std::fs::read_dir(&bin).into_iter().flatten().flatten().map(|d| d.path().join(r"x64\rc.exe")).filter(|p| p.exists()).max();
    found.unwrap_or_else(|| panic!("no Windows SDK (rc.exe) in {}", bin.display()))
}
