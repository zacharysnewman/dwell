# Water as a simulated surface grid

Status: design for Phase 53, [ADR 0060](./adr/0060-water-surface-grid.md) (accepted 2026-11-05);
planned, nothing built in the game yet. Evidence: [`WATER_MODEL_EVALUATION.md`](./proposals/WATER_MODEL_EVALUATION.md)
§5 (the lab, the native benchmark on the game's terrain).

Lava is not on this grid: it has its own small surface grid with the same near/far scheduling
(`crates/dwell-lava`, ARCHITECTURE.md §6.8, VOLCANOES.md §6), meeting the water through its water
flag and steam events.

## 1. The owner's answers (2026-11-05)

| Question | Answer |
|---|---|
| The direction | Keep the map-scale erosion as the carver for now; let the water system decide where water stands, at generation and at runtime (dams, diversions, floods); carving at block scale later, as its own system |
| Where the generation fill runs | The whole world, at creation: "I think we'd need initial rivers set up, or we wouldn't have any rivers/lakes on first world start" |
| River beds until carving exists | None: "No beds, water finds its way" (the map's eroded valleys only) |
| What feeds the water | Both: the map's river flows now, rain everywhere as a later layer |
| What is data | All of it: sleep and band, flow physics, pools, sources |
| Visible noise | Anything under 10 cm reads as noise on ½ m blocks |
| World creation time | "Preferably under a minute, that would be the goal"; the creation screen shows what work is being done, "maybe even visually" (e.g. the map filling as the fill runs) |
| Rivers as sheets (no beds) | Prototype it first, before G1 ships |
| Carving at generation | "Let's try it with eroding, but only dirt and sand get eroded, not stone" (after the first bed-free fill made chains of ponds) |
| Storage | Asked for a recommendation; the one in §3 (storage): "Good to go on storage" |
| Caves and overhangs | "We'll save the caves/overhangs question for later" (§2a) |

## 2. The model (runtime)

- **Columns:** a depth (m) per 1 m ground column, over the column's ground (the top of its solid
  cells); each face between neighbours carries a discharge per metre of width (m²/s).
- **The law:** local-inertial shallow water (Bates et al. 2010) with de Almeida's θ-weighting, friction
  (Manning) from the flow's whole speed (the four perpendicular faces averaged, so diagonal flow is
  damped as straight flow is), no faster than critical, and an outflow limiter (a column never sends
  more than it holds). Each substep as long as the deepest active water allows (CFL).
- **Chunks of 16 × 16 columns,** stepped in parallel; only chunks with water exist in the water layer.
- **Sleep:** a chunk sleeps once no level in it moved more than the band (5 mm, `sleepBandM`) over a
  calm window (10 s), with its edge faces' flows kept as they were; a sleeping chunk passes those
  flows on, keeps its imbalance as one number, and owes what its awake neighbours' flows drift from
  them (as built, §2b). It wakes when its neighbours' flow drifts enough to move it half the band in
  10 s, when what it owes would, when a shared face jumps (an edit, a flood front), or on an edit; woken,
  it takes what it owes over 5 s, in proportion to its columns' depth. Springs count as a steady inflow
  and the sea as a held level, so their chunks sleep too.
- **Pools:** still water (≥ 64 connected columns, slower than 5 cm/s, level within 5 cm) becomes a pool:
  one level from its volume, its interior never stepped, its shore chunks computing the faces between
  pool and grid. A pool whose level moves faster than 1 cm/s, or that an edit reaches, goes back to the
  grid.
- **Conserved:** every face's flux goes to both sides; sleeping chunks and pools keep exact accounts.

## 2a. Water is its own layer (the owner: separate water and land chunks)

Water isn't blocks: it's a layer of its own over the ground (depth and flows per column, in water
chunks of 16 × 16 columns), so a water change never touches a terrain chunk:

- **Simulation:** water chunks step, sleep and wake by themselves.
- **Saving:** water deltas (§3, storage) apart from block edits.
- **Network:** only awake water chunks' changes, in their own messages; a rising river never resends
  terrain.
- **Drawing:** the water surface is its own mesh from depth; a water change re-meshes only the water,
  never the terrain chunk under it.
- **Physics:** swimming, buoyancy and currents query the water layer.
- **One way between them:** an edit to blocks changes the ground under the layer and wakes it; water
  never changes blocks.

