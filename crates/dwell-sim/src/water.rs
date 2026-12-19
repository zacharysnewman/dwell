//! Water as a surface grid (Phase 53 G2, [ADR 0060](../../../docs/adr/0060-water-surface-grid.md),
//! [`WATER_SURFACE_GRID.md`](../../../docs/WATER_SURFACE_GRID.md)): a depth on each 1 m ground
//! column, moving to its four neighbours across their shared faces by the local-inertial
//! shallow-water law (θ-weighting, friction from the flow's whole speed, no faster than critical,
//! a column never sending more than it holds), stepped in water chunks of 16 × 16 columns.
//!
//! - **The world as generated is at rest:** a generated river's or lake's column joins the grid
//!   *held* at the level it was found at (it feeds and drains what's free beside it, as the river
//!   beyond would), costing nothing. An edit frees the water around it; a free column whose level
//!   differs from its rest by more than `releaseM` frees that neighbour too, so a dam's
//!   backwater spreads upstream and its drop downstream as far as they reach.
//! - **Sleep:** a chunk whose free levels held within the sleep band for its calm time sleeps and isn't
//!   stepped; it keeps passing on the flow its edges carried as it fell asleep (`kept`) and its
//!   imbalance then (`drift`), so a river runs through sleeping chunks; what its awake neighbours
//!   send it past what they sent then is kept exactly (`owed`), and it wakes when that would move
//!   its wet columns half the wake band, when it owes half the water it has, or when a shared face
//!   jumps (an edit, a flood front). Waking, it takes what it owes over `releaseS`, in proportion
//!   to its columns' depth. A film out of the rest still running off is never calm (BUGS.md #41b).
//! - **Blocks:** a free column's water is written as water blocks (full cells, its top cell in
//!   eighths) when its level crosses a step, as clients draw water today (G3 gives water its own
//!   layer and mesh).
//! - **Conserved** among free columns exactly; held columns and the loaded world's edge are where
//!   water enters and leaves.
//!
//! - **Data:** its settings and liquids from `shared/fluids/flow.json` (`Settings`, G4).
//!
//! Face-local throughout: a column is (face, x, z) with heights in its face's frame
//! (`FaceFrame::row`), so face B is face A's mirror.

use std::sync::Arc;

use dwell_blocks::StateId;
use dwell_world::currents::ChunkCurrents;
use dwell_world::hash::{HashMap, HashSet};
use dwell_world::{
    CELL_H, CHUNK_SIZE, ChunkCoord, FaceFrame, M, VoxelWorld, chunk_of, m_of_row, row_of_m,
};

pub mod cells;
pub mod debug;
pub mod host;
mod law;

use cells::{Cells, ChunkCells, Kind, Mirror};

pub use dwell_world::flow::{FLOW, FlowData, LiquidFlow};

/// The world map's flow through a face-local column (m³/s): kept for sources (rain, springs) to
/// come; the grid reads the world's generated water itself.
pub type Runoff = Arc<dyn Fn(FaceFrame, i32, i32) -> f64 + Send + Sync>;
/// An untouched river's current (m/s along x and z) at face `f`'s column (x, z) whose water is
/// `depth` m deep, by the world map (Phase 53 G3b; `TerrainGenerator::river_current`).
pub type RiverCurrent = Arc<dyn Fn(FaceFrame, i32, i32, f64) -> Option<[f64; 2]> + Send + Sync>;
/// An untouched river's flow (m²/s along x and z, per metre of width) through face `f`'s column
/// (x, z), by the world map (`TerrainGenerator::river_flow`): carried through the water as
/// generated, so a dam backs the river up by it (docs/WATER_SURFACE_GRID.md §2b).
pub type RiverFlow = Arc<dyn Fn(FaceFrame, i32, i32) -> Option<[f64; 2]> + Send + Sync>;

/// Columns a water chunk spans each way.
pub const CS: i32 = 16;
const CA: usize = (CS * CS) as usize;
const NONE: u32 = u32::MAX;

const G: f32 = 9.81;
const DRY: f32 = 1e-4;
/// A film out of the rest falling this much in a calm window is still running off, not calm (m).
const FILM_FALL: f32 = 1e-4;
/// A draining film out of the rest thinner than this soaks into its bed (m; BUGS.md #41c).
const FILM_SOAK: f32 = 1e-3;
/// A sleeping chunk with less free water than this (m³) owing it doesn't wake for it.
const OWED_MIN: f64 = 0.01;

/// The grid's settings, from its data (`shared/fluids/flow.json`, `dwell_world::flow::FlowData`;
/// what each means is in the file's `$comment`).
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub manning: f32,
    pub theta: f32,
    pub cfl: f32,
    pub max_substeps: usize,
    /// The most column-substeps a tick may take (at least one substep): past it the rest of the
    /// tick's water time is lost (docs/WATER_SURFACE_GRID.md §2b).
    pub step_budget: usize,
    pub sleep_band: f32,
    pub wake_band: f32,
    pub calm_s: f64,
    pub release_s: f64,
    pub jump: f32,
    pub release: f32,
    /// A column whose inflow falls under `rest_cut` of the rest's leaves the rest (its springs
    /// and sinks), and one whose inflow comes back over `rest_back` of it returns (BUGS.md #41).
    pub rest_cut: f32,
    pub rest_back: f32,
    pub edit_reach: i32,
    /// How far a level moves past a drawn step before its cells are written again (m).
    pub hyst: f32,
    /// Slower water than this (m/s) has no current, nor water shallower than `current_depth` (m)
    /// (docs/WATER_SURFACE_GRID.md §2c).
    pub still: f32,
    pub current_depth: f32,
    /// A freed column still in the rest shows the map's current, blended to its own as its depth
    /// leaves its generated depth by up to this (m; `riverCurrentBandM`).
    pub river_band: f32,
    /// The slosh's drag (BUGS.md #41b): a face whose flow reversed within the last `slosh_window`
    /// water s is pulled toward still over `slosh_damp` s (0: none), less as it runs faster than
    /// `slosh_speed` (m/s). A flow one way (a river, a lake levelling) is never dragged.
    pub slosh_damp: f32,
    pub slosh_window: f32,
    /// The near water's law is the Riemann solver (ADR 0081).
    pub riemann: bool,
    pub slosh_speed: f32,
    /// The liquid it draws (the data's first).
    pub liquid: StateId,
}

impl Settings {
    /// The settings of flow data `d`.
    pub fn of(d: &FlowData) -> Self {
        let first = d
            .liquids
            .first()
            .expect("flow data lists a liquid (validated)");
        Settings {
            manning: first.manning as f32,
            theta: d.theta as f32,
            cfl: d.cfl as f32,
            max_substeps: d.max_substeps as usize,
            step_budget: d.step_budget as usize,
            sleep_band: d.sleep_band_m as f32,
            wake_band: d.wake_band_m as f32,
            calm_s: d.calm_s,
            release_s: d.release_s.max(1e-6),
            jump: d.jump_m2s as f32,
            release: d.release_m as f32,
            rest_cut: d.rest_cut as f32,
            rest_back: d.rest_back as f32,
            edit_reach: d.edit_reach as i32,
            hyst: d.fill_hysteresis as f32 * STEP,
            still: d.current_still_ms as f32,
            current_depth: d.current_depth_m as f32,
            river_band: d.river_current_band_m.max(1e-6) as f32,
            slosh_damp: d.slosh_damp_s.max(0.0) as f32,
            slosh_window: d.slosh_window_s.max(0.0) as f32,
            riemann: d.riemann == 1,
            slosh_speed: d.slosh_speed_ms.max(1e-6) as f32,
            liquid: dwell_blocks::require(first.block),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::of(&FLOW)
    }
}

/// A cell's water is drawn in eighths.
const STEP: f32 = CELL_H as f32 / 8.0;
/// Thin water: up to this many eighths deep, drawn as wet ground (dwell-mesh `wet_ground`); it
/// floods no ramp (`flood_near`).
const THIN_STEPS: f32 = 2.0;
/// Rows a column's floor is looked for at most, either way: past any water's depth (owner,
/// 2026-12-02: at 96 rows, 48 m, a removed dam's columns under the playground's 63 m deep lake
/// found no floor and stayed closed, the lake seeping out only where the valley's sides were
/// shallower). Unloaded cells still end the search.
const SCAN_ROWS: i32 = 2048;

/// A cell's kind, or none where the world isn't loaded (the grid's copy, `cells.rs`).
fn cell_kind(world: &Cells, c: [i32; 3]) -> Option<Kind> {
    world.kind(c)
}

/// The world cell of face `f`'s column (x, z) at local row `r`.
fn cell(f: FaceFrame, x: i32, r: i32, z: i32) -> [i32; 3] {
    [x, f.row(r), z]
}

/// The far cell (face B, cell x, cell z) a chunk lies in: far cells are a column of terrain
/// chunks (`flow.json` `farCellM` is the chunk's width).
fn far_key(at: ChunkCoord) -> (bool, i32, i32) {
    let f = FaceFrame::at_row(at.y * CHUNK_SIZE + CHUNK_SIZE / 2);
    (f.is_b(), at.x, at.z)
}

/// The face frame of a far key's face.
fn far_frame(b: bool) -> FaceFrame {
    FaceFrame::of(if b {
        dwell_world::Face::B
    } else {
        dwell_world::Face::A
    })
}

/// The floor under face `f`'s column (x, z) for water at local height `at` (m): the top of the
/// solid run that height meets, or, where it meets open cells, the top of the first solid below.
/// None where the world there isn't loaded or no floor is near.
fn floor_at(world: &Cells, f: FaceFrame, x: i32, z: i32, at: f64) -> Option<f32> {
    let r0 = row_of_m(at);
    match cell_kind(world, cell(f, x, r0, z))? {
        Kind::Solid => {
            let mut r = r0;
            while r < r0 + SCAN_ROWS && cell_kind(world, cell(f, x, r + 1, z))? == Kind::Solid {
                r += 1;
            }
            Some(m_of_row(r + 1) as f32)
        }
        _ => {
            let mut r = r0;
            while r > r0 - SCAN_ROWS {
                if cell_kind(world, cell(f, x, r - 1, z))? == Kind::Solid {
                    return Some(m_of_row(r) as f32);
                }
                r -= 1;
            }
            None
        }
    }
}

/// Whether face `f`'s column (x, z) is ready for a far cell's water at `level` (m) to be handed
/// over: its ground stands above the level there (the cell at the level is solid: it holds none of
/// that water, whatever is above it, loaded or not), or a floor under the level is known. A
/// column whose cell at the level isn't loaded waits (BUGS.md #259).
fn far_column_ready(world: &Cells, f: FaceFrame, x: i32, z: i32, level: f64) -> bool {
    match cell_kind(world, cell(f, x, row_of_m(level), z)) {
        Some(Kind::Solid) => true,
        Some(_) => floor_at(world, f, x, z, level).is_some(),
        None => false,
    }
}

/// How far under a far cell's seed ground `far_sill` starts each column (m): the top of the solid
/// run met there is the column's height (a dam's crest; a bridge's open span counts as the bed
/// under it, a cave as its floor).
const SILL_BELOW_M: f64 = 16.0;

/// The sills of far cell (cx, cz) on face `f` from the loaded blocks (m, face-local): the lowest
/// height water must rise to to cross the cell west to east, and north to south (a dam across a
/// river raises the first to its crest; a house beside the river, a wall with a gap or a bridge
/// leave both). `g0` is the cell's seed ground. Columns not loaded let water through. None if no
/// column is loaded.
fn far_sill(world: &Cells, f: FaceFrame, cx: i32, cz: i32, g0: f32) -> Option<[f32; 2]> {
    const N: usize = CHUNK_SIZE as usize;
    let (xs, zs) = Water::far_span(cx, cz);
    let mut h = vec![f32::NEG_INFINITY; N * N];
    let mut any = false;
    for (j, z) in zs.enumerate() {
        for (i, x) in xs.clone().enumerate() {
            if let Some(t) = floor_at(world, f, x, z, f64::from(g0) - SILL_BELOW_M) {
                h[j * N + i] = t;
                any = true;
            }
        }
    }
    if !any {
        return None;
    }
    // Whether water at `t` crosses: west to east (`we`) or north to south.
    let crosses = |t: f32, we: bool| -> bool {
        let mut seen = vec![false; N * N];
        let mut stack: Vec<usize> = (0..N)
            .map(|k| if we { k * N } else { k })
            .filter(|&c| h[c] <= t)
            .collect();
        for &c in &stack {
            seen[c] = true;
        }
        while let Some(c) = stack.pop() {
            let (i, j) = (c % N, c / N);
            if (we && i == N - 1) || (!we && j == N - 1) {
                return true;
            }
            let mut go = |n: usize| {
                if !seen[n] && h[n] <= t {
                    seen[n] = true;
                    stack.push(n);
                }
            };
            if i > 0 {
                go(c - 1);
            }
            if i + 1 < N {
                go(c + 1);
            }
            if j > 0 {
                go(c - N);
            }
            if j + 1 < N {
                go(c + N);
            }
        }
        false
    };
    let mut levels: Vec<f32> = h.clone();
    levels.sort_by(f32::total_cmp);
    levels.dedup();
    // The lowest level that crosses (the highest always does).
    let lowest = |we: bool| -> f32 {
        let (mut lo, mut hi) = (0, levels.len() - 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if crosses(levels[mid], we) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        levels[lo]
    };
    Some([lowest(true), lowest(false)])
}

/// Whether `n` awake chunks' work is shared among threads (CPU step 4): natively when there are
/// enough of them (`PER_THREAD` a core), or always past one if `most` is set (a test); never in
/// the browser's module.
fn threads_for(n: usize, most: usize) -> usize {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (n, most);
        1
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        const PER_THREAD: usize = 12;
        if most == 0 {
            usize::from(n >= 2 * PER_THREAD) + 1
        } else {
            most.min(n).max(1)
        }
    }
}

/// Runs `f` on each item with its output, shared among rayon's kept pool of threads natively
/// when `threads` is over one (each thread its own scratch from `init`), else in order here. The
/// items' work reads only shared state and writes only its own output, so the result is the same.
fn shared<T: Sync, O: Send, S>(
    items: &[T],
    outs: &mut [O],
    threads: usize,
    init: impl Fn() -> S + Sync + Send,
    f: impl Fn(&mut S, &T, &mut O) + Sync + Send,
) {
    #[cfg(not(target_arch = "wasm32"))]
    if threads > 1 {
        use rayon::prelude::*;
        items
            .par_iter()
            .zip(outs.par_iter_mut())
            .for_each_init(&init, |s, (t, o)| f(s, t, o));
        return;
    }
    let _ = threads;
    let mut s = init();
    for (t, o) in items.iter().zip(outs) {
        f(&mut s, t, o);
    }
}

/// The face law across a face from column a to b: the next discharge (m²/s, + from a to b).
#[allow(clippy::too_many_arguments)]
#[inline]
fn face(
    s: &Settings,
    ga: f32,
    da: f32,
    gb: f32,
    db: f32,
    q: f32,
    qa: f32,
    qb: f32,
    qp: f32,
    sloshing: bool,
    dt: f32,
) -> f32 {
    // Measured from the higher floor, not as surfaces (floor + depth): at 577 m an f32 surface
    // is only good to 6e-5 m, under a film's depth (`DRY` 1e-4), and a far corner of a lake cut
    // open never drained (BUGS.md #234). Floors are whole rows, so their differences are exact.
    let bed = ga.max(gb);
    let (ea, eb) = ((ga - bed) + da, (gb - bed) + db);
    let h = ea.max(eb);
    if h <= DRY || !(h.is_finite()) {
        return 0.0;
    }
    let speed = (q * q + qp * qp).sqrt();
    // The friction's divisor 1 + c·speed / (h²·∛h), folded into one division (`water/law.rs`
    // computes the same, eight faces at a time).
    let d = h * h * h.cbrt();
    let qt = s.theta * q + (1.0 - s.theta) * 0.5 * (qa + qb);
    let mut nq = (qt - G * h * dt * (eb - ea)) * d / (d + G * dt * s.manning * s.manning * speed);
    // The slosh's drag: a face whose flow went back and forth lately is pulled toward still, the
    // more the slower it runs, so a flow one way is never dragged and a big wave hardly (BUGS.md
    // #41b): nq / (1 + w·dt/damp), w = 1 / (1 + u²), u = |nq| / (h·speed), in one division.
    if sloshing && s.slosh_damp > 0.0 {
        let a2 = (h * s.slosh_speed) * (h * s.slosh_speed);
        let e = a2 + nq * nq;
        nq = nq * e / (e + a2 * dt / s.slosh_damp);
    }
    let limit = h * (G * h).sqrt();
    nq.clamp(-limit, limit)
}

/// An awake chunk's settled faces (`Water::settle_chunk`): its flows, and each face toward a
/// sleeping chunk as (column, +z, its flow, whether it jumped).
#[derive(Clone)]
struct SettleOut {
    qx: Box<[f32; CA]>,
    qz: Box<[f32; CA]>,
    px: Box<[f32; CA]>,
    pz: Box<[f32; CA]>,
    edges: Vec<(usize, bool, f32, bool)>,
}

impl Default for SettleOut {
    fn default() -> Self {
        Self {
            qx: Box::new([0.0; CA]),
            qz: Box::new([0.0; CA]),
            px: Box::new([0.0; CA]),
            pz: Box::new([0.0; CA]),
            edges: Vec::new(),
        }
    }
}

/// An awake chunk's columns' net flows, the water's and the rest's (`Water::balance_chunk`).
#[derive(Clone)]
struct BalanceOut {
    net: [f32; CA],
    rest: [f32; CA],
    /// Each column's share as the shares stood, its run-off where it has none, and whether any
    /// share of the chunk changed.
    share: [f32; CA],
    run: [f32; CA],
    changed: bool,
}

impl Default for BalanceOut {
    fn default() -> Self {
        Self {
            net: [0.0; CA],
            rest: [0.0; CA],
            share: [0.0; CA],
            run: [0.0; CA],
            changed: false,
        }
    }
}

/// A chunk's water as it is, or as generated.
fn lay(k: &Chunk, rest: bool) -> &Layer {
    if rest { &k.r } else { &k.w }
}

/// One state of a chunk's water: floors, depths and face flows.
#[derive(Clone)]
struct Layer {
    /// The column's floor (face-local m); NaN: no column (a wall to water).
    floor: [f32; CA],
    depth: [f32; CA],
    /// Discharge across each column's +x and +z face (m²/s), and this substep's.
    qx: Box<[f32; CA]>,
    qz: Box<[f32; CA]>,
    nqx: Box<[f32; CA]>,
    nqz: Box<[f32; CA]>,
    /// The river's flow carried across each column's +x and +z face (m²/s; the map's, through
    /// the faces open to it), and this substep's: kept apart from the law's, which its friction
    /// would otherwise take back.
    px: Box<[f32; CA]>,
    pz: Box<[f32; CA]>,
    npx: Box<[f32; CA]>,
    npz: Box<[f32; CA]>,
    scale: Box<[f32; CA]>,
    /// Water s since each face's flow last reversed (infinite: not seen), for the slosh's drag;
    /// not saved (a loaded world's faces wait for their next reversal).
    tqx: Box<[f32; CA]>,
    tqz: Box<[f32; CA]>,
    /// The Riemann law (ADR 0081): each column's momentum per metre (m²/s; not saved, a loaded
    /// world's water starts from rest) and its faces' momentum fluxes (`law::riemann_faces`).
    hu: Box<[f32; CA]>,
    hv: Box<[f32; CA]>,
    /// Water s since each column's flow last reversed (the Riemann law's slosh drag).
    tc: Box<[f32; CA]>,
    mxl: Box<[f32; CA]>,
    mxr: Box<[f32; CA]>,
    tx: Box<[f32; CA]>,
    mzl: Box<[f32; CA]>,
    mzr: Box<[f32; CA]>,
    tz: Box<[f32; CA]>,
}

impl Layer {
    fn new() -> Self {
        Layer {
            floor: [f32::NAN; CA],
            depth: [0.0; CA],
            qx: Box::new([0.0; CA]),
            qz: Box::new([0.0; CA]),
            nqx: Box::new([0.0; CA]),
            nqz: Box::new([0.0; CA]),
            px: Box::new([0.0; CA]),
            pz: Box::new([0.0; CA]),
            npx: Box::new([0.0; CA]),
            npz: Box::new([0.0; CA]),
            scale: Box::new([1.0; CA]),
            tqx: Box::new([f32::INFINITY; CA]),
            tqz: Box::new([f32::INFINITY; CA]),
            hu: Box::new([0.0; CA]),
            hv: Box::new([0.0; CA]),
            tc: Box::new([f32::INFINITY; CA]),
            mxl: Box::new([0.0; CA]),
            mxr: Box::new([0.0; CA]),
            tx: Box::new([0.0; CA]),
            mzl: Box::new([0.0; CA]),
            mzr: Box::new([0.0; CA]),
            tz: Box::new([0.0; CA]),
        }
    }
}

#[derive(Clone)]
struct Chunk {
    f: FaceFrame,
    cx: i32,
    cz: i32,
    /// E (+x), W, S (+z), N.
    nbr: [u32; 4],
    /// The water as it is.
    w: Layer,
    /// The water as generated, stepped beside it with its depths fixed: a column changes by how
    /// far its flow differs from this one's, so the world as generated is exactly at rest under
    /// the law, wherever it was drawn off a steady flow (a river's steps), and a dam, a cut or a
    /// flood still moves the water (they change its flow, not the rest's). A floor NaN here: a wall
    /// at rest (a column an edit opened).
    r: Layer,
    /// Held at its level (generated water at rest, or the loaded world's edge).
    held: [bool; CA],
    /// A held column's current by the world map's river (G3b; m/s along x and z).
    river: [[f32; 2]; CA],
    /// A generated column's river flow by the world map (m²/s along x and z; `RiverFlow`).
    flow: [[f32; 2]; CA],
    /// Each column's soil water (m; GROUND_WATER.md): rain and standing water soaked into its ground
    /// by its soil (`flow.json` `soils`), drying by evaporation.
    soil: [f32; CA],
    /// The level last written as blocks (NaN: none, or to write).
    drawn: [f32; CA],
    /// How much of the flow the water as generated brings into each column still comes in (0..=1,
    /// `Water::share`): the rest layer's divergence there is scaled by it, so a reach whose
    /// river was cut off upstream keeps none of its springs and sinks (BUGS.md #41). Frozen
    /// while the chunk sleeps, for its account.
    share: [f32; CA],
    /// The calm window's depths and start.
    win: [f32; CA],
    calm_t: f64,
    awake: bool,
    /// Water owed while asleep, then still to come in after waking (m³), and how fast.
    owed: f64,
    rel_rate: f64,
    /// Asleep, the flow each edge face brought into its column as the chunk fell asleep (m/s,
    /// the water's less the rest's by its share; E, W, S, N) and its free columns' whole balance
    /// then (m³/s): a sleeping chunk owes only how far its edges toward awake chunks drift from
    /// what they carried, and keeps its imbalance, so a river running through sleeping chunks
    /// is carried through them, not owed (BUGS.md #41b).
    kept: [[f32; 4]; CA],
    drift: f64,
    /// Faces computed this substep (this chunk's own, or its edges toward awake neighbours).
    active: u8,
    /// Its rest layer may move: some face of it carried flow at its last law, or a rest column was
    /// set since. A chunk whose rest is still, beside neighbours whose rests are still, skips the
    /// rest's law (its flows stay zero; owner, 2026-11-30, fix 3: the rest's law was ~30% of a
    /// 64-block dam break's flow, most of it a held lake's rest that never moves).
    rest_moving: bool,
}

impl Chunk {
    fn new(f: FaceFrame, cx: i32, cz: i32) -> Box<Self> {
        Box::new(Chunk {
            f,
            cx,
            cz,
            nbr: [NONE; 4],
            w: Layer::new(),
            r: Layer::new(),
            held: [false; CA],
            river: [[0.0; 2]; CA],
            flow: [[0.0; 2]; CA],
            soil: [0.0; CA],
            drawn: [f32::NAN; CA],
            share: [1.0; CA],
            win: [0.0; CA],
            calm_t: -1.0,
            awake: false,
            owed: 0.0,
            rel_rate: 0.0,
            kept: [[0.0; 4]; CA],
            drift: 0.0,
            active: 0,
            rest_moving: true,
        })
    }
    fn xz(&self, l: usize) -> (i32, i32) {
        (
            self.cx * CS + (l as i32 % CS),
            self.cz * CS + (l as i32 / CS),
        )
    }
    fn wet(&self) -> usize {
        (0..CA)
            .filter(|&l| self.w.depth[l] > DRY && !self.w.floor[l].is_nan())
            .count()
    }
}

/// A water cell written: its new state, and the byte (`cells::byte_of`) of what it replaced; or,
/// with `flood`, a block holding water in its open part (a ramp) set flooded or dry, its state
/// found from the world's (`flooded` by name; `state` unused).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write {
    pub cell: [i32; 3],
    pub state: StateId,
    pub was: u8,
    pub flood: Option<bool>,
}

