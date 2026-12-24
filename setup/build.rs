//! Finds the files that go into the setup program, and compiles its icon and manifest.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=res");
    for name in ["UNIKEY_FILES", "UNIKEY_SOURCES", "UNIKEY_NAME"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let root = Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).parent().unwrap().to_path_buf();
    let given = |name: &str| std::env::var_os(name).map(|p| root.join(PathBuf::from(p)));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let built = given("UNIKEY_FILES").expect("use build.bat dist: UniKeyGame.exe must be built first");
    let files = [
        ("FILE_EXE", built.join("UniKeyGame.exe")),
        ("FILE_DLL", built.join("UniKeyTSF.dll")),
        ("FILE_GUIDE", root.join("bin/HuongDan.txt")),
        ("FILE_LICENSES", root.join("setup/GiayPhep.txt")),
        ("FILE_SOURCES", given("UNIKEY_SOURCES").expect("use build.bat dist: the sources go with the program")),
    ];
    for (name, path) in files {
        assert!(path.exists(), "{} is missing", path.display());
        println!("cargo:rerun-if-changed={}", path.display());
        println!("cargo:rustc-env={name}={}", path.display());
    }
    let compile = |rc: &str, object: &str| {
        let object = out.join(object);
        let ok = Command::new("windres").args(["-Ires", "-I../app/res", rc, "-o"]).arg(&object).status().is_ok_and(|s| s.success());
        assert!(ok, "windres failed: MinGW-w64 must be in the PATH");
        object
    };
    println!("cargo:rustc-link-arg-bins={}", compile("res/setup.rc", "setup.o").display());
    // see app/build.rs
    compile("../app/res/manifest.rc", "default-manifest.o");
    println!("cargo:rustc-link-arg-bins=-B{}/", out.display());
}
