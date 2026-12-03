# dwell-world

The voxel world: chunks and the cell grid, the build volume and the world's two faces (`FaceFrame`), LOD sections, structures and blueprints, block edits, light, and the data side of water, falls, explosives and cannons.

**Not its job:** No generation (`dwell-worldgen`), no simulation loop (`dwell-sim`), no physics (`dwell-physics`).

## Rules that always hold

- Face-local code crosses into world coordinates only through `FaceFrame` (no `MIDPLANE_Y` comparisons or hand-made face signs); `tests/both_faces.rs` enforces it ([`BIFACIAL_WORLD.md`](../../docs/BIFACIAL_WORLD.md) §11).
- Blocks by name; the built-in ones the engine needs are resolved once into `M` (`voxel.rs`).
- Tables (`*.gen.rs`) come from `shared/*` generators.

## Threads and ticks

None of its own; used on the server's tick, in workers and in tests.

## Where to start

- `face.rs`: `FaceFrame` and `both_faces!`
- `grid.rs`, `cell.rs`: chunks and cells
- `edit.rs`: targeting and the server's edit check
- `lod.rs`: LOD sections
- `structure.rs`, `blueprint.rs`
- `light.rs`: the flood light

## Connections

- Depends on: [`dwell-blocks`](../dwell-blocks/), [`dwell-protocol`](../dwell-protocol/)
- Used by: [`dwell-client`](../dwell-client/), [`dwell-game`](../dwell-game/), [`dwell-lava`](../dwell-lava/), [`dwell-lod`](../dwell-lod/), [`dwell-look`](../dwell-look/), [`dwell-mesh`](../dwell-mesh/), [`dwell-native`](../dwell-native/), [`dwell-physics`](../dwell-physics/), [`dwell-server`](../dwell-server/), [`dwell-sim`](../dwell-sim/), [`dwell-storage`](../dwell-storage/), [`dwell-theater`](../dwell-theater/), [`dwell-worldgen`](../dwell-worldgen/)
- Docs: [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) §6 Voxel World; [BIFACIAL_WORLD.md](../../docs/BIFACIAL_WORLD.md) both faces
- Check locally: `npm run check:worldgen`, `npm run check:sim` (in `client/`)

<!-- Keep this short (docs/DOCS.md): responsibility, rules, threads, entry points. The "Connections" lists are checked by tools/docs/docs.test.mjs against Cargo.toml. -->