impl Write {
    /// The state this write leaves in a world whose cell is `now`, or None if it no longer applies
    /// (overtaken: the cell made solid, or no longer a block holding water).
    pub fn apply_to(&self, now: StateId) -> Option<StateId> {
        let b = cells::byte_of(now);
        match self.flood {
            None => (cells::kind_of(b) != Kind::Solid).then_some(self.state),
            Some(wet) => {
                cells::holds(b).or(cells::passes(b))?;
                dwell_blocks::with_property(now, "flooded", if wet { "true" } else { "false" })
            }
        }
    }
}

/// An outward kick to the water round a point (a blast, docs/EXPLOSIVES.md §3; §2e of
/// docs/WATER_SURFACE_GRID.md): every face between two columns within `reach` (m) of `at` gets
/// discharge away from it, `speed` (m/s) × its depth × (1 − d / reach), d its distance (the
/// columns' water span's, vertically); the columns within it are freed and their chunks woken.
/// Only discharge is added, so it moves water and conserves it; the law then carries the wave on.
/// Held water within `free` (m, across) is freed too: held water stays at its level and would take
/// the wave in, so freed it reflects off the banks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// The point (world m).
    pub at: [f64; 3],
    pub reach: f64,
    pub speed: f64,
    pub free: f64,
}

/// A spring or a sink a scene places (owner, 2026-11-30: "A real spring", for the aqueduct river;
/// scene data only): the free columns within `radius` (m) of `at` (world x, z) on face `f`, their
/// floors found under `top_m` (face-local m). A spring pours `rate` m³/s into them, shared evenly;
/// a sink takes every drop that reaches them (`rate` None) or drains them at most `-rate` m³/s
/// (a negative rate: one turned down in creative, owner 2026-12-03). They keep their chunks awake.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub f: FaceFrame,
    pub at: [f64; 2],
    pub top_m: f64,
    pub radius: f64,
    pub rate: Option<f64>,
}

/// A water chunk's key in `VoxelWorld::currents`: (face B, chunk x, chunk z).
pub type CurrentsKey = (bool, i32, i32);

/// What [`Water::region`] found.
#[derive(Debug, Default, Clone, Copy)]
pub struct Region {
    /// m³ standing (columns deeper than the threshold) and in the soil.
    pub water: f64,
    pub soil: f64,
    /// Columns with a floor, and those wet.
    pub columns: u32,
    pub wet: u32,
    /// The highest and lowest wet surface (m; ±∞ when none is wet).
    pub hi: f64,
    pub lo: f64,
    /// The fastest wet column's speed (m/s).
    pub speed: f64,
    /// Any of its chunks awake.
    pub awake: bool,
}

/// What one [`Water::step`] did.
#[derive(Debug, Default)]
pub struct Step {
    /// The water time run (s): all it was given, unless the budget stopped it short.
    pub ran: f64,
    pub writes: Vec<Write>,
    /// The awake chunks' currents (and those of chunks whose held water joined).
    pub currents: Vec<(CurrentsKey, Option<ChunkCurrents>)>,
}

/// The water of a world (both faces).
#[derive(Default)]
pub struct Water {
    /// Its settings (`Settings::default()`: the data's).
    cfg: Settings,
    /// The law's faces for each awake chunk this substep (`law_awake`), kept between substeps.
    law_out: Vec<law::Faces>,
    /// The limiter's scales of each awake chunk this substep (`momentum`), kept between substeps.
    #[allow(clippy::vec_box)] // swapped into the layers' boxes, not copied
    limit_out: Vec<Box<[f32; CA]>>,
    /// The settled faces of each awake chunk this substep (`settle`), kept between substeps.
    settle_out: Vec<SettleOut>,
    /// Each awake chunk's columns' net flows this substep (the balance's).
    balance_out: Vec<BalanceOut>,
    /// The most threads the law may share its chunks among (0: as the machine has cores).
    max_threads: usize,
    chunks: Vec<Box<Chunk>>,
    index: HashMap<(FaceFrame, i32, i32), u32>,
    /// Cells edits changed since the last tick.
    touched: Vec<[i32; 3]>,
    runoff: Option<Runoff>,
    /// The far water (SPRING_RIVERS.md §10): both faces' water over the whole disc on big cells,
    /// when `flow.json` `farOn` is 1 and the world has a map.
    pub far: Option<Box<crate::farwater::FarWater>>,
    /// The far cells loaded world covers: (face B, cell x, cell z) → how many of its chunks are
    /// loaded; the newly covered, to take their far water at the next step; and each edge's last
    /// discharge (m²/s; E, W, S, N).
    far_cover: HashMap<(bool, i32, i32), u32>,
    far_new: Vec<(bool, i32, i32)>,
    /// How many of each far cell's chunks are loaded; a cell is handed over (`far_cover`) only
    /// once the chunks holding its water are (`far_ready`), and waits in `far_wait` till then.
    far_loaded: HashMap<(bool, i32, i32), u32>,
    far_wait: HashSet<(bool, i32, i32)>,
    far_q: HashMap<(bool, i32, i32, u8), f32>,
    /// Water a covered far cell owes its near columns (m³) and the level it pours to (m).
    far_owed: HashMap<(bool, i32, i32), (f64, f64)>,
    /// m³ of standing water the soil soaked up (GROUND_WATER.md; counts for tests).
    pub soaked: f64,
    /// m³ the soil lost to evaporation (counts for tests: the behaviour suite's balance).
    pub evaporated: f64,
    /// What rain did on the loaded columns, for debug water (`debug.rs`).
    pub rain_log: debug::RainLog,
    /// m³ the far water poured into the near and took from it (counts for tests).
    pub far_in: f64,
    pub far_out: f64,
    /// Held water's currents by the world map's rivers (G3b); none: held water is still.
    rivers: Option<RiverCurrent>,
    /// Generated rivers' flow, carried through the water as generated (§2b); none: still.
    flows: Option<RiverFlow>,
    /// Chunks whose held water joined since their currents were last published.
    fresh: HashSet<usize>,
    /// Water time (s).
    t: f64,
    /// The grid's copy of the world it reads (ADR 0062, `cells.rs`).
    cells: Cells,
    /// Chunks loaded since the last tick, whose water is still to read.
    loaded: Vec<ChunkCoord>,
    /// What [`Water::tick`] told the copy of a world it reads itself.
    mirror: Mirror,
    /// Chunks [`Water::tick`] treats as unloaded though the world holds them (the behaviour
    /// suite's walk-away, docs/WATER_BEHAVIOUR_SUITE.md).
    pub away: HashSet<ChunkCoord>,
    /// Kicks given since the last step (`Water::wave`), applied at the next.
    waves: Vec<Wave>,
    /// The springs and sinks (`Water::set_sources`).
    sources: Vec<Source>,
    /// Counters (diagnostics, tests).
    pub substeps: u64,
    pub wakes: u64,
    pub released: u64,
    /// Where the steps' time went (ms, summed; a measurement reads and clears them): the edits,
    /// loads and kicks taken in, the flow's substeps, the currents published, the cells drawn.
    pub cost: StepCost,
    /// Water poured by springs and taken by sinks (m³, summed; tests).
    pub poured: f64,
    pub sunk: f64,
    /// Column-substeps run (each awake chunk's columns × the substeps), summed.
    pub column_steps: u64,
}

/// Where [`Water::step`]'s time went (ms, summed over steps).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepCost {
    pub prep_ms: f64,
    pub flow_ms: f64,
    pub currents_ms: f64,
    pub draw_ms: f64,
    pub writes: u64,
    /// Columns drawn again (their level moved past the hysteresis) and the rows they visited.
    pub draw_cols: u64,
    pub draw_rows: u64,
    /// The flow's parts (ms, within `flow_ms`): the face law over the water as it is and over the
    /// rest (the water as generated), the settle (both), and the balance and the rest of a substep.
    pub law_ms: f64,
    pub rest_law_ms: f64,
    pub settle_ms: f64,
    pub balance_ms: f64,
    /// Chunks whose rest's law was computed (summed over substeps).
    pub rest_law_chunks: u64,
}

impl std::fmt::Debug for Water {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Water")
            .field("chunks", &self.chunks.len())
            .field("t", &self.t)
            .finish()
    }
}

impl Water {
    pub fn new() -> Self {
        Self::default()
    }

    /// Water with settings other than the data's (a fixture, a tool).
    pub fn with_settings(cfg: Settings) -> Self {
        Self {
            cfg,
            ..Self::default()
        }
    }

    /// The water of a world of generator `generator_version` and `world_seed`: with the world
    /// map's flow and its untouched rivers' currents (G3b) where it has one, plain otherwise (a
    /// flat world, a fixture's generator: `map` false).
    pub fn for_world(generator_version: u32, world_seed: u64, map: bool) -> Self {
        let terrain = map
            .then(|| dwell_worldgen::BifacialTerrain::for_generator(generator_version, world_seed))
            .flatten();
        let Some(terrain) = terrain else {
            return Self::new();
        };
        let far = (FLOW.far_on == 1).then(|| {
            Box::new(crate::farwater::FarWater::for_terrain(
                world_seed,
                terrain.local(dwell_world::Face::A),
                terrain.local(dwell_world::Face::B),
                FLOW.far_cell_m as f32,
            ))
        });
        let map = Arc::new(terrain);
        let rivers = map.clone();
        let flows = map.clone();
        let mut water = Self::with_runoff(Arc::new(move |f: FaceFrame, x, z| {
            map.local(f.face).discharge_at(x, z)
        }))
        // Untouched rivers' currents (Phase 53 G3b).
        .with_rivers(Arc::new(move |f: FaceFrame, x, z, depth| {
            rivers.local(f.face).river_current(x, z, depth)
        }))
        // ... and the flow they carry, which a dam backs up.
        .with_river_flow(Arc::new(move |f: FaceFrame, x, z| {
            flows.local(f.face).river_flow(x, z)
        }));
        water.far = far;
        water
    }

    /// Water with the world map's flow (kept for sources to come).
    pub fn with_runoff(runoff: Runoff) -> Self {
        Self {
            runoff: Some(runoff),
            ..Self::default()
        }
    }

    /// Held water runs as the world map's rivers say (G3b): its currents, for swimmers and bodies.
    pub fn with_rivers(mut self, rivers: RiverCurrent) -> Self {
        self.rivers = Some(rivers);
        self
    }

    /// Generated rivers carry the world map's flow (§2b): through the water as generated and the
    /// water as it is alike, so an untouched river stays as it is, and what a dam stops of it
    /// backs up behind it.
    pub fn with_river_flow(mut self, flows: RiverFlow) -> Self {
        self.flows = Some(flows);
        self
    }

    /// The world map's flow through face-local column (x, z), if known (m³/s).
    pub fn runoff_at(&self, f: FaceFrame, x: i32, z: i32) -> Option<f64> {
        self.runoff.as_ref().map(|r| r(f, x, z))
    }

    fn chunk_index(&mut self, f: FaceFrame, cx: i32, cz: i32) -> usize {
        if let Some(&i) = self.index.get(&(f, cx, cz)) {
            return i as usize;
        }
        let i = self.chunks.len();
        let mut c = Chunk::new(f, cx, cz);
        for (k, (dx, dz)) in [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
            if let Some(&n) = self.index.get(&(f, cx + dx, cz + dz)) {
                c.nbr[k] = n;
                self.chunks[n as usize].nbr[k ^ 1] = i as u32;
            }
        }
        self.chunks.push(c);
        self.index.insert((f, cx, cz), i as u32);
        i
    }

    fn find(&self, f: FaceFrame, x: i32, z: i32) -> Option<(usize, usize)> {
        let &c = self.index.get(&(f, x.div_euclid(CS), z.div_euclid(CS)))?;
        Some((
            c as usize,
            (z.rem_euclid(CS) * CS + x.rem_euclid(CS)) as usize,
        ))
    }

    fn column(&mut self, f: FaceFrame, x: i32, z: i32) -> (usize, usize) {
        let c = self.chunk_index(f, x.div_euclid(CS), z.div_euclid(CS));
        (c, (z.rem_euclid(CS) * CS + x.rem_euclid(CS)) as usize)
    }

