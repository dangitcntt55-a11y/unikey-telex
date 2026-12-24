//! Compiles the icon that Windows shows in its list of keyboards, with windres (MinGW-w64).

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=../app/res/unikey.ico");
    let object = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("uktsf.o");
    let ok = Command::new("windres").args(["-I../app/res", "res/uktsf.rc", "-o"]).arg(&object).status().is_ok_and(|s| s.success());
    assert!(ok, "windres failed: MinGW-w64 must be in the PATH");
    println!("cargo:rustc-link-arg-cdylib={}", object.display());
}
