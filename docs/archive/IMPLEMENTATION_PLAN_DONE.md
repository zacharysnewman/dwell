# Implementation plan: archived phases

Phases that are complete, cancelled, superseded, dropped or replaced, moved here whole from
[`IMPLEMENTATION_PLAN.md`](../IMPLEMENTATION_PLAN.md) (2026-12-03) so the plan holds only open work. The Progress
table there still lists every phase. Nothing here is edited except to fix links.

## Phase 0 — Repository, Tooling & GitHub Pages Pipeline

**Status:** complete — CI green and the Pages deployment live.

**Goal:** A working monorepo skeleton that deploys a blank client to GitHub Pages on every
push to the default branch.

Deliverables
- [x] Monorepo layout per §3: `client/`, `server/`, `shared/protocol/`, `platforms/`, `docs/`.
- [x] `client/`: Vite + TypeScript (strict), ESLint, Prettier, Vitest. `base: '/dwell/'`.
  Three.js (pinned) behind the `client/render` interface (ADR 0002); renders an empty scene
  and a build-info overlay (commit SHA).
- [x] `server/`: CMake project, C++20, Jolt pulled via `FetchContent`, a unit-test target
  (e.g. Catch2/doctest), clang-format config. Rust toolchain pinned with `rust-toolchain.toml`;
  empty `server/net/wt` crate linked through Corrosion (ADR 0001) so the mixed build works from
  day one.
- [x] GitHub Actions:
  - [x] `ci.yml` — lint, typecheck, test, build for client; configure/build/test for server
    (C++ + cargo, with cargo caching, `cargo clippy`, and a stale-`cbindgen`-header check).
  - [x] `pages.yml` — build client, upload artifact, `actions/deploy-pages`.
- [x] `docs/adr/` with an ADR template.

Exit criteria
- [x] `https://dropkickarcade.com/dwell/` serves the blank client (default project path under the
  user site's custom domain; ADR 0005).
- [x] CI is green on both client and server jobs.

---

## Phase 1 — Server Core, Jolt, Headless Voxel Grid & Transport

**Status:** complete, including the manual Safari check.

| Exit criterion | Result |
|---|---|
| Chromium and Electron connect to a native server on localhost via WebTransport, exchange ping/pong over datagrams and a reliable stream, and show RTT | ✅ Automated: Playwright e2e (Chromium) and the Electron `--smoke` run in CI |
| Forcing the WebRTC fallback produces the same behavior, including in Safari | ✅ Chromium (e2e) and Electron (manual, against a routable IP). Safari: ✅ manual check |
| The Pages deployment runs in local mode with no external server | ✅ e2e test against the production build; Pages workflow builds the WASM core |
| Protocol golden tests pass in both languages | ✅ C++ (doctest) and TS (Vitest) against vectors from an independent Python encoder |

Deviations from the deliverables below:
- WebRTC uses its own UDP port (WebTransport port + 1) instead of sharing one (ADR 0008 notes).
- Device keys are non-extractable, so key export/import was dropped (ADR 0004 amendment).
- Added beyond plan: session replacement on re-login (reject reason `Replaced`), a strict CSP, and
  an e2e CI job.
- Electron loads the single-threaded WASM build; the threaded build comes later (ADR 0007).

**Goal:** Spec Phase 1. A C++ server with Jolt and a headless voxel grid, reachable from the
browser client over WebTransport, plus local mode so the Pages build works without a server.

Deliverables
- [x] **Server core (`server/core`)**
  - [x] Fixed-timestep loop: 60 Hz step (§4.2). The 20 Hz snapshot tick moved to Phase 2, where
    snapshots first exist.
  - [x] Jolt `PhysicsSystem` initialized with object/broad-phase layers
    (static terrain, Tier 1 dynamic, characters).
  - [x] Headless voxel grid: chunk storage (32³, §6.1), material table, flat test world generator.
  - [x] Core exposes a message-in / message-out interface with no OS dependencies (§4.3).
- [x] **Protocol (`shared/protocol`)**
  - [x] v0 message definitions (§8.3) and shared constants (§7.4).
  - [x] Encoders/decoders in TS and C++, with golden-byte test vectors both sides must pass.
- [x] **Server network front-end (`server/net`)**
  - [x] **Spike first:** `wtransport` crate behind the C ABI (ADR 0001) accepts a session from
    Chrome (dev cert via `serverCertificateHashes`) and Electron; one reliable stream message
    and one datagram each way. Fallback if it fails: Google QUICHE behind the same C ABI.
  - [x] WebTransport server on that crate: handshake, `control` + `world` streams, datagram
    send/receive, ping / clock sync; transport events drained into the main loop once per tick.
  - [x] Status query and join handshake with **device-key identity** (ARCHITECTURE §8.3, §10.4,
    ADR 0004): Ed25519 challenge signed by the client, bound to the transport; protocol-version
    rejection with reasons.
  - [x] Dev TLS: the crate generates a short-lived ECDSA cert at startup and prints its SHA-256 for
    `serverCertificateHashes`.
  - [x] WebRTC fallback endpoint (ADR 0008): ICE-lite `str0m` in the same crate, same channel
    mapping and framing. Spike includes the invite-link path (client synthesizes the remote
    description from address + fingerprint + ICE credentials); if it fails, invite-link
    fallback joins require the master server (Phase 23).
- [x] **Client networking (`client/net`)**
  - [x] `Transport` interface with `WebTransportTransport`, `WebRtcTransport`,
    `LoopbackTransport` (§8.1). Auto-select: WebTransport → WebRTC.
  - [x] Connect via invite link `?join=host:port&cert=<sha256>[&rtc=<port>&ice=<ufrag>:<pwd>]`;
    `?local=1` forces local mode.
  - [x] Device key: generated on first run (non-extractable WebCrypto Ed25519 in IndexedDB; no
    export — ADR 0004 amendment).
  - [x] Connection status + RTT overlay.
- [x] **Local mode**
  - [x] Emscripten build target for `server/core` (Jolt linked in, single-threaded per ADR 0007;
    Jolt `JobSystemSingleThreaded` vs. `JobSystemThreadPool` selected at build time); loaded in a
    Web Worker by the client and wired through `LoopbackTransport`. Added to the Pages workflow.
    The same build later hosts client prediction (Phase 2) and worldgen (Phase 3).
- [x] **Electron shell (`platforms/electron`)** loading the same build; connects to a local server.

Exit criteria
- [x] Browser (Chromium) and Electron connect to a native server on localhost via WebTransport,
  exchange ping/pong over datagrams and a reliable stream, and show RTT.
- [x] Forcing the WebRTC fallback produces the same behavior (Chromium, Electron).
- [x] … including in Safari (manual check).
- [x] The Pages deployment runs in local mode with no external server.
- [x] Protocol golden tests pass in both languages.

---

## Phase 2 — Physics Player Controller (Prediction + Reconciliation)

**Status:** complete — every deliverable and exit criterion is verified by automated tests (C++
natively and under WASM, TypeScript unit tests, Playwright e2e). Moved out: the cosmetic death
ragdoll and animation from `State` (Phase 21, see below). Playtested by a human (Open Decision
#9): two findings, fixed: forward/back looked faster than
strafing, which was the camera's wide horizontal field of view rather than the sim (now capped
at 100°, `client/src/render/fov.ts`), and the touch Crouch button now holds instead of toggling.
Follow-up (owner, 2026-10-21, built): fall damage became **impact damage** — the body's
pre-contact velocity into the surface's normal, `max(0, −v · n)`, on floors, ½ m ramps (their
normal), walls and ceilings, once per contact, flight exempt; the config fields renamed
`impact_damage_min_speed` / `impact_damage_per_speed` (PLAYER_CONTROLLER.md §6.10,
`tests/impact.rs`). Not a protocol change: the hit is server-side, sent as a `Damage` event with
cause `Fall`. Then (owner, 2026-10-21, built): an obstacle the controller could step up (a ½ m
step) hits as the ramp it stands for, not a wall (`damage.impact_step_as_ramp`, §6.10).
Then (owner, 2026-10-21, built: *"just ground"*): only the ground hurts, a walkable normal
(`damage.impact_surfaces: Ground`, §6.10); walls and ceilings never do, and the step-as-ramp rule
was removed with them (a step's side is a wall).
Then (owner, 2026-11-06, built, 0.49.18: no "nickel and diming" for small drops): the damage curve
is three data numbers, `damage.impact_safe_height` (5 m), `impact_lethal_height` (12 m) and
`impact_curve_exponent` (2), the hit's speed read as a fall height; it replaces
`impact_damage_min_speed` / `impact_damage_per_speed` (linear from 3.6 m, lethal at ~15 m).
Then (owner, 2026-11-06, built, 0.49.22): safe 10 m (a 20 m/s landing) and lethal 20 m (28.3 m/s).
Then (owner, 2026-11-14, built: *"Fall damage is a bit too forgiving now"* … *"about 5m - 15m"*): safe
5 m (14.1 m/s) and lethal 15 m (24.5 m/s), the exponent still 2.
Later finding: jumping onto a block while holding forward gave a
burst of speed as the player came down on the edge — the step-up's forward nudge was added on top
of the tick's movement (also on every slab step, and on slopes every tick); it is now taken out of
that tick's velocity (PLAYER_CONTROLLER.md §4). The fix is in.
Follow-up (owner, 2026-10-21, built): getting off a ladder while still in its cells left it
let go of until the player walked out of the column, even if they jumped. A jump now clears the
latch, so it grabs the ladder again; a jump off a ladder (pressed while climbing) never does and
counts as a jump, so no coyote jump pulls the player back on (PLAYER_CONTROLLER.md §6.3,
`tests/platform_climb_swim.rs`). The golden scenario's ladder player reads Jumping, not Falling,
after its jump off (state only; positions bit-identical).
Later finding (fixed): jumping over a lone block while pressed against it
launched the player forward, and one jump floated the player up a diagonal staircase of full
blocks — the block's top edge deflected the forward drive upwards and the airborne vertical layer
absorbed that as an external force (a second jump). That lift is no longer absorbed
(PLAYER_CONTROLLER.md §4, "Edge lift is not absorbed").
Later finding (owner, 2026-10-20, fixed): *"player step up doesn't always work, sometimes you get
hung up on the step and run into it instead."* The step probe was one ray straight ahead along the
move, which at more than ~15° off a step's normal landed in front of the face; slow approaches
stalled against the face for a tick, and a ramp up to a step measured the step from the feet. The
step-up now finds the step's face over the front half circle, checks headroom and the landing, holds
the step's height a tick and keeps the player's speed (PLAYER_CONTROLLER.md §4, "The step-up");
`tests/step_up.rs`'s approach matrix went from 564 of 903 approaches failing to none, and a step
under a low ceiling is no longer climbed into it.
Later finding (owner, 2026-10-20, fixed): *"treat steps like half ramps, so smooth transition
between them."* Measured first: through ½ m stairs the body kept 93–100 % of its speed with no
stall or airborne tick, so the hitch was the camera's step curve (4 m/s + 6/s of the offset: a
7 m/s kick per step, a stair climbed in bursts). The body still steps in one tick; the eye now
decays along a virtual ramp, `max(min_speed, slope × horizontal speed)`, the slope a lone step's
0.5 or a stair's own up to 1.0 (`step_view` in the config, client-only; PLAYER_CONTROLLER.md §9,
which records the approaches weighed). `dwell-game` `eye.rs`'s ramp tests failed on the old curve
and pass; `tests/step_up.rs` pins the body (½ m stairs above 90 % of the speed, on the ground; a
1 m drop falls). No sim, wire or golden-trace change.

