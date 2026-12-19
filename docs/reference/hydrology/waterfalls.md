# Waterfalls

## How it works

**Where they form:** a waterfall is where a stream drops over a step in its bed.
- **Hard rock over soft (caprock):** the water wears the soft rock away faster, so the step steepens.
- **Hanging valleys:** a side valley left high above a main valley that a glacier cut deeper ([glaciers](glaciers.md)).
- **Faults and uplift:** the ground breaks or rises, leaving a step.
- **Sea cliffs:** waves cut a cliff back faster than the stream can cut down.

**How they retreat (the caprock model):**
- The splash at the base digs a **plunge pool** and undercuts the soft rock under the cap.
- The overhanging cap collapses into the pool, and the fallen blocks grind the pool deeper. The cycle repeats, and the
  fall walks upstream, leaving a gorge (Niagara: dolomite over shale).
- Real falls are messier. Niagara's undercut notches are only up to ~10 m deep, far short of what the simple model needs
  before the cap fails. Some falls retreat by **toppling columns** of jointed rock instead, with no caprock.
- A plunge pool carries more sediment with more flow, speed and drop, and less in deeper water or with bigger grains.

## Look

**Types by shape:**
- **Plunge:** falls free, clear of the rock face.
- **Horsetail:** fans out while keeping contact with the rock.
- **Cascade:** runs down a series of small rock steps.
- **Tiered:** drops in distinct steps, each with a pool.
- **Segmented:** splits into separate threads.
- **Others:** **block** or **ledge** falls (a wide, unbroken curtain), **fan**, and **punchbowl** (squeezed through a
  narrow gap into a round pool).
- A **cataract** is about size and power, not shape: a large, powerful fall.

**What makes the look:**
- **White water:** a smooth river reflects like a mirror. Falling, churning water traps air, and the bubbles of many
  sizes and angles scatter light in every direction, so it looks white, like foam, snow or clouds.
- **Spray:** in spray, a few large drops flash brightly while most look dark. Sunlight through the mist makes rainbows,
  opposite the sun.
- **Sound:** the roar comes mostly from the **air bubbles** bursting as they escape, not from the water hitting water.

**What falls in which climate:**
- **Tall, thin falls break up:** air drag shreds the falling column into drops and mist. At Angel Falls (979 m) much of
  the water reaches the bottom as drifting mist, and in the dry season most of it never lands as water.
- **Flow varies with the season:** Angel Falls carries about 9 times as much water in the wet season as in the dry.

## Physics

- **Free fall:** water leaves the lip at the stream's speed and falls under gravity. Its speed at the base is about
  √(2gh), so ~14 m/s after 10 m and ~31 m/s after 50 m *(textbook)*. Measured plunging jets match free fall within
  ~±10 %.
- **The jet spreads as it falls:** turbulence from the lip grows, so the jet widens beyond the free-fall prediction
  (about twice as wide after 5 m at high speed). Its surface roughens, then it breaks into drops.
- **Breaking up:** surface tension pinches a thin jet into drops, and air drag shreds a fast, tall one. Air drag wins at
  waterfall scale, and drops slow toward their terminal speed (~9 m/s for big raindrops, [rain](rain.md)).
- **Air drawn in at the base:** above a critical impact speed the plunging water drags air deep into the pool, making
  the white, bubbly boil. That is why water below falls is rich in oxygen.
- **The plunge pool:** the jet's impact digs and holds the pool. A **hydraulic jump** or recirculating roller at the
  pool's edge can trap floating objects and swimmers (the drowning-machine danger of weirs, [channels](channels.md)).

## Function (what falls do in the land)

- **Moving the step upstream:** a fall is a step in the river's long profile, which geologists call a **knickpoint**.
  It moves upstream as it erodes, carving a gorge, and carries the effect of a fall in the base level (sea, faulting)
  up the river ([rivers](rivers.md), [erosion](erosion-and-deposition.md)).
- **A barrier to fish:** fish can't pass most falls, so the communities above and below differ. One Borneo study found
  more fish below the falls and more shrimp above them.
