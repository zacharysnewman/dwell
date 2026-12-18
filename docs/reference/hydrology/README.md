# Hydrology reference: how water moves through a world

Source notes gathered for Dwell's water, weather and watershed design (owner, 2026-12-18: "go gather more detailed
relevant info on watersheds, rivers, erosion, lakes, mountains, snow, aquifers, springs, rain, hail, evaporation,
underground lakes, aqueducts, the ocean, clouds, tides, etc. make source docs of valuable info about how these work
and interact with each other"). **These are references, not design:** what the real world does, with numbers to tune
against; what Dwell builds is decided in its design docs (`docs/GROUND_WATER.md`, `docs/WATER_DEBUG.md`, the watershed
design to come). The `hydrology` skill (`.claude/skills/hydrology/SKILL.md`) points agents here.

Each topic page has the same parts: **How it works**, **Numbers** (real values, for tuning), **Connects to** (the
other pages it feeds or is fed by), **In Dwell now** (what the game has, as of 2026-12-18), **Game notes** (what a
game version usually keeps or drops), **Sources**. Numbers marked *(textbook)* are standard values not taken from a
source listed on that page; check them before relying on them.

## The pages

| Topic | Page | One line |
| --- | --- | --- |
| The water cycle | [water-cycle.md](water-cycle.md) | The whole loop and its budget: where rain goes |
| Watersheds | [watersheds.md](watersheds.md) | Land that drains to one outlet; divides, nesting, stream order |
| Rain | [rain.md](rain.md) | Rates, drops, storms, intensity classes |
| Hail | [hail.md](hail.md) | Ice grown in thunderstorm updrafts |
| Snow and glaciers | [snow-and-glaciers.md](snow-and-glaciers.md) | Snowpack, melt by degree-days, glaciers |
| Soil and infiltration | [soil-and-infiltration.md](soil-and-infiltration.md) | Rain soaking in, permeability, capacity, run-off |
| Evaporation | [evaporation.md](evaporation.md) | Water back to the air from soil, plants and open water |
| Clouds | [clouds.md](clouds.md) | Lift, cooling, condensation, orographic rain, rain shadows |
| Rivers | [rivers.md](rivers.md) | Channels, discharge, gaining and losing streams, floods |
| Erosion and deposition | [erosion-and-deposition.md](erosion-and-deposition.md) | Water carrying ground away and putting it down |
| Lakes | [lakes.md](lakes.md) | How basins form, fill, spill, layer and fill in |
| Aquifers and groundwater | [aquifers.md](aquifers.md) | Water in the rock: water table, confined aquifers, flow |
| Springs | [springs.md](springs.md) | Where groundwater comes out |
| Caves and underground lakes | [caves-and-underground-lakes.md](caves-and-underground-lakes.md) | Karst: dissolved rock, sinks, underground rivers |
| Mountains | [mountains.md](mountains.md) | Uplift against erosion; valleys; mountains as rain makers |
| The ocean | [ocean.md](ocean.md) | Sea level, salinity, currents, waves |
| Tides | [tides.md](tides.md) | Moon and sun raising the sea |
| Aqueducts and water works | [aqueducts.md](aqueducts.md) | People moving water by gravity: grades, channels, dams |

## How they connect

```mermaid
flowchart LR
  ocean[Ocean] -- evaporation --> air[Air / clouds]
  lakes[Lakes and rivers] -- evaporation --> air
  soil[Soil] -- evaporation and plants --> air
  air -- lift over mountains, cooling --> clouds[Clouds]
  clouds -- rain --> ground[Ground surface]
  clouds -- snow --> snow[Snowpack / glaciers]
  clouds -- hail --> ground
  snow -- melt --> ground
  ground -- soaks in --> soil
  ground -- run-off downhill --> rivers[Rivers]
  soil -- drains down --> aquifer[Aquifers]
  aquifer -- springs, seepage --> rivers
  aquifer -- karst conduits --> caves[Caves / underground lakes]
  caves --> springs[Springs]
  springs --> rivers
  rivers -- fill basins --> lakes
  lakes -- spill --> rivers
  rivers --> ocean
  rivers -- erode, carry, deposit --> landforms[Valleys, deltas, floodplains]
  tides[Tides: moon, sun] --> ocean
  people[Aqueducts, dams, wells] -. move .-> rivers
  aquifer -. wells .-> people
```

The organising idea is the **watershed**: every drop that lands is inside exactly one, and the watershed decides where
it ends up. Everything else on this list is a store water sits in (snow, soil, aquifer, lake, ocean, air) or a path
between stores (rain, melt, infiltration, run-off, river flow, seepage, springs, evaporation). A model of a world's
water is a set of stores and the rates between them, which is what Dwell's simulations already are (CLAUDE.md
"simulations are pure data").
