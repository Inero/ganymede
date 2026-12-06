# ganymede

React gpui desktop framework

The native host uses the published GPUI 0.2.2 crate. This release creates the
platform application with `gpui::Application::new()`; the separate
`gpui_platform` crate shown in Zed's `main` branch is not needed.

## Run the native host

Install dependencies with your preferred package manager, then run Vite alongside
the native host:

```sh
npm run dev
# or: pnpm run dev / yarn run dev / bun run dev
```

The dev script starts Cargo as a background shell job and Vite in the foreground.
Close the native window to stop the host and press Ctrl+C to stop Vite.
Node.js is required; Bun is optional. Vite serves TypeScript modules on demand; it does not execute
`index.ts` as a background Node.js script. The GPUI host is not yet connected to Vite.
You can also run each separately with the `dev:ts` and `dev:host` scripts.

Install stable Rust. On macOS, install and launch Xcode with the macOS components
and Metal toolchain, then select it with:

```sh
sudo xcode-select --switch /Applications/Xcode.app/Contents/Developer
```

From the repository root:

```sh
cargo run --manifest-path host/Cargo.toml --locked
```

This opens an 800 × 600 Ganymede window. Closing the window quits the host.
The first build compiles GPUI and its dependencies and can take several minutes.

To check the host without launching a window:

```sh
cargo check --manifest-path host/Cargo.toml --locked
```
