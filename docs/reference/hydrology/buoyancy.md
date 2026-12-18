# Buoyancy

## How it works

**Archimedes' principle:** a body in a fluid is pushed up by a force equal to the weight of the fluid it displaces,
acting upward through the centroid of the displaced volume (the **centre of buoyancy**). A body floats when it can
displace its own weight before it is fully under: a ship's displacement = its underwater volume × the water's density
= its weight. So what floats is set by **average density** against the fluid's: wood (~500–700 kg/m³) floats in water
(1000), with that share of it under; iron sinks unless shaped into a hull that encloses air.

**Stability:** a floating body tilts; its centre of buoyancy shifts to the lower side. The point where the new line of
buoyancy crosses the body's centreline is the **metacentre** M; the height **GM** of M above the centre of gravity G
(the metacentric height) decides it: M above G and the body rights itself (stable), below and it capsizes. Ballast
(weight low), a wide beam (buoyancy moves far as it tilts) and low cargo raise stability; a tall, narrow, top-heavy
body rolls over. Stably floating bodies (ducks, ships, dumplings) mostly have G directly above the centre of buoyancy.

**Ice floats** because water expands as it freezes: ice is ~917 kg/m³, so ~90 % of an iceberg is under fresh water
(~89 % in sea water) *(textbook)*; lakes freeze from the top down, which keeps them liquid beneath.

**In air** buoyancy drives weather: warm, moist air is less dense than its surroundings and rises (convection,
[clouds](clouds.md), [storms](storms.md)); salty, cold water sinks (the [ocean](ocean.md)'s thermohaline circulation).

## Numbers

- *(textbook)* Densities (kg/m³): fresh water 1000 (max at 4 °C); sea water ~1025; ice ~917; oak ~750; pine ~500;
  cork ~240; brick ~1900; granite ~2700; iron ~7870; air ~1.2 at sea level.
- *(textbook)* A body floats with (its density ÷ the fluid's) of its volume submerged.

## Connects to

Moves water in the [ocean](ocean.md) and [lakes](lakes.md) (stratification), air in [clouds](clouds.md),
[weather systems](weather-systems.md) and [storms](storms.md); makes ice float on [lakes](lakes.md) and the sea
([snow and glaciers](snow-and-glaciers.md)).

## In Dwell now

- Bodies float (BUILT_BODIES.md §6, 0.41.2): each cell of a moving body is pushed up by water density × gravity × its
  volume × the share of it under water, at its centre, so a raft rights itself and a heavy end sinks first; drag by the
  submerged share; a block floats if its `density` is under water's (logs 700, …).
- Players swim (PLAYER_CONTROLLER.md): buoyancy toward floating 70 % submerged.
- On face B buoyancy pushes along that face's up.

## Game notes

Per-cell buoyancy already gives realistic righting and capsizing; metacentric stability falls out of it. Missing pieces
that would show: ice (water freezing into floating blocks) and density differences in the water itself (salt, heat).

## Sources

- [MIT 13.012: hydrostatics and stability (PDF)](https://web.mit.edu/13.012/www/handouts/2003/Reading3.pdf)
- [Penn State ME 320: buoyancy and stability (PDF)](https://me.psu.edu/cimbala/me320/Lesson_Notes/Fluid_Mechanics_Lesson_03D.pdf)
- [Transport Canada TP 14609: stability](https://www.tc.gc.ca/eng/marinesafety/tp-tp14609-3-stability-180.htm)
- [Lautrup, Physics of Continuous Matter: buoyancy (PDF)](https://cns.gatech.edu/~predrag/courses/PHYS-4421-04/lautrup/7.6/buoyancy.pdf)
- [Wärtsilä encyclopedia: Archimedes' principle and ship equilibrium](https://www.wartsila.com/encyclopedia/term/archimedes-principle-and-ship-equilibrium)
- [McGill OSS: Archimedes](https://mcgill.ca/oss/node/9042)
