# Erosion and deposition

## How it works

Moving water picks up ground (**erosion**), carries it (**transport**: dissolved, suspended, or rolled and bounced
along the bed as bedload) and drops it when it slows (**deposition**). The **Hjulström curve** plots, against grain
size, the speed that lifts a grain and the speed below which it settles: sand (~0.1–1 mm) is the easiest to erode;
clay and silt need more speed to lift than their size suggests (cohesion) but settle very slowly once moving; gravel
and boulders need fast water and drop first. (It ignores depth and is mostly historical now; later transport formulae
replace it, but its shape is the useful intuition.)

Landforms from it:

- **Meanders:** fast water on a bend's outside cuts the bank; slow water on the inside builds a point bar. Bends grow
  and migrate; a loop cut off becomes an **oxbow lake**, which slowly fills with flood sediment.
- **Floodplains and levees:** floods spread over the plain, dropping coarse sediment first at the bank (natural levees)
  and fine silt further out.
- **Deltas** where a river meets still water; their shape depends on sediment against wave and tide action (the Nile's
  triangle, the Mississippi's bird's foot).
- **Alluvial fans** where a steep stream leaves the mountains.
- **Valleys:** rivers cut V-shaped valleys; glaciers U-shaped ([mountains](mountains.md)).
- **Sheet and rill erosion** on bare slopes in heavy rain, gullies where flow concentrates.

## Numbers

- *(textbook)* Hjulström: grains ~0.2–0.5 mm erode at ~0.2–0.3 m/s; gravel (10 mm) ~1 m/s; boulders (100 mm+) 2–3+
  m/s. Silt (0.01 mm) needs ~0.5–1 m/s to erode but settles below ~0.001 m/s.
- *(textbook)* Rivers carry most of their load in floods; a few days a year move most of the sediment.

## Connects to

Driven by [rivers](rivers.md), [rain](rain.md) on bare ground, [glaciers](snow-and-glaciers.md) and waves
([ocean](ocean.md)); shapes [watersheds](watersheds.md), [lakes](lakes.md) (fills them), [mountains](mountains.md);
dissolution is the [karst](caves-and-underground-lakes.md) form of erosion.

## In Dwell now

- Worldgen only: the world map's erosion with uplift and talus shapes the terrain before the hydrology
  (`shared/worldgen/hydrology.json`, ARCHITECTURE.md tectonics); the geology's erosion in the editor.
- No runtime erosion or sediment: water never moves blocks.

## Game notes

Runtime erosion in a voxel game is usually: per column a sediment load carried with the flow, eroding (removing a
block's worth over time) where speed is high and the load below capacity, depositing where speed falls (a block of
sand/silt placed). It changes the world, so it must be rare, slow and saved; floods and dam bursts are where it pays.

## Sources

- [Wikipedia: Hjulström curve](https://Www.Wikipedia.org/wiki/Hjulstr%C3%B6m_curve)
- [Physical Geography Lab Manual: fluvial geomorphology](https://geo.libretexts.org/Bookshelves/Geography_(Physical)/Physical_Geography_Lab_Manual_(Ray_et_al.)/01%3A_Labs/1.15%3A_Lab_15_-_Fluvial_Geomorphology)
- [CUNY: geologic processes and flowing water](https://pressbooks.cuny.edu/gorokhovich/chapter/geologic-processes-and-flowing-water/)
- [Minnesota State: stream features and deposits](https://minnstate.pressbooks.pub/environmentalgeology/chapter/stream-features/)
