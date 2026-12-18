# Storms

## How it works

**Thunderstorms** grow where warm, moist, unstable air is lifted (heating, fronts, hills). A single cell lives 30–60
minutes in three stages: **developing** (cumulus: an updraft builds a tower), **mature** (rain and hail fall, dragging
a downdraft beside the updraft; heaviest rain, lightning, gusts, hail), **dissipating** (the cold outflow cuts off the
warm, moist inflow and the updraft dies). Kinds: single cells, multicell clusters and squall lines (new cells keep
forming on the gust front), and **supercells**: rare, long-lived storms with a tilted, rotating updraft (a
**mesocyclone**) whose rain falls away from the updraft so the storm doesn't choke itself; they make the largest hail,
damaging winds and violent tornadoes.

**Tornadoes:** low-level wind shear makes horizontal spin that a supercell's updraft tilts upright; whether the
mesocyclone reaches down to the ground seems to depend on the interplay of the storm's forward- and rear-flank
downdrafts; not every storm in an ideal environment makes one, and why is not fully understood. Rated after the fact
by damage on the **Enhanced Fujita scale** (2007, refining Fujita's 1971 scale), 3-second gusts: EF0 65–85 mph,
EF1 86–110, EF2 111–135, EF3 136–165, EF4 166–200, EF5 over 200 *(EF4–5 textbook)*; weak (EF0–1), strong (EF2–3),
violent (EF4–5).

**Tropical cyclones** (hurricanes, typhoons): need sea surface temperatures of about 26.5 °C or more (through ~50 m
depth), low vertical wind shear (under ~10 m/s), enough Coriolis force (so almost never near the equator), unstable
moist air, and a pre-existing disturbance; necessary, not sufficient. Heat from evaporating sea water powers them; they
weaken over land or cool water. The **Saffir-Simpson** scale rates them 1–5 by peak 1-minute sustained wind at 10 m
(category 3+ is "major"); since 2009 a pure wind scale: it ignores **storm surge**, rain flooding and tornadoes, often
the deadliest parts.

**Winter storms:** a **blizzard** (NWS) is sustained wind or frequent gusts of 35 mph or more with falling or blowing
snow cutting visibility under a quarter mile for 3 hours or more; temperature and snowfall don't enter it (a ground
blizzard is blowing snow alone). Ice storms (freezing rain) and lake-effect snow are other kinds.

## Numbers

- As above; *(textbook)* a thunderstorm drops 10–50+ mm in under an hour; a hurricane 100–500 mm over days; storm
  surge several metres.

## Connects to

Built from [clouds](clouds.md) by [buoyancy](buoyancy.md) in [weather systems](weather-systems.md); bring heavy
[rain](rain.md), [hail](hail.md) and [snow](snow-and-glaciers.md); flash floods in small [watersheds](watersheds.md)
and [streams](streams-and-creeks.md); storm surge on the [ocean](ocean.md) and [bays](bays.md); erosion
([erosion and deposition](erosion-and-deposition.md)).

## In Dwell now

Storms are regions of high humidity in the weather field that drift on the game clock and rain or snow up to 60 mm/h
(`shared/weather/weather.json`). No convection, lightning, hail, wind gusts, tornadoes, hurricanes or surges.

## Game notes

The memorable storm features are cheap as data: a moving storm cell with a life cycle (build, peak, decay), a rain rate
peaking in the mature stage, gust fronts (wind), lightning and thunder (look and sound), hail in deep cells. Flash
floods then come for free from the water if rain reaches the ground (BUGS.md #265).

## Sources

- [NWS spotter guide: thunderstorm life cycle](https://www.weather.gov/spotterguide/life)
- [NWS spotter guide: storm types](https://www.weather.gov/spotterguide/types)
- [NOAA NSSL Severe Weather 101: thunderstorms](https://nssl.noaa.gov/education/svrwx101/thunderstorms/)
- [NOAA JetStream: thunderstorm types](https://www.noaa.gov/jetstream/tstrmtypes)
- [UCAR: how thunderstorms form](https://scied.ucar.edu/learning-zone/storms/how-thunderstorms-form)
- [NOAA JetStream: tornadoes](https://noaa.gov/jetstream/thunderstorms/thunderstorm-hazards-tornadoes)
- [NOAA: tornado FAQ](https://www.noaa.gov/tornado-faq)
- [SPC: the Enhanced Fujita scale](https://origin-east-www-spc.woc.noaa.gov/efscale)
- [National Geographic: tornadoes and the EF scale](https://education.nationalgeographic.org/resource/tornadoes-and-enhanced-fujita-scale)
- [NHC: the Saffir-Simpson hurricane wind scale](https://www.nhc.noaa.gov/aboutsshws.php)
- [NOAA AOML hurricane FAQ: how tropical cyclones form](https://www.aoml.noaa.gov/hrd/tcfaq/A15.html)
- [Penn State METEO 3: tropical cyclone ingredients](https://courses.ems.psu.edu/meteo3/book/export/html/2056)
- [Met Office: development of tropical cyclones](https://weather.metoffice.gov.uk/learn-about/weather/types-of-weather/hurricanes/development)
- [Wikipedia: tropical cyclogenesis](https://en.wikipedia.org/wiki/Tropical_cyclogenesis)
- [NWS glossary: blizzard](https://forecast.weather.gov/glossary.php?word=bliz)
- [NWS Detroit: winter weather definitions](https://www.weather.gov/dtx/winter_defs)
- [UCAR: blizzards](https://scied.ucar.edu/shortcontent/blizzards)
