# Soil and infiltration

## How it works

Rain reaching the ground either **infiltrates** (soaks in) or stays on the surface. The ground's **infiltration
capacity** starts high on dry soil and falls toward a steady rate as the soil wets (sorption fades, the steady rate is
about the saturated hydraulic conductivity). Rain faster than that rate ponds and runs off (**infiltration-excess**,
Hortonian run-off: thunderstorms on clay, crusted or paved ground). Soil that is already full runs off even gentle rain
(**saturation-excess** run-off: valley bottoms, shallow soil on rock, long wet spells).

Water in the soil is held against gravity up to **field capacity**; past it, it drains down (**percolation**) toward
the water table ([aquifers](aquifers.md)). Plants draw it down to the **wilting point**; the difference is the
plant-available water. Soil also moves water sideways downslope beneath the surface (**interflow**), which reaches
streams hours to days later. Texture (sand, silt, clay) and structure (cracks, root holes, worm burrows, called
macropores) set the rates: sand takes water fast and holds little; clay takes it slowly and holds much; cracked clay
can take it fast.

## Numbers

- **Basic infiltration rates** (FAO): sand over 30 mm/h; sandy loam 20–30; loam 10–20; clay loam 5–10; clay 1–5.
- Steady rates (Cornell): gravel and coarse sand over 20 mm/h (0.8 in/h); sandy loams 10–20; loams 5–10; silty clay
  loams and clays under 5. Maryland extension: coarse sand 19–25 mm/h, fine sand 13–19, fine sandy loam 9–13, silt loam
  6–10, clay loam 2.5–7.6 (converted from in/h).
- **Plant-available water** (Minnesota): ~0.10 cm³/cm³ for sand and clay, 0.15–0.20 for loams (so a 1 m root zone of
  loam holds 150–200 mm for plants).
- *(textbook)* Field capacity (volume): sand ~0.10, loam ~0.25–0.30, clay ~0.35–0.40; porosity 0.35–0.50.
- Rates vary with water content, application rate and macropores (Minnesota); field tests beat tables.

## Connects to

Fed by [rain](rain.md), [snowmelt](snow-and-glaciers.md), [hail](hail.md) and run-on from upslope; feeds
[aquifers](aquifers.md) (recharge), [rivers](rivers.md) (interflow, run-off), the air
([evaporation](evaporation.md) and plants); its rate against rain intensity decides the
[watershed](watersheds.md)'s flood response.

## In Dwell now

- `shared/fluids/flow.json` `soils`: per block `permeabilityMmH` and `capacityMm` (prototype: grass 15/40, dirt and red
  dirt 20/40, snowy grass 10/40, sand and red sand 120/25); none for stone or built blocks.
- `water.rs`: rain on loaded columns goes into the soil up to its room, the rest stands; standing water soaks at the
  permeability; soil dries by the weather's evaporation. Found 2026-12-16 (BUGS.md #265, WORK_QUEUE): falling rain
  skips the permeability (fills the soil at any rate) and only awake columns dry; the owner asked for both fixed.
- No percolation to groundwater: a full soil column stays full until it dries.

## Game notes

Two numbers per material (rate in, room to hold) already give the realistic split: drizzle soaks, downpours run off,
long rain saturates. Adding a third (drainage to depth, mm/h) gives the soil a way to empty besides evaporation and
feeds an aquifer layer if one is built.

## Sources

- [FAO: basic infiltration rates for soil types](https://www.fao.org/3/S8684E/s8684e0a.htm)
- [Cornell NRCCA: soil hydrology](https://nrcca.cals.cornell.edu/soil/CA2/CA0211.1.php)
- [University of Maryland Extension C-3](https://extension.umd.edu/sites/extension.umd.edu/files/2021-03/C-3.pdf)
- [Minnesota Stormwater Manual: soil hydrologic properties](https://stormwater.pca.state.mn.us/Soil_hydrologic_properties_and_processes)
- [Minnesota Stormwater Manual: design infiltration rates](https://stormwater.pca.state.mn.us/index.php/Design_infiltration_rates)
