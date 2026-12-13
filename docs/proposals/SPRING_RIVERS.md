# Rivers from springs only (proposal)

> **Status: proposal, not adopted** (owner, 2026-12-12). Written for the owner to read before "go". It
> starts from G1 ([WATER_SURFACE_GRID.md](../WATER_SURFACE_GRID.md) §"G1", decided 2026-12-03) and marks
> where the owner's answers of 2026-12-12 change it. The answers, in the owner's words, are in
> [WORK_QUEUE.md](../WORK_QUEUE.md) "The moon rolled back; the planet the default again", item 2.

## 1. The owner's intent

"One change I'm planning quickly after that version is disabling invisible rain, when we implement again, it'll be
visible. Removing the harsh river banks. Starting with just springs as headwaters." Then, one question at a time:

| Asked | Answer |
| --- | --- |
| Which invisible rain | **Both**: no rain at creation (it no longer sizes rivers) and no run-time top-up of river columns |
| Which banks | **All of it**: no valley cut, no levees, no lake rims |
| Where river water comes from | **Springs only**; with the pre-pass offered: **both, as a world option** (below) |
| Where springs go | **At today's river heads**, each sized to the river it fed |
| The sea and generated lakes | **No lakes**; the sea: "no oceans either", then "Let's fill up the seas then for now" |
| The world's edge | "an edge of bedrock around the world up to "sea level"" |

**Owner should see:** a new world with no water from unseen rain; every river starting at a visible spring and
running on natural ground (no cut banks), spilling where the ground beside it is lower; the seas full to sea level
as a held level; and, with the dry-start option, springs on dry ground whose rivers grow in front of the player.

## 2. What changes from G1

