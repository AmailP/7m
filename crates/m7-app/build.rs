//! Every challenge file of the game (`assets/challenges/*.json`) goes into the program by its
//! name, so a race is added by adding its file (`challenge_file::BUILT_IN`).
//!
//! Windows: puts the app icon (`assets/7m.ico`) into `7m.exe` as its first icon resource,
//! so Explorer, shortcuts and the taskbar show it whether the game runs or not. Not on
//! other targets.
//!
//! The target is read from Cargo's environment, not `cfg!`: a build script runs on the
//! host, and the MinGW cross build of `scripts/package-windows.sh` runs it on macOS or
//! Linux. `winresource` finds the resource compiler (the Windows SDK's `rc.exe` for MSVC,
//! `x86_64-w64-mingw32-windres` for a MinGW build) and links the result into the `7m`
//! binary only.

use std::path::Path;

/// Writes the table of the challenge files, each its name without `.json` and its text.
fn challenges(manifest: &str) {
    let folder = Path::new(manifest).join("../../assets/challenges");
    println!("cargo:rerun-if-changed={}", folder.display());
    let files = std::fs::read_dir(&folder).expect("assets/challenges");
    let mut files: Vec<_> = files.map(|f| f.expect("a file of assets/challenges").path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    let mut out = String::from("&[\n");
    for f in files {
        let id = f.file_stem().and_then(|s| s.to_str()).expect("a plain file name");
        let path = f.to_str().expect("a UTF-8 path");
        println!("cargo:rerun-if-changed={path}");
        out += &format!("    ({id:?}, include_str!({path:?})),\n");
    }
    out += "]\n";
    let to = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("challenges.rs");
    std::fs::write(&to, out).expect("the table of the challenge files");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/7m.ico");
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    challenges(&manifest);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = Path::new(&manifest).join("../../assets/7m.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico.to_str().expect("a UTF-8 path to assets/7m.ico"));
    // The name Task Manager and the "Open with" lists show (the package name otherwise).
    res.set("ProductName", "7m");
    res.set("FileDescription", "7m");
    if let Err(e) = res.compile_for("7m") {
        panic!("could not embed the app icon in 7m.exe: {e}");
    }
}