    /// The water level at face-local column (x, z), if it holds water (m, face-local).
    pub fn level_at(&self, f: FaceFrame, x: i32, z: i32) -> Option<f64> {
        let (c, l) = self.find(f, x, z)?;
        let k = &self.chunks[c];
        (!k.w.floor[l].is_nan() && k.w.depth[l] > DRY)
            .then(|| f64::from(k.w.floor[l] + k.w.depth[l]))
    }

    /// Face-local column (x, z)'s floor and depth as the grid holds them (m; floor NaN: no open
    /// column there), if its chunk is held (tests and probes).
    pub fn column_at(&self, f: FaceFrame, x: i32, z: i32) -> Option<(f32, f32)> {
        let (c, l) = self.find(f, x, z)?;
        let k = &self.chunks[c];
        Some((k.w.floor[l], k.w.depth[l]))
    }

    /// Face-local column (x, z)'s flows over its +x and +z faces (m²/s; tests and probes).
    pub fn flows_at(&self, f: FaceFrame, x: i32, z: i32) -> Option<(f32, f32)> {
        let (c, l) = self.find(f, x, z)?;
        let k = &self.chunks[c];
        Some((k.w.qx[l], k.w.qz[l]))
    }

    /// Whether face-local column (x, z) is held (generated water at rest).
    pub fn held_at(&self, f: FaceFrame, x: i32, z: i32) -> bool {
        self.find(f, x, z)
            .is_some_and(|(c, l)| self.chunks[c].held[l])
    }

    /// The water stored in free columns (m³): conserved but for what held columns trade.
    pub fn free_volume(&self) -> f64 {
        self.chunks
            .iter()
            .map(|k| {
                (0..CA)
                    .filter(|&l| !k.w.floor[l].is_nan() && !k.held[l])
                    .map(|l| f64::from(k.w.depth[l]))
                    .sum::<f64>()
                    + k.owed
            })
            .sum()
    }

    /// The water in the loaded columns' soil (m³; tests: the behaviour suite's balance).
    pub fn soil_volume(&self) -> f64 {
        self.chunks
            .iter()
            .map(|k| k.soil.iter().map(|&s| f64::from(s)).sum::<f64>())
            .sum()
    }

    /// Standing water (m³) and soil water (m³) in face `f`'s columns `x0..x1` × `z0..z1`, and the
    /// highest and lowest surface of its wet columns (m): the behaviour suite's region checks.
    pub fn region(
        &self,
        f: FaceFrame,
        [x0, z0]: [i32; 2],
        [x1, z1]: [i32; 2],
        min_depth: f32,
    ) -> Region {
        let mut out = Region {
            lo: f64::INFINITY,
            hi: f64::NEG_INFINITY,
            ..Region::default()
        };
        for z in z0..z1 {
            for x in x0..x1 {
                let Some((c, l)) = self.find(f, x, z) else {
                    continue;
                };
                let k = &self.chunks[c];
                out.soil += f64::from(k.soil[l]);
                if k.w.floor[l].is_nan() {
                    continue;
                }
                out.columns += 1;
                out.awake |= k.awake;
                let d = k.w.depth[l];
                if d > min_depth {
                    out.water += f64::from(d);
                    out.wet += 1;
                    let top = f64::from(k.w.floor[l]) + f64::from(d);
                    out.lo = out.lo.min(top);
                    out.hi = out.hi.max(top);
                    let v = if k.held[l] {
                        k.river[l].map(f64::from)
                    } else {
                        let dd = f64::from(d.max(1e-6));
                        [f64::from(k.w.hu[l]) / dd, f64::from(k.w.hv[l]) / dd]
                    };
                    out.speed = out.speed.max(v[0].hypot(v[1]));
                }
            }
        }
        out
    }

    /// Held columns, and the water they hold (diagnostics, tests).
    pub fn held(&self) -> (usize, f64) {
        let mut n = 0;
        let mut v = 0.0;
        for k in &self.chunks {
            for l in 0..CA {
                if k.held[l] && !k.w.floor[l].is_nan() {
                    n += 1;
                    v += f64::from(k.w.depth[l]);
                }
            }
        }
        (n, v)
    }

    /// Whether the water chunk holding face-local column (x, z) is awake (diagnostics, tests).
    pub fn awake_at(&self, f: FaceFrame, x: i32, z: i32) -> bool {
        self.find(f, x, z)
            .is_some_and(|(c, _)| self.chunks[c].awake)
    }

    /// Chunks awake (diagnostics, tests).
    pub fn awake_chunks(&self) -> usize {
        self.chunks.iter().filter(|k| k.awake).count()
    }

    /// Cells edits changed (their old states), to free the water near them next tick.
    pub fn touch(&mut self, cells: impl IntoIterator<Item = ([i32; 3], StateId)>) {
        self.touched.extend(cells.into_iter().map(|(c, _)| c));
    }

