//! Compiles the icons and the manifest with windres (MinGW-w64).

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-env-changed=UNIKEY_NAME");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let compile = |rc: &str, object: &str| {
        let object = out.join(object);
        let ok = Command::new("windres").args(["-Ires", rc, "-o"]).arg(&object).status().is_ok_and(|s| s.success());
        assert!(ok, "windres failed: MinGW-w64 must be in the PATH");
        object
    };
    println!("cargo:rustc-link-arg-bins={}", compile("res/unikey.rc", "unikey.o").display());
    // gcc adds an object with this name to every program, and looks for it here first
    compile("res/manifest.rc", "default-manifest.o");
    println!("cargo:rustc-link-arg-bins=-B{}/", out.display());
}
