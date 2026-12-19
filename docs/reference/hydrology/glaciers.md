# Glaciers

## How it works

A glacier forms where more snow falls than melts, year after year. Buried snow is pressed into **firn** and then into
solid ice; ice roughly **20 m thick** starts to move under its own weight. **Valley glaciers** follow valleys
downhill. **Ice sheets** (Greenland, Antarctica) spread out in all directions from a dome. **Ice streams** are fast
rivers of ice inside an ice sheet, usually in a valley under the ice.

**How it moves:**
- **Internal deformation:** ice crystals slide past each other, deform and recrystallize. It is strongest near the bed,
  where the pressure is highest.
- **Basal sliding:** meltwater at the bed lowers friction. It gives most of the motion of thin glaciers on steep slopes,
  but only 10–20 % for thick, warm glaciers on gentle ones. A bed frozen to the rock doesn't slide, so all its motion
  is deformation.
- **Crevasses:** the surface ice is brittle and cracks where the flow stretches it, so crevasses show the ice moving.
- **Surges:** some glaciers suddenly advance hundreds of metres to kilometres in a few months.

**Mass balance:**
- The upper **accumulation zone** gains snow and the lower **ablation zone** loses it to melt and sublimation. The
  **equilibrium line** (ELA) between them is where the year's balance is zero.
- A glacier with a lasting negative balance retreats, and one with a positive balance advances. The ice keeps flowing
  downhill even while the front retreats.
- Much of the meltwater comes from near the ELA. Over a year, the glacier's change in mass is about its snowfall minus
  its meltwater run-off.

**Glaciers as water towers:** they store decades of snow and pay it out in summer, when rain is scarce. Melt streams
rise in the afternoon and fall at night ([melt and run-off](melt-and-runoff.md)). Meltwater carries ground-up **rock
flour**, which turns glacial lakes and rivers milky **turquoise**.

**Look:** deep glacier ice is **blue**. Pressure squeezes out the air bubbles and grows big crystals, so light travels
far into the ice; the ice absorbs red and passes blue. It isn't sky-style scattering, a common misconception. Bubbly
surface ice and snow look white.

**Landforms** ([mountains](mountains.md), [erosion](erosion-and-deposition.md)):
- **Carved by ice:**
  - **Cirques:** bowls at a valley's head, often holding a **tarn** (a small lake).
  - **Arêtes:** knife ridges between cirques and valleys. **Horns** are peaks carved from several sides.
  - **U-shaped valleys**, with **hanging valleys** where a smaller glacier joined from above, often holding a
    [waterfall](waterfalls.md). A U-shaped valley the sea floods is a **fjord**.
- **Left by ice:**
  - **Till:** unsorted debris laid down by the ice. Till makes **moraines**, with the terminal moraine at the
    farthest advance, and **drumlins**, hills lined up with the ice flow.
  - **Erratics:** boulders carried far from their bedrock.
  - **Laid down by meltwater:** **eskers** (sinuous ridges from streams under the ice) and **outwash plains** (flat
    sorted sand and gravel).

**Outburst floods (GLOFs, jökulhlaups):** lakes dammed by moraines or ice drain suddenly.
- **Moraine dams** are steep, narrow, loose, and may hold buried ice that melts. They fail by overtopping (often from
  a wave when ice calves or a slope falls into the lake), by piping or by erosion, and are gone afterwards.
- **Ice dams** float off their bed when the lake gets deep enough and drain under the glacier, then reseal and refill:
  the same lake can flood again and again.
- One Vatnajökull flood peaked at ~50,000 m³/s.

## Numbers

- Ice starts flowing at ~20 m thick.
- Speed: a typical glacier moves about 25 cm/day, roughly 10 inches (a textbook figure). Fast Greenland outlets go
  over 10 m/day in early summer and slow to under 6 m/day by late summer. Surges reach tens of m/day in Alaska and
  ~4–5 m/day in Svalbard.
- Basal sliding: most of the motion of thin, cold glaciers on steep slopes; 10–20 % of warm, thick ones on gentle
  slopes.
- *(textbook)* Density: firn 400–830 kg/m³, glacier ice ~900 ([snow and glaciers](snow-and-glaciers.md)).
- Outburst floods reach ~50,000 m³/s (Vatnajökull).

## Connects to

Fed by [snow](snow-and-glaciers.md) from [clouds](clouds.md) over [mountains](mountains.md). Melt feeds
[streams](streams-and-creeks.md), [rivers](rivers.md) and [lakes](lakes.md) ([melt and run-off](melt-and-runoff.md)).
Carves valleys and leaves moraines that dam lakes ([erosion](erosion-and-deposition.md)). Floats as
[ice](ice.md) when it calves into water ([buoyancy](buoyancy.md)). Hanging valleys make [waterfalls](waterfalls.md).

