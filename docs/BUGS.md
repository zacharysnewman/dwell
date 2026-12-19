# Known bugs

Open bugs reported by the owner, with how to reproduce them and what is known. Fix them one at a time, each with a
regression test that fails first (CLAUDE.md). When a bug is fixed, move it to **Fixed**, giving its version and the test that
pins it.

## Open

### 266. The water behaviour suite's first run: where today's water fails (suite, 2026-12-18)

Found by the water behaviour suite (docs/WATER_BEHAVIOUR_SUITE.md; `cargo test -p dwell-sim --release --test
water_behaviour -- --nocapture`, the table in `target/water-behaviour/latest.txt`): 55 of 102 checks pass on today's
water. Each failure is a check in a scenario file (`shared/water/scenarios/`); "anything in water currently is up for
debate and rework" (owner), so these decide the rework, not one fix each.

- **No soaking or drying without far water:** `Water::soak` runs only inside the far water's step (`water.rs`, after
  `far.step`), so a world with no far water (the flat world, every scene world) never soaks or dries: dirt and sand
  take 0 mm (`soak_dirt`, `soak_sand`, `rain_on_dirt_slope`, `drying_dirt`). Where far water runs, it soaks only awake
  chunks (#265's drying gap).
- **Water stays on slopes, ledges and steps:** a 1-in-2 slope keeps 0.78 m³ of 5 m³ on 99 columns (`slope_runoff`),
  three cliff ledges keep 0.11 m³ (`cliff_ledges`), stair treads 0.32 m³ of 3 (`stairs`): #265 reproduced as data.
- **Multilayer water:** a trough over a river: the river doesn't run under it (`aqueduct_over_river`); a pipe under
  rock passes only 67 of 100 m³ in 90 s and leaves the reservoir 31 m³ (`pipe_through_dam`): one surface per column
  (#248).
- **Levels:** a basin with a gap stands 2.18 m, not at the gap's floor, 2.00 (`dump_basin_gap`); a 10 m³ sheet on a
  walled floor rests 16 mm uneven over 9.8 mm (`dump_flat_rock`).
- **Speed:** a 1-in-2 chute at 0.5 m³/s runs 1.47 m/s, Manning gives 3.8 (`channel_speed`).
- **Balance:** water made or lost mid-flow, up to 0.014 m³ (`channel_speed`, `slope_runoff`, `cliff_ledges`); a
  walk-away and back shifts 0.0035–0.0063 m³ on the chute and slope.
- Pass: a pit settles level at exactly 6.25 cm and sleeps; rock never soaks; a channel over a cave keeps its water;
  every scenario but two survives the walk-away with nothing lost.

### 265. Rain piles up on a dirt cliffside instead of running off (owner, 2026-12-16)

"What part of this or other parts of the current implementation lead to water slowly piling up on dirt on a cliffside
instead of running off downhill?" Found natively (a dirt slope, soil full, 60 mm/h): rain on a sleeping water chunk is
not put on its columns but owed to the chunk (`water.rs` `rain_on`: "rain never wakes still water"). (1) With every
chunk asleep the owed rain is never paid: the wake check runs only inside a substep, and none runs while nothing is
awake (20 min of rain: 5 m³ owed per chunk, no water on the ground). (2) Once a chunk wakes, what it owes comes in
"in proportion to its columns' depth", so a whole chunk's rain (256 m²) is poured into the few columns already wet: a
ledge's puddle or a cliff's foot (in the repro one wet column turned into a 36–72 mm wave). (3) A steady sheet under
rain holds its level, so its chunk sleeps again (its flow zeroed), the rain is owed again, and the next wake pours it
into the deepest columns again: a ratchet feeding the ledges. Awake, the same slope carries a steady 0.1–1.6 mm sheet.
Also (separate, same item): falling rain fills the soil at any rate, ignoring permeability, and only awake columns dry.
Owner should see: rain on a dirt cliffside running down it, no water building up on its ledges.

### 264. The menu's Resume and Quit cut off on short windows (owner, 2026-12-15)

"The menu options for quitting gets cut off on the bottom of the menu screen for shorter heights, like this Mac when the dock is up, the max view won't show those buttons." Cause: the game menu's sheet is a grid whose middle row (`1fr`) can't shrink below its content, so on a short
window it pushes the foot (Resume, Quit to main menu) past the sheet's clipped bottom. Owner should see: on a short
window (the dock up) the menu's Resume and Quit buttons always on screen, the page above them scrolling.

### 263. Thin water flickers on the ground, overhangs ramps, and its rings miss the drops (owner, 2026-12-15)

"1) There's z fighting between the ground and the thin rain water, I wonder if we should apply the reflective shader to
the ground itself instead which would mean no z fighting by reducing the surfaces from 2 to 1? 2) Also, slopes still
aren't handled well, they sort of overhang in some cases, not aligning to the slope. 3) Rain drop ripples don't seem to
align with the rain drops hitting the ground?" (A photo in rain, 0.79.25.) Known: the film is a second surface 1 cm over
the ground (`FILM_FILL`); the rings are the water shader's own (`rain_ripples`: one per 0.7 m cell, hashed), the
splashes another hash (`weather::splashes`) and the falling streaks a third (`weather::fallers`), so no ring is tied to a
drop. Owner should see: no flicker where thin water lies; thin water on ramps lying on the slope; rings where drops land.

Then (owner, 2026-12-16, 0.79.27): "Take another look at ramps, they're still showing with sides and z fighting. Maybe a flat top in some cases too?" Owner should see: no water sides, flat tops or flicker on ramps under
thin water; a ramp drawn as wet ground unless water really stands over it.
Causes: thin water at a ramp's foot (an eighth stands over half a step into its cell) flooded the ramp, drawn as a
cell of water (sides, a sliver fighting the slope); and a ramp flooded by a pool, thin water over it, was filled to its
top (flat, with sides) under a film. Fixed 0.79.28: thin water floods no ramp (`THIN_STEPS`), and a flooded ramp under
thin water is wet ground holding water only to the pool beside it. Tests:
`thin_water_at_a_ramps_foot_leaves_it_dry_and_deeper_water_floods_it` (dwell-sim, red: flooded) and
`a_flooded_ramp_under_thin_water_holds_only_the_pool_beside_it` (dwell-mesh, red: water at the ramp's top).

### 262. Shore foam gone, and thin water on slopes drawn flat (owner, 2026-12-15)

"I think we may have broken water edge foam with that change. And slopes with thin water is not rendered with a
properly rotated thin water render." Causes: the wet film (0.79.21) left out shore foam wherever the floor behind a
pixel was within 16 cm, which is every shore (the foam's own band); and a film over a terrace flooded the ramps at its
edge (`flood_near` took the highest level round them, a film's over half a step into their cell), each then drawn as a
cell of water flat at the ramp's top, while a film over a ramp's own column was drawn flat at its top too. Fixed 0.79.24:
the mesher marks film tops (`SHORE_FILM`) and the shader leaves only those without foam; films over ramps lie on the
slope (`film_on_slope`, cell tops and the smooth surface); ramps flood only from water on a lower floor. Tests:
`a_film_on_the_ramps_high_side_leaves_it_dry` (dwell-sim, red: the ramps flooded) and
`a_film_over_a_ramp_lies_on_its_slope_and_is_marked_a_film` (dwell-mesh, red: flat sides, no mark). Owner should see:
the foam lines back along shores; films lying along ramps. Shots sent; waiting on the owner's look. Then (owner, same day): "Slopes with
thin water gap against flats with thin water": a flowing film is one or two eighths deep column to column, and the
ramp's water (only one eighth was laid on the slope, at its own depth) stood up to 10 cm under the smooth surface's
corners beside it. Fixed 0.79.25: water up to two eighths deep lies on a ramp, its corners at the ramp's top where the
surface there draws them and at its foot where the water below does (`thin_water_on_a_ramp_meets_the_flat_water_round_it_without_a_gap`,
red: a 10 cm step).

### 261. The Character painter: inverted camera turns, panes locked open, the mouse aim lost (owner, 2026-12-13)

"Some bugs were camera rotation directions being inverted, panes getting locked open, losing your mouse aiming because
it did or didn't swap back from player to cursor controls." Lived in the in-world painter (theater's free camera, the
pointer lock swapped between the player and the cursor). Being replaced by the Settings pane (WORK_QUEUE, the
Character painter rebuilt): no free camera and no player driving it, so each is pinned there by a test (the orbit's
drag direction, the pane closing with Settings and Esc, the pointer lock left to the game's own menu handling). Owner
should see: in the new pane, dragging right turns the model's front to the right as expected, the pane always closes,
and on leaving Settings the mouse aims the player again.
Built 2026-12-13 with the pane (`characterPane.test.ts`: the drag direction, red with the turn inverted; the controller
given back on B; a stroke, the palette and the controller let go when the page is left; no pointer lock). Waiting on
the owner's look.

### 260. Your own paint missing at the helm's third person (owner, 2026-12-13)

"It doesn't seem to equally update the first person player and the third person player (driving a boat)." Cause: at the
helm (and defeated) your whole body is drawn as a player under your own id, and the renderer took that id's paint from
the other players' looks (`Looks::by_player`); the server never sends your own look back, so the body drew the model's
colours while your first-person arms and body took your paint. Fix: `Looks::player_keys` adds yours under your id.
Owner should see: at a ship's helm, your third-person body in the same colours as your first-person arms.
Fixed 2026-12-13 (red → green: `looks.rs` `a_look_that_fits_is_paint_and_one_that_doesnt_clears`); waiting on the owner's
look at the helm.
### 259. A flood's surface is jagged for minutes: columns stand up and down against their neighbours (owner, 2026-12-13)

The owner: "Check the water columns heights over time, I see a ton of chaotic heights, it looks incredibly ugly."
Measured natively (`cargo test --release -p dwell-sim --test dam_wave flood_surface -- --ignored --nocapture`:
dam_playground_64's 64 m dam opened; over the valley floor, columns at least 1 m deep whose floor is level with their
neighbours'; "jagged" a column above or below both neighbours along x or z): up to 5,112 columns jagged by more than
25 cm at 90 s, thousands for the first two and a half minutes, then smooth (none at 300 s). Single columns stand up to
35 m over a neighbour at the front (a bore: 40 m to 11 m to dry over two columns). A pond filled from one point is
smooth (`measure_a_fed_ponds_levels_over_time`: 2 and 20 m³/s, 3.7 m deep, trees in it: at most 0.5 m, only at the
inflow), so the slow water is fine and fast (supercritical) flow is not: the local-inertial law is known to oscillate
there. Tried: θ 0.8 (from 0.95): bursts over 20,000 columns at 60 s and 240 s, worse; half-length steps (cfl 0.35):
fewer early, jagged longer. The 0.79.1 pond's falls were not this (the spring poured from above; water lay on trees).
Also tried (2026-12-13, owner: "Fix the simulation"): an upwind momentum term (u ∂q/∂x, Martins et al. 2016). On the
64 m dam it smoothed the minutes after the front (0–11 jagged columns at 120–150 s, from 3,000–5,000) but the whole lake
went jagged when the last held water was released and at the weir (25,000 at 80–90 s); on dam_break (a 10-block dam,
a 9 m lake), smooth without it (at most 64 of 4,480 columns jagged over 3 minutes), all jagged with it by 2–3 minutes.
Reverted. So a realistic dam break is nearly smooth as is; the 64 m dam's supercritical flood (20 m/s over the weir) is
what the law can't take. Next: a scheme built for it (a finite-volume Riemann solver with hydrostatic reconstruction)
costs more a step; or limit the release of held water.

**The common case fixed (0.79.8):** the owner's chaos was a pond the far water filled, walked to, not a dam break
(`tests/pond_levels.rs`: seed 0's terrain at the old spring pond, the far cells round it filled 6 m, the player 3 km off
then there). Each far cell's water was poured into the near water at once as its chunks loaded, beside cells not yet
given theirs: many small dam breaks, 885 columns jagged by 25 cm+ at 10 s, smooth only after ~80 s. 0.79.8 gave it out
over 20 s (`farReleaseS`), which the owner turned down as slowing the simulation ("I like to consider carefully anything
that slows simulation speed"); 0.79.9 instead hands a far cell over only once the chunks holding its water are loaded,
then at once, poured to its level and no higher (`far_pour` had spread the whole volume by depth with no cap: the rest
now goes back to the far cell beside it): 10 at 10 s (none by 75 cm), none from 20 s, the water there at once. Seen in
Chrome (0.79.10, the bench's `scene farfill` dev step): the pond there level at 5 s, calm by 30 s. Found there: a cell
whose corner's ground stood over the pond's level never counted ready (the check climbed to that ground's top, in a
chunk not loaded); now a column whose cell at the level is solid is ready. A cell waits while its ground's chunks
aren't loaded (flying 36 m over it: the game loads the ground only near the player's height). A river into a pond on the same terrain was always smooth. Red → green:
`a_reloaded_far_cell_pours_at_once_to_its_level_and_gives_the_rest_back` (before: the strip's water 2.9 m over the
far level). **Still open:** the 64 m
dam's supercritical flood (above).


### 258. Z-fighting where water meets tree trunks and leaves (owner, 2026-12-13)

The owner, on the 0.79 spring pond's shots: "I did notice Z fighting on tree trunks and leaves. So maybe that has
coste?" Trees standing in a pond flicker where the water meets them. Suspect: the water mesh puts faces against trunk
and leaf blocks (leaves are cutout, not opaque), coplanar with the blocks' own faces, so the two fight for the same
depth; every such face is also shaded as water (overdraw at the pond: 28 ms GPU against 11.5 looking away). Repro: the
0.79.1 release at `?seed=0&fresh=1&at=12046,800,9846` (the spring pond; no current world makes trees stand in water:
no springs since 0.79.2, a new Living world has no trees). Fix where the water's faces against solids are made, with a
test; measure the pond before and after.
**Fixed for trunks (0.79.11):** water no longer draws a side against an octagonal log (`mesher.rs` `hidden`); the
0.79.1 shot's striped trunk was that face on the plane of the trunk's flat side. Red → green:
`water_draws_no_side_against_an_octagonal_log_standing_in_it`. Not seen again in Chrome either way (the dark square
under the surface is the trunk seen through the water). Leaves: their flooded water is already inset (`FLOOD_INSET`);
open until seen again.

### 257. The moon from the ground: flat slabs and boxes hang in the air (smoke test, 2026-12-08)

**Moot (2026-12-12):** the moon world was removed in 0.78.0 (the rollback, WORK_QUEUE); its own air test went with it.

Found in the moon world's smoke test (branch `claude/moon-world`, 0.77.0): a new Moon world from the menu (Creative,
Face A, 100 km) loads fast (the loading screen 0.47 s, 712 chunks, nothing waiting) and the player stands and walks, but
from the ground (spawn (-526, 9045, 89)) large flat dark slabs and grey boxes cover much of the view, with shadows on or
off. From 4 km over the ground (placeCamera) the moon draws correctly: ridges to the horizon, a dark mare. Suspects:
near LOD sections or chunk sections on terrain far taller than the planet's (relief to 10 km: a column spans many
sections vertically) — their bounds, skirts or the near/far hand-over. Owner should see: from the moon's ground, hills
and crater walls drawn solid with no floating slabs.
**Cause and fix (2026-12-08):** the moon world used the flat world's air test (`flat_is_air`): every chunk over the
flat ground, and all of face B, was called air, so the server and clients never generated the moon's ground; the player
fell and only the distant sections drew (the "slabs" were coarse LOD cells, the camera inside them). The moon now has its
own air test (`air_columns.rs`: each chunk column's highest top, cached). Red → green: `spawn_clear.rs` (the air test
must not call the ground under the feet air) and `moon_world.rs` (both faces). In the browser the ground draws as chunks.
Waiting on the owner's look.

### 256. Far trees' billboards show through nearer walls (owner, 2026-12-03)

"They're showing through walls that are closer than them, so they're not properly depth sorted." Not reproduced yet. The
impostors draw in each scene pass (far and near) right after its opaque draws, depth-tested and writing depth
(`render/impostors.rs`, `render/mod.rs` the scene passes); suspects: a wall drawn after them in the same pass, or one in
the other pass's depth range. Owner should see: a tree's billboard hidden by a wall or hill in front of it.

### 255. A tree drawn as its billboard and its real self at once (owner, 2026-12-03)

"The billboards are showing up with the physical trees still both at the same time ... it seems like the real trees are
showing up at a good distance but the billboards are continuing to show until you get near." Not checkable by eye (the
billboard covers the real tree): `__dwell.treeReport(radius)` (docs/DEV_TOOLS.md) says per tree whether its impostor
draws, whether its real leaves can, and `both`. Found with it (seed 0's spawn, 2026-12-03): (1) big trees stay billboards
well inside the 54 m switch (`inM`): they switch by their box's far edge less 10 m (`switch_distance`, up to 16 m sooner),
billboards at 42–54 m; (2) a tree at 41.5 m drew its billboard while 11 of its box's columns belong to a near neighbour
(`columns.otherNear`), whose share shows the real leaves there. (2) is moot for tagged leaves (a leaf carries its own
tree's anchor and reads the map there, as its impostor does). The cause found (2026-12-03): `__dwell.hideImpostors(true)`
at seed 0's spawn shows bare trunks and whole real trees under the billboards, and `treeReport`'s `taggedChunks` is 0 of
735: in the page no chunk mesh carries its trees' runs (`tree_log_runs`, `tree_leaf_runs`), so every real trunk and leaf
draws whatever its tree's state. Natively the same job on seed 0 tags them (`jobs/mod.rs`
`a_meshing_worker_without_the_world_hands_no_tree_over`: the tree at (7542, 8509)'s trunk and leaves carry its anchor).
The page's meshing workers loaded no world (web/jobs.rs, Phase 24e's split, from before the trees' claims and tints), and
a chunk meshed without it carries no tree runs (and no species leaf tints). Fixed 2026-12-03: every page worker loads the
world; in the page `taggedChunks` 0 → 387 of 735, every billboard tree's trunk and leaves tagged, and with the billboards
hidden nothing of those trees draws. Cost: ~+640 MB (the four meshing workers ~41 → ~200 MB each). Big trees now switch as
the rest do, by the eye's distance to the nearest point of the trunk (owner, 2026-12-03). Owner should see: each tree its billboard or its real self, never both, switched
at one distance.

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

Fixed bugs are kept in [`archive/BUGS_FIXED.md`](archive/BUGS_FIXED.md) (moved there 2026-12-03), newest first as
they were here; a fixed bug moves there when its fix is confirmed.
