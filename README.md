# Hermes + React + GPUI desktop POC

Experimental source prototype. The native build has been verified on macOS ARM64. Targets Linux/macOS; Linux ARM64 is not tested. No Chromium, WebView or Node in the native application. React 18 uses a custom mutation renderer, serializes the small tree at commit, and Rust maps it to GPUI elements. Native click events call back into Hermes; React owns the counter state.

## Run locally

Install Node 22.12+, pnpm (or Bun), stable Rust, CMake 3.21+, Ninja, Git, C++ compiler, Python and GPUI platform dependencies (see https://github.com/zed-industries/zed/blob/main/docs/src/development/linux.md). On macOS install Xcode command line tools.

On macOS, install the native build tools with `brew install cmake ninja` (and install stable Rust if `cargo` is unavailable). GPUI also requires Xcode and its Metal compiler; install the latter with `xcodebuild -downloadComponent MetalToolchain`. These tools are required even when running the scripts with Bun. From the project root:

```sh
bun install
bun run native
bun run dev
```

The dev command launches the native window and a development server on `127.0.0.1:8081`. Edit `src/main.tsx` and save: React Fast Refresh updates the existing Hermes runtime and preserves compatible function-component state. For example, increment the counter, change a button label, and save; the count stays the same. Hook signature changes and class-component edits can reset state. Syntax errors are reported in the terminal and leave the last successful bundle running; save a correction to recover.

The terminal controls are:

| Key | Action |
| --- | --- |
| `r` | Reload the runtime and reset state |
| `j` | Open the Hermes JavaScript debugger in Chrome on macOS |
| `d` | Open standalone React DevTools |
| `f` | Toggle Fast Refresh; when disabled, saves reload the runtime |
| `q` / Ctrl+C | Stop the server and native app |

Use `bun run devtools` in another terminal for the React **Components** and **Profiler** panels. You can inspect props, hooks, and commits. The first launch installs the pinned Electron runtime if your package manager skipped its install script. Electron is used for this separate development tool.

For JavaScript breakpoints, stepping, scoped evaluation, and console objects, open `chrome://inspect`, choose **Configure**, add `127.0.0.1:8081`, then click **inspect** under **Hermes × React × GPUI**. Sources include source-mapped TSX. A `debugger;` statement also pauses when the inspector is attached. JavaScript runs on a dedicated worker, so pausing it leaves the native window responsive. Code continues to execute in Hermes during debugging.

The demo makes a native HTTPS GET to `https://jsonplaceholder.typicode.com/todos/1` in `useEffect`, displays its result, and logs the response object. Press **j**, select Chrome's **Network** panel, and click **Fetch again** to inspect status, headers, timing, and the JSON response body. Reopen an older JavaScript-only inspector window to get the Network panel. Recent requests are retained so the mount request can be inspected after attaching. The standalone React Components/Profiler tool opened with **d** is separate from Chrome's Network panel.

Changes to `renderer.tsx`, `platform.ts`, `fetch.ts`, `devtools.ts`, or `dev-entry.ts` restart the runtime and reset state. Reconnect Chrome's inspector after a full reload. Changes to C++ or Rust require `bun run native` followed by restarting `bun run dev`. Set `DEV_PORT` to change the development server port; standalone React DevTools uses port 8097.

Development uses a persistent React/renderer bundle and a separately rebuilt application bundle, with Babel's official `react-refresh` transform and runtime. App-module top-level code runs again on each refresh; keep subscriptions and other persistent side effects in effects with cleanup. This prototype rebuilds the entire app bundle rather than tracking individual changed modules. See [React Native's Fast Refresh behavior](https://reactnative.dev/docs/fast-refresh) and the [standalone React DevTools APIs](https://github.com/facebook/react/tree/main/packages/react-devtools-core).

Run the native integration checks after building the host:

```sh
bun run test
```

They exercise the actual Hermes runtime, refresh state retention, source maps, breakpoint/resume, console inspection, React DevTools props/hooks, idle timers, and file-watcher error recovery. Tests run without opening a native window and edit an isolated fixture under `build/`.

Production:

```sh
bun run build
./dist/hermes-desktop
```

`bun run build` builds Hermes when needed, compiles the React app to Hermes bytecode, embeds that bytecode into the Rust release executable, and statically links the bridge and Hermes runtime. Ship **only `dist/hermes-desktop`**. It runs from any working directory without Bun, Node, a dev server, a loose `.hbc` file, or companion project libraries. It uses the operating system's standard frameworks/libraries. This build produces an executable for the build machine's OS and architecture.

`bun run start` is a shortcut for the same executable. To verify the standalone artifact after building:

```sh
bun run test:standalone
```

This copies just the executable into an otherwise empty temporary directory, clears library-path overrides, loads the embedded app, and tests a counter click. On macOS it also rejects non-system dylib dependencies.

The engine is **Hermes V1 / Static Hermes**, pinned to release `260318099.0.9` (`hermes-v260318099.0.9`, commit `68272abc6b3079246c1972be443f595be07dde08`). The exact pin and bytecode version are recorded in `hermes-version.json`. This release comes from the `static_h` line described in [Hermes's branch documentation](https://github.com/meta/hermes/blob/static_h/doc/Branches.md).

`bun run native` builds the V1 runtime, the matching `hermesc` bytecode compiler, and the `shermes` native compiler from `vendor/hermes-v1` into `build/native-v1`. The runtime and bridge archives are statically linked into both the development host and the release executable. Legacy source/build directories are ignored. Both development and production use V1, and the integration tests check the runtime's own `Static Hermes` flag, release version, and bytecode version (99).

Development evaluates JavaScript in the V1 runtime so refresh and debugging remain available; production currently uses Hermes bytecode. The `shermes` ahead-of-time native compiler is available at `build/native-v1/bin/shermes`; compiling the React app itself to native code is a separate build mode and is not enabled by this engine migration. Production intermediates live in `build/app/app.js` and `build/app/app.hbc`; only the latter is embedded at compile time. Development still loads external source bundles so Fast Refresh works. No packaging installer is included.

## Raspberry Pi package

On macOS, start Docker Desktop and run `bun run package:deb:mac`. This builds in a Linux ARM64 container and exports the package to `dist/pi-bookworm/`. If the Pi runs Trixie, use `bun run package:deb:mac trixie` for output in `dist/pi-trixie/`. Check the Pi's release with `cat /etc/os-release`, then copy the exported `.deb` to the Pi and install it with `sudo apt install ./hermes-desktop_0.1.1_arm64.deb`.

Build on 64-bit Raspberry Pi OS or ARM64 Debian matching the Pi's Debian release. Check that `dpkg --print-architecture` prints `arm64`. Use a desktop session with working Vulkan graphics to test the app.

With current stable Rust, Node 22.12+, and Bun installed, install the system build tools and libraries and run:

```sh
sudo apt install build-essential clang libclang-dev cmake ninja-build git python3 \
  pkg-config dpkg-dev libicu-dev libvulkan-dev libxkbcommon-dev \
  libxkbcommon-x11-dev libwayland-dev libxcb1-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libfontconfig1-dev libfreetype-dev libasound2-dev
bun install
bun run package:deb
```

On the Pi, install the resulting package and launch from the desktop menu or a terminal in the desktop session:

```sh
sudo apt install ./dist/hermes-desktop_0.1.1_arm64.deb
hermes-desktop
```

The package installs the executable with embedded app bytecode, a session-aware command launcher, and an applications-menu entry named **Hermes Desktop**. APT installs system library dependencies.

Run `hermes-desktop` from a desktop terminal or over SSH as the same user who is logged into the desktop. The launcher preserves an explicitly configured display; otherwise it reads the user's desktop environment from systemd or discovers a single Wayland socket in that user's runtime directory. Over SSH, the window opens on the remote computer's desktop. With multiple desktops, set `WAYLAND_DISPLAY` or `DISPLAY` to select one. If no desktop can be found, the launcher explains how to continue instead of starting the app and panicking. `hermes-desktop --headless` works without a desktop. Run `bun run test:launcher` to check session discovery and argument forwarding.

## Limitations

- Only View, Text and Button; no CSS, DOM, Node API or React DOM.
- JSON tree snapshots cross the bridge after React commits; not an incremental native renderer.
- The worker pumps timers and microtasks. A native `fetch` subset supports GET/HEAD, string-valued request headers, status, response headers, `text()`, and `json()` in development and production. Responses are buffered with a 2 MiB limit and a 15-second timeout; uploads, streaming, AbortController, cookie storage, and browser APIs are not implemented. The development Network inspector retains up to 50 requests.
- GPUI window and click handlers are native Rust code, not browser controls.
- Native compilation, bytecode generation, bundle loading, Fast Refresh, debugger commands, React DevTools props/hooks, and counter interactions have been verified on macOS ARM64. The native app and standalone DevTools have been launched; visual GUI behavior has not been verified. Other dependency/platform build issues may remain.
