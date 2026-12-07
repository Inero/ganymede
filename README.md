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

The dev script starts the Vite dev server and Rust host independently. The native
window opens with an empty Hermes runtime and does not require JavaScript, a URL,
or a running Vite server. These commands live in `package.json`; there is no custom
dev runner or Vite middleware. Vite serves the root `index.ts` on demand at
`http://localhost:5173/index.ts`. Development does not run `vite build`, write
`dist`, or bundle the app into one script. Loading a script is optional.
Closing the native host or pressing Ctrl+C stops the development processes.
Node.js is required; Bun is optional. You can also run Vite and the host in
separate terminals with `dev:ts` and `dev:host`.

Press **r** while the native window is focused to load or reload JavaScript from
`http://localhost:5173/index.ts`. Each successful reload creates a fresh Hermes
runtime, resetting JavaScript globals. The dedicated JavaScript thread fetches
and evaluates the script. Failures appear in the window and terminal and leave
the previous runtime intact. Set
`GANYMEDE_JS_URL` before launching to use another URL. An explicit `--url` takes
priority and remains the source for subsequent reloads.

With `--url`, the entry also runs at host startup. The Vite dev server resolves
static imports and uses Rolldown to serve each requested module as CommonJS.
Hermes loads those modules with a fresh module cache on each reload. Dynamic
imports, browser APIs, and HMR are outside this development loader's scope.
The Vite port is configured in `vite.config.ts`.

To execute a URL without opening a window:

```sh
npm run dev:ts
# In another terminal:
cargo run --manifest-path host/Cargo.toml --locked --no-default-features -- --eval http://localhost:5173/index.ts
```

Use `--url <http(s)://url>` to open the GPUI window and start loading a remote
bundle on the JavaScript thread. `--eval` accepts either a local script path or an
HTTP(S) URL, prints the result, and exits with an error on failure. Stack traces
use the script URL. HTTP fetches have a 30-second timeout. `console.log/info` write to stdout and `console.warn/error` to stderr;
arguments use JavaScript string conversion (no browser object inspector or `%s`
formatting).

To build a bundle on disk and serve it separately:

```sh
npm run build       # dist/ganymede.js
npm run preview     # http://127.0.0.1:4173/ganymede.js
```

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

The window includes a live **Devtools · Performance** panel, implemented in
`host/src/devtools/`. It shows GPUI render FPS, host resident memory (RSS),
JavaScript thread heartbeats per second, and Hermes heap usage in MiB, refreshed
every half second. Host RSS includes the JavaScript heap; memory is shared by the
process and cannot be attributed to individual threads. The JavaScript rate counts
frame heartbeats serviced by the JS thread, since there is no JS renderer yet.
Only one heartbeat can be pending during a slow script or reload. The panel
requests continuous animation frames while the window is visible; heap values
remain at the last sample while the JS thread is busy. GPUI FPS counts root-view
render calls, rather than GPU presentation completions. Hermes heap usage counts
allocated GC heap bytes (including objects awaiting collection), excluding native
allocations and external backing stores.

## Step 1: embedded Hermes V1

The host now embeds Hermes V1 in the Rust process through a small C++ JSI
bridge. It pins the `260318099.0.0-stable` engine to commit
`45f7a283d93e173d809c86772d3360f30b3aab32`, with a SHA-256 verified source archive.
Cargo downloads and builds it automatically on the first build. The same Rust
wrapper and C++ bridge build natively on macOS, Linux, and Windows (MSVC).
CMake selects the native archives and platform libraries for Cargo. Cross
compilation is not configured; build on the operating system you are targeting.

Install CMake (3.24+), Ninja, and Python 3 alongside the Rust/Xcode requirements:

```sh
brew install cmake ninja python
cargo run --manifest-path host/Cargo.toml --locked
```

On Debian/Ubuntu, install the Hermes build dependencies with:

```sh
sudo apt-get install build-essential cmake ninja-build libicu-dev libssl-dev pkg-config python3
```

On Windows, install stable Rust with the MSVC toolchain, Visual Studio 2022 Build
Tools with the Desktop development with C++ workload and a recent Windows 10/11
SDK, CMake (3.24+), Ninja, and Python 3. Run Cargo from an x64 Native Tools Command
Prompt for VS 2022 with those tools on `PATH`. This Hermes revision can use the
Windows SDK's built-in ICU; Linux uses the system ICU development package.

To build and test just the Hermes integration on any of the three platforms,
without GPUI's windowing/graphics dependencies:

