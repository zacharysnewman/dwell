# dwell-mesh

Chunk and LOD meshers: voxels into vertex streams (opaque and transparent), the painterly texture atlas and hotbar swatches, carving, flooding and water seams.

**Not its job:** No GPU calls or uploads (`dwell-client`'s renderer), no decisions about what to mesh (`dwell-game`, `dwell-lod`).

## Rules that always hold

- Pure data: no threads, clocks, I/O or GPU; the same code runs in the meshing workers, natively and in tests, and builds for `wasm32-unknown-unknown`.
- Blocks by registry state id; the mesher names one block itself (`dwell:water`).

## Threads and ticks

Runs in the client's meshing workers.

## Where to start

- `mesh_chunk` → `ChunkMeshes`
- `lod_mesher.rs`: LOD sections
- `textures.rs`: the atlas
- `flood.rs`, `water_seams.rs`

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-lava`](../dwell-lava/), [`dwell-look`](../dwell-look/), [`dwell-models`](../dwell-models/), [`dwell-protocol`](../dwell-protocol/), [`dwell-world`](../dwell-world/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-lod`](../dwell-lod/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §5, §6.1, §6.6; [PAINTERLY_TEXTURES.md](../../docs/PAINTERLY_TEXTURES.md) textures
- Check locally: `npm run check:mesh` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
