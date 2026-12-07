use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-changed=native");
    println!("cargo:rerun-if-changed=src/devtools/metrics.cpp");
    let target = env::var("TARGET").unwrap();
    assert_eq!(
        env::var("HOST").unwrap(),
        target,
        "Hermes cross compilation is not configured yet"
    );

    let dst = cmake::Config::new("native")
        .generator("Ninja")
        .profile("Release")
        .define("CMAKE_EXPORT_COMPILE_COMMANDS", "ON")
        .build();
    // clangd discovers compilation databases in the source file's ancestors.
    if let Err(error) = fs::copy(
        dst.join("build/compile_commands.json"),
        "compile_commands.json",
    ) {
        println!("cargo:warning=could not export the editor compilation database: {error}");
    }
    // CMake knows the actual archive names and platform dependencies, including
    // ICU's installation directory and the selected C++ standard library.
    println!("cargo:rustc-link-search=native={}/lib", dst.display());
    let links = fs::read_to_string(dst.join("cargo-links.txt"))
        .expect("CMake did not install Hermes' Cargo link configuration");
    for line in links.lines() {
        println!("{line}");
    }
}