| Exit criterion | Result |
|---|---|
| Ported PPC scenarios pass natively and in WASM; golden trace stable | ✅ `dwell_tests` (Debug and Release) and `dwell_player_tests.js` under Node, in CI |
| Doorways, crawlspaces, blocks need a jump, slabs step up | ✅ `player: voxel geometry`, `crouch`, `steps and air`, `step smoothness` |
| Two clients see each other; 150 ms / 20 ms / 5 % | ✅ `netcode: prediction` (~1 % of snapshots replay, p95 error at ack < 1 mm, no snaps; input applies on the next tick) and e2e `two clients on a native server see each other move` |
| Knockback smooth at 150 ms; bumps without jitter | ✅ launch pad: no snaps, largest rendered step 0.6 m/tick; head-on bump: no snaps, ≤ 0.23 m/tick |
| Out-of-range inputs rejected; fall damage and respawn on all clients | ✅ `netcode: server` |
| 64 players < 1 ms/tick | ✅ ~0.36 ms (native Release), ~0.42 ms (WASM) |

Deviations from the deliverables below:
- `maxStepHeight` is 0.55 m (PPC 0.45) so half-block slabs step up, as the exit criteria require.
- Terrain collision is one static body with a `MutableCompoundShape` of per-chunk meshes, and chunk
  meshes use unit quads rather than greedy-merged faces: separate chunk bodies and T-junctions both
  caused ghost contacts at seams (PLAYER_CONTROLLER.md §5). Phase 3's greedy mesher is therefore for
  render meshes only.
- Controller fixes beyond the PPC (PLAYER_CONTROLLER.md §4): blocked motion isn't absorbed as
  external velocity (needed to jump onto a block while holding forward), step-up nudge and grace,
  crouched step probe height; ladders gained an over-the-top region.
- `PlayerControllerConfig` lives in the C++ core rather than `shared/protocol`: the client runs the
  same C++ in WASM, so no TypeScript copy is needed.
- Added beyond plan: a playground world generator (generator version 1) with every test feature
  near the spawn; `inputBuffer`-driven client tick-rate nudging and a 2-input server jitter buffer;
  `lastKnockbackSeq` in snapshots; the F3 debug overlay's in-world probe rays.
- Remote-player proxies in the prediction world sit at the latest snapshot position,
  dead-reckoned, rather than being interpolated or extrapolated: measured to correct bumps far more
  gently (PLAYER_CONTROLLER.md §8.1).
- Dwell uses right-handed axes: the controller's camera-right vector is the mirror of the PPC's
  (Unity, left-handed) so that strafing matches the screen.
- The snapshot's `groundEntityId` fields are deferred to Phase 20, when Tier 1 bodies can be stood
  on (ARCHITECTURE §8.3).
- Deferred to Phase 21: the cosmetic death ragdoll (Jolt `Ragdoll`) — dead players are drawn lying
  down until the client debris world exists — and animating players from `State` (players are
  capsules; there are no character models yet).

**Goal:** Spec Phase 2. Port the Physics Player Controller to C++/Jolt on voxel terrain, then
network it with client prediction and server reconciliation (§9, `PLAYER_CONTROLLER.md`).

The port follows the PPC Quantum port's own phase order, so each step can be checked against the
behaviour and tests of the original.