## In Dwell now

- Worldgen places `dwell:glacier_ice` where it's colder than the snow line. The ice is static blocks: no flow, no mass
  balance, no meltwater of its own.
- Far weather's snowpack melts by degree-days. Nothing tracks snow building up into ice.

## Game notes

- **Static ice, moving water:** glaciers can stay static blocks with only their melt simulated: a summer stream from
  the ice front by degree-days.
- **Look:** blue deep ice, white crevassed surfaces and milky turquoise melt lakes are all colour choices, with no
  simulation needed.
- **Outburst floods:** a moraine-dammed lake is a lake behind a loose dam that can fail, which ties into dams and floods
  in the [watershed](../../WATERSHED.md).
- **Moving ice:** if glaciers ever move, it is at worldgen or season scale (metres a day), far slower than the water.

## Sources

- [NSIDC: Glacier growth and movement](https://nsidc.org/ru/node/21547)
- [NASA Earthdata: How do glaciers move?](https://earthdata.nasa.gov/topics/cryosphere/glaciers/glacier-power/how-do-glaciers-move)
- [NPS: How glaciers move](https://www.nps.gov/articles/howglaciersmove.htm)
- [Alaska Geophysical Institute: How glaciers move](https://www.gi.alaska.edu/alaska-science-forum/how-glaciers-move)
- [Physical Geology (open text): How glaciers work](https://opentextbc.ca/geology/chapter/16-2-how-glaciers-work/)
- [AntarcticGlaciers.org: Deformation and sliding](https://www.antarcticglaciers.org/glacier-flow/)
- [Wikipedia: Glacial motion](https://en.wikipedia.org/wiki/Glacial_motion)
- [Wikipedia: Glacier mass balance](https://en.wikipedia.org/wiki/Glacier_mass_balance)
- [USGS Professional Paper 715-A: mass balance and the equilibrium line](https://www.nps.gov/parkhistory/online_books/geology/publications/pp/715-A/sec4.htm)
- [Journal of Glaciology: Climate at the equilibrium line of glaciers](https://www.cambridge.org/core/journals/journal-of-glaciology/article/climate-at-the-equilibrium-line-of-glaciers/8DCF1C24E32A6781CC365853535CD16F)
- [USGS: South Cascade Glacier water balance](https://pubs.usgs.gov/pp/p1386a/gallery2-fig61.html)
- [Physical Geology (open text): Glacial erosion](https://opentextbc.ca/physicalgeology2ed/chapter/16-3-glacial-erosion/)
- [Physical Geology (open text): Glacial deposition](https://opentextbc.ca/geology/chapter/16-4-glacial-deposition/)
- [Wikipedia: Glacial landform](https://en.wikipedia.org/wiki/Glacial_landform)
- [Wikipedia: Fluvioglacial landform](https://en.wikipedia.org/wiki/Fluvioglacial_landform)
- [USGS FAQ: Why is glacier ice blue?](https://www.usgs.gov/faqs/why-glacier-ice-blue)
- [WHOI: Why is glacier ice blue?](https://www.whoi.edu/ocean-learning-hub/ocean-facts/why-is-glacier-ice-blue/)
- [Wikipedia: Blue ice (glacial)](https://en.wikipedia.org/wiki/Blue_ice_(glacial))
- [USGS: Glacial pace (surges)](https://www.usgs.gov/news/science-snippet/glacial-pace-anything)
- [NASA JPL/USGS: Global view of the speed of ice](https://www.jpl.nasa.gov/news/nasausgs-provide-global-view-of-speed-of-ice/)
- [Ohio University, The Physical Environment: Glacier movement](https://people.ohio.edu/dyer/TPE/tpe_3e/glacial_systems/glacier_movement.html)
- [Wikipedia: Surge (glacier)](https://en.wikipedia.org/wiki/Surge_(glacier))
- [Wikipedia: Glacial lake outburst flood](https://en.wikipedia.org/wiki/Glacial_lake_outburst_flood)
- [Clague and O'Connor, USGS: Glacier-related outburst floods](https://pubs.usgs.gov/publication/70248971)
- [AntarcticGlaciers.org: Glacial lake outburst floods](https://www.antarcticglaciers.org/glaciers-and-climate/glacier-hazards/glacial-lake-outburst-floods/)
- [NVE (Norway): Jøkulhlaup](https://nve.no/hydrology/glaciers/joekulhlaup-glof)
- [NHESS 2025: Fjallsjökull proglacial lake drainage](https://nhess.copernicus.org/articles/25/1913/2025/nhess-25-1913-2025.html)
