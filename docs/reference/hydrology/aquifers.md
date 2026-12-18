# Aquifers

The layers that hold groundwater; how the water itself moves, recharges and meets streams and wells is in
[groundwater](groundwater.md).

## How it works

Below the soil, water fills the pores and cracks of sediment and rock. Above the **water table** the ground holds air
and water (the unsaturated zone); below it every pore is full (the saturated zone). An **aquifer** is ground that both
holds water and lets it move freely enough to supply a well or spring (sand, gravel, sandstone, fractured or karst
limestone); an **aquitard** holds water but passes it slowly (clay, shale).

- **Unconfined** aquifer: its top is the water table, which rises with recharge and falls with drought and pumping; it
  roughly follows the land's shape, highest under hills.
- **Confined** aquifer: sealed between aquitards and recharged where it reaches the surface, often far away and higher;
  its water is under pressure, so a well into it rises above the aquifer's top (artesian), and flows out on its own if
  the pressure head is above the ground (a flowing artesian well).
- Groundwater moves from high head to low by **Darcy's law**: flux = hydraulic conductivity × head gradient. It is slow
  (metres a day in gravel, millimetres or less in clay), from recharge areas (uplands) to discharge areas (springs,
  streams, lakes, wetlands, the sea).
- **Wells** draw the water table down in a cone round them; too many dry springs and streams nearby. Pumping faster than
  recharge (overdraft) empties the aquifer and can sink the ground.
- Porosity (how much it holds) ≠ permeability (how fast it passes): clay is very porous but barely passes water.

## Numbers

- Hydraulic conductivity (Minnesota): gravel ~3×10⁻³ m/s (range 3×10⁻⁴ to 3×10⁻²); coarse sand ~5×10⁻⁵ m/s (range
  9×10⁻⁷ to 6×10⁻³). USGS Oregon field values: fluvial gravel ~75 ft/d (23 m/d), sand ~40 ft/d (12 m/d), clay-silt
  ~5 ft/d (1.5 m/d).
- Porosity / specific yield (the share that drains by gravity; Wikipedia): clay 45–55 % / 1–10 %; sand 35–40 % /
  10–30 %; gravel 30–40 % / 15–30 %. A textbook table: gravel 25 % / 22 %, sand 35 % / 25 %, clay 45 % / 3 %.
- *(textbook)* Groundwater speeds: ~0.1–10 m/day in sand and gravel; karst conduits km/day; clay mm/year.
- *(textbook)* Groundwater is ~30 % of the world's fresh water (most of the rest is ice).

## Connects to

Recharged through [soil](soil-and-infiltration.md) and losing [rivers](rivers.md) and [lakes](lakes.md);
discharges at [springs](springs.md), gaining rivers (base flow), lakes and the [ocean](ocean.md); karst aquifers are
[caves](caves-and-underground-lakes.md); tapped by wells ([aqueducts](aqueducts.md)). Shaped by
[mountains](mountains.md) (head from height).

## In Dwell now

None. Rivers are fed by fixed springs (proposals/SPRING_RIVERS.md); soil doesn't drain downward; `dwell-worldgen`
geology has a karst field "unused yet".

## Game notes

A coarse groundwater layer is cheap: one store per far cell (or per 32 m column) with a head, recharged by soil
drainage, flowing to neighbours by Darcy (very slowly), and discharging where the head reaches the ground (springs,
seepage into rivers). It turns springs from fixed numbers into consequences of rain, so wells and droughts mean
something. Its rates are slow enough to step rarely.

## Sources

- [Minnesota Stormwater Manual: aquifer hydraulic properties](https://stormwater.pca.state.mn.us/Aquifer_hydraulic_properties)
- [USGS WRI 01-4210: hydraulic properties](https://pubs.usgs.gov/wri/wri014210/text/07_hydraulic.htm)
- [Wikipedia: aquifer properties](https://en.wikipedia.org/wiki/Aquifer_properties)
- [LibreTexts: aquifers](https://workforce.libretexts.org/Bookshelves/Water_Systems_Technology/Irrigation_Systems_Management_(AET_021)/09%3A_Water_Supply_Systems/9.03%3A_Aquifers)
- [USGS: groundwater, how artesian conditions arise](https://pubs.usgs.gov/gip/gw/how_c.html)
