# Hydrology reference: how water moves through a world

Source notes gathered for Dwell's water, weather and watershed design (owner, 2026-12-18; later estuaries, streams, reservoirs, groundwater, creeks, bays, channels, permaculture,
greening the desert, water conservation, terraforming, ponds, dams, beaver dams, buoyancy, weather systems, storms, snowflakes, ice, melt and run-off, glaciers and waterfalls: "go gather more detailed
relevant info on watersheds, rivers, erosion, lakes, mountains, snow, aquifers, springs, rain, hail, evaporation,
underground lakes, aqueducts, the ocean, clouds, tides, etc. make source docs of valuable info about how these work
and interact with each other"). **Each page's "In Dwell now" describes today's water, all of which is up for debate and rework** (owner,
2026-12-18). **These are references, not design:** what the real world does, with numbers to tune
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
| Buoyancy | [buoyancy.md](buoyancy.md) | What floats and why; stability; rising air and sinking water |
| Weather systems | [weather-systems.md](weather-systems.md) | Highs, lows, air masses, fronts, the jet stream |
| Clouds | [clouds.md](clouds.md) | Lift, cooling, condensation, the ten cloud types, orographic rain |
| Storms | [storms.md](storms.md) | Thunderstorms, supercells, tornadoes, hurricanes, blizzards |
| Rain | [rain.md](rain.md) | Rates, drops, storms, intensity classes |
| Hail | [hail.md](hail.md) | Ice grown in thunderstorm updrafts |
| Snowflakes | [snowflakes.md](snowflakes.md) | Snow crystals: the Nakaya diagram, plates, columns, dendrites |
| Snow and glaciers | [snow-and-glaciers.md](snow-and-glaciers.md) | Snowpack, melt by degree-days, glaciers |
| Glaciers | [glaciers.md](glaciers.md) | Formation, flow, mass balance, landforms, blue ice, outburst floods |
| Ice | [ice.md](ice.md) | Lake and river ice, ice jams, latent heat, frozen ground, freezing rain |
| Melt and run-off | [melt-and-runoff.md](melt-and-runoff.md) | Ripening, cold content, spring peaks, rain on snow |
| Evaporation | [evaporation.md](evaporation.md) | Water back to the air from soil, plants and open water |
| Soil and infiltration | [soil-and-infiltration.md](soil-and-infiltration.md) | Rain soaking in, permeability, capacity, run-off |
| Groundwater | [groundwater.md](groundwater.md) | The water table, recharge, flow paths, wells and streams |
| Aquifers | [aquifers.md](aquifers.md) | The layers that hold groundwater: confined, unconfined, conductivity |
| Springs | [springs.md](springs.md) | Where groundwater comes out |
| Caves and underground lakes | [caves-and-underground-lakes.md](caves-and-underground-lakes.md) | Karst: dissolved rock, sinks, underground rivers |
| Streams and creeks | [streams-and-creeks.md](streams-and-creeks.md) | Small flowing water: perennial, intermittent, ephemeral, headwaters |
| Rivers | [rivers.md](rivers.md) | Channels, discharge, gaining and losing reaches, floods |
| Waterfalls | [waterfalls.md](waterfalls.md) | How they form and retreat; look (types, white water, mist, sound), physics (free fall, jets, plunge pools), function |
| Channels | [channels.md](channels.md) | Open-channel flow, canals and ditches, Froude, jumps, weirs |
| Ponds | [ponds.md](ponds.md) | Small shallow standing water; farm pond design |
| Lakes | [lakes.md](lakes.md) | How basins form, fill, spill, layer and fill in |
| Reservoirs | [reservoirs.md](reservoirs.md) | Dammed storage: dead, active and flood storage, sediment, spillways |
| Erosion and deposition | [erosion-and-deposition.md](erosion-and-deposition.md) | Water carrying ground away and putting it down |
| Mountains | [mountains.md](mountains.md) | Uplift against erosion; valleys; mountains as rain makers |
| Estuaries | [estuaries.md](estuaries.md) | Where rivers meet the sea: brackish water, salt wedges, mixing |
| Bays | [bays.md](bays.md) | Bays, gulfs, sounds, inlets and coves |
| The ocean | [ocean.md](ocean.md) | Sea level, salinity, currents, waves |
| Tides | [tides.md](tides.md) | Moon and sun raising the sea; tidal currents, bores, prediction |
| Dams | [dams.md](dams.md) | Built dams: embankment, gravity, buttress, arch; spillways; how they fail |
| Beaver dams | [beaver-dams.md](beaver-dams.md) | Leaky dams that raise water tables and make wetlands; beaver dam analogues |
| Aqueducts and water works | [aqueducts.md](aqueducts.md) | People moving water by gravity: grades, channels, dams |
| Water conservation | [water-conservation.md](water-conservation.md) | Using less and keeping more: drip, mulch, harvesting, storage |
| Permaculture | [permaculture.md](permaculture.md) | Slow it, spread it, sink it: swales, keyline, zones |
| Greening the desert | [greening-the-desert.md](greening-the-desert.md) | Dryland restoration: zaï, half-moons, the Loess Plateau, the Great Green Wall |
| Terraforming | [terraforming.md](terraforming.md) | Planets made habitable; landscapes reshaped: terraces, paddies |

**All the links, by topic:** [SOURCES.md](SOURCES.md) (for NotebookLM; rebuilt by `make_sources.py`).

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