- **Oxygen and cooling:** falls aerate the water and cool and humidify the air around them. The **spray zone** is its
  own habitat (madicolous beetles, snails); fast water has its own insects (blackflies).
- **The plunge pool** stays deep water in dry seasons, a refuge.
- **People:** a fall's drop is head for water wheels and hydropower, and a limit to boats, so goods are carried round it
  (portages) or through canal locks ([aqueducts](aqueducts.md), [dams](dams.md)).

## Numbers

- Speed at the base ≈ √(2 g h): 10 m → ~14 m/s; 50 m → ~31 m/s; 100 m → ~44 m/s, before air drag *(textbook)*.
- A big raindrop's terminal speed is ~9 m/s, so a tall fall's drops arrive at around that speed, not at free fall.
- Niagara's undercut notches are up to ~10 m deep. Its retreat rate is often quoted (popularly) as about 1 m a year
  historically, much slower since the water was diverted for power. That figure is from popular sources, so check it.
- Angel Falls: 979 m; average dry-season flow ~14 m³/s (3,750 US gal/s), wet season ~125 m³/s (33,000 US gal/s).

## Connects to

On [streams](streams-and-creeks.md) and [rivers](rivers.md) where the bed steps. Made by [glaciers](glaciers.md)
(hanging valleys), [mountains](mountains.md) (uplift, faults) and the [ocean](ocean.md) (sea cliffs). Carves gorges and
plunge pools ([erosion](erosion-and-deposition.md)). Freezes into ice curtains in hard winters ([ice](ice.md)). Drives
water wheels ([aqueducts](aqueducts.md)).

## In Dwell now

- **Built (Phase 53 G6, WATER_SURFACE_GRID.md §2e, WATER_RENDERING.md §11):** a fall is a face between columns where
  water crosses a drop of more than `minDropM` (0.75 m) into water. It is found by one shared function for the server
  and clients (`dwell-world` `falls.rs`, `shared/fluids/falls.json`) and shown once it has stood still for 2 s.
- **Look:** a curved, see-through sheet from the lip to the landing, thrown out at the lip's current, its opacity set by
  flow, with streaks, foam and spray puffs where it lands.
