# Snow and glaciers

## How it works

Below about 0 °C at the ground precipitation falls as snow and **stays where it falls**: a store, not a flow. A
snowpack's water is its **snow water equivalent** (SWE): the depth of water if it melted. Fresh snow is light and
settles and densifies with time and its own weight; melt starts at the surface, the water percolates down, refreezes
in cold snow, and leaves the pack only when the pack is "ripe" (isothermal at 0 °C and holding all the liquid it can).
Then it runs off or soaks into the ground below, often frozen ground that takes little. Rain on snow adds water and
heat: rain-on-snow floods.

Spring melt is the main water source of many rivers (a snowmelt peak in late spring); mountains store winter's
precipitation and release it through summer.

**Glaciers** form where more snow falls than melts year after year: snow compacts to firn and then ice, which flows
downhill under its own weight. Above the equilibrium line it gains (accumulation), below it loses (ablation); its
meltwater feeds rivers through summer. Glaciers carve U-shaped valleys and leave moraines that dam lakes
([mountains](mountains.md), [lakes](lakes.md)).

## Numbers

- **Degree-day melt:** melt = factor × (temperature − threshold) per day; factors range 0.5–20 mm/(°C·day), typically
  2–6; for deep snowpacks (peak SWE > 300 mm) observed factors converge on 3–5; shallower, colder packs 1–12. The
  threshold is often taken between −1 and +1 °C. Good over days to seasons, worse below a day.
- *(textbook)* Snow density: fresh snow 50–200 kg/m³ (10 cm of snow ≈ 1 cm of water is the old rule of thumb);
  settled snow 200–300; wind-packed 350–400; ripe spring snow 400–500; firn 400–830; glacier ice ~900.
- *(textbook)* A ripe snowpack holds ~3–5 % of its mass as liquid before draining.
- *(textbook)* Glacier ice flows centimetres to metres a day; surges faster.

## Connects to

From [clouds](clouds.md) ([precipitation](rain.md) at low temperature, more on [mountains](mountains.md)); melts
into [soil](soil-and-infiltration.md) and [rivers](rivers.md); sublimates back to the air ([evaporation](evaporation.md));
glaciers carve valleys and dam [lakes](lakes.md); glaciers in depth (flow, mass balance, landforms, outburst floods) in [glaciers](glaciers.md); lake, river and ground
ice in [ice](ice.md); where melt goes in [melt and
run-off](melt-and-runoff.md).

## In Dwell now

- Far weather: snowpack per 32 m cell; melts `meltMmPerDegreeDay` (6) per game day per °C over 0, the melt goes to
  soil and run-off (or to the near water on loaded cells).
- Worldgen: the snow line from temperature and slope (`dwell:snow` tops, `dwell:glacier_ice` where colder still,
  ARCHITECTURE.md tectonics); no glacier flow.
- Designed (GROUND_WATER.md §7): snow as its own simulation: depth per column in eighths, written as snow blocks,
  diggable, melting into the ground water.

## Game notes

Snow as blocks makes it visible and diggable; the melt law is one rate per degree above freezing. Keeping SWE separate
from depth (density) lets fresh powder stand tall and spring snow sit low. Glaciers can be left static (blocks) with
only their meltwater simulated.

## Sources

- [He et al. 2014, HESS: degree-day factors from MODIS](https://hess.copernicus.org/articles/18/4773/2014/hess-18-4773-2014.pdf)
- [HESS 2026: melt factors converge for deep snowpacks](https://hess.copernicus.org/articles/30/2613/2026/)
- [The Cryosphere 2023: degree-day melt modelling](https://tc.copernicus.org/articles/17/211/2023/)
