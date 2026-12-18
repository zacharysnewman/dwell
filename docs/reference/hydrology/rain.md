# Rain

## How it works

Cloud droplets (~0.01–0.02 mm) are too small to fall. They grow into raindrops by **collision and coalescence** (warm
clouds) or by ice crystals growing at the droplets' expense and melting on the way down (the Bergeron process, cold
clouds). Rain needs air rising and cooling ([clouds](clouds.md)): **convective** (heated ground, thunderstorms: short,
intense, local), **frontal** (one air mass riding over another: wide, steady, hours) and **orographic** (air pushed
over mountains: persistent on the windward side, a rain shadow behind).

What rain does on landing depends on its **intensity** against the ground's infiltration rate
([soil](soil-and-infiltration.md)): slower than the ground takes, it all soaks in; faster, the excess ponds and runs
off (infiltration-excess or Hortonian run-off). On ground already full (saturation-excess run-off) even gentle rain
runs off.

## Numbers

- Intensity classes (AMS glossary): **light** up to 2.5 mm/h, **moderate** 2.6–7.6 mm/h, **heavy** over 7.6 mm/h;
  **violent** over 50 mm/h (Wikipedia, precipitation types). There is no single international scheme (WMO via
  PreventionWeb); e.g. Sarawak's hydrology service: light 0.5–10, moderate 11–30, heavy 31–60, very heavy over 60 mm/h
  (over 60 mm in 2–4 hours can flash-flood).
- 1 mm of rain = 1 litre per m² = 1000 m³ per km². 10 mm/h on a 1 km² basin is 2.8 m³/s.
- Drops: small drops (radius < 1 mm) are spherical; drops near 4–5 mm break apart (USGS). Mass-weighted mean drop
  diameter ~0.9 mm in light rain, ~1.1 mm in moderate (NASA).
- *(textbook)* Terminal velocity: ~2 m/s for a 0.5 mm drop, ~4 m/s at 1 mm, ~6.5 m/s at 2 mm, ~9 m/s near 5 mm (the
  largest).
- *(textbook)* Annual rainfall: deserts under 250 mm; temperate 500–1500 mm; rainforests 2000–4000+ mm. A heavy storm
  might drop 25–100 mm in a few hours.

## Connects to

From [clouds](clouds.md) (and [evaporation](evaporation.md) upstream); onto [soil](soil-and-infiltration.md),
[snow](snow-and-glaciers.md) (rain on snow speeds melt), [lakes](lakes.md), [rivers](rivers.md); in a
[watershed](watersheds.md) its timing and intensity shape floods.

## In Dwell now

- `shared/weather/weather.json`: rain where the weather field's humidity passes `rainFrom` (0.62), up to `rainMaxMmH`
  **60 mm/h** at humidity 1 and the deepest cloud, deliberately exaggerated so rivers appear within an hour of play;
  snow below `snowBelowC` (0 °C).
- Drawn: streaks, splashes and rings from one hashed drop schedule (`dwell_look::weather::drops`).
- Debug water shows each weather cell's rate as a bar and the last minute's rain on the loaded ground (WATER_DEBUG.md).

## Game notes

Real rates are small next to a block (60 mm/h takes an hour to cover the ground 6 cm deep), so games exaggerate rate
or shrink time. Keep the data in mm/h so the exaggeration is one visible number, and drive splitting into soak and
run-off from intensity against permeability (the realistic behaviour players read as "hard rain floods, drizzle
soaks").

## Sources

- [AMS Glossary: rain](https://glossary.ametsoc.org/w/index.php?curid=4721)
- [USGS: precipitation and the water cycle](https://www.usgs.gov/water-science-school/science/precipitation-and-water-cycle)
- [Wikipedia: precipitation types](https://www.Wikipedia.org/wiki/Relief_rain)
- [Sarawak iHydro: hourly rainfall classes](https://ihydro.sarawak.gov.my/iHydro/en/datatable/rainfall/hourly-rainfall.jsp)
- [PreventionWeb (WMO): heavy rain hazard](https://www.preventionweb.net/understanding-disaster-risk/terminology/hips/MH0402)
- [NASA: drop size distributions](https://ntrs.nasa.gov/api/citations/20180002207/downloads/20180002207.pdf)
