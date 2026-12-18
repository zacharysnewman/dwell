# The water cycle

## How it works

Water moves between **stores** (ocean, air, snow and ice, soil, groundwater, lakes and rivers, living things) along
**paths** (evaporation, transpiration, condensation, precipitation, infiltration, run-off, percolation, groundwater
flow, discharge to rivers and the sea). Nothing is made or lost: water moves between stores but the total stays the
same, so any model of it is a **budget**: for any store, change = what comes in − what goes out.

For a piece of land over a period: **precipitation = evapotranspiration + run-off + recharge (to groundwater) + change
in storage** (soil, snow, lakes). Which share goes where depends on the ground (how fast it soaks water in, how much it
holds), the slope, the plants, the temperature and how hard it rains.

## Numbers

- Global flows (thousand km³ a year; Penn State course, after Arthur and Saffer): evaporation from the ocean 436.5,
  precipitation (all) 391, evapotranspiration from land 65.5, groundwater run-out 45.5. Most rain falls back on the sea.
- *(textbook)* Of rain on land, very roughly 60 % returns to the air by evapotranspiration, the rest runs off or
  recharges groundwater; in a temperate humid climate perhaps 1/3 each to evapotranspiration, quick run-off and
  recharge, varying hugely with ground and climate.
- USGS (contiguous US, 2000–2013): recharge estimated as what precipitation leaves after quick-flow run-off and
  evapotranspiration; in 15 % of the country groundwater is pumped faster than it is recharged.
- *(textbook)* Residence times: atmosphere ~9 days; rivers weeks; soil water weeks to a year; lakes years to centuries;
  shallow groundwater decades to centuries, deep groundwater up to millennia; ocean ~3000 years; ice caps 10⁴–10⁵ years.

## Connects to

Every other page: [evaporation](evaporation.md) and [clouds](clouds.md) lift water; [rain](rain.md), [hail](hail.md)
and [snow](snow-and-glaciers.md) bring it down; [soil](soil-and-infiltration.md) splits it between run-off and
[aquifers](aquifers.md); [watersheds](watersheds.md) route the run-off through [rivers](rivers.md) and
[lakes](lakes.md) to the [ocean](ocean.md).

## In Dwell now

- The far water and weather (`farwater.rs`, `shared/weather/weather.json`): storms over the climate map rain or snow on
  32 m cells; soil per cell holds `soilLoamM` (0.12 m) before run-off; snow melts by degree-days; soil dries by
  `evaporationMmPerDay`; run-off goes into the far water, which flows to the sea.
- The near water (`water.rs`): 1 m columns, rain on each with soil by block (GROUND_WATER.md).
- Missing: evaporation from open water, groundwater, transpiration by plants, rain from evaporation (the air's
  humidity is a field, not fed by the water).

## Game notes

A game rarely closes the loop (the sea feeding clouds): the usual shortcut is weather as a source and the sea as a
sink. Keeping the budget honest (every store conserved, every path a rate) is what lets the debug view and tests prove
where water went.

## Sources

- [USGS: the water cycle](https://www.usgs.gov/watercycle)
- [USGS: hydrologic cycle (New York Water Science Center)](https://www.usgs.gov/centers/ny-water/science/hydrologic-cycle)
- [Penn State EARTH 111: hydrologic cycle](https://courses.ems.psu.edu/earth111/node/749)
- [USGS: annual estimates of recharge, quick-flow run-off and ET, contiguous US](https://www.usgs.gov/publications/annual-estimates-recharge-quick-flow-runoff-and-et-contiguous-us-using-empirical)
