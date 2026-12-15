# Risks and tech debt

The register of what could bite: systems that are prototypes or slated for replacement, known failures we
live with, and docs that lag the code. Arc42's "risks and technical debt" section, kept in one place. Add
an entry when you knowingly leave debt behind; remove it in the change that pays it off. Open bugs the
owner reported live in [`BUGS.md`](BUGS.md); this file links to them rather than repeating them.

## 1. Prototype and replaceable systems

| System | State | Why it is debt | Replaced by / plan |
| --- | --- | --- | --- |
| All current blocks, ores and the terrain style | Prototype placeholders | Exercise the systems; not Dwell's content design ([ARCHITECTURE.md](ARCHITECTURE.md) §6.1, CLAUDE.md "Content is prototype") | The real block set and world style, through the same data files |
| Tier 2 cosmetic debris | Planned, not built | The client-only debris world is drawn in §1.3 but does not exist | Phase 21 ([IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md)) |
| Collapse pipeline (awakening, clustering, sleep, re-bake) | Built for felling only | General structural collapses still treat the grid as static | [ARCHITECTURE.md](ARCHITECTURE.md) §7.1–7.3 |
| Interim island layout (`dwell-worldgen` `island.rs`) | Kept for what still reads it | Replaced as the world's layout by the terrain definition's | [ARCHITECTURE.md](ARCHITECTURE.md) §6.3 |
| Water: generation fill, pools, the rest of the data | Planned | The runtime grid is built; generated water is not yet filled by it | [WATER_SURFACE_GRID.md](WATER_SURFACE_GRID.md) G1, G2b, G4 |
| The Riemann water law (ADR 0081) | The near water's default since 0.79.17 | A flood takes ~1.4× the steps (it lets water run faster); the map rivers' carried flow (`px`, `pz`, `flow`) is still the inertial law's (the drawn-river dam test pinned to it), though no world draws rivers since 0.79 | [proposals/RIEMANN_WATER.md](proposals/RIEMANN_WATER.md) §6; remove the drawn-river machinery |
| Ground water (GROUND_WATER.md) | Built in loaded areas (0.79.22) | A column's soil is not saved and not handed to or from its far cell (a loaded area starts dry, its soaking lost when it unloads); prototype soil values | [GROUND_WATER.md](GROUND_WATER.md) |
| Lava's look | Not drawn | Lava simulates on the server but has no look | [ARCHITECTURE.md](ARCHITECTURE.md) §6.8 |
| Far ecology's look | Not drawn far away or in local worlds | Herds exist as data only away from players | [ECOLOGY.md](ECOLOGY.md) §7 |
| Superseded design docs kept for history | `ADAPTIVE_BLOCKS.md`, `WATER_FLOW.md`, `WORLD_GENERATION.md` (largely), `FIX_SPEC_LOD_SKY_FLIP.md` | Readers can mistake them for current design | Each says so at its top; candidates for `docs/archive/` |

- **Carving tests parked (0.79):** rivers and lakes are no longer carved (`terrain.json` `rivers.carve`, `lakes.carve`
  0; docs/proposals/SPRING_RIVERS.md), so the 24 tests of the carving (18 in dwell-worldgen, 5 of seed 0's generated rivers in dwell-sim tests/water.rs, the LOD map's river in dwell-client tests/lod_map.rs) (river beds, valleys, levees, banks, lake
  shores, cliffs kept off rivers, a river added by data) are `#[ignore]`d with that reason. The carving code stays,
  switched off by data; turning it back on means running them again. Remove the code and its tests once springs and
  erosion carve rivers instead.

## 2. Documentation debt

| Debt | Where | Plan |
| --- | --- | --- |
| History inline in the architecture's prose | `ARCHITECTURE.md`: "Built (Phase N)", version numbers and owner quotes inside the description, e.g. §5's `ui/` row (one table cell of several thousand words) | Headings carry status only since 2026-12-03; rewrite section by section when it is next touched, moving the history to its ADR |
| Design docs not yet in the template | Every design doc older than [`templates/DESIGN_DOC.md`](templates/DESIGN_DOC.md) | Move a doc to the template when it is next changed substantially |
| Budgets only partly indexed | [`BUDGETS.md`](BUDGETS.md) lists the budgets found in code and data on 2026-12-03 | Add a budget to `shared/budgets/budgets.json` whenever one is added or found |

## 3. Known CI failures (e2e, not caused by feature work)


Since 0.76 (owner, 2026-11-23) the e2e tests below that fail only under CI's software renderer end their titles in
`@gpu`: CI leaves them out (`grepInvert` in `client/playwright.config.ts`), a local run on the GPU runs them. Run the
tagged ones locally before a merge that touches their area, and tag (or untag) a test in this list and in its title together.
`play.spec`'s "local mode streams terrain" joined them (it passes on a GPU, 2026-11-24); `characters.spec`'s "another
client sees your body walk…" was a real timing bug (its arms check waited 5 s; fixed), not a CI-only one.

Check these before chasing an e2e failure:

