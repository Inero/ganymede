# ganymede-hermes

Run JavaScript in an embedded Hermes runtime from Rust:

```rust
use ganymede_hermes::Runtime;

async fn run_javascript() -> Result<(), ganymede_hermes::Error> {
    let mut runtime = Runtime::new().await?;
    println!("{}", runtime.evaluate("6 * 7").await?); // 42
    Ok(())
}
```

The runtime preserves globals between evaluations. Results use JavaScript's
string conversion; use `JSON.stringify(...)` to return structured data. JavaScript
exceptions become Rust errors. Each runtime is created, used, and destroyed on a
dedicated worker thread. The Rust handle can move between threads; `evaluate()`
sends the script to the worker and yields until it receives a result. Both
initialization and evaluation return futures that work with any Rust executor.
In GPUI, await them inside `cx.spawn(async |_| { ... }).detach()` so the UI
continues processing events while Hermes works.

Dropping the handle requests shutdown without waiting for the worker. Pending
work finishes before the native runtime is destroyed on its owning thread.
Dropping an evaluation future does not interrupt an already submitted script.
Scripts run sequentially on each runtime; awaiting a result also preserves errors.

`console.log(...)` writes to standard output. Arguments use JavaScript string
conversion, separated by spaces and followed by a newline:

```rust
runtime.evaluate("console.log('answer:', 6 * 7)").await?; // prints: answer: 42
```

Run the runtime checks from the workspace root:

```sh
cargo test -p ganymede-hermes
```

The first build downloads and compiles the pinned Hermes version in
`src/ffi/CMakeLists.txt`. It requires CMake 3.24+, Python 3, and a C++ toolchain:

- macOS: Xcode command line tools.
- Linux: GCC or Clang, make or Ninja, and ICU development libraries (`libicu-dev`
  on Debian/Ubuntu).
- Windows: Visual Studio C++ build tools and a Windows 10 SDK (1703+) with ICU,
  using Rust's MSVC target.

Hermes is linked statically; its build generates the internal bytecode it needs.
You do not need to install `hermes` or `hermesc` separately.

For C++ editing, run `cargo build -p ganymede-hermes` once. With Make or Ninja,
the build exports `compile_commands.json` into this crate so clangd can find the
Hermes headers and generated includes. On Windows, use the Ninja CMake generator
if your editor needs this database (`CMAKE_GENERATOR=Ninja`).

Part of [Ganymede](https://github.com/Inero/ganymede). Licensed under Apache-2.0.
