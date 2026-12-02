//! Felling (docs/FELLING.md): pieces that lose their support become bodies, fall and tip, and at
//! rest become blocks again. The server runs them (ARCHITECTURE.md §7.1, §7.3); `server.rs` calls
//! [`Felling::detach`] after a tick's edits and [`Felling::step`] / [`Felling::settle`] after the
//! physics step, and sends the voxel changes and the entity messages.

use dwell_blocks::{Axis, StateId, info, state_property, with_property};
use dwell_physics::Collide;
use dwell_physics::frame::{GridMaps, grid_of_pose};
use dwell_physics::predictor::WaterDrag;
use dwell_physics::{BodyHandle, DQuat, DVec3, Physics, PieceCell};
use dwell_world::support::{SupportRules, detached_pieces};
use dwell_world::{CELL_H, FaceFrame, M, VoxelWorld, m_of_row, row_of_m};

/// The felling tunables as data (shared/physics/felling.json → `felling.gen.rs`; seconds, m/s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FellingData {
    pub rider_reach: u32,
    pub max_system_cells: usize,
    pub max_piece_cells: usize,
    pub topple_spin: f64,
    pub cut_tip: f64,
    pub sleep_linear: f64,
    pub sleep_angular: f64,
    pub rest_drift: f64,
    pub sleep_seconds: f64,
    pub settle_every_ticks: u32,
    pub max_seconds: f64,
    pub max_settles: u8,
    pub beach_seconds: f64,
    pub hit_speed: f64,
    pub hit_damage_per_speed: f64,
    pub hold_speed: f64,
    pub push_hold_seconds: f64,
    /// How long (s) a settling piece is drawn gliding into its blocks' places (the clients').
    pub settle_glide_seconds: f64,
    /// How far past its place (a fraction of the glide) it swings before it rests.
    pub settle_bounce: f64,
    /// The most terrain-collision chunks built a tick round falling pieces (nearest first).
    pub terrain_chunks_per_tick: u32,
}

#[path = "felling.gen.rs"]
mod generated;
pub use generated::FELLING;

/// A body kind's rules (`shared/physics/bodies.json`; docs/BUILT_BODIES.md §2): what may be done to
/// a moving body of cells. Its index in [`BODY_KINDS`] is the wire's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyKind {
    pub name: &'static str,
    /// A block placed against one of its cells joins it.
    pub place: bool,
    /// A cell of it may be broken.
    pub breaks: bool,
    /// A break that leaves it in more than one connected group splits it.
    pub split: bool,
    /// At rest it becomes blocks again.
    pub settles: bool,
    /// It may settle while afloat (a cell in a liquid, the body lighter than it). False: it keeps
    /// drifting with the current until it has rested out of the water `beach_ticks` (owner,
    /// 2026-11-12: floating trees "should never settle, it causes them to block up rivers").
    /// Waterlogging (later) would sink a soaked body instead (docs/WORK_QUEUE.md Future).
    pub settles_afloat: bool,
    /// Saved with the world.
    pub saved: bool,
    /// Blocks a body of this kind is built on (the build platform): they stay in the world's grid;
    /// a block placed on one's top starts a body of this kind there, held still while it rests on
    /// one (docs/BUILT_BODIES.md §3).
    pub built_on: &'static [&'static str],
}

/// The kind a body built on a block of state `m` is (its block in a kind's `builtOn`).
pub fn kind_built_on(m: StateId) -> Option<u8> {
    let name = info(m).name;
    let block = name.split('[').next().unwrap_or(name);
    BODY_KINDS
        .iter()
        .position(|k| k.built_on.contains(&block))
        .map(|i| i as u8)
}

/// Where a block placed into the world's cell goes instead of the grid (docs/BUILT_BODIES.md §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Divert {
    /// Into the held body `id`, as its cell `cell` (its grid): it touches that body.
    Join { id: u32, cell: [i32; 3] },
    /// A new body of `kind`: it is on a build platform's top.
    New { kind: u8 },
    /// A new free body of `kind`: it is on open water (liquid under it, no land beside it), the
    /// start of a raft (docs/CANNONS.md; owner, 2026-11-18: "Built on water").
    Float { kind: u8 },
    /// Nowhere: a held body's cell is already there.
    Taken,
}

/// Hold E on a body (`shared/physics/bodies.json` `hold`): bail its hull or right it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoldRules {
    /// How long E is held before the hold acts (s).
    pub hold_seconds: f64,
    /// How long a full hull takes to bail (s).
    pub bail_seconds: f64,
    /// How fast a tipped body turns back upright (rad/s).
    pub right_rad_per_s: f64,
    /// The lift while it rights (m/s, along the face's up).
    pub right_lift_ms: f64,
    /// Upright within this many degrees: nothing to right.
    pub upright_deg: f64,
    /// The reach from the body's nearest cell (m).
    pub reach_m: f64,
}

/// How bodies float (`shared/physics/bodies.json` `water`; docs/BUILT_BODIES.md §6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterRules {
    /// The drag coefficient of a body moving through water: the water's resistance is
    /// ½ · its density · this · the area under water facing the motion · speed².
    pub drag_coefficient: f64,
    /// The speed (m/s, relative to the water) the speed-squared drag takes away only above
    /// (BUGS.md #220; owner, 2026-11-23: "in real water boats don't often come to a stop, they keep
    /// moving in the same direction for a while"): a boat let go glides on under the gentle linear
    /// `drag` alone, and a fast one is still slowed hard down to it.
    pub glide_speed: f64,
    /// A further slowing of a body's sideways velocity in water (/s), by how much of it is under:
    /// what stills a slow drift, which the speed-squared drag barely touches.
    pub drag: f64,
    /// The slowing of its up-and-down velocity (/s), the same way: a bobbing body makes waves,
    /// which still it in a few bobs.
    pub heave_drag: f64,
    /// Slowing of its spin (/s), the same way.
    pub angular_drag: f64,
    /// The water (m³/s) each m² of a hull's openings below the water line lets in (docs/CANNONS.md
    /// §12 H2): a side opening of a cell is 1 × ½ m, a floor or top one 1 × 1 m.
    pub flood_m3s_per_m2: f64,
}

// Included (not a `#[path]` module) so rustfmt leaves the generated file as written.
mod bodies_generated {
    include!("bodies.gen.rs");
}
pub use bodies_generated::{BODY_KINDS, HOLD, NEVER_SETTLES_WITH, WATER};

/// How water slows body `body` sideways (docs/BUILT_BODIES.md §6), the server's and the clients'
/// stand-ins' alike: ½ · the liquid's density · `WATER.drag_coefficient` · the area of its sides
/// under water facing the motion (its bounds' sides, as deep as the share of it under) · speed²,
/// and `WATER.drag` by that share, relative to the water's current. Nothing out of the water.
pub fn water_drag(world: &mut VoxelWorld, physics: &Physics, body: BodyHandle) -> WaterDrag {
    water_drag_with(
        world,
        physics,
        body,
        &mut dwell_world::falls::FallMemo::default(),
    )
}

/// [`water_drag`], the waterfalls' reads kept in `falls` across bodies (one pass, the world
/// unchanged).
pub fn water_drag_with(
    world: &mut VoxelWorld,
    physics: &Physics,
    body: BodyHandle,
    falls: &mut dwell_world::falls::FallMemo,
) -> WaterDrag {
    let mut centres = Vec::new();
    physics.collider_centres(body, &mut centres);
    let rotation = physics.rotation(body);
    let (mut under, mut liquid) = (0.0, 0.0);
    for &c in &centres {
        let (fraction, density) = cell_in_liquid(world, c, rotation);
        under += fraction;
        liquid += fraction * density;
    }
    let Some((lo, hi)) = physics.aabb(body).filter(|_| under > 0.0) else {
        return WaterDrag::default();
    };
    let share = under / centres.len() as f64;
    let size = hi - lo;
    let depth = size.y * share;
    let k = 0.5 * (liquid / under) * WATER.drag_coefficient / physics.mass(body).max(1e-6);
    // The water's current where the body is (docs/WATER_SURFACE_GRID.md §2c): it drifts with it.
    let [cu, cv] = world.currents.at(physics.position(body).to_array());
    // Under a waterfall (docs/WATER_SURFACE_GRID.md §2e): pushed down and out by it, as players are.
    let centre = ((lo + hi) * 0.5).to_array();
    let fall = dwell_world::falls::push_at_with(
        world,
        centre,
        0.5 * size.y,
        0.5 * size.x.max(size.z),
        falls,
    );
    WaterDrag {
        kx: k * depth * size.z,
        kz: k * depth * size.x,
        linear: WATER.drag * share,
        glide: WATER.glide_speed,
        current: [f64::from(cu), f64::from(cv)],
        fall,
        face: dwell_world::FaceFrame::at_height(centre[1]),
    }
}

/// The kind of wire index `k`; an unknown one is natural (the first).
pub fn body_kind(k: u8) -> &'static BodyKind {
    BODY_KINDS.get(usize::from(k)).unwrap_or(&BODY_KINDS[0])
}

/// Whether block state `m` keeps a body holding it from settling (`NEVER_SETTLES_WITH`, a ship's
/// helm; owner, 2026-12-02).
pub fn keeps_a_body(m: StateId) -> bool {
    NEVER_SETTLES_WITH.contains(&dwell_blocks::block_of(m).name)
}

impl Falling {
    /// Whether it may settle into the grid: its kind settles and it holds no block that keeps a
    /// body a body ([`keeps_a_body`]: a helm, whatever the rest is made of).
    pub fn may_settle(&self) -> bool {
        body_kind(self.kind).settles && !self.kept()
    }

    /// Whether it holds a block that keeps it a body, at rest, afloat or sunk ([`keeps_a_body`]).
    pub fn kept(&self) -> bool {
        self.cells.iter().any(|&(_, m)| keeps_a_body(m))
    }

    /// Afloat this tick (a cell of it in a liquid and the body lighter than it): a ship's helm
    /// steers it only then (docs/CANNONS.md C5).
    /// Held still on its build platform (docs/BUILT_BODIES.md §3).
    pub fn is_anchored(&self) -> bool {
        self.anchored
    }

    pub fn is_afloat(&self) -> bool {
        self.afloat
    }
}

/// What breaking a cell of a body did (docs/BUILT_BODIES.md §4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BreakOutcome {
    /// The cells that left the body, in its grid: the broken one, then those split off.
    pub removed: Vec<[i32; 3]>,
    /// The new bodies split off it (indices in `pieces`).
    pub spawned: Vec<usize>,
    /// The body had no cells left: it is gone.
    pub gone: bool,
}

/// A cell's box in its piece (`offset` in the piece's grid): its block's mass, colliding as a
/// carrier (logs: everything; falling sand: the world, it passes players) or a rider (leaves:
/// nothing, or the world in a piece of riders only, which lands as leaves); a cannonball with
/// everything.
fn piece_box(offset: [i32; 3], m: StateId, carrier: bool, riders_only: bool) -> PieceCell {
    let s = info(m);
    PieceCell {
        center: offset_m(offset),
        half: DVec3::new(0.5, 0.5 * CELL_H, 0.5),
        mass: f64::from(s.density_kg_m3).max(1.0) * CELL_H,
        // A cannonball (a cannons-data ball) collides with everything, players too: it shoves them
        // by its momentum (owner, 2026-11-25, BUGS.md #242); it hurts no one (`hits` counts only a
        // piece's carriers).
        collide: if dwell_physics::ball_of(m).is_some() {
            Collide::All
        } else if carrier {
            if s.support_role == dwell_blocks::SupportRole::Falls {
                Collide::World
            } else {
                Collide::All
            }
        } else if riders_only {
            Collide::World
        } else {
            Collide::None
        },
        hull: dwell_physics::piece_hull(m),
        joined: 0,
    }
}

/// Whether a cell of state `m` carries in a piece (it, not riders, collides).
fn carries(m: StateId) -> bool {
    matches!(
        info(m).support_role,
        dwell_blocks::SupportRole::Carrier | dwell_blocks::SupportRole::Falls
    )
}

/// `cells` with the carriers first (as `Falling::cells` keeps them), and how many there are.
fn carriers_first(mut cells: Vec<([i32; 3], StateId)>) -> (Vec<([i32; 3], StateId)>, usize) {
    cells.sort_by_key(|&(_, m)| !carries(m));
    let n = cells.iter().filter(|&&(_, m)| carries(m)).count();
    (cells, n)
}

/// The piece's boxes for its cells (carriers first, `carriers` of them). In a body that isn't
/// natural (`kind` > 0: a built one) every solid, non-passable block collides with everything.
fn piece_boxes(cells: &[([i32; 3], StateId)], carriers: usize, kind: u8) -> Vec<PieceCell> {
    cells
        .iter()
        .enumerate()
        .map(|(k, &(o, m))| {
            if kind == 0 {
                return piece_box(o, m, k < carriers, carriers == 0);
            }
            let s = info(m);
            let mut b = piece_box(o, m, true, false);
            b.collide = if s.solid && !s.passable {
                Collide::All
            } else {
                Collide::None
            };
            b
        })
        .collect()
}

/// The 6-connected groups of `cells` (offsets in a piece's grid), largest first.
fn connected_groups(cells: &[([i32; 3], StateId)]) -> Vec<Vec<([i32; 3], StateId)>> {
    let index: std::collections::HashMap<[i32; 3], StateId> = cells.iter().copied().collect();
    let mut seen = std::collections::HashSet::new();
    let mut groups = Vec::new();
    for &(start, _) in cells {
        if !seen.insert(start) {
            continue;
        }
        let mut group = Vec::new();
        let mut stack = vec![start];
        while let Some(c) = stack.pop() {
            group.push((c, index[&c]));
            for d in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let n = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
                if index.contains_key(&n) && seen.insert(n) {
                    stack.push(n);
                }
            }
        }
        groups.push(group);
    }
    // Largest first; ties in the order found (the cells' order).
    groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
    groups
}

/// The felling tunables in the server's units (docs/FELLING.md §5; ARCHITECTURE.md §7.4's sleep
/// values), from [`FELLING`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FellingRules {
    pub support: SupportRules,
    /// A piece slower than these (m/s, rad/s) for `sleep_ticks` settles.
    pub sleep_linear: f64,
    pub sleep_angular: f64,
    /// Or within this (m, at its farthest point) of where it began counting.
    pub rest_drift: f64,
    pub sleep_ticks: u32,
    /// Pieces due settle together on every this many ticks (one modification, one terrain
    /// collision rebuild a chunk, for all of them).
    pub settle_every_ticks: u32,
    /// A piece still moving after this long settles where it is.
    pub max_ticks: u32,
    /// A piece that settles unanchored this many times stays where it is.
    pub max_settles: u8,
    /// A piece that was afloat (of a kind that doesn't settle afloat) settles only after this
    /// many ticks out of the water (beached), its still and age counted from then.
    pub beach_ticks: u32,
    /// The most cells one piece may have (a larger one stands).
    pub max_piece_cells: usize,
    /// The spin (rad/s) a piece cut by a player starts with, tipping it away from them: a trunk
    /// cut straight through would otherwise balance on its stump.
    pub topple_spin: f64,
    /// The share of the topple a trunk let go by breaking a damaged log under it tips with, toward
    /// the side of that log that lost the most (docs/BLOCK_DAMAGE.md §16).
    pub cut_tip: f64,
    /// A piece hitting a player faster than this (m/s toward them) hurts, `hit_damage_per_speed`
    /// points per m/s over it.
    pub hit_speed: f64,
    pub hit_damage_per_speed: f64,
    /// A piece slower than this (m/s, at any point) is held from players' contacts (a dominance
    /// group), and moved by their push instead (`Players::step_push`, the same in the clients'
    /// prediction); faster, it moves as the physics says (held fast while falling, it would
    /// squeeze a player under it through the ground). Docs/BUILT_BODIES.md §6.
    pub hold_speed: f64,
    /// A piece pushed is held this many ticks after its last push, however fast it goes.
    pub push_hold_ticks: u32,
    /// The most terrain-collision chunks built a tick round falling pieces.
    pub terrain_chunks_per_tick: u32,
}

