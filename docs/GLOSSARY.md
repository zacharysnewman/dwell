# Glossary

Dwell's own vocabulary, one line each, with where it is defined. When a doc uses a term differently from
here, one of them is wrong: fix it, or add the second meaning here. Sorted alphabetically.

| Term | Meaning | Defined in |
| --- | --- | --- |
| **Air test, sky floor** | Per column, the height above which a chunk is known to be all air, so it is neither generated nor sent | [ARCHITECTURE.md](ARCHITECTURE.md) §6.3 |
| **Alias (state)** | A block state with a property or value this build doesn't know, kept as an alias of its known part (adding properties is not breaking) | [ADR 0063](adr/0063-unknown-block-properties-kept.md), [RELEASES.md](RELEASES.md) §3 |
| **Awakening** | Turning a detached piece of the voxel grid into a physics body | [ARCHITECTURE.md](ARCHITECTURE.md) §7.1, [FLOWS.md](FLOWS.md) §4 |
| **Bench** | The tool that runs the real game in Chrome on the GPU from scripted scenarios and reads its telemetry (`npm run bench`) | [DEV_TOOLS.md](DEV_TOOLS.md) |
| **Block, state** | A block is a named kind (`dwell:sand`); a state is one combination of its properties. Code names them by string, never by id | [BLOCK_REGISTRY.md](BLOCK_REGISTRY.md) |
| **Body, piece** | A piece is a connected group of cells that lost its support; once awake it is a body simulated by Rapier (Tier 1) | [FELLING.md](FELLING.md), [BUILT_BODIES.md](BUILT_BODIES.md) |
| **Both faces** | The rule that everything that depends on which way is up works on face A and its mirror, face B, tested with `both_faces!` | [BIFACIAL_WORLD.md](BIFACIAL_WORLD.md) §11 |
| **Cell** | One grid position: 1 m × ½ m (tall) × 1 m since Phase 41. Vertical world values are counted in rows of cells | [HALF_HEIGHT_GRID.md](HALF_HEIGHT_GRID.md) §2 |
| **Check area** | One area of the game for local checks (`npm run check:<area>`: protocol, data, worldgen, mesh, render, sim, ui, audio, tools) | [AGENT_QUICKSTART.md](AGENT_QUICKSTART.md) |
| **Chunk** | 32 × 32 × 32 cells: the unit of generation, storage, streaming and meshing. Each has a revision | [ARCHITECTURE.md](ARCHITECTURE.md) §6.1 |
| **Compatibility line** | The MAJOR.MINOR a world is locked to (`shared/version/line.json`); a breaking change needs a new line | [RELEASES.md](RELEASES.md), [ADR 0014](adr/0014-versioned-releases.md) |
| **Core, bedrock** | The stone layers either side of the midplane that anchor both faces; the first rows are indestructible bedrock | [BIFACIAL_WORLD.md](BIFACIAL_WORLD.md) §2 |
| **Dedicated server** | `dwell-server` run by a player on their own machine, listed through the master server | [ARCHITECTURE.md](ARCHITECTURE.md) §10.1 |
| **Device key** | The Ed25519 key in the browser that is a player's identity and signs the join | [ARCHITECTURE.md](ARCHITECTURE.md) §10.4, [ADR 0004](adr/0004-player-identity.md) |
| **Extendable system** | A feature built as data, one generator, references by name, and validation — the owner's test: "if you can't reasonably build a tool to add something to it, it's not" | [CLAUDE.md](../CLAUDE.md) |
| **Face (A, B)** | The two sides of the world's disc. Face A is above the midplane, face B below it, and B is A mirrored; gravity points toward the midplane | [BIFACIAL_WORLD.md](BIFACIAL_WORLD.md) |
| **FaceFrame** | `dwell_world::FaceFrame`: the only crossing between face-local coordinates (+y up) and world coordinates | [BIFACIAL_WORLD.md](BIFACIAL_WORLD.md) §11 |
| **Flip band** | The 4 m either side of the midplane where a body is pulled across, not left hovering | [ARCHITECTURE.md](ARCHITECTURE.md) §6.3 "Bifacial world" |
| **Friend world** | A local world hosted from a player's page; guests join by code over WebRTC; it ends with its host | [ARCHITECTURE.md](ARCHITECTURE.md) §10.2, [ADR 0009](adr/0009-friend-world-lifetime.md) |
| **Generated mode, full-chunk mode** | Whether a session generates unmodified chunks itself (its verification hash matched) or receives every chunk | [FLOWS.md](FLOWS.md) §1 |
| **Generator (data)** | A `shared/*/gen.mjs` that validates a data file and emits Rust and TS; CI fails on stale output | [DATA_FILES.md](DATA_FILES.md) |
| **Generator version** | The worldgen version a world was made with; changing what a seed generates bumps it and is breaking | [ARCHITECTURE.md](ARCHITECTURE.md) §6.3 |
| **Grower** | A tree or plant that grows over time, revealed along a computed skeleton | [TREE_GROWTH.md](TREE_GROWTH.md) |
| **Local mode** | The server core (`dwell-sim`) running in a worker of the player's own page, for single-player and friend worlds | [ARCHITECTURE.md](ARCHITECTURE.md) §5 |
| **LOD, section, level** | The whole-world view: an octree of sections, each 32³ cells; a level-L cell is 2^L m and level 0 is the chunk grid | [ARCHITECTURE.md](ARCHITECTURE.md) §6.6 |
| **LOD index** | The list of modified LOD sections and their revisions the server sends at join, then updates | [ARCHITECTURE.md](ARCHITECTURE.md) §6.6 |
| **Master server** | The Cloudflare Worker for server listing, join codes, signaling and TURN credentials; carries no game traffic | [ARCHITECTURE.md](ARCHITECTURE.md) §10.3 |
| **Midplane** | The horizontal plane (y = 0) between the faces | [BIFACIAL_WORLD.md](BIFACIAL_WORLD.md) |
| **Owner should see** | The concrete in-game result that is a work item's acceptance check | [WORK_QUEUE.md](WORK_QUEUE.md) |
| **Pending release note** | `shared/releases/pending/<slug>.json`, given a version when its PR merges | [RELEASES.md](RELEASES.md) §3 |
| **Portal** | A generated shaft through the bedrock with a ladder, for crossing between the faces | [BIFACIAL_WORLD.md](BIFACIAL_WORLD.md) §12 |
| **Prediction, reconciliation** | The client runs the same controller ahead of the server and replays its inputs onto each snapshot | [ARCHITECTURE.md](ARCHITECTURE.md) §9.3 |
| **Preset (graphics)** | A named set of graphics settings (Low, Mobile, Medium, High, Ultra) as data | `shared/settings/graphics-presets.json` |
| **Re-bake** | Writing a body that went to sleep back into the voxel grid | [ARCHITECTURE.md](ARCHITECTURE.md) §7.3 |
| **Registry sync** | The server sends its block registry at join and the client maps ids by name | [ADR 0038](adr/0038-block-registry-sync.md) |
| **Revision** | A chunk's (or LOD section's) edit counter; each `VoxelModification` advances it by one | [ARCHITECTURE.md](ARCHITECTURE.md) §6.1 |
| **Scenario, spot** | A bench script of steps, and a saved place to shoot or measure from | [DEV_TOOLS.md](DEV_TOOLS.md) |
| **Shrine** | A resurrection shrine placed per face from the seed; defeated players stand up at the nearest | [SHRINES.md](SHRINES.md) |
| **Snapshot** | The server's 20 Hz datagram of players and bodies | [ARCHITECTURE.md](ARCHITECTURE.md) §8.3 |
| **Structure, blueprint** | A structure is a saved arrangement of blocks (a file); a blueprint is one placed as ghost blocks that players or builders fill in | [STRUCTURES.md](STRUCTURES.md), [BLUEPRINTS.md](BLUEPRINTS.md) |
| **Tier 1, Tier 2** | Tier 1 bodies are server-simulated and synchronised; Tier 2 is client-only cosmetic debris (planned) | [ARCHITECTURE.md](ARCHITECTURE.md) §7.2 |
| **Verification chunk** | The chunk under the spawn, sent in `Welcome`; the client hashes its own generation of it to choose generated mode | [FLOWS.md](FLOWS.md) §1 |
| **Water grid** | Water as a simulated depth per column in its own layer, with sleeping chunks and a held sea | [WATER_SURFACE_GRID.md](WATER_SURFACE_GRID.md) |
| **World settings** | A world's own settings (clock, water speed, mode, …) sent at join and saved with it; new ones are optional tags | [ADR 0054](adr/0054-world-settings.md) |
