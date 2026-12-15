# Ground water: rain soaking in, running off, and thin water drawn

> Status: designed with the owner (2026-12-15); the thin film (0.79.21) and soaking and run-off (0.79.22) built;
> raindrop splashes and ripples (0.79.23); snow next. Snow is its own simulation (§7), designed after this.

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

- **The thin film (built, 0.79.21; fixed 0.79.24):** an eighth-deep water cell is drawn 1 cm up its cell (`mesher.rs`
  `FILM_FILL`) and its top marked a film (`dwell_look::waterflow::SHORE_FILM`, packed with the shore bits, by the cell
  tops and the smooth surface alike); a film takes no shore foam, the ground under it darker (half) and a little
  glossier, its flow streaks beginning at 0.05 m/s and faint; every other water draws as before, its shore foam
  included (0.79.21–23 chose by the depth under the pixel, which is shallow at every shore too, and lost the foam:
  BUGS.md #262). Over a ramp (a dry, upright shaped block with an open top) water up to two eighths deep lies on the
  ramp's upward faces (`film_on_slope`), not flat at its top, its corners where the smooth surface round it draws
  them (at the ramp's top from its own level, at its foot from the water below); and a ramp floods only from water whose floor is below half a step into its
  cell (the low side's), not from a film running over it or the terrace above (`water.rs` `flood_near`).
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

Splashes: `dwell_look::weather::splashes` (`weather.json` `splashesPerMmH`, `maxSplashes`, `splashRadiusM`,
`splashLifeS`, `splashSizeM`) gives the spots round the eye; the game finds each spot's surface once a slot (ground or
water); the renderer draws a small ring lying on it, spreading and fading (`flames.rs` `splash_quads`, the rain's kind,
look 2). Ripples: the water shader's `rain_ripples` adds a ring per cell (`rippleCellM`, `rippleLifeS`) to the surface's
slope, at the rain's strength (full at `rippleFullMmH`; the frame's `rain`). None in snow or on a CPU adapter. Dev:
`__dwell.setRain(mmH)`, the bench's `rain {mmH}`.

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
