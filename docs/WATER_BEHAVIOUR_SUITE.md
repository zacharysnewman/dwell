# Water behaviour suite: how water should behave, as scenarios with expected results

**Status:** built (2026-12-18): the runner, the scene vocabulary and the 15 first-pass scenarios; the in-game live
checks panel not yet. First run on today's water: 55 of 102 checks pass (BUGS.md #266). Part 0 of [WATERSHED.md](WATERSHED.md): comes before the rain work and
everything after it. Work queue: the watershed item ("water behaviour suite").

## 1. The owner's intent

- Owner, 2026-12-18: "Before we proceed with [rain] should we just work with water as a thing first to get how it
  should behave nailed down with dump tests, flow tests, multilayer flow tests (aquaduct over river), absorption into
  the ground, flowing etc first?" (Corrected: "I said "rivers" I meant before we proceed with "rain".")
- Owner, 2026-12-18: "anything in water currently is up for debate and rework". The suite judges the water by what it
  should do, not by what today's code does. Whatever fails is reworked.
- **Owner should see:** a list of water scenarios, each with what should happen. A native run says which pass and which
  fail on today's water, and any one opens in game with debug water to watch it.
- Answers (one at a time, WORK_QUEUE):
  - **Q1, first pass:** dump and settle, flow downhill, multilayer flow, soak and run-off. "Water should not soak into
    rock at all."
  - **Q2, where:** a data file plus a viewer. Each scenario is an entry, native tests run them all, and any one opens in
    game. New scenarios are new entries.
  - **Q3, expected results:** rules plus real numbers. Hard rules always hold, and timings fall within ranges from the
    [hydrology reference](reference/hydrology/README.md).
  - **Q4, detail:** near plus handover. Each scenario runs near, then the player walks away and comes back, and the
    water must end the same with nothing lost ([WATER_SURFACE_GRID.md §2h](WATER_SURFACE_GRID.md)).
- Extendable: more scenarios (data entries), more checks (a small fixed set in code) and new terrain or structure kinds
  (the scene vocabulary).

## 2. Data

- **Scenarios are scenes** ([THEATER_MODE.md §6.3](THEATER_MODE.md)): `shared/water/scenarios/<name>.json` uses the
  scene format (terrain, structures, water, springs, sinks, events), plus an `expect` block. The scene parser
  validates them, and `cargo test -p dwell-sim scene` parses every file.
- **New scene vocabulary the first pass needs:**
  - `pour` events: a volume (m³) or a rate (m³/s) for a time, at a point.
  - Terrain kinds `box` (a pit or basin of given walls and floor), `slope` (a ramp, stairs, a ledge) and `columns`
    (an explicit list of blocks, for odd cases).
  - The ground material per scenario: dirt, sand, rock and so on.
- **`expect`:** a list of checks, each with its time window. The fixed vocabulary:
  - `conserved`: the water and soil water, plus what sinks took and minus what springs and pours added, equals the
    start to within `tolM3` (default 1e-6 of the total), at every check time.
  - `level`: the standing water in a region is flat to within `bandM` (it has settled level).
  - `asleep`: every chunk in a region is asleep by time T (it settled and stopped).
  - `at`: the water depth or volume in a region lies in a range (where it ended up).
  - `dry`: a region holds no standing water (above `minDepthM`). Used for slopes and ledges, bug #265.
  - `soil`: a region's soil water lies in a range. On rock it must be 0 (owner: "Water should not soak into rock at
    all").
  - `speed`: the flow at a point or across a line lies in a range (m/s or m³/s).
  - `handover`: walk the player out past the near grid's reach for a time, then back. Afterwards `conserved` still
    holds and every `at` and `level` check still passes.
- **Real numbers** (Q3) come from the reference, each noted in the scenario's `$comment` with the page it comes from:
  - soak rates from the soil table (`shared/fluids/flow.json` `soils`, [soil](reference/hydrology/soil-and-infiltration.md));
  - flow speeds by Manning's law on the slope and depth ([channels](reference/hydrology/channels.md));
  - a free fall's speed from √(2gh) ([waterfalls](reference/hydrology/waterfalls.md)).

