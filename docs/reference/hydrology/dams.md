# Dams (built by people)

## How it works

A dam holds water back to raise its level and store it ([reservoirs](reservoirs.md), [ponds](ponds.md)), divert it into
[channels](channels.md), make power, or control floods. Kinds:

- **Embankment dams,** the most common: **earthfill** (compacted earth, usually with a clay core or upstream facing and
  a cutoff into the foundation) or **rockfill**; broad, heavy, tolerant of weak foundations.
- **Gravity dams:** concrete or masonry whose weight and friction on the foundation resist the water's push.
- **Buttress dams:** a solid upstream face held up downstream by buttresses that carry the load to the foundation.
- **Arch dams:** thin curved walls that throw the load sideways into the valley sides (abutments); need strong rock.
- Small works: weirs (overflow dams that set a level), check dams, cofferdams (temporary), levees and dikes (banks
  along rivers or the sea).

Every dam needs a **spillway** to pass floods safely, and usually **outlets** (pipes or gates) to release water below
the crest.

**How dams fail:** overtopping, foundation defects and piping are the three main causes, at similar rates; the main
reason for overtopping is too small a spillway. A masonry dam can stand being overtopped fairly deep; an earth dam
overtopped usually fails (the water erodes the crest and down-face and cuts a breach). **Piping:** seepage fast enough
to carry soil away speeds up as it widens, a runaway that can destroy the dam (seepage causes roughly 40 % of
embankment and dike failures; Teton Dam, 1976). Failures often have several causes at once.

## Numbers

- As above (ICOLD-based reviews, NAP). *(textbook)* A breach of an earth dam typically opens over minutes to hours; the
  outflow peak can be many times the largest natural flood.

## Connects to

Make [reservoirs](reservoirs.md) and [ponds](ponds.md); feed [channels](channels.md) and
[aqueducts](aqueducts.md); trap sediment and change [erosion](erosion-and-deposition.md) downstream; raise
[groundwater](groundwater.md) round them by seepage; the human counterpart of [beaver dams](beaver-dams.md).

## In Dwell now

- Players build dams of any blocks; the water treats every solid as watertight: no seepage, piping or erosion, so a
  dam never fails unless broken by hand or explosives (EXPLOSIVES.md: blasts throw water and break blocks).
- The far water keeps a dam as a measured sill on its cell (`FarGrid::set_measured`), so a dam still holds water back
  when unloaded, as a cell-wide sill (WATER_SURFACE_GRID.md §2h for what that loses).
- Dam-break scenes for recordings (THEATER_MODE.md §6.3: `dam_break.json`).

## Game notes

Seepage by material (a dam of sand or dirt leaks, clay or stone doesn't) and overtopping erosion of earth dams are the
two behaviours that would make building dams a craft rather than a wall of any block.

## Sources

- [FEMA: dam awareness fact sheet (PDF)](https://fema.gov/sites/default/files/2020-08/fact-sheet_dam-awareness.pdf)
- [National Academies: safety of existing dams, ch. 3](https://www.nap.edu/read/289/chapter/3)
- [Virginia DCR: dams 101](https://www.dcr.virginia.gov/dam-safety-and-floodplains/ds-education-dams-101)
- [TCEQ: dam types and failure (PDF)](https://www.tceq.texas.gov/downloads/publications/gi/chapter-2-gi-357.pdf)
- [New Hampshire DES: dam fact sheet (PDF)](https://www.des.nh.gov/sites/g/files/ehbemt341/files/documents/2020-01/db-4.pdf)
- [Wiley: dam engineering excerpt (PDF)](https://catalogimages.wiley.com/images/db/pdf/9781118558515.excerpt.pdf)
- [Wikipedia: embankment dam](https://Www.wikipedia.org/wiki/Earth_dam)
- [The Constructor: common causes of dam failure](https://theconstructor.org/structures/common-causes-failures-dam-structures/20858/)
