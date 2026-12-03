# dwell-client

The browser client (WASM): the session and transports, local mode (the server core in a worker), background jobs, the game loop, and the wgpu renderer (WebGPU only), with the JS API the TypeScript shell calls.

**Not its job:** No DOM UI (the shell, `client/src`), no platform-free game rules (`dwell-game`).

## Rules that always hold

- WebGPU only, no WebGL fallback (ADR 0028).
- A CPU adapter draws the cheapest tier of every per-pixel effect (`render/mod.rs` `*_for`): a new visual needs its CPU tier.
- Panics are logged with their message (a panic hook in `web/mod.rs`).

## Threads and ticks

The page's main thread (game and render), job workers, the local-mode and server-jobs workers; each its own WASM instance.

## Where to start

- `web/`: the wasm-bindgen API
- `game.rs`, `game/`: the frame loop
- `render/`: the renderer
- `local.rs`: local mode
- `jobs/`, `pool`: workers
- `telemetry`: the bench's numbers

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-characters`](../dwell-characters/), [`dwell-game`](../dwell-game/), [`dwell-lava`](../dwell-lava/), [`dwell-lod`](../dwell-lod/), [`dwell-look`](../dwell-look/), [`dwell-mesh`](../dwell-mesh/), [`dwell-models`](../dwell-models/), [`dwell-physics`](../dwell-physics/), [`dwell-protocol`](../dwell-protocol/), [`dwell-sim`](../dwell-sim/), [`dwell-storage`](../dwell-storage/), [`dwell-theater`](../dwell-theater/), [`dwell-world`](../dwell-world/), [`dwell-worldgen`](../dwell-worldgen/)
- Used by: [`dwell-native`](../dwell-native/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §5 Client; [DEV_TOOLS.md](../../docs/DEV_TOOLS.md) the bench
- Check locally: `npm run check:render` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
