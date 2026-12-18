# Clouds

## How it works

Air cools as it rises (lower pressure, expansion). Unsaturated air cools at the **dry adiabatic lapse rate**; when it
reaches its dew point, at the **lifting condensation level** (LCL, the cloud base), vapour condenses on aerosols into
droplets and releases latent heat, so saturated air cools more slowly (the **moist rate**). If the rising air stays
warmer than its surroundings it keeps rising (unstable: towering cumulus, thunderstorms); if not, it spreads in layers
(stable: stratus).

What lifts air: surface heating (convection), fronts (one air mass over another), convergence, and **terrain**
(orographic lift). Air forced over a mountain cools, clouds and rains on the windward side; on the lee side it
descends, warming at the dry rate after losing its water, so it arrives warmer and drier: the **rain shadow** (and
föhn/chinook winds). Dry air may give little cloud or rain even when lifted.

**Cloud types** (WMO International Cloud Atlas): ten genera by level and form; the Latin roots tell the character
(stratus layered, cumulus heaped, cirrus wispy, nimbus rain-bearing); genera divide into species and varieties.

- **High** (base above ~5000 m): cirrus, cirrocumulus, cirrostratus (ice crystals; haloes).
- **Middle** (base ~2000–7000 m): altocumulus, altostratus, and nimbostratus (the thick grey rain layer, usually
  spreading into the other levels).
- **Low** (base under ~2000 m): stratus (fog-like layer, drizzle), stratocumulus, cumulus (fair-weather heaps) and
  cumulonimbus (the thunderstorm cloud), the last two with low bases but tops reaching middle and high levels.
- Levels shift with latitude: high clouds ~3–8 km in polar regions, 5–13 km temperate, 6–18 km tropical.

## Numbers

- Dry adiabatic lapse rate ~9.8 °C per km (~1 °C per 100 m); moist rate ~5–6.5 °C per km depending on temperature and
  moisture (about half the dry rate in warm air).
- *(textbook)* LCL height ≈ 125 m × (temperature − dew point, °C).
- *(textbook)* Cloud water content ~0.1–1 g/m³ (more in deep convection); only a small share of a cloud's water reaches
  the ground.
- *(textbook)* Windward slopes of ranges facing moist winds can get 2–5× the rain of the plains; lee deserts a fraction.

## Connects to

Made by [weather systems](weather-systems.md) and [buoyancy](buoyancy.md); grow [snowflakes](snowflakes.md) and
[storms](storms.md). Fed by [evaporation](evaporation.md) (ocean, lakes, land); lifted by [mountains](mountains.md) and heating; drop
[rain](rain.md), [snow](snow-and-glaciers.md) and [hail](hail.md); shade the ground (less evaporation).

## In Dwell now

- `dwell_look::weather_field` and docs/CLOUDS.md §11: a weather field with humidity drifting on the wind and an upslope
  gain (orographic), storms over the climate map, volumetric clouds drawn from it; rain where humidity passes
  `rainFrom`, its rate scaled by the cloud's depth.
- No rain shadow drying (humidity isn't removed by raining), no feed from evaporation.

## Game notes

The cheap, convincing pieces: humidity carried by wind, more lift (and rain) upslope, humidity spent by raining so the
lee side dries, and cloud depth driving intensity (and hail). The water that rains need not be the water that
evaporated: closing that loop is the expensive step.

## Sources

- [Penn State EARTH 111: the orographic effect](https://courses.ems.psu.edu/earth111/book/export/html/751)
- [Wikipedia: lifted condensation level](https://EN.wikipedia.com/wiki/Lifted_condensation_level)
- [Wikipedia: orographic lift](https://en.wikipedia.com/wiki/Orographic_lift)
- [CIMSS: stability and cloud development](https://cimss.ssec.wisc.edu/wxwise/class/stable.html)
- [WMO International Cloud Atlas: cloud levels](https://cloudatlas.wmo.int/en/some-useful-concepts-levels.html)
- [WMO: classifying clouds](https://wmo.int/world-meteorological-day-2017/classifying-clouds)
- [NOAA JetStream: the ten basic clouds](https://www.noaa.gov/jetstream/clouds/ten-basic-clouds)
- [NWS cloud chart (PDF)](https://www.weather.gov/media/owlie/cloud_chart.pdf)
- [Encyclopédie de l'environnement: cloud classification](https://encyclopedie-environnement.org/?p=12536)
- [UBC ATSC 113: orographic uplift and lee shadowing](https://www.eoas.ubc.ca/courses/atsc113/snow/met_concepts/06-met_concepts/06e-orographic-uplift-lee-shadowing/)
