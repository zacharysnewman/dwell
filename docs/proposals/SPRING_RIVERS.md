# Rivers from springs only (proposal)

> **Status: proposal, not adopted** (owner, 2026-12-12). Written for the owner to read before "go". It
> starts from G1 ([WATER_SURFACE_GRID.md](../WATER_SURFACE_GRID.md) §"G1", decided 2026-12-03) and marks
> where the owner's answers of 2026-12-12 change it. The answers, in the owner's words, are in
> [WORK_QUEUE.md](../WORK_QUEUE.md) "The moon rolled back; the planet the default again", item 2.

## 1. The owner's intent

"One change I'm planning quickly after that version is disabling invisible rain, when we implement again, it'll be
visible. Removing the harsh river banks. Starting with just springs as headwaters." Then, one question at a time:

| Asked | Answer |
| --- | --- |
| Which invisible rain | **Both**: no rain at creation (it no longer sizes rivers) and no run-time top-up of river columns |
| Which banks | **All of it**: no valley cut, no levees, no lake rims |
| Where river water comes from | **Springs only**; with the pre-pass offered: **both, as a world option** (below) |
| Where springs go | **At today's river heads**, each sized to the river it fed |
| The sea and generated lakes | **No lakes**; the sea: "no oceans either", then "Let's fill up the seas then for now" |
| The world's edge | "an edge of bedrock around the world up to "sea level"" |

**Owner should see:** a new world with no water from unseen rain; every river starting at a visible spring and
running on natural ground (no cut banks), spilling where the ground beside it is lower; the seas full to sea level
inside a bedrock rim; and, with the dry-start option, springs on dry ground whose rivers grow in front of the player.

## 2. What changes from G1

| | G1 (2026-12-03) | This proposal |
| --- | --- | --- |
| Sources | springs at river heads **and** where a river's flow grows (tributary inflow, rain on its course) | springs at **heads only**; a river carries what its springs give, plus its tributaries' |
| Rain | none at run time ("rain everywhere later") | none at all: the map's rain only **chooses the heads**, it adds no water |
| River courses | the map's carved channels, banks and levees | **no carving at all**: no channel, valley or levee; water finds its way over the natural ground |
| Lakes | generated (the map's priority-flood lakes) | **not generated**; a lake forms only where a river pools |
| Sea | a held level | **generated full** to sea level, held in by the **bedrock rim** |
| Creation | fill-and-spill (one pass, seconds), then the live settle | the same pass from the head springs (**"rivers ready"**, the default), or **"dry start"**: springs only |

What is kept from G1: the fill-and-spill pass and its time budget (under a minute, shown), the live water's law
(the same grid, sleep and wake), storing the fill as a pure function of the seed (only changed chunks saved), and the
springs' panel in creative.

## 3. Data

- `shared/worldgen/hydrology.json`: `rain` stays as the **placement** model only (the runoff that finds the heads);
  a new `springs` block: which heads get one (`minDischarge`, today's `headwaters` threshold), how a spring's rate
  comes from the head's discharge (`rateFromDischarge`: a factor, so a spring gives the river it used to feed at its
  head; downstream growth then comes only from tributaries), its radius.
- `shared/worldgen/terrain.json`: `rivers`' valley and levee keys and `lakes`' rims removed or zeroed (one change,
  the generator then carves nothing); a new `rim`: `material` (`dwell:bedrock`), `widthM`, top at sea level.
- World settings (ADR 0054): `waterStart` = `ready` (default) | `dry`, chosen in New world → More options; saved
  with the world.

## 4. Engine

1. **Heads.** The map's hydrology runs as today (rain → runoff → discharge) but only to list river heads and their
   discharge. No channel geometry is kept.
2. **Springs.** One `Source` per head (today's scene `Source`: point, radius, rate), generated from the seed, never
   saved. The rest layer (the per-column implicit spring) is removed for rivers.
3. **Terrain.** The generator stops carving channels, valleys, levees and lake shores. The sea floor stays as
   generated; a bedrock rim at the disc's edge rises to sea level.
4. **Creation, `ready`.** The fill-and-spill routes each spring's flow downhill over the natural ground and sets
   the levels it stands at (pooling where it must, spilling over low ground), in one pass. The sea is filled to sea
   level. Play starts; the live water settles the rest near players.
5. **Creation, `dry`.** Only the sea is filled. Springs run from the first tick; rivers grow live, only where
   terrain is loaded (water never spreads into unloaded world), fast-forwarded elsewhere as today.

## 5. Budgets

- Creation (`ready`): under a minute natively and in the browser (G1's target), stages shown.
- Run time: the springs are a handful of sources instead of a supply in every river column; to measure.
- `dry` start: how long seed 0's spawn river takes to reach the sea at real time; to measure (it may be hours).

## 6. Both faces, compatibility, networking

- Both faces: heads, springs, the fill and the rim per face, face-local; tests through `both_faces!`.
- **A new compatibility line** (0.79): the terrain a seed generates changes (no carving, the rim, no lakes).
- Networking: springs are server-side; clients see only the water. `waterStart` is a world setting sent at join.

## 7. Tests

- No river column has a run-time supply; water enters only at springs (red on today's rest layer).
- Every river's water traces back to a spring.
- No generated lake; the sea is full to sea level and the rim holds it (both faces).
- The terrain beside a river is the natural ground (no column cut or raised for a channel, valley or levee).
- `dry`: at creation only the sea is water; after N seconds the spawn's spring has a stream.

## 8. Open questions

1. A spring's rate: the discharge the head had (small creeks), or the whole river's discharge at its mouth (so a
   river reaches its old size without rain)? The first makes most rivers small; the second makes the heads gush.
2. Spill: with no banks, a river crossing flat ground will spread wide and shallow. Acceptable, or should the
   pre-pass let a river cut a minimal bed where it would otherwise sheet out?
3. The rim's width (one cell or several metres) and whether it shows above the sea floor near the coast.
4. Visible rain later: its own design (clouds, falling rain, rain adding water) when the owner asks.
