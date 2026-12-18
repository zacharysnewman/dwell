# Channels (natural and built)

## How it works

A channel is a conduit with a **free surface**: water open to the air, driven by gravity down its slope (unlike a pipe,
which flows full under pressure). Natural channels are rivers, streams and creeks; built ones are canals, ditches,
irrigation channels, flumes, millraces, gutters, culverts and partly full sewers. A channel is **prismatic** if its
cross-section and slope stay the same along it (most built ones) or not (natural ones).

- **Flow speed:** set by slope against roughness (Manning: v = R^(2/3) S^(1/2) / n). Roughness n: ~0.011–0.017 for
  metal, concrete and wood; ~0.025–0.033 for earth canals and smooth natural channels.
- **Froude number** Fr = v / √(g·depth) (inertia against gravity) sets the regime: **subcritical** (Fr < 1, deep and
  slow, mild slopes: waves can travel upstream, the downstream end controls the level), **supercritical** (Fr > 1,
  shallow and fast, steep slopes: the upstream end controls), **critical** (Fr = 1).
- **Hydraulic jump:** supercritical flow suddenly becoming subcritical, a standing wave of turbulent water (needs an
  upstream Fr above 1); engineered below spillways and gates to burn off energy, and in streams it aerates the water.
- **Controls:** weirs (a level over a crest gives the flow, Q ~ L·h^1.5), gates and sluices, drops and chutes.
- **Design:** a canal's slope is a balance: too gentle and it silts up and carries little; too steep and it scours its
  bed. Earth canals are lined (clay, stone, concrete) to stop seepage. Distribution: main canal → branches → field
  ditches, each a little lower.

## Numbers

- Manning n as above (Engineering ToolBox-style values quoted in the Wikipedia open-channel article).
- *(textbook)* Earth canals: ~0.3–1 m/s keeps them from both silting and scouring; slopes ~0.1–0.5 m per km.
- *(textbook)* Weir discharge: Q ≈ 1.7 × L × h^1.5 (m³/s; L crest length m, h head over the crest m) for a broad
  crest.

## Connects to

[Rivers](rivers.md) and [streams](streams-and-creeks.md) are natural channels; [aqueducts and water works](aqueducts.md)
are built ones; channels shape and are shaped by [erosion and deposition](erosion-and-deposition.md); feed
[reservoirs](reservoirs.md) and farms (see the permaculture and water conservation pages).

## In Dwell now

- The near water's law is open-channel flow: local-inertial shallow water with Manning friction (`flow.json`
  `manning` 0.03), no faster than critical (Fr ≤ 1 at a face), a weir coefficient (`weir` 1.7) for flow over edges.
  Built channels of blocks work at 1 m resolution.
- A channel narrower than a far cell (32 m) can't be represented at low LOD: the owner's lossless-LOD requirement
  (WATER_SURFACE_GRID.md §2h).

## Game notes

Players build channels to move water to farms and mills; what matters is that a channel keeps its water and flow when
unloaded (§2h), that slope sets speed visibly (arrows in debug water), and that gates and weirs are simple blocks with
clear rules.

## Sources

- [Wikipedia: open channel flow](https://www.wikipedia.com/wiki/Open_channel)
- [Wikipedia: hydraulic jump](https://en.wikipedia.com/wiki/Hydraulic_jump)
- [Tuttle (University of Denver): open-channel flow](https://mysite.du.edu/~etuttle/tech/opench.htm)
- [JoVE: hydraulic jumps](https://app.jove.com/v/10405/hydraulic-jumps)
- [Taylor & Francis: open-channel flow overview](https://taylorandfrancis.com/knowledge/Engineering_and_technology/Civil%2c_environmental_and_geotechnical_engineering/Open-channel_flow)
