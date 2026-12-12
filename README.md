# Ganymede

A React/GPUI desktop framework in its initial scaffolding stage. Currently the
native playground renders the original GPUI `test` view. Vite serves the
JavaScript bundle separately; the native runtime bridge is future work.

## Layout

```text
apps/playground/       Native executable, Vite config, and JavaScript entry
  platforms/main.rs    Shared native executable entry point
crates/core/           ganymede: public entry crate and GPUI startup
crates/hermes/         Embedded Hermes JavaScript runtime
crates/bridge/         JavaScript-to-native bridge scaffold
crates/mac/            macOS platform scaffold
crates/win/            Windows platform scaffold
crates/linux/          Linux platform scaffold
crates/renderer/       Existing GPUI root view
packages/vite-plugin/  @ganymede/vite-plugin: JavaScript bundle tooling
Cargo.toml            Rust workspace membership and shared package metadata
Cargo.lock            One lockfile for all Rust crates
package.json          Bun workspaces and repository commands
bun.lock              One lockfile for all JS packages
turbo.json            Task orchestration (Turborepo)
```

`ganymede-hermes` and `ganymede-bridge` are available through `ganymede::hermes`
and `ganymede::bridge`. Hermes can evaluate JavaScript from Rust; see
[`crates/hermes/README.md`](crates/hermes/README.md) for usage and build prerequisites.
The platform scaffolds are exposed as `ganymede::mac`,
`ganymede::win`, or `ganymede::linux` on the corresponding target OS. These crates
have no platform implementation yet.
Each Rust crate declares its own dependencies and versions in its `Cargo.toml`,
using relative paths for local crates. JS dependencies use `workspace:*`.
Apps depend on `ganymede` in `crates/core`, which provides `run` and re-exports
the current `Ganymede` view from the renderer crate. The playground uses
`ganymede = { path = "../../crates/core" }` in its dependencies.
Cargo owns the Rust dependency graph; Turborepo builds JS packages in dependency
order and invokes Cargo once per workspace task. Rust tasks are not cached by
Turbo: Cargo manages its own incremental artifacts under the root `target/`.

## Development

Install Bun 1.4.5, Rust 1.100 or newer (edition 2024), and, on macOS, Xcode with
the Metal toolchain. GPUI 0.3.0 requires Rust 1.100 or newer. Update an existing
Rust installation with `rustup update stable`, or `brew upgrade rust` if you
installed Rust through Homebrew. Select Xcode if needed:

```sh
sudo xcode-select --switch /Applications/Xcode.app/Contents/Developer
```

From the repository root:

```sh
bun install --frozen-lockfile
bun run dev
```

This builds the local Vite plugin and starts the playground's Vite server.
Run the native playground separately with `bun run dev:host`. Its shared entry
point is `apps/playground/platforms/main.rs`; the per-platform entry files are
currently empty scaffolding. The first native build can take several minutes.
There is no native runtime bridge or Rust file watcher yet.

To run only the native executable:

```sh
bun run dev:host
# or
cargo run -p ganymede-playground --profile dev --locked
```

After editing the Vite plugin, rebuild it with
`bun run --filter @ganymede/vite-plugin build` and restart development.

## Checks

```sh
bun run build         # JS and Rust builds (JS currently requires hermesc)
bun run build:rust    # Native workspace only, using the release profile
bun run check         # TypeScript and Cargo checks
bun run test:rust     # Cargo tests
# bun run test also runs JS tests; none are currently present.
bun run lint          # Rust Clippy, warnings treated as errors
bun run format:check  # Rust formatting
```

The Vite build produces a JavaScript bundle and currently requests Hermes
bytecode, which requires `hermesc` on PATH. The Vite plugin is being left as-is.
The Rust build produces the native executable under `target/release/`.
`dev:host` uses the `dev` profile. Both profiles are configured in the root
`Cargo.toml`; Cargo ignores profile settings in workspace member manifests.
