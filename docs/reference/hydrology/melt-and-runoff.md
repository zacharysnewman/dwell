# Melt and run-off

## How it works

Snow and ice hold winter's water and release it when they melt. In many places **rivers peak in spring from
snowmelt** (the *freshet* or *spring pulse*), not from rain. Mountains store winter's precipitation and pay it out
through summer.

**A snowpack has to "ripen" before any water leaves it.** First the whole pack must warm to 0 °C (its **cold
content** gone), and its pores must fill with the liquid it can hold (~3–5 % of its mass). Until then, meltwater
percolates down and refreezes, and refreezing releases heat that warms the pack. A ripe pack drains from its base
([snow and glaciers](snow-and-glaciers.md)).

**Where the melt goes:** it soaks into the soil when the ground can take it. When the ground is frozen or saturated it
runs off over the surface, so a fast melt over frozen ground floods ([ice](ice.md), [soil and
infiltration](soil-and-infiltration.md)). Melt follows the sun each day, so snow-fed streams rise every afternoon and
fall every night.

**Rain on snow:** a cold, dry pack mostly passes rain through or soaks it up (it can delay run-off). A warm, ripe pack
adds its own melt to the rain. Rain or a warm pack can also open fast flow paths through the snow. Studies of big
rain-on-snow floods (Oroville 2017) find rain supplies most of the water and melt adds less. A cold storm first can
raise the risk later by spreading snow over more ground.

**Spring break-up:** the same snowmelt peak lifts river ice and jams it, so the worst ice-jam floods come at break-up
([ice](ice.md)).

**How big and when:** a basin's peak snowmelt discharge tracks how much water the snow held (its starting SWE). The
date of the spring peak varies; in parts of the US Upper Midwest it averages mid-April, and it doesn't always follow
the melt date closely. Peaks have moved earlier as winters warm. Heavy rain sets how high peaks go. The timing
matters to reservoirs, which store the spring peak for later in the year ([reservoirs](reservoirs.md)).

## Numbers

- Degree-day melt: 2–6 mm of water per °C per day is typical (0.5–20 overall) ([snow and
  glaciers](snow-and-glaciers.md)).
- *(textbook)* Melting takes ~334 kJ/kg, so 1 mm of melt over 1 m² (1 kg) needs 334 kJ: about 3.9 W/m² sustained for a
  day.
- *(textbook)* A ripe pack holds ~3–5 % liquid before draining; the cold content is the heat needed to bring the pack
  to 0 °C (2.1 kJ/(kg·°C) for ice).
- The spring peak averaged around day 107 (17 April) at the USGS Upper Midwest stations; EPA's streamflow indicator uses
  56 gauges where ≥ 30 % of precipitation falls as snow.

## Connects to

From [snow and glaciers](snow-and-glaciers.md) and [ice](ice.md); into [soil](soil-and-infiltration.md),
[groundwater](groundwater.md), [streams](streams-and-creeks.md) and [rivers](rivers.md); stored by
[reservoirs](reservoirs.md); [rain](rain.md) on snow; a basin's spring budget in [watersheds](watersheds.md).

## In Dwell now

- Far weather: snowpack per 32 m cell melts `meltMmPerDegreeDay` (6) per game day per °C over 0, straight into soil
  and run-off (or the near water on loaded cells). There is no cold content and no ripening, and the ground is never
  frozen.
- Near ground water (GROUND_WATER.md): rain soaks in by permeability and capacity; snow as its own simulation is
  designed, not built.

## Game notes

The melt law is cheap (one rate per degree above freezing). Cold content is one more number per column: heat must pay
it off before melt drains, which gives the lag where snow sits through a warm day. The daily melt pulse and a spring
peak come free from a day and season clock. Frozen ground turning melt into run-off is what floods valleys in spring,
which is a watershed's "floods and droughts" with no extra rules.

## Sources

- [USGS Water Science School: Snowmelt runoff and the water cycle](https://www.usgs.gov/water-science-school/science/snowmelt-runoff-and-water-cycle)
- [USGS Water Science School: How changing snowmelt affects water in the western US](https://www.usgs.gov/water-science-school/how-changing-snowmelt-affects-water-western-us)
- [USGS Upper Midwest: Stream discharge and snow data (spring peak timing)](https://www.usgs.gov/centers/upper-midwest-water-science-center/news/2023-quarter-4-usgs-stream-discharge-and-national)
- [USGS: Snowmelt discharge characteristics, Sierra Nevada](https://www.usgs.gov/publications/snowmelt-discharge-characteristics-sierra-nevada-california)
- [USGS: Trends in snowmelt-related streamflow timing](https://www.usgs.gov/publications/trends-snowmelt-related-streamflow-timing-conterminous-united-states)
- [EPA: Climate change indicators, streamflow](https://www.epa.gov/climate-indicators/climate-change-indicators-streamflow)
- [Brandt et al. 2022, Frontiers: Rain-on-snow review](https://www.frontiersin.org/articles/10.3389/feart.2022.791760/full)
- [PNAS Nexus 2022: Rain and snowmelt in the Oroville flood (PMC)](https://pmc.ncbi.nlm.nih.gov/articles/PMC9832955)
- [Brown and Harper, HESS 2026: Cold content and rain-on-snow buffering](https://hess.copernicus.org/articles/30/5735/2026/)
- [EPFL: Snowpack runoff during rain-on-snow events](https://infoscience.epfl.ch/record/254874?ln=en)
- [Colorado thesis: Frost under snow and infiltration, Niwot Ridge](https://scholar.colorado.edu/downloads/7h149q986)
- [Review: Seasonally frozen ground and snowmelt infiltration](https://core.ac.uk/download/479166751.pdf)