/// The server's ticks a second.
const TICKS_PER_SECOND: f64 = 60.0;

fn ticks(seconds: f64) -> u32 {
    (seconds * TICKS_PER_SECOND).round() as u32
}

impl From<FellingData> for FellingRules {
    fn from(d: FellingData) -> Self {
        Self {
            support: SupportRules {
                rider_reach: d.rider_reach,
                max_cells: d.max_system_cells,
            },
            sleep_linear: d.sleep_linear,
            sleep_angular: d.sleep_angular,
            rest_drift: d.rest_drift,
            sleep_ticks: ticks(d.sleep_seconds),
            settle_every_ticks: d.settle_every_ticks,
            max_ticks: ticks(d.max_seconds),
            max_settles: d.max_settles,
            beach_ticks: ticks(d.beach_seconds),
            max_piece_cells: d.max_piece_cells,
            topple_spin: d.topple_spin,
            cut_tip: d.cut_tip,
            hit_speed: d.hit_speed,
            hit_damage_per_speed: d.hit_damage_per_speed,
            hold_speed: d.hold_speed,
            push_hold_ticks: ticks(d.push_hold_seconds),
            terrain_chunks_per_tick: d.terrain_chunks_per_tick,
        }
    }
}

impl Default for FellingRules {
    fn default() -> Self {
        FELLING.into()
    }
}

/// A falling piece: its body and its cells (offsets in cells from its reference cell, whose centre
/// was the body's origin when it spawned, and their states).
#[derive(Clone, Debug)]
pub struct Falling {
    pub id: u32,
    pub body: BodyHandle,
    pub cells: Vec<([i32; 3], StateId)>,
    /// How many of `cells` (the first) are carriers; 0: riders only (no collider).
    pub carriers: usize,
    /// How many times its cells have settled without an anchor before.
    pub settles: u8,
    still: u32,
    /// Where it was (its origin and rotation) when its still ticks began counting.
    rest: Option<(DVec3, DQuat)>,
    age: u32,
    /// Its kind (an index into [`BODY_KINDS`]; 0 natural).
    pub kind: u8,
    /// The players it has hurt (their keys, `hits`), each hurt once by a piece.
    hurt: Vec<u64>,
    /// Whether it is held from players' contacts now (slow, or pushed lately).
    held: bool,
    /// Ticks it stays held for its last push (`push_hold_ticks`).
    pushed: u32,
    /// Held still on its build platform (docs/BUILT_BODIES.md §3) until no cell of it rests on one.
    anchored: bool,
    /// How far its cells reach from its body's origin (m).
    reach: f64,
    /// Afloat this tick (`float`): a cell of it in a liquid and the body lighter than it
    /// (docs/BUILT_BODIES.md §6): a kind that doesn't settle afloat (`settles_afloat`) keeps
    /// drifting with the current instead of settling (owner, 2026-11-12).
    afloat: bool,
    /// Ticks since it was last afloat (`beach_ticks` before it may settle on dry ground).
    dry: u32,
}

/// A player's body for [`Felling::hits`]: an upright capsule (centre, radius, the half length of
/// its straight part; world metres) and its velocity, keyed by the caller.
#[derive(Clone, Copy, Debug)]
pub struct PlayerBody {
    pub key: u64,
    pub center: DVec3,
    pub radius: f64,
    pub half_cylinder: f64,
    pub velocity: DVec3,
}

/// What a settle (or a timeout) leaves: the cells written and the piece's id.
pub struct Settled {
    pub id: u32,
    pub cells: Vec<([i32; 3], StateId)>,
    /// The piece's settle count, for the integrity pass on what it placed.
    pub settles: u8,
}

#[derive(Default)]
pub struct Felling {
    pub pieces: Vec<Falling>,
    next_id: u32,
    /// The steps counted (`step`), for `settle_every_ticks`.
    steps: u32,
    pub rules: FellingRules,
    /// The settling pieces resting on a body that never settles (a built one, a ship;
    /// docs/CANNONS.md C4): piece id → (that body's id, the ticks it has been still on it).
    riding: std::collections::HashMap<u32, (u32, u32)>,
    /// The pieces due to join the body they ride (piece id, body id), from the last `step`; the
    /// server takes them (`merge`).
    pub joins: Vec<(u32, u32)>,
    /// Each body's air cells (`air_cells`) by id, with its cells' fingerprint when found.
    air: std::collections::HashMap<u32, Hull>,
    /// The built bodies sunk (in a liquid, no longer afloat; docs/CANNONS.md §12 H2): they settle
    /// into the world once at rest (owner, 2026-11-18: a sunk ship "Settles into the world").
    sunk: std::collections::HashSet<u32>,
}

/// Whether height `y` (m) lies within the world's chunk rows (a piece past them is lost).
fn in_world_rows(y: f64) -> bool {
    let n = dwell_world::CHUNK_SIZE;
    let lo = dwell_world::m_of_row(dwell_world::MIN_CHUNK_Y * n);
    let hi = dwell_world::m_of_row((dwell_world::MAX_CHUNK_Y + 1) * n);
    (lo..=hi).contains(&y)
}

/// The centre of world cell `c` (m).
/// How a felled trunk's upside-down wood ramp lies over the stump's ramp (a wood's
/// `fellWedgeTrunk`, shared/tools).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WedgeTrunk {
    /// The notch's upper face: the trunk's ramp thick at the hinge, so the two ramps meet on the
    /// hinge's edge in a V open toward the notch, and the trunk, resting on that edge with its
    /// weight over the notch, pivots into it (an open-face notch).
    Open,
    /// Parallel to the stump's: the trunk drops ½ m onto the slope and rests on it (it stood
    /// there in the sim test: the slope's friction holds it).
    Matching,
}