- `e2e/touch.spec.ts` "touch controls: stick, look, and jump": the jump peak has read short of the
  0.5 m bar on CI, three causes so far. (1) Before 0.15.3 the client caught up at most 250 ms a
  frame; at CI's 440–810 ms frames it dropped time and the starved server flew and landed the held
  jump (0.1123 m, one tick; fixed by `MAX_TICKS_PER_FRAME` 60, `game_local.rs`
  `a_device_at_under_two_frames_a_second_…`). (2) The test read the drawn position, which at
  300–800 ms frames can miss the whole ~0.7 s arc (0, 0.11 or 0.22 m in half of six CI runs); it
  now reads the controller's tick trace (`__dwell.ticks()`). (3) On the generated terrain CI drew
  the page at ~1 fps by the jump (0.8–1.7 s frames), so a frame past the 1 s catch-up still lost
  it; the test now uses `?world=flat`. The failure message prints ticks/s and the frame p50/max: a
  max over 1 s during the jump means the page is dropping time again, not a controller bug.
- CI's software renderer draws the e2e pages at ~5 fps. That is why `play.spec.ts`'s two-client
  test snapped (fixed 2026-10-15: a client that dropped time predicted fewer ticks than the
  server's 60 Hz). A page that predicts far fewer than 60 ticks a second is the first thing to
  check when prediction misbehaves only on CI.
- Locally on a Mac, the suite's SwiftShader flags run the pages at ~3 fps, slower than CI. Then
  the native-server and friend tests (`edit` ×2, `friend`, `join:30`, `lobby`, `play` two-client)
  time out waiting for terrain or a join, and they pass on CI. To check those locally, run with
  the real GPU: a copy of `playwright.config.ts` without the four SwiftShader flags.
- Main's e2e shard 1 (`edit.spec` two-client tests, `friend.spec`) timed out from 0.11.10 to
  0.11.19, waiting for terrain or for the walker to move. The cause was not one change: the
  suite is frame-bound on SwiftShader, every test there ran about 2x slower, and the same commit
  passed on one runner and failed on another (bisect PRs #105–#107). Fixed 2026-10-16: a CPU
  adapter now draws the cheapest tier of everything (`render/mod.rs`: `samples_for`,
  `clouds_for`, `water_for`, `stars_for`, `motion_blur_for`, and `pixel_ratio_for`, which halves
  the drawing buffer), and shard 1 went from 8m43s failing to 3m58s passing. A new per-pixel
  visual needs its CPU-adapter tier too. If shard 1 slows again, compare its per-test times with
  that run before widening a timeout.
- `e2e/characters.spec.ts` (shard 1) failed on 4 of 6 main runs from 0.22.3 to 0.22.12, at a different
  role each time (`Expected "slide"/"idle"/"jump"`, `Received "sprint"/"crouch"/"idle"`). Not a
  controller bug: on the suite's generated terrain A ran +X for as long as the slow page took to
  see each role, and with the slower frames it reached the trees ~30 m out, where a trunk stopped
  the slide and leaves 1.5 m up held it crouched (a crouched body's arms read `idle`). Fixed
  2026-10-20: the spec runs its own flat-world server (`--generator 0`). A test that moves a player
  far should not depend on the suite world's terrain.
- `e2e/buildDrag.spec.ts`'s tower tests (towering and both bridging tests, which tower first; shards 1
  and 4) fall a piece or two short (34–35 m of 36) under the software renderer (BUGS.md #30, open: the
  tower part). The rest of the spec passes there since the held Place's pace went by the clock; they
  pass on a real GPU; not caused by other work.
- `e2e/play.spec.ts`'s "two clients on a native server see each other move" (shard 3) times out
  waiting for page B's terrain on CI since 0.49.4 (BUGS.md #34, open); it passes locally on a GPU.
- On the software renderer the page draws nothing for 3–5 s just after `terrainReady` (BUGS.md #49):
  a spec that moves the player, times the screen or clicks the menu right after the join first awaits
  `untilTicking` (`e2e/ticking.ts`). A new spec of that kind needs it too; a move of 0 m on CI is this.
- The hotbar has 6 slots in both modes since 0.52.23 (`shared/inventory/inventory.json` `hotbarSlots`);
  `e2e/edit.spec.ts` puts every item of `shared/items/items.json` on it with `d.pick` (tools place
  nothing and are skipped), so it follows the items by itself; update its count of 6 if `hotbarSlots` changes.
- Main's e2e failed from 0.28.x to 0.37.1 (fixed 0.37.2). Part was specs left behind by features:
  1 m hotbar blocks (two cells), leaves falling when no log holds them, flight capped at level
  11, new settings values. The rest were timeouts waiting for the generated terrain. The cliffs,
  the default terrain since 0.35.0, made generation ~4x slower natively (245 chunks: 121 → 476 ms).
  The spawn search took 6.6 s and now takes 1.2 s: it pre-checks patches on the pre-cliff ground.
  If a terrain wait times out again, time `generator_for`/`spawn_point_for` natively against the
  last green commit before widening the timeout.

- `e2e/spawn.spec.ts`'s reopen test and `e2e/settings.spec.ts` (shard 4) fail on CI after a
  `page.reload()` of a local world (BUGS.md #51, open); they pass on a real GPU.
- Since 0.50.32 the e2e suite retries a failed test twice on CI (`retries` in `playwright.config.ts`):
  the software renderer's stall after a join (BUGS.md #49) made tests fail by timing alone. A test
  that passes on a retry is reported "flaky"; check those against #49 before chasing a bug.
