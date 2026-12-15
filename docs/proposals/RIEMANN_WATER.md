# Riemann water: finite volumes for fast water

> Status: adopted (ADR 0081, owner 2026-12-13: "Adopt it"), being built in stages (§6); the game's water is the
> local-inertial law (`docs/WATER_SURFACE_GRID.md`, ADR 0060) until the last stage ships.

## 1. The owner's intent

The owner (2026-12-13), after the water's flood measurements (BUGS.md #259) and why fast water is capped at its wave
speed: "Ensure everything is pushed up for the latest version and then work on the Riemann solver." Earlier the same
day: "I like to consider carefully anything that 'slows' simulation speed (artificially spreading work across time)."

The current law (local inertial, Bates et al. 2010, with de Almeida's θ) leaves out the water's own momentum
travelling with it and caps every face's flow at critical (the water's wave speed). Water faster than its waves (a big
dam break, a chute) is held back, and where it gets near the cap the surface goes jagged: columns overfill and empty
in turn (the 64-block dam: thousands of columns jagged by 25 cm+ for 2–5 minutes).

## 2. The prototype

`crates/dwell-sim/src/watergrid_fv.rs` (`FvGrid`, not wired into the game): the shallow-water equations as finite
volumes. Each column holds its depth and momentum (`hu`, `hv`); each face's flux comes from an approximate Riemann
solver (HLL) over the two sides rebuilt to the face's higher bed (hydrostatic reconstruction, Audusse et al. 2004:
still water over steps stays still, no depth below zero); Manning friction, semi-implicit; reflective walls at the
grid's edges and against high ground. No speed cap. First order, scalar, dense.

Tests (`cargo test -p dwell-sim watergrid_fv`): a dry-bed dam break matches Ritter's exact solution (4/9 of the depth
at the dam; the profile within 6 %; the front where 10 cm deep within 5 %); still water over steps stays still and
water is conserved; a 2D dam break down a walled valley has no column jagged by 25 cm or more.

## 3. Measured

`cargo test --release -p dwell-sim --test dam_wave flood_schemes -- --ignored --nocapture`: dam_playground_64's ground
and lake (1.72 million m³) right after the dam goes, run on both laws over the same 180 × 620 columns, M1 Air.

| after | finite volumes: jagged by 25 cm+ | local inertial (dense, no θ): jagged | finite volumes CPU | local inertial CPU |
| --- | --- | --- | --- | --- |
| 30 s | 482 | 59,399 | 356 ms a water s | 71 ms |
| 90 s | 76 | 65,351 | 323 | 86 |
| 150 s | 8 | 66,202 | 299 | 90 |
| 180 s | 64 | 66,236 | 289 | 90 |

The game's own water on this flood (θ 0.95, `flood_surface_over_minutes`): up to 5,112 jagged at 90 s, smooth by
4.5 minutes. Both fronts reached the measured area's end within 30 s, so this run doesn't compare their speeds.

So: about a hundred times fewer jagged columns than the same law without damping, ten times fewer than the game's, and
about 3.5 times the CPU a column, unoptimised (scalar, every column stepped, steps set by the fastest water's speed plus
its wave speed rather than the wave speed alone).

## 3a. Optimised (owner, 2026-12-13: "Optimise the prototype first")

Velocities found once a step, dry tiles (32 × 32) skipped, friction without `powf`, and the step bound taken over both
directions' signals together (`u + v + 2c`, CFL 0.9; Ritter's tests still pass): **~204–227 ms a water second** (from
289–356), the same smoothness (482 → 6 jagged).

