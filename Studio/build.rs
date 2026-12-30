//! Attach the existing FPV Studio icon and Windows file metadata at link time.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=../assets/FPVStudio.ico");
    println!("cargo::rerun-if-changed=packaging/studio.rc");
    println!("cargo::rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let windres = env::var("WINDRES").unwrap_or_else(|_| format!("{arch}-w64-mingw32-windres"));
    let object = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("studio-res.o");
    let status = Command::new(windres)
        .args(["-i", "packaging/studio.rc", "-O", "coff", "-o"])
        .arg(&object)
        .status()
        .expect("Install LLVM-MinGW or provide a target-specific WINDRES");
    assert!(
        status.success(),
        "Building FPV Studio Windows resources failed"
    );
    println!("cargo::rustc-link-arg-bin=fpv-studio={}", object.display());
}
