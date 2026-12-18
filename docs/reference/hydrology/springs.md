# Springs

## How it works

A spring is where groundwater reaches the surface on its own: where the land cuts down to the water table (a hillside
or valley bottom), where water moving down through permeable rock meets an impermeable layer and runs along it to the
slope's face (a contact spring, often a line of them along the same layer), along a fault, or where a confined
aquifer's pressure pushes water up (an **artesian** spring, typically at the lowest point of the area). In **karst**
water sinks into conduits and comes out at large springs (resurgences), some from flooded conduits.

A spring's flow follows the aquifer behind it: steady where the aquifer is big and slow, flashy where it is small or
karstic (a karst spring can swell within hours of rain and dwindle in drought). Springs head many rivers; seepage along
gaining reaches is the same process spread out.

## Numbers

- *(textbook)* Spring flows range from a trickle (litres a minute) to the largest karst springs at tens of m³/s.
- *(textbook)* Spring water temperature is near the area's mean annual air temperature (hot springs where it has risen
  from depth: ~3 °C warmer per 100 m depth, the geothermal gradient).

## Connects to

From [aquifers](aquifers.md) and [caves](caves-and-underground-lakes.md); recharged by [soil](soil-and-infiltration.md)
drainage from [rain](rain.md) and [snowmelt](snow-and-glaciers.md); head [rivers](rivers.md) and feed
[lakes](lakes.md); placed by geology and [mountains](mountains.md).

## In Dwell now

- Since 0.79 every river starts at a spring placed by the world map's hydrology at its head and sized by the river
  system's discharge (proposals/SPRING_RIVERS.md); the far water carries springs per face (`FarGrid::springs`, m³/s).
- Scene springs and sinks (`Water::set_sources`) for test scenes, adjustable in creative (`Springs`/`SpringAdjust`).
- A spring's rate is fixed: it doesn't follow rain, drought or wells.

## Game notes

The step from "fixed spring" to "spring fed by an aquifer" is the main payoff of a groundwater layer: wet years swell
springs, droughts dry the small ones, and digging a well or quarry can tap or kill one.

## Sources

- [USGS: springs and the water cycle](https://www.usgs.gov/water-science-school/science/springs-and-water-cycle)
- [Kentucky Geological Survey: karst aquifers](https://www.uky.edu/KGS/karst/karst_aquifer.php)
- [USGS: how artesian conditions arise](https://pubs.usgs.gov/gip/gw/how_c.html)
- [Lumen: geologic features associated with groundwater](https://courses.lumenlearning.com/colorado-wmopen-geology/chapter/outcome-hydrologic-features/)
