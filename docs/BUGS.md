# Known bugs

Open bugs reported by the owner, with how to reproduce them and what is known. Fix them one at a time, each with a
regression test that fails first (CLAUDE.md). When a bug is fixed, move it to **Fixed**, giving its version and the test that
pins it.

## Open

### 253. Dark lines on the water (owner, 2026-12-02)

"And finally I'm also seeing a bunch of dark lines on the water that I think are lighting/shadow updates gone wrong
somehow." Not reproduced yet; suspects: a tile's flood light (the cell over each surface) read wrong or stale at a
chunk edge, or the meshed water's light at chunk borders. Owner should see: open water evenly lit, no dark lines.

### 251. Gaps between water columns at different heights: you see inside the water (owner, 2026-12-01)

"There's also gaps between columns visually where you can see inside the water when vertically displaced. So with any
water vertical displacement motion, there's gaps." Restated to the owner (to confirm): where neighbouring water columns
stand at different levels (a flood's front, a wave, a column rising beside one falling), the step between their tops
isn't closed, so you see through the slit into the water body. Not waterfalls alone: any vertical motion of the water.

Confirmed by the owner ("Yes, that's it"). Found 2026-12-01: the step cells' slopes (BUGS.md #92, an open cell's water
sloping up to a neighbour up to 1½ cells higher) left the water open in three places: a strip under a slope was
skipped as inside it though the slope rose across the face (a wedge over its low end); a slope's side beside lower water
was skipped as if that water reached the slope; and two step cells over pools at different levels disagreed at their
shared corners. Mostly fixed (`fluid_side`'s floor line, `step_water`'s band toward the surface beside it): a test meshing
water at many heights finds no sightline through the surface (239 of 20000 before). Left: a few slits where the
flood meets the banks' slopes (flooded ramps), seen in a close-up after.

### 249. A piece of the 64-block dam hangs in the air after its removal (2026-11-30)

The Dam playground's 64-block dam deleted by its scene event (the dam-break-64 recordings): a grey slab of the dam
stays drawn near its east end, standing over the flood, seconds after the rest is gone (seen from beside it at 13 s and
from downstream at 18 s). Owner should see: the whole dam gone at once.

Checked 2026-11-30 (owner: "Check if it's just not drawn or what"): **only drawn.** The server sets all 88,620 dam
cells to air at the event (`scenes.rs` `probe_the_64_dams_cells_after_its_removal`), and the page's world drops the
same 88,620 stone cells within 5 s. The slab is the old meshes of the dam's east-end chunks ([11,34,7], [11,35,7],
[12,35,7]) still shown 30 s later: those chunks were `meshing` (a job in flight) or `dirty` then, with 88 mesh jobs in
flight and 146 chunks waiting across the page, the flood's water re-meshes filling the job pool (fix 2 orders the
streamer's queue, not the workers' queue the jobs already sit in). (Chunks by the dam the page never loaded,
[12,32,7], [12,33,7], [13,32,7], are rock under the valley's side slope, rightly buried: not a fault.) Fixed
2026-11-30: a drawn chunk's re-mesh for a block change goes to the front of the workers' queue (`MeshJob::urgent`,
`Pool::submit_at`), and re-meshes for the water alone hold at most half the mesher's jobs in flight
(`chunk_stream::WATER_JOBS_SHARE`). Tests: `pool` `an_urgent_chunk_mesh_starts_before_the_meshes_waiting` (red: started
behind them), `chunk_stream` `the_water_takes_at_most_half_the_mesh_jobs_and_a_block_change_is_urgent` (red: 4 of 4).

2026-12-01: the slab still seen after the job-pool fixes was the LOD's: the section holding it straddles the loaded edge
and draws its own mesh, which waited on two starved queues (the server's propagation up to the index level behind the
flood's sections; the page's asks by level alone). Both fixed (an edit's chain first; asks by size on screen); the dam's
middle now goes in ~1 s.

### 248. Water can't run under water: the aqueduct's steep branch stops at its trough (2026-11-30)

The owner's aqueduct river (`dam_playground_aqueduct.json`, 2026-11-30): the steep branch "goes under the other". It
doesn't: the water is one surface per 1 m column (docs/WATER_SURFACE_GRID.md), and in the columns under the trough the
column's water is the trough's, so the steep branch's water stops where the trough starts (it stood 9.6 m up 20 m
before the crossing after six minutes; the shallow branch crossed over and reached its sink). Repro: `cargo test -p
dwell-sim --test scenes the_aqueduct_rivers_steep -- --ignored` (red). Suspect: by design of the 2.5D grid; a fix
needs columns holding more than one water span (layers), which is the owner's water step 4 territory (dynamic objects
over and in water). Not started: the owner decides.

### 247. The desktop app runs at ~30 fps where Chrome runs smoothly; its GPU time shows "-" (owner, 2026-11-26)

"I notice it runs at ~30fps even on mobile settings mostly held up by the GPU (wait frames maybe?). Why does it run worst
native than in chrome?" and "GPU also showed as \"-\" like nothing to measure." Found: the app was Electron 44.4.5
(Chromium 152) against Chrome 158. Its WebGPU offered no `timestamp-query` (so `render/timing.rs` measures nothing: the
"-"), and an instance launched with a debug port drew the game (1 ms of GPU work a frame) but showed a white window, its
log repeating `SharedImageManager::ProduceSkia: Trying to Produce a Skia representation from a non-existent mailbox`
every frame: the canvas's frames failing to reach the screen. Owner: "Yeah upgrade electron." Owner should see: the app
as smooth as Chrome on the same settings, with a GPU time in the perf line.
**Fixed 2026-11-26 (open until the owner's look):** Electron 45.5.0 (Chromium 156). Checked by hand (a window's drawing
can't be tested in CI): on 44.4.5 the debug-launched app's window stayed white with the mailbox error each frame and
`timestamp-query` was missing; on 45.5.0 the same launch draws the world (local world, seed 0, mobile preset) at 60/60 fps,
interval p95 18 ms, and the perf line reads "GPU 9.3 ms".

### 246. Far trees' billboards tip side to side (owner, 2026-11-25)

"Also, shouldn't the billboards not tip side to side?" (watching the before/after forest flythrough). Cause: each
billboard faces the eye exactly, but draws the nearest baked view (6 azimuths, so up to 30° off), and `imp_fs` projected
the quad's point onto that view's plane; looking down at a tree off to the side, the two planes' axes mix, so the tree
leans by about elevation × azimuth offset, and snaps when the nearest view changes. Owner should see: far trees standing
upright as the camera passes, whatever the pitch.
**Fixed 2026-11-25 (open until the owner's look):** `imp_fs` reads a ring view in the quad's own frame (its right level,
its up the tree's), so the trunk stays on the quad's vertical line; the top view, which has no up, still projects.
Test: `impostors.rs` `a_billboard_stands_upright_from_every_side_and_height` (the CPU twin `quad_uv`, every azimuth and
elevation to 80°): red before (the quad's up drew 0.79 of its half-width aside), green now; it also pins the shader's
line.

### 245. "The world's server ran out of memory" at ~3 GB on a 64 GB Mac (owner, 2026-11-25; tabled)

"On the Mac the game disconnected due to running out of memory on has 64Gb of ram. It was at around 3GB." Tabled by the
owner ("stop investigating for now, table it"). Known: the module declares no memory maximum (4 GB an instance), the
local server measured ~220 MB at spawn (#237); `workerFailure` (`client/src/net/loopback.ts`) calls a worker's
`unreachable` or `memory access out of bounds` trap "out of memory", and `unreachable` is a Rust panic in this build:
likely a crash misnamed. Next: the browser's words in the message's parentheses, or the console's `panicked at` line;
and the message telling a crash from an allocation failure. Owner (2026-11-25): "Fix the error label". Done: the panic
hook keeps the panic's message (`globalThis.__dwellPanic`) and the server's worker says it, "The world's server crashed:
panicked at …"; a bare trap is "crashed" unless the heap was within 0.5 GiB of 4 GiB (a Rust allocation failure aborts
with the same trap). Red → green: `loopback.test.ts`. The crash itself stays tabled: the next one names its panic.

### 240. The dam-break scene is built 544 m underground since 0.76

Also the Dam playground (2026-11-30): its four dams and the aqueduct were made with the old heights (land 20–76 m), so
the whole playground was carved ~500 m under the flat world's ground, a cave lit through the ground's back faces (the
owner: "It looks like we're looking at the lake top?"). Fixed for the playground (its land at 576 m; test:
`the_dam_playground_holds_four_dams…` checks each land is `FLAT_TOP_M` and open sky over the spawn, red before);
`dam_break.json` itself is still open.

Found 2026-11-24 (building `dam_blast`): `shared/theater/scenes/dam_break.json` puts its land at 32 m, the flat world's
ground before 0.76; since 0.76 that ground is at 576 m, so in the browser (`?world=flat`) the scene carves its valley
deep under the surface. Its tests pass (they read the same absolute heights), and so would the recording take
(`.claude/skills/record/videos/dam-break/`) with its camera at the old heights. Fix: its land at 576 m, its tests' and
take's heights by +544 m. `dam_blast.json` is at 576 m already. Owner should see: the dam-break recording's valley at the
flat world's ground.

### 239. Rivers stopped carrying floating trees (0.76.4, the boats' glide)

Found 2026-11-24 (dwell-sim `felling.rs` `a_trunk_afloat_drifts_downstream_and_never_settles`, red on main): a trunk
in a 1 m/s river drifted 9.5 m in 40 s, not 25–41. Cause: the glide (#220, `bodies.json` `water.glideSpeed` 1.5 m/s)
left the speed-squared drag only above 1.5 m/s relative to the water, so a 1 m/s current coupled to a log by the gentle
0.02/s linear drag alone. **Fixed** (`claude/hold-e-drain-flip`): the glide fades out over a current's first 0.25 m/s
(`dwell-physics` `predictor.rs` `GLIDE_FADE_MS`): still water, a let-go boat coasts; in a river, what floats goes with
it. Red → green: the drift test.

### 238. Felled trees fall through the world (0.76)

Owner, 2026-11-24, on 0.76.0: "In 76 something totally broke tree collision somehow, they fall through the world when
cut down?" Suspects, 0.76's changes to pieces and terrain collision: `PIECE_SKIN` 1 → 1.5 cm (#234), the settle pass
that settles a sealed-in neighbour (#234), the ground 544 m higher (rows 1152). Checked 2026-11-24: seed 0's
nearest tree to the spawn cut one row over its base lands and settles as logs natively (inline jobs and the
browser's remote jobs) and in the browser's creative world; the owner: broken in a creative world, then "Can't repro".
Open, intermittent; next time: the tree, its ground (slope, chunk edge) and whether the logs appeared anywhere.


### 237. The game's tab crashed ("Aw, Snap!", error code 11) after many reloads in one tab

Found 2026-11-24 in Claude's automation Chrome on the 0.76 branch's dev build (the owner shared the screenshot): after
~7 reloads of `?fresh=1&seed=0&spawn=portal` in one tab within ~30 minutes (each a fresh local world, flown down a
portal's shaft with the spyglass), the next reload crashed the renderer (code 11: the renderer process died, not a
Rust panic). A fresh browser loaded it fine. Suspects: memory kept across reloads in the tab (WebGPU buffers or the
workers' WASM), or the new stand-in chunks (each job worker caches up to 192 generated chunks, ~12 MB). **Measured
(2026-11-24):** no leak: 8 reloads of the portal world in one tab, the renderer process plateaus at 2.8–3.15 GB (the
JS heap ~130–150 MB). Not the stand-ins: the default spawn holds the same (meshes 642 MB without a portal near, 593
with). What a tab holds (`__dwell.memory()`), 0.76 against the live 0.75.20 on seed 0's spawn: core 263 / 180 MB,
local server 219 / 189 MB, the 4 generation workers ~200 / ~166 MB each (the mesh workers ~30–40 MB), meshes 642 /
591 MB: about 300 MB (~10%) more a tab on 0.76, its bigger world maps held in every worker. The crash was memory
pressure (the owner's Chrome running the game too, builds alongside), not a leak. Left: ~3 GB a game tab is a lot on
an 8 GB Mac; sharing the maps between the generation workers (or fewer of them) would be the lever. Open as a memory
item after 0.76.


### 236. Down a portal's shaft: the far face's sky shows through, and light comes in behind a falling player

Owner, 2026-11-24 (the 0.76 branch's local build, a portal on seed 0): "It looks like the chunks aren't loading very
far down for the portal, so I can just see the other world face's sky. And it seems like they might unload behind
as I fall, allowing light to shine down into the hole as well. What are possible solutions." Suspects: the full-detail
view is the server's sphere of 3 chunks (48 m) round the player, and the far view (LOD) can't draw a shaft a few
metres wide through the 1.15 km core, so past ~48 m nothing is drawn and the far face's sky shows; and the light
treats a chunk not held above a cell as open sky (`light.rs` `kind_of`: `open_above` when the chunk above is
`NONE`; `unload` lets "cells below it take the open sky again"), so chunks dropped above a falling player relight
the shaft as open sky. The owner picked "The tube mesh, plus #2 for lights?", then: "The possible problem I'm
wanting to correct with #2 is the structure arches will mostly block the sky/light for the tube." **Fixed on the
0.76 branch (2026-11-24):** (1) stand-in chunks down each shaft within `standInM` (96 m) of the eye, meshed from the
portals' data where the chunks aren't drawable (`portals.rs` `a_shafts_stand_ins_are_open_where_its_chunks_are_and_
solid_elsewhere`: every stand-in's open cells are the generated chunk's, the shaft's whole length); (2) the light's
sky test: a chunk not held lets the sky in only where the generator knows it open (`light_tests.rs`
`chunks_known_not_open_let_no_sky_into_a_shaft_under_them`, the old open sky its first assertion); (3) the shaft's
cells see the sky by the portals' data, under the arch (`a_shaft_sees_the_sky_by_the_portals_data_under_a_roof`,
dim under the roof before; natively seed 0's shaft at 482 m reads sky 15 with it, 0 without:
`examples/shaft_light.rs`). Seen in the browser: from the rim, bedrock walls down to the far face's sky. Open until
the owner's look.


### 232. Boulders still appear in game after their removal

Owner, 2026-11-23: "There shouldn't be boulders. These were supposed to be removed. But I've seen them in game
still." The 0.74 line took the `boulders` placement out of every biome, but kept talus (rocks at cliff bases), whose
`structures` include `dwell:proto_rock` (2 of 10) beside `talus_stone` and `talus_block`; talus is listed by every
Realistic biome (`shared/worldgen/worlds/realistic.json`). Fix on the 0.76 line, with a test that no placement a
world lists stands a boulder. **Fixed on the 0.76 branch (2026-11-23):** `dwell:proto_rock` out of talus's
`structures` (talus keeps its 1 m stones and 2 m blocks, the owner's answer); `gen.test.mjs` "no placement a biome or
world lists stands a boulder" failed before (talus) and passes after.

### 230. "Finding a place to stand" takes up to 20 s

Owner, 2026-11-23: "I've noticed it takes up to 20s. I think this benchmark may be wrong, I'm not sure. Could be for
existing worlds it's longer." Measured before: ~2 s on a new world (the spawn search for a level patch near a river).
To measure: new and reopened worlds, local and joined, in the browser and the Mac app. Owner should see: the wait about
a second or less, on new and existing worlds. WORK_QUEUE "Q&A with the owner, 2026-11-23".
Dropped 2026-11-23 (owner): "Actually can drop it, I'm getting <4/s spawn times."

### 231. Back-flooded river chunks stay in low detail

Owner, 2026-11-23: "River chunks that have been back flooded (due to damming) seem to never load in higher detail they
seem stuck in low detail (unless you move really close to load in close high detail)." A dammed river's water spreads
back over land (the water grid's edits); those chunks' far LOD sections seem never to refine, so they draw at low
detail until the near chunks load. Suspect: the LOD's refinement of a section whose water changed after generation
(its bounds or its edits not marking it for a finer level). Owner should see: a dammed, back-flooded river valley
drawn at the same detail as the land round it at every distance. WORK_QUEUE "Owner's list, 2026-11-23" §3.

### 229. The shake on a hit is barely visible, one face, one cell

Owner, 2026-11-23 (doors, ladders, dynamite: 2 hits, a shake on the first): "Look is bad, it should work like the block
damage does with showing blocks underneath. Do an actual good shake. The current one looks weird, only affects one
face, and is barely detectable. Also, I think cannons should maybe be included in this. Also the shake should affect
the "thing" as a whole, so not just the voxel of the door you hit, but the whole door." Owner should see: a door hit
with a tool shaking whole and clearly, the blocks behind and under it showing (no culled faces), the same for ladders,
dynamite and cannons. WORK_QUEUE "Q&A with the owner, 2026-11-23".

### 228. Tall grass left floating over water when water floods under its stand

Owner, 2026-11-23: "Also, tall grass should break over water and when there's no supporting stock down to a solid
block. Currently if water floods under it breaks the lower blocks but not the tall grass above the water." A stand's
cells each stand on the one under it (`needsSupport` below); the water's flooding takes the lower cells but not the
cells above them. Owner should see: water flooding under a stand takes the whole stand; no grass cell stays without
its stand running down to a solid block. WORK_QUEUE "Owner's list, 2026-11-23" §4.

### 227. A player in a hull's dry air below the waterline swims as if in the sea

Owner, 2026-11-23: "the general water plane that a dynamic object with air inside of it, shouldn't affect the player,
buoyancy, walking/swimming etc within that air (obviously if it's flooded it should affect them still)." The
controller's water reads the world's water cells alone. Owner should see: walking in a boat's dry inside below the
waterline as on land, no underwater look or sound; swimming once it floods. With #221 (one rule: a hull's dry air
overrides the world's water). WORK_QUEUE "Owner's list, 2026-11-23" §1.

### 225. A tree's leaves don't fade near the camera as a leaf block does

Owner, 2026-11-23: "Leafy leaves should fade like the leaf block when you get close to it." Owner should see: a tree's
leaves dissolve as the camera comes close. WORK_QUEUE "Owner's list, 2026-11-23" §4.

### 224. The disturbed sea never settles: fountains and splashes keep moving

Owner, 2026-11-23: "Ocean water not settling when affected on the surface, but creating big fountains and splashes and
that move around constantly (until I get far enough away?)." Owner should see: the sea disturbed settles back flat in
seconds. WORK_QUEUE "Owner's list, 2026-11-23" §3.

Owner, 2026-11-23: "Currently if you place a block one block above sea level over the ocean, so it's almost touching
the water surface, but just above it not in it, it causes the water to be immediately affected, often resulting in
explosive fountains of water or acts like a dam." A repro: a block one row over the sea's surface. Owner should see: the
sea untouched by a block above it, no fountains, no damming.

### 223. Ladders and doors don't work on moving bodies

Owner, 2026-11-23: "Ladders and Doors should work normally on dynamic objects." Owner should see: a ladder on a ship
climbs, a door on a ship opens and closes with Use. WORK_QUEUE "Owner's list, 2026-11-23" §1.

### 222. Moving bodies that already exist aren't synced to a joining player

Owner, 2026-11-23: "Pre-Existing dynamic objects should be synced across the network." Owner should see: a player
joining sees the rafts, boats and felled logs already in the world where the host does. WORK_QUEUE §1.

2026-11-24, not reproduced: the server sends every body at join (`server.rs`, after `Welcome`), and two tests pass
on main: `ships.rs` `a_second_player_joining_is_sent_every_body_already_afloat` (a raft and a body built later, both
faces) and `game_local.rs` `a_raft_already_in_the_world_is_seen_by_a_player_joining` (spawned, drawn, posed where the
server has it). The WebRTC link opens all its channels before the host connects a guest. Owner, 2026-11-24: "It was 2
chrome browsers on the same device. Using host and codes from the menu. Any dynamic bodies added before joining were not
visible. Unclear if they were present, but I couldn't see them. They were floating boats, not sure if it's relevant."
**Cause and fix (`claude/join-sync-early`):** over WebRTC each data channel arrives on its own, so the world channel's
`EntitySpawn`s of the bodies already there could arrive before the control channel's block registry and `Welcome`; the
session dropped world messages that came mid-handshake (`session.rs` `on_reliable`), and spawns are sent only once
(chunks recover: they keep streaming). Now the session keeps them raw (at most 8,192) and replays them once the
handshake is over, mapped by the registry. Red → green: `session.rs`
`a_world_message_that_overtakes_the_welcome_is_kept_for_the_game`. Owner should see: in two Chrome windows (Host, then
the code), the boats already afloat on the host's world show for the guest.

### 221. Water shows inside a hull from below and above

Owner, 2026-11-23: "Water inside of dynamic objects should not visible from underneath or above. It needs a dynamic
clipping, not column-based, since dynamic objects don't align with columns." H3 part one (0.75.14, CANNONS.md §12)
hides the lake in each hull's turned dry-air box (the four nearest); the owner still sees it. Owner should see: no
water drawn in a hull's dry inside from any side, at any turn. WORK_QUEUE §1.

### 219. A Realistic snow line's edge reads speckled (small patches)

Found 2026-11-18 (0.76's deeper seas moved the biome-border windows `realistic_bands` samples): on seed 4065579781 face
A at (−21950, −8850), ~1,020 m above the sea, grass, snowy grass and stone meet in patches averaging 1,178 m² (the
speckle bar was 1,500 m², WORK_QUEUE item 15: "speckled terrain looks gross"). The bar is 1,100 m² until this is looked
at. Owner should see: a snow line on a Realistic mountainside as broad patches of snow and grass, not speckle. Check it
in the browser: `?worldgen=test:realistic&seed=4065579781&fresh=1&at=-21950,1120,-8850`.

### 218. The ship's wheel always faced north

Found 2026-11-18 (not reported): the mesher's style kept a block's facing only for the ladder look, so the wheel look
(0.75.15) drew facing north whichever way it was placed. Fixed: every look carries its facing (`style.rs`); test
`dwell-mesh` `a_ships_wheel_turns_with_its_facing` (both faces), red before.

### 217. Slopes show holes when a block edge next to them is damaged

Owner, 2026-11-18: "One bug I'd love to prioritize is slopes show holes when damaging block edges next to them." Owner
should see: hitting a block beside a slope (its damage look, cracks and dents near the shared edge) leaves the slope
drawn whole, no gap or see-through hole where they meet. Priority (owner); next after the wall torch.
Fixed 2026-11-18: a slope's (shaped cell's) sides were culled where its neighbour covered them, damaged or not; the
cube (#187) and the log (#190) already drew theirs toward a damaged block. `shaped_voxel` now draws a side toward a
damaged cell (in the chunk or its border). Test `dwell-mesh` `a_slopes_side_toward_a_damaged_block_draws` (both faces),
red before.
Owner, 2026-11-18, on the wall torch screenshot: "The flame doesn't line up over the torch in that wall torch
screenshot." Fixed 2026-11-18: the flame stood over the cell's middle, the stick's top (sheared toward the wall below
the cell's top) beside it; the flame now moves by the lean at its base (`dwell_blocks::lean_shift`, `Cross::lean_out_m`),
on the ground and on bodies (turned with the body). Test `dwell-mesh` `a_wall_torchs_flame_sits_on_its_drawn_stick`
(both faces). Browser checks: the flame on the stick's top; a pickaxed stone beside a slope shows the slope's side in
its carved edge.

### 216. A cannon on a body splits when the body breaks apart under it

Owner, 2026-11-18: "Also ensure you check every one of the 4 cannon blocks to see if it is destroyed. I noticed half of
cannons fall off the boat, when breaking the bottom on the boat, if hanging over the edge." A body that splits
(`Felling::break_cell`'s connected groups) can part a multi-cell block's cells between the pieces. Owner should see: a
cannon stays whole when the deck under it is broken: it goes with one piece, or comes off whole.
Fixed 2026-11-18: a split alone keeps a cannon's four touching cells together; the parting was a ball's: its smash and
loosening took body cells one at a time (`take_body_cell`). Now taking any cell of a multi-cell block takes the whole
block (`parts::partners_in` by the body's face): destroyed together, or knocked loose as one piece. Test:
`tests/ships.rs` `a_ball_taking_one_cannon_cell_takes_the_whole_cannon` (both faces; red: 3 cells left).

### 215. Dragging a line on a moving body by turning the camera doesn't follow the line

Owner, 2026-11-18: "Also dragging in a line by rotating the camera doesn't seem to work correctly on a dynamic body. It
doesn't follow the line." (#209's stroke places against whatever face is aimed at; the world's drag keeps to the line it
began.) Owner should see: a held Place swept along a raft lays a straight row in the body's grid, as on the ground.
Fixed 2026-11-18 (client): a held Place on a moving body runs the build modes' drag (`BuildDrag`, a second one in the body's mode) in the body's grid, set beside a world cell near it (`BodyDrag`, `BodyGridDrag`): the aim turned into that grid, each fill a body place against a filled neighbour (`body_place_against`). Browser check: Line mode on a raft turned 30 degrees built a column of four as the aim rose, as the ground's built three. Test: `dwell-client` `a_body_strokes_cell_goes_against_a_filled_neighbour`.

### 214. No bridging help on moving bodies

Owner, 2026-11-18: "I notice I can't use the bridging helper on dynamic objects, I want to be to do that." Owner should
see: Place held over a raft's edge with nothing targeted builds on ahead along the body, as it does over the world's
edges.
Fixed 2026-11-18 (client): with nothing aimed at and the player on a built body, `build_drag::edge_target` runs in the body's grid (`Game::body_edge_place`): the block goes over its edge against its neighbour and, held, the body stroke bridges on. Browser check: over a 30-degree raft's +z edge, held Place laid (3, 1, 6), (3, 1, 7), (3, 1, 8) out from its deck.

### 213. Cannonballs float on water

Owner, 2026-11-18: "Cannonballs shouldn't settle on the water surface or float, they should sink and settle flooded on
the bottom." Cause: the buoyancy counts a body's whole ½ m³ cell, so a ball's ~500 kg of displaced water outweighs its
455 kg of steel. Owner should see: a cannonball that lands in water sinks to the bottom and rests there, the water still
round it.
Fixed 2026-11-18: buoyancy by the ball's sphere; settling flooded into a liquid's cell (docs/CANNONS.md §13).

### 212. Torches can't be placed on a moving body

Owner, 2026-11-18: "Placing torches on dynamic bodies should work too." Owner should see: a torch placed on a raft's
deck (or against its side) stands there and moves with it.
2026-11-18: the server places a torch on a body whole since the multi-cell fix (#208's, 0.75.1); test `tests/ships.rs` `a_torch_placed_on_a_raft_stands_there_whole` (both faces). A torch on a body doesn't light yet (the lights come from the world's cells). Browser check to come.
Owner, 2026-11-18 (the deployed build): "The torch was very broken in the deployed build, placed but completely broken
visually, no light, no flame." Open: a torch on a body is drawn by the body mesher (its cross look and its flame, made
for the world's cells, aren't there) and lights nothing (the lights come from the world's cells).
Fixed 2026-11-18 (client): a body's light sources (`dwell_world::is_light_source`, the world's rule) give their flame
(`body_flame`, the look's base over the cell's floor along the body's up) and a placed light (Torch shadows) at their
poses each frame (`Pieces::light_cells`). Browser check at dusk: a torch placed on a raft turned 20 degrees stands on its
deck with its flame and glow (the flood light, the world's, doesn't come from bodies).
2026-11-18: its light no longer needs Torch shadows. A light riding a body (`PlacedLight::riding`) is drawn as a held
torch's is, at full strength, unshadowed when it has no map, with Torch shadows off too (`render/lights.rs`; test
`a_torch_riding_a_body_lights_like_a_held_one`). Browser check at midnight with `?torchshadows=off`: a torch on a raft's
side lights its deck and the water round it.

### 211. A cannon placed on a moving body faces the body's grid's way, not the way it was placed

Owner, 2026-11-18: "Placing a cannon should always face the cardinal direction placed, even on dynamic bodies." The
client picks the facing in the world's terms; on a turned body that facing is read in the body's own grid, so the
cannon comes out turned with the body. Owner should see: a cannon placed on a raft points the way the player faced
(the nearest of the raft's four sides to it).
Fixed 2026-11-18 (client): a block placed on a body is faced by the look turned into the body's grid (`BlockInteraction::faced_for_body`), the nearest of its four sides. Test: `dwell-game` `a_cannon_on_a_turned_body_faces_the_way_it_was_placed` (both faces).

### 210. Breaking one cell of a cannon on a moving body breaks only that cell

Owner, 2026-11-18: "Breaking one cannon block, should break the whole cannon not 1 of the 4 blocks." On a body, a
multi-cell block's break took only the cell hit (in the world it takes all, `parts`). Owner should see: breaking any
part of a cannon (or a door, a tall torch) on a raft removes the whole block.
Owner, 2026-11-18: "Breaking one cannon block on a dynamic body. Is the issue spot, seems like breaking a cannon block on
normal terrain works as expected."
Fixed 2026-11-18 (server): a body cell's break takes its multi-cell partners (`parts::partners_in` by the body's face). Test: `tests/ships.rs` `breaking_one_cell_of_a_cannon_on_a_raft_breaks_the_whole_cannon` (both faces; red: 3 cells left).

### 209. Drag building on a moving body stalls after a few blocks, placing at the same spot

Owner, 2026-11-18: "Drag building on dynamic bodies seems to break after the first few and just keeps trying to
place in the same spot." Suspect: body edits aren't predicted (a body's new cell shows only when the server's
`BodyEdit` arrives), so the drag stroke's next step aims at the same face again. Owner should see: a held Place
dragged along a raft lays a row of blocks on it, as on the ground.
Fixed 2026-11-18 (client): a held Place on a moving body (afloat, turned) starts a body stroke (`Game::body_drag`): once held 150 ms, each frame the aimed face of that body gets the block beside it, one request a cell (`body_drag_skips`), at the edit pace; a held body lined up with the grid drags in the world's cells as before. Test: `dwell-client` `a_body_stroke_sends_each_cell_once` (face-a-only: the body's grid). Browser check to come.

### 208. Can't build on an existing moving body (a raft) any more

Owner, 2026-11-18: "What's the current process to build a raft as a normal player in creative? I noticed I can't
build on existing structures anymore, I think that's a bug." / "Existing dynamic structures". Placing a block against a
built body's cell (a raft started from a build platform) no longer joins it. The server's place-on-body tests
(`dwell-sim` `tests/built_bodies.rs`) still pass, so the suspect is the client (its body target, or the place path
before `edit_body`: 0.74–0.75 added a Use branch for body blocks with a `use`). Owner should see: in creative, a block
placed against a raft's side or top joins the raft and moves with it.
Owner, 2026-11-18, more: "I think there's some specifics there that are missing too, because I think if you build off
of the platform blocks instead of the neighboring blocks, breaking the platform blocks may break your raft in pieces,
making only some of the blocks live." (Suspect: blocks placed against a platform block's side, not on a body cell,
go into the grid, or start their own body; when the platforms break, only the cells of the held body move.) Owner
should see: however a raft is built over its platforms, breaking the platforms lets the whole raft go as one body.
Investigated 2026-11-18 (the owner: it was a raft afloat in water): in the browser, planks placed on a held raft, on a
free one on land and on one afloat in the harbour scene's lake all joined it (the dev tool `d.scene('bodies')`). Found
and fixed: a **multi-cell block** placed on a body (a cannon, a door, a 1 m torch) put only its first cell there; it
now goes in whole, laid out in the body's grid by the body's face (`parts::partners_in`, `Felling::place_cells`; test
`dwell-sim` `tests/ships.rs` `a_cannon_placed_on_a_raft_goes_in_whole`, both faces, red with the fix off: one cell).
Still open: the planks case on the owner's raft (not reproduced: needs the owner's steps), and the platform-sides case.
Owner, 2026-11-18: "It was a log raft, I tried to place any blocks on it."
Found 2026-11-18: a built log raft afloat takes blocks (server test and browser); the owner's was felled logs, natural
bodies, which by design took no placed blocks. Owner's answer: natural bodies take placed blocks "Only floating ones":
a block placed on a natural body afloat makes it a built one (a raft); on land natural pieces stay break-only.

### 197. Billboards and full trees both drawn at once, and staying that way

Owner, 2026-11-16: "Another bug that's probably affecting performance is I'm seeing both billboards and full detail
trees showing at the same time, not like just when transitioning, but both fully visible and static." Suspects: the
billboard's hand-over to the chunk's full trees never completes for some trees (a chunk meshed with its trees while
the far layer still counts it as not loaded, or the two decide by different distances). Owner should see: each tree
drawn once, as a billboard or as the full tree, never both except during the brief fade.

Owner's repro (2026-11-17, 0.73.0 sha 0da2f58, seed 2552213262, generator 8; three block dumps and screenshots, each a
closer fly-in toward the same trees, looking yaw 253.7°, pitch −34°): "First screenshot is trunks and billboards (I
thought we weren't handling trunks separately from leaves now, so this one was surprising), second is full trees and
billboards at the same time, and third is one of the trees is now just tree, no billboard, and one tree is still full
tree + billboard."
- Stage 1, feet (−12658.6, 131.9, −6893.3): near trees drawn as a bare trunk under a billboard canopy (the trunk
  meshed, the leaves only as the billboard).
- Stage 2, feet (−12701.7, 101.3, −6905.8): full trees (meshed leaves) and their billboards both drawn.
- Stage 3, feet (−12725.6, 84.3, −6912.8): one tree full alone (fixed), the other still full + billboard.
Suspect, from the stages: the billboard is dropped per tree (or per chunk) only when the tree's leaf chunk is meshed
and the billboard layer is rebuilt; a tree whose trunk chunk meshed first, or whose billboard's LOD node was not
rebuilt after its leaves meshed, keeps its billboard (stage 1: the canopy still a billboard over a meshed trunk).

**Cause found and fixed (2026-11-17, after 0.73.8; open until the owner's look):** the far trees' impostors drew each
tree at its generated stage, while the server grows the real tree a stage every `daysPerStage` days (oak and pine 1.5–3)
from day 0. The owner's world was ~17 days old (20,477 s at 1,200 s a day), so the real crowns had outgrown their
billboards by several stages: the tree map gave each tree only its billboard's bounding radius, the grown crown's outer
leaves fell outside it, owned by no tree, and were drawn real within `inM` while the impostor drew too (stage 2), and a
tree switched only where its smaller radius reached (stage 3). **Fix:** one growth rule (`growth::due_stage`) for the
server's records and the impostors (`impostor::FarTree::grown_by`); the client re-packs its far tree tiles at the world
day (its world clock over the day's length) every eighth of a day (`render/impostors.rs` `set_day`), so each
billboard is its tree's current stage and its bounding radius covers the real crown; `?growth=N` passes to the client
too (`setGrowthSpeed`). Tests: `dwell-worldgen` `a_far_tree_grows_as_its_real_tree_does` (every species, the server
record's stage on days 0–400), `dwell-client` `the_far_trees_are_drawn_grown_by_the_world_day_repacked_each_eighth`;
red with `grown_by` returning the generated tree. Stage 1 (trunks with billboard crowns) is by design: only the leaves
hand over to the impostor; the trunk is the chunk's mesh, drawn as long as its chunk draws (the owner's question).
**Correction and the mesh's half (after 0.73.9):** stage 1 is the same bug. Past the hand-over a chunk skips a listed
tree's logs (owner, 2026-11-15: "fold trunks into billboards"), but a cell counted as the tree's only inside its
generated box (`tree_tints`), so a trunk grown taller and a crown grown wider drew beside the billboard. Each species
tree's box now covers its full-grown tree (`grown_bounds`, memoised by species and seed), and a chunk asks for trees
16 cells wider. Test: `leaf_tints` `a_full_grown_tree_lies_in_its_owners_box` (both faces; red with the generated
boxes, green now).

**Reopened 2026-11-23 (owner):** "#197 is not fixed still seeing all kinds of overlap with billboards and trees, likely
not noticed since trees grow and have many possible states and distances. We likely need better (non-visual) testing
around this." To do: a non-visual invariant over every species, growth stage, seed variant and world day, at every
distance band: each tree is drawn exactly once, its full mesh (leaves and logs) or its impostor, both only within the
fade, decided from the same data the renderer and the chunk mesher use (the hand-over distance, the tree's box, the
far tile's stage); plus a counter in the dev telemetry of trees drawn both ways in a frame, read by a bench flight
through a forest. Owner should see: flying over and through forests at any day, no tree drawn as billboard and full
tree at once, no trunk beside a billboard.
**Fixed 2026-11-25 (open until the owner's look):** the invariant test `crates/dwell-client/src/render/tree_once.rs` (every
species, stage, seed variant, 6–110 m coming and going, both faces; decided by the renderer's own rules) found three
causes. (1) A chunk drew all its listed trees' logs while its nearest point was within ~70 m, so a tree 54–90 m off,
already its billboard, drew its trunk too (red: bush stage 0 at 59–70 m coming). Now each tree's logs are their own run
in the mesh (`tree_log_runs`) and draw while the tree is (`tree_logs_drawn`). (2) The fade map owned a column by the
billboard's radius, from a baked variant at the nearest baked stage, not the real tree; the meshers owned leaves by the
full-grown box (red with the radius: oak stage 13 drew 2–15 real cells under its billboard at 52–55 m, and 19 cells
missing while near). Now the map owns columns by the meshers' rule over the same box (`FarTree::columns`, `rows`,
`tree_tint::column_rank`; the meshers' tie on height dropped, a column has one owner). (3) Big crowns (a big-seeded old
pine's leaves 72 m from its baked crown's centre) lost their far leaves past the 70 m leaf reach while the tree was near;
a tree now switches by its box's farthest point less 10 m when that is farther. Not done: the telemetry counter and
the bench flight; a giant still draws its baked variant's size as its billboard.
**Regression found in the before/after video (2026-11-25, 0.76.20):** the third fix makes a giant (a big-seeded pine
whose full-grown box reaches ~90 m up) its billboard at every distance: its box's farthest point never comes within
the 70 m leaf reach, so it never switches back, and its billboard is a normal tree's size. A giant 20 m off the
camera's flight drew in 0.76.19 and was missing in 0.76.20. The test passed because "drawn once" held (as the
billboard alone); it needs a check that a tree within `inM` is its real self.
Owner: "Cap + true-size billboards". Fixed 2026-11-25: the early switch is at most 16 m (`EARLY_SWITCH_M`), and each
billboard is scaled to its real tree's height (`Config::scale_of`, the instance's fourth tint byte). The test now also
checks that a tree within `inM` − 16 m is real, that a real tree misses only leaves past the reach, and that a
billboard is its tree's height (within a quarter, or 1 m). Red before: an old-oak giant sapling a billboard at 32 m;
an oak sapling 2 m tall drawn as a 5–6 m billboard.
Seen in the v2 video (0.76.22, 2026-11-25): the forest world's far trees are scaled 0.3–2.5× (a third or more of
its old pines and oaks 1.5–2.5×, measured on a tile's far tree list), so the canopy reads much taller than before,
and the biggest billboards are soft (a 64 px view stretched 2.5×). **The owner saw giants with their billboards at once
in it:** a leaf hands over with the nearest trunk (the meshers' rule, which can't know which tree grew it), so a
giant's outer leaves (its crown 10–16 m across its neighbours' trunks) follow the neighbours, and the capped early
switch makes the giant its billboard up to 16 m before they switch: in between, its billboard and part of its real
crown draw. `tree_once.rs` checks one tree alone and missed it; it needs neighbours.
Owner: "Leaves follow their own tree". **Fixed 2026-11-25 (open until the owner's look):** the mesh workers ask the
generator which trees' current stages grew each cell (`tree_claims`, the growth day in the mesh job); leaves and logs
are meshed in runs by those sets, drawn while every tree of the set is real, and a leaf fades by its own tree's state
(its anchor packed in the vertex). A chunk of trunk alone now lists its trees too (its logs drew always). Tests:
`tree_once.rs` `every_tree_in_a_stand_is_drawn_once_beside_its_neighbours` (a 64 m stand of the forest world, the
camera through the canopy both ways, both faces): red with the old rule (a real tree's leaves missing, following a
neighbour's billboard), green now; `mesher_tests.rs` `a_leaf_hands_over_with_the_trees_that_grew_it`.
Owner (2026-11-25): "These should be concretely testable, even unit testable" (the gaps left: cells meshed without
their trees, a real tree that differs from the model). Unit tests added: `forest_world.rs`
`every_cell_the_generator_places_for_a_tree_is_claimed_by_it` (green: generation and the growth model agree),
`a_tree_a_stage_either_side_of_the_clients_day_is_wholly_claimed` (red: on the day a tree came due, the stage the server
may still hold was unclaimed; now a tree claims its due stage and one either side), `mesher_tests.rs`
`a_leaf_no_tree_grew_is_no_trees` (red: with claims, a player's leaf still went to the nearest trunk's billboard; now
it is no tree's, drawn always), `jobs/mod.rs` `a_chunk_mesh_job_hands_every_tree_cell_over_with_its_trees` (the
client's only world-chunk mesh path gives every tree leaf face its trees). Not fixed: baking more or bigger variants for
giants would sharpen them.

### 196. Realistic's rivers don't start in the mountains

Owner, 2026-11-16: "our rivers in realistic don't seem to come from the mountains, just random points in the world."
Owner should see: Realistic's rivers rise in the mountains (or high ground) and run down to the sea, not start at
random points.
Suspect (from the code, not yet measured): a river is drawn only from where the cell's accumulated discharge reaches
the profile's `river_threshold` (0.4, `hydrology/rivers.rs`): the water gathering on the mountain above that point
isn't drawn, so every river appears to start part way down, wherever its catchment first gets big enough. The
orographic rain (`rain.rs`) also leaves lee slopes dry, so some start far from any peak. Fix options for the owner:
(a) draw each river's headwater as a thin stream traced up its largest tributary to the ridge, (b) a lower threshold
with narrower small rivers, (c) both. Confirmed for seed 7 face A (`realistic_map --rivers`): 36 rivers, 32 from
springs; the springs' heights as a percentile of the land: p10 6, p50 16, p90 50, none above the 75th. Every river
rises on the plain south of the snowy range; none starts in it.

### 195. Grey speckles across the map at medium and far LODs

Owner, 2026-11-16: "I'm seeing big gray speckles across the whole map at medium to far LODs and they seem to mostly
(sometimes entirely) disappear when up close. Some of them at least seem to come from cores inside of terrain or the
random "rocks/boulders" scattered about." Suspects: the LOD's downsampling picks a buried stone/core cell or a lone
boulder cell as a far cell's surface (a minority material winning a coarse cell, or a cell inside the ground exposed
by the coarse mesh). Owner should see: no grey speckles at any distance; far terrain shows the material it shows up
close.
Part 1 (2026-11-17): at LOD levels coarser than the trees, a share of columns took a placement's commonest block on
top: stone for boulders and talus, grey specks far off that the real 1–3 m rocks replace up close. Placements now
say `lodCanopy` (false for boulders and talus). Test red → green: `placements::rocks_put_no_tint_on_distant_terrain`.
LOD rows only (the Realistic golden's 68 lod rows, no chunk row): a look, not a new line. At seed 7's spawn it
changed ~35 pixels of a frame, so it is not the main source there: **open**, a screenshot or a spot of the speckles
asked of the owner (suspect next: a coarse cell on a slope taking the stone under the soil as its surface).

### 194. The game stalls every few seconds while grass grows

Owner, 2026-11-16 (M3 Max, "well under 10ms on everything else"): "I've noticed the server stuttering a bit while I'm
sprint jumping/sliding around this area", "It's a periodic stutter. But quite visible and stalls the player
movement." Their block dump (0.71.14, seed 3218026833, at (−3357, 34 m, −3764)): its last 256 edits are all tall grass
growing (`Rebake`), in two batches 1500 ticks (25 s) apart, 59 and 197+ cells. Cause: the grass step ran every 5 s of
the tick and grew up to 64 chunks at once (each its 32 × 32 columns' envelope), their writes going out as one
modification: after a world day's rollover every loaded chunk is behind, so the server's tick and the clients'
re-meshing spiked every 5 s until all had grown. Also (owner: "there's almost always a stutter going through the
portal"): the tree growers looked at up to 256 newly loaded chunks for their trees in one tick every 5 s (~0.25 ms
each natively, 4.6 at worst: ~60 ms), after every big load. Fixed: grass 2 chunks and tree scans 4 chunks every tick
(`grass.rs` `CHUNKS_PER_TICK`, `growth.rs` `SCANS_PER_TICK`); red → green `tests/grass.rs`
`the_grass_step_spreads_its_chunks_over_the_ticks` (64 in one step) and `tests/growth.rs`
`the_growers_look_at_new_chunks_a_few_a_tick` (100 in one tick). Owner should see: no periodic stall moving through
grass or a portal.

Priority 0 (owner, 2026-11-16: "I don't think we resolved the root cause ... the server never drops below 60fps"),
measured in the browser (bench `stutter-run`) and natively (`tests/tick_budget.rs`), round 2:
- Trees: a due tree grew all at once every 5 s (giants' stages ~3 ms each natively, two a step) → one tree a tick,
  its two stages grown into a cache on earlier ticks (`dwell_worldgen::growth::warm`); a step's knocked-ground
  check skipped for a tree's own cleared cells (the biomes' densities worked out for each, ~2 ms).
- Grass and trees read an edited chunk "as generated" by regenerating it on the tick (~4 ms natively each) → the
  generation jobs' pristine copies (`pristine`, the server's cache), the step waiting for them; grass's spread test
  probed a slow set ~96k times a chunk → the few sprouts tested directly; its chunk reads copied once each.
- The growth terrains (~0.6 s in the browser) were built on the first tick that needed them → once, shared, at a
  join (behind the loading screen).
- Collision: a reach build reads its neighbours, generating 9–12 chunks on one tick (~100 ms in the browser) → on
  the server a build waits for neighbours the jobs haven't brought (they're asked for first), at most 2 generated a
  tick (`Players::set_reach_generates`); the look-ahead, the falling pieces' boxes and `sync`'s rebuilds the same.
Natively the worst tick went 31.8 → 3.0 ms; in the browser no chunk is generated on the tick any more. Still over
budget in the browser: the save (20–38 ms at once), the join's first second (growth, ecology, water ~100 ms),
growth bursts (~30 ms) and collision builds (~20 ms): next.
Round 3: the autosave every 5 s committed one transaction with a file sync (20–40 ms in the browser) → autosaves
commit lazily (`SaveBatch::lazy`, redb `Durability::None`), durably the first and once a minute and every host
`save_now` (a close, a page hidden); a test pins a lazy save kept by the next durable one. The once-a-minute durable
commit is still one ~60 ms tick in the browser: next, with the join's first second (~100 ms).
Round 4: the durable commit waits for a moment nobody moves (2 s without movement input, a minute or more after
the last; forced after ten minutes; `a_durable_save_waits_for_a_still_moment`); tree scans 1 chunk a tick; the
browser's local server takes the phone tier's collision budgets (1024 cells, 1 chunk ahead) and never generates a
chunk for its collision (0: ~35 ms each in WASM; the reach waits for the jobs, a player inside new ground lifted
onto it); each phase's longest tick reported (`max.<phase>`, µs). The join's ~100 ms is in the server's first
second, behind the loading screen. Browser run after round 4: no chunk generated on the tick, no save spike,
terrain ≤ 12 ms; still over budget: **growth single ticks 9–25 ms** (a giant tree's stage grown, or a grass
chunk, in WASM ~10× native).
Round 5: a tree's stages grow in the server-jobs worker (job "TJ1", answer "TD1": `species::Grown` as bytes,
`growth::keep_grown`); with remote jobs a due tree waits until both its stages are kept. Browser run: every advance
≤ 15.8 ms (growth ticks 11–14 ms, now grass chunks). Next: grass chunks off the tick too.

Round 7 (2026-11-17; owner: "I'm getting big hitches while flying at 362 m/s"): bench `stutter-fly` showed the
server's `terrain` phase at 39–71 ms ticks for ~10 s after take-off. Cause: the air test's sky floors (a chunk
column's heights, ~1 ms natively, several in WASM) computed on the tick by the collision's neighbour checks
(`would_generate`), and by the controller's probe, swim and shape reads (`VoxelWorld::read`) of chunks not yet
loaded: at 362 m/s new columns every tick. Fix: the world's tick-safe air test (`set_air_known`): reads of an
unknown chunk read as air, the collision waits on it, and its column is wanted first. Tests red → green:
`terrain::air_tests::the_reach_waits_for_unknown_sky_floors_instead_of_computing_them` (336 sky floors in one
reach → 0) and `voxel_query::a_probe_reads_an_unknown_chunk_as_air_without_a_sky_floor`. The harness
(`TICK_FLY=1`, its input fixed: its sequence numbers had been past `MAX_SEQ_AHEAD`, so no earlier harness run
moved its player) natively: p99 17.5 → 0.94 ms, max 28 → 8.6 ms. Browser: flight's worst tick a second 1–6 ms
(was 39–71) except take-off's growth (16–22 ms); the sprint run's terrain ≤ 15 ms (a first try without
`want_first` made a 166 ms burst there: the look-ahead's columns came too late). Left: growth at take-off
(16–22 ms), the join's first second (ecology ~25 ms).

Round 8 (2026-11-17): the take-off's growth ticks were the tree scan: `trees_in_chunk` ran the placements over a
chunk's whole 32 × 32 column (~1–5 ms natively) for every chunk stacked in it. The scan now places a column once
(`Growers::trees_in_column`, kept per column and face, 4096 columns) and picks each chunk's trees from it. Test red
→ green: `growth::the_scan_places_a_column_once_for_its_stacked_chunks` (65 placements for 25 columns → 25). Left:
one placement per new column on the tick (~5 ms natively at take-off): next, off the tick like the sky floors.

Round 9 (2026-11-17): a new column's tree placements left the tick. In the browser (`jobs_remote`) they are the
server-jobs worker's job ("GJ1" → "GD1" with the column's `Records`), two out at once, the scan recording the
chunks whose column has come; elsewhere a quarter column a tick (`Growers::trees_in_column_part`, the four
quarters the column's trees: a test on both faces). Tests red → green: `the_scan_places_a_quarter_column_a_tick`
(4 quarters in a tick → 1) and `a_remote_server_places_tree_columns_in_its_jobs_worker` (61 quarters on the tick →
0, the trees still recorded). Harness: flight's worst tick 2.7 ms (was 4.9–6). Left: grass's quarter passes cost
5–12 ms natively once a world day passes in the sprint run: next.

Round 10 (2026-11-17): grass's quarter passes regenerated their chunk on the tick: a chunk unedited when picked
needed no pristine copy, but its first quarter's own grass edits it, so each later quarter regenerated it to read
it as generated (3–12 ms natively a quarter; an edit by a player between quarters did the same). Now a chunk's own
and its neighbours' cells are copied as their pristine ones when picked (unedited), and a quarter whose chunks
lack a copy waits for one instead. Test red → green: `the_tick_never_regenerates_a_chunk_to_grow_grass` (3
regenerations → 0). Harness sprint: worst tick 11–12 → 7.8 ms, growth off the worst list. Left: the sprint's
collision ticks (~7 ms natively), ecology at the join.

Round 11 (2026-11-17, a finding): the sprint harness's ~7 ms collision ticks are tree growth. A grown stage's logs
change collision (`collision_revision`), and `TerrainCollision::sync` rebuilds the chunk and every shaped chunk
round it (6–16 builds, 2–7 ms natively). The harness grows a world day every 20 s (60×), so it shows these all the
time; at the game's speed a tree grows a stage every few days. Kept as a smaller item: if it shows in the browser,
budget `sync`'s neighbour rebuilds (the edited chunk at once, its neighbours a few a tick) or rebuild a neighbour
only when the change touches the shared border.

Round 13 (2026-11-17; owner: "There's a lot of trees, so once every few in game days is still probably pretty
often."): a chunk keeps per side the collision changes within two cells of it (`Chunk::side_revision`), and
`TerrainCollision::sync` rebuilds a shaped neighbour only when every side of the changed chunk facing it changed
(a neighbour reads only those cells). Test red → green:
`an_edit_away_from_the_border_rebuilds_no_shaped_neighbour` (2 builds → 1); the border test still rebuilds both.
Also: making room for a picked grass chunk's pristine copies cleared its own (one regeneration, 12 ms natively):
the clear now keeps them (no automated test: the copies are private; the harness shows `GRASS REGENERATED 0`).
Harness sprint at 60× growth: worst tick 5.3 ms (was 8.5, failing the 8 ms gate); collision ticks 7.7 → 4.7 ms.

### 193. Leaves left hanging in the air after a tree is cut down

Owner, 2026-11-16: "Sometimes leaves hang in the air after cutting down a tree, possibly after settling. Leaves should
only be attached to trees or fall to the ground and settle there." (Photo: a few leaf blocks floating in the open sky
over a meadow, no trunk near.) Owner should see: no leaves left floating; a felled tree's leaves go with it or fall to
the ground.

### 192. Growing tall grass stacks with gaps instead of stretching

Owner, 2026-11-16: "I see the tall grass is like stacking when it grows but that's not right at all, it's supposed to
extend or stretch up. That looks really bad stacked with gaps." (Photo: tall grass two and three cells high drawn as
separate short tufts one over another, gaps between them.) Owner should see: tall grass that grows taller as one
stand, its blades stretching up, no stacked tufts or gaps.
Reopened 2026-11-23 (owner): "we need to correct the way these render connecting vertically because it looks like 3
separate and non-connecting tall grass pieces stacked on top of each other which looks bad." The stalk cells under the
top cell's blades still read as three stacked pieces. With it, the stand's maximum goes from 2 m to 1.5 m ("max grass
growth to 3 blocks, 1.5m"). WORK_QUEUE "Owner's list, 2026-11-23" §4.

### 191. A fallen tree's logs settle out of line

Owner, 2026-11-16: "I'm also seeing settling tree logs not matching their alignment, this is probably due to the
original implementation and the later update to make them settle better. I haven't chopped this fallen tree at all"
(screenshot: an unchopped fallen trunk lying as separate log pieces at different heights and offsets, ends
staggered, not one straight trunk). Owner should see: a felled tree lies as one straight trunk, its logs in line.
Looked into (2026-11-16): a 2 x 2 trunk resampled onto its side is one straight box at any rest offset
(`felling.rs` unit test), and a giant's 2 x 2 trunk with a crown felled on flat ground, over a bush too, lies as one
straight trunk (`tests/felling.rs` `a_two_by_two_trunk_with_a_crown_settles_as_one_straight_trunk`). Not reproduced
yet: suspects are a trunk at rest on a hill (each column follows the pose, §4 step 2) or landing across other trees
(each column lifted on its own over what holds its cells, step 3). Parked for the owner: where it was (a world and
place, or how it came down). Found and fixed (2026-11-16): with the gentler topple the same 2 x 2 trunk landing across a bush settled
with those columns two rows up. The body lies through leaves (passable) on the ground under them, but the leaf cells
counted as taken, so each column under them stepped up over them (settling step 3). A log now crushes the leaves where
it settles (the server's `taken`); a player there still takes the cell.

### 190. Damaged slopes and logs show the void behind them

Owner, 2026-11-16: "looks like regular slabs properly show the under blocks when damaged, but slopes and irregular
shapes like logs don't, showing the void, or just straight through the blocks." #187's fix covered the full and
slab shapes only. Owner should see: a damaged slope or log shows the blocks behind and under its bitten-out parts,
as a slab does.

### 189. Grass shadows flicker while walking through tall grass

Owner, 2026-11-16: "I also found a bug where there's some grass shadow flickering I think, very distracting, happens
as you walk through tall grass sections. I couldn't screenshot it, I had to capture frames from a video recording."
(Frames: long thin dark streaks across the meadow in one frame, gone in the next.) Cause (found): since 0.70's far
grass cards (#996), a plant past 16 m is one quad turned to face the eye, and the shadow passes ran the same vertex
stage, so the shadow came from the camera-turned card: as the player moves the cards turn and their shadows sweep,
and a card edge-on to the sun casts a long thin streak. Fix: the shadow passes keep the plants as meshed (no turn,
no dropped quads), so a plant's shadow doesn't depend on the camera. Owner should see: no flickering or streaking
shadows walking through tall grass.

### 188. Chopping round a log heals the far side

Owner, 2026-11-15: "For damaged blocks, at least trees sometimes circling the tree block and destroying all the way
around seems to repair the other side visually or something?" Cause (found): a damaged cell keeps only its newest
`MAX_HIT_MARKS` (4) hit marks (`dwell_protocol::damage::Damage::hit`), and its carved shape is drawn from the marks
it holds, so hits on a new side push the oldest side's marks out and that side fills back in. Owner should see:
every bite taken out of a block stays until it breaks (or heals by the healing rules), from whichever side.
Fix (2026-11-15): a client keeps every mark it sees of a cell's damage (`DamageView::seen_after`, up to 48; the
wire and saves unchanged), its mesh workers get them all, and the mask is built bite by bite (after mark b of m, b/m
of the volume, the cheapest sub-cells by the marks so far, what an earlier bite removed kept). Red → green:
`chopping_round_a_block_never_fills_a_bite_back_in`. Built; open until the owner's look.

### 187. A block's mined-away chunks show sky, not the blocks behind and under it

Owner, 2026-11-15, with a phone screenshot (stone, the stone pickaxe, mid-break): "fix this rendering bug, where
chunks mined away in the 3D Block damage bit mask properly render the blocks under/behind it". Through the carved
chunks of a damaged block the neighbouring stone isn't drawn: the gap shows the sky's blue. Suspect: the neighbours'
faces against the damaged cell are culled as hidden by a full block (the mesher's face culling sees the damaged cell
as a whole cube), so once its chunks are carved away nothing covers the hole. Owner should see: through a block's
carved chunks, the blocks behind and under it, solid.

### 186. Bare trunks ("sticks") with no crown at middle distance

Owner, 2026-11-15, on the bench's mixed-forest shot: "I do see a bug in that screenshot but it's probably not new,
there's some \"sticks\" trees without leaves. Likely the billboard not rendering." And: "Also, why do we have
\"sticks\" shouldn't we have billboards of the logs too?" Not new: the same trunks show in 0.70.21's shot of the
spot (bench `high-mixed`, `test:starter` seed 0, `starter:mixed-forest`), up the hill ~30–80 m away, with leafy trees
between them. Suspect: the far trees' hand-over: past it a chunk draws its plants without its trees' leaves
(`impostors::cutout_draw`), and the tree's impostor should draw the crown; where it doesn't (a tree the impostors
don't hold, or the chunk's distance and the tree's disagreeing about the hand-over) only the trunk is left. Owner should
see: no bare trunks; a far tree is one billboard, trunk and crown together.
Cause and fix (2026-11-15): the neighbours' faces against a damaged cube were culled as hidden; they now draw
(`mesh_cells`: beside a struck cell, or a damaged cell in the chunk's border, which mesh jobs now carry, and damage
on a chunk's edge re-meshes the neighbour). Red → green: `a_blocks_face_toward_a_damaged_block_draws` (both faces,
inside a chunk and across its border). Built; open until the owner's look.

Cause (found 2026-11-15): the bare trunks were the `pine_groves` placement's hand-built pines (`dwell:pine_tree`,
`dwell:tall_pine_tree`). The far tree lists held species trees only, so those pines had no impostor, yet every leaf
was marked a tree's (`TREE_LEAF_FADE`) and dropped past the hand-over. Fix: the hand-built trees are baked as
impostors too (a layer each after the species', `impostor::structure_trees`) and listed as far trees and leaf
owners; and only a listed tree's leaves are marked to hand over (`Cells::tree_owned`), so a placed leaf stays drawn.
Red → green: `far_trees_hand_built.rs` (no far tree for `dwell:pine_tree` before) and the mesher's
`only_a_listed_trees_leaves_hand_over_to_its_impostor`. Built; open until the owner's look. Trunks folded into the
billboard (skipping the near trunk's geometry past the hand-over) is the follow-up.

### 185. No chunks come off a chopped log; tools held with their heads off to the right; chopped trees don't fall over

Owner, 2026-11-15, after the axe clip of #980: "I don't see any chunks disappearing from the log from mesh deformation
in that axe chopping video. Also all the tools are rotated so their heads face off to the right, they should face in to
the left and more upright. Animations can be adjusted accordingly to ensure the hit aligns with the pointer." And:
"Trees should get the force applied to them like it used to be so they fall again, towards the side with the least
structure", corrected: "my description only had to do with the contents of the block you're breaking on break, than
the surrounding terrain, essentially following the realistic falling toward the broken side of the tree."

- **Cause (chunks):** the carved damage look was a height field per cube face (BLOCK_DAMAGE.md §6.2), which an
  octagonal log is not, so #980 drew logs with cracks only.
- **Fixed (chunks):** damage is a 3D bit mask over the cell for any shape (BLOCK_DAMAGE.md §15). Test:
  `dwell-mesh` `a_damaged_octagon_log_loses_volume_by_stage` (both faces; red with the log drawn whole, as main did).
- **Fixed (felling):** a tree falls toward the side its bottom log's hits took out (BLOCK_DAMAGE.md §16). Test:
  `dwell-sim` `chopping` `a_tree_falls_toward_the_side_its_bottom_log_was_cut_from` (both faces; red on the old rule).
- **Cause (grip):** each tool's turn about its handle (`shared/models/props.json` `hold.roll`/`yaw`) left the stone axe's
  and stone pickaxe's heads standing out on the right of the handle, and the `tool` hold pose leaned the handle 17.6°.
- **Fixed (grip):** the stone axe and pickaxe and the metal axe `roll` 120 (the head out on the left of the handle, in
  toward the crosshair; the metal pickaxe and the shovels already were), and the `tool` hold pose
  (`shared/characters/characters.json`) stands the handle at 10° from upright; the break clips' strike keys
  (`fp_break_*` at 0.14 and 0.26 s) turn the hand back by the same 12°, so each head still meets the crosshair at its
  contact (`every_tools_head_meets_the_crosshair_at_its_contact`, both faces). Test: `dwell-client` `clip_probe`
  `every_tools_head_faces_in_to_the_left_and_stands_upright_at_rest` (red on main: the stone axe's head side +0.108,
  the lean 17.6°).

**Owner should see:** chunks coming off a log with each axe hit; each tool held with its head leaning in toward the
crosshair, more upright, and striking at it; a tree whose bottom log you chop from one side falls toward that side.

### 184. The axe still behaves unlike the pickaxe and the shovel (a gap in #954)

Owner, 2026-11-15: "Did you change the axe (or fix deploys for changes to it) since 10:40? It does not have the same
behavior as the other tools." (Claude: nothing changed it since #954.) "If you didn't change it." → "That's how it
was, it was different from the other tools". The 2026-11-14 request ("Let's simplify the axe to be like the shovel and
pick, without the multiple modes") was half done in #954: one mode, but the axe still swung as a chopping tool (its own
swing and camera, an arc that cleared leaves, a stamina cost, the server's `chop_hit`) and drew its hits as the
chopping system's V bites. Asked what a broken trunk's tree should do: "Tree still falls (Recommended)".

**Owner should see:** in adventure with the stone axe, each click on a log swings like the pickaxe (the hit lands as
the head reaches the crosshair), cracks spread over the log and wood chips fly, no V bites or notch; on the 10th hit
the whole log breaks and drops wood; breaking a tree's bottom log, the tree above topples as a body with its crack.

**Fixed:** the axes are break tools only (`shared/tools/tools.json`; docs/BLOCK_DAMAGE.md §14): hits are block edits
taking the log's damage, a damaged log keeps its octagon with cracks, the server cuts no wood and ignores an older
save's cuts. Tests: `dwell-sim` `chopping` (6 tests, both faces where it matters), `dwell-client` `game_local`
`the_axe_hits_a_log_as_the_pickaxe_hits_stone`, `dwell-mesh`
`a_damaged_log_keeps_its_whole_octagon_and_cracks_by_its_damage` (red on the old build → green).

### 182. A held break at nothing loops its knock (phones in Break mode, the held mouse too)

Owner, 2026-11-15: "there seems to be a looping sound when you have "break" on for mobile and you tap and hold the
right side of the screen. It should definitely not play more than once when hitting nothing." A still touch on the
look side in Break mode is a held Break (WORK_QUEUE item 17); with nothing aimed at, each repeat
(`Game::repeat_held_use`) found no target, pushed the refusal knock (`deny`) and returned false, so the hold's clock
never moved on and the repeat was due again the next frame: a knock every frame (122 in 2 s). The held mouse button
did the same on desktop.

**Owner should see:** on a phone in Break mode, holding the right side of the screen at the sky knocks once; held on a
block, each hit sounds as before; a held left click into the air on desktop knocks once too.

**Fixed:** `HeldUse::miss_sounds` (`crates/dwell-client/src/held_use.rs`): a click's miss knocks, a hold's only on its
first swing; a new hold knocks once again. Tests: `game_local` `break_held_at_the_sky_knocks_once_per_hold` (touch
and mouse holders; red: 122 knocks, green: 1), `held_use` `a_hold_at_nothing_sounds_its_miss_once`.

### 181. Stone tools can't be crafted from the rocks dirt and grass give

Owner, 2026-11-15 (screenshot: a backpack with 33 grass fibre, 17 sticks and 13 Rocks; Combine offered only Thatch
and the Wooden shovel): "Why can't I craft stone tools? I have grass fiber, sticks, and rock shards". Dirt and grass
dropped `dwell:rock` (chance 0.5) and the ground's loose rocks were `dwell:rock`, an item apart from
`dwell:rock_shard`, which the stone tool recipes take and only stone gave. The owner's decision: "One item: rock =
shard".

**Owner should see:** breaking dirt or grass, and picking up a rock from the ground, gives Rock shards; with 2 sticks,
2 rock shards and 2 grass fibre the backpack's Combine offers the stone axe, the stone pickaxe and the stone shovel;
the Rocks already in a backpack (or lying loose in a saved world) show as Rock shards.

**Fixed:** one item. Dirt's and grass's random drop and the ground rock's item are `dwell:rock_shard`
(`shared/blocks/dwell.json`, `shared/ground/ground.json`; the ground rock now lies as a shard, its item's one look);
`dwell:rock` is gone as an item and kept as an alias (`shared/inventory/inventory.json` `aliases`, generated into
`dwell_protocol::inventory::ITEM_ALIASES`), so a saved or sent stack of it reads 1:1 as rock shards
(`canonical_item`, in `Inventory::read` and the saved loose items). Tests: `dwell-protocol` inventory
`rocks_from_dirt_make_the_stone_tools` (red: no stone tool offered), `an_old_rock_reads_back_as_a_rock_shard` (red),
the data test's dirt and grass drops (red: `dwell:rock`); `dwell-sim` `a_saved_old_rock_loads_as_a_rock_shard`, the
ground rock pick-up tests in `tests/items.rs` (a rock shard collected); `shared/inventory/gen.test.mjs` the alias.

### 179. Grass fibre (and the gems) drawn as a block when dropped

Owner, 2026-11-14 (WORK_QUEUE item 58): "Plant fiber looks like a block for the drop." A loose grass fibre was a
`cluster` look (the seeds' heap of tiny lumps) under a green-tinted sand tile, which reads as a little block; the
gems had no `look` at all, so a loose gem fell back to the stand-in stone block tinted its colour.

**Owner should see:** dropped grass fibre lying as a little fan of green-straw blades, a gem as a small crystal;
no loose item drawn as a cube.

**Fixed:** a `strands` look shape (five thin blades splayed flat from a tied end, `dwell-mesh` `ground_mesh`) for
the fibre; the gems a `shard` each; the generator fails an item without a `look` (`shared/inventory/gen.mjs`), so
nothing can fall back to the block again. Tests: `shared/inventory/gen.test.mjs` "every item that is not a block
has its own look" (red: the gems had none, the fibre a cluster) and `ground_mesh`
`the_grass_fibre_draws_strands_not_a_block` (red: a cluster).

### 178. What rested on a destroyed block vanished or floated

Owner, 2026-11-14 (WORK_QUEUE item 58): "When you destroy a block with grass, rock, sticks on it, those should drop
too." and "Essentially a general rule of blocks or items sitting on a block should be dropped when that block is
destroyed." A plain break already dropped the blocks standing on it and knocked the ground items loose, but the
other ways a block goes did not: a region's clearing removed the tall grass, torches and saplings on what it
cleared without their drops, and a region, a blast, a fall into a piece and a felling never knocked the ground
rocks and sticks on the cells they took (gone, or drawn floating where a client had them). A block registered at
run time (a mod's) was never counted as attached at all (`dwell_world::edit::attached` read only the build's
table), nor named for `placeOn`.

**Owner should see:** digging, blasting or clearing the block under tall grass, a torch, a sapling or a ground rock
or stick drops their items onto the ground (adventure); nothing floats or vanishes; a stack of them drops cell by
cell.

**Fixed:** one rule, in the one place every change of the world goes through (`Server::broadcast_changes`): the
attached blocks the tick's writes removed with what held them (block data `needsSupport`, `placeOn`; recorded by
`TickChanges::set_and_unsupport`) drop their drops, and a ground item over a cell that is no longer solid is
knocked loose; the separate calls in the break, blast, collapse and chopping paths are gone. `attached` and
`supported_on` read a run-time block's own data. Blocks that stand on their own keep the support and falling
rules. Tests (`dwell-sim` `tests/items.rs`, both faces): `a_regions_clearing_drops_what_stood_on_it` and
`a_blast_under_a_ground_rock_knocks_it_loose` (red: no fibre, no rock), `a_data_only_block_and_a_column_of_it_drop_when_their_ground_goes`
(the fixture `test:moss`, three stacked: red by region, none dropped), `the_blocks_standing_on_a_broken_block_drop_with_it`.

### 174. On a phone nothing in the inventory answers after opening the bag

Owner, 2026-11-14: "A bug too for mobile, I can't seem to access inventory, after opening bag, nothing is
intractable." On a touch device the Bag button opens the inventory, but no slot, item or button in it responds to a tap.

**Owner should see:** on a phone, the bag opens the inventory and every slot, item and button in it answers a tap;
the bag closes it again and the stick, look and buttons work as before.

**Cause:** the touch controls' layer (`#touch-controls`) covers the whole screen (`inset: 0`). While the inventory is
open its stick and look zones are hidden, but the layer itself was raised over the inventory (`z-index` above
`--z-widgets`, so the bag button stays on top to close it) and still took every tap: the inventory under it never got
one. Since the bag button came in (0.52.23). Second, found by the same test: closing the inventory asked for the
pointer lock (`Panels.lock`, as on a desktop), and where a touch browser grants it (an iPad with a trackpad, Chrome's
touch emulation) the fingers went to the locked canvas, not the touch controls: no look or stick after closing.

**Fixed:** with the inventory open the layer lets taps through (`pointer-events: none`) but for the bag button
(`style.css`); and while the touch controls are on screen playing takes no pointer lock (`PanelViews.lockable`).
Tests: `e2e/touch.spec.ts` "on a phone the bag opens an inventory that answers taps, and closes to working controls"
(a finger tap at a slot's centre on an iPhone 13 page; red: the slot never selected, the layer took it; with the layer
fixed, red: no look after closing, the canvas held the lock) and `panels.test.ts` "closing a panel takes no pointer
lock" (red: a lock request).

### 173. The dynamite blast looks low framerate: the flung pieces stand still between snapshots

Owner, 2026-11-14, on the cinematic clips (WORK_QUEUE item 41): "And the dynamite one still looks low framerate,
probably a physics framerate issue not view?" Measured on the cinematic clip (frame differences): from the blast on,
one captured frame in three changed only by the camera's drift and the smoke while the pieces held still; the real-time
take stuttered irregularly the same way. Not the physics (the server steps every piece every tick) and not the view.

**Owner should see:** the flung pieces moving on every frame, smooth through the air, in the cinematic clip and in
play.

**Cause:** two, both the client's drawing of the pieces (`pieces.rs`). (1) The pieces are drawn on the server's clock,
estimated as the least delay seen, drifting up only 0.05 ms a snapshot (1 ms a second). A local world's server drops
time when its worker is busy past the catch-up cap (`LocalCore::advance`: loading, the blast itself), so from then on
the client drew every piece hundreds of ms past its newest pose, held at the 250 ms extrapolation cap, moving only
when a snapshot came: with a take's 2 ticks a frame and a snapshot every 3 ticks, one frame in three none came. (2) A
snapshot's datagram carries ~28 piece poses (docs/FELLING.md §3.1), so of a blast's ~200 pieces each was seen every
third of a second or so and stood still past its extrapolation between them.

**Fixed:** (1) the estimate is the least delay within the last second (`WINDOW_MS`), so it follows a server that
dropped time within a second (snapped past 250 ms, slewed under it); (2) the page hosting the world (a loopback
session, no datagram size to keep under) gets up to 255 pieces a snapshot (`LOOPBACK_PIECES`, the encoding's most).
Guests over the network keep the datagram's budget. Tests (natively, frames of 2 server ticks as a take's):
`game_local` `a_blasts_flung_pieces_move_every_frame_at_30_fps` (red: 5–20 pieces in the air drawn still most
frames) and `after_the_server_dropped_time_a_blasts_pieces_still_move_every_frame` (red: 100–160 of ~200 still every
frame, peaking every third). Remote players share the estimator since #198.

### 172. Trees disappear when the camera gets close

Owner, 2026-11-14, on the cinematic clips (WORK_QUEUE item 41): "Trees were disappearing when getting close." In the
forest fly-over (both the cinematic and the real-time take) trees faded out as the camera neared them and nothing
replaced them.

**Owner should see:** flying close over a forest, every tree stays drawn: its far look until its real one is ready,
then a short fade to it, never a tree fading to nothing.

**Cause:** the impostor ↔ real-leaves hand-over (#154, `render/tree_fade.rs`) switched a tree to its real leaves by its
distance alone. Where the tree's chunk mesh wasn't drawn (a theater camera farther than `theaterViewpointMaxM` from
the body, as in the clip, 20 km away; a chunk not streamed or meshed yet in a fast flight), the ground there was the
LOD's, which holds no trees while the impostors draw, so the impostor faded out over nothing. Not the held clock.

**Fixed:** a tree switches to its real leaves only once the chunk under its trunk (`ground_chunk`) is held by the
renderer and drawn (the LOD's `chunk_fade`), and stays (or goes back to) its impostor otherwise, each switch the same
timed fade. Tests (both faces): `tree_fade` `a_near_tree_stays_its_impostor_until_its_mesh_is_drawn` (red before:
the share was the real tree's with no mesh) and `a_trees_ground_chunk_holds_the_cell_under_its_foot`.

### 171. Torches without their tops or bottoms: a flame with no stick, a stick with no flame

Owner, 2026-11-14: "A bug: the torches sometimes are placed by me or the generator without their tops or bottoms, it
should be impossible to have one without the other". Screenshot: at a (bigger, 16 m) shrine, a row of flames on the
dais with no sticks under them.

**Owner should see:** every torch, at shrines and wherever placed, has both its stick and its flame; you can never
end up with a floating flame or a headless stick.

Fixed on `claude/torch-pairs-thl8l9` by one rule over the block data's multi-cell blocks (`extends` / `partOf`), not torch
code (`crates/dwell-world/src/parts.rs`): structures' data must hold a part above its block (`shared/structures`
gen fails a lone half, `format.mjs` `checkWhole`); the generator stamps a multi-cell block's cells together or
neither (`Placed::cells_whole`, in `stamp_monuments` and `stamp_trees`); a fill, paste or structure edit drops a
lone half it would put and clears the other half of one it cuts (`parts::keep_whole` in `check_region_edit`, so
the client predicts it); every server tick's changes, whatever made them (a break, a blast, water, lava, a falling
piece, growth, grazing), clear the other cell of a torch they took one cell of (`parts::lone_parts` in
`broadcast_changes`); and a lone half in a chunk read from a world file is **removed** when it loads
(`parts::repair_chunk`; removed rather than completed: completing would write a cell nobody put, and breaking either
half already removes both). Placing by hand was already refused when the flame's cell is taken
(`check_block_edit`). Tests on both faces: `crates/dwell-world/tests/parts.rs`, the shrines' `every_shrine_torch_is_generated_whole`,
`shared/structures/gen.test.mjs`.

Not reproduced: on seeds 0, 1, 7 and 42, on both faces, every shrine's torches generate whole on the unfixed code
too (the new shrine test passes there), so the screenshot's lone flames came from something after generation, most
likely a write that took the stick's cell without the flame's (the server now clears the flame with it), or a world
saved earlier with them (cleared when its chunks load). A partner in a chunk that is not loaded when the lone half
loads is left until an edit beside it. The owner's look at a shrine confirms it.

### 170. The record tool's settle wait never sees the view idle while builders edit nearby

Found recording the builders (2026-11-14): `take.mjs`'s `viewIdle` (the bench's rule) waited its full 30–45 s and
reported "NOT settled": each builder piece is an edit, and the LOD regenerates and re-asks for the sections it
touches every second or two (`lod.generating` 8, `asking` 5 for a moment). Fixed in the tool: a view whose in-view
work is done (`viewLoaded`: nothing `waitingInView`, the chunks meshed) for 3 s counts as settled too (tested in
`take.test.mjs`). The LOD rebuilding a section per builder edit may be worth a look for cost (not measured).

### 165. The first-person vertical block leans the blade back toward the eye

Found fixing #87 (2026-11-13), not reported: `clip_probe guard_vertical --item dwell:sword` draws the arms view's
`fp_guard_vertical` (the sheet's top, side and front panels, `docs/clip_probe/guard_vertical_after.svg`) with the grip
0.75 m ahead of the eye and the tip at 0.29 m, above the screen's top: the blade leans back over the view, where
the third-person pose (fixed in #87) stands it upright. Not judged on a GPU yet; it may read fine from first
person (the blade off screen above), so the owner's call. Fix if wanted: fit `fp_guard_vertical` with `clip_probe
--fit` (no `--body`) to an upright blade ahead of the view. Open.

### 159. The moon's (and sun's) distant terrain jumps from full detail to a blurry mesh, in other colours

Owner, 2026-11-13: "The moon looks really bad. The LODs look like it's either high detail or super duper low detail,
unlike home world. The LOD colors don't match either." Cause: since #143/#145 a grid's distance is `grid_lod.rs`'s
rings of its far source's heights (coarse quads, recentred) right past the full-detail chunks: two levels, no graded
steps or fades between, and the rings' colour is the far source's albedo (`FarSource::far_albedo`, the blocks'
`color`), not the block looks the chunks are drawn with. Fix (WORK_QUEUE item 27, branch `claude/grid-lod`): a
`LodSystem` per grid with sections from the grid's generator, meshed and coloured as home's. **Owner should see:**
on the moon (and sun), distant terrain steps down in detail gradually like at home, with matching colours from near
to far, no jump from full detail to a blurry low-detail mesh. **Fixed natively (2026-11-14), the browser look
outstanding:** the rings are gone; the moon's and the sun's distance is home's LOD over their discs, graded levels
with fades, tops in the chunks' block looks (the rings wrote the far albedo's sRGB into the linear colour stream:
0% of tops matched, 100% now). Tests: `dwell-client/tests/grid_lod.rs`, `dwell-worldgen/tests/grid_lod.rs`, the
`game_local` moon trip. Also found: home's 16 km rim view spans the moon, so it drew both faces from anywhere
(`LodSystem::set_rim_view`, scaled per grid).

### 135. Flat ground on a plateau can show a sandstone wall's face (red sandstone) instead of a tread

Found 2026-11-13 while fixing #134 (Realistic, seed 42 face A, e.g. (−6000, −3500) and (−4250, 0)): a few wide, flat
patches are the rock band (`Band::Rock`, the rock's `face`, red sandstone) though nothing there is a wall. Suspect: the
rock shaping (`geology.rs` `Profile::map`) labels a column by the piece its natural height falls in; where the natural
ground is a plateau whose height lies inside a bedded rock's narrow wall piece, every column maps to the same output
height, so the plateau is flat yet each column is `Part::Wall`. A fix would label a flat wall column (the shaped slope
under the tread's) a tread. Rare (2 of ~1,000 sampled red floors on seeds 1, 7, 42); not fixed.

### 132. A fresh Realistic world never loads without a start point (not reproduced; a spawn cost fixed)

Brief, 2026-11-13: "a fresh Realistic world never loads without a start point. On 0.59 (a022b0d0),
`?worldgen=test:realistic&seed=42&fresh=1` with no `at` showed only sky for over 105 s and `__dwell.state()` stayed
null; with an `at` it loads in seconds." Suspects named: the spawn search with 0.58's "every spawn at a shrine" rule
(#873), or the spawn search itself on Realistic.

**Not reproduced (2026-11-13, a022b0d).** Natively (`cargo run --release -p dwell-worldgen --example spawn_cost
<seed> test:realistic`): seeds 1, 7, 42 resolve the spawn search in 2–57 ms and the spawn's shrine in 118–185 ms a
face; a local-style server join (single-threaded, jobs remote, the Realistic sky) spawns on its first tick; the native
client with its local server (`game_local.rs`' rig) reaches `terrainReady` in ~2 s on seed 42. In Chromium (the cloud's
SwiftShader under Xvfb, the release WASM build): the exact link, the bench's form (`?local=1&seed=42&worldgen=…&fresh=1`),
and fresh links after an `at` link in one profile all joined in 4.6–7.6 s ("Finding a place to stand" 1.3–1.6 s on the
loading screen) and reached `terrainReady` in 27–33 s. `state()` null means the page never got its Welcome, so the
owner's stall was before the join: the map build (`Shaping the world map`), the local worker's start or its spawn.
**Next, on the owner's Mac:** with the loading screen on, which stage it sits on and the console (a worker's error).

**Fixed along the way (0.59.x):** the spawn's shrine on Realistic cost 134 ms of its 143 ms a face natively in its
cache key (`TerrainGenerator::spawn_key` hashed the `Debug` text of the whole biome set, its whole-map biome field and
drainage grids included; several times that in WASM, again in every generator that resolves the spawn's shrine). The
key now names the set's config (`BiomeSet::config_text`, the grids derived from the map and it): 1 ms, the spawn's
shrine 5–10 ms. Test: `dwell-worldgen` `tests/realistic_spawn.rs` (`the_spawn_keys_cost_is_small_on_realistic`, red at
136 ms before the fix; `the_realistic_spawn_resolves_in_budget_at_a_shrine`, seeds 1, 7, 42 on both faces within 2 s
at the nearest shrine: passed before and after, the hang being unreproduced).

### 131. After a face B return from the moon the held stone block looked pink (not reproduced natively)

Second browser moon flight (0.58.8 on facaaaf1, seed 7, M1), brief 2026-11-13: "After a face B return the held stone
block looked pink (first-person held item's colour/lighting after the crossing — likely the face/grid frame or a light
uniform not restored)." Read through natively (2026-11-13), not reproduced: nothing in `render/` or the arms' inputs
is set at a grid crossing and left in place. The held block's tiles and colour (`characters.rs` `block_uniforms`), its
flood light (`game.rs` `eased_light(ARMS_LIGHT, …)`), the frame block (eye, face sign, the day from `day_on_grid`) and
the arms' placement are all rebuilt every frame. Suspects, most likely first: (1) `block_uniforms`' fallback colour is
magenta (`[1, 0, 1]`, untextured) when `dwell_blocks::try_info` doesn't know the held state, and a lit, dimmed magenta
reads pink: the held id is the hotbar's raw `selected_material()`, never mapped through the session's registry;
(2) the eye adaptation `adapted_a` (`render/mod.rs`) eases back from face B's look over a few seconds after the
return; (3) the eased arms light is not reset at `follow_grid` and starts from the moon's last sample while home's
chunks are missing (open sky). If the pink lasts, check (1) in the browser (`__dwell` the held state id against the
client's table); if it fades in seconds, (2) or (3). Needs a browser repro (local, GPU) before a red test.

### 128. A cliff-edge ramp can't be aimed at from above at some angles

Brief, 2026-11-13 (screenshot pass on 0.58, after #856): "Aiming at a cliff-edge ramp: from 2 m back, pitches −35° to
−45° target nothing — the ray passes over the wedge into the drop. The pick ray must hit the wedge's sloped face (its
real shape), so the ramp is targetable from every angle its face is visible." **Not reproduced natively (2026-11-13):**
`dwell-world` `tests/ramp_targeting.rs` (both faces) builds a cliff with a red sandstone ramp on its edge (the steep
pair and the ½ m ramp; shaped into the edge, and placed on it uphill and downhill; every facing) and sweeps the pick
ray from 1, 2 and 3 m back, 0–30° off the edge, pitches −15° to −70°, against an oracle marching each ray through the
cells' solids in 0.25 mm steps: `raycast_block` meets the ramp's cell at the oracle's distance (within 2 mm) on every
ray, and the server's `check_block_edit` takes the break (its sight lines reach it). The mesher draws ramps from the
same shape (`faces_of`), and the generated terrain near the default spawn has no ramp over a real drop. So the miss
is not in the pick ray as tested; suspects left are the client's side (its store's state for the cell, the eye it aims
from, or the outline not drawn), which needs the screenshot's world, position and look (or a bench trace) to chase.
The test stays as a guard (it passes on main: not a red → green).

### 127. In creative a stone pickaxe only damaged a red sandstone steep ramp

Brief, 2026-11-13 (screenshot pass on 0.58): "the New world form says Creative breaks 'any block … in one hit', but in a
Creative world 4 stone-pickaxe hits only damaged a red_sandstone steep ramp (slopes take damage like Adventure)."
Not slope-specific: by the owner's 2026-11-11 rule (BLOCK_DAMAGE.md §7) a held tool keeps its hits in creative (a stone
pickaxe takes 5 on stone cubes too, pinned by `hits_to_break_come_from_the_tool_held_in_both_modes`). Whether creative
tools should also break in one hit is the owner's to decide (asked 2026-11-13); until then the rule stays and only the
form's wording is checked against it.

### 100. Volumetric clouds look like "crazy triangles"

Owner, 2026-11-12: "the clouds look ridiculous at least the volumetric ones. Look like crazy triangles. Find a
white paper on clouds." Since the shape model (#775) and the view-opacity change (#790). Suspects: the noise baked
at 64³ (base) / 32³ (detail) sampled with too large a world scale, so tiling and the noise's lattice show as
straight-edged facets; the coverage remap cutting value noise into hard polygons (a remap without enough softness
at the new, higher view extinction 0.03 /m, which turns soft gradients into hard silhouettes); the weather map's
cells (from the deck's noise) visible as shapes; nearest-texel sampling of the 3D textures instead of trilinear.
Reference: Schneider, "The Real-time Volumetric Cloudscapes of Horizon Zero Dawn" (SIGGRAPH 2015) and "Nubis
Cubed" (2023).
Owner, more precisely: "The more recent volumetric shape change for the clouds make them look like 3 sided
pyramids." A cut that rises with height through a field with linear (or triangular-lattice / simplex) interpolation
makes cones whose sides are the interpolation's facets: the cloud-type tower ("cloud cores tower above their edges",
weather `type` from the deck's noise) with a height cut on a linearly interpolated coverage gives a pyramid per cell;
3 sides suggests a triangular lattice (simplex-style) or the weather texture sampled as triangles. Fix: smooth
(cubic/Hermite) interpolation or Perlin-Worley for coverage/type, a rounded height profile (the papers' gradient
times a remap, not a linear cut), erosion to break the silhouette.
**Fixed in code (2026-11-12, branch `claude/cloud-pyramids`, CLOUDS.md §9.9), the in-game look left for a local
check:** the cause was each cloud being a heightfield of the deck's 2D noise (`docs/reference/cloud-papers.md`):
the type tied to each core (`typeFromCoverage` 0.9), the cover a hard 2D cut so the 3D noise carved nothing,
the view extinction 0.03 a hard shell. Now the type and the cover are regional fields (16 km, 8 km), the 3D
Perlin–Worley cuts the single clouds (Nubis's `saturate(remap(base, 1 − profile × cover, 1))`, base tile 2 km),
the profile fades from just over the base (flat bases, domed tops), erosion 0.25, view extinction 0.015. Test
`clouds::pyramid_tests::the_cloud_tops_are_rounded_not_pyramids` (both faces): the CPU twin's median cloud-top
slope over fixture patches was 4.1 and 2.6 m per m on main (red), now 0.7–1.0; tallest 2.3–2.5 km → 0.5–1.8 km;
footprints 300–1500 m; seamless tiling; a cloud behind 400 m of cloud 9 % visible. Not done: adaptive steps.

### 97. Light shafts draw a pixelated dither pattern

Owner, 2026-11-12 (screenshot: low sun behind clouds, a tree in front): "Volumetric lighting also has some weird
dithering where the light shafts look pixelated. Not sure if this is a bug, a blending problem, or something else."
A fine diagonal crosshatch covers the trees, ground and sky around the sun, strongest in the shafts behind the tree.
Suspects: the light-shaft pass marches at reduced resolution with a per-pixel dither (interleaved gradient or a
Bayer pattern) and is composited without a blur, temporal accumulation or a depth-aware upsample, so the dither
pattern itself shows; or its accumulation's history is rejected every frame. Fix like #90's clouds: blue-noise
jitter, temporal accumulation with a clamped history, a depth-aware (bilateral) blur/upsample.
Owner, 2026-11-12 (later): "Oh that dithering is definitely cloud related." So the volumetric clouds' composite over
the scene is the first suspect (the pattern covers trees and ground in front of the clouds), the shafts second.
**Fixed in code (2026-11-12, branch `claude/shaft-dither`), the in-game look left for a local check:**
- **Clouds (the cause the owner saw):** the composite's depth-aware upsample (`upsampled_clouds`) normalised its weights,
  so where none of a pixel's four ½- or ¼-resolution texels matched its scene, the fallback's tiny weights became the
  whole cloud of their marches. Among leaves every texel holds a gap of sky, so its march runs past the leaves to the
  sky's reach and none matches a leaf pixel: the cloud *behind* the tree drew *over* it, in the texel grid's and the
  gaps' pattern, jittered frame to frame. Now a fallback texel whose first cloud is past the pixel's scene lends its
  weight with no cloud (`dwell_cloud_upsample_split`, twin `upsample_cover`; CLOUDS.md §9.6).
  Test `a_canopy_with_sky_in_every_texel_draws_no_cloud_from_behind_it` (dwell-look `clouds`): failed on main ("a leaf
  pixel drew 1 of the cloud behind it"), passes now.
- **Shafts:** their per-texel jitter was a static interleaved gradient (a diagonal pattern) composited with one
  bilinear tap. Now a 3 × 3 tile of the step's nine strata (`shaft_jitter`, `SHAFT_TILE`) and a 3 × 3 box of bilinear
  taps in the composite (`shaft_blur`, `SHAFT_BLUR`): nine times the steps where the scene is smooth, no history (the
  shafts are a screen-space blur toward the light, the same in front of a silhouette as beside it, so no depth test).
  Cost: 8 more bilinear taps a pixel in the composite, only while shafts draw; the pass is unchanged. Test
  `the_composited_shafts_behind_a_tree_show_no_dither_pattern` (dwell-look `shafts`): the dither seen (the composite
  less the same composite of the converged glow) behind a fixture tree failed at the raw pass's on main and is now
  under a quarter of it; dwell-client pins the shader to the twins.
Move to Fixed once the owner's look at a low sun behind clouds and a tree confirms it.

### 91. A 10× world sits for minutes on "Shaping the world map… 0/2" with no sign of progress (fixed natively after 0.54.143; the owner's browser check outstanding)

Owner, 2026-11-12 (M4 Max MacBook Pro): "I tried to start a 10x world … And it's up to 3 minutes so far on 'Shaping the
world map...' 0/2. Doesn't indicate well what it's doing." At 10× the world map runs at a 1 km cell (about 1 M cells
a face, today's count), so it should take seconds, not minutes; something scales with the radius or the uplift's
×100 counts. And the stage reports only whole faces (0/2), so minutes pass with no visible progress. Expected: a
10× map in seconds (or a measured, honest estimate), and progress inside each face's build (its steps: base field,
tectonics, hydrology, erosion, rivers, biome field).
Owner, later: "Looks like it started the server 200+ seconds in and now it's at almost 1 minute looking for a place to
stand. And still 0/2 280+ seconds in on shaping the world map." So the map takes ~200 s, the spawn search ~1 minute
more, and the map stage's counter stays at 0/2 even after the server has started (it never advances or completes).
Then: "Loaded in 300s in, but I can only see the skies of both faces, no world." / "Can't move." The world finished
loading after ~300 s but no terrain drew (only the sky of both faces, as if the player is in the gap between them or
no chunks arrived) and the player can't move (no ground chunks, so the controller waits; or the spawn point is
invalid at 10×, e.g. outside the generated area or NaN). Likely related to #76 (memory at big sizes) or the spawn
search's result at 10×.
Then: "Oh I see, 'Could not connect to 10x...'" — the empty sky is the join failing (`client/src/main.ts`'s
"Could not connect to …" status), not missing terrain: the in-browser server either died (memory, #76) or didn't
answer within the client's connect timeouts (`transport.rs` CONNECT_TIMEOUT_MS 8 s, `peer.ts` 20 s) while still busy.

**Cause and fix (2026-11-12, measured natively, BIG_MAP.md §3.1).** Two steps of a face's map grew with the
radius, not the cell count: the uplift measured every land cell against every segment of every range (300 ranges at
10×: 17 s), and the channels' index listed each ~1 km river segment in thousands of 64 m squares (21 s and a **12.4 GB**
index). One 10× face took 43.7 s natively (1×: 1.9 s) and a native 10× server 114 s at a 12.4 GB peak. In the browser
that is past the 4 GB of WebAssembly memory: the map workers never finished (so the stage stayed at 0/2: no face's
event was lost, none arrived), the local server built its own maps inside its "Finding a place to stand" stage (the spawn search itself is
at most 1.2 s natively at every size) and its worker died, and the page said "Could not
connect" over an empty sky. The local world has no connect timeout (the loopback waits for the worker's `ready`), so
no timeout was to blame. Now: the spines are indexed by where they reach and the channels' square follows the cell
(both exact: the 1× goldens are unchanged); a 10× face is 3.1 s and a 10× server starts in 6.2 s at 484 MB.
`dwell-worldgen/tests/map_build_budget.rs` pins the op counts per cell at 1× and 10× on both faces (red on the old code:
21 322 segment tests a land cell at 10× against 208 at 1×). The map builder reports its steps (`progress.rs`, the labels
`loading.json` `mapSteps`) through the map worker to the stage ("Shaping the world map — rivers (5/6), face 1 of 2", the
bar moving inside each face; `ui/mapProgress.ts`, Vitest in `mapProgress.test.ts` and `worldMaps.test.ts`); a failed map
build ends the stage saying so; a dying local world worker says it ran out of memory (`workerFailure`,
`loopback.test.ts`) and closes the session with why, also once playing. `tests/world_size.rs`
`a_10x_world_s_spawn_stands_on_its_ground` (both faces) checks the 10× spawn is on the disc with its feet on solid
ground. Not checked here (no GPU in the cloud session): the 10× world in the browser, walking there, and its memory
(#76); the 10× channel index still holds ~16 M entries.

### 90. Volumetric clouds look badly dithered and pixelated where they overlap, mostly at cloud level

Owner, 2026-11-12: "The clouds also look really badly dithered when they overlap? I think mostly when you get to their
level? Looks very pixelated." Suspects: the volume pass runs at ½ or ¼ resolution with a per-frame jitter and temporal
accumulation; near or inside the layer the reprojection fails (the camera moves through the volume, depths change
fast), so the history is rejected and the raw jittered low-res result shows, then a plain upsample makes it blocky.
Fixes to weigh: blue-noise jitter, a depth-aware (bilateral) upsample, neighbourhood clamping instead of history
rejection, more steps or full resolution when the eye is in or near the layer.
**Fixed in code (2026-11-12, branch `claude/cloud-shapes`, CLOUDS.md §9.6), the look to check locally:** the jitter
is a baked blue-noise tile; a resolve pass clamps the history into the texel's 3 × 3 neighbourhood (matching scene
only) instead of dropping it as the eye moves; near or in the layer a tier takes its `nearSteps`/`nearDivisor`
(Medium ½ and 14 steps, High 24 steps); the composite keeps §8.9's depth-aware upsample. Tests (`dwell-look`
`shape_tests`): the resolve's variance under the jitter sequence with the eye moving is under a quarter of the raw
march's (the old pass showed the raw march there), stale history is clamped, a silhouette stays sharp, the near tier
comes from the data. Move to Fixed once the owner's look at cloud level confirms it.

### 89. Sub-60 fps flying at High on the owner's M1 MacBook Air (measured; partial)

Reported 2026-11-12 (owner): "Im seeing on this m1 Mac that im getting sub-60FPS when flying on High. Im wondering
if the new trees and volumetric clouds are at fault!" Target (WORK_QUEUE item 30): High at 60 fps on an M1 Air.

Measured on this M1 Air (`npm run bench -- --warm --unthrottled high-fly`, docs/DEV_TOOLS.md "Flying at High on the
M1"): flying at level 4 from the starter's mixed forest toward the tall cone, `gpu.frame` 8.8 ms mean over open
ground and **13.4–15.0 mean, p95 15.6–17.3 (18.5 in one run) over the forests**; the main thread is not the limit
(`frame.cpu` p95 ≤ 10.5 ms, no long tasks). **Not the volumetric clouds**: Medium → Low (the 2D deck) for the
same flight changed nothing (15.0 → 15.7 ms, within the spread); their steps are fixed per pixel, so altitude does
not grow them. **Not streaming**: 330–400 MiB of chunk meshes uploaded per 4 s over forest, but a 1 MiB desktop
upload budget (from 4) moved the frame ≤ 1.8 ms and lagged the uploads, so it was not adopted. **The trees are, as
standing still in #78**: over forest the near pass goes 3 → 6–8 ms (the cutout leaves and tall grass) and the sun
shadows ~2 ms more. Speed effects' motion pass costs ~0.5 ms; bloom and shafts nothing measurable.

Outstanding: no cut yet (45-minute box). The levers: a Tall grass setting (a mesher flag, #78's outstanding item),
the far trees as impostors (WORK_QUEUE item 31), and High's sun shadows over forest; a vsync run of `high-fly` for
the dropped-frame count and a faster flight (level 6+) for the streaming at speed.
### 85. A dev `look` with an object kicks the player: "refused the connection: Malformed message"

Found 2026-11-12 filming the sword duel. `__dwell.look({yaw: 0, pitch: -5})` (the signature is
`look(yaw, pitch)`, numbers) turns the look to NaN; the next sword swing sends its `Sweep` with a
NaN look, the server's decode refuses it (`r.check(look.iter().all(is_finite))`) and rejects the
whole session as malformed. Repro: a flat local world, `pick('dwell:sword')`, `look({yaw:0,pitch:-5})`,
`edit('break')`. Fix: the dev hook checks its numbers (as `teleport` now does, #84), and the client
never sends a non-finite look (clamp or drop at the sender). Open.

### 84. `?at=` at a far spot hung the page loading (part of #84; not reproduced)

Found 2026-11-12 reaching a wolf pack 5 km off. Natively a spawn link 5 km off (in the air, at the
ground, under it) loads in under 2 s (`game_local.rs` `a_spawn_link_five_km_off_loads`), and in the
browser a dev teleport of 400 m+ arrived and its terrain streamed. Not reproduced: needs the link
and seed that hung. The teleport half is fixed (Fixed, #84).

### 78. 26 fps at High on the owner's M1 MacBook Air ("I think cards are killing my m1 mac")

Reported 2026-11-12 (owner): "It seems like we're hiding some performance settings. I don't see 'tree' options in
our settings for graphics. I think cards are killing my m1 mac too." / "Running 26fps." / "GPU at 31ms". On the
cards: "I think the internal leaf cards may be sucking up a lot of unneeded power and I think the leaf cards on the
back sides of trees and farther out trees are rendering which is unnecessary." Target (WORK_QUEUE item 30): High at
60 fps on an M1 Air.

Measured on this M1 (8-core, 2560×1600 buffer, High = 50 % render scale, `npm run bench -- --warm --unthrottled
high-forest high-open`, `gpu.frame` mean ms, docs/DEV_TOOLS.md "High on the M1"): the starter's broadleaf spot
15.5–15.7 ms at High (55 fps unthrottled), open ground 9.2. The leaf cards cost **0.6 ms** there; the cutout meshes
as a whole (the leaves' cutout cubes, tall grass, flowers, ladders and the cards) **4.5–4.7 ms**, the full-detail
distance 256 → 128 m 2.4–2.7, sun shadows 1.4–1.7, water Medium → Low 0.8–0.9, bloom 0.4–0.6; shafts, torch
shadows and clouds ≤ 0.3. This Mac did not reproduce 31 ms at High (the owner's view was likely denser or
fuller-screen; not known).

Done (this change): leaf cards culled three ways — no cards on a face looking into a cavity inside the crown (a leaf
cell within `interiorCells` 4 straight out), the vertex shader drops a card whose plane the eye is more than
`backCullM` 0.5 m behind (the crown's far side) and every card past its fade's end (they were rasterised and
discarded per pixel), and the fade pulled in to 24–40 m (was 48–64) — card cost 0.62 → 0.29 ms; The starter's mixed forest (`high-mixed`, denser) read **17.05 ms** at High after the culls (cards 0.23, the cutout meshes 4.2), over budget, so **High's full detail went 256 → 192 m** (shared/settings/graphics-presets.json; 256 m and up are Ultra's): **13.88 ms** there (61 fps unthrottled). Leaf cards moved
to a Graphics → Trees group; an audit test (`client/src/ui/graphicsAudit.test.ts`) fails when a renderer tier
function has neither a Graphics setting nor a stated reason. Tests: `a_crowns_inner_cavity_draws_no_cards` (red
with `interiorCells` 0: 36 and 42 cards in the hollow on faces A and B), `a_leaf_cards_packed_normal_is_its_plane_on_both_faces`
(red on face B without the mirror's re-pack).

Outstanding: a Tall grass setting needs a mesher flag (`ChunkFlags`): the renderer's cutout switch hides the leaves
and ladders with the grass, so it can't be the setting; distant (LOD) shadows follow Shadows; tall grass density,
far trees, hit shards and far herds have no tier function yet to put behind a setting; the owner's 31 ms needs his
view (a dense forest spot) to reproduce.

### 76. A bigger world's page takes memory that grows with the area (2× +230 MB, 4× +1.07 GB)

Found 2026-11-11 (0.54.59) checking BIG_MAP.md M2b on the M1's warm bench (seed 0, 1280×720, `memory()`
once settled at the spawn; session scratchpad `bigworld/`). Everything but the meshes (which follow the
view), in MB:

| | core | server | each of 4 job workers | the other 4 workers | non-mesh total |
|---|---|---|---|---|---|
| 1× | 194 | 61 | 77–79 | 22–28 | 749 |
| 2× | 198 | 203 | 107 | 22–26 | 979 |
| 4× | 337 | 334 | 241 | 22–24 | 1 819 |

The world map is 1002² cells at every size (its cell doubles), and natively a 2× world peaks at 176 MB
against 1×'s 164 MB, so something in the job workers and the local server grows with the disc's
area (job workers ~+9 MB a 1× area). Suspects: a grid at a fixed cell over the disc or the build volume
(the LOD's or streamer's per-column tables, the water's held sea, the hydrology grid's
`grid_for_radius(cell, WORLD_RADIUS)` callers), or the big map's disc-level reveal state. Next: a
`memory()` per worker kind after each of `prepareWorld`, the spawn search and the first terrain, at 1×
and 4×. At 8× and 10× this decides whether the desktop test fits at all.

### 77. A bigger world's island loses its mountains and fills with small lakes

Found 2026-11-11 (0.54.59), same check: the big map's widest level at 1×, 2× and 4× (scratchpad
`bigworld/bw-1x_map-l2.png`, `bw-2x_map-l2.png`, `bw-4x_map-l2.png`). 1×'s island has two snowy ranges
and a few long rivers; 2×'s has thin ridges and its interior speckled with small lakes and a
grid-like mesh of streams; 4×'s has no snow at all and the speckle covers the island. The ground at
the spawn still plays well (`bw-2x_spawn.png`, `bw-4x_spawn.png`). Suspects: the uplift's ranges and
the island shape's absolute tunables (BIG_MAP.md §1) narrower than the map's coarser cell (200 m at 2×,
400 m at 4×), and the erosion and lake fill tuned per cell rather than per metre. A worldgen look
question for the owner (the plates are to decide the land, REALISTIC_WORLD.md), not a crash.

Owner, 2026-11-12: "any idea why 10x worlds are super flat with massive rivers and lakes? And no
mountains?" **Quick fix built** (branch `claude/notes-batch-2`, WORK_QUEUE item 52; the 0.56 line, which
the owner raises; 1× unchanged): the ranges' coast distances × the radius scale, ridges eroded as at the
profile's cell, the least lake × the scale², river lips by √Q past 100 m³/s (`hydrology.json`
`bigWorlds`). Measured (BIG_MAP.md §5.1): 10× before max 1 427 m, 0.0 % above 1 500 m, a 6.5 km channel,
5 888 lakes on 10.5 % of the land; after 2 692 m, 8.1 %, 807 m, 1 lake (1×: 2 613 m, 6.4 %). Regression
test `tests/big_terrain.rs` (4×, 10×, both faces), red on the old rules. Left: the ranges per column at
full resolution and the regional 100 m maps (small rivers and lakes).

### 69. A dark vertical column in the far terrain before the starter world's volcano

Found 2026-11-11 (0.52.64) on the starter world's tour: `?worldgen=test:starter&fresh=1&at=8571.5,350,-4866.5`
(15 km east of the arc's first cone, the default look). A thin dark-brown column, a lighter foot,
stands from the badlands' horizon up past the top of the screen, in front of the cone (session scratchpad
`leftovers-biomes/tour_volcano_east_facing_west.jpg`). Narrowed 0.52.65: it is in the **LOD** (gone with
`?lod=0`, `seam_lod_off.jpg`); it is **not a skirt** (`?loddebug=skirts` draws the skirts magenta, the
column stays brown, `seam_skirts_debug.jpg`); and the height field has **no spike** there (every 16 m
column within 12 km of the spot, west and south, stands within 60 m of its neighbours' highest; a probe
in `tests/starter_world.rs`, not kept). With `loddebug=nostandins,nocull` it stays too (`seam_nostandins_nocull.jpg`): not a stand-in, not the per-section culling. Suspects next: a LOD section's cells with a wrong top (a column
of a coarse level whose surface or colour comes from a log, e.g. a tree folded into the LOD, or a
cell past the build volume), or the cone's crater ice dome at a coarse level. Next: a level tint switch (there is none yet in
`?loddebug=`) to see its level, then the section's cells natively at that level. Not fixed.

Narrowed further after 0.52.92 (session scratchpad `lod-bugs/`): it is the **distant shadows** (DAY_NIGHT.md
§12), not the LOD's geometry. With `?lodshadows=off` it is gone (`run2/v69ns/noshadow.png`); with
`?loddebug=levels` it darkens whatever lies behind it, across sections of different levels, keeping
their colours (`run1/v69/east-levels.png`), so it is a shade, not a surface. It stays put in the world
when the view turns (yaw −80: it moves right of the centre, `run2/v69yaw/yaw-80.png`): a streak along
the light's direction (the world's opening time; the sun low in the east), not tied to the screen. At
the spots' time 0.45 it is not there (`run3/v69t/west.png`). It is fixed in the world on the line
z ≈ −4866 (the spot's z, 15 km due east of the cone; along the low eastern sun): from 100 m north it stands right of the centre
(`side/v69m/z4766.png`), and it does not follow where the player started (`player/v69p/`). Not the
sweep's max mips (with every step reading mip 0 it stays, `nomip/v69a/west.png`). So a caster stands
east of the hill on that line, narrow across it, in the heightmaps (the chunks' and sections' tops):
suspect a thin ridge along the cone's +X ray — the arc cones' column detail (`peak_relief`, radial
cleavers: an angle seam at 0?) or a section's sliver. Next: the heightmaps' texels along z = −4866 east
of the hill (a dev readback). A native probe (seed 0, face A; not kept) finds such a line: a narrow
ridge on the cone's east ray, z ≈ −4880…−4850 from x ≈ −2200 to −1500, its crest 15–25 m over the
ground 24 m north and south and a few metres wide (a radial cleaver, `peak_relief`). Whether its
shade should reach the hill is the question: the sweep has no sun disc across the light, so a ridge a
few metres wide shades as a wall would.

### 60. On the software renderer the page draws no frame for ~6 s just after the first torch is placed

Found 2026-11-10 chasing main's e2e failure on 0.51.8: `edit.spec.ts`'s every-palette-block test failed
3/3 on CI with a look or a hotbar key not taken within 5 s (the target still the ground cell under
the placed block; slot 4 selected after Digit6), both waits for the next frame. Locally (SwiftShader,
the CPU throttled 6× by CDP) the page drew no `requestAnimationFrame` for 6.0–6.2 s right after the
torch (slot 12) was placed, in two of three runs, while `page.evaluate` still answered (the main thread
free: the frame or the GPU process stalls, not a long task). The thumbnail capture (0.51.6) was
ruled out (its drawImage/toDataURL ran at other times, ~200 ms). On CI the stall hit earlier slots,
so the trigger there is not certain. The spec now waits up to 20 s for a frame (`FRAME_STALL_MS`,
0.51.9). Suspects: a pipeline first compiled for the torch's light or flame, or the light update a
torch starts. Next: a bench run that places a torch on `?world=flat` under SwiftShader and reads the
frame phases around it.

### 56. A second water surface layer under the water, strange to be between

Owner, 2026-11-09 (on 0.50.76–0.50.78): "There's a weird underwater double surface layer, and it
looks strange when you're between them." Then: "I actually can't repro that double surface layer
issue." Parked: not reproduced by the owner or here; reopen with a screenshot if seen again. Suspects: the 0.50.20s underside texture or the waterline band drawn at a second
level (e.g. a flooded cell's top or the ½ m step's lower surface seen from below), a sea/river
cell's top plus the cell's own underside, or something from the heightfield work (0.50.69–0.50.78)
even with the switch off (the mesher's `water_tops` flag is on, so tops should be meshed as before).

### 54. Close chunks drawn in low detail while carried, and edited chunks refined only up close

*Reported by the owner, 2026-11-09,* riding a raft at walking or swimming speed on a fast desktop: "close
chunks aren't being correctly prioritized. And previously loaded chunks are not being unloaded behind
you" (low detail within 10 m ahead), and edited chunks (by water) "refusing to load in higher detail …
unless you get really close". **Not reproduced yet.** The bench's `carry` step (docs/DEV_TOOLS.md) rode
seed 0 from its spawn at 3 m/s for 45 s (135 m, 1280×800, the default preset, this M1 Air's GPU): the
chunk under the feet and the one 10 m ahead were drawn as chunks in all 2,700 frames (`probe.under`,
`probe.ahead` 0), `job.chunk.wait` p95 6.6 ms, max 25 ms, the generation queue (`pool.gen`) empty but
for single frames. Natively, `game_local.rs`'s `riding_a_raft_streams_the_terrain_ahead_and_drops_it_behind`
is green too. Next: the `carry-flood` ride (a dug channel, the probe's `target` against `control`), a
larger window and a faster CPU, and the LOD's `errorScale` (4.65 with the default 256 MB cache at
1280×800) on a bigger screen.

**How to capture it (0.51.23; owner, 2026-11-10: still seen while flying round loading a lot):** when
close chunks stay low detail or missing, press **F8** (or Menu → Debug → Copy streaming report, or the F3
overlay's Copy streaming) at that moment and paste the copied JSON into the report; where the clipboard is
refused it shows selected in a text box to copy by hand. It lists each chunk within ±3 chunks of the
player with its streamer and LOD state and, for one not drawn in full, what it waits on (`waits.reasons`:
`notLoaded`, `generating`, `unlit`, `neighbourGeneratingOrUnlit`, `dirty` with its place, `meshing`,
`lodNotShowingChunks`, …, and its job's place in the pool's queue), the pool's queues and oldest jobs,
the streamer, the server's unloads within 48 m in the last 30 s, the LOD's cache against its budget and
the last 10 s of frames (docs/DEV_TOOLS.md § Streaming report).

**Repro detail (owner, 2026-11-09):** "I had traveled a long ways down a river at or greater than
walking speed, loading all the chunks along the way at high detail" … "for several minutes at or greater than walking speed." So it shows after a LONG trip,
not at the start. Leads this points at: (1) the worker pool's FIFO queue backs up with jobs for
chunks already passed, so new near chunks wait behind stale ones; (2) the chunk cache filling to its
Distant-memory budget and the eviction keeping the trail behind (the "not unloaded behind you" half)
while refusing new near chunks; (3) memory/upload pressure growing with the trail. Next: a bench
scenario that travels several minutes down the seed-7 river at 4–6 m/s and logs the near ring's
detail, the queue depth, the cache size and evictions over time.

**Long trip natively (2026-11-10, 0.51.1):** `game_local.rs`'s `long_trip` flies the player 8 m/s in a
straight line with the LOD on (default desktop settings: 256 MB, 256 m full detail) and the workers
finishing one job a poll, and times how long each chunk of the near ring (3 × 3 around the player, the
ground's row) waits to be drawn as a chunk. Over the **flat** world it was red: from ~1.1 km out every
near chunk waited 12 s or for good, though meshed and in the scene. Cause: `flat_lod_bounds` judged a
column inside the world by `in_world` of the column's *bottom* row, where the build sphere is only a
few km across, so past ~1 km every column read as outside, its level-1 sections Empty and their chunks
never shown (the LOD drew level 2 over them). Fixed in 0.51.1 (the disc test of the column's nearest
point); tests `the_flat_worlds_ground_is_content_kilometres_from_the_axis` (dwell-worldgen) and
`a_long_trip_over_the_flat_world_keeps_the_near_ring_at_full_detail` (red: 720 frames at x ≈ 1,290 m;
green: none over 2 s in 1.4 km). Over that trip the streamer's load stayed flat (~1,480 chunks), the
generation queue drained and nothing 14 chunks behind stayed drawn: leads (1)–(3) did not show there.
**The generated terrain (the owner's river) is not affected by this cause** (its bounds come from its
columns) and stays unreproduced: the same flight on `Rig::new()`'s terrain was blocked by a hill within
50 m. Seen there at the start's load with one job a poll: a near chunk waited 15 s while 300–500 meshes
and ~90 generations were queued — the pool's generation queue is FIFO (`pool.rs`), and a chunk is not
meshed while a neighbour is still being generated, so lead (1) remains the suspect. Next: the long trip
over terrain on a fixed path (teleport along a line, or a raft on a river) and the bench's river ride.

**Reproduced over the terrain and fixed (2026-11-10, 0.51.3):** `game_local.rs`'s
`a_long_trip_over_the_terrain_keeps_the_near_ring_at_full_detail` carries the player 5 m/s in a straight
line 40 m over seed 7's ground for 90 s (450 m; the position set every frame, so no hill stops it), the
same LOD settings and one job a poll. Red on 0.51.2: a near-ring chunk waited 356 frames (~6 s) to be drawn
as a chunk, the mesh backlog growing past 200 chunks in 30 s. The near chunk was meshed; the LOD keeps a
level-1 section (2 × 2 × 2 chunks) drawn until all 8 of its chunks are, and the near ring's sections
reach chunks 2 out, which the server sends only as they come into its view (`VIEW_RADIUS_CHUNKS` 3),
just as the ring reaches them. Those then waited behind (1) the pool's FIFO generation queue: far chunks'
generations and the LOD's jobs queued first; and (2) the re-meshes of drawn chunks, which every
arriving chunk marks around it. Fix: the pool starts chunk generations within 128 m of the player
before the other generation jobs, nearest first (`Pool::set_focus`, `NEAR_JOBS_M`; off while the
respawn preload's second centre is set, whose order the streamer and the LOD keep), and the streamer
meshes chunks in the view not drawn yet before re-meshes (also not with a second centre). Green: the
worst wait 76 frames (1.3 s; the LOD's own `FORCE_CHUNKS_AFTER_MS` wait for its level-1 section is up to
1 s of it). A first try that also put chunk meshes before the LOD's section meshes kept the respawn
preload's screen from opening in its 3 frames (`with_the_lod_a_preloaded_respawn_opens_its_loading_screen_at_once`)
and was dropped. **Left:** the owner's check on the river in the browser, and the report's other half
(edited chunks refined only up close).

### 51. Reopening a world in the same tab stalls on CI: spawn's reload and settings' reload

Found 2026-11-08 getting CI green (PR #421). On CI's software renderer, two specs fail on all three
attempts, both right after `page.reload()` of a local world: `spawn.spec.ts` ("a spawn link puts the
player back …": after the reload `terrainReady` never comes within 60 s) and `settings.spec.ts` (after
its reload the page ignores clicks for the rest of the 90 s). Both pass on a real GPU and on local
SwiftShader. Suspects: the reloaded page waiting on the old page's local-world worker or storage (a
save in flight, a lock not released), or #49's stall far longer on a reopened world. Next: log the
time from reload to the local world's start, and the storage/worker events, on CI.

### 50. Flying up at the top flight speed stops the game ticking on CI

*Found 2026-11-07 (0.50.32).* `e2e/flightSpeed.spec.ts` on CI (software renderer): after the join's
stall is waited out (#49) and 60 ticks at 8 m/s fly fine, Space held at level 11 (362 m/s, straight
up in `?world=flat`) ticks 26 controller ticks in 20 s (`state().stats.ticks`) and the player climbs 0 m;
it failed the same way with a 1 s timed hold on main at 0.50.30 and 0.50.25 (#412). It passes locally,
on the M1 GPU and on SwiftShader. Unknown yet whether the page stops drawing (streaming 362 m/s of
new chunks on the software renderer) or something holds prediction (flight loading, 0.50.13; the
stream budget, 0.50.14). Next: on CI, read `telemetry().frames.interval` and the terrain counts while
held, to tell a stalled page from a held controller.

### 49. On the software renderer the page stops drawing for seconds just after the terrain is ready

*Found 2026-11-07 (0.50.31) while getting CI's e2e green.* On SwiftShader (the suite's CI adapter, and
locally with `playwright.config.ts`), `?seed=31&spawn=b` reports `terrainReady` with 9 of ~180 streamed
chunks meshed; within a second rAF stops for 3–5 s (main thread responsive, `page.evaluate` answers, no
long task) while the rest are meshed and first drawn (`upload.bytes` peaks at ~5 MB in a frame), then
the game catches up its ticks at once. 0.50.10 does the same (~3 s), so it is not a recent regression;
`?shadows=off` and `?lod=off` keep it. All 14 pipelines are created up front, so it is not a lazily
created pipeline. The suspect is SwiftShader compiling its per-state draw routines on the first draws
(it compiles when a draw first uses a state, not when the pipeline is created). A real GPU does not
stall (the same specs pass on the M1 GPU). Effects on CI: input held right after the join moves the
player 0 m (spawn.spec, gamepad.spec, flightSpeed.spec), the loading screen's fade and the menu button's
stability wait for frames (join.spec, settings.spec). The specs now wait it out (`e2e/ticking.ts`
`untilTicking`: the streamed chunks meshed, then ticking in real time) or allow for it in their timeouts.
Next: a Chrome trace of the GPU process during the stall, to see whether it is the routine compiles or
the uploads; if uploads, a per-frame upload cap on a CPU adapter.

### 41b. A reservoir filled behind a dam never falls asleep (the rest of #41; partly fixed in 0.49.44)

*Measured 2026-11-06 (0.49.39), the remaining part of #41.* At seed 0's dam sites
(`tests/water.rs` `measure_a_raised_dams_churn`, release, 170 water minutes; 0.49.39 as built):
at z 7452 13–18 water chunks awake (mean 15–17) and 21–1,269 cells written a minute (late mean 241),
the reservoir spreading again from minute 150; at z 7380 22–32 awake (mean 27) and 0–53 cells a
minute over its last 40 minutes.

**Fixed in 0.49.44: a sleeping chunk passes its flow on** (owner, 2026-11-06: "if a chunk is
sleeping, it should be treated as if all the water flows into it"). A chunk asleep was taken to
carry no flow, so asleep beside a running reach it owed the river, woke, and paid it back over 5 s
as a wave that woke its neighbours. Falling asleep it now keeps each edge face's flow into it and
its balance (`water.rs` `keep_edges`, `kept`, `drift`); asleep it owes its balance and, across an
edge toward an awake chunk, only how far the flow there drifts from what it kept (nothing between
two sleepers). So a draining bed doesn't sleep wet on its kept flow, a film out of the rest
(shallower than the sleep band) that fell more than 0.1 mm in its calm window is not calm, and a
sleeper owing half its free water (over 0.01 m³) wakes. The fixture reservoir
(`water::tests` `a_reservoir_filled_to_its_spill_falls_asleep`, both faces, no longer ignored):
red awake all of its last 5 minutes, 45 cells written; green within the test's 30 s and none.
`a_hollow_below_a_dam_keeps_its_water_still`, `a_lake_cut_open_drains_on_after_its_player_leaves`
and the seed-0 dry-reach test stay green.

**Still open: deep water's slosh, and seed 0's sites.** `measure_a_raised_dams_churn` after the
fix: z 7452 14–21 awake, 18–546 cells a minute from minute 120; z 7380 11–29 awake, 3–113 cells a
minute. Little changed: the deep reservoirs slosh past the sleep band, which is 5 mm
(`sleepBandM`), not 5 cm. The fixture `stirred_deep_water_settles` (a 40 × 8 m basin 3.5 m deep
stirred by a block column) still sloshes ±1–2 cm and is awake all of 30 water minutes (ignored).
Tried before, not kept: a drag on slow water (60 s under 5 cm/s) settled the basin in 8 minutes but
slowed a cut lake's last levelling (`a_lake_cut_open_drains_on_after_its_player_leaves`); a ±3 cm
calm test. **Next:** damp only deep water whose rest flow is ~0 and whose level is oscillating
about a steady mean (the calm window's mean, not its start), or a calm test on the window's mean
level for deep water with the slosh's volume conserved (the chunk sleeps at its mean, the swing's
volume kept in `owed`).

**Fixture fixed 2026-11-14 (branch `claude/slosh-settles`): the slosh's drag.** A face whose flow reversed within
`sloshWindowS` (120 water s) is pulled toward still with a time of `sloshDampS` (30 s), weighted
`1 / (1 + (u / sloshSpeedMs)^2)` by its speed (0.05 m/s; `shared/fluids/flow.json`, `water.rs` `face`). The draft's
first form pulled each face toward its running mean, which lags any slow flow one way, so it held back a cut lake's
levelling (`tests/water.rs` `a_lake_cut_open_drains_on_after_its_player_leaves`, drained at −2, 3: 22) and a river
bed's resettling (`a_block_set_in_a_generated_rivers_bed_changes_nothing_else`, seed 1: 10); gating on a reversal
leaves a flow one way undragged, and both pass. Red → green: `stirred_deep_water_settles` (both faces, no longer
ignored; the slosh still swings > 0.2 m end to end for 90 s first) with `sloshDampS` 0 awake 300 of 300 s and 4,594
cells after ten minutes; with 30 asleep and conserved to 0.01 m³. The kicked pond still reaches the far bank and comes
back, and sleeps at 475 water s (2,082 before). The draft's other part, sleepers agreeing on a shared edge's flow, is
in main as #48 (0.49.52). **Still open:** seed 0's dam sites (`measure_a_raised_dams_churn`, release, 170 water
minutes, not run in this change); move #41b to Fixed once that shows the reservoirs asleep.

### 34. e2e play.spec's two-client test times out on CI since 0.49.4

*Found 2026-11-06, from CI.* "two clients on a native server see each other move": page B (on a
150 ms, 5 %-loss link, `?netsim=150,20,5`) never reports its terrain ready within 20 s. It passes
locally on a real GPU (14 s). Main passed it at #336 and #337 (each twice, a re-run today included)
and has failed it on every run since: main at #340, PRs #338, #341 and #342 (three runs), main
with #338 reverted, and main with #340 reverted (both of those include #339). Cutting the water
currents' datagrams to a quarter didn't help, and there is no water near the native server's spawn
(seed 0, (2128, 7544)). Next: re-run main at #340 and bisect #338's pieces on a branch from #336.

### 30. A held Place builds too little at a few frames a second (the pace fixed after 0.63.6; towers still short)

*Found 2026-11-05 (0.48.2), from CI.* Under the e2e suite's software renderer (CI ~5 fps, a Mac's
SwiftShader ~3 fps) a held-Place build in `e2e/buildDrag.spec.ts` built its first piece and no more
(towering, walking back in Line mode, bridging help, held ladders, crouch-jump towers); those tests
had failed on CI since they were written (0.38.5). Three causes. A key pressed and let go before a
tick took the input (a slow frame, or the prediction held while the server caught up) was never
sampled: the jump was lost. The server checked each piece against
its view of the player's body, which lags the client's by the inputs still queued, a whole slow
frame of them: a piece the client placed once its body was clear went into the server's body and was
refused (a region fill's cell skipped). And the client looked for the moment a jump cleared the next
piece once a frame, and at 200–300 ms frames that ~0.25 s moment fell between frames. Fixed in 0.49.2: a key tapped between ticks counts for the next tick (`input.rs` `tapped`); a
place into a player, or a region edit entirely into one, waits up to `EDIT_HOLD_TICKS` (30) checked
each tick (`server.rs`), and the held stroke is checked at every predicted tick (`game.rs`
`drag_tick`). `game_local.rs` `towering_builds_a_metre_a_jump_at_five_and_three_frames_a_second`
(red before: 0 m of 4 at 5 fps) and `a_jump_pressed_and_let_go_between_two_ticks_still_jumps` (red
before: 0 m). The e2e spec now holds each jump for 9 of the controller's ticks by its tick trace, not
150 ms of the clock, which at a few frames a second can be one tick (a hop too low to build under).
At 2 fps a tower still misses some jumps.

**Still open:** on CI after 0.49.2, walking back in Line mode and the crouch-jump tower pass, but
towering, both bridging tests (a tower first) and the held ladder still fall a piece short (34.5 or
35.5 m of 36; the ladder's first piece missing). Main's shard 1 failed six of these before. Next:
the tick trace on CI (it builds a metre a jump locally at 3 fps).

**Fixed after 0.63.6** (brief, 2026-11-13: "the held Place's repeat is frame-bound: make it time-based … a rate
from data, accumulated per tick, not one per rendered frame, so a slow page still builds at the data rate"). The
rest was the pace: a stroke built at most one piece a frame, and a line waited for the server's answer to each piece
before the next, read once a frame, so a page built a piece a frame (natively: 5 a second at 5 fps, 60 at 60 fps).
Now a piece every `buildModes.repeatS` (0.05 s, `shared/items/items.json`) by the clock, counted at each predicted
tick (`BuildDrag::aim_at`); only a tower still waits for each answer (its crouch-jump regression); another line
builds on unanswered, goes back to a piece the server refused and steps over the ones it built after it; a frame
sends at most the server's region queue (`region_edit::MAX_QUEUED`, 4: a frame's fills reach it in one tick), which
under ~5 fps sets the rate instead (3 fps: ~12 a second). `game_local.rs`
`a_held_place_builds_at_the_datas_rate_at_sixty_five_and_three_frames_a_second` (red before: 3 pieces at 233 ms at
60 fps with 1 due; 7 of 12 after 1.2 s at 5 fps), `build_drag.rs`
`a_held_stroke_builds_a_piece_every_repeat_s_by_the_clock`, `a_line_builds_on_unanswered_and_goes_back_to_a_refused_piece`.
At 60 fps a held line now builds 20 a second, not 60.

**The spec under the software renderer (cloud session, SwiftShader, after the fix):** the line up, Flat, walking
back in Line mode, the crouch-jump tower, the edge click and the held ladder pass; towering and both bridging tests
(each a tower first) still fall short, 34–35 m of 36, **the same on main's build** (34.5–35 m): the tower part, still
open (a tower still waits for each answer and builds a jump at a time; untouched here). The held ladder failed 2 of
3 on this branch and 1 of 3 on main: a race in the test, fixed in the spec — after the step back the crosshair still
met the pillar's −Z face, but higher up, until a frame took the new look, and the test waited for the face only, so
the first ladder went there (it now waits for the cell).


## Fixed

### 254. Z-fighting on walls where water touches them (owner, 2026-12-02)

"And also, we started getting z fighting on walls where water touches walls. New bug." New since a recent build: the
water's side against a wall flickers with the wall. Not reproduced yet; suspects: a water side face drawn in the wall's
plane (the skirts or the meshed water's sides after the stacked-tile and patch changes). Owner should see: water against
a wall with no flicker.

Found 2026-12-02: the smooth meshed water (on in every tier) drew each top column's edge toward a dry neighbour as a wall
down to the water's floor, whatever the neighbour was, so beside stone standing over the water it lay in the stone's own
face; the heightfield's skirts the same. Fixed: the wall and the skirt go down to the top of the neighbour's ground
only (`smooth_surface`; `heightfield::skirt_bottom_grounded`, the WGSL `hf_skirt`), none in front of a wall over the
water. Test: `water_draws_no_face_in_a_wall_standing_over_it_on_both_faces` (red: 56 triangles in the wall's plane).

### 252. Region Replace over a big selection leaves the top of the dam (owner, 2026-12-02)

"Another thing is that the selection/replace edit tool doesn't seem to replace more than 1 tile high short of most of the
dam. Looks like my selection was 43x65x6. It didn't remove the top level of the 2nd largest dam. The biggest dam clears
about the same amount of tiles I think, which is much less of the dam on the largest one. This seems like a bug, I
thought we increased the limit to 256^3?" The limit is 256 a side (WORK_QUEUE 2026-12-01); a selection over 32 goes as
tiles of 32 (`region_tools.rs` `big_box`). Both dams cleared to about the same height suggests only the lowest tiles land.
Not reproduced yet. The world was Creative (owner): not adventure's 16 m reach. Owner should see: a 43 × 65 × 6 Replace over the dam clears it to the top, both dams.

Found 2026-12-02: the server queues at most `regionEdit.maxQueued` (4) region edits between its ticks and refuses the
rest (silently), and the tools sent a selection's tiles as fast as the cell rate allowed: a 43 × 65 × 6 box is 6 tiles
(2 across, 3 up, bottom first), all sent in one frame, so the top 2 (the last half-metre layer) were refused; the same
selection on the bigger dam cleared the same height. Fixed: the tools send at most 2 a batch, a batch every two server
ticks (`region_tools::SEND_BATCH`, `SEND_EVERY_TICKS`), brush strokes and undo too. Test:
`a_big_replaces_tiles_go_no_faster_than_the_server_queues_them` (red: 2 refused, the top left).

### 250. The mesher reads past its padded box beside flooded ramps (2026-12-01, found measuring)

Found measuring the 64-block dam break: 13 s into the flood the client meshing estimate panicked (`mesher.rs`
index out of bounds), so a client meshing that chunk would have crashed its mesh job. A step cell at a chunk's edge
looks up its neighbour's water in the apron; a flooded ramp there had its drawn surface taken from the cells beside
it (`flooded_top`), one past the apron: near the box's floor a negative index (the panic), elsewhere a wrong cell
read silently. Fixed: cells past the apron count as no water (and one with nothing known over it as showing); the
mesher's cell reads assert they stay in the box in debug builds. Test: `mesher_tests`
`flooded_ramps_in_the_apron_mesh_without_reading_past_it` (red: "(-2, 3, 0) is past the apron").

### 244. Holding E on a boat does nothing: no bailing, no righting (owner, 2026-11-25)

"The dynamic object flipping and water emptying doesn't seem to work, I keep pressing and holding E while aiming at a
block on the boat. I have a boat with water in it. And I've tried on an upside down boat. I'm not sure if it's not
exerting enough force or what." Cause: the client sends `BodyHold` only once it knows the server takes it
(`bodies.hold`), and it learned that only when the host changed the game mode (`app.rs`'s mode-change block), never at
the join (its join block set the other capabilities but not this one), so a held E sent nothing. Fixed 2026-11-25
(`claude/hold-e-join`): the join and a mode change set one list, `Game::set_server_capabilities` (structures, body
paste, grid frames, swordplay, hits at contact, markers, blueprints, hold E). Red → green: `dwell-client`
`game_local.rs` `the_join_switches_on_what_the_servers_capabilities_offer_hold_e_too` (with the old join, hold E off).
The rules themselves are unchanged: righting needs a helm on the body; bailing needs creative (`bail`) and the player
standing inside the hull.

### 243. A cannon breaks apart when the block under it breaks (owner, 2026-11-25)

"they currently act unexpectedly by breaking apart when the block beneath them breaks, they shouldn't do that. All
blocks should behave like that, falling when disconnected from their supporting (connecting to solid ground) blocks."
Suspect: the cannon's four cells are `needsSupport: below`, so losing the block under them removes or detaches its
cells one by one, not as one body. WORK_QUEUE first pass 3a.

Fixed 2026-11-25 (`claude/cannon-up-down`): the cannon has no `needsSupport`; every placed block is held by a way
through placed blocks to natural ground, kept as a distance per block (`dwell_world::anchoring`, FELLING.md §9), and
what a change cuts off falls as one body per connected group. Red → green: `dwell-sim` `cannon_support.rs`
`a_cannon_on_two_pillars_falls_whole_once_both_are_cut` (with the old `needsSupport: below`, the cell over the cut
dropped and only 3 of the cannon's 4 cells fell).

### 242. Cannonballs pass through players (owner, 2026-11-25)

"I'd like you to also be shoved by them when hit with them. So if you stand in front of a cannon when it's fired, it
should launch you forward as expected from physics forces. Currently it seems to just pass through you." (Standing on a
ball fired upward does carry the player.) WORK_QUEUE first pass 3a.

Fixed 2026-11-25 (`claude/ball-shove`): a fired ball was a one-cell piece of riders only, whose groups take the world and
bodies but not players; a cannons-data ball now collides with everything (`felling.rs` `piece_box`), throwing a player
by its momentum and hurting no one ("Shove only"). Red → green: `dwell-sim` `cannons.rs`
`a_ball_shoves_a_player_in_front_of_the_cannon` (both faces; z −2.5 → −2.5 before, the ball through the player).

### 241. Held into a wall, the player catches on its cells (found 2026-11-24, `claude/slide-launch`)

Found building the slide's wall launch (WORK_QUEUE first pass item 3): with any speed into a wall (forward held in the
air, a slide along a cliff), the player's capsule sank a millimetre or two into the wall and caught on the faces between
its cells: it crossed at most one cell a tick along the wall (up it ½ m a tick, a 40 m/s rise held to 30; along it 1 m a
tick, 80 m/s held to 60) and, slower, stopped at every other one. Not CCD or friction (both ruled out); the contacts
report one clean wall normal. Owner (2026-11-25): fix it in collision ("fix the bodies the capsule from sinking in, or
make a flat wall of cells collide as one plane") rather than the first build's controller workaround (which stopped the
input pushing into the wall). Fixed: the capsule has a 5 mm contact skin (`physics::PLAYER_WALL_SKIN`) that the physics
hook keeps on the terrain's walls only and takes back from every other contact (PLAYER_CONTROLLER.md §6.11). Red → green:
`ramps.rs` `holding_into_a_wall_in_the_air_never_catches_on_its_cells` (up and along a wall; 0.48 m off a tick's
motion without the skin).

### 220. Boats stop dead in still water instead of gliding on

**Reverted 2026-11-24** (owner: "the drift is too strong where water objects keep moving after forces stop, I think
maybe revert that change?"; `claude/boat-riding`): `water.glideSpeed` 0 and `water.drag` 0.15/s again, and a body in
water keeps the air's damping, as before 0.76.4; the glide's mechanism stays in the data (0 is off). Its tests are back
to the pre-0.76.4 ones. Open again only if the owner asks for a gentler glide.

Owner, 2026-11-23: "Floating objects need more inertia, boats essentially never stop moving."; clarified: "in real water
boats don't often come to a stop, they keep moving in the same direction for a while even without wind or a motor
before the tide/currents exert enough force to move in that direction." The linear water drag (`water.drag` 0.15/s)
stops a slow boat in seconds. Owner should see: a boat let go of keeps gliding, slowing gently over about a minute, and
drifts with a current. WORK_QUEUE "Owner's list, 2026-11-23" §1. **Fixed (2026-11-24):** three drags stopped a let-go raft (1 m/s: 0.25 m/s
5 s on, 0.1 at 10 s): the linear water drag (0.15/s, now 0.02), the speed-squared drag acting at every speed (now only
on the speed above `water.glideSpeed`, 1.5 m/s: a fast boat is still slowed hard, a slow one glides), and the air's
damping on every piece (0.05/s, now lifted while it is in water). A raft let go at 1 m/s: 0.9 at 10 s, ~0.5 at 30 s,
~0.3 a minute on. The same drag carries it with a current, gradually (about half the current's speed in a minute).
Red → green: `built_bodies.rs` `a_boat_let_go_glides_on_for_about_a_minute`; the 2 s glide and the current's drift
tests follow.


### 226. Builders lay a blueprint's slopes facing their own way, not the blueprint's

Owner, 2026-11-23: "When placing blocks from blueprints like slopes, should face the direction in the blueprint,
regardless of the facing player/npc facing direction. I noticed the NPCs were building roofs incorrectly because they
were at different angles when building the roof slopes on my custom house with thatch." Owner should see: builders
putting up a blueprint's thatch roof with every slope facing as in the blueprint. WORK_QUEUE "Owner's list, 2026-11-23" §5. **Fixed (2026-11-24):** not the builders: a blueprint turned when placed
turned its blocks' facings only for blocks the registry marks facing (doors); a ramp's `facing` (which way it slopes)
was left as drawn, so a turned house's roof slopes faced the old way. Placement now turns a block's compass property
too (`structure.rs` `facing_property`). Red → green: `blueprint.rs`
`a_blueprints_thatch_slopes_face_as_the_blueprint_turned` (north turned once stayed north). The terrain's goldens are
unchanged.


### 235. A held Place built a quarter slower on a page whose clock runs a little fast

Found 2026-11-24 by `game_local.rs` `a_held_place_builds_at_the_datas_rate_at_sixty_five_and_three_frames_a_second`
on the 0.76 line: at 5 fps it built 3 pieces a frame for the data's 4 (15 a second, not 20). Not the height itself:
after the heavier 0.76 join the client predicted ticks ~2% fast (61.2 a second) while catching up its clock, and the
held stroke's pace (`BuildDrag::aim_at`) was capped at one piece, so the tick crossing a piece lost its overshoot:
three ticks fell 2% short and every piece waited for a fourth. **Fixed on the 0.76 branch (2026-11-24):** the
crossing call keeps its overshoot (a stroke already holding a piece still keeps just one: no burst after a block).
Red → green: `build_drag.rs` `a_held_stroke_keeps_the_rate_when_ticks_come_a_little_fast` (16 a second before) and
the game_local test.

### 233. A 1.16 m step in the ground near a confluence (0.76's river data, seed 7 face B)

Found 2026-11-23 by `no_seam_where_river_valleys_meet::b` (terrain.rs) once 0.76's rivers from the mountains (river
threshold 0.15 and headwaters, `shared/worldgen/hydrology.json`) were in: two dry columns at (13106, −8864) and
(13107, −8864) step 1.05 m and 1.14 m against the slope either side (590.77 → 589.61 m, then flat 589.51 m). Not
a terrain volume (the column's `base`, its height before a volume, equals its height), and every channel's hit at
the unwarped point (distance, half-width, level, valley) changes smoothly across the step (`examples/seam_probe.rs 7
13102 13110 -8864`); the old river data has none there. Suspects: the carve's own inputs at the meander-warped
point, a branch of the valley/levee rules switching there, or the map's height field round the new small rivers. **Fixed on the 0.76 branch (2026-11-24):** the levee. A
column's levee is the highest of every channel near, and a channel counts only within its valley's reach. A steep
tributary's segment 43 m off (#21152, its water at 22.1 m against the main river's 16.0) still held the ground up at
16.77 m there, over the land, and one column on it dropped out of the reach: its levee vanished at once (16.77 →
15.51). Each channel's raise now fades out over the last quarter of its reach (`terrain.rs`); the ground falls
smoothly across x 13102–13110. Red → green: `no_seam_where_river_valleys_meet::b`.

### 234. Blasts and water behave differently with the ground at 576 m (0.76's sea level)

Found 2026-11-23: with the sea level and the flat worlds' top at row 1152 (576 m) instead of row 64 (32 m), on the
same flat-world fixtures: one loosened piece directly under a buried blast moves up at 1.05 m/s instead of resting
(`explosives.rs` `the_loosen_shell_past_the_radius_becomes_pieces_given_no_impulse`; it rests with the old constants,
and with the 20-row core and the new sea level it moves: the height, not the core); a flush charge's debris doesn't
settle in 20 s and a blast's heap keeps one body moving after 12 s (`explosives.rs`, `collapse.rs`); a lake cut open
leaves water at its far corner (`water.rs` `a_lake_cut_open_drains_on_after_its_player_leaves`). Ruled out: Rapier's
precision (f64), the water's levels as f32, the build volume (50 000 cells), the sea level (the piece moves with the
flat top at row 1152 and the sea back at row 64: the flat ground's height, `FLAT_TOP_Y`, is the trigger). Suspect: something that reads a height
or row against a fixed number (a chunk or section index, a level offset) in the blast or the water. Also two water
tests need new sites: seed 0's dam site at (2349–2380, 7452) no longer backs up (its river changed with 0.76's
rivers). **Fixed on the 0.76 branch (2026-11-24):** not the height itself: three precision and ordering edges that
the old ground (row 64) happened to miss. (1) Parry keeps a voxel's contact points within 1 cm of it (its
`test_voxel`, the voxel grown by 1e-2), and a piece was drawn in by exactly 1 cm (`PIECE_SKIN`): in a pit one cell
wide the rounding of where the pit lay kept a wall's bogus point and threw the piece up at ~1 m/s, at most heights
(2035 of 2400 rows at x 0, in 16-cell bands along x) and not row 61. `PIECE_SKIN` 1.5 cm (2 cm let a surface blast's
heap rattle 36% longer); `physics.rs` `a_piece_in_a_one_cell_pit_rests_wherever_the_pit_lies` (544 of 544 pits
threw their piece before). (2) A piece settling took cells a neighbour still moving lay in, sealing it in the rock
(the flush charge's crater floor: in place for 10 s, jittering until the 30 s backstop); now a moving piece the
settled cells reach into settles in the same pass (the flush and heap tests, red before). (3) The water's face law
formed surfaces as floor + depth in f32, good to 6e-5 m at 577 m, under a film's depth (`DRY` 1e-4): the lake's far
corner never drained. Now measured from the higher floor (`water::tests`
`the_face_law_moves_a_film_alike_at_any_height`, red before). The dam-site tests: seed 0's river still runs through the site (course 76, 5.4 m wide), 576 m higher; their wall and scanned rows were fixed numbers under it, now taken from the river's water row in the height field.

### 207. A break's hits went by the tool held when the server applied it, not when it was made (found 2026-11-17; fixed after 0.73.14)

Found by the palette e2e test failing on every main run since #1060 (and under the software renderer locally): a block
broken by hand in creative (one hit, predicted by the client) came back. The server queues a block edit and applies it
on its tick, but read the held tool then; the next hotbar slot's `Held(stone_pickaxe)` arrived first, so the hand's
break was taken as a pickaxe hit short of breaking. A player switching tools right after a click would see the same.
**Fixed:** each queued edit keeps the break item held when it arrived (`QueuedEdit`). Test: `damage`
`a_breaks_hits_go_by_what_was_held_when_it_was_sent` (both faces; red with the held read at the tick, green now); the
e2e test passes locally under the software renderer (54 s).

### 206. Blocks of a falling or moving piece broke in one hit (reported 2026-11-17; fixed after 0.73.11)

Owner, 2026-11-17: "falling/physics blocks definitely have a bug where they only take one hit to break instead of the
correct value per block." A body's cells (a felled trunk, a built body) ignore the block's hits to break
(docs/BLOCK_DAMAGE.md §17). Owner should see: a block of a moving piece takes the same hits as the block in the ground.
**Cause:** a body's cell is broken by its own path (`apply_body_edits`), which took the cell at once and never asked
the block's hits. **Fixed:** the server counts a body cell's hits (`body_hits`, by body and cell) against its block's
hits to break with the tool held (`hits_to_break_for`, as the grid's), wears the tool each hit, and drops nothing for an
inefficient break. Body cells show no marks yet. Test: `built_bodies` `a_bodys_block_takes_its_blocks_hits_to_break`
(red at "hit 1 of 6", green now).

### 205. A cut 2×2 trunk showed no faces on its inside (reported 2026-11-17; fixed after 0.73.10)

Owner, 2026-11-17 (screenshot: a giant trunk with a quarter cut away, see-through inside): "Something is very much
worse with our damage displays. Not sure if it's related to the logs not adapting anymore, but the inside faces aren't
rendering at all." Suspect (#204's fix, 0.73.4): a quarter frozen with its joined sides keeps them after the neighbour
breaks, and a joined side is drawn by neither cell (ADR 0072: squared off against another log), so with the neighbour
gone the side is open. A stored joined side whose neighbour is no longer a joining log must draw its flat full side.
Owner should see: a cut 2×2 trunk closed on every side, its cut faces drawn.
**Cause:** as suspected, #204's frozen joins: `open_faces_beside` dropped every joined side, so a frozen quarter's side
beside a cut-away quarter was drawn by neither. **Fixed:** a joined side is hidden only while its neighbour still joins it
(`octagon::joins`); the damage mask walls only those sides (`octagon::closed_mask`). Tests: `dwell-blocks`
`a_frozen_quarter_draws_its_squared_sides_once_its_neighbours_are_gone`, `dwell-mesh`
`a_frozen_quarter_alone_is_closed_whole_and_cut` (both faces; red without the fix, green with it).

### 204. A quarter of a 2×2 trunk turned into a lone log when the logs round it were cut (reported 2026-11-17; fixed after 0.73.3)

Owner, 2026-11-17: "Another bug to queue, logs shouldn't "adapt" when blocks break around them. Like a quarter log
shouldn't become a solitary log when you cut the logs around it." A giant tree's trunk is four logs, each a quarter
of the 2×2 trunk (its `width` property and facing); cutting its neighbours re-shapes the one left into a single
log's look. Suspect: the log's shape is computed from its neighbours (an adaptive look or a neighbour-reshape on
change) rather than kept as placed. Owner should see: a quarter log keeps its quarter shape whatever is cut round it.
**Cause:** a log's joined sides were read from its neighbours every time it was meshed (ADR 0072: logs placed side by
side join), so with the other quarters gone it was a lone octagon. **Fixed:** logs gain an optional `joined` property
(`auto`, the default: as before; or 0–15, the four sides across its axis). When a log breaks (an edit's break, the
older client's axe), the server first writes each log joined to it its joined sides then
(`dwell_blocks::octagon::frozen_beside`); `joined_mask` returns a stored mask as it is. Not breaking (ADR 0063: a new
property whose default means "as before"); the goldens re-pinned to the registry and hold by name against 0.73.3's.
Tests: `dwell-blocks` `a_quarter_of_a_two_by_two_trunk_keeps_its_joined_sides_when_its_neighbours_break`; `dwell-sim`
`a_trunk_quarter_keeps_its_shape_when_the_logs_round_it_are_cut` (both faces; red with the server's
freeze taken out, green with it).

### 203. A 2×2 trunk showed holes in its mesh when cut at an inside edge (reported 2026-11-17; fixed after 0.73.2)

Owner, 2026-11-17: "A bug for up next, the big (2x2 trees show holes in mesh when cutting inside edge)". Screenshot: a
giant tree's 2×2 log trunk hit with the stone axe where its four logs meet; past the carved notch the inner faces are
missing, so the grass and sky behind show through (a see-through gap along the cut's inside edge). Repro: a giant
(2×2 trunk) tree, axe its trunk at the seam between two of its logs until a notch opens. Suspect: the carved mesh of a
damaged cell (`mesher/damage_mesh.rs`, BLOCK_DAMAGE.md §6.2) or the felling cut's open faces assume the neighbour
across the struck face is air or a full face, so a face against another log of the same trunk is culled while the
carve opens it. Owner should see: a cut 2×2 trunk solid behind its notch, no see-through gaps.
**Cause:** a 2×2 trunk's quarters are joined octagon logs, squared off where they meet, and a joined side has no face
on either side. The damage mask's walls (BLOCK_DAMAGE.md §15) were only drawn on planes inside the cell, so where the
carve reached the joined side the removed material had no wall and the neighbour quarter drew none (#190's fix draws
a neighbour's face toward a damaged cell, but a joined side has none to draw). **Fixed:** `DamageMask::inner_faces`
takes the cell's closed sides (an octagon log's joined sides) and walls the removed sub-cells against them on the
cell's boundary. Test: `dwell-mesh` `a_cut_quarter_of_a_two_by_two_trunk_leaves_no_hole_at_its_seam` (both faces;
the four quarters' mesh encloses the trunk less the struck quarter's bite: red at 2.17 against 1.79, open; green).

### 202. A worldgen world's far terrain drew the default island (0.71.32–0.72.2; fixed after 0.72.2)

Found 2026-11-17 shooting #976's comparison: `?worldgen=test:realistic&seed=7` on 0.72.2 drew the default
generator's island far off, a patch of Realistic ground round the player. The local world's prewarm (#1042) asked for
the world maps before the join, when the session had no worldgen config yet: the build's maps were taken and kept,
so the client's far terrain (and generated chunks) came from the wrong maps. **Fixed:** `prewarmWorld` carries the
local world's worldgen config, used until the session has its own. Not automated (the maps' request is the browser
build's alone): checked by the look-shot tool, 0.72.2 against the fix and 0.71.22, seed 7 (Realistic continents
again).

### 201. Server reads of not-yet-known chunks returned air (fixed after 0.72.0)

A regression of #194 round 7 (0.71.27): with the server's tick-safe air test, `VoxelWorld::read` returned air for
any chunk whose sky floor wasn't known yet, for every reader, so a region edit, a blast or a tool could compare
against air where the ground is (found by `region_edits`' brush test: a cell 200 m off read as air, then stone).
**Fixed:** only the player controller's passes read such a chunk as air (`VoxelWorld::set_reads_known`, set by
`Players::tick_controllers`); every other read is the generated chunk. Test (red without the window, green with):
`world::a_read_outside_the_controllers_window_is_the_generated_chunk`. Flight at 362 m/s still ≤ 2.7 ms natively.

### 200. The loading screen waits out its timeout for chunks the server never sends (fixed after 0.71.30)

Owner, 2026-11-17: "Are there other easy wins for the rest of loading" and "Ensure you check a new world, a
regenerated world, and a previously generated world." Seed 987654321 waited the full 20 s on "Loading the terrain"
(new and regenerated); 9 of the near ring's 179 chunks never arrived. The client's predicted capsule centre was
319.997 m, the server's just over the chunk border at 320 m: the two centred a chunk apart, and the ring (the
view's own radius) reached chunks outside the server's view. **Fixed:** the ring is one less than the view (2
against 3, `shared/look/loading.json`), within it across any one border. Test (red at 3, green at 2):
`loading::tests::the_ring_lies_within_the_view_of_a_server_one_chunk_off`. Browser, new/regenerated/reopened:
seed 987654321 24.5/22.3/8.3 → 10.6/8.8/7.5 s; seed 3218026833 15.9/14.1/11.8 → 11.0/9.0/7.0 s. Found with the new
dev call `__dwell.nearMissing()`.

### 199. A cinematic take's sounds late on a few frames a clip (fixed after 0.71.28)

Found checking #955's takes (owner's brief, 2026-11-14: "check the "late" sound frames in cinematic takes … make
scheduling frame-exact regardless of overshoot"; WORK_QUEUE item 41): a take's report counted 3–16 `late` frames a
clip. The AudioContext is stepped to each frame's time and suspended; each frame's sounds go `audio.leadS` (50 ms)
after it. A step's resume–suspend round trip overshoots by a hardware buffer, sometimes past the lead, and then that
frame's sounds were scheduled before the context's clock and played late, by up to the overshoot.

**Owner should see:** a cinematic take's log reading `late 0`, every sound on its frame.

**Fixed:** the take's timeline (`TakeTimeline`, `client/src/theater/cinematicAudio.ts`) moves on by a step's
overshoot past the lead plus a render quantum, so the frame's sounds and its mark are scheduled ahead of the
suspended clock whatever the overshoot; the re-timing on the frame marks (`realign`) takes the extra audio out. The
report counts the steps that did it (`rebased`). Test (`cinematic.test.ts`, "a step that overshoots past the lead
…"): 12 of 300 frames late before, none after, every frame's sound on its frame's sample.

### 198. Remote players step after the server drops time (fixed after 0.71.28)

Owner's brief, 2026-11-14 (WORK_QUEUE item 41): the pieces' clock fix (#173) for "Remote players
(dwell_game::remotes) and any other snapshot-interpolated things". The remote players kept the old estimate of the
server's clock, the least delay seen drifting up 1 ms a second: after the server dropped time (a local world's
worker busy past its catch-up cap) a remote was drawn past its newest snapshot for minutes, held there and moving
only on frames a snapshot came (one in three at 30 fps), a step of three frames' motion each.

**Owner should see:** a friend in your world moving smoothly on every frame after a hitch, not stepping.

**Fixed:** one estimator, `dwell_game::server_clock::ServerClock` (the least delay within the last second, slewed
3 %, snapped past 250 ms), shared by the remote players and the pieces (bodies are pieces). Creatures and NPCs ease
toward their latest state by frame time and dropped items aren't moved by snapshots, so neither has a server clock
to fix. Test (both faces): `remotes::tests::a_remote_drawn_after_the_server_dropped_time_moves_every_frame`, a
remote at 6 m/s after a ½ s stall, 30 fps frames: red before (frames drawn still, deviation 1.00), within 3 % after.

### 183. A blueprint's ghost and panel didn't show (fixed after 0.70.14)

Found 2026-11-15 in site clearing's GPU check (`?local=1&seed=0&fresh=1&spawn=town`, `__dwell.blueprint('dwell:bp_hut')`).
Two parts. (1) Fixed in 0.70.14: `Client::start_game` never set `blueprints_synced`, so a fresh session couldn't place a
blueprint until a mode change. (2) Once placed, the server built it, but the client drew no ghost and the panel stayed
empty when aimed into its box, also after a reload. Cause: the server sends `Blueprints` (`All` at the capabilities,
`Added`/`Removed` after) on the **world** channel, and the client session (`net/session.rs` `on_reliable`) forwards a
world-channel message to the game only if it is in its list, which `Blueprints` wasn't (it was handled on the control
channel only); the message was dropped silently. Not only local worlds: every server. Fixed: `Blueprints` is in the
world channel's list. Test: `game_local` `a_blueprint_placed_in_a_local_world_comes_back_as_a_ghost_with_its_panel`
(red: the server kept the hut, the client's panel never showed; green after). **Owner should see:** a blueprint placed
(Blueprints, or Structures → Test in town) shows its ghost when you look at it, and the panel names it, "Clearing"
then "Building".

### 180. Releases 0.70.3 onward never reached the site: Pages over its 1 GB limit (fixed after 0.70.7)

Owner, 2026-11-15: "And 70.3/4 haven't deployed yet." The Release workflow tagged and published each release, but its
"Update the site" build stopped: `Site: 1025.0 MB of 1000.0 MB (102.5%; budget 900 MB), 37 builds, about 27.7 MB per
build ⛔ over the Pages limit: the deploy is stopped` (run 43668658029, 0.70.4; the same for 0.70.3–0.70.7). Fix: the
retention policy (`shared/version/site-retention.json`) keeps the newest 12 lines (was 20) and 4 dev builds (was 10);
older builds stay as GitHub releases and can be pinned back. `site.test.ts`'s policy test pins the new values (red on
the old file). Long term the Cloudflare move lifts the limit. Owner should see: the launcher at /dwell/ offering the
newest release (0.70.8 or later) within minutes of its merge.

### 177. Vertical streaks through a moving flood: water column side faces inside the water (fixed after 0.70.5)

Found 2026-11-14 by Claude in the dam-break recording (`videos/dam-break/`, scene `shared/theater/scenes/dam_break.json`;
not reported by the owner). Through the flood's translucent water, a staircase of thin vertical lines (the outlines of
the columns' levels) and two long bars across the valley along the dam's old upstream face, both drawn inside the water.

**Owner should see:** the dam break's flood reads as one clear body of water: no streaks or bars inside it, the
flood front and the banks as before; a river and the sea look as before.

**Cause:** two. (1) **Step faces the heightfield already draws.** With the GPU heightfield drawing the water's surface
(`ChunkFlags::water_tops` false), the chunk mesher still drew a side face between two columns of one water at different
levels (the "slit" fix of BUGS.md #4). The heightfield joins a step within `join_m` (0.2 m) into a slope, so that face
stood across the slope, and it draws a bigger step as a skirt, so the face doubled it. Worse, while only a chunk's water
levels change the client redraws its tile, not its mesh (`chunk_stream` `levels_only`, until the water settles), so the
faces stayed where the levels had been and the moving flood rose over them: measured on the scene's flood natively, half
of the meshed side faces stood fully inside the water a second later. (2) **A sheet of water hung where the dam stood.**
The lake was held still till the dam went; the columns against the dam fell 3 m in the grid's first step after the
release, before it had drawn them (`drawn` unset), and its draw cleared cells only from the floor up to the new level:
rows 27–29 m of the row against the dam stayed water over air for good (24 columns), a 1 m sheet across the valley
drawn as the two bars.

**Fixed:** (1) in the heightfield mode the mesher leaves out a side face between two cells of one water that lie in
their columns' top water (`heightfield::surface_draws_step`); the grid and skirts draw that step. (2) a column the grid
hasn't drawn since its cells were written otherwise clears the liquid standing on over its level too (`water.rs` `draw`).
Red → green: `dwell-mesh` `heightfield::tests::steps_between_columns_of_one_water_are_the_surfaces_not_the_meshes`
(both faces; red: 8 side triangles in the water) and `dwell-sim --test scenes no_water_hangs_where_the_dam_stood` (red:
24 water cells over air at z 99). Left: the flood front's step-cell slopes (`step_water`) are meshed too and also stay
behind while only the levels change, a few square metres at the front at a time.

### 175. On face B a sun landing stands ½ m over the sun's ground height (`game_local` sun trip fails on face B) (fixed after 0.70.2)

Found 2026-11-14 checking failing tests on main (not reported by the owner). `cargo test -p dwell-client --test game_local
a_sun_trip_on_a_jittery_device_makes_no_snap` passes on face A and fails on face B: the flier is captured with no snap
and flies down, but after flight is turned off it comes to rest (`up_mps` 0, alive, health 100, on the `sun` grid) with
`ground_m` 0.4936, over the test's 0.3 m bar, for all 30 s. `ground_m` is `moon_probe::ground_height`, the grid's
generated height under the feet. The player is standing on cells half a metre (one cell) above that height on face B
only. Either the sun crust on face B now carries a ½ m step the height function doesn't know about, or the face-B
height is a cell low. The moon trip's same check passes on both faces. The test was added green on 2026-11-13
(1eca0ffe); many worldgen and terrain changes merged since (the Realistic 0.66–0.69 work: ramps, ground edges, biome
borders), and none was bisected yet.

**Repro:** `cargo test -p dwell-client --test game_local a_sun_trip_on_a_jittery_device_makes_no_snap::b`
(about 9 s).

**Owner should see:** nothing yet (a test only); once fixed, landing on the sun from face B stands on its crust the same
as from face A.

**Cause (2026-11-14):** not a face-B mirroring, and not the terrain: the probe. On face B the flier came down 6 cm from
the edge of a column one cell (½ m) higher than the one under its centre (feet at face-local (−5973.94, 99.49,
−724.78); the column under it tops out at 99.0, its −x neighbour at 99.5), and the 0.3 m capsule rests on that
neighbour's edge. `moon_probe::ground_height` read only the column under the feet's centre, so a body standing on a step
read +0.49 m. Face A's landing spot happened to be clear of a step. **Fix:** the probe's ground is the highest column top
the body's footprint covers (`footprint_top`, the controller's `body.radius`), on the moon and the sun; the moon probe's
test now stands at cell middles. Red → green: `moon_probe` `by_a_step_the_ground_is_the_higher_column_the_body_stands_on`
(a/b) read 0.5 m with the old centre-column rule; the sun trip passes on both faces.

### 176. A high shot of a flood is silent: no water and no wind beds 60–90 m over the land

Found 2026-11-14 recording the dam break (WORK_QUEUE item 41; not reported by the owner). Both 30 s cinematic takes
(`videos/dam-break/`, `videos/dam-break-9x16/`, the camera 90 m up, ~60 m over the valley floor) recorded digital
silence (−91 dB through the whole flood): the frame-exact sound pipeline ran (its frame marks aligned, error 0 ms), but
the game made no sound to record. Checked live on the same page through the recording tap: with the theater camera
held 90 m up over the flood, peak 0; 4 m over the flood water, peak 0.004 (the water beds). Two suspects: the water
beds hear only water within `waterM` 24 m of the listener (`shared/sounds/dwell.json` `ambience`, the probe's
16 m radius), so a flood seen from afar has no voice at all (there is no flood or flowing-water event sound for the
grid's moving water); and the wind bed (`height` 12–60 m, `open`) should have played up there but didn't (the probe
reads at most `BELOW_M` 40 m down: worth checking `ambience::probe` and the bed's gain with a camera that high).
**Owner should see:** a flood filmed from a high camera sounds like rushing water (and the wind up there).

**Fixed (2026-11-14, `claude/flood-sound`).** Two causes. (1) **The listener stayed at the player's body**: a placed
camera (a theater path, a cinematic take) moved the view but `Game::draw` set the audio listener, and so the ambience
probe, from the body's eye only, and the take's player stood on the land 180 m from the camera; so the wind bed read
the body's 1.6 m `height` and every placed sound was heard from there. The listener now follows the placed camera; the
probe also reads 64 m down (was 40 m), past the wind bed's full 60 m. (2) **Moving water had no voice past the beds'
~24 m**: a new hearing (`dwell-game` `rush.rs`, data `shared/sounds` `ambient.rush`) reads the current table out to
160 m, every 4th column faster than 0.15 m/s adding speed × depth × its area weighted by distance (and each
waterfall its discharge), and drives a rushing loop (`water_rush`, its loudness and brightness by the level, placed
2 m toward the flow), a `flood` bed on the river recording (a new ambience input `rush`) and a `flood_burst` once
when much water starts moving at once (the rise over 1 s at least half of what is heard). Still water adds nothing.
Red → green: `cargo test -p dwell-client --test game_local a_placed_camera_high_up_is_the_listener_and_hears_the_height`
failed on the unfixed code (the listener at the body, `[-1.0, 33.6, -0.25]` vs the camera's `[29, 102, -0.25]`) and
passes; `dwell-game` `rush::tests` (still water silent, flow near the listener heard from its side, falling off with
distance yet heard at 60–100 m, a waterfall louder, one burst at the onset and none walking up to running water, both
faces) and `dwell-sim --test scenes the_dam_break_is_heard_from_the_takes_camera` (silent before the event; level
0.11 at 3.2 s rising to 0.5 from the take's camera; one burst) are new (the old code had no hearing of the grid's
water: the take recorded −91 dB).

### 171. Realistic terrain from the air: harsh bands, straight strips and lines of terrain types (fixed in 0.65.0)

Owner, 2026-11-14 00:05, iPhone, the live site (0.64.x or 0.65.0), a Realistic world seen flying high: **"Still seeing
harsh bands of terrain types, strips, lines, etc"**. The screenshot, looking down: long, perfectly straight dark-brown
strips (dirt / red-dirt colour) a few blocks wide crossing the land in a lattice of straight lines at a few angles,
like roads; straight grey stone strips, and straight green grass strips along some of them; large patches of speckled
tan/brown/cream noise (the palette dither) with hard straight edges; rivers with straight channel edges and a stepped,
pixelated blue fringe. Suspects (orchestrator): erosion drainage lines or washes carved as straight segments; the mesa
palette's ordered blend; province or plate edges straight at this scale; biome bands following map cells. Top priority
of the 0.68 follow-up (WORK_QUEUE item 15). **Owner should see:** from the air, Realistic terrain types meet along
natural, irregular, blended edges; no straight strips, lines or lattices of dirt, stone or grass. **Fixed in 0.65.0** (the owner, 2026-11-14: "I think
that 65 does fix that issue"): reproduced natively at the owner's spot (seed 4065579781, face A, x 10472, z −3091) on
0.64.2: the lattice was the plate provinces (rocks.json `plateProvinces`), each setting a band of one stack at a fixed
width along straight plate boundaries (`rift` → `dwell:rift_fill`'s loamy dirt); 0.65 curved the boundaries, made the
settings' edges wander and mixed stacks inside them. Regression test `tests/realistic_bands.rs` (both faces, seeds 1,
7, 42, 274005646, 2741893632, 4065579781): the provinces' boundary cells on straight 1.3 km runs, 0.64.2 28.3 % (A) /
15.5 % (B), 41.9 % at the owner's spot; 0.65 0.07 % / 0.12 %. The speckle and blended edges the owner asked for next
are WORK_QUEUE item 15 (0b).

### 169. A founded town's blueprints go up around the trees standing on its site (fixed in 0.66.0)

Found recording the builders (2026-11-14), not reported: `?local=1&seed=0&fresh=1&spawn=town`, the hamlet at
(688, 7979) on face A. Founding placed the plan's blueprints on the ground as it was and the builders skip occupied
cells, so the generated trees inside the footprint stayed: a broadleaf between the well and a hut, another in front
of the second hut's door (stills `builders-end.png`). Fix, at generation (like the shrines' clear ground): each face's
generator of the server's world (`BifacialTerrain::sized`) sites the towns as the server does (`dwell-worldgen`
`towns.rs`, `TownRules::site_in` on the same `town_ground`, cached per grid cell) and places no tree, bush or boulder
whose footprint reaches a site's `TownRules::clear_box`: the box round every blueprint's structure, whichever way it
is turned, plus `towns.clearM` (4 m, `blueprints.json`, validated by `gen.mjs`), so the doors and the paths between
the buildings are clear too. Changes the terrain a seed generates: the 0.66 line. Test (both faces, red → green):
`dwell-worldgen` `tests/towns.rs` `no_tree_bush_or_boulder_stands_on_a_planned_towns_layout` (seeds 0, 1, 7, 42, the
sites within 2.5 km of the origin and seed 0's hamlet at (688, 7979); red: a pine on seed 0's town box on each face).
Owner, 2026-11-14 (asked whether "town plans will clear trees" means villagers clear them): clearing a town's ground
stays instant, at generation, for now; villagers felling the trees on a town's footprint comes later, with harvesting
(WORK_QUEUE item 57's later phases, docs/BLUEPRINTS.md §9).

### 167. Leaf faces touching a log are drawn on its bark and z-fight (fixed after 0.64.1)

Owner, 2026-11-13: "Tree leaf inside faces touching the tree log shouldn't be shown and they cause z fighting."
Cause: since WORK_QUEUE item 48 (0.55) a leaf face against a `leafFlush` log is drawn whole and flat on the cell
face, so it lay in the same plane as the log's octagon side (or cap) there, and the cutout leaves (drawn from both
sides) flickered against the bark. Fix: the flush face is drawn less the log's own faces lying on it
(`mesher/leaves.rs` `flush_holes`, `subtract`): only the corner gaps beside the octagon's chamfers are filled, nothing
coplanar with bark. The far trees' trunks draw no side toward a leaf, so they had no overlap. Tests (both faces, red →
green): `no_leaf_face_lies_on_the_bark_it_touches` (a trunk and a lying branch in leaves: no two faces of the chunk
coplanar and overlapping; red, a leaf square over the bark), `a_leaf_beside_a_log_draws_only_the_octagons_corner_gaps`,
`leaves_lie_flat_against_a_trunk` (now the square less the bark), the guard `a_far_trees_leaves_lie_on_none_of_its_bark`.
**Owner should see:** no flickering or z-fighting where leaves meet trunks and branches; the octagon's corner gaps
still closed by leaf.

### 168. A felled (lying) log's octagon is squashed: short corners, uneven sides (fixed after 0.64.1)

Owner, 2026-11-13: "Also sideways logs (after a tree is felled) octagon shape corners are shorter than when upright,
the sides aren't the same length and they should be the same." Cause: the corner cut (`crossSection.chamfer`, and
the bark `ring`) was a fraction of the cell's shorter side in metres; a log lying along x or z is two ½ m cells, so
its corners were cut by 0.29 × ½ m: sides 0.71 m and chamfers 0.21 m, against the standing log's eight 0.41 m sides.
Fix: `dwell_blocks::octagon::across_m`, the log's width across: a lying half joined to its other half measures by the
whole 1 m log (a lone ½ m cell keeps its own). Collision uses the same outline, so a felled log rests on the same
octagon. Tests (red → green): `a_log_lying_on_either_axis_ends_in_the_standing_logs_regular_octagon` (each axis: 8
equal sides, the standing log's), `a_lying_logs_bark_ring_is_the_standing_logs_width`. **Owner should see:** a felled
log's end shows the same even octagon as a standing trunk.

### 166. Red sand on humid red-desert floors cut down to the siltstone (fixed in 0.64.0)

Found 2026-11-14 by the 0.64 terrain fixes (the realistic batch's BUGS.md #162, its commit b9c0379): with the biomes
reading the blurred rain, seed 1 face A showed red sand on 2 red rock mesa floors where the climate is not arid
(e.g. (−17500, 10750)), against #134's rule. Cause: the erosion snaps a floor down to the stack's soft layer
(`Cut::Floor`), the red desert beds' siltstone, whose `cap` was `dwell:red_sand` with no `capBy`, so its treads were
red sand in any climate; latent on main, the blur moved the mesa's edge over such floors. Fix (data, `rocks.json`): the
siltstone's cap is red sandstone with `capBy` arid red sand, as the sandstone's. Test:
`tests/realistic_rocks.rs` `the_red_desert_floors_are_red_sand` (red with the seam fixes, green after).

### 164. A dead-straight, axis-aligned edge between snow and forest in a Realistic world (fixed in 0.64.0)

Owner, 2026-11-13: "This might be part of the realistic fix, but I'm seeing really sharp edges between terrain types like
this." The photo, from high up in a Realistic world on 0.61.x: a perfectly straight vertical line many km long, snow, ice
and glacier blue-white ground with lakes on the left, dense green forest and grass on the right: a data or render seam,
not a natural biome edge. **Owner should see:** no straight lines across the land between terrain types. Snow, forest,
desert and grass meet along natural, wandering edges. Causes: (1) the plate boundaries' points sat on the 500 m scan's grid lines (the cells' midpoint), so a
near-vertical or near-horizontal boundary became a polyline exactly along one grid line, up to 30 km, and every landform
and province edge along it was axis-aligned; (2) the climate's marched rain is near all or nothing cell to cell, and read
bilinearly on its 500 m grid the biomes' edges ran along the grid's rows and columns. Fix: each boundary point is the
crossing found by halving between the two cells' centres (`plates.rs` `crossing`); `climate.json` `rain.blurM` (4000 m)
low-passes the marched rain. Tests: `plate_tectonics::tests::boundaries_follow_the_plates_not_the_scans_grid` (30 000 m
axis-aligned before, under 1500 m after; under 2500 m on the 0.65 line, whose finest plate warp can put three crossings on one scan column), `tests/realistic_seams.rs` (seeds 1, 7, 42, 2741893632, both faces: a straight
biome edge 2800 m and rain steps up to 57 % per 50 m before; at most 1400 m and 11.6 % after).

### 163. Ramps back onto open air at bowl corners: sawtooth spikes (fixed in 0.64.0)

Owner, 2026-11-13: "Also we might be in process on slopes or something, but I'm noticing at the corners of bowl areas
there's these spiky edges where slopes are up against the side of other slopes. I don't mind slopes with edges exposed but
I do mind slopes that back up against open air." Seen on 0.61.7, seed 274005646, around (−11859, 263, −1617), stone: in
the dump, stone_ramp cells (facing east/north, shapes ramp/steep_lower/steep_upper) sit on diagonal contours, their high
(back) side facing air, so each shows a tall vertical back face in open air, a sawtooth along bowl corners and diagonal
slopes. **Owner should see:** bowls and diagonal slopes with no tall ramp backs standing in open air, so no sawtooth
spikes. Ramps meet higher ground at their backs; only their triangular sides may show. Cause: the notched rule (0.59–0.61 wherever the rock shaped the ground) let a ramp back onto
a column that was itself a ramp descending toward it or along it, so the ramp's high side stood over lower ground. Fix:
`ramps::top_backed_by` (`RampRule::top_backed`): a ramp keeps its facing only where the column behind its high side stands
at least its top along their shared edge (that column as its own rule shapes it, `ramps::edge_height`), else the column
is a full block; a column ends as its unchecked top or flat, and flat stands at least as high on every edge, so the check
holds whatever the neighbour becomes; steep pairs alike; the triangular sides may show. Terrain (each column's own strict
or notched rule) and the grid worlds use it, in every world. Deviation: another facing is not tried (it could expose a neighbour's back);
the column is a full block. Tests: `ramps::tests::a_bowls_corners_back_no_ramp_onto_open_air` (the notched rule: 52 of 600
bowl ramps exposed unchecked, 0 backed), `straight_slopes_keep_their_ramps`, `tests/ramp_backs.rs` (seeds 1, 7, 42,
274005646, both faces, the default and the Realistic world: 134 and 194 exposed ramps on seed 274005646's Realistic faces
unchecked, 0 after). The default world's goldens are unchanged (its strict rule never backed a ramp onto air).

### 162. Treetops missing straight below the camera 25-40 m over a forest (fixed after 0.63.16)

*Found 2026-11-13 in a GPU screenshot pass on 05925aea (test:forest seed 0, High).* 25 m over the dense stand only
flat-topped trunks were drawn under the camera; at 40 m a hole of bare trunk stubs sat below with crowns at the
frame's edges; at 80 m the canopy was whole. Confirmed in a real flight (flying up from the forest floor looking
down). Not the impostor hand-over (#927, already the eye's 3D distance): the LOD walk. A coarse LOD section's kind
comes from the terrain alone, so the level-2 section over the forest floor (only the trees' upper parts in it) was
"empty", and the walk stopped there: the streamed chunks inside it (loaded, meshed, drawable) were never shown, and the
trees there were near, so no impostor drew either. The trunks were cut at that section's floor (y 320 there). Now an
empty section on the way to the chunks around the camera (`find_covered`) is walked through to them, as a buried one
already was (`dwell-lod` `visit`). `system::tests::draws_the_streamed_chunks_inside_a_section_the_coarse_levels_call_empty`
(red on the unfixed walk: the chunks 64-80 m up not shown). The streaming report (F8) now names where the walk stopped
above a chunk (`lod.stoppedAt`), which found this.

The same pass saw the crowns cast almost no shadow on the forest floor: the missing crowns were most of that (with
them drawn, the canopy's shadow lies on the floor in the after shot); a check from the ground is still worth a look.

Owner should see: flying up over a forest and looking down, the canopy stays whole at every height (no hole of trunk
stubs below), and the canopy's shadow on the floor.

### 23. A block can't be placed against the downhill side of a ramp (fixed after 0.63.6)

*Reported 2026-11-03 (0.44.2).* "I can't place a block against the outer edge of (downhill) side of a
shallow ramp, maybe same problem with steep ramps too?" Not investigated yet: targeting a ramp's low
face, or the placement check against its shape.

**Fixed after 0.63.6.** A ramp's slope was always aimed at through its top (its normal is mostly up; a 45° one's
tie goes up too), so a place went on top of the ramp, never past its low edge, and a side face would have been
refused by the server's line of sight (a ramp has no polygon facing its low side). Now the hit also gives the side a
slope faces out through at the point met (`dwell_world::edit::slope_side`, along its normal in cell space: a ½ m
ramp's lower half faces out its low side, its upper half its top), the client places through it
(`BlockTarget::place_face`; a 1 m piece stands up from there) and breaks through the top as before, and the server
takes the slope as seen from that side (`check_block_edit`). `tests/placement.rs`
`a_place_aimed_at_a_ramps_lower_half_goes_off_its_downhill_side` and `block_interaction.rs`
`a_place_aimed_low_on_a_ramp_goes_off_its_downhill_side` (both faces; the red was a probe on the unfixed raycast:
face +Y, placed on top).

### 87. An NPC's raised vertical block leaned the blade back over its shoulder (fixed after 0.61.1)

Found fixing #86 (2026-11-12), not reported: `clip_probe` put the third-person `guard_vertical` pose's sword grip
at (0.50, 1.38, 0.33) and its tip at (0.38, 1.73, -0.45) m from the feet (right, up, ahead): the blade ~66° off
upright, its tip behind the body, where `biped_guard_vertical` meant "the blade upright ahead of the face" (a
first guess, never fitted). Fixed: the clip fitted with `clip_probe guard_vertical --item dwell:sword --body --fit
0/0.12,1.2,0.42/0.1,1.97,0.48` (grip now (0.12, 1.19, 0.43), tip (0.13, 2.04, 0.47): the fist before the chest,
the blade upright ahead of the face), and the sword's `guard.stances.vertical.blade` refitted to it, so a clash's
sparks stay on the drawn blade. Test (`clip_probe` `the_vertical_block_stands_upright_ahead_of_the_face`): red on
the old clip ("66° off upright"), green on the new; `the_raised_blades_data_is_where_the_raised_poses_draw_it`
holds the data to it. Sheets: `docs/clip_probe/guard_vertical_before.svg`, `_after.svg` (the third-person panel).

### 161. The sun's dry crust beside the lava reads nearly black (fixed after 0.63.10)

Found in the orchestrator's GPU screenshot pass on 0.63.8 (2026-11-13, shot 04c; refinement, owner: "Focus on
refinement only for now"): at a sun river head (`sunLand {river:true}`) the basalt crust by the lava was nearly black,
so #145's reflected light from home and the moon barely showed. Cause: tuning. The sun's light rig (grids.json
`dwell:sun` `light`) gave open ground facing up a luma of 0.076 (an ambient floor 0.06 and the glow 0.45, 0.4 of it
from the sky), and home and the moon at 0.9 and 0.35. Fix, data only: the floor 1.2 in a softer warm (#ffa476), the
glow 2.5, home 6.0 and the moon 2.0 (luma 0.88 facing up; the basalt ramp is very dark, #35323a); the lava's own emissive look unchanged. Test:
`grid_light::the_suns_crust_reads_as_warm_lit_rock_not_black` (both faces; red before at 0.076, green after).
Shots (before → after, `sunLand {river:true}` on the real GPU): the open crust went from black to dark basalt with its blocks' steps showing, the lava unchanged. **Owner should see:** on the sun, the crust beside the lava reads as dark, warm-lit basalt with
its blocks' form visible, brighter on the side facing home; the lava as bright as before.

### 160. Theater on a phone in portrait: the flying controls vanish while the bottom sheet is open (fixed after 0.63.10)

Same pass (01b, 390×844): the stick and Up/Down showed in landscape (beside the side sheet) and with the bottom sheet
collapsed, but a stylesheet rule hid them while it was open, so the camera couldn't be flown while setting keys.
Fix: they show with the sheet open too, riding just above its top edge (mode.ts `showTouch` sets their `bottom` from
the sheet's rect, layout.ts `touchBottomOverSheet`, open or collapsed); the sheet's 58 % cap leaves room for the
stick. Test: panel.test.ts "show above the open sheet at 390×844, their rect clear of it" (red before: the hiding
rule, no placement). **Owner should see:** on a phone in portrait, theater's stick and Up/Down sit just above the
open sheet, and flying works while the sheet is open.

### 159. Theater's recording dot is barely visible (fixed after 0.63.10)

Same pass (01d): the REC badge's dot read as a faint pink smudge on a pink pill, and it blinked out (hidden) half of
every second. Fix (style.css `.tb-rec`): a saturated red dot (#e0201a) ringed in white with a soft red glow, on a
near-white pill with a red hairline, pulsing gently between 100 % and 60 % opacity (never hidden; no pulse with
reduced motion). Test: panel.test.ts "shows a saturated red dot that stands out on its pill and never blinks out"
(the dot's red saturation, ≥ 3:1 contrast on its pill over the glass, its keyframes never hide it or go under 60 %;
red before). **Owner should see:** while a take records, a clear red dot beside REC and the timer, steady or gently
pulsing.

### 158. Villagers' skin reads cold blue-grey with the sun behind them (fixed after 0.63.8)

Found in the orchestrator's GPU screenshot pass on 0.63.8 (2026-11-13; refinement, owner: "Focus on refinement only
for now"): on a flat world at time 0.45, villagers facing the camera with the sun behind them had grey-blue faces and
arms ((160, 174, 188) on a porcelain face, #f5d7c4), though every skin tone is warm. Not the recolour (the skin
mapping is right; the same villager from behind, sunlit, is right). Cause: a body's light (`skin_key`, and the rigid
characters' `key_light`) is the light on a face looking up, its direct share shadowed at the fragment: on the side
away from the sun that left only the blue sky's hemisphere, through the ramp's cool shade (0.55, 0.58, 0.78), with no
light thrown back off the sunlit ground. Applies to every body (the player's too). Fix: a warm ground bounce for
bodies by data, shared/look/light.json `characters.bounce` (`color` #e8a878, `strength` 0.6), times the sun's light
on the open ground and the body's sky openness, added to the skinned bodies' and the rigid characters' light
(`body_bounce`). Test: `skinned::a_bodys_light_carries_the_grounds_warm_bounce` (red before: no bounce in either
body's light), and light.test.mjs's data checks. The same face now reads (211, 194, 195); a side-lit one (134, 132,
113) → (197, 158, 126). **Owner should see:** villagers (and your own body) facing you with the sun behind them keep
warm skin on the shaded side, not grey-blue.

### 157. Trees stay stippled with the camera still (fixed after 0.63.8)

Found in the same GPU pass (02a, 02b): standing still at 8 m and 32 m over `test:forest`, trees about 15–60 m off
were dithered after 3 s or more, though #154 made each tree fully near or fully its impostor once its 0.3 s fade
ends. Two distance dithers were left: (1) the impostor picked each pixel's view by the screen noise among up to four
baked views (`imp_pick`, `Config::dither`), so a tree seen between two views showed both, stippled where their
silhouettes differ, the trunk's red dotted through (the main one: it stayed with `?cards=0`); (2) the leaf cards
dissolved by distance over 24–40 m (`fadeStartM`–`fadeEndM`). Fix: (1) each impostor draws its nearest view
(`Config::nearest`, WGSL `imp_nearest`: azimuth and band each rounded), the same for every pixel; the view changes
only as the camera moves round the tree; (2) a tree's cards switch on and off with the tree in time, as its leaves
do: on nearer than `fadeStartM`, off past the middle of `fadeStartM`–`fadeEndM` (32 m) from its crown, each switch
faded over the tier's `fadeS` (render/tree_fade.rs, the map's second plane, `tree_cards_share`), dropped whole past
32 + 10 m. Left by distance on purpose: the near-eye dissolve of a leaf face within a few metres (the camera inside a
crown), and the cards with no far trees' map (`?impostors=0`, the Far trees tier `off`). Tests:
`impostors::a_tree_draws_one_view_with_no_per_pixel_dither` (red before), `impostor::a_tree_draws_its_nearest_view_…`,
`tree_fade::a_still_eye_sees_every_trees_cards_whole_or_gone` and `a_trees_cards_fade_once_in_time_…` (both faces).
**Owner should see:** standing still anywhere over or in a forest, no tree dotted or half dissolved; far trees read
as solid painted shapes.

### 165. Dynamite flings tall grass as physics pieces (fixed after 0.63.9)

Owner, 2026-11-13: "Dynamite blows up (physics) tall grass that's wrong. It should just be destroyed if the block
under it is moved or destroyed."

Cause (`dwell-sim` `Server::blast`): every non-liquid, breakable cell in the shell became a flung one-cell piece,
tall grass included, and the blast's clears used the plain `TickChanges::set`, so a plant standing on a flung or
destroyed cell just past the radius was left floating; a collapse's clears (`Server::fell`: sand falling under a
torch) did the same. Fix, a data rule (docs/EXPLOSIVES.md §3.13): an attached block (`needsSupport`, or `partOf`
one: tall grass, torches, saplings, ladders; `dwell_world::edit::attached`) is removed in a blast, never a piece,
and counts as open space; every cell a blast or a collapse clears takes the attached blocks on it
(`set_and_unsupport`); in adventure they drop as when broken. Tests (both faces, `tests/explosives.rs`): red → green
`a_blast_over_tall_grass_flings_no_grass_and_removes_it` (68 grass pieces before),
`attached_blocks_on_flung_blocks_go_and_are_not_carried`, `a_torch_on_sand_that_falls_goes_and_is_not_left_floating`
(the torch stayed floating before); `tall_grass_on_a_block_broken_by_a_tool_goes_with_it` pins the tool break (it
already worked). **Owner should see:** dynamite near grass blows away dirt and stone as pieces, while the grass on
them simply disappears — no flying grass.

### 159. The player's out-of-stamina breath sounded like a bear (fixed after 0.63.9)

Owner, 2026-11-13: "Another bug, the vocal player audio it sounds like a bear instead of a person, not sure if this is a
pitch problem or if it's the wrong sound effect, happens when you run out of stamina and maybe other related player
effects." Cause: the wrong sound effect, not the pitch. `exhausted` plays `breath_heavy`, whose samples were the pack's
`MONSTER_Exhausted_05` and `_07` (0.52.20's pick by filename, unheard): analysed, they are voiced throughout (a pitch in
30 of 39 loud frames, ~110–180 Hz) with a low spectral centroid (840–970 Hz), a creature's growling exhale, where a
person's heavy breath is mostly unvoiced noise. The pitch math was right: a sample's `pitch` is ± semitones
(`2^(s/12)`), and every player vocal sound draws ±0.5 semitone (rate 0.97–1.03). The other player vocals are the pack's
human male takes (`hurt` `GRUNT_Male_B_Hurt_Short_01–04`, `death` `GROAN_Male_Hurt_Long`, `gasp`
`GRUNT_Male_Hurt_With_Cough`, `strain` `GRUNT_Male_Subtle_Hurt`; f0 ~245–510 Hz, centroid 1.1–2.3 kHz) and stay. Fix:
the monster files are removed and the breath plays its procedural layers (two breathy noise puffs) until a human breath
is picked from the pack; a sound's samples now name their pack files (`samples.from`), whose category the test checks.
Tests: `client/src/audio/playerVoice.test.ts` (red: `dwell:breath_heavy plays MONSTER_Exhausted_05`; green after), each
player vocal event a human category and every play's rate within 0.9–1.1, and the semitones → rate math.

**Owner should hear:** when you run out of stamina (and on other player effort/hurt sounds), a human breath/grunt at a
natural pitch, not a growl. Follow-up (2026-11-13, `claude/human-breath`): the breath plays recorded human takes again,
picked by analysis (the pack has no `BREATH` category): `VOICE_MALE_Sigh_1` (unvoiced, 0.74 s, centroid ~3.7 kHz),
`GRUNT_Male_Quick` and `GRUNT_Male_Quick_Deep` (the gasp's and the strain's voice, breathy exhales, 20–36 % voiced,
centroid 2.3–2.6 kHz), ±0.5 semitone; the noise puffs stay as the fallback before they decode. Test: `playerVoice.test.ts`
"the out-of-stamina breath is a man's recorded breath" (red: `breath_heavy plays recorded samples, not only noise`;
green after). Unheard by a person yet: the owner should hear it.

Follow-up (2026-11-13, `claude/breath-sigh`): the owner heard the three previews and chose the sigh. Owner: "1, sigh is
my choice". `breath_heavy` plays only `breath-heavy-1.m4a` (`VOICE_MALE_Sigh_1`), ±0.5 semitone, same gain;
`breath-heavy-2/-3.m4a` (`GRUNT_Male_Quick`, `_Quick_Deep`) are deleted. The noise puffs stay only as the fallback
until the sigh decodes. Test: `playerVoice.test.ts` "the out-of-stamina breath is the owner's pick, the sigh alone"
(red on the three takes: `breath_heavy plays only the sigh`; green after).

**Owner should hear:** run out of stamina: one human sigh every time (a little pitch spread), never a short grunt.


### 156. A tree's shadows flip between two looks as you move (fixed after 0.63.8; the owner's GPU check outstanding)

Owner, 2026-11-13: "Also for trees the shadows seem to flip flop between two shadow types even on close trees as you
move. Where shadows cast by the tree are only below, or they're both below the tree and on top of the tree. Like the
tree is casting a shadow onto itself."

Causes (render/shadows.rs, render/mod.rs, the cutout shaders): (1) a chunk's whole cutout mesh, its trees' leaves
included, was a *plant* caster, drawn into the nearest `plantCascades` only (Low: the first of 2, out to ~20 m; High:
2 of 3, ~44 m), so past them a crown cast nothing at all, on the ground or on itself; (2) the shadow passes used the
scene's `cutout_vs`, which drops a leaf card the camera is behind (`card_dropped`'s back-cull), so which cards cast —
the crown's top cards seen from below, its far side's — changed with where the camera stood; (3) the lookup's normal
offset was 1.5 of each cascade's texels (2 cm in the near cascade, 7–26 cm in the far ones), so the near cascade
shaded the crown's top with the shadows of its cards standing a few centimetres off it and the far ones couldn't;
(4) a fragment switched cascade at the box's edge with no blend. Fix: leaves cast into every cascade (plants still
into the nearest only; `shadows::casts`, a `Part::Leaves` range); the shadow passes' own `shadow_cutout_vs` drops no
card for the camera's side; a tree's leaves look up at least `bias.leafNormalOffsetM` (0.35 m) out, the same in every
cascade (`normal_offset_m`); the outer `cascades.blendBand` (15 %) of a cascade's box blends toward the next
(`pick`, `shadow_cascades`). The choice: **no texel-scale self-shadow on a crown in any cascade** (the owner's
first look, "only below"): the coarse cascades can't draw a card's shadow on the face under it, and the owner read
the other look as the odd one; a crown still takes shadows from other trees, cliffs and its own upper crown more
than 0.35 m above a face, and the ground under it is shaded in every cascade. Tests (render/shadows.rs, a CPU model
of the maps and the lookup, both faces): `a_crowns_texel_gets_the_same_shadow_whichever_cascade_reads_it` (red
before: the crown's top 0 under a card in the near cascades, and the ground under the crown lit past
`plantCascades`), `a_cascades_edge_changes_a_fixed_receivers_shadow_by_the_blend` (red before: a step
at the edge), `a_trees_leaves_cast_into_every_cascade_and_plants_into_the_nearest`,
`a_trees_leaves_take_the_same_normal_offset_in_every_cascade`. **Owner should see:** walking and flying around
trees, their shadows (on the ground and within the canopy) stay the same, with no flip between two looks.
### 155. Flying at the moon never got closer (fixed after 0.63.6)

Owner, 2026-11-13: "Also, are you supposed to be able to fly to the moon? I tried for like 8 minutes at max speed and
couldn't get there. It didn't seem to get any closer." On the Mac (keyboard and mouse, the released build; 0.63.6 is
deployed and has #905's space flight since 0.60.14). Cause: creative flight's forward was level along the yaw
(PLAYER_CONTROLLER.md §6.7), so aiming at the moon in the sky and holding W flew level under it at 362 m/s, never
climbing out of home's slab, where far flight (#905) stays off; the moon rose overhead as the player flew. Reproduced
natively (W held, the look on the moon from home's ground: 90 s, 572 km of 597 km left, up 0 m/s) and in Chrome
(the bench's `flyAtMoon` step, real held W: 100 s, 599 km left). Now forward follows the look's pitch (`fly.follow_pitch`,
`controller::fly_direction`); Space and crouch still rise and sink. From home's ground the same flight is captured in
47.8 s natively (face B, where the moon is up at the rig's clock) and 50.4 s in Chrome. The moon's disc is drawn where
it is: it sits under the crosshair the whole way (`moon-fly`'s shots). Tests: `dwell-physics`
`forward_flies_where_the_camera_looks` (red: rose 0 m in 1 s; and its mirror run), `dwell-client`
`holding_forward_at_the_moon_from_home_reaches_it` (red: not captured in 90 s, nearest 572 329 m; green 47.8 s, no snap).
Open: the browser run counted 18 snaps (server corrections) on the way, most while far flight sped up (native lockstep:
none); not fixed here.

**Owner should see:** aim at the moon in the sky in creative flight at the top speed and hold W: the ground falls
away, the speed climbs into space, and the moon is reached in under a minute; look elsewhere to steer.

### 154. Far trees drew doubled and half faded at the hand-over, splitting as the eye flew up and down

Owner, 2026-11-13, with two screenshots: "There seems to be doubled partially faded imposters, they can't fade
slowly based on distance alone because they are obviously faded. Not sure why there's 2 and they seem to split and
combine as you fly up and down in front of them. It can be a fade transition but it shouldn't ever be partial
transitions over distance, but over time. Does that make sense?" The shots: pines at the hand-over distance drew
both the near leaves (dithered, half faded) and the impostor (dithered, half faded) at once, the two copies offset
and sliding apart and together as the camera moved up and down. WORK_QUEUE item 31.

Owner should see: flying toward and away from a forest, trees swap between near and far with a brief fade, never a
steady half-faded or doubled tree, and no copies sliding apart as you fly up and down.

**Cause:** (1) the hand-over was a blend by distance (`fromM` 48 over `fadeM` 16): every tree 48–64 m off drew
both copies, each on its share of the pixels, for as long as the eye stayed there. (2) The impostor dithered
between baked views 40° apart in elevation (0° and 40°), which see different silhouettes: from a rising eye two
crowns up to 0.55 m apart (vertically) were interleaved, their weights shifting with the height.

**Fixed (natively; the browser look a local check on a GPU):** (1) each tree is in one state, its real leaves or its
impostor, switched by its crown's distance with hysteresis (`impostors.json` `far.tiers.on` `inM` 54, `outM` 58)
and cross-faded over `fadeS` 0.3 s at each switch (client `render/tree_fade.rs`: per-tree states, a byte map of
the near share about the eye that the leaves read at their fragment and the impostor at its tree's foot, so a
tree's leaves and its impostor fade as one). Tests (both faces): `a_still_eye_sees_no_half_faded_tree_at_any_distance`,
`crossing_the_switch_fades_once_over_time`, `the_gap_between_in_and_out_keeps_a_tree_from_flickering`,
`a_crown_reads_its_trees_state_and_an_unbaked_tree_stays_real`; the old distance blend (`Far::share`, 0.5 at 56 m)
is gone and a tier naming `fadeM` fails to parse. (2) The view layout is 6 azimuths × 0°, 20°, 40°, 60° + the top
(25 views, the atlas 1.25× the bytes; the phone's 14 MB): `impostor`
`the_impostor_registers_with_the_real_crown_as_the_eye_rises` (pine and oak, the eye from 3° to 65° up) red
before (0.55 m off, overlap 0.65), 0.27 m and 0.68 after. Tried and dropped (each measured worse or no better): an
upright proxy plane per view, a depth-refined reprojection, a narrower blend between views. Left: during the
0.3 s fade the impostor is a baked seed variant, not the tree itself, so the two shapes differ for that moment.
### 153. A portal's marker floated hundreds of metres above the portal (fixed after 0.63.3)

Owner, 2026-11-13: "Another bug, Im not sure if it's because I was flying high at the time, but the portal indicator
showed up several hundred meters in the air over the portal." Cause: a seen portal's marker took its rim's loaded top,
read only within 256 m of the eye (`map_markers::ground`); flying higher, nothing was found (NaN), and the shell's
fallback chain (`markerGroundY`: the map's height, else **the player's height**) put the marker at the player's
altitude; `noteAuto` never moved a portal marker once noted, so it stayed there for good. Now `seen_portals` gives the
opening's height from the generator's shafts (`world.portals`, the same the controller's exit push uses), known from
the seed wherever the player is; an unknown height takes only the map's (provisional) or waits, never the player's; a
portal seen again at its known height corrects its marker (the saved bad ones too); a marker placed on the map over
unloaded ground is put back on its ground once the column loads, and one saved more than `regroundAboveM` (8 m,
`shared/ui/markers.json`) above its loaded ground is corrected (`regroundMarkers`). Tests: `dwell-client`
`a_portal_seen_from_far_overhead_stands_at_its_openings_height` (both faces; red: `[1.0, 10.5, NaN, 0.5]`),
`markers.test.ts` "never notes a portal at the player height while flying high over it", "corrects a saved portal
marker far above its opening when the portal is seen again", "puts placed markers back on their ground once it loads"
(red on the old code: 472 kept, `regroundMarkers` missing).

### 152. A villager's neck and jaw were another skin colour than its face and arms (fixed after 0.63.3)

Owner, 2026-11-13: "face should always match arms, etc. shouldn't have different skin colors on different skin parts."
The Peasant's skin part is modelled in two ramps (skin_fair face and arms, a skin_tan neck and jaw), and the recolour
kept a vertex's whole shade of the part's base, so the neck and jaw drew 0.83 of the tone: a second skin. Skin and
hair also came from independent random lists (a deep skin with blond hair as often as black). Now the skin and hair
come from `shared/creatures/appearance.json` (tones, each with its hair colours), and the skin part keeps only the
set's `shade` share (0.25) of the modelled shading. Tests: `dwell-client`
`every_skin_vertex_of_a_villager_draws_its_one_skin_tone` (200 villagers, every level; red at a share of 1: "skin
vertex 693 draws … x0.83"), `dwell-sim` `a_villagers_hair_always_goes_with_its_skin_tone`, `dwell-models`
`a_tone_by_hex_keeps_its_share_of_the_parts_shading`, `shared/creatures/gen.test.mjs` (bad entries by name). Left: the
coarser detail levels' part map puts a few sleeve-edge and lip vertices of other colours in the skin part; they draw
the tone at 0.86–1.0.

### 151. `dwell-sim` `items.rs` `dying_in_adventure_drops_everything_where_the_player_died` failed on main (fixed after 0.63.1)

Found 2026-11-13 (branch `claude/collision-ahead`, not caused by it: the same failure on main at 0.61.1 and after
merging main): both faces failed at `items.rs:202`, `a stack a slot: []`: `kill_player` in adventure left no loose
items at once (4 expected: the starting axe, two stacks of dirt, the sticks). Cause: the defeat kneel (WORK_QUEUE
item 55, "humans don't die") moved the drop to the stand, and the test still expected the old death drop at once.
(Numbered 142 at first, a duplicate of the first-person feet's #142.) The owner decided (2026-11-13, "Keep
everything"): a defeat drops nothing. Fixed: the stand's drop is gone (`drop_on_stand`, `drop_inventory`); the test is
now `a_defeat_in_adventure_keeps_everything_and_drops_nothing` (both faces: the inventory, held slot and wallet
exactly as before the defeat, at the shrine, no loose items), red on the old code (the axe, dirt and sticks dropped
at the stand) and green after.
### 150. The bench's `flyTo` step rejected `marginM` (fixed after 0.63.1)

Brief, 2026-11-13 (browser check on 0.60.16, seed 7, local world, M1): "the bench `flyTo` step rejects `marginM` although
`__dwell.flyTo` takes it — accept it." The step's key list (`scenarios.ts` `STEP_KEYS.flyTo`) left it out. Now accepted
for a trip to the moon (0–100 km) and passed through. Test: `scripts/scenarios.test.ts` "flies to the moon and home"
(red before: the step with `marginM: 500` failed the parse).

### 149. The moon was not drawn from near it on the home grid (fixed after 0.63.1)

Brief, 2026-11-13: "The moon was not drawn from 7–25 km out during a flyTo approach (14 calls, 1.7 k triangles, no near
mesh), possibly a side effect of 2." Partly #147: after the failed `moonLand` the player was on the home grid inside the
moon's capture sphere, not captured. There, and anywhere on the home grid inside the moon's `farM` (150 km), the moon is
its near mesh (M-5), a piece, its far disc off; the far pass's near plane (`render::far_pass_near`) moves out to 0.8 × the
eye's altitude over home's terrain, ~480 km at the moon's ~600 km, and clipped the whole mesh. On the moon grid the mesh
is drawn (the eye inside its sphere; `the_moon_up_close_is_its_surface_mesh_then_under_its_chunks`). Fixed: the near
plane also stays short of the nearest shown piece's bounding sphere (`Renderer::nearest_piece_m`). Test:
`render::tests::the_far_pass_keeps_the_moons_near_mesh_from_home_high_up` (red before: the plane at 479 km with the moon
20 km off). **Not checked in a browser** (no GPU in the cloud session): the owner's re-check of a `flyTo` approach.

### 148. A teleport far outside the disc failed silently (fixed after 0.63.1)

Brief, 2026-11-13: "Teleporting to a point far outside the disc fails silently: make it either work or fail with a
message." `__dwell.teleport` posted the move to the worker and returned true; the local core moved the player past the
rim, where no world streams (natively the server stood it on 9.5 m and the client on 6.5 m), and a point on the other
face was dropped with no word. Now `__dwell.teleport` is answered (the worker's `teleport` op, `LocalCore::
teleport_checked`) and rejects with why: past the rim ("… m from the disc's centre, past its rim (… m): no world there"),
on the other face ("a teleport keeps the face"), or the player not at home. Test: `game_local`
`a_teleport_past_the_rim_fails_with_a_message` (red before: the far point was taken).

### 147. `moonLand` from a fresh spawn never landed, and travel stuck after it (fixed after 0.63.1)

Brief, 2026-11-13: "Travel stuck after the spyglass: fresh spawn → spyglass(true, 3) → spyglass(false) → setTime →
moonLand timed out ('not standing on the moon in 60 s (grid home, chunk held false)'); after that every flyTo('home')
failed ('home's chunk … not back in 120 s'), sunLand said 'not at home', and the player ended on the moon grid ~17.7 km
up with its ground not held." Cause: not the spyglass. The dev teleport (`LocalCore::grid_land`) put the player inside
the capture sphere and left the capture to the next tick, which takes only fliers (`Server::travel_players`);
`teleportToMoon` turns flight off first, so a player who had never flown stayed on the home grid out in space
(earlier checks had flown, and won the race with the flight-off input). Then `flyTo('home')` had no trip start
(`moonLand` threw before keeping one) and fell back to the feet in space, waiting for ground there; a later flight
caught the player in the capture sphere. Fixed: the teleport carries the player onto the grid itself
(`Server::carry_onto_grid`, a transfer recorded as a capture's), and the page keeps the way home before each trip starts,
from home ground only (`moonTrip.ts` `tripStartOf`). Tests: `game_local`
`moon_land_from_a_fresh_spawn_after_the_spyglass_lands_on_the_moon` (both faces; red before: "client grid 0, server
Some(0)"), `moonTrip.test.ts` "tripStartOf".

### 146. No lava flowing on the sun (fixed after 0.63.1)

Brief, 2026-11-13: "after sunLand on face A, `d.lava('report')` gives `fields: []` and two frames 4 s apart look the
same … find why no field runs near a player standing on the sun." Two causes: the report listed home's fields only
(`Server::lava_report`), and the sun's stand point, where `sunLand` puts the player, is out of reach of the river heads'
fields (seed 7: the nearest head 390 m off on face A, its field placed but out of sight; 438 m on face B, its field
never run; a field runs only within lava.json `nearRadiusM`, 96 m, of a player). The vents were placed and run by the
rules near a head. Fixed: the report lists every grid's fields with a `grid` key (`home`, `dwell:sun`), and
`sunLand({river: true})` (bench `sunLand {river: true}`, `LocalCore::grid_land_by_river`) stands the player on dry
ground beside the river head nearest the stand point. Test: `game_local`
`by_a_sun_river_head_the_report_lists_a_running_field` (both faces, seed 7; red before: no sun field in the report),
its field's molten columns growing over 20 s.


### 145. The sun draws no terrain past its chunks and has no light but the lava's

Owner, 2026-11-13: "In addition to the moon, the sun doesn't render chunks past high detail. It needs some directional
lighting, let's make it from the earth and moon reflections." / "Sun should also be glowing generally 'due to the
lava'." As #143 on the moon; and the sun's ground is lit by home's sunlight keyframes turned into its frame (the sun
lights nothing from inside it). WORK_QUEUE items 27, 42.

**Fixed (0.63.0, natively; the browser look a local check on a GPU):** the sun's rings to its horizon as #143's;
a light rig per grid (`grids.json` `light`, `dwell-client` `grid_light.rs`): the sun `sunlit` false, lit by home and
the moon from their true directions by albedo × phase × (apparent size)², an ambient floor and its lava `glow` from
below; its own sun disc and halo not drawn there (`DayState::on_sun`). Tests (both faces): `grid_light`
`on_the_sun_the_ground_is_lit_from_home_and_the_moon` (lit side toward home, the strength by the phase),
`the_sun_glows_warm_from_below_and_the_moon_and_home_do_not`, `homes_lighting_is_unchanged`,
`on_the_moon_home_is_a_faint_fill`; `grid_lod` `on_the_sun_its_terrain_is_drawn_to_its_horizon`. Not done:
shadows from home's or the moon's light (the shadow maps follow the sun's direction); the rig lights terrain and
pieces (`lambert_lit`), not yet water or characters.

### 144. The moon's ground is ½ m steps with no ramps

Owner, 0.61, iPhone, 2026-11-13: "And moon rock should have slopes, seems to only be generating half blocks." 0.59 gave
moon dust its ramp family (HALF_HEIGHT_GRID.md §10), but the `cratered` generator (`grids.rs`
`CrateredTerrain::generate`) fills each column with full cells to its top row and never runs the §4 rule. WORK_QUEUE
item 27.

**Fixed (0.63.0, a new compatibility line: the moon's terrain changes):** a grid generator's `ramps` (`none`, `strict`,
`notched`; the moon `notched`, home's Realistic rule; HALF_HEIGHT_GRID.md §10). Red → green:
`dwell-worldgen` `tests/grids.rs` `moon_slopes_are_ramps_not_bare_half_metre_stairs` (both faces): every ½ m edge bare
before, under 1 % after (the strict rule left 36–43 %).

### 143. The moon draws no terrain past its chunks; a cratered disc in its own sky; home not in it

Owner, 0.61, iPhone, 2026-11-13: "3 things on the moon: it doesn't seem to have real LODs, can't see terrain very far in a
meaningful way. Is there a moon visible from the moon?" Screenshots: standing on the moon the ground ends at the chunk
distance in a flat pale band (M-5's coarse near mesh, under the chunks), then black sky; looking up, a cratered disc in
the starry sky; home is not drawn (M-6's drawing not built). WORK_QUEUE item 27.

**Fixed (0.63.0, natively; the browser look a local check on a GPU):** (1) the sky on the moon drew no moon disc
already (#869), but still packed the moon's halo, its water glint and its moonlight: `DayState::on_moon` zeroes them
(red → green: `grid_view` `the_moon_is_never_in_its_own_sky`, both faces, 108 moments, failed on the halo). The
cratered disc in the screenshot is most likely the **sun**: its disc is shaded by the sun world's baked crust and
cones (S-3, `sun.surface` 0.45) and goes white in space. (2) The moon's (and the sun's) terrain past the chunks:
`grids.json` `lod`, rings of the grid's real surface round the viewer out past its rim (`dwell-client` `grid_lod.rs`),
in place of M-5's identity mesh on the grid (tests: `grid_lod` on both faces, `game_local`
`the_moon_up_close_is_its_surface_mesh_then_under_its_chunks`). (3) Home in the moon's sky (M-6): home's `nearMesh`
from its world maps (`HomeFar`), drawn from the moon at its true place and size (`skyDisc` false).
### 142. Your own feet in first person seemed to float (fixed after 0.61.3)

Owner, 2026-11-13 (after #140): "Is the first person model lined up with the ground though? The feet were first
person feet that didn't line up / seemed to be floating?" Measured: your own body in first person was moved back
**whole** along its −z to keep it off the eye (`own::shift`: `back` 0.1 m, 0.4 m looking straight down), so its
soles stood 0.1–0.4 m behind where you stand: off their shadow (cast by the unmoved body where you stand), and on a
ramp or slope over or under the ground there (the old code's lowest sole was 5 cm off another player's at a level
look on a ½ m ramp, and up to ~40 cm looking down on a 1 m slope). The soles' height was right; their place was
not. In the bench (flat world, looking straight down) the drawn feet sat well behind the crosshair while the shadow's
feet met at it. Fixed (CHARACTERS.md §5.1): the body now **leans back from its soles** (`own::lean`, a shear: each
point moved back by the offset × its height ÷ the eye's), so the soles stand where you stand, on the ground and their
shadow, and the chest is still kept off the eye; a pose that still brings a vertex within `clear` (a crouch under a
lagging eye) is moved back whole as much more as clears it, and a body off its feet (lowest point 12 cm up) or in a
role that stands on nothing (swim, climb, fly) moves back whole as before. Test: `render::skinned`
`your_own_bodys_soles_stand_on_the_ground_in_first_person` (both faces; red before: "idle t 0/4, pitch 0, grade
0.5: your sole -0.049 m over the ground, another player's -0.099"): idle and walking, looking level, 60° and
straight down, on flat ground, a ½ m ramp and a 1 m slope, your lowest sole is on the ground where another player's
is (1 cm idle; walking 1 cm + 3 cm × the grade, a lifted foot leans a little), and at idle on flat ground within
2 cm of the feet. The near-camera and screen-fill sweep passes unchanged. Screenshots: bench scratch scenarios
looking down 89° and 60°, standing and walking, flat and generated terrain.

### 141. Lava expired into rock and "all just goes away" (fixed after 0.60.11)

Owner, 2026-11-13: "Another thing I observed, I think Lava needs to not just expire into rock, since it all just goes
away then, it should solidify when it stops moving, touches water, or is a source block, not while flowing." Cause: lava
cooled by time (`coolingSeconds`, faster at its edges and when thin), flowing or not, so a river's spreading margins and
its thinning sheet hardened while it still ran; lava under a quarter metre deep fills no ½ m cell, so a thin sheet
hardening left no visible rock either, and the flow seemed to vanish. Fixed by hardening by rule (VOLCANOES.md §6.6,
WORK_QUEUE item 8): flowing lava never hardens, lava at rest hardens after `restSeconds` into rock in the cells it
filled, sources and lava within `sourceKeepM` of one stay molten, water quenches any. Tests (both faces,
`crates/dwell-lava/tests/lava.rs`): the river, the tongue and the source-distance tests failed on the old code (the
channel hardened while flowing; a tongue hardened at 18 s, before a rest; a pool 1 m from a source hardened) and pass.

### 140. The player character floats a bit above the ground (scaled up, 2026-11-13)

Owner, 2026-11-13: "I think my player character is floating a bit above the ground now. We didn't talk about
scaling for the new player model. It's likely shorter and may need to be scaled up." Measured (`models.json`
`scale` 1.04): the collider rests exactly on the ground (feet 0.000 m over a flat floor, head 1.800 m, natively);
the Peasant's lowest sole is 0.0005 m over its feet at rest and −0.7 to −0.2 cm in the idle clip (−3.0 to +2.5 cm
through the walk), on every detail level, so its soles were on the ground; its whole height with the hat is
1.82 m, but its **eyes were 1.546 m over the feet, 7.3 cm under the camera's 1.62 m eye** (the body under the hat
~5 % small), which reads as a short body seen from a camera that sits above it. Side-on screenshots on the flat
world (bench `player-scale`) showed the boots touching the ground. Fixed by data: the Peasant's `scale` 1.09, so
its eyes (the decor piece's) are at 1.621 m (the hat's top 1.91 m). Test: `render::skinned`
`the_peasant_stands_on_its_soles_with_its_eyes_at_the_cameras` (both faces; red before: eyes 1.546 m): at idle
the lowest sole within 2 cm of the feet, the eyes within 3 cm of the camera's eye, your own first-person body's
soles on the same ground as another player's. The held item still sits within 0.161 m and 5.2° of the rig's hand
(`the_retargeted_hand_follows_the_rigs_hand_in_the_world`, 0.2 m bar); the first-person arm is scaled to the
rig's reach, so its fits are unchanged. Not checked: on a ramp the capsule touches the slope off its axis, so
the feet point (and the body) sits r·(1/cos θ − 1) over the slope under it (~3.5 cm on a ½ m-in-1 m ramp); a
remote body plants its feet there (`plant_feet`), your own whole body seen from a placed camera does not.

### 126. Home's sky shows on the moon (fixed 2026-11-13)

Same flight: home's blue sky and clouds show on the moon. Home's clouds were hidden off home first
(`DayState::clouds_shown`). Fixed 2026-11-13 with the sky as one layered model (owner: "Sun and moon should be
space, the same as night sky"): space is the base sky everywhere and day a layer of a grid's air (`grids.json`
`atmosphere`, none unless declared), thinning with height (DAY_NIGHT.md §15); on the moon (no air) the sky is
space at every hour, the stars out, the sun white, no fog (`DayState::airless`, `Air::SPACE`). Tests `grid_view`
`on_a_grid_without_air_day_colours_never_show` (the moon and a sun added by data),
`flying_up_from_home_the_day_layer_fades_to_space`, `homes_day_and_night_look_as_before` (both faces). Left: the
ground's ambient on the moon is still home's hemisphere light, and its sunlight follows home's keyframes.

### 139. A moon landing read 0.11–0.24 m under the ground (fixed 2026-11-13)

Owner's brief, 2026-11-13: "Landing sits slightly below the ground (groundM −0.11 m face A, −0.24 m face B after
landing): find why and fix." Cause: the report, not the landing. `__dwell.moon()`'s `groundM` measured the feet
against the moon's smooth generated height, but the ground a player stands on is the column's top cell
(`CrateredTerrain::top_row`, the height rounded to the ½ m cells), up to a quarter cell over or under it. Fixed:
`groundM` reads the column's top (`moon_probe.rs` `ground_top`). Tests: `moon_probe`
`standing_on_the_moons_ground_reads_zero` (both faces; red before: 0.12 m off), `game_local`
`the_moon_report_steers_a_flight_into_its_capture` (the landing stands within 5 cm of it, both faces).

### 138. The view turned at once at a crossing onto the moon (fixed 2026-11-13)

At a capture or release the look kept its world direction but the view's up jumped to the new grid's face up in
one frame. Now it eases upright from the view drawn before over `shared/look/motion.json` `gridCrossingRollS`
(0.6 s; `FaceFlip::cross_grid`, `grid_view::crossing_roll`), also when a snapshot's replay made the crossing,
which before did not carry the look across at all. Tests: `grid_view`
`the_crossing_roll_draws_the_view_before_then_eases_to_the_new_up`, `face_flip`
`a_grid_crossing_eases_the_view_upright_over_the_data` (both faces), `game_local`'s flight to the moon (a roll at
the capture, none after; red before: no roll at all).

### 137. Opening the inventory opened the game menu on top of it (fixed after 0.60.7)

Owner, 2026-11-13: "Opening your inventory currently opens the menu too, on top of your inventory. Which isn't correct.
Should just open your inventory and free your mouse. Closing it, should immediately lock your mouse again, same for menuz"

Cause: opening the inventory (E, the controller's inventory button, the touch bag) released the pointer lock, and the
game menu opened on any lock loss (`enableGameMenu`'s `pointerlockchange`), as for the browser's Esc. Closing the
inventory never asked for the lock again, and the big map (M) had the same menu-on-open path. Fix: one owner of which
panel is open, `client/src/ui/panels.ts` (`Panels`: playing, the inventory, the game menu, the big map; one at a time).
Opening a panel frees the mouse and a lock it freed opens nothing; a lock lost while playing (Esc, alt-tab) still opens
the menu. Closing a panel (its key, Esc, Resume, Back, the backdrop, the controller) asks for the lock from the closing
gesture; a request the browser refuses (Esc grants no user activation, the cooldown after an Esc) is retried on the next
click on the game, without opening the menu. Esc goes through the owner too (closes the open panel, else opens the
menu). Test: `client/src/ui/panels.test.ts` (fake document and pointer lock), red on the reported case (3 tests: the
inventory and the big map opened the menu) with the old rule (any lock loss opens the menu), green with the fix.

### 136. Teleported onto the moon, the ground under the player never arrives (fixed after 0.58.9)

Found by the teleport the owner asked for (2026-11-13, below #123's test): put straight onto the moon's ground, the
client never held the chunk under its feet. Cause: the server captures first and at once streams the moon's chunks
round the player, each sent once, while the client is still on home's grid; the game dropped `ChunkData` of another
grid than the one drawn. A flight in from far up hid it (the chunks round the capture point are air, and the ground
ones are asked for later). Fixed (`game.rs`): another grid's chunks are held (at most `OTHER_GRID_CHUNKS_MAX`, a
`ChunkUnload` drops them) and fed to the streamer at the crossing into it; the rest are dropped then. Test: the
teleport in `on_the_moon_its_chunks_are_drawn_and_homes_lod_meshes_dropped` (both faces): red on the unfixed code
(the moon's chunk under the player never meshed), green after.

### 134. Red sand wasn't on the red desert's floors (fixed in 0.60.0)

Browser check of 0.59 (#888) on a022b0d0, brief 2026-11-13: "Red sand isn't where the owner asked ('We need a red
brown sand for the red desert areas'): in a Realistic world (seed 42 face A around (−6000, −9000)) the red mesa floors
are red_sandstone, and the nearest red_sand surface is a small patch 23 km away at a grass edge." Cause: 0.59.0 gave
red sand to the red rock mesa preset's bands and its own stack (`dwell:red_desert_beds`), but Realistic's red mesas
are the basins' `dwell:red_beds` (plate provinces) under steppe, cold desert, meadow and forest, and the Starter's
badlands and mesa tops are sandstone treads: a rock's tread shows its `cap`, and sandstone's was red sandstone.
Orchestrator, 2026-11-13: red sand only in the red *desert*, not under forest, by a climate rule on the cap as data.
Fix: a rock's optional `capBy` (`[{"arid": "dwell:red_sand"}]` on sandstone, its `cap` red sandstone) and the
geology's `arid` (rocks.json: rain ≤ 450 mm where the world has a climate, wetness ≤ 0.3, the red rock mesa's `where`
values, and ≥ 6 °C so the tundra's and the boreal's dry ground is not desert), validated by `biomes.mjs`
`validateRocks` and read by `config.rs` for world edits. Arid red rock floors are red sand, the rest red sandstone;
the walls red sandstone everywhere. At the reported spot the steppe's and cold desert's floors are red sand, the
meadows' and forests' red sandstone. Pinned by `dwell-worldgen` `tests/realistic_rocks.rs`
`the_red_desert_floors_are_red_sand` (both faces, seeds 1, 7, 42: every flat sandstone tread is red sand where arid
and not in a forest, red sandstone otherwise; red before: 283 and 1,345 arid floors of red sandstone on seed 1),
`gen.test.mjs` (the field's validation) and `worldgen_config.rs` `a_geology_edit_reads_cap_by_and_arid`. Realistic's
golden rewritten, the Starter re-pinned, the 0.60 line raised. Follow-up: #135.

### 133. Red sand drew as the magenta and black checker (fixed in 0.60.0)

Browser check of 0.59 (#888) on a022b0d0, brief 2026-11-13: "Every red_sand cell (and likely red_sand_ramp) draws as
the magenta/black missing checker: `redSand` is baked (painterly.gen.rs) but not in the atlas layout TILE_ORDER, so
drawable() fails." Cause: the atlas layout was a hand-kept list (`dwell-mesh` `textures.rs` `TILE_ORDER`) beside the
texture set's own (`PAINTERLY_TILES`); 0.59.0 added `redSand` to the set only. The guard existed
(`every_build_state_draws_with_its_own_look`) but runs in the `mesh` check, not the `data` one the block change ran.
Fix: `TILE_ORDER` is now `PAINTERLY_TILES` (the set's order), so it can't drift; `shared/textures/gen.mjs` already
fails on a tile a block asks for that the set doesn't paint. Tests (`dwell-mesh` `lib.rs`):
`every_tile_a_block_asks_for_is_in_the_atlas_layout` (faces, `sideUnder` skirts, log hearts; red sand and its ramps
drawable) and `a_fixture_block_with_an_unpainted_tile_fails_the_atlas_guard` (the fixture's `test:glow`, by data
alone). Red before the fix: `every_build_state_draws_with_its_own_look` failed on `dwell:red_sand[flooded=false]`.

### 130. A capture or release counted as a ~600 km snap, hiding the real snaps around a moon trip (fixed after 0.58.8)

Second browser moon flight (0.58.8 on facaaaf1, seed 7, M1), brief 2026-11-13: "A grid change counts as a snap (~640 km
at each capture and release), hiding real snaps around a trip: don't count the crossing's own coordinate change as a
snap/correction." Cause: when a snapshot's grid differed from the one predicted at its ack (a capture or release the
prediction made a tick apart from the server's) and the replay ended in another grid than the present's, the
predictor (`Predictor::on_snapshot`) took the correction as 1e6 m on each axis (1 732 km) and counted a snap, however
close the two were in the world. Fixed: such a correction is measured in world coordinates, through the travel
rules' frames at the present's clock (`GridTravel::to_world`, `TravelMap`'s grid frames); only a real difference over
the snap distance counts, and the render offset is still reset at a crossing. Test `dwell-physics` `tests/predictor.rs`
`a_crossing_predicted_a_tick_apart_is_no_snap`: a server's move into a grid 600 km off at the same world point; red on
the unfixed code (1 732 051 m corrected, a snap), green after (0 m, no snap). Note: the trip's dev moves (`moonApproach`
before the capture, `placeHome` after the release) are real server moves of ~550–640 km and still count as one snap
each, as any server teleport does; read a trip's snaps net of those two.

### 129. The test tool's flight home left the player in space 2 of 4 times (fixed after 0.58.8)

Same flight: "`flyHome` calls `placeHome` as soon as the client shows the player back on the home grid, but
`place_home` checks the server, which may not have released the player yet, and answers 'not at home'; the player is
left in space, and the next `flyTo('moon')` saves that spot as 'home'." Fixed (`client/src/debug/moonTrip.ts`):
`flyHome` asks `placeHome` again every poll while the answer is "not at home", for at most `PLACE_HOME_S` (10 s), then
throws; `flyToMoon` saves its start as the trip's home only on home ground (`onHomeGround`: the home grid, the chunk
under the feet held, outside the release sphere), so a spot in space never becomes "home". Tests `moonTrip.test.ts`
"waits for the server to release the player before moving it home" and "never saves a spot in space as the next trip
home" (red on the unfixed code, green after), and "gives up when the server never releases the player".

### 123. On the moon its ground is not drawn: sky above, stars below (fixed after 0.58.4; the browser check outstanding)

Owner's first browser flight (0.58 on e4220fcd, M1, seed 7, both faces): on the moon the client held 232 chunks,
all meshed, `__dwell.voxel()` found solid cells under the feet and the target outline showed, but only 16–17 draw
calls (~1.8k triangles; home 527, 820k) were drawn: the screen was sky above and a starfield below. Cause: the
renderer draws a chunk by `Game::chunk_fade`, which asked home's LOD; while away the LOD's selection is frozen
(`update_lod` returns on another grid) and was made in home's coordinates, so the moon's grid-local chunks mostly
read "the LOD draws here" and were skipped. The native test checked chunks requested and meshed, not drawn.
Fixed: off home every chunk held is drawn in full (`chunk_fade`), and home's LOD is dropped at the crossing (#124).
Test `game_local` `on_the_moon_its_chunks_are_drawn_and_homes_lod_meshes_dropped` (both faces, LOD on): the
moon's chunk under the player and every moon chunk meshed are drawn; red on the unfixed code (the chunk under the
player not drawn), green after.

### 124. Mesh memory grows across moon trips: home's LOD meshes kept while away (fixed after 0.58.4)

Same flight: mesh memory 44 MB on the first moon visit, 164 MB back home, 256 MB on the second visit with still 232
moon chunks. Cause: at the crossing the chunks were dropped (`ChunkStreamer::unload_all`) but home's LOD sections
stayed uploaded, only hidden. Fixed: `LodSystem::drop_all` (every section's mesh off the view, the selection and
fades cleared; the index, bounds and jobs in flight kept), called at each crossing (`Game::follow_grid`); back home
the LOD builds again from the root. Same test: no section held at the capture or on the moon (red: 57 held), and
home's sections meshed and shown again after the release.

### 125. Snaps at the moon's capture and release (fixed after 0.58.4; the browser check outstanding)

Same flight: after the face A landing 2 snaps + 1 reset (the dev move's snap and the join's reset, and one more:
last correction 34 m); the face B trip 3 → 11 snaps (last 18.7 m). Cause: the predictor carries the player at
its guess of the server tick an input runs in (the latest snapshot's `server_tick − 1 − ack`); with uneven frames
and a laggy link the server runs it a few ticks off, and the carry turns positions with the moon's frame at that
other moment of its ~1 km/s orbit (~17 m a tick: 34 m is 2 ticks, 18.7 m one). Natively the rig ran in lock-step
and showed none. Fixed (`dwell-physics` `predictor.rs`): for `CARRY_WINDOW` inputs after a carry a correction up to
the grids' relative speed × `CARRY_SLIP_TICKS` (8) ticks is smoothed out (the 0.1 s display offset) instead of
snapped. Test `game_local` `a_moon_trip_on_a_jittery_device_makes_no_snap` (both faces: 6 ticks of latency, every
7th frame 4 ticks): no snap through the capture, descent, landing and release; red on the unfixed code (a 45–93 m
correction snapped at the first snapshot on the moon), green after.
### 119. Zoomed out to the whole disc, the big map shows no shrines and no cluster counts (fixed after 0.58.4)

Owner's browser check of #115 (2026-11-13, M1 GPU, seed 0): zoomed fully out (the whole disc, a 20 km scale bar) no
shrine icons or counts appeared at all after ~5 s; a level in (500 m) ~9 separate icons. Cause: the cutoff
`minSpacingPx` (16 px) hid every shrine where the 2 km grid draws under it on screen, and the whole disc draws it
~12 px apart. Fixed: the cutoff is gone (`shrines.json` `map`, `gen.mjs`); at every zoom the shrines are clustered
with counts (`shrineIcons`, `clusterShrines`). In adventure only explored ground's shrines count (a fresh world shows
those near the spawn); creative shows all. Test `mapShrines.test.ts` "zoomed out to the whole disc, shows them as
clusters with counts": red before (no icons), green after.

### 120. The big map's zoom jumps 20 m → 500 m → 20 km (fixed after 0.58.4)

Same check: the zoom buttons stepped one tile level a press (spans 128 m, 3.6 km, 100 km: ×28 a step). Fixed: zoom
stops about `bigMap.zoomRatio` (2, `shared/ui/map.json`) apart, each level's span an exact stop and the stops between
spaced geometrically (`zoomStops`, 11 today); a stop is drawn with the closest level whose span holds it
(`levelForSpan`), so no level is drawn wider than before. The buttons, keys, wheel (a notch a stop), pinch and
controller all step a stop. Test `minimap.test.ts` "zooms in steps of about 2×": red before (a ×27.95 step), green after.

### 121. After "Center on me" and a zoom, the player's arrow is off the view (fixed after 0.58.4)

Same check. Cause: the wheel zoomed about the cursor, and zooming out to the whole disc recentred the view on the world,
so zooming back in was about the world's centre. Fixed: opened or after "Center on me", until dragged, the map is
centred on the player (`BigMapState.centred`) and every zoom (buttons, keys, wheel, pinch, controller) keeps them in
the middle; the whole disc still shows centred on the world, and zooming in from it returns to the player. Test
`minimap.test.ts` "after Center on me every zoom keeps the player in the middle" (both faces): red before (the player
9.7 km off the middle), green after.

### 122. The marker picker shows Delete for a marker not yet saved (fixed after 0.58.4)

Same check. Cause: the picker set `hidden` on Delete for a new marker, but `#world-map .map-button`'s
`display: inline-flex` overrode the `[hidden]` attribute. Fixed: `#world-map .map-button[hidden] { display: none }`
(`style.css`), so a new marker shows Save and Cancel only. Test `markers.test.ts` "a hidden map button is display:
none": red before (no such rule), green after.

### 115. Zoomed out, the big map's shrines are a dense glowing block in a square patch (fixed after 0.58.2)

Found in a browser screenshot pass of the map markers and shrines (2026-11-13; a 4× world and a Realistic world):
zoomed out, shrine icons are drawn only in a square patch round the view's centre, a dense block of overlapping
glowing icons. Cause: the big map asked the crate for the shrine cells within at most 4 of the centre's (`cellsFor`,
an 18 km square) and drew every icon at its spot whatever the zoom. Fixed (`mapShrines.ts`): every shrine cell on
the visible map and on the disc (`shrineCellsIn`; in adventure only those with explored ground, `ShrineSites`),
new cells sited within `siteMsPerDraw` ms a draw and the rest the next draws; icons nearer than `clusterPx` on
screen merged into one with a count (`clusterShrines`); none drawn when the 2 km grid is under `minSpacingPx` on
screen (shrines.json `map`, validated). Tests `mapShrines.test.ts` (the whole view's cells, clustering without
overlap, the zoom, the budget): red on the unfixed code (the functions missing, `cellsFor` capped at 4), green after.

### 116. Standing on the spawn, its waypoint reads "1 m" stuck to the top of the screen (fixed after 0.58.2)

Same pass: the spawn's auto marker's waypoint shows "1 m" pinned to the top screen edge while standing on it. Cause:
the waypoint's spot (1.5 m over the feet) is at the eye, so its projection had no direction and was edge-clamped.
Fixed: a marker within `world.hideWithinM` (4 m, `markers.json`) of the eye or across the ground (so one at or
under the camera) shows no waypoint (`waypointShown`). Test `markers.test.ts` "a waypoint at or under the camera":
red before (no `hideWithinM`), green after.

### 117. No pin at the clicked spot while the marker picker is open (fixed after 0.58.2)

Same pass: a click on the big map opens the picker for a new marker, but nothing marks where it will go until it is
saved. Fixed: a pending pin (the picker's current icon and colour, ringed) at the clicked spot until it is saved or
cancelled (`bigMapPins`, the picker's `look` and `onChange`). Test `markers.test.ts` "the big map pins": red before
(no pending pin), green after.

### 118. New world → More options repeats World type, Seed and Spawn, without a Realistic choice (fixed after 0.58.2)

Same pass: More options (Play advanced's panel) repeats the form's World type, Seed and Spawn, and its World type
has no Realistic. Fixed: More options shows Play advanced's fields less the form's (`moreOptionsFields`,
`NEW_WORLD_FORM_PARAMS`); its Play takes the Type or World (Realistic as `worldgen`, with its Sky), Seed and Spawn
from the form above (`moreOptionsRoute`), so each field has one source. Test `mainMenu.test.ts` "New world → More
options": red before (the functions missing), green after.

### 113. First-person recordings show the block-target box; no dev toggle hides it (fixed after 0.57.4)

Found recording showcase video 2 (water, 2026-11-12): wading in off seed 7's beach, the thin black box round the
targeted cell (the sand under shallow water, within reach) draws in the first-person frames, over the water and the
caustics. Hiding the DOM HUD doesn't remove it, and `d.setView` has no option for it. Suspect: the target box is
drawn by the renderer, not the DOM HUD. Wanted: a dev/theater switch (e.g. `d.setView({ target: false })`, or off
whenever the theater HUD is off) so clean first-person takes have no box.
Fixed: a dev view switch, `__dwell.setView({ targetOutline: false })` (`Client.setTargetOutline`, the game's
`show_outline`): the block stays targeted, its outline isn't drawn. The water manifest's shots set it.
`game_local.rs` `the_target_outline_can_be_hidden_for_recordings`: red with the switch ignored ("but not
outlined"), green with it.

### 114. The starter world's terrain pin failed on main since the 0.55 line (fixed after 0.56.4)

Reported by two sessions, 2026-11-13: `cargo test --release -p dwell-worldgen --test starter_memory`
`the_starter_worlds_terrain_is_unchanged` fails on main (already at 0.55.21). Not a terrain change: bisecting the
first-parent merges from #841 to #868 natively, every one hashes the starter to the same values, as does the 0.55
line's own commit (58f72da, "the starter pin regenerated for both together"). Its combined pin never matched the
code it was committed with, while each branch's own pin (#834's f53b86d, #838's 0416b7b) passes at its commit. So
no merge since changed 1× or the starter (#861's big-world terrain and #868's Realistic stepping leave it as is),
and the 0.55 line has shipped this terrain since 0.55.0. Fixed by re-pinning to the hashes those builds generate
(`5e9869d57483a3a3`, `a55324f4fdc776e2`); red at main, green after; the worldgen goldens pass unchanged.

### 112. Slopes show no mark when hit with a tool, though they break (fixed after 0.55.13)

Owner, 2026-11-12: "Slopes aren't affected visually by tools when hit, though they do break." A ½ m stored ramp
(`dwell:dirt_ramp`, `dwell:stone_ramp`, …; HALF_HEIGHT_GRID.md) takes damage and breaks by the bite rule (#794,
BLOCK_DAMAGE.md §10, a ramp's volume ½), but the mesher carved only full cubes: `mesh_cells` left a damaged cell
of `Shape::Shaped` out of the struck faces and `shaped_voxel` drew it whole, so no carved bite, crack overlay or
hit look showed on it. Repro: dig a slope with a shovel or pickaxe; the slope stays smooth until it breaks. Fixed (BLOCK_DAMAGE.md §6.5, `mesher/ramp_damage.rs`): a
damaged ramp's planes (the slope's two triangles merged) are carved where the hit point lies by the bite rule's
volume, kept inside the solid and watertight at the planes' edges, and cracked once staged; a face-B chunk's damaged
cell now turns its state over with the chunk (it never matched a mirrored ramp). Tests (`ramp_damage_tests.rs`, both
faces): the carved volume k × ½ × V ÷ n, the slope carved where struck, the mesh closed, cracks staged, a fixture
look by data alone; red on the unfixed mesher (8 triangles, nothing carved, no cracks), green after.

### 111. A tool hit lands on the block clicked, not the one aimed at when the swing connects (fixed after 0.55.11)

Owner, 2026-11-12: "I've noticed on tool hits they don't check where they're aimed at hit time, if I click on a
block, and move my cursor to aim at the block below it, I'll see and hear the tool hit, but it won't be on the
block I'm aiming at, it'll be the one I clicked on first before the hit played." Earlier decisions (WORK_QUEUE
items 17, 25): marks at the swing's contact, wear only on a hit, a held swing "each swing hitting what is targeted
then". Cause: the pickaxe's and shovel's `BlockEditRequest` named its cell at the click; the server landed that
cell `contactS` later and the client's sound and chips played at it.
**Fix:** the hit is aimed and sent at the contact, and the server lands it on arrival (capability
`hits.at_contact`; docs/BLOCK_DAMAGE.md §11). Tests: `dwell-client` `game_local`
`a_pickaxe_hit_lands_on_what_is_aimed_at_its_contact_not_the_block_clicked`, `…aimed_at_air…_is_a_miss`,
`a_held_pickaxe_swing_strikes_what_is_aimed_at_each_contact`; `dwell-sim` `damage`
`a_hit_sent_at_its_contact_lands_on_arrival_checked_from_the_eye_then` (both faces); red → green.
### 110. Some sound effects sound like they come from right behind your head (fixed; the listening check is the owner's)

Owner, 2026-11-12: "I think the sound 'source' direction might be the issue with some of our sound effects. They
sound like they're coming from right behind your head. Are we using 2D sound?" The engine is 3D: positioned sounds go
through a PannerNode (HRTF on desktop, equal-power on mobile; inverse distance, ref 2 m), the listener at the camera
(`setListener(position, forward, up)`). Suspects: the listener's forward/up not matching the camera in world space
(a sign or axis swap, face B's frame, or forward sent face-local while positions are world), which mirrors front and
back; the player's own sounds (footsteps at the feet, swings, the held tool, breaking at the target, the swim
strokes) positioned at or just behind/below the head, where HRTF puts them behind or inside the head; positions
lagging a frame behind a moving listener.
Then (owner, more precisely): "Like footsteps sound like they're in your ears." So your own footsteps should sound
grounded — from below and slightly ahead (at the feet, ~1.6 m under the ear), with a touch of the room, not dry and
centred in the head; positioned at the feet in front of the body rather than made non-positional, and never flipping
behind the head when looking up or down.

**Cause.** Not the listener: its forward and up are the drawn camera's, in the world frame the sounds are placed in,
on both faces (checked: `dwell-client` game.rs `the_listener_hears_ahead_ahead_and_right_right`, a sound 5 m ahead
heard at −z, one to the player's right at +x, the listener's right the view's, at pitch 0 and ±45°, faces A and B).
The game sends the local player's own sounds without a position (`at` none), and the shell played them dry and
unpanned at the ear (the footsteps ±0.12 stereo pan): a mono sound straight into both ears is heard inside the head.
Hits and breaks were already at the block, other players' and creatures' sounds at them.

**Fix.** Own sounds are placed round the ear by data (AUDIO.md §5a): each event names a placement in
`shared/sounds` `self` — `feet` (1.5 m under the ear, 0.6 m ahead, steps alternating 0.15 m left and right, 0.08 to
the room), `body` (swim strokes, climbing, water in and out, crouch, sprint, a wall hit), `hand` (the held tool, the
axe's swish, a break or hit without a point: 0.3 m to the right) — in the listener's own frame, so looking up or
down never moves them behind the head; an event without one (a gasp, a hurt: your own voice) stays at the ear. A
slide's loop follows the ear. The listener is now set before the frame's sounds are played (it lagged a frame). The
validator refuses a placement behind the head. Tests: `client/src/audio/listener.test.ts` (the listener frame and the
feet below and ahead of the ears at pitch 0 and ±45° on both faces; own sounds take the self path, a remote step
keeps its feet; red before: the own steps played at the ear with pan ±0.12, the slide's loop at the origin);
`dwell-game` sound.rs `own_footsteps_go_to_the_ear_and_anothers_sound_at_its_feet` (both faces),
`our_hit_on_a_block_sounds_at_the_block`; game.rs `a_struck_point_sounds_inside_the_struck_cell`. The owner's listening
check (headphones: footsteps from the ground ahead, the tool to the right) is outstanding.

### 109. In a big world the client won't place a block past 50 km from the centre (fixed after 0.55.9)

Found 2026-11-12 fixing #108 (not reproduced in game): `dwell-game` `block_interaction.rs` drops a Place outside
the build volume before sending it, testing `inside_build_volume`, the 1× build's (50 km), not the world's
(`WorldBounds::volume`). In a 4×–10× world, where the spawn is often past 50 km, placing would do nothing while
breaking works. Fix: give the block interaction the world's volume (`Game::set_world`), with a 4× test.

Cause, wider than the Place: every edit check took the 1× bounds. The client's Place pre-check
(`BlockInteraction::act`), the region tools' and the drag's box checks and the brush's aim (`region::box_in_world`),
and the shared checks the server and the client's prediction both run (`edit::check_block_edit`,
`edit_writes_all`, `unsupported_after`, `region::check_region_edit`) all tested `inside_build_volume` and
`inside_world_disc`, the 50 km disc and sphere. So past 50 km the server refused every Place as `OutOfWorld` too
(a Break has no bounds test, so it worked). Fixed: the world's bounds go with its voxels (`VoxelWorld::bounds`,
set by the server from its size and by the client's `Game::set_world`), the edit checks read them
(`WorldBounds::contains_cell`, `region::box_in_world_of`, which replaces the 1× `box_in_world`), and
`Game::set_world` hands them to the block interaction (`set_world`), the region tools and the drag
(`DragWorld::bounds`). Left at 1× on purpose: the flat test world's generator and LOD (its ground is the 1× disc's),
test fixtures, and the shaders' and fog's `WORLD_RADIUS` readers (BIG_MAP.md M3).

Tests (both faces; red on main, green after): `dwell-sim` `tests/big_world_edits.rs`
`a_4x_and_a_10x_world_take_edits_60_and_200_km_out` (a player at 60 km and 199.5 km in a 4× world, 60 km and
200 km in a 10×, places a stone and breaks it, the server applying both; red: "4x: the place at 60000 m: left
(OutOfWorld, 0)") and `a_1x_world_still_refuses_a_place_past_its_rim` (green before and after);
`dwell-game` `places_and_breaks_past_50_km_in_a_big_world` (the client sends the Place and the Break at the same
spots, and no Place past a 1× world's rim; red with the 1× check: "4x: no Place sent at 60000 m"); the 2× client
test in `game_local.rs` checks `Game::set_world` gave the bounds to the interaction, the region tools and the
prediction's world.

### 106. Trees look like sticks (fixed after 0.55.2)

Owner, 2026-11-12 (on a release after the blocked stretch, ~60 versions newer than the last they played): "What
happened to the trees, they just look like sticks?" Suspects, all from today: the far-tree impostors (#797) — the
near crowns fade out from 48 m and hand over to the impostors, but the trunks don't (they show under them), so if
the impostors don't draw (atlas bake not finished/failed, the Far trees tier, a CPU adapter, a shader error) or draw
too faint, every tree past ~48 m is a bare trunk; the faded-plant drop (#773/#784) dropping whole cutout chunks;
the leaf-card face-B packed-normal change (#799).
Then (owner's screenshot, 0.54.204, a grassy hill of pines): every tree past ~50–60 m is a bare dark trunk; the
nearest trees are leafy but already dithered; no impostor crowns anywhere. So the near crowns are dropped past the
hand-over (`card_dropped`: leaf faces past `far_trees.x + .y + 2` when `frame.far_trees.w` is set) while the
impostors draw nothing. The leaves must not fade out unless the impostors for those trees actually draw (atlas
uploaded, the tile's instances in), and why the impostors draw nothing on the release needs finding.
Then (local GPU check, test:starter seed 0, High): past ~48 m (at 80 and 150 m) most trees are thin trunks with
small, faint crowns, so the impostors do draw, but too small/faint; `?impostors=0` brings back the full crowns at
40–150 m; at 300 m both look alike.
**Gate (claude/tree-sticks):** the frame's hand-over (`impostors::drawn`) is the tier's only once the impostors are
ready about the eye (`impostors::ready`: every atlas layer baked, every tile within `fromM + fadeM + 64` m in, at
least one tree there); until then the near crowns draw to the full-detail distance, chunk cutouts aren't cut and the
LOD sections keep their trees (`render/mod.rs` `the_near_crowns_and_lod_trees_stay_until_the_impostors_are_ready`,
red on main → green). `__dwell.impostors()` reads out ready, layers baked, tiles, instances, drawn and the last
upload error (a layer of the wrong size used to be dropped silently). **Root cause still open:** the bake matches
the real trees (radius and side area within ~10–30% for every species' wild trees), and a CPU emulation of
`imp_fs`'s sampling (quad point, per-pixel view dither, texel) covers 1.02× the real crown's side silhouette with
0.80 overlap (`dwell-worldgen` `crown_match`), so the shrinkage is on the GPU path not emulated: the vertex stage
(layer spheres from the layer buffer, the instance foot), MSAA sample masks, lighting/fog darkening the crowns, or
the near trunks with the dropped crowns. Next: a local GPU session reads `__dwell.impostors()` on the release and
on test:starter, and screenshots `?impostors=1` with the near trees hidden.

**Cause (found on the M1's GPU, 0.55.2, test:starter seed 0, High, `__dwell.impostorDebug`):** two things, neither in
the bake or the sampling. (1) **Depth:** the impostor quad stood at its bounding sphere's centre, but the near tree's
logs stay drawn past the hand-over (only its leaves drop), so its trunk and branches, in front of that plane, won the
depth test over the crown: every far tree showed its branch fork as dark "T"s across a flattened crown, the "sticks".
The quads were the right size and place (debug 1, solid quads) and the alpha-tested silhouettes were full crowns
(debug 2, solid silhouettes). (2) **Shading:** a leaf texel was lit as open sky (`open_light()`, ambient 1) with the
palette's leaf colour, so the crowns came out lighter than the near crowns (which take baked sky light, corner
occlusion and the darker painted tile), about the grass's colour behind them: the "faint". **Fix:** the quad is moved
to its sphere's near side, scaled toward the eye so it covers the same pixels (`impostors::near_side`, WGSL
`imp_near_side`; `the_quad_stands_in_front_of_everything_in_its_sphere`, red with the quad at the centre, green
after), and leaf texels take `impostors.json` `leafShade` (ambient 0.6, albedo x 0.8, fitted against
`?impostors=0`). Before / after / `?impostors=0` shots at 50-200 m: the crowns match the full-detail ones in size,
density and colour, no branch forks. `__dwell.impostorDebug(mode, ambient?, albedo?)` stays as the debug view
(DEV_TOOLS.md).
### 107. In the browser a player dropped into a portal doesn't come out beside face B's hole (fixed after 0.55.5)

Found recording showcase #1 v3 (2026-11-12, 0.54.205's tree). Seed 7's portal (`?fresh=1&seed=7&spawn=portal`,
axis 1779.5, 20690.5; `top` A 51.0, B 44.5): walked in on the diagonal (yaw 45) and dropped, the player rises ~12 m
out of face B's hole (feet to y −56.3), gets no sideways push, falls straight back and swings on; on the return the
push **does** act on face A (lands ~6.7 m from the axis on face A's ground). 5 of 5 browser drops the same, with and
without the theater camera, with the look held at yaw 45 or let go after the crossing, from yaw 45 or 135. Natively
the same shaft works: `drop_in` (`crates/dwell-physics/tests/portal_exit.rs`) on seed 7's nearest shaft from face A
lands on face B 5.96 m from the axis after one crossing. Suspects: something in the browser path on face B only —
the look the client sends after the crossing (`look_yaw`), the client's prediction against the local server, or
the input after the face change. Repro to start from: the take script
`.claude/skills/record/paths/bifacial-v3/portaltake.js` (`{"noCam": true}` logs the drop, the apex and where it
ends).

**Cause:** not the face or the look (the yaw crosses unchanged, the browser's local server and the prediction both
hold the shafts). The take *walked* in: with the walk's momentum the body fell into the shaft wall's corner on the
diagonal (1.29 m out on each axis) and rose against it, and the push acted only **under** the opening, inside the
shaft, along the facing (yaw 45): straight into that wall, which took it all. `drop_in` starts on the axis, so it
never met the wall. On face A's return the body had drifted where its facing had room. **Fix:** the push acts in the
`exit.depth` m **over** the opening (clear of every wall), on a body that passed the opening at `minRise` or more
(`rise² + 2g·(feet − top)`, stateless; a jump from the rim never qualifies). Tests, red before and green after:
`bug_107_a_player_who_walks_into_a_portal_lands_beside_the_far_hole` (`crates/dwell-client/tests/game_local.rs`: the
take's walk-in on seed 7 through `LocalCore`, the session and the game's prediction; the rig now calls
`Game::set_world` for every size, as the web app does) and
`a_player_who_falls_against_the_shafts_wall_still_lands_beside_the_far_hole` (`portal_exit.rs`, both faces). The
browser check is left for the next video take.

### 108. Worlds bigger than 2× stop drawing terrain past a stepped edge (it's there to walk on) (fixed after 0.54.215)

Owner, 2026-11-12 (two screenshots, a >2× world from the air): "worlds bigger than 2x seem to give up loading
chunks at some point, and just cutoff. The full minimap shows the whole world, and the terrain is playable. It just
doesn't show up. It even has collision on the chunks that didn't load in." The far ground ends in a jagged edge of
square steps (LOD section boundaries) with open sea/sky beyond, while the map has land there and walking onto it
collides. So the server/collision side has the chunks; the client's drawing (LOD sections and/or near meshes) stops.
Suspects: the LOD tree's root/levels or a section budget sized for 1×–2× (a fixed max section count, a memory cap,
an f32 coordinate or index overflow in section keys at large radius), the LOD's bounds tied to the 50 km radius, or
the client's mesh budget (BUGS #76, memory at big sizes) silently refusing new sections.

Owner, 2026-11-12, adding: "Sizes 8x and 10x for the map spawn you in the void where there's no terrain only
collision." So at 8× and 10× even the chunks round the spawn didn't draw.

Cause: one test of "is this section in the world" left at the 1× disc. The LOD's `classify` and the worker's
generator (`BifacialTerrain::generate_lod`) both judged a section by `lod::kind_from_bounds`, which starts with
`in_world(c)`, the build's 50 km disc and volume, not the world's. Every section past 50 km from the centre was
classified Empty at any size, so the far ground stopped at the 50 km circle, drawn in the coarse sections' squares
(the stepped edge). The streamed chunks are only drawn where the LOD reaches their level-1 section, and an empty
section is never descended into, so at 8× and 10× (spawns 50 km+ out) the spawn's own chunks never showed, though
the server sent them and the controller collided with them. Not a budget or a cap: the cache, the levels (the root
holds 10×, M1) and the section keys were fine. The fix classifies in the world's bounds:
`lod::kind_from_bounds_of(c, bounds, world)` (`LodSystem::classify` with `set_world`'s bounds, `generate_lod` with
the terrain's). The dev report also took the 1× volume (`streamingReport`'s near ring read `outsideVolume` there).
`__dwell.debug().lod` gains `wanted`, `built`, `drawnTotal`, `empty` and `evicted` (dropped by the cache budget).

Tests (red on main, green after; both faces): `dwell-lod` `a_4x_world_s_lod_tiles_the_view_out_to_60_km_with_no_holes`
and its 10× twin (a camera 300 m up three quarters of the way to the rim: every ground column out to 60 km is drawn
by exactly one level and none by an empty leaf; the cache and the view's sections within the budget; red: "the
ground 0 m out … drawn by 0 leaves, 1 empty"), `an_8x_world_draws_the_chunks_round_a_far_out_player` and its 10×
twin (every ground chunk within the 48 m full-detail distance drawn; red: "not drawn"); `dwell-worldgen`
`tests/world_size.rs` `an_8x_world_s_spawn_ground_is_drawn_at_every_lod_level` and its 10× twin (the real 8×/10×
spawn's sections at levels 1–8 classify and generate as content; red at `generate_lod`: Empty). Outstanding: the
owner's look in the browser (no GPU in the cloud session); BIG_MAP.md M3 (f32 world coordinates in the shaders, ~3 cm
steps at 500 km) is unchanged.

### 102. A bright horizontal band in face B's sky seen from beyond the rim (fixed after 0.54.191)

Found 2026-11-12 with #101's camera, clouds off: a soft white-grey band a few degrees wide crosses the whole frame
below the disc (in face B's half of the sky, between the disc and the stars), and stays there while the camera
pushes in, orbits and rises; from under face B it shows below the disc the same way. It reads as a glow stripe
that isn't anything in the world: likely face B's sky horizon/haze glow drawn at its own horizon for a camera far
outside the disc. Cosmetic; it shows in every far shot of the outline.

Cause: the atmosphere's limb (`atmosphere.json`: the horizon's colour gathered into a band `limbWidthDeg` wide at
`−atan(height / limbDistanceM)`, the rim as seen from over the disc), drawn for any viewer above the atmosphere's
base wherever it was: 11 km up it sits at −12.4°, under the disc, in both the eye's sky and the other face's (whose
limb, flipped into its frame, lands on the same rows). Out past the rim there is no world to make one. Fixed: the
limb fades out for a viewer past the rim over `limbFadeM` (10 km; `Atmosphere::limb_weight`, `Air::limb_weight`,
`DaySky.space.z`, the renderer's `day_in_air` with the eye's distance from the axis); over the disc it is as before.
Test (`lib.rs`, both faces): `no_bright_band_under_the_disc_from_far_past_the_rim` — the sky across the rows 2–22°
below the horizon from the reported view has no row brighter than the rows 2° either side (red before: "a band at
11° below the horizon: 0.479 over 0.446"), the limb still there for an eye over the disc, and the sky above the
horizon unchanged. The look is still to be checked on the Mac.

### 101. Clouds draw in the void beyond the world's rim, under a far camera (fixed after 0.54.191)

Found 2026-11-12 recording the bifacial showcase (seed 7, a theater camera 140 km from the centre, 11 km up,
looking at the disc, time 0.29). With clouds on, a cloud layer fills the void below the camera out there, where
there is no world: on **Low** (the 2D deck) a flat sheet of hard-edged white blotches from the frame's bottom to the
horizon; on **High** (volumetric) rows of tall, thin grey spires with noisy, jagged edges — "crazy triangles" from a
distance — standing in front of the stars. Neither tier draws anything visible over the island itself from there.
At 120 km out and 3 km up the camera sits inside the layer and the frame is a wall of grey smears. The clouds seem
to be a layer around the camera, not clipped to the disc (or to its face's sky). Off, the frame is clean. Expected:
no clouds beyond the rim (a cloud field bounded by the disc, fading out at the edge). Stills: the bifacial v2
deliverables (`outline_clouds_off/low/high.png`). Showcase work uses clouds off meanwhile.

Cause: the deck (a sphere under the eye) and the volume's march (out to `volume.maxDistanceM` along the ray) were
both a layer round the eye, with nothing tying them to the world; from 140 km out the deck's horizon (~86 km) and
the march's 22 km reach all lay in the void, so the clouds drew there and none over the island. Fixed: both are
masked to the world's radius (its size's, `Renderer::set_world_radius` at the join) plus `deck.rimMarginM` (2 km)
from the disc's axis, fading out over the last `deck.rimFadeM` (6 km) — the frame's `cloud_disc` uniform,
`dwell_cloud_rim` on the deck's hit and on each march sample's cover, and `cloud_rim_span` cutting the march to the
part of the ray over the disc, so a far eye's march takes no samples. The eye-in-cloud fog is masked the same way.
The density function is untouched (#100). Tests (`clouds.rs` `rim_tests`, both faces, the CPU twins `rim_cover` /
`rim_span`): `a_far_eye_sees_no_deck_beyond_the_rim` and `a_far_eye_marches_nothing_in_the_void` (red with the mask
off: cloud 88.9 km from the axis), `over_the_island_the_clouds_are_as_before`, and
`the_shader_masks_the_deck_and_the_march_by_the_rim`. The look from the showcase's camera is still to be checked on
the Mac (cloud sessions have no GPU).

### 105. The "no" sound for clicking at nothing is too loud and jarring (fixed after 0.54.205)

Owner, 2026-11-12: "The 'no' sound effect for clicking when nothing is there is way to loud and jarring and generally
a bad sound effect for it. Read the names and waveform to find a good one from our package." The `deny` sound (Break
or Place with nothing targeted) played Universal Sound FX's `UI_Error_Tone_01`: a 0.18 s buzzy error tone peaking at
−0.5 dBFS, at sample gain 0.4 (~−8.5 dBFS as played). Fix: candidates picked by name (UI clicks and taps, errors,
denied notifications, toggles, subtle thuds and knocks) and measured (duration, peak, RMS, attack, spectral centroid,
energy above 2 kHz); the pick is `UI_Click_Tap_Knock_Subtle_Darker`, a dull 30 ms knock (centroid ~260 Hz, no
energy above 2 kHz, peak −6.1 dBFS) at gain 0.2 with ±1 semitone: ~12 dB under the old tone's peak, ~16 dB under its
loudness. The procedural fallback's gain went from 0.879 to 0.3. Test: samples.test.ts "keeps the deny sound soft"
(red on the old data, green on the new).

### 104. Swimming underwater sounds like swimming at the surface; underwater sound isn't muffled (fixed; the listening check is the owner's)

Owner, 2026-11-12: "swimming underwater sounds like swimming on the water surface, when underwater sounds should be
muffled, high pass filter maybe?" Underwater, the swim strokes play the surface splash sounds, and the world's sounds
aren't filtered. Expected: underwater strokes their own soft, deep sounds; everything heard with the head
underwater through a low-pass filter (muffled: highs cut, ~500–1000 Hz) with a little reverb/volume drop, eased in
and out at the surface crossing.
Owner, 2026-11-12, more: "Swimming in the surface is too loud and high even then, like a kid learning to swim
splashing." So the surface strokes too: much quieter and lower/softer (a calm stroke, not a splash), fewer/longer
strokes matching the swim stroke's rate, slight pitch/volume variation, a softer asset or the current one filtered.

**Fix.** A stroke is chosen by the head's depth (`dwell_game::sound::head_under`: the body's submerged share at the
vitals' `headFraction`, 0.9, the line drowning counts from; another player's read at its head line,
`Surroundings::submerged`): head under plays the set's new `swim_under` (`dwell:water_swim_under`: the
`water-swim-*.m4a` recordings an octave down, `shift` −12, through a 600 Hz low-pass); at the surface `swim`
(`dwell:water_swim`: the same recordings quieter, 0.6 → 0.32, 2 semitones down, ±1.5 semitones of variation, a 2.5 kHz
low-pass; the procedural form lost its bright droplet plinks). The swim gait is one stroke per 3 m (was 2.4: a stroke a
second at the 3 m/s swim speed) at gain 0.45 (was 0.7). With the eye under a fluid's surface (the renderer's own test,
`hears_underwater` over `eye_fluid`, face-local) the data's buses (`underwater.buses`: effects and ambience; never
the UI or music) go through a low-pass at 800 Hz and drop to 0.6, gliding over 0.25 s at the crossing, and the
`underwater` ambience bed (the sea loop, heard through the filter) fades in. All data (`shared/sounds/dwell.json`
`underwater`, samples `shift`/`lowpassHz`, AUDIO.md §3a). Tests: `a_swim_stroke_is_chosen_by_how_deep_the_head_is`
(both faces; red before: 13 surface strokes and none deep with the head under),
`surface_strokes_sound_once_a_stroke_about_once_a_second` (red before: 25 strokes in 20 s),
`another_swimmers_depth_is_read_at_its_head_line` and `the_listener_hears_underwater_only_with_the_eye_under_the_surface`
(both faces), `client/src/audio/underwater.test.ts` (the filter's targets and glide, the UI and music buses dry, the
strokes' bounded gains, red before: 0.7 × 0.6 = 0.42 over the 0.2 bound). The listening check is the owner's.

### 103. Walking through tall grass is loud, fast and crackly; the first-person legs step too fast (fixed after 0.54.201; the listening check is the owner's)

Owner, 2026-11-12: "Walking through tall grass is really loud and obnoxious. Bad sound effect for it I think, it's
also playing really fast. ... the feet are moving really fast, way faster than normal legs step/walk. And there's an
occasional crackly sound too, are there 3 SFX playing while walking on grass?" (On 0.54.153: the own-body change
#791 hadn't shipped — releases failed from ~18:45 until the typecheck fix.) Check: how many sounds play per step on
grass with tall grass (the footstep on the grass block, a brush sound per tall-grass cell entered, the cross plant's
own sound — possibly all three, each per cell or per tick rather than per step), their volume and rate; the crackle
(clipping from stacked sounds, or a sound restarted every tick); the first-person body's walk clip speed against the
walk speed (stride length 1.6 m a loop vs the controller's speed — too high a playback rate).
**Fixed (branch `claude/grass-steps`):** what played per step on grass with tall grass, walking at 5 m/s: the
footstep (`step` on the grass block → `dwell:grass_step`, a sample at 0.5 × the walk's 0.55, one per 2.0 m: 2.5 a
second) and the rustle (`brush` on the tall grass → `dwell:leaf_brush`, procedural, gain 0.35 with five to nine
2 ms white-noise grains, one per 0.8 m but ≥ 0.18 s apart: ~5.3 a second, each ~0.35 s long, so two or three
overlapping over every step, and one at once on entering each patch). No third sound on open grass (a stick's snap
only under trees); the "three" was the stacked rustles, and the crackle their grains. No one-shot was restarted while
playing (each play is a new voice; nothing per-sound limited them). The legs: `biped_walk` looped every 1.6 m, so
6.25 steps a second at the walk (the sprint 5.3 at 8 m/s), on your own body, other players and the shadow alike.
Now: on its feet a body rustles only with a footstep, at most one a step (`Stride`, `brush` `minS` 0.3 s; off its
feet every `everyM` 2.5 m); `leaf_brush` is a soft pink-noise swish (gain 0.16, no grains, one voice, `minGapS`
0.25); every sound has a voice limit (`voices`, default 4, over it a play is dropped, never restarted); grass steps
at 0.4; the strides are walk 2.5 m, run 2.8 m (2.0 and 2.9 steps a second) and the gait clips loop every two of
them (walk 5 m, sprint 5.6 m, crouch-walk 2.2 m). Tests, red on main → green:
`walking_through_tall_grass_is_one_footstep_a_step_and_at_most_one_rustle_on_it` (main: 15 steps, 32 rustles over
30 m), `rustles_on_feet_are_never_closer_than_the_min_interval`, `voices.test.ts` (main: the step + rustle stack
0.635, no voice limit, crackle grains), `the_gaits_step_at_a_natural_cadence_at_the_controllers_speeds` (main: 6.25
steps a second), `gen.test.mjs` (a gait's cycle = two footstep strides).

### 92. Downhill water shows edge triangles and thin lines at its ½ m level steps (fixed after 0.54.142; the browser check left local)

Owner, 2026-11-12 (screenshot + block dump): "I'm seeing some edge triangles and thin lines at slope transitions on
downhill water." Build 0.54.142 (f68d23af), seed 950418385, generatorVersion 8, feet (1061.8, 79.6, 12359.4), yaw 313°,
pitch −15.6°. A held, asleep river on sand (`dwell:sand[flooded=true]`, `dwell:sand_ramp[facing=south,flooded=true,
half=bottom,shape=ramp]`): the surface grid's levels step down ½ m at a time along the flow (81 → 80.5 → 80 → … → 68.5,
in diagonal bands), every column `held`, none awake. In the screenshot each band edge draws a bright vertical
triangle where a step meets another step at a corner, and thin light lines along the step edges. Suspects: the water
mesher's side faces (skirts) at a level step — drawn as full quads/triangles between neighbours whose corner heights
are averaged differently, so a corner shared by three levels leaves a sliver or wedge; or the surface's per-corner
smoothing across a step (T-junction cracks showing the sky/specular through). Expected: a downhill river reads as
one continuous sloped surface (or clean steps), with no wedges or cracks.

Cause (read in the code and the fixture): a river stepping down on the diagonal crosses the grid in a staircase, and
each pool's edge was drawn as a pour slope across the open cell beyond it, one per side (`slope_over`). An open cell
with an upper column on two sides got two slopes crossing inside it; one touching the upper reach only at a corner got
none, so the slopes beside it ended in vertical wedge triangles (closed against the open cell, the bright vertical
wedges); and the lower pool's flat top was still drawn under every slope, coplanar with it at the far edge (the thin
light lines where the two met).

Fixed (WATER_RENDERING.md §18): an open cell over a pool touching, by a side or a corner, the same water one row higher
is a **step cell** (`mesher.rs` `step_cell`), drawn as one surface whose corner heights each depend only on the cells
round that corner (the upper water's level where one touches it, the pool's elsewhere), so neighbouring step cells,
the upper tops and the lower tops share their vertices; split across the diagonal that leaves a lone corner on its
own, a diagonal band's slope is one plane. The pool's top under a step cell, the upper column's side toward it and
the strip under it are not drawn (they were inside the water), and its sides stand only against open air (a step at
a bank). Calm pools and falls (drops of more than a row) are unchanged. Test: dwell-mesh
`a_diagonal_staircase_river_is_one_continuous_surface` (both faces; three diagonal bands two cells deep on flooded
sand and sand ramps: one surface over every column, continuous across every column edge, no vertical water face above
the lowest surface, no crease T-junctions; red on main, 152 sample points under two or three surfaces, then green).
Left local: the owner's spot in the browser (seed 950418385, feet (1061.8, 79.6, 12359.4)).

### 99. A placed camera on the player shows no player (fixed after 0.54.181)

Found recording showcase video 1 (the bifacial world, 2026-11-12): theater mode's `track` / `orbit` on `"player"`, and
any `placeCamera` view, drew an empty sky where the player was. A placed camera hid the first-person body (neck down)
and drew nothing in its place, so the record skill's third-person shots of the player could not be made. Fixed: from
a placed camera your whole body is drawn as others see it, lit like a remote player (`game.rs` `own_body_draw`, test
`a_placed_camera_draws_your_whole_body`, red on the old rule, then green).

### 95. Far trees seen from above have holes through to the sky below (fixed after 0.54.175)

Owner, 2026-11-12 (screenshot at night, looking straight down from high up): "looking down at trees from high up,
where you can first make out individual trees, they seem to have visible holes through them into the ground (sky on
the other side). This is most obvious at night, so the day sky shines through the ground." In the shot each far
tree (the LOD's crownless trees: dark crosses and squares on the grass) shows bright light-blue pixels at its
centre — through the tree and the ground under it, the other face's (day) sky shows. Suspects: the LOD terrain
leaves a hole (or an unfilled cell) under each far tree's trunk/column (the tree cells cut from the LOD's ground and
not filled), or T-junction cracks where the far tree's mesh meets the LOD ground; at that distance the gap is a
pixel or two and the sky behind the disc shows through.

Looked at 2026-11-12 (impostors session, not fixed): with the impostors on (`claude/impostors-gpu`) the LOD sections
mesh **no** tree cells (`mesh_section_trees(…, false)`). The section's surface pass draws a column's top cell only
(`lod_mesher.rs` ~l. 499 skips tree cells above the surface, `special.y`); where a column's top is a tree cell (a
trunk, a crown) the ground cell under it is not the column's top and gets no top face, so without the tree cells
there is a hole in the ground the size of the trunk's column — the likely cause, and with impostors the holes show
between the far trees from above. Fix: the generator's "ground without trees" for the section's surface (proposal
I-4), with a watertightness test (every column of a forest section has a top face at its ground).

Fixed 2026-11-12 (`claude/far-ground-holes`): the cause was as suspected, and it held with the trees drawn too.
The section's ground pass took a tree cell as solid: the log over a trunk's ground cell hid that cell's top, and
with the surface data the column's topmost solid cell was the tree's, so its ground found no surface. The tree
pass draws a log as an octagon (its corners open) and a leaf chamfered, so even with Far trees on the sky showed
through beside each trunk; with them off (the impostors) the whole trunk column was a hole. Now
`mesh_section_above` meshes the ground from the section's cells with the tree cells cleared (the tree pass still
draws them, over the ground); the near chunks are unchanged. Test `lod_mesher_tests.rs` `far_ground_under_trees`
(crowned and crownless trees, on the section's edge and corner too, with and without surface data, trees on and
off: every column's top covered at the ground's height, and trees off meshes exactly as the treeless ground, so no
seam a neighbour section's LOD meets changes), on both faces: red (holes at every trunk) → green. Not checked:
the in-game look from high up at night (local, a GPU).

### 98. `dwell-mesh`'s face-parity test fails on face B at a leaf card's packed normal (fixed after 0.54.173)

Owner's brief, 2026-11-12: "`cargo test -p dwell-mesh` a_chunk_meshes_the_same_face_local_on_either_face::b fails on
main (\"cutout plants\"), reported by two sessions." Suspected: 6578783's Tall grass density (a per-cell hash not
face-local) or the faded-plant drop. Cause: neither; the test fails the same at e9b27e2, before 6578783. The
differing value is a leaf card's `plants.y`, its plane normal octahedral-packed (#78's far-side cull, `card_speed`).
Two parts: the test's `local_mesh` turned positions and normals face-local but not the packed normal; and the
packing's 2047-step grid is odd, so the octahedral fold falls between grid points and face B's mirror (unpack, flip
y, re-pack in `flip_arrays_y`) drifted a step from face A's (-786733 vs -786734). Fixed: the grid is 2048 steps
(`leaves::CARD_GRID`, radix 2049, the WGSL `card_normal` with it), the square's folded edges and corners packed one
way, and `local_mesh` un-flips the packed normal. Tests: the parity test (red → green), and
`a_leaf_cards_packed_normal_flips_exactly` (red on the old grid: a flip and back changed the bits).

### 96. Villagers' faces are jet black, not their skin colour (fixed after 0.54.171)

Owner, 2026-11-12: "Why do all the villagers look like their faces are jet black? Not even matching the rest of
their skin color?" Then: "Oh maybe not all of them, but their hair and faces are really crazy looking." and "I think
some of the clothes and hat vertices are being assigned incorrectly (like they should be face and hair)." And: "You
should have tooling for debugging this and setting up a model so it can be retextured" (WORK_QUEUE item 43).
- **Cause:** two. (1) The GLBs' vertex colours are linear (glTF `COLOR_0`) and the skinned shader read them as sRGB
  bytes, decoding them a second time: every skinned model drew darker than its palette and the dark ramps near
  black — a skin_deep villager's face at a sixteenth of its brightness, skin_brown at a third. Your own body and the
  other players drew darker too, but in skin_fair it reads as skin. (2) The villager's colour parts recoloured by
  colour, not by part: the hat's repaint by height (hair_brown → wool_yellow above 1.4 m and out past 16 cm) had
  caught the hair's fringe, so the fringe took the hat's colour; the neck (skin_tan) and the hair's shading
  (skin_brown, soil) kept the model's colours whatever the variant.
- **Fix:** the vertices carry sRGB bytes (`skinned::vertex_bytes` through `dwell_models::linear_to_srgb`), and a
  **part map** per model (`shared/models/parts/peasant.json`, `shared/models/parts.mjs`: a part a vertex, seeded
  from the mesh: the hat and the hair are islands of their own, the skin, shirt and trousers by colour on the body)
  is what an NPC's colours recolour (each vertex's part in its colour's alpha byte; the part's new ramp at the
  vertex's shade). The repaint is by part now, and gives the fringe its hair_brown back. `parts.mjs --render` draws
  a part map to PNGs, `--stats` counts it.
- **Tests:** `every_villager_variant_draws_its_face_in_its_skin_and_its_hair_in_its_hair` (dwell-client,
  render/skinned.rs): at every detail level and 64 variants, by position, the face draws the variant's skin as
  bright as its ramp, the back of the head its hair, no head vertex is clothes, the hat is only its brim and crown.
  The same check run on main's pipeline (colour-matched remap, linear bytes) failed: a skin_deep face drew at
  luminance 0.0044 against the ramp's 0.071, and 5 fringe vertices carried the hat's wool_yellow at detail 1. Also
  gen.test.mjs (the part map's checks, the fixture's part map by data alone, the repaint by part, the Peasant's
  islands) and dwell-models' `a_part_map_is_added_by_data_alone`.

### 94. Jumping into a tree's leaves rubber-bands you toward the ground until you back out (fixed after 0.54.14x)

Owner, 2026-11-12: "A bug I just found seems to be a mismatch between server and client for leaves collision.
Jumping into the leaves of a tree makes you rubberband falling to the ground endlessly until you back out of the
leaves." Suspects: the client's predicted controller and the server's disagree about leaves — one treats leaf cells
as solid (or as a climbable/slowing medium) and the other as passable, so every snapshot corrects the predicted
position and prediction falls again; candidates: leaves' collision shape or `solid` flag read from different data
(block registry vs the mesher's leaf cards / leaf density), trees composed at chunk load on one side only
(TREE_GROWTH layer, tombstones/growers) so the server or client has no leaf blocks there, or leaves' `flooded`/state
aliasing differing across the registry sync.
Cause: not the collision or the leaf cells — both sides built the same crown voxel for voxel, and both controllers pass
through leaves (`passable`). The server alone also runs the buried-player lift (`server/buried.rs`, BUGS #82), which
read any `solid` full cell as ground to be lifted out of: leaves are `solid` (and `passable`), so a player whose centre
entered a crown was teleported to the crown's top every tick while the client's prediction fell through it — each
snapshot pulled the prediction back up and it fell again, until the player left the leaves. Fixed: the lift asks
`dwell_blocks::collision_class`, the terrain collision's own test, so a passable block buries no one. Tests:
`netcode` `jumping_into_a_trees_leaves_is_predicted_exactly_without_latency` (the real server and a predicting
client on a flat world with a pine, walking and jumping in and out of the crown: 10 replays of 1–3 m on the unfixed
code → 0, every acknowledged position exact) and `buried` `a_player_inside_leaves_is_not_buried_and_falls_through_them`
(both faces: held at the crown's top 4.6 m up on the unfixed code → falls to the stone).

### 93. Vertical swings (axe, sword, …) play twice for one swing (fixed after 0.54.14x; the look in game left local)

Owner, 2026-11-12: "For vertical swings on axe, sword, etc, it sort of double swings." One vertical swing shows two
down-strokes (or a stroke, a snap back and a second stroke). Suspects: the vertical clip's keyframes loop or include a
second stroke; the swing restarted by a second trigger (the click and the hit event, or the server's echo of the
swing re-starting the local one); the level/vertical choice flipping mid-swing. Check with `clip_probe` and the
swing's trace, both faces.
Owner, 2026-11-12, clarifying: **"The animation double swings"**: the vertical swing's animation itself (the arms and
tool show two strokes per swing), not two hits.
Cause (`clip_probe`, a swing played frame by frame through the arms' animator as `game.rs` drives it): the miss's clip
has one stroke; a **hit** drew three. After the hit-stop the pull-out played the clip backwards from contact to its start,
so the head went back up over the shoulder (screen y +3.3) and came down to rest again, and when the swing ended the
clip was let go at that start (`drive_action(None)`) and ran on by itself: the whole swing a second time. The level
swing did the same, reading as a pull back and a second chop. Fixed: the contact's pose is held and faded straight
back to the arms' rest over `recoverHitS` (`SwingRun::clip_weight`, `Animator::drive_action_weighted`), and an ended
swing stops its clip (`ArmsDrive::Release` → `Animator::stop_action`). Test: `clip_probe`
`one_swing_draws_one_stroke_hit_or_miss` (vertical and level, a hit at the arc's middle, an early hit and a miss: one
stroke, back at rest), red on the unfixed code (vertical hit: 3 down-strokes) → green.

### 88. Volumetric clouds z-fight against tall terrain (fixed after 0.54.135; the browser check left local)

Owner, 2026-11-12: "a bug with volumetric clouds z fighting against tall terrain like mountains." Where a mountain
rises into the cloud layer, the cloud volume and the terrain flickered against each other. Cause (read in the code):
the clouds pass (`clouds_fs`) marched the whole layer, not to the scene, and kept the distance to its first cloud,
jittered every frame by `cloud_jitter` by up to a step (hundreds of metres at Medium); the composite's
`upsampled_clouds` cut the clouds against the scene by a ±5 % band of that distance, so on a slope inside the layer
the cut flipped frame to frame; and the colour held the cloud behind the rock too.

Fixed (docs/CLOUDS.md §8.9): the pass reads the scene's depth under each texel (nearest and farthest of its
full-resolution pixels) and marches only to the farthest (the whole layer where any of it is sky): no cloud behind
a texel's rock. It keeps that span beside the colour instead of the jittered first cloud, and the composite and the
history's reprojection weigh the four texels round a pixel by whether their march ended at the pixel's scene, within
a band in metres of the texel's depth range (3–15 % of the distance, `volume.depthBand`/`depthBandRange`): depths
alone decide, so nothing flips with the jitter. Tests: `crates/dwell-look/src/clouds.rs` `depth_tests` (a CPU model of
the pass and composite, red before: the cut swung 0 → 0.79 over the jitter's 16 frames, samples went past the rock),
both faces; `dwell-client` `shaders.rs` pins the wiring and naga validates the module. Not checked on a GPU (cloud
session): the look at a mountain in the layer and the `gpu.clouds`/`gpu.composite` timings are for a local
`npm run bench -- --warm`.

### 86. A sword clash's sparks show ~1.5 m beside the blades, in the air (fixed after 0.54.123)

Owner's duel, filmed 2026-11-12 (WORK_QUEUE item 35, round 5): the villager blocks and strikes back,
but the clash's sparks fly about 1.5 m to the side of the blades, in the air. Cause: the server's clash
point (`ClashNet::point`) was never on the blades: a player's strike sent the middle of the striker's eye
and the creature's body (`clash_point(eye, feet, rows)`), an NPC's blow the middle of the two eyes. The
client was right: it bursts the sparks at the point it is sent (`Game::on_clash`, world, no offset).
Fixed: each guard stance's raised blade is data (shared/tools `guard.stances.*.blade`: grip and tip from
the holder's feet, right / up / ahead, fitted to the third-person raised poses), and the clash point is
the middle of the two blades' nearest points where the swing's arc (finely, between its steps) comes
nearest the raised blade; a strike on no raised blade puts it on the striking blade nearest the body.
Tests: `crates/dwell-sim/tests/weapons.rs` `a_clash_point_lies_where_the_blades_met` (a level slash on
a villager's upright counter: red before, 0.65 m from the guard's blade; both faces) and the NPC's
blocked blow in `an_npc_blocks_the_wind_up_by_counter_then_strikes_back_unhurting` (red before, 0.41 m
from the player's level blade); `clip_probe.rs` `the_raised_blades_data_is_where_the_raised_poses_draw_it`
keeps the data within 0.1 m of the clips.

### 84. A dev `teleport` did not move the player (fixed after 0.54.116)

Found 2026-11-12 reaching a wolf pack 5 km off. `__dwell.teleport(feet)` posted whatever it was
given to the worker and answered `true`; a point that was not `[x, y, z]` of finite numbers (an
object `{x, y, z}`, a string) reached `teleport_local_player` as NaN, which refused it silently.
Now `feetOf` takes `[x, y, z]` or `{x, y, z}` and anything else throws, naming the input
(`client/src/local/world.ts`, `world.test.ts` "feetOf"); a single far teleport (5 km) moves the
player and its terrain arrives (`game_local.rs` `a_single_teleport_five_km_off_…`, which passed on
the old code too: the core was right, the page's hook was not). The `?at=` hang is open (#84 above).

### 83. The sword showed the axe's hint (fixed after 0.54.116)

"Axe: level swing (right click: vertical)" while holding the sword: the hint was a constant in
`chop.rs`. Now each tool kind's hint is data (shared/tools `hints`, every kind a tool uses needs one;
`dwell_protocol::chopping::hint`), tested in `chopping.rs` `each_tool_shows_its_own_kinds_hint` and
`gen.test.mjs` (red before: no weapon hint existed). Seen in game: "Sword: level stance (tap right
click: vertical, hold: block)".

### 79. A herd grows by several animals within seconds of coming near (fixed after 0.54.101)

Seen filming the deer (2026-11-12, seed 7, herd id 3 at 3000,2200 face A): a herd that arrived as 6 head had 9 within
seconds and 12–13 within a minute. Not a double spawn: the record leaves its face's far groups once and becomes one
creature per member (checked). The cause was births: a fed, rested pair within 2 m tried every half-second decision
at the deer's 0.5 chance, so a fed herd of 6 had 6 young in its first minute. Fixed by pacing births as data (each
species' `near.mate`): each parent, and the young, rest `restS` before mating again (deer 600 s, wolves 1800 s), and a
group has at most one young every `groupEveryS` (deer 240 s, wolves 900 s), counted from when it came near, so a herd
never grows in front of a player who just arrived. Pinned by `dwell-sim` `herds.rs`
`a_fed_herd_near_a_player_has_at_most_one_young_a_minute` (red: 6 young in a minute; it also checks the herd spawned
once) and `births_follow_the_data_s_pace` (the pace by data alone), both faces.

### 80. Deer in a herd stand inside each other (fixed after 0.54.101)

Seen in the deer video (still_01 and clip 1): two does occupy the same space for seconds. Herd members had no spacing:
they spawn 1–4 m round the record, walk to a groupmate's exact place for company and mating, and young are born by a
parent. Fixed: every creature has a body radius by data (shared/creatures `bodyRadiusM`: doe 0.35 m, stag 0.4, wolf
0.3), and each tick `Creatures::separate` steers two closer than their radii plus `limits.gapM` (0.25 m) apart at up
to `limits.pushMps` (1.2 m/s) and pushes two overlapping straight out (a few passes for a crowd), each move kept to
ground the creature can stand on with its body clear. Pinned by `herds.rs` `herd_members_never_stand_inside_each_other`
(red: 0.69 m of overlap), both faces.

### 81. A wolf walks partly inside a cliff wall (fixed after 0.54.101)

Seen in the wolf clip (pack id 9 at -7800,-15600, a terraced cliff): a wolf's body overlapped the stone wall at the
cliff foot. A creature's step checked only the column under its centre, so its body went up to its radius into a
wall. Fixed: a step is taken only if the columns its body's disc reaches (`bodyRadiusM`) have nothing solid from its
`climbRows` up to its height (a step it can climb is no wall); else it slides along the wall on one axis, else
stops; knockback and separation keep to the same rule; a body already against a wall moves by its centre so it can
walk out. Pinned by `creatures.rs` `a_creature_s_body_keeps_out_of_a_wall_it_walks_into` (red: 0.297 m inside the
wall), both faces.

### 82. `?at=` or a teleport to a y inside the ground drops the player through to face B (fixed after 0.54.101)

`?at=3000,260,2200` where the ground is at 381 fell through to face B; a teleport while flying to a y inside a
mountain did the same: inside a solid cell the terrain's collision has no face to stop the capsule. Fixed on the
server, for every way in (a spawn link, a teleport, the dev tools): each tick before the controller, a player whose
capsule's centre is in a solid full cell is put, at rest, on the first row above its feet with ground under it and
its height free (`server/buried.rs`); one whose way up isn't loaded yet is held where it is until it is. Pinned by
`dwell-sim` `tests/buried.rs` `a_spawn_inside_the_ground_stands_on_the_ground_above` and
`a_teleport_into_the_ground_lifts_the_player_out` (red: the feet fell to 6 and 10 m in a 52 m world), both faces.
`tests/stream_cost.rs`'s held flight now rises over a hill on its way, as a player would.

### 75. A tree never falls to a player's swings (fixed after 0.54.25)

Found 2026-11-12 by visual pass 2 (WORK_QUEUE "Smaller items"): a one-cell log column on the flat world, 4 level
swings aimed high (pitch −3°) cut nothing visible, 4 low (−18°) a kerf, 12 more alternating high and low and 4 vertical
left a thin kerf and a slit, no notch and no fall (`fell-probe-sheet.png`, `c-alt-12.png`). Native tests felled trees
because they swung at a cell's two bands in turn. The cause: a standing log's ½ m row has two quarter-metre bands, and
a player's swings at one aim all land in the same band, hacking one kerf that binds deeper each swing (`bite / (1 +
kerf / bindM)`): 40 swept level swings at −3° or −18° from 1.5 m felled nothing (−3° and −18° hit different rows, so
alternating them split the cut over two cells). Fixed: a swing aimed at the band cut deeper than the other lands in the
other, in the open wood (`dwell_protocol::chopping::Cut::open_band`), so one aim notches; the stone axe's `biteM` 0.12
→ 0.1 makes it 11 swings (the owner's ~12, WORK_QUEUE item 7). Pinned by `dwell-sim` `tests/chopping.rs`
`the_same_level_aim_swing_after_swing_fells_a_trunk_in_about_twelve` (both faces; red: no fall in 40) and
`aiming_at_one_spot_notches_as_alternating_the_bands_does`, and `dwell-protocol`
`a_swing_at_the_deeper_band_lands_in_the_open_one`. Bench: `fell-tree`.

### 74. Damage cracks never drawn in game (fixed after 0.54.25)

Found 2026-11-12 by visual pass 2: stone after 2 and 4 pickaxe hits and dirt after 2 and 4 shovel hits showed the carve
but no crack strokes; a pixel diff against the undamaged cell changed only inside the dent (`diff-stone-4.png`,
`stone-zoom-0-2-4.png`). The native tests passed on `mesh_chunk_damaged`, which meshes no ground items. The game's
chunks do (`mesh_chunk_trees` with a `GroundJob`): the items were appended to the opaque mesh after the crack stream
was padded to the cells' vertices, so the stream fell short (712 entries for 1036 vertices in the test) and the client's
`textured_vertices` dropped a stream of the wrong length whole: no crack in any chunk with a pebble or stick. Fixed:
`ground_mesh::append` pads the stream over the items, and the client keeps a short stream's entries (0 past them).
Pinned by `dwell-mesh` `a_chunk_with_ground_items_keeps_its_cracks_for_every_vertex` (both faces; red before) and
`dwell-client` `terrain_vertices_carry_the_crack_bytes` (a short stream).

### 52. A felled trunk landing on its chopper can fling them far (fixed after 0.54.15)

Owner, 2026-11-08: "we shouldn't be capping player kick like that" — "the cap is removed". 0.50.37's
`max_body_kick` cap is gone (0.50.39), so this is open again: a 10 m trunk felled toward its
chopper throws them ~150 m at ~75 m/s (`dwell-sim` `tests/chopping.rs`
`a_felled_trunk_falling_on_the_chopper_does_not_fling_them`, ignored until fixed; both faces).
Measured (2026-11-08): the trunk's slanted underside comes down on the player standing on the
ground at ~5–9 m/s at the contact; the frictionless capsule is pinched between it and the ground,
the grounded controller cancels the downward part of the push each step, and the solver's
separation compounds sideways each step (16 → 48 m/s over 12 ticks). Later options: the tree's
mass (a non-dominant piece), contact softness or a corrective-velocity limit for player–piece
contacts, CCD so the overlap stays shallow, or the controller keeping the pinch's downward push.
Measured again 2026-11-12 (WORK_QUEUE item 24): with the log's `fellWedgeTrunk` now `open` (the gash, the
trunk's foot thin at the notch) the ignored repro flings the chopper ~155–160 m (face A 154.7 m, face B 160.0 m),
up from ~104–108 m on the `matching` wedge (103.8 m, 107.8 m) just before; still open.
Fixed 2026-11-12, at the cause, with no cap on the kick: the fling is the frictionless squeeze (a "watermelon
seed"). Pinched between a nearly flat underside (normal 14° off vertical, flattening to 0°) and the ground, a
capsule with no friction can only go sideways, at the descent over the slant's slope: 5 m/s at 14° is 20 m/s,
and as the slant flattens the speed grows without bound (−15 → −57 m/s over 10 ticks, then airborne). The
solver did what rigid frictionless bodies must; real bodies grip what they press on. So a piece's contact
whose normal toward the player points down (face-local y below −0.5) takes the piece's own friction
(`PIECE_FRICTION`, 0.8: it holds a wedge flatter than 39°), in a Rapier contact hook (`physics::PinchGrip`,
the player's collider asking for it); the capsule stays frictionless on the ground, walls and side hits.
The chopper is now shoved ~2 m/s as the trunk passes and moves 0.5 m (face A) / 0.4 m (face B)
(`a_felled_trunk_falling_on_the_chopper_does_not_fling_them_{a,b}`, un-ignored). `dwell-physics`
`tests/pieces.rs`: `a_piece_coming_down_on_a_standing_player_pins_them_not_squeezes_them_out` (red without
the grip: 1.88 m at 12.1 m/s; green 0.04 m at 0.7 m/s) and
`a_piece_moving_into_a_standing_player_throws_them_as_hard_as_physics_says` (a 900 kg log at 10 m/s throws the
player at 9.26 m/s, the inelastic momentum's 9.2, uncapped). Both faces (`DWELL_FACE=b`).

### 73. A felled trunk lying diagonally up a slope loses most of its cells when it settles (fixed after 0.54.10)

Owner, 2026-11-12: "I've also seen big chunks of a tree disappear if it settled diagonal long ways up a high, it
settles flat and most of the tree disappears into the ground." The settle snapped the body's rotation to lying flat
about its reference cell (its foot), so a trunk resting up a hill was laid level at its foot's height, inside the
hill; lifting the whole piece one or two rows didn't free it, and every carrier whose cell was taken was dropped.
Now a piece at rest tilted follows its pose column by column (`felling::follow_pose`), and a column whose carriers
are blocked rises to the first free rows (or drops a row onto the ground under it): it steps along the hill, the log
axis along the trunk, no wood lost (docs/FELLING.md §4). Pinned by `dwell-sim` `felling.rs`
`a_trunk_at_rest_up_a_slope_settles_whole_along_the_hill` (both faces; an 8 m trunk on a 1:2 hillside): red before
(3 of 16 logs settled), green with the fix.

### 72. ~23 fps on an iPhone at Low, and z-fighting where leaf cards meet tree trunks (fixed after 0.52.109; the frame rate partly)

Owner, 2026-11-11 (iPhone 17, Safari, quality Low): "I'm only getting ~23 fps on mobile, seeing lots of z-fighting on
tree trunks with the leaf cards. What might be dropping frames since the last while. Used to get 60 fps."

- **Z-fighting:** a leaf cell's cards (shared/look/leaves.json `cards`, 0.52.56) stood off every exposed face, and a face
  toward a log counts as exposed (an octagonal log covers nothing), so cards were placed through and along the trunk's bark
  beside it. Now a card with any corner reaching into a neighbouring block that is neither leaves nor empty is dropped
  (`mesher/leaves.rs` `leaf_voxel`). Pinned by `dwell-mesh` `leaf_cards_stay_out_of_the_logs_beside_them` (both faces):
  red on the unfixed mesher (a card's corner inside the log beside the leaf), green with the fix.
- **Frame rate:** the cards are now off on the phone tier by data (`cards.tiers.phone`, `render::cards_for`; a `?cards=0|1`
  dev override). Measured on the bench's `--touch` phone page (393 × 852 at 3×, Low preset, unthrottled, M-series desktop
  GPU): in the starter's broadleaf forest `gpu.frame` p95 4.76 → 4.36 ms (−8 %; `gpu.near` 3.55 → 3.18, `gpu.far`
  2.38 → 2.10) with cards off; at the default world's spawn (no near trees) no change. The cards are one cost, not the
  whole regression: the largest passes on Low are `gpu.composite` (~2.9–3.3 ms), `gpu.arms` (~2.1 ms at the spawn) and
  `gpu.water.tiles` (1.1–1.7 ms with no water in view). **Outstanding:** those three toggled one by one, and a comparison
  with a release from before the leaf, cloud and lava work: the launcher's builds (`/dwell/v/0.51.24/`) did not start
  under the bench (a 404 on a resource), and 0.52.40 is no longer published.
- **Round 2 (branch `claude/mobile-fps-2`):** the bench's `--base` opened a release as `…/v/<version>/dwell/` (the 404);
  it now opens the path as given. The **Low preset turns the leaf cards off** (a `leafCards` preset field and a Leaf
  cards setting, Settings → Graphics; `graphicsPresets.test.ts` red with Low's on, green off). Versions compared on the
  `--touch` phone page at Low, the default world's spawn, Chrome's CPU throttled 4×, M-series GPU (mean ms):

  | Build | frame.cpu | draw.render | lod | gpu.frame | gpu.near | gpu.composite | gpu.arms | gpu.water.tiles |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | 0.51.24 | 3.84 | 1.98 | 1.06 | 4.50 | 2.81 | 2.01 | 1.30 | 0.90 |
  | 0.52.77-dev.529 | 3.50 | 1.77 | 0.89 | 4.38 | 2.87 | 2.12 | 1.37 | 0.91 |
  | this branch (≈ 0.52.111) | 3.23 | 1.44 | 0.93 | 4.32 | 2.77 | 2.24 | 1.42 | 0.88 |

  No regression on the desktop at the spawn, CPU or GPU: the composite, arms and water-tile costs were already there in
  0.51.24. The local server's water worker ticks at 0.15 ms mean. So what dropped the phone to ~23 fps does not show on a
  desktop GPU at the spawn. The likeliest cause is the leaf cards on the phone's tile GPU: alpha-cut (`discard`) quads
  defeat an Apple GPU's hidden-surface removal, so their overdraw costs far more there than the desktop's 8 %. The
  cards are now off on the phone tier and on Low. 0.52.101 and newer releases still don't start under the bench (another
  404, not looked into), so 0.52.78–0.52.110 are not bisected. **Outstanding:** a real iPhone check on a build with the
  cards off; then, if it is still slow, the arms pass (a separate pass, a store and reload of the frame on a tile GPU)
  and the composite.
- **Round 3, moving (branch `claude/fps-moving`).** Owner, 2026-11-12, after the cards went off on Low: "I got 60 fps
  when standing still on Low", so the drops left come while moving. Measured on the bench's `--touch` phone page
  (393 × 852 at 3×, Low, M-series GPU) with Chrome's CPU throttled 4×, walking, sprinting and flying (level 4) +X for 8 s
  from the default world's spawn and the starter's (the bench's `phone-moving` scenario). Standing still frame.cpu is
  ~3.5 ms; moving its p95 is 13–20 ms, and every frame over 16.7 ms is **loading work on the main thread**, never the
  draw (`draw.render` ~1.4 ms): the worst frames are `mesh_dirty` 12–17 ms (the flood light of an arrived chunk, then
  a mesh start, each as its kind's "first of the frame" past the 8 ms deadline) plus `jobs.apply` 4–15 ms (2–4
  finished chunk meshes interleaved and written at once, 1.8–3.7 MB; one near chunk's mesh is 1.2–2 MB). The Chrome
  trace of the default world's flight (11 s, main thread 6.3 s busy): `padded_box` (copying a chunk's 44 × 64 × 44 sky
  volume out for its mesh job) 0.99 s, the flood light `LightMap::load` 0.84 s, `interleave` 0.41 s, `writeBuffer`
  0.28 s, `encode_job` 0.27 s, the minimap (`fillReveal`, `render_disc`, `scan_tops`) ~0.55 s, `LodSystem::update`
  0.41 s. No long task over 50 ms; LOD section uploads are small (`upload.section` p95 0).
  **Cuts:** (1) finished chunk meshes upload under a per-frame **byte budget by tier** (data:
  `shared/render/streaming.json` `uploadBytesPerFrame`, phone 512 KiB, desktop 4 MiB; `dwell-game` `upload_budget.rs`,
  oldest first, the first of a frame always): test `game_local`
  `no_frame_uploads_more_chunk_mesh_bytes_than_the_scenes_budget`, red with the budget ignored (55 of 80 frames over
  256 KiB, up to 4.66 MB), green with it; scheduler tests in `upload_budget.rs`. (2) A late frame runs **one** loading
  item past its deadline, the light's or a mesh start's in turn (`chunk_stream` `mesh_first`): test
  `a_late_frame_runs_one_item_past_its_deadline_and_the_light_and_meshing_take_turns`, red on the old rule (a mesh
  start after the light had passed the deadline), green. (3) `interleave` copies one stream at a time into its column
  (test `interleave_puts_each_vertex_streams_in_order`). (4) The bench's `record` takes a `budget`
  (`{"frame.cpu.p95": …}`), failing the scenario when over, and the `phone-moving` scenario sets one.
  Before and after (CPU 4×, one 8 s run each, ms; "dropped": frame intervals over 20 ms):

  | Route | World | Build | interval p50 / p95 / p99 | dropped (> 20 ms) | frame.cpu p50 / p95 / p99 | frames > 16.7 ms CPU | jobs.apply p95 / max | mesh_dirty p95 / max |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | walk | default | main (0.54.3) | 16.7 / 18.3 / 18.6 | 3 of 477 | 3.6 / 15.8 / 21.2 | 19 | 4.0 / 14.6 | 9.5 / 14.7 |
  | walk | default | this branch | 16.7 / 18.5 / 18.7 | 0 of 479 | 3.7 / 14.0 / 17.1 | 6 | 3.3 / 6.9 | 8.8 / 12.4 |
  | walk | starter | main (0.54.3) | 16.7 / 18.6 / 18.7 | 0 of 478 | 3.6 / 12.7 / 18.7 | 14 | 3.1 / 7.1 | 7.9 / 14.8 |
  | walk | starter | this branch | 16.7 / 18.4 / 18.6 | 1 of 478 | 3.6 / 12.1 / 17.6 | 6 | 2.4 / 5.9 | 8.0 / 13.3 |
  | sprint | default | main (0.54.3) | 16.7 / 18.6 / 31.5 | 6 of 473 | 8.2 / 16.3 / 21.4 | 22 | 5.0 / 10.9 | 11.1 / 14.7 |
  | sprint | default | this branch | 16.7 / 18.6 / 18.7 | 2 of 477 | 8.6 / 14.1 / 17.5 | 9 | 4.1 / 7.6 | 8.9 / 13.5 |
  | sprint | starter | main (0.54.3) | 16.7 / 18.5 / 18.7 | 1 of 479 | 3.7 / 14.1 / 18.7 | 14 | 3.0 / 7.8 | 8.8 / 16.2 |
  | sprint | starter | this branch | 16.7 / 18.5 / 18.6 | 0 of 478 | 4.0 / 12.5 / 17.3 | 6 | 2.4 / 4.1 | 7.6 / 14.3 |
  | fly | default | main (0.54.3) | 16.7 / 31.8 / 35.0 | 36 of 579 | 9.6 / 19.7 / 26.0 | 58 | 6.2 / 15.0 | 14.1 / 16.8 |
  | fly | default | this branch | 16.7 / 18.6 / 33.7 | 23 of 603 | 9.7 / 16.9 / 20.5 | 34 | 4.3 / 8.6 | 11.7 / 14.0 |
  | fly | starter | main (0.54.3) | 16.7 / 18.5 / 33.4 | 14 of 602 | 3.9 / 14.6 / 20.3 | 21 | 3.1 / 7.6 | 7.8 / 16.7 |
  | fly | starter | this branch | 16.7 / 18.3 / 32.8 | 8 of 618 | 4.0 / 12.5 / 18.5 | 11 | 2.3 / 4.4 | 7.7 / 13.8 |

  The cuts take the frames over 16.7 ms of CPU from 148 to 72 over the six runs and the flight's dropped frames from
  36 to 23 (default) and 14 to 8 (starter); `jobs.apply`'s worst from 15.0 to 8.6 ms and `interleave` 0.41 → 0.28 s in
  the flight's trace. Desktop is unchanged by design (4 MiB a frame is above any burst measured). At CPU 6× (this
  branch, `phone-moving`, default world) the walk drew 57.3 fps (interval p95 18.7, p99 33.9, max 51 ms) and went over
  the scenario's 4× budget (`frame.cpu` p95 18.8 against 18.5), which stopped the run there: the budgets are set for 4×.
  **Outstanding:** a single chunk's light or mesh start is still 5–14 ms at 4× (`mesh_dirty` max 12–14), and one near
  chunk's upload 5–8 ms (it is over the phone's budget alone): the next cuts are the flood light off the main thread
  (DEV_TOOLS.md "Flight loading", fix 2), the sky volume's copy (`padded_box`, the largest main-thread cost: copy it in
  the worker, or ship the chunk and its neighbours once), a chunk's upload split across frames, and the minimap's
  tile work; then a real iPhone check while moving.
- **Round 4 (branch `claude/fps-moving-2`).** The bench's `phone-moving` scenario (walk, sprint, fly 8 s each in turn,
  default world, Low) at CPU 4× and 6×, budgets left out so every route runs, against main after round 3:

  | Route | CPU | Build | interval p50 / p95 / p99 | dropped (> 20 ms) | frame.cpu p50 / p95 / p99 | frames > 16.7 ms CPU | mesh_dirty p95 / max | jobs.apply p95 / max |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | walk | 4x | main (round 3) | 16.7 / 18.5 / 18.6 | 0 of 478 | 3.7 / 13.8 / 17.5 | 7 | 8.8 / 12.3 | 3.4 / 7.2 |
  | walk | 4x | this branch | 16.7 / 18.5 / 18.7 | 0 of 478 | 3.9 / 13.4 / 17.5 | 6 | 7.9 / 13.3 | 2.2 / 3.7 |
  | sprint | 4x | main (round 3) | 16.7 / 18.5 / 18.6 | 0 of 480 | 3.1 / 10.9 / 15.3 | 2 | 6.8 / 12.4 | 3.4 / 7.4 |
  | sprint | 4x | this branch | 16.7 / 18.5 / 18.6 | 0 of 479 | 3.5 / 9.1 / 15.7 | 4 | 4.0 / 12.7 | 2.3 / 4.5 |
  | fly | 4x | main (round 3) | 16.7 / 18.3 / 18.6 | 5 of 606 | 3.6 / 13.3 / 18.4 | 13 | 7.4 / 13.1 | 3.6 / 8.5 |
  | fly | 4x | this branch | 16.7 / 18.3 / 18.6 | 5 of 609 | 3.7 / 12.4 / 17.8 | 12 | 5.8 / 13.5 | 2.4 / 5.3 |
  | walk | 6x | main (round 3) | 16.7 / 31.7 / 35.0 | 28 of 452 | 6.2 / 18.7 / 26.3 | 28 | 9.6 / 18.7 | 5.4 / 8.6 |
  | walk | 6x | this branch | 16.7 / 18.7 / 33.3 | 17 of 461 | 5.7 / 19.9 / 25.4 | 29 | 10.8 / 17.9 | 3.4 / 6.4 |
  | sprint | 6x | main (round 3) | 16.7 / 18.6 / 33.4 | 18 of 463 | 4.9 / 14.7 / 25.1 | 17 | 6.4 / 18.0 | 6.7 / 10.8 |
  | sprint | 6x | this branch | 16.7 / 18.5 / 32.8 | 11 of 470 | 5.2 / 13.0 / 23.1 | 12 | 5.0 / 18.6 | 3.4 / 7.3 |
  | fly | 6x | main (round 3) | 16.7 / 33.7 / 48.7 | 69 of 523 | 5.1 / 22.4 / 30.1 | 49 | 8.6 / 20.0 | 5.1 / 13.5 |
  | fly | 6x | this branch | 16.7 / 33.2 / 48.8 | 49 of 551 | 5.5 / 21.1 / 28.1 | 36 | 9.3 / 21.2 | 3.4 / 8.3 |

  Over the three routes at 6× the dropped frames go from 115 to 77 and `jobs.apply`'s worst from 13.5 to 8.3 ms (4×:
  8.5 → 5.3); at 4× the routes were already near 60 and move little. **Cuts:** (1) the sky volume's copy
  (`padded_box`): the fluid continuation into missing neighbours (BUGS 8) looked a neighbour up for each of the
  volume's 124k voxels at every chunk on the streamed view's edge; it now looks each up once and visits only the
  missing ones' part of the apron (`voxel.rs` `continue_fluids_into_missing`; 0.44 → 0.12 s in the 4× flight's
  trace). Tests `padded_fluids`: the blocks equal the per-voxel rule's for five sets of missing neighbours, and
  `a_chunk_on_the_streamed_edge_copies_its_sky_volume_about_as_fast_as_one_inside`, red on the old rule (edge 0.38 ms,
  inside 0.05), green. (2) A mesh job's message is written into one buffer sized up front (`jobs/codec.rs`): test
  `a_mesh_job_is_written_into_one_buffer_sized_up_front`, red on the old writer (535 KB in a 1 MB doubling buffer),
  green; `encode_job` left the trace's top. (3) A chunk mesh over the frame's upload budget is written a slice a frame
  into room reserved in the arena (`render/staged.rs`, pumped before each draw; the old mesh drawn until it is whole;
  `upload.staged_bytes` ≤ 512 KiB a frame on the phone), and no further mesh is handed over meanwhile
  (`Scene::uploads_waiting`): tests `staged` (no frame over the budget, a chunk shown only once whole, a replaced one
  dropped) and `game_local` `no_mesh_is_handed_over_while_the_scene_is_still_writing_one`, red with the wait ignored
  (288 meshes handed over), green. The sky volume is still copied on the main thread (`padded_box` 0.12 s, the copy
  itself); sending the worker the chunk and its neighbours instead would need the workers to hold the streamed world.
  **Not done:** the flood light off the main thread (`LightMap::load`, now the largest main-thread cost: `run_from`
  0.26–0.40 s self, and `mesh_dirty`'s worst frames at 6×, 18–21 ms, are one chunk's light). It is a larger change than
  this round's box: the light map is the main thread's state (edits relight it at once, meshes read its padded light,
  creatures and players their flood light), so a worker would have to hold the streamed voxels and the light map
  and answer each mesh start's padded light; a smaller step is lighting a chunk across frames (the BFS resumable
  under the stream budget). The minimap's tiles were not touched: they are under their own 2 ms budget
  (`shared/ui/map.json` `revealed.budgetMs`; `fillReveal` 0.1–0.2 s in the traces). Then a real iPhone check.
- **Round 5 (branch `claude/fps-moving-3`): a chunk's flood light across frames.** `LightMap::begin_load` and `resume`
  run the one-shot load's own steps (each channel's removal queue, the cells lit back, the brightest-first spread)
  a slice at a time, the search's state kept between frames; the streamer resumes it `LIGHT_SLICE_CELLS` (1024) cells
  between looks at the clock while the next slice fits its light budget, and the chunk stays unlit for meshing (its
  own and its neighbours') until it is done, so no mesh starts on half its light. Any other light update finishes it
  first, and so does a change to a chunk the light holds in its column or the ones beside it
  (`VoxelWorld::settle_light_near`); the chunks arriving all round while it lights, not held until their own light,
  leave it be (finishing it at each arrival put 14–19 ms into `jobs.apply` at 6× in the first try). Tests (both
  faces): the light lit 512 cells a slice ends as the one-shot light, every slice within 7 × its cells' writes
  (red with the budget ignored: one slice); an edit mid-light gives the load-then-edit light and matches a relight
  from scratch, and a new chunk arriving beside it leaves it part way (red when any nearby arrival finished it);
  the streamer's `a_big_chunks_light_runs_across_frames_within_their_budget_and_meshes_once_lit` (a 30 ms light at
  an 8 ms budget: red at once, frame 0 spent 30 ms; green, at most 4.8 ms + one slice a frame, meshed only once lit).
  `phone-moving` at CPU 4× and 6× (Low, default world, one run each, against main after round 4):

  | Route | CPU | Build | interval p50 / p95 / p99 | dropped (> 20 ms) | frame.cpu p50 / p95 / p99 | frames > 16.7 ms CPU | mesh_dirty p95 / max | jobs.apply p95 / max |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | walk | 4x | main (round 4) | 16.7 / 18.5 / 18.7 | 0 of 478 | 3.9 / 13.4 / 17.5 | 6 | 7.9 / 13.3 | 2.2 / 3.7 |
  | walk | 4x | this branch | 16.7 / 18.5 / 18.7 | 0 of 479 | 3.9 / 11.3 / 12.1 | 1 | 6.8 / 8.5 | 2.1 / 4.4 |
  | sprint | 4x | main (round 4) | 16.7 / 18.5 / 18.6 | 0 of 479 | 3.5 / 9.1 / 15.7 | 4 | 4.0 / 12.7 | 2.3 / 4.5 |
  | sprint | 4x | this branch | 16.7 / 18.4 / 18.7 | 0 of 479 | 3.4 / 10.1 / 12.0 | 0 | 4.6 / 8.4 | 2.3 / 4.4 |
  | fly | 4x | main (round 4) | 16.7 / 18.3 / 18.6 | 5 of 609 | 3.7 / 12.4 / 17.8 | 12 | 5.8 / 13.5 | 2.4 / 5.3 |
  | fly | 4x | this branch | 16.7 / 18.3 / 18.6 | 2 of 613 | 3.6 / 11.7 / 12.6 | 1 | 6.0 / 8.1 | 2.3 / 5.4 |
  | walk | 6x | main (round 4) | 16.7 / 18.7 / 33.3 | 17 of 461 | 5.7 / 19.9 / 25.4 | 29 | 10.8 / 17.9 | 3.4 / 6.4 |
  | walk | 6x | this branch | 16.7 / 18.6 / 32.0 | 8 of 471 | 5.9 / 13.2 / 17.8 | 6 | 7.1 / 8.4 | 3.3 / 5.8 |
  | sprint | 6x | main (round 4) | 16.7 / 18.5 / 32.8 | 11 of 470 | 5.2 / 13.0 / 23.1 | 12 | 5.0 / 18.6 | 3.4 / 7.3 |
  | sprint | 6x | this branch | 16.7 / 18.6 / 18.7 | 4 of 478 | 5.2 / 12.9 / 14.8 | 2 | 6.4 / 8.8 | 3.4 / 7.7 |
  | fly | 6x | main (round 4) | 16.7 / 33.2 / 48.8 | 49 of 551 | 5.5 / 21.1 / 28.1 | 36 | 9.3 / 21.2 | 3.4 / 8.3 |
  | fly | 6x | this branch | 16.7 / 32.9 / 34.5 | 43 of 562 | 5.6 / 15.0 / 23.9 | 16 | 6.7 / 8.4 | 3.5 / 8.2 |

  **The 6× flight's worst `mesh_dirty` is 8.4 ms (21.2 before; the target was under 16.7)**, every route's at 4× and 6×
  under 9.1 ms. Frames over 16.7 ms of CPU at 6×: 77 → 24 over the three routes; dropped frames at 6×: 77 → 55. The
  6× flight's worst frames now are `ticks` (13–20 ms: the prediction's ticks, the terrain collision loading while
  flying), not the loading: the next cut there. Still open: a real iPhone check while moving.
- **Round 6 (branch `claude/fps-moving-4`): the prediction's ticks.** A tick of 13–20 ms in the 6× flight is one
  tick (`ticks.count` 1), not a catch-up of several, and its time is the terrain collider (`Players::tick_terrain`):
  natively, on a streamed world like the client's, a tick that reaches new chunks takes up to 1.4 ms building them
  (`ensure_box`) and up to 1.6 ms putting cells in the voxel collider (`catch_up`: the cells in the player's reach,
  then `COLLISION_CELLS_PER_TICK`, 8192, more of new chunks a tick), ~8–10 ms each at 6×; Rapier's step is
  ~0.4 ms a tick. **Cut:** the prediction's tick puts fewer of those background cells in on a phone
  (`Players::set_collision_cells_per_tick`, data: `shared/render/streaming.json` `collisionCellsPerTick`, desktop the
  server's 8192, phone 1024); the cells within the player's reach still go in at once whatever the budget, so the
  player moves the same, and the server is unchanged. Test `dwell-physics` `collision_budget`
  `a_smaller_collision_budget_bounds_a_ticks_cells_and_moves_the_player_the_same`: red with the budget ignored (a
  tick put 8437 cells in), green (≤ 1024 + the reach's), and the run's feet equal the default budget's on every one
  of 600 ticks across a chunk border; `streaming` pins desktop at the server's budget and the phone's below it. The
  controller suites pass on both faces (`cargo test -p dwell-physics`, 263 tests, and again with `DWELL_FACE=b`). Main's #642 (the
  `PinchGrip` contact hook, contact recycling off for the player's pairs) measured with it (the last column): no
  cost on the tick here, mean and p95 within the runs' noise. `phone-moving`, ms:

  | Route | CPU | main (round 5) ticks mean / p95 / max | this branch, before #642 | this branch with #642 | frames > 16.7 ms CPU (main → branch) | dropped (> 20 ms) (main → branch) |
  | --- | --- | --- | --- | --- | --- | --- |
  | walk | 4x | 0.50 / 1.2 / 11.7 | 0.54 / 1.5 / 8.2 | 0.42 / 1.3 / 8.3 | 1 → 1 | 0 → 0 |
  | sprint | 4x | 0.34 / 1.0 / 11.1 | 0.45 / 1.4 / 7.9 | 0.41 / 1.3 / 8.2 | 0 → 0 | 0 → 0 |
  | fly | 4x | 0.62 / 1.7 / 14.1 | 0.73 / 2.0 / 11.2 | 0.67 / 2.0 / 10.8 | 1 → 1 | 2 → 2 |
  | walk | 6x | 0.83 / 1.7 / 17.5 | 0.80 / 1.9 / 11.6 | 0.68 / 1.9 / 12.6 | 6 → 2 | 8 → 5 |
  | sprint | 6x | 0.61 / 1.6 / 15.8 | 0.72 / 2.2 / 11.7 | 0.62 / 1.7 / 10.9 | 2 → 2 | 4 → 8 |
  | fly | 6x | 1.05 / 2.5 / 19.8 | 1.25 / 3.9 / 16.4 | 1.12 / 3.3 / 18.8 | 16 → 8 | 43 → 37 |

  The 6× ticks' worst: walk 17.5 → 12.6, sprint 15.8 → 10.9, fly 19.8 → 18.8 (one frame; the flight's p95 2.5 → 3.3,
  the cells within reach now going in as the player reaches them). What is left in the worst ticks is building a
  newly reached chunk's collision (`ensure_box`, ~1.4 ms natively): building the chunks ahead of a moving player
  between frames was tried and parked (on the test's generated world the builds ahead read neighbours that then
  changed, and their rebuilds landed in the ticks; it needs a streamed-world test). Still open: that, and a real
  iPhone check while moving.
- **Round 7 (branch `claude/collision-ahead`): a newly reached chunk's collision built ahead.** The chunks a
  moving player (≥ 1 m/s) is heading into are built before its reach gets there, a few a tick
  (`TerrainCollision::ahead_chunks` / `ensure_ahead`; data: `shared/render/streaming.json` `collisionAhead`, 1 s of
  travel, ≤ 48 m, the reach + 1 m; 2 chunks a tick on the server and a desktop, 1 on a phone), and their cells go in
  first from the background budget. Round 6's parked problem is handled: a chunk is built ahead only once the world
  holds (or generates) the 26 chunks around it, so a streamed neighbour's arrival never rebuilds it. A standing
  player builds nothing ahead and its cells go in in the old order (the explosives debris test, chaotic, settled in
  17.95 s instead of 9.75 s while a standing player's chunks were reordered; now the same as main, and the golden
  five-player trace unchanged). Tests `dwell-physics` `tests/collision_ahead.rs` (both faces, `DWELL_FACE=b`, and
  far out): sprinting and flying (levels 4 and 6, the phone's 1 a tick) across chunk borders build no chunk on the
  tick that reaches it and never stand the player in an unbuilt chunk, red without the look-ahead (each test checks
  its own run without it reaches chunks unbuilt); the budget holds with many chunks ahead; on a streamed world (the
  client's) every build is the look-ahead's, one a tick, none a rebuild (red with it off: tick 4 built when reached);
  the feet equal the run without it on every tick. Measured natively (`measure_the_tick_cost_with_and_without_the_look_ahead`,
  ignored: 600 ticks over the seed-0 terrain, the path pre-generated; `Players::tick_terrain` ms, a cloud container):

  | Run | cells/tick | ahead/tick | reached unbuilt | built ahead | mean | p99 | max | ticks > 2 ms |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | sprint | 8192 | 0 → 2 | 10 → 0 | 0 → 20 | 0.044 → 0.090 | 1.11 → 1.39 | 2.93 → 1.98 | 2 → 0 |
  | fly 6 | 8192 | 0 → 2 | 62 → 0 | 0 → 66 | 0.172 → 0.192 | 2.38 → 1.84 | 3.35 → 2.67 | 8 → 4 |
  | fly 6 | 1024 (phone) | 0 → 1 | 62 → 0 | 0 → 66 | 0.145 → 0.152 | 2.36 → 0.92 | 3.25 → 1.49 | 7 → 0 |
  | fly 8 | 1024 (phone) | 0 → 1 | 94 → 3 | 0 → 95 | 0.120 → 0.138 | 1.83 → 1.19 | 3.21 → 1.60 | 4 → 0 |

  The work is the same or a little more (a chunk beside the path is built too), spread: the phone's worst terrain
  tick about halves, none over 2 ms. At fly level 8 one a tick lets 3 of ~95 chunks be reached first. Not measured
  in the browser (no GPU in the cloud session): the `phone-moving` bench at CPU 6× before and after, and a real
  iPhone check while moving, are left.

### 71. "Starting the graphics" takes a long time with no elapsed time shown (fixed after 0.52.101)

Owner, 2026-11-11: "'Starting the graphics' now takes a long time without showing elapsed time." The stage is
painted before its work (`client/src/ui/startStages.ts`), but `Client.create` then makes the renderer in one
long main-thread task, so the screen can't repaint and the stage's timer stands still until it is done.

Measured 2026-11-11 (bench `idle-spawn`, M-series Mac, Chrome's Metal shader cache emptied for a cold
start; the bench now prints the start's frame gaps, long tasks and `dwell:create:*` marks): the
premise above is wrong. `create` holds the main thread ~40 ms (the atlas 25, the characters 8, the
rest ≤ 2 ms each; no long task in the stage). Cold, the stage is 1.8 s, of which the device request
is 1.5–1.75 s (warm 7–125 ms), and the page's frames stutter (gaps of 170–800 ms). Then the GPU
process compiles the renderer's pipelines for **9.0 s** with the page painting **no frame at all**
(one 8.9–9.0 s frame gap, warm: none over 400 ms), so the screen stands on its last paint, "Starting
the graphics… 1.8 s"; the join waits on the compile (5.2–11.4 s cold vs 0.1–0.2 s warm). First step
(this change): the compile is its own stage, `shaders` "Preparing the shaders", from `create`'s end
to `Client.gpuSettled` (a queue fence), beside the world's stages, so the timeline and the frozen
screen name it (test `startStages.test.ts` "shows the GPU's compile after create as its own stage",
red then green).

**Fix:** the renderer makes its pipelines lazily (`render/pipeline.rs`: `Lazy`, built on first use;
36 of the 38 that `with_samples` made, the water tiles' two left). While the loading screen is up the
frame's draw waits for `Renderer::warm_pipelines`, which builds one pipeline a frame and the next only
once the GPU has done the last (a queue fence), so the GPU process compiles them one at a time with
paints between; a tier that is off (shadows, distant shadows, clouds, light shafts) is not warmed and
its pipelines are made when it is switched on. Cold, after: the longest no-paint gap after `create`
is **683 ms** (before 9.0 s); the longest of the whole start 815 ms, in the device request; playing
**14.1 s** (before 15.1–15.6 s); warm unchanged (7.45 s, no gap over 160 ms). Tests: `render::tests::
a_renderer_makes_its_pipelines_lazily_and_warms_them_in_batches` (38 made up front before: red, then
green with 2) and `a_tier_switched_off_is_not_warmed_and_is_made_on_first_use`. Left: the device
request itself (~1.7 s cold, gaps to 815 ms), Chrome's.

### 68. LOD holes and tall walls near a 4400 m summit (fixed after 0.52.92)

**Cause:** the renderer's far pass, not the LOD. Its near plane moved out with the eye's altitude over a
fixed 1024 m "terrain top" (`TERRAIN_TOP_M`): with the eye at 5300 m it sat at 0.8 × 4276 = 3421 m, so
the cone 0.9–2 km away was clipped from the far pass, and the near pass reaches only 1024 m — the sky
showed through, the coarse sections' skirts beyond it stood as walls. It moved with the camera (from
(500, 7000, 1500) the hole was the whole near half of the cone). Now the top is the higher of 1024 m and
the highest box of the sections, stand-ins and chunks shown (`render/mod.rs` `far_pass_near`,
`drawn_top`). Test: `dwell-client` `render::tests::the_far_pass_keeps_terrain_drawn_over_the_default_top_from_above_it`
(red: near plane 3420.8 m; green after); `dwell-lod` `the_lod_covers_the_cone_with_the_player_flying_over_the_summit`
(both faces) pins the selection with the player in the air as in game (passes before and after: the
selection was never the cause). In Chrome on the GPU the summit view is whole (session scratchpad
`lod-bugs/run4/v68b/summit.png` before, `lod-bugs/after68/v68b/summit.png`, `high.png` after).

Found 2026-11-10 (0.52.27) looking at the tall peak in game: `?worldgen=test:tall_peak&seed=7&fresh=1&at=500,5000,-866`,
camera at (500, 5300, 34) looking down 45° toward −Z into the crater (bench `--compare`, the `summit`
configuration). The cone's flank shows a hole (the sky and stars through it, lower right) and tall
vertical grey walls where LOD sections at different levels meet, around the crater. From 20 km and
from the cloud deck the cone is whole. Suspects: the LOD sections' bounds or skirts at heights the
default world never reaches (~4400 m, ~8800 rows), or the selection near a camera far above the
full-detail chunks. Next: `__dwell.state().lod` at that view, and `tests/tall_peaks.rs`'s LOD levels
checked for neighbouring sections' seams.

Narrowed 0.52.29 (natively, `dwell-lod` `the_lod_covers_a_4800_m_cone_seen_from_its_summit`, both faces;
passes): the summit view over the real tall-peak terrain, generated and meshed for real with the player's
chunks streamed on the rim, settles with every column of the cone in view (3.2 km each way, 8 m apart)
covered in plan by a drawn surface, a shown skirt or drawn chunks. So the selection leaves no hole there,
and the one seam it finds — ~100 columns (face A) where the ground crosses a horizontal section boundary
between a coarse section and the finer ones over it (e.g. level 5 j 70 under level 4 j 142 at 3584 m) —
is closed by the coarse section's top skirt. Ruled out: the column bounds (the bounds and the cells come
from the same columns), the build volume (the summit is inside it), the selection. Still suspect: what
the plan view can't see — a skirt or surface drawn but facing away (culled) or clipped, the side skirts
as the "walls" (on 128 m cells a side skirt stands up to the column's surface, tens of metres on the
cone's slope, in the riser's colour), the renderer's per-section culling bounds at ~9000 rows, and a
stand-in drawn clipped.

In Chrome on the GPU (0.52.29, `?loddebug=` switches; screenshots in the session's `peaks2/run1`): at
the summit view the grey walls and the flat grey planes around the crater are all **skirts**: `skirts`
draws them magenta, and with `noskirts` the sky shows through where they were. So the ground is
missing over those areas and the skirts are only what shows in the gap. Per-section culling
(`nocull`) and stand-ins (`nostandins`) change nothing, so neither is the cause. The level tints put the
planes at level 6. The LOD's own state in game: every column within 2.4 km of the crater has drawn
sections stacked through its ground (levels 3–5), nothing is waiting, the cache is at 252 of 256 MB and
the error scale is 3.06. Natively the same view settles with every column drawn up to its ground, at
the game's options (3 px, 128 m, 256 MB) and at a 48 MB budget too. Over a 3.2 km box, levels 2–6, the
column bounds never call a section empty that has solid cells. So the selection, the bounds and the
generator agree natively, and the game differs. Next suspect: what the game's sections are made from.
The job pool is created only once the test world's maps are installed (`world_maps`, `WebJobs::new`), so
the plain race is ruled out. But any instance that builds a generator without them would compute the
seed's own ground, which has no cone. After that, the meshes as uploaded. Next: in the
page, compare a drawn section's mesh (or its column surface) at a hole column with the native one.

Checked 0.52.37 (ADR 0074 B7): an instance that already held the seed's own map ignored a test world's
installed map (`worldmap::cache::install` kept the first), and the portal sites were cached by seed
alone; both fixed (an install replaces a map whose worldgen config differs, `tests/worldgen_config.rs`
red → green; sites keyed by the faces' configs). **Not the cause:** in Chrome on the GPU, a fresh
`?worldgen=test:tall_peak&seed=7&fresh=1&at=500,5000,-866&loddebug=skirts`, camera (500, 5300, 34)
looking 45° down, still shows the stars through the crater's flank and magenta skirts around it
(session scratchpad `chisel-b7/tall-peak-summit-skirts.png`). Still open; next as above.

### 70. The starter world reloads the tab on iPhone while loading the terrain (fixed 0.52.68)

Owner, 2026-11-11 (iPhone 17, iOS Safari, 0.52.65): "I can't load the game on mobile, it restarts partway
through loading map chunks steps. Also sometimes it'll say 'a problem repeatedly occurred'"; then "it's
the starter world that's broken not the game". Safari kills a tab over its memory limit (~1–1.5 GB with
the GPU's share). Measured on the bench (`--touch`, a 393 × 852 at 3× phone page, the mobile tier, Chrome
on the M1's GPU; the F3 memory line's `memory()` at the end of loading and 30 s later):

| World | Total at load | Server | World workers (2) | Core | GPU meshes (LOD cache) |
| --- | --- | --- | --- | --- | --- |
| Default, 0.52.67 | 746 MB | 62 | 79 + 77 | 98 | 363 (240) |
| Starter, 0.52.67 | **1,467 MB** | **284** | **277 + 277** | 115 | 440 (309) |
| Starter, shared biome set | 995 MB | 114 | 114 + 114 | 139 | 442 (311) |
| Starter, 0.52.68 (both fixes) | **850 MB** | 114 | 114 + 114 | 138 | 299 (168) |
| Default, 0.52.68 | 676 MB | 59 | 77 + 77 | 97 | 295 (173) |

Two causes. (1) A many-biome world's biome set holds whole-map grids (the biome field's coast, fresh
water and rain, the erosion's drainage: ~60 MB a face natively, more in a WASM memory, which never
shrinks), and every generator built its own: a job worker makes four of the world (its terrain, the
chunk, LOD and bounds generators), each with both faces, each face's set built twice (the build's, then
the worldgen config's): 20 sets in a worker (`tests/shared_biomes.rs`, red: 20). The default world's one
biome has no grids, so only test worlds paid. Fixed: `terrain::shared_biomes` builds a map's set once per
process and every generator shares it (red 20 → green ≤ 2). (2) The LOD's error scale coarsened ×1.15 a
second from 1, so a phone's 96 MB cache held 3.4× its budget (326 MB of sections) at the end of loading
and fit only ~18 s later; it now steps by the overshoot, ×√(in use / budget) between 1.15 and 2
(`dwell-lod` `coarser_step`; `a_fresh_view_far_over_the_cache_budget_fits_it_within_seconds_…`, red:
13.5 s → green). Left: the 850 MB is not measured on the iPhone itself (Safari has no memory readout
the page can read; the F3 memory line is the game's own count); the starter's grids could shrink further
(f16 grids, the drainage's height copy of the map), and the server and the world workers still hold one
copy each.

**The grids shrunk (pending release, 2026-11-11).** Natively measured, seed 7, both faces of a
process (`tests/starter_memory.rs`, `BiomeSet::grid_bytes`; each face's map 1002 × 1002 cells, 79 % sea):

| Grid (one face) | Before | Now | How |
| --- | --- | --- | --- |
| Biome field coast | 3.83 MB | 0.98 MB | stored by its exceptions: 0 over the sea |
| Biome field fresh water | 3.83 MB | 3.83 MB | dense f32 (no common value) |
| Biome field rain | 3.83 MB | 0.98 MB | by its exceptions: the sea's flat rate |
| Drainage distance | 3.83 MB | 0.80 MB | by its exceptions: 0 on a line (the sea) |
| Drainage line height | 3.83 MB | — | read from the world map at the line's cell |
| Drainage accumulation | 3.83 MB | 0.60 MB | per cell, by its exceptions (1); read at the line's cell |
| Drainage source | 3.83 MB | 0.80 MB | by its exceptions: a line is its own source |
| **Both faces (a process)** | **53.6 MB** | **15.9 MB** | test bar 20 MB (red at 53.6) |

`grid::SparseGrid` keeps a default and the cells whose bits differ from it, so every read is the dense
grid's value exactly: the starter's terrain is pinned bit for bit on both faces
(`the_starter_worlds_terrain_is_unchanged`: the grids' reads, columns every 128 m, chunks and LOD
sections; recorded before the change) and the build's goldens are unchanged. Build scratch (the
drainage's sort order and sources, the biome field's wet and sea masks) is dropped as soon as it is
used, and face A's set now holds ~8 MB while face B's is built, so a WASM memory's high-water mark falls
too. Not done: f16 or quantized grids (they would change the terrain, a new compatibility line); lazy
grids per process (the server, the chunk worker and the LOD worker each generate the biome surface and
the erosion, so each reads every grid). Expected ~37 MB less in each of the three processes (~110 MB
of the 850 MB); the page's numbers are to be re-measured on the bench (`memory-phone --touch`).

**Re-measured, 0.53.2 (2026-11-11)**, the same method (`memory-phone --touch --compare` with a `{"worldgen":
"test:starter"}` config, the M1's GPU; MB at the end of loading, 30 s later in brackets):

| World | Total at load | Server | World workers | Core | GPU meshes |
| --- | --- | --- | --- | --- | --- |
| Default, 0.53.2 | 662 MB (583) | 60 | 77 + 77 (+ 20 + 22) | 96 | 285 (206) |
| Starter, 0.53.2 | **661 MB** (588) | 83 | 83 + 83 (+ 16 + 15) | 99 | 258 (184) |

The starter now reads the same as the default world (850 → 661 MB at load): the grids' cut took ~31 MB
from the server and each big world worker, as expected. "One world worker on phones" is not needed for
the memory: nothing in the starter dominates any more; the GPU meshes (the LOD's cache and the near
chunks) are the largest share in both worlds, then the two big world workers. (The two smaller workers,
~20 MB each, are the second pool's.) Still not measured on the iPhone itself.

### 67. The minimap fragmented, black-edged and coarse when moving fast (fixed pending release 0.52.10)

Owner, 2026-11-10: "The mini map gets all fragmented when moving fast, it should always show the full
width and height of what's around you, it's leaving black edges" and "the mini map is showing a coarse
view sometimes. It shouldn't ever be coarse." Columns the scan found no top in (not streamed yet, LOD
only, or past its reach) were drawn from the 8 m explored cells (coarse), or left transparent until
their 8 m generated tile came (black). Fixed: they are drawn from the generator's 1 m tops, the big
map's closest level's tiles, prefetched a tile ahead of the disc (`minimap::Generated`, ADR 0068's
0.52.10 amendment). Red → green: `minimap_tests.rs`
`the_disc_shows_unloaded_ground_at_one_metre_never_coarse_or_black` (both faces; failed on an explored
cell's colour with the old fill). With it, the big map open now keeps building every level's tiles
until done (`minimap.test.ts`, red → green).

### 66. Dashed gaps along a river's water steps seen from upstream (fixed pending release 0.52.6)

Owner, 2026-11-10: "Top of water slopes from up river looking down, have some 'gap' artifacts" (thin
see-through lines along the edges of the river's ½ m water steps). The step's faces met exactly, but
the pools' tops were merged into long rectangles while each pour slope and riser is one cell wide:
their corners lay inside the tops' long edges (T-junctions), and the rasterizer cracked along each
crease. Fixed: tops within two columns of a step are drawn cell by cell (`mesher.rs` `top_on_step`,
WATER_RENDERING.md §14). Red → green: `mesher_tests.rs`
`a_water_step_has_no_t_junctions_along_its_creases` (both faces, 161 → 0); also
`a_water_step_is_watertight_seen_from_upstream` (rays from upstream, green before and after: the
geometry had no real hole). Not seen in the browser: the bench's river at seed 7 showed no step in
view, so the fix is checked by the test only.

### 65. Below a dam, a dried river's chunk woke and slept for ever (fixed pending release 0.52.6)

*Found 2026-11-10: `tests/water.rs` `the_river_below_a_dam_across_seed0s_river_dries_to_the_next_inflow`
failed on main from 0.52.0 ("the dry river's chunks sleep": 1 awake), no water cell left.* Since
0.52.0's flat river beds (#62) the drained reach below seed 0's dam keeps a film of 0.1–0.5 mm on a
level bed. Cut off from its rest, it runs off by `runs_on` in proportion to its depth, so it only
thinned; its chunk fell asleep still owing that drain, woke ~90 s later to take it, stayed awake its
10 s calm window and slept again, round and round (the test caught it awake at 600 s). Fixed: a river
column out of its rest (`share` 0, a map flow, generated water) still draining under 1 mm soaks into
its bed (`water.rs` `FILM_SOAK`); a wetting front (net inflow) and still water (the basin tests'
conservation) are untouched. Red → green: that test (1 → 0 awake); the rest of `--test water` and
the grid's unit tests pass.

### 64. A frame drop (60 → 45 fps) every ~13 s while moving (fixed pending release 0.52.3)

Owner, 2026-11-10: "If I'm sprinting and hopping around I notice I get a periodic frame drop of about
15FPS from 60 to 45 about every 13 seconds or so", later "while walking and standing still too" (M1
Air, Chrome, a local world). Not distance-periodic and not in a fresh world: the bench's 58 s runs
standing, sprinting with hops and at a Retina window size on seed 7 had no frame over 18.8 ms. It
grows with the world explored: the explored map (ADR 0068) saved every 10 s while cells change by
reading the world's whole record from IndexedDB, merging every explored cell into it and writing it
back, all on the page (structured clone both ways). With 100 000 explored cells (a few hours' play)
a walk dropped frames of 134 and 151 ms, ~10 s apart (frame.cpu 2–23 ms: the stall fell between
frames, in the IndexedDB callbacks). Fixed: a save hands the store only the cells changed since the
last one, and the store merges them in its own worker (`client/src/ui/exploredStore.ts`,
`exploredWorker.ts`); the same 40 s walk on the same 100 000-cell record: max 18.8 ms, the cells
still saved. Tests: `exploredStore.test.ts` (one more cell saves one cell; saves merged one at a time
give the whole save's record; a record of another cell size keeps earlier saves under `cellsByM`, red
before the fix: it kept only the last save's cells). The stall itself is browser timing, measured with
a scratch Playwright repro that seeds the record (no bench step seeds explored cells yet).

### 63. Fallen logs settled with mismatched half rings (fixed pending release 0.52.2)

Owner, 2026-11-10: "sometimes when trees fall and settle, the rings/logs end up offset, so it's
like an upward facing half ring stacked on a downward facing half ring?" A lying log (axis x or z)
is two ½ m cells, its lower and upper half, each squared off where it joins the other. Settling
itself pairs a trunk's cells correctly at any row, odd ½ m heights included (checked natively for
both turns about x and z and odd lengths). Cause: the join rule (ADR 0072 §2) joined any two cells
of one group and axis beside each other, so a log lying one row higher or lower than its neighbour
(trunks felled side by side on uneven ground, or one lifted a row by `settle`) had its lower half
squared against the other's upper half: each octagon lost a corner and the caps' bark rings broke
into offset halves. Fixed: across a level side, a lying log's cell joins only the same half, the
half read from the log cells it joins above and below (`octagon::joined_mask`); level logs still
join full width, standing logs are unchanged. Test (both faces, red before the fix):
`felling::tests::trunks_settled_side_by_side_a_row_apart_keep_whole_octagons`.

### 62. River beds rose into dry grass humps across the channel (fixed pending release 0.52.0)

Owner, 2026-11-10 (0.51.18, seed "0"): "On rivers there's a bug where they don't go all the way
through, there's these grass sections that are a few blocks higher than the river bed, water kinda
waterfalls over them a little." At (-3845, 20041) the water grid's floor ran 397.5 m, rose to 399 m,
then stepped down a row at a time to 394.5 m. Cause: a **chute** (ADR 0059: a reach whose surface
falls faster than a row every 2.5 m, `river_rows.rs`; also a river's column two rows over another's
water beside it) was drawn as a dry bed a row under its surface, over the pool above's bed (its
river's depth, 1-3 m) and, being dry beside water, raised a row over that pool's water by the
waterline rule. Fixed: no chutes; every column of a channel is cut to its river's depth under its
own row like any reach, wet, so the bed only falls downstream (`river_rows.rs` removed). Where a
river joins one lower than it reaches, its surface steps down to the other's water a row a cell
(within two cells along an axis), as water, so no wall of water stands there either. Spawn points of
seeds 0 and 7 (both faces) unchanged; the worldgen goldens unchanged (no golden chunk holds a chute). Changes the
terrain a seed generates near steep rivers: a new compatibility line, 0.52.0. Test:
`a_rivers_bed_never_rises_downstream` (dwell-worldgen `terrain.rs`; seeds 0 and 7, both faces, the
owner's site; red: "(-3846, 20043) in river 42's channel is dry at 399").

### 61. Chickens drawn pure white

Owner, 2026-11-10: "Chickens are showing up pure white." The chicken's (and the kitty's) source mesh
had its own white vertex colours, so the importer's palette colours went into a second layer
(`COLOR_1`) and the game, which reads `COLOR_0`, drew them white. Fixed in 0.51.22: the two GLBs'
colours moved to `COLOR_0`, and `shared/models/blender_import.py` removes a mesh's own colour layers
before adding ours. Test: `every_model_is_coloured_not_plain_white` (dwell-models; red on the old
GLBs: "kitty: one colour only").

### 59. On a slow device the loading screen waited its whole 20 s timeout (fixed in 0.51.8)

Found 2026-11-10 from CI: `e2e/join.spec.ts:55` and `:113` ran into their 30 s test timeout on most main runs
since 2026-11-08 (before 0.51.3, which was first suspected), and the few that passed took 29.2-29.8 s: the
screen never opened on the terrain, only on its 20 s `timeoutS`, and the page's start and the fade at CI's
~5 fps took the rest. Natively, on the flat world with the LOD, it opened on the near ring in ~150 frames
at 60 fps but timed out at 5 fps with 168 of 179 chunks shown. Two causes: (1) above the player, the level-1
sections made on the way down to the forced chunks (`FORCE_CHUNKS_AFTER_MS`, which a slow page reaches
before the LOD's levels have loaded) sat unclassified under an empty level-2 section, and
`shows_nothing_at` stopped at them instead of the empty one above; (2) below, the ground chunks' level-1
sections waited for their partners beyond the ring to be meshed, and the streamer kept only a few meshes
in flight a frame, the workers idle most of each 200 ms frame. Fixed: `shows_nothing_at` skips sections not
yet classified, and a slow page keeps up to 8x the chunk meshes in flight (`SLOW_FRAME_MESHES_MAX`,
`pool.rs`). Pinned by `with_the_lod_the_loading_screen_opens_on_the_terrain_at_a_slow_pages_frame_rate`
(dwell-client `game_local.rs`; red: timed out at 20 s with 168/179; green: opens on the near ring).

### 58. On a slow device a walk's start or stop was corrected by up to 3 ticks of walking (fixed in 0.51.2)

Found 2026-11-10 in the bug 54 work: `a_device_at_under_two_frames_a_second_walks_and_jumps_without_snapping`
(dwell-client `game_local.rs`, 48 server ticks a frame, CI's 800 ms frames) passed by luck. With 0, 1 or 3
frames more on the ground before the slow frames its walk's correction was 0.08–0.17 m, with 2, 5 or 8 it
was 0.25 m, over the 0.2 m bar. Cause: the client held its prediction while 45 of its inputs were
unacknowledged (`UNACKED_HOLD`, for a stalled server that sends no snapshots), below a slow frame's 48
ticks, so it predicted only 45 a frame and dropped the rest. The server starved for 3 ticks every frame
and repeated the last input for them, so where the walk started and stopped among the starved ticks set
how far the server walked past the prediction. Fixed: `UNACKED_HOLD` is `MAX_TICKS_PER_FRAME` + 30 (90,
under the server's 96-input queue), so a frame's whole catch-up is predicted and sent. Pinned by
`a_slow_devices_prediction_matches_whatever_the_phase_of_its_frames` (0–8 extra frames before the slow
ones; red: a 0.25 m correction after 2, the server starving 3 ticks a frame; green: 48 ticks a frame, no
starved ticks, no correction).

### 57. iOS Safari: touch stops doing anything (no look, taps neither break nor build)

Owner, 2026-11-09: "a really random iOS Safari bug where tapping and dragging stops doing anything
at all, no looking, tapping doesn't break or build. Game is fully responsive." Cause (found in code,
not reproduced on a device): the touch controls hold one finger per zone (`TouchControls::look_down`
/ `stick_down` ignore a new finger while one is held). iOS Safari can drop a finger's pointerup or
pointercancel (a system gesture, the controls hidden under the finger), so that finger stayed held
and every later one was ignored. Fixed in 0.50.79: when the page sees no finger down (`touchend` /
`touchcancel` with no touches left), loses focus or is hidden, held fingers are released
(`all_lifted`, a lost held build ends); a zone that loses pointer capture lets its finger go.
Tests: `a_finger_whose_lift_never_arrived_does_not_block_the_next`, `a_tap_after_a_lost_lift_still_taps`,
`a_held_build_whose_lift_never_arrived_ends_when_a_new_finger_comes`,
`a_new_stick_finger_takes_over_a_lost_one` (dwell-game touch; red: the second finger was ignored).
Check on the device: if it still happens, lifting every finger once should bring touch back.

### 55. Walking animations played while standing still on a moving body (fixed in 0.50.65)

*Reported by the owner, 2026-11-09:* "For some reason walking animations play while standing still on
moving physics objects." Two causes. The controller's state was its target velocity, which includes the
platform's carry, so a player still on a raft was `Walking` (on the wire too, for everyone); and the
animator's speed (the walk's choice and its clip rate) and the footsteps' strides were the world's
velocity. Fixed: `step_state` takes the carry (`base_velocity`) off; the animator reads the velocity
over the moving ground (your own less `base_velocity`; a remote's less the velocity of the drawn body
under its feet, `Pieces::ground_velocity`); strides are walked over that ground (`MoverSample::carry`).
Walking against a raft's motion, still in the world, walks and steps. Pinned by `dwell-physics`
`standing_still_on_a_moving_platform_is_idle` and `walking_on_a_moving_platform_walks_even_against_its_motion`
(red: `Walking` / `Idle`), `dwell-client` `a_remote_still_on_a_moving_body_is_idle_and_one_walking_on_it_walks`
and `your_arms_still_on_a_moving_body_are_idle` (both faces; red: `walk`), `the_ground_velocity_is_the_moving_body_under_the_feet`,
and `dwell-game` `footsteps_are_walked_over_the_moving_ground_carrying_the_mover` (both faces; red: 0 steps against the raft).

### 53. Edited ground looked speckled with dirt from far away (fixed in 0.50.51)

*Reported by the owner, 2026-11-09:* chunks edited by water "look like they have speckled dirt instead
of grass at lower LODs". An edited chunk's level-1 section is the downsample of its cells, and where the
ground steps up by one ½ m row across a LOD cell's top, that LOD cell (three of its eight cells filled)
is air and the one under it showed the dirt under the higher columns' grass; the generated section
shows the surface's grass there. Fixed: a surface cell of a downsample (filled, air over it on its face)
takes its columns' tops with the cells of the block over it (`dwell_world::lod::downsample_octant`).
Pinned by `dwell-world` `a_downsampled_step_in_the_ground_shows_its_grass_not_the_dirt_under_it` (both
faces; red: `dwell:dirt` under the air, green: grass).

### 48. Neighbouring chunks falling asleep at different moments of a slosh made or lost water (fixed in 0.49.52)

*Found 2026-11-07 in the work on #41b (the stirred basin's slosh).* Falling asleep, a chunk keeps
the flow across each of its edges as it stands at that moment (0.49.44's `kept`). Two neighbours
that fell asleep at different moments of a swing each kept a different flow across their shared
edge, and with no one stepping that edge the difference was made or lost every second: a stirred
40 m basin 3.5 m deep gained 1.07 m³ in 900 water s (2.5 m³ in 25 minutes). Fixed: a chunk falling
asleep beside a sleeper keeps that sleeper's flow for their shared edge (its balance takes the
difference), so both sides agree (docs/WATER_SURFACE_GRID.md §2). Pinned by `water::tests`
`neighbours_falling_asleep_at_different_moments_of_a_swing_conserve_the_water` (both faces; red
1119.100 → 1120.170 m³, green within 1 L).

### 47. A river slowed right beside an edit (fixed in 0.49.43)

*Found 2026-11-06 by two agents, at the owner's creek (seed 3974502447 by 12850, 330, -3330).* A held
river column's current is the map's (`river_current`: Manning's on the course's mean fall, ~1.28
m/s there), a freed one's its own velocity (its carried flow over its depth, ~0.1 m/s), so a block
set on the bank freed the river within three columns of it and the river visibly slowed there
(flecks, foam, ripples, a swimmer's drift), speeding up again where it was still held. Fixed: a
freed column still its river's (in the rest, with a rest speed) shows the map's current, scaled by
how much of the rest's speed it still runs and blended to its own velocity as its depth leaves its
generated depth (`riverCurrentBandM`; docs/WATER_SURFACE_GRID.md §2c). A dam's pool, a drained bed and
placed water keep their own. Pinned by `water::tests` `a_freed_river_column_runs_as_its_held_neighbours`
(both faces; red 0.100 m/s beside 1.000 held, green within 20%) and
`a_dammed_reachs_pool_keeps_its_own_still_current`.

### 46. A ramp in a chunk otherwise solid under solid ground panicked its collision build (fixed in 0.49.29)

*Found 2026-11-06, writing the terrain-collision rebuild tests for #45.* A chunk all solid under a
solid chunk was built as cubes without reading its neighbours, but a shaped cell in it (a ramp
placed in a dug cell deep down) read them to cull its faces: an index out of bounds, the tick
panicking. Fixed: such a chunk counts as buried only if every cell is a full cube. Pinned by
`dwell-physics` `terrain.rs` `a_ramp_in_a_chunk_otherwise_solid_under_solid_ground_builds` (red: the
panic; green).

### 45. A collapse's falling sand stalled the server's tick for 30 s (fixed in 0.49.29)

*Found 2026-11-06 at seed 0's dam site (#350's bench):* the pit dug beside the wall dropped the
river bank's sand, and the ticks over 25 ms were its falling pieces (764 of the server's 1,118 ms in
the first 4 s; ticks 45 ms, then 27–29). Natively (`dwell-sim` `tests/collapse.rs`
`measure_the_dam_sites_pit_collapse`) 177 sand columns lay packed edge to edge against the cut's
walls; their boxes touched exactly and the solver held the whole raft by the walls' friction, so it
crept down at ~0.2 m/s and every column stayed a body for the 30 s until `maxSeconds` settled it
where it hung (4.5–6 ms a tick natively, 4 of it the physics step). Fixed: each piece cell's box is
drawn in 1 cm a face (`PIECE_SKIN`), its cells merged into fewer boxes (`merged_boxes`), a piece that
hasn't gone anywhere counts as still (`restDrift`), pieces settle after 1 s and together every
6 ticks, and a settle rebuilds only its chunk's terrain collision and the shaped chunks round it
(ARCHITECTURE.md §7.3). Now 5 s of bodies at ≤ 1.4 ms a tick natively; in Chrome the cut's seconds
read 5.1, 4.3, 1.7 ms mean, then ~1.2. Pinned by `tests/collapse.rs`
`sand_packed_in_a_well_falls_down_it_and_settles_in_seconds` (red: 256 columns still bodies at 6 s,
92,160 body-ticks, 18.6 ms mean tick; green: settled in 4.6 s, ~43,000) and
`a_blasts_pieces_land_in_a_heap_and_settle_in_seconds` (red: 108 of 513 left at 10 s; green: none at
12 s), and `terrain.rs` `a_cell_changed_rebuilds_its_chunk_not_the_full_cube_chunks_round_it` (red:
18 builds; green: 1).

### 44. A LOD section computing at the server-jobs worker when the world saved was never recomputed (fixed in 0.49.26)

*Found 2026-11-06, reading the save path for #43.* Since 0.49.14 the browser's local server computes
its modified LOD sections in the server-jobs worker. A section written since the last save whose
recompute was out at the worker when the world saved was saved with its old content and marked clean
(the save flagged only sections waiting to be dispatched), so if the page closed before the next save
the reopened world kept the old content and never computed it again. Fixed: every section still to
compute (dirty, held, or computing, at the worker too: `LodPropagation::recomputing`) is saved dirty
and recomputed on load. Pinned by `tests/lod_server.rs`
`a_section_whose_recompute_is_out_at_the_worker_is_saved_dirty_and_recomputed_on_load` (red: the
reopened world's section not dirty; green: dirty, and recomputed on load with the edit made while
its job was out).

### 43. An edited area looked terraced from far away (fixed in 0.49.26)

*Reported by the owner, 2026-11-06:* an edited area's distant view was a coarse, blocky plateau next
to smooth ground. A modified LOD section (the server's content) was meshed with no column surface
(`surface_in_cells` returned none for any section the server sent), so its columns were drawn at
their cells' tops, whole-cell terraces kilometres wide at coarse levels, beside generated neighbours
drawn at their exact heights. Fixed: a modified section asks the generator for its surface alone (a
pure function of where it is; its cells stay the server's), and the mesher draws each column its
content still tops where generation did at the exact height, an edited column at its cells. Pinned
by `dwell-lod` `a_modified_section_is_meshed_with_its_generated_surface` (red: no modified section's
mesh had a surface; green re-checked after merging main) and `dwell-mesh`
`a_column_whose_top_no_longer_holds_the_surface_is_drawn_at_its_cells`. In the browser at seed 0's
dam site (`?local=1&seed=0&fresh=1&at=2364.5,142,7443.5`, a 32 × 8 × 32 m stone block filled by
`__dwell.tool`, seen from ~300 m up) the ground round the block drew smooth, as its neighbours did.

### 41. Water never dried up below a dam (fixed in 0.49.25)

*Found 2026-11-06, measuring #40; reported by the owner the same day:* "Water never dries up below a
dam." … "Like completely." Natively at seed 0's river (`measure_a_raised_dams_churn`, ignored), a wall
raised across it kept 17–30 water chunks awake for as long as it ran, and the river below the wall kept
its water. Cause: free water changes by the difference of the two layers' flows (WATER_SURFACE_GRID.md
§2b), and the rest layer's divergence is a spring or sink at every column of a river, not only at a
drawn step's lip (the law's θ-weighting spreads each step's pour up its pool: 0.14 m/s mid-pool, 0.99 at
a lip in the fixture), and a sink at the lake a river runs into. Below a dam those springs refilled the
reach for ever and the lake's sink drained it, and a sleeping chunk beside them owed the rest's flow in
full each substep, so it woke, took what films it had and slept again. Three earlier attempts (owing only
an edge's change since sleep; carrying the chunk's rate of change asleep; the rest flow in proportion to
the water left) were dropped (they broke a filling lake, woke resting rivers, and seed 1's untouched
river). Fixed: a free column's rest divergence counts only while it is in the rest (`Water::share`,
latched: out once less than `restCut`, 0.25, of the rest's flow into it comes from columns in the rest;
back over `restBack`, 0.75; `flow.json`), so the cut runs down the rest's own flow from the dam to the
next inflow or the lake, and that reach drains by the law and the carried flow; such a column keeps its
river's flow out past the grid (`runs_on`); the carried flow is upwind (so a hollow keeps its water); a
sleeper owes the rest's flow by its column's share, and drops what it owes past the water it has; and a
column out of the rest is calm only below a tenth of its water's motion. Pinned by `water::tests`
`the_river_below_a_dam_dries_completely` (both faces; red 180 water cells below the dam, 1.05 m deep;
green none, its chunks asleep), `a_hollow_below_a_dam_keeps_its_water_still` (red: at the river's level;
green: under its lip, level, asleep, writing nothing), `a_world_saved_below_a_dam_dries_on_load` (red 180
cells), and `tests/water.rs` `the_river_below_a_dam_across_seed0s_river_dries_to_the_next_inflow` (the
wall at z 7452: red 575 water columns left from the wall to the creek's backwater at z 7526 after ten
water minutes, 8 chunks awake there; green none, none awake). In the browser at the same site (`?local=1&seed=0&fresh=1&at=2364.5,142,7443.5`, the wall by `__dwell.tool`) the 1,150 water cells below it were gone within 10 s real, the bed dry. Untouched rivers still rest exactly
(`a_block_set_in_a_generated_rivers_bed_changes_nothing_else`, seeds 0–2), a dam still backs a river up
(#38's tests) and nothing stands on a raised dam (#40's). `a_dam_across_a_drawn_river_backs_it_up` now
reads the pool below after two water minutes: its fixture's reach below is closed, and its water stays
in it now that the rest's sinks don't take it. **Remaining:** the reservoir behind the dam doesn't fall
asleep once it spills (`measure_a_raised_dams_churn`, 170 water minutes: at z 7452 6–18 chunks awake,
19–30 before, and 0–1,269 cells written a minute, 22–1,264 before, the reservoir spilling on from minute
150; at z 7380 21–32 awake, 20–30 before, and 0–991 written, 7–1,024 before, down to 1 a minute over its
last 20 minutes, 20–46 before); that is the filled reservoir's spill and its ±1–3 cm slosh past the 5 mm
sleep band, not the river below. Open as #41b.

### 42. A river stopped flowing below a fast reach, and further out (fixed in 0.49.24)

*Reported 2026-11-06* (build 0.49.22, seed 3974502447, feet (12833.97, 348.16, -3298.34), yaw
139, pitch -32): "in this spot the river stops flowing too". Every river column of the creek in
view (x 12844–12865, z -3347…-3316) held, asleep, level with its rest. Two causes, both seen in the
browser with `__dwell.waterFlowAt` along the creek
(`?local=1&seed=3974502447&fresh=1&at=12834,348,-3298`): (1) z > -3314 ran at 1.5 m/s and z -3316
to -3344 at 0.10 m/s: the map's course there is held level for 167 m where the land dips (its levels
never rise), and on a segment's own fall of 0 a held river's current was its flow over its depth
alone (0.6 m³/s over 5.4 m × 1 m); (2) past z -3345 nothing: the server sent the currents of the
chunks within 2 of the player's, so 33–48 m out the flow stopped, inside the 40 m it is drawn fully.
Fixed: a held river's current runs on the larger of its segment's fall and its course's mean over
`riverFallReachM` (256 m, `flow.json`) up and down stream (1.28 m/s there), and the currents are sent
as far as the flow is drawn (`waterflow.json` `fadeToM`: 4 chunks, 8 a send). Pinned by
`the_owners_level_creek_runs_as_the_river_round_it` (red: 0.11 m/s),
`a_level_reach_runs_on_its_courses_fall` (both faces' maps; red: 103 and 104 level reaches under
0.4 m/s), `a_level_reach_takes_its_courses_mean_fall` (a fixture course) and
`a_player_is_sent_the_currents_as_far_as_the_flow_is_drawn` (both faces; red: 35 of the 60 chunks
within 60 m never sent). No world or terrain changes: the currents are found as a chunk's water
joins the grid, so saved worlds run on load. WATER_SURFACE_GRID.md §2c.

### 40. Water on top of a dam never drained, even after it was raised (fixed in 0.49.23)

*Reported 2026-11-06, present "for many versions".* "Once water has entered the column (covered
the top of the dam with water) that water will never drain away even if you raise the height of
the dam, you end up with standing water that continues to 'flow over' into the river bed beyond";
"it just goes up and down, never drains or deletes". Screenshots: a stone wall across a river, a
pale slab of water along its raised top, water pouring off its downstream edge. Cause: the rest
layer (WATER_SURFACE_GRID.md §2b) keeps the river as generated beside the water as it is, and a
free column changes by the difference of their flows; where the drawn river's flow changes (a
step's lip, a narrowing, a junction) the rest's divergence is an implicit spring. A column built up
into a dam kept its spring, so the grid kept pouring water onto the dam's top whatever its height;
raising the dam also lifted what stood on it. Not trapped water, nor flooded blocks. Fixed: a
column whose floor is at or over its generated water's level changes by its own flows alone
(`Water::out_of_rest`); its neighbours keep their rest flows, so dams still back rivers up (#38's
tests pass). Read from the state, so saved worlds heal on load. Tests: `water::tests`
`water_on_a_raised_dam_drains_off_it` and `a_world_saved_with_water_on_a_dam_drains_it_on_load`
(both faces; a flat river whose flow begins at the dam; red: 3.9 cm standing on the raised dam, 3
cells drawn over it, and the same after a save and load; green: dry), `tests/water.rs`
`water_on_a_raised_dam_across_seed0s_river_drains` (seed 0 by z 7380; red 20 cells on the raised
top, green none). The river around a dam still never falls asleep (#41).

### 39. Triangle-shaped holes in the water at a river's steps (fixed in 0.49.20)

*Reported 2026-11-06.* "Diamond-ish shaped visual cuts appear in water slopes in rivers": from a
river pool's surface looking upstream at a step, triangles of the bank behind showed through the
water at the step. Cause: a pool's edge over a step is drawn as a slope down across the open cell
beyond it (`mesher.rs` `slope_over`), and the wedge of water under each slope had open ends. Where a
river crosses the grid on the diagonal, its steps are a staircase, so most slopes have an open
cell beside them that pours no such slope; from the lower pool's level the eye looked in through
the open end at the slope's back, and since 0.49.5 (#31) a surface's back seen from outside the
water isn't drawn, so the ground behind showed through (before 0.49.5 these were flat blue
triangles). Not the shader rule: #31's sheets were behind a drawn riser, these had nothing in front.
Fixed: the wedge is closed with a triangle at each end whose neighbour is open and doesn't pour the
same slope (`slope_over`), so the eye meets water from its front there. `mesher_tests.rs`
`a_diagonal_river_step_shows_no_slopes_back_from_the_lower_pool` (both faces: rays from the air over
the lower pool of a diagonal staircase step; red 71 of 1872 rays met a slope's back first, green
none). Checked in the browser at seed 0's river (camera at 6743.2, 94.49, 9641.1, yaw 221.86 from
`goto('water', {minCurrent: 0.05, aim: 'upstream'})` near 6744, 9643): the holes are water.

### 38. A dam didn't raise a level river, and level and shallow rivers had no current (fixed in 0.49.19)

*Reported 2026-11-06.* "Damming should raise the water and does", "I feel like I saw this when the
river was only 1 voxel deep, it didn't seem to have a flow either", then "dead rivers ... the
shallow ones missing currents". At seed 0's dam site (`?local=1&seed=0&fresh=1&at=2364.5,142,7443.5`,
a 32 × 32 × 2 stone wall across the river at z 7452) the water behind the wall rose 2 cm in ~1.7 h
of water time. Cause: since 0.49.0 (G1a, no lips) a drawn river is flat between its steps, and the
grid's rest layer (the water as generated, stepped by the law with its depths fixed) carried the
river's flow only over its steps; on a level reach it carried none, so a dam stopped nothing. The
map's current had the same gap: Manning's speed on a reach with no fall is zero, so about half of
the rivers' channel columns (seed 0: 109 of 209 sampled) were still. Fixed: each generated column
carries the map's river flow (`TerrainGenerator::river_flow`) across its faces in both the water as
generated and as it is, so an untouched river stays put and a dam stops the flow in the water as it
is alone; a held river's current is its flow over its depth where faster than Manning's
(WATER_SURFACE_GRID.md §2b, §2c). Saved worlds are fixed on load (no record change). Pinned by
`a_dam_across_a_generated_flat_reach_backs_the_river_up` (the dam site natively: red 139.50 →
139.51 m in 20 water minutes, green → 140.07), `a_dam_across_a_flat_river_backs_it_up_by_the_maps_flow`,
`a_shallow_flat_reach_runs_downstream_held_and_freed` and
`a_world_saved_before_the_rivers_flow_backs_up_when_dammed` (both faces; red with the flow off: 1.7
cm, a freed reach still, a restored reach still), `a_flowing_flat_river_rests_when_an_edit_frees_it`
(both faces: the flow moves nothing untouched) and `every_reach_of_a_river_runs_level_ones_too` (red:
a level reach still). In the browser the wall raised the water 0.58 m to the banks within 30 s real.

### 37. Drag building into water built one piece and no more (fixed in 0.49.16)

*Reported 2026-11-06.* "Make it so I can drag-build underwater, I notice it doesn't work underwater
for some reason", then "you don't have to be underwater … 2+ dragged out always failed for me." A
held Place whose pieces went into water cells, standing in the water or beside it, built the first
piece or two and then nothing. The server writes a block put into water in its flooded state
(`flooded_for`: stone becomes `stone[flooded=true]`); the client's answer to each drag fill checked
that the cells held exactly the block sent, so a flooded piece read as one the server had left out
(as it skips a cell its view of the body is in). A line then went back to that piece, found its own
block there and waited on it for good. Fixed: a piece counts as built flooded or not
(`build_drag::fill_placed`), with the answer's handling moved out of the game loop into
`BuildDrag::answered`. Pinned by `build_drag`'s `a_stroke_builds_on_into_water` (both faces: a Line
up, a Line across and a Flat into water; red before: one piece after the first for each line) and
`game_local`'s `a_line_drags_up_through_water_from_the_shore_and_from_in_it` (a pool in the
sandbox, the Line from the shore and from the bed; red before: two of the six pieces) and
`a_flat_drags_a_floor_across_a_pools_bed_from_the_shore_and_from_in_it` (a Flat stroke, which
passed before as well: a refused Flat column is not gone back to).

### 36. The bottom half of steep slopes under moving water stayed dry (fixed in 0.49.13)

*Reported 2026-11-06.* "The bottom half of steep slopes is still either not flooded or visually not
flooded, creating more water visual artifacts." BUGS.md #26 again, on the surface grid: a ramp (a
shaped block with a `flooded` state; steep slopes are two, `steep_lower` under `steep_upper`) was solid
to the grid (0.48.2), and the grid's drawing never wrote over a solid cell, so water rising over a
ramp never set its `flooded` state and its open part showed air (nor did it dry when the water went).
Fixed: the grid's copy of the world marks such blocks (`cells::HOLDS_DRY`, `HOLDS_WET`), and drawing a
column floods the ones in its rows and its neighbours' while the water beside or over them stands
half a fill step into their cell, dry otherwise (`Water::flood_near`; written as the `flooded`
property by name, `Write::flood`, checked against the world as other writes are). Pinned by
`water_risen_over_a_steep_slope_floods_its_ramps_and_dries_them_when_it_goes` (both faces; red before:
the steep slope's lower ramp stayed dry under the flooded pit).

### 35. The status line read 60 fps on a phone drawing 30 (fixed in 0.49.10)

*Reported 2026-11-06 (0.49.9).* "It's saying I'm running at 60FPS but I'm clearly running at 30 or even
lower, just moving the camera is stuttering." The meter counted every animation frame the browser
offered, but while the GPU is still behind on two frames the game skips drawing one (render/pacing.rs,
`draw.skipped`), so a phone whose GPU took ~33 ms a frame (the water close up, WATER_RENDERING.md §8
"Cost close to the water") drew every other one and still read 60. Fixed: `Client::frame` says whether it
drew, and the meter counts only those (`ui/fps.test.ts`, red: 60 for a page drawing every other of 60
frames, green: 30). The stutter itself is the GPU's: the frame rate now shows it.

### 33. Damming a river stalled the game (fixed in 0.49.7)

*Reported 2026-11-05 (0.49.5).* "Water definitely seems to be hanging my game thread … my frame rate
is fine, but I get stopped while moving … This is when I dam a river usually." The frame rate held
while the server fell behind, so the client held its prediction until it caught up. Water runs on
game time (72 × real at the default day): a water tick, every six server ticks, was 7.2 s of water,
about 45 substeps over every awake chunk. In a native server with a cut lake flooding out, those
ticks took 12–34 ms and grew as chunks woke (the grid's other work under 1 ms). Fixed: a tick does at
most `stepBudget` column-substeps (`flow.json`, 40,000; ~2.5 ms natively with 60 chunks awake) and
the rest of its water time is lost, not counted toward calm. `water::tests`
`a_water_tick_keeps_to_its_step_budget_however_much_water_is_awake` (red before: 50 substeps over
10 awake chunks).

### 32. Dead on face B, the third-person camera was upside down (fixed in 0.49.6)

*Reported 2026-11-06.* "When you die on the upside half of the world, the 3rd person camera is
flipped upside down (again)." When the player dies its body leaves the physics world and the
predictor's controller falls back to face A's frame; the death camera (and the drawn body) used
that face, so on face B the view was face A's: upside down. Fixed: the death camera takes the face
the body lies on (`FaceFrame::at_height` of the death position) and sits 4 m behind it along that
face's look and 2.5 m along its up (`game.rs` `death_camera`). `game.rs`
`the_death_camera_is_upright_on_the_face_the_body_lies_on` (both faces; face B red before).

### 31. Flat blue sheets on rivers behind their steps (fixed in 0.49.5)

*Reported 2026-11-05 (0.49.x).* "Flat darker colored blue faces" on rivers, seen looking upstream:
from below a stepped river's upper pool, the eye saw that pool's surface from underneath through
the step's riser, and the water shader drew a surface's underside as seen from inside the water
(the body's flat colour) though the eye was in the air. Not culling, and no air or unflooded
slope: the cells were water over sand and flooded ramps. Fixed: an underside seen from outside the
water isn't drawn (`underside_from_outside`, WATER_RENDERING.md); the thin risers stay until
rivers aren't drawn in steps (Phase 53 G1b). `shaders.rs`
`a_water_surfaces_underside_is_drawn_only_from_inside_the_water` (red before); checked in the
browser at seed 0's river (6744, 9643): the sheets are gone.

### 28. A junction at the top of a chute can leave a lip a cell short (gone in 0.49.0)

*Found 2026-11-04 (G1, the graph checker).* Seed 0, river 17 at (16555, 2142): a tributary joins
where river 17 drops into a chute, so the step's band is split between the two rivers and river 17's
lip has room for 3 of its 4 cells. One lip in 44,401 on seeds 0–5; the checker allows one in ten
thousand. Fix: plan a junction step's band across both rivers. Gone with the lips (Phase 53 G1a): the generator draws none.

### 27. On a steep diagonal cascade a lip can still pour into a cell too many or too few (gone in 0.49.0)

*Found 2026-11-04 (0.47.0 work, the strict sweep at eight pools a seed).* Seed 0 near (−15250,
91, 1840): pools a couple of cells long, a step every 2 m on a diagonal; a lip's band runs into
the next lip's, and a two-cell pool perched beside the river drains once found. The sweep checks
four pools a seed (it passes); at eight this site fails. Suspects: the next lip's crest not under
this lip's, bank columns lower than a crest's water beside it. Gone with the lips (Phase 53 G1a): the generator draws none.

### 29. Dirt walls stuck out into rivers at their step-downs (fixed in 0.49.0)

*Reported 2026-11-05 (0.48.1), seen "for quite a few versions".* Blocks of the bank (dirt, grass on
top) reach into the channel where a river steps down a row, standing over the water. A river
generation artifact: the step's **lip** (ADR 0058, `terrain.rs` `LipPlan`, `river_lip_rise`): the
generator raises a crest across the channel `lip_cells` wide and walls the columns behind and beside
it `river_lip_rise` rows over the water, so the basin engine's weir law held each pool exactly at its
drawn level. Since 0.48.2 the water surface grid rests the world's water as drawn whatever its shape
(its rest layer, WATER_SURFACE_GRID.md §3), so the lips do nothing. Fixed in 0.49.0 (Phase 53
G1a): the generator draws no lips; `terrain.rs` `no_dry_wall_stands_in_a_rivers_channel` (red before:
seed 0's (−6159, 3946) stood a row over its river's water).

### 26. Water risen over a steep slope left air in the bottom half of its ramps (fixed in 0.47.0)

*Reported 2026-11-04 (0.45.2).* "The bottom half of steep slopes … don't fill with water leaving
ugly air gaps visually in the water around underwater steep slopes." The ramps beside a body as
found held it like walls (`rest`) and still did when a dam's flood rose over them, so they were
never flooded. Fixed: rest cells the water rises over are held no longer (`submerge_rest`). Pinned
by `water_risen_over_a_steep_ramp_floods_both_its_cells` (both faces; red before).

### 25. Water invisibly filled nearby pools (fixed in 0.47.0, ADR 0058)

*Reported 2026-11-04 (0.45.2, seed 3695715780, a dam).* "Water is invisibly filling nearby pools,
essentially the visible water doesn't seem to match what's happening … Water should have to
visibly connect pools, or they shouldn't be connected." The pool below their dam took in the
river's whole flow at its own cells (`feeds`), the pool above none; links and seeps moved water
unseen too, and water stood in walls against the hidden `rest` cells where generated pools met.
Fixed by ADR 0058 (WATER_FLOW.md §18): a pool takes in only what is seen pouring in, no links,
seeps only at the loaded world's edge, and lips planned so each passes what the one above it does
(steps fully walled but for the crest). Pinned by `a_pool_nothing_is_seen_pouring_into_takes_
nothing_in` (red on 0.46) and the strict sweep at twelve pools.

### 22. The river below a dam rose (fixed in 0.45.1 and 0.45.2)

*Found 2026-11-03 (0.44.3, the owner's seed 0 dam, through the server natively); on 0.45.0 the river
below the dam rose 0.31 m, and the rapids further down (~15 pools a few metres apart) 0.2–0.25 m.*

- **Causes:** (1) the dam's split left the link from the pool above with the part below it (0.45.1);
  (2) each body's own inflow was taken again every tick as what its lip carries less what the found
  bodies above bring: a part split off below a dam has no entry of its own, so it passed nothing on
  in the books and the pools below counted the river as their own besides what arrived; (3) a loss
  (a lip above carrying more than a pool's own) drained a pool dry while a dam above filled, and it
  came back as another body; (4) a split left a link's source with the old part, so a fall's water
  was taken off the pool below twice.
- **Fix (0.45.2):** a body's own inflow is kept with the cells it comes in at (`Steady::feeds`): set
  when it is found (what its ways out carry less what the found bodies above bring), taken off once
  as each body above links in (`link_once`), carried by splits and summed by merges; a body with a
  way out of its own passes what that carries; a loss takes only what arrives; a split moves a
  link's source and target to the parts that hold them.
- **Tests:** `a_dam_that_splits_a_pool_leaves_the_river_below_at_its_level` (0.45.1; red: 52.72 m
  against 52.5 m), `a_pool_losing_to_the_ground_keeps_its_water_while_a_dam_above_fills` (red: the
  pool empty at 52.0 m when the spill came back). On the owner's dam every pool below it, down the
  rapids, stands at its found level; the dam's pool at 140.63 m over its 140.50 m crest.

### 24. Rising water vanished and came back higher at each step, and slopes didn't rise with it (fixed in 0.44.5)

*Reported 2026-11-04 (0.44.4, seed 0, the dam at x 2359 z 7437).* "The water definitely isn't filling
smoothly over time, it's still jumping 0.5m in height every few seconds as it rises." "The water
actually disappears and then reappears at a slightly higher level." "And slopes with water don't
correctly show this dynamic raising."

- **Causes** (found in the browser: the cells read every frame, the page recorded and its frames
  compared, the chunks meshed natively): (1) water's writes go out as `Rebake` modifications, and the
  client hid every cell a `Rebake` wrote until a settling piece's glide claimed it or half a second
  passed: each step of a rising pool drew its surface row as air, the row below showing, for half a
  second. (2) The water wrote its cells with `set_voxel`, a chunk revision per cell, then sent them
  as one modification: the client saw a gap every time and asked for the whole chunk again (1,845
  resyncs in one session). (3) A body's surface was drawn at the nearest fill, so a level hovering at
  a rounding point (the pool below the dam, fed in pulses) flipped each tick, and at a row's floor
  the row came and went. (4) A flooded ramp's water was drawn at the full row whatever the water
  beside it.
- **Fix:** only cells within a falling piece's reach wait for its glide (`Pieces::near_cell`); the
  water writes with `VoxelWorld::write_voxel` (no revision per cell); the drawn fill holds within
  `fillHysteresis` (`shared/fluids/flow.json`, ¼ step) past the half step; a flooded ramp's water is
  drawn at the fill of the water beside it in its row, none while the water is only below it.
- **Tests:** `a_rebake_far_from_any_piece_hides_nothing`,
  `the_waters_modifications_reach_a_client_in_revision_order` (red: revision 154 after 129),
  `a_level_hovering_at_a_step_is_drawn_steadily` (both faces; red: the row drawn 0, 22, 0, 22, …),
  `a_flooded_ramp_draws_its_water_at_the_fill_of_the_water_beside_it` (red: 3.875 against 3.219).
  Checked in the browser on the owner's dam: no resyncs, and the recorded pool rises a step at a time
  with no frame drawn lower or darker between.

### 21. A dam across a river didn't raise it (fixed in 0.44.3)

*Reported 2026-11-03 (0.44.2, seed 0 by the spawn, screenshots).* "I dammed that river. When I did, it
flooded that valley's bottom, but didn't continue filling, and there's no visual or effective water
flowing over the banks and down the hill?"

- **Cause:** the river's stretch there has no way out of its own (its riverbed's ramps close both ends,
  walls to the water engine), so it passes the map's flow unseen (a seep). The seep had no place: the
  dam split the stretch in two and both halves kept it, so the half behind the dam drained the river
  through it and never rose.
- **Fix:** a seep is where the river leaves the stretch: its cell farthest down the map's river (on the
  river most of its cells lie on), else farthest from where the water comes in (`Steady::exit`, saved,
  record version 4); only the part holding it has the seep (WATER_FLOW.md §2.2). A split's feed whose
  cell is in no part goes to the nearest part. Rivers through flooded ramps (the owner's preferred
  fix) were tried and collapsed the river's steps in the generated sweep; kept as a later option.
- **Test:** `a_dam_across_a_closed_stretch_holds_the_river_back` (both faces, the dam a block a tick;
  red on 0.44.2: the river behind it stayed where it was found). Checked natively through the server on
  the owner's river (seed 0, x 2359 z 7437): the river behind the dam rose and spilled over it.

### 20. A dam's flood reached only so far up the river, and an edit there lowered it (fixed in 0.43.3)

*Reported 2026-11-03 (0.43.2).* "When I dammed a river, it filled to the new level only so far back
along upriver. And then attempting to update that part of the river by making a block edit, lowered
the level of the river down to that up to the dam and stopped flowing in that direction."

- **Cause:** an unloaded cell is a wall to water, and a basin was found again only when an edit or its
  level changed it, not when the chunk beside it loaded: the flood stopped where the loaded world
  ended when it rose. The river found later beyond that edge, its water touching the flood, had no
  natural outlet, and its seep passed on everything that came in, the flood's water too: it drained
  the flood unseen.
- **Fix:** a basin keeps the unloaded chunks beside it (`edge`) and is found again when one loads; a
  seep passes the body's map flow and what found bodies' natural outlets bring it, not what an edit
  or a flood sends it, which fills it (WATER_FLOW.md §15). Saving the basins and fast-forwarding the
  ones out of reach stay W2.
- **Test:** `a_dams_flood_goes_on_up_the_river_when_its_chunks_load` (both faces; red on 0.43.2: the
  flood stopped at the chunk edge; with only the edge fix, the river found there drained it).

### 19. Water filled up to a wall across a river, not over it and down the other side (fixed in 0.43.1)

*Reported 2026-11-03 (0.43.0, screenshot of a stone wall across a river).* "Water fills up to the
wall blocking the river, not over it and down the other side. And it doesn't flood when the wall is
at the same level as the water."

- **Cause:** the pool stayed one basin over the wall (joined by the open row above it), so one level
  and no step at the crest; the spill over a wall, a few centimetres deep, was under the half row a
  row is drawn at, and running water wasn't drawn at all (W1); the pool below the wall, cut off from
  the map's flow, kept passing only its links' flow and filled with the spill.
- **Fix:** basins joined only above their full rows are separate and merge only through a row both
  fill; spills drawn (the crest as water, the way down as `dwell:running_water`); a found body passes
  what comes in each step, its links found where its natural outlets ran as found (WATER_FLOW.md §15).
- **Test:** `a_wall_across_a_river_is_spilled_over_and_the_river_below_holds` (both faces; a wall
  level with the water and one row higher; red on 0.43.0: the river above didn't rise).

### 18. Ramps beside the water stood dry, the water ending in a wall (fixed in 0.42.2 and 0.43.0)

*Reported 2026-11-03 (0.42.1, screenshot).* "Slopes next to water aren't flooded at generation time
or update: you can see the water wall edge."

- **Cause:** a ramp's open part holds water only in its `flooded` state; neither the water flow's
  writes nor the generator gave it to a ramp beside the water at its row (the generator floods a
  ramp only in a column under water).
- **Fix (update):** the water's writes flood the blocks with a `flooded` state beside the rows they
  wet, and unflood them when no liquid is beside them (`water.rs` `flood_edge`).
- **Fix (generation, 0.43.0, a new compatibility line; owner, 2026-11-03: "world gen should fill
  slopes"):** a ramp piece in a row where a neighbouring column holds water over its ground is
  generated flooded (`terrain.rs` `generate`). Treating ramps as open to water was considered and
  set aside (owner: "weird directional edge cases").
- **Test:** `ramps_at_the_waters_edge_flood_and_dry_with_it` (both faces; red on 0.42.1);
  `dwell-worldgen` `tests/worldmap.rs` `ramps_beside_a_rivers_water_hold_it` (red before: 244 of 499
  ramps beside the fixture river's water dry).

### 17. A block set at the bottom of any river flooded it without end, or drained it (fixed in 0.42.2)

*Reported 2026-11-03 (0.42.1).* "Putting a single block at the bottom of the river causes it to
flood continuously, rising higher and higher … flying around seems to delete basins?" and "just
adding a block to the bottom of any river makes it flood endlessly, or seemingly randomly drain
completely."

- **Cause:** W1 took a body's inflow from what left it just before the edit, by the basins' rules,
  which the generated water doesn't keep: plants, banks and the next step beside it counted as
  outlets (one pool 61 m³/s in, a lake 1,059 m³/s); a higher pool merged with the lower ones it met
  below its surface, the river one basin with every pool's inflow and no way out; a pool found
  downstream filled before its ways were found; 7.2 s ticks overshot small pools; basins whose
  chunks were evicted lost their water, and waiting ones filled with what live ones sent them
  (WATER_FLOW.md §16).
- **Fix:** the redesign (ADR 0055, WATER_FLOW.md §2.2): the world as found is at rest, its natural
  outlets passing the world map's flow, linked into one flow network; merges at one level; flow
  steps; ways found in rounds with water in transit; waiting basins pass on what comes in and wait
  while a chunk of them is unloaded.
- **Test:** `a_block_set_in_a_generated_rivers_bed_changes_nothing_else` (seed 1, two rivers, six
  hours of water time; red on 0.42.1: 173,921 cells changed), `a_river_found_at_rest_keeps_its_banks_dry`,
  `a_basin_waits_while_a_chunk_of_it_is_unloaded`, `a_waiting_basin_passes_on_what_comes_in` (both
  faces; red on 0.42.1).

### 16. Blocks in a riverbed flooded a stepped fall, then the river drained dry (fixed in 0.42.1)

*Reported 2026-11-03 (0.42.0, a local terrain world).* "I added a row of 3 half blocks to the bottom
of the river, just below a ~3 block high stepped water fall. The river flooded up to the full height
of the waterfall top … then it filled downstream, then it suddenly drained completely."

- **Cause:** water flow W1 (docs/WATER_FLOW.md) found the pool and the pools above it together, each
  with the inflow that left it, so the fall's water was counted twice and the pool rose; rising, it
  merged with the pool above at once, though that pool's surface was higher, and so up the falls; the
  merged river had one level, set by its lowest way out, which left the upper steps dry, their
  inflow no longer where it came in.
- **Fix:** a basin's inflow from a pool now found upstream is taken off it (`Water::credit`); basins
  merge only when their levels meet (until then the higher pool's water is a wall, and it falls into
  the lower); inflows are kept where they come in, and a receding flood leaves each step that water
  comes into its own pool (`spin_off_shelves`).
- **Test:** `blocks_set_in_a_riverbed_under_a_stepped_fall_change_nothing` (three pools falling two
  rows each, three cells set under the fall; red on 0.42.0),
  `a_pool_and_the_pool_above_it_found_together_count_the_falls_water_once`,
  `a_flood_over_a_rivers_steps_leaves_each_step_its_water_when_it_recedes` (both faces; red before).

### 15. Cliffs walled the rivers in, and water stood open beside them (fixed in 0.35.0)

*Reported 2026-10-27 (0.34.0, the cliffs world, seed 3764472973 face A near (-3794, 240, -5614)).*
"Seeing issues with rivers in the cliff environment: big edges rising up on sides of river, and
drop off edges without filling low areas."

- **Cause:** the cliffs' slope mask read a river valley's steep banks as a hillside, so it raised
  walls along the water and sank the ground beside it below the water's level (and reshaped wet
  columns themselves).
- **Fix:** water columns are never reshaped; dry ground is never lowered or carved under the sea's
  surface; the cliffs fade in 8–30 m from a river or lake (`volume.json`'s new `water` input).
- **Test:** `cliffs_keep_off_the_rivers` and `no_water_stands_open_beside_lowered_ground` (seed 7,
  both faces: 53,731 / 44,935 open water faces on 0.34.0, none on the plain terrain or now) and
  `cliffs_keep_off_the_river_at_the_report` (4,945 of 5,930 columns by the water reshaped; none now).
  Checked in Chrome at the report's spot, before and after.

### 14. A steep edge up the hills where two river valleys meet (fixed in 0.32.0)

*Reported 2026-10-27 (0.31.4, a phone; seed 1397629041, face A, feet at (-7464, 106, 8376)).* "There's
still a bug with river valley meetups … It's pushing up a steep edge at the join point of the
terrain, though not by the water, but up the hills adjacent."

- **Cause:** each column carved its valley toward the nearest river channel alone (`terrain.rs`
  `column`). Where two rivers' valleys overlapped, the nearest switched from one to the other along
  a line, and the ground jumped there by the difference in their levels, out to the valleys' reach
  (12 m, ~100 m north of the report).
- **Fix:** the valley is carved by every channel whose valley reaches the column, the lowest
  (`Channels::each_near`), which cannot step. Generator 26, a new compatibility line.
- **Test:** `no_seam_where_river_valleys_meet` (round every confluence of seed 7, both faces: 600 and
  64 steps against the slope on the old rule, none now) and
  `no_seam_at_the_reported_meeting_of_valleys` (the report's spot: 297 steps, none now). Checked in
  Chrome from the report's viewpoint, before and after.

### 13. Crossing the midplane swapped the clouds, the fog and the light (fixed in 0.31.2)

*Reported 2026-10-27 (0.31.1).* "It's still an abrupt transition between the two world sides when you
move between them. Clouds disappear from one side, appear on the other, lighting changes (I think),
and a white fog band switches sides. So a clear cloudless night sky turns into cloudy, and cloudy blue
sky turns into vague foggy white."

- **Cause:** the sky's colours, the fog's colour and density, the exposure and the cloud deck were the
  viewer's face's, swapped across the 4 m flip band: only the viewer's deck was drawn, and the other
  face's sky below the horizon was hazed in the viewer's colours.
- **Fix:** the world owns its look (DAY_NIGHT.md §13, ADR 0050): each ray takes the sky, clouds and fog
  of the air it passes through; both decks are drawn, each lit by its own face; the exposure and
  saturation ease over `eye.adaptS`.
- **Test:** `the_sky_behind_is_the_same_from_either_side_of_the_midplane` (dwell-look: every ray 0.3 m
  above and below the midplane; 0.77 apart on 0.31.1, under 0.02 now), with the shader tests in
  DAY_NIGHT.md §13. Checked in Chrome at seed 7's portal axis, before and after.

### 12. A hard dark (day) or white (night) band past the rim of the world (fixed in 0.31.1)

*Reported 2026-10-27 (0.30.x, on a phone).* The 0.28.5 fix for bug 10 "looks really bad on the
horizon … a very harsh transition between the two and you can see a black edge during the day and
a white edge during the night"; "If you can look down off the edge of the world, I don't mind if you
can see a pretty transition."

- **Cause:** below the viewer's horizon the sky behind the world switched to the other face's within
  a pixel. Flying high, the gap between the rim and the horizon showed the other face's sky at the
  opposite time of day: night's navy at noon, the day's pale horizon at midnight.
- **Fix:** as through an atmosphere round the disc, a ray just below the horizon shows the viewer's
  horizon haze (it crosses the viewer's face's air to the rim) and the other face's sky fades in as
  the view turns down, fully from ~27° (`daynight.json` `sky.behindFrom`, `behindTo`;
  `dwell_behind_share`), so a portal's shaft still shows the other face's sky.
- **Test:** `the_other_faces_sky_fades_in_below_the_horizon_not_at_it` (dwell-look: the weight is
  ~0 a degree below the horizon, 1 looking straight down, never a step; the old shader had no such
  weight). Checked in Chrome 3.6 km over seed 7, past the rim, at noon and midnight: the band gone.

### 11. River banks walled off the sea, and tall edges where rivers met (fixed in 0.31.0)

*Reported 2026-10-27 (0.30.x, on a phone).* Rivers had "a 1-2 block high, 1-2 block wide edge along
the whole thing" that blocked "off access to the ocean", and "weird tall edges … where rivers meet".

- **Cause:** two rules of the river columns (`terrain.rs`, `worldmap/channels.rs`). (1) Where the
  land beside a river was lower than its water the bank was raised ½ m over it, falling 1.5 m per m:
  a one-cell ridge along every river through low land, and, at the mouths, where the river is at sea
  level and the land under the sea, a wall of sand out into the sea (119 of 185 levees on a 16 m grid
  of seed 7). (2) A joining river reached the other's level only at the other's centreline (and was
  capped at its own level where lower), so across the other's channel its water stood up to 5 m
  above, or ½ m below, the water beside it: a wall of water.
- **Fix (generator 25):** a levee falls away gently (`rivers.leveeFall` 0.15 m per m), a broad bank,
  and none where the river is at sea level. A joining river meets the other at its level across the
  other's channel (`joinMargin` plus both half-widths), the other's water backing up into it where it
  lies lower, and falls to it at most `joinSlope` 0.25 m per m upstream.
- **Tests:** `rivers_meet_at_one_level` (178 and 34 water walls round seed 7's 15 and 9 confluences
  on faces A and B before, none after) and `river_banks_are_not_ridges` (about 1.6 % of the banks
  ridges before, under 1 in 10,000 after: a natural beach cell remains), both faces. Checked in
  Chrome: seed 7's river mouth 16 km north of spawn, sand walls into the sea before, open after.

### 10. A white patch down a portal after visiting the other face (fixed in 0.28.5)

*Reported 2026-10-26 (0.28.x, on a phone).* After falling down a portal and back up, the middle
seemed to unload: a white, see-through patch showed looking down the shaft (toward the night side).

- **Cause:** not unloaded chunks. The sky behind the world was the viewer's: below the horizon,
  face A's horizon colour (pale at noon, navy at midnight). Fresh, face B's chunks round the far
  opening weren't loaded and the shaft ended in black; once the visit had loaded them, the far
  opening framed face B's night sky drawn in face A's daytime colour, with B's grass and a tree in
  silhouette round it. Found in Chrome on seed 7's portal (x 1779, z 20690) with the LOD off
  (`?lod=off`, added for it) and at both noon and midnight.
- **Fix:** below the viewer's horizon the sky behind the world is the other face's, with its sun,
  moon and stars (`dwell_sky_behind`; the frame's `DaySky` carries the other face's sky colours).
  The fog and the reflections keep the viewer's horizon colour (DAY_NIGHT.md §5).
- **Tests:** `the_block_carries_the_other_faces_sky_for_below_the_horizon` (dwell-look; the old
  block has no such colours, out of bounds) and
  `the_sky_behind_the_world_takes_the_other_faces_below_the_horizon` (the composite uses it).
  Checked in Chrome: from face A at noon, face B's midnight sky with its stars shows down the shaft.

### 8. Dark blue rectangles in rows across lakes and the sea (fixed in 0.28.1)

*Reported 2026-10-26 (0.27.7).* Some water rendered its side solid through the water: darker
blue rectangles and triangles in rows across a lake.

- **Cause:** at the edge of the streamed view a chunk's horizontal neighbours aren't loaded, and
  the mesh apron (`VoxelWorld::padded_box`, and `padded_from_neighbours`) read them as air. So a
  chunk of water meshed its side there as a wall, and the walls of the outermost ring showed through
  the surface in rows at fixed distances (seen in Chrome over seed 7's sea). Not the 0.26.7 strip:
  the rectangles stayed with it reverted.
- **Fix:** where a horizontal neighbour is missing and the chunk's own edge column holds a fluid
  (water or a flooded block), the apron goes on with it. Everything else stays air as before (the
  ground's border, and the open surface where no chunk is above). A neighbour's arrival meshes the
  chunk again with its real voxels.
- **Tests:** `the_apron_goes_on_with_the_water_where_no_neighbour_is_loaded` (dwell-world) and
  `a_water_chunk_at_the_streamed_edge_has_no_wall_into_the_unknown` (dwell-game) failed with the
  air apron and pass now.

### 9. A white edge at the sides of the water's reflection, the mountain's cut off (fixed in 0.28.1)

*Reported 2026-10-26 (0.27.7).* A white edge on the left of the reflection, where the mountain's
reflection was cut off.

- **Cause:** since 0.27.5 a reflected ray leaving through a side of the screen took the sky, so a
  mountain whose mirror image ran off the screen ended in a hard white band (0.27.1's clamp to the
  exit pixel was removed for its streaks over open water, bug 6).
- **Fix:** past the side the march goes on with its pixel held in the edge column (the scene taken
  to go on beyond the edge as it is there), and meets only land: a scene point standing over the
  reflecting surface (`SIDE_LAND_M`, 0.25 m). The floor seen through open water lies under it and
  is never met, so no streaks. In the Rust twin and the shader.
- **Tests:** `the_sides_keep_the_scene_not_a_fade_into_the_sky` checks that land past the left side
  is reflected to the edge (failed with the sky fallback) and that a low ray over open water is
  still a miss; `the_shaders_side_margin_is_this_one` pins the shader's margin. Checked in Chrome on
  seed 7: the range is mirrored to both edges, and the open sea shows no streaks.

### 2. Sun and moon shadows leaked through hills in a grid pattern (fixed in 0.27.6)

*Reported 2026-10-26.* Light leaked through hills in a grid pattern.

- **Cause:** inside the shadow cascades (160 m on High) the factor was the cascades' alone, and
  their casters are front faces within `casterReachM` (120 m) toward the light. With a low sun, the
  light's ray to a step on a hill's shaded side passes through the hill and leaves through its
  sun-facing side, often farther than 120 m away. So no caster shaded the step: each step's top
  was lit and its riser dark, a grid down the shaded slope near the player. Past the cascades the
  same slope was in the hill's shadow (the distant-terrain layer). Seen in Chrome on seed 7's range
  at 0.82 (the sun 5° up).
- **Fix:** inside the cascades the distant terrain's shadow multiplies theirs
  (`lod_shadows::combine`, the shader's `shadow_light`), so a hill beyond the casters' reach shades
  there too.
- **Test:** `a_hill_beyond_the_casters_reach_still_shades_inside_the_cascades` (dwell-look) failed
  on the old `combine` (lit at 1.0) and passes now.

### 3. Tall mountains had a permanent shadow band (fixed in 0.27.4)

*Reported 2026-10-26.* Tall mountains had a shadow that stayed put at certain heights. Possibly
related: the shadowed tops disappeared when flying a certain height above them.

- **Cause:** the distant-terrain shadows (DAY_NIGHT.md §12) draw the terrain from above into
  heightmaps between `heights.bottomM` and `topM` (`shared/look/lodshadows.json`). `topM` was
  1,536 m, from before the world map's ranges (generator 21), which reach ~2.6 km. Everything
  above it was cut from the maps and read as shaded: a flat-edged band at one height on every tall
  mountain, the peaks in shade at noon too. Seen in Chrome on seed 7's 2.3 km range.
- **Fix:** `topM` is 4,096 m.
- **Test:** `the_maps_hold_the_highest_mountains` (render/lod_shadows.rs) samples the highest
  ground of three seeds and checks it stays 256 m under `topM`. It failed at 1,536 m (ground at
  2,632 m) and passes now.
- **To confirm:** the tops "vanishing" from high above was likely the same dark shading. Recheck it
  in play.

### 6. Water reflections faded to white at the screen's sides (fixed in 0.27.1)

*Reported 2026-10-26.* Toward the left and right of the screen, reflections faded to a white gradient
where the reflected world should show. The owner's note continued "In addition, I would expect to
see …" and was cut off (see the rest below).

- **Cause:** the screen-space reflection faded every hit near any screen edge into the sky fallback
  (`edge_weight`, `ssr_edge`). A ray leaving through a side with no hit also took the sky. Low over
  land, the sky's horizon haze is near white.
- **Fix:** hits fade only near the top and bottom edges, in both the Rust twin
  (`render/reflection.rs`) and the shader.
- **Test:** `the_sides_keep_the_scene_not_a_fade_into_the_sky` failed on the old logic and passes now.
- **Regression (0.27.1, fixed in 0.27.5):** 0.27.1 also took the scene at a side's exit pixel for a
  ray leaving through that side. Over open water that pixel shows the floor through the water
  (water writes no depth), so it drew streaks fanning along the sides. The clamp is removed: such a
  ray is a miss (the sky). The same test now also checks that a low ray leaving over open water is
  a miss. It failed with the clamp (a full-weight hit at the left edge) and passes now.
- **The rest (fixed in 0.27.3):** the cut-off note was likely that tall mountains farther off didn't
  show in the water (owner, 2026-10-26). The reflection's reach was 2 km (Medium) and 4 km (High),
  so a ray toward a farther range found nothing and took the sky. The reach is now 24 km and 48 km.
  A hit's fade is measured at the scene's depth where it hit, since the march's own depth at the end
  of a step lay far beyond it on a long reach. Test: `far_mountains_are_reflected_and_near_banks_still_are`
  failed with the 2 km reach (no hit on a range 12 km off) and passes now.

### 5. Rivers had tall banks and were always shallow (fixed in 0.27.0)

*Reported 2026-10-26.* Rivers had a tall border along their edges, even blocking the way to the
ocean, and were always very shallow.

- **Cause:** a river's surface on the map often stood above the land along its banks (the coarse
  map's heights round the channel, and flat coasts). The columns then raised a levee to water + 1 m,
  tapering 1.5 m per m, so the water never stood open beside lower ground. That made walls along the
  banks and across the mouths. The depth came straight from the map's width curve (0.5–6 m, at least
  0.5 m).
- **Fix:**
  - Each river vertex's surface now lies at least the bank height (+ 0.5 m) under the lowest dry
    ground of the map cells round it. It never rises downstream and never drops below the sea, so
    levees are rarely needed.
  - The bank is 0.5 m (was 1 m).
  - Rivers are deeper: the depth curve is 0.8, 2, 4.5 and 9 m (was 0.5, 1.2, 3 and 6), at least 1 m.
  - A new compatibility line: worldgen changed.
- **Test:** `rivers_run_below_their_banks_and_down_to_the_sea` (dwell-worldgen `worldmap`, both
  faces) failed before the fix (7,188 and 6,621 river vertices too high) and passes now. The goldens
  and pinned digests are regenerated as generator 22.

### 4. Gaps between water blocks at height transitions (fixed in 0.26.7)

*Reported 2026-10-26.* There were gaps between water surfaces where a river steps down.

- **Cause:** at a step, the upper reach's column (water over water) sits beside the lower reach's
  last cell, which has air over it and its surface drawn ⅛ of a cell below its top. The mesher
  culled the side face between them as "fluid beside the same fluid", leaving an open strip from the
  lower surface up to the upper column's next cell.
- **Fix:** beside the same fluid whose surface is drawn lower, the cell draws that strip, from the
  neighbour's drawn surface up to its own (`fluid_side` now takes a bottom as well as a top).
- **Test:** `a_river_step_down_closes_the_strip_between_the_two_surfaces` (dwell-mesh) failed
  before the fix and passes now.

### 7. Placing a block too close to yourself flickered (fixed in 0.26.6)

*Reported 2026-10-26.* The block flickered in, then disappeared when the server refused it.

- **Cause:** the client predicted edits with the server's own checks, but passed no player bodies.
  So it showed a block placed into its own body, which the server refuses ("into a player").
- **Fix:** the client's prediction passes its own predicted capsule, built as the server builds its
  players'.
- **Test:** `placing_a_block_into_your_own_body_is_not_predicted` (dwell-client `game_local`)
  failed before the fix ("a block placed into the player's own cell was shown") and passes now.

### 1. Rubber-banding after a high-speed launch or a fast flight (fixed in 0.26.4)

*Reported 2026-10-26.* The most common case was a sudden fast speedup in the air.

- **Repro:** in Chrome, hover high up, then hold Shift+W at flight speed 10 or 12. It snapped back
  about 1 km, and about 10 km at speed 12.
- **Cause:** the server falls behind real time while it generates terrain for a fast flyer (its
  fixed step drops the backlog). The client kept predicting, so its inputs piled up in the server's
  queue. The server then threw inputs away in three places: its latency trim (the queue above 6 for
  a second), its queue cap (96, oldest dropped) and its input rate limit. Each skipped input is
  movement the client predicted but the server never simulated, so every snapshot snapped the
  player back. "Loading terrain…" showed because the client had outrun the streamed terrain.
- **Fix:** the client holds its prediction while the server reports 30 or more inputs queued
  (resuming at 6) or while 45 are unacknowledged. The server's trim became a backstop above 60, and
  it no longer trims a draining queue. Tests: `a_stalled_server_catches_up_without_dropping_the_players_inputs`
  (dwell-client `game_local`) failed before the fix (183 inputs skipped, then a 10.7 m snap) and
  passes now; `a_slow_device_walks_without_snapping` still passes.
