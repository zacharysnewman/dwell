# Dwell — Physics Player Controller Spec

> Part of the architecture documentation (see [`ARCHITECTURE.md`](./ARCHITECTURE.md) §9).
> Keep this file current under the same rule as `ARCHITECTURE.md` (see `CLAUDE.md`).
>
> Status: **[built]** (Phase 2; on Rust and Rapier since Phase 24, [ADR 0028](./adr/0028-rust-port.md))
> — the controller, voxel queries, terrain collision, networking with prediction and
> reconciliation, and presentation (`crates/dwell-physics`, its suites in
> `crates/dwell-physics/tests`; the server side in `crates/dwell-sim`; the client side in
> `crates/dwell-game` and `crates/dwell-client`). Not yet: animation (no character models), and the
> Tier 1 interactions of §6.6 (push cap, crush, riding clusters — Phase 20).

This spec ports the **Physics Player Controller (PPC)** —
[`zacharysnewman/physics-player-controller`](https://github.com/zacharysnewman/physics-player-controller),
specifically its deterministic Photon Quantum 3 port in `Quantum~/` — into Dwell's architecture:
Rust, Rapier (`rapier3d-f64` with `enhanced-determinism`), a server-authoritative simulation with
client prediction, and a voxel world.

The PPC's **behaviour, layer model, system order, tuning, and bug fixes are kept**. What changes is
the *host*: Quantum ECS systems become ordered Rust passes in `crates/dwell-physics`
(`controller.rs`), Quantum physics becomes Rapier behind Dwell's own wrapper (`physics.rs`: `Physics`,
an opaque `BodyHandle`, `DVec3`/`Vec3`; no Rapier types outside the crate), `FP` fixed-point
becomes `f32` (positions `f64`), Quantum rollback becomes server reconciliation, and generic
colliders/triggers become voxel-grid queries and voxel materials.

---

## 1. Model

The player is a **dynamic Rapier rigid body** (capsule) driven by **velocity layers**:

1. Each tick, independent layers compute velocity contributions — *horizontal* (walk/run,
   external pushes), *vertical* (gravity, jump, ground following, launches), and optional
   *exclusive* layers (climb, swim, fly) that replace the others while active.
2. The aggregate pass sums them into a **target velocity** and writes it directly to the body.
3. The Rapier step resolves contacts. Anything that moved the body away from its target — a
   collision, a falling cluster, an explosion — is detected on the next tick as the difference
   between the body's actual velocity and last tick's contribution, **absorbed** into an
   *external velocity* term, and **decays** (friction on the ground, drag in the air).

That absorption loop is what makes the character *physically reactive* — it is shoved by falling
structures, thrown by explosions, carried by moving clusters, and pushes loose blocks — while the
layers keep the movement tight and responsive.

A kinematic character cannot be pushed by the solver; the PPC model gets that for free and the
Quantum port has already fixed the classic dynamic-controller problems (hovering, slope launches,
stair hops, double jumps).

---

## 2. Mapping: PPC (Quantum) → Dwell

| PPC Quantum | Dwell |
|---|---|
| `PPCCharacter` component (DSL) | `struct PlayerController` — plain data, `Copy` (for history buffers and snapshots) |
| `PPCConfig` asset (`FP` fields) | `struct PlayerControllerConfig` (`config.rs`) — `f32` fields, one Rust definition the server and the client both compile |
| `SystemMainThreadFilter` systems in `PPCSystemGroup` | Ordered passes `Players::step_*` run by `Players::tick()` |
| `PhysicsBody3D` dynamic, `RotationFreeze.FreezeAll`, `GravityScale 0`, no sleeping | `RigidBodyBuilder::dynamic()` with `lock_rotations()`, `gravity_scale(0)`, `can_sleep(false)`, `linear_damping(0)`, and `ccd_enabled(true)` (§6.7) |
| Frictionless `PhysicsMaterial` (created on demand) | Collider `friction(0)`, `restitution(0)`, both with the `Min` combine rule |
| `Shape3D.CreateCapsule(radius, extent)` | `SharedShape::capsule_y(halfCylinder, radius)` — same convention (`extent` = half cylinder height) |
| Crouch shape swap + `ResetCenterOfMass`/`ResetInertia` | `Collider::set_shape` with the crouched capsule; the collider's fixed mass keeps the body's mass |
| `f.Physics3D.RaycastAll` / `OverlapShape` | `VoxelQuery` (grid DDA / cell overlap) for terrain **plus** Rapier's query pipeline (`cast_ray_and_get_normal` / `intersect_shape`) for moving bodies (§5) |
| `PPCLadder` trigger entities | **Climbable blocks** with a facing property (§6.3) |
| `EntityRef` ground | `enum GroundRef { None, Terrain, Tier1Body(BodyHandle), Player(BodyHandle) }` (`query.rs`) |
| `FP` seconds for timers | **Integer ticks** (stored as ticks in the config) |
| `f.DeltaTime` | Fixed `1 / SIM_HZ` (60 Hz) |
| `PPCInputBridge` partial hook | `Input` dequantized from the `PlayerInput` datagram (§8, `net.rs`) |
| `PPCForces.AddVelocity` / `AddExplosion` | `Players::add_velocity()` / `add_explosion()`, called by the server for knockbacks and explosions (ARCHITECTURE §7.2) |
| Quantum events (`PPCJumped`, `PPCLanded`, …) | `events` bits per tick, with `IMPACTED`'s `impact_speed` and `impact_normal` (§6.10); impacts drive damage (server) |
| Quantum rollback (full-world determinism) | Server authority + local-player prediction and reconciliation (§8) |
| Unity's left-handed axes | Right-handed, Y up (Rapier, the wgpu renderer): camera-right at yaw 0 is −X (§9) |
| `PPCCameraView`, `PPCAnimatorView`, `PPCDebugView` | Client camera, eye smoothing and debug overlay (`dwell-client`, `dwell-game`; §9) |

**One implementation.** The controller lives only in Rust (`crates/dwell-physics`). The server
(`dwell-sim`) runs it natively; the browser client runs the same crate compiled to
`wasm32-unknown-unknown` inside its own module (`dwell-client`), so prediction and authority never
drift because of two implementations. See ARCHITECTURE §5.

---

## 3. State

```rust
// crates/dwell-physics/src/controller.rs
pub enum State { Idle, Walking, Running, Crouching, Sliding, Jumping, Falling, Climbing, Swimming, Flying }

pub struct Input {                    // one tick; buttons are held state, presses are detected in-sim
    pub move_x: f32, pub move_y: f32, // x = right, y = forward, camera-relative, |move| <= 1
    pub look_yaw: f32,                // degrees; yaw 0 = +Z, 90 = +X
    pub look_pitch: f32,              // degrees; positive = up
    pub jump: bool, pub run: bool, pub crouch: bool,
    pub fly: bool,                    // creative flight mode is on (Dwell addition, §6.7)
    pub fly_speed: u8,                // flight speed level (Dwell addition, §6.7)
}

pub enum GroundRef { None, Terrain, Tier1Body(BodyHandle), Player(BodyHandle) }   // query.rs

pub struct GroundInfo {
    pub grounded: bool, pub was_grounded: bool,  // THE grounded flag every pass uses (PPC semantics)
    pub normal: Vec3, pub slope_angle: f32,
    pub under_normal: Vec3, pub under_angle: f32,  // the ground under the centre: what slides (§6.8)
    pub gap: f32,
    pub ground: GroundRef,
    pub ceiling_blocked: bool, pub touching_wall: bool, pub wall_normal: Vec3,
}

pub struct HorizontalLayer { pub current: Vec3, pub external: Vec3, pub contribution: Vec3 }
pub struct VerticalLayer   { pub accumulated_y: f32, pub platform_y: f32, pub last_platform_y: f32,
                             pub target_y: f32, pub step_grace: u8 }
pub struct JumpState       { pub buffer_ticks: u16, pub coyote_ticks: u16,
                             pub jumping: bool, pub jumped_this_tick: bool }
pub struct ClimbState      { pub climbing: bool, pub ladder: Cell, pub velocity: Vec3,
                             pub has_released: bool, pub released: Cell }
pub struct SwimState       { pub swimming: bool, pub submerged: f32, pub velocity: Vec3 }  // Dwell addition
pub struct FlyState        { pub flying: bool, pub velocity: Vec3 }                        // Dwell addition
pub struct SprintSlideState { pub active: bool, pub cooldown_ticks: u16 }                  // Dwell addition (§6.9)
pub struct PlatformState   { pub ground: GroundRef, pub ground_velocity: Vec3,
                             pub base_velocity: Vec3, pub yaw_delta: f32 }

#[derive(Clone, Copy)]
pub struct PlayerController {
    pub input: Input, pub previous_input: Input,
    pub state: State,
    pub ground: GroundInfo,
    pub horizontal: HorizontalLayer, pub vertical: VerticalLayer,
    pub jump: JumpState, pub crouching: bool,
    pub climb: ClimbState, pub swim: SwimState, pub fly: FlyState,
    pub sprint_slide: SprintSlideState,
    pub platform: PlatformState,
    pub target_velocity: Vec3,
    pub face: FaceFrame,   // the face frame (§11, BIFACIAL_WORLD.md §11)
    pub events: u32,         // events:: bits raised this tick (JUMPED, LANDED, CROUCH_CHANGED,
                             //   CLIMB/SWIM/FLY/SPRINT_SLIDE_STARTED/ENDED, IMPACTED)
    pub impact_speed: f32,   // IMPACTED's hit: m/s into the surface (§6.10)
    pub impact_normal: Vec3, //   and the surface's normal, face-local
}
```

`PlatformState` has no previous position/rotation: the PPC needed them for platforms moved by
script, but Rapier moves kinematic (velocity-based) bodies by their velocity, so every carrying
body is read with its point velocity (`Physics::point_velocity`, `v + ω × r`; §6.6). `Players`
(`controller.rs`) owns the players of one physics world: `spawn`, `despawn`, `set_input`, `tick`
(the §4 pipeline for every player), `add_velocity`, `add_explosion`, and state access
(`controller`, `restore`, `teleport`, `position`, `velocity`, `feet`, `head`) for snapshots and
reconciliation.

The body and collider handles, the player's config and last step's contact normals are held beside
this struct (in `Players`), not inside it, so `PlayerController` stays a copyable value for history
buffers.

---

## 4. Per-tick pipeline

The server tick (ARCHITECTURE §4.2) runs, for every player, **before** `Physics::step`:

| # | Pass | PPC origin | Job |
|---|---|---|---|
| 1 | `step_input` | `PPCInputSystem` | `previous_input = input`; take this tick's input; switch face if across the midplane (§11); clamp `|move| <= 1` |
| 2 | `step_probe` | `PPCProbeSystem` | Ground ring (16 + centre), ceiling ring (the debug overlay's flag only since 2026-11-25: ceilings stop a rise by their contact, §6.11), 4 axis wall rays via `VoxelQuery` + moving bodies (§5) |
| 3 | `step_platform` | `PPCPlatformSystem` | Velocity of the ground under the player (`v + ω × r` for Tier 1 bodies; zero for terrain; zero for players unless `carried_by_characters`) |
| 4 | `step_fly` | — (Dwell) | Exclusive creative-flight layer while `fly` is held (§6.7) |
| 5 | `step_crouch` | `PPCCrouchSystem` | Hold-to-crouch; shape swap; feet planted when grounded, head kept in the air; stand-up overlap test; the sprint slide's cooldown and start, and its start on landing crouched (§6.9) |
| 6 | `step_jump` | `PPCJumpSystem` | Buffer + coyote (in ticks); `accumulated_y = max(accumulated_y, jump_v + platform_y)`, or sliding (steeper than `slide.min_angle`, or a sprint slide) the jump added along the ground's normal (§6.8); no coyote after a real jump; auto-jump (§6.2) |
| 7 | `step_climb` | `PPCClimbSystem` | Exclusive layer on climbable voxels (§6.3); not while flying |
| 8 | `step_swim` | — (Dwell) | Exclusive layer in water voxels (§6.4) and in the flip band (§11); not while climbing or flying |
| 9 | `step_horizontal` | `PPCMovementLayerSystem` | Absorb external; on ground steeper than 44° the slide (§6.8); else during a sprint slide the sprint slide (§6.9); else the walking rule on the whole velocity in the platform's frame: on the ground accel/reverse along the input up to the walking speed, friction above it and when nothing is held; in the air input only adds, up to `max(walk speed, |v|)`, and turns a faster body (§6.12); step-up; edge guard |
| 10 | `step_vertical` | `PPCVerticalLayerSystem` | Gravity and the air's drag (§6.15); walk-off keeps platform Y; launch detection; ground following + snap; a slide's wall launch (§6.11) |
| 10b | `step_fall` | — (Dwell) | In a waterfall's sheet (`dwell_world::falls::push_at`): drawn down and out, never rising; on the ground carried out (§6.4) |
| 10c | `step_portal` | — (Dwell) | In the top of a portal's shaft (`VoxelWorld::portals`, `PortalShafts::exit_push`): airborne and rising fast, pushed along the facing so it arcs out of the opening (BIFACIAL_WORLD.md §12.3) |
| 10a | `step_impact` | — (Dwell) | This tick's hit from the new contacts and the landing: `IMPACTED` (§6.10) |
| 11 | `step_aggregate` | `PPCAggregateSystem` | `target = exclusive ? layer.velocity : horizontal.contribution + (0, vertical.target_y, 0)`; set the body's linear velocity |
| 12 | `step_state` | `PPCStateSystem` | Priority: Climbing > Swimming > Flying > Sliding (§6.8, §6.9) > Crouching > Jumping/Falling > Running/Walking/Idle; ◆ moving is the target velocity less the platform's carry (`base_velocity`): still on a moving body is `Idle`, walking against its motion `Walking` (0.50.65) |
| 13 | `step_vitals` | — (Dwell) | Stamina and oxygen (§6.13): this tick's activity (running, swimming, treading water) spends stamina, else it rests; the head under water spends air |
| — | *`Physics::step(1/60)`* | Quantum physics step | Contacts resolved; deviations are absorbed next tick |

Each pass's behaviour is exactly the PPC Quantum system's, including its fixes over the Unity
package (listed in the PPC `Quantum~/CHANGELOG.md`): single shared `grounded` flag that turns off
while rising faster than the ground; stair "stay on ground" probe reach; ground following with
one-tick snap (no hovering, no slope launches); capsule always centred on the body during crouch;
no double jump from coyote time; ladder face snap, jump-off launch, look-down threshold. As in
Quantum, the passes run pass-major (each pass for every player, then the next pass). Before the
passes, `tick` makes sure terrain collision exists around every player and syncs changed chunks
(§5), then reads each player body's contact normals from the last step (`Physics::contact_normals`,
at most 8, from Rapier's narrow phase). Sines, cosines and the like come from `libm`, so native and
WASM builds compute them identically (§8.3).

**Dwell deviations** (each covered by a test in `crates/dwell-physics/tests`):
- **Blocked motion is not absorbed.** The PPC absorbs *any* difference between the body's velocity
  and last tick's contribution, including the velocity a wall removes while the player walks into
  it. That leaves a phantom push-back that never decays in the air (air drag 0), so a player
  holding forward against a block could not jump onto it — the core voxel move. The horizontal
  layer therefore removes, per contact normal of the body's contacts in the last step, the part of
  the deviation that only cancels the player's own push into that contact: `into` is last tick's
  whole target velocity (horizontal contribution and vertical target) into the normal, and at most
  `into × |horizontal part of the normal|` is removed along the normal's horizontal direction.
  Counting the vertical drive matters on stairs: the ground snap drives the capsule down into the
  edge of the step it is leaving, and that edge's sideways push-out would otherwise become momentum
  that carries the player down several steps (`stepping_down_a_stairs_corner_gains_no_momentum`).
  Pushes by moving bodies are still absorbed.
  The contacts are the manifolds with a point within Rapier's prediction distance
  (`Physics::contact_normals`), not those with solver contacts: when a pair has several manifolds
  (a player on a terrain chunk's collider and against its wall) Rapier solves merged clusters and
  leaves the manifolds' solver contacts empty, which hid every contact and brought the phantom
  push back (`a_jump_always_clears_a_one_block_step`,
  `crouching_against_a_wall_never_moves_the_player_backwards`).
- **Edge lift is not absorbed.** The same holds vertically. Driving forward into a contact whose
  normal faces partly up (a block's top edge under the capsule's rounded bottom, while jumping
  over it) deflects the drive upwards by `into_h × normal.y` per contact, where `into_h` is last
  tick's horizontal contribution into the normal; the horizontal pass sums this *drive lift*. In
  the air, the vertical layer takes it (at most the upward deviation) out of the deviation before
  absorbing it. Absorbed, it acted as a second jump while clearing a block (apex 2.1 m for a 1.25 m
  jump, landing far past a lone block) and floated the player up a staircase of full blocks on a
  single jump (`clearing_a_blocks_top_edge_does_not_launch`,
  `one_jump_climbs_one_step_of_a_diagonal_staircase`).
- **Edge lift is not a launch.** While grounded, the launch check (an upward deviation above
  `explained = max(target_y, ground's vertical velocity)`) also subtracts the drive lift: the
  solver rolls the capsule over the edge of a step just climbed with up to ~2.6 m/s of upward
  velocity, which would otherwise read as a launch.
- **The step-up** (`try_step` / `find_step` in `controller.rs`; reworked 2026-10-20 after the
  owner's playtest: *"player step up doesn't always work, sometimes you get hung up on the step and
  run into it instead"*). The PPC's TryStep casts one ray down `radius + step_probe_distance` ahead
  along the move. At more than ~15° off a step's normal that point lies in front of the face, so
  the player slid along the step instead of climbing it (564 of the 903 approaches in
  `tests/step_up.rs` failed: everything 20° or more off the normal, slow approaches that stalled
  against the face for a tick first, the second of two stairs, outside corners, and a ramp up to a
  step, where the step was measured from the feet rather than the ground at its foot). It also
  lifted the player into a low ceiling. Now, in the horizontal pass, after this tick's velocity is
  known and only while grounded (and not on ground that slides):
  1. **Directions.** The step is looked for along the tick's horizontal velocity (relative to the
     ground) and, when it differs by more than 10°, along the move input's direction.
  2. **The face.** Rays from the capsule's axis over the front half circle (7 directions, 30°
     apart) at `step_face_heights` above the feet (0.05 m for short steps, 0.25 m to see over the
     ground rising to a step on a ramp) find faces steeper than `max_slope_angle` (walkable ground
     rising ahead is a slope: the ground following walks up it, with no step-up). A face counts
     when the move goes into it (at least cos 87°) and the capsule reaches it this tick: the axis's
     distance to the face's plane, less the tick's travel into it, is under `radius` + 5 mm.
     Faces are tried nearest first.
  3. **The top.** The ground at the face's foot is read 2 cm in front of it; its rise above the
     feet (a ramp up to the step) may be at most `step_max_rise` (0.25 m). The step's top is read
     `step_probe_distance` (5 cm) past the face, from `max_step_height` + 5 cm above the foot: it
     must be at most `max_step_height` above the foot and no steeper than `slide.min_angle` (never
     onto ground that slides, §6.8). The lift is the top less the feet (the step plus the rise).
     A face's top need not be level (on ½ m cells the side of a ½ m ramp beside one
     a row lower rises along the face), so the top is read at each of the face's hit points and
     the highest is used (the first of equal ones, so level steps are as before). Reading only the
     first ray's point could take the face's low end, and the lifted capsule then hit the high end:
     a walker stopped against the side of a ramp (`tests/ramps.rs`, diagonal hillsides).
  4. **Room.** The capsule (slimmed by 2 cm) must fit lifted (a ceiling over the step stops it),
     shifted, and after this tick's and the next tick's move.
  5. **Footing.** The ground ring (radius `0.9 × radius`) must stand on the step after the move,
     so the ground snap does not pull the player back down: the axis within `ring_radius −
     step_footing` of the face. The player keeps moving at its own velocity (the step is a lift,
     not a forward jump), and on the tick after a step-up the vertical pass **holds** the step's
     height (the ground snap ignores the gap, and the probe reaches down two steps that tick, so the
     player stays grounded), so two ticks of motion may take the axis over. When they don't (a slow
     crouch-walk, or nearly along the face) the step also **shifts** the player toward the face by
     the shortfall; at a step's outside corner, toward the step's top in 2 cm steps up to 12 cm.
     The shift is part of the tick's movement: that tick's horizontal contribution drops by
     `shift / dt` along it (never below zero, `pay_nudge`), so a step-up never moves the player
     faster than its speed (`stepping_up_never_moves_the_player_faster_than_its_speed`).
  6. The player is lifted (and shifted); the probe's ground for the vertical pass becomes the
     step's top (gap 0, its normal), so the ground following doesn't add the slope it stood on.
  All of it is voxel and Rapier queries in the face-local frame, the same on the server and the
  predicting client (`tests/step_up.rs` passes under `wasm32-wasip1` too, and the golden trace
  matches there).
