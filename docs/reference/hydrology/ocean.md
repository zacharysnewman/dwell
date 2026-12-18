# The ocean

## How it works

The ocean holds ~97 % of Earth's water and is where rivers end and most evaporation begins. Its **level** is the base
every river drains to; it rises and falls with tides, storms (surge), and over millennia with ice ages. It is **salty**
(dissolved salts carried in by rivers and concentrated by evaporation), and salinity rises where evaporation beats rain
and falls near river mouths, ice melt and rainy belts.

- **Currents:** surface currents are driven mainly by wind; Earth's rotation turns the water's net transport ~90° to
  the wind (Ekman: right in the northern hemisphere, left in the southern), giving the great gyres. Deep water moves in
  the slow **thermohaline circulation**, driven by density (cold and salty sinks, at high latitudes), carrying ~10¹⁵ W
  of heat poleward. A sea-surface slope of one part in a million drives a ~10 cm/s current at mid-latitudes.
- **Waves:** made by wind; their height grows with wind speed, how long it blows (duration) and over how far
  (**fetch**) *(textbook)*; long waves travel at nearly the wind's speed. In shallow water they slow, steepen and
  break; they erode cliffs and move sand along beaches (longshore drift).
- **Coasts:** estuaries (rivers meeting the tide, fresh over salt), deltas, beaches, salt marshes, cliffs.
- Fresh groundwater seeps into the sea along coasts; seawater pushes into over-pumped coastal aquifers.

## Numbers

- *(textbook)* Mean salinity ~35 g/kg (3.5 %); seawater freezes at about −1.9 °C; density ~1025 kg/m³.
- *(textbook)* Fully developed seas: ~1–2 m waves for a 20 km/h wind, ~6–8 m for 50 km/h, 15+ m for storms over long
  fetches.
- *(textbook)* Surface currents typically 0.1–1 m/s; the Gulf Stream up to ~2 m/s.

## Connects to

Receives [rivers](rivers.md) and groundwater ([aquifers](aquifers.md)); feeds [evaporation](evaporation.md) and so
[clouds](clouds.md) and [rain](rain.md); raised and lowered by [tides](tides.md); shapes coasts by
[erosion and deposition](erosion-and-deposition.md).

## In Dwell now

- A sea level per face (`dwell_protocol::world::SEA_LEVEL_M`); generated sea water held at its level (the near grid's
  held water, the far water's sea cells take what reaches them: `FarGrid::sea`, `taken`).
- No salinity, currents, waves (beyond the shader's look) or tides.

## Game notes

The sea as a fixed-level sink is enough for rivers. Visible extras, in order of cost: wave look by wind (shader),
tides (a level that moves, below), currents near the coast, salt (drinkability, freezing point).

## Sources

- [Wikipedia: thermohaline circulation](https://en.wikipedia.org/wiki/Thermohaline_circulation)
- [Descriptive Physical Oceanography, chapter 7](https://booksite.elsevier.com/DPO/chapter7.php)
- [LibreTexts (AMS Ocean Sciences): thermohaline circulation](https://geo.libretexts.org/Courses/American_Meteorological_Society/Introduction_to_Ocean_Sciences_(Segar)/08%3A_Ocean_Circulation/8.13%3A_Thermohaline_Circulation)
- [Stewart: Introduction to Physical Oceanography (PDF)](https://www.uv.es/hegigui/Kasper/por%20Robert%20H%20Stewart.pdf)