/// The fell wedges of a felled standing wood (Phase 55 T2; owner, 2026-11-09: the felled cell
/// "should turn into a wood ramp and a wood ramp upside down on the piece above"), in the stored
/// ramps of the block `wedge`, face-local (+y up): the stump's ramp in the cut cell, rising away
/// from the notch (`notch`: the level direction, x and z, from the trunk's axis to its notched
/// side; a ramp *faces* the way it falls, so the stump's faces the notch), and the trunk's new
/// bottom, the upside-down ramp in the cell above, laid as `trunk` says. The cut cell's other half
/// is chips. Not flooded. None if `wedge` has no such ramps.
pub fn fell_wedges(wedge: &str, notch: [f64; 2], trunk: WedgeTrunk) -> Option<(StateId, StateId)> {
    let b = dwell_blocks::find_block(wedge)?;
    // A shape's corners, NW NE SE SW, as (x, z) signs about the cell's middle.
    const CORNERS: [[f64; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let hinge = |k: usize| CORNERS[k][0] * notch[0] + CORNERS[k][1] * notch[1] < 0.0;
    // The upright ramp full on the side `full` says: its facing is the way it falls.
    let facing = |full: &dyn Fn(usize) -> bool| {
        (b.first_state..b.first_state + b.state_count)
            .find(|&s| {
                let c = dwell_blocks::shape::shape_of(s).corners;
                state_property(s, "shape") == Some("ramp")
                    && state_property(s, "half") == Some("bottom")
                    && (0..4).all(|k| (c[k] == 2) == full(k))
            })
            .and_then(|s| state_property(s, "facing"))
    };
    let to_notch = facing(&hinge)?;
    let to_hinge = facing(&|k| !hinge(k))?;
    let state = |half: &str, facing: &str| {
        let s = with_property(b.first_state, "shape", "ramp")?;
        let s = with_property(s, "half", half)?;
        let s = with_property(s, "facing", facing)?;
        Some(with_property(s, "flooded", "false").unwrap_or(s))
    };
    // A hanging ramp (`half: top`) is the upright one turned over: facing the notch it reaches
    // down at the hinge (open), facing the hinge at the notch (matching).
    let top = match trunk {
        WedgeTrunk::Open => to_notch,
        WedgeTrunk::Matching => to_hinge,
    };
    Some((state("bottom", to_notch)?, state("top", top)?))
}

pub fn cell_centre(c: [i32; 3]) -> DVec3 {
    DVec3::new(
        f64::from(c[0]) + 0.5,
        (f64::from(c[1]) + 0.5) * CELL_H,
        f64::from(c[2]) + 0.5,
    )
}

/// A cell offset from a piece's reference cell, in the body's frame (m).
/// How much of a cell of a body (its centre `centre`, turned by `rotation`; 1 × ½ × 1 m) is in a
/// liquid, and that liquid's density (kg/m³, its block's; docs/BUILT_BODIES.md §6): none or all by
/// its centre and corners, else the share of five columns (its centre and corners) in liquid
/// cells, measured exactly so the buoyancy changes smoothly with depth.
pub fn cell_in_liquid(world: &mut VoxelWorld, centre: DVec3, rotation: DQuat) -> (f64, f64) {
    let half = DVec3::new(0.5, 0.5 * CELL_H, 0.5);
    let mut read = |p: DVec3| {
        let [x, y, z] = dwell_world::cell_of_pos(p.to_array());
        let s = info(world.get_voxel(x, y, z));
        s.liquid.then_some(f64::from(s.density_kg_m3))
    };
    // A quick look: its centre and corners (a little inside, so a point on a cell's face reads the
    // cell it belongs to). All dry: none; all under: all of it.
    let corner = |k: usize, h: f64| {
        DVec3::new(
            if k & 1 == 0 { -half.x } else { half.x } * 0.98,
            h,
            if k & 2 == 0 { -half.z } else { half.z } * 0.98,
        )
    };
    let mut quick = vec![read(centre)];
    for k in 0..4 {
        for h in [-half.y * 0.98, half.y * 0.98] {
            quick.push(read(centre + rotation * corner(k, h)));
        }
    }
    let wet: Vec<f64> = quick.iter().flatten().copied().collect();
    if wet.is_empty() {
        return (0.0, 0.0);
    }
    let density = wet.iter().sum::<f64>() / wet.len() as f64;
    if wet.len() == quick.len() {
        return (1.0, density);
    }
    // At the surface: five columns (its centre and corners), each measured exactly: the length of
    // it in liquid cells, row by row (a sampled share stepped the buoyancy, so a rider's weight
    // sank a raft a whole step).
    let mut under = 0.0;
    for k in 0..5 {
        let at = if k == 4 { DVec3::ZERO } else { corner(k, 0.0) };
        let (a, b) = (
            centre + rotation * (at - DVec3::Y * half.y),
            centre + rotation * (at + DVec3::Y * half.y),
        );
        let (lo, hi) = if a.y <= b.y { (a, b) } else { (b, a) };
        let span = hi.y - lo.y;
        if span < 1e-3 {
            under += f64::from(u8::from(read((lo + hi) * 0.5).is_some())); // lying flat
            continue;
        }
        let mut wet = 0.0;
        let (first, last) = (row_of_m(lo.y), row_of_m(hi.y));
        for row in first..=last {
            let (y0, y1) = (m_of_row(row).max(lo.y), m_of_row(row + 1).min(hi.y));
            if y1 <= y0 {
                continue;
            }
            let mid = lo + (hi - lo) * (((y0 + y1) * 0.5 - lo.y) / span);
            if read(mid).is_some() {
                wet += y1 - y0;
            }
        }
        under += wet / span;
    }
    (under / 5.0, density)
}

/// A body's mean density (kg/m³) by its cells' blocks: lighter than a liquid, it floats.
/// A body's air cells (docs/CANNONS.md §12 H1; owner, 2026-11-18: hull air, "Open-topped hulls
/// count"): the empty cells of its grid's bounding box lying below their **spill height** — the
/// lowest level water from outside must rise to before it reaches them (a priority flood from the
/// box's empty boundary cells, each the level of its own row, or one above the top row for the top
/// face; through empty cells in all six directions, a cell's spill the higher of its own row and the
/// lowest spill beside it). Rows count along the grid's up (`up_step`: +1 when it is +y, −1 on face
/// B). An open-topped hull's inside is air up to its rim; a cell above the rim, or at or above a
/// hole in its side, is not. None for a box over `AIR_MAX_CELLS`.
pub fn air_cells(cells: &[([i32; 3], StateId)], up_step: i32) -> Vec<[i32; 3]> {
    use std::cmp::Reverse;
    if cells.is_empty() {
        return Vec::new();
    }
    let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
    for &(c, _) in cells {
        for k in 0..3 {
            lo[k] = lo[k].min(c[k]);
            hi[k] = hi[k].max(c[k]);
        }
    }
    let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
    let n = size[0] as usize * size[1] as usize * size[2] as usize;
    if n > AIR_MAX_CELLS {
        return Vec::new();
    }
    let index = |c: [i32; 3]| {
        ((c[1] - lo[1]) as usize * size[2] as usize + (c[2] - lo[2]) as usize) * size[0] as usize
            + (c[0] - lo[0]) as usize
    };
    let mut filled = vec![false; n];
    let mut solid = vec![false; n];
    for &(c, m) in cells {
        filled[index(c)] = true;
        solid[index(c)] = info(m).solid;
    }
    // A row's height along the up; the box's top row (the highest such).
    let height = |y: i32| y * up_step;
    let top = if up_step > 0 { hi[1] } else { lo[1] };
    let mut spill = vec![i32::MAX; n];
    let mut heap = std::collections::BinaryHeap::new();
    for y in lo[1]..=hi[1] {
        for z in lo[2]..=hi[2] {
            for x in lo[0]..=hi[0] {
                let c = [x, y, z];
                let i = index(c);
                if solid[i] {
                    continue;
                }
                let side = x == lo[0] || x == hi[0] || z == lo[2] || z == hi[2];
                let bottom = y == if up_step > 0 { lo[1] } else { hi[1] };
                let level = if side || bottom {
                    height(y)
                } else if y == top {
                    height(y) + 1
                } else {
                    continue;
                };
                if level < spill[i] {
                    spill[i] = level;
                    heap.push(Reverse((level, x, y, z)));
                }
            }
        }
    }
    while let Some(Reverse((level, x, y, z))) = heap.pop() {
        if level > spill[index([x, y, z])] {
            continue;
        }
        for d in dwell_world::edit::FACE_DIRS {
            let q = [x + d[0], y + d[1], z + d[2]];
            if (0..3).any(|k| q[k] < lo[k] || q[k] > hi[k]) {
                continue;
            }
            let i = index(q);
            if solid[i] {
                continue;
            }
            let l = level.max(height(q[1]));
            if l < spill[i] {
                spill[i] = l;
                heap.push(Reverse((l, q[0], q[1], q[2])));
            }
        }
    }
    let mut air = Vec::new();
    for y in lo[1]..=hi[1] {
        for z in lo[2]..=hi[2] {
            for x in lo[0]..=hi[0] {
                let i = index([x, y, z]);
                if !filled[i] && height(y) < spill[i] {
                    air.push([x, y, z]);
                }
            }
        }
    }
    air
}

/// A body's hull (docs/CANNONS.md §12): its air cells, the fingerprint and count of the cells they
/// were found for, and the water in it (m³). Cells only taken away (a ball's hole) keep the air: the
/// hole is an opening the water comes in by; cells added (built, patched) find it again.
#[derive(Clone, Debug, Default)]
struct Hull {
    key: u64,
    count: usize,
    air: Vec<[i32; 3]>,
    water_m3: f64,
}

/// The largest bounding box (cells) whose air cells are looked for (a ship; a felled forest's
/// pieces are far smaller).
const AIR_MAX_CELLS: usize = 200_000;

/// A cheap fingerprint of a body's cells, for the air cells' cache.
fn cells_key(cells: &[([i32; 3], StateId)]) -> u64 {
    cells.iter().fold(cells.len() as u64, |h, &(o, m)| {
        h.wrapping_mul(1_000_003)
            ^ (o[0] as u64).wrapping_mul(73_856_093)
            ^ (o[1] as u64).wrapping_mul(19_349_663)
            ^ (o[2] as u64).wrapping_mul(83_492_791)
            ^ u64::from(m)
    })
}

fn body_density(cells: &[([i32; 3], StateId)]) -> f64 {
    if cells.is_empty() {
        return 0.0;
    }
    cells
        .iter()
        .map(|&(_, m)| f64::from(info(m).density_kg_m3))
        .sum::<f64>()
        / cells.len() as f64
}

/// A cell's centre in its piece's frame (m) from its offset in the piece's grid.
pub fn cell_offset_m(o: [i32; 3]) -> DVec3 {
    offset_m(o)
}

fn offset_m(o: [i32; 3]) -> DVec3 {
    DVec3::new(f64::from(o[0]), f64::from(o[1]) * CELL_H, f64::from(o[2]))
}

impl Felling {
    /// Whether body `id`'s hull (its air cells, docs/CANNONS.md §12 H1) holds cell `cell` of its
    /// own grid: a point there is inside the hull.
    pub fn in_hull(&self, id: u32, cell: [i32; 3]) -> bool {
        self.air.get(&id).is_some_and(|h| h.air.contains(&cell))
    }

    /// The water in body `id`'s hull (m³) and the most it holds (H2).
    pub fn hull_water(&self, id: u32) -> (f64, f64) {
        self.air
            .get(&id)
            .map_or((0.0, 0.0), |h| (h.water_m3, h.air.len() as f64 * CELL_H))
    }

    /// Bails `m3` of water out of body `id`'s hull (hold E, `HOLD`); the water left.
    pub fn bail(&mut self, id: u32, m3: f64) -> f64 {
        self.air.get_mut(&id).map_or(0.0, |h| {
            h.water_m3 = (h.water_m3 - m3).max(0.0);
            h.water_m3
        })
    }

    /// Detaches what the cells `changed` left without support: each piece's cells are cleared
    /// (`clear`: the cell and the state it leaves, water where the block was flooded) and it
    /// becomes a body. Returns the new pieces' indices in `pieces`.
    /// `away_from`: who cut it (a point, e.g. the player's eye), which a carrying piece tips away
    /// from (`topple_spin`), with the share of that spin (1: all of it; a wood's `fellTip`); none
    /// for what a settle left unanchored.
    pub fn detach(
        &mut self,
        world: &mut VoxelWorld,
        physics: &mut Physics,
        changed: &[[i32; 3]],
        settles: u8,
        away_from: Option<(DVec3, f64)>,
        clear: &mut dyn FnMut(&mut VoxelWorld, [i32; 3], StateId),
    ) -> Vec<usize> {
        let mut out = Vec::new();
        for piece in detached_pieces(world, changed, self.rules.support) {
            if piece.cells.len() > self.rules.max_piece_cells || settles >= self.rules.max_settles {
                continue;
            }
            out.push(self.spawn_piece(world, physics, &piece, settles, away_from, clear));
        }
        out
    }

    /// Detaches placed blocks cut off from the ground (`dwell_world::anchoring`, owner 2026-11-25:
    /// "Always one body"): each group's cells are cleared (`clear`) and it becomes one body, all its
    /// cells carriers (they collide with everything), however large. Returns the new pieces'
    /// indices in `pieces`.
    pub fn detach_groups(
        &mut self,
        world: &mut VoxelWorld,
        physics: &mut Physics,
        groups: Vec<Vec<[i32; 3]>>,
        settles: u8,
        clear: &mut dyn FnMut(&mut VoxelWorld, [i32; 3], StateId),
    ) -> Vec<usize> {
        if settles >= self.rules.max_settles {
            return Vec::new();
        }
        groups
            .into_iter()
            .map(|cells| {
                let carriers = cells.len();
                let piece = dwell_world::support::Piece { cells, carriers };
                self.spawn_piece(world, physics, &piece, settles, None, clear)
            })
            .collect()
    }

    /// One detached piece as a body: its cells cleared (`clear`), its boxes and mass, tipped away
    /// from `away_from` when it carries; its index in `pieces`.
    fn spawn_piece(
        &mut self,
        world: &mut VoxelWorld,
        physics: &mut Physics,
        piece: &dwell_world::support::Piece,
        settles: u8,
        away_from: Option<(DVec3, f64)>,
        clear: &mut dyn FnMut(&mut VoxelWorld, [i32; 3], StateId),
    ) -> usize {
        let reference = piece.cells[0];
        let origin = cell_centre(reference);
        let mut cells = Vec::with_capacity(piece.cells.len());
        let mut boxes = Vec::with_capacity(piece.cells.len());
        // Every cell read before any is cleared: clearing one cell of a multi-cell block (a cannon)
        // clears its other cells too (`parts`), which go in the same piece.
        let states: Vec<StateId> = piece
            .cells
            .iter()
            .map(|c| world.get_voxel(c[0], c[1], c[2]))
            .collect();
        for (k, &c) in piece.cells.iter().enumerate() {
            let m = states[k];
            let o = [
                c[0] - reference[0],
                c[1] - reference[1],
                c[2] - reference[2],
            ];
            let s = info(m);
            // Carriers (logs, sand) hit everything; leaves riding them nothing; leaves
            // falling on their own the world but not players, so they land. Sand passes
            // players (it may hurt them, `hits`, but never rests on one: owner, 2026-10-28,
            // "slide off").
            boxes.push(piece_box(o, m, k < piece.carriers, piece.carriers == 0));
            cells.push((o, m));
            clear(world, c, if s.flooded { M.water } else { M.air });
        }
        let mass: f64 = boxes.iter().map(|b| b.mass).sum();
        let body = physics.add_piece(origin, &boxes, false);
        let reach = boxes.iter().map(|b| b.center.length()).fold(0.0, f64::max) + 0.9;
        // Tipped away from who cut it: spun about the level axis across the line to them, about
        // its foot (the bottom of its cells, face-local, under its centre of mass), so the foot
        // starts still: a body's spin turns it about its centre of mass, which flung a tall
        // trunk's foot back (60 m: 18 m/s; owner, 2026-10-30, "flip out").
        // Every trunk at the same spin, short or tall (owner, 2026-11-16).
        if let Some((from, share)) = away_from.filter(|_| piece.carriers > 0) {
            let up = DVec3::Y * f64::from(FaceFrame::at_row(reference[1]).sign());
            let mut d = origin - from;
            d -= up * d.dot(up);
            if d.length() > 1e-6 {
                let com = boxes.iter().map(|b| b.center * b.mass).sum::<DVec3>() / mass;
                let low = boxes
                    .iter()
                    .map(|b| b.center.dot(up) - b.half.y)
                    .fold(f64::INFINITY, f64::min);
                let foot = com - up * (com.dot(up) - low);
                let spin = self.rules.topple_spin * share;
                let w = up.cross(d.normalize()) * spin;
                physics.set_angular_velocity(body, w);
                physics.set_velocity(body, w.cross(com - foot));
            }
        }
        self.next_id += 1;
        self.pieces.push(Falling {
            id: self.next_id,
            body,
            cells,
            carriers: piece.carriers,
            kind: 0,
            settles,
            still: 0,
            rest: None,
            age: 0,
            hurt: Vec::new(),
            held: false,
            pushed: 0,
            anchored: false,
            afloat: false,
            dry: u32::MAX,
            reach,
        });
        self.pieces.len() - 1
    }

    /// Breaks the cell `cell` (in its own grid) of the piece `id` (docs/BUILT_BODIES.md §4): its
    /// collider goes and its mass follows; a body left in more than one connected group splits (its
    /// kind's `split`), each group but the largest a new body of the same kind at its cells' world
    /// pose, moving as that part of the old one was; a body with no cells left is removed. None if
    /// Removes the piece `id` whole (a blast destroying it, docs/EXPLOSIVES.md §3.11): its body
    /// leaves the physics world. False if there is no such piece or its kind can't be broken.
    pub fn destroy_piece(&mut self, physics: &mut Physics, id: u32) -> bool {
        let Some(i) = self.pieces.iter().position(|p| p.id == id) else {
            return false;
        };
        if !body_kind(self.pieces[i].kind).breaks {
            return false;
        }
        let p = self.pieces.remove(i);
        physics.remove_body(p.body);
        true
    }

    /// there is no such body or cell, or its kind can't be broken.
    pub fn break_cell(
        &mut self,
        physics: &mut Physics,
        id: u32,
        cell: [i32; 3],
    ) -> Option<BreakOutcome> {
        let i = self.pieces.iter().position(|p| p.id == id)?;
        let kind = *body_kind(self.pieces[i].kind);
        if !kind.breaks {
            return None;
        }
        let k = self.pieces[i].cells.iter().position(|&(o, _)| o == cell)?;
        self.pieces[i].cells.remove(k);
        let mut out = BreakOutcome {
            removed: vec![cell],
            ..BreakOutcome::default()
        };
        if self.pieces[i].cells.is_empty() {
            let p = self.pieces.remove(i);
            physics.remove_body(p.body);
            out.gone = true;
            return Some(out);
        }
        let body = self.pieces[i].body;
        let (position, rotation) = (physics.position(body), physics.rotation(body));
        let spin = physics.angular_velocity(body);
        let mut groups = if kind.split {
            connected_groups(&self.pieces[i].cells)
        } else {
            vec![self.pieces[i].cells.clone()]
        };
        let keep = groups.remove(0);
        for group in groups {
            out.removed.extend(group.iter().map(|&(o, _)| o));
            // Its own frame: its first cell the reference, the old body's turn.
            let reference = group[0].0;
            let origin = position + rotation * offset_m(reference);
            let rel = group
                .iter()
                .map(|&(o, m)| {
                    (
                        [
                            o[0] - reference[0],
                            o[1] - reference[1],
                            o[2] - reference[2],
                        ],
                        m,
                    )
                })
                .collect();
            let (cells, carriers) = carriers_first(rel);
            let boxes = piece_boxes(&cells, carriers, self.pieces[i].kind);
            let reach = boxes.iter().map(|b| b.center.length()).fold(0.0, f64::max) + 0.9;
            let new = physics.add_piece(origin, &boxes, false);
            physics.set_rotation(new, rotation);
            physics.set_velocity(new, physics.point_velocity(body, origin));
            physics.set_angular_velocity(new, spin);
            let old = &self.pieces[i];
            let piece = Falling {
                id: self.next_id + 1,
                body: new,
                cells,
                carriers,
                kind: old.kind,
                settles: old.settles,
                still: 0,
                rest: None,
                age: old.age,
                hurt: old.hurt.clone(),
                held: false,
                pushed: 0,
                anchored: false,
                afloat: false,
                dry: u32::MAX,
                reach,
            };
            self.next_id += 1;
            self.pieces.push(piece);
            out.spawned.push(self.pieces.len() - 1);
        }
        let (cells, carriers) = carriers_first(keep);
        let boxes = piece_boxes(&cells, carriers, self.pieces[i].kind);
        physics.set_piece_cells(body, &boxes);
        let p = &mut self.pieces[i];
        p.reach = boxes.iter().map(|b| b.center.length()).fold(0.0, f64::max) + 0.9;
        p.cells = cells;
        p.carriers = carriers;
        p.still = 0;
        p.rest = None;
        Some(out)
    }

    /// Places `material` in the cell against face `face` (0 +X, 1 −X, 2 +Y, 3 −Y, 4 +Z, 5 −Z, in its
    /// frame) of the cell `cell` of the body `id` (docs/BUILT_BODIES.md §4): it joins the body. The
    /// new cell, or None if there is no such body or cell, its kind can't be built on, or the cell
    /// is taken (`taken`: given its world centre, e.g. a player there).
    /// A natural body (felled logs, knocked-loose cells) afloat becomes a built one when a block is
    /// placed on it (owner, 2026-11-18: natural bodies take placed blocks "Only floating ones";
    /// BUGS.md #208): its kind the first that takes places, its colliders made again for it. On land
    /// it stays break-only (to revisit with land vehicles). Whether body `id` now takes places.
    pub fn make_buildable(&mut self, physics: &mut Physics, id: u32) -> bool {
        let Some(i) = self.pieces.iter().position(|p| p.id == id) else {
            return false;
        };
        if body_kind(self.pieces[i].kind).place {
            return true;
        }
        if !self.pieces[i].afloat {
            return false;
        }
        let Some(k) = BODY_KINDS.iter().position(|k| k.place) else {
            return false;
        };
        let p = &mut self.pieces[i];
        p.kind = k as u8;
        let (cells, carriers) = carriers_first(std::mem::take(&mut p.cells));
        let boxes = piece_boxes(&cells, carriers, p.kind);
        physics.set_piece_cells(p.body, &boxes);
        p.cells = cells;
        p.carriers = carriers;
        p.still = 0;
        p.rest = None;
        true
    }

    /// Puts `cells` (its grid, each with its state) into body `id` together, all or none (a
    /// multi-cell block: a cannon, a door, docs/CANNONS.md): none may be filled already or `taken`
    /// at its place, and its kind must take places. Whether they went in.
    pub fn place_cells(
        &mut self,
        physics: &mut Physics,
        id: u32,
        cells: &[([i32; 3], StateId)],
        taken: &dyn Fn(DVec3) -> bool,
    ) -> bool {
        let Some(i) = self.pieces.iter().position(|p| p.id == id) else {
            return false;
        };
        let p = &self.pieces[i];
        if !body_kind(p.kind).place {
            return false;
        }
        let (at, turn) = (physics.position(p.body), physics.rotation(p.body));
        let free = cells.iter().all(|&(c, _)| {
            !p.cells.iter().any(|&(o, _)| o == c) && !taken(at + turn * offset_m(c))
        });
        if !free {
            return false;
        }
        let mut all = p.cells.clone();
        all.extend_from_slice(cells);
        let kind = p.kind;
        let (all, carriers) = carriers_first(all);
        let boxes = piece_boxes(&all, carriers, kind);
        physics.set_piece_cells(self.pieces[i].body, &boxes);
        let p = &mut self.pieces[i];
        p.reach = boxes.iter().map(|b| b.center.length()).fold(0.0, f64::max) + 0.9;
        p.cells = all;
        p.carriers = carriers;
        p.still = 0;
        p.rest = None;
        true
    }

    pub fn place_cell(
        &mut self,
        physics: &mut Physics,
        id: u32,
        cell: [i32; 3],
        face: u8,
        material: StateId,
        taken: &dyn Fn(DVec3) -> bool,
    ) -> Option<[i32; 3]> {
        let i = self.pieces.iter().position(|p| p.id == id)?;
        let p = &self.pieces[i];
        if !body_kind(p.kind).place || !p.cells.iter().any(|&(o, _)| o == cell) {
            return None;
        }
        let d = dwell_world::edit::FACE_DIRS.get(usize::from(face))?;
        let new = [cell[0] + d[0], cell[1] + d[1], cell[2] + d[2]];
        if p.cells.iter().any(|&(o, _)| o == new) {
            return None;
        }
        let at = physics.position(p.body) + physics.rotation(p.body) * offset_m(new);
        if taken(at) {
            return None;
        }
        self.join(physics, i, new, material);
        Some(new)
    }

    /// Adds the cell `new` (its grid) holding `material` to piece `i`: its colliders, mass and reach
    /// follow.
    fn join(&mut self, physics: &mut Physics, i: usize, new: [i32; 3], material: StateId) {
        let p = &self.pieces[i];
        let mut cells = p.cells.clone();
        cells.push((new, material));
        let (cells, carriers) = carriers_first(cells);
        let boxes = piece_boxes(&cells, carriers, p.kind);
        physics.set_piece_cells(p.body, &boxes);
        let p = &mut self.pieces[i];
        p.reach = boxes.iter().map(|b| b.center.length()).fold(0.0, f64::max) + 0.9;
        p.cells = cells;
        p.carriers = carriers;
        p.still = 0;
        p.rest = None;
    }

    /// The world cell each cell of piece `i` is in now.
    fn world_cells(&self, physics: &Physics, i: usize) -> Vec<([i32; 3], [i32; 3])> {
        let p = &self.pieces[i];
        let (position, rotation) = (physics.position(p.body), physics.rotation(p.body));
        p.cells
            .iter()
            .map(|&(o, _)| {
                let at = position + rotation * offset_m(o);
                (o, dwell_world::cell_of_pos(at.to_array()))
            })
            .collect()
    }

    /// Whether any cell of piece `i` rests on a block its kind is built on (face-locally under it).
    fn rests_on_platform(&self, world: &mut VoxelWorld, physics: &Physics, i: usize) -> bool {
        let kind = self.pieces[i].kind;
        self.world_cells(physics, i).into_iter().any(|(_, c)| {
            let below = c[1] - FaceFrame::at_row(c[1]).sign();
            kind_built_on(world.get_voxel(c[0], below, c[2])) == Some(kind)
        })
    }

    /// Where a block of `material` placed into the world's cell `cell` goes instead of the grid
    /// (docs/BUILT_BODIES.md §3): into a held body it touches (or nowhere, a held body's cell being
    /// there), else a new body when it is on a build platform's top; None: the grid. A build
    /// platform itself always goes in the grid (it is ground, never part of a body).
    pub fn divert(
        &self,
        world: &mut VoxelWorld,
        physics: &Physics,
        cell: [i32; 3],
        material: StateId,
    ) -> Option<Divert> {
        if kind_built_on(material).is_some() {
            return None;
        }
        for (i, p) in self.pieces.iter().enumerate() {
            if !p.anchored || !body_kind(p.kind).place {
                continue;
            }
            let cells = self.world_cells(physics, i);
            if cells.iter().any(|&(_, c)| c == cell) {
                return Some(Divert::Taken);
            }
            for &(o, c) in &cells {
                for d in &dwell_world::edit::FACE_DIRS {
                    if [c[0] + d[0], c[1] + d[1], c[2] + d[2]] == cell {
                        // Its grid is the world's turned by none (a held body is never turned).
                        return Some(Divert::Join {
                            id: p.id,
                            cell: [o[0] + d[0], o[1] + d[1], o[2] + d[2]],
                        });
                    }
                }
            }
        }
        let below = cell[1] - FaceFrame::at_row(cell[1]).sign();
        if let Some(kind) = kind_built_on(world.get_voxel(cell[0], below, cell[2])) {
            return Some(Divert::New { kind });
        }
        // On open water: liquid under it and no block of the land beside it (a pier off the shore
        // stays land).
        let under = world.get_voxel(cell[0], below, cell[2]);
        // stays land): a solid block beside it or beside the water under it.
        let land = [cell[1], below].iter().any(|&row| {
            dwell_world::edit::FACE_DIRS
                .iter()
                .filter(|d| d[1] == 0)
                .any(|d| info(world.get_voxel(cell[0] + d[0], row, cell[2] + d[2])).solid)
        });
        if !info(under).liquid || land {
            return None;
        }
        // Beside a raft afloat: into it, at its grid's cell nearest this one (it may be turned).
        let centre = cell_centre(cell);
        for p in &self.pieces {
            if p.anchored || !body_kind(p.kind).place {
                continue;
            }
            let (at, turn) = (physics.position(p.body), physics.rotation(p.body));
            let local = DVec3::from(
                dwell_world::GridFrame::at_pose(at.to_array(), turn.to_array())
                    .to_grid(centre.to_array()),
            );
            // The free cell beside its cells nearest this one: it rides low in the water, so not a
            // rounding of the offset.
            let near = p
                .cells
                .iter()
                .flat_map(|&(c, _)| {
                    dwell_world::edit::FACE_DIRS
                        .iter()
                        .map(move |d| [c[0] + d[0], c[1] + d[1], c[2] + d[2]])
                })
                .filter(|o| !p.cells.iter().any(|&(c, _)| c == *o))
                .map(|o| (o, (offset_m(o) - local).length()))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((o, gap)) = near
                && gap < 0.6
            {
                return Some(Divert::Join { id: p.id, cell: o });
            }
        }
        let kind = BODY_KINDS.iter().position(|k| k.place)? as u8;
        Some(Divert::Float { kind })
    }

    /// Applies a [`Divert`] of `material` at the world's cell `cell`: the body it joined or started
    /// (its id) and, for a join, the new cell in its grid; None for `Taken`. A new one starts held.
    pub fn place_diverted(
        &mut self,
        physics: &mut Physics,
        divert: Divert,
        cell: [i32; 3],
        material: StateId,
    ) -> Option<(u32, Option<[i32; 3]>)> {
        match divert {
            Divert::Taken => None,
            Divert::Join { id, cell: new } => {
                let i = self.pieces.iter().position(|p| p.id == id)?;
                self.join(physics, i, new, material);
                Some((id, Some(new)))
            }
            Divert::New { kind } => {
                let i = self.spawn_body(
                    physics,
                    None,
                    kind,
                    0,
                    vec![([0, 0, 0], material)],
                    cell_centre(cell),
                    DQuat::IDENTITY,
                    DVec3::ZERO,
                    DVec3::ZERO,
                );
                self.pieces[i].anchored = true;
                physics.set_held(self.pieces[i].body, true);
                Some((self.pieces[i].id, None))
            }
            Divert::Float { kind } => {
                let i = self.spawn_body(
                    physics,
                    None,
                    kind,
                    0,
                    vec![([0, 0, 0], material)],
                    cell_centre(cell),
                    DQuat::IDENTITY,
                    DVec3::ZERO,
                    DVec3::ZERO,
                );
                Some((self.pieces[i].id, None))
            }
        }
    }

    /// Lets go of the held bodies no cell of which rests on a build platform any more (one broken
    /// under it): they move from now on (docs/BUILT_BODIES.md §3).
    pub fn release_unheld(&mut self, world: &mut VoxelWorld, physics: &mut Physics) {
        for i in 0..self.pieces.len() {
            if self.pieces[i].anchored && !self.rests_on_platform(world, physics, i) {
                self.pieces[i].anchored = false;
                physics.set_held(self.pieces[i].body, false);
            }
        }
    }

    /// Starts a body of `kind` with `cells` (offsets in its grid, its reference cell's centre at
    /// `position`), at its pose and velocities (a placed build platform, docs/BUILT_BODIES.md §3; a
    /// body loaded with the world, §7). Its index in `pieces`.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_body(
        &mut self,
        physics: &mut Physics,
        id: Option<u32>,
        kind: u8,
        settles: u8,
        cells: Vec<([i32; 3], StateId)>,
        position: DVec3,
        rotation: DQuat,
        velocity: DVec3,
        angular: DVec3,
    ) -> usize {
        let (cells, carriers) = carriers_first(cells);
        let boxes = piece_boxes(&cells, carriers, kind);
        let reach = boxes.iter().map(|b| b.center.length()).fold(0.0, f64::max) + 0.9;
        let body = physics.add_piece(position, &boxes, false);
        physics.set_rotation(body, rotation);
        physics.set_velocity(body, velocity);
        physics.set_angular_velocity(body, angular);
        let id = id.unwrap_or(self.next_id + 1);
        self.next_id = self.next_id.max(id);
        self.pieces.push(Falling {
            id,
            body,
            cells,
            carriers,
            kind,
            settles,
            still: 0,
            rest: None,
            age: 0,
            hurt: Vec::new(),
            held: false,
            pushed: 0,
            reach,
            anchored: false,
            afloat: false,
            dry: u32::MAX,
        });
        self.pieces.len() - 1
    }

    /// The bodies to save with the world (their kind's `saved`; docs/BUILT_BODIES.md §7).
    pub fn saved(&self, physics: &Physics) -> Vec<dwell_storage::SavedBody> {
        self.pieces
            .iter()
            .filter(|p| body_kind(p.kind).saved)
            .map(|p| {
                let q = physics.rotation(p.body);
                dwell_storage::SavedBody {
                    id: p.id,
                    kind: p.kind,
                    settles: p.settles,
                    position: physics.position(p.body).to_array(),
                    rotation: [q.x, q.y, q.z, q.w],
                    velocity: physics.velocity(p.body).to_array(),
                    angular: physics.angular_velocity(p.body).to_array(),
                    cells: p
                        .cells
                        .iter()
                        .map(|&(o, m)| (o.map(|v| v as i16), m))
                        .collect(),
                }
            })
            .collect()
    }

    /// Brings back the bodies saved with the world, as they were.
    /// A body unturned and resting on its build platform is held again.
    pub fn restore(
        &mut self,
        world: &mut VoxelWorld,
        physics: &mut Physics,
        bodies: Vec<dwell_storage::SavedBody>,
    ) {
        for b in bodies.into_iter().filter(|b| !b.cells.is_empty()) {
            let r = b.rotation;
            let i = self.spawn_body(
                physics,
                Some(b.id),
                b.kind,
                b.settles,
                b.cells
                    .iter()
                    .map(|&(o, m)| (o.map(i32::from), m))
                    .collect(),
                DVec3::from_array(b.position),
                DQuat::from_xyzw(r[0], r[1], r[2], r[3]).normalize(),
                DVec3::from_array(b.velocity),
                DVec3::from_array(b.angular),
            );
            let turned = physics
                .rotation(self.pieces[i].body)
                .angle_between(DQuat::IDENTITY)
                > 1e-3;
            if !turned && self.rests_on_platform(world, physics, i) {
                self.pieces[i].anchored = true;
                physics.set_held(self.pieces[i].body, true);
            }
        }
    }

    /// Floats the bodies for a tick (docs/BUILT_BODIES.md §6): each cell in a liquid is pushed up
    /// (face-locally: away from the midplane) by the liquid it displaces — its fraction under, its
    /// volume, the liquid's density and gravity — at its centre, so a raft rights itself and a heavy
    /// end sinks first; a body in water slows by `WATER`'s drags times how much of it is under.
    pub fn float(&mut self, world: &mut VoxelWorld, physics: &mut Physics) {
        let dt = 1.0 / f64::from(dwell_protocol::SIM_HZ);
        let g = physics.gravity();
        // A cell is 1 × ½ × 1 m.
        let volume = CELL_H;
        // The bodies only take impulses here: the world stands still, so the falls' reads hold.
        let mut falls = dwell_world::falls::FallMemo::default();
        // Forget the air of bodies gone.
        if self.air.len() > self.pieces.len() {
            let ids: std::collections::HashSet<u32> = self.pieces.iter().map(|p| p.id).collect();
            self.air.retain(|id, _| ids.contains(id));
        }
        for p in &mut self.pieces {
            let (position, rotation) = (physics.position(p.body), physics.rotation(p.body));
            let mut under = 0.0;
            let mut liquid = 0.0f64;
            // Its hull's air (docs/CANNONS.md §12 H1) buoys it as its cells do, but for the cells
            // its water fills, lowest first (H2).
            let key = cells_key(&p.cells);
            let f = FaceFrame::at_height(position.y);
            let up_step = f.cell([0, 1, 0])[1] - f.cell([0, 0, 0])[1];
            let hull = self.air.entry(p.id).or_default();
            if hull.key != key {
                let taken_only = p.cells.len() < hull.count && hull.count > 0;
                if taken_only {
                    // A hole: the air stays (the cells taken become openings).
                    hull.air.retain(|c| !p.cells.iter().any(|(o, _)| o == c));
                } else {
                    hull.air = air_cells(&p.cells, up_step);
                }
                hull.key = key;
                hull.count = p.cells.len();
                hull.water_m3 = hull.water_m3.min(hull.air.len() as f64 * volume);
            }
            // The water in by its openings: the outside cells beside its air, under the liquid.
            let mut openings = 0.0f64;
            for &a in &hull.air {
                for d in dwell_world::edit::FACE_DIRS {
                    let q = [a[0] + d[0], a[1] + d[1], a[2] + d[2]];
                    if hull.air.contains(&q) || p.cells.iter().any(|(o, _)| *o == q) {
                        continue;
                    }
                    let at = position + rotation * offset_m(q);
                    if cell_in_liquid(world, at, rotation).0 > 0.0 {
                        // Its area (m²): a side is 1 × ½ m, a floor or top 1 × 1 m.
                        openings += if d[1] == 0 { CELL_H } else { 1.0 };
                    }
                }
            }
            let room = hull.air.len() as f64 * volume;
            hull.water_m3 = (hull.water_m3 + openings * WATER.flood_m3s_per_m2 * dt).min(room);
            // The cells its water fills: the lowest, by their height along the face's up.
            let wet = (hull.water_m3 / volume).floor() as usize;
            let mut dry: Vec<([i32; 3], f64)> = hull
                .air
                .iter()
                .map(|&a| (a, f.y((position + rotation * offset_m(a)).y)))
                .collect();
            dry.sort_by(|a, b| a.1.total_cmp(&b.1));
            let dry: Vec<[i32; 3]> = dry.into_iter().skip(wet).map(|(a, _)| a).collect();
            let air = dry.len();
            // A cell displaces its volume, a ball its sphere's (BUGS.md #213: a cannonball's ½ m³
            // cell outweighed its steel, and it floated); air its cell's.
            let cells = p.cells.iter().map(|&(o, m)| {
                (
                    o,
                    dwell_physics::ball_of(m).map_or(volume, |b| {
                        4.0 / 3.0 * std::f64::consts::PI * b.radius_m.powi(3)
                    }),
                )
            });
            for (o, displaced) in cells.chain(dry.iter().map(|&o| (o, volume))) {
                let centre = position + rotation * offset_m(o);
                let (fraction, density) = cell_in_liquid(world, centre, rotation);
                if fraction <= 0.0 {
                    continue;
                }
                liquid = liquid.max(density);
                let up = DVec3::Y * FaceFrame::at_height(centre.y).sign_f64();
                physics.apply_impulse_at(
                    p.body,
                    up * (density * g * displaced * fraction * dt),
                    centre,
                );
                under += fraction;
            }
            // Afloat: in a liquid and lighter than it on the whole, its air counted in its volume
            // (a log, a crown, a hull; a sand piece sinks and settles on the bed as before).
            let cells_n = p.cells.len() as f64;
            let density = body_density(&p.cells) * cells_n / (cells_n + air as f64);
            p.afloat = under > 0.0 && density < liquid;
            // Sunk (a built body under, no longer afloat): it settles once at rest.
            if under > 0.0 && !p.afloat && !p.may_settle() {
                self.sunk.insert(p.id);
            } else {
                self.sunk.remove(&p.id);
            }
            if p.afloat {
                p.dry = 0;
            } else {
                p.dry = p.dry.saturating_add(1);
            }
            if under > 0.0 {
                let share = under / p.cells.len() as f64;
                // Sideways (the vertical axis is the same on both faces), as the clients'
                // stand-ins are slowed; the bob is the heave drag's.
                let v = water_drag_with(world, physics, p.body, &mut falls)
                    .slow(physics.velocity(p.body), dt);
                let heave = (-WATER.heave_drag * share * dt).exp();
                let v = DVec3::new(v.x, v.y * heave, v.z);
                let w = physics.angular_velocity(p.body) * (-WATER.angular_drag * share * dt).exp();
                physics.set_velocity(p.body, v);
                physics.set_angular_velocity(p.body, w);
            }
        }
    }

    /// The bodies players pushed this tick (`Players::pushes`): held from their contacts for
    /// `push_hold_ticks` more, so the push alone moves them (as the clients predict it).
    pub fn pushed(&mut self, physics: &mut Physics, bodies: &[(BodyHandle, DVec3)]) {
        for p in &mut self.pieces {
            if bodies.iter().any(|&(b, _)| b == p.body) {
                p.pushed = self.rules.push_hold_ticks;
                if !p.held {
                    physics.set_dominant(p.body, true);
                    p.held = true;
                }
            }
        }
    }

    /// The box (world metres) round each piece the terrain collision must cover over the next
    /// ticks: its cells' bounds at its pose now, grown by two ticks' travel of its farthest point
    /// (its speed and its spin times its reach) and a margin. Every piece: leaves falling on their
    /// own land on the terrain too (owner, 2026-10-28). Its own bounds, not a cube of its reach
    /// round its reference cell: for a 20 m trunk standing on its foot that cube was 44 m across
    /// and its terrain stalled the cut's tick (owner, 2026-10-30).
    pub fn terrain_boxes(&self, physics: &Physics) -> Vec<(DVec3, DVec3)> {
        // A cell's corners are within this of its centre (1 × ½ × 1 m).
        let half_diagonal = DVec3::new(0.5, 0.5 * CELL_H, 0.5).length();
        let dt = 1.0 / f64::from(dwell_protocol::SIM_HZ);
        self.pieces
            .iter()
            .map(|p| {
                let c = physics.position(p.body);
                let r = physics.rotation(p.body);
                let (mut lo, mut hi) = (c, c);
                let mut reach = 0.0f64;
                for &(o, _) in &p.cells {
                    let at = c + r * offset_m(o);
                    lo = lo.min(at);
                    hi = hi.max(at);
                    reach = reach.max(offset_m(o).length());
                }
                let travel = physics.velocity(p.body).length()
                    + physics.angular_velocity(p.body).length() * (reach + half_diagonal);
                let grow = half_diagonal + 2.0 * travel * dt + 1.0;
                (lo - DVec3::splat(grow), hi + DVec3::splat(grow))
            })
            .collect()
    }

    /// The players the falling pieces hit hard this tick, before the physics step resolves the
    /// contacts (docs/FELLING.md §4): a carrying cell within reach of a player's capsule by the
    /// next step, closing on it faster than `hit_speed`, hurts `hit_damage_per_speed` points per
    /// m/s over it; each piece hurts each player once. Returns (key, points), at most one per
    /// player (the hardest hit).
    pub fn hits(&mut self, physics: &Physics, players: &[PlayerBody]) -> Vec<(u64, i32)> {
        let r = self.rules;
        let dt = 1.0 / f64::from(dwell_protocol::SIM_HZ);
        let mut out: Vec<(u64, i32)> = Vec::new();
        for p in &mut self.pieces {
            if p.carriers == 0 {
                continue;
            }
            let origin = physics.position(p.body);
            // The piece's grid frame (MOON_WORLD.md §2, M-3): its cells' space at its pose.
            let grid = grid_of_pose(origin, physics.rotation(p.body));
            let v = physics.velocity(p.body);
            let w = physics.angular_velocity(p.body);
            for b in players {
                if p.hurt.contains(&b.key) {
                    continue;
                }
                let mut hardest = 0.0f64;
                for &(o, _) in &p.cells[..p.carriers] {
                    let centre = offset_m(o);
                    let half = DVec3::new(0.5, 0.5 * CELL_H, 0.5);
                    // The capsule's axis point nearest the cell, and the cell's point nearest it.
                    let world_centre = grid.to_world_v(centre);
                    let t = (world_centre.y - b.center.y).clamp(-b.half_cylinder, b.half_cylinder);
                    let axis = b.center + DVec3::Y * t;
                    let local = grid.to_grid_v(axis) - centre;
                    let near = grid.to_world_v(centre + local.clamp(-half, half));
                    let gap = (axis - near).length() - b.radius;
                    let at = near - origin;
                    // The piece's speed toward the player, less the player's away from it (a
                    // player falling onto a still log lands: fall damage, the controller's).
                    let n = (axis - near).normalize_or_zero();
                    let closing = (v + w.cross(at)).dot(n) - b.velocity.dot(n).max(0.0);
                    if closing > 0.0 && gap <= closing * dt + 0.05 {
                        hardest = hardest.max(closing);
                    }
                }
                if hardest > r.hit_speed {
                    p.hurt.push(b.key);
                    let points = ((hardest - r.hit_speed) * r.hit_damage_per_speed).round() as i32;
                    match out.iter_mut().find(|(k, _)| *k == b.key) {
                        Some(e) => e.1 = e.1.max(points),
                        None => out.push((b.key, points)),
                    }
                }
            }
        }
        out
    }

    /// The body that never settles (a built one, a ship) which piece `i` rests on, if any: one of
    /// its cells is just under one of `i`'s (face-local), in that body's own grid at its pose now.
    fn support_of(&self, physics: &Physics, i: usize) -> Option<usize> {
        let p = &self.pieces[i];
        let (at, turn) = (physics.position(p.body), physics.rotation(p.body));
        let down = -DVec3::from(FaceFrame::at_height(at.y).vector([0.0, 1.0, 0.0]));
        let probes: Vec<DVec3> = p
            .cells
            .iter()
            .map(|&(o, _)| at + turn * offset_m(o) + down * (0.5 * CELL_H + 0.15))
            .collect();
        self.pieces.iter().enumerate().find_map(|(j, q)| {
            if j == i || q.may_settle() {
                return None;
            }
            let (qa, qt) = (physics.position(q.body), physics.rotation(q.body));
            let inv = qt.inverse();
            probes
                .iter()
                .any(|&w| {
                    let l = inv * (w - qa);
                    let o = [
                        l.x.round() as i32,
                        (l.y / CELL_H).round() as i32,
                        l.z.round() as i32,
                    ];
                    q.cells.iter().any(|&(c, m)| c == o && info(m).solid)
                })
                .then_some(j)
        })
    }

    /// Joins piece `id` to the body `onto` it rests on (docs/CANNONS.md C4: what comes to rest on a
    /// ship rides along with it): each of its cells goes to the cell of `onto`'s grid its centre is
    /// in now (a falling block as it settles), skipping one already filled, and the piece is gone.
    /// The cells added (in `onto`'s grid, with their states), or None if either body is gone.
    pub fn merge(
        &mut self,
        physics: &mut Physics,
        id: u32,
        onto: u32,
    ) -> Option<Vec<([i32; 3], StateId)>> {
        let i = self.pieces.iter().position(|p| p.id == id)?;
        let j = self.pieces.iter().position(|p| p.id == onto)?;
        let (pa, pt) = (
            physics.position(self.pieces[i].body),
            physics.rotation(self.pieces[i].body),
        );
        let (qa, qt) = (
            physics.position(self.pieces[j].body),
            physics.rotation(self.pieces[j].body),
        );
        let inv = qt.inverse();
        let mut cells = self.pieces[j].cells.clone();
        let mut added = Vec::new();
        for &(o, m) in &self.pieces[i].cells {
            let l = inv * (pa + pt * offset_m(o) - qa);
            let at = [
                l.x.round() as i32,
                (l.y / CELL_H).round() as i32,
                l.z.round() as i32,
            ];
            if cells.iter().any(|&(c, _)| c == at) {
                continue;
            }
            let m = if info(m).support_role == dwell_blocks::SupportRole::Falls {
                dwell_blocks::settled_state(m)
            } else {
                m
            };
            cells.push((at, m));
            added.push((at, m));
        }
        let p = self.pieces.remove(i);
        physics.remove_body(p.body);
        self.riding.remove(&id);
        let j = self.pieces.iter().position(|p| p.id == onto)?;
        let kind = self.pieces[j].kind;
        let (cells, carriers) = carriers_first(cells);
        let boxes = piece_boxes(&cells, carriers, kind);
        physics.set_piece_cells(self.pieces[j].body, &boxes);
        let q = &mut self.pieces[j];
        q.reach = boxes.iter().map(|b| b.center.length()).fold(0.0, f64::max) + 0.9;
        q.cells = cells;
        q.carriers = carriers;
        Some(added)
    }

    /// Counts each piece's still ticks after a physics step; returns the indices of those to
    /// settle now (at rest, or out of time), last first (so removing them keeps the rest).
    /// And holds the pieces moving slowly (or pushed lately) from players' contacts, letting the
    /// faster go.
    pub fn step(&mut self, physics: &mut Physics) -> Vec<usize> {
        let r = self.rules;
        let mut due = Vec::new();
        // What each settling piece rests on, if a body that never settles (docs/CANNONS.md C4): it
        // joins that body once still on it for `sleep_ticks`, and never settles into the grid there.
        self.joins.clear();
        // (None at all without a body that never settles: a blast's hundreds of pieces cost nothing.)
        let ships = self.pieces.iter().any(|p| !p.may_settle());
        let supports: Vec<Option<usize>> = (0..self.pieces.len())
            .map(|i| {
                if ships && self.pieces[i].may_settle() {
                    self.support_of(physics, i)
                } else {
                    None
                }
            })
            .collect();
        let mut riding = std::collections::HashMap::new();
        for (i, support) in supports.iter().enumerate() {
            let Some(j) = *support else {
                continue;
            };
            let (p, q) = (&self.pieces[i], &self.pieces[j]);
            let (pa, qa) = (physics.position(p.body), physics.position(q.body));
            let qw = physics.angular_velocity(q.body);
            let carried = physics.velocity(q.body) + qw.cross(pa - qa);
            let still = (physics.velocity(p.body) - carried).length() < r.sleep_linear
                && (physics.angular_velocity(p.body) - qw).length() < r.sleep_angular;
            let ticks = match self.riding.get(&p.id) {
                Some(&(b, t)) if b == q.id && still => t + 1,
                _ => u32::from(still),
            };
            if ticks >= r.sleep_ticks {
                self.joins.push((p.id, q.id));
            }
            riding.insert(p.id, (q.id, ticks));
        }
        self.riding = riding;
        self.steps = self.steps.wrapping_add(1);
        let settling = self.steps.is_multiple_of(r.settle_every_ticks.max(1));
        for (i, p) in self.pieces.iter_mut().enumerate() {
            p.age += 1;
            let v = physics.velocity(p.body).length();
            let w = physics.angular_velocity(p.body).length();
            p.pushed = p.pushed.saturating_sub(1);
            let held = p.pushed > 0 || v + w * p.reach < r.hold_speed;
            if held != p.held {
                physics.set_dominant(p.body, held);
                p.held = held;
            }
            // Still: slow, or (jostled by its neighbours in a heap, rocked by water) not gone
            // anywhere since it began counting: within `rest_drift` at its farthest point.
            let (at, turn) = (physics.position(p.body), physics.rotation(p.body));
            let calm = v < r.sleep_linear && w < r.sleep_angular;
            let stayed = p.rest.is_some_and(|(a, q)| {
                (at - a).length() + q.angle_between(turn) * p.reach <= r.rest_drift
            });
            if calm || stayed {
                p.rest.get_or_insert((at, turn));
                p.still += 1;
            } else {
                p.rest = Some((at, turn));
                p.still = 0;
            }
            // Afloat (or not long out of the water), a kind that doesn't settle afloat drifts on: its
            // still and age count from when it beached (owner, 2026-11-12: floating trees "should
            // never settle, it causes them to block up rivers randomly instead of floating
            // downstream"). Rapier never sleeps a piece (`can_sleep(false)`), so the current
            // always moves it.
            // On a ship it rides, never settling into the grid under it.
            if supports[i].is_some() {
                p.still = 0;
                p.age = 0;
                p.rest = None;
            }
            let kind = body_kind(p.kind);
            let beached = p.dry >= r.beach_ticks;
            if !kind.settles_afloat && !beached {
                p.still = 0;
                p.age = 0;
                p.rest = None;
            }
            // Anything past the world's rows is lost; the rest settles at rest or out of time
            // (leaves falling on their own too: they land, owner 2026-10-28).
            let y = physics.position(p.body).y;
            let lost = !in_world_rows(y);
            // A kind that doesn't settle (a built body) stays a body; lost past the rows, it goes.
            // One holding a helm never does, sunk or not (owner, 2026-12-02).
            let settles = !p.kept()
                && ((kind.settles && (kind.settles_afloat || beached))
                    || self.sunk.contains(&p.id));
            // A sunk ship settles only at rest on the bed (its age ran all the while it sailed).
            let sunk = self.sunk.contains(&p.id) && !kind.settles;
            if lost
                || (settling
                    && settles
                    && (p.still >= r.sleep_ticks || (p.age >= r.max_ticks && !sunk)))
            {
                due.push(i);
            }
        }
        due.reverse();
        due
    }

    /// Settles piece `i` (docs/FELLING.md §4): its body is removed and its cells resampled onto the
    /// grid at its rotation snapped to the nearest of the 24 axis-aligned ones, each grid cell
    /// whose centre lies in a cell of the piece taking that cell's block (a log's axis turned with
    /// it), at rest tilted each column moved to its real pose (`follow_pose`; BUGS.md #73). If a
    /// carrier's cell is taken the whole piece tries one and two rows higher, else (and tilted)
    /// each column rises to the first rows free for its carriers: no wood is lost. A rider whose
    /// cell is still taken is destroyed. `taken` says whether a cell can't be filled
    /// (terrain, or a player for a block that blocks a body), asked for each block. A riders-only
    /// piece (leaves falling on their own) lands as leaves too.
    pub fn settle(
        &mut self,
        world: &mut VoxelWorld,
        physics: &mut Physics,
        i: usize,
        taken: &dyn Fn(&mut VoxelWorld, [i32; 3], StateId) -> bool,
    ) -> Settled {
        let p = self.pieces.remove(i);
        let origin = physics.position(p.body);
        let real = physics.rotation(p.body);
        let rotation = snap(real);
        physics.remove_body(p.body);
        let mut out = Settled {
            id: p.id,
            cells: Vec::new(),
            settles: p.settles + 1,
        };
        let y = origin.y;
        let lost = !in_world_rows(y);
        if lost {
            return out;
        }
        let (aligned, placed) = resample(&p.cells, origin, rotation);
        let placed = follow_pose(placed, aligned, rotation, real);
        let carrier = |m: StateId| info(m).support_role == dwell_blocks::SupportRole::Carrier;
        let falls = |m: StateId| info(m).support_role == dwell_blocks::SupportRole::Falls;
        let blocked_by = |world: &mut VoxelWorld, cells: &[([i32; 3], StateId)], up: i32| {
            cells
                .iter()
                .any(|&(c, m)| carrier(m) && taken(world, raised(c, up), m))
        };
        // At rest tilted (a trunk lying up a hill) its columns were moved to its pose
        // (`follow_pose`), each to within a row of it: each column settles on its own.
        let tilted = rotation.angle_between(real) > TILTED_RAD;
        // Else the whole piece a row or two higher if that frees its carriers (a log on a bump).
        let lift = if tilted {
            None
        } else {
            (0..=2).find(|&up| !blocked_by(world, &placed, up))
        };
        // Else each column of it (x, z) rises on its own to the first rows free for its carriers
        // (BUGS.md #73: a trunk lying up a hill, its cells inside the ground were dropped, so most
        // of the tree vanished): no wood is lost, the column sitting on the ground there. Tilted,
        // a column with room a row under it drops onto what is there (its rows were rounded).
        let mut columns: Vec<([i32; 2], i32)> = Vec::new();
        if lift.is_none() {
            let mut keys: Vec<[i32; 2]> = placed.iter().map(|&(c, _)| [c[0], c[2]]).collect();
            keys.sort_unstable();
            keys.dedup();
            for key in keys {
                let column: Vec<([i32; 3], StateId)> = placed
                    .iter()
                    .copied()
                    .filter(|&(c, m)| [c[0], c[2]] == key && carrier(m))
                    .collect();
                if column.is_empty() {
                    continue;
                }
                let mut up = (0..=COLUMN_RISE)
                    .find(|&up| !blocked_by(world, &column, up))
                    .unwrap_or(0);
                if tilted && up == 0 && !blocked_by(world, &column, -1) {
                    up = -1;
                }
                columns.push((key, up));
            }
        }
        let up_of = |c: [i32; 3]| {
            lift.unwrap_or_else(|| {
                columns
                    .iter()
                    .find(|(k, _)| *k == [c[0], c[2]])
                    .map_or(0, |&(_, up)| up)
            })
        };
        for (c, m) in placed {
            // A falling block settles as its `settlesAs` says: a sand ramp lands as flat sand
            // (owner, 2026-11-13), never a lone ramp.
            let m = if falls(m) {
                dwell_blocks::settled_state(m)
            } else {
                m
            };
            let at = raised(c, up_of(c));
            if !taken(world, at, m) {
                out.cells.push((at, m));
                continue;
            }
            // Sand landing where a player stands slides off beside them (a free cell next to it
            // on the same row), rather than being lost.
            if falls(m) {
                let beside = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]]
                    .map(|d| [at[0] + d[0], at[1], at[2] + d[2]])
                    .into_iter()
                    .find(|&n| !taken(world, n, m) && !out.cells.iter().any(|(c, _)| *c == n));
                if let Some(n) = beside {
                    out.cells.push((n, m));
                }
            }
        }
        out
    }
}