- **Step grace.** For 6 ticks after a step-up, only an upward deviation above 1.5 m/s counts as a
  launch: the solver nudges the capsule up as it crosses the step's edge.

---

## 5. Voxel queries (probes)

The PPC probes are generic physics ray casts. Dwell answers them from the **voxel grid** for static
terrain and from **Rapier** only for things that move:

```
struct ProbeHit { distance: f32, point: DVec3, normal: Vec3, ground: GroundRef }

cast_ray(origin, dir, max, me, bodies) -> Option<ProbeHit>:
    a = cast_voxels(origin, dir, max)              // Amanatides–Woo walk over the cells' shapes
    b = bodies ? cast_bodies(origin, dir, a.distance or max, me) : None
                                                   // Rapier ray cast, Tier 1 + Character groups, excluding me
    nearest(a, b)

overlaps_solid(capsule, me):                       // crouch stand-up
    overlaps_voxels(capsule)                       // exact capsule axis–shape distance per cell
      || rapier.intersect_shape(capsule, Tier 1 + Character groups, excluding me)
```

Why:
- **Exact and cheap.** A DDA over a few cells is far cheaper than ~40 mesh ray casts per player
  per tick (the PPC's main cost: 16 characters ≈ 3.3 ms/tick in Quantum). It scales to many players
  on one server.
- **No seam artifacts.** Grid normals are exact face normals; there are no triangle-edge normals
  at chunk or mesh seams.
- **Same answer on server and client**, since both hold the same chunk data.

**Built** (`VoxelQuery`, `query.rs`):
- `cast_voxels` walks cells Amanatides–Woo style and intersects the ray with each cell's *shape*
  from the block shape table (`dwell_blocks::shape::ray_enter_shape`; the baseline's solid blocks
  are all full cubes). A hit is the ray *entering* a shape from free space; faces lying against a
  solid neighbour are internal, so a ray that starts inside solid terrain only hits after leaving
  it (like a surface mesh). Positions are double precision (`DVec3`, ADR 0011); the walk runs in
  `f32` relative to the origin's cell, and segment–box distances relative to the capsule centre, so
  probes are equally exact anywhere in the 8,192 km world.
- `cast_bodies` is a Rapier ray cast restricted to the `Tier1` and `Character` collision groups,
  excluding the player's own body. `cast_ray` returns the nearer of the two. A ring of probes
  first asks the broad phase once (`bodies_near`) and skips Rapier when no moving body is in reach
  — the common case — which keeps 64 players' passes at ~0.48 ms/tick (Release; ~0.51 ms
  ~8,000 km from the origin, measured before Phase 16 moved the far-origin runs to ~49 km).
- `overlaps_solid` tests the vertical capsule against solid cell shapes exactly (axis segment to
  shape distance, `vertical_segment_distance_sq`) and against moving bodies with Rapier's
  `intersect_shape`. `submerged_fraction` samples the centre column (liquid or flooded cells).
- `FaceQuery` (`frame.rs`) wraps these for a face-B player's mirrored frame (§11).

**Terrain collision** (`TerrainCollision`, `terrain.rs`): one static body with one Rapier (Parry)
`Voxels` collider for the whole world, holding the cells of the chunks around players that collide
as full cubes (shaped cells — the generated ramps — are each chunk's triangle mesh, below). Parry
classifies each voxel by its neighbours, so the capsule slides across voxel edges and chunk borders
without catching on internal edges (`walking_across_chunk_seams_in_every_direction_never_loses_the_ground`:
no loss of ground crossing chunk borders in 8 directions). With `f64` positions it is exact anywhere
in the world, so it needs no regions, anchors or seams between bodies. **Shaped cells** (Phase 18)
collide as one Parry `TriMesh` per chunk (`FIX_INTERNAL_EDGES`, at the chunk's corner) of their
derived shapes' faces that no neighbour covers, and so do octagonal logs (0.51.0, ADR 0072: the prism of `dwell_blocks::octagon`, squared where same-axis logs join); a chunk's collision reads a two-cell apron: a
chunk is rebuilt when it changes, and a chunk with shaped cells also when any of the 27 chunks
around it changes stamp or collision revision (an empty chunk watches only itself; full cubes read only their
own cells, 0.49.29). The collision revision (`Chunk::collision_revision`, 0.49.34) counts only the writes
that change a cell's collision class (`dwell_blocks::collision_class`: nothing, or its shape): water
rising or falling in a cell, a ramp flooding, rebuild nothing. Crossing between chunks'
meshes keeps the ground (`walking_a_grass_field_across_chunk_seams_never_loses_the_ground`).
- Chunks are added on demand: each tick, `Players::tick` makes sure every chunk within
  `3 m + min(2 ticks of travel, 64 m)` of each player is in the collider. Each loaded chunk keeps
  its stamp, collision revision and a bit mask of its solid cells; a chunk with no solid cells keeps no mask,
  so passing through the sky (fast flight) costs no memory per chunk. Every 64 ticks, chunks more
  than 2 chunks from every player are dropped.
- **[built, 0.49.42]** A chunk's full cubes go into the `Voxels` collider a little a tick: Parry takes
  a cell at a time (`set_voxel`, ~130 ns natively, a buried chunk's 32 768 cells 3–4 ms; several
  times that in the browser), and a 200 m teleport into the hills put two such chunks in on one tick
  (10–17 ms natively). `TerrainCollision` keeps the cells the collider holds per chunk (`applied`)
  apart from the cells it should (`solid`), and the chunks behind; each `tick_terrain` ends with
  `catch_up`: every behind cell within the players' reach (the box above) and the pieces' boxes at
  once — an edit's near cells the same tick, as before — then up to `COLLISION_CELLS_PER_TICK`
  (8,192) more, in a fixed order (server and prediction alike; a phone's prediction takes 1,024,
  `Players::set_collision_cells_per_tick`, the cells in reach the same); dropped chunks' cells come out the
  same way. `ensure_box` puts its box's cells in at once. Counted as `collisionCells`
  (`Server::tick_counts`; `dwell-sim` `tests/teleport_cost.rs`: ≤ 8,829 cells a teleport's tick,
  65,536 before).
- **[built]** The chunks a moving player is heading into are built before its reach (above) gets
  there (`TerrainCollision::ahead_chunks` / `ensure_ahead`, `CollisionAhead`, WORK_QUEUE item 16): the
  chunks within the reach plus `margin_metres` (1 m) of the path `seconds` (1 s) of travel along the
  velocity (at most `max_metres`, 48 m; within the 2 chunks kept), nearest first, at most
  `chunks_per_tick` a tick (2; a phone's prediction 1, `shared/render/streaming.json`
  `collisionAhead`), for a player moving at least `min_speed` (1 m/s). A chunk is built ahead only
  once the world holds (or generates) the 26 around it: a streamed chunk's shapes read its
  neighbours, and one built before they arrive is rebuilt in the tick they do. `catch_up` puts those
  chunks' cells in first from its background budget. What is built ahead only arrives sooner (the
  reach's cells are all in either way), so the player moves the same (`tests/collision_ahead.rs`,
  both faces); `CollisionStats` counts the chunks built when reached (`reach_loads`, 0 once a moving
  player is loaded), built ahead, and the cells the reach put in.
- Rapier caps body speed at 400 m/s by default; spawning a player raises the world's limit to
  cover creative flight at its top speed (`Physics::raise_max_linear_velocity`, §6.7).

Rules that keep the grid and the physics world consistent:
- A voxel edit updates the collider **in the same tick** on the server: `TerrainCollision::sync`
  (run in every `Players::tick`, before the passes: `Players::tick_terrain`, the server's `terrain`
  tick phase) re-reads every loaded chunk whose stamp or collision revision changed — edits,
  streamed or replaced chunks, not water — once a tick each, and sets only the cells that differ.
  Block edits (ARCHITECTURE.md §6.5) apply at the start of the server step, before that pass; the
  client applies a `VoxelModification` to its streamed world and its prediction world syncs the
  same way before its next predicted tick (`a_block_placed_in_front_is_collided_with_in_the_same_tick`
  in `scenario.rs`, and
  `a_block_placed_by_one_player_blocks_another_on_the_server_and_in_its_prediction` in
  `crates/dwell-sim/tests/netcode.rs`).
- Probes read voxels from the world (`VoxelWorld::read`, generating a chunk if needed), so a probe
  and the collider see the same cells.
- Non-cube voxel shapes (the ramp pieces) extend the DDA through the block shape table
  (`VoxelQuery::shape`); the probe interface does not change.

---

## 6. Voxel-specific behaviour

### 6.1 Dimensions tuned to the grid
The PPC default capsule (radius 0.5, height 2.0) is exactly one block wide and cannot pass
through a 1-wide, 2-tall doorway. Dwell's defaults (§7): **radius 0.3, height 1.8** (fits 1×2
openings), **crouch height 0.9** (fits 1-tall crawlspaces with skin to spare).

