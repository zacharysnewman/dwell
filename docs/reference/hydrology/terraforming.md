# Terraforming (planetary and landscape scale)

Two senses: **planetary** terraforming (making a whole world habitable) and, in games, **landscape** terraforming
(reshaping land: terraces, earthworks, dams, canals, flooding or draining valleys).

## How it works: planets

- **Definitions** (Martyn Fogg, *Terraforming: Engineering Planetary Environments*, 1995): **planetary engineering**
  is using technology to change a planet's global properties; **terraforming** is the narrower aim of making an
  off-Earth environment able to support life as we know it; **ecopoiesis** (coined by Robert Haynes) is building a
  self-sustaining ecosystem on a lifeless world, an early stage. There is no officially agreed definition.
- **History:** Carl Sagan proposed engineering Venus in 1961 (Science); NASA studied "planetary ecosynthesis" in 1976;
  "terraforming" became standard after Christopher McKay's 1982 paper on Mars.
- **Mars,** the usual candidate, once had a thicker atmosphere and abundant water, lost over hundreds of millions of
  years. Problems: little light, low gravity, a thin unbreathable atmosphere. Ideas: warm it to release CO₂ from polar
  ice and regolith (perhaps 30–60 kPa if all released; later studies doubt there is that much accessible), add strong
  greenhouse gases (Lovelock 1984 proposed CFCs). The south polar water ice would make a global ocean 5–11 m deep if
  melted. Everything is hypothetical and slow (centuries to millennia).

## How it works: landscapes

- **Terraces** turn slopes into level steps that slow run-off and let water soak in; built for thousands of years (the
  Andes, Machu Picchu; Morocco's 16th–17th century terraces; the Philippine Cordillera rice terraces, UNESCO 1995).
  A global synthesis finds erosion control is their strongest effect, ahead of run-off reduction, more biomass and soil
  water recharge (effect sizes uncertain). Badly designed or abandoned terraces can lose 1–5× more soil and water than
  well-kept ones; abandonment is growing.
- **Paddies:** bunded, level fields kept flooded; a staircase of them passes water down a slope.
- Dams flood valleys into [reservoirs](reservoirs.md); drainage dries marshes; canals move rivers
  ([aqueducts](aqueducts.md), [channels](channels.md)); polders reclaim land from the sea behind dykes.

## Connects to

Landscape terraforming changes every water path: [soil and infiltration](soil-and-infiltration.md),
[erosion](erosion-and-deposition.md), [watersheds](watersheds.md) (diversions move water between basins),
[groundwater](groundwater.md) (drainage lowers it, ponds raise it). Planetary terraforming is the whole
[water cycle](water-cycle.md) built from scratch.

## In Dwell now

Players reshape land freely in blocks (place, break, brushes, structures) and water responds at 1 m resolution near
them. Large-scale reshaping meets the LOD limit (WATER_SURFACE_GRID.md §2h: the far water can't hold features narrower
than 32 m losslessly). The moon and sun grids (MOON_WORLD.md) are other worlds, not terraformed ones.

## Game notes

For a water sandbox, "terraforming" is earthworks at scale: the world's water must answer them faithfully (terraces
holding water, valleys flooding behind dams, drained marshes drying), and keep answering when the player walks away,
which is exactly the lossless-LOD requirement.

## Sources

- [Wikipedia: planetary engineering](https://Www.wikipedia.org/wiki/Planetary_engineering)
- [Wikipedia: terraforming of Mars](https://www.wikipedia.org/wiki/Terraforming_of_Mars)
- [Wikipedia: ecopoiesis](https://Www.Wikipedia.org/wiki/Ecopoiesis)
- [arXiv 2026: sustained modification of Mars](https://arxiv.org/html/2603.00402v1)
- [University of Maryland ASTR 380: terraforming lecture (PDF)](https://www.astro.umd.edu/~miller/teaching/astr380f09/lecture27.pdf)
- [MicrobeWiki: terraforming](https://microbewiki.kenyon.edu/index.php/Terraforming)
- [Wikipedia: terrace (earthworks)](https://en.wikipedia.com/wiki/Terraced)
- [CORE: global synthesis of terracing effects (PDF)](https://core.ac.uk/download/77948003.pdf)
- [EU wiki: landscape features and soil erosion (PDF)](https://wikis.ec.europa.eu/download/attachments/44158404/Landscape%20features_Soil%20erosion_22.pdf?api=v2)
- [Advantages and disadvantages of terracing: a review (ISWCR 2021)](https://ui.adsabs.harvard.edu/abs/2021ISWCR...9..344D/abstract)
- [Pirineos: terrace abandonment](https://pirineos.revistas.csic.es/index.php/pirineos/article/view/302/425)
- [PreventionWeb: terracing](https://www.preventionweb.net/quick/104688)
- [MasterClass: terrace farming](https://www.masterclass.com/articles/terrace-farming)
