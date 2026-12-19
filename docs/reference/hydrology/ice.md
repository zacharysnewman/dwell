# Ice

## How it works

Water is densest at about **4 °C**. As a lake cools in autumn, its surface water sinks until the whole lake reaches 4 °C. Below
that, colder water is lighter and stays on top, so **lakes freeze from the top down**. The ice insulates the water under it,
and the bottom water stays near 4 °C all winter. Very deep lakes may never cool through and may never freeze. Ice is ~917
kg/m³, so it floats with ~90 % under the water ([buoyancy](buoyancy.md)).

**Freeze-up** is the date a continuous, immobile ice cover forms; **break-up** (ice-out) is the date it breaks and open water
spreads. Both follow air temperature mostly, with cloud and wind; small lakes freeze sooner and longer. Ice then **thickens
from below** as heat leaves through it: the thicker it is the slower it grows (thickness ∝ √ of the freezing degree-days,
Stefan's law). Snow on the ice insulates it and slows growth; slush that refreezes makes weaker white ice.

**Rivers** freeze differently: turbulent water supercools a little and grows **frazil** (loose needle crystals) through its
depth. Frazil sticks to rocks and logs on the bed as **anchor ice** and gathers into floating pans that jam at bends and
narrows. **Ice jams** dam the river: freeze-up jams are usually minor (the flow is low), but **break-up jams** in spring,
carrying snowmelt and rain, cause the worst floods. They are less predictable and deeper and faster than open-water floods,
and when one gives way the released wave (a *jave*) floods downstream.

**Freezing and melting take heat:** melting 1 kg of ice takes ~334 kJ with no change in temperature, four times the heat
that warms that water by 20 °C. That's why ice and snow linger long after the air warms, and why lakes lag the seasons.

**Frozen ground** takes in less water: the active layer's freeze and thaw sets how much rain and snowmelt soak in or run off
(the effect is strong under snow and bare fields, weak or absent in some forests). **Permafrost** below acts as a nearly
impermeable floor that sends water sideways ([melt and run-off](melt-and-runoff.md)).

**Freezing rain:** snow melts in a warm layer aloft and falls as rain through a shallow sub-freezing layer near the ground;
the drops arrive supercooled and freeze on contact as **glaze**. Several hours of it is an **ice storm**; damage grows with
the ice's thickness and the wind ([storms](storms.md)).

## Numbers

- *(textbook)* Ice density ~917 kg/m³; water's maximum density at ~4 °C (lower in salt water); sea water freezes near
  −1.9 °C ([ocean](ocean.md)).
- *(textbook)* Latent heat of fusion ~334 kJ/kg (333.55); warming water takes 4.18 kJ/(kg·°C).
- Ice growth: thickness ∝ √(accumulated freezing degree-days) (Stefan); the theoretical coefficient overestimates. Anglers'
  rule: ~1 inch (2.5 cm) per 15 °F freezing degree-days with clear skies, some wind, no snow.
- Safe ice (one Swedish study): ~15 cm to walk or skate, ~25 cm for snowmobiles; ice roads need ≥ 100 cm of clear ice.
  Estimates only say when to go check.
- Freeze dates in the Northern Hemisphere are moving later and thaw dates earlier, ~0.8–1 day a decade since the
  mid-1800s.

## Connects to

From cold air ([weather systems](weather-systems.md)) over [lakes](lakes.md), [ponds](ponds.md) and [rivers](rivers.md);
jams flood [rivers](rivers.md) and [channels](channels.md); frozen ground changes [soil and
infiltration](soil-and-infiltration.md); melting feeds [melt and run-off](melt-and-runoff.md); glacier ice is in [snow and
glaciers](snow-and-glaciers.md).

## In Dwell now

- No water freezes: lakes and rivers stay liquid at any temperature; `dwell:glacier_ice` is a worldgen block only.
- Far weather knows temperature: below `snowBelowC` precipitation is snow, which nothing runs off.
- Soil takes water at the same rate whatever the temperature (no frozen ground).

## Game notes

Ice is a layer on top of the water, not the water: a thickness per wet column that grows by degree-days and melts by
heat. Walkable once thick enough, and floating if broken (bodies already float, BUILT_BODIES.md). Freezing stops a
column's flow, so a frozen stream backs up behind its own ice: river jams and spring break-up floods come from that alone.
Frozen ground is a temperature switch on the soil's intake. The latent heat is a lag: melt needs a degree-day budget
before any water moves.

## Sources

- [EPA: Climate change indicators, lake ice (freeze and thaw dates)](https://www.epa.gov/climate-indicators/climate-change-indicators-lake-ice)
- [EPA: Lake ice indicator technical documentation](https://www.epa.gov/system/files/documents/2024-06/lake-ice_documentation.pdf)
- [NOAA Arctic Report Card: lake ice](https://arctic.noaa.gov/2022/09/22/lake-ice/)
- [NPS: Lake ice phenology modelling](https://www.nps.gov/articles/000/lake-ice-phenology-modeling.htm)
- [Wikipedia: Ice jam](https://en.wikipedia.org/wiki/Ice_jam)
- [NWS: Weather 101, river ice (frazil, anchor ice, jams)](https://www.weather.gov/media/ohx/PDF/Weather101RiverIce.pdf)
- [Beltaos, Environment Canada: river ice jams primer](https://publications.gc.ca/collections/collection_2019/eccc/en13-5/En13-5-88-97-eng.pdf)
- [Womack et al. 2020, NWS MBRFC: ice jam study](https://www.weather.gov/media/mbrfc/ice_jam/womack_et_al_2020.pdf)
- [OpenStax Physics: Phase change and latent heat](https://openstax.org/books/physics/pages/11-3-phase-change-and-latent-heat)
- [Wikipedia: Enthalpy of fusion](https://en.wikipedia.org/wiki/Enthalpy_of_fusion)
- [Wikipedia: Stefan's equation (ice growth)](https://en.wikipedia.org/wiki/Stefan%27s_equation)
- [Lake ice thickness models from freezing degree-days (PMC)](https://pmc.ncbi.nlm.nih.gov/articles/PMC6283572)
- [The Cryosphere preprint: Stefan coefficient overestimates](https://tc.copernicus.org/preprints/tc-2020-125/tc-2020-125-AR1.pdf)
- [WorldAtlas: How fast lake ice thickens in a cold snap](https://worldatlas.com/lakes/how-fast-lake-ice-thickens-in-a-cold-snap.html)
- [Ambio 2024: Lake ice structure and safety in Sweden](https://link.springer.com/article/10.1007/s13280-024-02067-8)
- [EGUsphere 2026: ice roads, clear ice thickness](https://egusphere.copernicus.org/preprints/2026/egusphere-2026-5634/egusphere-2026-5634.pdf)
- [Baird, WTAMU: Why does ice form on the top of a lake?](https://wtamu.edu/~cbaird/sq/2013/12/05/why-does-ice-form-on-the-top-of-a-lake/)
- [Penn State EARTH 111: Thermal expansion and density of water](https://courses.ems.psu.edu/earth111/node/842)
- [Maine DEP: Seasonal magic, lake turnover](https://www1.maine.gov/dep/water/lakes/lessons/seasonalmagic.pdf)
- [HESS 2026: Active-layer freeze-thaw and infiltration review](https://hess.copernicus.org/articles/30/6549/2026/)
- [Niu and Yang 2006: Frozen soil and runoff](https://www.jsg.utexas.edu/climate/files/NiuYang2006_frozensoil.pdf)
- [HESS 2010: Thaw depth controls infiltration on permafrost](https://hess.copernicus.org/articles/14/729/2010/hess-14-729-2010.pdf)
- [Purdue MRCC: Ice storms](https://mrcc.purdue.edu/living_wx/icestorms)
- [Met Office: Freezing rain](https://weather.metoffice.gov.uk/learn-about/weather/types-of-weather/rain/freezing-rain)
