# Ground water: rain soaking in, running off, and thin water drawn

> Status: designed with the owner (2026-12-15); the thin film (0.79.21) and soaking and run-off (0.79.22) built;
> raindrop splashes and ripples (0.79.23); thin water drawn as wet ground and one drop schedule (0.79.26); snow next. Snow is its own simulation (§7), designed after this.

## 1. The owner's intent

The owner (2026-12-15): "water looks like it drains from a water flow into dirt like a bucket until it's filled up and
can pour out, I would expect the various ground materials to both have stats for a permeability (how quickly water
absorbs into the ground) and a capacity (how much water it can hold), excess water greater than permeability would
just spill forward. … Real rain at a certain rate, soaks in, and at a certain rate or ground capacity begins to flow
over, not flood. It would be like a flat layer of water flowing downhill. … Just flat flowing clear water."

Answers (one at a time, WORK_QUEUE): soaked water **dries over time** (stays in its column, leaves by evaporation);
thin running water is a **clear film on the ground**; snow is **its own simulation**, feeding the water **only by melting**.

Found (why hillsides flood today): the near water soaks nothing in (the only soil is the far weather's, one store per
32 m cell, sized by the map's height and slope); a loaded cell's run-off is poured onto its columns under its far
ground + 2 m, and what has no room waits and is poured later to that level, so it stacks where it lands; water is
drawn in eighths of a ½ m cell, so a 1 cm film shows as a 6 cm block.

## 2. Data

- **Each ground block's soil** (block data, `shared/blocks`): `permeability` (mm of water an hour it takes in) and
  `capacity` (mm it holds), validated by the block generator; a block without them takes none (stone, built blocks).
  Prototype values: sand fast and shallow, dirt and grass medium, clay slow, gravel fast, stone none.
- **Evaporation** stays the weather's (`shared/weather/weather.json`), per game day by temperature.

## 3. Engine

- **Per loaded ground column:** its soil water (m), its material's permeability and capacity (from its top solid
  block). Pure data stepped with the water (CLAUDE.md "simulations are pure data").
- **Rain on loaded ground** falls on each column where it falls (the weather's rate at that point), not on the far
  cell: into the soil at up to its permeability while it has room; the rest is surface water on that column, which the
  Riemann law moves downhill. Surface water over a column soaks in the same way, so a sheet running onto dry sand
  shrinks.
- **Evaporation** dries the soil per game day by temperature, as the far weather's does.
- **Far and near:** a loading chunk's columns take their far cell's soil, shared by each column's capacity; an
  unloading chunk's columns' soil goes back into the far cell (both conserved); the far cell's own run-off stops being
  poured onto loaded columns (the near rain replaces it).

## 4. Views

- **Wet ground (0.79.26; owner, 2026-12-15: "apply the reflective shader to the ground itself instead", one surface,
  not a film fighting the ground):** water an eighth deep on a dry solid, or up to two eighths on a ramp, is meshed as
  air and the ground under it marked wet (`mesher.rs` `wet_ground`, the opaque mesh's `wet` stream, packed in the
  terrain vertex's `lit.w`); the terrain shader draws the wet faces darker (half) with what a water top sends back:
  the sky along the reflected view, as bright as the sky light there, by Schlick's Fresnel, the sun's and moon's
  glint, and the rain's rings (`wet_ground`). Every upward face of the ground is wet, a ramp's slope included, so it
  lies on every slope and nothing hangs past it. Deeper water draws as before, its walls standing on the wet ground
  beside it, its shore foam kept; a ramp floods only from water whose floor is below half a step into its cell (the
  low side's) and that is deeper than thin water (`THIN_STEPS`, two eighths; `water.rs` `flood_near`; 0.79.28), and a
  flooded ramp under thin water is wet ground too, its open part holding water only to the pool beside it. Thin water over
  anything else (leaves, a glass ramp) is still drawn as the 1 cm film (`FILM_FILL`, marked `SHORE_FILM`: no foam).
  Not yet: land reflected in the wet ground (the water's screen-space reflection runs in the water pass).
- **Wet ground per column** (replacing the 32 m `WeatherGround` tint near the player) from each column's soil water.

### As built (0.79.22)

`flow.json` `soils` (block, `permeabilityMmH`, `capacityMm`; prototype values for grass, dirt, snowy grass, sand, red
sand, red dirt) → `flow.gen.rs`; the water's copy of the world gives a soil block its own byte (`cells.rs` `SOIL + i`,
solid to the flow). The weather hands a loaded far cell's rain and melt to the near water (`farwater.rs`
`weather_tick`); `water.rs` `rain_on` spreads it evenly over the cell's columns, each soaking what its ground's soil
takes and has room for, the rest standing on it (a sleeping chunk owes it, so rain never wakes still water); `soak`
soaks standing water on awake columns at their permeability and dries the soil by the weather's evaporation. Not yet:
a column's soil is not saved and not handed to or from the far cell (a loaded area starts dry); a hillside in the
browser after 4 minutes of rain had soaked all of it (no surface water within 120 m).

### Raindrops (0.79.23)

One schedule of drops (owner, 2026-12-15: "Rain drop ripples don't seem to align with the rain drops hitting the
ground?"; `dwell_look::weather::drops`): the ground in cells `rippleCellM` wide (adjusted to divide the water shader's
1024 m wrap), each with at most one drop a cycle of `rippleLifeS` at a hashed point, on the share of cycles
(`drop_density`) that lands the streaks' rain (`dropsPerMmH`, `maxDrops` over the view box). `weather::rain_view` turns
them into what is drawn: each drop about to land a streak falling straight onto its spot (the game finds the spot's
surface once a drop, ground or water), each landed one a splash there within `splashRadiusM` (`splashLifeS`,
`splashSizeM`; `flames.rs` `splash_quads`); the water shader and the wet ground add each drop's ring from the same
cells and hash (`weather::drops_wgsl` `drop_rings`, on the render clock; the frame's `rain`). Snow falls by its own
fallers. None in snow or on a CPU adapter. Dev: `__dwell.setRain(mmH)`, the bench's `rain {mmH}`.

## 5. Budgets

One soil value per loaded ground column; the soak step a few operations a column on the water's thread.

## 6. Tests

Rain on sand soaks in and none runs off until full; on stone it all runs off; a hillside in steady rain carries a
thin sheet (no column over a few cm) that drains when the rain stops; soil dries over game days; water is conserved
through load and unload; the film is drawn under a step's depth.

## 7. Snow (separate, next)

Its own simulation: per ground column a snow depth in eighths of a ½ m cell, written as solid snow blocks on whatever
ground is there (stacking past a cell), dug by hand or shovel into an item and placed again; placed snow melts too.
Its only link to the water: melt, handed to the ground water as water falling on that column.

## 8. Open questions

The prototype soil numbers per block; whether frozen ground stops soaking.
