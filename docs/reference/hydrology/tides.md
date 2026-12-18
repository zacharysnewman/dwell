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

**Tidal currents:** the rising tide drives a **flood current** inland, the falling tide an **ebb current** seaward,
each about 6.2 hours in a semidiurnal tide (river flow and other non-tidal flows change those durations a lot); the
brief pause as the current reverses is **slack water**, usually near high and low water but not everywhere. In narrow
straits and inlets tidal currents can be fast and dangerous (races, whirlpools).

**Tidal bores:** in some funnel-shaped estuaries at spring tides, the incoming tide runs up the river as a single wave
with a steep front (the Severn, the Qiantang, the Amazon's pororoca).

**Amphidromic points:** in each ocean basin the tide rotates round points of zero tidal range; lines of equal tide
time (cotidal lines) radiate from them, and high water sweeps round once every ~12 hours for a semidiurnal tide; the
range grows with distance from the point, largest along continental coasts.

**Prediction:** a tide at a place is a sum of cosine waves, the **harmonic constituents** (the main lunar M2, solar S2,
diurnal K1 and O1, …); NOAA uses 37 that normally matter most, and needs a year of observations to find them all.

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
- [NOAA: what are harmonic constituents?](https://tidesandcurrents.noaa.gov/about_harmonic_constituents.html)
- [NOAA tide and current glossary (PDF)](https://www.tidesandcurrents.noaa.gov/publications/glossary2.pdf)
- [Australian Hydrographic Office: tidal glossary](https://hydro.gov.au/prodserv/data/tides/tidal-glossary.htm)
- [Canadian Hydrographic Service: tides and currents definitions](https://tides.gc.ca/en/definitions-content-tides-and-currents)
- [NOAA: tides and currents lecture material (PDF)](https://repository.library.noaa.gov/view/noaa/50576/noaa_50576_DS1.pdf)
- [NOAA NESDIS: what causes tides](https://www.nesdis.noaa.gov/about/k-12-education/oceans-coasts/what-causes-tides)
