# Tides

## How it works

The Moon's gravity pulls the near side of Earth's water more than Earth's centre, and the centre more than the far
side: two **bulges**, one under the Moon and one opposite. As Earth turns under them most coasts get two highs and two
lows a lunar day (24 h 50 min): **semidiurnal** tides, highs and lows about 6 hours apart. Some places get one a day
(**diurnal**) or uneven pairs (**mixed**), depending on the coast and basin shape.

The Sun raises tides too, a bit under half as strong as the Moon's. At new and full moon they line up: **spring tides**
(nothing to do with the season: the tide "springing forth"), the largest range. About a week later, at the quarter
moons, they pull at right angles: **neap tides**, the smallest range. Ranges are larger when the Moon is nearest
(perigee) and smaller at apogee, and slightly larger near perihelion (early January).

The local range depends hugely on the coast: open ocean ~1 m; funnel-shaped bays amplify it (Bay of Fundy ~16 m)
*(textbook)*; enclosed seas (the Mediterranean, the Baltic) have very little. Tides push up rivers (tidal reaches,
bores) and drain and flood marshes and flats twice a day.

## Numbers

- Lunar day 24 h 50 min; semidiurnal highs ~12 h 25 min apart; spring-neap cycle ~14.8 days *(textbook)*.
- Sun's tidal force ~46 % of the Moon's *(textbook)*; NOAA: the Moon's pull is more than twice the Sun's.

## Connects to

Moves the [ocean](ocean.md)'s level, so the base level of [rivers](rivers.md) near the coast; drives coastal
[erosion and deposition](erosion-and-deposition.md) (estuaries, flats, deltas' shapes).

## In Dwell now

None: the sea's level is fixed. The world has a Moon with phases (MOON_WORLD.md, `dwell_look::orbits`), so spring and
neap timing could come from the real sky.

## Game notes

A tide is cheap: the sea's held level as a function of the Moon's (and Sun's) position, a sine of the lunar day scaled
by the phase (spring/neap). The water grid then floods and drains flats and river mouths by itself. Note the two faces:
each face's sea would follow its own Moon geometry (BIFACIAL_WORLD.md).

## Sources

- [NOAA JetStream: tides](https://noaa.gov/jetstream/ocean/tides)
- [NOAA Ocean Service: spring tides](https://oceanservice.noaa.gov/facts/springtide.html)
- [NOAA tides tutorial: variations](https://oceanservice.noaa.gov/education/tutorial_tides/tides06_variations.html)
- [NOAA NESDIS: what causes tides](https://www.nesdis.noaa.gov/about/k-12-education/oceans-coasts/what-causes-tides)
