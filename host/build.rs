use std::{env, fs, path::PathBuf};
fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../build/native-v1");
    let archives = root.join("rust-archives.txt");
    println!("cargo:rerun-if-changed={}", archives.display());
    let paths = fs::read_to_string(&archives).expect("Run bun run native before building the host");
    for path in paths.lines().filter(|line| !line.is_empty()) {
        let archive = PathBuf::from(path);
        assert!(
            archive.is_file(),
            "Missing native archive: {path}. Run bun run native"
        );
        let name = archive
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .strip_prefix("lib")
            .unwrap();
        println!(
            "cargo:rustc-link-search=native={}",
            archive.parent().unwrap().display()
        );
        println!("cargo:rustc-link-lib=static={name}");
        println!("cargo:rerun-if-changed={path}");
    }
    let target = env::var("CARGO_CFG_TARGET_OS").unwrap();
    if target == "macos" {
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=c++");
    } else {
        println!("cargo:rustc-link-lib=stdc++");
        println!("cargo:rustc-link-lib=dl");
        println!("cargo:rustc-link-lib=pthread");
        println!("cargo:rustc-link-lib=m");
        if target == "linux" {
            println!("cargo:rustc-link-lib=icui18n");
            println!("cargo:rustc-link-lib=icuuc");
            println!("cargo:rustc-link-lib=icudata");
        }
    }
    if env::var_os("CARGO_FEATURE_EMBEDDED_APP").is_some() {
        let bundle = manifest.join("../build/app/app.hbc");
        println!("cargo:rerun-if-changed={}", bundle.display());
        assert!(
            bundle.is_file(),
            "Missing app bytecode. Build the executable with bun run build"
        );
    }
}
