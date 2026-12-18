# Evaporation (and transpiration)

## How it works

Water becomes vapour wherever the air above it isn't saturated, driven by **energy** (sun, warm air; ~2.45 MJ per kg
evaporated) and carried off by **wind** and dry air (the vapour pressure deficit). Sources: open water (lakes, rivers,
puddles, the sea), wet surfaces (leaves after rain: interception), the soil's top layer, and **transpiration** (plants
pulling soil water up through roots and out of leaves). Together, **evapotranspiration** (ET) is the main way water
leaves land for the air. **Potential ET** is what the weather could evaporate from well-watered ground; actual ET is
less when the soil is dry. Snow and ice can go straight to vapour (sublimation).

Evaporation leaves salts behind: closed basins become salt lakes; the sea stays salty.

## Numbers

- FAO Penman-Monteith: reference ET from net radiation, air temperature, wind at 2 m and vapour pressure deficit (the
  standard method).
- Pans: a Class A pan reads higher than a lake loses; the customary 0.7 pan-to-lake coefficient can mislead, and the
  ratio varies with season (USGS, NOAA WB Research Paper 38).
- *(textbook)* Reference ET: ~1–2 mm/day in cool cloudy weather, 4–6 mm/day in a temperate summer, 8–10+ mm/day in hot
  dry windy weather. Open-water evaporation from a lake: ~1–3 m a year in warm dry climates, under 0.5 m in cool humid
  ones.
- *(textbook)* Interception: a forest canopy holds ~1–3 mm of each rain, which evaporates.

## Connects to

From [lakes](lakes.md), [rivers](rivers.md), the [ocean](ocean.md), [soil](soil-and-infiltration.md),
[snow](snow-and-glaciers.md) (sublimation) and plants; into [clouds](clouds.md). Shrinks closed basins
([watersheds](watersheds.md)).

## In Dwell now

- Far weather: the soil dries `evaporationMmPerDay` (5) per game day above 0 °C (a default day is 20 real minutes, so
  15 mm per real hour).
- Near water: the same drying on awake columns only (BUGS.md #265; fix asked for).
- No evaporation from open water; no transpiration; the air's humidity isn't fed by evaporation.

## Game notes

One rate per surface type by temperature is enough at game scale; evaporating standing water slowly matters so thin
films and puddles don't last forever. Tie the rate to the game day only if the water also runs on the game day,
otherwise the units drift (a 20-minute day makes 5 mm/day 15 mm/h).

## Sources

- [FAO 56: the Penman-Monteith equation](https://www.fao.org/3/X0490E/x0490e08.htm)
- [USGS Professional Paper 686-A: pan and lake evaporation](https://pubs.usgs.gov/pp/0686a/report.pdf)
- [NOAA Weather Bureau Research Paper 38](https://library.oarcloud.noaa.gov/noaa_documents.lib/NOAA_historic_documents/WB/Research_papers/WB_Research_Paper_38.pdf)
- [UK Environment Agency: open water evaporation methods](https://assets.publishing.service.gov.uk/media/5a7b90d4e5274a7202e17ff6/sw6-043-tr-e-e.pdf)