/// A piece at rest turned more than this (rad) from its snapped rotation lay tilted: its columns
/// settle on their own (BUGS.md #73).
const TILTED_RAD: f64 = 0.05;

/// The most rows (face-local) a settling column rises to free its carriers (BUGS.md #73).
const COLUMN_RISE: i32 = 32;

/// Cell `c` `up` rows higher, face-local.
fn raised(c: [i32; 3], up: i32) -> [i32; 3] {
    let f = FaceFrame::at_row(c[1]);
    let l = f.cell(c);
    f.cell([l[0], l[1] + up, l[2]])
}

/// The cells `placed` (resampled at the snapped `rotation` about `aligned`) each column (x, z)
/// moved up or down by the rows the piece's real pose (`real`) has it higher or lower there than
/// the snapped one: a trunk at rest tilted up a slope snaps to lying flat about its reference cell,
/// which left one end in the air and the other inside the hill (BUGS.md #73); moved, its columns
/// step along the hill as the body lay. One shift a column (the mean of its cells'), so a lying
/// log's two rows stay together.
fn follow_pose(
    placed: Vec<([i32; 3], StateId)>,
    aligned: DVec3,
    rotation: DQuat,
    real: DQuat,
) -> Vec<([i32; 3], StateId)> {
    let snapped = grid_of_pose(aligned, rotation);
    let rise = |c: [i32; 3]| {
        let l = snapped.to_grid_v(cell_centre(c));
        (real * l - rotation * l).y
    };
    let mut sums: std::collections::HashMap<[i32; 2], (f64, u32)> = Default::default();
    for &(c, _) in &placed {
        let e = sums.entry([c[0], c[2]]).or_default();
        e.0 += rise(c);
        e.1 += 1;
    }
    placed
        .into_iter()
        .map(|(c, m)| {
            let (sum, n) = sums[&[c[0], c[2]]];
            // World rows: a shift in metres is the same rows on either face.
            let rows = (sum / f64::from(n) / CELL_H).round() as i32;
            ([c[0], c[1] + rows, c[2]], m)
        })
        .collect()
}