## 3. The first pass (Q1)

**Dump and settle**
- 1 m³ into a 4 × 4 m pit: settles level at 6.25 cm, every drop kept, asleep within a set time.
- 10 m³ onto flat rock: spreads to a thin sheet, stays conserved, and comes to rest.
- A basin with a 1 m gap: drains through the gap to the level of the gap's floor, and no lower.

**Flow downhill**
- Water on a 1-in-2 slope: runs to the foot, and the slope stays dry, with no standing water on any step or ledge.
- A cliff with ledges, the bug #265 repro: run-off reaches the bottom, and the ledges are dry once the flow stops.
- Stairs of 1 m steps: each step drains, with falls between them.
- A channel at a known slope and depth: speed within the Manning range.

**Multilayer flow**
- An aqueduct trough over a river channel (`dam_playground_aqueduct.json`'s layout): both flow at once, the trough's
  water stays in the trough, the river runs under it, and neither loses or gains water.
- A pipe through a dam, below a reservoir: water flows through the pipe while the reservoir stays above it.
- A channel above a cave: the cave stays dry unless the channel's floor is opened.
- Known today: the grid holds one surface per column (BUGS.md #248), so these are expected to fail at first.

**Soak and run-off**
- Water standing on dirt: soaks at 20 mm/h until the 40 mm capacity is full, then stands.
- The same on sand: 120 mm/h and 25 mm.
- The same on rock: nothing soaks in, ever.
- Rain faster than the soak rate on a dirt slope: the excess runs off downhill, and the soil fills to capacity.
- Drying: soil and thin standing water evaporate at the set rate, in every loaded column (bug #265's gap).

Every scenario also runs `handover` (Q4).

## 4. Engine

- **The runner** (`dwell-sim` `tests/water_behaviour.rs`): **the water alone** (owner: "No need to run/test parts of
  the game that aren't being tested"; "2 minutes max"): each scenario built into a small flat world of its own (only
  the chunks it touches) and run on `Water` directly in 0.25 s water ticks, with no server, players, physics or
  networking. Pours are springs switched on and off; the walk-away is the water told the scenario's chunks are
  unloaded (`Water::away`) and then loaded again. The whole suite runs in ~4 s; a scenario over 120 s fails the run.
  The output is one table, scenario × check, with what was measured, a totals line and each scenario's time, saved
  to `target/water-behaviour/run-<time>.txt` and `latest.txt` (owner: "Record test runs and share here").
- **In game:** the scene's `pour` event runs as a spring the server stops after `forS`, and `Server::set_water_away`
  holds chunks away from the water as the runner does.
- **Running it:** `cargo test -p dwell-sim --release --test water_behaviour -- --nocapture` runs all;
  `DWELL_WATER_ONLY=dump,soak` runs the scenarios whose names hold one of those; `DWELL_WATER_STRICT=1` makes every check
  binding (a failing check fails the run). Today's water fails many, so by default the run reports and passes.
- **The viewer:** any scenario opens in game through the scene builder (`__dwell.scene('build', …)`, or a playground
  entry in New world). Debug water is on by default, and the checks run live in a small panel.
- **Today's water first:** the first run records which checks fail. That list decides what gets reworked, and the
  failing checks go into BUGS.md as bugs.
- **Simulations are pure data:** the runner reads the water's state and never draws.

## 5. Flow

Scenario file → scene parser → build natively (or in game) → run the water → at each check time, evaluate `expect` →
the pass/fail table (or the live panel).

## 6. Budgets

- The whole suite runs in under a minute natively (5-minute rule), using the shortest simulated times that prove each
  point.
- The in-game panel's checks run at most once a second.

## 7. Both faces, compatibility, tests

- Scenarios are face-local (the scene's `face`). The suite runs each on both faces (`both_faces!`).
- Data and tests only; no wire or save change.
- A fixture scenario added by data alone runs and reports.

## 8. Open questions (defaults meanwhile)

- Tolerance for timings against the real numbers. Default: within ±25 % of the figure, noted per scenario.
- The playground world. Default: none at first; scenarios open one at a time.
