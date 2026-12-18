# Weather systems

## How it works

Weather is the atmosphere sorting out uneven heating: air moves from high pressure toward low, turned by Earth's
rotation (Coriolis) so in the northern hemisphere winds circle **counter-clockwise round lows** and **clockwise round
highs** (the reverse in the south), crossing the isobars at an angle near the ground (friction).

- **Highs (anticyclones):** sinking air warms and dries: clear, calm, settled weather; cold clear nights, fog in
  valleys; can sit for days ("blocking").
- **Lows (cyclones):** rising air cools and condenses: cloud, rain, wind; fronts form round them.
- **Air masses:** huge bodies of air that took on the temperature and moisture of where they formed (maritime or
  continental; polar, tropical, arctic); they hold a region's weather for days to months, and most weather happens at
  their edges.
- **Fronts:** boundaries between air masses, named for the air that is advancing. **Cold front:** dense cold air wedges
  under warm air and lifts it sharply: a narrow band of showers and thunderstorms, a wind shift, then clearing and
  cooler. **Warm front:** warm air rides up over cold along a gentle slope: a wide area of stratiform cloud and steady
  rain or snow (or sleet), hours ahead of the front. **Stationary front:** neither advances. **Occluded front**
  *(textbook)*: the faster cold front catches the warm front, lifting the warm air off the ground; the low matures and
  starts to fill.
- **The mid-latitude cyclone** *(textbook, the Norwegian model)*: a wave on the polar front deepens into a low with a
  warm and cold front, occludes over a day or two, then decays; a family of them marches west to east, days apart.
- **The jet stream:** fast winds near the top of the troposphere (~9–12 km) along the strongest temperature contrast;
  its waves make troughs (where surface lows develop) and ridges (where highs sit), and it steers lows and air masses.
- **Global pattern** *(textbook)*: rising air at the equator (rainy tropics), sinking at ~30° (deserts), the westerlies
  in mid-latitudes, polar easterlies; monsoons where land heats more than sea season by season; sea and land breezes,
  mountain and valley winds daily.

## Numbers

- *(textbook)* Sea-level pressure ~1013 hPa; deep lows ~960–980 hPa (hurricanes under 920); strong highs ~1030–1050.
- *(textbook)* Fronts move ~20–50 km/h; a mid-latitude cyclone is ~1000–2000 km across and lives ~3–7 days.
- *(textbook)* Jet stream speeds ~100–300 km/h.

## Connects to

Lift air into [clouds](clouds.md) and [storms](storms.md), bring [rain](rain.md), [snow](snow-and-glaciers.md) and
[hail](hail.md); [mountains](mountains.md) block and lift them; driven by [buoyancy](buoyancy.md) and the
[ocean](ocean.md)'s heat; [evaporation](evaporation.md) feeds their moisture.

## In Dwell now

- The weather field (`dwell_look::weather_field`, CLOUDS.md §11): humidity drifting on the wind with upslope gain;
  **storms** over the climate map drifting on the game clock; rain or snow where humidity passes `rainFrom`; cloud
  cover eased between dry and rainy (`coverDry`, `coverRain`).
- No pressure, fronts or air masses: wind is not derived from pressure, and storms aren't lows with fronts.

## Game notes

A believable step up without a fluid simulation: storms as moving lows (rain band along a trailing cold front, wide
light rain ahead on the warm side, clearing behind), highs as dry spells; wind direction from the nearest systems.
Keep it data (shapes, speeds, rain rates) so it can be tuned.

## Sources

- [NWS Louisville: basic fronts](https://weather.gov/lmk/basic-fronts)
- [NOAA JetStream](https://www.noaa.gov/jetstream/info)
- [Colorado Climate Center: pressure systems, air masses and fronts (PDF)](https://climate.colostate.edu/pdfs/Pressure%20Systems%20Air%20Masses%20&%20Fronts_Colorado.pdf)
- [NOAA JetStream (archived): air masses](https://webarchive.library.unt.edu/eot2008/20090115204243/http:/www.srh.noaa.gov/jetstream/synoptic/airmass.htm)
- [NOAA Education (archived): weather systems and patterns](https://webarchive.library.unt.edu/web/20170119080059/http://www.education.noaa.gov/Weather_and_Atmosphere/Weather_Systems_and_Patterns.html)
- [UCAR MetEd: westerlies and the jet stream](https://meted.ucar.edu/ams/wim_2014/9a.html)
- [UBC ATSC 113: jet streams and mid-latitude weather](https://www.eoas.ubc.ca/courses/atsc113/sailing/met_concepts/09-met-winds/9b-jetstreams-mid-latitude/)
- [National Geographic: the jet stream](https://www.nationalgeographic.com/environment/weather/reference/jet-stream.html)
