# A dead world that weather brings alive (proposal)

> **Status: proposal, not adopted** (owner, 2026-12-13). The answers, one question at a time, are in
> [WORK_QUEUE.md](../WORK_QUEUE.md) under "The moon rolled back", after the 0.79 problems list. The vision it serves is
> [FUTURE.md](../FUTURE.md) "Water and life: the living system". It replaces 0.79's springs
> ([SPRING_RIVERS.md](./SPRING_RIVERS.md)) as the water's source; the far water and the near/far coupling stay.

## 1. The owner's intent

"I think what I want is a "initial dead world" to start and then have it evolve from the systems in place. Springs
are a real thing but we're not using them realistically. We should be using weather systems to drive snow, snow
melt, and rain to be the source of the water."

| Asked | Answer |
| --- | --- |
| Day one | **Bare land with the sea**: rock and soil as generated, the seas full; inland dry and lifeless |
| How life first appears | **Sprouts wherever water reaches**; trees later where plants have made soil |
| What decides where and when it rains or snows | **Storms over the climate map** (the 3D clouds rolled back; the storms may drive the clouds shown) |
| The pace | **Life on the game clock, water real-time** |
| Springs | **None: rain and snow only** |
| Rain that lands | **Soaks into soil moisture** up to the soil's capacity, dries over days; only the excess runs off |
| First release | **Weather and water first**; life sprouting second; trees dying, falling and rotting third |

**Owner should see (release 1):** a new world of bare land and full seas; storms that drift across with the wind,
rain and snow falling under them near you; wet ground darkening and drying; after heavy or long rain, water running
off into streams that join into rivers, rise and shrink with the weather; snow piling up on the heights and melting
into the rivers.

## 2. Release 1: weather and water

- **Storms** (data: a new `shared/weather/weather.json`): the existing weather field (`dwell_look::weather_field`,
  CLOUDS.md §11: humidity drifting with the wind, upslope gain) and the climate (`climate.rs`: temperature by height
  and latitude, rain on windward slopes, a shadow in the lee) give a rain rate per far cell and moment: rain where
  humidity passes a threshold, heavier the more it does and the more the climate's rain map says; snow instead where
  the temperature is below freezing. One function on the server, read by the far water each step and by clients for
  what they draw.
- **Snow:** a snowpack per far cell (m of water), added by snow, melted by temperature above freezing (a degree-day
  rate), its melt treated as rain.
- **Soil moisture:** per far cell, a store up to the ground's capacity by its top material (data per block: sand,
  loam, rock), filled by rain and melt, emptied by evaporation (a rate by temperature); what exceeds it runs off as
  water into the far cell (or the near columns where loaded). Kept on the far grid's cells: dry country costs memory
  only where it has been wet.
- **No springs; no ready fill.** A new world starts with its seas full and its land dry and bare (no trees, grass or
  plants generated). Rivers exist only once rain has made them.
- **Shown:** rain and snow falling near the player under the storms (particles), the ground darker while its soil is
  wet, snow on the ground while the pack lasts; the clouds (2D) thicker where the storms are, if it reads well.
- **Saved:** soil moisture and snowpack with the far water.

**The shape (owner, 2026-12-13: "If we can make our simulation systems pure data-based systems with visual
representations we should more easily be able to run them separately and optimize them"):** weather, snowpack and
soil moisture are data on the far grid's cells stepped by their rules, with no blocks or rendering in them; rain and
snow particles, wet-ground darkening and snow cover are views that read them.

Later releases (each asked when picked): life sprouting from soil moisture and spreading; trees dying where too dry
or too wet, falling, rotting; erosion; floods carrying things; irrigation; water wheels.

## 3. Open (to ask before go)

1. ~~Rain's strength and storm frequency~~ **Answered: "Fast, within an hour of play time"**: exaggerated rain (data),
   rivers within the first in-game day or two, to see the systems work quickly.
2. ~~Where weather runs~~ **Answered: "Everywhere, always"**, as the far water does; its cost measured as it is built.

**Soil moisture and growing (owner, 2026-12-13):** "ground should soak up rain. But this should also theoretically make
the ground moist for plant growing (not inherently allow plant growing, but increase its ability to do so if it's
enough to grow plants before it dries up)." Release 2 reads it so: moisture raises a patch's chance to grow, and only
moisture that lasts long enough (enough wet time before it dries) lets a plant take hold.
3. ~~The existing trees and grass~~ Answered by "Bare land with the sea": new worlds start bare from release 1.

## 4. Release 1 built so far (2026-12-13)

- **R1a, the rules as data:** `shared/weather/weather.json` → `dwell-look` `weather.rs` (rain past `rainFrom`
  humidity, by depth, snow below `snowBelowC`, soil capacity, melt and evaporation per game day, the storms' game
  clock); CI checks the generated Rust.
- **R1b, the far grid's weather layer** (`dwell-sim` `farwater.rs` `Weather`): land tiles found once; every `stepS`,
  each land tile's rain at its centre; snow below freezing, melting by warmth; the soil holding rain to its capacity,
  drying by evaporation; the excess running off into the far water. Tests: soaking before runoff, every drop
  accounted for, snow below freezing.
- **R1c, wired in:** each face's storms from the clouds' weather field over the map's heights (keyed by the world
  seed and face as clients bake it); soil capacity by the map's height and slope (owner: "that soil capacity design may
  need revisiting later"); the climate's temperature; run-off on loaded ground poured into the near water (a test).
- **R1d, the Living world:** `shared/worldgen/worlds/living.json`, the default terrain's biome made bare (dirt, no
  decorations or placements), offered first and the New world form's default; no springs (every world starts dry;
  the Rivers choice removed). The default terrain and its tests are unchanged.
- **R1f, saved:** soil, snow and the weather's clock after the far water's tiles (a test).
- **Measured** (seed 0, both faces, one water hour from dry, `FAR_WEATHER=1 far_water`): land found in 4.2 s; runoff
  within the first 10 minutes; after an hour 43 million m³ fallen, 7 million in soil and snow, 16.5 million run off,
  155,000 cells wet; **30 ms a water second** (~3 % of a core); memory 47 MB of land tiles and 120 MB of water tiles
  (heavy for the browser: the water tiles' scratch arrays are the place to cut).
- **R1e (part):** rain and snow drawn at the eye by the same rules (0.79.2); the 2D clouds' cover over the eye follows the storms (overcast where it rains). Wet ground and snow cover drawn (`WeatherGround`, the terrain shader). The water tiles' working arrays moved to a pool for the tiles active in a step: seed 0's hour of rain 63 MB of water tiles (from ~99), the same results, 32.7 ms a water second (from 30.2). **Not yet:** distant clouds matching distant storms.

