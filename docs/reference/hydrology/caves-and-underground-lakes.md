# Caves and underground lakes (karst)

## How it works

Rain takes up CO₂ from the air and, far more, from the soil, becoming a weak carbonic acid that dissolves **limestone**,
dolomite and gypsum. Seeping along bedding planes and fractures it widens them; where flow concentrates in a few
cracks, passages grow (with many fine cracks the dissolution spreads thinly and no cave forms). Many caves form while
full of water below the water table; when rivers cut down and the water table falls, they drain and fill with air,
leaving dry upper levels over active lower ones.

**Karst** landscapes: **sinkholes** (by dissolution of a bowl, or collapse of a shallow cave), **swallow holes** where
streams vanish underground, **underground rivers** through conduits, **resurgence springs** where they reappear, **karst
windows** (a spring at one end, a surface stream across the bottom, a swallow hole at the other), dry valleys, and
irregular water tables (conduits at different heights). Groundwater divides in karst often ignore surface divides.

**Underground lakes** are mostly in karst caves, where dissolved space holds pooled water (and in flooded mines);
elsewhere groundwater sits in pores, not open lakes. Sinkholes can hold surface lakes and ponds.

In caves: dripping water loses CO₂ and deposits calcite: stalactites, stalagmites, flowstone.

## Numbers

- *(textbook)* Karst conduit flow: hundreds of metres to kilometres a day (tracer tests), versus metres a day in sand.
- *(textbook)* Limestone dissolves on the order of 0.01–0.1 mm a year at the surface; caves take 10⁴–10⁶ years.

## Connects to

Recharged by [rain](rain.md) and sinking [rivers](rivers.md); are [aquifers](aquifers.md) of their own kind; feed
[springs](springs.md); dissolution is a kind of [erosion](erosion-and-deposition.md); sinkhole lakes are
[lakes](lakes.md); ignore surface [watersheds](watersheds.md).

## In Dwell now

- Worldgen caves exist (ARCHITECTURE.md, caves and their audio); `dwell-worldgen` geology has a karst field "unused
  yet (karst later)".
- No underground water: the water grid is one surface per column (`floor` + `depth`), so water in a cave below the
  ground is not represented.

## Game notes

Water underground needs either several floors per column in the water grid (caves under hills) or a separate
underground store (an aquifer per cell with conduits to named springs). The second is far cheaper and gives the
visible effects (streams vanishing into sinks, springs reappearing) without simulating cave flow.

## Sources

- [Wikipedia: underground lake](https://Www.wikipedia.org/wiki/Underground_lake)
- [Penn State GEOSC 10: forming caves](https://courses.ems.psu.edu/geosc10/book/export/html/2062)
- [NPS: karst landscapes](https://home.nps.gov/subjects/caves/karst-landscapes.htm)
- [Kentucky Geological Survey: karst groundwater atlas](https://www.uky.edu/KGS/water/library/gwatlas/pmkarst.html)
- [Wikipedia: karst](https://wikipedia.com/wiki/Karst)
