# Water: from rain to running rivers (overview)

Owner, 2026-12-03: "document river/water architecture / flows with rain, headwaters, how it works from
generation to ongoing flows". A map of how water is made and kept moving, with the files that hold each
part. Details: [WATER_SURFACE_GRID.md](WATER_SURFACE_GRID.md) (ADR 0060), [WATER_RENDERING.md](WATER_RENDERING.md),
ARCHITECTURE.md §6.7.

> **Since 0.79 (owner, 2026-12-12; [proposals/SPRING_RIVERS.md](proposals/SPRING_RIVERS.md)):** rivers come from
> springs. The map's hydrology below still runs, but only to place a spring at each river head and size it (the
> river system's mouth discharge shared among its heads); its rain puts no water anywhere. No channel, valley,
> levee or lake is carved (`terrain.json` `rivers.carve`, `lakes.carve` 0), so §§ on carving, banks and the rest
> layer's per-column supply describe the switched-off system. Water runs on real time. The far water
> (`dwell-sim` `farwater.rs`) carries every face's water over the whole disc on 32 m cells, coupled to the near
> grid at the loaded world's edges; a new world's rivers are filled at its start (or it starts dry: New world →
> Rivers). ARCHITECTURE.md §6.7 has the parts.

## 1. Generation: the world map's hydrology

Data: `shared/worldgen/hydrology.json`, per world map.

1. **Rain.** `rain` (`uniform`, `amount` 1.0) falls evenly over the map's land.
2. **Runoff.** Each cell's rain runs downhill to its lowest neighbour; flow accumulates down the slopes
   (the map's *discharge* at every cell). Erosion shapes the terrain first (`erosion`: uplift, talus).
3. **Lakes.** Pits fill (`lakes`: `minArea`, `minDepth`); small pits are breached up to `maxBreachDepth`.
4. **Rivers.** Where accumulated discharge passes `rivers.threshold` a river is drawn.
   - **Headwaters:** where a river starts, `headwaters` (`minDischarge` 0.01): a stream 1 m wide, 0.4 m deep.
   - **Downstream:** `rivers.geometry` maps discharge to width and depth (0.15 → 1.5 × 0.5 m … 50 → 40 × 4.5 m),
     so a river widens as rain along its course and tributaries join.
   - Steep drops become chute streams, sized by the liquid's weir coefficient (`shared/fluids/flow.json`).
5. **Carving.** The terrain generator cuts each channel and lake and fills it with water cells (½ m cells,
   part-filled in eighths). **Nothing marks a river's head:** it is only where the drawn river begins.

### Banks, valleys and levees (the terrain round the water)

Data: `shared/worldgen/terrain.json` `rivers` and `lakes`, and each biome's `banks`. The terrain is shaped round
the map's water so the water always has sides:

- **The channel.** Each river follows the map's polyline, smoothed (`smooth` passes) and meandered (a warp of about
  ±`meander` 5 m at `meanderWavelength` 96 m). A column takes its nearest river by the channel's edge; inside the
  channel the bed lies the map's depth below the water at the centre, at least `minDepth` (1 m).
- **The banks and valley.** Beyond the channel the ground is cut down to a valley that rises from `bank` (0.5 m) over
  the water, as steeply as the biome's `banks.riverSlope`, out to `reach` (30 m) plus `reachPerWidth` (2) × the
  river's width, where it meets the land.
- **Levees.** Where the land is lower than the river's water, the banks are raised to `bank` m over it and fall away
  `leveeFall` (0.15 m per m) to the land: a broad bank, not a ridge, so the river never stands open beside lower
  ground. None where the river is at sea level.
- **Joins.** A tributary reaches the other river's level `joinMargin` (3 m) plus its own half-width outside the
  other's channel, falling to it at most `joinSlope` (0.25 m per m): a short gorge where it hangs above.
- **Steps and chutes.** Where a river's surface steps down a row, the water falls a row from one pool to the next,
  each bed at its own depth (no lips). Where steps come closer than a row every 2.5 m the reach is a chute: a dry bed a
  row under its surface with a stream down its middle sized by the flow (the weir law).