Deliverables
- [x] **2a — Skeleton.** `PlayerController` state, `PlayerControllerConfig` (recommended-feel defaults
  with voxel dimensions, `PLAYER_CONTROLLER.md` §7), spawn, dynamic Jolt body (rotation locked,
  gravity 0, frictionless, no sleeping, enhanced internal edge removal), aggregate pass, and the
  ordered pipeline running before `PhysicsSystem::Update`.
- [x] **2b — Voxel collision & queries.** Per-chunk static collision `MeshShape` built from the grid
  (as sub-shapes of one terrain body) and rebuilt in the same tick as an edit; `VoxelQuery` (DDA ray cast, capsule-vs-cell overlap)
  merged with Jolt queries for dynamic layers (`PLAYER_CONTROLLER.md` §5); `PlayerTestWorld`
  builder (floors, block and slab steps, walls, 1×2 doorways, crawlspaces, ladder columns, water).
- [x] **2c — Probes & horizontal layer.** Ground/ceiling rings, wall rays; walk/run, accel/decel/reverse,
  air control, step-up, external absorption and decay.
- [x] **2d — Vertical layer & jump.** Gravity, ground following + snap, walk-off, ceiling, launches;
  buffer/coyote in ticks; `Jumped`/`Landed` events.
- [x] **2e — Crouch.** Shape swap with feet planted / head kept; overlap-tested stand-up; crawlspaces.
- [x] **2f — Climb & swim.** Climbable voxel materials with facing variants; exclusive climb layer;
  water and the exclusive swim layer (Dwell addition); optional auto-jump and edge guard.
- [x] **2g — Test port.** The PPC headless suites ported to C++ on voxel geometry
  (`PLAYER_CONTROLLER.md` §10), including the multi-player golden trace.
- [x] **2h — Networking.**
  - [x] 20 Hz snapshot tick in the server loop (moved from Phase 1).
  - [x] Server: input queue ordered by `inputSeq`, validation and rate limiting (§11); snapshots with
    `ackInputSeq`, body state, and local controller state (47 B + conditional ladder fields).
  - [x] Client: sim-core WASM build hosts the prediction world (terrain + kinematic proxies + local
    dynamic body); input ring buffer; redundant input datagrams (last 4); analog move vector.
  - [x] Reconciliation: compare prediction at `ackInputSeq`; replay only on mismatch; smooth small
    corrections, snap large ones.
  - [x] Knockback: `PlayerEvent(Knockback, tick)` inserted into prediction history and replayed.
    Tested with a debug launch-pad block.
  - [x] Player-vs-player collision (block/push; standing on heads not carried); remote players as
    interpolated kinematic capsules. (Animation from `State` moved to Phase 21.)
  - [x] Health, fall damage from `Landed` impact speed (since 2026-10-21 impact damage from
    `IMPACTED`, PLAYER_CONTROLLER.md §6.10), death → respawn. (The cosmetic ragdoll moved
    to Phase 21; dead players are drawn lying down.)
- [x] **2i — Divergence measurement.** Jolt built with `JPH_CROSS_PLATFORM_DETERMINISTIC`, no FMA
  contraction; CI runs the scenario suite natively and under WASM (Node) and reports max per-tick
  divergence, checked against `externalAbsorbThreshold`. (Measured: positions bit-identical,
  velocities within 1.2 × 10⁻⁷ m/s.)
- [x] **Presentation & tools.** First-person camera with crouch eye smoothing and step smoothing;
  debug overlay (state, probe rays, layer velocities, prediction error); network condition
  simulator (latency, jitter, loss).

Exit criteria
- [x] All ported PPC scenarios pass on voxel geometry (natively and in WASM); the golden trace is
  stable across repeated native runs.
- [x] The player fits through 1×2 doorways and, crouched, through 1-tall crawlspaces; full blocks need
  a jump; slabs are stepped up without leaving the ground.
  Automated: `player: voxel geometry`, `player: crouch`, `player: steps and air`, `player: step
  smoothness`.
- [x] Two clients see each other move smoothly. With 150 ms RTT, 20 ms jitter and 5 % loss simulated,
  local movement feels immediate, steady-state correction error stays under ~5 cm, and most
  snapshots need no replay.
- [x] Debug knockback plays smoothly (no snap) at 150 ms RTT; players bump into each other without
  jitter.
- [x] Server rejects out-of-range inputs; fall damage and respawn work on all clients.
- [x] 64 players' controller passes cost < 1 ms/tick on the reference server (excluding the Jolt step).
  ~0.36 ms/tick in the Release build (`player: performance`, run strict in CI's Release step).

---

## Phase 7 — Fantasy Look: A First Pass at Colour

**Goal:** A first stab at better colours, so the world reads as warm, colourful, happy high
fantasy: warm light and cool shadows, saturated greens, turquoise water, warm rock, a gradient sky
with distance fading into a pale horizon haze. **Rendering and palette only — no terrain
generation change:** no new materials, no generator version bump, the same landforms and
vegetation. Design, measured target palette and a full description of the reference image:
[`WORLD_GENERATION.md`](../WORLD_GENERATION.md) §1. (Biome-tinted vegetation is in Phase 11c;
clouds are in Phase 12.)

**Status:** ✅ Complete. The owner approved the before/after screenshots and the
frame time on 2026-10-06. Follow-up (`FIX_SPEC_LOD_SKY_FLIP.md` item 4, built): the sky is one sphere
graded from day to night whose frame turns as a unit (client-only; `?skyrot`, `?skyspin`, a settings
slider), with the lights weighted smoothly by height; manual check in a browser outstanding. Not done: the full-disc view is in the screenshot script but was never shot
(a 24,000 km climb at a few frames a second); shoot it with the next change that touches the look.

**Deviations:** the screenshot script is `client/scripts/shots.ts` (run with Node's type stripping
against a served build), not a Playwright spec: it drives one page through the views and writes
PNGs, with no assertions. Shadows from the sun were suggested during the phase and are not part of
it (a new render pass, against this phase's no-extra-pass rule).

Deliverables
- [x] Material colours and procedural tiles of the existing materials retuned toward the measured
  palette (§1.3–1.4); LOD colours follow via tile averages.
- [x] One shared per-face RGB tint table (warm top, cooler sides, blue bottom) used by both the
  chunk mesher and the LOD mesher, replacing the scalar face shades.
- [x] Warm sun, re-coloured hemisphere light, tone mapping with an exposure setting (in the
  material shaders, no extra pass).
- [x] Sky gradient (zenith → horizon, sun glow) replacing the flat clear colour; height fog fades
  to the sky's colour in the view direction; turquoise water (chunk and LOD).
- [x] An e2e screenshot script for fixed views (spawn, forest edge, coast, distant mountains, the
  disc from the flight ceiling), run before and after.
- [x] `ARCHITECTURE.md` §5 (rendering) and §6.6 (LOD colours, fog) updated; `WORLD_GENERATION.md`
  §1 trimmed to what was built plus rationale.

Exit criteria
- [x] The owner approves before/after screenshots of the fixed views as a step toward the
  reference's mood (manual).
- [x] Unit tests: chunk and LOD faces of the same material and direction get identical colours;
  the tint table is warm on top and bluest underneath; the horizon fog colour equals the sky
  gradient's horizon colour (`render/look.test.ts`).
- [x] Worldgen golden hashes (chunks and LOD) unchanged — generation untouched.
- [x] Frame time within ±5 % of before on desktop and a phone (F3 readout).

---

## Phase 8 — Block Registry: Namespaced Block States and Palettes

**Goal:** Replace the hand-numbered global material table with Minecraft's pattern (owner's
decision, 2026-10-05): namespaced blocks (`dwell:dirt`) with typed properties, canonical state
strings (`dwell:ladder[facing=east,flooded=false]`), dense runtime state ids generated from data
files, and world files that store chunk palettes as strings, so content can change without breaking
saved worlds. The foundation for slopes (Phase 9), flooded blocks and new content. Design:
[`BLOCK_REGISTRY.md`](../BLOCK_REGISTRY.md).

**Status:** ✅ Complete (marked complete by the owner, 2026-10-06). No visible change in the game:
same terrain, same blocks. Breaking: the saved world format and the network protocol (v11) change, so
it starts a new compatibility line: `package.json` is raised to 0.2.0 by the owner's decision
(2026-10-06) ([`RELEASES.md`](../RELEASES.md)).

Deviations from the design ([ADR 0015](../adr/0015-block-registry.md)): state ids follow the
declaration order of the data files, not a sort by name (appending a block keeps earlier ids); a
state's `placeable` flag comes from an optional `palette` list in the data; `wasm.dwellworld` was
written natively with the browser's journal settings (`DWELL_WRITE_GOLDEN=wasm-style`) because the
WASM toolchain was not available when it was regenerated — CI's WASM job opens it; paletted
in-memory chunks were measured and deferred.

Deliverables
- [x] ADR: the block registry — identity and canonical strings, data files and generated
  registries, runtime ids and the registry hash, string palettes in the world file (no migration
  of earlier worlds: they are version-locked, Phase 6); supersedes the material-table parts of
  §6.1.
- [x] Block data files (`shared/blocks/`) for today's 21 materials (ladders as
  `dwell:ladder[facing,flooded]`) and a generator emitting the C++ and TypeScript registries,
  replacing `voxel.h`'s table and `materials.ts`'s hand mirror; canonical string parse/write.
