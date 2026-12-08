//! The physics player controller (PLAYER_CONTROLLER.md): the PPC's Quantum systems on the voxel
//! grid. Each player is a dynamic capsule driven by velocity layers; the ordered passes below run
//! for every player before the physics step. Transcendental functions come from `libm`, so native
//! and WASM builds agree bit for bit.

use dwell_blocks::{Facing, VoxelShape, info, shape::solid_span_at};
use dwell_world::{
    CELL_H, ChunkCoord, FaceFrame, MIDPLANE_M, VoxelWorld, centre_of_cell, chunk_distance,
    chunk_of_pos, m_of_row, mirror_y, row_of_m, rows_for_m,
};
use rapier3d_f64::prelude::*;

use crate::config::{ImpactMeasure, ImpactSurfaces, PlayerControllerConfig};
use crate::frame::{FaceQuery, Frame};
use crate::physics::{BodyHandle, DVec3, Layer, Physics, Vec3, groups};
use crate::query::{Capsule, GroundRef, ProbeHit, VoxelQuery};
use crate::terrain::TerrainCollision;
pub use dwell_protocol::vitals::{Activity, VITALS, Vitals, VitalsRules};

const DT: f32 = PlayerControllerConfig::dt();
const RAD_TO_DEG: f32 = 180.0 / std::f32::consts::PI;
const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;

// Constants from the PPC Quantum systems.
const RING_RAYS: usize = 16;
const RISING_MARGIN: f32 = 0.10;
const WALL_MIN_ANGLE: f32 = 45.0;
const INPUT_DEADZONE: f32 = 0.10;
const REVERSE_DOT: f32 = -0.10;
const MIN_DIRECTION: f32 = 0.01;
/// How often far terrain collision unloads, and within how many chunks of a player it is kept.
const RETAIN_EVERY_TICKS: u32 = 64;
const RETAIN_CHUNKS: i32 = 2;
const MIN_STEP: f32 = 0.01;
/// The step-up's face rays: this many each side of the move over the front half circle.
const STEP_ARC_RAYS: i32 = 3;
/// How far beyond the capsule and the tick's travel the face rays reach.
const STEP_FACE_REACH: f32 = 0.1;
/// The least part of the move into a face (cos 87°) that steps up onto it.
const STEP_MIN_INTO: f32 = 0.05;
/// A face within this of the capsule after the tick's travel is run into.
const STEP_CONTACT_SKIN: f32 = 0.005;
/// The step's top is read from this far above the highest step.
const STEP_TOP_CLEARANCE: f32 = 0.05;
/// After a step-up the ground ring finds the step within this of the feet.
const STEP_LANDING_TOLERANCE: f32 = 0.03;
/// At a step's outside corner the step-up shifts the player up to this far (m) toward the step's
/// top, in this many tries.
const STEP_CORNER_SHIFT: f32 = 0.12;
const STEP_CORNER_SHIFTS: i32 = 6;
/// The ground at a step's foot is read this far (m) in front of its face.
const STEP_FOOT_OFFSET: f32 = 0.02;
/// Two step directions closer than this (cos 10°) are one.
const STEP_SAME_DIRECTION: f32 = 0.985;
const LAUNCH_THRESHOLD: f32 = 0.10;
/// A contact whose normal's horizontal part is longer than this is a wall a rising slide launches
/// up (§6.11): steeper than ~64°, so a 45° ramp's face is not one.
const WALL_LAUNCH_MIN_FLAT: f32 = 0.9;
/// …when it faces the slide's travel at least this much (cos ~45°).
const WALL_LAUNCH_FACING: f32 = 0.7;
/// …and the slide rose at least this fast (m/s) last tick: a slide on flat ground into a wall stops.
const WALL_LAUNCH_MIN_RISE: f32 = 0.5;
/// Dwell: during step_grace.
const STEP_LAUNCH_THRESHOLD: f32 = 1.5;
/// Dwell: on a dynamic body underfoot (a raft afloat), the deviation a launch must exceed (m/s).
/// The player's weight presses such ground down and the contact hands back a little upward speed
/// (~0.12 m/s), which is no launch (owner, 2026-11-02: on a floating raft the player was never
/// grounded and its animations twitched); a real one (knockback, an explosion) is metres a second.
const DYNAMIC_GROUND_LAUNCH_THRESHOLD: f32 = 0.5;
const STEP_GRACE_TICKS: u8 = 6;
/// The vertical pass's `step_grace` on the tick after a step-up: then the ground snap holds the
/// step's height while the player moves on over the edge (the probe ran before the move).
const STEP_HOLD: u8 = STEP_GRACE_TICKS - 2;
const ABSORB_THRESHOLD: f32 = 0.01;
const MOVING_SPEED: f32 = 0.10;
const CROUCH_SKIN: f32 = 0.02;
/// Slightly inside touching distance (PPCClimbSystem).
const LADDER_INSET: f32 = 0.10;
/// A voxel ladder is a thin plate on the cell's back face (§6.3).
const LADDER_PLATE_HALF_DEPTH: f32 = 0.05;
/// Climbable region above a column's top cell.
const LADDER_TOP_REACH: f32 = 0.6;
/// How far past the midplane (m) a body has to be before the face switches.
const FACE_HYSTERESIS: f64 = 0.05;
const MAX_CONTACTS: usize = 8;
/// Two contacts whose normals are this close (cosine) are the same contact (§6.10): a contact
/// sustained over ticks, or crossing from one collider to the next along a flat surface, counts
/// as one impact.
const SAME_CONTACT_DOT: f64 = 0.95;
/// A contact whose normal's face-local up exceeds this faces up: the ground layer's while the
/// player was grounded, not an impact (§6.10).
const FLOOR_MIN_UP: f32 = 0.1;
/// Dwell: in the air, a contact whose face-local normal rises more than this is a ledge's edge the
/// body rolls over (it keeps the input's push into it); flatter, a wall (it takes what it stops).
const AIR_LEDGE_MIN_UP: f32 = 0.01;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Walking,
    Running,
    Crouching,
    Sliding,
    Jumping,
    Falling,
    Climbing,
    Swimming,
    Flying,
}

/// One tick of input. Buttons are held state; presses are detected in-sim.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    /// x = right, y = forward, camera-relative, |move| ≤ 1.
    pub move_x: f32,
    pub move_y: f32,
    /// Degrees; 0 = +Z, 90 = +X (right-handed: right of +Z is −X).
    pub look_yaw: f32,
    /// Degrees; positive = up.
    pub look_pitch: f32,
    pub jump: bool,
    pub run: bool,
    pub crouch: bool,
    /// ◆ Creative flight: held while the flight mode is on.
    pub fly: bool,
    /// ◆ Flight speed level (the speed slider): a true minimum speed.
    pub fly_speed: u8,
}

