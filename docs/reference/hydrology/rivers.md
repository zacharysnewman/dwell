# Rivers

## How it works

A river is a watershed's run-off and groundwater gathered into a channel. Its **discharge** Q (m³/s) = cross-section
area × mean velocity. Flow speed comes from slope against friction (Manning: v = R^(2/3) S^(1/2) / n, R the hydraulic
radius, S the slope, n the roughness). Discharge grows downstream as tributaries join; width, depth and speed all grow
with it (hydraulic geometry: power laws of Q).

- **Base flow vs quick flow:** between storms a river is fed by groundwater seeping in (base flow); after rain, run-off
  adds a flood wave (the hydrograph rises to a peak and recedes).
- **Gaining and losing streams** *(textbook)*: where the water table is above the river, groundwater flows in
  (gaining, humid regions); where it's below, the river leaks into the ground (losing, arid regions: rivers that shrink
  downstream or vanish).
- **Bankfull and floods:** at bankfull the channel is full; more spills onto the floodplain. Bankfull returns every
  ~1–2 years in many rivers *(textbook)*; the 100-year flood is the one with a 1 % chance a year.
- **Shape:** steep mountain streams are straight, rocky, with riffles, pools, rapids and waterfalls; lowland rivers
  meander across floodplains; braided rivers carry more sediment than they can move ([erosion](erosion-and-deposition.md)).
- **Mouth:** into a lake or the sea, the river slows and drops its sediment: deltas and estuaries.

## Numbers

- *(textbook)* Manning's n: smooth concrete 0.012–0.015; clean natural channel 0.03; weedy, stony 0.04–0.05; floodplain
  with brush 0.05–0.1+.
- *(textbook)* Velocities: lowland rivers ~0.5–1.5 m/s; mountain streams 1–3 m/s; floods 3–5+ m/s.
- *(textbook)* Discharge: a brook 0.01–1 m³/s; a sizeable river 100–1000 m³/s; the Amazon ~200,000 m³/s.
- Stream order (Strahler) and Horton's laws describe how networks branch; discharge, width, depth and speed follow
  power laws through self-similar networks (NPG 2014).

## Connects to

Steps in the bed make [waterfalls](waterfalls.md). Fed by [watersheds](watersheds.md) (run-off, [springs](springs.md), [aquifers](aquifers.md) as base flow,
[snowmelt](snow-and-glaciers.md)); flow into [lakes](lakes.md) and the [ocean](ocean.md); shape the land by
[erosion](erosion-and-deposition.md); lose water to [evaporation](evaporation.md) and losing reaches; tapped by
[aqueducts](aqueducts.md).

## In Dwell now

- Since 0.79 rivers come from **springs** placed and sized by the world map's hydrology at each river head
  (proposals/SPRING_RIVERS.md); the water itself runs on real time in the far water (32 m cells, the whole disc) and
  the near grid (1 m columns, local-inertial shallow water with Manning friction, `flow.json` `manning` 0.03), coupled
  at the loaded world's edges. Currents push bodies and swimmers.
- No channel carving at runtime; no groundwater base flow; rivers don't gain or lose to the ground.

## Game notes

Rivers fed by springs are steady; adding rain run-off on top gives flood waves; adding a groundwater store that feeds
base flow keeps rivers running in dry spells instead of dying the moment it stops raining.

## Sources

- [NPG 2014: Horton's laws for hydraulic geometry](https://npg.copernicus.org/articles/21/1007/2014/npg-21-1007-2014.pdf)
- [Bankfull discharge and drainage density (PMC)](https://pmc.ncbi.nlm.nih.gov/articles/PMC7083824)
- [Minnesota State: stream features and deposits](https://minnstate.pressbooks.pub/environmentalgeology/chapter/stream-features/)
