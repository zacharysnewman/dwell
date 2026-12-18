# Lakes

## How it works

A lake is water held in a basin with no lower way out than its rim. It **fills** from rivers, springs, rain and
groundwater, and **loses** by its outlet, evaporation and seepage; its level rises until losses match gains. With an
outlet it spills at the lowest point of its rim (the level is set by the sill); without one (endorheic) its level
settles where evaporation balances inflow, and salts concentrate (salt lakes, playas).

How basins form (Hutchinson: 11 types, 76 subtypes): **glacial** (scoured basins, moraine dams: most lakes at high
latitude, perhaps ~3/4 of all lakes), **tectonic** (rifts and grabens: the largest and oldest, Baikal, Tanganyika,
the Caspian), **fluvial** (oxbows, floodplain lakes), **volcanic** (craters, lava dams), **solution** (sinkholes in
karst), **landslide** dams, impact craters, coastal lagoons, beaver and human dams (reservoirs).

Inside a deep lake: in summer warm water sits on cold (**stratification**: the epilimnion over the thermocline over the
hypolimnion); in autumn the surface cools, the layers mix (**turnover**), and in temperate lakes again in spring
*(textbook)*. Water is densest at 4 °C, so ice floats and lake bottoms stay ~4 °C. Lakes fill with sediment over time
and become marshes and meadows.

## Numbers

- *(textbook)* Residence time (volume ÷ outflow): small ponds days to months; large lakes years to centuries (Superior
  ~190 years, Baikal ~330).
- *(textbook)* Seiches: wind piles water at one end; it sloshes back with periods of minutes to hours.

## Connects to

Fed by [rivers](rivers.md), [springs](springs.md), [rain](rain.md), [aquifers](aquifers.md); lose water to
[evaporation](evaporation.md), outlets and seepage; made by [glaciers](snow-and-glaciers.md),
[mountains](mountains.md) (tectonics), [erosion](erosion-and-deposition.md) (oxbows), [karst](caves-and-underground-lakes.md);
filled in by sediment.

## In Dwell now

- Worldgen: pits fill to lakes on the world map (`lakes`: `minArea`, `minDepth`, breaches) but since 0.79 lakes are
  not carved; water fills basins at runtime instead.
- Runtime: the far and near water fill any basin to its spill level and spill over; a dam backs water up (the
  simulation handles basins naturally).
- No evaporation from open water, so a closed basin only rises.

## Game notes

The simulation already does the essential part (fill to the sill, spill). Adding open-water evaporation makes closed
basins find a level, salt lakes possible and puddles vanish.

## Sources

- [National Geographic: lake](https://education.nationalgeographic.org/resource/lake/)
- [Lake Scientist: lake origins](https://lakescientist.com/?p=8961)
- [Portland State limnology: lake origins (PDF)](https://web.pdx.edu/~sytsmam/limno/Limno09.2.Origins,48.1mb.pdf)
- [The Canadian Encyclopedia: lake](https://thecanadianencyclopedia.ca/en/article/lake)
