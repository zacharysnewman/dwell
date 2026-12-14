# Architecture Decision Records

One file per decision: `NNNN-short-title.md`, numbered in order. ADRs are immutable once
accepted; to change a decision, add a new ADR that supersedes the old one and update the old
one's status line. Resolving an item in `ARCHITECTURE.md` Open Decisions requires an ADR.

| ADR | Title | Status |
|---|---|---|
| [0001](0001-webtransport-server-library.md) | WebTransport server library: Rust `wtransport` behind a C ABI | Accepted (in the Rust workspace, no C ABI: 0028) |
| [0002](0002-client-renderer.md) | Client renderer: Three.js on WebGL2, behind a thin render interface | Superseded by 0028 |
| [0003](0003-multiplayer-hosting-model.md) | Multiplayer hosting model: player-hosted servers, friend worlds, and a master server | Accepted |
| [0004](0004-player-identity.md) | Player identity: device keys now, optional accounts later | Accepted |
| [0005](0005-domain-and-origins.md) | Domain and web origin: the default Pages path `dropkickarcade.com/dwell/` | Accepted (older builds: 0014) |
| [0006](0006-world-persistence-sqlite.md) | World persistence: one SQLite database per world, holding all data | Accepted |
| [0007](0007-threading-model.md) | Threading model: single-threaded web sim core with worker pools; threads natively | Accepted (Rust and Rapier: 0028) |
| [0008](0008-dedicated-server-transports.md) | Dedicated-server transports: WebTransport primary, WebRTC fallback, no WebSocket | Accepted |
| [0009](0009-friend-world-lifetime.md) | Friend worlds end with their host; migration and cloud worlds deferred | Accepted |
| [0010](0010-worldgen-noise-numerics.md) | Worldgen noise numerics: strict IEEE float with integer-hash gradients | Accepted (coordinates at planet scale: 0011; in Rust: 0028) |
| [0011](0011-planet-scale-world.md) | Planet-scale world: an 8,192 km disc, 8,192 m tall, with double-precision physics | Accepted (scale: 0025; Rapier f64: 0028) |
| [0012](0012-lod-octree.md) | Whole-world view: a 3D level-of-detail octree, generated on the client | Accepted |
| [0013](0013-master-server-on-cloudflare.md) | Master server on Cloudflare Workers + Durable Objects; Cloudflare TURN | Accepted |
| [0014](0014-versioned-releases.md) | Versioned releases: builds as tagged GitHub Releases behind a launcher, worlds locked to their compatibility line | Accepted (version embedded by Cargo: 0028) |
| [0015](0015-block-registry.md) | Block registry: namespaced block states, generated registries, string palettes on disk | Accepted (Rust tables: 0028) |
| [0016](0016-slope-blocks.md) | Slope blocks: shaped block families, one baked shape table, shaped terrain | Accepted (families and slope stage removed: 0024, 0025; Rust tables: 0028) |
| [0017](0017-continents-from-voronoi-plates.md) | Continents from Voronoi plates: a plate layout, a separation clamp, a macro lattice, and `sqrt` | Superseded by 0025, 0026 |
| [0018](0018-drainage-consistent-terrain.md) | Drainage-consistent terrain: rivers as noise contours, terraced static water above sea level | Superseded by 0025 |
| [0019](0019-continental-scale-climate.md) | Climate at continental scale: biomes in regions, snow by temperature and height | Superseded by 0025 |
| [0020](0020-lod-rivers-at-their-width.md) | Level-of-detail rivers at their own width; water drawn at its level | Superseded by 0025 |
| [0021](0021-mountain-detail-cascade.md) | Mountain detail from a derivative-damped ridged cascade | Superseded by 0025 |
| [0022](0022-climate-biome-table-vegetation.md) | Climate with continent biases and rain shadows, the biome table, wetland ponds and biome-tinted vegetation | Superseded by 0025 |
| [0023](0023-bifacial-world.md) | The bifacial world: two faces, gravity toward the midplane | Accepted (amended by 0025, 0048) |
| [0024](0024-adaptive-natural-blocks.md) | Adaptive natural blocks: shapes derived from neighbours by five rules | Superseded by 0042 |
| [0025](0025-baseline-world.md) | The baseline world: a 50 km bifacial disc, a 10-layer core, a spherical build volume, six blocks | Accepted (Rapier f64: 0028) |
| [0026](0026-terrain-definitions.md) | Terrain definitions: terrain as data, evaluated by a fixed vocabulary of node kinds | Accepted (Rust tables: 0028) |
| [0027](0027-webgpu-renderer.md) | WebGPU renderer: Three's `WebGPURenderer` with TSL materials, a WebGL2 fallback, and a look registry | Superseded by 0028 |
| [0028](0028-rust-port.md) | One Rust codebase: server, sim core and client, with Rapier physics and a wgpu renderer (WebGPU only) | Accepted (renderer amended by 0029, which 0044 supersedes) |
| [0029](0029-ray-marched-renderer.md) | A ray-marched terrain renderer, built complete beside the mesher and compared side by side | Superseded by 0044 |
| [0030](0030-fluid-looks-and-water-rendering.md) | Fluid looks as registry data, and a water shader with refraction, underwater and reflections in quality tiers | Accepted |
| [0031](0031-data-driven-structures.md) | Data-driven structures, built in an in-game sandbox world | Accepted |
| [0032](0032-audio.md) | Procedural, data-driven sound effects in plain Web Audio, with events from the Rust game | Accepted |
| [0033](0033-tree-growth.md) | Tree growth: hand-built trees revealed along their skeleton, as a layer composed at load | Accepted |
| [0034](0034-sky-clouds.md) | Sky clouds: a 2D cloud deck drawn in the sky, its tunables as data | Accepted |
| [0035](0035-day-night-cycle.md) | The day/night cycle: world time drives a keyframed sky, light and fog, as data | Accepted |
| [0036](0036-render-modes-and-cross-geometry.md) | Render modes as block data (opaque, cutout, translucent), a cross geometry, and placement rules as data; plants in world generation (partly revisits B10) | Accepted |
| [0037](0037-brushes.md) | Brushes: VoxelSniper-style painting and sculpting over region-edit pastes with `KEEP` cells | Accepted |
| [0038](0038-block-registry-sync.md) | Block registry sync: the server sends its registry at join, the client maps ids at the boundary | Proposed |
| [0039](0039-spyglass.md) | The spyglass: a data-driven zoom whose detail follows the narrow view | Accepted |
| [0042](0042-half-height-cells.md) | Half-height cells with stored cardinal ramps, shaped at generation | Accepted (adopted 2026-10-20) |
| [0040](0040-painterly-textures.md) | Painterly textures: one data-driven stroke generator, baked at build time, behind a switch | Accepted |
| [0041](0041-characters.md) | Characters and creatures: rigid chunky parts on a data rig, a separate first-person arms view | Accepted |
| [0043](0043-structure-placements.md) | Structure placements in world generation, as data: the owner's pines in groves (generator version 17) | Accepted |
| [0044](0044-mesher-over-ray-marching.md) | The mesher is the terrain renderer; the ray marcher is removed (Phase 25's A7; code in `archive/ray-marcher`) | Accepted |
| [0045](0045-flood-light.md) | Flood light: per-cell sky and block light on the client, shading the ambient and standing in for shadows | Accepted |
| [0046](0046-distant-terrain-shadows.md) | Distant terrain shadows: horizon maps swept from heightmaps of the terrain as drawn, one sample per far fragment | Accepted |
| [0047](0047-torches-and-dynamic-lights.md) | Torches and dynamic lights: light sources as block data, held lights per fragment (never in the flood light), placed ones through the flood light; a Torch shadows setting of its own | Accepted |
| [0048](0048-bedrock-and-portals.md) | Bedrock between the faces, and seeded portals (shafts with a ladder) through it | Accepted |
| [0049](0049-world-map-terrain.md) | The world map terrain: mountains, rivers and lakes from a per-face hydrology map | Accepted |
| [0050](0050-the-world-owns-its-look.md) | The world owns its look: sky, fog and clouds per ray, not per viewer | Accepted |
| [0051](0051-felling.md) | Felling: support as block data, pieces as server bodies | Accepted |
| [0052](0052-built-bodies.md) | Built bodies: editable pieces, the build platform, saved and floating | Accepted (stages B1–B3 planned) |
| [0053](0053-water-flow.md) | Water flow: basins with one level, joined by outlets | Accepted (Phase 52; W1 built); superseded by 0060 (basins removed 0.48.2) |
| [0054](0054-world-settings.md) | World settings sent at join (the clock, the water speed) | Accepted (built, 0.42.0) |
| [0055](0055-water-at-rest.md) | Water found at rest, fed by the world map (amends 0053) | Accepted (built, 0.42.2); superseded by 0060 (basins removed 0.48.2) |
| [0056](0056-one-opening-law.md) | One opening law, C·A·√(2gΔh), for every opening and shared face (amends 0053, 0055) | Accepted (built, 0.43.2); superseded by 0060 (basins removed 0.48.2) |
| [0057](0057-balanced-rivers.md) | Balanced rivers: generated water at rest by the engine's one law, sloped water edges (supersedes 0055 once built) | Accepted (built, 0.45.0; amended by 0058); superseded by 0060 (basins removed 0.48.2, lips 0.49.0) |
| [0058](0058-visible-water.md) | Visible water: water moves between pools only where it is seen to; lips planned exactly | Accepted (built, 0.47.0; amended by 0059); superseded by 0060 (basins removed 0.48.2, lips 0.49.0) |
| [0059](0059-water-graph.md) | Water as data: the pool graph from the world map, virtual pools, no hidden walls, one model for all water | Accepted (G1–G3 built, 0.48.0); superseded by 0060 (basins removed 0.48.2, lips 0.49.0) |
| [0060](0060-water-surface-grid.md) | Water as a simulated surface grid (sleeping chunks, pools, held sea); generated water filled by it at world creation, no drawn beds, levels or lips | Accepted (2026-11-05; planned, Phase 53) |
| [0061](0061-older-worlds-in-newer-builds.md) | Older worlds open in newer builds after a warning: a copy or an upgrade, unexplored land on the new terrain | Accepted (built, 0.49.2; amends 0014) |
| [0062](0062-water-off-the-tick-thread.md) | The water runs off the server's tick thread, by message passing (a thread natively, a worker in the browser); shared memory later | Accepted (2026-11-06; built, Phase 53 G5; amends 0060) |
| [0063](0063-unknown-block-properties-kept.md) | Unknown block properties stay on the block (alias states): adding a property or value is not breaking | Accepted (2026-11-07; built in 0.50.0 with flooded leaves; amends 0038, 0014) |
| [0064](0064-light-shafts.md) | Light shafts (volumetric glow rays) as data, one reduced-resolution pass: the sun in the air, the sun under water, Snell's window's glow | Accepted (2026-11-07; air and underwater built, 0.50.24; torches planned) |
| [0065](0065-game-modes.md) | Game modes as data (`shared/modes/modes.json`, named abilities): creative and adventure, per world, a `WorldSettings` field the host can change | Accepted (2026-11-07; built in 0.50.30) |
| [0066](0066-inventory-and-drops.md) | Inventories and block drops: items as names (blocks, and `shared/inventory/inventory.json`), drops as block data, a wallet for gems, loose items as light server entities, new optional messages | Accepted (2026-11-08; built in 0.50.33) |
| [0067](0067-stone-axe-and-chopping.md) | The stone axe: tools and woods as data (`shared/tools/tools.json`), aimed swings whose plane crosses the grain, notches and kerfs per wood cell, felling past half away from the notch, bucking into wood items, new optional messages and a `cuts` table | Accepted (2026-11-08; built in 0.50.34, drawing next) |
| [0068](0068-minimap-and-explored-map.md) | The minimap and the explored map: looks and sizes as data (`shared/ui/map.json`), the round disc turned to the heading from the client's streamed voxels on the player's face, a `map` mode ability, explored 8 m cells kept per world in the browser (append-only), the big map zoomed and panned | Accepted (2026-11-08) |
| [0069](0069-stamina-and-oxygen.md) | Stamina and oxygen: rates and the 25 % exhaustion rule as data (`shared/vitals/vitals.json`), simulated in the controller so prediction agrees, `stamina` and `oxygen` mode abilities (adventure), sinking when exhausted, drowning damage, the axe's swing cost, optional `VitalsHello`/`Vitals` messages and a `vitals` table, HUD bars | Accepted (2026-11-09; built in 0.50.57) |
| [0070](0070-skinned-models.md) | Skinned models from the Asset Store packs replace the rigid-part characters: GLBs made once from the packs' FBX by Blender (`shared/models/import.mjs`) with the colours remapped to the palette, a data file and generator (`shared/models`), `dwell-models` (GLB reader, clips, blending), GPU skinning; other players drawn as the Peasant first | Accepted (2026-11-09; phase 1 built) |
| [0077](0077-ambience-beds.md) | Ambience beds and creature sounds as data: looped recorded beds on an ambience bus (Ambience volume, default low), each a gain times ramps over the listener's surroundings (the Rust probe: altitude, height, open sky, water share/distance/current, trees, daylight, fire), capped; creature steps/startles/calls per model; breathing, gasp and strain from the vitals | Accepted (2026-11-10; built in 0.52.20) |
| [0078](0078-block-damage.md) | Block damage: each block's hits to break by bare hands and per tool class or item (block data, tier speeds divide a class's), hits short of the count kept per cell (state, hits, hit marks) and saved in an optional world table, half the drops over the hits and half on the destroy; same in every mode | Accepted (2026-11-10; D1 built in 0.52.28) |
| [0079](0079-tree-species.md) | Tree species: oak, pine and palm as data (`shared/trees`), one builder growing a tree as a pure function of (species, seed, stage) on the ½ m grid, placements standing a species' seeded trees at drawn stages; palms lean in whole-cell steps one axis at a time | Accepted (2026-11-11; S1 built in 0.52.58, thin trunks 0.52.59, growth over time 0.52.60) |
| [0080](0080-ssao.md) | Screen-space ambient occlusion as its own passes: occlusion from the view depth at the tier's resolution, a depth-aware blur, and the resolved colour multiplied by 1 − (1 − AO) × each pixel's ambient share, the share stored in the view depth's low bits; data in `shared/look/ssao.json`, a Settings tier and strength | Accepted (2026-11-15) |
| [0081](0081-riemann-water.md) | The near water's law is a finite-volume Riemann solver (HLL, hydrostatic reconstruction): columns carry momentum, face discharges stay the interface, no critical cap; built in stages behind a `flow.json` setting, a new compatibility line when it ships | Accepted (2026-12-13), building |
| [0076](0076-recorded-sound-samples.md) | Recorded sound samples beside the procedural sounds: a sound's `samples` (files, level, pitch) and `play`, validated within a 5 MB budget, shipped once per site under `media/`; the block's sound set is its sound material; the slide and the loops stay procedural; the owner's Universal Sound FX pack (Imphenzia) | Accepted (2026-11-10; built in 0.52.15) |
| [0075](0075-systemic-terrain.md) | Systemic terrain: layers (tectonics, world shape, rock, climate, erosion, soil and life) with biomes as results; every layer neutral in the default world and tuned in Chisel first; Phase 57 T1–T5 (rain shadow, rock types, soil/vegetation, rule-based erosion, tectonics) | Accepted (2026-11-10; T1 built in 0.52.7, T4 rule-based erosion in 0.52.17, T5 tectonics in 0.52.18) |
| [0074](0074-biomes-and-chisel.md) | Biomes as data (`shared/worldgen/biomes/<name>.json`: the per-landscape groups of `terrain.json` and rule references, the world's `defaultBiome`), one generator and validation, today's terrain the default biome; Chisel, the biome and texture editor; the owner's answers and Phase 56's plan (B1–B8) | Accepted (2026-11-10; B1 built in 0.51.14) |
| [0073](0073-creatures.md) | Creatures: animals as light server entities spawned near players by rules as data (`shared/creatures/creatures.json`, deterministic per chunk column), wandering on walkable ground away from water and cliffs, despawned far away; optional `CreaturesHello`/`Creatures` behind `Inventory`'s `CREATURES` flag; drawn with the skinned renderer, the clip by speed | Accepted (2026-11-10; built in 0.51.13) |
| [0072](0072-octagonal-logs.md) | Octagonal logs: a block's `crossSection` (octagon, chamfer, join group) as data; sides squared where same-group same-axis neighbours join, derived at mesh and collision time, no new states; mesher and terrain collision share `dwell_blocks::octagon` | Accepted (2026-11-09; T1 built in 0.51.0) |
| [0071](0071-ground-items.md) | Ground items: sticks under leaves and rocks at cliff feet scattered at chunk load from the seed and the cell by rules as data (`shared/ground/ground.json`), baked into the chunk mesh, picked up with E/X into the drops' items, the gone ones saved (`ground_gone`); optional `GroundHello`/`Pick`/`GroundGone` behind `Inventory`'s `GROUND` flag | Accepted (2026-11-09; built in 0.50.68) |

Phase numbers in ADRs follow the implementation plan as it was then. In ADRs 0001–0010, Phases
4–7 became 5–8 when the world-LOD phase (Phase 4) was added on 2026-09-29, and then 6–9 when the
multiplayer-ready phase (Phase 5) was added on 2026-09-30. In ADRs 0001–0013, Phases 6–9 became
14–17 on 2026-10-05, when eight phases were placed before them (6 versioned releases, 7 colour,
8 block registry, 9 slope blocks, 10–12 continents, natural terrain, sky islands, 13 the bifacial
world). In ADRs 0001–0024, Phases 14–17 became 20–23 on 2026-10-12, when the baseline rework
(Phases 14–19) was placed before them.

## Template

```markdown
# NNNN. Title

- Status: Proposed | Accepted | Superseded by NNNN
- Date: YYYY-MM-DD
- Resolves: ARCHITECTURE.md Open Decisions #N (if any)

## Context
What forces are at play and what problem needs deciding.

## Options considered
Each option with its pros and cons.

## Decision
What we chose, stated plainly.

## Consequences
What becomes easier or harder; follow-up work; how we would reverse it.
```