    /// The world's chunks water wants loaded: those of awake water and those beside it (so moving
    /// water goes on with no player near, and spreads on into the world beside it).
    pub fn wanted_chunks(&self) -> Vec<ChunkCoord> {
        let mut out: HashSet<ChunkCoord> = HashSet::default();
        for k in self.chunks.iter().filter(|k| k.awake) {
            for l in 0..CA {
                if k.w.floor[l].is_nan() || k.w.depth[l] <= DRY {
                    continue;
                }
                let (x, z) = k.xz(l);
                let r = row_of_m(f64::from(k.w.floor[l] + k.w.depth[l]));
                // its own chunk and those beside it (where it may spread next)
                for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let c = cell(k.f, x + dx, r, z + dz);
                    out.insert(chunk_of(c[0], c[1], c[2]));
                }
            }
        }
        let mut out: Vec<ChunkCoord> = out.into_iter().collect();
        out.sort_by_key(|c| (c.x, c.y, c.z));
        out
    }

    /// A summary of the water near world cell `at` (a diagnostic).
    pub fn report(&self, at: [i32; 3], radius: i32) -> String {
        let num = |v: f64| {
            if v.is_finite() {
                format!("{}", (v * 1000.0).round() / 1000.0)
            } else {
                "null".to_owned()
            }
        };
        let f = FaceFrame::at_row(at[1]);
        let mut columns = Vec::new();
        for z in at[2] - radius..=at[2] + radius {
            for x in at[0] - radius..=at[0] + radius {
                let Some((c, l)) = self.find(f, x, z) else {
                    continue;
                };
                let k = &self.chunks[c];
                if k.w.floor[l].is_nan() {
                    continue;
                }
                columns.push(format!(
                    r#"{{"x":{x},"z":{z},"floor":{},"level":{},"rest":{},"held":{},"awake":{}}}"#,
                    num(f64::from(k.w.floor[l])),
                    num(f64::from(k.w.floor[l] + k.w.depth[l])),
                    num(f64::from(k.r.floor[l] + k.r.depth[l])),
                    k.held[l],
                    k.awake
                ));
            }
        }
        let (held, held_m3) = self.held();
        // The far handover here (BUGS.md #259): the far cell under `at`, whether it is handed over,
        // waiting, and its level and first column with no floor known under it.
        let far = {
            let f = FaceFrame::at_row(at[1]);
            let key = (
                f.is_b(),
                at[0].div_euclid(CHUNK_SIZE),
                at[2].div_euclid(CHUNK_SIZE),
            );
            let far_cell = self.far.as_ref().and_then(|far| {
                far.faces[usize::from(key.0)].known_cell(i64::from(key.1), i64::from(key.2))
            });
            let missing = far_cell.and_then(|(g, d)| {
                let level = f64::from(g + d);
                Self::far_cols(key.1, key.2)
                    .into_iter()
                    .find(|&(x, z)| !far_column_ready(&self.cells, f, x, z, level))
            });
            let missing_at = missing.map(|(x, z)| {
                let level = far_cell.map_or(0.0, |(g, d)| f64::from(g + d));
                let r = row_of_m(level);
                let kinds: Vec<String> = (r - 4..=r + 2)
                    .map(|rr| match cell_kind(&self.cells, cell(f, x, rr, z)) {
                        Some(k) => format!("\"{k:?}\""),
                        None => "null".into(),
                    })
                    .collect();
                format!(
                    r#"{{"x":{x},"z":{z},"row":{r},"rows_from_level_minus_4":[{}]}}"#,
                    kinds.join(",")
                )
            });
            format!(
                r#"{{"cell":[{},{}],"loaded":{},"covered":{},"waiting":{},"wait_all":{},"cover_all":{},"ground":{},"depth":{},"not_ready":{},"cell_chunks":{}}}"#,
                key.1,
                key.2,
                self.far_loaded.get(&key).copied().unwrap_or(0),
                self.far_cover.contains_key(&key),
                self.far_wait.contains(&key),
                self.far_wait.len(),
                self.far_cover.len(),
                far_cell.map_or("null".into(), |c| num(f64::from(c.0))),
                far_cell.map_or("null".into(), |c| num(f64::from(c.1))),
                missing_at.unwrap_or_else(|| "null".into()),
                self.cells.len()
            )
        };
        format!(
            r#"{{"model":"surface grid (docs/WATER_SURFACE_GRID.md), heights face-local m","far":{far},"chunks":{},"awake":{},"t":{},"free_m3":{},"held":{held},"held_m3":{},"substeps":{},"wakes":{},"released":{},"at":[{},{},{}],"columns":[{}]}}"#,
            self.chunks.len(),
            self.awake_chunks(),
            num(self.t),
            num(self.free_volume()),
            num(held_m3),
            self.substeps,
            self.wakes,
            self.released,
            at[0],
            at[1],
            at[2],
            columns.join(",")
        )
    }

    /// One water tick of `dt` s of water time on a world it reads itself (inline: tests, tools):
    /// its copy of the world brought up to date (`cells::Mirror`), then [`Water::step`] within the
    /// step budget, its writes and currents put in `world`. Returns the cells written.
    pub fn tick(
        &mut self,
        world: &mut VoxelWorld,
        _players: &[[f64; 3]],
        dt: f64,
    ) -> Vec<([i32; 3], StateId)> {
        let mut mirror = std::mem::take(&mut self.mirror);
        for ch in mirror.sync_except(world, &self.away) {
            self.change(ch);
        }
        self.mirror = mirror;
        let step = self.step(dt, self.cfg.step_budget);
        for (key, c) in step.currents {
            world.currents.set(key, c);
        }
        step.writes
            .into_iter()
            .filter_map(|w| {
                let m = w.apply_to(world.get_voxel_if_loaded(w.cell))?;
                world.write_voxel(w.cell[0], w.cell[1], w.cell[2], m);
                Some((w.cell, m))
            })
            .collect()
    }

    /// A change to the grid's copy of the world: a chunk loaded (`fresh`: its water is read at
    /// the next step) or sent again, or unloaded.
    pub fn change(&mut self, ch: cells::Change) {
        match ch {
            cells::Change::Load { at, cells, fresh } => self.load(at, cells, fresh),
            cells::Change::Unload(at) => self.unload(at),
        }
    }

    /// A chunk's cells into the copy; `fresh`, its water is read at the next step.
    pub fn load(&mut self, at: ChunkCoord, cells: ChunkCells, fresh: bool) {
        let new = !self.cells.contains(at);
        self.cells.insert(at, cells);
        if new && self.far.is_some() {
            // A cell not yet handed over is looked at again: this chunk may hold its water.
            let key = far_key(at);
            *self.far_loaded.entry(key).or_insert(0) += 1;
            if !self.far_cover.contains_key(&key) && !self.far_new.contains(&key) {
                self.far_wait.remove(&key);
                self.far_new.push(key);
            }
        }
        if fresh {
            self.loaded.push(at);
        }
    }

    pub fn unload(&mut self, at: ChunkCoord) {
        if self.far.is_some() && self.cells.contains(at) {
            let key = far_key(at);
            if let Some(n) = self.far_loaded.get_mut(&key) {
                *n -= 1;
                if *n == 0 {
                    self.far_loaded.remove(&key);
                    self.far_wait.remove(&key);
                    self.far_new.retain(|&k| k != key);
                    if self.far_cover.remove(&key).is_some() {
                        self.far_uncover(key);
                    }
                }
            }
        }
        self.cells.remove(at);
        self.loaded.retain(|&c| c != at);
    }

    /// An edited cell (its new state's byte, `cells::byte_of`): set in the copy, and its column
    /// touched (the water near it freed at the next step).
    pub fn edited(&mut self, cell: [i32; 3], byte: u8) {
        self.cells.set(cell, byte);
        self.touched.push(cell);
    }

    /// A kick to the water round a point, given at the next step ([`Wave`]).
    /// A dev tool (`In::FarFill`, `__dwell.scene('farfill', …)`): the far cells within `r` cells
    /// of face `b`'s cell (cx, cz) not handed to the near water filled to `rise` m over that
    /// cell's ground, as a pond the far water made while no one was near. Returns the m³ put in.
    pub fn far_fill(&mut self, b: bool, cx: i32, cz: i32, r: i32, rise: f32) -> f64 {
        let Some(far) = self.far.as_mut() else {
            return 0.0;
        };
        let g = &mut far.faces[usize::from(b)];
        let (g0, _) = g.cell(i64::from(cx), i64::from(cz));
        let mut put = 0.0;
        for dz in -r..=r {
            for dx in -r..=r {
                let (x, z) = (cx + dx, cz + dz);
                if self.far_cover.contains_key(&(b, x, z)) {
                    continue;
                }
                let (gr, d) = g.cell(i64::from(x), i64::from(z));
                let want = (g0 + rise - gr).max(0.0);
                if want > d {
                    put += g.set_depth(i64::from(x), i64::from(z), want);
                }
            }
        }
        put
    }

    /// The far cells edits touched: their ground measured again from the blocks (`far_sill`), so
    /// a dam left behind holds back the far water (WORK_QUEUE 0.79 problem 6).
    fn far_measure(&mut self, touched: &[[i32; 3]]) {
        let Some(far) = self.far.as_mut() else { return };
        let mut keys: HashSet<(bool, i32, i32)> = HashSet::default();
        for c in touched {
            let b = FaceFrame::at_row(c[1]).is_b();
            keys.insert((b, c[0].div_euclid(CHUNK_SIZE), c[2].div_euclid(CHUNK_SIZE)));
        }
        let mut keys: Vec<(bool, i32, i32)> = keys.into_iter().collect();
        keys.sort();
        for (b, cx, cz) in keys {
            let g = &mut far.faces[usize::from(b)];
            let g0 = g.generated(i64::from(cx), i64::from(cz));
            if g0 >= crate::farwater::WALL {
                continue;
            }
            let sill = far_sill(&self.cells, far_frame(b), cx, cz, g0);
            g.set_measured(i64::from(cx), i64::from(cz), sill);
        }
    }

    /// A far cell's near columns (face-local x, z).
    fn far_cols(cx: i32, cz: i32) -> Vec<(i32, i32)> {
        let (xs, zs) = Self::far_span(cx, cz);
        zs.flat_map(|z| xs.clone().map(move |x| (x, z))).collect()
    }

    /// A far cell's near columns: x and z ranges (face-local).
    fn far_span(cx: i32, cz: i32) -> (std::ops::Range<i32>, std::ops::Range<i32>) {
        (
            cx * CHUNK_SIZE..(cx + 1) * CHUNK_SIZE,
            cz * CHUNK_SIZE..(cz + 1) * CHUNK_SIZE,
        )
    }

    /// A far cell uncovered (its last chunk unloaded): the near water there, summed and taken
    /// from the near columns, goes to the far cell.
    fn far_uncover(&mut self, (b, cx, cz): (bool, i32, i32)) {
        let f = far_frame(b);
        let (xs, zs) = Self::far_span(cx, cz);
        let mut v = 0.0f64;
        for z in zs {
            for x in xs.clone() {
                if let Some((c, l)) = self.find(f, x, z) {
                    let k = &mut self.chunks[c];
                    if !k.w.floor[l].is_nan() {
                        v += f64::from(k.w.depth[l]);
                        k.w.depth[l] = 0.0;
                    }
                }
            }
        }
        if let Some(far) = self.far.as_mut() {
            far.faces[usize::from(b)].uncover(i64::from(cx), i64::from(cz), v);
        }
    }

    /// Adds `v` m³ to face `f`'s columns `cols` that open under `top` (m; made where the world
    /// has a floor for them), spread evenly or, `fill_to`, by how far each lies under `top` (a
    /// covered far cell's water poured to its level); returns what was added.
    fn far_pour(
        &mut self,
        f: FaceFrame,
        cols: &[(i32, i32)],
        top: f64,
        v: f64,
        fill_to: bool,
    ) -> f64 {
        let mut got: Vec<((usize, usize), f64)> = Vec::new();
        for &(x, z) in cols {
            let have = self
                .find(f, x, z)
                .filter(|&(c, l)| !self.chunks[c].w.floor[l].is_nan());
            let col = match have {
                Some(col) => col,
                None => {
                    let Some(fl) = floor_at(&self.cells, f, x, z, top) else {
                        continue;
                    };
                    let (c, l) = self.column(f, x, z);
                    let k = &mut self.chunks[c];
                    k.w.floor[l] = fl;
                    k.w.depth[l] = 0.0;
                    if k.r.floor[l].is_nan() {
                        k.r.floor[l] = fl;
                        k.r.depth[l] = 0.0;
                        k.rest_moving = true;
                    }
                    (c, l)
                }
            };
            let k = &self.chunks[col.0];
            let w = if fill_to {
                (top - f64::from(k.w.floor[col.1] + k.w.depth[col.1])).max(0.0)
            } else {
                1.0
            };
            if w > 0.0 {
                got.push((col, w));
            }
        }
        let total: f64 = got.iter().map(|g| g.1).sum();
        if total <= 0.0 || v <= 0.0 {
            return 0.0;
        }
        // Poured to `top`, no higher: the room under it is the most it takes (each column a square
        // metre, its weight the metres under `top`; BUGS.md #259).
        let v = if fill_to { v.min(total) } else { v };
        for ((c, l), w) in got {
            self.chunks[c].w.depth[l] += (v * w / total) as f32;
            self.free(c, l);
        }
        self.far_in += v;
        v
    }

    /// Takes up to `v` m³ from face `f`'s wet columns `cols`, each by its share of their water;
    /// returns what was taken.
    fn far_take(&mut self, f: FaceFrame, cols: &[(i32, i32)], v: f64) -> f64 {
        let wet: Vec<(usize, usize)> = cols
            .iter()
            .filter_map(|&(x, z)| self.find(f, x, z))
            .filter(|&(c, l)| {
                !self.chunks[c].w.floor[l].is_nan() && self.chunks[c].w.depth[l] > DRY
            })
            .collect();
        let have: f64 = wet
            .iter()
            .map(|&(c, l)| f64::from(self.chunks[c].w.depth[l]))
            .sum();
        if have <= 0.0 || v <= 0.0 {
            return 0.0;
        }
        let take = v.min(have);
        let keep = (1.0 - take / have) as f32;
        for (c, l) in wet {
            self.chunks[c].w.depth[l] *= keep;
            self.free(c, l);
        }
        self.far_out += take;
        take
    }

    /// The near and far water's exchange for a water tick of `dt` s (SPRING_RIVERS.md §10): the
    /// newly covered far cells hand their water to the near columns (less what those held when
    /// they were last handed back), each edge between a covered and an uncovered far cell carries
    /// the law's flow between the far cell and the near water along it, then the far water runs.
    fn far_couple(&mut self, dt: f64) {
        let Some(mut far) = self.far.take() else {
            return;
        };
        // A new world's rivers, ready (or its springs only), before its first water runs.
        far.start();
        // Water a covered cell owes the near columns, poured where they now have room.
        for (key, (v, level)) in std::mem::take(&mut self.far_owed) {
            if !self.far_cover.contains_key(&key) {
                // uncovered again first: back to the far cell
                far.faces[usize::from(key.0)].add_volume(i64::from(key.1), i64::from(key.2), v);
                continue;
            }
            let cols = Self::far_cols(key.1, key.2);
            let put = self.far_pour(far_frame(key.0), &cols, level, v, true);
            if put < v {
                self.far_owed.insert(key, (v - put, level));
            }
        }
        for key in std::mem::take(&mut self.far_new) {
            if !self.far_loaded.contains_key(&key) || self.far_cover.contains_key(&key) {
                continue;
            }
            let (b, cx, cz) = key;
            let g = &mut far.faces[usize::from(b)];
            let (ground, depth) = g.cell(i64::from(cx), i64::from(cz));
            let level = f64::from(ground + depth);
            let f = far_frame(b);
            let cols = Self::far_cols(cx, cz);
            // Handed over only once the chunks holding its water are loaded: every column's floor
            // under its level known (BUGS.md #259: handed over early, its water stood beside
            // cells not given theirs and broke like many small dams). Till then the far water
            // keeps it, at its real pace, exchanging with the near water at the edges.
            if depth > 0.0
                && !cols
                    .iter()
                    .all(|&(x, z)| far_column_ready(&self.cells, f, x, z, level))
            {
                self.far_wait.insert(key);
                continue;
            }
            self.far_cover.insert(key, 1);
            let far_v = far.faces[usize::from(b)].cover(i64::from(cx), i64::from(cz));
            // What the near water read from the reloaded blocks there (held or free).
            let near_v: f64 = cols
                .iter()
                .filter_map(|&(x, z)| self.find(f, x, z))
                .filter(|&(c, l)| !self.chunks[c].w.floor[l].is_nan())
                .map(|(c, l)| f64::from(self.chunks[c].w.depth[l]))
                .sum();
            let delta = far_v - near_v;
            if delta > 0.0 {
                // At once, up to the far level and no higher; what the ground there has no room
                // for under it (the far grid's cell is coarser than the ground) goes back to the
                // lowest far cell beside it not handed over, else waits for room.
                let put = self.far_pour(f, &cols, level, delta, true);
                let rest = delta - put;
                if rest > 1e-9 {
                    let g = &mut far.faces[usize::from(b)];
                    let back = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .into_iter()
                        .map(|(dx, dz)| (cx + dx, cz + dz))
                        .filter(|&(ux, uz)| !self.far_cover.contains_key(&(b, ux, uz)))
                        .filter_map(|(ux, uz)| {
                            let (ug, ud) = g.cell(i64::from(ux), i64::from(uz));
                            (ug < crate::farwater::WALL).then_some((ug + ud, ux, uz))
                        })
                        .min_by(|a, c| a.0.total_cmp(&c.0));
                    match back {
                        Some((_, ux, uz)) => {
                            g.add_volume(i64::from(ux), i64::from(uz), rest);
                        }
                        None => {
                            self.far_owed.insert(key, (rest, level));
                        }
                    }
                }
            } else if delta < 0.0 {
                self.far_take(f, &cols, -delta);
            }
        }
        let covered: Vec<(bool, i32, i32)> = self.far_cover.keys().copied().collect();
        let p = far.faces[0].params;
        let area = far.faces[0].area();
        for (b, cx, cz) in covered {
            let f = far_frame(b);
            for (d, (dx, dz)) in [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
                let (ux, uz) = (cx + dx, cz + dz);
                if self.far_cover.contains_key(&(b, ux, uz)) {
                    continue;
                }
                let g = &mut far.faces[usize::from(b)];
                let (ug, ud) = g.cell(i64::from(ux), i64::from(uz));
                if ug >= crate::farwater::WALL || g.is_sea(i64::from(ux), i64::from(uz)) {
                    continue; // outside the disc, or the sea (the near water's held sea meets it)
                }
                // The near columns along this side.
                let (xs, zs) = Self::far_span(cx, cz);
                let cols: Vec<(i32, i32)> = match d {
                    0 => zs.map(|z| (xs.end - 1, z)).collect(),
                    1 => zs.map(|z| (xs.start, z)).collect(),
                    2 => xs.map(|x| (x, zs.end - 1)).collect(),
                    _ => xs.map(|x| (x, zs.start)).collect(),
                };
                let open: Vec<(f32, f32)> = cols
                    .iter()
                    .filter_map(|&(x, z)| self.find(f, x, z))
                    .map(|(c, l)| (self.chunks[c].w.floor[l], self.chunks[c].w.depth[l]))
                    .filter(|(fl, _)| !fl.is_nan())
                    .collect();
                let (eu, near_floor, near_level) = if open.is_empty() {
                    if ud <= 0.0 {
                        continue; // dry on both sides as far as anyone knows
                    }
                    (ug + ud, ug, ug)
                } else {
                    let n = open.len() as f32;
                    let fl = open.iter().map(|o| o.0).sum::<f32>() / n;
                    let lv = open.iter().map(|o| o.0 + o.1).sum::<f32>() / n;
                    (ug + ud, fl, lv)
                };
                let key = (b, cx, cz, d as u8);
                let q0 = self.far_q.get(&key).copied().unwrap_or(0.0);
                let q = crate::watergrid::face_flow(
                    p,
                    eu,
                    near_level,
                    ug.max(near_floor),
                    q0,
                    dt as f32,
                );
                let v = f64::from(q) * f64::from(p.cell) * dt;
                let moved = if v > 0.0 {
                    let v = v.min(f64::from(ud) * area);
                    let put = self.far_pour(f, &cols, f64::from(eu), v, false);
                    far.faces[usize::from(b)].add_volume(i64::from(ux), i64::from(uz), -put);
                    put
                } else if v < 0.0 {
                    let taken = self.far_take(f, &cols, -v);
                    far.faces[usize::from(b)].add_volume(i64::from(ux), i64::from(uz), taken);
                    -taken
                } else {
                    0.0
                };
                let scaled = if v != 0.0 {
                    q * (moved / v) as f32
                } else {
                    0.0
                };
                self.far_q.insert(key, scaled);
            }
        }
        // The springs in covered cells pour into the near columns round them (2 m), made on the
        // ground where they are; a spring whose ground isn't loaded yet waits.
        for b in [false, true] {
            let f = far_frame(b);
            for k in 0..far.springs[usize::from(b)].len() {
                let s = far.springs[usize::from(b)][k];
                let key = (b, s.cell.0 as i32, s.cell.1 as i32);
                if !self.far_cover.contains_key(&key) {
                    continue;
                }
                let (x0, z0) = (s.x.floor() as i32, s.z.floor() as i32);
                let cols: Vec<(i32, i32)> = (-2..=2)
                    .flat_map(|dz| (-2..=2).map(move |dx| (x0 + dx, z0 + dz)))
                    .filter(|&(x, z)| {
                        (f64::from(x) + 0.5 - s.x).hypot(f64::from(z) + 0.5 - s.z) <= 2.0
                    })
                    .collect();
                let v = f64::from(s.rate) * dt;
                let put = self.far_pour(f, &cols, f64::from(s.ground) + 2.0, v, false);
                self.far_in -= put; // a spring's water, not the far water's
                far.faces[usize::from(b)].brought += put;
            }
        }
        far.step(dt);
        // Rain (and melt) on covered cells (GROUND_WATER.md): on each column where it falls, soaked
        // into its ground by its soil, the rest standing on it to run off.
        let mut near_rain: Vec<(bool, i32, i32, f64, f32)> = Vec::new();
        for b in [false, true] {
            let g = &mut far.faces[usize::from(b)];
            let rain = g
                .weather
                .as_mut()
                .map(|w| std::mem::take(&mut w.near))
                .unwrap_or_default();
            for ((cx, cz), v) in rain {
                let (ground, _) = g.cell(cx, cz);
                near_rain.push((b, cx as i32, cz as i32, v, ground));
            }
        }
        self.far = Some(far);
        for (b, cx, cz, v, ground) in near_rain {
            self.rain_on(b, cx, cz, v, ground);
        }
        self.soak(dt);
    }

    /// Rain `v` m³ over far cell (cx, cz) on face B or A (its seed ground `ground`, m): an even depth
    /// on each of its columns, each soaking what its soil takes and has room for (GROUND_WATER.md),
    /// the rest standing on it (a sleeping chunk owes it, so rain doesn't wake still water). A
    /// column not loaded takes none (it falls on the far cell's own water next time it uncovers).
    fn rain_on(&mut self, b: bool, cx: i32, cz: i32, v: f64, ground: f32) {
        let f = far_frame(b);
        let cell = f64::from(CHUNK_SIZE);
        let a = (v / (cell * cell)) as f32;
        if a <= 0.0 {
            return;
        }
        for (x, z) in Self::far_cols(cx, cz) {
            // the column, or made on its ground: its floor under the sky as far as the world is loaded
            let col = match self
                .find(f, x, z)
                .filter(|&(c, l)| !self.chunks[c].w.floor[l].is_nan())
            {
                Some(col) => col,
                None => {
                    let fl = [48.0, 24.0, 12.0, 4.0]
                        .iter()
                        .find_map(|&up| floor_at(&self.cells, f, x, z, f64::from(ground) + up));
                    let Some(fl) = fl else { continue };
                    let (c, l) = self.column(f, x, z);
                    let k = &mut self.chunks[c];
                    k.w.floor[l] = fl;
                    k.w.depth[l] = 0.0;
                    if k.r.floor[l].is_nan() {
                        k.r.floor[l] = fl;
                        k.r.depth[l] = 0.0;
                        k.rest_moving = true;
                    }
                    (c, l)
                }
            };
            let (c, l) = col;
            let room = self.soil_room(c, l, f, x, z);
            let k = &mut self.chunks[c];
            let into = a.min(room.max(0.0));
            k.soil[l] += into;
            let rest = a - into;
            self.rain_log.fallen += f64::from(a);
            self.rain_log.into_soil += f64::from(into);
            self.rain_log.stood += f64::from(rest.max(0.0));
            if rest <= 0.0 {
                continue;
            }
            if k.awake {
                k.w.depth[l] += rest;
                self.free(c, l);
            } else {
                k.owed += f64::from(rest);
            }
        }
    }

    /// The room left in column l of chunk c's soil (m), by its ground block's soil (0 without one).
    fn soil_room(&self, c: usize, l: usize, f: FaceFrame, x: i32, z: i32) -> f32 {
        let k = &self.chunks[c];
        let below = row_of_m(f64::from(k.w.floor[l])) - 1;
        let Some((_, cap)) = self
            .cells
            .get(cell(f, x, below, z))
            .and_then(cells::soil_of)
        else {
            return 0.0;
        };
        cap - k.soil[l]
    }

    /// Water standing on the awake columns soaks into their soil at its permeability while it has
    /// room, and the soil dries by evaporation (GROUND_WATER.md), over `dt` water s.
    fn soak(&mut self, dt: f64) {
        let dry = (dwell_look::weather::WEATHER.evaporation_mm_per_day / 1000.0 / 86_400.0
            * 86_400.0
            / dwell_look::daynight::DAY_NIGHT.day_length_s().max(1.0)
            * dt) as f32;
        for c in 0..self.chunks.len() {
            if !self.chunks[c].awake {
                continue;
            }
            for l in 0..CA {
                let k = &self.chunks[c];
                if k.w.floor[l].is_nan() || k.held[l] {
                    continue;
                }
                let (x, z) = k.xz(l);
                let f = k.f;
                let below = row_of_m(f64::from(k.w.floor[l])) - 1;
                let Some((perm, cap)) = self
                    .cells
                    .get(cell(f, x, below, z))
                    .and_then(cells::soil_of)
                else {
                    continue;
                };
                let k = &mut self.chunks[c];
                let gone = dry.min(k.soil[l]);
                k.soil[l] -= gone;
                self.evaporated += f64::from(gone);
                let d = k.w.depth[l];
                if d > DRY {
                    let take = d.min(perm * dt as f32).min((cap - k.soil[l]).max(0.0));
                    k.w.depth[l] -= take;
                    k.soil[l] += take;
                    self.soaked += f64::from(take);
                }
            }
        }
    }

    /// The weather's ground round a player (`WeatherGround`): the `n` × `n` far cells on face B
    /// (`face_b`) or A from (`x0`, `z0`); none without far water.
    pub fn weather_ground(
        &self,
        face_b: bool,
        x0: i32,
        z0: i32,
        n: u8,
    ) -> Option<dwell_protocol::WeatherGround> {
        let far = self.far.as_ref()?;
        let (soil, snow) = far.faces[usize::from(face_b)].ground_cells(
            i64::from(x0),
            i64::from(z0),
            usize::from(n),
        );
        Some(dwell_protocol::WeatherGround {
            face_b,
            x0,
            z0,
            n,
            soil,
            snow,
        })
    }

    /// A new world's far water starts dry (springs only) rather than with its rivers ready.
    pub fn set_dry_start(&mut self, dry: bool) {
        if let Some(far) = self.far.as_mut() {
            far.start_dry = dry;
        }
    }

    /// The springs and sinks, replacing any before (`Source`).
    pub fn set_sources(&mut self, sources: Vec<Source>) {
        self.sources = sources;
    }

    /// Each source's columns (made where the world has a floor for them: dry ground gets a
    /// column), freed and their chunks woken; with its rate shared over them (None: a sink).
    fn source_columns(&mut self) -> Vec<(usize, usize, Option<f32>)> {
        let mut out = Vec::new();
        for s in self.sources.clone() {
            let r = s.radius.max(0.5);
            let mut cols = Vec::new();
            let (x0, x1) = ((s.at[0] - r).floor() as i32, (s.at[0] + r).ceil() as i32);
            let (z0, z1) = ((s.at[1] - r).floor() as i32, (s.at[1] + r).ceil() as i32);
            for z in z0..z1 {
                for x in x0..x1 {
                    let (dx, dz) = (f64::from(x) + 0.5 - s.at[0], f64::from(z) + 0.5 - s.at[1]);
                    if dx.hypot(dz) > r
                        || self.cells.get(cell(s.f, x, row_of_m(s.top_m), z)).is_none()
                    {
                        continue; // outside it, or the world there isn't loaded
                    }
                    let have = self
                        .find(s.f, x, z)
                        .filter(|&(c, l)| !self.chunks[c].w.floor[l].is_nan());
                    let col = match have {
                        Some(col) => col,
                        None => {
                            let Some(fl) = floor_at(&self.cells, s.f, x, z, s.top_m) else {
                                continue; // not loaded, or no floor under it
                            };
                            let (c, l) = self.column(s.f, x, z);
                            let k = &mut self.chunks[c];
                            k.w.floor[l] = fl;
                            k.w.depth[l] = 0.0;
                            if k.r.floor[l].is_nan() {
                                k.r.floor[l] = fl;
                                k.r.depth[l] = 0.0;
                                k.rest_moving = true;
                            }
                            (c, l)
                        }
                    };
                    self.free(col.0, col.1);
                    cols.push(col);
                }
            }
            let n = cols.len().max(1) as f64;
            let rate = s.rate.map(|q| (q / n) as f32);
            out.extend(cols.into_iter().map(|(c, l)| (c, l, rate)));
        }
        out
    }

    /// The sources over `dt` s: each spring's columns deepened by their share, each sink's emptied.
    fn pour(&mut self, cols: &[(usize, usize, Option<f32>)], dt: f32) {
        for &(c, l, rate) in cols {
            let d = &mut self.chunks[c].w.depth[l];
            match rate {
                Some(q) if q < 0.0 => {
                    // a sink at a rate: at most its share, never below dry
                    let take = (-q * dt).min(*d);
                    *d -= take;
                    self.sunk += f64::from(take);
                }
                Some(q) => {
                    *d += q * dt;
                    self.poured += f64::from(q * dt);
                }
                None => {
                    self.sunk += f64::from(*d);
                    *d = 0.0;
                }
            }
        }
    }

    pub fn wave(&mut self, w: Wave) {
        if w.reach > 0.0 && w.speed != 0.0 && w.at.iter().all(|v| v.is_finite()) {
            self.waves.push(w);
        }
    }

    fn apply_waves(&mut self) {
        for w in std::mem::take(&mut self.waves) {
            let f = FaceFrame::at_height(w.at[1]);
            let ly = f.y(w.at[1]);
            let (cx, cz) = (w.at[0], w.at[2]);
            let r = w.reach.ceil() as i32 + 1;
            let (x0, z0) = (cx.floor() as i32, cz.floor() as i32);
            // the distance (m) from the point to a face-local spot over a water span
            let dist = |px: f64, pz: f64, lo: f32, hi: f32| {
                let dy = (f64::from(lo) - ly).max(ly - f64::from(hi)).max(0.0);
                ((px - cx).powi(2) + (pz - cz).powi(2) + dy * dy).sqrt()
            };
            let mut kicks: Vec<(usize, usize, bool, f32)> = Vec::new();
            for z in z0 - r..=z0 + r {
                for x in x0 - r..=x0 + r {
                    let Some((c, l)) = self.find(f, x, z) else {
                        continue;
                    };
                    let (ga, da) = {
                        let k = &self.chunks[c];
                        (k.w.floor[l], k.w.depth[l])
                    };
                    if ga.is_nan() {
                        continue;
                    }
                    for (d, zf) in [(0usize, false), (2usize, true)] {
                        let Some((c2, l2)) = self.step_col(c, l, d) else {
                            continue;
                        };
                        let (gb, db) = {
                            let k = &self.chunks[c2];
                            (k.w.floor[l2], k.w.depth[l2])
                        };
                        if gb.is_nan() {
                            continue;
                        }
                        // the face's wet height, as the law takes it
                        let h = (ga + da).max(gb + db) - ga.max(gb);
                        if h <= DRY {
                            continue;
                        }
                        let (px, pz) = if zf {
                            (f64::from(x) + 0.5, f64::from(z) + 1.0)
                        } else {
                            (f64::from(x) + 1.0, f64::from(z) + 0.5)
                        };
                        let dd = dist(px, pz, ga.max(gb), ga.max(gb) + h);
                        let flat = ((px - cx).powi(2) + (pz - cz).powi(2)).sqrt();
                        if dd >= w.reach || flat < 1e-6 {
                            continue;
                        }
                        let along = if zf { pz - cz } else { px - cx } / flat;
                        let q = w.speed * (1.0 - dd / w.reach) * along * f64::from(h);
                        kicks.push((c, l, zf, q as f32));
                        kicks.push((c2, l2, zf, 0.0));
                    }
                }
            }
            for (c, l, zf, q) in kicks {
                self.free(c, l);
                if q == 0.0 {
                    continue;
                }
                let other = self
                    .cfg
                    .riemann
                    .then(|| self.step_col(c, l, if zf { 2 } else { 0 }))
                    .flatten();
                let riemann = self.cfg.riemann;
                let k = &mut self.chunks[c].w;
                *if zf { &mut k.qz[l] } else { &mut k.qx[l] } += q;
                if riemann {
                    // the face's push shared by the two columns it parts (ADR 0081)
                    *if zf { &mut k.hv[l] } else { &mut k.hu[l] } += 0.5 * q;
                    if let Some((c2, l2)) = other {
                        self.free(c2, l2);
                        let k2 = &mut self.chunks[c2].w;
                        *if zf { &mut k2.hv[l2] } else { &mut k2.hu[l2] } += 0.5 * q;
                    }
                }
            }
            // the water round it freed (held water takes a wave in), so the wave runs to the banks
            let rf = w.free.max(w.reach).ceil() as i32;
            for z in z0 - rf..=z0 + rf {
                for x in x0 - rf..=x0 + rf {
                    let flat = ((f64::from(x) + 0.5 - cx).powi(2)
                        + (f64::from(z) + 0.5 - cz).powi(2))
                    .sqrt();
                    if flat > w.free.max(w.reach) {
                        continue;
                    }
                    if let Some((c, l)) = self.find(f, x, z)
                        && self.chunks[c].held[l]
                        && !self.chunks[c].w.floor[l].is_nan()
                    {
                        self.free(c, l);
                    }
                }
            }
        }
    }

    /// The grid's copy of the world (diagnostics, tests).
    pub fn cells(&self) -> &Cells {
        &self.cells
    }

    /// Water time run (s).
    pub fn time(&self) -> f64 {
        self.t
    }

    /// One step of up to `dt` s of water time on its copy of the world: new chunks read, edits
    /// applied, the free water stepped within `budget` column-substeps, its changed cells
    /// written (into the copy; the caller puts them in the world).
    pub fn step(&mut self, dt: f64, budget: usize) -> Step {
        let t0 = host::now();
        self.scan();
        self.apply_touched();
        self.grow_ring();
        if self.far.is_some() {
            self.far_couple(dt);
        }
        self.apply_waves();
        let sources = self.source_columns();
        self.cost.prep_ms += host::elapsed_ms(t0);
        let t0 = host::now();
        // substeps, each as long as the deepest awake water allows; at most the step budget's
        // worth over the awake columns (a tick can be seconds of water at a high water speed, and
        // much water awake must not take a thread longer than a tick)
        let mut left = dt;
        let mut n = 0;
        let awake = self.awake_chunks().max(1) * CA;
        let cap = self.cfg.max_substeps.min((budget / awake).max(1));
        while left > 1e-9 && n < cap {
            let deepest = self
                .chunks
                .iter()
                .filter(|k| k.awake)
                .flat_map(|k| (0..CA).filter(|&l| !k.held[l]).map(move |l| k.w.depth[l]))
                .fold(0.01f32, f32::max);
            if self.awake_chunks() == 0 {
                self.t += left;
                left = 0.0;
                break;
            }
            let cfl = if self.cfg.riemann {
                // both directions' signals together (u + v + 2c), at 0.9 (ADR 0081)
                let fastest = self
                    .chunks
                    .iter()
                    .filter(|k| k.awake)
                    .flat_map(|k| {
                        (0..CA).filter(|&l| !k.held[l]).map(move |l| {
                            let d = k.w.depth[l];
                            if d <= DRY {
                                0.0
                            } else {
                                (k.w.hu[l].abs() + k.w.hv[l].abs()) / d + 2.0 * (G * d).sqrt()
                            }
                        })
                    })
                    .fold(1e-3f32, f32::max);
                f64::from(0.9 / fastest)
            } else {
                f64::from(self.cfg.cfl / (G * deepest).sqrt())
            };
            let steps = (left / cfl).ceil().max(1.0);
            let sub = left / steps;
            self.column_steps += (self.awake_chunks() * CA) as u64;
            self.pour(&sources, sub as f32);
            self.substep(sub as f32);
            left -= sub;
            n += 1;
        }
        // The rest of the time, past the budget, isn't run (`Step::ran` says how much was): inline
        // it is lost, the water running slow, and its clock (the calm windows, the release of
        // what a sleeping chunk owes) with it, so slowed water isn't taken for calm; on its own
        // thread it is owed (`host.rs`).
        self.grow_ring();
        self.cost.flow_ms += host::elapsed_ms(t0);
        let t0 = host::now();
        let currents = self.publish_currents();
        self.cost.currents_ms += host::elapsed_ms(t0);
        let t0 = host::now();
        let writes = self.draw();
        self.cost.draw_ms += host::elapsed_ms(t0);
        self.cost.writes += writes.len() as u64;
        self.rain_log.sample(self.t, self.soaked);
        Step {
            ran: if left <= 1e-9 { dt } else { dt - left },
            writes,
            currents,
        }
    }

    /// The awake chunks' currents (for `VoxelWorld::currents`, docs/WATER_SURFACE_GRID.md §2c), for
    /// swimmers and floating bodies; a sleeping chunk keeps the currents it fell asleep with (its
    /// flows are kept too).
    fn publish_currents(&mut self) -> Vec<(CurrentsKey, Option<ChunkCurrents>)> {
        let fresh = std::mem::take(&mut self.fresh);
        let mut out = Vec::new();
        for (c, k) in self.chunks.iter().enumerate() {
            if k.awake || fresh.contains(&c) {
                out.push(((k.f.is_b(), k.cx, k.cz), self.currents_of(c)));
            }
        }
        out
    }

    /// Chunk `c`'s currents: each free column's velocity (m/s), the mean of its faces' discharges
    /// over its depth, and each held column's by the world map's river (G3b); none if all are still
    /// (`Settings::still`).
    fn currents_of(&self, c: usize) -> Option<ChunkCurrents> {
        let k = &self.chunks[c];
        let mut out: ChunkCurrents = Box::new([[0.0; 2]; CA]);
        let mut any = false;
        for l in 0..CA {
            let h = k.w.depth[l];
            if k.held[l] {
                if k.river[l] != [0.0; 2] {
                    out[l] = k.river[l];
                    any = true;
                }
                continue;
            }
            if k.w.floor[l].is_nan() || h < self.cfg.current_depth {
                continue;
            }
            let [mut u, mut v] = self.velocity(c, l, false);
            if let Some((along, near)) = self.as_river(c, l) {
                // still the river: the map's current, as much of it as the water still runs,
                // blended to its own as it leaves its generated depth
                let [ru, rv] = k.river[l];
                u += near * (along * ru - u);
                v += near * (along * rv - v);
            }
            if u.hypot(v) >= self.cfg.still {
                out[l] = [u, v];
                any = true;
            }
        }
        any.then_some(out)
    }

    /// Free column (c, l)'s velocity (m/s along x and z) in the water as it is, or as generated
    /// (`rest`): the mean of its faces' discharges, the law's and the carried, over its depth.
    fn velocity(&self, c: usize, l: usize, rest: bool) -> [f32; 2] {
        let k = lay(&self.chunks[c], rest);
        let h = k.depth[l];
        if h <= DRY {
            return [0.0; 2];
        }
        let behind = |d: usize, z: bool| {
            self.step_col(c, l, d).map_or(0.0, |(c2, l2)| {
                let n = lay(&self.chunks[c2], rest);
                if z {
                    n.qz[l2] + n.pz[l2]
                } else {
                    n.qx[l2] + n.px[l2]
                }
            })
        };
        [
            0.5 * (k.qx[l] + k.px[l] + behind(1, false)) / h,
            0.5 * (k.qz[l] + k.pz[l] + behind(3, true)) / h,
        ]
    }

    /// Whether free column (c, l) is still its generated river's, and how much: an edit frees the
    /// water near it, but the river there runs on as drawn, and its current should be the map's
    /// as its held neighbours' is, not the carried flow over its depth (often a tenth of it: the
    /// map's is Manning's on the course's mean fall, BUGS.md #42). Some((along, near)): `along`,
    /// how much of the rest's own speed the water still runs at downstream (0..=1: a dam's pool
    /// filling runs less of it); `near`, how near its depth still is its generated depth (1 as
    /// drawn, 0 by `riverCurrentBandM` off it: a pool risen behind a dam, a drained bed). None for
    /// water that isn't a river's: no map current, out of the rest (`share`: the reach below a
    /// dam), or a rest that runs no speed (a lake).
    fn as_river(&self, c: usize, l: usize) -> Option<(f32, f32)> {
        let k = &self.chunks[c];
        if k.river[l] == [0.0; 2] || k.share[l] <= 0.0 || Self::out_of_rest(k, l) {
            return None;
        }
        let [ru, rv] = self.velocity(c, l, true);
        let rest = ru.hypot(rv);
        if rest < self.cfg.still {
            return None;
        }
        let [u, v] = self.velocity(c, l, false);
        let along = ((u * ru + v * rv) / (rest * rest)).clamp(0.0, 1.0);
        let near =
            (1.0 - (k.w.depth[l] - k.r.depth[l]).abs() / self.cfg.river_band).clamp(0.0, 1.0);
        Some((along, near))
    }

    /// Reads newly loaded chunks: their water joins the grid held at the level found (unless the
    /// grid already holds that column); columns already in the grid are drawn again there.
    fn scan(&mut self) {
        let mut new = std::mem::take(&mut self.loaded);
        new.dedup();
        for cc in new {
            let size = dwell_world::CHUNK_SIZE;
            let (x0, y0, z0) = (cc.x * size, cc.y * size, cc.z * size);
            // the chunk's liquid cells, from its cells at once (most chunks hold none)
            let Some(chunk) = self.cells.chunk(cc) else {
                continue;
            };
            let wet: Vec<[i32; 3]> = chunk
                .liquids()
                .into_iter()
                .map(|i| {
                    let i = i as i32;
                    // `dwell_world::local_index`'s layout: x, then y, then z, 32 each
                    [x0 + (i & 31), y0 + ((i >> 5) & 31), z0 + (i >> 10)]
                })
                .collect();
            for [x, y, z] in wet {
                let f = FaceFrame::at_row(y);
                if let Some((c, l)) = self.find(f, x, z)
                    && !self.chunks[c].w.floor[l].is_nan()
                {
                    self.chunks[c].drawn[l] = f32::NAN; // written again from the grid
                    continue;
                }
                let Some((floor, level)) = Self::found(&self.cells, f, x, f.row(y), z) else {
                    continue;
                };
                let (c, l) = self.column(f, x, z);
                let k = &mut self.chunks[c];
                k.w.floor[l] = floor;
                k.w.depth[l] = (level - floor).max(0.0);
                k.held[l] = true;
                k.drawn[l] = level;
                k.r.floor[l] = floor;
                k.r.depth[l] = k.w.depth[l];
                k.rest_moving = true;
                k.river[l] = [0.0; 2];
                k.flow[l] = Self::flow_of(self.flows.as_ref(), f, x, z, k.r.depth[l]);
                // held as generated: its momentum its river's (the Riemann law, ADR 0081)
                k.w.hu[l] = k.flow[l][0];
                k.w.hv[l] = k.flow[l][1];
                if let Some(rivers) = &self.rivers
                    && let Some([u, v]) = rivers(f, x, z, f64::from(k.w.depth[l]))
                {
                    k.river[l] = [u as f32, v as f32];
                    self.fresh.insert(c);
                }
            }
        }
    }

    /// A generated column's river flow (none where it holds no water).
    fn flow_of(flows: Option<&RiverFlow>, f: FaceFrame, x: i32, z: i32, depth: f32) -> [f32; 2] {
        match flows {
            Some(flows) if depth > DRY => {
                flows(f, x, z).map_or([0.0; 2], |[u, v]| [u as f32, v as f32])
            }
            _ => [0.0; 2],
        }
    }

    /// The floor and level of the water run at face `f`'s column (x, z) through local row `r`.
    fn found(world: &Cells, f: FaceFrame, x: i32, r: i32, z: i32) -> Option<(f32, f32)> {
        let liquid = |r: i32| cell_kind(world, cell(f, x, r, z)) == Some(Kind::Liquid);
        // Under the water, blocks it passes (leaves) are the column's too: its floor is the
        // solid below them. Its level is the liquid's top, as before leaves let water through,
        // so the generated water's levels are unchanged.
        let under = |r: i32| {
            liquid(r)
                || world
                    .get(cell(f, x, r, z))
                    .and_then(cells::passes)
                    .is_some()
        };
        let mut top = r;
        while liquid(top + 1) {
            top += 1;
        }
        let mut bottom = r;
        while under(bottom - 1) {
            bottom -= 1;
        }
        if cell_kind(world, cell(f, x, bottom - 1, z))? != Kind::Solid {
            return None; // water over open air (a fall): not a column's
        }
        let fill = cells::fill_of(world.get(cell(f, x, top, z)).unwrap_or(cells::FULL));
        Some((
            m_of_row(bottom) as f32,
            (m_of_row(top) + f64::from(fill) * CELL_H) as f32,
        ))
    }

    /// Edits: each touched column's floor found again, and the water within `EDIT_REACH` freed
    /// and woken.
    fn apply_touched(&mut self) {
        let touched = std::mem::take(&mut self.touched);
        self.far_measure(&touched);
        let mut cols: HashSet<(FaceFrame, i32, i32)> = HashSet::default();
        for c in touched {
            cols.insert((FaceFrame::at_row(c[1]), c[0], c[2]));
        }
        for &(f, x, z) in &cols {
            // the column's floor again, at its level or its neighbours'
            let mut at = None;
            for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                if let Some(lv) = self.level_at(f, x + dx, z + dz) {
                    at = Some(at.map_or(lv, |a: f64| a.max(lv)));
                }
            }
            let Some(at) = at else { continue };
            let (c, l) = self.column(f, x, z);
            let old_level = {
                let k = &self.chunks[c];
                if k.w.floor[l].is_nan() {
                    f32::NAN
                } else {
                    k.w.floor[l] + k.w.depth[l]
                }
            };
            let at = if old_level.is_nan() {
                at
            } else {
                at.max(f64::from(old_level))
            };
            let floor = floor_at(&self.cells, f, x, z, at + 0.01);
            let old_floor = self.chunks[c].w.floor[l];
            // water left below a block set over it stays there, as blocks, out of the grid
            let trapped = match floor {
                Some(fl) if !old_floor.is_nan() && fl > old_floor => {
                    (row_of_m(f64::from(old_floor))..row_of_m(f64::from(fl)))
                        .map(|r| {
                            CELL_H as f32
                                * cells::fill_of(self.cells.get(cell(f, x, r, z)).unwrap_or(0))
                        })
                        .sum::<f32>()
                }
                _ => 0.0,
            };
            let k = &mut self.chunks[c];
            match floor {
                Some(fl) => {
                    // the water keeps its volume: a block set under it lifts it, one dug lowers it
                    k.w.floor[l] = fl;
                    k.w.depth[l] = (k.w.depth[l] - trapped).max(0.0);
                }
                None => {
                    k.w.floor[l] = f32::NAN;
                    k.w.depth[l] = 0.0;
                }
            }
            k.drawn[l] = f32::NAN;
            let reach = self.cfg.edit_reach;
            for dz in -reach..=reach {
                for dx in -reach..=reach {
                    if let Some((c2, l2)) = self.find(f, x + dx, z + dz) {
                        self.free(c2, l2);
                    }
                }
            }
        }
    }

    /// Frees a held column (its chunk woken).
    fn free(&mut self, c: usize, l: usize) {
        let k = &mut self.chunks[c];
        if k.held[l] {
            k.held[l] = false;
            self.released += 1;
            // the Riemann law: a freed column starts with its river's momentum (ADR 0081)
            k.w.hu[l] = k.flow[l][0];
            k.w.hv[l] = k.flow[l][1];
        }
        self.wake(c);
    }

    fn wake(&mut self, c: usize) {
        let t = self.t;
        let k = &mut self.chunks[c];
        if k.awake {
            k.calm_t = -1.0;
            return;
        }
        k.awake = true;
        k.calm_t = -1.0;
        k.rel_rate = k.owed / self.cfg.release_s;
        let _ = t;
        self.wakes += 1;
    }

    /// The ring: every wet free column's four neighbours get columns (their floors found), so
    /// water can spread; a wet column beside unloaded world is held (the loaded world's edge).
    fn grow_ring(&mut self) {
        let mut wet: Vec<(FaceFrame, i32, i32, f32)> = Vec::new();
        for k in &self.chunks {
            if !k.awake {
                continue;
            }
            for l in 0..CA {
                if !k.w.floor[l].is_nan() && k.w.depth[l] > DRY && !k.held[l] {
                    let (x, z) = k.xz(l);
                    wet.push((k.f, x, z, k.w.floor[l] + k.w.depth[l]));
                }
            }
        }
        for (f, x, z, level) in wet {
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, nz) = (x + dx, z + dz);
                if self
                    .find(f, nx, nz)
                    .is_some_and(|(c, l)| !self.chunks[c].w.floor[l].is_nan())
                {
                    continue;
                }
                let at = f64::from(level) + 0.01;
                // unloaded (or no floor near): a wall for now; `wanted_chunks` asks for the world
                // beside moving water, so it spreads on once that loads
                if let Some(fl) = floor_at(&self.cells, f, nx, nz, at) {
                    let (c, l) = self.column(f, nx, nz);
                    let k = &mut self.chunks[c];
                    k.w.floor[l] = fl;
                    k.w.depth[l] = 0.0;
                    k.held[l] = false;
                    // dry land as generated, unless its rest is known already
                    if k.r.floor[l].is_nan() {
                        k.r.floor[l] = fl;
                        k.r.depth[l] = 0.0;
                        k.rest_moving = true;
                    }
                    if !k.awake {
                        self.wake(c);
                    }
                }
            }
        }
    }

    /// The column beside `(c, l)` toward `d` (E W S N), if any.
    fn step_col(&self, c: usize, l: usize, d: usize) -> Option<(usize, usize)> {
        let (x, z) = ((l as i32) % CS, (l as i32) / CS);
        let (nx, nz) = match d {
            0 => (x + 1, z),
            1 => (x - 1, z),
            2 => (x, z + 1),
            _ => (x, z - 1),
        };
        if (0..CS).contains(&nx) && (0..CS).contains(&nz) {
            return Some((c, (nz * CS + nx) as usize));
        }
        let n = self.chunks[c].nbr[d];
        if n == NONE {
            return None;
        }
        Some((
            n as usize,
            (nz.rem_euclid(CS) * CS + nx.rem_euclid(CS)) as usize,
        ))
    }

    /// Whether chunk `c` computes the face toward `d` (E or S) of its column `l` this substep.
    fn computes(a: u8, l: usize, zf: bool) -> bool {
        let (x, z) = ((l as i32) % CS, (l as i32) / CS);
        let edge = if zf { z == CS - 1 } else { x == CS - 1 };
        a & 1 != 0 || (edge && ((!zf && a & 2 != 0) || (zf && a & 4 != 0)))
    }

    /// The face law over one layer (the water as it is, or as generated): this substep's flows.
    fn momentum(&mut self, rest: bool, dt: f32) {
        let skips = |w: &Self, c: usize| {
            rest && !w.chunks[c].rest_moving
                && w.chunks[c]
                    .nbr
                    .iter()
                    .all(|&n| n == NONE || !w.chunks[n as usize].rest_moving)
        };
        let mut awake = Vec::new();
        for c in 0..self.chunks.len() {
            let a = self.chunks[c].active;
            if a == 0 || skips(self, c) {
                continue;
            }
            if rest {
                self.cost.rest_law_chunks += 1;
            }
            // an awake chunk: every face at once, eight to a vector (`law`)
            if a & 1 != 0 {
                awake.push(c);
                continue;
            }
            for l in 0..CA {
                for (zf, d) in [(false, 0usize), (true, 2usize)] {
                    if !Self::computes(a, l, zf) {
                        continue;
                    }
                    let (mut nq, np, t) = self.face_at(c, l, d, zf, rest, dt);
                    // The Riemann law's face toward an awake neighbour (ADR 0081): its mass and
                    // momentum, as the awake chunk's own faces have them.
                    let rf = self
                        .cfg
                        .riemann
                        .then(|| self.step_col(c, l, d))
                        .flatten()
                        .map(|(c2, l2)| {
                            let m = |c: usize, l: usize| {
                                let k = &self.chunks[c];
                                if rest {
                                    (k.flow[l][0], k.flow[l][1])
                                } else {
                                    (k.w.hu[l], k.w.hv[l])
                                }
                            };
                            let (a, b) = (lay(&self.chunks[c], rest), lay(&self.chunks[c2], rest));
                            law::riemann_face(
                                a.floor[l],
                                a.depth[l],
                                m(c, l),
                                b.floor[l2],
                                b.depth[l2],
                                m(c2, l2),
                                !zf,
                            )
                        });
                    if let Some(f) = rf {
                        nq = f[0];
                        let k = &mut self.chunks[c];
                        let w = if rest { &mut k.r } else { &mut k.w };
                        if zf {
                            w.mzl[l] = f[1];
                            w.mzr[l] = f[2];
                            w.tz[l] = f[3];
                        } else {
                            w.mxl[l] = f[1];
                            w.mxr[l] = f[2];
                            w.tx[l] = f[3];
                        }
                    }
                    let k = &mut self.chunks[c];
                    let k = if rest { &mut k.r } else { &mut k.w };
                    if zf {
                        k.nqz[l] = nq;
                        k.npz[l] = np;
                        k.tqz[l] = t;
                    } else {
                        k.nqx[l] = nq;
                        k.npx[l] = np;
                        k.tqx[l] = t;
                    }
                }
            }
        }
        self.law_awake(&awake, rest, dt);
        // the outflow limiter, for awake free columns: shared among threads natively (each reads
        // the faces and fills its own chunk's scales), then taken
        let mut scales = std::mem::take(&mut self.limit_out);
        if scales.len() < awake.len() {
            scales.resize_with(awake.len(), || Box::new([1.0; CA]));
        }
        {
            let me = &*self;
            shared(
                &awake,
                &mut scales[..awake.len()],
                threads_for(awake.len(), self.max_threads),
                || (),
                |_, &c, o| me.limit_chunk(c, rest, dt, o),
            );
        }
        for (&c, o) in awake.iter().zip(scales.iter_mut()) {
            let k = &mut self.chunks[c];
            let k = if rest { &mut k.r } else { &mut k.w };
            std::mem::swap(&mut k.scale, o);
        }
        self.limit_out = scales;
        // a rest whose law gave no flow anywhere in its chunk is still (until a rest column is set)
        if rest {
            for k in self.chunks.iter_mut() {
                if k.active != 0 {
                    let r = &k.r;
                    k.rest_moving = (0..CA).any(|l| {
                        r.nqx[l] != 0.0 || r.nqz[l] != 0.0 || r.npx[l] != 0.0 || r.npz[l] != 0.0
                    });
                }
            }
        }
    }

    /// An awake chunk's outflow limiter (each free column's outflows scaled to the water it has),
    /// for `momentum`, not written.
    #[allow(clippy::needless_range_loop)] // `l` indexes several arrays and finds neighbours
    fn limit_chunk(&self, c: usize, rest: bool, dt: f32, o: &mut [f32; CA]) {
        let k = lay(&self.chunks[c], rest);
        o.copy_from_slice(&k.scale[..]);
        for l in 0..CA {
            if self.chunks[c].held[l] || k.floor[l].is_nan() {
                continue;
            }
            let mut out = (k.nqx[l] + k.npx[l]).max(0.0) + (k.nqz[l] + k.npz[l]).max(0.0);
            if let Some((c2, l2)) = self.step_col(c, l, 1) {
                let n = lay(&self.chunks[c2], rest);
                out += (-(n.nqx[l2] + n.npx[l2])).max(0.0);
            }
            if let Some((c2, l2)) = self.step_col(c, l, 3) {
                let n = lay(&self.chunks[c2], rest);
                out += (-(n.nqz[l2] + n.npz[l2])).max(0.0);
            }
            let out = out * dt;
            let d = k.depth[l];
            o[l] = if out > d { d / out } else { 1.0 };
        }
    }

    /// One face's law, one face at a time (a sleeping chunk's faces toward an awake one; an awake
    /// chunk's go eight at a time by `law_awake`): the face of column (c, l) toward `d` (E or S)
    /// in one layer, as (its flow, the river's carried flow, its slosh clock).
    fn face_at(
        &self,
        c: usize,
        l: usize,
        d: usize,
        zf: bool,
        rest: bool,
        dt: f32,
    ) -> (f32, f32, f32) {
        let np = self.carried(c, l, d, zf, rest);
        // the face's flow before this substep, and whether it is sloshing (the
        // water as it is only; the rest layer is generated, never stirred)
        let mut before = 0.0f32;
        let mut sloshing = false;
        let nq = {
            let q_of = |cc: usize, ll: usize, z: bool| -> f32 {
                let k = lay(&self.chunks[cc], rest);
                if z { k.qz[ll] } else { k.qx[ll] }
            };
            match self.step_col(c, l, d) {
                Some((c2, l2)) => {
                    let (ka, kb) = (lay(&self.chunks[c], rest), lay(&self.chunks[c2], rest));
                    let (ga, gb) = (ka.floor[l], kb.floor[l2]);
                    if ga.is_nan() || gb.is_nan() || (ka.depth[l] <= 0.0 && kb.depth[l2] <= 0.0) {
                        0.0
                    } else {
                        let q = q_of(c, l, zf);
                        let qa = self
                            .step_col(c, l, d ^ 1)
                            .map_or(q, |(c3, l3)| q_of(c3, l3, zf));
                        let qb = q_of(c2, l2, zf);
                        // the cross-direction faces about this one: each column's own
                        // and the one before it
                        let perp = |cc: usize, ll: usize| -> f32 {
                            let own = q_of(cc, ll, !zf);
                            let before = self
                                .step_col(cc, ll, if zf { 1 } else { 3 })
                                .map_or(0.0, |(c4, l4)| q_of(c4, l4, !zf));
                            0.5 * (own + before)
                        };
                        let qp = 0.5 * (perp(c, l) + perp(c2, l2));
                        before = q;
                        if !rest {
                            let t = if zf { ka.tqz[l] } else { ka.tqx[l] };
                            sloshing = t <= self.cfg.slosh_window;
                        }
                        face(
                            &self.cfg,
                            ga,
                            ka.depth[l],
                            gb,
                            kb.depth[l2],
                            q,
                            qa,
                            qb,
                            qp,
                            sloshing,
                            dt,
                        )
                    }
                }
                None => 0.0,
            }
        };
        let k = lay(&self.chunks[c], rest);
        let t = if zf { k.tqz[l] } else { k.tqx[l] };
        (nq, np, if before * nq < 0.0 { 0.0 } else { t + dt })
    }

    /// The face law over every face of the awake chunks `awake` in one layer, by `law::faces`:
    /// each chunk's halo gathered (its columns and one round it from its neighbours, as `step_col`
    /// finds them), its faces computed eight at a time, then all written with the river's carried
    /// flow. Natively the chunks are shared among threads (CPU step 4): each reads the layer and
    /// fills its own chunks' faces, and the faces are written after.
    fn law_awake(&mut self, awake: &[usize], rest: bool, dt: f32) {
        let mut outs = std::mem::take(&mut self.law_out);
        if outs.len() < awake.len() {
            outs.resize_with(awake.len(), law::Faces::new);
        }
        {
            let me = &*self;
            shared(
                awake,
                &mut outs[..awake.len()],
                threads_for(awake.len(), self.max_threads),
                || Box::new(law::Halo::new()),
                |h, &c, o| me.law_faces(c, rest, dt, h, o),
            );
        }
        // each chunk takes its faces' arrays (swapped: the old ones are written over next time)
        for (&c, o) in awake.iter().zip(outs.iter_mut()) {
            let k = &mut self.chunks[c];
            let k = if rest { &mut k.r } else { &mut k.w };
            std::mem::swap(&mut k.nqx, &mut o.nqx);
            std::mem::swap(&mut k.nqz, &mut o.nqz);
            std::mem::swap(&mut k.tqx, &mut o.tqx);
            std::mem::swap(&mut k.tqz, &mut o.tqz);
            std::mem::swap(&mut k.npx, &mut o.npx);
            std::mem::swap(&mut k.npz, &mut o.npz);
            if self.cfg.riemann {
                std::mem::swap(&mut k.mxl, &mut o.mxl);
                std::mem::swap(&mut k.mxr, &mut o.mxr);
                std::mem::swap(&mut k.tx, &mut o.tx);
                std::mem::swap(&mut k.mzl, &mut o.mzl);
                std::mem::swap(&mut k.mzr, &mut o.mzr);
                std::mem::swap(&mut k.tz, &mut o.tz);
            }
        }
        self.law_out = outs;
    }

    /// One awake chunk's faces for [`Self::law_awake`], not written.
    fn law_faces(&self, c: usize, rest: bool, dt: f32, h: &mut law::Halo, out: &mut law::Faces) {
        self.halo(c, rest, h);
        let k = lay(&self.chunks[c], rest);
        if self.cfg.riemann {
            law::riemann_faces(h, out);
        } else {
            law::faces(&self.cfg, h, &k.tqx, &k.tqz, !rest, dt, out);
        }
        for l in 0..CA {
            out.npx[l] = self.carried(c, l, 0, false, rest);
            out.npz[l] = self.carried(c, l, 2, true, rest);
        }
    }

    /// Chunk `c`'s layer with one column round it (`law::Halo`): its neighbours' edge columns and
    /// the two corners the law reads (the east's north, the south's west).
    fn halo(&self, c: usize, rest: bool, h: &mut law::Halo) {
        *h = law::Halo::new();
        let cs = CS as usize;
        let put = |h: &mut law::Halo, n: u32, l: usize, x: i32, z: i32| {
            if n == NONE {
                return;
            }
            let k = lay(&self.chunks[n as usize], rest);
            let i = law::Halo::at(x, z);
            h.floor[i] = k.floor[l];
            h.depth[i] = k.depth[l];
            h.qx[i] = k.qx[l];
            h.qz[i] = k.qz[l];
            // the rest layer's momentum is its river's flow (fixed, as its depths are)
            let (hu, hv) = if rest {
                let f = self.chunks[n as usize].flow[l];
                (f[0], f[1])
            } else {
                (k.hu[l], k.hv[l])
            };
            h.hu[i] = hu;
            h.hv[i] = hv;
        };
        let me = c as u32;
        for z in 0..CS {
            for x in 0..CS {
                put(h, me, (z * CS + x) as usize, x, z);
            }
        }
        let nbr = self.chunks[c].nbr;
        for j in 0..CS {
            let ju = j as usize;
            put(h, nbr[0], ju * cs, CS, j);
            put(h, nbr[1], ju * cs + cs - 1, -1, j);
            put(h, nbr[2], ju, j, CS);
            put(h, nbr[3], (cs - 1) * cs + ju, j, -1);
        }
        let of = |n: u32, d: usize| {
            if n == NONE {
                NONE
            } else {
                self.chunks[n as usize].nbr[d]
            }
        };
        put(h, of(nbr[0], 3), (cs - 1) * cs, CS, -1);
        put(h, of(nbr[2], 1), cs - 1, -1, CS);
    }

    /// The river's flow carried across the face of column (c, l) toward `d` (E or S) in one layer
    /// (m²/s, + toward `d`), before the limiter: the map's (`Chunk::flow`, the two columns'
    /// averaged), through the face as deep as the water as generated has it; in the water as it is,
    /// in proportion to how much of that depth it still has there (none through a wall or a block
    /// risen over the water, less where the water fell), never more. Untouched, the two layers
    /// carry the same, so the river stays as it is; a dam stops it in the water as it is alone.
    fn carried(&self, c: usize, l: usize, d: usize, zf: bool, rest: bool) -> f32 {
        let Some((c2, l2)) = self.step_col(c, l, d) else {
            return 0.0;
        };
        let (ka, kb) = (&self.chunks[c], &self.chunks[c2]);
        let ax = usize::from(zf);
        let p = 0.5 * (ka.flow[l][ax] + kb.flow[l2][ax]);
        if p == 0.0 {
            return 0.0;
        }
        // the water the sending column has over the face (upwind: none from a column whose level
        // is under the other's floor, as a hollow's under the lip it would be pushed over)
        let through = |la: &Layer, lb: &Layer| -> f32 {
            let (ga, gb) = (la.floor[l], lb.floor[l2]);
            let from = if p > 0.0 {
                ga + la.depth[l]
            } else {
                gb + lb.depth[l2]
            };
            let h = from - ga.max(gb);
            if h.is_finite() { h.max(0.0) } else { 0.0 }
        };
        let hr = through(&ka.r, &kb.r);
        if hr <= DRY {
            return 0.0;
        }
        if rest {
            return p;
        }
        p * (through(&ka.w, &kb.w) / hr).min(1.0)
    }

    /// Settles one layer's faces (the limiter applied); returns, for faces between an awake and a
    /// sleeping chunk, (sleeper, the flow into it, sleeper's column, whether the face jumped).
    fn settle(&mut self, rest: bool) -> Vec<(usize, usize, bool, f32, bool)> {
        let jump = self.cfg.jump;
        // the awake chunks' faces, shared among threads natively (each reads the layer and fills
        // its own), then written in chunk order with the rest, as one at a time would
        let awake: Vec<usize> = (0..self.chunks.len())
            .filter(|&c| self.chunks[c].active & 1 != 0)
            .collect();
        let mut outs = std::mem::take(&mut self.settle_out);
        if outs.len() < awake.len() {
            outs.resize_with(awake.len(), SettleOut::default);
        }
        {
            let me = &*self;
            shared(
                &awake,
                &mut outs[..awake.len()],
                threads_for(awake.len(), self.max_threads),
                || (),
                |_, &c, o| me.settle_chunk(c, rest, jump, o),
            );
        }
        let mut edges = Vec::new();
        let mut next = 0;
        for c in 0..self.chunks.len() {
            let a = self.chunks[c].active;
            if a == 0 {
                continue;
            }
            if a & 1 != 0 {
                let o = &mut outs[next];
                next += 1;
                let k = &mut self.chunks[c];
                let k = if rest { &mut k.r } else { &mut k.w };
                std::mem::swap(&mut k.qx, &mut o.qx);
                std::mem::swap(&mut k.qz, &mut o.qz);
                std::mem::swap(&mut k.px, &mut o.px);
                std::mem::swap(&mut k.pz, &mut o.pz);
                edges.extend(o.edges.iter().map(|&(l, zf, t, j)| (c, l, zf, t, j)));
                continue;
            }
            for l in 0..CA {
                for (zf, d) in [(false, 0usize), (true, 2usize)] {
                    if !Self::computes(a, l, zf) {
                        continue;
                    }
                    let Some((c2, l2)) = self.step_col(c, l, d) else {
                        continue;
                    };
                    let (ka, kb) = (&self.chunks[c], &self.chunks[c2]);
                    let (la, lb) = if rest { (&ka.r, &kb.r) } else { (&ka.w, &kb.w) };
                    let raw = if zf { la.nqz[l] } else { la.nqx[l] };
                    let rawp = if zf { la.npz[l] } else { la.npx[l] };
                    let s = if raw + rawp > 0.0 {
                        if ka.awake { la.scale[l] } else { 1.0 }
                    } else if kb.awake {
                        lb.scale[l2]
                    } else {
                        1.0
                    };
                    let (nq, np) = (raw * s, rawp * s);
                    let old = if zf {
                        la.qz[l] + la.pz[l]
                    } else {
                        la.qx[l] + la.px[l]
                    };
                    let (wa, wb) = (ka.awake, kb.awake);
                    let k = &mut self.chunks[c];
                    let k = if rest { &mut k.r } else { &mut k.w };
                    if zf {
                        k.qz[l] = nq;
                        k.pz[l] = np;
                    } else {
                        k.qx[l] = nq;
                        k.px[l] = np;
                    }
                    if c != c2 && wa != wb {
                        let total = nq + np;
                        edges.push((c, l, zf, total, (total - old).abs() > jump));
                    }
                }
            }
        }
        self.settle_out = outs;
        edges
    }

    /// Whether chunk `c`'s rest and its neighbours' are still: every rest flow it reads is zero
    /// (`share` keeps its latch, the rest's net is nothing).
    fn rest_still(&self, c: usize) -> bool {
        !self.chunks[c].rest_moving
            && self.chunks[c]
                .nbr
                .iter()
                .all(|&m| m == NONE || !self.chunks[m as usize].rest_moving)
    }

    /// An awake chunk's columns' net flows (m/s; the water's, and the rest's unless still), for
    /// the balance, not written. Each column's share is taken in order by the balance: a cut
    /// reaches down a river in one sweep, reading the shares already taken upstream.
    fn balance_chunk(&self, c: usize, o: &mut BalanceOut) {
        let still = self.rest_still(c);
        let k = &self.chunks[c];
        o.changed = false;
        for l in 0..CA {
            if k.w.floor[l].is_nan() || k.held[l] {
                continue;
            }
            o.net[l] = self.net(c, l, false);
            o.rest[l] = if still { 0.0 } else { self.net(c, l, true) };
            // its share as the shares stand (`Self::share`): the sweep's own unless one changes
            // somewhere this substep (then the balance takes them in order itself)
            let share = if still {
                if Self::out_of_rest(k, l) {
                    0.0
                } else {
                    k.share[l]
                }
            } else {
                self.share(c, l)
            };
            o.changed |= share != k.share[l];
            o.share[l] = share;
            o.run[l] = if share > 0.0 { 0.0 } else { self.runs_on(c, l) };
        }
    }

    /// An awake chunk's faces settled (the limiter applied), for [`Self::settle`], not written:
    /// its flows, and its faces toward a sleeping chunk.
    fn settle_chunk(&self, c: usize, rest: bool, jump: f32, o: &mut SettleOut) {
        let ka = &self.chunks[c];
        let la = lay(ka, rest);
        o.qx.copy_from_slice(&la.qx[..]);
        o.qz.copy_from_slice(&la.qz[..]);
        o.px.copy_from_slice(&la.px[..]);
        o.pz.copy_from_slice(&la.pz[..]);
        o.edges.clear();
        for l in 0..CA {
            for (zf, d) in [(false, 0usize), (true, 2usize)] {
                let Some((c2, l2)) = self.step_col(c, l, d) else {
                    continue;
                };
                let kb = &self.chunks[c2];
                let lb = lay(kb, rest);
                let raw = if zf { la.nqz[l] } else { la.nqx[l] };
                let rawp = if zf { la.npz[l] } else { la.npx[l] };
                let s = if raw + rawp > 0.0 {
                    if ka.awake { la.scale[l] } else { 1.0 }
                } else if kb.awake {
                    lb.scale[l2]
                } else {
                    1.0
                };
                let (nq, np) = (raw * s, rawp * s);
                let old = if zf {
                    la.qz[l] + la.pz[l]
                } else {
                    la.qx[l] + la.px[l]
                };
                if zf {
                    o.qz[l] = nq;
                    o.pz[l] = np;
                } else {
                    o.qx[l] = nq;
                    o.px[l] = np;
                }
                if c != c2 && ka.awake != kb.awake {
                    let total = nq + np;
                    o.edges.push((l, zf, total, (total - old).abs() > jump));
                }
            }
        }
    }

    /// Whether column `l` of chunk `k` is out of the water as generated: no rest there (a column an
    /// edit opened), or generated water whose floor has been built up to or over the level it stood
    /// at (a dam across a river). Such a column changes by its own flows alone: the rest layer's
    /// divergence there (the implicit spring of a drawn river's step, or of a reach whose flow
    /// varies) is water that can't be there any more, and applied to the top of a dam it poured
    /// water onto it for ever (BUGS.md #40). Its neighbours keep their rest flows across its faces,
    /// so the reach above a dam still backs up and the one below still drains. Read from the
    /// column's state each substep, so a world saved with water standing on a dam heals on load.
    fn out_of_rest(k: &Chunk, l: usize) -> bool {
        let (floor, depth) = (k.r.floor[l], k.r.depth[l]);
        floor.is_nan() || (depth > DRY && k.w.floor[l] >= floor + depth - DRY)
    }

    /// How much of the flow the water as generated brings into column (c, l) still comes in, by
    /// the water as it is (0..=1): over the faces the rest's flow enters by, the flow in (no more
    /// than the rest's on each) over the rest's. The rest layer's divergence at the column (its
    /// implicit spring or sink: a drawn step's lip pours, a junction or a narrowing carries more
    /// out than in, a lake's mouth takes the river in) is scaled by it, as a river's own flow
    /// passes on what reaches it: untouched it is 1 and the river rests exactly as drawn; below a
    /// dam it falls to 0 as the reach drains, so the reach keeps no spring to refill it, nor a
    /// lake at its mouth a sink to drain it, and it dries completely (BUGS.md #41); a column the
    /// rest's flow doesn't enter (a river's head at the loaded world's edge) keeps its spring.
    /// None out of the water as generated (`out_of_rest`).
    fn share(&self, c: usize, l: usize) -> f32 {
        let k = &self.chunks[c];
        if Self::out_of_rest(k, l) {
            return 0.0;
        }
        // over the faces the rest's flow enters by, weighted by it: whether the column it comes
        // from is still in the rest. A column cut off upstream (a dam, `out_of_rest`) takes the
        // reach below it out with it, down the rest's own flow, as far as the river it carried
        // went on (to a junction whose other river brings most of the flow, or the lake it ran
        // into); a wave, a stone in the bed or the slosh of an edit moves no column out.
        let (mut got, mut want) = (0.0f32, 0.0f32);
        for d in 0..4 {
            let Some((c2, l2)) = self.step_col(c, l, d) else {
                continue;
            };
            let n = &self.chunks[c2];
            // the rest's flow into (c, l) across this face
            let q = match d {
                0 => -(k.r.qx[l] + k.r.px[l]),
                1 => n.r.qx[l2] + n.r.px[l2],
                2 => -(k.r.qz[l] + k.r.pz[l]),
                _ => n.r.qz[l2] + n.r.pz[l2],
            };
            if q <= 0.0 {
                continue;
            }
            let from = if n.w.floor[l2].is_nan() {
                0.0
            } else {
                n.share[l2]
            };
            want += q;
            got += q * from;
        }
        let ratio = if want <= 1e-5 { 1.0 } else { got / want };
        // latched: the rest whole or none, so a river nobody cut keeps it exactly
        let was = k.share[l];
        if was > 0.0 && ratio < self.cfg.rest_cut {
            0.0
        } else if was == 0.0 && ratio > self.cfg.rest_back {
            1.0
        } else {
            was
        }
    }

    /// The river's flow out of column (c, l) past the grid (m/s): across each face its map's
    /// river runs out by where the rest has no flow (the loaded world's edge, a wall the river
    /// was drawn into), as deep as its water still is of its rest. A column in the rest has it in
    /// its rest's divergence (a sink); one out of it (`share`) keeps it, so a reach cut off
    /// upstream still runs on out of the world as its river did, and drains.
    fn runs_on(&self, c: usize, l: usize) -> f32 {
        let k = &self.chunks[c];
        let (rd, wd) = (k.r.depth[l], k.w.depth[l]);
        if Self::out_of_rest(k, l) || rd <= DRY {
            return 0.0;
        }
        let [fx, fz] = k.flow[l];
        let mut out = 0.0;
        for (d, v) in [(0, fx), (1, -fx), (2, fz), (3, -fz)] {
            if v <= 0.0 {
                continue;
            }
            let rest = match (d, self.step_col(c, l, d)) {
                (_, None) => 0.0,
                (0, _) => k.r.qx[l] + k.r.px[l],
                (2, _) => k.r.qz[l] + k.r.pz[l],
                (1, Some((c2, l2))) => {
                    let n = &self.chunks[c2].r;
                    n.qx[l2] + n.px[l2]
                }
                (_, Some((c2, l2))) => {
                    let n = &self.chunks[c2].r;
                    n.qz[l2] + n.pz[l2]
                }
            };
            if rest.abs() < 1e-6 {
                out += v;
            }
        }
        out * (wd / rd).min(1.0)
    }

    /// Falling asleep: keeps the flow each edge face brings into its column (the water's less the
    /// rest's by the column's share, as the account counts it) and its balance (BUGS.md #41b).
    fn keep_edges(&mut self, c: usize, mut bal: f64) {
        let mut kept = [[0.0f32; 4]; CA];
        for (l, kl) in kept.iter_mut().enumerate() {
            let k = &self.chunks[c];
            if k.w.floor[l].is_nan() || k.held[l] {
                continue;
            }
            let share = k.share[l];
            for (d, kd) in kl.iter_mut().enumerate() {
                let Some((c2, l2)) = self.step_col(c, l, d) else {
                    continue;
                };
                if c2 == c {
                    continue;
                }
                let n = &self.chunks[c2];
                let (w, r) = match d {
                    0 => (-(k.w.qx[l] + k.w.px[l]), -(k.r.qx[l] + k.r.px[l])),
                    2 => (-(k.w.qz[l] + k.w.pz[l]), -(k.r.qz[l] + k.r.pz[l])),
                    1 => (n.w.qx[l2] + n.w.px[l2], n.r.qx[l2] + n.r.px[l2]),
                    _ => (n.w.qz[l2] + n.w.pz[l2], n.r.qz[l2] + n.r.pz[l2]),
                };
                *kd = w - share * r;
                // An edge toward a chunk already asleep carries what that one kept across it
                // from now on (no one steps it): its flow is this chunk's too, or a swing caught
                // at different moments on the two sides would make or lose water (BUGS.md #48).
                if !n.awake && !n.held[l2] && !n.w.floor[l2].is_nan() {
                    let theirs = -n.kept[l2][d ^ 1];
                    bal += f64::from(theirs - *kd);
                    *kd = theirs;
                }
            }
        }
        let k = &mut self.chunks[c];
        k.kept = kept;
        k.drift = bal;
    }

    /// A layer's net flow into column (c, l) (m/s).
    fn net(&self, c: usize, l: usize, rest: bool) -> f32 {
        let k = lay(&self.chunks[c], rest);
        let mut net = -k.qx[l] - k.px[l] - k.qz[l] - k.pz[l];
        if let Some((c2, l2)) = self.step_col(c, l, 1) {
            let n = lay(&self.chunks[c2], rest);
            net += n.qx[l2] + n.px[l2];
        }
        if let Some((c2, l2)) = self.step_col(c, l, 3) {
            let n = lay(&self.chunks[c2], rest);
            net += n.qz[l2] + n.pz[l2];
        }
        net
    }

    /// One substep of `dt` water seconds over the awake chunks (and the edges of sleeping ones
    /// beside them): the water as it is and as generated both stepped; each free column changes
    /// by the difference of their flows.
    fn substep(&mut self, dt: f32) {
        self.substeps += 1;
        let n = self.chunks.len();
        // which chunks compute which faces: an awake one all its own; a sleeping one those toward
        // an awake east or south neighbour
        for c in 0..n {
            let k = &self.chunks[c];
            let mut a = 0u8;
            if k.awake {
                a = 1;
            } else {
                if k.nbr[0] != NONE && self.chunks[k.nbr[0] as usize].awake {
                    a |= 2;
                }
                if k.nbr[2] != NONE && self.chunks[k.nbr[2] as usize].awake {
                    a |= 4;
                }
            }
            self.chunks[c].active = a;
        }
        let t0 = host::now();
        self.momentum(false, dt);
        self.cost.law_ms += host::elapsed_ms(t0);
        let t0 = host::now();
        self.momentum(true, dt);
        self.cost.rest_law_ms += host::elapsed_ms(t0);
        let t0 = host::now();
        let edges = self.settle(false);
        let rest_edges = self.settle(true);
        self.cost.settle_ms += host::elapsed_ms(t0);
        let t_balance = host::now();
        // across an awake and a sleeping chunk: the sleeper's account, by the same difference
        for ((c, l, zf, nq, jump), (_, _, _, rq, _)) in edges.into_iter().zip(rest_edges) {
            let d = if zf { 2 } else { 0 };
            let Some((c2, l2)) = self.step_col(c, l, d) else {
                continue;
            };
            let wa = self.chunks[c].awake;
            let (sleeper, sign) = if wa { (c2, 1.0) } else { (c, -1.0) };
            let col = if wa { (c2, l2) } else { (c, l) };
            let dir = match (wa, zf) {
                (true, false) => 1,
                (true, true) => 3,
                (false, false) => 0,
                (false, true) => 2,
            };
            // the rest's flow counted as far as it still comes in at the sleeper's column (its
            // share, frozen as it fell asleep): a drained reach asleep owes nothing for the river
            // that no longer runs through it (BUGS.md #41)
            if !self.chunks[col.0].held[col.1] {
                let share = self.chunks[col.0].share[col.1];
                let kept = self.chunks[col.0].kept[col.1][dir];
                self.chunks[sleeper].owed +=
                    f64::from(sign * (nq - share * rq) - kept) * f64::from(dt);
            }
            if jump {
                self.wake(sleeper);
            }
        }
        // the water balance, for awake free columns (held ones keep their level)
        let t = f64::from(dt) + self.t;
        let cfg = self.cfg;
        let mut slept: Vec<(usize, f64)> = Vec::new();
        // each awake column's net flows, shared among threads natively (each reads the settled
        // flows and fills its own chunk's), then the balance in chunk order
        let awake: Vec<usize> = (0..n).filter(|&c| self.chunks[c].awake).collect();
        let mut nets = std::mem::take(&mut self.balance_out);
        if nets.len() < awake.len() {
            nets.resize_with(awake.len(), BalanceOut::default);
        }
        {
            let me = &*self;
            shared(
                &awake,
                &mut nets[..awake.len()],
                threads_for(awake.len(), self.max_threads),
                || (),
                |_, &c, o| me.balance_chunk(c, o),
            );
        }
        // No share changed as they stood: the sweep in order would read the same, so the shares
        // and run-offs worked out with the flows stand; else they are taken in order here.
        let in_order = nets[..awake.len()].iter().any(|o| o.changed);
        for (at, &c) in awake.iter().enumerate() {
            let mut moved = 0.0f32;
            let mut bal = 0.0f64;
            let still = self.rest_still(c);
            for l in 0..CA {
                let k = &self.chunks[c];
                if k.w.floor[l].is_nan() || k.held[l] {
                    continue;
                }
                let share = if !in_order {
                    nets[at].share[l]
                } else if still {
                    if Self::out_of_rest(k, l) {
                        0.0
                    } else {
                        k.share[l]
                    }
                } else {
                    self.share(c, l)
                };
                let net = nets[at].net[l]
                    - if share > 0.0 {
                        if still { 0.0 } else { share * nets[at].rest[l] }
                    } else if !in_order {
                        nets[at].run[l]
                    } else {
                        self.runs_on(c, l)
                    };
                // The Riemann law's momentum (ADR 0081): this column's +x and +z faces' fluxes as
                // their low side takes them, the west's and north's as their high side does.
                let mom = cfg.riemann.then(|| {
                    // one layer's momentum change at this column: its +x and +z faces as their low
                    // side takes them, the west's and north's as their high side does; against a
                    // wall west or north (no column there), the wall's push
                    let terms = |rest: bool| -> (f32, f32) {
                        let k = lay(&self.chunks[c], rest);
                        if k.floor[l].is_nan() {
                            return (0.0, 0.0);
                        }
                        let (mut du, mut dv) = (-k.mxl[l] - k.tz[l], -k.mzl[l] - k.tx[l]);
                        let wall = 0.5 * G * k.depth[l] * k.depth[l];
                        match self.step_col(c, l, 1) {
                            Some((c4, l4)) if !lay(&self.chunks[c4], rest).floor[l4].is_nan() => {
                                let w = lay(&self.chunks[c4], rest);
                                du += w.mxr[l4];
                                dv += w.tx[l4];
                            }
                            _ => du += wall,
                        }
                        match self.step_col(c, l, 3) {
                            Some((c4, l4)) if !lay(&self.chunks[c4], rest).floor[l4].is_nan() => {
                                let w = lay(&self.chunks[c4], rest);
                                dv += w.mzr[l4];
                                du += w.tz[l4];
                            }
                            _ => dv += wall,
                        }
                        (du, dv)
                    };
                    let (du, dv) = terms(false);
                    // as the depth does: less its share of the rest's, so an untouched river,
                    // freed, stays as generated (ADR 0081)
                    if share > 0.0 && !still {
                        let (ru, rv) = terms(true);
                        (du - share * ru, dv - share * rv)
                    } else {
                        (du, dv)
                    }
                });
                let k = &mut self.chunks[c];
                k.share[l] = share;
                bal += f64::from(net);
                k.w.depth[l] = (k.w.depth[l] + net * dt).max(0.0);
                if let Some((du, dv)) = mom {
                    let d = k.w.depth[l];
                    let (hu0, hv0) = (k.w.hu[l], k.w.hv[l]);
                    let (mut hu, mut hv) = (hu0 + dt * du, hv0 + dt * dv);
                    // the column's clock since its flow last reversed, for the slosh's drag
                    let clock = if hu * hu0 < 0.0 || hv * hv0 < 0.0 {
                        0.0
                    } else {
                        k.w.tc[l] + dt
                    };
                    k.w.tc[l] = clock;
                    if d <= DRY {
                        hu = 0.0;
                        hv = 0.0;
                    } else {
                        // Manning friction, semi-implicit (never reverses the flow).
                        let speed = (hu * hu + hv * hv).sqrt() / d;
                        let mut fr = 1.0
                            + dt * G * cfg.manning * cfg.manning * speed
                                / (d * crate::watergrid::fast_cbrt(d));
                        // The slosh's drag (as the inertial law's, BUGS.md #41b): slow water pulled
                        // toward still over sloshDampS, weighted 1 / (1 + (u / sloshSpeedMs)²), so a
                        // flood or a river hardly feels it and the slosh it leaves dies and sleeps.
                        if cfg.slosh_damp > 0.0 && clock <= cfg.slosh_window {
                            let r = speed / cfg.slosh_speed;
                            fr += dt / cfg.slosh_damp / (1.0 + r * r);
                        }
                        hu /= fr;
                        hv /= fr;
                    }
                    k.w.hu[l] = hu;
                    k.w.hv[l] = hv;
                }
                // a river's film cut off from its rest (the reach below a dam) still draining soaks into
                // its bed: run off by `runs_on` in proportion to its depth it would only thin, and
                // a chunk of it fell asleep still owing its drain, woke to take it and slept again
                // for ever (BUGS.md #41c); a wetting front (net inflow) is kept
                if share == 0.0
                    && net < 0.0
                    && k.flow[l] != [0.0; 2]
                    && k.r.depth[l] > DRY
                    && k.w.depth[l] < FILM_SOAK
                {
                    k.w.depth[l] = 0.0;
                }
                if k.calm_t >= 0.0 {
                    // as a share of the band; in a reach out of the rest (cut off upstream), of
                    // a tenth of a shallow column's water too: its film still draining off the
                    // bed is not calm, however slowly its level falls (BUGS.md #41)
                    let band = if share == 0.0 {
                        (0.1 * k.w.depth[l].max(k.win[l]))
                            .clamp(cfg.sleep_band * 0.1, cfg.sleep_band)
                    } else {
                        cfg.sleep_band
                    };
                    moved = moved.max((k.w.depth[l] - k.win[l]).abs() / band);
                    // nor is a film out of the rest still running off at all: asleep it would
                    // keep its flow and never drain (BUGS.md #41b)
                    if share == 0.0
                        && k.w.depth[l] > DRY
                        && k.w.depth[l] < cfg.sleep_band
                        && k.win[l] - k.w.depth[l] > FILM_FALL
                    {
                        moved = 2.0;
                    }
                }
            }
            // what it still owes from its sleep comes in, by depth
            let k = &mut self.chunks[c];
            if k.owed != 0.0 {
                let want = (k.rel_rate * f64::from(dt)).abs().min(k.owed.abs()) * k.owed.signum();
                let tot: f64 = (0..CA)
                    .filter(|&l| !k.w.floor[l].is_nan() && !k.held[l])
                    .map(|l| f64::from(k.w.depth[l]))
                    .sum();
                if tot > 0.0 {
                    let r = (want / tot).max(-1.0);
                    let mut got = 0.0;
                    for l in 0..CA {
                        if k.w.floor[l].is_nan() || k.held[l] {
                            continue;
                        }
                        let add = (f64::from(k.w.depth[l]) * r) as f32;
                        k.w.depth[l] += add;
                        got += f64::from(add);
                    }
                    k.owed -= got;
                    if k.owed.abs() < 1e-9 {
                        k.owed = 0.0;
                    }
                }
                // what it owes past the water it has can't be taken (as an awake column's depth
                // stops at none): dropped, or a dry chunk would stay awake for ever
                if k.owed < 0.0 {
                    let left: f64 = (0..CA)
                        .filter(|&l| !k.w.floor[l].is_nan() && !k.held[l])
                        .map(|l| f64::from(k.w.depth[l]))
                        .sum();
                    if left <= 1e-6 {
                        k.owed = 0.0;
                    }
                }
            }
            // the calm window: asleep once still within the band for CALM_S
            if k.calm_t < 0.0 || moved > 1.0 {
                k.calm_t = t;
                k.win = k.w.depth;
            } else if t - k.calm_t >= cfg.calm_s && k.owed == 0.0 {
                k.awake = false;
                // still water asleep: no momentum to carry (ADR 0081)
                k.w.hu.fill(0.0);
                k.w.hv.fill(0.0);
                slept.push((c, bal));
                *k.w.scale = [1.0; CA];
                *k.r.scale = [1.0; CA];
                // what rests is drawn as it is (no margin)
                for l in 0..CA {
                    if !k.held[l] {
                        k.drawn[l] = f32::NAN;
                    }
                }
            }
        }
        self.balance_out = nets;
        // a free column the change has reached (its level `RELEASE` off its rest) frees the held
        // columns beside it
        let mut free: Vec<(usize, usize)> = Vec::new();
        for c in 0..n {
            if !self.chunks[c].awake {
                continue;
            }
            for l in 0..CA {
                let k = &self.chunks[c];
                if k.w.floor[l].is_nan() || k.held[l] {
                    continue;
                }
                let lv = k.w.floor[l] + k.w.depth[l];
                let rest = if k.r.floor[l].is_nan() {
                    k.w.floor[l]
                } else {
                    k.r.floor[l] + k.r.depth[l]
                };
                if (lv - rest).abs() <= self.cfg.release {
                    continue;
                }
                for d in 0..4 {
                    if let Some((c2, l2)) = self.step_col(c, l, d) {
                        let o = &self.chunks[c2];
                        if o.held[l2] && !o.w.floor[l2].is_nan() {
                            free.push((c2, l2));
                        }
                    }
                }
            }
        }
        for (c, l) in free {
            self.free(c, l);
        }
        for (c, bal) in slept {
            self.keep_edges(c, bal);
        }
        // a sleeping chunk keeps its imbalance
        for k in self.chunks.iter_mut() {
            if !k.awake && k.drift != 0.0 {
                k.owed += k.drift * f64::from(dt);
            }
        }
        // a sleeping chunk whose account would move its water half the wake band wakes
        for c in 0..n {
            let k = &self.chunks[c];
            if k.awake || k.owed == 0.0 {
                continue;
            }
            let wet = k.wet().max(1) as f64;
            // or owes half the water it has (a film running off, asleep on its kept flows,
            // would otherwise never pay: BUGS.md #41b)
            let has = || -> f64 {
                (0..CA)
                    .filter(|&l| !k.w.floor[l].is_nan() && !k.held[l])
                    .map(|l| f64::from(k.w.depth[l]))
                    .sum()
            };
            if k.owed.abs() / wet > f64::from(self.cfg.wake_band) * 0.5
                || (k.owed < 0.0 && {
                    let h = has();
                    h > OWED_MIN && -k.owed > 0.5 * h
                })
            {
                self.wake(c);
            }
        }
        self.t = t;
        self.cost.balance_ms += host::elapsed_ms(t_balance);
    }

    /// Writes changed free columns as blocks: full cells to the level, the top cell in eighths,
    /// emptied cells cleared (never a solid, never what isn't water or open).
    fn draw(&mut self) -> Vec<Write> {
        let liquid = self.cfg.liquid;
        let mut writes = Vec::new();
        for c in 0..self.chunks.len() {
            for l in 0..CA {
                let k = &self.chunks[c];
                if k.w.floor[l].is_nan() || k.held[l] {
                    continue;
                }
                let level = if k.w.depth[l] > 0.01 {
                    k.w.floor[l] + k.w.depth[l]
                } else {
                    k.w.floor[l]
                };
                let drawn = k.drawn[l];
                if !drawn.is_nan()
                    && (level - drawn).abs() < STEP * 0.5 + self.cfg.hyst
                    && !(drawn > k.w.floor[l] && level <= k.w.floor[l])
                {
                    continue;
                }
                let (f, (x, z), floor) = (k.f, k.xz(l), k.w.floor[l]);
                let top = level.max(if drawn.is_nan() { level } else { drawn });
                // Only the rows between the drawn level and the new one can change (owner,
                // 2026-11-30, the dam-break measurement: re-checking every column from its floor
                // cost ~900 ms a second at a 64-block dam's peak); a column not drawn since its
                // cells were written otherwise is drawn whole, from its floor.
                let bottom = if drawn.is_nan() {
                    floor
                } else {
                    level.min(drawn)
                };
                let r0 = row_of_m(f64::from(floor)).max(row_of_m(f64::from(bottom)) - 1);
                let mut r1 = row_of_m(f64::from(top)) + 1;
                self.cost.draw_cols += 1;
                // Not drawn since its cells were written otherwise (a held lake freed, a scan, an
                // edit): the liquid standing on in the column over its level is its own, cleared
                // too (BUGS.md #177: a sheet of water hung along a removed dam's face).
                if drawn.is_nan() {
                    while self
                        .cells
                        .get(cell(f, x, r1 + 1, z))
                        .is_some_and(|b| cells::kind_of(b) == Kind::Liquid)
                    {
                        r1 += 1;
                    }
                }
                self.cost.draw_rows += (r1 - r0 + 1).max(0) as u64;
                for r in r0..=r1 {
                    let w = cell(f, x, r, z);
                    let Some(now) = self.cells.get(w) else {
                        continue; // not loaded
                    };
                    let kd = cells::kind_of(now);
                    if kd == Kind::Solid {
                        continue;
                    }
                    let h = level - m_of_row(r) as f32;
                    // A block water passes (leaves) stays: flooded while the water stands half a
                    // fill step into it, dry when it goes; the water in it is the column's.
                    if let Some(wet) = cells::passes(now) {
                        let want = h >= STEP * 0.5;
                        if want != wet {
                            self.cells.set(
                                w,
                                if want {
                                    cells::PASS_WET
                                } else {
                                    cells::PASS_DRY
                                },
                            );
                            writes.push(Write {
                                cell: w,
                                state: 0,
                                was: now,
                                flood: Some(want),
                            });
                        }
                        continue;
                    }
                    let want = if h >= CELL_H as f32 - STEP * 0.5 {
                        Some(liquid)
                    } else if h >= STEP * 0.5 {
                        Some(dwell_blocks::liquid_at_fill(liquid, f64::from(h) / CELL_H))
                    } else if kd == Kind::Liquid {
                        Some(M.air)
                    } else {
                        None
                    };
                    if let Some(want) = want {
                        let b = cells::byte_of(want);
                        if b != now {
                            self.cells.set(w, b);
                            writes.push(Write {
                                cell: w,
                                state: want,
                                was: now,
                                flood: None,
                            });
                        }
                    }
                }
                self.chunks[c].drawn[l] = level;
                self.flood_near(f, x, z, r0 - 2, r1, &mut writes);
            }
        }
        writes
    }

    /// The water in face `f`'s column (x, z) and the four beside it: each wet column's floor and
    /// level (face-local m).
    fn water_near(&self, f: FaceFrame, x: i32, z: i32) -> Vec<(f32, f32)> {
        [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .filter_map(|(dx, dz)| {
                let (c, l) = self.find(f, x + dx, z + dz)?;
                let k = &self.chunks[c];
                (!k.w.floor[l].is_nan() && k.w.depth[l] > 0.01)
                    .then(|| (k.w.floor[l], k.w.floor[l] + k.w.depth[l]))
            })
            .collect()
    }

    /// Blocks holding water in their open part (ramps, `cells::HOLDS_*`) in rows `r0..=r1` of
    /// column (x, z) and the four beside it: flooded while the water beside or over them stands
    /// half a fill step into their cell, dry when it goes (BUGS.md #36: the grid had kept them dry);
    /// water standing over them on higher floors (a film over a terrace) leaves them dry.
    fn flood_near(
        &mut self,
        f: FaceFrame,
        x: i32,
        z: i32,
        r0: i32,
        r1: i32,
        writes: &mut Vec<Write>,
    ) {
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (cx, cz) = (x + dx, z + dz);
            // no such block in the chunks the rows run through: nothing to flood or drain
            let (a, b) = (cell(f, cx, r0, cz), cell(f, cx, r1, cz));
            let (ya, yb) = (a[1].min(b[1]), a[1].max(b[1]));
            let size = dwell_world::CHUNK_SIZE;
            if !(ya.div_euclid(size)..=yb.div_euclid(size))
                .any(|cy| self.cells.may_hold(chunk_of(a[0], cy * size, a[2])))
            {
                continue;
            }
            let mut near: Option<Vec<(f32, f32)>> = None;
            for r in r0..=r1 {
                let w = cell(f, cx, r, cz);
                let Some(now) = self.cells.get(w) else {
                    continue;
                };
                let Some(wet) = cells::holds(now) else {
                    continue;
                };
                // Only water that can reach the open part: a column whose floor is below half a
                // step into the cell (the low side's), not a film running over the ramp's top or
                // the terrace above it (owner, 2026-12-15).
                // And only water deeper than thin water (owner, 2026-12-16: ramps "still showing
                // with sides and z fighting"): water up to `THIN_STEPS` eighths is drawn as wet
                // ground, a ramp under it too; flooded, the ramp was drawn as a cell of water.
                let near = near.get_or_insert_with(|| self.water_near(f, cx, cz));
                let half = m_of_row(r) as f32 + STEP * 0.5;
                let over = half + STEP * THIN_STEPS;
                let want = near
                    .iter()
                    .any(|&(floor, level)| floor < half && level >= over);
                if want != wet {
                    let b = if want {
                        cells::HOLDS_WET
                    } else {
                        cells::HOLDS_DRY
                    };
                    self.cells.set(w, b);
                    writes.push(Write {
                        cell: w,
                        state: 0,
                        was: now,
                        flood: Some(want),
                    });
                }
            }
        }
    }

    /// The free water as saved (version 1 of the grid's record): each chunk with free columns,
    /// their floors, depths and flows. Held columns are found again from the world's blocks.
    pub fn save(&self, _revision: impl Fn(ChunkCoord) -> u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.t.to_le_bytes());
        let kept: Vec<&Box<Chunk>> = self
            .chunks
            .iter()
            .filter(|k| (0..CA).any(|l| !k.w.floor[l].is_nan() && !k.held[l]))
            .collect();
        out.extend_from_slice(&(kept.len() as u32).to_le_bytes());
        for k in kept {
            out.push(match k.f.face {
                dwell_world::Face::A => 0,
                dwell_world::Face::B => 1,
            });
            out.extend_from_slice(&k.cx.to_le_bytes());
            out.extend_from_slice(&k.cz.to_le_bytes());
            for l in 0..CA {
                let free = !k.w.floor[l].is_nan() && !k.held[l];
                out.push(free as u8);
                if free {
                    for v in [
                        k.w.floor[l],
                        k.w.depth[l],
                        k.w.qx[l],
                        k.w.qz[l],
                        k.r.floor[l],
                        k.r.depth[l],
                        k.r.qx[l],
                        k.r.qz[l],
                    ] {
                        out.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
            out.extend_from_slice(&k.owed.to_le_bytes());
        }
        // The far water after the chunks (older records end there; older builds stop reading).
        if let Some(far) = &self.far {
            far.save(&mut out);
        }
        // The Riemann law's momentum (ADR 0081): each kept chunk's free columns' `hu`, `hv`, in the
        // order above. After everything an older build reads, so it still opens the world.
        out.extend_from_slice(MOMENTUM_MAGIC);
        let kept: Vec<&Box<Chunk>> = self
            .chunks
            .iter()
            .filter(|k| (0..CA).any(|l| !k.w.floor[l].is_nan() && !k.held[l]))
            .collect();
        out.extend_from_slice(&(kept.len() as u32).to_le_bytes());
        for k in kept {
            out.push(u8::from(k.f.is_b()));
            out.extend_from_slice(&k.cx.to_le_bytes());
            out.extend_from_slice(&k.cz.to_le_bytes());
            for l in (0..CA).filter(|&l| !k.w.floor[l].is_nan() && !k.held[l]) {
                out.extend_from_slice(&k.w.hu[l].to_le_bytes());
                out.extend_from_slice(&k.w.hv[l].to_le_bytes());
            }
        }
        out
    }

    /// The free water restored (None if the record isn't the grid's: older worlds' water is found
    /// again from their blocks). Returns the chunks restored.
    pub fn restore(
        &mut self,
        bytes: &[u8],
        _revision: impl Fn(ChunkCoord) -> u32,
    ) -> Option<usize> {
        let mut r = Reader { b: bytes, at: 0 };
        if r.take(4)? != MAGIC {
            return None;
        }
        self.t = f64::from_le_bytes(r.take(8)?.try_into().ok()?);
        let n = u32::from_le_bytes(r.take(4)?.try_into().ok()?) as usize;
        for _ in 0..n {
            let f = if r.take(1)?[0] == 0 {
                FaceFrame::A
            } else {
                FaceFrame::B
            };
            let cx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
            let cz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
            let c = self.chunk_index(f, cx, cz);
            for l in 0..CA {
                if r.take(1)?[0] == 1 {
                    let mut v = [0.0f32; 8];
                    for x in &mut v {
                        *x = f32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    }
                    let k = &mut self.chunks[c];
                    k.w.floor[l] = v[0];
                    k.w.depth[l] = v[1];
                    k.w.qx[l] = v[2];
                    k.w.qz[l] = v[3];
                    k.r.floor[l] = v[4];
                    k.r.depth[l] = v[5];
                    k.rest_moving = true;
                    k.r.qx[l] = v[6];
                    k.r.qz[l] = v[7];
                    k.held[l] = false;
                    if !v[4].is_nan() {
                        let (x, z) = k.xz(l);
                        k.flow[l] = Self::flow_of(self.flows.as_ref(), f, x, z, v[5]);
                        // its river's current at its generated depth, as when it was held, so
                        // a saved world's freed river runs as the river round it on load
                        k.river[l] = match &self.rivers {
                            Some(rivers) if v[5] > DRY => rivers(f, x, z, f64::from(v[5]))
                                .map_or([0.0; 2], |[u, w]| [u as f32, w as f32]),
                            _ => [0.0; 2],
                        };
                    }
                    k.drawn[l] = f32::NAN;
                }
            }
            let owed = f64::from_le_bytes(r.take(8)?.try_into().ok()?);
            let k = &mut self.chunks[c];
            k.owed = owed;
            k.awake = true;
            k.calm_t = -1.0;
            k.rel_rate = owed / self.cfg.release_s;
        }
        let mut at = r.at;
        if let Some(far) = self.far.as_mut() {
            let _ = far.restore(r.b, &mut at);
        }
        // The momentum (a record from before 0.79.19 has none: its water starts from rest).
        self.restore_momentum(bytes, at);
        Some(n)
    }

    /// [`Water::save`]'s momentum record from `b[at..]`, if it starts there.
    fn restore_momentum(&mut self, b: &[u8], mut at: usize) -> Option<()> {
        let mut take = |n: usize| -> Option<&[u8]> {
            let s = b.get(at..at + n)?;
            at += n;
            Some(s)
        };
        if take(4)? != MOMENTUM_MAGIC {
            return None;
        }
        let n = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        for _ in 0..n {
            let face_b = take(1)?[0] != 0;
            let cx = i32::from_le_bytes(take(4)?.try_into().ok()?);
            let cz = i32::from_le_bytes(take(4)?.try_into().ok()?);
            let c = self
                .chunks
                .iter()
                .position(|k| k.f.is_b() == face_b && k.cx == cx && k.cz == cz)?;
            let free: Vec<usize> = (0..CA)
                .filter(|&l| !self.chunks[c].w.floor[l].is_nan() && !self.chunks[c].held[l])
                .collect();
            for l in free {
                let hu = f32::from_le_bytes(take(4)?.try_into().ok()?);
                let hv = f32::from_le_bytes(take(4)?.try_into().ok()?);
                let w = &mut self.chunks[c].w;
                w.hu[l] = hu;
                w.hv[l] = hv;
            }
        }
        Some(())
    }
}

const MAGIC: &[u8; 4] = b"DWG1";
/// The momentum record after the far water's (ADR 0081; `Water::save`).
const MOMENTUM_MAGIC: &[u8; 4] = b"MOM1";

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.at..self.at + n)?;
        self.at += n;
        Some(s)
    }
}

#[cfg(test)]
mod tests;
