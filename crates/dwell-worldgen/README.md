# dwell-worldgen

Deterministic terrain generation: noise, the world map and island, both faces, decorations, trees, shrines and the air test, with the generator looked up by version.

**Not its job:** No storage or streaming (`dwell-sim`), no meshing.

## Rules that always hold

- Deterministic everywhere: strict IEEE floats with integer-hash gradients (ADR 0010); the same crate runs on the server, the client and the tools.
- Changing what a seed generates is a breaking change: bump the generator version and the compatibility line ([`RELEASES.md`](../../docs/RELEASES.md) §3).
- Golden outputs in `shared/worldgen/golden` pin it.

## Threads and ticks

Called from the worldgen pool (server) and the job workers (client); no threads of its own.

## Where to start

- `generator_for` (`lib.rs`): the generator by version; `terrain.rs`
- `bifacial.rs`: both faces
- `island.rs`, `map_layers.rs`: the world map
- `decorations.rs`, `species.rs`, `growth.rs`: trees and decorations
- `shrines.rs`

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-protocol`](../dwell-protocol/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-ecology`](../dwell-ecology/), [`dwell-server`](../dwell-server/), [`dwell-sim`](../dwell-sim/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §6.3 Terrain Generation; [WORLD_GENERATION.md](../../docs/WORLD_GENERATION.md) background
- Check locally: `npm run check:worldgen` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