- [x] Every user of material ids (generator, meshers, collision, controller, edits, palette, LOD)
  on runtime state ids resolved by name; `Placeable` and render styles from the registry.
- [x] World file: the `block_states` table and chunk palettes of world state ids; the golden world
  file regenerated in the new format; the LOD cache dropped on a registry change. (Aliases, upgrade
  rules and an unknown-state placeholder are deferred to world upgrades, `FUTURE.md`.)
- [x] Protocol: the registry hash in `Welcome` (version bump, golden vectors in both languages).
- [ ] Paletted in-memory chunks (bit-packed indices): measure memory and meshing/collision time;
  adopt only if the trade is good, otherwise record the numbers and defer.
- [x] `ARCHITECTURE.md` §6.1, §6.4, §6.6 and §8.3 updated.

Exit criteria
- [x] Every state's canonical string round-trips; C++ and TypeScript registries give the same order
  and hash. (`block registry:` tests in C++ and `blocks.test.ts`, against `shared/blocks/vectors.txt`.)
- [x] A world saved and reopened in the same build is identical (terrain, edits, every voxel's
  string): `storage: a world saved and reopened is identical…` and the server restart test.
- [ ] The regenerated golden world file reads natively and in the browser. Native: ✅ (`storage:
  world files written natively and in WASM open in both builds`). Browser (WASM): pending CI.
- [x] Determinism goldens pass natively (regenerated once, the registry hash recorded in each).
- [ ] Determinism goldens pass under WASM and in the client module; the e2e palette test passes
  (needs the WASM build and a browser: CI).

---

## Phase 12 — Sky Islands in a Dome

**Goal:** The world extends upward into a **full hemispherical dome over the disc** (radius
8,192 km, the disc's radius; decided by the owner, 2026-10-05), and the sky inside it is sparsely
populated with separate floating islands, after the Aether mod's sky-island terrain (landforms
only — no dungeons or creatures; the owner's spec of it was kept in
`docs/reference/aether-floating-islands.md`, removed in Phase 15), using existing
blocks only. Design: [`WORLD_GENERATION.md`](../WORLD_GENERATION.md) §4.

**Status:** Cancelled by the baseline rework (owner, 2026-10-12: no special terrain features;
Phase 15); never started. Kept below for the record until Phase 15 removes the
sky-island design. Sub-phases were: **12a — dome world bounds** (decided; does not depend on the
islands, so it may be built earlier than the rest of the phase); **12b — islands** (the
Aether density field in sparse archipelagos, surface layering, decorations); **12c — clouds**
(render-only, separable). Open details in `WORLD_GENERATION.md` §4.8.

Deliverables
- [ ] 12a: ADR superseding ADR 0011's vertical bounds: `TERRAIN_MAX_Y` (6,144 m, the ground band)
  and the dome (`InsideWorldDome`, radius `WORLD_RADIUS`); what lies at the dome's surface.
- [ ] 12a: every use of `WORLD_MAX_Y` classified as ground band or world bound and switched; edit
  validation, chunk rows, streaming (view sphere clipped to the world) and air chunks follow the
  dome; nothing is generated outside it.
- [ ] 12a: a 3D LOD above level 8 (rows up to the dome's top); `LodIndex`/`LodIndexUpdate` carry the
  row `j` — protocol version bump with golden vectors in both languages.
- [ ] 12a: player, netcode and LOD tests near the dome's top; rendering checked from inside the dome
  at altitude.
- [ ] 12b: ADR: sky islands — the Aether density field, archipelagos (layout, scale, presence over
  altitude), decoration as deterministic feature functions, island anchors (decided here, before
  Phase 20's integrity work).
- [ ] 12b: the island field (§4.3): fields A, B and selector S, height gain, vertical ramps, the
  8 × 4 × 8 lattice shared by chunks, `SolidAt` and LOD; field statistics tests against the
  reference's targets.
- [ ] 12b: archipelagos in 3D jittered cells with scale variants and a footprint fade, from
  `ISLAND_MIN_Y` (above the ground band) to inside the dome, never touching.
- [ ] 12b: island surface layering on every floor; region climate (Meadow / Grove / Forest /
  Woodland) setting tree attempts and leaf colour.
- [ ] 12b: decorations as feature functions using point queries, no neighbour reads (§4.4): edge
  shelves, lakes with the leak check, ores and pockets, springs as static waterfalls, trees with
  the layered ground finder, tiny islets (exempt from the stability pass).
- [ ] 12b: air chunks and LOD classification with archipelago bounds (cost bounded per section at
  every level); goldens with island chunks and sections.
- [ ] 12c: render-only clouds from the reference's blob walks and cloud banks (§4.9), a cloud mask
  beside each chunk from the worldgen worker, plus banks in the ground sky; ≤ ~1 ms per frame on a
  phone.
- [ ] `ARCHITECTURE.md` §6.1, §6.3 (world bounds), §6.6 (LOD), §8.3 (`LodIndex`), §7.1 (island
  anchors) and §5 (clouds) updated.

Exit criteria
- [ ] 12a: nothing generated outside the dome; edits accepted up to the dome and refused outside it;
  streaming and LOD reach the dome's top; player and netcode suites pass near it.
- [ ] 12b: field statistics within a few points of the reference's targets (solid share by band
  height, ~1/3 of columns with land, typical thickness 15–20 m, ~1 in 5 land columns with a second
  layer).
- [ ] 12b: archipelagos never touch, stay above `ISLAND_MIN_Y` and inside the dome, presence matches
  the profile, and no island is cut by a footprint edge.
- [ ] 12b: lakes never leak; springs, trees and ores follow their rules; features crossing chunk
  borders are identical from both sides.
- [ ] 12b: open sky still skipped as air chunks (a flight test counts generated chunks); LOD
  sections above the ground band classified correctly; determinism goldens pass everywhere.
- [ ] 12c: cloud cost measured on a phone.
- [ ] Manual: a flight through an island field and views of the dome's islands from the ground and
  from high up, reviewed by the owner.

---

## Phase 14 — Baseline Decisions and ADRs

**Goal:** Settle the open decisions and record the baseline's architecture before code changes.

**Status:** Complete (2026-10-12). The owner answered D1–D10; ADRs 0024–0027 are Accepted.

The owner's answers (2026-10-12; `BASELINE_EVALUATION.md` §7 records them too):

| # | Decision | Answer |
|---|---|---|
| D1 | "10 layers of stone" | A fixed core of 10 stone layers per face from the midplane; higher ground is stone under a soil skin |
| D2 | Build sphere radius | 50 km (= the world radius) |
| D3 | Flight at the sphere | **No movement limit** (changed from the proposal, held at the boundary): the sphere bounds building and storage only; players may fly anywhere |
| D4 | WebGL fallback | WebGPU first; Three's WebGL2 backend only as an automatic fallback, all shaders in TSL; **the settings menu shows which backend the device is using** (added by the owner) — **superseded** by ADR 0028 (2026-10-13): WebGPU only, on wgpu in Rust, no fallback and no backend readout |
| D5 | Face B's terrain | Same definition as face A, own seed (own island); selectable per face |
| D6 | Launch pads | Remove the block, `launch_speed` and its tests |
| D7 | Movement playground world | Becomes a structure file the controller tests load |
| D8 | Terrain scale | Island 20–30 km radius, ≥ 8 km sea to the rim, sea level `h` = 32, land to `h` ≈ 96–160 |
| D9 | Midplane | y = 0 |
| D10 | Terrain data scope | Fixed node kinds in code; parameters and composition in data; no scripting |

Deliverables
- [x] The owner confirms or changes D1–D10; this table and `BASELINE_EVALUATION.md` §7 record it.
- [x] **ADR 0025 — the baseline world**: 50 km bifacial disc, midplane at 0, 10-layer core, spherical
  build volume, six blocks, no biomes or features. Supersedes ADR 0011's scale (keeps its precision
  decisions) and ADRs 0017–0022; amends ADR 0023 (thickness, midplane) and ADR 0016 (placed slope
  families removed).
