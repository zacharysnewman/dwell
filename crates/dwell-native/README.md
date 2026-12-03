# dwell-native

A dev-only native harness: the same Rust client, renderer and local server as the browser build in a native window (winit + wgpu on Metal), to compare native with Chrome.

**Not its job:** Never shipped: no menus, HUD or audio.

## Rules that always hold

- Mirrors the browser's split one for one (game and renderer on the main thread, server and jobs on threads).
- Records the same telemetry and can run bench scenarios (`--scenario`).

## Threads and ticks

Main (game and render), the local server, generation and meshing threads.

## Where to start

- `main.rs`
- `server.rs`
- `scenario.rs`
- `jobs.rs`

## Connections

- Depends on: [`dwell-client`](../dwell-client/), [`dwell-game`](../dwell-game/), [`dwell-lod`](../dwell-lod/), [`dwell-look`](../dwell-look/), [`dwell-physics`](../dwell-physics/), [`dwell-protocol`](../dwell-protocol/), [`dwell-sim`](../dwell-sim/), [`dwell-storage`](../dwell-storage/), [`dwell-world`](../dwell-world/)
- Used by: no Dwell crate (a binary or the WASM entry)
- Docs: [DEV_TOOLS.md](../../docs/DEV_TOOLS.md) "Native harness"
- Check locally: `npm run check:render` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
