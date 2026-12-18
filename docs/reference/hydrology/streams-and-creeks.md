# Streams and creeks

## How it works

A **stream** is any body of flowing water in a channel; in hydrology a river is a large stream. **Creek**, brook,
rill, run, burn, beck are regional and size words for small streams (in US usage a creek is usually smaller than a
river; in Britain and Australia "creek" can also mean a tidal inlet), not scientific classes.

Streams are classed by how long they flow:

- **Perennial:** flow all year; fed by groundwater as well as run-off (the water table stays above the bed).
- **Intermittent:** flow part of the year; seasonally dry when the water table falls below the bed in dry periods.
- **Ephemeral:** flow only in direct response to rain or snowmelt; above the water table all the time.

**Headwater streams** (order 1–2 in the Strahler scheme, [watersheds](watersheds.md)) are the smallest, at the top of
the network; they make up most of a network's length, and many are intermittent or ephemeral, especially in arid
regions. They gather run-off and springs, stay cold and shaded, and feed everything below. Small streams are steep and
step-pool or riffle-pool in form; they respond to rain fastest and dry first.

## Numbers

- *(textbook)* First- and second-order streams are roughly 70–80 % of a network's total length.
- *(textbook)* A small creek carries ~0.01–1 m³/s; widths of a metre to a few metres.
- Map lines for perennial vs intermittent streams on USGS topographic maps are not as accurate or consistent as
  desirable (USGS).

## Connects to

Fed by [rain](rain.md) run-off, [springs](springs.md), [groundwater](groundwater.md) and [snowmelt](snow-and-glaciers.md);
join into [rivers](rivers.md); carve small valleys by [erosion](erosion-and-deposition.md); their flow duration is set
by the water table ([groundwater](groundwater.md)).

## In Dwell now

- Streams exist only where the world map's discharge passes the river threshold, each from a spring (since 0.79).
- Rain run-off on the near grid can form small runs, but rain on sleeping chunks is owed, not put down (BUGS.md #265),
  and no groundwater feeds or dries them, so nothing is intermittent or ephemeral.

## Game notes

Intermittent and ephemeral streams are what make weather visible on the land: gullies that run in a storm and dry
after, creeks that run in spring and vanish in summer. They need rain run-off that reaches the channels and a water
table that can rise above and fall below their beds.

## Sources

- [USGS Climate Adaptation: resilient headwater streams](https://www.usgs.gov/programs/climate-adaptation-science-centers/science/identifying-resilient-headwater-streams)
- [USGS SIR 2009-5015, section 2](https://pubs.usgs.gov/sir/2009/5015/section2.html)
- [USGS Data Series 412, section 2](https://pubs.usgs.gov/ds/412/section2.html)
- [USGS: classifying ephemeral, intermittent and perennial reaches with TOPMODEL](https://www.usgs.gov/publications/classification-ephemeral-intermittent-and-perennial-stream-reaches-using-a-topmodel)
- [Penn State EARTH 111: temporary vs perennial streams](https://courses.ems.psu.edu/earth111/node/867)
- [EPA: streamflow duration assessment methods](https://www.epa.gov/streamflow-duration-assessment/learn-about-regional-sdams)
- [Wikipedia: perennial stream](https://www.wikipedia.org/wiki/Perennial_river)