- **Lakes.** Flat at their level inside their map cells (a shore warped ±`shoreNoise` 15 m at `shoreWavelength`
  160 m); round each the ground stands at least the biome's `banks.lake` m over the water for `levee` (40 m), falling
  `banks.lakeSlope` m per m from 2 m out, so lake water never stands open beside lower ground either.
- **Far away.** The LOD widens a river to at least `lodMinShare` of its cell (`lodWidth` × the cell, cells up to
  `lodMaxCell` 128 m), so rivers still show from afar.

These banks are why the grid can hold generated water still: every drawn river and lake sits in ground that holds it
at its level, so it is at rest until an edit (a dam, a cut, a pit) frees it.

## 2. Runtime: the water grid (server)

Code: `crates/dwell-sim/src/water.rs` (+ `water/host.rs`, its own thread); data: `shared/fluids/flow.json`.

- **Columns.** Water is a surface grid: per 1 m column a floor and a depth, in 16 × 16 water chunks, face-local.
- **The law.** Local-inertial shallow water: flow across each shared face from the level difference, Manning
  friction, θ-weighted (0.95), never more than a column holds. Stepped every `tickEvery` (6) server ticks
  (10 Hz) with CFL substeps, on the water's own thread.
- **The clock.** Water runs on real time × the world's water speed (owner, 2026-12-12: "Let's try real time"; it
  ran on the game clock, 72× real time, until 0.79); time not run is owed and run as fast as
  it can, up to `maxOwedS` (then dropped).
- **Held water.** A loaded chunk's water joins the grid *held* at the level in its cells: not stepped, it trades
  whatever free water beside it asks. Untouched worlds cost nothing.
- **Freeing.** An edit frees water within `editReach`; a free column more than `releaseM` (2.5 cm) off its rest
  frees the held columns beside it, so a change spreads ring by ring (a dam backs up, a cut drains).
- **The rest layer (today's river supply).** Each chunk also keeps its water *as generated*, stepped by the same
  law with depths fixed; a free column changes only by how far its flows differ from the rest's. With the map's
  river flow carried (`Water::with_river_flow`: the map's discharge across the channel), this acts as an
  **implicit spring in every river column**: a river keeps flowing, a dam backs up by the flow it was drawn with.
  `restCut`/`restBack` drop a column from the rest when most of its inflow comes from freed columns (a reach cut
  off below a dam dries instead of refilling).
- **Sleep.** A chunk whose levels moved less than `sleepBandM` over `calmS` sleeps; a neighbour's push past
  `wakeBandM` wakes it. Water never spreads into unloaded world.
- **Currents.** Swimmers and bodies feel the flow; an untouched river's current is its law speed × `riverCurrentScale`,
  at most `riverCurrentMaxMs` (3 m/s).
- **Springs and sinks.** Only scene data (`shared/theater/scenes/*.json`, e.g. the aqueduct playground): a point,
  radius and rate (m³/s); a sink drains everything, or at a rate when negative. Not saved with the world. In
  creative a panel over each (within `springReachM`) doubles or halves its rate for the session (`server/springs.rs`).
- **Writes.** Changed levels go back into the world's cells (fill in eighths, with `fillHysteresis`), which is
  what clients receive.

## 3. Clients

- **Near water:** chunk meshes from the cells (meshed water: smooth or blocky, `?watersmooth=`), gliding between
  the water's steps (`render/water_glide.rs`); the GPU height grid (`?heightfield=1`) is the alternative surface.
- **Far water:** LOD sections recomputed by the server after a hold (2 s, longer per level; a quarter within
  512 m of a player), named to clients by `LodFineUpdate` (`lod.fine`).
- **Falls, sounds, flecks** read the client's water cells and currents.

## 4. Known gaps and the plan

- **No real springs at river heads.** Rivers are fed column by column by the rest layer, not from their heads;
  a dammed river can stall when the freeing chain stops at held or sleeping water (WORK_QUEUE, 2026-12-03).
- **G1 (decided 2026-12-03, next):** real springs at the map's river heads replacing the per-column supply.
  Not small: the flow grows along a river (rain on its course, tributaries), so head springs alone would leave
  rivers below their drawn depth; springs must make up the river's whole flow and dams, cuts and lakes re-checked.
  The springs' panel then works on river heads.
