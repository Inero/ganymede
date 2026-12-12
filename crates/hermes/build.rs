fn main() {
    println!("cargo:rerun-if-changed=src/ffi/CMakeLists.txt");
    println!("cargo:rerun-if-changed=src/ffi/ffi.cpp");
    println!("cargo:rerun-if-changed=src/console");

    let destination = cmake::Config::new("src/ffi").profile("Release").build();
    // Let clangd discover the actual include paths, defines, and language standard.
    // Visual Studio generators do not emit a compilation database.
    let database = destination.join("build/compile_commands.json");
    if database.exists() {
        let manifest_dir =
            std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
        if let Err(error) = std::fs::copy(&database, manifest_dir.join("compile_commands.json")) {
            println!("cargo:warning=Could not export C++ editor configuration: {error}");
        }
    }
    println!(
        "cargo:rustc-link-search=native={}",
        destination.join("lib").display()
    );
    let links = std::fs::read_to_string(destination.join("cargo-links.txt"))
        .expect("CMake did not generate Hermes link directives");
    print!("{links}");
}