- **Physics:** pushes bodies out and down (2.5 m/s out, 6 m/s down at full flow); it can't be swum up.
- **Sound:** one loop per fall, the loudest 3 within 40 m.
- **Not modelled:**
  - the jet breaking into mist on tall falls, rainbows, or air drawn into the pool;
  - plunge pools digging or falls retreating (terrain doesn't erode);
  - frozen falls.

## Game notes

- **Look gaps:**
  - White comes from air bubbles, so the sheet could brighten toward white with drop height and flow instead of a fixed
    tint.
  - Tall falls could fade into mist below a breakup height and drift with the wind.
  - A spray-zone rainbow is a sun-angle effect.
- **Physics gap:** the base speed √(2gh) is a ready strength for the push, capped near the terminal speed on tall falls.
- **Erosion:** plunge pools and retreating knickpoints need the terrain to erode, which it doesn't today. A natural
  later system.
- **Function:** fish barriers and power from the drop (water wheels) are natural hooks for creatures and machines.

## Sources

- [National Geographic Education: Waterfall](https://education.nationalgeographic.org/resource/waterfall/)
- [Wikipedia: Waterfall](https://en.wikipedia.org/wiki/Waterfall)
- [Wikipedia: List of waterfalls by type](https://en.wikipedia.org/wiki/List_of_waterfalls_by_type)
- [World of Waterfalls: What types of waterfalls are there?](https://www.world-of-waterfalls.com/what-types-of-waterfalls-are-there/)
- [World of Waterfalls: How are waterfalls formed?](https://www.world-of-waterfalls.com/how-are-waterfalls-formed/)
- [Wonderopolis: How do waterfalls form?](https://wonderopolis.org/wonder/how-do-waterfalls-form)
- [Hayakawa and Matsukura (Tsukuba): the caprock model at Niagara](https://tsukuba.repo.nii.ac.jp/record/21252/files/EG_116-1.pdf)
- [Lamb and Dietrich 2009, GSA: waterfall retreat by toppling](https://lamb.caltech.edu/documents/19602/Lamb_Dietrich_GSA_2009.pdf)
- [Waterfalls: forms, distribution, processes and rates of recession (Quaestiones Geographicae)](https://pressto.amu.edu.pl/index.php/qg/article/view/27731)
- [NSF PAR: waterfall erosion](https://par.nsf.gov/servlets/purl/10592446)
- [Scheingross and Lamb 2016: plunge-pool sediment transport](https://lamb.caltech.edu/documents/19661/Scheingross_and_Lamb_2016_with_supp.pdf)
- [arXiv 2024: Air entrainment by turbulent plunging jets](https://arxiv.org/pdf/2411.05426)
- [USBR PAP-0723: plunge-pool jet impingement](https://www.usbr.gov/tsc/techreferences/hydraulics_lab/pubs/PAP/PAP-0723.pdf)
- [USBR PAP-0527 (Falvey and Ervine): jet aeration](https://usbr.gov/tsc/techreferences/hydraulics_lab/pubs/PAP/PAP-0527.pdf)
- [TU Wien thesis 2016: Air entrainment in free-falling water jets](https://repositum.tuwien.at/bitstream/20.500.12708/7948/2/Florez%20Otero%20Freddy%20Alberto%20-%202016%20-%20Air%20entrainment%20in%20free%20falling%20water%20jets.pdf)
- [Kiger and Duncan 2012, Annual Review of Fluid Mechanics: air entrainment](https://data-ww3.ifremer.fr/BIB/Kiger_Duncan_ARFM2012.pdf)
- [UC Davis Pasternack lab: Waterfalls](https://pasternack.ucdavis.edu/research/projects/waterfalls)
- [Science ABC: Why does water appear white over a waterfall?](https://static.scienceabc.com/eyeopeners/why-does-water-appear-white-while-going-over-a-waterfall)
- [Hong Kong Observatory: Why do breaking waves appear white?](https://www.hko.gov.hk/en/education/earth-science/optical-phenomena/00361-why-do-breaking-waves-appear-white.html)
- [arXiv: Flashes of light below the dripping faucet (bright drops in spray)](https://arxiv.org/pdf/0902.1943)
- [Scottish Wildlife Trust: The colour of a waterfall](https://scottishwildlifetrust.org.uk/?p=845432)
- [Wikipedia: Angel Falls](https://en.wikipedia.org/wiki/Angel_Falls)
- [Geology.com: The highest waterfall](https://geology.com/records/highest-waterfall.shtml)
- [Google Arts & Culture: Angel Falls](https://artsandculture.google.com/story/angel-falls/MAURAq-3L8_TCA?hl=en)
- [Hydrobiologia 2017: Waterfalls as fish barriers, Borneo](https://link.springer.com/doi/10.1007/s10750-016-2975-4)
- [Hydrobiologia 2016: Waterfall microhabitats and invertebrates](https://link.springer.com/article/10.1007/s10750-016-2719-5)
- [Waterfall spray-zone fauna (core.ac.uk)](https://fileserver-az.core.ac.uk/download/586951822.pdf)
- [Queensland WetlandInfo: Fish passage barriers](https://wetlandinfo.des.qld.gov.au/wetlands/management/fish-passage/barriers)
- [DreamWorks: Waterfalls in How to Train Your Dragon 3 (mist from the stream)](https://research.dreamworks.com/wp-content/uploads/2019/10/talk_dragon3_instafalls_embedded_v5.pdf)
- [80.lv: Approaches to real-time foam rendering](https://80.lv/articles/breakdown-back-approaches-to-realtime-foam-rendering/)
- [Roblox Creator Docs: Create waterfalls with VFX](https://create.roblox.com/docs/tutorials/use-case-tutorials/vfx/create-waterfalls)