- [x] **ADR 0026 — terrain definitions**: terrain as data (layout, height nodes, layers, spawn rule),
  generated into C++/TS, its hash identifying the generator.
- [x] **ADR 0024** amended (rule table as data, with overrides) and accepted.
- [x] **ADR 0027 — WebGPU renderer**: supersedes ADR 0002's backend (Three.js and the render
  interface stay); the look registry.
- [x] `adr/README.md` index; `ARCHITECTURE.md` §12 (Open Decisions) and the plan updated: Phase 12
  cancelled, Phases 9e/10/11's outstanding items replaced by this rework.

Exit criteria
- [x] ADRs 0024–0027 are Accepted and indexed; the decisions table has the owner's answers.

---

## Phase 18 — Adaptive Natural Blocks

**Goal:** The Shape Playground's slopes on all natural terrain — Phase 9e
([`ADAPTIVE_BLOCKS.md`](../ADAPTIVE_BLOCKS.md)), simplified by the baseline (every solid block is
natural) and with the rule table as data.

**Status:** Superseded by Phase 41 (ADR 0042, 2026-10-20): the adaptive blocks were removed when ½ m cells were adopted; the outstanding checks below are dropped. Before that: built and tested natively, in WASM (wasm32-wasip1) and in Vitest (2026-10-15); every deliverable done. Outstanding: the two-client e2e (not run on the branch: the e2e port is shared by other agents), the LOD seam check against chunks, and the owner's walk. A new compatibility line is needed (0.11.0, the owner raises `client/package.json`): the saved voxels, state strings and generated voxels are unchanged, but collision, spawn height and what a seed's terrain is change; the protocol is raised to v13 so that builds which shape differently never connect. Replaces Phase 9e (its original plan stays under Phase 9 for the record). Owner decision (2026-10-15): faces steeper than 44° slide (45° ramps and ridge flanks, saddles); sliding is Phase 35, which owns the tests of steep faces.