/// The grid cells a piece of `cells` covers at `origin` turned by `rotation`, each with its block,
/// and the origin it was moved to: the piece is first moved (under half a cell) so its edges lie on grid lines, then each grid cell
/// takes the piece cell its centre lies in (half-open, so a centre on a shared edge belongs to one
/// cell: cells tipped from ½ m rows into 1 m columns pair up, two rows to a cell).
pub fn resample(
    cells: &[([i32; 3], StateId)],
    origin: DVec3,
    rotation: DQuat,
) -> (DVec3, Vec<([i32; 3], StateId)>) {
    let index: std::collections::HashMap<[i32; 3], StateId> = cells.iter().copied().collect();
    let bounds = |origin: DVec3| {
        let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        for &(o, _) in cells {
            for corner in 0..8 {
                let d = DVec3::new(
                    if corner & 1 == 0 { -0.5 } else { 0.5 },
                    if corner & 2 == 0 { -0.5 } else { 0.5 } * CELL_H,
                    if corner & 4 == 0 { -0.5 } else { 0.5 },
                );
                let w = origin + rotation * (offset_m(o) + d);
                lo = lo.min(w);
                hi = hi.max(w);
            }
        }
        (lo, hi)
    };
    let (lo, _) = bounds(origin);
    let origin = origin
        + DVec3::new(
            lo.x.round() - lo.x,
            (lo.y / CELL_H).round() * CELL_H - lo.y,
            lo.z.round() - lo.z,
        );
    let (lo, hi) = bounds(origin);
    // The piece's grid frame at its moved origin (MOON_WORLD.md §2, M-3).
    let body = grid_of_pose(origin, rotation);
    let rows = |m: f64| (m / CELL_H).floor() as i32;
    // Each grid cell's candidates: the piece cells whose box holds its centre, both of them where
    // it lies on their shared face (a ½ m cell tipped onto its side half fills two rows of one
    // column; its centres lie on its faces).
    let mut grid: Vec<([i32; 3], Vec<[i32; 3]>)> = Vec::new();
    for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
        for y in rows(lo.y)..=rows(hi.y) {
            for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
                let l = body.to_grid_v(cell_centre([x, y, z]));
                let along = [l.x + 0.5, l.y / CELL_H + 0.5, l.z + 0.5];
                let options = along.map(|v| {
                    let o = (v + 1e-9).floor() as i32;
                    if (v - v.round()).abs() < 1e-6 {
                        vec![o, o - 1]
                    } else {
                        vec![o]
                    }
                });
                let mut held = Vec::new();
                for &ox in &options[0] {
                    for &oy in &options[1] {
                        for &oz in &options[2] {
                            if index.contains_key(&[ox, oy, oz]) {
                                held.push([ox, oy, oz]);
                            }
                        }
                    }
                }
                if !held.is_empty() {
                    grid.push(([x, y, z], held));
                }
            }
        }
    }
    // Each piece cell fills at most one grid cell (a piece keeps its volume): the grid cells with
    // the fewest candidates first, then the ground side first (face-local lowest), so a lone tipped
    // cell lands on its lower row and a tipped pair fills its column.
    let ground = |y: i32| if FaceFrame::at_row(y).is_b() { -y } else { y };
    grid.sort_by_key(|(c, held)| (held.len(), ground(c[1]), c[0], c[2]));
    let mut used = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (c, held) in grid {
        if let Some(&o) = held.iter().find(|o| !used.contains(*o)) {
            used.insert(o);
            out.push((c, turned(index[&o], rotation)));
        }
    }
    // In grid order (z, then rows, then x), as before.
    out.sort_by_key(|(c, _)| (c[2], c[1], c[0]));
    (origin, out)
}