/// 2^(level / 2), level capped at `FLY_SPEED_MAX_LEVEL`: exact in f32.
pub fn fly_speed_factor(level: u8) -> f32 {
    let l = i32::from(level).min(dwell_protocol::players::FLY_SPEED_MAX_LEVEL as i32);
    libm::ldexpf(if l & 1 != 0 { 2.0f32.sqrt() } else { 1.0 }, l >> 1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundInfo {
    /// THE grounded flag every pass uses.
    pub grounded: bool,
    pub was_grounded: bool,
    pub normal: Vec3,
    /// Degrees.
    pub slope_angle: f32,
    /// The ground under the capsule's centre (the centre ray's hit, else `normal`) and its angle
    /// (degrees): what slides (§6.8).
    pub under_normal: Vec3,
    pub under_angle: f32,
    /// Capsule bottom → ground.
    pub gap: f32,
    pub ground: GroundRef,
    pub ceiling_blocked: bool,
    pub touching_wall: bool,
    pub wall_normal: Vec3,
}

impl Default for GroundInfo {
    fn default() -> Self {
        Self {
            grounded: false,
            was_grounded: false,
            normal: Vec3::Y,
            slope_angle: 0.0,
            under_normal: Vec3::Y,
            under_angle: 0.0,
            gap: 0.0,
            ground: GroundRef::None,
            ceiling_blocked: false,
            touching_wall: false,
            wall_normal: Vec3::ZERO,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HorizontalLayer {
    /// Player-driven.
    pub current: Vec3,
    /// Absorbed external velocity, decaying.
    pub external: Vec3,
    /// This tick's output (read back next tick).
    pub contribution: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VerticalLayer {
    pub accumulated_y: f32,
    pub platform_y: f32,
    pub last_platform_y: f32,
    pub target_y: f32,
    /// Ticks after a step-up during which small upward deviations are not launches.
    pub step_grace: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JumpState {
    pub buffer_ticks: u16,
    pub coyote_ticks: u16,
    pub jumping: bool,
    pub jumped_this_tick: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClimbState {
    pub climbing: bool,
    /// A cell of the ladder being climbed.
    pub ladder: Cell,
    pub velocity: Vec3,
    pub has_released: bool,
    /// The column let go of; not re-grabbed until the capsule leaves it.
    pub released: Cell,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SwimState {
    pub swimming: bool,
    pub submerged: f32,
    pub velocity: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlyState {
    pub flying: bool,
    pub velocity: Vec3,
}

/// ◆ The sprint slide (§6.9). Resumable: both fields are on the wire (`ControllerState`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SprintSlideState {
    pub active: bool,
    /// Ticks until another slide may start.
    pub cooldown_ticks: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlatformState {
    /// What the ground probe sees (tracked even while airborne).
    pub ground: GroundRef,
    /// Velocity of that ground under the player.
    pub ground_velocity: Vec3,
    /// `ground_velocity` while grounded (the carry), else 0.
    pub base_velocity: Vec3,
    /// Degrees this tick, for the camera.
    pub yaw_delta: f32,
}

/// Events raised during a tick (bits of `PlayerController::events`).
pub mod events {
    pub const JUMPED: u32 = 1 << 0;
    /// Grounded again after the air. Its hit, if any, is this tick's `IMPACTED`.
    pub const LANDED: u32 = 1 << 1;
    pub const CROUCH_CHANGED: u32 = 1 << 2;
    pub const CLIMB_STARTED: u32 = 1 << 3;
    pub const CLIMB_ENDED: u32 = 1 << 4;
    pub const SWIM_STARTED: u32 = 1 << 5;
    pub const SWIM_ENDED: u32 = 1 << 6;
    pub const FLY_STARTED: u32 = 1 << 7;
    pub const FLY_ENDED: u32 = 1 << 8;
    /// The sprint slide (§6.9).
    pub const SPRINT_SLIDE_STARTED: u32 = 1 << 9;
    pub const SPRINT_SLIDE_ENDED: u32 = 1 << 10;
    /// A hit (§6.10): a new contact, a landing or a ceiling met at speed into its surface.
    /// Payload: `impact_speed`, `impact_normal`.
    pub const IMPACTED: u32 = 1 << 11;
}

/// Complete controller state: a plain value, copied into history buffers and snapshots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerController {
    pub input: Input,
    pub previous_input: Input,
    pub state: State,
    pub ground: GroundInfo,
    pub horizontal: HorizontalLayer,
    pub vertical: VerticalLayer,
    pub jump: JumpState,
    pub crouching: bool,
    pub climb: ClimbState,
    pub swim: SwimState,
    pub fly: FlyState,
    pub sprint_slide: SprintSlideState,
    pub platform: PlatformState,
    pub target_velocity: Vec3,
    /// The face frame the layers' vertical quantities are in.
    pub face: FaceFrame,
    pub events: u32,
    /// This tick's `IMPACTED` hit (§6.10): the largest `max(0, −v · n)` over its new contacts, with
    /// `v` the body's velocity going into the physics step and `n` the surface's normal (m/s).
    pub impact_speed: f32,
    /// That hit's surface normal (face-local, out of the surface toward the player).
    pub impact_normal: Vec3,
    /// The body last pushed, kept for a few ticks after its contact is lost (`step_push`).
    pub push: PushGrace,
    /// ◆ Stamina and oxygen (§6.13, ADR 0069), stepped by `step_vitals` under the world's
    /// [`Players::set_vitals`] rules. Not on the wire's `ControllerState`: a replay keeps the
    /// predicted value, and the server's `Vitals` message corrects it.
    pub vitals: Vitals,
    /// ◆ At a ship's helm (docs/CANNONS.md C5): the move input steers the ship (`steer`), not the
    /// player, who stands still on its deck; jump leaves the helm. On the wire's `ControllerState`
    /// (`slide_flags::HELM`), so a replay and the server agree.
    pub helm: bool,
    /// This tick's move input at the helm, as given (x right, y forward): the server steers by it.
    pub steer: [f32; 2],
}

/// How many ticks a push outlasts its contact (`Players::step_push`).
pub const PUSH_GRACE_TICKS: u8 = 4;

/// The body a player pushed last ([`PlayerController::push`]): its push direction (face-local,
/// flat) and the ticks it is still pushed without a contact.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PushGrace {
    pub body: Option<BodyHandle>,
    pub dir: Vec3,
    pub ticks: u8,
}

impl Default for PlayerController {
    fn default() -> Self {
        Self {
            input: Input::default(),
            previous_input: Input::default(),
            state: State::Idle,
            ground: GroundInfo::default(),
            horizontal: HorizontalLayer::default(),
            vertical: VerticalLayer::default(),
            jump: JumpState::default(),
            crouching: false,
            climb: ClimbState::default(),
            swim: SwimState::default(),
            fly: FlyState::default(),
            sprint_slide: SprintSlideState::default(),
            helm: false,
            steer: [0.0; 2],
            platform: PlatformState::default(),
            target_velocity: Vec3::ZERO,
            face: FaceFrame::A,
            events: 0,
            impact_speed: 0.0,
            impact_normal: Vec3::ZERO,
            push: PushGrace::default(),
            vitals: Vitals::default(),
        }
    }
}

impl PlayerController {
    pub fn jump_pressed(&self) -> bool {
        self.input.jump && !self.previous_input.jump
    }
    pub fn crouch_pressed(&self) -> bool {
        self.input.crouch && !self.previous_input.crouch
    }
    pub fn exclusive(&self) -> bool {
        self.climb.climbing || self.swim.swimming || self.fly.flying
    }
    /// On ground steeper than `min_angle` (°), and not climbing, swimming or flying: the slide
    /// layer moves the player (§6.8). Derived from this tick's probe and the resumable flags, so it
    /// needs no state of its own on the wire. Another player's head (a capsule's round top) is not
    /// a slope.
    pub fn sliding(&self, min_angle: f32) -> bool {
        !self.exclusive()
            && self.ground.grounded
            && self.ground.under_angle > min_angle
            && !matches!(self.ground.ground, GroundRef::Player(_))
    }
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn move_towards(current: Vec3, target: Vec3, max_delta: f32) -> Vec3 {
    let delta = target - current;
    let length = delta.length();
    if length <= max_delta || length == 0.0 {
        return target;
    }
    current + delta * (max_delta / length)
}

/// The air's walking rule (◆ Dwell, PLAYER_CONTROLLER.md §6.13, owner 2026-11-06): input pushes
/// `step` m/s a tick along `wish` (a unit vector), and the result is no faster than `target` or the
/// speed `v` already had, whichever is more. Under the target it speeds the body up to it; at or
/// past it, it only turns the velocity toward the input (at `step ÷ |v|` radians a tick), never
/// speeding it up, so no direction of input (strafing) builds speed past the target: the cap is on
/// the velocity's length, not its part along the input. Only pushing against the motion slows it.
pub fn accelerate(v: Vec3, wish: Vec3, target: f32, step: f32) -> Vec3 {
    clamp_length(v + wish * step.max(0.0), target.max(v.length()))
}

fn clamp_length(v: Vec3, max: f32) -> Vec3 {
    let length = v.length();
    if length > max && length > 0.0 {
        v * (max / length)
    } else {
        v
    }
}

fn safe_normalized(v: Vec3) -> Vec3 {
    let length = v.length();
    if length > 0.0 { v / length } else { Vec3::ZERO }
}

fn normalized(v: Vec3) -> Vec3 {
    v / v.length()
}

fn slope_angle(normal: Vec3) -> f32 {
    libm::acosf(normal.y.clamp(-1.0, 1.0)) * RAD_TO_DEG
}

fn ring() -> [Vec3; RING_RAYS] {
    std::array::from_fn(|i| {
        let angle = i as f32 * (2.0 * std::f32::consts::PI / RING_RAYS as f32);
        Vec3::new(libm::cosf(angle), 0.0, libm::sinf(angle))
    })
}

fn facing_vector(f: Facing) -> Vec3 {
    match f {
        Facing::North => Vec3::new(0.0, 0.0, -1.0),
        Facing::East => Vec3::new(1.0, 0.0, 0.0),
        Facing::South => Vec3::new(0.0, 0.0, 1.0),
        Facing::West => Vec3::new(-1.0, 0.0, 0.0),
        Facing::None | Facing::Up | Facing::Down => Vec3::new(0.0, 0.0, 1.0),
    }
}

/// Dwell's world is right-handed with Y up: facing +Z (yaw 0), right is −X.
pub fn camera_right(yaw_degrees: f32) -> Vec3 {
    let yaw = yaw_degrees * DEG_TO_RAD;
    Vec3::new(-libm::cosf(yaw), 0.0, libm::sinf(yaw))
}

/// Move input as a horizontal, camera-relative world direction (length ≤ 1).
pub fn move_direction(input: &Input) -> Vec3 {
    let yaw = input.look_yaw * DEG_TO_RAD;
    let forward = Vec3::new(libm::sinf(yaw), 0.0, libm::cosf(yaw));
    forward * input.move_y + camera_right(input.look_yaw) * input.move_x
}

/// Creative flight's wish direction (face-local, length ≤ 1; PLAYER_CONTROLLER.md §6.7): with
/// `follow_pitch` forward goes where the camera looks, up or down with its pitch, so a player
/// aiming at the moon and holding forward flies at it (BUGS.md #155); without, forward is level
/// along the yaw. Jump rises and crouch sinks on top, the vertical held to the speed.
pub fn fly_direction(input: &Input, follow_pitch: bool) -> Vec3 {
    let mut d = move_direction(input);
    let pitch = if follow_pitch {
        input.look_pitch * DEG_TO_RAD
    } else {
        0.0
    };
    let (sin_p, cos_p) = (libm::sinf(pitch), libm::cosf(pitch));
    let yaw = input.look_yaw * DEG_TO_RAD;
    let forward = Vec3::new(libm::sinf(yaw), 0.0, libm::cosf(yaw));
    // The forward share of the level move tilts with the pitch; the strafe stays level.
    let along = forward * input.move_y;
    d = d - along + along * cos_p;
    let rise = f32::from(u8::from(input.jump)) - f32::from(u8::from(input.crouch));
    d.y = (input.move_y * sin_p + rise).clamp(-1.0, 1.0);
    d
}

pub type PlayerHandle = u32;

struct Player {
    c: PlayerController,
    pending: Input,
    cfg: PlayerControllerConfig,
    body: BodyHandle,
    collider: ColliderHandle,
    /// Push-out normals (toward the player, world) of the body's contacts in the last step.
    contacts: Vec<DVec3>,
    /// The Tier 1 bodies touched in the last step, with the push-out normal toward the player.
    tier1: Vec<(BodyHandle, DVec3)>,
    /// Upward velocity the contacts gave the body by deflecting last tick's horizontal drive.
    drive_lift: f32,
    /// The body's velocity (world) going into the physics step: what the controller set, plus
    /// any instant change (knockback) after it. What its contacts in that step were hit at.
    pre_step: Vec3,
    /// Last tick's contact normals (world): a contact among them is not a new hit (§6.10).
    touched: Vec<DVec3>,
    /// This tick a slide rising up the ground met a wall ahead (§6.11): the speed (m/s) it goes on
    /// at straight up, set by the horizontal layer and taken by the vertical one. 0 for none.
    wall_launch: f32,
    /// The air's density where the player is (kg/m³, PLAYER_CONTROLLER.md §6.15): the config's (the
    /// home world's) until a grid gives its own ([`Players::set_air_density`]; the moon none).
    air_density: f32,
    /// The grid's surface gravity × the config's (MOON_WORLD.md §7: the moon's ⅙):
    /// [`Players::set_gravity_scale`]. The take-off speeds are kept, so a jump goes 1/scale as high.
    gravity_scale: f32,
    /// The far-flight speed (m/s) the server gives a flier far from every grid
    /// ([`Players::set_far_fly_speed`]): flight is at least this fast. 0 near the ground.
    far_fly_speed: f32,
}

impl Player {
    /// The config under this player's gravity: gravity × the scale, the jump height ÷ it, so the
    /// take-off speed is the config's (the same bits at scale 1).
    fn scaled_cfg(&self) -> PlayerControllerConfig {
        let mut c = self.cfg;
        c.air.density = self.air_density;
        if self.gravity_scale != 1.0 {
            c.body.gravity *= self.gravity_scale;
            c.jump.height /= self.gravity_scale;
        }
        c
    }
}

/// Ladder frame: facing axis and plate centre of the ladder in a cell.
struct LadderFrame {
    facing: Vec3,
    plate: DVec3,
}

/// The friction coefficient under a Tier 1 body resting on something (the terrain or another
/// body), or 0 when nothing is under it (afloat, in the air): rays a little down from its bottom
/// face's centre and corners (face-local), the coefficient as rapier combines the two colliders'
/// (their average). The push ([`Players::step_push`]) must beat it.
pub fn ground_friction(
    world: &mut VoxelWorld,
    physics: &Physics,
    frame: Frame,
    body: BodyHandle,
) -> f64 {
    const REACH: f64 = 0.05; // m below the bottom face
    const INSET: f64 = 0.1;
    let Some((lo, hi)) = physics.aabb(body) else {
        return 0.0;
    };
    let (a, b) = (frame.p(lo), frame.p(hi));
    let (lo, hi) = (a.min(b), a.max(b));
    let vq = VoxelQuery::new(world, physics);
    let q = FaceQuery { q: &vq, f: frame };
    let (x0, x1) = (lo.x + INSET, (hi.x - INSET).max(lo.x + INSET));
    let (z0, z1) = (lo.z + INSET, (hi.z - INSET).max(lo.z + INSET));
    let points = [
        ((x0 + x1) / 2.0, (z0 + z1) / 2.0),
        (x0, z0),
        (x0, z1),
        (x1, z0),
        (x1, z1),
    ];
    for (x, z) in points {
        let origin = DVec3::new(x, lo.y + REACH, z);
        let Some(hit) = q.cast_ray(origin, -Vec3::Y, (2.0 * REACH) as f32, Some(body), true) else {
            continue;
        };
        let other = match hit.ground {
            GroundRef::Terrain => crate::physics::TERRAIN_FRICTION,
            GroundRef::Tier1Body(_) => crate::physics::PIECE_FRICTION,
            GroundRef::None | GroundRef::Player(_) => continue,
        };
        return (crate::physics::PIECE_FRICTION + other) / 2.0;
    }
    0.0
}

fn frame_of(cell: Cell, material: dwell_blocks::StateId) -> LadderFrame {
    let facing = facing_vector(info(material).facing);
    let center = DVec3::from_array(centre_of_cell([cell.x, cell.y, cell.z]));
    LadderFrame {
        facing,
        plate: center - (facing * (0.5 - LADDER_PLATE_HALF_DEPTH)).as_dvec3(),
    }
}

/// Whether `capsule` comes within `reach` (m) of the front of the ladder plate in `cell` (state
/// `m`): its distance to the slab of the cell from the plate's back to `reach` past its front.
fn near_plate(capsule: &Capsule, cell: Cell, m: dwell_blocks::StateId, reach: f64) -> bool {
    let frame = frame_of(cell, m);
    let f = frame.facing.as_dvec3();
    let back = frame.plate - f * f64::from(LADDER_PLATE_HALF_DEPTH);
    let front = frame.plate + f * (f64::from(LADDER_PLATE_HALF_DEPTH) + reach);
    let corner = DVec3::from_array(dwell_world::pos_of_cell([cell.x, cell.y, cell.z]));
    let size = DVec3::from_array(dwell_world::CELL);
    let (mut lo, mut hi) = (corner, corner + size);
    for k in 0..3 {
        if f[k] != 0.0 {
            lo[k] = back[k].min(front[k]);
            hi[k] = back[k].max(front[k]);
        }
    }
    VoxelQuery::segment_box_distance(capsule, lo, hi) < capsule.radius
}

fn capsule_shape(cfg: &PlayerControllerConfig, crouching: bool) -> SharedShape {
    let r = cfg.body.radius;
    SharedShape::capsule_y(
        f64::from((cfg.half_height(crouching) - r).max(0.0)),
        f64::from(r),
    )
}

/// Runs the controller for a set of players in one physics world.
pub struct Players {
    players: Vec<Option<Player>>,
    terrain: Option<TerrainCollision>,
    /// The chunks a tick's reach builds may generate themselves (`set_reach_generates`).
    reach_generates: Option<usize>,
    /// Boxes (world metres) whose terrain collision other bodies need this tick (falling pieces,
    /// docs/FELLING.md): loaded with the players', and kept while asked for.
    terrain_boxes: Vec<(DVec3, DVec3)>,
    /// The most new terrain chunks built a tick for `terrain_boxes`.
    terrain_boxes_per_tick: usize,
    /// The most cells a tick puts in the collider besides those in the players' and boxes'
    /// reach (`TerrainCollision::catch_up`; `COLLISION_CELLS_PER_TICK` by default).
    collision_cells_per_tick: usize,
    /// The chunks built ahead of each player (`TerrainCollision::ahead_chunks`).
    collision_ahead: crate::terrain::CollisionAhead,
    ticks: u32,
    /// This tick's pushes: each body a player pushed, and the velocity it gave it (world, m/s).
    pushes: Vec<(BodyHandle, DVec3)>,
    ring: [Vec3; RING_RAYS],
    /// The world's stamina and oxygen rules (its mode's abilities, ADR 0069): off by default.
    vitals: VitalsRules,
    /// The gravity scale players spawn with ([`Players::set_spawn_gravity_scale`]): the space's
    /// surface gravity × the config's (1; the moon world's home ⅙).
    spawn_gravity_scale: f32,
}

impl Players {
    /// `terrain`: build voxel collision around players (off for worlds of bodies only).
    pub fn new(physics: &mut Physics, terrain: bool) -> Self {
        Self {
            players: Vec::new(),
            terrain: terrain.then(|| TerrainCollision::new(physics)),
            terrain_boxes: Vec::new(),
            reach_generates: None,
            terrain_boxes_per_tick: usize::MAX,
            collision_cells_per_tick: crate::terrain::COLLISION_CELLS_PER_TICK,
            collision_ahead: crate::terrain::CollisionAhead::default(),
            ticks: 0,
            pushes: Vec::new(),
            ring: ring(),
            vitals: VitalsRules::default(),
            spawn_gravity_scale: 1.0,
        }
    }

    /// The gravity scale players spawned from now on take (the space's: the moon world's home ⅙;
    /// owner, 2026-12-08: "Yes it should be moon gravity default").
    pub fn set_spawn_gravity_scale(&mut self, scale: f32) {
        self.spawn_gravity_scale = scale;
    }

    /// The world's stamina and oxygen rules (ADR 0069): the server's from its mode, the client's
    /// prediction from the mode it was told.
    pub fn set_vitals(&mut self, rules: VitalsRules) {
        self.vitals = rules;
    }
    pub fn vitals(&self) -> VitalsRules {
        self.vitals
    }

    pub fn terrain(&self) -> Option<&TerrainCollision> {
        self.terrain.as_ref()
    }

    /// A server's: the chunks a tick's reach builds may generate themselves (a chunk's build reads
    /// its neighbours, and a sprint's reach generated 9–12 in one tick, ~100 ms in the browser:
    /// priority 0, the owner's "the server never drops below 60fps"); the rest wait for its
    /// generation jobs, which bring them first (`take_terrain_wanting`). None: unbounded.
    pub fn set_reach_generates(&mut self, chunks: Option<usize>) {
        self.reach_generates = chunks;
    }

    /// The chunks the reach builds waited for since the last call (`TerrainCollision::take_wanting`).
    pub fn take_terrain_wanting(&mut self) -> Vec<dwell_world::ChunkCoord> {
        self.terrain
            .as_mut()
            .map_or(Vec::new(), |t| t.take_wanting())
    }

    /// The most cells a tick puts in the terrain collider outside every player's and box's reach
    /// (docs/BUGS.md #72: the client's prediction on a phone, where the server's 8192 were 8–10 ms
    /// of a tick at CPU 6×). The cells within reach go in at once whatever this is, so a player's
    /// contacts are the same; the rest only wait longer.
    pub fn set_collision_cells_per_tick(&mut self, cells: usize) {
        self.collision_cells_per_tick = cells;
    }

    /// How far ahead of each player its terrain collision is built, and how many chunks a tick
    /// (WORK_QUEUE item 16: the client's prediction on a phone builds fewer a tick). What is built
    /// ahead only arrives sooner: a player's contacts are the same.
    pub fn set_collision_ahead(&mut self, ahead: crate::terrain::CollisionAhead) {
        self.collision_ahead = ahead;
    }

    /// Spawns a player standing with its feet at `feet`, on the face that position lies on.
    pub fn spawn(
        &mut self,
        physics: &mut Physics,
        cfg: PlayerControllerConfig,
        feet: DVec3,
        yaw: f32,
    ) -> PlayerHandle {
        let handle = self
            .players
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.players.len()) as PlayerHandle;
        let mut c = PlayerController::default();
        c.input.look_yaw = yaw;
        // The home grid's frame (MOON_WORLD.md §2): the face of the side of its midplane.
        c.face = dwell_world::GridFrame::HOME.face_at(feet.to_array());
        let center = feet
            + DVec3::new(
                0.0,
                c.face.sign_f64() * f64::from(cfg.half_height(false)),
                0.0,
            );
        // Creative flight at its top speed is far faster than the engine's default limit.
        physics.raise_max_linear_velocity(f64::from(
            cfg.fly.speed * cfg.fly.run_factor * fly_speed_factor(u8::MAX) * 1.1,
        ));
        // Rotation locked, no physics gravity, frictionless, never sleeps; continuous collision so
        // fast flight cannot tunnel (§2, §6.7).
        let body = RigidBodyBuilder::dynamic()
            .translation(center)
            .lock_rotations()
            .gravity_scale(0.0)
            .linear_damping(0.0)
            .angular_damping(0.0)
            .can_sleep(false)
            .ccd_enabled(true)
            .user_data(u128::from(handle) + 1)
            .build();
        let body = physics.w.bodies.insert(body);
        let collider = ColliderBuilder::new(capsule_shape(&cfg, false))
            .contact_skin(crate::physics::PLAYER_WALL_SKIN)
            .mass(f64::from(cfg.body.mass))
            .friction(0.0)
            .friction_combine_rule(CoefficientCombineRule::Min)
            .restitution(0.0)
            .restitution_combine_rule(CoefficientCombineRule::Min)
            .collision_groups(groups(Layer::Character))
            // A piece pressing the player down grips them (`physics::PinchGrip`, §6.6).
            .active_hooks(ActiveHooks::MODIFY_SOLVER_CONTACTS)
            .build();
        let collider =
            physics
                .w
                .colliders
                .insert_with_parent(collider, body, &mut physics.w.bodies);
        let p = Player {
            c,
            pending: Input {
                look_yaw: yaw,
                ..Input::default()
            },
            cfg,
            body: BodyHandle(body),
            collider,
            contacts: Vec::new(),
            tier1: Vec::new(),
            drive_lift: 0.0,
            pre_step: Vec3::ZERO,
            touched: Vec::new(),
            wall_launch: 0.0,
            air_density: cfg.air.density,
            gravity_scale: self.spawn_gravity_scale,
            far_fly_speed: 0.0,
        };
        if handle as usize == self.players.len() {
            self.players.push(Some(p));
        } else {
            self.players[handle as usize] = Some(p);
        }
        handle
    }

    pub fn despawn(&mut self, physics: &mut Physics, h: PlayerHandle) {
        if let Some(p) = self.players.get_mut(h as usize).and_then(Option::take) {
            physics.remove_body(p.body);
        }
    }

    pub fn exists(&self, h: PlayerHandle) -> bool {
        self.players.get(h as usize).is_some_and(Option::is_some)
    }

    fn get(&self, h: PlayerHandle) -> &Player {
        self.players[h as usize].as_ref().expect("a live player")
    }
    fn get_mut(&mut self, h: PlayerHandle) -> &mut Player {
        self.players[h as usize].as_mut().expect("a live player")
    }

    pub fn set_input(&mut self, h: PlayerHandle, input: Input) {
        self.get_mut(h).pending = input;
    }
    pub fn controller(&self, h: PlayerHandle) -> &PlayerController {
        &self.get(h).c
    }
    pub fn controller_mut(&mut self, h: PlayerHandle) -> &mut PlayerController {
        &mut self.get_mut(h).c
    }
    pub fn config(&self, h: PlayerHandle) -> &PlayerControllerConfig {
        &self.get(h).cfg
    }
    pub fn body(&self, h: PlayerHandle) -> BodyHandle {
        self.get(h).body
    }
    /// The player whose body this is.
    pub fn player_of_body(&self, body: BodyHandle) -> Option<PlayerHandle> {
        self.players
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.body == body))
            .map(|i| i as PlayerHandle)
    }
    pub fn handles(&self) -> Vec<PlayerHandle> {
        (0..self.players.len() as PlayerHandle)
            .filter(|&h| self.exists(h))
            .collect()
    }

    /// Capsule centre (world).
    pub fn position(&self, physics: &Physics, h: PlayerHandle) -> DVec3 {
        physics.position(self.get(h).body)
    }
    pub fn velocity(&self, physics: &Physics, h: PlayerHandle) -> Vec3 {
        physics.velocity(self.get(h).body).as_vec3()
    }
    pub fn half_height(&self, h: PlayerHandle) -> f32 {
        let p = self.get(h);
        p.cfg.half_height(p.c.crouching)
    }
    /// World height of the feet (a face-B player's feet are above its head).
    pub fn feet(&self, physics: &Physics, h: PlayerHandle) -> f64 {
        self.position(physics, h).y - self.get(h).c.face.sign_f64() * f64::from(self.half_height(h))
    }
    pub fn head(&self, physics: &Physics, h: PlayerHandle) -> f64 {
        self.position(physics, h).y + self.get(h).c.face.sign_f64() * f64::from(self.half_height(h))
    }

    /// Restores a player's full state (controller + body), e.g. from a snapshot before replaying.
    pub fn restore(
        &mut self,
        physics: &mut Physics,
        h: PlayerHandle,
        state: &PlayerController,
        position: DVec3,
        velocity: Vec3,
    ) {
        let p = self.get_mut(h);
        p.c = *state;
        let crouching = state.crouching;
        Self::set_crouch_shape(physics, p, crouching);
        self.teleport(physics, h, position, velocity);
    }

    /// Moves the body.
    pub fn teleport(
        &mut self,
        physics: &mut Physics,
        h: PlayerHandle,
        position: DVec3,
        velocity: Vec3,
    ) {
        let p = self.get_mut(h);
        p.pre_step = velocity;
        let body = p.body;
        physics.set_position(body, position);
        physics.set_velocity(body, velocity.as_dvec3());
    }

    /// Puts the player on the face its body is on (mirroring the layers' vertical state, as a
    /// midplane crossing does); true when it changed. For a player moved into another grid's space
    /// (MOON_WORLD.md §7), whose face there is the side of that grid's midplane.
    pub fn settle_face(&mut self, physics: &Physics, h: PlayerHandle) -> bool {
        Self::update_face(physics, self.get_mut(h))
    }

    /// The player's gravity × the config's: its grid's surface gravity (MOON_WORLD.md §7, the
    /// moon's ⅙). Take-off speeds are kept, so a jump rises 1/scale as high and falls as long.
    pub fn set_gravity_scale(&mut self, h: PlayerHandle, scale: f32) {
        assert!(scale > 0.0 && scale.is_finite(), "gravity scale {scale}");
        self.get_mut(h).gravity_scale = scale;
    }
    /// Sets the air's density (kg/m³) where the player is (the grid's `airDensity`, §6.15).
    pub fn set_air_density(&mut self, h: PlayerHandle, density: f32) {
        self.get_mut(h).air_density = density;
    }
    /// The air's density (kg/m³) where the player is.
    pub fn air_density(&self, h: PlayerHandle) -> f32 {
        self.get(h).air_density
    }

    pub fn gravity_scale(&self, h: PlayerHandle) -> f32 {
        self.get(h).gravity_scale
    }

    /// The far-flight speed (m/s, MOON_WORLD.md §7): while flying, the player flies at least this
    /// fast (0: the slider's speed alone). The server sets it from the distance to the nearest grid.
    pub fn set_far_fly_speed(&mut self, physics: &mut Physics, h: PlayerHandle, speed: f32) {
        let speed = speed.max(0.0);
        if speed > 0.0 {
            physics.raise_max_linear_velocity(f64::from(speed) * 1.1);
        }
        self.get_mut(h).far_fly_speed = speed;
    }
    pub fn far_fly_speed(&self, h: PlayerHandle) -> f32 {
        self.get(h).far_fly_speed
    }

    /// Instant velocity change (knockback, explosions): absorbed next tick.
    pub fn add_velocity(&mut self, physics: &mut Physics, h: PlayerHandle, delta: Vec3) {
        let p = self.get_mut(h);
        p.pre_step += delta;
        let body = p.body;
        let v = physics.velocity(body).as_vec3() + delta;
        physics.set_velocity(body, v.as_dvec3());
    }

    /// Radial push with linear falloff and upward bias (PPC AddExplosion), for players in range.
    pub fn add_explosion(
        &mut self,
        physics: &mut Physics,
        center: DVec3,
        radius: f32,
        speed: f32,
        upward_bias: f32,
    ) {
        for h in self.handles() {
            let offset = (self.position(physics, h) - center).as_vec3();
            let distance = offset.length();
            if distance > radius {
                continue;
            }
            let up = Frame {
                face: self.get(h).c.face,
            }
            .world_up();
            let direction = if distance > 1e-3 {
                offset / distance
            } else {
                up
            };
            let falloff = 1.0 - distance / radius;
            self.add_velocity(
                physics,
                h,
                (direction + up * upward_bias) * (speed * falloff),
            );
        }
    }

    fn set_crouch_shape(physics: &mut Physics, p: &mut Player, crouching: bool) {
        p.c.crouching = crouching;
        if let Some(c) = physics.w.colliders.get_mut(p.collider) {
            c.set_shape(capsule_shape(&p.cfg, crouching));
        }
    }

    // --- the face-local frame -----------------------------------------------------------------

    fn frame(p: &Player) -> Frame {
        Frame { face: p.c.face }
    }
    fn pos(physics: &Physics, p: &Player) -> DVec3 {
        Self::frame(p).p(physics.position(p.body))
    }
    fn vel(physics: &Physics, p: &Player) -> Vec3 {
        Self::frame(p).v(physics.velocity(p.body).as_vec3())
    }
    fn set_pos(physics: &mut Physics, p: &Player, local: DVec3) {
        physics.set_position(p.body, Self::frame(p).p(local));
    }
    fn set_vel(physics: &mut Physics, p: &Player, local: Vec3) {
        physics.set_velocity(p.body, Self::frame(p).v(local).as_dvec3());
    }

    /// Switches the face (mirroring the layers' vertical state) once the body is across; true when
    /// it did.
    fn update_face(physics: &Physics, p: &mut Player) -> bool {
        let c = &mut p.c;
        // How far the body is past the midplane toward its face's up (negative: across it).
        let over = c.face.y(physics.position(p.body).y) - MIDPLANE_M;
        let face = if over < -FACE_HYSTERESIS {
            c.face.other()
        } else {
            c.face
        };
        if face == c.face {
            return false;
        }
        c.vertical.accumulated_y = -c.vertical.accumulated_y;
        c.vertical.platform_y = -c.vertical.platform_y;
        c.vertical.last_platform_y = -c.vertical.last_platform_y;
        c.vertical.target_y = -c.vertical.target_y;
        c.platform.ground_velocity.y = -c.platform.ground_velocity.y;
        c.platform.base_velocity.y = -c.platform.base_velocity.y;
        c.climb.velocity.y = -c.climb.velocity.y;
        c.swim.velocity.y = -c.swim.velocity.y;
        c.fly.velocity.y = -c.fly.velocity.y;
        c.target_velocity.y = -c.target_velocity.y;
        c.climb.ladder.y = mirror_y(c.climb.ladder.y);
        c.climb.released.y = mirror_y(c.climb.released.y);
        c.face = face;
        true
    }

    // --- the pipeline ---------------------------------------------------------------------------

    /// The boxes (world metres) whose terrain collision other bodies need from the next tick on
    /// (each falling piece's, docs/FELLING.md): loaded with the players' and kept while they are
    /// asked for, so a piece far from every player still meets the ground. At most `per_tick`
    /// new chunks a tick are built for them, nearest their box's centre first, so a long piece's
    /// ground loads over a few ticks rather than stalling one.
    pub fn set_terrain_boxes(&mut self, boxes: Vec<(DVec3, DVec3)>, per_tick: u32) {
        self.terrain_boxes = boxes;
        self.terrain_boxes_per_tick = per_tick as usize;
    }

    /// Runs the pipeline (§4) for every player. Call before the physics step.
    pub fn tick(&mut self, world: &mut VoxelWorld, physics: &mut Physics) {
        self.tick_terrain(world, physics);
        self.tick_controllers(world, physics);
    }

    /// The tick's terrain collision ([`Players::tick`]'s first part): the chunks round the
    /// players and the boxes asked for loaded, the far ones dropped, the changed ones rebuilt.
    pub fn tick_terrain(&mut self, world: &mut VoxelWorld, physics: &mut Physics) {
        if let Some(terrain) = &mut self.terrain {
            // A server's reach builds generate at most a few chunks a tick themselves; the rest
            // wait for its generation jobs (priority 0). Without jobs (tests, tools): unbounded.
            terrain.set_force_budget(self.reach_generates.unwrap_or(usize::MAX));
            terrain.ensure_boxes_within(
                physics,
                world,
                &self.terrain_boxes,
                self.terrain_boxes_per_tick,
            );
            let mut ahead: Vec<ChunkCoord> = Vec::new();
            for p in self.players.iter().flatten() {
                let pos = physics.position(p.body);
                // Capped: fast flight must not ask for kilometres of collision.
                let velocity = physics.velocity(p.body);
                let speed = velocity.length() as f32;
                let reach = f64::from(3.0 + (speed * DT * 2.0).min(64.0));
                terrain.ensure_box(
                    physics,
                    world,
                    pos - DVec3::splat(reach),
                    pos + DVec3::splat(reach),
                );
                // The chunks it is heading into, built a few a tick before the reach gets there
                // (WORK_QUEUE item 16: a newly reached chunk's build was the tick's worst cost).
                // A player standing (or nearly) has its reach's chunks: nothing to build ahead,
                // and the collider's cells go in in the fixed order, as without the look-ahead.
                if self.collision_ahead.chunks_per_tick > 0
                    && speed >= self.collision_ahead.min_speed
                {
                    let mine = TerrainCollision::ahead_chunks(
                        &self.collision_ahead,
                        pos,
                        velocity,
                        reach,
                        RETAIN_CHUNKS,
                    );
                    terrain.ensure_ahead(
                        physics,
                        world,
                        &mine,
                        self.collision_ahead.chunks_per_tick,
                    );
                    ahead.extend(mine);
                }
            }
            self.ticks += 1;
            if self.ticks.is_multiple_of(RETAIN_EVERY_TICKS) {
                let mut centers: Vec<_> = self
                    .players
                    .iter()
                    .flatten()
                    .map(|p| {
                        let q = physics.position(p.body);
                        chunk_of_pos(q.to_array())
                    })
                    .collect();
                centers.extend(
                    self.terrain_boxes
                        .iter()
                        .map(|&(lo, hi)| chunk_of_pos(((lo + hi) * 0.5).to_array())),
                );
                terrain.retain(physics, |c| {
                    centers
                        .iter()
                        .any(|&k| chunk_distance(c, k) <= RETAIN_CHUNKS)
                });
            }
            terrain.sync(physics, world);
            // The cells near players and pieces into the collider now (an edit's included), the
            // rest of new chunks' (and dropped ones') a little a tick: a teleport's buried chunks
            // were 4 ms each natively on one tick (PLAYER_CONTROLLER.md §5).
            let mut near: Vec<(DVec3, DVec3)> = self.terrain_boxes.clone();
            for p in self.players.iter().flatten() {
                let pos = physics.position(p.body);
                let speed = physics.velocity(p.body).length() as f32;
                let reach = f64::from(3.0 + (speed * DT * 2.0).min(64.0));
                near.push((pos - DVec3::splat(reach), pos + DVec3::splat(reach)));
            }
            terrain.catch_up(physics, &near, &ahead, self.collision_cells_per_tick);
        }
    }

    /// The controllers' passes ([`Players::tick`]'s second part, after [`Players::tick_terrain`]).
    pub fn tick_controllers(&mut self, world: &mut VoxelWorld, physics: &mut Physics) {
        // The controller's reads of chunks whose air answer isn't known read as air (no sky floor
        // computed on the tick, BUGS.md #194); every other read stays the generated chunk.
        world.set_reads_known(true);
        self.tick_controllers_in(world, physics);
        world.set_reads_known(false);
    }

    fn tick_controllers_in(&mut self, world: &mut VoxelWorld, physics: &mut Physics) {
        for p in self.players.iter_mut().flatten() {
            physics.contact_normals(p.body, MAX_CONTACTS, &mut p.contacts);
            physics.tier1_contacts(p.body, MAX_CONTACTS, &mut p.tier1);
        }
        self.pushes.clear();
        // Pass-major, like the PPC's Quantum system group.
        type Pass = fn(&mut Players, usize, &mut VoxelWorld, &mut Physics);
        const PASSES: [Pass; 17] = [
            Players::step_input,
            Players::step_probe,
            Players::step_platform,
            Players::step_fly,
            Players::step_crouch,
            Players::step_jump,
            Players::step_climb,
            Players::step_swim,
            Players::step_horizontal,
            Players::step_vertical,
            Players::step_fall,
            Players::step_portal,
            Players::step_impact,
            Players::step_aggregate,
            Players::step_push,
            Players::step_state,
            Players::step_vitals,
        ];
        for pass in PASSES {
            for i in 0..self.players.len() {
                if self.players[i].is_some() {
                    pass(self, i, world, physics);
                }
            }
        }
    }

    fn pl(&mut self, i: usize) -> &mut Player {
        self.players[i].as_mut().expect("live")
    }

    // 1 — PPCInputSystem
    fn step_input(&mut self, i: usize, _: &mut VoxelWorld, physics: &mut Physics) {
        let rules = self.vitals;
        let p = self.pl(i);
        p.c.previous_input = p.c.input;
        p.c.input = p.pending;
        // Exhausted (§6.13): the run input reads as not held, so no sprint and no sprint slide.
        if !p.c.vitals.can_exert(rules) {
            p.c.input.run = false;
        }
        let crossed = Self::update_face(physics, p);
        let c = &mut p.c;
        if crossed {
            // The look was sampled on the face before (the client continues it from the next
            // tick, BIFACIAL_WORLD.md §6): continue it here too, so this tick's ladder climb and
            // swim go on the same way rather than back for a tick.
            let (yaw, pitch) =
                FaceFrame::look_across(f64::from(c.input.look_yaw), f64::from(c.input.look_pitch));
            (c.input.look_yaw, c.input.look_pitch) = (yaw as f32, pitch as f32);
        }
        // A face-B player is upside down: its right is the face-local frame's left.
        c.input.move_x = c.face.handed(f64::from(c.input.move_x)) as f32;
        let length_sq = c.input.move_x * c.input.move_x + c.input.move_y * c.input.move_y;
        if length_sq > 1.0 {
            let length = length_sq.sqrt();
            c.input.move_x /= length;
            c.input.move_y /= length;
        }
        // At the helm (docs/CANNONS.md C5) the move keys steer the ship: kept aside, and the player
        // neither walks, runs nor jumps; a jump pressed leaves the helm.
        if c.helm {
            if c.input.jump && !c.previous_input.jump {
                c.helm = false;
            }
            c.steer = [p.pending.move_x, p.pending.move_y];
            c.input.move_x = 0.0;
            c.input.move_y = 0.0;
            c.input.jump = false;
            c.input.run = false;
        } else {
            c.steer = [0.0; 2];
        }
        c.events = 0;
        c.impact_speed = 0.0;
        c.impact_normal = Vec3::ZERO;
    }

    /// Casts the ring of rays (centre plus `RING_RAYS` around it); the closest hit, or any.
    #[allow(clippy::too_many_arguments)]
    fn ring_cast(
        ring: &[Vec3; RING_RAYS],
        q: &FaceQuery,
        me: BodyHandle,
        center: DVec3,
        dir: Vec3,
        distance: f32,
        radius: f32,
        closest: bool,
    ) -> Option<ProbeHit> {
        Self::ring_cast_centre(
            ring, q, me, center, dir, distance, radius, closest, &mut None,
        )
    }

    /// `ring_cast`, also giving the centre ray's own hit in `centre`.
    #[allow(clippy::too_many_arguments)]
    fn ring_cast_centre(
        ring: &[Vec3; RING_RAYS],
        q: &FaceQuery,
        me: BodyHandle,
        center: DVec3,
        dir: Vec3,
        distance: f32,
        radius: f32,
        closest: bool,
        centre: &mut Option<ProbeHit>,
    ) -> Option<ProbeHit> {
        let end = center + (dir * distance).as_dvec3();
        let pad = DVec3::new(f64::from(radius), 0.0, f64::from(radius));
        // One broad-phase check for the whole ring; usually only the grid is walked.
        let bodies = q.bodies_near(center.min(end) - pad, center.max(end) + pad, Some(me));
        let mut best: Option<ProbeHit> = None;
        for k in 0..=RING_RAYS {
            let origin = if k == 0 {
                center
            } else {
                center + (ring[k - 1] * radius).as_dvec3()
            };
            let Some(hit) = q.cast_ray(origin, dir, distance, Some(me), bodies) else {
                continue;
            };
            if k == 0 {
                *centre = Some(hit);
            }
            if !closest {
                return Some(hit);
            }
            if best.is_none_or(|b| hit.distance < b.distance) {
                best = Some(hit);
            }
        }
        best
    }

    // 2 — PPCProbeSystem
    fn step_probe(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let ring = self.ring;
        let p = self.players[i].as_mut().expect("live");
        let cfg = p.cfg;
        let center = Self::pos(physics, p);
        let half_height = cfg.half_height(p.c.crouching);
        let ring_radius = cfg.body.radius * cfg.advanced.probe_ring_radius;
        let mut vq = VoxelQuery::new(world, physics);
        if p.c.climb.climbing {
            vq = vq.without_ladder_tops(); // one-way: a climber passes a ladder's top
        }
        let q = FaceQuery {
            q: &vq,
            f: Self::frame(p),
        };
        let c = &mut p.c;
        let g = &mut c.ground;
        g.was_grounded = g.grounded;
        // While grounded, reach down a whole step so walking down stairs keeps the ground; the
        // tick after a step-up, down to the floor it left (the step and the ground's rise to it).
        let reach = if g.grounded {
            let step = if c.vertical.step_grace == STEP_HOLD + 1 {
                2.0 * cfg.movement.max_step_height
            } else {
                cfg.movement.max_step_height
            };
            cfg.probes.ground_probe_margin.max(step)
        } else {
            cfg.probes.ground_probe_margin
        };
        let mut under = None;
        if let Some(hit) = Self::ring_cast_centre(
            &ring,
            &q,
            p.body,
            center,
            -Vec3::Y,
            half_height + reach,
            ring_radius,
            true,
            &mut under,
        ) {
            g.normal = hit.normal;
            g.gap = hit.distance - half_height;
            g.slope_angle = slope_angle(hit.normal);
            // Sliding reads the ground under the centre: the ring's highest hit can lie across a
            // crest, whose face would push the player back onto it.
            let under = under.unwrap_or(hit);
            g.under_normal = under.normal;
            g.under_angle = slope_angle(under.normal);
            g.ground = hit.ground;
            // A steep ramp's foot is no wall (owner, 2026-11-06: "you should be able to walk into
            // them instead of them acting like a wall. You walk up become ungrounded or whatever
            // and slide back"): the ring's ramp is followed up its toe until the centre crosses
            // onto it and the slide (§6.8) takes over, as any slope is.
            let walkable = g.slope_angle <= cfg.probes.max_slope_angle;
            // Rising faster than the ground below keeps the previous answer until the rise ends.
            let ground_vy = if c.platform.ground == hit.ground {
                c.platform.ground_velocity.y
            } else {
                0.0
            };
            // Or, after a jump, leaving the ground along its normal: a jump off a steep face goes
            // out more than up (§6.8), and the face is still within the probe's reach.
            let leaving = c.jump.jumping && {
                let v = c.horizontal.contribution - flat(c.platform.base_velocity)
                    + Vec3::Y * (c.vertical.accumulated_y - ground_vy);
                v.dot(hit.normal) > RISING_MARGIN
            };
            let rising = c.vertical.accumulated_y > ground_vy + RISING_MARGIN || leaving;
            g.grounded = walkable && (!rising || g.was_grounded);
        } else {
            g.grounded = false;
            g.normal = Vec3::Y;
            g.slope_angle = 0.0;
            g.under_normal = Vec3::Y;
            g.under_angle = 0.0;
            g.gap = 0.0;
            g.ground = GroundRef::None;
        }
        g.ceiling_blocked = Self::ring_cast(
            &ring,
            &q,
            p.body,
            center,
            Vec3::Y,
            half_height + cfg.probes.ceiling_probe_margin,
            ring_radius,
            false,
        )
        .is_some();
        g.touching_wall = false;
        g.wall_normal = Vec3::ZERO;
        for dir in [Vec3::Z, -Vec3::Z, -Vec3::X, Vec3::X] {
            if let Some(wall) = q.cast_ray(
                center + (dir * ring_radius).as_dvec3(),
                dir,
                cfg.advanced.wall_check_distance,
                Some(p.body),
                true,
            ) && slope_angle(wall.normal) > WALL_MIN_ANGLE
            {
                g.touching_wall = true;
                g.wall_normal = wall.normal;
                break;
            }
        }
    }

    // 3 — PPCPlatformSystem: Tier 1 bodies (and players, if configured) carry by the velocity of
    // the point under the player.
    fn step_platform(&mut self, i: usize, _: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.pl(i);
        let ground = p.c.ground.ground;
        if ground == GroundRef::None {
            p.c.platform = PlatformState::default();
            return;
        }
        p.c.platform.ground = ground;
        let mut velocity = Vec3::ZERO;
        let mut yaw_delta = 0.0f32;
        let carries = matches!(ground, GroundRef::Tier1Body(_))
            || (matches!(ground, GroundRef::Player(_)) && p.cfg.movement.carried_by_characters);
        let grounded = p.c.ground.grounded;
        if carries && let Some(body) = ground.body() {
            let position = physics.position(p.body);
            // The point under the player carried as the deck moves over the tick: its centre's
            // velocity, and its spin turning the point about the centre through the tick's angle
            // (not along the tangent, `ω × r`, which on a turning deck spirals the rider outward).
            // About its centre of mass, which is what it turns about.
            let spin = physics.angular_velocity(body);
            let mut v = physics.point_velocity(body, position);
            // A spin under a thousandth of a radian a second (a player's body, a resting log) is
            // read as it was: the tangent is the arc.
            if spin.length_squared() > 1e-6 {
                let r = position - physics.center_of_mass(body);
                let turned = crate::DQuat::from_scaled_axis(spin * f64::from(DT)) * r;
                v += (turned - r) / f64::from(DT) - spin.cross(r);
            }
            velocity = Self::frame(p).v(v.as_vec3());
            yaw_delta = physics.angular_velocity(body).y as f32 * DT * RAD_TO_DEG;
        }
        let max_yaw = p.cfg.advanced.max_platform_yaw_speed * DT;
        let platform = &mut p.c.platform;
        platform.ground_velocity = velocity;
        platform.base_velocity = if grounded { velocity } else { Vec3::ZERO };
        platform.yaw_delta = if grounded {
            yaw_delta.clamp(-max_yaw, max_yaw)
        } else {
            0.0
        };
    }

    fn fits_standing(q: &FaceQuery, p: &Player, center: DVec3) -> bool {
        // Slightly slimmer than the real capsule so touching the floor or a wall doesn't count.
        let r = p.cfg.body.radius;
        let capsule = Capsule {
            center,
            radius: r - CROUCH_SKIN,
            half_cylinder: (p.cfg.half_height(false) - r - CROUCH_SKIN).max(0.0),
        };
        !q.overlaps_solid(&capsule, Some(p.body))
    }

    // 4 — PPCCrouchSystem
    fn step_crouch(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let cfg = p.cfg;
        let position = Self::pos(physics, p);
        let delta = f64::from(cfg.crouch_height_delta());
        // Grounded: grow upwards from the feet. Airborne: grow down to the feet first, else up.
        let stand_at = |world: &mut VoxelWorld, physics: &Physics, p: &Player| {
            let vq = VoxelQuery::new(world, physics);
            let q = FaceQuery {
                q: &vq,
                f: Self::frame(p),
            };
            let up = position + DVec3::new(0.0, delta, 0.0);
            let down = position - DVec3::new(0.0, delta, 0.0);
            if p.c.ground.grounded {
                Self::fits_standing(&q, p, up).then_some(up)
            } else if Self::fits_standing(&q, p, down) {
                Some(down)
            } else {
                Self::fits_standing(&q, p, up).then_some(up)
            }
        };
        let try_stand = |world: &mut VoxelWorld, physics: &mut Physics, p: &mut Player| {
            if let Some(at) = stand_at(world, physics, p) {
                Self::set_pos(physics, p, at);
                Self::set_crouch_shape(physics, p, false);
                p.c.events |= events::CROUCH_CHANGED;
            }
        };
        p.c.sprint_slide.cooldown_ticks = p.c.sprint_slide.cooldown_ticks.saturating_sub(1);
        if p.c.exclusive() {
            if p.c.crouching {
                try_stand(world, physics, p);
            }
            return;
        }
        if p.c.crouch_pressed() && !p.c.crouching {
            // Grounded: keep the feet where they are. Airborne: keep the head, pull the feet up.
            let grounded = p.c.ground.grounded;
            Self::set_pos(
                physics,
                p,
                position + DVec3::new(0.0, if grounded { -delta } else { delta }, 0.0),
            );
            Self::set_crouch_shape(physics, p, true);
            if !grounded && cfg.crouch.mid_air_boost > 0.0 {
                p.c.vertical.accumulated_y += cfg.crouch.mid_air_boost;
            }
            p.c.events |= events::CROUCH_CHANGED;
            Self::start_sprint_slide(p);
        } else if !p.c.input.crouch && p.c.crouching {
            try_stand(world, physics, p);
        }
        Self::land_into_slide(p);
    }

    /// Landing crouched slides on (◆ Dwell, owner 2026-10-30: "sliding should continue from midair
    /// like jumping, falling when crouch is held on landing"): crouch held on the tick the player
    /// lands, moving at least `min_start_speed` across the ground (a fall straight down doesn't
    /// slide), from a fall, a bounce or a jump out of a slide alike. A continuation: no start
    /// boost, no run needed, and the cooldown doesn't hold it back.
    fn land_into_slide(p: &mut Player) {
        let c = &mut p.c;
        if c.ground.was_grounded {
            return;
        }
        Self::slide_on(c, &p.cfg);
    }

    /// A slide's continuation (◆ Dwell, §6.9): crouched with crouch held, grounded, moving at least
    /// `min_start_speed` across the ground, the sprint slide takes over the momentum, with no start
    /// boost, no run needed and no cooldown. Called on landing (`land_into_slide`) and during a
    /// crouched steep slide (§6.8), so it slides on where the ground is gentle again (owner,
    /// 2026-11-05: "regardless of sprint being held").
    fn slide_on(c: &mut PlayerController, cfg: &PlayerControllerConfig) {
        if !c.crouching || !c.input.crouch || !c.ground.grounded || c.sprint_slide.active {
            return;
        }
        let base = flat(c.platform.base_velocity);
        let v = c.horizontal.current + c.horizontal.external - base;
        if v.length() < cfg.sprint_slide.min_start_speed {
            return;
        }
        // The slide's state is its speed along the surface (§6.9): the run it has, along the ground.
        c.horizontal.current = Self::along_surface(c, v) + base;
        c.horizontal.external = Vec3::ZERO;
        c.sprint_slide.active = true;
        c.events |= events::SPRINT_SLIDE_STARTED;
    }

    /// The sprint slide (◆ Dwell, §6.9) starts on the tick crouch is pressed on the ground while
    /// sprinting (run held, horizontal speed at least `min_start_speed`) once the cooldown is over:
    /// the momentum, boosted by `start_boost`, becomes the player's own `current`.
    fn start_sprint_slide(p: &mut Player) {
        let s = p.cfg.sprint_slide;
        let c = &mut p.c;
        if !c.crouching
            || !c.ground.grounded
            || !c.input.run
            || c.sprint_slide.active
            || c.sprint_slide.cooldown_ticks > 0
        {
            return;
        }
        let base = flat(c.platform.base_velocity);
        let v = c.horizontal.current + c.horizontal.external - base;
        let speed = v.length();
        if speed < s.min_start_speed {
            return;
        }
        let v = Self::along_surface(c, v);
        let speed = v.length();
        let boosted = (speed + s.start_boost).min(s.max_speed.max(speed));
        c.horizontal.current = v * (boosted / speed) + base;
        c.horizontal.external = Vec3::ZERO;
        c.sprint_slide.active = true;
        c.events |= events::SPRINT_SLIDE_STARTED;
    }

    /// Ends the sprint slide and starts its cooldown. `total` (relative to the ground's carry) is
    /// split as the steep slide splits its velocity: the tick's walking speed is the player's own
    /// `current`, the rest `external`, which ground friction takes away and nothing does in the air
    /// (a jump out of the slide keeps its momentum).
    fn end_sprint_slide(c: &mut PlayerController, cfg: &PlayerControllerConfig, total: Vec3) {
        let base = flat(c.platform.base_velocity);
        let own = clamp_length(total, Self::walk_speed(c, cfg));
        c.horizontal.current = own + base;
        c.horizontal.external = total - own;
        c.horizontal.contribution = c.horizontal.current + c.horizontal.external;
        c.sprint_slide.active = false;
        c.sprint_slide.cooldown_ticks = cfg.sprint_slide.cooldown_ticks;
        c.events |= events::SPRINT_SLIDE_ENDED;
    }

    /// The tick's walking speed: crouch, run or walk.
    fn walk_speed(c: &PlayerController, cfg: &PlayerControllerConfig) -> f32 {
        if c.crouching {
            cfg.crouch.speed
        } else if c.input.run {
            cfg.movement.run_speed
        } else {
            cfg.movement.walk_speed
        }
    }

    fn perform_jump(p: &mut Player) {
        let c = &mut p.c;
        // Keep any larger upward velocity already absorbed (e.g. from a knockback).
        c.vertical.accumulated_y = c
            .vertical
            .accumulated_y
            .max(p.cfg.jump_velocity() + c.vertical.platform_y);
        c.ground.grounded = false;
        c.jump.buffer_ticks = 0;
        c.jump.coyote_ticks = 0;
        c.jump.jumping = true;
        c.jump.jumped_this_tick = true;
        // A jump (never one off a ladder: climbing, this layer is skipped) grabs again a ladder
        // let go of while still in its cells (owner, 2026-10-21; PLAYER_CONTROLLER.md §6).
        c.climb.has_released = false;
        c.events |= events::JUMPED;
    }

    /// Auto-jump (Dwell): moving into an obstacle up to 1 m tall with 2 m free above it.
    fn auto_jump_obstacle(q: &FaceQuery, p: &Player, center: DVec3) -> bool {
        let c = &p.c;
        let cfg = &p.cfg;
        let f = flat(move_direction(&c.input));
        if f.length() < INPUT_DEADZONE {
            return false;
        }
        let feet = center.y as f32 - cfg.half_height(c.crouching);
        let probe = center + (safe_normalized(f) * (cfg.body.radius + 0.2)).as_dvec3();
        let (x, z) = (probe.x.floor() as i32, probe.z.floor() as i32);
        let y = row_of_m(f64::from(feet + cfg.movement.max_step_height + 0.05));
        let shape = q.shape(x, y, z);
        let top = m_of_row(y) as f32
            + if shape.face_count == 0 {
                0.0
            } else {
                solid_span_at(
                    shape,
                    (probe.x - f64::from(x)) as f32,
                    (probe.z - f64::from(z)) as f32,
                )
                .hi * CELL_H as f32
            };
        if top <= feet + cfg.movement.max_step_height || top > feet + 1.05 {
            return false;
        }
        (1..=rows_for_m(2.0))
            .all(|above| info(q.material(x, y + above, z)).shape == VoxelShape::Empty)
    }

    // 5 — PPCJumpSystem (timers in ticks)
    fn step_jump(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let grounded = p.c.ground.grounded;
        let body_vy = Self::vel(physics, p).y;
        let j = &mut p.c.jump;
        j.jumped_this_tick = false;
        j.buffer_ticks = j.buffer_ticks.saturating_sub(1);
        j.coyote_ticks = j.coyote_ticks.saturating_sub(1);
        if !grounded && p.c.ground.was_grounded && !j.jumping {
            j.coyote_ticks = p.cfg.jump.coyote_ticks; // walked off an edge
        }
        if grounded && j.jumping && body_vy <= 0.0 {
            j.jumping = false;
        }
        if p.c.exclusive() {
            return; // jumping off a ladder / out of water is handled there
        }
        if p.c.jump_pressed() && p.c.jump.buffer_ticks == 0 {
            p.c.jump.buffer_ticks = p.cfg.jump.buffer_ticks;
        }
        if (grounded || p.c.jump.coyote_ticks > 0) && p.c.jump.buffer_ticks > 0 {
            // Sliding (the steep slide, or a sprint slide on any slope; owner, 2026-11-02): the
            // jump goes along the ground's normal. Walking and standing jumps stay straight up.
            let steep = grounded && (p.c.sliding(p.cfg.slide.min_angle) || p.c.sprint_slide.active);
            let body = Self::vel(physics, p);
            Self::perform_jump(p);
            if steep {
                // Off a slide: the jump is added to the velocity the player has, out along the
                // ground's normal (owner, 2026-10-30: "angled out along the slope face
                // angle", forces additive), so a run of steep blocks can't be jumped straight up.
                // The vertical at least a full jump (owner, 2026-11-02): a real arc out of the
                // slide (Tomb Raider's timed jump past spikes), never a hop that barely rises; the
                // push down and out still lands it lower on the slope than it left.
                let n = p.c.ground.under_normal;
                let j = p.cfg.jump_velocity();
                p.c.vertical.accumulated_y = (body.y + n.y * j).max(j + p.c.vertical.platform_y);
                p.c.horizontal.external += flat(n) * j;
            }
        } else if p.cfg.movement.auto_jump && grounded && !p.c.crouching {
            let center = Self::pos(physics, p);
            let vq = VoxelQuery::new(world, physics);
            let q = FaceQuery {
                q: &vq,
                f: Self::frame(p),
            };
            if Self::auto_jump_obstacle(&q, p, center) {
                Self::perform_jump(p);
            }
        }
    }

    /// A climbable cell the capsule overlaps (and whether it is in the released column).
    fn find_ladder(q: &FaceQuery, p: &Player, center: DVec3) -> (Option<Cell>, bool) {
        let c = &p.c;
        let r = p.cfg.body.radius;
        let capsule = Capsule {
            center,
            radius: r,
            half_cylinder: (p.cfg.half_height(c.crouching) - r).max(0.0),
        };
        let mut found = None;
        let mut in_released = false;
        let reach = f64::from(p.cfg.climb.grab_reach);
        let feet = center.y as f32 - p.cfg.half_height(c.crouching);
        let climb_down =
            c.input.look_pitch < -p.cfg.climb.look_down_threshold && c.input.move_y > 0.0;
        q.for_each_overlapping_cell(&capsule, |x, y, z, m| {
            if !info(m).climbable {
                return;
            }
            // Only near the plate: the cell's slab from its wall side out to the plate's front
            // and `grab_reach` past it (a body elsewhere in the cell doesn't grab it).
            if !near_plate(&capsule, Cell { x, y, z }, m, reach) {
                return;
            }
            // Not from on top of it: standing on a ladder's top (its plate is a floor) holds there
            // (owner, 2026-10-29: "no magnetism on top of it"), unless looking down and walking
            // forward, which climbs down it (as off a ledge onto its ladder).
            if !c.climb.climbing && feet >= m_of_row(y + 1) as f32 - 0.02 && !climb_down {
                return;
            }
            // A contiguous ladder column counts as one ladder for `released`.
            if c.climb.has_released && x == c.climb.released.x && z == c.climb.released.z {
                in_released = true;
                return;
            }
            if found.is_none() {
                found = Some(Cell { x, y, z });
            }
        });
        // Stood on a ladder's top, looking down and walking forward: the ladder under the feet
        // (the body doesn't reach into its cell from on top of it), near its plate across; and
        // the climb down it from there holds until the body is in its cell.
        if found.is_none() && climb_down {
            let y = row_of_m(f64::from(feet) - 0.01);
            for z in
                (center.z - f64::from(r)).floor() as i32..=(center.z + f64::from(r)).floor() as i32
            {
                for x in (center.x - f64::from(r)).floor() as i32
                    ..=(center.x + f64::from(r)).floor() as i32
                {
                    let m = q.material(x, y, z);
                    if !info(m).climbable || info(q.material(x, y + 1, z)).climbable {
                        continue;
                    }
                    let level = Capsule {
                        center: DVec3::new(
                            center.x,
                            m_of_row(y) + 0.5 * dwell_world::CELL_H,
                            center.z,
                        ),
                        radius: r,
                        half_cylinder: 0.0,
                    };
                    // Out past the plate's front: from the wall side the snap would hold the body
                    // there.
                    let frame = frame_of(Cell { x, y, z }, m);
                    let depth = (center - frame.plate).as_vec3().dot(frame.facing);
                    if depth <= LADDER_PLATE_HALF_DEPTH
                        || !near_plate(&level, Cell { x, y, z }, m, reach)
                    {
                        continue;
                    }
                    if c.climb.has_released && x == c.climb.released.x && z == c.climb.released.z {
                        in_released = true;
                        continue;
                    }
                    return (Some(Cell { x, y, z }), in_released);
                }
            }
        }
        if found.is_some() || !c.climb.climbing {
            return (found, in_released);
        }
        // The top of a column reaches LADDER_TOP_REACH above its last cell, so the climber gets
        // their feet onto the ledge. It only keeps a climb going.
        let feet = center.y as f32 - p.cfg.half_height(c.crouching);
        let y = row_of_m(f64::from(feet - LADDER_TOP_REACH));
        for z in (center.z - f64::from(r)).floor() as i32..=(center.z + f64::from(r)).floor() as i32
        {
            for x in
                (center.x - f64::from(r)).floor() as i32..=(center.x + f64::from(r)).floor() as i32
            {
                if !info(q.material(x, y, z)).climbable || info(q.material(x, y + 1, z)).climbable {
                    continue;
                }
                let lo = DVec3::new(f64::from(x), -1e6, f64::from(z));
                let hi = DVec3::new(f64::from(x + 1), 1e6, f64::from(z + 1));
                if VoxelQuery::segment_box_distance(&capsule, lo, hi) >= r {
                    continue;
                }
                if c.climb.has_released && x == c.climb.released.x && z == c.climb.released.z {
                    in_released = true;
                    continue;
                }
                return (Some(Cell { x, y, z }), in_released);
            }
        }
        (None, in_released)
    }

    // 6 — PPCClimbSystem: exclusive layer on climbable voxels.
    fn step_climb(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let cfg = p.cfg;
        let position = Self::pos(physics, p);
        let vq = VoxelQuery::new(world, physics);
        let q = FaceQuery {
            q: &vq,
            f: Self::frame(p),
        };
        let (found, in_released) = Self::find_ladder(&q, p, position);
        let c = &mut p.c;
        if c.climb.has_released && !in_released {
            c.climb.has_released = false; // left that column
        }
        if c.fly.flying {
            return;
        }
        // The jump that grabs a ladder (a jump grabs one let go of again) isn't one off it.
        let mut grabbed_by_jump = false;
        if !c.climb.climbing {
            let Some(ladder) = found else { return };
            if c.swim.swimming {
                return;
            }
            grabbed_by_jump = c.jump.jumped_this_tick;
            c.climb.climbing = true;
            c.climb.ladder = ladder;
            c.horizontal.current = Vec3::ZERO;
            c.horizontal.external = Vec3::ZERO;
            c.jump.jumping = false;
            c.events |= events::CLIMB_STARTED;
        }
        let release = |c: &mut PlayerController, jump_off: bool| {
            c.climb.climbing = false;
            c.climb.has_released = true;
            c.climb.released = c.climb.ladder;
            c.climb.velocity = Vec3::ZERO;
            c.vertical.accumulated_y = 0.0;
            if jump_off {
                let l = c.climb.ladder;
                let frame = frame_of(l, q.material(l.x, l.y, l.z));
                let depth = (position - frame.plate).as_vec3().dot(frame.facing);
                let away = if depth >= 0.0 {
                    frame.facing
                } else {
                    -frame.facing
                };
                c.horizontal.current = away * cfg.climb.jump_off_away;
                c.vertical.accumulated_y = cfg.climb.jump_off_up;
                c.ground.grounded = false;
                c.jump.jumped_this_tick = true;
                // A jump: no coyote jump after it, which would grab the ladder again.
                c.jump.jumping = true;
            }
            c.events |= events::CLIMB_ENDED;
        };
        if c.jump_pressed() && !grabbed_by_jump {
            release(c, true);
            return;
        }
        let mut vertical = c.input.move_y;
        if c.input.look_pitch < -cfg.climb.look_down_threshold {
            vertical = -vertical;
        }
        // Landing while climbing down lets go (onto the floor). Only then: a jump that grabbed
        // the ladder from the floor lands back on the floor the next tick, and holds on.
        let landed = c.ground.grounded && !c.ground.was_grounded && vertical < 0.0;
        // Standing at the column's foot while climbing down lets go too: a ½ m ladder is climbed
        // down without ever leaving the ground, so no landing comes (owner, 2026-10-29). On the
        // ledge over a ladder the feet are above its foot, and the climb down holds.
        let at_foot = found.is_some_and(|l| {
            let mut bottom = l.y;
            for _ in 0..256 {
                if !info(q.material(l.x, bottom - 1, l.z)).climbable {
                    break;
                }
                bottom -= 1;
            }
            let feet = position.y as f32 - cfg.half_height(c.crouching);
            c.ground.grounded && vertical < 0.0 && feet <= m_of_row(bottom) as f32 + 0.05
        });
        let Some(ladder) = found.filter(|_| !landed && !at_foot) else {
            release(c, false);
            return;
        };
        c.climb.ladder = ladder;
        let material = q.material(ladder.x, ladder.y, ladder.z);
        let speed = cfg.climb.speed * info(material).climb_speed_scale;
        let mut velocity = Vec3::Y * (vertical * speed)
            + camera_right(c.input.look_yaw) * (c.input.move_x * speed);
        // Over the top (Dwell): near the column's top, climbing up also moves onto the ledge.
        let mut top = ladder.y;
        for _ in 0..256 {
            if !info(q.material(ladder.x, top + 1, ladder.z)).climbable {
                break;
            }
            top += 1;
        }
        let feet = position.y as f32 - cfg.half_height(c.crouching);
        let frame = frame_of(ladder, material);
        let over_top = vertical > 0.0 && feet > m_of_row(top + 1) as f32 - 0.3;
        if over_top {
            velocity -= frame.facing * (vertical * speed);
        }
        // Pull onto the ladder face: a fixed distance in front of the plate along its facing.
        if cfg.climb.snap_strength > 0.0 && !over_top {
            let depth = (position - frame.plate).as_vec3().dot(frame.facing);
            let side = if depth >= 0.0 { 1.0 } else { -1.0 };
            let target = side * (LADDER_PLATE_HALF_DEPTH + cfg.body.radius - LADDER_INSET);
            velocity += frame.facing * ((target - depth) * cfg.climb.snap_strength);
        }
        c.climb.velocity = velocity;
        // Hold the other layers: letting go isn't mistaken for an external force.
        c.horizontal.current = Vec3::ZERO;
        c.horizontal.external = Vec3::ZERO;
        c.horizontal.contribution = flat(velocity);
        c.vertical.accumulated_y = 0.0;
        c.vertical.target_y = velocity.y;
    }

    // 7 — Swim (Dwell, §6.4): exclusive layer in water; also the flip band near the midplane.
    fn step_swim(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let rules = self.vitals;
        let p = self.players[i].as_mut().expect("live");
        let cfg = p.scaled_cfg();
        let position = Self::pos(physics, p);
        let body_velocity = Self::vel(physics, p);
        {
            let vq = VoxelQuery::new(world, physics);
            let q = FaceQuery {
                q: &vq,
                f: Self::frame(p),
            };
            p.c.swim.submerged = q.submerged_fraction(position, cfg.half_height(p.c.crouching));
        }
        // The water's current where the body is (docs/WATER_SURFACE_GRID.md §2c): the same vector
        // face-locally (the faces mirror only up and down).
        let [cu, cv] = world.currents.at(Self::frame(p).p(position).to_array());
        let c = &mut p.c;
        if c.climb.climbing || c.fly.flying {
            return;
        }
        let band_height = dwell_protocol::world::FLIP_BAND as f32;
        let height = (position.y - MIDPLANE_M).max(0.0) as f32;
        let band = height < band_height && !c.ground.grounded;
        if !c.swim.swimming {
            if c.swim.submerged <= cfg.swim.enter_fraction && !band {
                return;
            }
            c.swim.swimming = true;
            c.jump.jumping = false;
            c.events |= events::SWIM_STARTED;
        } else if c.swim.submerged < cfg.swim.exit_fraction && !band {
            // Hand back to the normal layers with the current velocity.
            c.swim.swimming = false;
            c.swim.velocity = Vec3::ZERO;
            c.horizontal.current = flat(body_velocity);
            c.horizontal.external = Vec3::ZERO;
            c.horizontal.contribution = flat(body_velocity);
            c.vertical.accumulated_y = body_velocity.y;
            c.vertical.target_y = body_velocity.y;
            if c.input.jump {
                // Jump out of the water, e.g. onto the bank.
                c.vertical.accumulated_y = c.vertical.accumulated_y.max(cfg.jump_velocity());
                c.ground.grounded = false;
                c.jump.jumped_this_tick = true;
                c.jump.jumping = true;
                c.events |= events::JUMPED;
            }
            c.events |= events::SWIM_ENDED;
            return;
        }
        // Move in the look direction (pitch included); jump ascends, crouch descends.
        let yaw = c.input.look_yaw * DEG_TO_RAD;
        let pitch = c.input.look_pitch * DEG_TO_RAD;
        let forward = Vec3::new(
            libm::sinf(yaw) * libm::cosf(pitch),
            libm::sinf(pitch),
            libm::cosf(yaw) * libm::cosf(pitch),
        );
        let mut wish = (forward * c.input.move_y + camera_right(c.input.look_yaw) * c.input.move_x)
            * cfg.swim.speed;
        // Exhausted (§6.13): no treading water, so no rising and no buoyancy; the body sinks.
        let tired = !c.vitals.can_exert(rules);
        if c.input.jump && !tired {
            wish.y = cfg.swim.speed;
        }
        if tired {
            wish.y = wish.y.min(0.0) - VITALS.exhausted_sink_speed;
        }
        if c.input.crouch {
            wish.y = -cfg.swim.speed;
        }
        // In the band nothing slows the body; the player's own input still steers.
        let dry = c.swim.submerged <= cfg.swim.enter_fraction;
        let steer = !band || !dry || c.input.jump || c.input.crouch;
        if band && dry && !steer {
            wish.y = body_velocity.y;
        }
        // In the water the body swims in the water's frame: it drifts with the current, and the
        // player's own swimming is on top of it.
        if !dry {
            wish.x += cu;
            wish.z += cv;
        }
        let mut velocity =
            body_velocity + (wish - body_velocity) * (1.0 - libm::expf(-cfg.swim.drag * DT));
        if (!dry || !band) && !tired {
            velocity +=
                Vec3::Y * (cfg.swim.buoyancy * (c.swim.submerged - cfg.swim.float_fraction) * DT);
        }
        if band {
            let pull = if body_velocity.y < 0.0 {
                cfg.band.boost_gravities
            } else {
                height / band_height
            };
            velocity -= Vec3::Y * (cfg.body.gravity * pull * DT);
        }
        c.swim.velocity = velocity;
        c.horizontal.current = Vec3::ZERO;
        c.horizontal.external = Vec3::ZERO;
        c.horizontal.contribution = flat(velocity);
        c.vertical.accumulated_y = 0.0;
        c.vertical.target_y = velocity.y;
    }

    // Dwell — a waterfall's push (§6.4; docs/WATER_SURFACE_GRID.md §2e): in a fall's sheet (found from
    // the water cells and the current table by `dwell_world::falls`, the same on the server and in the
    // prediction), the body is drawn toward the falling water's velocity, out over the lip and down, by
    // the fall's strength, and can't rise: a fall can't be swum or jumped up. Swimming, the swim
    // layer's velocity; otherwise sideways as an external push (kept in the air, taken by ground
    // friction) and down in the air (standing under it, only sideways).
    fn step_fall(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        if p.c.climb.climbing || p.c.fly.flying {
            return;
        }
        let cfg = p.cfg;
        let frame = Self::frame(p);
        let position = Self::pos(physics, p);
        let Some(push) = dwell_world::falls::push_at(
            world,
            frame.p(position).to_array(),
            f64::from(cfg.half_height(p.c.crouching)),
            f64::from(cfg.body.radius),
        ) else {
            return;
        };
        let dt = f64::from(DT);
        let c = &mut p.c;
        let pushed = |v: Vec3| {
            let [x, y, z] = dwell_world::falls::push_velocity(
                [f64::from(v.x), f64::from(v.y), f64::from(v.z)],
                push,
                dt,
            );
            Vec3::new(x as f32, y as f32, z as f32)
        };
        if c.swim.swimming {
            c.swim.velocity = pushed(c.swim.velocity);
            c.horizontal.contribution = flat(c.swim.velocity);
            c.vertical.target_y = c.swim.velocity.y;
            return;
        }
        let v = c.horizontal.contribution + Vec3::Y * c.vertical.target_y;
        let n = if c.ground.grounded {
            // On the ground the falling water carries the body out at its speed: an approach
            // would never beat the ground's friction, which stops the body each tick.
            let [dx, dz] = dwell_world::falls::DIRS[usize::from(push.dir)];
            let d = Vec3::new(dx as f32, 0.0, dz as f32);
            let want = (dwell_world::falls::FALLS.push_out_ms * push.strength) as f32;
            v + d * (want - v.dot(d)).max(0.0)
        } else {
            pushed(v)
        };
        let dh = flat(n) - flat(v);
        c.horizontal.external += dh;
        c.horizontal.contribution += dh;
        if !c.ground.grounded {
            c.vertical.accumulated_y = n.y;
            c.vertical.target_y = n.y;
        }
    }

    // Dwell — a portal's exit push (docs/BIFACIAL_WORLD.md §12.3; owner 2026-11-12: "land beside
    // the hole"): just over a portal's opening (`VoxelWorld::portals`, from `midplane.json`
    // `portals.exit`; over it, clear of the shaft's wall, BUGS.md #107), an airborne body that rose
    // out fast (swung up from the far face, not a jump) is
    // pushed along its facing, a steady crosswind over a fixed depth, so it arcs out of the
    // opening and lands on the ground beside it however fast it rose. Momentum, kept in the air like the waterfall's push; climbing, flying
    // and swimming are never pushed.
    fn step_portal(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let c = &p.c;
        if c.climb.climbing || c.fly.flying || c.swim.swimming || c.ground.grounded {
            return;
        }
        if world.portals.shafts.is_empty() {
            return;
        }
        let position = Self::pos(physics, p);
        let feet = position.y - f64::from(p.cfg.half_height(c.crouching));
        let gravity = p.scaled_cfg().body.gravity;
        // Rising in the shaft (swung across the midplane): held to the speed that tops the feet
        // out `exit.crest` m over the far opening, however long the shaft (owner, 2026-11-23).
        if let Some(v) = world.portals.lift(
            c.face.face,
            [position.x, feet, position.z],
            c.vertical.target_y,
            gravity,
        ) {
            let c = &mut p.c;
            c.vertical.accumulated_y = v;
            c.vertical.target_y = v;
            return;
        }
        let c = &p.c;
        let yaw = c.input.look_yaw * DEG_TO_RAD;
        let dir = Vec3::new(libm::sinf(yaw), 0.0, libm::cosf(yaw));
        let gain = world.portals.exit_push(
            c.face.face,
            [position.x, feet, position.z],
            c.vertical.target_y,
            gravity,
            DT,
        );
        if gain > 0.0 {
            let c = &mut p.c;
            c.horizontal.external += dir * gain;
            c.horizontal.contribution += dir * gain;
        }
    }

    // Creative flight (◆ Dwell, §6.7): exclusive while the fly input is held.
    fn step_fly(&mut self, i: usize, _: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let cfg = p.cfg;
        let body_velocity = Self::vel(physics, p);
        let position = Self::pos(physics, p);
        let far = p.far_fly_speed;
        let c = &mut p.c;
        if !c.fly.flying {
            if !c.input.fly {
                return;
            }
            c.fly.flying = true;
            c.climb.climbing = false;
            c.swim.swimming = false;
            c.jump.jumping = false;
            c.jump.buffer_ticks = 0;
            c.events |= events::FLY_STARTED;
        } else if !c.input.fly {
            // Hand back to the normal layers with the current velocity: the player falls.
            c.fly.flying = false;
            c.fly.velocity = Vec3::ZERO;
            c.horizontal.current = flat(body_velocity);
            c.horizontal.external = Vec3::ZERO;
            c.horizontal.contribution = flat(body_velocity);
            c.vertical.accumulated_y = body_velocity.y;
            c.vertical.target_y = body_velocity.y;
            c.events |= events::FLY_ENDED;
            return;
        }
        // The slider's level sets the speed, the same at every height.
        let base = cfg.fly.speed * if c.input.run { cfg.fly.run_factor } else { 1.0 };
        // Far from every grid the server raises it (far flight, MOON_WORLD.md §7).
        let speed = (base * fly_speed_factor(c.input.fly_speed)).max(far);
        let wish = fly_direction(&c.input, cfg.fly.follow_pitch) * speed;
        let mut velocity =
            body_velocity + (wish - body_velocity) * (1.0 - libm::expf(-cfg.fly.drag * DT));
        // No bound from the world (ADR 0025 D3): only the wire format's range holds a position.
        let limit = f64::from(cfg.fly.position_limit);
        let dt = f64::from(DT);
        let hold = |at: f64, v: f32| {
            f64::from(v).clamp(((-limit - at) / dt).min(0.0), ((limit - at) / dt).max(0.0)) as f32
        };
        velocity.x = hold(position.x, velocity.x);
        velocity.y = hold(position.y, velocity.y);
        velocity.z = hold(position.z, velocity.z);
        c.fly.velocity = velocity;
        c.horizontal.current = Vec3::ZERO;
        c.horizontal.external = Vec3::ZERO;
        c.horizontal.contribution = flat(velocity);
        c.vertical.accumulated_y = 0.0;
        c.vertical.target_y = velocity.y;
    }

    /// Does the capsule (the player's current shape, slimmed by a skin) overlap anything at
    /// `center`? Touching the ground or a wall doesn't count.
    fn overlaps_at(q: &FaceQuery, p: &Player, center: DVec3) -> bool {
        let r = p.cfg.body.radius;
        let capsule = Capsule {
            center,
            radius: r - CROUCH_SKIN,
            half_cylinder: (p.cfg.half_height(p.c.crouching) - r - CROUCH_SKIN).max(0.0),
        };
        q.overlaps_solid(&capsule, Some(p.body))
    }

    /// The step-up (§4; PPC TryStep, reworked by Dwell): lifts the player onto a step this tick's
    /// move runs into. `motion` is the tick's horizontal velocity relative to the ground, `wish` the
    /// move input's direction; the step is looked for along both. Returns the horizontal shift the
    /// step made beyond the tick's own motion (paid from the velocity), or zero.
    fn try_step(
        world: &mut VoxelWorld,
        physics: &mut Physics,
        p: &mut Player,
        motion: Vec3,
        wish: Vec3,
    ) -> Vec3 {
        let motion = flat(motion);
        let wish = flat(wish);
        let mut along: [Option<(Vec3, f32)>; 2] = [None, None];
        if motion.length() > MIN_DIRECTION {
            along[0] = Some((normalized(motion), motion.length() * DT));
        }
        if wish.length() > MIN_DIRECTION {
            let w = normalized(wish);
            if along[0].is_none_or(|(d, _)| d.dot(w) < STEP_SAME_DIRECTION) {
                along[1] = Some((w, motion.dot(w).max(0.0) * DT));
            }
        }
        if along.iter().all(Option::is_none) {
            return Vec3::ZERO;
        }
        let center = Self::pos(physics, p);
        let ring = ring();
        let found = {
            let vq = VoxelQuery::new(world, physics);
            let q = FaceQuery {
                q: &vq,
                f: Self::frame(p),
            };
            along
                .into_iter()
                .flatten()
                .find_map(|(d, travel)| Self::find_step(&q, p, &ring, center, d, travel))
        };
        let Some((lift, shift, normal)) = found else {
            return Vec3::ZERO;
        };
        Self::set_pos(
            physics,
            p,
            center + DVec3::new(0.0, f64::from(lift), 0.0) + shift.as_dvec3(),
        );
        p.c.vertical.step_grace = STEP_GRACE_TICKS;
        // The player now stands on the step: the vertical pass follows its top, not the ground the
        // probe saw before the lift.
        let g = &mut p.c.ground;
        g.normal = normal;
        g.slope_angle = slope_angle(normal);
        g.gap = 0.0;
        shift
    }

    /// A step the capsule runs into this tick, moving `travel` along `d`. Its face (steeper than
    /// the steepest ground) is found by rays from the axis over the front half circle at
    /// `step_face_heights`; its top, read `step_probe_distance` past the face, must be walkable
    /// ground no higher than `max_step_height` above the ground at the face's foot; the capsule
    /// must fit lifted (no ceiling in the way) and moved on; and after the tick's move the ground
    /// ring must stand on the step. The move is the lift plus, when the tick's own motion doesn't
    /// take the axis far enough over the edge, a shift toward the face (or, at an outside corner,
    /// toward the step's top). Returns (lift, shift, the step top's normal).
    fn find_step(
        q: &FaceQuery,
        p: &Player,
        ring: &[Vec3; RING_RAYS],
        center: DVec3,
        d: Vec3,
        travel: f32,
    ) -> Option<(f32, Vec3, Vec3)> {
        let cfg = &p.cfg;
        let m = &cfg.movement;
        let r = cfg.body.radius;
        let half_height = cfg.half_height(p.c.crouching);
        let ring_radius = r * cfg.advanced.probe_ring_radius;
        let feet = center.y - f64::from(half_height);
        let reach = r + travel + STEP_FACE_REACH;
        let pad = f64::from(reach);
        let bodies = q.bodies_near(
            center - DVec3::new(pad, f64::from(half_height), pad),
            center + DVec3::new(pad, f64::from(half_height), pad),
            Some(p.body),
        );
        // The faces ahead: (axis to face, face normal, hit point).
        let mut faces: Vec<(f32, Vec3, DVec3)> = Vec::new();
        for height in cfg.advanced.step_face_heights {
            if height >= m.max_step_height {
                continue;
            }
            let origin = DVec3::new(center.x, feet + f64::from(height), center.z);
            for k in -STEP_ARC_RAYS..=STEP_ARC_RAYS {
                let angle = k as f32 * (90.0 / STEP_ARC_RAYS as f32) * DEG_TO_RAD;
                let (sin, cos) = (libm::sinf(angle), libm::cosf(angle));
                let u = Vec3::new(d.x * cos - d.z * sin, 0.0, d.x * sin + d.z * cos);
                let Some(hit) = q.cast_ray(origin, u, reach, Some(p.body), bodies) else {
                    continue;
                };
                // Walkable ground rising ahead is a slope: ground following walks up it.
                if slope_angle(hit.normal) <= cfg.probes.max_slope_angle {
                    continue;
                }
                let n = flat(hit.normal);
                if n.length() < MIN_DIRECTION {
                    continue;
                }
                let n = normalized(n);
                let into = -d.dot(n);
                let distance = hit.distance * -u.dot(n);
                // Moving into it, and reaching it this tick.
                if into < STEP_MIN_INTO || distance - travel * into >= r + STEP_CONTACT_SKIN {
                    continue;
                }
                faces.push((distance, n, hit.point));
            }
        }
        // Nearest first (a stable sort: the ray order breaks ties, the same on every machine).
        faces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let up = |h: f32| DVec3::new(0.0, f64::from(h), 0.0);
        let mut tried: Vec<(f32, Vec3)> = Vec::new();
        let same_face = |(d1, n1): (f32, Vec3), (d2, n2): (f32, Vec3)| {
            n1.dot(n2) > 0.99 && (d1 - d2).abs() < 0.01
        };
        // The step's height is from the ground at its foot: on a ramp up to a step that ground is
        // above the feet, and the lift is the step plus that rise. Its top is read just past the
        // face. (The rise, the top) at one of the face's hit points.
        let top_at = |n: Vec3, point: DVec3| {
            let foot = q
                .cast_ray(
                    point + (n * STEP_FOOT_OFFSET).as_dvec3(),
                    -Vec3::Y,
                    (point.y - feet) as f32 + m.max_step_height,
                    Some(p.body),
                    bodies,
                )
                .map_or(feet, |h| h.point.y)
                .max(feet);
            let rise = (foot - feet) as f32;
            if rise > cfg.advanced.step_max_rise {
                return None;
            }
            let mut probe = point - (n * cfg.advanced.step_probe_distance).as_dvec3();
            probe.y = foot + f64::from(m.max_step_height + STEP_TOP_CLEARANCE);
            q.cast_ray(
                probe,
                -Vec3::Y,
                m.max_step_height + STEP_TOP_CLEARANCE,
                Some(p.body),
                bodies,
            )
            .map(|top| (rise, top))
        };
        for &(distance, n, _) in &faces {
            if tried.iter().any(|&t| same_face(t, (distance, n))) {
                continue;
            }
            tried.push((distance, n));
            // A step's top need not be level (the side of a ½ m ramp beside a lower one rises
            // along the face, HALF_HEIGHT_GRID.md §4): of the face's hit points, the highest top,
            // so the lifted capsule clears all of it (the first of equal ones, in ray order).
            let Some((rise, top)) = faces
                .iter()
                .filter(|&&(dd, nn, _)| same_face((dd, nn), (distance, n)))
                .filter_map(|&(_, _, point)| top_at(n, point))
                .reduce(|a, b| if b.1.point.y > a.1.point.y { b } else { a })
            else {
                continue;
            };
            let lift = (top.point.y - feet) as f32;
            // Never onto ground that slides (§6.8): stepping would walk the player up a steep face.
            if lift <= MIN_STEP
                || lift - rise > m.max_step_height
                || slope_angle(top.normal) > cfg.probes.max_slope_angle.min(cfg.slide.min_angle)
            {
                continue;
            }
            // The move must leave the ground ring standing on the step: the axis within
            // `ring − footing` of the face. The player keeps moving at its own speed, and the
            // vertical pass holds the step's height for one tick after it (`STEP_HOLD`), so two
            // ticks of motion may get it there. When they don't (slow, or nearly along the face),
            // the step shifts it toward the face, paid from the motion into the face (`pay_nudge`),
            // so only the shortfall is extra. At a step's outside corner that is not enough, and
            // the shift is toward the step's top, in small steps up to a limit.
            let into = -d.dot(n);
            let need = distance - (ring_radius - cfg.advanced.step_footing);
            let toward = flat((top.point - center).as_vec3());
            let toward = if toward.length() > MIN_DIRECTION {
                normalized(toward)
            } else {
                -n
            };
            let progress = travel * into;
            let first = if need > 2.0 * progress {
                need - progress
            } else {
                0.0
            };
            let shifts = std::iter::once(-n * first).chain(
                (1..=STEP_CORNER_SHIFTS)
                    .map(|k| toward * (k as f32 * STEP_CORNER_SHIFT / STEP_CORNER_SHIFTS as f32)),
            );
            let lifted = center + up(lift);
            if Self::overlaps_at(q, p, lifted) {
                continue;
            }
            let motion = d * travel;
            let stands = |at: DVec3| {
                Self::ring_cast(
                    ring,
                    q,
                    p.body,
                    at,
                    -Vec3::Y,
                    half_height + STEP_TOP_CLEARANCE,
                    ring_radius,
                    true,
                )
                .is_some_and(|g| g.distance <= half_height + STEP_LANDING_TOLERANCE)
            };
            for shift in shifts {
                let length = shift.length();
                let paid = if length > 0.0 {
                    let along = shift / length;
                    motion - along * motion.dot(along).clamp(0.0, length)
                } else {
                    motion
                };
                let placed = lifted + shift.as_dvec3();
                let after = placed + paid.as_dvec3();
                let next = after + motion.as_dvec3();
                if Self::overlaps_at(q, p, placed)
                    || Self::overlaps_at(q, p, after)
                    || Self::overlaps_at(q, p, next)
                {
                    continue;
                }
                // After this tick's move, or the next one's, the ground ring stands on the step,
                // not on the floor it left.
                if stands(after) || stands(next) {
                    return Some((lift, shift, top.normal));
                }
            }
        }
        None
    }

    /// Edge guard (Dwell): crouched on the ground, don't move (per axis) where the ground ring
    /// would lose ground within a step.
    fn apply_edge_guard(
        ring: &[Vec3; RING_RAYS],
        world: &mut VoxelWorld,
        physics: &Physics,
        p: &mut Player,
    ) {
        let cfg = p.cfg;
        let center = Self::pos(physics, p);
        let half_height = cfg.half_height(true);
        let ring_radius = cfg.body.radius * cfg.advanced.probe_ring_radius;
        let reach = half_height + cfg.movement.max_step_height;
        let vq = VoxelQuery::new(world, physics);
        let q = FaceQuery {
            q: &vq,
            f: Self::frame(p),
        };
        for axis in [0usize, 2] {
            let v = p.c.horizontal.contribution[axis];
            if v == 0.0 {
                continue;
            }
            let mut offset = DVec3::ZERO;
            offset[axis] = f64::from(v * DT);
            if Self::ring_cast(
                ring,
                &q,
                p.body,
                center + offset,
                -Vec3::Y,
                reach,
                ring_radius,
                false,
            )
            .is_some()
            {
                continue;
            }
            p.c.horizontal.current[axis] = 0.0;
            p.c.horizontal.contribution[axis] = 0.0;
        }
    }

    // 8 — PPCMovementLayerSystem
    fn step_horizontal(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let ring = self.ring;
        let p = self.players[i].as_mut().expect("live");
        let cfg = p.scaled_cfg();
        let m = cfg.movement;
        let grounded = p.c.ground.grounded;
        p.drive_lift = 0.0;
        p.wall_launch = 0.0;
        if p.c.exclusive() {
            // Ladders, water and flight take over (their layers own the velocity).
            let c = &mut p.c;
            if c.sprint_slide.active {
                c.sprint_slide.active = false;
                c.sprint_slide.cooldown_ticks = cfg.sprint_slide.cooldown_ticks;
                c.events |= events::SPRINT_SLIDE_ENDED;
            }
            return;
        }
        let frame = Self::frame(p);
        // External forces: whatever moved the body away from what it was driven to last tick.
        let actual = flat(Self::vel(physics, p));
        let h = p.c.horizontal;
        let mut external_delta = actual - h.contribution;
        // Dwell: velocity a contact removed because the player pushed into it is not external: the
        // feet keep driving into a wall (on the ground the walking rule caps it at the target). In
        // the air momentum is the body's (owner, 2026-11-06): a wall takes what it stops, or the
        // stopped speed would come back at once past its corner (where the engine's corner contact
        // decides how); only a ledge's edge the body rolls over (a contact facing partly up) keeps
        // what the input pushes into it, up to the walk speed, so a jump at a step lands on it.
        let driven = h.contribution + Vec3::new(0.0, p.c.vertical.target_y, 0.0);
        let air_push =
            (!grounded).then(|| flat(move_direction(&p.c.input)) * cfg.movement.walk_speed);
        let mut walls: Vec<Vec3> = Vec::new();
        for &n in &p.contacts {
            let normal = frame.v(n.as_vec3());
            if flat(normal).length() > WALL_LAUNCH_MIN_FLAT {
                walls.push(normal);
            }
            // Driving into a contact that faces partly up deflects part of the drive upwards.
            let into_horizontal = -h.contribution.dot(normal);
            if into_horizontal > 0.0 && normal.y > 0.0 {
                p.drive_lift += into_horizontal * normal.y;
            }
            let fl = flat(normal);
            let length = fl.length();
            if length < 0.1 {
                continue; // floors and ceilings: the vertical layer's business
            }
            let fl = fl / length;
            let mut into = -driven.dot(normal);
            if let Some(push) = air_push {
                into = if normal.y > AIR_LEDGE_MIN_UP {
                    into.min(-push.dot(normal))
                } else {
                    0.0
                };
            }
            let removed = external_delta.dot(fl);
            if into > 0.0 && removed > 0.0 {
                external_delta -= fl * removed.min(into * length);
            }
        }
        let c = &mut p.c;
        if external_delta.length() > cfg.advanced.external_absorb_threshold {
            c.horizontal.external += external_delta;
        }
        // The sprint slide (§6.9) ends when crouch is let go or the player leaves the ground (a
        // jump), keeping its momentum.
        if c.sprint_slide.active && (!c.input.crouch || !grounded) {
            // During a slide `current` holds its speed along the surface; what it leaves with is
            // last tick's horizontal drive, plus anything this tick added (a jump's push).
            let total =
                c.horizontal.contribution - flat(c.platform.base_velocity) + c.horizontal.external;
            Self::end_sprint_slide(c, &cfg, total);
        }
        if c.sprint_slide.active {
            // A slide (◆ Dwell, §6.9, §6.11) on any ground it can stand on, gentle or steep.
            Self::sprint_slide(world, physics, p, actual, h.contribution, &walls);
            return;
        }
        if c.sliding(cfg.slide.min_angle) {
            // Steep ground slides; crouched and fast enough, the slide goes on as a sprint slide.
            let speed = Self::walk_speed(c, &cfg);
            Self::slide(c, &cfg, move_direction(&c.input), speed);
            Self::slide_on(c, &cfg);
            return;
        }
        let input = c.input;
        let move_dir = move_direction(&input);
        // Move in the platform's frame so standing on a moving body needs no input.
        let base = flat(c.platform.base_velocity);
        // Momentum is the body's, whatever gave it (owner, 2026-11-06): the walking layer works on
        // the whole velocity, the player's own and any knockback alike.
        let mut v = c.horizontal.current + c.horizontal.external - base;
        // The air's drag (◆ Dwell, §6.15) on the whole velocity (last tick's rise with this run),
        // relative to the ground's carry.
        let rise = c.vertical.target_y - c.vertical.platform_y;
        let whole = libm::sqrtf(v.length_squared() + rise * rise);
        v /= 1.0 + Self::drag_per_speed2(c, &cfg) * whole * DT;
        let move_length = move_dir.length();
        let held = move_length > INPUT_DEADZONE;
        // The tick's walking speed on the ground; in the air neither sprint nor crouch changes the
        // speed (owner, 2026-11-05: "Sprint shouldn't change in air control or speed"): the walk
        // (or crouch) speed, and a faster jump keeps its speed because the rule never takes any.
        let speed = if grounded {
            Self::walk_speed(c, &cfg)
        } else if c.crouching {
            cfg.crouch.speed
        } else {
            m.walk_speed
        } * move_length.min(1.0);
        if !held {
            if grounded {
                // Nothing held: the ground's friction (`deceleration`) stops the body.
                v = move_towards(v, Vec3::ZERO, m.deceleration * DT);
            }
        } else {
            let wish = move_dir / move_length;
            let reversing = v.length() > MIN_DIRECTION && normalized(v).dot(wish) < REVERSE_DOT;
            if grounded {
                // On the ground the feet steer (owner, 2026-11-06: the exception "if you're
                // grounded and attempting to walk/run away from your movement direction, in order
                // to make it more responsive"): motion across the held direction goes at the
                // acceleration (the reverse deceleration when turning back); along it, input adds
                // up to the target, and friction takes any speed above the target (a knockback, a
                // run let go to a walk) at `deceleration`, as it did before.
                let along = v.dot(wish);
                let turn = if reversing {
                    m.reverse_deceleration
                } else {
                    m.acceleration
                };
                let across = move_towards(v - wish * along, Vec3::ZERO, turn * DT);
                let along = if along > speed {
                    (along - m.deceleration * DT).max(speed)
                } else {
                    (along + turn * DT).min(speed)
                };
                v = wish * along + across;
            } else {
                // In the air input only adds, up to the target, and never takes speed away or
                // builds it past what the body had (`accelerate`).
                let rate = if reversing {
                    m.reverse_deceleration
                } else {
                    m.acceleration
                } * m.air_control;
                v = accelerate(v, wish, speed, rate * DT);
            }
        }
        if !grounded {
            v *= libm::expf(-m.air_external_drag * DT);
        }
        c.horizontal.current = v + base;
        c.horizontal.external = Vec3::ZERO;
        c.horizontal.contribution = c.horizontal.current + c.horizontal.external;
        if grounded {
            let motion = c.horizontal.contribution - base;
            let shift = Self::try_step(world, physics, p, motion, move_dir);
            Self::pay_nudge(&mut p.c, shift);
        }
        if m.edge_guard && grounded && p.c.crouching {
            Self::apply_edge_guard(&ring, world, physics, p);
        }
    }

    /// Dwell: a step-up's nudge is part of this tick's movement: take it out of the velocity.
    fn pay_nudge(c: &mut PlayerController, nudge: Vec3) {
        let nudge_length = nudge.length();
        if nudge_length > 0.0 {
            let along = nudge / nudge_length;
            let pay = c
                .horizontal
                .contribution
                .dot(along)
                .clamp(0.0, nudge_length / DT);
            c.horizontal.contribution -= along * pay;
        }
    }

    /// A run `v` (horizontal, relative to the ground's carry) as the speed along the ground under
    /// it, in its direction: the same run, with the rise the ground gives it (a landing or a start
    /// keeps its run, §6.9).
    fn along_surface(c: &PlayerController, v: Vec3) -> Vec3 {
        let h = v.length();
        if h < MIN_DIRECTION {
            return v;
        }
        let climb = Self::climb_along(c, v / h);
        v * libm::sqrtf(1.0 + climb * climb)
    }

    /// The ground's climb per metre along `dir` (> 0 uphill), from the normal the vertical layer
    /// follows (`ground.normal`), so a slide's run and rise agree with its speed along the surface.
    fn climb_along(c: &PlayerController, dir: Vec3) -> f32 {
        let n = c.ground.normal;
        if n.y > 0.1 {
            -(n.x * dir.x + n.z * dir.z) / n.y
        } else {
            0.0
        }
    }

    /// The air's drag per speed², 1/m (◆ Dwell, §6.15): `scale × ½ ρ Cd·A ÷ mass`, crouched or
    /// standing. Times the speed², the deceleration (m/s²).
    fn drag_per_speed2(c: &PlayerController, cfg: &PlayerControllerConfig) -> f32 {
        let a = cfg.air;
        let area = if c.crouching {
            a.crouch_drag_area
        } else {
            a.drag_area
        };
        a.scale * 0.5 * a.density * area / cfg.body.mass
    }

    /// The sprint slide (◆ Dwell, §6.9, §6.11): the horizontal layer while a crouched slide lasts,
    /// on any ground it stands on. Its state is its speed along the surface (`current`, in its
    /// direction of travel; owner, 2026-11-25): each tick that speed is pointed along the ground
    /// under it (the run `contribution`, and the vertical layer's rise from it), so every corner keeps
    /// it, up onto a steeper face, over an edge onto a downslope, onto the flat at a hill's bottom.
    /// Along the surface it slows by gravity uphill (speeds up downhill), the slide's friction
    /// `μ g cos θ` and the air's drag; nothing caps it. Move input turns it at up to `steer_rate`;
    /// on ground too steep to stand on, gravity across the slope turns it downhill too. A slide
    /// rising up the ground into a wall goes straight up it at its speed; it ends at the crouch
    /// speed, or against a wall (not rising) when the body stops; then the crouched player walks on.
    fn sprint_slide(
        world: &mut VoxelWorld,
        physics: &mut Physics,
        p: &mut Player,
        actual: Vec3,
        last_contribution: Vec3,
        walls: &[Vec3],
    ) {
        let cfg = p.scaled_cfg();
        let s = cfg.sprint_slide;
        let c = &mut p.c;
        let base = flat(c.platform.base_velocity);
        let v = c.horizontal.current + c.horizontal.external - base;
        let speed = v.length();
        if speed < MIN_DIRECTION {
            Self::end_sprint_slide(c, &cfg, Vec3::ZERO);
            return;
        }
        let mut dir = v / speed;
        // Rising up the ground into a wall: straight up it at the slide's speed (owner, 2026-11-24:
        // "flat -> shallow -> steep -> wall = vertical launch vector").
        let rise = c.vertical.target_y - c.vertical.platform_y;
        let into_wall = walls
            .iter()
            .any(|&w| -flat(w).normalize_or_zero().dot(dir) > WALL_LAUNCH_FACING);
        if into_wall && rise > WALL_LAUNCH_MIN_RISE {
            p.wall_launch = speed;
            Self::end_sprint_slide(c, &cfg, Vec3::ZERO);
            c.horizontal.contribution = base;
            return;
        }
        let wish = flat(move_direction(&c.input));
        if wish.length() > INPUT_DEADZONE {
            let cross = dir.x * wish.z - dir.z * wish.x;
            let max = s.steer_rate * DEG_TO_RAD * DT;
            let turn = libm::atan2f(cross, dir.dot(wish)).clamp(-max, max);
            let (sin, cos) = (libm::sinf(turn), libm::cosf(turn));
            dir = Vec3::new(dir.x * cos - dir.z * sin, 0.0, dir.x * sin + dir.z * cos);
        }
        let g = cfg.body.gravity;
        if c.sliding(cfg.slide.min_angle) {
            // Too steep to stand on: gravity across the slope turns the slide downhill, as the
            // steep slide (§6.8) pulls.
            let downhill = flat(c.ground.under_normal);
            let across = downhill - dir * downhill.dot(dir);
            let turned = dir * speed + across * (g * s.slope_gravity * DT);
            dir = safe_normalized(turned);
        }
        // Along the surface: gravity's part, the friction `μ g cos θ`, the air's drag.
        let climb = Self::climb_along(c, dir);
        let inv = 1.0 / libm::sqrtf(1.0 + climb * climb);
        let (sin, cos) = (climb * inv, inv);
        let accel = -g * s.slope_gravity * sin
            - s.friction * g * cos
            - Self::drag_per_speed2(c, &cfg) * speed * speed;
        let next = (speed + accel * DT).max(0.0);
        // Over a crest the ground rises less than the slide did: the vertical layer launches it
        // with last tick's rise (a slide's own limit, §6.11), so it leaves along the last surface,
        // its run that surface's too (not pointed along the ground ahead, which would add speed).
        let ballistic = rise - g * DT;
        let launching =
            ballistic.max(0.0) - (next * sin).max(0.0) > cfg.movement.slide_stick_rise_speed;
        let last_cos = ((last_contribution - base).length() / speed).min(1.0);
        let run = dir * (next * if launching { last_cos } else { cos });
        let nudge = Self::try_step(world, physics, p, run, dir);
        let c = &mut p.c;
        let end = cfg.crouch.speed;
        let blocked = nudge == Vec3::ZERO
            && (actual - base).length() < end
            && (last_contribution - base).length() > end;
        if blocked {
            Self::end_sprint_slide(c, &cfg, actual - base);
            return;
        }
        if next <= end {
            Self::end_sprint_slide(c, &cfg, run);
            return;
        }
        c.horizontal.current = dir * next + base;
        c.horizontal.external = Vec3::ZERO;
        c.horizontal.contribution = run + base;
        Self::pay_nudge(c, nudge);
    }

    /// The slide layer (◆ Dwell, §6.8): the horizontal layer on ground steeper than
    /// `slide.min_angle`. The slope pulls the player down under gravity less friction up to the
    /// terminal speed; move input steers across the slope (at `slide.steering` of the walking
    /// acceleration) and, held up the slope, brakes to a lower terminal speed (never to a stop,
    /// never up the slope); momentum carried up the face dies at `uphill_deceleration`. The
    /// vertical layer's ground following keeps the body on the slope, as when walking. Of the
    /// result, the first `speed` (the tick's walking speed) is the player's own `current`, which
    /// carries on as walking where the slope ends; the rest is `external`: on flat ground the
    /// normal ground friction takes it away, in the air nothing does (a jump keeps the momentum).
    /// Speeds and accelerations along the slope are taken to the horizontal plane with `cos θ`.
    fn slide(c: &mut PlayerController, cfg: &PlayerControllerConfig, move_dir: Vec3, speed: f32) {
        let s = cfg.slide;
        let m = cfg.movement;
        let n = c.ground.under_normal;
        let downhill = flat(n);
        let sin = downhill.length();
        let cos = n.y;
        if sin < MIN_DIRECTION {
            return;
        }
        let down = downhill / sin;
        let base = flat(c.platform.base_velocity);
        let relative = c.horizontal.current + c.horizontal.external - base;
        let mut along = relative.dot(down);
        let mut across = relative - down * along;
        let (friction, terminal, uphill) = if c.crouching {
            (
                s.crouch_friction,
                s.terminal_speed * s.crouch_terminal_factor,
                s.crouch_uphill_deceleration,
            )
        } else {
            (s.friction, s.terminal_speed, s.uphill_deceleration)
        };
        let g = cfg.body.gravity;
        // No terminal speed (owner, 2026-11-25: "remove the two speed caps"): only holding up the
        // slope brakes, toward `terminal_speed × (1 − brake × hold)`; the air's drag gives each
        // slope its top speed.
        let brake = (-move_dir.dot(down)).clamp(0.0, 1.0);
        let braked = terminal * (1.0 - s.brake * brake) * cos;
        if along < 0.0 {
            // Moving up the face: friction and the slope both pull down it.
            let decel = (uphill + g * (sin + friction * cos)) * cos;
            along = (along + decel * DT).min(0.0);
        } else if brake > 0.0 && along > braked {
            along = (along - s.brake_deceleration * cos * DT).max(braked);
        } else {
            let pull = (g * (sin - friction * cos)).max(0.0) * cos;
            along += pull * DT;
            if brake > 0.0 {
                along = along.min(braked);
            }
        }
        let side_wish = (move_dir - down * move_dir.dot(down)) * s.steer_speed;
        let rate = if move_dir.length() > INPUT_DEADZONE {
            m.acceleration
        } else {
            m.deceleration
        } * s.steering;
        across = move_towards(across, side_wish, rate * DT);
        // The air's drag on the speed along the surface (§6.15).
        let surface = libm::sqrtf((along / cos) * (along / cos) + across.length_squared());
        let total = (down * along + across) / (1.0 + Self::drag_per_speed2(c, cfg) * surface * DT);
        let own = clamp_length(total, speed);
        c.horizontal.current = own + base;
        c.horizontal.external = total - own;
        c.horizontal.contribution = c.horizontal.current + c.horizontal.external;
    }

    // 9 — PPCVerticalLayerSystem
    fn step_vertical(&mut self, i: usize, _: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let cfg = p.scaled_cfg();
        let gravity = -cfg.body.gravity;
        let body_y = Self::vel(physics, p).y;
        let drive_lift = p.drive_lift;
        let on_dynamic =
            matches!(p.c.ground.ground, GroundRef::Tier1Body(b) if physics.is_dynamic(b));
        let drag = Self::drag_per_speed2(&p.c, &cfg);
        let c = &mut p.c;
        let sliding = c.sprint_slide.active || (c.crouching && c.sliding(cfg.slide.min_angle));
        let v = &mut c.vertical;
        v.step_grace = v.step_grace.saturating_sub(1);
        if c.climb.climbing || c.swim.swimming || c.fly.flying {
            return;
        }
        v.last_platform_y = v.platform_y;
        v.platform_y = c.platform.base_velocity.y;
        let was_grounded = c.ground.was_grounded;
        if was_grounded && !c.ground.grounded && !c.jump.jumped_this_tick {
            v.accumulated_y = v.last_platform_y; // walk-off: keep the platform's vertical motion
        }
        if p.wall_launch > 0.0 {
            // A slide up into a wall goes on straight up at its speed (§6.11).
            v.accumulated_y = v.platform_y + p.wall_launch;
            c.ground.grounded = false;
        } else if c.ground.grounded {
            // A significant upward deviation while grounded is a launch, unless the ground explains
            // it, or driving into a block's top edge does (Rapier: the solver rolls the capsule
            // over the edge of a step just climbed with an upward velocity, which Jolt didn't).
            let explained = v.target_y.max(c.platform.ground_velocity.y);
            let threshold = if v.step_grace > 0 {
                STEP_LAUNCH_THRESHOLD
            } else if on_dynamic {
                DYNAMIC_GROUND_LAUNCH_THRESHOLD
            } else {
                LAUNCH_THRESHOLD
            };
            if body_y - drive_lift - explained > threshold {
                v.accumulated_y = body_y + gravity * DT;
                c.ground.grounded = false;
            } else {
                // Follow the ground along slopes, then close any gap within one tick.
                let n = c.ground.normal;
                let horizontal = c.horizontal.contribution - flat(c.platform.base_velocity);
                let along_slope = if n.y > 0.1 {
                    -(n.x * horizontal.x + n.z * horizontal.z) / n.y
                } else {
                    0.0
                };
                // The tick after a step-up the ground ring may not yet be over the step: hold.
                let gap = if v.step_grace == STEP_HOLD {
                    0.0
                } else {
                    c.ground.gap.max(0.0)
                };
                // The ground is a floor (◆ Dwell, §6.11, owner 2026-11-05): the body's vertical speed
                // is momentum, the speed the layer drove last tick (`target_y`; not the body's,
                // which the solver rolling the capsule over a step's edge lifts, and which the
                // launch check above reads for real kicks), relative to the ground's carry.
                // Following the slope may take away at most `ground_stick_speed` of its rise (a
                // crest, a ramp's lip, a step-up onto a flat top, which lifts the body but keeps
                // its speed), and pull it down by at most that much more than gravity does (a
                // downslope's edge); more either way, and it leaves the ground with its momentum.
                // Closing a gap below (stepping down) is not counted. A slide (a sprint slide, a
                // crouched steep slide) has its own limits (owner, 2026-11-06): none of its rise
                // is taken (it flies off a ramp's top on its own momentum, at the ramp's angle),
                // and it follows every ramp down (glued).
                let (rise_limit, drop_limit) = if sliding {
                    (
                        cfg.movement.slide_stick_rise_speed,
                        cfg.movement.slide_stick_drop_speed,
                    )
                } else {
                    let limit = cfg.movement.ground_stick_speed;
                    (limit, limit)
                };
                let ballistic = v.target_y - v.last_platform_y + gravity * DT;
                let slope = along_slope;
                let lost_rise = ballistic.max(0.0) - slope.max(0.0);
                let pulled_down = ballistic.min(0.0) - slope.min(0.0);
                if lost_rise > rise_limit || pulled_down > drop_limit {
                    v.accumulated_y = v.platform_y + ballistic;
                    c.ground.grounded = false;
                } else {
                    v.accumulated_y = v.platform_y + along_slope - gap / DT;
                }
            }
        } else {
            // Airborne: absorb external vertical forces (not the lift from driving into a block's
            // top edge), then integrate gravity.
            let mut external = body_y - v.target_y;
            if external > 0.0 {
                external -= external.min(drive_lift);
            }
            if external.abs() > ABSORB_THRESHOLD && !c.jump.jumped_this_tick {
                v.accumulated_y += external;
            }
            // The air's drag (§6.15) on the vertical part of the whole velocity.
            let run = flat(c.horizontal.contribution - c.platform.base_velocity).length();
            let whole = libm::sqrtf(run * run + v.accumulated_y * v.accumulated_y);
            v.accumulated_y /= 1.0 + drag * whole * DT;
            v.accumulated_y += gravity * DT;
        }
        if !was_grounded && c.ground.grounded {
            c.events |= events::LANDED;
        }
        v.target_y = v.accumulated_y;
    }

    /// Dwell (§6.10): this tick's hit for the body's velocity `v` going into the step that met the
    /// surface: by default its downward speed into the surface, face-local `max(0, −v.y) · n.y` for
    /// the surface's normal `n` (`damage.impact_measure`; or the whole speed into it,
    /// `max(0, −v · n)`), the
    /// largest over the tick's new contacts, its landing (the ground's normal) and a rise the
    /// ceiling probe stopped. Flight, swimming and climbing are exempt, as they always were from
    /// falls. Only the surfaces `damage.impact_surfaces` names count: by default the ground, a
    /// normal no steeper than `probes.max_slope_angle` (walls, steep faces and ceilings never hit).
    fn step_impact(&mut self, i: usize, _: &mut VoxelWorld, _: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let frame = Self::frame(p);
        let v = frame.v(p.pre_step);
        let c = &p.c;
        let exempt = c.fly.flying || c.swim.swimming || c.climb.climbing;
        let surfaces = p.cfg.damage.impact_surfaces;
        let max_slope = p.cfg.probes.max_slope_angle;
        let measure = p.cfg.damage.impact_measure;
        let mut hit = (0.0f32, Vec3::ZERO);
        let mut meet = |n: Vec3| {
            if surfaces == ImpactSurfaces::Ground && slope_angle(n) > max_slope {
                return; // a wall, a steep face or a ceiling: not the ground
            }
            let speed = match measure {
                // Downward speed only, into a surface facing up (a wall's or a ceiling's is none).
                ImpactMeasure::DownwardIntoSurface => (-v.y).max(0.0) * n.y.max(0.0),
                ImpactMeasure::IntoSurface => -v.dot(n),
            }
            .max(0.0);
            if speed > hit.0 {
                hit = (speed, n);
            }
        };
        if !exempt {
            // The ground probe meets the landing before the capsule does: its hit.
            if c.events & events::LANDED != 0 {
                meet(c.ground.normal);
            }
            for &n in &p.contacts {
                if p.touched.iter().any(|t| t.dot(n) > SAME_CONTACT_DOT) {
                    continue; // the same contact as last tick's: hit once
                }
                let local = frame.v(n.as_vec3());
                if local.y > FLOOR_MIN_UP && p.c.ground.was_grounded {
                    continue; // the ground followed, stepped or slid on, or the landing just met
                }
                meet(local);
            }
        }
        p.touched.clone_from(&p.contacts);
        if hit.0 > 0.0 {
            let c = &mut p.c;
            c.events |= events::IMPACTED;
            c.impact_speed = hit.0;
            c.impact_normal = hit.1;
        }
    }

    // 10 — PPCAggregateSystem
    fn step_aggregate(&mut self, i: usize, _: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_mut().expect("live");
        let c = &mut p.c;
        let target = if c.climb.climbing {
            c.climb.velocity
        } else if c.swim.swimming {
            c.swim.velocity
        } else if c.fly.flying {
            c.fly.velocity
        } else {
            c.horizontal.contribution + Vec3::new(0.0, c.vertical.target_y, 0.0)
        };
        c.target_velocity = target;
        Self::set_vel(physics, p, target);
        p.pre_step = physics.velocity(p.body).as_vec3();
    }

    /// This tick's pushes ([`Players::step_push`]): each body pushed and the velocity it was given
    /// (world, m/s). The client's prediction moves its stand-ins by them.
    pub fn pushes(&self) -> &[(BodyHandle, DVec3)] {
        &self.pushes
    }

    // Dwell — the push (§6.6; docs/BUILT_BODIES.md §6): a Tier 1 body players don't move by contact
    // (held slow on the server, a stand-in in the prediction) the player walks, swims or slides
    // into is pushed toward the player's speed into it (the larger of its velocity and the speed
    // its input asks for: against the body the layers' velocity is cut). The push is a person's:
    // `max_push_force` at a standstill, falling to nothing at that speed (owner, 2026-11-03: a
    // 1 m log slides on land at about 0.5 m/s). On the ground ([`ground_friction`]) it must first
    // beat the body's friction, so a body slides at the speed where the two meet and a heavy one
    // not at all; afloat nothing holds it but its mass and the water's drag (`Felling::float`).
    // The same on the server and in the prediction, which moves its stand-in by the push less the
    // friction (the server's solver takes that friction) rather than meeting a wall the server
    // doesn't have (owner, 2026-11-02: pushing a floating raft jittered). Sideways only (its
    // face-local up kept): standing on a body doesn't press it.
    fn step_push(&mut self, i: usize, world: &mut VoxelWorld, physics: &mut Physics) {
        let p = self.players[i].as_ref().expect("live");
        if p.c.climb.climbing {
            return;
        }
        let frame = Self::frame(p);
        let velocity = frame.v(physics.velocity(p.body).as_vec3()).as_dvec3();
        let speed = if p.c.swim.swimming {
            p.cfg.swim.speed
        } else if p.c.fly.flying || p.c.input.run {
            p.cfg.movement.run_speed
        } else {
            p.cfg.movement.walk_speed
        };
        let wish = (move_direction(&p.c.input) * speed).as_dvec3();
        let max_force = f64::from(p.cfg.movement.max_push_force);
        let dt = f64::from(DT);
        let mut best: Vec<(BodyHandle, DVec3, f64)> = Vec::new();
        for &(body, n) in &p.tier1 {
            if !physics.pushed_by_players(body) {
                continue;
            }
            let n = frame.v(n.as_vec3()).as_dvec3();
            // Its sideways part: toward the body, flat.
            let dir = -DVec3::new(n.x, 0.0, n.z);
            if dir.length() < 0.5 {
                continue; // a floor or a ceiling, not a side
            }
            let dir = dir.normalize();
            let into = velocity.dot(dir).max(wish.dot(dir));
            if into <= 0.0 {
                continue;
            }
            match best.iter_mut().find(|b| b.0 == body) {
                Some(b) if b.2 < into => *b = (body, dir, into),
                Some(_) => {}
                None => best.push((body, dir, into)),
            }
        }
        // A contact lost for a tick or two while still pushing (the body slid a hair ahead) keeps
        // the push: else each gap is a tick of friction alone.
        let grace = p.c.push;
        let push = if let Some((body, dir, _)) = best.first() {
            PushGrace {
                body: Some(*body),
                dir: dir.as_vec3(),
                ticks: PUSH_GRACE_TICKS,
            }
        } else if let Some(body) = grace
            .body
            .filter(|&b| grace.ticks > 0 && physics.pushed_by_players(b))
        {
            let dir = grace.dir.as_dvec3();
            let into = velocity.dot(dir).max(wish.dot(dir));
            if into > 0.0 {
                best.push((body, dir, into));
            }
            PushGrace {
                ticks: grace.ticks - 1,
                ..grace
            }
        } else {
            PushGrace::default()
        };
        self.players[i].as_mut().expect("live").c.push = push;
        let mut follow = 0.0f64; // the speed (along `dir`) the player keeps up with
        let mut follow_dir = DVec3::ZERO;
        for (body, dir, into) in best {
            let mass = physics.mass(body);
            if mass <= 0.0 {
                continue;
            }
            let along = frame
                .v(physics.velocity(body).as_vec3())
                .as_dvec3()
                .dot(dir);
            let want = into - along;
            if want <= 0.0 {
                continue;
            }
            let force = max_force * (1.0 - along.max(0.0) / into);
            let resist = ground_friction(world, physics, frame, body) * physics.gravity();
            let net = force / mass - resist; // m/s²
            if net <= 0.0 {
                continue; // it holds its ground
            }
            let dv = dir * want.min(net * dt);
            let world_dv = frame.v(dv.as_vec3()).as_dvec3();
            if physics.is_dynamic(body) {
                // The solver takes the friction off again.
                let friction = frame.v((dir * resist * dt).as_vec3()).as_dvec3();
                physics.apply_impulse(body, (world_dv + friction) * mass);
            }
            self.pushes.push((body, world_dv));
            let after = along + dv.length();
            if after > follow {
                (follow, follow_dir) = (after, dir);
            }
        }
        // The player keeps up with what it pushes (it walks or swims on behind it): else a body
        // gliding off loses its push and the contact comes and goes, never alike on the server
        // and in the prediction.
        if follow > 0.0 {
            let p = self.players[i].as_mut().expect("live");
            let v = Self::vel(physics, p).as_dvec3();
            let short = follow - v.dot(follow_dir);
            if short > 0.0 {
                let v = (v + follow_dir * short).as_vec3();
                Self::set_vel(physics, p, v);
                p.pre_step = physics.velocity(p.body).as_vec3();
            }
        }
        Self::press(self.players[i].as_ref().expect("live"), physics);
    }

    /// Dwell — standing on a held body presses it down (owner, 2026-11-03: jumping on a log pushes
    /// it down, with a true force): the player's weight (its mass at the bodies' gravity) each
    /// tick, and on landing the momentum the landing took, at the feet, so a raft dips and tips
    /// under a player off its middle. Only a held piece on the server: a body not held takes it
    /// from the contacts, and a stand-in is the server's pose (a dip arrives in its snapshots).
    fn press(p: &Player, physics: &mut Physics) {
        let c = &p.c;
        let GroundRef::Tier1Body(body) = c.ground.ground else {
            return;
        };
        if !c.ground.grounded || !physics.pushed_by_players(body) || !physics.is_dynamic(body) {
            return;
        }
        let mass = f64::from(p.cfg.body.mass);
        let landed = c.events & events::LANDED != 0 && c.events & events::IMPACTED != 0;
        let landing = if landed {
            f64::from(c.impact_speed)
        } else {
            0.0
        };
        let impulse = mass * (physics.gravity() * f64::from(DT) + landing);
        let frame = Self::frame(p);
        let feet = Self::pos(physics, p) - DVec3::Y * f64::from(p.cfg.half_height(c.crouching));
        let down = frame.v(-Vec3::Y).as_dvec3();
        physics.apply_impulse_at(body, down * impulse, frame.p(feet));
    }

    // 11 — PPCStateSystem
    fn step_state(&mut self, i: usize, _: &mut VoxelWorld, _: &mut Physics) {
        let p = self.pl(i);
        let min_angle = p.cfg.slide.min_angle;
        let c = &mut p.c;
        // Moving is relative to the ground carrying the player (its `base_velocity`): standing
        // still on a moving body is idle, walking against its motion still walks.
        let v = c.target_velocity - c.platform.base_velocity;
        c.state = if c.climb.climbing {
            State::Climbing
        } else if c.swim.swimming {
            State::Swimming
        } else if c.fly.flying {
            State::Flying
        } else if c.sliding(min_angle) || c.sprint_slide.active {
            State::Sliding
        } else if c.crouching {
            State::Crouching
        } else if !c.ground.grounded {
            if v.y > 0.0 || c.jump.jumping {
                State::Jumping
            } else {
                State::Falling
            }
        } else if flat(v).length() > MOVING_SPEED {
            if c.input.run {
                State::Running
            } else {
                State::Walking
            }
        } else {
            State::Idle
        };
    }

    // ◆ Dwell — stamina and oxygen (§6.13, ADR 0069): this tick's activity spends stamina, a
    // tick without one rests; the head under water spends air. After the state, so the server
    // and the prediction step it from the same tick's outcome.
    fn step_vitals(&mut self, i: usize, _: &mut VoxelWorld, _: &mut Physics) {
        let rules = self.vitals;
        let p = self.pl(i);
        let cfg = p.cfg;
        let c = &mut p.c;
        let wet = c.swim.swimming && c.swim.submerged > cfg.swim.enter_fraction;
        let activity = if wet {
            // Swim-up is ignored while exhausted, so holding it then doesn't count.
            let up = c.input.jump && c.vitals.can_exert(rules);
            let moving = c.input.move_x != 0.0 || c.input.move_y != 0.0 || up;
            Some(if moving {
                Activity::Swim
            } else {
                Activity::Tread
            })
        } else if c.state == State::Running {
            Some(Activity::Sprint)
        } else {
            None
        };
        // An exhausted swimmer isn't treading: it sinks, resting (swimming on still spends).
        let activity = match activity {
            Some(Activity::Tread) if !c.vitals.can_exert(rules) => None,
            a => a,
        };
        let head_under = c.swim.submerged >= VITALS.head_fraction;
        c.vitals.step(&VITALS, rules, activity, head_under, DT);
    }
}

/// Moves a player from one space's players to another's (MOON_WORLD.md §7.1): despawned from
/// `src`, spawned in `dst` at the grid-local `p`, `v` (already turned into `dst`'s frame) with its
/// controller state, its face there settled (the vertical state mirrored as at a midplane crossing)
/// and `dst`'s gravity scale. Returns its handle in `dst`. The server carries its home players to
/// and from the other grids' spaces through this too, and the client's predictor its own player
/// (`Predictor`, MOON_WORLD.md §7.3), so both carry it alike.
pub fn carry(
    src: (&mut Players, &mut Physics),
    h: PlayerHandle,
    dst: (&mut Players, &mut Physics),
    gravity_scale: f32,
    air_density: Option<f32>,
    p: [f64; 3],
    v: [f64; 3],
) -> PlayerHandle {
    let (src_players, src_physics) = src;
    let (dst_players, dst_physics) = dst;
    let state = *src_players.controller(h);
    let cfg: crate::config::PlayerControllerConfig = *src_players.config(h);
    src_players.despawn(src_physics, h);
    let nh = dst_players.spawn(dst_physics, cfg, DVec3::from(p), state.input.look_yaw);
    let (pd, vd) = (
        DVec3::from(p),
        Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32),
    );
    dst_players.restore(dst_physics, nh, &state, pd, vd);
    dst_players.settle_face(dst_physics, nh);
    dst_players.set_gravity_scale(nh, gravity_scale);
    if let Some(d) = air_density {
        dst_players.set_air_density(nh, d);
    }
    nh
}