Dependencies (checked 2026-10-14): the rework's order puts Phase 18 after Phase 17 (terrain
definitions, not started) and Phase 16 (not started). Neither blocks the adaptive blocks
themselves: the shapes, the table, the flag, meshing, collision, targeting and the LOD rule
read voxels, not the generator. What depends on Phase 17 is only *where* the terrain's point
queries live: this phase makes spawn and water read the shaped surface in today's interim
generator (Phase 15's one island), and Phase 17's evaluator must keep doing so (noted there); the
generation-time comparison is made against today's generator, not Phase 17's.

Note (Phase 15): the shaped-block tests (controller slope scenarios, shape-table rows, mesher and
LOD slope cases) were removed with the placed families; this phase restores shaped coverage for the
adaptive blocks, and LOD sloped tops (the LOD mesher's slope pieces were cut too).

Deliverables
- [x] **Shapes**: the 12 corner and 6 ridge shapes added to `shapes.mjs` as corner-height data
  (ridge shapes as 3 × 3 points); geometry tests (closure, winding, volume, coverage) over every
  shape (`crates/dwell-blocks/tests/shapes.rs`).
- [x] **The table as data** (`shared/blocks/adaptive.json`): generated from the five rules, plus
  per-neighbourhood **overrides**; the generator checks shape names and runs the exhaustive no-holes
  adjacency test; a Rust reader from the shared vector (`adaptive_vectors.txt`; deviation below).
- [x] **The Shape Playground** exports overrides in that format (republished to the same link,
  `docs/prototypes/README.md`).
- [x] `"adaptive": true` on grass, dirt, stone and sand (block data).
- [x] **Meshing, collision, targeting**: derived shapes in the chunk mesher, terrain collision,
  `RayEnterShape`, `SurfaceHeightAt`; edits re-shape and re-mesh neighbours.
- [x] **Terrain and LOD**: point queries, spawn and water read the shaped surface; the rule applied
  on LOD cells; flooded shaped blocks at shores.
- [x] Docs: `ARCHITECTURE.md` §6.1, §6.5, §6.6; `ADAPTIVE_BLOCKS.md` reduced to rationale and tables;
  ADR 0024 as built.

Exit criteria
- [x] The table equals the five rules plus overrides for all 6,561 neighbourhoods (node and Rust,
  from the shared vector), and reproduces every block of the owner's playground export
  (`adaptive.test.mjs`; `the_game_world_shapes_the_playground_like_the_owner_did`).
- [x] No holes between any two neighbouring derived shapes at equal height (exhaustive test, in the
  generator; and the mesher's pairwise test over every shape of the table).
- [x] Controller scenarios on every new shape (ridges, saddles, half-and-half corners, 45° ramps): no
  launches or hops walking over them, no sliding at rest on gentle ground, native and WASM; the
  divergence check passes. (Resting on and climbing faces steeper than 44° moved to the slide work,
  owner 2026-10-15.)
- [ ] e2e: placing and breaking natural blocks re-shapes neighbours identically on two clients.
- [ ] LOD seams against chunks checked.
- [x] Generation and meshing times measured (against today's generator, Phase 17 not being built):
  generation unchanged (the same voxels); chunk meshing ~1.5–2× the cube mesher's time around the
  seed-7 spawn (21,594 triangles for 108 chunks against 6,358) after merging flat tops; frame
  unchanged at 60 fps on the Mac (`frame.cpu` ~6 ms, `slopes-near-far`).
- [ ] Manual: the owner walks the terrain and builds with natural blocks, comparing with the
  Adaptive Block Lab.

Deviations:
- **The table's source of truth** is `adaptive.json` = the rule set's name plus overrides; the
  6,561 generated entries are output (`adaptive.gen.rs`, `adaptive_vectors.txt`), not stored in
  the data file (a file of 6,561 rule-made rows would hide the overrides that are the data).
- **`sandbox_floor`** (S2a's block, added here with identical lines) is the controller suites' and
  the cube-mesher tests' cube: every baseline solid is now adaptive.
- **Protocol v13** (no layout change), so that builds which shape differently never connect.
- **Readers in Rust only.** The plan says "C++ and TS readers"; since the Rust port (Phase 24,
  ADR 0028) the server, the WASM client, the meshers and the controller are one Rust codebase, so
  one Rust reader serves them all. The TypeScript shell reads block tables only for a debug dump
  and never derives shapes, so it gets no reader (a TS reader would be dead code).

---

## Phase 25 — Ray-Marched Renderer Comparison

**Goal:** Build a second, complete terrain renderer — GPU ray marching over a brickmap, full-detail
chunks and every LOD level — beside the mesher, compare the two side by side in local builds, and let
the owner decide which draws Dwell's terrain ([ADR 0029](../adr/0029-ray-marched-renderer.md),
[`RAY_MARCHED_RENDERER.md`](../RAY_MARCHED_RENDERER.md)).

**Status:** ✖ **Dropped at A7 by the owner** (2026-10-20): *"Ray marching is massively slower. We can
roll it back… Mesher / raster is definitely our way forward."* ([ADR 0044](../adr/0044-mesher-over-ray-marching.md),
superseding ADR 0029.) A0–A4c and A5a were built and measured; at A4c, marching every frame cost
1.5–3× raster's whole GPU frame at the spawn, the horizon and flying high, and only a still,
unchanged view or a view straight down beat raster (the figures are in ADR 0044). The marcher
(`dwell-march`, `render/march`), compare mode, the renderer switch and the bench's march
configurations are removed from main; the code is kept as the `archive/ray-marcher` tag and branch
(commit `8ed481f`, main at 0.20.3), with the design doc in full. **Kept**, since the mesher uses
them: A1 (the shared frame and GPU timing, Phase 26's W2) and A2's `bench --compare` (raster
configurations: a scale and page parameters). Unfinished items are dropped with it, not done (they
stay unticked, marked below). Phase 20 is unblocked.

**Follow-up:** the face-B "stray dark slabs" bug was deferred only in case marching replaced the
mesher; with the mesher kept, it now needs a fix in the mesher.

Deliverables
- [x] **A0** — ADR 0029 (a second renderer behind a runtime switch, amending ADR 0028's renderer);
  the owner's answers recorded (`RAY_MARCHED_RENDERER.md` §9).
- [x] **A1** — The shared frame and GPU timing (also Phase 26's W2): an offscreen `rgba16float`
  target, stored sampleable depth (handling the far/near split and MSAA), fog and tone mapping moved
  to a composite pass; timestamp queries in the telemetry (`gpu.<pass>`); `bench.ts` passes
  `--enable-webgpu-developer-features`. 4× MSAA kept (owner).
- [x] **A2 bench --compare** — `npm run bench -- --compare <scenario…>` (`scripts/compare.ts`,
  `configs.ts`, `compareReport.ts`): each scenario once per configuration of
  `client/bench/configs.json` (renderer, scale, upscaler; checked, a test adds one by data) in fresh
  pages; `OUT/compare.json`, a printed table, per shot a side-by-side image and a ΔE heatmap
  (% over the threshold, mean and max), and `OUT/compare.html` (metrics tables, the screenshots side
  by side, a blink toggle per pair, the heatmaps); configurations the build lacks (from `__dwell.renderers()` /
  `upscalers()`; today every `march` one) skipped with a note; metrics: frame interval percentiles,
  dropped frames at 60 Hz, CPU phases, `gpu.*` when present, memory, uploads, streaming, a near/far
  split. Scenarios' `renderer` (`?renderer=`) and `split` fields, a `repeat` step, and the scenarios
  `look-horizon`, `look-down`, `edit-burst`, `fly-high`, `thermal-10min` (each run once on a Mac).
- [x] **A2** — The seam and compare mode: payload-generic terrain calls in `Scene` (`render/seam.rs`:
  a `TerrainRenderer` per renderer's payloads, routed by the selection; the meshing jobs make the
  payloads it needs; a runtime switch rebuilds every chunk and LOD section from the client's data),
  the `?renderer=raster|march|compare` switch (and `?compare=raster`: raster on both sides) behind
  the build-time `__RENDERER_SWITCH__` (off in the release workflow's builds) and the active
  renderer in the settings menu (with a picker) and F3; `__dwell.renderers()` / `upscalers()` for
  the bench; compare mode's split (scissored, a draggable divider), blink (F8) and difference (F7
  cycles; coverage, view depth and colour ΔE, counted on the GPU) views and the per-side overlay
  (CPU, GPU, memory, settings), with a placeholder "march" side (`render/march.rs`, magenta).
- [ ] *(dropped at A7)* **A2 follow-ups, moved to A3** (they need the marcher's output): edit-to-visible latency (an
  edit's sequence carried through the remesh to the frame that draws it; `DEV_TOOLS.md` TODO) and
  the bench's image agreement by cell id, face and depth (the renderers' id buffers; the bench
  compares colour only, compare mode's difference view compares coverage and depth in game).
- [x] **A3a** — The CPU core (`crates/dwell-march`, pure Rust, native and `wasm32`): the GPU data
  layout as `u32` words (clipmap levels and slots, 64-tree nodes, raw and 1/2/4-bit palette bricks,
  column min-max grids, the state table from the registry's data); the builders (chunk → raw
  bricks, LOD section → palette bricks, both with column grids and per-empty-brick distances); the
  pool's size-class allocator and the clipmap levels (CPU side); the CPU reference marcher (integer
  + fraction ray state, cone LOD, masks, column and brick-distance skips, step cap) with a
  brute-force oracle; steps-per-ray statistics (`examples/march_steps.rs`).
- [x] **A3b** — Marched terrain at every distance on the GPU (`crates/dwell-client/src/render/march/`):
  the state table, pool and clipmap uploaded incrementally (`Scene::take_dirty`, one `writeBuffer`
  per changed range); bricks made in the workers for chunks and LOD sections (the masked meshing
  jobs' `BRICKS` payload); the primary march at full resolution, a WGSL port of the reference
  marcher with its constants generated from the Rust layout, with the hierarchy's masks, column
  grids, brick distances and cone LOD; behind the seam (`MarchRenderer`, `BUILT`), copied into the
  shared frame; steps-per-ray telemetry (`march.steps.*`, an atomic histogram) and `gpu.march`; the
  GPU-against-reference per-pixel test (native and the WebGPU probe); `?marchtest=1`. `march` mode
  draws all terrain with no meshes. Deviation: a buffer that fills is re-created at double size and
  re-filled from the CPU copy (which holds every word), not grown by `copy_buffer_to_buffer`.
- [ ] *(dropped at A7)* **A3c** — The rest of A3: overlays over marched terrain through the `frag_depth` pass
  (players, the outline, water); LOD column heights and side tints in the bricks; a raster id target
  so compare mode and the bench compare cell ids and faces; edit-to-visible latency (from A2).
- [x] **A4a** — Empty-space skipping and the per-step cost on the GPU (design doc "A4 as built"):
  column min-max heights, per-brick empty distances, the fog distance and the step cap (on the GPU
  since A3b); each level's occupied rows (a ray above or below everything its level holds leaves
  the level's box in one skip, clipped to its cone-LOD band); the march's inner loop vectorised and
  branch-light, the column search walking from a guess, shading in a pass of its own; the cone-LOD
  switch waits while the coarser cell is occupied (the owner's concentric rings, a test that failed
  first); `perf.rs`, a native profiling harness. Reference and WGSL together, the per-pixel check
  exact.
- [x] **A4b** — The rest of A4's list (design doc "A4b as built"):
  - **The beam prepass:** a conservative start distance per 8×8 tile (`dwell_march::beam` and
    WGSL `beam_main`). It is tested never to pass the true hit on the CPU (random scenes, a voxel
    only some pixel rays hit, levels that disagree both ways) and per pixel on the GPU against a
    march from the eye.
  - **The temporal start distance:** only with the eye still (1 mm), the same view size and no
    brick upload since the last frame, so edits and streaming invalidate it and disocclusion can't
    occur.
  - **Switches and configurations:** `?marchbeam=0` and `?marchtemporal=0`, and the bench's
    `march-nobeam` and `march-notemporal` configurations.
  - **Effect** (720p on an M1, Chrome): `gpu.march` 21 → 8.5 ms at the spawn, 19 → 6.6 ms at the
    horizon, 4.8 → 3.5 ms looking down, 24 → 17.5 ms flying 540 m up.
- [x] **A4c** — Optimizing the marcher (owner, 2026-10-19; design doc "A4c: the survey" and "A4c as built"):
  - **The survey** of the common ray-marching optimizations against Dwell's layout, with
    measurements of where the time goes.
  - **The temporal start while the eye moves:** last frame's tile distances reprojected from last
    frame's eye through a min pyramid (the reduce pass); not trusted in nodes changed since
    (`Dirty::regions`) or across a cone-LOD band's end; one jump per band in the beam walk; clear
    distances stop where the LOD-switch rule held a ray. The per-pixel GPU check draws each view
    after a turn, a step forward and a step back (it found 3 starts past a hit before the band rule;
    0 after); the WebGPU probe checks 36 views.
  - **Kept unchanged frames:** the march skipped, only shading run, when nothing it depends on
    changed (a test pins what counts as a change).
  - **The column search's slope rule:** in mixed bricks only for rays with `|d.y| < 0.15`
    (reference and WGSL together).
  - **Switches and configurations:** `?marchmoving=0`, `?marchreuse=0`, `?marchsteep=0`; the bench's
    `march-a4b`, `march-noreuse`, `march-nosteep`; scenarios `far-view` and `look-around`.
  - Tried and dropped: the if-if loop, other beam-walk orders, parallel column loads.
- [x] **A4c, the far cases** — The owner's three picks for flying high and seeing far, each built
  and measured, none kept (design doc "A4c, the far cases"): the per-step cost at the LOD levels
  (the slope rule for empty bricks, skipping empty 2 × 2 × 2 blocks), a second beam per sub-tile,
  half-rate marching for distant tiles. Found instead: the cone LOD's pixel error at 8 px takes
  24 % off 540 m up, a change of look left to the owner.
- [x] **A5a** — Render scales 0.5 and 0.75 for the marcher with FSR 1 (EASU + RCAS in WGSL) or a
  depth- and normal-aware bilateral upscale (`render/march/upscale.rs`), `?scale=` with
  `?upscaler=fsr1|bilateral`, `__dwell.upscalers()`, the bench's `march-half-fsr`, `march-075-fsr`
  and `march-half-bilateral` configurations.
- [ ] *(dropped at A7)* **A5** — The rest of A5: TAA-U (reprojection), and shaped cells as analytic planes.
- [ ] *(dropped at A7)* **A6** — Lighting under both: half-res sun-shadow and AO rays from the G-buffer (march) or
  raster's depth (the hybrid), bilateral upsample, temporal accumulation; a quality setting.
- [x] **A7** — The decision: the owner kept the mesher (2026-10-20) and the marcher is removed
  (ADR 0044; ADR 0029 superseded; `ARCHITECTURE.md` §5 and this plan updated; Phase 20 unblocked).

Exit criteria
- [x] A1: bench before/after; raster screenshots match today's, or the owner approves the
  difference. (The owner approved the differences — edges, the sea's colour, the outline — 2026-10-14.)
- [x] A2: compare mode runs with raster on both sides and reports zero difference (2026-10-15, Mac,
  Chrome on the GPU: `?local=1&seed=7&renderer=compare&compare=raster`, difference view at the
  settled spawn: 0 of 921 600 px in every class over five reads; raster against the placeholder
  marcher differs as expected; `bench --compare idle-spawn` ran, march configurations skipped).
- [x] A3a: the reference marcher's unit tests (first hit cell, face, distance, rebasing, both faces)
  pass — `crates/dwell-march/tests/march.rs`: against a brute-force DDA on random scenes (with and
  without skipping, exact ties, chunk and LOD levels), chunk and brick borders, 4,000 km from the
  origin (bit-identical), face B as face A mirrored, a state added by data alone.
- [ ] *(dropped at A7)* A3b: the GPU-against-reference per-pixel test passes in CI (SwiftShader). Passes locally on
  SwiftShader (the same probe CI runs: every record bit-identical) and on an M1's Metal (ids exact,
  `t` within 2 ULP, depth 2.6e-7); CI's run outstanding.
- [x] A3b: a first comparison report on a desktop (2026-10-15, M1 Mac, `bench --compare idle-spawn
  look-horizon look-down fly-high`: design doc "A3b as built").
- [ ] *(dropped at A7)* A3c: the named views, near and distant, agree with the mesher (over 99.5 % cell-id match where
  both hit) — needs raster ids and LOD column heights in the bricks.
- [x] A4 (desktop): steps-per-ray p99 down on `look-horizon` and `fly-high` (GPU histogram, seed 7, 1280×720:
  the horizon view's p99 96 → 39, 540 m up 89 → 29; `march_steps`' horizon p95 68 → 22) and a
  comparison report on a desktop (2026-10-15, M1 Mac, `bench --compare idle-spawn look-horizon
  look-down fly-high`: design doc "A4 as built").
- [ ] *(dropped at A7)* A4 (phone): the comparison report on a phone (needs the bench to drive a device).
- [ ] *(dropped at A7)* A5: the full comparison report on every device in the design doc (Mac, Windows integrated and
  discrete, an iPhone from the last three years, a recent Android flagship; SwiftShader for
  correctness only).
- [ ] *(dropped at A7)* A6: a comparison with lighting on and off; the owner's look.
- [x] A7: the owner's decision recorded (in a new ADR, 0044, which supersedes 0029).


Deviations
- A3 is split into A3a (the CPU core) and A3b (the GPU side), so the finished part can be ticked.
- Column min-max grids are built for chunks too, not only LOD sections (design doc §4.3 item 3):
  on generated terrain they cut horizon rays' p99 from 455 to 83 steps for 2.7 KiB a node (the
  measurements are in the design doc). The CPU reference also has A4's column and brick-distance
  skips; A4 still needs them, and the rest of its list, on the GPU.
- Water is its own `Transparent` march class: never occupied for primary rays (it stays a raster
  pass, W6 later), its ids kept in mixed bricks. Level-0 bricks with shaped cells carry the optional
  shape plane as a second fixed size class; the shape hook hits the cell's cube until A5.
- A7's decision is recorded in ADR 0044 (superseding 0029), not in 0029 itself, so 0029 stays the
  record of what was tried.
---

## Phase 52 — Water Flow: Basins, Outlets, Currents

**Status:** ✖ Replaced by Phase 53 (ADR 0060): the basins below were removed in 0.48.2. Was: 🚧 In progress: W1 built (the server's basins, WATER_FLOW.md §15), with the world's settings
sent at join and saved with the world (ADR 0054: the clock, a new world's day now 20 minutes, and the
water speed), a new compatibility line (0.42.0, protocol v22). Redesigned in 0.42.2 after the owner's
review request (WATER_FLOW.md §16, ADR 0055): the world as found is at rest, fed by the world map's
flow (W2a); the generator floods its ramps beside its water (0.43.0, a new compatibility line).
A basin is found again when a chunk beside it loads (0.43.3). Basins are saved with the world and
brought forward when live again after waiting (W2b, 0.43.4); water filling or draining flows with no
player near (0.43.5).
Changes are carried down the map's rivers through unloaded country (W2d, 0.43.6). Water fills
smoothly (W3a, 0.44.0, a new compatibility line).
Outstanding: W2c (live from load, pending the owner), W3–W5, and the owner's look. Designed in
[`WATER_FLOW.md`](../WATER_FLOW.md) (ADR 0053, the owner's answers 2026-11-03). W2 changes the saved world and the generator's water state, W3 the protocol: a
new compatibility line (0.42.0), which the owner raises. Water only; lava, lahar, jets, evaporation
and weather later.

Deliverables
- [x] W1 — Basins (server): the liquid data (`shared/fluids/flow.json`, generated and validated),
  the blocks' `leak`; basins found from the liquid cells, level ↔ volume, outlets by the weir law,
  leaks, row crossings at the rim, merge and split, streams over dry ground; each face's sea a fixed
  reservoir; rates in game time (the day/night clock's) × a water speed world setting (fast by
  default).
- [x] W2a — The world map's flow (0.42.2, ADR 0055, after the review, WATER_FLOW.md §16): bodies found
  at rest, their natural outlets passing the map's flow (`discharge_at`), linked into one flow
  network; merges at one level, flow steps, ways found in rounds, waiting basins passing on what
  comes in and waiting while a chunk of them is unloaded, ramps at the written edge flooded.
- [x] W2b — Basins saved with the world (the `water` table, a basin whose chunks another build
  changed left out) and fast-forward: a basin that waited out of reach or unloaded brought forward
  by the time it waited when it is live again (`Water::catch_up`, `catchUpSteps`; 0.43.4).
- [x] W2b+ — Water filling or draining flows with no player near, its chunks loaded and kept until it
  settles (`active`, `settleMmPerHour`, `Water::wanted_chunks`); one that waits unloaded passes
  nothing and catches up when loaded (0.43.5; owner, 2026-11-03).
- [x] W2d — Changes downstream through unloaded country (0.43.6): the difference a change makes to a river's
  flow carried down the world map's river path at the river's speed, through lakes and
  confluences, to the bodies there (owner, 2026-11-03).
- [ ] W2c — Every body near players live from load (unfed walls of water spill and settle): pending
  the owner (since ADR 0055 the world as found is at rest; asked 2026-11-03 whether to keep it).
- [x] W3a — Smooth fill (0.44.0, owner 2026-11-03, a new compatibility line): water's `fill`
  property, a basin's surface row written at its level's fill, the mesher drawing it there; blended
  into the LOD (0.44.1): a coarse water cell holds the share its cells fill, drawn there.
- [x] W6 — Balanced rivers (ADR 0057, WATER_FLOW.md §17, a new compatibility line 0.45.0): the
  opening law shared by the generator and the engine; river and lake levels solved from the mouth up
  for the map's discharge (big rivers' steps drowned); the waterline generated flooded; ADR 0055's
  special cases removed (natural scaling, seeps, `rest`/`held`, links, `hold_grown`,
  `natural_grown`); water drawn as a slope over a ½ m step between pools, and a fall's faces down to
  the drawn surface of the water it lands in (no gap under waterfalls). Exit: the strict sweep
  (§17.4). Deviations (WATER_FLOW.md §17.7): `rest`/`held` kept for generated banks and risers
  the grid doesn't always show; the slope atop a made spill's running column not drawn yet.
- [x] W7 — Visible water (ADR 0058, WATER_FLOW.md §18, a new compatibility line 0.47.0; owner
  2026-11-04): water comes into a pool only where it is seen pouring in (or at the loaded world's
  edge), no links, seeps only at that edge; lips planned exactly (each passes what the one above
  does, the river's flow stepped between junctions, channels wide enough); lip columns flat; a
  flood over a bank floods its ramps. Exit: the strict sweep at twelve pools (seeds 0–2) and
  `every_lip_pours_into_exactly_its_cells`. Deviation: the steep diagonal cascade (docs/BUGS.md 27).
- [x] G1 — The pool graph from the world map (ADR 0059, WATER_FLOW.md §19): pools, lips, sources,
  junctions, per river on demand; the checker (`tests/pool_graph.rs`: every step found, balanced but
  one lip in ten thousand, BUGS 28). Deviation: the graph inspector page not built yet.
- [x] G2 — The terrain carved from the graph: lips as planned, junction lips, chutes (`RiverRows`).
- [x] G3 — The engine on the graph (a new compatibility line, 0.48.0): a woken pool's inflow and lips
  out of sight from the graph, virtual pools by the one law (saved), no hidden walls, fronts or
  seeps. Exit: the strict sweep at twelve pools with nothing off rest; the far-below dam through a
  virtual pool; all water tests.
- [ ] G4 — Edits as graph changes (a dam narrowing a lip, a wall splitting a pool, a cut a new lip).
- [ ] G5 — Floods over banks as graph growth; dynamic pools merging; saved graph deltas.
- [ ] G6 — Currents from lip flows and pool levels to clients (W3, W4).
- [ ] W3 — Clients: basin levels and currents on the wire; clients rewrite their own rim cells.
- [ ] W4 — Currents: water drag relative to the current on bodies (server and stand-ins), swimmers
  carried at the current's speed less their swim.
- [ ] W5 — Placed water: a water block in the hotbar, placed as a small basin that spreads and finds
  its level.

Exit criteria
- [x] A dammed river fills behind the dam at its inflow less the dam's leaks and spills over its
  lowest rim; a cut drains a lake to the cut's floor; a trench below a pool takes the river and the
  old bed drains (automated, both faces).
- [x] Water is conserved: in − out over a run equals the change in stored volume (automated).
- [ ] A raft on a river drifts downstream with the current, the same on the server and in the
  prediction; a swimmer at swim speed holds still in a current of that speed (automated).
- [x] A block set in a generated river's bed changes nothing else (seed 1, two rivers, six hours of
  water time; `a_block_set_in_a_generated_rivers_bed_changes_nothing_else`).
- [x] A river far from players comes back at its steady state when a player returns
  (`a_dammed_river_unloaded_comes_back_as_if_watched`, `a_dam_out_of_reach_fills_on_until_it_settles`, both faces).
- [ ] The owner's look at a dam filling and a lake draining in game.
