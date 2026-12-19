# Watersheds: water that follows the land, from rain and snow to the sea

**Status:** planned (designed 2026-12-18). An overview: each part below gets its own spec when it's started (owner,
Q3). Nothing built. Work queue: the watershed item (WORK_QUEUE.md, "debug water" and the watershed design).

## 1. The owner's intent

- Owner, 2026-12-18: "we're going to work on designing a watershed system into the game:
  https://oceanservice.noaa.gov/facts/watershed.html"
- **Owner should see:** rivers and lakes that get their water from the rain and snow on the land around them. They rise
  after storms and in the spring melt, and shrink in dry spells. A dam, well, canal or cleared hillside changes the water
  downstream. Ponds, lakes and rivers freeze in winter, and break-up floods follow in spring. Each basin's name and water
  budget can be seen on the map and in debug water.
- Answers (one at a time, WORK_QUEUE):
  - **Q1, what it does:** "Downstream effects", plus "Rain feeds rivers", "Basins as data" and "Floods and droughts".
    (The owner asked for the others' implications first: "succinct but informative. Just a few one sentence bullets".)
  - **Q2, cold:** "Melt + water ice". Snow holds its water until it warms through, frozen ground turns melt into run-off,
    and ponds, lakes and rivers freeze over: walkable ice, rivers backing up behind their own ice, break-up floods.
  - **Q3, data:** ground types, climate and seasons, water bodies' rules and player works are all data. "These mostly
    represent new systems so they'll need their own separate speccing when we're actually ready to begin implementing
    them."
  - **Q4, first:** "Rain feeds rivers".
- **Everything in water is up for debate and rework** (owner, 2026-12-18: "anything in water currently is up for
  debate and rework"): the near grid, far water, held rivers, sleep and owed water, falls, ground water, weather and
  debug water. A part's spec may replace any of them; it doesn't have to build on what is there.
- Standing requirement: **lossless LOD handover** ([WATER_SURFACE_GRID.md §2h](WATER_SURFACE_GRID.md)). A farm's canals
  don't flood when you walk away, and water is never lost or made between near and far. Every part below keeps to it.
- Reference: [`docs/reference/hydrology/`](reference/hydrology/README.md) (the `hydrology` skill); the pages each part
  draws on are named with it.

## 2. The parts, in build order

Each part is its own spec (from `docs/templates/DESIGN_DOC.md`), asked about one question at a time, built on "go".

0. **Water behaviour suite** (before everything, owner 2026-12-18: before we proceed with "rain"): scenarios with
   expected results (dumping, flowing, an aqueduct over a river, soaking into the ground, …) that nail down how water
   behaves, run on today's water first; the acceptance check for every part after. Spec:
   [WATER_BEHAVIOUR_SUITE.md](WATER_BEHAVIOUR_SUITE.md).

1. **Rain feeds rivers** (first, Q4). Builds on [GROUND_WATER.md](GROUND_WATER.md).
   - First the approved fixes (BUGS.md #265): rain obeys permeability, drying reaches every loaded column, and rain on a
     sleeping chunk wakes it and lands on its columns instead of being owed.
   - Then a groundwater store per area that soil drains into and that feeds springs and the base flow of rivers. Rivers'
     flow comes from their basin's run-off and groundwater instead of fixed sources.
   - Reference: [watersheds](reference/hydrology/watersheds.md), [soil](reference/hydrology/soil-and-infiltration.md),
     [groundwater](reference/hydrology/groundwater.md), [springs](reference/hydrology/springs.md),
     [rivers](reference/hydrology/rivers.md).
2. **Basins as data.** Each area's watershed, divide and water budget (in, stored, out), shown on the map and in debug
   water ([WATER_DEBUG.md](WATER_DEBUG.md) said basins would come later). It only shows information and moves no water.
3. **Downstream effects.** Dams, diversions, wells and cleared ground change what reaches the water below, through the
   same water. Comes mostly from part 1, with player works as data (Q3).
   - Reference: [dams](reference/hydrology/dams.md), [channels](reference/hydrology/channels.md),
     [aqueducts](reference/hydrology/aqueducts.md).
4. **Melt.** Snow as its own simulation (GROUND_WATER.md §7). Each column has cold content, so a pack holds its water
   until it warms through. Frozen ground sends melt off as run-off, which gives the spring peak.
   - Reference: [snow and glaciers](reference/hydrology/snow-and-glaciers.md),
     [melt and run-off](reference/hydrology/melt-and-runoff.md).
5. **Water ice.** An ice thickness on still and slow water that grows by freezing degree-days and melts by heat (latent
   heat as a lag). Ice is walkable once it's thick enough. It stops a column's flow, so rivers back up behind it, and
   break-up jams flood.
   - Reference: [ice](reference/hydrology/ice.md).
6. **Floods and droughts.** Mostly the result of parts 1, 4 and 5 under strong storms and dry spells. Adds evaporation
   from open water (ponds, lakes) and climate and seasons as data (Q3).
   - Reference: [evaporation](reference/hydrology/evaporation.md),
     [weather systems](reference/hydrology/weather-systems.md), [storms](reference/hydrology/storms.md).

## 3. Data (each part's spec settles its file)

- **Ground types:** each block's permeability, capacity and whether it freezes, in the block data (`shared/blocks/`).
- **Climate and seasons:** rain, temperature and the season curve per biome or region (a weather file).
- **Water bodies' rules:** freeze and melt rates, walkable ice thickness and evaporation per body type (a water file).
- **Player works:** dams, wells, canals and terraces as entries with their effect on the water.

## 4. Rules every part keeps

- Simulations are pure data, drawn by views (CLAUDE.md). Debug water shows each new store and flow.
- No water is lost or made: every store's in and out balance, near and far alike (§2h's lossless handover).
- Both faces; real time (no slowed sim clock); one rule set near and far, at different resolutions.

## 5. Open questions (asked in each part's spec)

- Where groundwater lives (per column, per far cell or per basin) and how it hands over between near and far.
- Whether ice is a separate layer drawn on the water or blocks written by a view.
- How seasons are clocked against the game day.
