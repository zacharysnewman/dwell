# Water: from rain to running rivers (overview)

Owner, 2026-12-03: "document river/water architecture / flows with rain, headwaters, how it works from
generation to ongoing flows". A map of how water is made and kept moving, with the files that hold each
part. Details: [WATER_SURFACE_GRID.md](WATER_SURFACE_GRID.md) (ADR 0060), [WATER_RENDERING.md](WATER_RENDERING.md),
ARCHITECTURE.md §6.7.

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

## 2. Runtime: the water grid (server)

Code: `crates/dwell-sim/src/water.rs` (+ `water/host.rs`, its own thread); data: `shared/fluids/flow.json`.

- **Columns.** Water is a surface grid: per 1 m column a floor and a depth, in 16 × 16 water chunks, face-local.
- **The law.** Local-inertial shallow water: flow across each shared face from the level difference, Manning
  friction, θ-weighted (0.95), never more than a column holds. Stepped every `tickEvery` (6) server ticks
  (10 Hz) with CFL substeps, on the water's own thread.
- **The clock.** Water runs on game time × the world's water speed; time not run is owed and run as fast as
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
