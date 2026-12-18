# Watersheds (drainage basins, catchments)

## How it works

A **watershed** is all the land that drains to one outlet: a stream, a lake, a bay or the sea. Rain and snowmelt on it
run off (or soak in and seep out) toward that outlet. The terms watershed, drainage basin and catchment are used
interchangeably in US usage (in Britain "watershed" can mean the divide itself).

- **Divide:** the ridges and high ground between two watersheds; which side a drop lands on decides which basin it
  ends in.
- **Nested:** every tributary has its own watershed inside the larger one (the Mississippi's holds the Missouri's,
  which holds the Platte's, …). Size is a matter of scale; the US numbers them in Hydrologic Unit Codes (HUC) at
  several levels, from regions to small sub-watersheds.
- **Outlet** (pour point): where all its water leaves. An **endorheic** (closed) basin has none: water leaves only by
  evaporation or seepage, so it ends in a salt lake or playa.
- **Stream order** (Horton–Strahler): headwater streams are order 1; two order-n streams joining make order n+1; a
  lower order joining a higher doesn't raise it. Horton's laws: each order has a roughly constant ratio more streams
  of the next lower order (bifurcation ratio ~3–5 *(textbook)*), and longer, larger basins as order rises.
- **Drainage density:** stream length per area; high on impermeable, steep or sparsely vegetated ground (more water
  runs off, more channels), low on permeable ground (water soaks in). Mean annual flood run-off rises with drainage
  density (USGS, Carlston).
- What happens anywhere in a watershed reaches everything downstream: a cleared hillside, a dam, a spill.

## Numbers

- *(textbook)* Basin response: small steep basins peak within minutes to hours of a storm (flash floods); large basins
  over days to weeks (the flood wave travels down).
- *(textbook)* The lag to peak and the peak's height scale with basin area, slope, shape and the ground's
  permeability; a round basin peaks sharper than a long thin one.

## Connects to

Made by [mountains](mountains.md) and [erosion](erosion-and-deposition.md); fed by [rain](rain.md) and
[snowmelt](snow-and-glaciers.md); split by [soil](soil-and-infiltration.md) into run-off and recharge; drained by
[rivers](rivers.md) through [lakes](lakes.md) to the [ocean](ocean.md). Groundwater basins
([aquifers](aquifers.md)) need not match the surface divides, karst least of all
([caves](caves-and-underground-lakes.md)).

## In Dwell now

- Generation: the world map's hydrology (`shared/worldgen/hydrology.json`; WATER_FLOWS_OVERVIEW.md) routes uniform
  rain downhill cell to cell and accumulates discharge: the drainage network as numbers. Since 0.79 it only places and
  sizes the springs at river heads; nothing is carved.
- Runtime: the far water flows over the whole disc on 32 m cells, so basins exist implicitly (water goes downhill)
  but nothing names them, sums them or shows them.

## Game notes

A watershed system in a game is usually: (1) a basin label per cell from the flow directions (each cell's water goes to
its lowest neighbour; label by outlet), (2) a hierarchy by stream order, (3) per-basin budgets (rain in, flow out,
storage) for the map and the debug view, (4) consequences that travel downstream (dams, pollution, flooding). Flow
directions on a heightfield need pits filled or breached first (a pit is a basin with no outlet until its lake
spills).

## Sources

- [NOAA Ocean Service: what is a watershed?](https://oceanservice.noaa.gov/facts/watershed.html)
- [NOAA Fisheries: what is a watershed?](https://www.fisheries.noaa.gov/new-england-mid-atlantic/habitat-conservation/what-watershed)
- [USGS: watersheds and drainage basins](https://www.usgs.gov/water-science-school/science/watersheds-and-drainage-basins)
- [National Geographic: drainage basin](https://education.nationalgeographic.org/resource/drainage-basin/)
- [Ohio University, The Physical Environment: the stream system](https://people.ohio.edu/dyer/TPE/tpe_3e/fluvial_systems/stream_system.html)
- [USGS Professional Paper 422-C (Carlston): drainage density and streamflow](https://pubs.usgs.gov/pp/0422c/report.pdf)
- [Horton–Strahler ordering and Horton's laws (arXiv)](https://arxiv.org/pdf/cond-mat/9808244v2)
