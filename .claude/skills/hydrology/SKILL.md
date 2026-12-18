---
name: hydrology
description: Real-world reference on how water moves through a world, with numbers for tuning and what Dwell has of each today, in docs/reference/hydrology/. Use when designing, tuning or checking any water, weather or terrain system against reality, or when asked how one of these works: the water cycle and its budget; watersheds (drainage basins, divides, stream order); rain (intensity classes, drops, run-off); hail; snow and glaciers (snowpack, degree-day melt, SWE, glacier flow); soil and infiltration (permeability, field capacity, Hortonian run-off); evaporation and transpiration; clouds (lapse rates, orographic lift, rain shadows); rivers (discharge, Manning, base flow, gaining and losing streams, floods); erosion and deposition (Hjulström, meanders, oxbows, deltas); lakes (formation, spill, evaporation, stratification); aquifers and groundwater (water table, confined/artesian, Darcy, wells); springs; caves, karst and underground lakes; mountains (uplift, valleys, water towers); the ocean (salinity, currents, waves); tides (spring and neap); aqueducts and water works (grades, dams, wells, qanats).
---

# Hydrology reference

The pages live in `docs/reference/hydrology/` (index and a diagram of how they connect: `README.md`). Read the one
page the question needs, not all of them; each has the same parts: How it works, Numbers, Connects to, In Dwell now,
Game notes, Sources.

| Asked about | Read |
| --- | --- |
| the whole loop, where rain goes, budgets, residence times | `water-cycle.md` |
| watersheds, drainage basins, catchments, divides, stream order, basin response | `watersheds.md` |
| rain rates (mm/h), drops, intensity classes, run-off from rain | `rain.md` |
| hail | `hail.md` |
| snow, snowpack, melt rates, SWE, glaciers | `snow-and-glaciers.md` |
| soaking in, permeability, infiltration rates, field capacity, run-off kinds | `soil-and-infiltration.md` |
| evaporation, evapotranspiration, drying rates | `evaporation.md` |
| clouds, lapse rates, orographic rain, rain shadows | `clouds.md` |
| rivers, discharge, Manning, base flow, floods, gaining/losing reaches | `rivers.md` |
| erosion, sediment, meanders, oxbows, deltas, floodplains | `erosion-and-deposition.md` |
| lakes, basins, spill levels, salt lakes, stratification | `lakes.md` |
| groundwater, aquifers, water table, artesian, wells, Darcy | `aquifers.md` |
| springs | `springs.md` |
| caves, karst, sinkholes, underground rivers and lakes | `caves-and-underground-lakes.md` |
| mountains, uplift, valleys, mountains and rain | `mountains.md` |
| the sea, salinity, currents, waves, sea level | `ocean.md` |
| tides | `tides.md` |
| aqueducts, canals, dams, wells, qanats, moving water by hand | `aqueducts.md` |

Rules when using them:

- **Reference, not design.** The pages say what the real world does; what Dwell builds is the owner's call, recorded in
  its design docs (`docs/GROUND_WATER.md`, `docs/WATER_DEBUG.md`, the watershed design). Quote a page's numbers as
  real-world values and say when a game value departs from them (e.g. `weather.json`'s 60 mm/h is exaggerated on
  purpose).
- **Numbers marked *(textbook)*** come from standard knowledge, not a listed source: check before relying on them.
- **"In Dwell now"** was true on 2026-12-18; verify against the code before stating it as current.
- **Keep them current.** A change that adds a water or weather system (groundwater, tides, hail, runtime erosion)
  updates that page's "In Dwell now" in the same change; new findings with sources go into the page.
