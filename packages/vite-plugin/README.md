# @ganymede/vite-plugin

A Vite-only plugin using `configureServer` to run a Cargo app when the development
server starts. It cleans up the native process group when the server closes or
restarts on macOS/Linux. It does not start Cargo during `vite build` or preview.

```ts
import { defineConfig } from "vite";
import { ganymede } from "@ganymede/vite-plugin";

export default defineConfig({
  plugins: [ganymede({ package: "ganymede-playground" })],
});
```

Options:

- `package`: Cargo package to run; defaults to Cargo's package selection.
- `manifestPath`: manifest path relative to the Vite root; otherwise Cargo discovers it.
- `native`: set to `false` to disable native startup.
- `cargoPath`: Cargo executable; defaults to `cargo` on PATH.

Cargo runs in the Vite root with `--locked`. Native failures are logged in the
terminal; Vite stays available. A listening HTTP server is required when native
startup is enabled (Vite middleware mode is not supported).

This is an internal workspace package with ESM and declaration outputs in
`dist/`. Run its `build` script before consuming it. There are no JS transforms,
React integration, or runtime bridge yet. Windows currently stops only the Cargo
process; process-group cleanup is supported on macOS/Linux.
