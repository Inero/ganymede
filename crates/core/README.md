# ganymede

Provides GPUI application startup and re-exports the renderer, bridge, Hermes, and platform crates. Startup JavaScript runs on a dedicated Hermes worker, with initialization and results awaited in a GPUI task so the UI stays responsive.

Part of [Ganymede](https://github.com/Inero/ganymede). Licensed under Apache-2.0.