```sh
cargo test --manifest-path host/Cargo.toml --locked --no-default-features
cargo run --manifest-path host/Cargo.toml --locked --no-default-features -- --eval http://localhost:5173/index.ts
```

The `desktop` feature is enabled by default and adds GPUI. Building the windowed
app also requires GPUI's platform dependencies; installing the Hermes prerequisites
alone is enough for the commands above. `.github/workflows/hermes.yml` runs the
runtime tests and headless script command on macOS, Linux, and Windows.

Desktop startup creates an empty Hermes runtime on the dedicated JavaScript
thread. The window sends reload requests and receives results over channels. `host/src/hermes.rs`
provides `Hermes::new()` and `evaluate(source, source_url)`, returning the script's
completion value as a string or a JavaScript error with its stack trace. Runtime
state persists between evaluations, and the wrapper stays on its creating thread.
The engine is linked statically; no separate Hermes executable is used at runtime.

Build and run the production JavaScript bundle without opening a window, or run the integration tests:

```sh
npm run build
cargo run --manifest-path host/Cargo.toml --locked -- --eval dist/ganymede.js
cargo test --manifest-path host/Cargo.toml --locked
```

This step runs plain scripts with basic console functions. It does not yet provide
DOM/Node APIs, timers, an event loop, native ES module loading, or a React renderer.
Vite resolves TypeScript imports at bundle time. Code that needs browser globals
or asynchronous host APIs still needs a native implementation or a polyfill.

Rust tests cover HTTP failures and source URLs in JavaScript errors.

The math native module lives in `src/nativeMath/`: `index.ts` exposes its
TypeScript API, `nativeMath.d.ts` declares the host binding, and `nativeMath.rs`
implements it in Rust. The host includes that Rust file directly and passes its
`add` function to the Hermes bridge as `native.math.add`. Changes to the Rust
implementation require rebuilding the host.

## Register native operations for a renderer

`host/src/bridge.rs` exposes a typed `Bridge` registry. Add operations in Rust
without changing the C++ ABI. Payloads and return values use Serde and JSON.
Register the bridge inside the JS worker, then pass it to `Hermes::with_bridge`:

```rust
use host::{bridge::Bridge, hermes::Hermes};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum RenderCommand {
    CreateText { id: u32, text: String },
    Remove { id: u32 },
}

// Move the receiver to your GPUI renderer and create this bridge on the JS thread.
let (sender, receiver) = std::sync::mpsc::sync_channel(2);
let mut bridge = Bridge::new();
bridge.register("renderer.commit", move |commands: Vec<RenderCommand>| {
    let accepted = commands.len();
    sender.try_send(commands).map_err(|error| error.to_string())?;
    Ok(accepted)
})?;
let mut runtime = Hermes::with_bridge(bridge)?;
```

TypeScript can define a typed function once using `src/bridge/index.ts`:

```ts
import { nativeFunction } from "./src/bridge";

type RenderCommand =
  | { op: "createText"; id: number; text: string }
  | { op: "remove"; id: number };

const commit = nativeFunction<RenderCommand[], number>("renderer.commit");
const accepted = commit([
  { op: "createText", id: 1, text: "Hello from JavaScript" },
]);
```

Calls are synchronous on the JS thread. Handler errors and invalid payloads throw
JavaScript exceptions; the TypeScript helper describes the contract, while Rust
validates incoming payloads. Queue complete command batches for GPUI to consume;
`accepted` means queued, not painted. `try_send` reports a full queue rather than
blocking the JS thread. The application still supplies the renderer and queue
consumer.

Registrations and captured Rust state survive runtime reloads. A failed reload
keeps the previous JS runtime but does not undo native side effects already
performed by handlers. A renderer needing transactional reloads should stage its
commands until loading succeeds.

The boundary accepts JSON-compatible values: objects, arrays, strings, numbers,
booleans, and null. Use IDs for nodes and resources, with JavaScript-safe integer
ranges. Functions, cyclic objects, and binary buffers need a separate protocol;
JSON serialization has its usual rules for undefined and non-finite numbers.
Rust callbacks and C++ results each retain their own allocator and are released
by their owning language. The existing `native.math.add` binding remains available.

HTTPS uses native TLS (OpenSSL on
Linux and the operating system TLS implementation on macOS and Windows).

Upstream references: [Hermes V1 and embedding](https://github.com/meta/hermes/blob/static_h/README.md),
[JSI API](https://github.com/meta/hermes/blob/45f7a283d93e173d809c86772d3360f30b3aab32/API/jsi/jsi/jsi.h).
