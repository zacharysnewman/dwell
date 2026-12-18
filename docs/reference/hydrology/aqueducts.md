# Aqueducts and water works

## How it works

People move water by gravity in channels (aqueducts, canals, leats), by pressure in pipes (inverted siphons carry
water down and up across a valley), and lift it with wheels, screws, pumps and wells. The essential design problem of
a gravity aqueduct is the **grade**: steep enough to flow (and not silt up), gentle enough to arrive high at the
destination; bridges carry it over valleys and tunnels through ridges. Other works: **dams** (store water, raise its
level, release it steadily), **weirs** (set an upstream level, measure flow), **reservoirs and cisterns**, **wells**
(tap the water table: [aquifers](aquifers.md)), **qanats** (gently sloping tunnels bringing groundwater from a
mountain-foot aquifer to the surface), **mills** (use the fall), **irrigation** (spread water over fields, where much of
it evaporates).

## Numbers

- Roman Nîmes aqueduct (Pont du Gard): ~50 km from a spring at Uzès, 30,000–40,000 m³ a day by gravity; its average
  grade is about 24–34 cm per km (sources differ), steeper (0.67 m/km) in the upper part; the bridge section drops
  ~2.5 cm over 456 m (1 in ~18,000), and one winding stretch only 7 mm per 100 m.
- Surveyed with the chorobates (a long levelling table) and groma.
- *(textbook)* Open channels need some slope to keep moving water clean: modern canals often 0.1–0.5 m per km.

## Connects to

Draw from [springs](springs.md), [rivers](rivers.md), [lakes](lakes.md) and [aquifers](aquifers.md); cross
[watersheds](watersheds.md) (moving water between basins); dams make [lakes](lakes.md) and change [erosion](erosion-and-deposition.md)
downstream (sediment trapped).

## In Dwell now

- Players can build channels and dams in blocks; the water grid fills, spills and flows through them (a channel's
  slope and the Manning friction set its flow). The "aqueduct river" test scene with a real spring
  (WATER_SURFACE_GRID.md, owner 2026-11-30).
- No pipes, pumps, wells or siphons; water flows only on surfaces.

## Game notes

Gravity channels already work. Player water tools that stay true to the simulation: a sluice/gate block (opens or shuts
a face to flow), a pipe that carries water between two openings by head (a siphon is just a pipe), a pump that moves a
rate uphill at a cost, a well that draws from the groundwater store (if one exists). Each is a source/sink pair on the
water grid.

## Sources

- [Wikipedia: Pont du Gard](https://en.wikipedia.org/wiki/Pont_du_Gard)
- [Pont du Gard: the monument](https://pontdugard.fr/en/discover/monument)
- [Structurae: Pont du Gard](https://structurae.net/en/structures/pont-du-gard)
- [The Archaeologist: Roman aqueduct surveying](https://www.thearchaeologist.org/blog/roman-aqueducts-the-precision-surveying-behind-the-pont-du-gard)
- [USGS: ancient Roman aqueducts](https://www.usgs.gov/media/images/ancient-roman-aqueducts-are-still-standing-today)