### 6.2 Blocks, steps, slopes
- **Natural ground is shaped once, at generation** (Phase 41, [`HALF_HEIGHT_GRID.md`](./HALF_HEIGHT_GRID.md)):
  on ½ m cells the generator tops natural columns with stored cardinal ramps — a ½ m ramp (26.57°,
  walked) or a 45° ramp of two cells (it slides, §6.8) — and everything else is flat cells: ½ m
  steps, walked up by the step-up (§4). Nothing reshapes when a block is placed or broken. The
  probes (§5) read the cells' shapes (`VoxelQuery::shape`, `FaceQuery::shape`, turned over on face
  B), and the terrain collider holds shaped cells as per-chunk triangle meshes (§5). The suites
  build cube geometry from `dwell:sandbox_floor` (`cube_block()`), and `tests/ramps.rs` walks
  generated ground: the playgrounds' columns (standing on every one rests unless it slides), walks
  along every row and column without a launch, a ½ m rise and a placed ½ m block stepped onto, a
  grass field across chunk seams, a placed block beside a standing player leaving its ground alone,
  the 45° ramp's foot, and diagonal hillsides — at the origin, far out and on face B. Slope logic
  matters on **Tier 1 bodies** (rotated clusters; ramps in the tests are rotated Tier 1 boxes,
  `walks_up_and_down_a_20_degree_ramp_staying_grounded` and the 45° ramps of `tests/slide.rs`), and
  half-height steps (stairs, the scenario's step) are static Tier 1 boxes (`PlayerTestWorld::half_step`).
  (Phase 18's adaptive blocks, shaped from their neighbours at use, were removed with ½ m cells.)
- `max_slope_angle` is **56°**: the steepest *ground*; steeper faces are walls. Ground steeper
  than `slide.min_angle` (44°) slides, so the 45° ramps slide and stay ground. (It was set above
  Phase 18's adaptive saddles' 54.74°; at 50°, a short-lived tuning, a player put on a saddle rested
  on its face ungrounded.)
- The bifacial world puts a second face on the disc's underside, where up is −y; the controller
  runs in a face-local frame there (§11, [`BIFACIAL_WORLD.md`](./BIFACIAL_WORLD.md) §6).
- `max_step_height` 0.55 m (PPC: 0.45): half-height steps (0.5 m) are stepped up without leaving
  the ground, full 1 m blocks need a **jump** (jump height 1.25 m clears one block); step-up also
  applies to Tier 1 bodies (the step's rays cast moving bodies too). It works from any approach up
  to 87° off the step's normal, at any speed, onto two-step stairs, round outside corners, beside
  walls and at a ramp's top (§4, `tests/step_up.rs`). Walking off a 1 m ledge is a
  short fall (larger than the step reach), so there is no stair snapping on full blocks
  (`a_one_metre_ledge_is_a_fall_not_a_step`).
- **Auto-jump** (Dwell addition, config `movement.auto_jump`, on in the touch preset
  `PlayerControllerConfig::touch()`): when grounded and not crouched, moving into a 1-block
  obstacle (top between `max_step_height` and 1.05 m above the feet, probed 0.2 m beyond the
  capsule) with 2 free cells above it triggers a jump. It runs in-sim, so it is predicted like any
  other input.
- **Edge guard** (Dwell addition, optional, off by default): while crouched and grounded, the
  horizontal layer zeroes, per axis (X, Z), movement after which no ray of the ground ring would
  find ground within `max_step_height` (classic sneak-at-edges).

### 6.3 Ladders as voxels
- PPC ladders are trigger colliders with a `PPCLadder` component. In Dwell a ladder is a
  **climbable block** in the block data (`shared/blocks`, `"climbable": true`) with a **facing
  property** (`dwell:ladder[facing=north|east|south|west]`); the generated state table gives each
  state's `climbable`, `facing` and `climb_speed_scale`.
- Detection: a climbable cell the capsule overlaps **within `climb.grab_reach` (0.25 m) of its
  plate's front** (the capsule against the slab of the cell from the plate to that far in front of
  it; owner, 2026-10-29: "the pull … should only stick out a little from the ladder itself"; was
  the whole cell, `a_ladder_grabs_only_near_its_plate`). The ladder is a thin plate (0.1 m) on the
  cell's back face; the ladder frame (facing axis, plate position) comes from
  the cell and its facing, replacing the trigger box's transform and extents in the climb velocity
  and the jump-off direction. The face snap therefore holds the capsule against the wall the
  ladder is mounted on.
- A contiguous ladder column counts as one ladder for `released` purposes: a ladder you let go of is
  not re-grabbed until the capsule has left every cell of that column, **or a jump** (Dwell,
  owner 2026-10-21): `perform_jump` (from the ground, coyote time or auto-jump) clears
  `has_released`, so a player who got off a ladder but still stands in its cells grabs it again by
  jumping. A jump *off* a ladder (jump pressed while climbing) never clears it, since the jump layer
  is skipped while climbing, and it sets `jumping` like any jump, so no coyote jump follows it to
  pull the player back on. The jump that grabs isn't also read as a jump off that tick, and landing
  lets go only while climbing down (`vertical < 0`), so a jump-grab from the floor holds on
  (`a_jump_in_a_ladders_cells_after_getting_off_grabs_it_again`,
  `jumping_off_near_the_floor_and_tapping_jump_again_does_not_re_grab`). Standing at the
  column's foot while climbing down lets go too, landing or not: a ½ m ladder is climbed down
  without ever leaving the ground (owner, 2026-10-29;
  `walking_down_a_half_metre_ladder_lets_go_at_the_bottom`).
- **The top of a ladder column is a floor** (owner, 2026-10-29: "stand on top of the ladder … no
  magnetism on top of it, and it's solid on top"; only the ladder itself, the 0.1 m plate's top):
  the controller's downward probes meet it (`VoxelQuery::cast_voxels`, `ladder_top`), one way — a
  climber's ground probe passes it (`without_ladder_tops`), and no body or block collides with it.
  Standing on it doesn't grab the ladder; looking down and walking forward out past the plate's
  front grabs the ladder under the feet and climbs down it, as off a ledge onto its ladder
  (`a_ladders_top_is_solid_to_stand_on`,
  `from_a_ladders_top_looking_down_and_walking_forward_climbs_down`).
- Targeting (§6.5 of the architecture) is not the climb zone: the crosshair meets only the ladder's
  plate, its `selectionBox` (⅛ m against the wall, turned per facing), while the climb zone stays
  the whole cell.
- **Over the top** (voxel adaptation): while climbing, a column's climbable region reaches 0.6 m
  above its top cell, and within 0.3 m of the top, climbing up also moves towards `−facing`
  (without the face snap), so the player gets onto the ledge the ladder leans on. (PPC ladder
  triggers overhang their ledge instead; a voxel ladder cell cannot.) That extra reach only keeps
  a climb going, it never starts one: grabbed from the ledge, the face snap would pull the player
  back against the ledge and block the way down. Getting on at the top means stepping off the
  ledge onto the ladder cells themselves.
- The climb speed is `climb.speed × climb_speed_scale` of the ladder's block state, so other
  climbable blocks can climb at their own speed by data alone.

### 6.4 Water (Dwell addition)
- `submerged` = fraction of the capsule height inside water (liquid or flooded) cells, sampled in
  the centre column. Above `swim.enter_fraction` the exclusive **swim layer** takes over: move
  input in the look direction (pitch included), jump = ascend, crouch = descend; the body's
  velocity is pulled towards that wish velocity with exponential `drag`, plus buoyancy
  `buoyancy × (submerged − float_fraction)`, so a player at rest floats with 70 % submerged (eyes
  above water). Below `swim.exit_fraction` it hands back to the normal layers (hysteresis) with the
  current velocity; holding jump at that moment jumps out (onto a bank). The layer holds the other
  layers exactly like the climb layer does, so leaving the water is not read as an external force.
  Water 1 m deep (≤ 0.55 of the capsule) is walked through.
- **Currents** (Phase 53 G3a, WATER_SURFACE_GRID.md §2c): out of the flip band's dry part the swim
  layer's wish velocity has the water's current where the body is added (`VoxelWorld::currents`,
  the same vector face-locally), so an idle swimmer drifts with it and swimming is in the water's
  frame (`a_swimmer_drifts_with_the_current_and_swims_in_the_waters_frame`, both faces).
- **A portal's exit push** (BIFACIAL_WORLD.md §12.3; owner 2026-11-12: "land beside the hole"):
  `step_portal`, after `step_fall`, not while climbing, flying, swimming or grounded, asks
  `VoxelWorld::portals` (`dwell_world::portal_shafts`, filled from the generator and seed by the
  server and by the client's `Game::set_world`, so the prediction pushes as the server does; nothing
  new on the wire) whether the body is in a shaft's footprint with its feet within `exit.depth` m
  over the opening, rising, and having passed the opening at `exit.minRise` m/s or more
  (`rise² + 2g·(feet − top)` under the player's gravity; over the opening, clear of the shaft's
  wall a player who walked in rises against, BUGS.md #107); then it adds `exit.push` × dt along the
  face-local facing to the horizontal `external` (kept in the air as momentum, like a fall's push).
  A jump and a ladder climb are never pushed (`tests/portal_exit.rs`; the portals have no ladder since 0.76,
  `tests/predictor.rs`).
- **Waterfalls** (Phase 53 G6, WATER_SURFACE_GRID.md §2e; owner 2026-11-06: a fall pushes what is in
  it down and out by how much flows, and can't be swum up): `step_fall`, after the vertical layer and
  not while climbing or flying, asks `dwell_world::falls::push_at` (the falls found from the water
  cells and the current table, the same on the server and in the prediction, so nothing new is on
  the wire) whether the capsule overlaps a fall's sheet (beyond its lip by `reachM`, from its landing
  to its lip). In one, swimming, the swim layer's velocity, and in the air, the horizontal
  `external` and the vertical layer's velocity, are drawn toward the falling water's
  (`pushOutMs` out, `pushDownMs` down, at `pushRate`, each by the fall's strength: its flow per metre
  over `fullFlowM2s`, `shared/fluids/falls.json`), only further out and down, and never upward: a
  jump or a swim up it is cancelled. On the ground, where the ground's friction would win against an
  approach each tick, the body is carried out at the water's speed. Tests: `waterfall.rs`
  (`standing_under_a_fall_pushes_the_player_out_from_the_lip`, `a_fall_cant_be_jumped_up`,
  `a_swimmer_below_a_fall_cant_swim_up_it`; the mirror suite runs them on face B).

### 6.5 Terrain changing under or into the player
- **Block removed under the feet:** the next probe finds no ground → walk-off rules apply (keep
  platform Y, start falling). No special case.
- **Block placement into a player:** the server rejects any placement whose cell overlaps a
  player capsule (inset by a small skin). This also covers placement into *other* players.
- **Re-bake** (ARCHITECTURE §7.3): cells overlapping players count as occupied; a player standing on
  the re-baked body changes its ground from `Tier1Body` to `Terrain` in the same tick.
- **Collapse onto a player:** handled by physics (shoved, knocked down) and by crush detection (§6.6).

### 6.6 Interaction with Tier 1 bodies and other players
- **Being pushed / hit:** natural solver response; absorbed as external velocity and decayed.
  Uncapped: a body swung into a player throws them as hard as the solver says (owner, 2026-11-08: "we
  shouldn't be capping player kick like that"; a 900 kg log at 10 m/s throws them at ~9.3 m/s).
- **Pinned, not squeezed out [built, BUGS.md #52].** The capsule is frictionless, so a body coming down
  on a grounded player (a felled trunk's slanted underside) could only squeeze it out sideways, at the
  descent over the slant's slope, unbounded as the slant flattens (155 m flings). A Rapier contact hook
  (`physics::PinchGrip`, every `Physics::step`; the player's collider sets
  `ActiveHooks::MODIFY_SOLVER_CONTACTS`) gives a piece's contact whose push-out normal toward the
  player points down (face-local y < −`PINCH_MIN_DOWN`, 0.5) the piece's own friction
  (`PIECE_FRICTION`, 0.8): the player is held or carried at the body's speed there. The ground, walls,
  side hits and other players stay frictionless. The same in the prediction (its `Physics`).
- **Riding:** `step_platform` uses the Tier 1 body's linear + angular velocity at the player's
  position, its spin turning that point about the body's centre of mass through the tick's angle
  (0.76; a spin over 1 mrad/s: the arc, not the tangent `ω × r`, which spiralled a rider outward on
  a turning boat); the horizontal layer accelerates in that frame, and the vertical layer follows its
  vertical velocity, so standing on a falling slab or tipping tower needs no input. `yaw_delta`
  turns the camera with rotating bodies (clamped to `max_platform_yaw_speed`). In the prediction a
  piece's stand-in carries on by its velocity and turns on by its spin between snapshots, and a
  snapshot's correction of its present eases out over 0.1 s (`predictor.rs` `EASE_SECONDS`; replays
  meet it where the server had it), so a rider on a turning, bobbing boat isn't jolted (owner,
  2026-11-24). Other players standing on a body are drawn at their spot on it as it is drawn
  (`Pieces::ride_drawn`).
- **Push strength [built for pieces, 0.41.5; a person's push, 0.41.6].** The aggregate pass sets
  velocity directly, which by itself would let an 80 kg player shove a 20-tonne cluster. A piece
  slow enough (the server's `holdSpeed`) is held from players' contacts by a dominance group, and
  the **push pass** (`step_push`, after the aggregate) moves it instead. A piece touched from the
  side (within `Physics::TIER1_CONTACT_REACH`, 0.1 m: Rapier holds a player that far off a dominant
  or kinematic body without touching it) is pushed toward the player's speed into it (its velocity
  or its input's wish, the larger) by a person's push: `max_push_force` at a standstill, falling
  linearly to nothing at that speed. On the ground (`ground_friction`: short rays down from the
  body's bottom face; Rapier's average of the two colliders' coefficients, 0.4 on terrain, 0.8 on
  another piece) the push must first beat its friction, so a body slides at the speed where the two
  meet: a 700 kg log (a 1 m log block) at ~0.5 m/s walking (owner, 2026-11-03), a ½ m log at ~2.7
  m/s, ½ m of stone not at all. Afloat nothing holds it but its mass and the water's drag. The
  server applies the push plus the friction its solver takes back; the pass records the push less
  the friction (`Players::pushes`) for the prediction, which moves its kinematic stand-in by it
  (docs/BUILT_BODIES.md §6). A contact lost for up to `PUSH_GRACE_TICKS` (4) keeps the push
  (`PlayerController::push`), and the player keeps up with what it pushes (its velocity raised to
  the body's along the push), so a body gliding off doesn't lose its pusher. Standing on a held
  body presses it down (`press`): the player's weight at the bodies' gravity each tick and the
  momentum a landing took, at the feet (owner, 2026-11-03: jumping on a log pushes it down, with a
  true force). Other bodies (moving platforms) are not pushed. `pushable_mass_limit` is unused.
  The player is still fully pushed *by* a body. Clusters (Phase 20) are not yet in this.
- **Crush [planned, Phase 20]:** from the player's contacts. A player with contacts of roughly
  opposing normals (dot < −0.7) where one is a Tier 1 body approaching faster than `crush_speed`,
  sustained for `crush_ticks`, is crushed (damage/death, ARCHITECTURE §9.6).
- **Other players:** both are dynamic bodies. Standing on a head is grounded but not carried unless
  `carried_by_characters` (PPC default: off).
- **Gravity mismatch (intended):** players use the PPC's snappier `gravity` (20 m/s², Source feel);
  Tier 1 bodies use world gravity (9.81 m/s²). A player standing on a free-falling slab falls faster
  than it, so they stay on it instead of floating off.

### 6.7 Creative flight (Dwell addition) **[built, Phase 4]**
A flight mode for the player's own body — server-authoritative and predicted like every other
layer — so a player can rise from the ground to see the whole world (ARCHITECTURE §6.6).
- **Input.** `fly` is a *mode* bit held in every input frame while flight is on (`input_buttons::FLY`);
  the client toggles it (`dwell-game`'s `FlightToggle`: the F key, `input::FLY_KEY`, or the touch
  Fly button; Jump pressed twice is two jumps — owner, 2026-10-15). The server clears the bit for players its flight policy
  excludes, and for everyone in a game mode without `flight` (adventure; ADR 0065) (`dwell-server --flight everyone|ops|nobody`, default everyone; `Welcome` says whether
  this player may fly), so a client that sends it anyway just walks.
- **Layer.** `step_fly` runs before crouch, so flying cancels climbing and swimming and stands a
  crouched player up (the exclusive rule of `step_crouch`). While flying there is no gravity: the
  body's velocity is eased towards the wish with exponential `fly.drag` — from the move input where
  the camera looks (forward tilted by the look's pitch with `fly.follow_pitch`, on: fly where you look,
  BUGS.md #155; `controller::fly_direction`), up with jump, down with crouch on top — at
  `fly.speed × run × fly_speed_factor(input.fly_speed)` (run = `fly.run_factor` while running,
  else 1), the same at every height (owner, 2026-10-26: the speed-up with height was removed).
  `input.fly_speed` is the **speed slider's level** (0–`FLY_SPEED_MAX_LEVEL` = 11, carried in bits
  4–9 of the input's `buttons`, protocol v9): `fly_speed_factor(L) = 2^(L/2)`, computed with
  `libm::ldexpf` and the correctly rounded `sqrt(2)` so native and WASM agree exactly. Level 0 is
  8 m/s walking (20 m/s running); level 11 (2^5.5) is 362 m/s walking, 905 m/s running. The top
  was 20 until 2026-10-26: from level 12 the server could not generate terrain as fast as the
  player crossed it (`docs/BUGS.md` 1). At speed, collision
  around the player is built a couple of ticks ahead (its reach is capped at 64 m of travel), and
  the server has to generate the chunks being flown through. Faster than about 64 m per tick near the terrain, the player may pass
  through ground whose collision is not built yet, and the view runs ahead of streaming. Collision
  is unchanged — the player body's continuous collision detection (Rapier CCD) keeps a fast dive
  from tunnelling into the ground (`diving_at_the_bands_top_speed_stops_on_the_ground`).
- **No world limit** (Phase 16, ADR 0025 D3): the build sphere bounds building, not movement, so
  there is no flight ceiling and no rim limit; players fly anywhere (`flight_is_not_bounded_by_the_build_sphere`).
  Only the wire format's range holds a position: |x|, |y|, |z| stop at `fly.position_limit`
  (`POS64_LIMIT` − 1 km), the velocity clamped to arrive exactly. Spawning a player raises the
  physics world's velocity limit (Rapier's default is 400 m/s) above the fastest flight speed.
- **Far flight and gravity per grid** (MOON_WORLD.md §7.1, M-7 partial). `Players::set_far_fly_speed`
  gives flight a least speed (the server sets it from the distance to every grid's slab, `grids.json`
  `travel.farFlight`: 0 within 2 km, then 0.12/s × the distance up to 20 km/s), so the moon's ~597 km
  take about 90 s. `Players::set_gravity_scale` (a grid's `gravityScale`, the moon's ⅙) scales
  gravity wherever the layers apply it (fall, swim band, slides, the vertical layer) with the jump's
  take-off speed kept, so a jump rises 1/scale as high (scale 1: the same bits). Neither is on the
  wire: the predictor predicts the slider's speed and home gravity until M-7b's client follow-up. The
  server (M-7b, MOON_WORLD.md §7.2) sets both on every player each tick (far flight from its world
  position; the grid's scale when carried in, home's when carried home: 1, the moon world's ⅙,
`moonworld.json` `gravityScale`, which its players also spawn with, `Players::set_spawn_gravity_scale`) and runs an away player's
  controller in its grid's space; `travel::carry` moves it between the spaces. A player
  moved into another grid's space keeps its controller state (`restore`) and takes that grid's face
  (`settle_face`, the vertical state mirrored as at a midplane crossing).
- **Leaving flight** hands back to the normal layers with the current velocity, like leaving
  water: the player falls, and a hard landing does impact damage (§6.10). Landing while flying does
  not end flight (the vertical layer, which reports `LANDED`, is skipped), and flight is exempt
  from impacts, so flying into the ground, a wall or a ceiling is harmless.
- **Prediction.** The client normally waits for the terrain around the player before predicting
  (collision needs it); a flying player keeps predicting, since flight outruns chunk streaming and
  the server's collision corrects any difference (`dwell-game`'s `gate::prediction_may_run`).
  While it waits, a player the server moved more than the snap distance (a local world's dev
  teleport, DEV_TOOLS.md) takes the server's place at once (`game.rs` `moved_by_server`), so the
  terrain it waits for is the terrain there, not where it was (which the server stops streaming).

---

### 6.8 Sliding on steep ground (Dwell addition) **[built]**
Owner (2026-10-15): *"Make the player slide on steep >44° slopes, give the player some control,
and make sure there are relevant sound effects"* and *"Stairs will be their own thing later on.
Ramps steeper than 44° will slide."* The defaults below were chosen for this; the tunables are
data (`PlayerControllerConfig::slide`, §7).
- **When.** A player slides while grounded on ground **under its centre** steeper than
  `slide.min_angle` (44°): `PlayerController::sliding` = not climbing, swimming or flying, grounded,
  `ground.under_angle > min_angle`, and the ground is not another player (a capsule's round head
  is not a slope). The test is `> 44°`, not `≥ 45°`, so an exact 45° face slides whatever the
  rounding of its normal. `under_normal` / `under_angle` come from the probe's centre ray (else the
  ring's nearest hit): the ring's nearest hit, which the ground following uses, can lie across a
  crest, whose face would push the player back onto the crest — a player balanced on every ridge.
  27°–44° ground is walked and rested on as before. All of it runs in the face-local frame (§11),
  so the slope's down is the face's down on face B too.
- **How it moves.** The slide replaces the walking part of the horizontal layer (`slide()` in
  `controller.rs`); the vertical layer's ground following keeps the body on the slope as when
  walking. With θ the slope and `down` its horizontal downhill direction, the slope pulls with
  `g (sin θ − friction cos θ)` (`slide.friction` 0.3; g = 20 m/s²) along the slope, less the air's
  drag (§6.15); quantities along the slope are taken to the horizontal with `cos θ`. There is no
  terminal speed (owner, 2026-11-25: "I definitely want to remove the two speed caps"; it was 14
  m/s, 16.1 crouched): only holding up the slope brakes, at `brake_deceleration`, toward
  `terminal_speed × (1 − brake × hold)`. A crouched slide fast enough to slide on is the sprint
  slide's (§6.9) on steep ground too.
- **Momentum.** The slide's whole velocity is split between the layer's two terms: the first
  walking speed's worth (the tick's walk, run or crouch speed) is the player's own `current`,
  which walks on where the slope ends; the rest is `external`, which ground friction
  (`deceleration`, §6.12) takes away on flat ground and nothing does in the air. So the
  player keeps its speed off the bottom of a slope and slows with the normal ground friction
  (holding forward there adds no boost), and a jump off a slide keeps its downhill momentum
  (air control never takes speed away, §6.12).
- **Control.** Input across the slope steers at `steering` (0.4) × the walking acceleration, up
  to `steer_speed` (5 m/s). Input up the slope brakes: the terminal speed falls by up to
  `brake` (50 %; 60 % before), never to zero, and up-slope input never drives the player up. Momentum carried up a
  steep face (walking or running into a ramp) dies at `uphill_deceleration` (60 m/s²) plus the
  slope's pull, so a 45° ramp is never walked or run up (walking gets ~0.45 m up a 1 m one,
  running ~0.8 m, then the slide carries the player back). **Crouching** slides lower (the
  crouched capsule), with `crouch_friction` 0.2, the terminal speed × `crouch_terminal_factor`
  (1.15), and `crouch_uphill_deceleration` (0) in place of the uphill one (owner, 2026-11-06:
  slides "feel like pure physics"): a crouched slide's momentum carries up a steep face against
  gravity and the slide's friction alone, so a slide down a steep hill at ~11 m/s clears a 1 m
  steep ramp after three flat cells and the ground-is-a-floor rule (§6.11) launches it off the
  top (it stopped 0.9 m up and slid back before:
  `ramps.rs` `a_slide_down_a_steep_hill_carries_up_a_single_steep_ramp`). The **step-up** never steps onto
  ground steeper than `min_angle`, and a sliding player does not step at all. **Jumping** off a
  slide (ground steeper than `min_angle`) is **added** to the velocity the player has, out along the
  face's normal (`under_normal × jump_velocity`: its up part to the vertical, its level part to
  `external`), not a jump straight up that replaces the vertical (owner, 2026-10-30: "angled out
  along the slope face angle", "forces are additive"; so a run of steep blocks can't be jumped up;
  `a_jump_off_a_steep_slope_adds_the_jump_along_its_face`). The same for a jump out of a sprint
  slide (§6.9) on any slope (owner, 2026-11-02, option 1 over a straight-up additive jump: a slide
  down a 27° slope launches fast and low, up it high and slower; walking and standing jumps stay
  straight up; `a_jump_out_of_a_slide_on_a_shallow_slope_adds_the_jump_along_its_face`). **Its
  vertical is at least a full jump** (`max(vertical + the jump's up part, jump_velocity)`; owner,
  2026-11-02: the added jump barely rose out of a fast downhill slide; a real arc out of a slide,
  Tomb Raider's timed jump past spikes); the push down and out still lands it lower on a steep
  slope than it left, so a run of them can't be climbed. Such a jump may rise little, so after a
  jump the ground check counts leaving the ground along its normal as airborne too, not only
  rising (else the face, still within the probe's reach, caught the player the next tick). **Ladders and water** override sliding (exclusive layers).
- **The ramp's foot is no wall** (owner, 2026-11-06: *"you should be able to walk into them
  instead of them acting like a wall. You walk up become ungrounded or whatever and slide back"*).
  Walking into a 45° face from below, the ground ring's highest hit is the ramp while the centre
  still stands on the floor: the ground following climbs the ramp's toe until the centre crosses
  onto it, the slide takes over and carries the player back, and, pressing on, it walks up again
  (walking and sliding alternate while the player presses into the foot, as a person scrabbling at
  a slope would). From 2026-10-20 to 0.49.5 the foot was a wall to walking (the probe took the
  ground under the centre while the player drove into the ramp, `GroundInfo::foot_normal`, and the
  horizontal pass removed the motion into the ramp) because a playtest found the switching
  between Sliding and Walking on the toe; it also stopped a slide's momentum dead at the foot of a
  steep ramp, and is removed. Tested by `tests/ramps.rs`
  (`pressing_into_a_45_degree_ramps_foot_climbs_its_toe_and_slides_back`: walking and running at
  0–60° from four starting distances climb past the toe, never to the 1 m face's top) and the
  netcode suite's stairs run (still predicted exactly, the stairs never climbed).
- **State.** `State::Sliding` (the PPC's state enum always had it; nothing set it before) when
  sliding, above Crouching in `step_state`'s priority: Climbing > Swimming > Flying > Sliding >
  Crouching > Jumping/Falling > Running/Walking/Idle.
- **Netcode.** Sliding is derived each tick from the probe and the resumable state
  (`ControllerState`, §8.4: the momentum is in `current` and `external`), so it needs nothing
  new on the wire and replays exactly: without latency the netcode suite's sliding run replays
  only at the spawn; at 150 ms RTT, 20 ms jitter and 5 % loss there are no snaps (corrections are a
  tick or two of slide motion when jitter starves the server's input buffer, ≤ 0.35 m measured).
- **Sound** (docs/AUDIO.md §5): a slide is one continuous voice per player — a scrape of the
  surface's sound set whose loudness, brightness and rate follow the slide's speed, ending in a
  soft stop; other players' slides are spatial.
- **Tests:** `tests/slide.rs` (a wide 45° Tier 1 ramp, single-block grass stairs, a crest):
  standing on a 45° ramp slides down and never rests on it; standing on single-block stairs slides
  down them; walking or running up a 45° ramp fails, as does walking up the stairs; steering moves
  across the slope with reduced acceleration; braking slows but never stops or climbs; the floor
  keeps the momentum without a hop and friction stops it, with no boost from holding forward; running
  over a crest onto a 45° ramp slides down without a launch; the terminal speed, and a crouched
  slide faster and lower; a jump off a slide keeps the momentum; 27° slopes are still walked up and
  rested on; swimming and climbing override sliding; and a face-B player slides down the stairs
  toward the midplane (world frame). The suite also runs far from the origin and on face B.

### 6.9 The sprint slide (Dwell addition) **[built]**
Owner (2026-10-19): *"when sprinting, if you crouch, you'll continue to slide forward (could reuse
some existing 'sliding' mechanics). You should still be in 'crouch' (height etc.) while sliding."*
Fortnite-style. The numbers below are defaults chosen for this, all data
(`PlayerControllerConfig::sprint_slide`, §7); the owner may retune them.
- **Start.** On the tick crouch is **pressed** (the crouch pass's press, so the player crouches the
  same tick), grounded, run held, the horizontal speed (`current + external`, relative to the
  ground's carry) at least `min_start_speed` (6.5 m/s: above the walk speed, so a walk, or a sprint
  not yet up to speed, only crouches), not climbing, swimming or flying, and the cooldown over.
  The speed gains `start_boost` (1.5 m/s; never above `max_speed` unless already faster), all of it
  the player's own `current`. `SPRINT_SLIDE_STARTED` is raised.
- **Landing crouched** (owner, 2026-10-30: "sliding should continue from midair like jumping,
  falling when crouch is held on landing"). On the tick the player lands crouched with crouch held
  and at least `min_start_speed` across the ground, the slide starts too: from a fall, a bounce or
  a jump out of a slide alike. A fall straight down doesn't slide. It is a continuation: no start
  boost, no run needed, and the cooldown doesn't hold it back (`land_into_slide`, `slide_on`;
  `landing_with_crouch_held_while_moving_slides`, `a_jump_out_of_a_slide_with_crouch_held_…`,
  `falling_straight_down_with_crouch_held_does_not_slide`). Owner (2026-11-05): *"if you're
  holding crouch when you land and you're moving quickly enough … you should start sliding
  regardless of sprint being held"* (`landing_with_crouch_held_slides_without_sprint_held`).
- **A crouched steep slide slides on** (owner, 2026-11-05, the same rule): on ground steeper than
  `slide.min_angle` with crouch held and at least `min_start_speed`, the sprint slide takes over the
  momentum (`slide_on`, no boost), so where the face meets gentler ground the player slides on
  instead of ground friction taking the steep slide's momentum away in ~0.3 s
  (`slide.rs` `a_crouched_steep_slide_slides_on_where_the_ground_flattens`).
- **In the air neither crouch nor sprint changes the speed** (owner, 2026-10-30: crouching
  "shouldn't slow your in air velocity"; 2026-11-05: *"Sprint shouldn't change in air control or
  speed … we want a true physics controller"*): airborne, input only adds speed up to the walk
  speed (the crouch speed, crouched) and turns a faster body without slowing it (§6.12), so
  pressing or letting go of crouch or sprint mid-air changes nothing; only the move input's
  direction steers (`crouching_in_the_air_keeps_the_speed_you_had`, `movement.rs`
  `sprint_changes_nothing_in_the_air`). Until 0.49.2 the target was the tick's walking speed:
  letting go of sprint mid-air pulled 8 m/s down to 5 over ~0.2 s (air control's 10 m/s², under
  `min_start_speed`, so a crouched landing only crouched) and pressing it sped a walk up to 8.
- **Off a crest, a lip or a downhill edge** the slide flies as anything with its momentum does:
  the ground is a floor (§6.11).
- **The crouch.** The slide is a crouch: the crouch capsule (0.9 m) and the crouch eye height
  throughout; crouch must stay held. Releasing it ends the slide and stands up only where the
  standing capsule fits, as crouch always does, so under a low ceiling the player stays crouched
  and crouch-walks out.
- **Motion** (`sprint_slide()` in `controller.rs`, in the horizontal pass in place of walking).
  Owner (2026-11-25): remove the two speed caps; friction follows the slope; the slide's speed is
  along the surface; every corner keeps it; the air's drag (§6.15). The slide's state is its
  **speed along the surface** (`current`, in its direction of travel; resumable and on the wire as
  before, no protocol change). Each tick that speed is pointed along the ground under it: the run
  (`contribution`) is speed × cos θ and the vertical layer's ground following gives the rise,
  speed × sin θ, for θ the ground's slope along the travel (`ground.normal`, the one the vertical
  layer follows). So **every corner keeps the speed**: up onto a steeper face (the launch rule,
  §6.11), over an edge onto a downslope (until 2026-11-25 the glue kept the run and added the drop,
  12 → 17 m/s onto 45°), and onto the flat at a hill's bottom (it kept only the run, × 0.71 off
  45°). Along the surface the speed changes by gravity's part `g × slope_gravity × sin θ` (down
  speeds it up, up slows it), **friction `μ g cos θ`** (`sprint_slide.friction` μ = 0.25: 5 m/s² on
  flat ground, as before, 4.5 on ½ m ramps, 3.5 on 45°) and the air's drag; **nothing caps it**
  (`max_speed` 14 m/s held a downhill slide until 2026-11-25; it now only caps the start boost). A
  crouched slide is this on any ground it stands on, steep included (it was the steep slide's on
  ground over 44°, §6.8); there, too steep to stand on, gravity across the slope also turns it
  downhill. It steps up half steps as walking does (along the slide's direction; any shift paid
  the same way, §4). Starting (from a sprint, landing crouched, or a fast crouched steep slide)
  takes the run it has along the ground under it (a landing keeps its run, §6.9's landing rule).
  On flat ground a slide from a sprint (8 → 9.5 m/s) lasts ~1.5 s; down ½ m ramps it speeds up
  toward the air's top speed (~45 m/s), up them it lasts ~0.6 s.
- **Steering.** Move input (camera-relative, as walking) turns the slide's direction toward it at
  up to `steer_rate` (90 °/s), keeping the speed; there is no braking. Angles come from `libm`
  (`atan2f`, `sinf`, `cosf`), so native and WASM agree.
- **End.** At or below the crouch speed (1.6 m/s); on releasing crouch; on leaving the ground (a
  jump, or off an edge); against a wall (the body moved slower than the crouch speed though last
  tick drove it faster, and no step-up lifted it: the slide ends with the body's real velocity, so no
  momentum is stored against the wall); or when a ladder, water or flight takes over. Ending splits
  the velocity as the steep slide does (§6.8): the tick's walking speed is `current`, the rest
  `external`, which ground friction removes on the ground and nothing removes in the air.
  `SPRINT_SLIDE_ENDED` is raised and the **cooldown** starts: `cooldown_ticks` (30, 0.5 s) before
  another slide can start, so release-and-press does not chain slides.
- **Jumping out.** A jump is a normal jump from the slide; the slide ends on leaving the ground
  with its speed kept in the air (a 0.7 s jump from a slide covers ~5.5 m, against ~1 m from a
  crouch-walk).
- **State.** `State::Sliding` while the slide lasts (the same state as §6.8): the slide's scrape
  sound (docs/AUDIO.md §5) and the motion effects' sliding gain (docs/MOTION_EFFECTS.md: 1, against
  crouching's 0.5) follow from it, for other players too.
- **Netcode.** The slide's state is resumable and on the wire (§8.4: `slideFlags.active` and the
  cooldown in ticks, capped at 255; protocol v15); the predictor compares both with the server's
  and replays on a difference. Without latency the netcode suite's sprint-slide run replays only at
  the spawn; at 150 ms RTT, 20 ms jitter and 5 % loss there are no snaps (corrections ≤ 0.25 m:
  a tick or two of slide motion when jitter starves the server's input buffer).
- **Tests:** `tests/sprint_slide.rs` (10; all but the walk guard fail without the slide): a slide
  from a sprint with the boost; no slide from a walk or before the sprint is up to speed; friction
  to the crouch speed in the expected time, then crouch-walking; longer downhill and shorter uphill
  than on flat ground (15° Tier 1 slopes); the crouch capsule held; releasing under a low ceiling
  stays crouched, standing once clear; a jump out keeps the momentum; the cooldown; limited
  steering; a wall stops it. `tests/predictor.rs` resumes a slide and a cooldown from a snapshot
  alone (fails without the wire fields: 51 replays); `dwell-sim` `tests/netcode.rs` runs two
  clients, one sliding round a square (exact without latency, no snaps when lossy). The suite also
  runs far from the origin and on face B.

### 6.10 Impacts (Dwell addition) **[built]**

Owner (2026-10-21): fall damage became **impact damage**, by the angle of the surface hit; then
(2026-10-21, *"Let's throw out wall and ceiling damage too, just ground"*) only the ground hurts.
`step_impact` (pass 10a) raises `IMPACTED` with the tick's hit:

- **The speed** is the downward speed into the surface, face-local `max(0, −v.y) · max(0, n.y)`
  (`damage.impact_measure`, default `DownwardIntoSurface`; owner, 2026-11-06: *"fall damage should
  only be applied based on Y (vertical downward velocity)"* and *"the angle of the downward hit
  reduces fall damage too, so landing straight down on a steep ramp would mitigate some damage"*):
  the body's velocity `v` going into the physics step that met the surface (`Player::pre_step`: the
  velocity `step_aggregate` gave the body, plus any instant change after it, such as a knockback;
  not what the collide-and-slide left, nor the layers' wish), and the surface's normal `n`
  (face-local, `n.y` its cos θ). The flat counts a fall in full, a ½ m ramp × 0.894, a 45° ramp
  × 0.707; horizontal speed never counts, so a run, slide or launch along the ground into a slope,
  however fast, never hurts. `ImpactMeasure::IntoSurface` is the speed into the
  surface's normal `n`, `max(0, −v · n)`: the rule from 2026-10-21 to 0.49.1 (a ½ m ramp × 0.894 of
  a vertical fall, and a fast horizontal hit into a slope by its normal's share: the owner's report
  of "up to lethal fall damage" on slopes), kept as data for a mode that hurts on walls.
- **The surfaces:** each of the tick's contacts (`Physics::contact_normals`, from the last step)
  that is new; the ground's normal when the tick lands (`LANDED`: the ground probe meets the ground
  before the capsule does, and the ground snap then closes the gap gently). A ceiling is met by its
  contact (the probe's cancel went in 2026-11-25, §6.11).
- **Ground only** (`damage.impact_surfaces`, default `Ground`): of those, only a normal whose
  face-local slope is walkable counts, no steeper than `probes.max_slope_angle` (56°, the slope the
  ground probe stands on): floors and ramps of either pitch. Walls, steep faces and ceilings (the
  contacts facing down) never hit, at any speed. (0.49.2 counted flat ground only,
  `damage.impact_max_slope_angle` 10°, so ramps never hurt: the owner's report was of fast
  horizontal hits, which the downward speed answers instead.) A step's side is a wall like any other, so it
  needs no rule of its own (0.24.8's step-as-ramp normal, which made it hit as the ramp it stands
  for, was removed with wall damage: it would have turned harmless wall contacts into ramp hits). A
  step's top edge met from below by the capsule's base is ground by its own normal when that is
  walkable. `ImpactSurfaces::All` counts every contact (the rule before, kept as data for a mode
  that wants it, with `IntoSurface`). The wall and ceiling impact *sounds* are unchanged: they are read from the
  sampled motion, not from `IMPACTED` (AUDIO.md §5); the hurt follows the server's damage.
- **Once per contact:** a contact whose normal is within `SAME_CONTACT_DOT` (0.95) of one of last
  tick's is the same contact, so a launch that keeps pressing the body into a wall hits once, and
  crossing from one collider to the next along a flat surface is no hit. **Several surfaces** in one
  tick (a corner): the largest.
- **The ground layer's contacts are not impacts:** while the player was grounded the tick before,
  an up-facing contact (face-local `n.y > 0.1`) is the ground being followed, stepped onto or slid
  on, or the landing just met: not a hit.
- **Exempt:** flight, swimming and climbing (their layers skip the vertical layer, which is where a
  landing was ever raised): flying into a wall is harmless, as flying into the ground was. Water's
  behaviour is unchanged: entering it raises no hit.
- **Damage** (server, `dwell-sim` `after_controller_tick`): `PlayerControllerConfig::impact_damage`
  of the speed, read as the free-fall height that lands at it (`h = v² ÷ 2g`; a landing speed
  written as a drop, never the distance fallen: horizontal speed and time in the air never
  count): nothing up to `damage.impact_safe_height` (5 m, 14.1 m/s), all of `MAX_HEALTH` (100) at
  `impact_lethal_height` (15 m, 24.5 m/s; owner, 2026-11-14: *"Fall damage is a bit too forgiving
  now"* … *"Let's modify dwell to be about 5m - 15m"*; 10 m and 20 m from 0.49.22, owner,
  2026-11-06: *"Scale it so approximately safe is 10m and lethal is 20m"*; 5 m and 12 m in
  0.49.18–0.49.20),
  and between them `MAX_HEALTH × t ^ impact_curve_exponent` (2) for `t` the height's share of the
  way, at least 1 point (owner, 2026-11-06, 0.49.18: *"I don't want to get nickeled and dimed all
  the time for small drops"*, *"a higher threshold for taking damage and a smaller area between
  taking damage and lethal"*; a convex curve, not a logarithmic one, which would hurt most just
  past the threshold). Until 0.49.18 it was linear in speed, `(speed − 12 m/s) × 8`: from a 3.6 m
  drop (5 points at 4 m, 28 at 6 m) to death at ~15 m. Sent as a `Damage` `PlayerEvent` with
  cause `Fall` (the wire's cause for every impact).
  The client predicts the event too but nothing reads it there; landing sounds still come from
  the mover's sampled velocity (`dwell-game` `sound.rs`).

| Case | Speed counted | Damage |
|---|---|---|
| Up to a 5 m drop, flat | up to 14.1 m/s | 0 |
| 6 m / 8 m / 10 m / 12 m / 14 m drop, flat | 15.5 / 17.9 / 20.0 / 21.9 / 23.7 m/s | 1 / 9 / 25 / 49 / 81 on the curve; a dropped body lands a touch under its drop (8 m deals 8, 12 m 45; `tests/impact.rs`). From 0.49.22 to 2026-11-14 (10 m / 20 m): 0 / 0 / 0 / 4 / 16; 0.49.18–0.49.20: 9 / 18 / 51 / 100; until 0.49.18: 28 / 47 / 64 |
| 15 m drop or more, flat | 24.5 m/s | 100: lethal from full health (20 m from 0.49.22, 12 m in 0.49.18–0.49.20, ~15 m before) |
| 35 m/s straight down, at 60° or along a ½ m ramp (from 0.6 m over it) | the downward speed × 0.894 | less than the same hit on the flat; along the slope under the safe height, nothing (the whole speed into the ramp until 0.49.1; 0 in 0.49.2) |
| 25 m/s straight down onto a 1 m ramp (45°) | 26.0 m/s down × 0.707 | 12 (142 on the flat; 51 and 112 under the 0.49.18 curve; 0 in 0.49.2) |
| Launched along the ground at 25 m/s into a 45° slope | ~0 m/s down | 0 (into the slope: ~46 until 0.49.1) |
| Launched at 25 m/s into a wall | 25 m/s (a wall) | 0 (104 when walls hurt) |
| Launched at 25 m/s along a wall, 1 m/s into it | < 2 m/s | 0 |
| Launched up at 25 m/s into a ceiling 2.2 m over the head | ~23 m/s (a ceiling) | 0 (91 when ceilings hurt) |
| Walking / sprinting into a wall | 5 / 8 m/s | 0 |
| Flying at ~30 m/s into a wall | (exempt) | 0 |
| A sprint slide at its 14 m/s cap (downhill only) into a wall | 14 m/s (a wall) | 0 |
| Running into a ½ m step on the ground, at any speed (5–25 m/s) | (stepped up: no hit) | 0 |
| 14 / 25 / 40 m/s off the ground (0.2 m up) into a ½ m step's side | (a wall) | 0 |
| 25 m/s into a 1 m block (two ½ m cells), on or off the ground | (a wall) | 0 |
| 25 m/s off the ground (0.3 m up) into a ½ m step's top edge | ~1 m/s (its own normal, glancing) | 0 |

- **Tests:** `tests/impact.rs` (17, both faces and far from the origin): 5, 10, 20 and 30 m falls
  onto the flat deal the 16 / 64 / 131 / 181 they did before; a short drop nothing; landings at
  25 m/s onto the ½ m ramp hillside (straight down, 60°, along it) hurt by their downward speed
  × 0.894 (`landing_on_a_ramp_hurts_by_its_downward_speed_into_it`), straight down onto a 45°
  hillside × 0.707, less than on the flat (`landing_on_a_steep_ramp_hurts_less_than_on_the_flat`;
  both nothing in 0.49.2); a 25 m/s launch along the ground into a 45°
  slope nothing (`a_fast_horizontal_hit_into_a_slope_does_not_hurt`); a
  25 m/s launch into a wall nothing (and with `impact_surfaces: All`, `IntoSurface` the 104 it did), one brushing
  along it and flying into it nothing; a hard ceiling hit nothing; walking and sprinting into a
  wall, stepping up ½ m, auto-climb and walking the ramp hillside stay under 9 m/s; launches into a
  ½ m step's side (14, 25, 40 m/s), a 1 m block and a step's edge nothing; running
  into a ½ m step at up to 25 m/s steps up with no hit. `dwell-sim` `tests/netcode.rs` damages and
  kills by falls through the server.

### 6.11 The ground is a floor (Dwell addition) **[built, 0.49.2; a slide's limits 0.49.18]**

Owner (2026-11-05): *"Step movement is ruining momentum off of slope 'jumps' … I can see where my
character tries to 'step' forward at the top of the ramp"*, then, of treating the ground as a
floor, *"without any special cases"*, one limit for everyone, and *"We may switch to gluing
downhill to be more fun later, but I'd like to try without."*

Before, grounded vertical speed was not momentum: the vertical pass set it from the ground every
tick (`platform_y + along_slope − gap / DT`), so whatever the ground stopped doing the body
stopped doing. A run of ramps tops out in a ½ m step (the generation rule leaves a crest's column
flat), and the step-up stood a slide rising at 5.4 m/s on the top with none; a ramp ending in the
air held the body over its lip; a run over a downhill edge was held to the face below.

- **Momentum.** Grounded, the body's vertical speed is the speed the vertical layer drove last tick
  (`target_y`), relative to the ground's carry (`last_platform_y`), plus this tick's gravity: its
  ballistic speed. The body's own velocity is not used: the solver rolling the capsule over a
  step's edge lifts it by up to ~1.5 m/s that is no motion of the player's (the launch check, which
  reads the body, keeps catching real kicks, as before).
- **The floor.** Following the slope (`along_slope`, from the ground's normal and the horizontal
  drive) may take away at most `movement.ground_stick_speed` (5 m/s) of the body's rise
  (`max(b, 0) − max(slope, 0)`), and pull it down by at most that much more than gravity does
  (`min(b, 0) − min(slope, 0)`). More either way, and the body leaves the ground with its
  ballistic speed; otherwise it follows the ground as before, closing any gap below (stepping down
  ½ m, which is not counted). Walking, running and momentum share this limit; a slide has its
  own (below). The two parts are counted apart, so a ridge (rising on one face, falling on the next) is no more
  than the larger of the two.
- **The step-up keeps the speed.** It lifts the body (position only); the speed going into it is
  the ramp's rise, and against the flat top that is lost rise: above the limit the body flies on
  from the lifted spot, the ramp's arc ½ m higher. Without the step-up a slide would hit the step's
  ½ m face, so it stays.
- **The limit.** 5 m/s: above a run's rise up a ½ m ramp (8 m/s × ½) and a walk's pull onto a
  45° face (4.67 m/s), so walking keeps the ground everywhere. 4.5 (Source's 140 units/s, ~3.6 m/s
  and about half its run speed, scaled to Dwell's run; Quake 180, ~5.5 m/s at its scale) hopped a
  walker off a stair top onto a 45° face for a tick, landing it sliding (`dwell-sim`
  `sliding_on_steep_stairs`; owner, 2026-11-06: raised to 5). A slide at 11–12 m/s up ½ m ramps
  under the walking limit flew off a crest only past ~11.5 m/s (below).
- **A slide's limits** (owner, 2026-11-06: *"You still don't fly off the ramp with inertia, still
  fly at a forward angle regardless of the slope of the ramp … when sliding up off a ramp you
  should be launched (not by some extra physics force but by your own momentum)"*, and *"now you
  kinda bounce your way down a hill … I do like you being sort of 'glued' to ramps when sliding
  down"*). A slide (a sprint slide, or a crouched slide on a steep face) has no stride to soak up a
  crest, so it has its own pair: `movement.slide_stick_rise_speed` (0: none of its rise is taken,
  so over a ramp's top, a lip or the step-up at a crest it flies on at the ramp's angle, 26.57° off
  ½ m ramps, 45° off a 1 m one) and `movement.slide_stick_drop_speed` (∞: it follows every ramp
  and face down; only a drop with no ramp under it, a step or a cliff, leaves the ground). Under
  the shared 5 m/s, a slide under ~10 m/s up ½ m ramps was held to the top and ran off the far edge
  flat (−2° to −12°), and a slide flew off every flat top's edge above a 45° face (and above ½ m
  ramps past 10 m/s), 35–68 ticks in the air down a hill. Zero is safe from spurious hops: the
  slide's own braking up a face (gravity and friction along it) lowers its rise by less than
  gravity does in a tick, so on one plane the ground never takes any. A non-crouched slide on a
  steep face keeps the walking limit: its `uphill_deceleration` (60 m/s²) would otherwise read as
  lost rise and hop it off the toe it walked into.
- **A slide launches along the last surface it slid up** (owner, 2026-11-24: *"Sliding off ramps
  should maintain velocity in the ramps direction, flat -> shallow slope = shallow launch vector,
  flat -> shallow -> steep slope = steep launch vector, flat -> shallow -> steep -> wall = vertical
  launch vector"*, at 25 m/s, and at 50 m/s never through the terrain). Before, a slide kept its
  flat speed onto every steeper ramp and the ground following added the climb on top, so it sped up
  going uphill (25 m/s over 4 m of ½ m ramps and 4 m of 45° ones left at 24 m/s; 50 m/s at 66), and
  into a wall it stopped dead and slid back. Now the slide's speed is along the surface (§6.9):
  onto a steeper rising face it turns along it, and over the top it flies on at the last surface's
  angle (over a crest the slide keeps last tick's run, so the vertical layer's launch, with last
  tick's rise, leaves along that surface, never with the run pointed along the ground ahead). Against
  a wall ahead (a contact steeper than ~64°, `WALL_LAUNCH_MIN_FLAT`, facing the travel) while rising
  faster than `WALL_LAUNCH_MIN_RISE` (0.5 m/s, so a slide on flat ground into a wall still stops),
  the slide ends and its whole speed goes straight up the wall (the run 0, leaving the ground).
  Climbing costs speed honestly: gravity, the slide's friction and the air (a 25 m/s slide clears
  6 m of ramps at ~16 m/s).
- **Ceilings work like walls** (owner, 2026-11-25: *"Ceiling shouldn't hard stop, should work like
  walls"*). The ceiling probe zeroed every rise it met, 10 cm before the contact and whatever the
  ceiling's angle. Now a ceiling is met by its contact, which takes only the speed into it (the
  airborne layer absorbs what the contact stopped, as against a wall): a flat ceiling stops the rise
  and keeps the run; the 45° underside of a ramp turns the rise along it.
- **Walls hold the capsule off** (BUGS.md #241, found 2026-11-24; owner, 2026-11-25: fix the
  capsule sinking in, in collision). Held into a wall of cells, the bare capsule sank a millimetre
  or two into it and caught on the faces between its cells: it crossed at most one cell a tick
  along the wall (up it ½ m: 40 m/s held to 30; along it 1 m) and, slower, stopped at every other
  one (a jump or a fall along a cliff with forward held, a slide along one). The capsule has a
  contact skin of `physics::PLAYER_WALL_SKIN` (5 mm) that the physics hook (`PinchGrip`) keeps on
  the terrain's walls only (a contact whose normal is within `WALL_SKIN_MAX_UP` of level, steeper
  than ~64°) and takes back from every other contact (the ground, ramps, ceilings, pieces, players
  stand exactly as before): 5 mm off a wall the capsule never meets the faces between its cells.

| Case | Rise lost / extra pull | Result |
|---|---|---|
| Walk (5 m/s) or run (8 m/s) up ½ m ramps to a crest or a step, over a ridge | 2.2 / 3.7 m/s | Keeps the ground (no hops), as before |
| Walk off a stair top onto a 45° face | 4.67 m/s | Keeps the ground |
| Walk or run down ½ m ramps, down ½ m steps | ≤ 3.7 m/s (steps not counted) | Keeps the ground, as before |
| A slide up ½ m ramps to a flat top or a crest (8–12 m/s) | any | Flies off the top at the ramp's angle (26.57°; 45° off a 1 m ramp) |
| A kick at 11–12 m/s up ½ m ramps into a crest (not sliding) | ~5 m/s | Flies the arc: 1.5 m top cleared to 2.17 m |
| Up a ramp ending in the air (a placed lip, 1 m) at 12 m/s | ~5.5 m/s | Flies: to 1.89 m |
| Run (8 m/s) over a 3 m platform's edge onto a 45° face | 7.7 m/s | Flies, never rising, over the whole face: lands on the floor beyond (~11 m/s, harmless) |
| A slide down a hill: ½ m or 45° ramps, mixed, terraces (8–12 m/s) | any | Follows every ramp down, never in the air (until 0.49.18 it flew off each edge above a steeper face) |
| A knockback, an explosion | — | The launch check, unchanged |

- **Tests:** `ramps.rs` `a_slide_up_ramps_carries_its_rise_over_the_crest` (red before: 1.5 m),
  `any_momentum_up_a_crest_flies_not_only_a_slide` (red with the slide-only rule that preceded
  this: 1.50 m), `running_over_a_crest_stays_on_the_ground`, and the playground and hillside walks
  that never launch; `slide.rs` `running_off_a_crest_above_a_45_degree_ramp_flies_over_it` (red
  before: held to the face, ≤ 3 ticks in the air); `sprint_slide.rs`
  `a_slide_keeps_its_speed_down_terraces_of_a_flat_cell_and_a_slope` (slides on every landing);
  `step_up.rs`'s approach matrix (ramp then step at every gait) unchanged. The golden trace is
  unchanged. Both faces. A slide's limits (0.49.18): `ramps.rs`
  `a_slide_up_a_ramp_flies_off_its_top_at_the_ramps_angle` (red before: one ½ m ramp at 8 m/s never
  left the ground) and `a_slide_down_a_hill_keeps_to_its_ramps` (red before: off ½ m ramps' top at
  12 m/s).  The speed along the surface (2026-11-24/25): `ramps.rs`
  `a_slide_launches_along_the_last_surface_it_slid_up` (flat → ½ m ramps, → 45° ramps, → a wall, at
  25 and 50 m/s: leaves at 26.57°, 45° and 90° within 4°, no faster than it arrived, never 5 cm into
  the ground or the wall; red before: faster than it arrived, 20.47 against 20.33 m/s),
  `every_corner_keeps_a_slides_speed` (red before: 11.4 → 16.1 m/s over an edge onto 45°),
  `a_slides_gravity_and_friction_act_along_the_surface` (red before: 15.6 m/s² along ½ m ramps
  against 13.4), `a_slide_has_no_speed_cap_downhill` (red before: 16.5 m/s at most down ½ m ramps),
  `a_ceiling_takes_only_the_speed_into_it` (red before: 0 m/s across under a 45° underside) and
  `holding_into_a_wall_in_the_air_never_catches_on_its_cells` (red before: 0.48 m off a tick's
  motion); `a_slide_up_a_ramp_flies_off_its_top_at_the_ramps_angle` lost its slowest case (9.6 m/s:
  with the climb paid for, a slide that slow tops a single ½ m ramp at ~7 m/s and leaves at ~21°).

### 6.12 The walking rule: input only adds (Dwell addition) **[built, 0.49.18]**

Owner (2026-11-06): input *"should add force up to the target speed, but if speed is already at or
greater than that speed it doesn't add more speed in that direction, but it shouldn't slow you down
to reach the target speed, the only exception to this could be if you're grounded and attempting to
walk/run away from your movement direction, in order to make it more responsive"*; of strafe-jumping
(the Quake rule's loophole), cap the speed's length (*"let's give it a shot"*).

Before, the horizontal layer steered the player's own velocity (`current`) toward a target
*velocity* (input direction × walking speed) and kept other momentum (`external`, a knockback, a
slide's speed past walking) apart. So input stacked on momentum (kicked at 12 m/s with run held, the
body went 17 m/s on the ground, 15 in the air from 10), and air control took speed away: a running
jump with nothing held went 8 → 6.5 m/s in 0.5 s, and holding sideways halved its forward speed.

- **One velocity.** The layer works on the whole horizontal velocity relative to the ground's
  carry (`current + external − base`), whatever gave it; `external` is folded in each tick (the
  slides keep their split, §6.8–6.9).
- **In the air** (`controller::accelerate`): input pushes at `acceleration × air_control`
  (`reverse_deceleration × air_control` pushing back against the motion) along the held
  direction, and the result is no longer than `max(target, |v|)`, the target being the walk speed
  (the crouch speed crouched; sprint and crouch change nothing in the air, §6.9). Under the target
  it speeds the body up to it; at or past it, it only turns the velocity toward the input, at
  `push ÷ |v|` radians a tick (~38°/s at 15 m/s), never adding speed; nothing held, nothing
  changes (`air_external_drag`, 0, aside). The cap is on the velocity's length, so holding a
  direction nearly across the motion (strafe-jumping) builds nothing.
- **On the ground** the feet steer, the owner's exception: along the held direction input adds
  up to the walking speed at `acceleration` (`reverse_deceleration` turning back), and friction
  (`deceleration`, 15 m/s²) takes any speed above it (a knockback, a run let go to a walk, a
  slide's end); across it the velocity goes at `acceleration` (`reverse_deceleration` turning
  back). Nothing held, friction stops the body. This is the old ground feel, without stacking.
  `ground_external_friction` is gone: `deceleration` is the ground's friction for all speed.
- **Walls.** On the ground the feet keep driving into a wall (the velocity a contact removed
  because the player pushed into it is not external), as before. In the air a wall takes what it
  stops: the stopped speed would otherwise come back at once past its corner, where the engine's
  corner contact decides how (the five-player trace diverged on face B). A ledge's edge the body
  rolls over (a face-local contact normal rising more than `AIR_LEDGE_MIN_UP`, 0.01) keeps the
  input's push into it up to the walk speed, so a jump at a step still lands on it.
- **Tests:** `movement.rs` `letting_go_in_the_air_keeps_the_speed` (red: 6.5 m/s),
  `holding_sideways_in_the_air_turns_without_slowing_or_speeding` (red: forward 4.0 m/s),
  `a_kick_and_walking_do_not_stack` (red: 13.7 → 14.25 m/s holding run),
  `input_never_builds_speed_past_the_target_whatever_its_direction` (strafing at 30–95° for 5 s),
  `a_standing_jump_still_steers_up_to_the_walk_speed`. Kicked ramp fixtures (`ramps.rs`) take the
  speeds their slides ran at with the old stacking (12 m/s kicks ran 13.6 crouched, 17 standing).
  The golden trace is regenerated; the five-player world's crawlspace roof reaches x = 10 (x = 2
  before), as player 1 now slides along it in the air past the old corner, where whether the
  capsule still touched the corner on the tick it cleared it (inside Rapier's contact margin)
  differed far from the origin. Both faces, far from the origin, and bit-exact under
  `wasm32-wasip1`.

### 6.13 Stamina and oxygen (Dwell addition) **[built, 0.50.57]**

ADR 0069. In a world whose mode has the `stamina` and `oxygen` abilities (adventure), the
controller carries `PlayerController::vitals` (`dwell_protocol::vitals::Vitals`: stamina, seconds
of air, whether exhausted, ticks since the last spend) and gates on it. `Players::set_vitals`
switches the rules for the whole world (the server from its mode each tick; the predictor from the
mode it was told, on a server whose Welcome has `VITALS`); off, the vitals stay rested and nothing
below applies (creative).

- **Spending (`step_vitals`, after `step_state`):** the tick's activity, at most one: `swim` in the
  water (swimming, submerged past `swim.enter_fraction`) with any move input or swim-up, `tread` in
  the water with none, `sprint` in the `Running` state. Each drains its `stamina.drains` rate; a
  tick without one counts toward `regenDelaySeconds`, past which `regenPerSecond` comes back.
  Oxygen drains 1 s a second while `swim.submerged ≥ oxygen.headFraction` and refills at
  `refillPerSecond` otherwise. The rule is `Vitals::step`, one pure function.
- **Exhaustion:** stamina reaching 0 exhausts the player until it is back to
  `recoverFraction × max` (25 %); a rested player spends below 25 % freely. While exhausted:
  `step_input` reads the run input as not held (no sprint, no sprint slide), and `step_swim` turns
  the buoyancy ("treading water") off, ignores swim-up and pulls the wish down by
  `exhaustedSinkSpeed`, so the body sinks; sideways swimming still works and spends, while sinking
  limp rests. Axe swings are refused (the client doesn't start one; the server refuses it).
- **Prediction:** the vitals are not on `ControllerState`; a replay keeps the predicted value from
  history. The server sends `Vitals` (seq, stamina, oxygen, flags) with each snapshot to a client
  that said `VitalsHello`; `Predictor::on_vitals` patches the tick at that seq when it differs
  (`Vitals::differs`: 0.5 point, 0.1 s, or exhaustion) and replays to the present. A swing's cost
  (server only) arrives that way.
- **Tunables:** `shared/vitals/vitals.json` (ADR 0069's table; ARCHITECTURE.md §7.4), generated by
  `shared/vitals/gen.mjs` into `dwell_protocol::vitals::VITALS`.
- **Tests:** `tests/vitals.rs` (both faces through `DWELL_FACE=b`): sprint drains and is refused
  when exhausted; a rested swimmer floats and an exhausted one sinks; it rests back past the share
  and treads again, draining below it without a lockout; air drains with the head under and
  refills out; creative never drains. `tests/predictor.rs`
  `prediction_runs_stamina_out_as_the_server_does_and_takes_its_corrections`.

### 6.14 At a ship's helm (Dwell addition) **[built, 0.75.0]**

`PlayerController::helm` (docs/CANNONS.md C5): set by the server when the player Uses a helm block on a built body.
While set, each tick's move input is kept aside as `steer` ([x right, y forward], as given) for the server's
`steer_ships` and the controller sees no move, no run and no jump: the player stands still on the deck (carried by it
as any platform). A jump pressed (held this tick, not the last) clears it. On the wire as `slide_flags::HELM` (protocol
v24), so a replay and the server agree; the client never sets it itself.

### 6.15 The air's drag (Dwell addition) **[built, 2026-11-25]**
Owner (2026-11-25): *"Let's add air drag and also tune this with a multiplier. Ideally like 0.75
what actual air drag is."*, then *"Cut air drag in half."* The air slows the player by `scale × ½ ρ
Cd·A × v² ÷ m` against the velocity, relative to the ground's carry (a platform's air moves with
it): `air.density` 1.2 kg/m³, `air.drag_area` (Cd·A) 0.7 m² standing and `air.crouch_drag_area`
0.4 m² crouched, the body's mass 80 kg, `air.scale` 0 (owner, 2026-12-02: "set air friction to 0", fall damage's heights kept, as they are read through the air; 0.375 from 2026-11-25, 0.75 until that day): with it 0 the air puts no drag on the player. It acts walking, running, sliding (ground or steep), jumping
and falling; climbing, swimming and flying keep their own drags. At walking speeds it is nothing
(0.12 m/s² at 8 m/s, which input makes up); it gives every downhill its top speed now that the
slides have no caps (crouched down ½ m ramps ~63 m/s, down 45° ~97 m/s) and a fall its terminal
speed, √(g ÷ k): ~101 m/s standing (at 0.75: 45, 69 and 71 m/s). Gravity stays 20 m/s² (owner, 2026-11-25).
- **Per grid** (owner, 2026-11-25: *"air density should be set per world so the moon has none"*):
  each grid's air is `grids.json` `airDensity` (kg/m³; 0 unless declared, and only a grid with an
  `atmosphere` may declare it): home 1.2 (the config's `air.density`, which players spawn with; a
  test holds the two equal), the moon and the sun none. Carried into a grid (`controller::carry`,
  the predictor's `GridCarry` and `GridTravel::air_density`), the player takes its air, as its
  gravity; back home, the config's.
- **Fall damage holds its heights** (owner, 2026-11-25: *"scale the fall damage thresholds"*): the
  drag lands a drop a little slower (10 m at 19.8 m/s, not 20; 19.6 at 0.75), so §6.10 now reads a landing speed
  as the drop that reaches it through the air, `−ln(1 − k v² ÷ g) ÷ 2k` (standing; `Damage::
  impact_damage_in_air`): 5 m is still the first drop that hurts and 15 m still kills (before the
  fix 10 m dealt 20 points, read as a 9.6 m drop; at or past the air's top speed a hit reads as a
  drop of any height).
Tests: `ramps.rs` `the_air_holds_a_fall_to_its_top_speed` (red before: 240 m/s after 12 s);
`impact.rs` `drops_up_to_5_m_never_hurt_…` with the air (red before the inversion: 10 m dealt 20;
its lethal case is 15.3 m, the tick-by-tick drag landing 15.2 a sliver short); `dwell-sim`
`travel.rs`'s round trip (no air on the moon, home's again after; red without the carry: the moon's
air 1.2); `dwell-worldgen` `grids.rs` (home 1.2, the moon 0; `airDensity` without an `atmosphere`
or negative fails). The air-rule tests (momentum kept in the air, the damage curve's numbers, ⅙ g
jumps) run without the air (`common::without_air`).

## 7. Configuration

`PlayerControllerConfig` lives in `crates/dwell-physics/src/config.rs` — both sides compile the
same crate, so it needs no mirror. Its fields are grouped in sections (`cfg.movement.walk_speed`).
Presets: `PlayerControllerConfig::default()` (desktop; the server and the client both use it),
`touch()` (auto-jump), `unity_parity()`. Durations are stored as ticks. Defaults follow the PPC's
**recommended feel** (Source engine movement, checked against Halo 3); rows marked ◆ differ from the
PPC default for voxels.

| Section | Field | Dwell default | PPC default | Notes |
|---|---|---|---|---|
| `body` | `radius` ◆ | 0.3 m | 0.5 | Fits 1-wide gaps |
| | `standing_height` ◆ | 1.8 m | 2.0 | Fits 2-tall doorways |
| | `mass` ◆ | 80 kg | 1 | Real mass: voxel clusters use real densities |
| | `gravity` | 20 m/s² | ×2 of 10 | Absolute value instead of a scale |
| | `eye_height` / `crouch_eye_height` ◆ | 1.62 m / 0.8 m | (view) | Client camera |
| `movement` | `walk_speed` / `run_speed` | 5 / 8 m/s | same | |
| | `acceleration` / `deceleration` / `reverse_deceleration` | 50 / 15 / 60 m/s² | 50 / 12 / 60 | Stopping 25 % stronger (owner, 2026-11-02): a walk stops in 1/3 s. `deceleration` is the ground's friction for all speed: above the walking speed and with nothing held (§6.12, 0.49.18; it was the player's own part only, with `ground_external_friction` for the rest) |
| | `air_control` | 0.2 | same | Dwell: the air's push is `acceleration × air_control`; it only adds up to the walk speed and turns a faster body, never slowing it (§6.12, 0.49.18) |
| | `max_step_height` ◆ | 0.55 m | 0.45 | Half steps step up; full blocks need a jump |
| | `air_external_drag` | 0 /s | same | Drag on the whole velocity in the air (§6.12) |
| | `carried_by_characters` | false | same | |
| | `auto_jump` ◆ | false (touch preset: true) | — | Dwell addition |
| | `edge_guard` ◆ | false | — | Dwell addition |
| | `max_push_force` ◆ | 3,050 N | — | The push pass's force at a standstill, falling to nothing at the player's speed: a 700 kg log slides on terrain at ~0.5 m/s (0.41.6; 800 N in 0.41.5; BUILT_BODIES.md §6) |
| | `pushable_mass_limit` ◆ | 400 kg | — | Heavier clusters are immovable by players (Phase 20) |
| | `ground_stick_speed` ◆ | 5 m/s | — | The ground is a floor (§6.11): the most of the body's rise following the ground takes away in a tick, and the most it pulls the body down beyond gravity; more either way and it leaves the ground. Walking, running and momentum |
| | `slide_stick_rise_speed` / `slide_stick_drop_speed` ◆ | 0 / ∞ m/s | — | The same two limits for a slide (a sprint slide, a crouched steep slide; §6.11, 0.49.18): it flies off a ramp's top on its own rise, at the ramp's angle, and follows every ramp down |
| `probes` | `ground_probe_margin` / `ceiling_probe_margin` | 0.15 / 0.10 m | same | |
| | `max_slope_angle` | 56° ◆ (the steepest ground: above the 45° ramps; steeper than `slide.min_angle` slides) | same | |
| `jump` | `height` | 1.25 m | same | Clears one block |
| | `buffer_ticks` / `coyote_ticks` ◆ | 12 / 12 ticks (0.2 / 0.2 s) | 0.2 / 0.1 s | Coyote time doubled: 0.1 s felt stingy next to other games |
| `launch` ◆ | on a dynamic body underfoot | 0.5 m/s (else 0.1, 1.5 in step grace) | — | Dwell (2026-11-02): a raft afloat hands the player ~0.12 m/s upward each tick; not a launch (`DYNAMIC_GROUND_LAUNCH_THRESHOLD`) |
| `crouch` | `height` ◆ | 0.9 m | 1.0 | Fits 1-tall crawlspaces |
| | `speed` / `mid_air_boost` | 1.6 m/s / 0 | same | |
| `climb` | `speed` / `look_down_threshold` | 3 m/s / 30° | same | |
| | `jump_off_up` / `jump_off_away` / `snap_strength` | 4 m/s / 3 m/s / 10 /s | `jumpOffVelocity` (0, 4, 3) | |
| | `grab_reach` ◆ | 0.25 m | (the trigger box) | How far in front of a ladder's plate it grabs (the least that still catches a walk off its ledge) |
| `swim` ◆ | `speed` / `enter_fraction` / `exit_fraction` | 3 m/s / 0.6 / 0.4 | — | Dwell addition |
| | `buoyancy` / `drag` / `float_fraction` | 12 m/s² / 2 /s / 0.7 | — | |
| | (vitals) ◆ | `shared/vitals/vitals.json` | — | Stamina and oxygen (§6.13, ADR 0069): data, not `PlayerControllerConfig`: drains (sprint 12, swim 6, tread 4 /s), regen 20 /s after 1 s, recover at 25 %, exhausted sink 1.2 m/s; air 20 s, refill 10 s/s, head under at 0.9 submerged |
| `band` ◆ | `boost_gravities` | 2 | — | The flip band (§11) |
| `fly` ◆ | `speed` / `run_factor` / `drag` | 8 m/s / 2.5 / 8 /s | — | Dwell addition (§6.7): speed × 2^(speed level / 2), the same at every height (11 m/s with a speed-up by height until 2026-10-26) |
| | `position_limit` | 33,553 km | — | \|x\|, \|y\|, \|z\| (the wire range; no world limit, Phase 16) |
| `slide` ◆ | `min_angle` / `friction` / `terminal_speed` | 44° / 0.3 / 14 m/s | — | Dwell addition (§6.8): ground steeper than `min_angle` slides; pull `g (sin θ − friction cos θ)`; `terminal_speed` is only what braking slows toward (no cap since 2026-11-25) |
| | `steering` / `steer_speed` | 0.4 × `acceleration` / 5 m/s | — | Across the slope (0.40.11 lowered it to 1.5 m/s by mistake; back to 5, owner 2026-11-02) |
| | `brake` / `brake_deceleration` / `uphill_deceleration` | 0.5 / 10 m/s² / 60 m/s² | — | Up-slope input brakes toward the terminal speed less up to 50 % (60 % until 2026-11-02); momentum up a steep face dies fast (walking and running) |
| | `crouch_terminal_factor` / `crouch_friction` / `crouch_uphill_deceleration` | 1.15 / 0.2 / 0 m/s² | — | A crouched slide; its momentum carries up steep faces against gravity and friction alone (owner, 2026-11-06) |
| `sprint_slide` ◆ | `min_start_speed` / `start_boost` / `max_speed` | 6.5 m/s / 1.5 m/s / 14 m/s | — | Dwell addition (§6.9): crouch while sprinting; speeds along the surface; `max_speed` caps only the start boost (it held downhill slides until 2026-11-25) |
| | `friction` / `slope_gravity` | 0.25 / 1 | — | Friction's coefficient: `μ g cos θ` along the surface (owner, 2026-11-25; 5 m/s² across, any slope, until then; 6 until 2026-11-02); `gravity × slope_gravity × sin θ` along the surface (1.5 from 2026-11-02 to 0.49.5; 1 again, owner 2026-11-06: plain gravity) |
| `air` ◆ | `density` / `drag_area` / `crouch_drag_area` / `scale` | 1.2 kg/m³ / 0.7 m² / 0.4 m² / 0.75 | — | The air's drag (§6.15, owner 2026-11-25): `scale × ½ ρ Cd·A v² ÷ m` |
| | `steer_rate` / `cooldown_ticks` | 90 °/s / 30 ticks (0.5 s, at most 255: the wire's `u8`) | — | Turning toward the move input; before another slide |
| `damage` ◆ | `impact_safe_height` / `impact_lethal_height` / `impact_curve_exponent` | 5 m / 15 m / 2 (14.1 / 24.5 m/s) | — | From the `IMPACTED` event's speed into the surface, read as a fall height (§6.10, 0.49.18; until then 12 m/s and 8 points per m/s, linear) |
| | `impact_surfaces` / `impact_measure` | `Ground` / `DownwardIntoSurface` | — | The contacts that hit (§6.10): `Ground`, a normal no steeper than `probes.max_slope_angle` (floors and ramps); `All`, every contact. The speed: `DownwardIntoSurface`, the downward speed × the surface's cos θ (owner, 2026-11-06); `IntoSurface`, the whole speed into the normal |
| | `crush_speed` / `crush_ticks` | 4 m/s / 6 | — | Phase 20 |
| `step_view` ◆ | `slope` / `max_slope` / `min_speed` | 0.5 / 1.0 / 1 m/s | (PPC `SmoothSteps`: 4 m/s) | Client camera only (§9, Steps): the virtual ramp the eye follows over a step; never read by the sim |
| `advanced` | `step_probe_distance` ◆ / `probe_ring_radius` / `wall_check_distance` | 0.05 m / 0.9 / 0.16 m | 0.01 / same / same | The step's top is read this far past its face (§4) |
| | `step_face_heights` ◆ / `step_footing` ◆ / `step_max_rise` ◆ | [0.05, 0.25] m / 0.01 m / 0.25 m | — | Dwell's step-up (§4): the face rays' heights; the step's edge this far inside the ring after a step; the most the ground rises to a step's foot (`max_step_lift()` = `max_step_height + step_max_rise`) |
| | `external_absorb_threshold` | 0.01 m/s | same | Far above native↔WASM noise (none measured, §8.3) |
| | `max_platform_yaw_speed` | 360 °/s | same | |

A **Unity parity** preset (PPC `ApplyUnityParity`, with Dwell's body dimensions) is kept for
comparison testing (`air_drag_decays_an_air_kick_unity_parity`).

---

## 8. Networking: prediction & reconciliation **[built]**

The PPC relies on Quantum's rollback of the whole world. Dwell predicts **only the local player**
against a small client physics world, and the server is authoritative. The prediction logic is
Rust (`Predictor`, `predictor.rs`): natively it backs the predictor and netcode suites, and in the
browser it runs in the client's WASM module, driven by the game loop (`dwell-client`'s `game.rs`:
fixed 60 Hz ticks, input datagrams, reconciliation, the tick-rate nudge).

### 8.1 Client prediction world
Owned by the `Predictor` (the same `Physics` settings as the server):
- static terrain collision from the chunks the client has streamed (the same `TerrainCollision`
  and `VoxelQuery`);
- **kinematic** (velocity-based) capsules for remote players at their **latest snapshot position,
  dead-reckoned by their velocity** until the next snapshot (at most 0.5 s). Measured against the
  alternative of extrapolating to the predicted present: head-on bumps corrected with 0.17–0.23 m
  per-tick rendered steps and no snaps, versus snaps of 1–2 m (an extrapolated kinematic proxy
  shoves the local player, while on the server two equal-mass bodies stop each other). Tier 1
  proxies (present-time within `PREDICT_PROXY_RADIUS`, ARCHITECTURE §9.4) arrive in Phase 20;
- the local player as the only dynamic body, with the server's body settings.

### 8.2 Loop
- **Input:** each client tick samples input, quantizes it once (`dwell_physics::net::quantize_input`,
  called by `dwell-game`'s input: move clamped to the unit circle, `i8` axes, button bits, yaw as a
  wrapped `i16` fraction of a turn, pitch `i16` for ±90°), predicts with the *dequantized* value
  (`dequantize_input`; the server dequantizes the same integers, so both simulate identical input),
  stores `{seq, input, PlayerController, position, velocity, touched}` in a 256-tick ring, and sends
  a `PlayerInput` datagram carrying the newest 4 inputs (`MAX_INPUTS_PER_DATAGRAM`).
- **Server** (`dwell-sim`): inputs queue per session ordered by `inputSeq` (§11 validation; see
  ARCHITECTURE §8.3). A **jitter buffer** consumes one input per tick once 2 are queued; when it
  runs dry the last input repeats and the buffer re-primes; as a backstop, when the queue stays
  above 60 inputs for a whole 60-tick window (its low-water mark) and did not shrink over it, the
  excess is skipped (at most 96 are queued). A skipped input is movement the client predicted and
  the server never simulates, so every later snapshot snaps the player back: a server stalled
  generating terrain for a fast flyer once skipped them and rubber-banded the player (docs/BUGS.md 1,
  fixed 2026-10-26). So the **client holds its prediction** instead, while the server reports 30 or
  more of its inputs queued (until it reports 6 or fewer) or while 90 of its inputs are
  unacknowledged (a stalled server sends no snapshots; a slow frame's whole catch-up, 60, plus half a
  second of round trip and snapshot lag, under the server's 96: at 45 a 48-tick frame dropped its last
  3 ticks, the server repeated the last input for them, docs/BUGS.md 58): `BUFFER_HOLD`, `BUFFER_RESUME`,
  `UNACKED_HOLD` in dwell-client `game.rs`. The
  client catches up at most 60 ticks a frame (1 s; `MAX_TICKS_PER_FRAME`), so a device drawing
  1 fps or more keeps the server's time: one that dropped time would predict fewer ticks than the
  server simulates, the repeated inputs walking it further than the prediction (or a held jump
  flying and landing on the server while the client predicted one tick of it). The snapshot reports the queue length (`input_buffer`); the client nudges its tick rate
  ±2 % to keep it between 1 and 4 (clock drift between client and server otherwise starves or
  floods it).
- **Snapshot (20 Hz):** compared with the stored entry for `ack_input_seq`: position within 1 cm,
  velocity within 5 cm/s, controller flags and the sprint slide's state (§6.9) equal, external velocity within 5 cm/s → nothing to do
  (the common case). Otherwise the server state is restored (resumable controller state from §8.4
  over the stored entry, which supplies the input) and every unacknowledged input is replayed
  (pipeline + prediction-world step).
- **Smoothing:** the visible position is `predicted + offset`; a replay adds `before − after` to
  the offset so the view doesn't jump, and the offset decays with a 0.1 s time constant. A
  correction above `RECONCILE_SNAP_DISTANCE` (1 m) snaps (offset cleared) — except knockback
  corrections and corrections while the player touched a remote player's proxy, which are smoothed
  up to `KNOCKBACK_SNAP_FACTOR` (4) × that distance. A bump into another player, like a knockback,
  is learnt of a round trip late, and Rapier's player-vs-player contacts mispredict by up to
  ~1.3 m; each history entry records whether the local capsule touched (or nearly touched) a proxy.
- **Knockback:** the server applies server-originated velocity changes after the controller pass,
  before the physics step, and sends `PlayerEvent(Knockback)` with the `input_seq` processed that
  tick. The client records it, restores its own predicted state at `input_seq − 1`, and replays
  with the kick inserted after that input's pipeline. When the snapshot overtakes the event (they
  travel on different channels), the snapshot's `last_knockback_seq` tells the client the
  correction is a knockback.
- Replays are cheap: one dynamic body in a near-empty world, ~6–12 ticks at typical RTTs.

**Measured** (`crates/dwell-sim/tests/netcode.rs`: the real server and per-client predictors over
simulated links, two clients; Release):
- 150 ms RTT, 20 ms jitter, 5 % loss: under 1 % of snapshots replay, position error at the
  acknowledged input p95 < 1 mm, no snaps. The residual corrections are one tick of motion
  (≤ 13 cm at run speed) when jitter starves the server's input buffer.
- Server knockback (14 m/s up while walking): no snaps, largest rendered step ~0.6 m per tick.
- Head-on bump: no snaps, largest rendered step ≤ 0.26 m.
- Sliding (§6.8; two clients, one sliding off steep stairs and steering, the other running into
  them): without latency no replay but the spawn's; at 150 ms RTT, 20 ms jitter and 5 % loss no
  snaps, ack error p95 < 1 µm, corrections ≤ 0.35 m (one or two ticks of slide motion).
- Sprint slide (§6.9; two clients, one sprinting round a square and sliding each side, with turns
  and jumps out): without latency one replay (the spawn); at 150 ms RTT, 20 ms jitter and 5 % loss
  no snaps, ack error p95 ~1 µm, corrections ≤ 0.25 m.
- Input takes effect on the next predicted tick.

### 8.3 Divergence budget **[built]**
Native and WASM builds are not assumed bit-identical; the result is **measured**. Rapier is built
with `enhanced-determinism` and the controller takes its transcendental functions from `libm`. The
five-player golden trace (§10) is stored as shortest round-trip floats and must match bit for bit
in the origin frame, natively and under `wasm32-wasip1` (CI runs the deterministic suites, the whole
`dwell-physics` suite among them, with `cargo test --target wasm32-wasip1`, Node's WASI as the
runner, `tools/wasi-run.mjs`): that run is the native↔WASM divergence check. Measured: positions,
velocities and states bit-identical over all 600 ticks, so no divergence eats into
`external_absorb_threshold` (0.01 m/s).

### 8.4 Wire format
- `PlayerInput`: analog move vector (`i8 moveX, moveY`) for gamepads and touch sticks; `jump`,
  `run`, `crouch`, `fly` and the flight speed level in the `u16` button bitfield; quantized yaw and
  pitch (ARCHITECTURE §8.3).
- The local player's snapshot block carries the body state (capsule centre `f64×3`, velocity
  `f32`), flags, health, `State`, `input_buffer`, `last_knockback_seq`, and the controller state
  needed to resume simulation exactly (`ControllerState`, `to_net` / `from_net` in `net.rs`;
  49 bytes, +12 while climbing, +8 after letting go of a ladder): flags (grounded, jumping,
  crouching, climbing, hasReleased, swimming, flying, faceB); horizontal `current`, `external`, and
  `contribution` (x, z); vertical `accumulated_y`, `platform_y`, `target_y`; the ground's vertical
  velocity; the ground reference (kind + player id; Tier 1 grounds go on the wire with Phase 20);
  jump buffer and coyote ticks; step grace; the sprint slide (§6.9: `slideFlags` — `active` — and
  the cooldown in ticks, `u8`; protocol v15: the controller flags byte was full); ladder and
  released cells. Per-tick scratch (inputs,
  events, probe results, climb, swim and fly velocities) is recomputed.
- Remote players receive only feet position (`i32×3` at 1/256 m, `posfix`), velocity (`f16`), view
  angles, `State`, and flags.
- **[built, Phase 3c — protocol v4, ARCHITECTURE §8.3, ADR 0011]** For the 8,192 km world the
  controller runs on double-precision Rapier (`rapier3d-f64`), the local player's capsule centre is
  `pos64` (exact, so reconciliation compares like for like anywhere) and remote feet positions
  `posfix`. Vertical controller fields (`accumulated_y`, `platform_y`, `target_y`) stay `f32`: they
  are velocities and platform heights, not the player's height. `pos64` accepts ±`POS64_LIMIT`
  (33,554 km), where flight is held (protocol v7); a flying player's remote
  `posfix` position clamps at ±8,388 km.

---

## 9. Client presentation (from the PPC view layer) **[built, except animation]**

- **Camera** (`dwell-client`'s `game.rs`, eye height in `dwell-game`'s `eye.rs`): first-person at
  the smoothed render position (interpolated between the last two ticks plus the correction
  offset). When the player is placed (joining or respawning) the interpolation and the eye height
  start afresh at the new position, so no frame draws (or aims the crosshair) from the state
  before. **Field of view** (`dwell-lod`'s `base_fov`, re-exported by `dwell-client`'s
  `render/camera.rs`): the player's Field of view setting (default 75° vertical, 60–100°); screens
  wider than ≈ 1.55 get a narrower vertical one so the horizontal stays what the setting gives at
  that aspect (100° at the default). An uncapped wide view made forward and backward walking look faster than strafing
  at the same speed (playtest); the sim itself moves at the same speed in every direction
  (`every_direction_moves_at_the_same_speed`). **Motion effects** (Phase 29,
  [`MOTION_EFFECTS.md`](./MOTION_EFFECTS.md)): the vertical FOV widens with the camera's speed
  (the predicted velocity, so falls and knockback count; scaled by the controller state's gain) —
  eased from 0 at `walk_speed` to the sprint boost at `run_speed`, then log-scaled up to the flight
  boost, as a zoom-out percentage of the base (+10 % / +20 %, `2·atan(tan(base/2)·(1 + boost))`) —
  smoothed by a critically damped spring and clamped to 120°; wind
  streaks blow past the screen's edges. They read the controller's state and never write it, so
  prediction stays deterministic; they reset on a teleport, respawn and the turn-over across the
  midplane, and hold while the menu is open.
  The eye height is computed once per tick from the feet (never the capsule centre, whose height
  changes with crouching) and interpolated between ticks. The sim moves the body in jumps the
  camera must not show, and each is folded into an offset that decays:
  - **Steps: the virtual ramp** (owner, 2026-10-20: "treat steps like half ramps, so smooth
    transition between them"; `dwell-game`'s `StepSmoother`). A grounded feet change of 0.1 m up
    to `max_step_lift()` (+ 5 cm) in one tick (the step-up lift, a ramp's rise to the step
    included, or the ground snap down a stair) becomes an offset that decays **linearly**, at the
    vertical speed of a walker on a ramp: `max(step_view.min_speed, slope × horizontal speed)`. A
    lone step's slope is `step_view.slope` (0.5: a ½ m step over 1 m walked, a ½ m ramp; 2.5 m/s
    walking, 4 m/s running). On a stair (steps the same way within 3 m) the slope is the stair's
    own, the last two treads' rise over their run, clamped to `slope`…`max_slope` (1.0, 45°), so
    the eye moves on every tick from the first step to the last like one ramp. Further behind than
    one step it speeds up by half the excess (a stair steeper than the ramp so far); the offset is
    clamped to two steps. A jump or fall mid-transition leaves the offset decaying; airborne feet
    changes are not steps. Standing still, it settles at `min_speed` (1 m/s).
    **Why the camera, not the body (measured, 2026-10-20).** On 0.20.5, ½ m step stairs (treads
    0.6/1/2 m, walk and run, up and down) kept 93–100 % of the horizontal speed through every
    step-up (mean 100 %), with no stall or airborne tick: the body had no hitch. The hitch was the
    old curve (PPC `SmoothSteps`: 4 m/s + 6/s of the offset), which started each step at 7 m/s in
    one tick and slowed: a kick per step, a stair climbed in bursts (the eye stood still between
    steps), up to 0.2 m off a straight ramp going up and 0.34–0.77 m behind it going down. Three
    approaches were weighed: (a) moving the capsule along a virtual ramp in the sim (the owner's
    first idea; new controller state in the snapshot, prediction risk, and the capsule must clear
    the step's edge so it rises early anyway), (b) a discrete body with the camera and the
    animation hiding the step, and (c) a mix. Shooters do (b): Quake 3 (and the Call of Duty
    engines built on it) lift the hull in one move (`PM_StepSlideMove`) and lower the view by the
    step's change decaying linearly over 200 ms (`CG_StepOffset`); Source smooths the view on
    stairs the same way, and Unreal's `CharacterMovementComponent` steps up discretely and leaves
    the smoothing to the camera. (b) was chosen: it removes the measured hitch with no change to
    the sim, the wire or prediction (0 new snapshot fields, the golden trace unchanged), and Dwell's
    version ties the decay to the walking speed, so the eye's path is the ramp itself rather than
    a fixed time. A drawn (third-person) body uses the same `StepSmoother` per frame (`follow`:
    a remote's step-up arrives interpolated, so its drawn feet follow at no more than
    `max_slope × speed`, slopes up to 45° exactly) with foot IK on the render-side ground
    (`CHARACTERS.md` §9.2, Steps). `tests/step_up.rs` pins what it relies on: no step-up lifts further in a tick
    than this, and ½ m stairs keep over 90 % of the speed, on the ground.
  - **Crouch**: the sim's crouch is instant, and in mid-air it moves the feet by the height
    difference (the head stays put). The eye change on the crouch tick, less the tick's own
    vertical motion, decays at 12/s.
  - Offsets beyond a step (or 2 m for crouch) are teleports and are not smoothed.

  `platform.yaw_delta` turns the camera with rotating ground. Dwell's world is **right-handed, Y
  up**: yaw 0 looks along +Z, and right of +Z is −X (the PPC's Unity convention is left-handed); the
  controller's camera-right vector (`camera_right`) follows this.
- **Players:** remote players are capsules with a visor, interpolated 100 ms in the past
  (`dwell-game`'s `remotes.rs`, `INTERP_DELAY_MS`); dead players are drawn grey and lying on the ground (`dwell-client`'s
  `render/geometry.rs`; the
  physics ragdoll moves to Phase 21 with the client debris world). While dead, the camera looks
  down at the body from behind and above, turning around it with the look yaw, until respawn.
- **Animation:** not yet — there are no character models. The parameters listed by the PPC
  (`Speed`, `IsGrounded`, … from `State`, velocity, and flags) are all available client-side.
- **Debug overlay** (F3): state, ground ref and gap, wall/ceiling/submersion, position, velocity,
  layer velocities (current, external, target), prediction stats (snapshots, replays, snaps,
  knockback replays, error at ack, last correction, smoothing offset), server input buffer, tick
  rate, RTT; probe rays (ground ring, walls) and the velocity vector drawn in 3D.
- **Network condition simulator:** `?netsim=<rtt ms>,<jitter ms>,<loss %>` wraps the transport
  (`dwell-client`'s `net/netsim.rs`).

---

## 10. Testing (porting the PPC test suite)

**Built:** the PPC's headless Quantum tests are ported to Rust in `crates/dwell-physics/tests`,
using a `PlayerTestWorld` builder (`tests/common/mod.rs`) with voxel primitives (floor, block
steps, half steps (static Tier 1 boxes), walls, 1×2 doorways, 1-tall crawlspaces, ladder columns,
water pools), Tier 1 boxes (static, kinematic or dynamic) as platforms and ramps, scheduled kicks
and explosions, and per-player event counters. Expectations use Dwell's default config
(recommended feel, voxel capsule). The **movement playground** — a block step, a doorway, a
crawlspace, a ladder to a ledge and a pool near the spawn — is a structure file
(`shared/structures/playground.json`) stamped over the flat world by the netcode suite
(Phase 15; it was generator version 1 with slab stairs, slope features and a launch pad). The
launch-pad knockback test is a server-issued knockback.

| PPC suite | Dwell equivalent |
|---|---|
| Phase1Skeleton | `movement.rs`: the body's settings, stands still without drift or tipping; a heavy cluster pushes the player |
| Phase2Movement | `movement.rs`: probes, speeds, accel/decel/reverse, walls, no diagonal speed-up, step-up on half steps, blocked by full blocks, air control, external absorption and decay. `step_up.rs` (Dwell): the step-up's approach matrix — ½ m Tier 1 and voxel steps, two-step stairs, an outside corner, a step beside a wall, a step at a 20° ramp's top; 0–80° off the face's normal; walk, sprint and crouch; 7 starting distances across a tick's travel — where every approach climbs without stalling (under 40 % of its speed), leaving the ground, dropping back or lifting further than the camera smooths; jumps onto a ½ m step and a 1 m block from every reachable take-off; no step into a low ceiling (crouched under it, a step); no step while walking along a face; a sprint slide stepping up and sliding on |
| Phase3Vertical | `vertical_crouch.rs`: fall and land event, jump apex, buffer, coyote, no double jump, ceiling, launch, a 20° ramp |
| Phase4Crouch | `vertical_crouch.rs`: feet planted, crouch into a crawlspace, blocked stand-up, mid-air tuck |
| Phase5Platform | `platform_climb_swim.rs`: riding translating, rotating, elevating and dynamic Tier 1 bodies; jump-off keeps momentum; explosion |
| Phase6Climb | `platform_climb_swim.rs`: ladder columns: grab, climb, look-down reversal, strafe, jump-off, climb over the top |
| CharacterStacking / GroundedConsistency / StepSmoothness | `scenario.rs`: the same scenarios on voxel geometry (standing on heads, half-step stairs, stair corners, ledges) |
| GoldenTrace | `scenario.rs`: the five-player scenario is identical across repeated runs and matches `tests/golden/scenario.trace` bit for bit in the origin frame (natively and under `wasm32-wasip1`, §8.3); far from the origin and on face B every state must match and positions stay within 1 mm. Re-record with `DWELL_UPDATE_GOLDEN=1` (origin frame only); re-recorded on Rapier in Phase 24 |
| — (Dwell) | Swim enter/float/dive/exit and shallow water (`platform_climb_swim.rs`); creative flight (`flight.rs`: hover, rise/sink/move, speed growing with height, the terrain-band cap, no ceiling (out through the build sphere), the speed level, flying round the rim to face B, a fast dive stopping on the ground); sliding on steep ground (`slide.rs`, §6.8); the sprint slide (`sprint_slide.rs`, §6.9); auto-jump, edge guard, doorways, crawlspaces, block-under-feet removal, same-tick collision with a placed block, chunk seams (`scenario.rs`); voxel ray casts and flooded cells (`voxel_query.rs`); impacts on the ground only: floors and ramps hurt, walls and ceilings not (`impact.rs`, §6.10); the bifacial controller (`bifacial.rs`) and Tier 1 bodies across the midplane (`tier1_bifacial.rs`); the predictor against an in-process server (`tests/predictor.rs`: no replays without surprises, knockback replays, the render offset decaying, death, remote proxies, a sprint slide and its cooldown resumed from a snapshot). Networked players (`crates/dwell-sim/tests/netcode.rs`, the `NetSim` harness: the real server and per-client predictors over simulated links) — input validation and rate limits, impact damage from falls, death and respawn on every client, reconciliation under latency, jitter and loss, knockback replay, player bumps, block edits, sliding and the sprint slide (exact without latency, no snaps at 150 ms RTT), the server's flight policy and fast flight. Later phases: crush and push-force cap (Phase 20) |

Performance gate: 64 players' controller passes (excluding the physics step) under 1 ms/tick —
measured at ~0.48 ms in a Release build with `enhanced-determinism` on, ~0.51 ms ~8,000 km from the
origin (before Phase 16); checked by `sixty_four_players_controller_passes_cost_under_1_ms_per_tick` (`scenario.rs`;
strict in optimised builds, 25 ms in unoptimised ones; a release step of the CI `rust` job).

**Far from the origin** (ADR 0011): every test describes its world in a local frame that
`tests/common/mod.rs` places in the world — its y 0 at sea level (`ORIGIN_Y` = 32, the flat
worlds' surface, so the flight speeds' heights are local heights; the midplane is 32 m below);
`DWELL_ORIGIN_X=far` puts it 49 152 m east, 848 m from the rim (Phase 16; 7 999 488 m before), and the
whole `dwell-physics` suite — the golden trace and the performance gate included — and the netcode
suite pass there unchanged (CI runs both; the `wasm32-wasip1` run is in the origin frame).
World-level tests cover the rest: walking off the rim of the disc falls toward the midplane, not
into a void (`crates/dwell-sim/tests/streaming.rs`).

## 11. The bifacial world (Phase 13) **[built]**

([ADR 0023](./adr/0023-bifacial-world.md), [`BIFACIAL_WORLD.md`](./BIFACIAL_WORLD.md) §3, §6.) Down is
always toward the midplane (y = −2,048), so a face-B player stands upside down.

- **The face-local frame** (`frame.rs`). The controller is written for an upright player.
  `PlayerController::face` (±1) says which side the body is on; for face B every pass runs in the
  *mirror image* of the world — heights y → −4,096 − y (voxel rows y → −4,097 − y, the frame the
  face's terrain is generated in), vertical velocities and contact normals negated, shaped blocks
  turned over (`dwell_blocks::mirror`) — where gravity points to −y as ever. `Frame` maps positions,
  velocities, rows, states and shapes, each through `dwell_world::FaceFrame` (the world's one face
  transform, BIFACIAL_WORLD.md §11), and `FaceQuery` (the voxel queries) and the passes' private
  `pos`/`vel`/`set_pos`/`set_vel` cross the boundary; on face A the maps are the identity, so face A
  plays exactly as the upright controller. `Players::position`, `velocity`, `feet` and `head` stay in
  the world (`feet` is above `head` on face B). The face switches (in `step_input`) when the body
  centre is more than 5 cm across the midplane; the layers' vertical state is mirrored with it. An
  upside-down player's right is the frame's left, so `move_x` is negated on face B (the heading
  `yaw` is a world azimuth and unchanged as far as the controller goes; the client turns its mouse
  the other way, and turns its heading by 180° when its face changes, so the server only sees the
  inputs).
- **The flip band.** In open air within `FLIP_BAND` (4 m) of the midplane a player moves as when
  swimming (the swim layer), without buoyancy or drag. Moving toward the midplane it is accelerated
  by `band.boost_gravities` (2) × gravity, so it is carried across; moving away, the midplane's pull
  (`gravity · h / band`) fades to zero at it. The player's own jump/crouch/look input steers as in
  water. Nothing slows the body, so it swings across the midplane under gravity. Dynamic Tier 1
  bodies get the same gravity by side and band from `Physics::step` (`tier1_bifacial.rs`).
- **Crossing.** Digging through the core or going over the rim brings a player to the band; on the
  far side "down" points back, so the player presses jump (up, away from the midplane) to go on.
  `controller_flags::FACE_B` / `player_flags::FACE_B` (protocol v12) carry the face.
- **Mirror equivalence.** `DWELL_FACE=b cargo nextest run -p dwell-physics` puts the controller
  suites' local frame on face B (`tests/common/mod.rs`: geometry, spawns, velocities, inputs and
  rotations mirrored) and every case holds (CI runs it; the two `voxel_query.rs` ray-cast tests,
  which test world-frame geometry, are skipped). Controller decisions are identical: the five-player
  golden trace matches every state on face B with positions within 1 mm.
- **Camera and look** (§9): eye height is measured along the player's up; the view's pitch is toward
  that up; when the face changes the body turns over and the camera keeps pointing the same way
  (BIFACIAL_WORLD.md §6): the look continues across (`FaceFrame::look_across`, heading kept,
  pitch mirrored: the same world forward), and the upside-down view is drawn rolled back by half a
  turn about its forward axis, easing in and out to 0 over `crossingRollS` (0.8 s;
  `dwell-game`'s `face_flip.rs`, applied by `dwell-client`'s `render/camera.rs` `aim`); the eye
  swings across the body over the same time (`eye.rs`). The controller continues the crossing tick's look the same way
  (`step_input`): its input was sampled on the face before, and a look down a ladder must not
  climb back for that tick. In the flip band a body can swing across the midplane and back, and
  each crossing continues the look again (no hysteresis).