Today water is blocks inside terrain chunks (ADR 0059's "water was blocks first"); this replaces that.

**Open:** a surface grid has one water surface per column, so water under an overhang, in a cave below
a lake or under an arch (the terrain volume's cliffs and arches) can't be held. Accept dry caves for
now, or later allow a few stacked water layers in the columns that have overhangs?

## 2b. As built: the runtime grid, G2a (0.48.2)

`dwell-sim` `water.rs` replaced the basins with the grid, before G1, on the generator's drawn rivers:

- **Generated water is held, not stepped.** A loaded chunk's water joins at the level its blocks show,
  held: it keeps its level and trades with free water beside it, at no cost. An edit frees the water
  within 3 columns; a free column 2.5 cm off its rest frees its held neighbours, so a change spreads
  exactly as far as it reaches. This is the prototype's "sleeping chunk" taken one step further: water
  nobody changed was never awake.
- **The rest layer.** The drawn rivers are flat pools stepping down a row, which no steady flow
  matches: freed as drawn, every step poured and the release ran down the whole river (a stone in a
  seed-0 river's bed emptied 844 cells). Each chunk keeps the water as generated beside the water as
  it is, stepped by the same law with its depths fixed, and a column changes by the difference of
  their flows. The generated state is then exactly at rest whatever its shape, while a dam, a cut or
  a flood still move water by the law: a dammed river backs up by the flow it was drawn with (in the
  browser, seed 0's river rose 0.5 m above a dam and fell 0.25 m below it). The rest layer's
  divergence is an implicit spring per column; after G1 those springs are the map's river sources.
- **The river's flow is carried** (0.49.19, BUGS.md #38; owner, 2026-11-06: "damming should raise
  the water and does"). Since G1a (no lips) a drawn river is flat between its steps, and a level
  reach carries no flow by the law, so the rest layer held none there and a dam had nothing to back
  up: at seed 0's dam site (a level reach of a 0.6 m³/s creek) a wall raised the water 2 cm in
  ~1.7 h of water time (natively, 0.8 cm in 20 minutes). Each generated column now has the map's
  **river flow** (`TerrainGenerator::river_flow`: the river's discharge across its channel's width,
  m²/s, downstream as the column sees it; `Water::with_river_flow`, found at scan). Every face
  between two such columns carries their mean, in both layers, beside the law's flows and kept
  apart from them (the law's friction would take it back), through the outflow limiter: in the
  water as generated as deep as that has it, in the water as it is in proportion to how much of
  that face depth is left (none through a wall or a block risen over the water, less where the
  water fell, never more). Untouched, the two layers carry the same, so a river stays exactly as
  drawn (`a_block_set_in_a_generated_rivers_bed_changes_nothing_else`, now with the flow: no cell
  changed over six hours on seeds 0–2); a dam stops it in the water as it is alone, so the reach
  above fills by the river's discharge and the one below drains. The flow carried counts in a
  freed column's current, so freed river water runs as the held river does. **Measured:** natively
  at the dam site 139.50 → 140.07 m in 20 water minutes (red: 139.51,
  `a_dam_across_a_generated_flat_reach_backs_the_river_up`); in the browser (the same wall,
  `?local=1&seed=0&fresh=1&at=2364.5,142,7443.5`) +0.28 m within 1.5 s real and 140.08 m by 30 s,
  where it reaches the banks (their floors 140.0–140.5 m) and spreads over them. **Existing
  worlds** are fixed on load, with no new record: held water is found again at scan, and a restored
  free column's flow is the map's for its generated depth (`r.depth` in `DWG1`), so a world saved
  with the old rest flows runs and backs up
  (`a_world_saved_before_the_rivers_flow_backs_up_when_dammed`, both faces).
- **A block set over water** traps what is below it (left as blocks, out of the grid); one set in it
  lifts its water by its volume.
- **A column built out of its generated water** (0.49.23, BUGS.md #40; owner, 2026-11-06: water
  that covered a dam "will never drain away even if you raise the height of the dam"): the rest
  layer's divergence is an implicit spring or sink per column, wherever the drawn river's flow
  changes (a step's lip pours, a narrowing or a junction carries more out than in). A dam built on
  such a column kept its spring, so water was poured onto its top for ever, whatever its height,
  and spilled off both sides. A column whose floor is at or over the level its water stood at as
  generated (`out_of_rest`) now changes by its own flows alone, as one an edit opened does; its
  neighbours keep their rest flows across its faces, so the reach above still backs up and the one
  below still drains. **Measured:** natively, seed 0's river by z 7380 (below a step), a wall
  overtopped for 20 water minutes and raised 2 m: 20 cells of water stood on its top for the next
  2.5 hours (red), none after (`water_on_a_raised_dam_across_seed0s_river_drains`; both faces in
  `water_on_a_raised_dam_drains_off_it`). Read from the state each substep, so a world saved with
  water on a dam heals on load (`a_world_saved_with_water_on_a_dam_drains_it_on_load`).
- **The reach below a dam leaves the rest** (0.49.25, BUGS.md #41; owner, 2026-11-06: "Water never
  dries up below a dam." … "Like completely."). Held water "keeps its level and trades with free
  water beside it, at no cost", and free water changes by the difference of the two layers' flows;
  but the rest layer's divergence is not only at a drawn step's lip: the law's θ-weighting spreads
  each step's pour up its pool, so every column of a river has a small spring or sink (seed 0's
  fixture: 0.14 m/s mid-pool, 0.99 at a lip, and the lake at a river's mouth a sink of the river's
  inflow and the pour). Below a dam those springs kept the reach full (natively at seed 0's dam site,
  575 water columns left below the wall after ten water minutes), and its chunks never slept. Now a
  free column's rest divergence counts only while it is **in the rest**: `Water::share`, latched,
  out once less than `restCut` (0.25, `flow.json`) of its rest inflow (the rest's flow into it, by
  face) comes from columns in the rest, back once more than `restBack` (0.75) does; a column out of
  its generated water (`out_of_rest`) is out. So the cut runs down the rest's own flow from the dam,
  to a junction whose other river brings most of the flow, or into the lake the river ran into, and
  that reach moves by the law and the carried flow alone. A wave, a stone in the bed or an edit's
  slosh moves no column out (the rule reads the rest's flow and the neighbours' state, not the
  water's flows), so an untouched river still stays exactly as drawn
  (`a_block_set_in_a_generated_rivers_bed_changes_nothing_else`, seeds 0–2). Built with it: a column
  out of the rest keeps its map river's flow out past the grid (`runs_on`: across faces the rest has
  no flow by, the loaded world's edge or a wall it was drawn into), so a cut reach still runs on out of
  the world; the carried flow is upwind (the sending column's water over the face, not the deeper
  side's), so it lifts nothing over a hollow's lip; a sleeping chunk owes its edges' flows less the
  rest's by its column's share (a dry reach asleep owes nothing for the river no longer in it), and
  what it owes past the water it has is dropped (as an awake column's depth stops at none); a column
  out of the rest is calm only once it moves less than a tenth of its water (at least a tenth of the
  sleep band), so a film still draining off a bed doesn't fall asleep on it. **Measured:** the
  fixture (`water::tests` `the_river_below_a_dam_dries_completely`, both faces: a level reach, a
  step and a lake below; red 180 water cells, 1.05 m deep, green none, its chunks asleep;
  `a_hollow_below_a_dam_keeps_its_water_still`, red its water the river's level, green under its
  lip, level and asleep); seed 0's dam site (`tests/water.rs`
  `the_river_below_a_dam_across_seed0s_river_dries_to_the_next_inflow`, the wall at z 7452: red 575
  water columns from the wall down to the creek's backwater at z 7526 after ten water minutes and 8
  chunks awake there, green none and none awake, dry within five minutes); in the browser (the same wall, `?local=1&seed=0&fresh=1&at=2364.5,142,7443.5`) the 1,150 water cells from the wall to z 7525 were gone within 10 s real, the bed dry sand. The creek that joins
  by (2457, 7541) backs the river up to z 7526 and runs on below. A freed column's current was
  the law's and the carried flow's over its depth (a level reach's ~0.1 m/s), not the map's mean-fall
  current a held one has (BUGS.md #42: 1.28 m/s); since 0.49.43 one still in the rest shows the
  map's (§2c, BUGS.md #47). Read from the state each substep,
  so a saved world's reach below a dam dries on load.
- **A sleeping chunk passes its flow on** (0.49.44, BUGS.md #41b; owner, 2026-11-06: "if a chunk
  is sleeping, it should be treated as if all the water flows into it"). A chunk asleep was taken
  to carry no flow, so asleep beside a running reach it owed the river, woke, and gave it back as
  a wave that woke its neighbours: a dammed reservoir that spills, and the reaches beside it, never
  slept. Falling asleep a chunk now keeps the flow each edge face brings into its column (the
  water's less the rest's by the column's share, as its account counts it; `kept`) and its free
  columns' whole balance (`drift`). Asleep it owes its drift, and across each edge toward an awake
  chunk only how far the flow there drifts from what it kept; between two sleepers nothing is
  owed (each keeps its side, so the accounts agree). A chunk falling asleep beside a sleeper keeps
  that sleeper's flow for their shared edge, not its own (0.49.52, BUGS.md #48): two chunks that fell
  asleep at different moments of a swing would otherwise keep different flows over one edge and make
  or lose water between them (+1.07 m³ in 900 s of a stirred 3.5 m basin; now within 1 L). A steady river runs through sleeping chunks
  owing nothing. Two rules keep a draining bed from sleeping wet: a film out of the rest (under
  the sleep band deep) that fell at all in its calm window (`FILM_FALL`, 0.1 mm) is not calm, and a
  sleeper owing half the free water it has (and having more than 0.01 m³) wakes to pay it.
  **Measured:** the fixture reservoir (`water::tests` `a_reservoir_filled_to_its_spill_falls_asleep`,
  both faces) red awake all of its last 5 minutes and 45 cells written, green asleep and none. Seed
  0's dam sites (`measure_a_raised_dams_churn`) barely changed: z 7452 14–21 chunks awake, 18–546
  cells a minute late on; z 7380 11–29 awake, 3–113 cells a minute (0.49.39: 13–18 and 22–32
  awake). The deep reservoirs' own slosh (below) is the rest of it.
- **Open: deep still water's slosh is barely damped** (BUGS.md #41b): a stirred 3.5 m basin sloshes
  ±1 cm, past the 5 mm sleep band, for 30 water minutes (`stirred_deep_water_settles`, ignored).
- **A tick keeps to a budget** (0.49.7, BUGS.md #33): water runs on game time, so a water tick is
  seconds of water (on the game clock then; real time since 0.79); with much water awake (a dammed river) its substeps took 50 ms of the server's
  thread a tick and the game stopped and started. A tick now takes at most `stepBudget`
  column-substeps (`flow.json`); past it the water runs slower than game time, and its own clock
  slows with it so it isn't taken for calm.
- **Water spreads only into loaded world**; the chunks of moving water and those beside it are kept
  loaded, so it goes on with no player near.
- **Not yet:** pools and the held sea (G2b), currents in held rivers (G3b), data (G4). Settings are
  constants in `water.rs` until G4.

## 2c. The owner's answers on G1 and G3 (2026-11-05), and currents as built (G3a)

The owner approved these recommendations (2026-11-05):

- **Clients keep water as blocks for now** (a deviation from §2a's own layer on clients): the server
  already draws the grid as water blocks in eighths, so clients see water move without a new mesh or
  message. The water's own layer on clients (its mesh, LOD and wire) waits until something needs it,
  such as smoother surfaces than eighths.
- **G3 starts with currents**: the flow per column for swimmers and floating bodies, in a small
  optional datagram for awake chunks, so no new compatibility line.
- **Caves and overhangs stay dry** (§2a's open question): one surface per column.
- **Rivers keep their dug beds (now without lips) until erosion**: G1b ships with G1c, not before
  (rivers without beds and without erosion are sheets over the valley floors).

**As built (G3a):**

- **The current table.** `dwell-world` `currents.rs`: each water chunk's columns' velocity (m/s along
  x and z), per face; the faces mirror only up and down, so a current is the same vector in the world
  and face-locally. The server's grid writes its awake chunks' (`Water::publish_currents`: a column's
  faces' discharges averaged over its depth; none under `currentStillMs` 2 cm/s or `currentDepthM` 5 cm, `flow.json`); a
  sleeping chunk keeps the currents it fell asleep with, as it keeps its flows.
- **Swimmers** swim in the water's frame: the swim layer's wish velocity has the current added, so an
  idle swimmer drifts at the current's speed and swimming adds to it (PLAYER_CONTROLLER.md §6.4).
- **Floating bodies**: water's drag acts on the velocity relative to the current, so a raft let be
  comes up to it (slowly, by the area it shows and the speed squared).
- **On the wire**: `WaterCurrents` datagrams (ARCHITECTURE.md §8.3), the chunks as far out as the flow
  is drawn (`waterflow.json` `fadeToM`, 60 m, from anywhere in the player's chunk: 4 chunks; 2 before
  0.49.24, when a river's flow stopped 33–48 m out, BUGS.md #42),
  each sent when its currents change or 3 s after it was last sent, 8 at most a time and none in a
  session's first 5 s, a chunk gone still once as zeros; a client forgets one not sent again within
  8 s. The client's prediction and stand-ins read
  the same table, so a swimmer in a current predicts as the server moves it.
- **Untouched rivers (G3b):** held water's current is the world map's river's
  (`TerrainGenerator::river_current`, found once as the chunk's water joins the grid): downstream as
  the column sees the channel (the map's direction through the meander warp's inverse), at the speed
  Manning's law gives the column's depth on the river's fall (its segment's, or its course's mean over
  `riverFallReachM`, 256 m, up and down stream where steeper; below) with the liquid's roughness (the grid's
  own law), or at its flow over the column's depth (`river_flow / depth`) where that is faster, at most
  times `riverCurrentScale`, at most `riverCurrentMaxMs` (a steep chute's would be a torrent); a lake is still.
  **Doubled** (0.50.50; owner, 2026-11-09: "double the river current speeds generally"): the scale is 2
  and the cap 3 m/s (were 1 and 1.5), so a typical creek's ~1.3 m/s runs ~2.6. At the cap a swimmer,
  whose headway is the swim layer's 3 m/s, makes no way upstream in the fastest reaches; below it, slowly.
  Only the current reported changes (swimmers, floating bodies, the flow shown): the grid's movement,
  the carried flow and the terrain are as they were, and the current is found again as a chunk's water
  joins the grid (never saved) and sent to clients in `WaterCurrents` (5 cm/s steps, ±6.35 m/s), so no
  world or client on the line disagrees (`a_rivers_current_runs_twice_its_law`, both faces;
  `a_swimmer_in_a_river_drifts_at_twice_its_law`).
  **Level and shallow reaches run** (0.49.19, BUGS.md #38; owner, 2026-11-06: "dead rivers ... the
  shallow ones missing currents"): Manning's speed on no fall is none, and about half of seed 0's
  sampled channel columns (109 of 209) lie in level reaches, so those reaches were still; the flow
  over the depth keeps them running (`every_reach_of_a_river_runs_level_ones_too`; seed 0's dam
  site 0.11 m/s at 1 m deep), and once freed they run by the flow they carry (§2b,
  `a_shallow_flat_reach_runs_downstream_held_and_freed`, both faces). A slow creek's current (0.1
  m/s) was under the flecks' `fromMs` (0.3) and the streaks' (0.4), so it showed no flecks or foam;
  since 0.49.21 both begin at 0.05 m/s (owner, 2026-11-06), faint at a creek's pace. It goes to clients as any other chunk's currents.
  **A reach held level runs as the river round it** (0.49.24, BUGS.md #42; owner, 2026-11-06: "in
  this spot the river stops flowing too"): the map's courses never rise, so where the land dips a
  course is held level, often for 100–200 m, and drops what it held back after it. On its own fall
  such a reach ran at its flow over its depth alone: seed 3974502447's creek by (12855, -3330), a
  0.6 m³/s creek 5.4 m wide and 1 m deep, at 0.11 m/s, just below a reach at the 1.5 m/s cap, so the
  river seemed to stop. Its current's fall is now the larger of its segment's and its course's mean
  over `riverFallReachM` (`flow.json`) up and down stream (`Seg::mean_fall`, `channels::mean_falls`):
  that creek runs at 1.28 m/s, as the reaches round it do
  (`the_owners_level_creek_runs_as_the_river_round_it`; on both faces' maps
  `a_level_reach_runs_on_its_courses_fall`, red: ~100 level reaches a face under 0.4 m/s). Only the
  current changes: the map's levels, the terrain and the flow carried (`river_flow`) are as they were,
  so no world changes. A held chunk's current is found as its water joins the grid, so a saved world
  runs on load.
- **A freed river runs as the river round it** (0.49.43, BUGS.md #47). A held column's current is
  the map's (Manning's on the course's mean fall, ~1.3 m/s on a typical creek), a freed one's its own
  velocity (the carried flow over its depth, ~0.1 m/s on a level reach), so right beside an edit the
  river visibly slowed (flecks, foam, ripples, a swimmer's and a raft's drift) and sped up again
  where it was still held. Now a freed column that is still its river's (`Water::as_river`: a map
  current found at scan or on restore, in the rest by `share`, and a rest velocity of at least
  `currentStillMs`) shows the map's current times `along`, how much of the rest's own speed it
  still runs downstream (its velocity along the rest's over the rest's, 0..=1), blended to its own
  velocity by `near`, 1 at its generated depth and 0 once it is `riverCurrentBandM` (0.2 m,
  `flow.json`) off it. So the river beside an edit runs at the map's current; a pool risen behind a
  dam (deeper, and running little of the rest's speed), a drained or diverted reach (out of the rest,
  or shallower), a lake (no rest speed) and placed water (no map current) keep their own. Only the
  current reported changes, not the water's movement: the grid moves water by its own law and the
  carried flow, which keep a river exactly at rest as drawn; the map's speed is what a swimmer and
  the flow shown should see. Existing worlds: a restored free column's map current is found again
  at its generated depth (`r.depth` in `DWG1`), no new record. **Measured:** the fixture
  (`water::tests` `a_freed_river_column_runs_as_its_held_neighbours`, both faces: a level reach
  carrying 0.1 m²/s under a 1 m/s map current, a wall beside it cut and set again; red 0.100 m/s
  freed beside 1.000 held, green within 20%, and so after a save and restore;
  `a_dammed_reachs_pool_keeps_its_own_still_current`: under 0.1 m/s); in the browser at the owner's
  creek (`?local=1&seed=3974502447&fresh=1&at=12834,348,-3298`, a block set on the bank at (12854,
  331.5, -3323)), the columns beside it read 1.16–1.27 m/s, the held river round them 1.27 (the
  freed columns' own velocity, the carried flow over the depth, is ~0.1).
- **The flow shown (G3d):** from the client's current table, so generated and player-moved water
  look alike: ripples carried by the current (a flow map), foam streaks along it, flecks drifting
  on it, each a setting and per liquid as data (`shared/look/waterflow.json`; ARCHITECTURE.md §6.7).
  Seen from above seed 0's river at (6745, 9644), the streaks run downstream and the flecks drift.
  **The look (owner, 2026-11-06: "perfect white circles on top of flowing water"):** the circles
  were mostly the foam streaks (2 m of taps over 0.3 m noise broke into round blobs) and partly the
  flecks (0.2 m white discs). The streaks are now thin dashes along the flow (0.5 × 0.12 m, tinted;
  validated `lengthM` ≤ 4.5 `widthM`); the flecks are small ragged scraps drawn out along the current,
  translucent and tinted, lit as the surface is (shadows, dusk), eased in and out, kept as often and
  shown as strongly as the current between `fromMs` and `fullMs` allows, and faded where under a few
  pixels wide (ARCHITECTURE.md §6.7 lists the tunables).

**Showing the flow (owner, 2026-11-05):** all three of: ripples that move with the current, foam
streaks along it, and particles drifting on it; each can be turned off in Settings. All water
behaves and looks the same by the same law whether the generator or a player put it there (a held
river's current is the map's, a freed one's the law's; both are drawn alike from the one current
table). As built: G3d below.

## 2d. The water's own thread (ADR 0062, the owner 2026-11-06; built, G5)

The owner: slowing the water whenever much of it moves "is not really acceptable"; "use message passing
for now, make a note about future possibly using shared memory threads"; the water stays saved.

- **A water host** (`dwell-sim` `water/host.rs`): the grid behind one interface, placed **inline** (the
  calling thread: tests, the world-creation fill, a fallback), on a **native thread** (the dedicated
  server and native tools, `std::thread` and channels), or in a **browser worker** (a second worker the
  local-mode worker starts, by `postMessage` with transferred buffers).
- **What the grid reads becomes its own** (`water/cells.rs`): a byte a cell, solid, open, or water and its
  fill in eighths, per loaded chunk (a uniform chunk as one value). The grid's reads (`cell_kind`,
  `floor_at`, `found`, the scan for water) go through it instead of the `VoxelWorld`.
- **In** (the server, each tick, batched): chunks loaded (their cells) and unloaded; cells edited (their
  new kinds; the edit's columns touched, as `touch` does now); the players' positions; at a water tick,
  the water time to run; asks for the record (before a save) and for a report (`waterReport`).
- **Out** (read at the server's next tick start): water cells written (each with the kind it replaced),
  the awake chunks' currents, the chunks it wants loaded, the record, reports. A write whose cell the
  world has since made solid, or anything but open or water, is dropped: the edit that did it is already
  on its way in. The server broadcasts the writes as one modification, as now.
- **Falling behind instead of slowing physics:** a water tick not yet run when the next is due adds its
  time to it; the worker runs what it is owed as fast as it can, with the per-step guard (`stepBudget`)
  raised so a tick still ends; past `maxOwedS` (data) the rest is dropped and the water's clock slows, as
  now.
- **Saving:** the server asks for the record a moment before each save and writes the newest it has;
  closing a world (and a native server's shutdown) waits for a fresh one, at most a second.
- **Later** (not built): shared memory (WASM threads; needs cross-origin isolation, which GitHub Pages
  can't set, a service-worker shim there, native in Electron and Capacitor), and the grid split across
  threads by chunk if one thread isn't enough.

**As built (G5):**

- **The copy** (`water/cells.rs`): `Cells`, a `ChunkCells` per loaded chunk (`Uniform(byte)` or a
  32 KiB `Mixed` array); bytes 0 solid, 1 open, 2–9 liquid in eighths, 10 and 11 a block holding
  water in its open part (a ramp: shaped, with a `flooded` property), dry or flooded, 12 and 13 a block
  water passes through (leaves), dry or flooded (`byte_of` from the registry's `liquid`, `fill`,
  `replaceable`, `solid`, `passable`, shape and properties).
- **Leaves let water through** (WORK_QUEUE item 45; owner, 2026-11-12: "leaves also should let water
  flow through freely"): a block players and pieces pass (`passable`, leaves) with a `flooded` state is
  open to the grid's flow (`cells::PASS_*`, kind open: floors are found below it, water spreads and
  runs through it as through air), and is kept: `draw` never writes water blocks in its place but sets
  it flooded while the column's water stands half a fill step into its cell and dry when it goes
  (`Write::flood`). Bodies' cells (felled crowns) are not in the grid at all, so they never blocked it.
  **Generation unchanged:** `found` (the scan) takes leaves under a run of water into its column (the
  floor the solid below them) but the level is still the liquid's top, so generated water is held at
  the levels it was, at rest (a held column's depth over a leafy bed is deeper, so its reported river
  current, by depth, can differ a little there; the terrain, the water blocks and the levels don't).
  Tests: `water_flows_through_a_wall_of_leaves_as_through_air` (both faces: the water beyond a wall of
  leaves stands as high after 40 s as with none, within 1 mm, the leaves flooded under it and dry over;
  red: no water past them), `generated_water_among_leaves_is_found_at_its_level_and_rests` (both
  faces). A ramp is solid to
  the flow; drawing a column floods the ramps in its rows and its neighbours' while the water beside
  or over them stands half a fill step into their cell, and dries them when it goes (BUGS.md #36). The grid's reads (`floor_at`, `found`, the scan, what
  an edit trapped, `draw`) all go through it; `draw` writes its own copy as it writes water. On the
  wire a mixed chunk is runs (a byte and a u16 length), a few hundred bytes for a terrain chunk.
- **What changed** (`cells::Mirror`): each loaded chunk's `Chunk::stamp` and revision as last told.
  At each water tick, chunks new to it go as fresh loads (their water read, as `scan` did), chunks
  stored again or changed outside a modification go whole (not read again), gone ones as unloads.
  Edits and the water's own writes bump a chunk's revision in `broadcast_changes`, where the mirror
  is told (`told`), so they don't send the chunk again: an edit goes as its cells (`In::Edit`).
- **The host** (`water/host.rs`): `WaterHost` with `Placement::{Inline, Thread, Remote}`
  (`ServerConfig::water`; the dedicated server's default is `Thread`, tests' and the fallback
  `Inline`); `WaterCore` the water's side (receive a batch, `work`: run what is owed, answer); batches
  `WI1`/`WO1` with a sequence number, the answer carrying the last one seen (so the server knows what
  is still queued); malformed batches refused. Inline keeps 0.49.7's behaviour (`stepBudget`, the
  rest lost); the thread and the worker run `threadStepBudget` a run and owe the rest up to
  `maxOwedS` (`flow.json`); the native thread merges batches that queued while it ran (their time
  owed together).
- **The browser** (`client/src/local/waterWorker.ts`, `web/water_worker.rs`): the local-mode worker
  starts the water worker (a nested module worker; the world's maps passed to it so its rivers need
  not compute them) and carries the batches both ways, transferred; the first batch is `In::Init`
  (the world's generator and seed). Without nested workers, or with `?water=inline` (the bench's
  comparison), the water runs inline. A save (the page hidden or closed) asks for the record, carries
  it back and waits for it, a second at most, before it commits; autosaves ask 30 ticks ahead.
- **Telemetry:** `Server::water_stats` (the host's `HostStats`: batches unanswered, runs, the last
  run's water time run, owed and dropped and its wall time, the longest run, the water's clock, awake
  chunks, the copy's bytes; writes dropped as overtaken); in the browser `__dwell.serverStats()` (and
  the bench's `server` step) with the server's tick time a second.
- **Tests:** `water::tests` `the_water_on_its_own_thread_runs_as_inline` (both faces: the same cells
  and record through the inline and threaded hosts, each tick waited on), `the_record_survives_the_host`,
  `a_threaded_water_owes_what_it_hasnt_run_and_drops_past_the_cap`; `host::tests` (batches round
  trip, malformed refused); `cells::tests`; `tests/water_thread.rs`: the same water from a server
  inline and threaded, `a_water_write_overtaken_by_an_edit_is_dropped` (red without the check: the
  write turned the placed stone to water), `the_physics_tick_does_not_wait_for_the_water` (a host
  held 250 ms a run: inline a tick takes it, threaded none over 125 ms),
  `the_waters_record_is_saved_and_restored_across_its_thread`; the measurement below
  (`measure_a_flood_on_and_off_the_tick_thread`, ignored).

**Measured (2026-11-06, an M-series Mac):**

| | Server tick p50 / p95 / max | The water's clock over 20 s (1,440 water s given) |
| --- | --- | --- |
| Native, a 61 × 57 lake cut 20 wide on the flat world, 60 Hz paced: inline, no budget (before 0.49.7) | 2.3 / 44.8 / 146.7 ms | 1,440 s |
| … inline, `stepBudget` (0.49.7–G5) | 2.7 / 14.0 / 18.8 ms | 80 s (1,360 dropped) |
| … its own thread (G5) | 2.1 / 3.5 / 4.9 ms | 1,437 s (2.7 owed; runs up to 29 ms on the water thread) |

In the browser (the bench, `?local=1&seed=0&fresh=1&at=2364.5,142,7443.5`, a stone wall 31 m across
the river and a pit 31 × 29 m dug beside it, 40 s, `--unthrottled`): with the water worker the local
server's ticks averaged 7.0 ms, its worst `advance` 111 ms in the first 3 s (the edits' own chunk
work) and 15–20 ms after, and the water ran 2,808 of 2,880 water s (owed none, dropped none; its runs
8–18 ms); inline (`?water=inline`) the ticks averaged 9.4 ms, worst 237–252 ms over the first 9 s,
and the water ran 916 s (1,859 dropped). The copy of the world held 1.7–1.8 MB there. What is left on
the server's thread during a flood is mostly the LOD's: each chunk the water rewrites is downsampled
again (`update_lod`, on the tick in the browser and the tests' servers, `lod_threads` 0), a cost of
the water's writes, not its simulation.

**The flood's LOD and terrain off the tick (the follow-up, owner 2026-11-06):** with the water on its
own thread, what was left on the browser server's tick in a flood was the LOD: every water tick
rewrote the flooding chunks, and each one's LOD section was computed again (the generator's 2–10 ms a
section natively, more in WASM), on the tick (`update_lod`; a native profile of the dam site had 77 %
of the tick there, 57 % in `generate_lod`). Weighed: a per-tick budget alone (a section is one job:
a tick still takes a whole one), coalescing alone (the first computation of each section is still
the generator's, on the tick), and moving the work off the tick. Built, all three kinds:

- **Coalesced:** a chunk changed by the water's writes holds its section 2 s from the first such
  change (`LodPropagation::mark_chunk_settling`, `WATER_LOD_HOLD_TICKS`), so a section the water
  keeps rewriting is computed once a hold, not ten times a second; an edit computes at once.
- **Kept bases:** a modified section's generated cells are kept (`MAX_BASES`), so computing it again
  is its downsample only. Over a 10 s flood on the flat world, 51 sections ran the generator 51
  times (2,740 times before) (`a_floods_lod_is_computed_once_a_hold_from_kept_bases`, red before).
- **Off the tick in the browser:** the local server's LOD sections and the chunks it wants generated
  (the water's wanted chunks among them, a chunk's generation 10 ms natively) are jobs for the
  **server-jobs worker** (`jobs.rs`, `ServerConfig::jobs_remote`), a third worker beside the water's;
  `?serverjobs=inline` keeps them on the tick for comparison.
- **The same LOD:** after a flood the sections, on the tick or from the worker, are those computed
  from scratch from the world (`the_lod_after_a_flood_matches_a_recompute_on_the_tick_and_in_its_worker`).

Measured at seed 0's dam site, natively (`water_lod.rs` `measure_the_dam_sites_flood_ticks`, the
wall and pit, 60 Hz paced): the LOD on the tick, ticks up to 30 ms in the flood's first 3 s (the
edits' own tick 26 ms) and ~5 ms on average before the hold and kept bases, 0.2–0.4 ms after; with the
jobs off the tick, no tick over 3.9 ms (the edits' own). In the browser (the bench, `--unthrottled`):

| | Ticks: mean, worst (first seconds; then) |
| --- | --- |
| The wall alone (`dam-only`, 30 s), 0.49.13 (#348) | 4.2 ms, 58 ms (first second; 8–15 after) |
| … the jobs on the tick, held, kept bases (`?serverjobs=inline`) | 0.46 ms, 54, 26, 31 ms (first 4 s; ≤ 7 after) |
| … the server-jobs worker | 0.30 ms, 7 ms (13 once at 5 s; ≤ 6 after) |
| The wall and the pit (`dam-flood`, 40 s), 0.49.13 (#348) | 7.5 ms, 130, 40, 42, 36 ms (first 4 s; 15–26 after) |
| … the server-jobs worker | 1.5 ms, 45 ms (first second), 27, 29 (2–7 s; ≤ 19 after) |

What is left over 25 ms with the pit is the pit's own collapse: its cut undercuts the bank and the
pieces that fall are bodies stepped on the tick (a trace of the first 4 s: of the server's 1,118 ms,
764 ms in the physics step, the water and LOD none of it). Without the pit no tick passes 13 ms. Fixed in 0.49.29 (BUGS.md #45, ARCHITECTURE.md §7.3): the sand had jammed against the cut's walls, a body for 30 s; it now falls and is blocks again within ~5 s, the cut's worst second 5.1 ms mean in Chrome.

**Deviations:** the browser's water worker is started by the local-mode worker (nested), not by
`connect.ts`, so a friend world's host carries it too; the water's report is asynchronous there
(`takeWaterReport`). The inline host keeps the step budget and loses the rest, as before (a fallback,
and what the tests' servers run). The players' positions are sent but not used yet. `Water::tick` on a
world stays for tests and tools, its copy kept by a mirror of that world.

## 2e. Waterfalls (the owner, 2026-11-06; built, G6)

The owner, on a dam with a notch, the water standing in the notch and nothing below it: "Do we not do
waterfalls or flowing water over a certain height?" The grid holds one level per column; water crossing a
drop goes from the high column to the low one within a step, and only the water standing in columns is
drawn, so nothing is drawn where it falls. The owner's answers:

- **The look:** a falling sheet from the lip to where it lands, its width and thickness from the flow,
  with foam and spray where it lands; look values as data.
- **Physics:** a fall pushes players and floating bodies in it down and out, by how much flows; it can't
  be swum up.
- **Sound:** a rushing sound from each fall, louder with more flow and nearer, from the sounds data.

Design (to confirm in building): a **fall** is a face between two columns where water flows (the current
at the high column points across it, over `minFlow`) and the far side's water (a fall lands in water or a
flooded block, never on dry ground: since 2026-12-01, owner, a flood's front spilling over land was a crowd of moving
waterfalls) lies more than `minDropM` below the near side's level, with the cell over the far side open. A fall is drawn and heard only once it has
stood in place `showAfterS` (2 s, `shared/look/waterfalls.json`; `SteadyFalls`, owner 2026-12-01: a moving front is none);
its push is at once. Falls
are found from what both server and clients already have (the world's water cells and the current
table, `VoxelWorld::currents`), by one shared function in `dwell-world`, so the server's physics and the
client's prediction and drawing agree with no new message: the lip (the near level at the face), the
landing (the far surface), the width (1 m per face, merged along a lip) and the flow per metre (depth ×
speed). Data in `shared/fluids/` (detection) and `shared/look/` (the sheet, foam, spray) and
`shared/sounds/` (the sound).

**Step 1, does the notch spill (2026-11-06)?** Yes: natively (`crates/dwell-sim/tests/waterfalls.rs`,
a dam's notch below the reservoir's level and a notch in a dam across a drawn river, both faces) and
in the browser at seed 0's dam site (a pit dug below a notched dam filled from 135.0 to 138.9 m in about
25 s). Before 0.49.19 (BUGS.md #38) a level reach carried no river flow, so a dammed reach drained down
to the notch's floor and stopped: the owner's flat sheet standing in the notch with nothing below. With
the river's flow carried, the notch keeps spilling; what was missing was drawing it, as below. Not a
grid bug, so no BUGS.md entry.

**As built (G6, 0.49.31):**

- **Found** (`dwell-world` `falls.rs`, data `shared/fluids/falls.json`): as designed, one function for
  the server and clients, face-local, from the water cells (a column's water on a floor) and the current
  table. The far side's cell at the lip's top row must be open; its surface is looked for down to
  `maxDropM`; a fall needs more than `minDropM` (0.75 m, so a drawn river's 0.5 m steps are not falls),
  `minSpeedMs` (5 cm/s) across the face and `minFlowM2s` per metre. Faces along a lip within `mergeM`
  (0.3 m) of each other's lip and landing merge. The client finds them every `refreshS` (0.25 s)
  within `drawM` (64 m); the physics asks per body (`push_at`, a few columns round it).
- **Physics:** in a fall's sheet (beyond the face by `reachM`, 1 m; from the landing to the lip) a body is
  drawn toward the falling water's velocity, `pushOutMs` (2.5 m/s) out and `pushDownMs` (6 m/s) down at
  `pushRate` (3/s), each by the strength (flow per metre over `fullFlowM2s`, 0.5 m²/s), only further out
  and down, never up. **Deviation:** a player standing on the ground under a fall is carried out at the
  water's out speed directly, since an approach never beat the ground's friction (0.12 m in a second).
- **Look** (`render/waterfalls.rs`, `shared/look/waterfalls.json`): the sheet a curve of quads from the
  lip (4 cm off its face) to the landing, thrown out at the lip's current (at least 0.3 m/s) and falling
  under gravity, its opacity 0.35 to 0.8 by the strength, streaks running down at its speed; a foam patch
  and spray puffs where it lands (tinted, not white: the owner's view of the flecks). **Deviation:** the
  thickness is shown as opacity, not geometry (a single double-sided sheet). Seen in Chrome at seed 0's
  dam site: the sheet hangs from a 4-wide notch into the pit below.
- **Sound:** a `waterfall` loop per fall (`FallSounds`), the loudest 3 within 40 m, louder by flow
  (square root of its share of `fullM3s`, 2 m³/s) and nearer.
- **Setting:** Water → **Waterfalls** (as G3d's flow switches: each a setting), the drawing only.

## 2f. An outward kick from outside the grid (blast waves; built, 0.49.48)

The grid takes one push from outside: `Water::wave(Wave { at, reach, speed, free })`, sent through
the host as `In::Wave` (encoded as tag 9: the point, reach, speed and free radius as f64s), so it runs
the same inline, on the water's thread and in the browser's worker (a test runs one both ways). It is
kept and given at the next step, after the edits are applied and the ring grown: every face between
two columns within `reach` of `at` (the distance taken to the columns' water span) gets
`speed` × its wet height × (1 − d / reach) × the face's share of the outward direction added to its
discharge (`qx`, `qz`; the rest layer untouched, so the difference is what moves). Only discharge is
added: the water is conserved, and the face law carries, reflects and damps it. The columns it
kicks, and the held columns within `free`, are freed and their chunks woken; held water left beyond
`free` takes the wave in (it stays at its level). Its user is a blast (docs/EXPLOSIVES.md §3.5).

## 2f′. A still rest is not stepped (fix 3, 2026-11-30)

The rest layer (the water as generated) is stepped beside the water each substep. A chunk whose rest carried no flow at
its last law (`Chunk::rest_moving` false; set again whenever a rest column is written: a scan, the ring's new columns,
a restore), beside neighbours whose rests are still, skips the rest's law and limiter, and the balance reads its rest
terms as zero (its share kept as latched). The water moves the same, bit for bit (the 64-block dam break's writes each
second unchanged); the rest's law at that dam's peak went from ~92 to ~28 ms a second.

## 2f″. The law eight faces at a time (SIMD, CPU step 3, 2026-12-01)

An awake chunk's faces are computed together (`water/law.rs`): its layer is gathered into a halo (its 16×16 columns
and one round it from its four neighbours, plus the two corners the law reads, the east's north and the south's
west; NaN where there is no chunk), then the face law runs on `wide`'s `f32x8` (NEON on Apple silicon, SSE/AVX on
x86, simd128 in the browser's module) over each row's +x and +z faces, eight to a vector. A sleeping chunk's faces
toward an awake one still go one at a time (`face_at`). The law is the same in both, with its divisions folded
(the friction and the slosh's drag one division each, scalar too) and a division-free cube root (an inverse-cube-root
Newton iteration, within 1e-6 of `f32::cbrt`); a vector with no wet face returns at once, and the slosh's drag only
runs where a face sloshes. A test runs every face of a flooding lake over four chunks both ways and compares them.
At the 64-block dam's peak the law went from ~136 to ~54 ms a second and the rest's law from ~30 to ~17.

## 2f‴. The law shared among threads (CPU step 4, 2026-12-01)

Natively (the desktop server, a dedicated server) the awake chunks' law is shared among threads: the cores less one, at
least 12 chunks a thread (since fix 2, rayon's kept pool). Each thread reads the layer as it was
and fills its own chunks' faces (`law::Faces`, kept between substeps); they are written after, so the water moves bit
for bit as on one thread (`the_law_shared_among_threads_moves_the_water_exactly_as_one_thread_does`). The browser's
module (the page's local world) runs it on one thread: WebAssembly threads would need shared memory and a
cross-origin-isolated page. At the 64-block dam's peak (an M1, 4 performance cores) the law went from ~54 to ~33 ms
a second; the water's whole step barely moved (~260 ms), the settle, balance and drawing being one thread still.

Fix 2 (2026-12-01): rayon's kept pool replaces the threads spawned each substep, and takes the outflow limiter, the settle
and the balance's flow sums too, each chunk's work read-only into its own output (`SettleOut`, `BalanceOut`, the limiter's
scales), then taken in chunk order (the layers' flow arrays boxed and swapped, not copied). A column's share of the rest
is worked out with the flows as the shares stand and kept unless one changes in that substep; then they are taken in
order as before, so a cut runs down a river in one sweep. The water moves bit for bit as on one thread. At the 64-block
dam's peak the flow went from ~145 to ~95 ms a second and the water's step from ~261 to ~209; the drawing (~74) stays on
one thread (a column's ramps read its neighbours' cells as written).

## 2f⁗. A flood's LOD held up the levels (fix 3, 2026-12-01)

A chunk the water changes holds its level-1 LOD section 2 s (`WATER_LOD_HOLD_TICKS`) before it is computed; written, that
section used to mark its parent dirty at once, and so up to the root, so a flood rewrote every level about as often as
level 1. A section the water changed (`LodPropagation::watery`) now holds its parent in turn, longer the higher
(`water_hold_at`: the same at level 2, then doubling, at most 16 times: 32 s from level 6). An edit's sections still climb
at once and ahead of the water's (`urgent`), and a parent not yet modified is computed at once (so the index tells clients
a newly flooded region is modified). At the 64-block dam's peak the server's LOD went from ~100 to ~30–58 ms a second.

## 2g. Springs and sinks (built, 2026-11-30)

Owner, 2026-11-30, for the aqueduct river: "A real spring", scene data only. `Water::set_sources(Vec<Source>)`
(through the host as `In::Sources`, tag 10, replacing the list) gives springs and sinks: each the free columns within
`radius` of `at` (world x, z) on its face, their floors found under `top_m` where the grid has no column there (dry
ground gets one; a column whose world isn't loaded is left). Each step they are freed and their chunks woken; each
substep a spring adds `rate` m³/s shared evenly over its columns, and a sink empties its columns (`poured`, `sunk`
count them, so the volume balances). They aren't saved in the water's record: their scene gives them again
(docs/THEATER_MODE.md §6.3). The grid still holds one water surface per column, so a source can't feed water running
under other water (BUGS.md #248).

## 2h. Lossless LOD handover (owner requirement, 2026-12-18; not supported yet)

Owner, 2026-12-18: "it deterministically can simulate at high LOD and go back to low LOD in a consistent, lossless
way, so if you build a canal system for your farm, it doesn't suddenly flood when you walk away from it since the
canals are thinner than the LOD supports. And vice versa on that new requirement from high to low LOD and from low to
high LOD."

- **The requirement:** water handed from the near grid (1 m columns) to the far water (32 m cells) and back keeps where
  it is, how much there is and where it flows: a 1 m canal stays a canal at low LOD and comes back as the same canal,
  deterministically, both ways, with no flood, drain or spread from the handover itself.
- **Why it fails today:** a far cell is one ground level and one depth over 32 × 32 m, so a canal's water handed to it
  becomes a film over the whole cell (or, where the cell's ground is above the canal, water standing on nothing), and
  handed back it is poured onto the cell's low columns to a level (`far_pour`), not into the canal it came from; flows
  through features narrower than a cell (channels, gates, dams) aren't representable in the far law.
- **Not designed yet:** the design is to be asked one question at a time. Candidates to discuss: keeping a sleeping
  chunk's columns exactly as they were while unloaded (frozen near state, no hand-over at all) with only its edges'
  net flows carried by the far water; or a far cell that keeps a summary of its near structure (channels as links with
  capacities). Tests to come: a canal loaded, unloaded and reloaded keeps every column's depth (to the bit) on both
  faces; the far water's flow through it matches the near's.

## 3. Generation

- **Kept:** the world map (ADR 0049): uplift, stream-power erosion (the valleys), fill-and-spill lakes,
  rain routed and accumulated, rivers traced with their discharge.
- **Removed from the block-scale generator:** river beds cut from the map's lines, drawn water levels,
  lips, chutes, the pool graph, lake shores forced over their level.
- **The whole-world fill, at world creation:** (1) fill-and-spill on the block-scale ground: a priority
  flood from the sea and the world's edge fills every depression to its spill level; the sources'
  discharge is routed down the flood's tree; (2) a short grid settle from that state, so the stored
  water is at rest under the runtime law; (3) the water layer stored with the world. Both faces.
- **Erosion at generation (G0 prototype, `waterbench` `nobeds`):** after the fill, the same grid runs
  and the water carves its own channels: each column's water carries a load of sediment (more the
  faster it runs), picks up soil where it carries less than it can (the top block and the dirt under
  it, 3.5 m; never stone, nothing where the band is rock), drops it where it carries more; the load moves
  with the water, so pits fill as channels cut. Sped up: 10 water minutes carve years.
- **Valleys kept (G0 finding):** with no valleys either, the map's coarse ground puts saddles 15–47 m
  high across a river's course, so fill-and-spill makes deep ponds that 3.5 m of soil can't drain. With
  the generator's valleys kept (from the map's courses) and only the bed, lips and drawn water dropped
  (`TerrainGenerator::ground_with_valleys`), fill-and-spill and erosion make a river in a channel it
  carved (2 km square: fill 0.4 s, 10 water minutes of erosion 37 s on one core). Shown to the owner;
  their verdict sets G1.
- **The river at the depth its flow needs (G0 finding):** a fill that put the river in as a film left
  it half an hour from reaching its lower reach (a 40 m-wide, nearly flat valley floor stores ~20,000 m³
  before 11 m³/s passes on): the "broken" stretches. The fill now routes each spring's flow down its
  way and, across each point of the way, sets the level whose wet section carries that flow by
  Manning on the local slope; the river runs its whole length from the start. Open: below a steep drop
  the river runs deep but carries less than the map's flow (sediment at the drop's foot ponding it, or
  the measuring cut off the meandered course); a cut across a steep valley side sets water too high
  for a moment.
- **Sources:** springs where the map's rivers rise and where their discharge grows; the sea a held
  level. Rain everywhere later.
- **No long spin-up** (the owner asked whether creation must run far faster than real time): the
  fill-and-spill doesn't step time; it puts the water where it stands in one pass (seconds), so rivers
  and lakes exist the moment it ends. Only the settle steps time, and from a good start it only irons
  out centimetres. Measured from other starts on one face (everything awake, M1 laptop): the
  generator's drawn levels needed ~1,500 water s to balance (~25 min), Manning normal depth ~600 s
  (~10 min); sleeping runs 3–22× faster. So creation stores the fill, play starts at once, and the
  runtime law (the same law) finishes the settle as it runs, near players first; optionally a short
  settle around the spawn while the world loads. To measure in G0: the settle from a fill-and-spill
  start.
- **Under a minute, shown:** creation's target is under a minute (the owner), natively and in the
  browser, with its stages shown as they run (the map's hydrology, the fill per region, the settle
  around the spawn), visually if possible: the world map with its water spreading as the fill runs.
- **Storage (recommended):** the generated water (the fill: depths, and each face's flow from the
  routed discharge) is a pure function of the seed, so it isn't saved: it's recomputed on load, as
  untouched terrain is. The water settles away from the fill wherever the simulation runs (the owner:
  "doesn't it settle though?"), so a chunk is saved only when its water differs from the fill by more
  than the band (5 cm) or was edited (dams, floods, player water): a settle that moves water by cm
  re-happens invisibly after a load, and a saved chunk keeps depth and flows both (a flowing river
  saved without its flows restarts from rest and surges), compressed (depth to the mm, flows as half
  floats, per chunk). This holds only if the fill is close to steady, which G0 measures; if the settle
  moves water more than the band across wide areas, improve the fill until it is within the band, or
  settle once at creation and keep the result as a per-seed cache (compressed, tens of MB a world,
  within the minute).

## 4. Data (`shared/water/`)

```json
{
  "sleep": { "band": 0.05, "calmWindow": 10, "wakeDrift": 10, "release": 5, "faceJump": 0.1 },
  "flow": { "manning": 0.03, "theta": 0.95, "cfl": 0.7, "vectorFriction": true },
  "pools": { "minColumns": 64, "maxSpeed": 0.05, "levelBand": 0.05, "maxRate": 0.01, "check": 10 },
  "sources": { "riverSprings": true, "rain": false, "seaHeld": true }
}
```

One generator emits the Rust constants and the TS shell's copy; a bad entry fails with a message; a
test adds a fixture by data alone. Per-world values travel in WorldSettings (ADR 0054).

**As built (G4a, 0.49.1):** the runtime's settings live in `shared/fluids/flow.json` (the file the
basins used, reshaped, so its generator and CI check carry on): `speed`, `tickEvery`, `theta`, `cfl`,
`maxSubsteps`, `sleepBandM`, `wakeBandM`, `calmS`, `releaseS`, `jumpM2s`, `releaseM`, `editReach`,
`fillHysteresis`, the slosh's drag (`sloshDampS`, `sloshWindowS`, `sloshSpeedMs`; BUGS.md #41b: a face
whose flow reversed lately is pulled toward still, the slower the more), and `liquids` (each liquid's block, Manning's roughness, weir for the generator's
chute streams, running block; the first is the one drawn). `shared/fluids/gen.mjs` validates it
(ranges, registry blocks, the wake band at least the sleep band) and emits `flow.gen.rs`;
`dwell_sim::water::Settings::of` turns it into the engine's settings and `Water::with_settings` runs
any (`a_liquid_given_by_data_alone_runs_by_its_own_roughness`). The TS shell reads none of it. Pools
and sources join the file with G2b and G1b; per world, only the speed so far (WorldSettings).

## 5. Phases (a draft for the implementation plan)

1. **G0, the prototype finished:** the whole face settles (the awake count stops climbing), no column
   over 10 cm against stepping everything, the pools' passes parallel; measured in the scratch
   benchmark on the game's terrain (a river-heavy window, then a whole face). Then the fill-and-spill
   start on the game's ground with no beds: its time, the settle after it, and rivers as sheets shown
   to the owner (a prototype, before G1). Creation's budget: under a minute.
2. **G1, the fill at generation:** the steady solve on block-scale ground plus the settle,
   deterministic natively and in WASM; the block-scale generator stops drawing beds, levels and lips;
   a new compatibility line.
3. **G2, the runtime grid in `dwell-sim`:** the water layer per chunk, sleeping, pools, held outlets,
   saving; edits (dams, diversions, floods) as ordinary block edits; both faces; replaces basins and the
   pool graph.
4. **G3, clients:** awake chunks' water over the network, the surface drawn from depth (the water
   renderer, LOD), currents on bodies and swimmers.
5. **G4, data:** `shared/water/*.json`, generator, validation, WorldSettings.
6. **Later:** rain as a source layer; block-scale carving by the same flow.

## 6. Open questions for the owner

- **Caves and overhangs** (§2a): deferred by the owner; until then a column holds one water surface.
