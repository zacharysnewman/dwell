# Snowflakes (snow crystals)

## How it works

A snow crystal starts as a tiny ice particle (frozen on a dust or pollen nucleus) in a cloud colder than freezing and
grows directly from water vapour. Ice's molecular lattice is hexagonal, so crystals are six-sided. While small they are
simple hexagonal prisms; as they grow, the corners stick out into moister air and grow faster, sprouting branches.

The **Nakaya diagram** (Ukichiro Nakaya, from the 1930s; he catalogued the major types by the 1950s) maps shape to
**temperature** and **humidity** (supersaturation):

- about −2 °C: thin plates and stars;
- about −5 °C: columns and slender needles (long needles at high humidity);
- about −15 °C: large thin plates and, at high humidity, fern-like **stellar dendrites** (the classic snowflake);
- colder: plates and columns again (the switching between plates and columns as it gets colder is still only partly
  explained; Libbrecht's lab work points at which facets grow smooth).
- Low humidity gives simpler shapes; high humidity more branched ones.

A crystal falls through changing temperature and humidity, so its arms record its path: all six arms grew in the same
conditions at the same moments, so they match, while no two crystals took the same path. A **snowflake** in everyday
speech is often several crystals stuck together (aggregates form near 0 °C, when crystals are sticky). Crystals that
collide with supercooled droplets get rimed; heavily rimed ones become **graupel** (soft hail, [hail](hail.md)).

## Numbers

- Shapes by temperature as above; Libbrecht's matrix of 206 growth observations by temperature and supersaturation
  tests computer growth models.
- *(textbook)* Crystals ~0.1–5 mm; aggregates up to several cm; fall speed ~0.5–1.5 m/s.

## Connects to

Grow in [clouds](clouds.md) and fall as [snow](snow-and-glaciers.md) (their shapes set fresh snow's density: dendrites
pack loosely, needles and graupel densely); rime into [hail](hail.md) and graupel; made by
[weather systems](weather-systems.md) and [storms](storms.md).

## In Dwell now

Snow falls as flakes drawn by the weather (`shared/weather/weather.json`: `flakeSizeM` 0.035, `snowSpeedMs` 1.1,
swaying `snowDriftM`), from fallers of their own, not the rain's drop schedule. One look; no crystal types.

## Game notes

Crystal type by temperature could tint fresh snow's density (powder vs heavy wet snow) and the flake look (sparkly
plates, fluffy dendrites, wet clumps near 0 °C) at no simulation cost.

## Sources

- [Libbrecht: a taxonomy of snow crystal growth, quantifying the Nakaya diagram (arXiv)](https://arxiv.org/pdf/2306.13087)
- [Libbrecht: snow crystal growth (arXiv 1910.06389)](https://arxiv.org/pdf/1910.06389)
- [Caltech, Libbrecht: snow crystal primer](https://www.its.caltech.edu/~atomic/snowcrystals/primer/primer-old.htm)
- [UBC ATSC 113: snow crystal habits](https://eoas.ubc.ca/courses/atsc113/snow/met_concepts/07-met_concepts/07kl-snow-crystal-habits/)
- [University of Utah: how snowflakes get their intricate shape](https://science.utah.edu/faculty/faculty-research/how-snowflakes-get-their-intricate-shape/)
- [PBS NewsHour: the science of snowflakes](https://www.pbs.org/newshour/science/the-science-of-snowflakes)
- [Scientific American: the science of snowflakes](https://www.scientificamerican.com/blog/cocktail-party-physics/let-it-snow-the-science-of-snowflakes/)
- [McGill OSS: snowflakes](https://mcgill.ca/oss/node/9319)