Against the game's own water on the same flood (`flood_surface_over_minutes`, the water's own counters): ~42 ns a
column-substep for its law, settle and balance (batched eight faces at a time, up to two threads); the prototype ~33 ns
a column-step, scalar, one thread. It takes ~1.4× the steps at real speed here (~55 against ~40 a water second: it
lets the water run faster, and steps by the water's speed as well as its waves). So a flood would cost about 1.4×
today's flow law before the prototype is batched as `water/law.rs` is; still water sleeps either way, and the rest of
the water's time (writing the drawn blocks, the currents) is unchanged. Note: inline (tests) the game's water ran this
flood under its per-tick step budget (one substep a tick), so it ran slower than real time; its jaggedness here is
measured on that slower run.

## 4. What adopting it would take

- **The near water's state:** each column carries momentum instead of each face carrying a discharge; the sleep rule,
  the far-water coupling (edge exchange, handover), the currents, held water and the outflow limiter move to it.
- **The save:** the water record (`DWG1`) saves face flows; it would save momentum: a new record (older worlds' water
  is read again from their blocks, as before 0.48), so a new compatibility line.
- **Cost:** the batched law (`water/law.rs`, eight faces at a time) rewritten for HLL; sleep keeps still water free.
  Target: within the water thread's budget on the 64-block dam on the M1 Air.
- **The far water** (32 m cells) could keep the local-inertial law (its water is slow at that scale) or move too.

## 6. The stages (ADR 0081)

1. **The law behind a setting** (`flow.json` `law`: `inertial` | `riemann`, default `inertial`): `Layer` gains `hu`,
   `hv` per column. The Riemann law writes each face's mass flux into `nqx`/`nqz` (so the settle, the outflow limiter,
   the balance, the sleep accounts, the far edges and the currents read it as today) and each column's momentum change
   (the faces' momentum fluxes, the bed's push, friction). The **rest layer** (the water as generated, which keeps an
   untouched river exactly as generated: a column changes by how far its flow differs from the rest's) runs the same
   law with its depths fixed and its momentum the map's river flow (`flow`); a column's momentum changes, as its depth
   does, by its own terms less its share of the rest's, so an untouched river stays at rest under the Riemann law too.
   The outflow limiter's scale applies to a face's momentum flux as to its mass. Scalar; the existing water tests run
   on both laws.
2. **Batched** eight faces at a time (`water/law.rs`).
3. **Sleep, the far handover, currents** (from momentum: velocity per column) checked on it; the slosh drag and the
   critical cap left to the inertial law.
4. **The save** (`DWG1` → a record with momentum; an older record read with the water at rest), the default switched,
   a new compatibility line; measured on both dams (`dam_wave`), a pond (`pond_levels`) and in the browser.

**Stage 1 as built (0.79.15, off):** `flow.json` `riemann` 1 switches the near water's law (`water/law.rs`
`riemann_faces`; `Layer` `hu`, `hv` and the faces' momentum fluxes; the balance updates momentum with Manning friction;
the step by `u + v + 2c` at 0.9). The rest layer and the far water keep the local-inertial law; momentum isn't saved.
Left before it is the default: settling (a slosh drag on momentum, sleep with momentum), conservation as chunks fall
asleep mid-swing, rivers below dams and draining lakes (10 water tests fail on it).

**Stage 1b (0.79.17, on):** the wall's push on a column's west and north sides; sleeping chunks' edge faces and the rest
layer on the Riemann law (the rest's momentum its river's flow; a column's momentum changes by its terms less its share
of the rest's, as its depth does); held columns carry their river's momentum; the slosh drag on columns whose flow
reversed within `sloshWindowS`; a kick's push shared by a face's two columns. All water tests pass on it; the drawn-river
dam test stays on the inertial law (a carried flow no world makes since 0.79, RISKS.md).

## 4a. Both faces, networking

Face-local as the current law (`FaceFrame`); clients draw blocks and currents as now, nothing new on the wire.

## 5. Open questions for the owner

1. Adopt it for the near water (a new compatibility line, the water's state and save rewritten)?
2. The CPU: is up to ~3× the water's cost in a big flood acceptable while it is optimised, or must it match today's
   before it ships?
3. The far water: keep its law, or move it too?