/// `m` with its axis turned by `rotation` (a log lying down).
fn turned(m: StateId, rotation: DQuat) -> StateId {
    if state_property(m, "axis").is_none() {
        return m;
    }
    let a = match info(m).axis {
        Axis::X => DVec3::X,
        Axis::Y => DVec3::Y,
        Axis::Z => DVec3::Z,
    };
    let r = rotation * a;
    let (x, y, z) = (r.x.abs(), r.y.abs(), r.z.abs());
    let name = if y >= x && y >= z {
        "y"
    } else if x >= z {
        "x"
    } else {
        "z"
    };
    with_property(m, "axis", name).unwrap_or(m)
}

/// The nearest of the 24 axis-aligned rotations to `q`.
pub fn snap(q: DQuat) -> DQuat {
    let mut best = (f64::NEG_INFINITY, DQuat::IDENTITY);
    for r in axis_rotations() {
        let d = q.dot(r).abs();
        if d > best.0 {
            best = (d, r);
        }
    }
    best.1
}

/// The 24 rotations taking the axes onto the axes.
pub fn axis_rotations() -> Vec<DQuat> {
    let axes = [
        DVec3::X,
        DVec3::NEG_X,
        DVec3::Y,
        DVec3::NEG_Y,
        DVec3::Z,
        DVec3::NEG_Z,
    ];
    let mut out = Vec::with_capacity(24);
    for &x in &axes {
        for &y in &axes {
            if x.dot(y).abs() > 0.5 {
                continue;
            }
            let z = x.cross(y);
            let m = dwell_physics::DMat3::from_cols(x, y, z);
            out.push(DQuat::from_mat3(&m));
        }
    }
    out
}

/// Which pieces a player's snapshots carry (docs/FELLING.md §3.1): a snapshot's datagram holds
/// only so many (`room`), and nearest first left every piece past the nearest ~28 out of every
/// snapshot, frozen on the player's screen (owner, 2026-11-02: "the server can't handle more than
/// like 30 dynamic blocks"). Each piece gains priority every snapshot it is left out — more for a
/// near or a fast one — and the snapshot takes the highest, so every moving piece is sent, the near
/// and fast ones most often. A piece at rest is sent once and then not again until it moves.
#[derive(Clone, Debug, Default)]
pub struct PieceBook {
    priority: std::collections::HashMap<u32, f64>,
    /// The pose each piece was last sent at (position, rotation).
    sent: std::collections::HashMap<u32, ([f64; 3], [f32; 4])>,
}

/// A piece within this of the pose last sent (m, and the rotation's quaternion components) is at
/// rest for the snapshots: not sent again. By its pose, not its speed: a raft drifting slower than
/// any speed threshold still moves (owner, 2026-11-02: a floating raft "froze until I broke a
/// block": below 0.05 m/s it counted as at rest and was never sent again).
const REST_MOVE: f64 = 0.01;
const REST_TURN: f32 = 0.002;

