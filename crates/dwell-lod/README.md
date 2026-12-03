# dwell-lod

The client's whole-world view: walks the LOD octree around the camera each frame, picks sections by pixel error, requests, meshes and caches them through a host trait, and fades stand-ins.

**Not its job:** No meshing itself (`dwell-mesh`), no GPU (`dwell-client`).

## Rules that always hold

- No clocks, threads or I/O: time comes in as ms; jobs return with the token they started with and stale tokens are ignored.
- Builds for the browser and tests natively with fakes (`LodHost`).

## Threads and ticks

The page's main thread, every frame (its selection is ~1 ms on the M1 Air).

## Where to start

- `system.rs`: the LOD system
- `LodHost`: the host trait
- `detail.rs`, `fade.rs`, `frustum.rs`

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-mesh`](../dwell-mesh/), [`dwell-protocol`](../dwell-protocol/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-native`](../dwell-native/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §6.6 Level of Detail; [0012-lod-octree.md](../../docs/adr/0012-lod-octree.md) ADR 0012
- Check locally: `npm run check:mesh` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