| | G1 (2026-12-03) | This proposal |
| --- | --- | --- |
| Sources | springs at river heads **and** where a river's flow grows (tributary inflow, rain on its course) | springs at **heads only**; a river carries what its springs give, plus its tributaries' |
| Rain | none at run time ("rain everywhere later") | none at all: the map's rain only **chooses the heads**, it adds no water |
| River courses | the map's carved channels, banks and levees | **no carving at all**: no channel, valley or levee; water finds its way over the natural ground |
| Lakes | generated (the map's priority-flood lakes) | **not generated**; a lake forms only where a river pools |
| Sea | a held level | **generated full** to sea level, a held level as in G1 (no rim while the seas are generated: §8 Q3) |
| Creation | fill-and-spill (one pass, seconds), then the live settle | the same pass from the head springs (**"rivers ready"**, the default), or **"dry start"**: springs only |

What is kept from G1: the fill-and-spill pass and its time budget (under a minute, shown), the live water's law
(the same grid, sleep and wake), storing the fill as a pure function of the seed (only changed chunks saved), and the
springs' panel in creative.

## 3. Data

- `shared/worldgen/hydrology.json`: `rain` stays as the **placement** model only (the runoff that finds the heads);
  a new `springs` block: which heads get one (`minDischarge`, today's `headwaters` threshold), how a spring's rate
  comes from its river's discharge at the mouth, shared among the heads that feed it (§8 Q1), its radius.
- `shared/worldgen/terrain.json`: `rivers`' valley and levee keys and `lakes`' rims removed or zeroed (one change,
  the generator then carves nothing).
- World settings (ADR 0054): `waterStart` = `ready` (default) | `dry`, chosen in New world → More options; saved
  with the world.

## 4. Engine

1. **Heads.** The map's hydrology runs as today (rain → runoff → discharge) but only to list river heads and their
   discharge. No channel geometry is kept.
2. **Springs.** One `Source` per head (today's scene `Source`: point, radius, rate), generated from the seed, never
   saved. The rest layer (the per-column implicit spring) is removed for rivers.
3. **Terrain.** The generator stops carving channels, valleys, levees and lake shores. The sea floor stays as
   generated.
4. **Creation, `ready`.** The fill-and-spill routes each spring's flow downhill over the natural ground and sets
   the levels it stands at (pooling where it must, spilling over low ground), in one pass. The sea is filled to sea
   level. Play starts; the live water settles the rest near players.
5. **Creation, `dry`.** Only the sea is filled. Springs run from the first tick; rivers grow live, only where
   terrain is loaded (water never spreads into unloaded world), fast-forwarded elsewhere as today.

## 5. Budgets

- Creation (`ready`): under a minute natively and in the browser (G1's target), stages shown.
- Run time: the springs are a handful of sources instead of a supply in every river column; to measure.
- `dry` start: how long seed 0's spawn river takes to reach the sea at real time; to measure (it may be hours).

## 6. Both faces, compatibility, networking

- Both faces: heads, springs, and the fill per face, face-local; tests through `both_faces!`.
- **A new compatibility line** (0.79): the terrain a seed generates changes (no carving, no lakes).
- Networking: springs are server-side; clients see only the water. `waterStart` is a world setting sent at join.

## 7. Tests

- No river column has a run-time supply; water enters only at springs (red on today's rest layer).
- Every river's water traces back to a spring.
- No generated lake; the sea is full to sea level (both faces).
- The terrain beside a river is the natural ground (no column cut or raised for a channel, valley or levee).
- `dry`: at creation only the sea is water; after N seconds the spawn's spring has a stream.

## 8. Open questions

1. ~~A spring's rate~~ **Answered (2026-12-12): "The river's flow at its mouth"**: each river's discharge where it
   meets the sea, shared among the heads that feed it, so rivers keep roughly their old sizes and the heads are
   strong springs.
2. ~~Spill on flat ground~~ **Answered (2026-12-12): "Erosion later"**: nothing is cut now, so flat ground gets wide,
   shallow water; later, flowing water erodes its own bed as a live system (its own design).
3. ~~The rim's width~~ **Answered (2026-12-12): "We don't need it while oceans are pregenerated."** No rim for now:
   the sea is generated full and held; the rim comes back only if the seas are ever filled by the rivers.
4. Visible rain later: its own design (clouds, falling rain, rain adding water) when the owner asks.

## 9. After "go" (2026-12-12)

- **No valleys, ponds allowed.** Told G0's finding (WATER_SURFACE_GRID.md "Valleys kept": without valleys the
  coarse map leaves ridges 15–47 m high across a river's course), the owner: "I think no valleys, natural filled ponds
  allowed, soon erosion will carve rivers more naturally." A river fills a pond behind each ridge and overflows.
- **Far water first (build paused).** The live water runs only within ~100 m of a player (the server's 3-chunk view),
  so springs alone leave far rivers dry. The owner: "I think we're going to need a catch up system or low detail
  simulation or something like that. For example, if I release a flood up river, then fly away from the river, not
  along it, to where the river ends, eventually I should see the flood. Same for if I dammed a fully run river, and
  skipped the river to way down river, it should dry up eventually whenever the water or lack of water reached it.
  This is a key part of our simulation and may require more thought and design." Being designed, one question at a
  time.
  - Q1, the model → **"A coarse grid, whole world"**: the same water law on big columns (16–32 m) over both faces,
    built from the terrain's heights, always running and asleep where still; near players the fine grid takes over
    and hands its flows back at its edge.
  - Q2, drawn far away → **"Not drawn for now"**: it only simulates; far water shows once the fine grid takes over.
  - Q3, while the world is closed → **"No, time stops"**: the water resumes exactly as it was.

## 10. Far water: the coarse grid (design)

The owner's answers above set it; the rest are defaults to measure, marked so.

- **The grid.** Each face gets a second water grid over the whole disc: square **far cells** `farCellM` wide (16 m to
  start; data in `shared/fluids/flow.json`, measured before it's fixed), each with a ground height and a water depth,
  run by the near grid's own law (the same flows between neighbours, the same sleep and wake), only at its own scale.
  Far cells live in tiles allocated only where water has been; dry country costs nothing.
- **Its ground.** A far cell's ground is the terrain generator's surface over its square (the lowest column's top, so a
  channel narrower than a far cell still passes water), from the same sections the distant terrain uses. Where a player edits the blocks, the cell's **sills** are measured from them at once (`water.rs` `far_sill`: the lowest level water crosses the cell at, west to east and north to south, each column's height the top of the solid run met 16 m under the seed's ground): a sill above the seed's ground holds water back across the faces in its direction (a dam across a river), and is saved with the far water (`FARG`). A wall with a gap, a bridge or a house beside the river leave the sills at the bed.
- **Sources.** Springs (§4) pour into the far cell under them while their chunks aren't loaded; the sea is a held level
  in both grids. Nothing else adds water.
- **Near and far.** Where chunks are loaded the fine grid is the truth. Far cells it covers are **covered**: they take
  the fine water's volume and level and step no law of their own. Each tick, water crossing the edge between covered and
  uncovered cells moves between the grids: the far law's flow into the loaded area is poured into the fine grid's edge
  columns, and the fine grid's flow out of it is added to the far cells beyond. Every cubic metre is counted once.
- **Loading and unloading.** A chunk that loads takes its far cells' water: each fine column filled up to the far
  level where its ground is lower, then the fine law settles it. A chunk that unloads hands its water back to its far
  cells (volume conserved). So a flood or a dry riverbed is already there when you arrive.
- **Time.** The far grid runs in real time with the world, near or far from players, and stops while the world is
  closed (Q3). It runs on the water's own thread like the near grid, its tiles asleep wherever nothing moves.
- **Starting a world.** `ready` (the default): a fill-and-spill pass on the far grid at creation routes each spring's
  flow downhill, filling each pond to its spill, so rivers and ponds exist when play begins. `dry`: springs only; the
  far grid fills them in real time.
- **Saved.** The far tiles with water are saved with the world (a new table, both faces).
- **Not drawn** for now (Q2); `__dwell` and the bench get a far-water report (levels, flows, awake tiles) and a
  debug map layer so it can be checked.

**Budgets (to measure):** the far grid's cost a water second on the M1 Air with seed 0's rivers running (target: a few
ms), its memory, and the `ready` fill's time (target: within creation's minute).

**Tests:** a flood released upriver reaches the river's mouth with no player near it, arriving when the far law says;
a river dammed by an edit dries downstream in the far grid; volume is conserved across loads, unloads and the
near/far edge; a chunk loaded under a far flood fills to its level; all on both faces.

**Fallback (owner, 2026-12-12):** "Let's also keep the catchup on load in mind as a possibility depending on how far
water performs." If F1 shows the coarse grid too costly to run everywhere, far tiles nobody is near can stop and catch
up when a player comes near (or a flow from them is needed), run fast for the time they missed; F1's measurements
decide.

**Order of work:**

1. **F1:** the far grid alone, headless, on seed 0's terrain with no carving and springs at the heads: measured
   (cost, memory, how long each river takes to reach the sea, the ponds it makes). Shown to the owner.
2. **F2:** the near/far coupling, loading and unloading, saving.
3. **F3:** the terrain without carving, lakes or the rest layer; the springs on the server; `ready` and `dry` with the
   New world option. Released as **0.79**.

## 11. F1 measured (2026-12-12)

`cargo run --release -p dwell-sim --example far_water -- 0 32 1 <out>` (seed 0, face A, natural ground with no carving,
springs at the map's river heads, the sea a sink; `FAR_FILL=1` for the pond analysis, with `FAR_READY=1` to start
from it). The coarse grid is `dwell-sim` `watergrid.rs` (the prototype of the same law) with rate springs and
`step_tiles`, which steps only tiles holding water and their neighbours (the same results as stepping every column,
a test).

- **Springs:** 114 river heads, 53 m³/s in all.
- **Dry start is months:** the natural ground puts 3,160 ponds on the springs' ways down (724 million m³ at 32 m
  cells; 3,224 and 642 million m³ at 16 m). Filling them in turn, a spring's water reaches the sea after a median
  174 days of **water time** (fastest 3.7, 75 % 374). Water time is game time (`flow.json`: a 20-minute day is 72×
  real time), so that is a median **2.4 days of play** (fastest ~1.2 hours, 75 % ~5 days). Run for 12 water hours from dry, nothing reached
  the sea; the water stood in ponds near the heads.
- **Ready (ponds pre-filled to their spill levels):** 71 km² under water; the ponds along each spring's way join into
  a river network to the coast with a few larger lakes inland
  ([map](./spring-rivers-ready-seed0.png): land grey by height, water blue). The flood that finds them takes 1.8 s at
  32 m (10 s at 16 m).
- **Cost:** with all of that wet, **23 ms a water second** on one M1 Air core at 32 m; from dry, 2–4 ms.
  **Corrected (2026-12-12):** water time runs 72× real time, so that is ~1.7 s of CPU every real second, almost two
  cores: too costly as it stands. Most of the 71 km² is still ponds; tiles that sleep when calm (as the near water's
  chunks do), bigger cells or a slower far clock are the ways down, to measure next. Stepping every column instead cost 21 ms with only 200 cells wet. Memory: 273 MB as a dense
  grid over the disc at 32 m (tiles allocated only where wet would cut most of it).
- **Not yet:** an hour after the ready fill, nothing reached the sea either: a full pond must rise a little over its
  spill level to pass a flow on, and over a big pond that rise is a lot of water. The ready fill must set each pond
  and reach at the level its flow needs (G1's fill already planned this), not only to its spill.
- **Dry start kept** (owner, after these numbers): "I want to ensure it works correctly from dry so I think we keep it
  anyway, even if we do a super fast simulation of it on first load." So the ready fill is defined as what the dry run
  settles to: tests run small fixtures from dry to steady and compare with the one-pass fill. A literal fast run of
  seed 0 from dry is ~6 months of water time (~100 hours of CPU at today's 23 ms a water second), so first load uses the
  one-pass fill unless the grid gets far faster.
- **Water on real time (owner, 2026-12-12):** "Let's try real time and we may want to increase it, once we have a
  build." Built: water time is real time × the world's water speed (default 1). The far grid's 22–27 ms a water second
  is then ~2 % of a core.
- **Sleep would save most of it:** six water hours after the ready fill (grids aligned), 863 of 1,149 wet tiles (75 %)
  moved under 5 mm in the last hour. Far tiles get the near water's sleep (F2b). In those six hours only 1,531 m³
  reached the sea: the ready fill's flow head (above) is needed.

## 12. F2 built (2026-12-12; off until F3: `flow.json` `farOn` 0)

- **F2a, the sparse far grid** (`dwell-sim` `farwater.rs`): 32 m cells in 32 × 32 tiles made only where water has
  been, ground sampled when a tile is made; the same law as `watergrid.rs` (`face_flow`, shared). It steps as the
  dense grid does (a test, within 0.1 mm). Seed 0's ready state: 27 ms a water second, 53 MB (dense: 273 MB).
- **F2b, in the water:** `Water::for_world` builds `FarWater` (a grid a face over `ground_without_water`, springs at
  each face's river heads, `head_springs`: a test checks each river system's springs carry its mouth's flow) when
  `farOn` is 1; `Water::step` runs it each water tick.
- **F2c, the coupling:** a far cell is **covered** while any terrain chunk of its column is loaded; its law stops.
  Each water tick every covered/uncovered edge carries the law's flow between the far cell and the near water's mean
  level along that side: in, poured into the near edge columns (made where the world has a floor); out, taken from
  them, the far cell getting exactly what was taken. A newly covered cell's water, less what the near water read
  from its reloaded blocks, is poured to the far level (what can't be poured yet is owed); an uncovered cell takes
  the near water there. Edges on the sea exchange nothing (the near water's held sea meets it). Tests on both faces:
  flow in, flow out, unloading, reloading after a flood came meanwhile; each conserves the water.
- **F2d, saving:** the far water's wet tiles follow the chunks in the water record; older records end before them.
- **Sleep** (the near water's rule and settings): a tile whose cells all moved under `sleepBandM` over `calmS`
  sleeps; its inner flows freeze, the faces toward awake tiles are still computed, and everything crossing its four
  edges (and its springs) goes on its account, spread over its water when the account would move a cell
  `wakeBandM` or an exchange touches it. Tiles the sea or loaded world reach never sleep. Test: a steady river
  through a 6 km valley sleeps (6 of 7 wet tiles), still carries its spring's flow to the sea, and conserves its
  water. Seed 0's ready state: **12.7 ms a water second** (from 22–27), 593 of 1,144 wet tiles asleep after three
  water hours.
- **Dams (0.79.6):** an edit measures its far cell's sills (§11 "Its ground"), so a dam built and left holds the far
  water back. **Open:** digging doesn't lower a far cell's ground yet (a sill under the seed's ground is dropped); a
  column whose water spans several chunks heightwise counts only the chunks loaded when it is covered.

## 13. F3 so far (2026-12-12)

- **F3a, no carving** (`terrain.json` `rivers.carve`, `lakes.carve` 0): the world map keeps its rivers and lakes (the
  springs' heads and flows) but builds no channels or shores, so nothing carves, fills or shapes ground for water.
  Goldens rewritten (VERSION 33); the spawn pins moved (no river to stand near); 24 tests of the carving are ignored
  with that reason (RISKS.md).
- **F3b, springs in the live water:** a spring whose far cell is covered is poured by the near water into the columns
  round it, made on the ground there; elsewhere the far grid pours it.
- **F3c, the ready fill** (`FarGrid::ready_fill`, run once by `FarWater::start` at a new world's first water step;
  a restored world skips it): a priority flood from the sea; each spring's flow routed down; every pond on a way
  filled to its spill plus the head critical flow needs over it, the other cells of a way at Manning's normal depth.
  Test: a valley with a 6 m hollow carries over 40 % of its spring to the sea in the first half-hour (from dry, none
  in an hour) and over 90 % within five hours (the reaches' side cells fill meanwhile), water conserved. Found on
  the way: the first step after water is put in must be limited by its depth (`FarGrid::deepest`), or the deep ponds
  slosh by metres. **Seed 0:** both faces' fill 4.7 s natively, 1.45 billion m³, 2,136 tiles (87 MB); the first water
  minute 54.6 ms a water second (before tiles sleep). In the browser the ground is sampled on one thread.
- **F3d, the option:** New world → More options → Rivers (Ready, Dry start) rides as `&rivers=dry`, kept on the world's
  entry (`WorldMeta.rivers`), to `ServerConfig::dry_start` and the water's `Init` (`FarWater.start_dry`).
- **F3e, on (0.79.0):** `flow.json` `farOn` 1; the server's integration tests pass with it on.