impl PieceBook {
    /// The pieces of `states` to send to a player at `at` (m), at most `room`, in send order.
    pub fn choose(
        &mut self,
        states: &[dwell_protocol::PieceState],
        at: [f64; 3],
        room: usize,
    ) -> Vec<dwell_protocol::PieceState> {
        let live: std::collections::HashSet<u32> = states.iter().map(|p| p.id).collect();
        self.priority.retain(|id, _| live.contains(id));
        self.sent.retain(|id, _| live.contains(id));
        let speed = |v: [f32; 3]| v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
        let mut candidates: Vec<(f64, &dwell_protocol::PieceState)> = Vec::new();
        for p in states {
            let v = speed(p.velocity);
            // At rest where it was last sent: nothing new to send.
            let unmoved = self.sent.get(&p.id).is_some_and(|(at, q)| {
                (0..3).all(|k| (p.position[k] - at[k]).abs() < REST_MOVE)
                    && (0..4).all(|k| (p.rotation[k] - q[k]).abs() < REST_TURN)
            });
            if unmoved && v < REST_MOVE && speed(p.angular) < f64::from(REST_TURN) {
                continue;
            }
            let distance = (0..3)
                .map(|i| (p.position[i] - at[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            let gain = 1.0 + v / 4.0 + 8.0 / (1.0 + distance / 4.0);
            let priority = self.priority.entry(p.id).or_insert(0.0);
            *priority += gain;
            candidates.push((*priority, p));
        }
        candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.id.cmp(&b.1.id)));
        candidates.truncate(room);
        candidates
            .into_iter()
            .map(|(_, p)| {
                self.priority.insert(p.id, 0.0);
                self.sent.insert(p.id, (p.position, p.rotation));
                *p
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    /// An open-topped plank box: a `w` × `d` floor and walls `h` high round it (rows along `up`).
    fn open_box(w: i32, d: i32, h: i32, up: i32) -> Vec<([i32; 3], StateId)> {
        let m = dwell_blocks::require("dwell:planks");
        let mut c = Vec::new();
        for x in 0..w {
            for z in 0..d {
                c.push(([x, 0, z], m));
                for r in 1..=h {
                    if x == 0 || z == 0 || x == w - 1 || z == d - 1 {
                        c.push(([x, r * up, z], m));
                    }
                }
            }
        }
        c
    }

    dwell_world::both_faces!(
        fn an_open_topped_hulls_inside_is_air_and_a_hole_lets_it_out(f: FaceFrame) {
            // docs/CANNONS.md §12 H1 (owner, 2026-11-18: "Open-topped hulls count").
            let up = f.cell([0, 1, 0])[1] - f.cell([0, 0, 0])[1];
            let hull = open_box(5, 4, 2, up);
            let air = air_cells(&hull, up);
            // The 3 × 2 inside, both rows.
            assert_eq!(air.len(), 3 * 2 * 2, "{air:?}");
            assert!(air.contains(&[2, up, 1]) && air.contains(&[2, 2 * up, 2]));
            // A hole in a wall at the floor's level above: the water reaches every inside cell.
            let holed: Vec<_> = hull
                .iter()
                .copied()
                .filter(|&(c, _)| c != [0, up, 1])
                .collect();
            assert!(
                air_cells(&holed, up).is_empty(),
                "a hole in the side lets water in"
            );
            // A mast above the rim makes the box taller: its cells above the walls are outside.
            let mut masted = hull.clone();
            for r in 3..6 {
                masted.push(([2, r * up, 2], dwell_blocks::require("dwell:planks")));
            }
            assert_eq!(air_cells(&masted, up).len(), 12, "above the rim is outside");
            // A flat raft has none.
            assert!(air_cells(&open_box(5, 4, 0, up), up).is_empty());
        }
    );

    use super::*;

    /// The heights (face-local, metres over the cell's floor) of `m`'s hull's top and bottom at
    /// the cell's hinge (+x) and notch (−x) edges, the wedges' notch on −x.
    fn edges(m: StateId) -> [f64; 4] {
        let half = DVec3::new(0.5, 0.25, 0.5);
        let pts = dwell_physics::shape_hull_points(m, half);
        let at = |x: f64| pts.iter().filter(move |p| (p.x - x).abs() < 1e-6);
        let top = |x: f64| at(x).map(|p| p.y + 0.25).fold(f64::NEG_INFINITY, f64::max);
        let bottom = |x: f64| at(x).map(|p| p.y + 0.25).fold(f64::INFINITY, f64::min);
        [top(0.5), top(-0.5), bottom(0.5), bottom(-0.5)]
    }

    #[test]
    fn the_fell_wedges_are_the_stumps_ramp_and_the_trunks_upside_down_ramp_meeting_at_the_hinge() {
        // face-a-only: `fell_wedges` is face-local (the server turns its states over on face B
        // with `FaceFrame::state`; tests/chopping.rs fells on both faces).
        let wedge = dwell_protocol::chopping::wood("dwell:log")
            .and_then(|w| w.fell_wedge)
            .expect("the log's fell wedge, data");
        let (stump, top) = fell_wedges(wedge, [-1.0, 0.0], WedgeTrunk::Open).expect("wedges");
        // The stump: full (½ m) at the hinge, nothing at the notch, standing on its floor.
        assert_eq!(edges(stump), [0.5, 0.0, 0.0, 0.0], "the stump's ramp");
        // The trunk's (the cell above): hanging from its ceiling, reaching its floor at the hinge
        // only, so it rests on the stump's top edge there with the notch open under it.
        assert_eq!(
            edges(top),
            [0.5, 0.5, 0.0, 0.5],
            "the trunk's upside-down ramp"
        );
        // Matching: parallel, reaching its floor at the notch.
        let (_, parallel) = fell_wedges(wedge, [-1.0, 0.0], WedgeTrunk::Matching).expect("wedges");
        assert_eq!(edges(parallel), [0.5, 0.5, 0.5, 0.0]);
        // The notch on +z turns them a quarter.
        let (s2, _) = fell_wedges(wedge, [0.0, 1.0], WedgeTrunk::Open).expect("wedges");
        assert_eq!(state_property(s2, "facing"), Some("south"));
        assert!(fell_wedges("dwell:stone", [-1.0, 0.0], WedgeTrunk::Open).is_none());
        // A shaped piece cell collides as its hull, a full one as its box.
        assert_eq!(dwell_physics::piece_hull(stump), Some(stump));
        assert_eq!(
            dwell_physics::piece_hull(dwell_blocks::require("dwell:log")),
            None
        );
        assert_eq!(dwell_physics::piece_hull(M.air), None);
    }

    fn log() -> StateId {
        dwell_blocks::parse_state("dwell:log[axis=y]").expect("log")
    }

    fn piece(cells: Vec<([i32; 3], StateId)>) -> Falling {
        Falling {
            id: 1,
            body: Physics::default().add_box(dwell_physics::BoxBody::new(
                dwell_physics::Motion::Dynamic,
                DVec3::ZERO,
                DVec3::splat(0.5),
            )),
            carriers: cells.len(),
            cells,
            kind: 0,
            settles: 0,
            still: 0,
            rest: None,
            age: 0,
            hurt: Vec::new(),
            held: false,
            pushed: 0,
            anchored: false,
            afloat: false,
            dry: u32::MAX,
            reach: 1.0,
        }
    }

    #[test]
    fn there_are_24_axis_rotations_and_a_near_one_snaps_to_its_own() {
        let all = axis_rotations();
        assert_eq!(all.len(), 24);
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(a.dot(*b).abs() < 0.99, "distinct");
            }
            let nudged = (*a * DQuat::from_rotation_y(0.2)).normalize();
            assert!(snap(nudged).dot(*a).abs() > 0.999);
        }
    }

    #[test]
    fn a_two_by_two_trunk_tipped_onto_its_side_lies_as_one_straight_box() {
        // BUGS.md #191 (owner, 2026-11-16: "settling tree logs not matching their alignment ... I
        // haven't chopped this fallen tree at all"): a giant's 2 x 2 trunk (0.71), 16 rows (8 m),
        // tipped 90 deg about z lies along x as one box: 8 cells long, 4 rows (2 m) high, 2 wide,
        // every cell kept and a log along x, wherever between cells it came to rest.
        let mut cells = Vec::new();
        for y in 0..16 {
            for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                cells.push(([x, y, z], log()));
            }
        }
        let p = piece(cells);
        let tipped = DQuat::from_rotation_z(-std::f64::consts::FRAC_PI_2);
        for origin in [
            DVec3::new(10.5, 20.25, 3.5),
            DVec3::new(10.0, 20.0, 3.0),
            DVec3::new(10.3, 20.1, 3.7),
            DVec3::new(10.9, 20.4, 3.2),
        ] {
            let got = resample(&p.cells, origin, tipped).1;
            assert_eq!(got.len(), 64, "{origin}: every cell kept: {got:?}");
            let set = |k: usize| -> std::collections::BTreeSet<i32> {
                got.iter().map(|(c, _)| c[k]).collect()
            };
            let (xs, ys, zs) = (set(0), set(1), set(2));
            assert_eq!(
                (xs.len(), ys.len(), zs.len()),
                (8, 4, 2),
                "{origin}: one straight box: x {xs:?} y {ys:?} z {zs:?}"
            );
            assert!(
                got.iter().all(|(_, m)| info(*m).axis == Axis::X),
                "{origin}"
            );
        }
    }

    #[test]
    fn an_upright_trunk_tipped_onto_its_side_lies_as_logs_along_x() {
        // Eight rows of trunk (4 m) tipped 90° about z: it lies along x, 4 cells long and a metre
        // (two rows) high, every cell a log along x (docs/FELLING.md §4).
        let p = piece((0..8).map(|y| ([0, y, 0], log())).collect());
        let origin = DVec3::new(10.5, 20.25, 3.5);
        let tipped = DQuat::from_rotation_z(-std::f64::consts::FRAC_PI_2);
        let cells = resample(&p.cells, origin, tipped).1;
        assert_eq!(cells.len(), 8, "{cells:?}");
        let xs: std::collections::BTreeSet<i32> = cells.iter().map(|(c, _)| c[0]).collect();
        let ys: std::collections::BTreeSet<i32> = cells.iter().map(|(c, _)| c[1]).collect();
        assert_eq!((xs.len(), ys.len()), (4, 2), "{cells:?}");
        assert!(cells.iter().all(|(_, m)| info(*m).axis == Axis::X));
        // Untipped it lands where it was, upright.
        let upright = resample(&p.cells, origin, DQuat::IDENTITY).1;
        let want: Vec<[i32; 3]> = (0..8).map(|y| [10, 40 + y, 3]).collect();
        let got: Vec<[i32; 3]> = upright.iter().map(|(c, _)| *c).collect();
        let mut got = got;
        got.sort_unstable();
        assert_eq!(got, want);
    }

    dwell_world::both_faces!(
        /// A ½ m cell tipped onto its side is ½ m wide and 1 m tall: it half fills two rows of
        /// one column, and settles as one cell, the one nearer the ground (owner, 2026-10-29: it
        /// settled as both, "effectively doubling itself"; tipped the other way, as none). Three
        /// tipped cells settle as three: a pair fills a column, the odd one its lower cell. Either
        /// way over, and the same on face B, mirrored.
        fn a_half_cell_tipped_onto_its_side_settles_as_one_cell(f: dwell_world::FaceFrame) {
            let settle = |f: dwell_world::FaceFrame, n: i32, turn: f64| {
                let p = piece(
                    (0..n)
                        .map(|y| {
                            (
                                [0, if f.is_b() { -y } else { y }, 0],
                                dwell_blocks::require("dwell:stone"),
                            )
                        })
                        .collect(),
                );
                let origin = DVec3::from_array(f.point([10.5, 20.25, 3.5]));
                // Tipped 90° about z (on face B its mirror: the turn about z reversed).
                let a = DQuat::from_rotation_z(turn);
                let tipped = if f.is_b() {
                    DQuat::from_xyzw(-a.x, a.y, -a.z, a.w)
                } else {
                    a
                };
                let mut cells: Vec<[i32; 3]> = resample(&p.cells, origin, tipped)
                    .1
                    .into_iter()
                    .map(|(c, _)| c)
                    .collect();
                cells.sort_unstable();
                cells
            };
            for turn in [-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2] {
                let a = dwell_world::FaceFrame::A;
                let one = settle(a, 1, turn);
                assert_eq!(one.len(), 1, "one cell, turned {turn}: {one:?}");
                let three = settle(a, 3, turn);
                assert_eq!(three.len(), 3, "turned {turn}: {three:?}");
                let lowest = three.iter().map(|c| c[1]).min().unwrap();
                assert_eq!(one[0][1], lowest, "on the ground side, turned {turn}");
                let columns: std::collections::BTreeSet<i32> = three.iter().map(|c| c[0]).collect();
                assert_eq!(columns.len(), 2, "a full column and a half: {three:?}");
                for n in [1, 3] {
                    let mut mirrored: Vec<[i32; 3]> =
                        settle(a, n, turn).iter().map(|&c| f.cell(c)).collect();
                    mirrored.sort_unstable();
                    assert_eq!(settle(f, n, turn), mirrored, "{n} cells turned {turn}");
                }
            }
        }
    );

    dwell_world::both_faces!(
        /// A trunk cut at its foot tips away from who cut it about its foot (owner, 2026-10-30:
        /// 40–120 log columns "flip out"): spun about its centre of mass, a 120-row (60 m) trunk's
        /// foot started skidding back at ~18 m/s and slid 20 m. Its foot starts still and its top
        /// goes away from the cutter, the same on face B (whose up is −y). Every trunk starts at
        /// the same spin, `topple_spin` × the share, short or tall (owner, 2026-11-16: "it should
        /// be scaled based on the trees mass so they all fall at the same relative starting
        /// speed"; a tall one's had been capped by its top's speed).
        fn a_tall_trunk_tips_about_its_foot_away_from_who_cut_it(f: dwell_world::FaceFrame) {
            let spin_of = |n: i32| {
                let mut world = VoxelWorld::new(dwell_world::empty_generator(), None);
                let mut physics = Physics::new(dwell_physics::PhysicsConfig::default());
                let mut felling = Felling::default();
                let stone = dwell_blocks::require("dwell:stone");
                let [x, y, z] = f.cell([0, 40, 0]);
                world.set_voxel(x, y, z, f.state(stone));
                for i in 1..=n {
                    let [x, y, z] = f.cell([0, 40 + i, 0]);
                    world.set_voxel(x, y, z, f.state(log()));
                }
                // Cut at its foot (row 41), from −x.
                let cut = f.cell([0, 41, 0]);
                world.set_voxel(cut[0], cut[1], cut[2], M.air);
                let from = DVec3::from_array(f.point([-1.0, 42.0 * CELL_H + 1.6, 0.5]));
                let new = felling.detach(
                    &mut world,
                    &mut physics,
                    &[cut],
                    0,
                    Some((from, 0.5)),
                    &mut |w, c, m| w.set_voxel(c[0], c[1], c[2], m),
                );
                assert_eq!(new.len(), 1);
                let body = felling.pieces[new[0]].body;
                let foot = DVec3::from_array(f.point([0.5, 42.0 * CELL_H, 0.5]));
                let top = DVec3::from_array(f.point([0.5, (41.0 + f64::from(n)) * CELL_H, 0.5]));
                let foot_v = physics.point_velocity(body, foot);
                assert!(foot_v.length() < 1e-6, "the foot starts still: {foot_v:?}");
                let top_v = physics.point_velocity(body, top);
                assert!(
                    top_v.x > 0.0,
                    "its top away from the cutter (+x): {top_v:?}"
                );
                top_v.length() / (top - foot).length()
            };
            for n in [16, 120] {
                let spin = spin_of(n);
                assert!(
                    (spin - FELLING.topple_spin * 0.5).abs() < 1e-3,
                    "{n} rows: {spin} rad/s"
                );
            }
        }
    );

    dwell_world::both_faces!(
        /// BUGS.md #73 (owner, 2026-11-12: "big chunks of a tree disappear if it settled diagonal
        /// long ways up a hill, it settles flat and most of the tree disappears into the ground"):
        /// a trunk at rest lying up a slope (8 m, tilted ~27° along +x on a 1:2 hillside) snaps to
        /// lying flat, and settled at its middle's height its uphill half was inside the hill,
        /// whose cells were dropped. No wood is lost: every log settles, along x, following the
        /// slope (its uphill end higher than its downhill end), none inside the ground, each
        /// column resting on the ground.
        fn a_trunk_at_rest_up_a_slope_settles_whole_along_the_hill(f: dwell_world::FaceFrame) {
            let mut world = VoxelWorld::new(dwell_world::empty_generator(), None);
            let mut physics = Physics::new(dwell_physics::PhysicsConfig::default());
            let mut felling = Felling::default();
            let stone = dwell_blocks::require("dwell:stone");
            // The hill: ground up to 20 m + ½ x (face-local), a cell solid when its top is under
            // the slope at its low edge.
            for x in -4..16 {
                for z in -2..5 {
                    for r in 30..=39 + x {
                        let [wx, wy, wz] = f.cell([x, r, z]);
                        world.set_voxel(wx, wy, wz, stone);
                    }
                }
            }
            // 16 rows of trunk (8 m), standing in its grid, laid along +x and tilted up the slope.
            let a = 0.5f64.atan();
            let cells: Vec<([i32; 3], StateId)> = (0..16)
                .map(|y| ([0, if f.is_b() { -y } else { y }, 0], f.state(log())))
                .collect();
            let turn = DQuat::from_rotation_z(a - std::f64::consts::FRAC_PI_2);
            let rotation = if f.is_b() {
                DQuat::from_xyzw(-turn.x, turn.y, -turn.z, turn.w)
            } else {
                turn
            };
            // Its foot's axis point ½ m (the trunk's half thickness) over the slope at x = 1.
            let (x0, normal) = (1.0, DVec3::new(-a.sin(), a.cos(), 0.0));
            let foot = DVec3::new(x0, 20.0 + 0.5 * x0, 1.5) + normal * 0.51;
            // The reference cell's centre: a quarter metre (half a row) up the trunk from its foot.
            let along = DVec3::new(a.cos(), a.sin(), 0.0);
            let origin = DVec3::from_array(f.point((foot + along * 0.25).to_array()));
            let i = felling.spawn_body(
                &mut physics,
                None,
                0,
                0,
                cells,
                origin,
                rotation,
                DVec3::ZERO,
                DVec3::ZERO,
            );
            let taken = |w: &mut VoxelWorld, c: [i32; 3], _: StateId| {
                w.get_voxel(c[0], c[1], c[2]) != M.air
            };
            let settled = felling.settle(&mut world, &mut physics, i, &taken);
            let logs: Vec<[i32; 3]> = settled.cells.iter().map(|&(c, _)| f.cell(c)).collect();
            assert_eq!(logs.len(), 16, "no wood lost: {logs:?}");
            assert!(
                settled.cells.iter().all(|&(_, m)| info(m).axis == Axis::X),
                "lying along the trunk (x)"
            );
            let mut unique = logs.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), 16, "one log a cell: {logs:?}");
            for &(c, _) in &settled.cells {
                assert_eq!(
                    world.get_voxel(c[0], c[1], c[2]),
                    M.air,
                    "inside the hill: {c:?}"
                );
            }
            let row_at = |x: i32| logs.iter().filter(|c| c[0] == x).map(|c| c[1]).min();
            let xs: Vec<i32> = logs.iter().map(|c| c[0]).collect();
            let (lo, hi) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
            assert!(
                row_at(hi).unwrap() >= row_at(lo).unwrap() + (hi - lo) - 2,
                "following the slope (a row a 1 m up it): {logs:?}"
            );
            // Each column rests on the hill: its lowest log on the ground (stone or a log below).
            for x in lo..=hi {
                let Some(r) = row_at(x) else { continue };
                let below = f.cell([x, r - 1, 1]);
                assert_ne!(
                    world.get_voxel(below[0], below[1], below[2]),
                    M.air,
                    "column x {x} floats: {logs:?}"
                );
            }
        }
    );

    dwell_world::both_faces!(
        /// Owner, 2026-11-13: "gravity blocks like sand settling ... shouldn't settle ramps away
        /// from other blocks they should transform into flat blocks". A sand ramp (its family falls
        /// as sand does) undercut falls, and settles as full sand, its base block's `settlesAs`
        /// "full"; red sand the same by data alone. Red before: the ramp stood in the air (its
        /// family was ground, not falling), and a falling ramp settled as a ramp.
        fn an_undercut_sand_ramp_falls_and_settles_as_full_sand(f: dwell_world::FaceFrame) {
            for (ramp, full) in [
                (
                    "dwell:sand_ramp[facing=east,half=bottom,shape=ramp]",
                    "dwell:sand",
                ),
                (
                    "dwell:red_sand_ramp[facing=east,half=bottom,shape=ramp]",
                    "dwell:red_sand",
                ),
            ] {
                let mut world = VoxelWorld::new(dwell_world::empty_generator(), None);
                let mut physics = Physics::new(dwell_physics::PhysicsConfig::default());
                let mut felling = Felling::default();
                let (ramp, full) = (
                    dwell_blocks::parse_state(ramp).expect("the ramp"),
                    dwell_blocks::require(full),
                );
                assert_eq!(
                    info(ramp).support_role,
                    dwell_blocks::SupportRole::Falls,
                    "{ramp}: a falling block's ramp falls"
                );
                let set = |w: &mut VoxelWorld, r: i32, m: StateId| {
                    let [x, y, z] = f.cell([0, r, 0]);
                    w.set_voxel(x, y, z, f.state(m));
                };
                set(&mut world, 39, dwell_blocks::require("dwell:stone"));
                set(&mut world, 40, full);
                set(&mut world, 41, ramp);
                // Undercut: the sand under the ramp is dug out.
                let cut = f.cell([0, 40, 0]);
                world.set_voxel(cut[0], cut[1], cut[2], M.air);
                let mut clear =
                    |w: &mut VoxelWorld, c: [i32; 3], m: StateId| w.set_voxel(c[0], c[1], c[2], m);
                let new = felling.detach(&mut world, &mut physics, &[cut], 0, None, &mut clear);
                assert_eq!(new.len(), 1, "the ramp falls");
                assert_eq!(felling.pieces[new[0]].cells.len(), 1);
                let taken = |w: &mut VoxelWorld, c: [i32; 3], _: StateId| {
                    w.get_voxel(c[0], c[1], c[2]) != M.air
                };
                let settled = felling.settle(&mut world, &mut physics, new[0], &taken);
                assert_eq!(settled.cells.len(), 1, "{:?}", settled.cells);
                let m = settled.cells[0].1;
                assert_eq!(
                    m,
                    f.state(full),
                    "settles as {}, not {}",
                    info(full).name,
                    info(m).name
                );
            }
        }
    );

    #[test]
    fn a_piece_that_settled_once_stays_put_even_unsupported() {
        // face-a-only: counts settles, no up. Owner, 2026-11-02: "The piece should only fall once
        // not 3 times." A piece that settled on nothing (a log on leaves) stays where it settled.
        // Red before: maxSettles 3 let it fall twice more.
        let mut world = VoxelWorld::new(dwell_world::empty_generator(), None);
        let mut physics = Physics::new(dwell_physics::PhysicsConfig::default());
        let mut felling = Felling::default();
        world.set_voxel(0, 41, 0, log());
        let mut clear =
            |w: &mut VoxelWorld, c: [i32; 3], m: StateId| w.set_voxel(c[0], c[1], c[2], m);
        let first = felling.detach(&mut world, &mut physics, &[[0, 41, 0]], 0, None, &mut clear);
        assert_eq!(first.len(), 1, "a first fall");
        world.set_voxel(4, 41, 0, log());
        let again = felling.detach(&mut world, &mut physics, &[[4, 41, 0]], 1, None, &mut clear);
        assert!(again.is_empty(), "settled once: it stays");
        assert_eq!(world.get_voxel(4, 41, 0), log());
    }

    fn moving(id: u32, x: f64, speed: f32) -> dwell_protocol::PieceState {
        dwell_protocol::PieceState {
            id,
            position: [x, 40.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, -speed, 0.0],
            angular: [0.0; 3],
        }
    }

    #[test]
    fn every_moving_piece_is_sent_though_a_snapshot_holds_few() {
        // face-a-only: which pieces a snapshot carries has no up.
        // Owner, 2026-11-02: past ~28 pieces the rest froze (nearest first, never sent). 100
        // falling pieces, room for 25: within a few snapshots every one has been sent, and the
        // near ones more often than the far. Red before: the 75 farthest never were.
        let states: Vec<_> = (0..100)
            .map(|i| moving(i, f64::from(i) * 2.0, 5.0))
            .collect();
        let mut book = PieceBook::default();
        let mut sent = std::collections::HashMap::<u32, u32>::new();
        for _ in 0..8 {
            for p in book.choose(&states, [0.0, 40.0, 0.0], 25) {
                *sent.entry(p.id).or_default() += 1;
            }
        }
        assert_eq!(sent.len(), 100, "every piece sent: {} of 100", sent.len());
        assert!(
            sent[&0] > sent[&99],
            "near ones more often: {} vs {}",
            sent[&0],
            sent[&99]
        );
    }

    #[test]
    fn a_piece_drifting_slowly_is_sent_as_it_moves() {
        // face-a-only: as above. Owner, 2026-11-02: a floating raft "froze until I broke a block":
        // drifting at 0.03 m/s it counted as at rest and was never sent again. Each time it has
        // moved a centimetre from the pose last sent, it is sent. Red before: once only.
        let mut book = PieceBook::default();
        let mut sends = 0;
        for tick in 0..60 {
            let mut p = moving(1, 0.0, 0.0);
            p.velocity = [0.03, 0.0, 0.0];
            p.position[0] = 0.03 * f64::from(tick) / 3.0; // a snapshot every 3 ticks
            sends += book.choose(&[p], [0.0; 3], 25).len();
        }
        // 0.6 m over the run: a send each centimetre or so (every snapshot here).
        assert!(sends >= 30, "sent {sends} times");
    }

    #[test]
    fn a_piece_at_rest_is_sent_once_until_it_moves() {
        // face-a-only: as above.
        let mut book = PieceBook::default();
        let rest = [moving(1, 0.0, 0.0)];
        assert_eq!(
            book.choose(&rest, [0.0; 3], 25).len(),
            1,
            "its resting pose, once"
        );
        assert!(book.choose(&rest, [0.0; 3], 25).is_empty(), "then nothing");
        assert_eq!(
            book.choose(&[moving(1, 0.0, 3.0)], [0.0; 3], 25).len(),
            1,
            "moving again"
        );
    }

    dwell_world::both_faces!(
        /// How much of a cell is under water, face-locally (docs/BUILT_BODIES.md §6): all of one
        /// inside the water; a quarter of one whose centre is an eighth of a metre over the
        /// surface; none in the air. Water's density, 1000 kg/m³.
        fn a_cells_share_under_water_is_read_on_either_face(f: dwell_world::FaceFrame) {
            let mut world = VoxelWorld::new(dwell_world::empty_generator(), None);
            let water = dwell_blocks::require("dwell:water");
            for x in -2..=2 {
                for z in -2..=2 {
                    for y in 36..40 {
                        let [cx, cy, cz] = f.cell([x, y, z]);
                        world.set_voxel(cx, cy, cz, f.state(water));
                    }
                }
            }
            let at = |y: f64| DVec3::from_array(f.point([0.5, y, 0.5]));
            let surface = 40.0 * CELL_H;
            let (all, density) = cell_in_liquid(&mut world, at(surface - 1.0), DQuat::IDENTITY);
            assert_eq!((all, density), (1.0, 1000.0), "inside the water");
            let (some, _) = cell_in_liquid(&mut world, at(surface + 0.125), DQuat::IDENTITY);
            // Its centre an eighth of a metre over the surface: its lower quarter under.
            assert!((some - 0.25).abs() < 1e-9, "a quarter under: {some}");
            assert_eq!(
                cell_in_liquid(&mut world, at(surface + 1.0), DQuat::IDENTITY).0,
                0.0
            );
        }
    );

    /// A water channel face-locally at rows 34..40 (3 m deep, its surface at 20 m), x −4..=4 and
    /// z −4..=60, running along +z at `current` m/s; a felled trunk (four logs along x) let go on it.
    fn trunk_in_a_river(
        f: dwell_world::FaceFrame,
        current: f32,
    ) -> (VoxelWorld, Physics, Felling, dwell_physics::BodyHandle) {
        let mut world = VoxelWorld::new(dwell_world::empty_generator(), None);
        let water = dwell_blocks::require("dwell:water");
        for x in -4..=4 {
            for z in -4..=60 {
                for y in 34..40 {
                    let [cx, cy, cz] = f.cell([x, y, z]);
                    world.set_voxel(cx, cy, cz, f.state(water));
                }
                let (key, i) = dwell_world::currents::current_key(f, x, z);
                let mut cells = world
                    .currents
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| Box::new([[0.0; 2]; dwell_world::currents::CA]));
                cells[i] = [0.0, current];
                world.currents.set(key, Some(cells));
            }
        }
        let mut physics = Physics::new(dwell_physics::PhysicsConfig::default());
        let mut felling = Felling::default();
        let cells: Vec<([i32; 3], StateId)> = (0..4)
            .map(|x| {
                (
                    [x, 0, 0],
                    f.state(with_property(log(), "axis", "x").unwrap()),
                )
            })
            .collect();
        let at = DVec3::from_array(f.point([-1.5, 40.0 * CELL_H, 0.5]));
        let i = felling.spawn_body(
            &mut physics,
            None,
            0,
            0,
            cells,
            at,
            DQuat::IDENTITY,
            DVec3::ZERO,
            DVec3::ZERO,
        );
        let body = felling.pieces[i].body;
        (world, physics, felling, body)
    }

    dwell_world::both_faces!(
        /// Owner, 2026-11-12: "trees they are floating in water should never settle, it causes
        /// them to block up rivers randomly instead of floating downstream". A natural trunk
        /// afloat in a 1 m/s river drifts downstream for 40 s (past `maxSeconds`' 30 s) and is
        /// never due to settle into blocks. Red before: due at 30 s, ~25 m down.
        fn a_trunk_afloat_drifts_downstream_and_never_settles(f: dwell_world::FaceFrame) {
            let (mut world, mut physics, mut felling, body) = trunk_in_a_river(f, 1.0);
            let start = f.point(physics.position(body).to_array());
            let dt = 1.0 / f64::from(dwell_protocol::SIM_HZ);
            for tick in 0..(60 * 40) {
                felling.float(&mut world, &mut physics);
                physics.step(dt);
                let due = felling.step(&mut physics);
                assert!(
                    due.is_empty(),
                    "due to settle afloat at {:.1} s",
                    f64::from(tick) / 60.0
                );
            }
            let end = f.point(physics.position(body).to_array());
            let down = end[2] - start[2];
            assert!(
                (25.0..41.0).contains(&down),
                "drifted {down:.1} m downstream in 40 s at 1 m/s"
            );
            assert!(
                (end[1] - 20.0).abs() < 0.5,
                "afloat at the surface: {:.2}",
                end[1]
            );
        }
    );

    dwell_world::both_faces!(
        /// Owner, 2026-12-02: "make it so blocks that are part of a dynamic object that has a
        /// helm won't ever settle regardless of block type". Two natural bodies of planks at rest
        /// (a kind that settles), one with a helm: the plain one comes due to settle, the one
        /// with the helm never does. Red before: both due.
        fn a_body_holding_a_helm_never_settles_whatever_its_kind(f: dwell_world::FaceFrame) {
            let mut physics = Physics::new(dwell_physics::PhysicsConfig::default());
            let mut felling = Felling::default();
            let planks = f.state(dwell_blocks::require("dwell:planks"));
            let helm = f.state(dwell_blocks::require("dwell:helm"));
            let mut spawn = |x: f64, cells: Vec<([i32; 3], StateId)>| {
                let at = DVec3::from_array(f.point([x, 20.0, 0.5]));
                let i = felling.spawn_body(
                    &mut physics,
                    None,
                    0,
                    0,
                    cells,
                    at,
                    DQuat::IDENTITY,
                    DVec3::ZERO,
                    DVec3::ZERO,
                );
                felling.pieces[i].dry = u32::MAX; // out of the water: may settle
                felling.pieces[i].id
            };
            let plain = spawn(0.5, vec![([0, 0, 0], planks), ([1, 0, 0], planks)]);
            let kept = spawn(40.5, vec![([0, 0, 0], planks), ([1, 0, 0], helm)]);
            assert!(!felling.pieces[0].kept() && felling.pieces[1].kept());
            let mut due_ids = Vec::new();
            let r = felling.rules;
            for _ in 0..r.sleep_ticks.max(r.max_ticks) + 2 * r.settle_every_ticks.max(1) {
                for i in felling.step(&mut physics) {
                    due_ids.push(felling.pieces[i].id);
                }
            }
            assert!(due_ids.contains(&plain), "the plain body settles");
            assert!(!due_ids.contains(&kept), "the helm's never: {due_ids:?}");
        }
    );

    /// A 1 m log falling at `speed` m/s onto a standing player's head (capsule 0.3 m round,
    /// 1.8 m tall, centre 0.9 m up): what it hurts, twice over (a piece hurts each player once).
    type Hits = Vec<(u64, i32)>;

    fn struck(speed: f64) -> (Hits, Hits) {
        let mut physics = Physics::default();
        let mut f = Felling::default();
        let head = 1.8;
        let at = DVec3::new(0.0, head + 0.25 + 0.01, 0.0);
        let cells = [([0, 0, 0], log()), ([0, 1, 0], log())];
        let boxes: Vec<PieceCell> = cells
            .iter()
            .map(|&(o, _)| PieceCell {
                center: offset_m(o),
                half: DVec3::new(0.5, 0.25, 0.5),
                mass: 300.0,
                collide: Collide::All,
                hull: None,
                joined: 0,
            })
            .collect();
        let body = physics.add_piece(at, &boxes, true);
        physics.set_velocity(body, DVec3::new(0.0, -speed, 0.0));
        f.pieces.push(Falling {
            id: 1,
            body,
            cells: cells.to_vec(),
            carriers: 2,
            kind: 0,
            settles: 0,
            still: 0,
            rest: None,
            age: 0,
            hurt: Vec::new(),
            held: false,
            pushed: 0,
            anchored: false,
            afloat: false,
            dry: u32::MAX,
            reach: 1.0,
        });
        let player = PlayerBody {
            key: 7,
            center: DVec3::new(0.2, 0.9, 0.1),
            radius: 0.3,
            half_cylinder: 0.6,
            velocity: DVec3::ZERO,
        };
        let first = f.hits(&physics, &[player]);
        (first, f.hits(&physics, &[player]))
    }

    #[test]
    fn a_log_falling_fast_on_a_player_hurts_once_and_a_slow_one_not() {
        let r = FellingRules::default();
        let (first, again) = struck(10.0);
        let points = ((10.0 - r.hit_speed) * r.hit_damage_per_speed).round() as i32;
        assert_eq!(first, vec![(7, points)]);
        assert!(again.is_empty(), "hurt once: {again:?}");
        assert!(struck(r.hit_speed * 0.5).0.is_empty());
        // Moving away from the player: no hit, however fast.
        assert!(struck(-10.0).0.is_empty());
    }

    #[test]
    fn the_tunables_come_from_the_data_file() {
        // shared/physics/felling.json, in ticks at 60 Hz.
        let r = FellingRules::default();
        assert_eq!(r.sleep_ticks, (FELLING.sleep_seconds * 60.0).round() as u32);
        assert_eq!(r.max_ticks, (FELLING.max_seconds * 60.0).round() as u32);
        assert_eq!(r.support.rider_reach, FELLING.rider_reach);
        assert_eq!(r.hold_speed, FELLING.hold_speed);
    }

    dwell_world::both_faces!(
        /// Two trunks felled side by side, one settled a row (½ m) higher than the other (owner,
        /// 2026-11-10: "an upward facing half ring stacked on a downward facing half ring"; BUGS.md
        /// #63): each lying log is two ½ m cells, its lower and upper half, and they must draw one
        /// octagon centred on the log. The higher log's lower half used to join the lower log's
        /// upper half beside it, squaring their corners, so the rings broke into offset halves. A
        /// third trunk settled level with the first still joins it, full width.
        fn trunks_settled_side_by_side_a_row_apart_keep_whole_octagons(f: dwell_world::FaceFrame) {
            use dwell_blocks::octagon::{face_index, joined_mask, outline};
            let tipped = {
                let a = DQuat::from_rotation_z(-std::f64::consts::FRAC_PI_2);
                if f.is_b() {
                    DQuat::from_xyzw(-a.x, a.y, -a.z, a.w)
                } else {
                    a
                }
            };
            let trunk: Vec<([i32; 3], StateId)> = (0..6)
                .map(|y| ([0, if f.is_b() { -y } else { y }, 0], f.state(log())))
                .collect();
            let mut world = std::collections::HashMap::new();
            // At z 3 on rows 40-41; at z 4 a row higher (41-42, the odd ½ m); at z 2 level with z 3.
            for (oy, z) in [(20.25, 3.5), (20.75, 4.5), (20.25, 2.5)] {
                let origin = DVec3::from_array(f.point([10.5, oy, z]));
                for (c, m) in resample(&trunk, origin, tipped).1 {
                    world.insert(c, m);
                }
            }
            assert_eq!(world.len(), 18, "three trunks of six cells");
            let section = dwell_blocks::octagon::section_of(log())
                .expect("a log's section")
                .0;
            for (&c, &m) in &world {
                assert_eq!(info(m).axis, Axis::X, "lying along x: {c:?}");
                let at = |o: [i32; 3]| {
                    *world
                        .get(&[c[0] + o[0], c[1] + o[1], c[2] + o[2]])
                        .unwrap_or(&M.air)
                };
                let joined = joined_mask(m, &at);
                let local = f.cell(c);
                // Its partner, the log's other half: above it face-locally from the lower row.
                let lower = if local[2] == 4 { 41 } else { 40 };
                let partner_up = local[1] == lower;
                let partner_face = face_index(1, partner_up != f.is_b());
                assert_ne!(
                    joined & (1 << partner_face),
                    0,
                    "joins its other half: {local:?}"
                );
                // Never squared toward the offset log at z 4 (or, from it, toward z 3).
                let toward_offset = match local[2] {
                    3 => Some(face_index(2, true)),
                    4 => Some(face_index(2, false)),
                    _ => None,
                };
                if let Some(face) = toward_offset {
                    assert_eq!(
                        joined & (1 << face),
                        0,
                        "a half squared against the offset log's other half: {local:?}"
                    );
                }
                // The level neighbours (z 2 and z 3) still join, full width.
                if local[2] == 2 {
                    assert_ne!(joined & (1 << face_index(2, true)), 0, "level logs join");
                }
                // The z 4 log stands alone: each half is half an octagon (two corners cut, two
                // squared at its partner): six points.
                if local[2] == 4 {
                    let n = outline(f64::from(section.chamfer), 0, joined, [1.0, CELL_H, 1.0]);
                    assert_eq!(n.len(), 6, "half an octagon: {local:?}");
                }
            }
        }
    );
}
