//! Ports `client/src/lod/lodSystem.test.ts`. The TS fakes resolve worker promises when the test
//! says; here the fake host queues each job and `finish` reports results back with their tokens.

use super::*;
use crate::grid::{MAX_ALIGNED_LEVEL, is_face_b_section, origin_m};
use dwell_world::FaceFrame;
use dwell_world::inside_build_volume;
use dwell_world::lod::{
    PAD, VOLUME, ancestor, kind_from_bounds, mirror_row_bottom, section_origin,
};

/// A deterministic PRNG (mulberry32), as the TS tests use.
fn rng(seed: u32) -> impl FnMut() -> f64 {
    let mut a = seed as i32;
    move || {
        a = a.wrapping_add(0x6d2b_79f5_u32 as i32);
        let mut t = (a ^ ((a as u32) >> 15) as i32).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ ((t as u32) >> 7) as i32).wrapping_mul(61 | t)) ^ t;
        f64::from((t ^ ((t as u32) >> 14) as i32) as u32) / 4_294_967_296.0
    }
}

fn zero() -> f64 {
    0.0
}

/// The flat test world with its surface at `top` instead of 0.
fn flat_bounds_at(top: f64) -> LodBounds {
    LodBounds {
        lo: top,
        hi: top - 1.0,
        lo_b: f64::NEG_INFINITY,
        hi_b: f64::NEG_INFINITY,
        any_inside: true,
        bifacial: false,
    }
}

/// The bifacial test world's crust per face: the core (Phase 16; 512 m, 1024 rows, since 0.76).
const CRUST: i64 = dwell_world::CORE_LAYERS as i64;

/// Both faces, each flat: ground where a face-local cell's bottom is below `CRUST`.
fn bifacial_bounds() -> LodBounds {
    LodBounds {
        lo: f64::NEG_INFINITY,
        hi: CRUST as f64,
        lo_b: f64::NEG_INFINITY,
        hi_b: CRUST as f64,
        any_inside: true,
        bifacial: true,
    }
}

/// Face A's ground in the bifacial test world is this material, face B's is stone.
const FACE_A_MATERIAL: u16 = 3;
fn stone() -> u16 {
    dwell_blocks::require("dwell:stone")
}
const SURFACE_LEN: usize = (PAD * PAD) as usize * SURFACE_STRIDE;

/// The bifacial test world at LOD: both faces flat, as `bifacial_bounds` says.
fn bifacial_section(c: LodCoord) -> GeneratedSection {
    bifacial_section_in(c, &dwell_world::WorldBounds::DEFAULT)
}

/// [`bifacial_section`] in a world of these bounds (its own disc, as the worker's generator is).
fn bifacial_section_in(c: LodCoord, world: &dwell_world::WorldBounds) -> GeneratedSection {
    let mut cells = vec![0u16; VOLUME];
    let kind = dwell_world::lod::kind_from_bounds_of(c, &bifacial_bounds(), world);
    let y0 = section_origin(c).y;
    let size = cell_size(c.level);
    if kind != LodKind::Empty {
        for y in -1..=32 {
            let bottom = y0 + i64::from(y) * size;
            let on_a = row_face(c, y) == Face::A;
            // The face-local bottom of the cell, within the crust: on face A its own, on face B
            // that of its mirror image; the other side of the midplane is that face's crust.
            let solid = if on_a {
                bottom < CRUST && bottom + size > -CRUST
            } else {
                mirror_row_bottom(bottom, size) < CRUST
                    && mirror_row_bottom(bottom, size) + size > -CRUST
            };
            if !solid {
                continue;
            }
            let material = if on_a { FACE_A_MATERIAL } else { stone() };
            for z in -1..=32 {
                for x in -1..=32 {
                    cells[cell_index(x, y, z)] = material;
                }
            }
        }
    }
    GeneratedSection {
        tints: Vec::new(),
        cells,
        surface: Some(vec![0.0; SURFACE_LEN]),
        surface_b: Some(vec![0.0; SURFACE_LEN]),
    }
}

/// A section of real terrain, as the client's worldgen worker answers (`dwell-client` jobs).
fn terrain_section(t: &dwell_worldgen::BifacialTerrain, c: LodCoord) -> GeneratedSection {
    let mut cells = Vec::new();
    let (mut a, mut b) = (
        dwell_world::lod::LodSurfaces::new(),
        dwell_world::lod::LodSurfaces::new(),
    );
    t.generate_lod(c, &mut cells, Some(&mut a), Some(&mut b));
    let first = dwell_world::lod::first_face_a_row(c);
    let pack = |s: &dwell_world::lod::LodSurfaces, ran: bool| {
        (ran && dwell_world::lod::in_world(c) && !s.is_empty()).then(|| {
            s.iter()
                .flat_map(|c| {
                    [
                        c.height,
                        f32::from(c.material),
                        f32::from(u8::from(c.valid) | (u8::from(c.wet) << 1)),
                        c.water,
                    ]
                })
                .collect()
        })
    };
    GeneratedSection {
        tints: Vec::new(),
        cells,
        surface: pack(&a, first <= SECTION_CELLS),
        surface_b: pack(&b, first >= 0),
    }
}

/// The flat world at LOD: stone where a cell's bottom is below 0.
fn flat_section(c: LodCoord) -> GeneratedSection {
    flat_section_at(c, 0)
}

fn flat_section_at(c: LodCoord, top: i64) -> GeneratedSection {
    let mut cells = vec![0u16; VOLUME];
    let kind = kind_from_bounds(c, &flat_bounds_at(top as f64));
    let y0 = section_origin(c).y;
    let size = cell_size(c.level);
    if kind != LodKind::Empty {
        for y in -1..=32 {
            if y0 + i64::from(y) * size >= top {
                continue;
            }
            for z in -1..=32 {
                for x in -1..=32 {
                    cells[cell_index(x, y, z)] = 2;
                }
            }
        }
    }
    GeneratedSection {
        tints: Vec::new(),
        cells,
        surface: None,
        surface_b: None,
    }
}

enum Job {
    Bounds(i32, i32, i32),
    Generate(LodCoord, u64),
    Mesh(u64, usize),
}

/// What a meshing job was given (the TS kept every job's options and cells).
#[derive(Clone, Debug)]
struct MeshRecord {
    water_drop: f64,
    /// The first column of `surface` (None: no surface).
    surface_head: Option<[f32; 4]>,
    /// With `record_cells`: whether the cells hold face A's material, and stone.
    has_face_a: bool,
    has_stone: bool,
    /// The cells hold `EXPLICIT_MARK` (a modified section's, as the test server sends them).
    explicit: bool,
}

/// A state only the test server's modified sections hold.
fn explicit_mark() -> u16 {
    dwell_blocks::require("dwell:bedrock")
}

/// Worker pools whose jobs finish when the test says, in any order; the renderer; the streamed
/// chunks; the network.
#[derive(Default)]
struct Host {
    pending: Vec<Job>,
    /// Generation (and bounds) below this level never finishes: a stalled or very slow device.
    stuck_below: i32,
    /// Serve the bifacial test world instead of the flat one.
    bifacial: bool,
    /// The flat test world's surface (m; 0 unless a test needs ground deeper than the midplane).
    flat_top: i64,
    /// Every generated section's surface is a river: floor 118 m, water 121 m.
    river: bool,
    /// Generate (and mesh, for real) this terrain instead of the test worlds.
    terrain: Option<std::sync::Arc<dwell_worldgen::BifacialTerrain>>,
    /// With `terrain`: the meshing jobs waiting, by token, and every section's mesh as set.
    jobs: HashMap<u64, LodMeshJob>,
    sections: HashMap<LodId, (Vec3, f64, SectionMeshes)>,
    /// Every section asked of the generator.
    generated: Vec<LodCoord>,
    meshes: Vec<MeshRecord>,
    record_cells: bool,
    /// Bytes of each mesh (for the cache budget); 0: empty meshes.
    mesh_bytes: usize,
    // The view.
    meshed: HashSet<LodId>,
    /// Every section given a payload, in order.
    set: Vec<LodId>,
    shown: Vec<(LodId, u8, Fade)>,
    stand_ins: Vec<StandInBox>,
    // The chunks: drawable (and loaded) where `drawable` says, or held.
    drawable: Option<Box<dyn Fn(ChunkCoord) -> bool>>,
    held: HashSet<ChunkCoord>,
    // The network.
    requests: Vec<Vec<LodSectionRequest>>,
    chunk_requests: Vec<Vec<ChunkCoordNet>>,
    arriving: Vec<ChunkCoord>,
    /// The chunks' revision (None: unknown, the LOD selects every frame).
    drawn_rev: Option<u64>,
    /// The world the generator builds (its size's disc; 1× by default).
    world: dwell_world::WorldBounds,
}

impl Host {
    fn new() -> Self {
        Self::default()
    }
    fn with_chunks(drawable: impl Fn(ChunkCoord) -> bool + 'static) -> Self {
        Self {
            drawable: Some(Box::new(drawable)),
            ..Self::default()
        }
    }
}

impl SectionSource for Host {
    fn lod_bounds(&mut self, level: i32, i: i32, k: i32) {
        if level >= self.stuck_below {
            self.pending.push(Job::Bounds(level, i, k));
        }
    }
    fn lod(&mut self, c: LodCoord, token: u64) {
        self.generated.push(c);
        if c.level >= self.stuck_below {
            self.pending.push(Job::Generate(c, token));
        }
    }
}

impl SectionMesher for Host {
    fn mesh_section(&mut self, job: LodMeshJob, token: u64) {
        if self.terrain.is_some() {
            self.jobs.insert(token, job);
            self.pending.push(Job::Mesh(token, 0));
            return;
        }
        // Selection only needs to know a mesh exists (the mesher's own tests test meshing).
        let (has_face_a, has_stone) = if self.record_cells {
            let s = stone();
            (job.cells.contains(&FACE_A_MATERIAL), job.cells.contains(&s))
        } else {
            (false, false)
        };
        self.meshes.push(MeshRecord {
            water_drop: job.water_drop,
            surface_head: job.surface.as_ref().map(|s| [s[0], s[1], s[2], s[3]]),
            has_face_a,
            has_stone,
            explicit: job.cells.contains(&explicit_mark()),
        });
        self.pending.push(Job::Mesh(token, self.mesh_bytes));
    }
}

impl LodView for Host {
    fn set_lod_section(&mut self, id: LodId, o: Vec3, cell: f64, meshes: Option<SectionMeshes>) {
        if self.terrain.is_some()
            && let Some(m) = &meshes
        {
            self.sections.insert(id, (o, cell, m.clone()));
        }
        if meshes.is_some() {
            self.set.push(id);
            self.meshed.insert(id);
        } else {
            self.meshed.remove(&id);
        }
    }
    fn show_lod_sections(&mut self, visible: &[(LodId, u8, Fade)]) {
        self.shown = visible.to_vec();
    }
    fn show_lod_stand_ins(&mut self, stand_ins: &[StandInBox]) {
        self.stand_ins = stand_ins.to_vec();
    }
}

impl ChunkReadiness for Host {
    fn chunk_drawable(&self, c: ChunkCoord) -> bool {
        self.drawable.as_ref().is_some_and(|f| f(c)) || self.held.contains(&c)
    }
    fn drawable_revision(&self) -> Option<u64> {
        self.drawn_rev
    }
}

impl LodNetwork for Host {
    fn request_sections(&mut self, sections: Vec<LodSectionRequest>) {
        self.requests.push(sections);
    }
    fn request_chunks(&mut self, coords: Vec<ChunkCoordNet>) {
        self.arriving
            .extend(coords.iter().map(|&c| ChunkCoord::from_array(c)));
        self.chunk_requests.push(coords);
    }
}

/// Finishes a random share of the pending jobs, reporting their results back.
fn finish(lod: &mut LodSystem, h: &mut Host, random: &mut dyn FnMut() -> f64, share: f64) {
    let now = std::mem::take(&mut h.pending);
    let mut done = Vec::new();
    for job in now {
        if random() < share {
            done.push(job);
        } else {
            h.pending.push(job);
        }
    }
    for job in done {
        match job {
            Job::Bounds(level, i, k) => {
                let b = if let Some(t) = &h.terrain {
                    t.lod_bounds_at(level, i, k)
                } else if h.bifacial {
                    bifacial_bounds()
                } else {
                    flat_bounds_at(h.flat_top as f64)
                };
                lod.on_lod_bounds(level, i, k, Some(b));
            }
            Job::Generate(c, token) => {
                let mut s = if let Some(t) = &h.terrain {
                    terrain_section(t, c)
                } else if h.bifacial {
                    bifacial_section_in(c, &h.world)
                } else {
                    flat_section_at(c, h.flat_top)
                };
                if h.river {
                    let mut surface = vec![0.0f32; SURFACE_LEN];
                    for col in surface.chunks_mut(SURFACE_STRIDE) {
                        col.copy_from_slice(&[118.0, 12.0, 3.0, 121.0]);
                    }
                    s.surface = Some(surface);
                }
                lod.on_generated(token, Some(s));
            }
            Job::Mesh(token, _) if h.jobs.contains_key(&token) => {
                let job = h.jobs.remove(&token).expect("job");
                let options = dwell_mesh::MeshSectionOptions {
                    surface: job.surface.as_deref(),
                    water_drop: job.water_drop,
                    mirror: job.mirror,
                };
                let m = dwell_mesh::mesh_section(&job.cells, &options).expect("meshes");
                lod.on_meshed(token, m, h);
            }
            Job::Mesh(token, bytes) => {
                let mut m = SectionMeshes::default();
                if bytes > 0 {
                    m.opaque.positions = vec![0.0; bytes / 4];
                }
                lod.on_meshed(token, m, h);
            }
        }
    }
}

fn camera(position: Vec3, yaw_deg: f64, pitch_deg: f64) -> LodCamera {
    LodCamera {
        position,
        yaw_deg,
        pitch_deg,
        fov_y_deg: 75.0,
        aspect: 16.0 / 9.0,
        height_px: 1080.0,
        magnification: 1.0,
        detail_magnification: 1.0,
    }
}

fn contains(c: LodCoord, p: Vec3) -> bool {
    // The section's box in metres (its rows are the cell height tall).
    let (lo, hi) = section_box(c);
    (0..3).all(|a| p[a] >= lo[a] && p[a] < hi[a])
}

fn covering(leaves: &[LodCoord], p: Vec3) -> usize {
    leaves.iter().filter(|&&c| contains(c, p)).count()
}

/// A random point in the camera's view, up to `range` away, inside the world (face A).
fn point_in_view(cam: &LodCamera, random: &mut dyn FnMut() -> f64, range: f64) -> Option<Vec3> {
    let yaw = cam.yaw_deg.to_radians();
    let pitch = cam.pitch_deg.to_radians();
    let f = [
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    ];
    let r = [-yaw.cos(), 0.0, yaw.sin()];
    let u = [
        r[1] * f[2] - r[2] * f[1],
        r[2] * f[0] - r[0] * f[2],
        r[0] * f[1] - r[1] * f[0],
    ];
    let ty = (cam.fov_y_deg * std::f64::consts::PI / 360.0).tan();
    let sx = (random() * 2.0 - 1.0) * ty * cam.aspect;
    let sy = (random() * 2.0 - 1.0) * ty;
    let d = random().powi(2) * range;
    let mut p = [0.0; 3];
    for a in 0..3 {
        p[a] = cam.position[a] + d * (f[a] + sx * r[a] + sy * u[a]);
    }
    let radius = f64::from(dwell_world::WORLD_RADIUS);
    let inside = !FaceFrame::at_height(p[1]).is_b()
        && inside_build_volume(
            p[0].floor() as i64,
            dwell_world::row_of_m(p[1]).into(),
            p[2].floor() as i64,
        )
        && p[0] * p[0] + p[2] * p[2] < radius * radius;
    inside.then_some(p)
}

fn system(pixel_error: f64, cache_mb: usize, gen_jobs: usize, mesh_jobs: usize) -> LodSystem {
    LodSystem::new(LodOptions::new(
        pixel_error,
        cache_mb * 1_048_576,
        gen_jobs,
        mesh_jobs,
    ))
}

fn leaves(s: &Selection, with_stand_ins: bool) -> Vec<LodCoord> {
    let mut l: Vec<LodCoord> = s
        .drawn
        .iter()
        .chain(&s.empty)
        .chain(&s.chunks)
        .copied()
        .collect();
    if with_stand_ins {
        l.extend(s.stand_ins.iter().map(|x| x.hole));
    }
    l
}

fn cc(x: i32, y: i32, z: i32) -> ChunkCoord {
    ChunkCoord::new(x, y, z)
}

fn chebyshev(c: ChunkCoord, at: ChunkCoord) -> i32 {
    (c.x - at.x)
        .abs()
        .max((c.y - at.y).abs())
        .max((c.z - at.z).abs())
}

// --- LOD selection (§6.6) ------------------------------------------------------------------------

#[test]
fn covers_the_view_with_no_holes_or_overlaps_every_frame_while_moving_and_swapping() {
    let mut random = rng(7);
    // Chunks within 3 of the body are streamed (and drawable after a while).
    let mut host = Host::with_chunks(|c| chebyshev(c, cc(0, 0, 0)) <= 3);
    let mut lod = system(4.0, 64, 16, 8);
    // Walk, look around, then rise with the dev camera to 200 km (four of the world's radii).
    let mut path = Vec::new();
    for i in 0..60 {
        let i = f64::from(i);
        path.push(camera([0.5 + i * 3.0, 1.6, 0.5], i * 6.0, -10.0));
    }
    for i in 0..90 {
        let i = f64::from(i);
        let alt = 1.6 * (2e5f64 / 1.6).powf(i / 89.0);
        path.push(camera(
            [180.0, alt, 0.5 + i * alt * 0.01],
            30.0,
            -20.0 - i * 0.7,
        ));
    }
    let mut checked = 0;
    let mut frames = 0u32;
    for cam in &path {
        for _ in 0..3 {
            frames += 1;
            // A device that keeps up: well within FORCE_CHUNKS_AFTER_MS, so never a forced path.
            lod.update(cam, f64::from(frames), &mut host);
            finish(&mut lod, &mut host, &mut random, 0.5);
            if !lod.active {
                continue;
            }
            let s = lod.last_selection().clone();
            // Every drawn section has a mesh and is shown; nothing else is shown.
            for &c in &s.drawn {
                assert!(host.meshed.contains(&id_of(c)));
            }
            let shown: HashSet<LodId> = host.shown.iter().map(|x| x.0).collect();
            assert_eq!(shown.len(), s.drawn.len());
            let l = leaves(&s, false);
            for _ in 0..100 {
                let Some(p) = point_in_view(cam, &mut random, 3e5) else {
                    continue;
                };
                let n = covering(&l, p);
                assert_eq!(n, 1, "frame {frames}: {n} leaves hold {p:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 2000, "{checked}");
    // Near the body the streamed chunks stand in for level 0; high above, coarse levels only.
    let start = camera([0.5, 1.6, 0.5], 0.0, -10.0);
    let mut i = 0;
    while i < 2000 && !lod.chunk_visible(cc(0, 0, 0)) {
        frames += 1;
        lod.update(&start, f64::from(frames) * 16.0, &mut host);
        finish(&mut lod, &mut host, &mut random, 1.0);
        i += 1;
    }
    assert!(!lod.last_selection().chunks.is_empty());
    assert!(lod.chunk_visible(cc(0, 0, 0)));
    assert!(!lod.chunk_visible(cc(40, 0, 0))); // not streamed: LOD draws there
}

#[test]
fn shows_the_streamed_chunks_around_the_player_while_the_levels_above_them_are_not_ready() {
    // Regression (phone playtest): chunks were drawn only once every LOD level down to them was
    // generated, so a device whose LOD generation stalled drew nothing at all.
    let mut host = Host::with_chunks(|c| chebyshev(c, cc(0, 0, 0)) <= 3);
    host.stuck_below = 12;
    let mut lod = system(4.0, 64, 16, 8);
    let cam = camera([0.5, 1.6, 0.5], 0.0, -10.0);
    let mut random = rng(3);
    // Looking around, then standing still: 3 s, past FORCE_CHUNKS_AFTER_MS.
    for frame in 1..=60 {
        let at = if frame < 40 {
            camera([0.5, 1.6, 0.5], f64::from(frame) * 9.0, -10.0)
        } else {
            cam
        };
        lod.update(&at, f64::from(frame) * 50.0, &mut host);
        finish(&mut lod, &mut host, &mut zero, 1.0);
        let l = leaves(lod.last_selection(), true);
        for _ in 0..100 {
            if let Some(p) = point_in_view(&at, &mut random, 3e6) {
                assert!(covering(&l, p) <= 1);
            }
        }
    }
    assert!(lod.active);
    for c in [cc(0, 0, 0), cc(1, 0, 2), cc(-2, -1, 1)] {
        assert!(lod.chunk_visible(c), "{c:?}");
    }
    // Coarse sections are not drawn over the chunks (unready ones are stand-ins); drawn ones have meshes.
    for &c in &lod.last_selection().drawn {
        assert!(host.meshed.contains(&id_of(c)));
    }
    assert!(!lod.chunk_visible(cc(40, 0, 0))); // not streamed
}

#[test]
fn fills_the_holes_of_the_forced_path_with_clipped_ancestors_no_mountain_is_cut_off() {
    // Regression (phone playtest, 2026-10-07): with level-0/1 jobs lagging and the chunks streamed
    // as a sphere, the forced path to the chunks left the unready sections around them undrawn:
    // peaks vanished (loaded, collidable, hidden) and the section below showed a flat cut.
    let mut host = Host::with_chunks(|c| c.x * c.x + c.y * c.y + c.z * c.z <= 9 + 3);
    host.stuck_below = 2;
    let mut lod = system(4.0, 64, 16, 8);
    lod.set_detail_distance(Some(128.0));
    let cam = camera([0.5, 1.6, 0.5], 0.0, -10.0);
    for frame in 1..=1500 {
        lod.update(&cam, f64::from(frame) * 50.0, &mut host);
        finish(&mut lod, &mut host, &mut zero, 1.0);
    }
    let s = lod.last_selection();
    assert!(!s.stand_ins.is_empty());
    let l = leaves(s, true);
    for x in (-200..=200).step_by(4) {
        for z in (-200..=200).step_by(4) {
            for y in [-1.0, 1.0] {
                let p = [f64::from(x) + 0.5, y, f64::from(z) + 0.5];
                assert_eq!(covering(&l, p), 1, "{p:?}");
            }
        }
    }
    // Each stand-in's source is a meshed ancestor of its hole.
    for st in &s.stand_ins {
        assert!(host.meshed.contains(&id_of(st.from)));
        assert!(st.from.level > st.hole.level);
        assert!(contains(st.from, origin_m(st.hole)));
    }
    assert_eq!(host.stand_ins.len(), s.stand_ins.len());
}

#[test]
fn draws_the_streamed_chunks_inside_a_section_the_coarse_levels_call_empty() {
    // face-a-only: the flat test world's LOD has one face; the walk is face-agnostic.
    // Regression (BUGS.md #162, 2026-11-13): 25-40 m over a forest the treetops and the trunks'
    // tops were missing below the camera. A coarse section's kind comes from the terrain alone, so
    // one holding only the trees' upper parts is "empty", and the walk stopped there: the streamed
    // chunks inside it (loaded, meshed, drawable) were never shown. Up close the streamed chunks
    // are the truth, as in a buried section. In the flat world everything above y = 0 is empty.
    let at = cc(0, 4, 0); // 64-80 m up
    let mut host = Host::with_chunks(move |c| chebyshev(c, at) <= 3);
    let mut lod = system(4.0, 64, 16, 8);
    let cam = camera([16.5, 70.0, 16.5], 0.0, -70.0);
    for frame in 1..=80 {
        lod.update(&cam, f64::from(frame) * 50.0, &mut host);
        finish(&mut lod, &mut host, &mut zero, 1.0);
    }
    assert!(lod.active);
    for c in [at, cc(0, 3, 0), cc(1, 5, -2)] {
        assert!(lod.chunk_visible(c), "{c:?}");
    }
    // Far from the camera empty sky stays empty.
    assert!(!lod.chunk_visible(cc(0, 40, 0)));
}

#[test]
fn draws_the_streamed_chunks_inside_buried_sections_caves_deep_underground() {
    // Regression (phone playtest): the LOD treats rock well below the surface as buried and the
    // walk stopped there, so the streamed chunks of a cave inside it were never drawn. In the flat
    // world everything below y = 0 is buried.
    let at = cc(0, -12, 0); // 384 rows down
    let mut host = Host::with_chunks(move |c| chebyshev(c, at) <= 3);
    let mut lod = system(4.0, 64, 16, 8);
    let cam = camera(
        [16.5, dwell_world::m_of_row(at.y * 32 + 16), 16.5],
        30.0,
        0.0,
    );
    for frame in 1..=40 {
        lod.update(&cam, f64::from(frame) * 50.0, &mut host);
        finish(&mut lod, &mut host, &mut zero, 1.0);
    }
    assert!(lod.active);
    for c in [at, cc(1, -12, 2), cc(-2, -13, 1)] {
        assert!(lod.chunk_visible(c), "{c:?}");
    }
    // Far from the camera buried rock stays undrawn (no chunks there, nothing to show).
    assert!(!lod.chunk_visible(cc(0, -60, 0)));
}

#[test]
fn turning_around_shows_the_detail_already_loaded_it_does_not_depend_on_the_view() {
    // Regression (phone playtest): sections out of view were never refined, so turning showed
    // coarse sections popping to fine ones everywhere the view swept.
    let mut host = Host::new();
    let mut lod = system(8.0, 256, 64, 64);
    let mut frame = 0u32;
    let settle = |lod: &mut LodSystem, host: &mut Host, frame: &mut u32, cam: &LodCamera| {
        for _ in 0..600 {
            *frame += 1;
            lod.update(cam, f64::from(*frame) * 16.0, host);
            if host.pending.is_empty() && lod.active {
                return;
            }
            finish(lod, host, &mut zero, 1.0);
        }
    };
    let level_at = |lod: &LodSystem, p: Vec3| -> i32 {
        leaves(lod.last_selection(), false)
            .into_iter()
            .find(|&c| contains(c, p))
            .map_or(i32::MAX, |c| c.level)
    };
    let mut random = rng(5);
    settle(
        &mut lod,
        &mut host,
        &mut frame,
        &camera([0.0, 40.0, 0.0], 0.0, -10.0),
    );
    for yaw in [90.0, 180.0, 270.0] {
        let cam = camera([0.0, 40.0, 0.0], yaw, -10.0);
        frame += 1;
        lod.update(&cam, f64::from(frame) * 16.0, &mut host); // nothing new has loaded yet
        let points: Vec<Vec3> = (0..300)
            .filter_map(|_| point_in_view(&cam, &mut random, 50_000.0))
            .collect();
        let before: Vec<i32> = points.iter().map(|&p| level_at(&lod, p)).collect();
        settle(&mut lod, &mut host, &mut frame, &cam);
        for (n, &p) in points.iter().enumerate() {
            assert!(before[n] <= level_at(&lod, p));
        }
    }
}

/// The frame at which every chunk of `chunks` is shown as chunks, from a fresh start at `cam`
/// (jobs finish each frame, a few at a time), or None within `max_frames`.
fn frames_until_shown(
    cam: &LodCamera,
    groups: &[&[ChunkCoord]],
    max_frames: u32,
) -> Vec<Option<u32>> {
    let mut host = Host::with_chunks(|_| true);
    let mut lod = system(4.0, 256, 4, 4);
    lod.set_detail_distance(Some(256.0));
    let mut out = vec![None; groups.len()];
    for frame in 1..=max_frames {
        lod.update(cam, f64::from(frame) * 16.0, &mut host);
        finish(&mut lod, &mut host, &mut zero, 1.0);
        for (g, chunks) in groups.iter().enumerate() {
            if lod.active && out[g].is_none() && chunks.iter().all(|&c| lod.chunk_visible(c)) {
                out[g] = Some(frame);
            }
        }
        if out.iter().all(Option::is_some) {
            break;
        }
    }
    out
}

#[test]
fn the_full_detail_behind_the_camera_loads_as_soon_as_the_detail_ahead() {
    // Regression (owner, 2026-10-21: "I have to turn around to get them to load in"): work out of
    // view ranked as if its cells were 8 times smaller (OFF_VIEW_PRIORITY), so the level-1
    // sections behind the camera, which the chunks within the full-detail distance wait for, came
    // after every section of the view ahead, out to the horizon: the full detail behind appeared
    // only once the whole view had loaded, or once the player turned round.
    // The chunks the LOD shows as chunks once settled (the selection is the same facing any way).
    let p = [16.5, 40.0, 16.5];
    let settled = {
        let mut host = Host::with_chunks(|_| true);
        let mut lod = system(4.0, 256, 64, 64);
        lod.set_detail_distance(Some(256.0));
        let cam = camera(p, 90.0, 0.0);
        for frame in 1..=3000 {
            lod.update(&cam, f64::from(frame) * 16.0, &mut host);
            if host.pending.is_empty() && frame > 100 {
                break;
            }
            finish(&mut lod, &mut host, &mut zero, 1.0);
        }
        let mut shown = Vec::new();
        for x in -7..=7 {
            for z in -7..=7 {
                for y in -2..=2 {
                    if lod.chunk_visible(cc(x, y, z)) {
                        shown.push(cc(x, y, z));
                    }
                }
            }
        }
        shown
    };
    // Ahead (+X) and behind (−X), 5 to 7 chunks (160–224 m) out: past the streamed view and the
    // sections whose chunks are shown whatever the LOD (find_covered), so the LOD asks for them.
    // Well inside the full-detail distance (its edge is where the hysteresis decides).
    let inside = |c: &ChunkCoord| {
        let (lo, hi) = section_box(parent(lod_of_chunk(*c)));
        box_distance(p, lo, hi) < 200.0
    };
    let ahead: Vec<ChunkCoord> = settled
        .iter()
        .copied()
        .filter(|c| c.x >= 5 && inside(c))
        .collect();
    let behind: Vec<ChunkCoord> = settled
        .iter()
        .copied()
        .filter(|c| c.x <= -5 && inside(c))
        .collect();
    assert!(
        ahead.len() > 10 && behind.len() > 10,
        "{} {}",
        ahead.len(),
        behind.len()
    );
    // Facing +X from the start.
    let at = frames_until_shown(&camera(p, 90.0, 0.0), &[&ahead, &behind], 20_000);
    let (ahead_at, behind_at) = (at[0].expect("ahead shown"), at[1].expect("behind shown"));
    assert!(
        behind_at <= ahead_at + ahead_at / 2,
        "the full detail behind showed at frame {behind_at}, ahead at {ahead_at}"
    );
}

#[test]
fn counts_what_the_view_waits_for_ahead_and_behind_until_both_are_loaded() {
    // The stats' `waiting` (the bench's `until behind` / `until ahead`): [in view, out of view].
    let mut host = Host::with_chunks(|_| true);
    let mut lod = system(4.0, 256, 16, 16);
    lod.set_detail_distance(Some(256.0));
    let cam = camera([16.5, 40.0, 16.5], 90.0, 0.0);
    let mut seen_behind = false;
    let mut last = [usize::MAX; 3];
    for frame in 1..=5000 {
        lod.update(&cam, f64::from(frame) * 16.0, &mut host);
        last = lod.debug_stats().waiting;
        seen_behind |= last[1] > 0 && last[2] > 0;
        if host.pending.is_empty() && frame > 10 {
            break;
        }
        finish(&mut lod, &mut host, &mut zero, 1.0);
    }
    assert!(
        seen_behind,
        "work behind the camera is counted while it loads"
    );
    assert_eq!(last, [0, 0, 0], "and nothing is waited for once settled");
}

#[test]
fn draws_water_at_every_level_as_see_through_at_the_chunks_water_height() {
    // Regression (playtest: near and coarse water did not join): every level draws see-through
    // water with its surface 1/8 m lower in world units, as the chunks do.
    let mut host = Host::new();
    let mut lod = system(4.0, 64, 64, 64);
    for altitude in [100.0, 1e6] {
        for i in 0..200 {
            lod.update(
                &camera([0.0, altitude, 0.0], 0.0, -90.0),
                f64::from(i) * 16.0,
                &mut host,
            );
            if host.pending.is_empty() && lod.active {
                break;
            }
            finish(&mut lod, &mut host, &mut zero, 1.0);
        }
    }
    assert!(!host.meshes.is_empty());
    // water_drop is in cells: 1/8 m over the section's cell size, a power of two.
    let mut sizes = Vec::new();
    for m in &host.meshes {
        let size = 0.125 / m.water_drop;
        assert_eq!(size.log2().fract(), 0.0, "{size}");
        sizes.push(size);
    }
    assert!(sizes.iter().copied().fold(f64::INFINITY, f64::min) <= 2.0); // near levels...
    assert!(sizes.iter().copied().fold(0.0, f64::max) >= 256.0); // ...and coarse ones
}

#[test]
fn hands_the_mesher_each_columns_water_level_in_cells_as_its_surface_height() {
    // Regression (playtest: distant rivers drawn above their banks): the mesher draws water at
    // the surface data's water level, which must reach it in cells from the section's bottom like
    // the ground's height. A river: floor 118 m, water 121 m, in every column of every section.
    let mut host = Host::new();
    host.river = true;
    let mut lod = system(4.0, 64, 64, 64);
    for i in 0..200 {
        lod.update(
            &camera([0.0, 300.0, 0.0], 0.0, -30.0),
            f64::from(i) * 16.0,
            &mut host,
        );
        if host.pending.is_empty() && lod.active {
            break;
        }
        finish(&mut lod, &mut host, &mut zero, 1.0);
    }
    let surfaces: Vec<&MeshRecord> = host
        .meshes
        .iter()
        .filter(|m| m.surface_head.is_some())
        .collect();
    assert!(!surfaces.is_empty());
    for m in surfaces {
        let size = 0.125 / m.water_drop; // the section's cell size (m)
        let s = m.surface_head.expect("surface");
        // 3 m of water over the floor, in cells.
        let water = (f64::from(s[3]) - f64::from(s[0])) * size;
        assert!((water - 3.0).abs() < 5e-4, "{water}");
    }
}

/// Runs `cam` for `ms` of 50 ms frames from `now`.
fn run_for(lod: &mut LodSystem, host: &mut Host, now: &mut f64, cam: &LodCamera, ms: f64) {
    let end = *now + ms;
    while *now < end {
        lod.update(cam, *now, host);
        finish(lod, host, &mut zero, 1.0);
        *now += 50.0;
    }
}

#[test]
fn keeps_the_sections_the_view_uses_within_the_cache_budget_coarser_rather_than_over_it() {
    // Regression (playtest: the frame rate fell for minutes and memory kept growing): on a large or
    // 2× screen the sections the view used filled several times the cache budget.
    let mut host = Host::new();
    host.mesh_bytes = 64 * 1024;
    let budget = 80 * 1_048_576;
    let mut lod = system(4.0, 80, 64, 64);
    let mut now = 0.0;
    let low = camera([0.0, 40.0, 0.0], 0.0, -10.0);
    run_for(&mut lod, &mut host, &mut now, &low, 180_000.0);
    let stats = lod.debug_stats();
    assert!(stats.cache_bytes <= budget, "{}", stats.cache_bytes);
    assert!(stats.error_scale > 1.0);
    // Not needlessly coarse.
    assert!(stats.in_use_bytes as f64 > budget as f64 * 0.4);
    assert!(!lod.last_selection().drawn.is_empty());
    // Settled: neither coarser nor finer from here.
    run_for(&mut lod, &mut host, &mut now, &low, 60_000.0);
    assert_eq!(lod.debug_stats().error_scale, stats.error_scale);

    // Where the view needs less, it grows finer again.
    let high = camera([0.0, 20_000.0, 0.0], 0.0, -90.0);
    run_for(&mut lod, &mut host, &mut now, &high, 120_000.0);
    assert!(lod.debug_stats().error_scale < stats.error_scale);
    assert!(lod.debug_stats().cache_bytes <= budget);
}

#[test]
fn takes_the_pixel_error_and_memory_from_the_settings_re_fitting_the_view_at_once() {
    let mut host = Host::new();
    host.mesh_bytes = 64 * 1024;
    let small = 80 * 1_048_576;
    let mut lod = system(4.0, 80, 64, 64);
    let mut now = 0.0;
    let cam = camera([0.0, 40.0, 0.0], 0.0, -10.0);
    run_for(&mut lod, &mut host, &mut now, &cam, 60_000.0);
    assert!(lod.debug_stats().error_scale > 1.0);
    let sections = lod.last_selection().drawn.len();

    // More memory: the view is no longer coarsened, and holds more than the old budget.
    lod.set_quality(4.0, 1024 * 1_048_576);
    run_for(&mut lod, &mut host, &mut now, &cam, 60_000.0);
    assert_eq!(lod.debug_stats().error_scale, 1.0);
    assert!(lod.debug_stats().cache_bytes > small);
    assert!(lod.last_selection().drawn.len() > sections);

    // A finer pixel error refines further; a coarser one draws fewer sections.
    let at4 = lod.last_selection().drawn.len();
    lod.set_quality(8.0, 1024 * 1_048_576);
    run_for(&mut lod, &mut host, &mut now, &cam, 20_000.0);
    assert!(lod.last_selection().drawn.len() < at4);
}

#[test]
fn refines_by_screen_space_error_coarser_with_distance_and_altitude() {
    let mut host = Host::new();
    let mut lod = system(2.0, 256, 64, 64);
    let mut finest = |cam: LodCamera| -> i32 {
        for i in 0..400 {
            lod.update(&cam, f64::from(i) * 16.0, &mut host);
            if host.pending.is_empty() && lod.active {
                break;
            }
            finish(&mut lod, &mut host, &mut zero, 1.0);
        }
        lod.last_selection()
            .drawn
            .iter()
            .map(|c| c.level)
            .min()
            .unwrap_or(i32::MAX)
    };
    let low = finest(camera([0.0, 10.0, 0.0], 0.0, -30.0));
    let high = finest(camera([0.0, 1e6, 0.0], 0.0, -90.0));
    assert_eq!(low, 1);
    assert!(high >= 10, "{high}");
}

#[test]
fn keeps_each_columns_bounds_apart() {
    // The TS keyed a column's bounds by lodId(level, i, 0, k), which is −1 (row 0 is below the
    // world's first row) at most levels since the octree counts y from its root's corner: all
    // columns of those levels shared the first bounds fetched. Each column's key is its own here.
    for level in [1, 5, 8, 10, 11, MAX_LEVEL] {
        let c = section_at(level, [0.0, 0.0, 0.0]);
        let key = bounds_key(level, c.i, c.k);
        assert!(key >= 0, "level {level}");
        if level < MAX_LEVEL {
            assert_ne!(key, bounds_key(level, c.i + 1, c.k), "level {level}");
            assert_ne!(key, bounds_key(level, c.i, c.k + 1), "level {level}");
        }
    }
}

// --- LOD of the other face (§6.6) ----------------------------------------------------------------

fn settle_bifacial(position: Vec3, record_cells: bool) -> (LodSystem, Host) {
    let mut host = Host::new();
    host.bifacial = true;
    host.record_cells = record_cells;
    let mut lod = system(4.0, 256, 16, 8);
    let cam = camera(position, 0.0, -10.0);
    for frame in 1..=1500 {
        lod.update(&cam, f64::from(frame) * 50.0, &mut host);
        finish(&mut lod, &mut host, &mut zero, 1.0);
    }
    (lod, host)
}

fn other_face(c: LodCoord, viewer_on_a: bool) -> bool {
    c.level <= MAX_ALIGNED_LEVEL && is_face_b_section(c) == viewer_on_a
}

fn distance_to(p: Vec3, c: LodCoord) -> f64 {
    let (lo, hi) = section_box(c);
    box_distance(p, lo, hi)
}

fn far_face_not_generated_or_drawn(viewer_on_a: bool) {
    // Regression (phone playtest, 2026-10-07): the traversal ignored which face the camera was on,
    // so the other face's sections (kilometres away through the core) were generated and drawn.
    let y = if viewer_on_a {
        100.0
    } else {
        dwell_world::FaceFrame::B.y(100.0)
    };
    let at = [0.5, y, 0.5];
    let (lod, host) = settle_bifacial(at, false);
    let far =
        |c: &&LodCoord| other_face(**c, viewer_on_a) && distance_to(at, **c) > OTHER_FACE_NEAR_M;
    assert!(!host.generated.is_empty());
    assert_eq!(host.generated.iter().filter(far).count(), 0);
    assert_eq!(lod.last_selection().drawn.iter().filter(far).count(), 0);
}

#[test]
fn does_not_generate_or_draw_the_far_faces_sections_camera_on_face_a() {
    far_face_not_generated_or_drawn(true);
}

#[test]
fn does_not_generate_or_draw_the_far_faces_sections_camera_on_face_b() {
    far_face_not_generated_or_drawn(false);
}

#[test]
fn culls_nothing_near_the_rim_where_the_other_face_shows_past_the_edge() {
    let at = [f64::from(dwell_world::WORLD_RADIUS) - 1000.0, 100.0, 0.5];
    let (_, host) = settle_bifacial(at, false);
    assert!(
        host.generated
            .iter()
            .any(|&c| other_face(c, true) && distance_to(at, c) > OTHER_FACE_NEAR_M)
    );
}

#[test]
fn the_rim_is_the_world_s_own() {
    // BIG_MAP.md M2: a 2× world's rim is at 100 km, so 1 km in from today's rim is far from it.
    use dwell_protocol::world_size::WorldSize;
    let two = dwell_world::WorldBounds::of(WorldSize::named("2x").unwrap());
    let r1 = f64::from(dwell_world::WORLD_RADIUS);
    for (world, x, near) in [
        (dwell_world::WorldBounds::DEFAULT, r1 - 1000.0, true),
        (two, r1 - 1000.0, false),
        (two, 2.0 * r1 - 1000.0, true),
    ] {
        let mut host = Host::new();
        host.bifacial = true;
        let mut lod = system(4.0, 256, 16, 8);
        lod.set_world(world);
        lod.update(&camera([x, 100.0, 0.5], 0.0, -10.0), 50.0, &mut host);
        assert_eq!(lod.near_rim, near, "{x} m out in a {:?} world", world.size);
    }
}

#[test]
fn meshes_level_7_and_up_sections_for_the_viewers_face_the_other_faces_rows_are_stone() {
    // Regression: such sections hold rows of both faces and were meshed with face A's surfaces
    // only. Seen from face B they are meshed without surfaces (face A's would be wrong there).
    let at = [0.5, dwell_world::FaceFrame::B.y(100.0), 0.5];
    let (_, host) = settle_bifacial(at, true);
    let both: Vec<&MeshRecord> = host
        .meshes
        .iter()
        .filter(|m| m.surface_head.is_none())
        .collect();
    assert!(!both.is_empty());
    for m in both {
        // Face A's ground (material 3) is gone, face B's stone is still there.
        assert!(!m.has_face_a);
        assert!(m.has_stone);
    }
}

// --- the thin crust (Phase 16) -----------------------------------------------------------------

/// Signed area (cells²) of a mesh's faces whose normals point up (+) and down (−).
fn up_down_area(m: &dwell_mesh::FlatMesh) -> (f64, f64) {
    let (mut up, mut down) = (0.0, 0.0);
    let p = |i: u32| {
        let i = i as usize * 3;
        [
            f64::from(m.positions[i]),
            f64::from(m.positions[i + 1]),
            f64::from(m.positions[i + 2]),
        ]
    };
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        // The y component of the normal, its length twice the triangle's horizontal area.
        let ny = e1[2] * e2[0] - e1[0] * e2[2];
        if ny > 1e-9 {
            up += ny / 2.0;
        } else if ny < -1e-9 {
            down -= ny / 2.0;
        }
    }
    (up, down)
}

/// Columns of a section with any ground: what the viewer's face should cover, once.
fn ground_columns(c: LodCoord) -> f64 {
    let cells = bifacial_section(c).cells;
    let mut n = 0;
    for z in 0..SECTION_CELLS {
        for x in 0..SECTION_CELLS {
            n += i32::from((0..SECTION_CELLS).any(|y| cells[cell_index(x, y, z)] != 0));
        }
    }
    f64::from(n)
}

/// Meshes a section of the crust as the system does for a viewer on `view_face`.
fn crust_mesh(c: LodCoord, view_face: i32) -> dwell_mesh::SectionMeshes {
    let mut cells = bifacial_section(c).cells;
    cells_for_viewer(c, &mut cells, view_face, false);
    dwell_mesh::mesh_section(
        &cells,
        &dwell_mesh::MeshSectionOptions {
            mirror: is_face_b_section(c),
            ..Default::default()
        },
    )
    .expect("section volume")
}

#[test]
fn a_thin_crust_meshes_the_viewers_face_whole_and_none_of_the_other_at_every_level() {
    // ADR 0025's risk: with a crust of 20 layers, a cell from level 4 up is thicker than a face's
    // crust. Every level's sections by the midplane, seen from each face: the viewer's face covers
    // every column with ground exactly once (no holes), and no face of the other side faces the
    // viewer (none of it shows through). Levels up to 11 lie wholly on one face; the root holds
    // both and is meshed for the viewer's face.
    // The sections holding each face's surface (the crust's top, `CRUST` rows over the midplane):
    // by the midplane until 0.76, whose 512 m crust buries those at the low levels whole.
    let top = dwell_world::m_of_row(CRUST as i32);
    for level in 1..=MAX_LEVEL {
        let above = section_at(level, [0.5, top - 0.5, 0.5]);
        let below = section_at(level, [0.5, -(top - 0.5), 0.5]);
        for view_face in [1, -1] {
            for c in [above, below] {
                let (up, down) = up_down_area(&crust_mesh(c, view_face).opaque);
                let ctx = format!("level {level} {c:?} viewer {view_face}: up {up} down {down}");
                let columns = ground_columns(c);
                assert!(columns > 0.0, "{ctx}");
                if level == MAX_LEVEL {
                    // Both faces in one section: only the viewer's, whole.
                    let (mine, other) = if view_face == 1 {
                        (up, down)
                    } else {
                        (down, up)
                    };
                    assert_eq!((mine, other), (columns, 0.0), "{ctx}");
                } else if is_face_b_section(c) {
                    // Face B's own section: its ground faces −y (down, away from face A).
                    assert_eq!((up, down), (0.0, columns), "{ctx}");
                } else {
                    assert_eq!((up, down), (columns, 0.0), "{ctx}");
                }
            }
        }
    }
}

// --- LOD requests (§6.6) -------------------------------------------------------------------------

struct Requests {
    lod: LodSystem,
    host: Host,
    now: f64,
}

impl Requests {
    fn new() -> Self {
        Self {
            lod: system(4.0, 256, 64, 64),
            host: Host::new(),
            now: 0.0,
        }
    }
    fn run(&mut self, frames: usize) {
        let cam = camera([100.0, 30.0, 100.0], 0.0, -20.0);
        for _ in 0..frames {
            self.now += 16.0;
            self.lod.update(&cam, self.now, &mut self.host);
            finish(&mut self.lod, &mut self.host, &mut zero, 1.0);
        }
    }
}

#[test]
fn asks_nothing_while_the_index_has_no_modification_in_view() {
    let mut r = Requests::new();
    let index = Message::LodIndex(dwell_protocol::LodIndex {
        last: true,
        entries: vec![],
    });
    r.lod.on_message(&index, 10, 0.0);
    r.run(200);
    assert!(r.lod.active);
    assert!(r.host.requests.is_empty());
}

/// A server with one modified path (the sections above a build at `site`, levels 1–19, all at
/// `revision`): Explicit on it (Unchanged for the held revision), Generated elsewhere.
struct Server {
    site: Vec3,
    path: HashSet<LodId>,
    revision: u32,
    asked: Vec<LodSectionRequest>,
    /// Explicit sections carry `explicit_mark` in their first cell.
    mark: bool,
}

impl Server {
    fn new(site: Vec3) -> Self {
        Self {
            site,
            path: (1..=MAX_LEVEL)
                .map(|level| id_of(section_at(level, site)))
                .collect(),
            revision: 5,
            asked: Vec::new(),
            mark: false,
        }
    }
    fn on_path(&self, r: &LodSectionRequest) -> bool {
        self.path.contains(&request_id(r))
    }
    fn answer(&mut self, r: &mut Requests) {
        let requests: Vec<LodSectionRequest> = r.host.requests.drain(..).flatten().collect();
        for q in requests {
            self.asked.push(q);
            let on_path = self.on_path(&q);
            let form = if !on_path {
                LodForm::Generated
            } else if q.known_revision == self.revision {
                LodForm::Unchanged
            } else {
                LodForm::Explicit
            };
            let c = request_coord(&q);
            let m = Message::LodData(LodData {
                form,
                level: q.level,
                section: q.section,
                revision: if on_path { self.revision } else { 0 },
                cells: if form == LodForm::Explicit {
                    let mut cells = flat_section(c).cells;
                    if self.mark {
                        cells[0] = explicit_mark();
                    }
                    cells
                } else {
                    Vec::new()
                },
            });
            r.lod.on_message(&m, 100, r.now);
        }
    }
    fn index(&mut self, r: &mut Requests, revision: u32) {
        self.revision = revision;
        let e = section_at(8, self.site);
        let m = Message::LodIndexUpdate(vec![LodIndexEntry {
            i: e.i,
            j: e.j,
            k: e.k,
            revision,
        }]);
        r.lod.on_message(&m, 15, 0.0);
    }
    fn exchange(&mut self, r: &mut Requests, rounds: usize) {
        for _ in 0..rounds {
            r.run(1);
            self.answer(r);
        }
    }
}

fn request_coord(r: &LodSectionRequest) -> LodCoord {
    LodCoord::new(i32::from(r.level), r.section[0], r.section[1], r.section[2])
}

fn request_id(r: &LodSectionRequest) -> LodId {
    id_of(request_coord(r))
}

#[test]
fn asks_for_sections_under_an_index_entry_top_down_and_trusts_generated_for_subtrees() {
    let mut r = Requests::new();
    let site = [100.0, 0.0, 100.0];
    let mut s = Server::new(site);
    s.index(&mut r, 5);
    s.exchange(&mut r, 60);
    assert!(r.lod.active);
    // Every section on the modified path was asked about (down to the finest level in view)...
    let asked: HashSet<LodId> = s.asked.iter().map(request_id).collect();
    for level in 8..=MAX_LEVEL {
        assert!(asked.contains(&id_of(section_at(level, site))), "{level}");
    }
    // ...and nothing else but their children: a Generated answer covered the rest of a subtree.
    for q in &s.asked {
        let on_path = s.on_path(q);
        let parent = ancestor(request_coord(q), i32::from(q.level) + 1);
        assert!(on_path || i32::from(q.level) == MAX_LEVEL || s.path.contains(&id_of(parent)));
        if q.level > 8 {
            assert!(on_path); // above the index level: from the index alone
        }
    }
    // Held sections are asked once each.
    assert_eq!(asked.len(), s.asked.len());
}

#[test]
fn asks_again_with_the_revision_it_holds_when_an_index_entry_changes_unchanged_stays() {
    let mut r = Requests::new();
    let site = [100.0, 0.0, 100.0];
    let mut s = Server::new(site);
    s.index(&mut r, 5);
    s.exchange(&mut r, 60);
    s.asked.clear();
    s.index(&mut r, 9);
    s.exchange(&mut r, 60);
    // The entry and its ancestors, with the revision held; then the path below, top down.
    let above: Vec<&LodSectionRequest> = s.asked.iter().filter(|q| q.level >= 8).collect();
    assert_eq!(above.len(), (MAX_LEVEL + 1 - 8) as usize);
    for q in above {
        assert_eq!(q.known_revision, 5);
    }
    for q in &s.asked {
        let parent = ancestor(request_coord(q), i32::from(q.level) + 1);
        assert!(s.on_path(q) || s.path.contains(&id_of(parent)));
    }
    // A third index update at the same revision changes nothing.
    s.asked.clear();
    s.index(&mut r, 9);
    r.run(10);
    s.answer(&mut r);
    assert!(s.asked.is_empty());
    assert!(dwell_world::lod::in_world(section_at(8, site)));
}

#[test]
fn a_fine_update_asks_again_at_once_for_the_section_it_names() {
    // Owner, 2026-12-02 (the far water's lag; "3 sounds good"): a client heard only of the index
    // level's sections and walked down a level a round trip at a time (`lod.refetch.l1` p95 ~2 s
    // in a flood). A `LodFineUpdate` (the `lod.fine` capability) names the sections under the
    // index level the server rewrote: a held one asks again in the next round, with the revision
    // it holds. Red before: the first round asked nothing (no index entry changed).
    let mut r = Requests::new();
    let site = [100.0, 0.0, 100.0];
    let mut s = Server::new(site);
    s.index(&mut r, 5);
    s.exchange(&mut r, 60);
    let finest = s
        .asked
        .iter()
        .filter(|q| s.on_path(q))
        .map(|q| q.level)
        .min()
        .expect("the path was asked");
    assert!(finest < 8, "the view holds the path below the index level");
    let c = section_at(i32::from(finest), site);
    s.asked.clear();
    s.revision = 9;
    let m = Message::LodFineUpdate(vec![LodFineEntry {
        level: finest,
        section: [c.i, c.j, c.k],
        revision: 9,
    }]);
    r.lod.on_message(&m, 20, r.now);
    r.run(1);
    s.answer(&mut r);
    let asked: Vec<LodId> = s.asked.iter().map(request_id).collect();
    assert_eq!(asked, vec![id_of(c)], "that section alone, at once");
    assert_eq!(s.asked[0].known_revision, 5, "with the revision it holds");
    // The same revision again asks nothing.
    s.asked.clear();
    r.lod.on_message(&m, 20, r.now);
    r.run(3);
    s.answer(&mut r);
    assert!(s.asked.is_empty(), "{:?}", s.asked);
}

// --- LOD chunk requests (§6.6) -------------------------------------------------------------------

fn chunk_of(p: Vec3) -> ChunkCoord {
    dwell_world::chunk_of_pos(p)
}

/// A LOD system whose view streams chunks within 3 of `body`; requests arrive a frame later.
struct ChunkSetup {
    lod: LodSystem,
    host: Host,
    now: f64,
}

impl ChunkSetup {
    fn new(body: Vec3, pixel_error: f64) -> Self {
        let at = chunk_of(body);
        let mut options = LodOptions::new(pixel_error, 64 * 1_048_576, 16, 8);
        options.request_chunks = true;
        Self {
            lod: LodSystem::new(options),
            host: Host::with_chunks(move |c| chebyshev(c, at) <= 3),
            now: 0.0,
        }
    }
    fn run(&mut self, cam: &LodCamera, frames: usize) {
        let mut random = rng(3);
        for _ in 0..frames {
            let arrived: Vec<ChunkCoord> = self.host.arriving.drain(..).collect();
            self.host.held.extend(arrived);
            self.now += 16.0;
            self.lod.update(cam, self.now, &mut self.host);
            finish(&mut self.lod, &mut self.host, &mut random, 1.0);
        }
    }
    fn requested(&self) -> Vec<ChunkCoord> {
        self.host
            .chunk_requests
            .iter()
            .flatten()
            .map(|&c| ChunkCoord::from_array(c))
            .collect()
    }
}

#[test]
fn flying_out_through_the_build_sphere_asks_for_nothing_outside_it() {
    // Phase 16's exit criterion (ADR 0025 D3): the controller flies out of the sphere — flight is not
    // bounded by it — while the LOD follows the eye, generating sections and asking the server for
    // chunks: none of either is wholly outside the build volume. Runs natively and under WASM.
    use dwell_physics::config::PlayerControllerConfig;
    use dwell_physics::controller::{Input, Players};
    use dwell_physics::{DVec3, Physics};
    use dwell_protocol::players::FLY_SPEED_MAX_LEVEL;
    use dwell_world::{BUILD_VOLUME, Overlap, VoxelWorld, empty_generator};

    let mut world = VoxelWorld::new(empty_generator(), Some(std::sync::Arc::new(|_| true)));
    let mut physics = Physics::default();
    let mut players = Players::new(&mut physics, true);
    let config = PlayerControllerConfig::default();
    // Over the rim, under the sphere's surface (~10 km above here): up and out, past it (and the
    // rim beside), at the top level running.
    let start = DVec3::new(49_000.0, 9_000.0, 0.5);
    let h = players.spawn(&mut physics, config, start, 90.0);
    let mut setup = ChunkSetup::new([start.x, start.y + 1.6, start.z], 4.0);
    setup.host.bifacial = true;
    let (mut outside_ticks, mut highest) = (0, 0.0f64);
    for tick in 0..240 {
        players.set_input(
            h,
            Input {
                fly: true,
                fly_speed: FLY_SPEED_MAX_LEVEL as u8,
                run: true,
                jump: true,
                move_y: 1.0,
                look_yaw: 90.0,
                ..Input::default()
            },
        );
        players.tick(&mut world, &mut physics);
        physics.step(1.0 / 60.0);
        let p = players.position(&physics, h);
        highest = highest.max(p.y);
        let cell = [p.x.floor() as i64, p.y.floor() as i64, p.z.floor() as i64];
        if !BUILD_VOLUME.contains_voxel(cell[0], cell[1], cell[2]) {
            outside_ticks += 1;
        }
        if tick % 4 == 0 {
            let cam = camera([p.x, p.y + 1.6, p.z], 90.0, -30.0);
            setup.run(&cam, 1);
        }
    }
    assert!(
        outside_ticks > 60,
        "{outside_ticks} ticks outside, highest {highest}"
    );
    assert!(highest > 10_000.0, "{highest}");
    let generated = &setup.host.generated;
    assert!(!generated.is_empty());
    for c in generated {
        let o = section_origin(*c);
        let s = section_size(c.level);
        assert_ne!(
            BUILD_VOLUME.box_overlap([o.x, o.y, o.z], [o.x + s, o.y + s, o.z + s]),
            Overlap::Outside,
            "{c:?}"
        );
    }
    for c in setup.requested() {
        assert!(BUILD_VOLUME.chunk_may_hold(c), "{c:?}");
    }
}

#[test]
fn asks_for_the_chunks_beyond_the_view_nearest_first_within_the_render_radius_once_each() {
    let body = [0.5, 1.6, 0.5];
    let mut t = ChunkSetup::new(body, 4.0);
    t.run(&camera(body, 0.0, -10.0), 400);
    let all = t.requested();
    let at = chunk_of(body);
    let beyond: Vec<ChunkCoord> = all
        .iter()
        .copied()
        .filter(|&c| chebyshev(c, at) > 3)
        .collect();
    assert!(beyond.len() > 20, "{}", beyond.len());
    // Within the render radius (less a margin), and never asked twice.
    let r = CHUNK_REQUEST_RADIUS;
    let d2 = |c: ChunkCoord| {
        let (x, y, z) = (c.x - at.x, c.y - at.y, c.z - at.z);
        x * x + y * y + z * z
    };
    for &c in &all {
        assert!(d2(c) <= r * r + r);
    }
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
    // Each batch nearest first.
    for batch in &t.host.chunk_requests {
        let d: Vec<f64> = batch
            .iter()
            .map(|&c| f64::from(d2(ChunkCoord::from_array(c))).sqrt())
            .collect();
        for i in 1..d.len() {
            assert!(d[i] >= d[i - 1] - 1.8);
        }
    }
    // Once they arrive they are drawn, without the view's grace period.
    assert!(beyond.iter().any(|&c| t.lod.chunk_visible(c)));
    assert!(!t.lod.chunk_visible(cc(30, -1, 0))); // beyond the radius: never full detail
}

#[test]
fn never_asks_for_buried_chunks_underground_only_the_streamed_view_is_drawn() {
    // Regression (playtest: RTT and frame time climbing while standing still): drawing caves in
    // buried sections also asked the server for every solid-rock chunk within the full-detail
    // distance. In the flat world everything below its surface is buried; at the surface, only
    // chunks near it are asked. The surface is 1 km up, so the rock below it is face A's (Phase 16:
    // the midplane is at 0).
    let ground = 1024.0;
    let surface = [0.5, ground + 1.6, 0.5];
    let mut top = ChunkSetup::new(surface, 4.0);
    top.host.flat_top = dwell_world::row_of_m(ground).into(); // rows
    top.run(&camera(surface, 0.0, -10.0), 300);
    assert!(top.requested().len() > 20);
    for c in top.requested() {
        assert!(
            c.y >= dwell_world::chunk_of_pos([0.0, ground, 0.0]).y - 2,
            "{c:?}"
        );
    }

    let deep = [16.5, ground - 12.0 * 32.0 + 16.0, 16.5];
    let mut below = ChunkSetup::new(deep, 4.0);
    below.host.flat_top = dwell_world::row_of_m(ground).into();
    below.run(&camera(deep, 30.0, 0.0), 300);
    assert!(below.requested().is_empty());
    // The streamed chunks around the camera are still drawn (caves stay visible).
    assert!(below.lod.chunk_visible(chunk_of(deep)));
}

#[test]
fn draws_full_detail_out_to_the_chosen_distance_whatever_the_pixel_error_and_not_beyond() {
    let body = [0.5, 1.6, 0.5];
    // A pixel error so coarse it alone would never ask for chunks.
    let mut t = ChunkSetup::new(body, 10_000.0);
    t.lod.set_detail_distance(Some(200.0));
    t.run(&camera(body, 0.0, -10.0), 400);
    let all = t.requested();
    let far = |c: ChunkCoord| f64::from(c.x * 32 + 16).hypot(f64::from(c.z * 32 + 16));
    assert!(all.iter().any(|&c| far(c) > 150.0));
    // Level-1 sections within 200 m (their nearest point): nothing requested past ~200 m + 64 m.
    for &c in &all {
        assert!(far(c) < 200.0 + 64.0 + 32.0);
    }
    assert!(t.lod.chunk_visible(cc(5, -1, 0))); // ~176 m: full detail
    assert!(!t.lod.chunk_visible(cc(9, -1, 0))); // ~300 m: level 1
}

// --- the overlay ---------------------------------------------------------------------------------

#[test]
fn formats_the_overlay_lines() {
    let mut s = LodStats {
        drawn: vec![0; 20],
        chunk_sections: 3,
        nodes: 40,
        generating: 1,
        meshing: 2,
        asking: 0,
        cache_bytes: 3 * 1_048_576,
        in_use_bytes: 1_048_576,
        error_scale: 1.15,
        bytes_per_second: 2048,
        fades: Default::default(),
        waiting: [0, 0, 0],
        ..LodStats::default()
    };
    assert_eq!(
        format_lod_stats(&s),
        "LOD — · chunks×3 · nodes 40\nLOD jobs gen 1 mesh 2 ask 0 · cache 3.0 MB (view 1.0) · error ×1.15 · 2.0 KB/s"
    );
    s.drawn[1] = 4;
    s.drawn[9] = 2;
    assert!(format_lod_stats(&s).starts_with("LOD L1:4 L9:2 · "));
}

#[test]
fn ignores_results_whose_token_is_no_longer_current() {
    let mut host = Host::new();
    let mut lod = system(4.0, 64, 64, 64);
    let cam = camera([0.0, 40.0, 0.0], 0.0, -10.0);
    lod.update(&cam, 0.0, &mut host);
    finish(&mut lod, &mut host, &mut zero, 1.0); // the root's bounds
    lod.update(&cam, 16.0, &mut host);
    // The root's generation job: answering it with an unknown token changes nothing.
    assert!(matches!(host.pending.as_slice(), [Job::Generate(_, _)]));
    lod.on_generated(9999, Some(flat_section(ROOT)));
    lod.on_meshed(9999, SectionMeshes::default(), &mut host);
    assert_eq!(lod.generating, 1);
    finish(&mut lod, &mut host, &mut zero, 1.0);
    assert_eq!(lod.generating, 0);
    // A second answer with the same token is stale too.
    lod.on_generated(1, Some(flat_section(ROOT)));
    assert_eq!(lod.generating, 0);
}

/// The spyglass's camera (docs/SPYGLASS.md): the frame's FOV narrowed `m` times, as the client
/// draws it (dwell-look `zoom_fov`), with the magnification and its detail.
fn zoomed(mut cam: LodCamera, m: f64, detail: f64) -> LodCamera {
    cam.fov_y_deg = 2.0
        * ((cam.fov_y_deg.to_radians() / 2.0).tan() / m)
            .atan()
            .to_degrees();
    cam.magnification = m;
    cam.detail_magnification = detail;
    cam
}

#[test]
fn the_spyglass_refines_far_terrain_inside_its_narrow_view_only() {
    // The LOD follows the pixel size the zoomed view really has: 8× magnified, a section 4 km
    // ahead refines three levels finer (cells 8× smaller), and one 4 km behind stays as it was.
    // A camera whose narrow FOV is not passed (fov unchanged) does not refine ahead.
    let settle = |cam: &LodCamera| -> LodSystem {
        let mut host = Host::new();
        let mut lod = system(8.0, 1024, 64, 64);
        for i in 0..2000 {
            lod.update(cam, f64::from(i) * 16.0, &mut host);
            if host.pending.is_empty() && lod.active {
                break;
            }
            finish(&mut lod, &mut host, &mut zero, 1.0);
        }
        lod
    };
    let level_at = |lod: &LodSystem, p: Vec3| -> i32 {
        leaves(lod.last_selection(), false)
            .into_iter()
            .find(|&c| contains(c, p))
            .map_or(i32::MAX, |c| c.level)
    };
    let drawn = |lod: &LodSystem| lod.last_selection().drawn.len();
    let ahead = [0.0, 0.5, 4000.0];
    let behind = [0.0, 0.5, -4000.0];
    let base = camera([0.0, 40.0, 0.0], 0.0, -1.0);
    let plain = settle(&base);
    let (a0, b0) = (level_at(&plain, ahead), level_at(&plain, behind));
    assert!(
        (4..i32::MAX).contains(&a0),
        "unzoomed, 4 km ahead: level {a0}"
    );
    assert_eq!(a0, b0, "unzoomed, detail is by distance alone");

    let zoom = settle(&zoomed(base, 8.0, 8.0));
    assert_eq!(level_at(&zoom, ahead), a0 - 3, "8× finer ahead");
    assert_eq!(level_at(&zoom, behind), b0, "unchanged behind");

    // The detail boost caps the refinement: 8× magnified, refined as 4× (two levels), and with it
    // the sections the narrow cone adds (on flat ground about (h-FOV / m) / 360° × detail² of the
    // unzoomed view's: half as many again here).
    let capped = settle(&zoomed(base, 8.0, 4.0));
    assert_eq!(level_at(&capped, ahead), a0 - 2);
    assert_eq!(level_at(&capped, behind), b0);
    assert!(drawn(&capped) < drawn(&zoom));
    assert!(
        drawn(&capped) * 10 < drawn(&plain) * 18,
        "{} sections zoomed vs {}",
        drawn(&capped),
        drawn(&plain)
    );

    // Not threaded through: the narrow FOV never reaches the LOD camera.
    let unthreaded = settle(&LodCamera {
        magnification: 8.0,
        detail_magnification: 8.0,
        ..base
    });
    assert_eq!(level_at(&unthreaded, ahead), a0);
}

dwell_world::both_faces!(
    /// Face parity (BIFACIAL_WORLD.md §11): standing on either face of the bifacial world, the
    /// LOD asks for the chunks around the camera beyond the streamed view — the face-local mirror
    /// of each other, chunk for chunk.
    fn asks_for_the_chunks_around_the_camera_on_either_face(f: dwell_world::FaceFrame) {
        // On the crust (its top is row `CRUST`, in metres `m_of_row`; until 0.76 this read the rows as
        // metres, harmless over a 20-row core, 513 m in the air over 1024 rows).
        let feet = [0.5, f.y(dwell_world::m_of_row(CRUST as i32) + 1.6), 0.5];
        let mut t = ChunkSetup::new(feet, 4.0);
        t.host.bifacial = true;
        // Looking 10° below the face's horizon: in the world, toward the face's ground.
        t.run(&camera(feet, 0.0, -10.0 * f.sign_f64()), 400);
        let at = f.chunk(chunk_of(feet));
        let local: HashSet<ChunkCoord> = t.requested().into_iter().map(|c| f.chunk(c)).collect();
        assert!(
            local.iter().filter(|&&c| chebyshev(c, at) > 3).count() > 20,
            "{:?}: {} asked",
            f.face,
            local.len()
        );
        let a_feet = [0.5, dwell_world::m_of_row(CRUST as i32) + 1.6, 0.5];
        let mut on_a = ChunkSetup::new(a_feet, 4.0);
        on_a.host.bifacial = true;
        on_a.run(&camera(a_feet, 0.0, -10.0), 400);
        let a: HashSet<ChunkCoord> = on_a.requested().into_iter().collect();
        assert_eq!(local, a, "{:?}: not face A's mirror", f.face);
    }
);

/// The LOD on the mirror world (face B is face A's mirror image) seen by a camera standing on
/// `f`'s face, settled: every face-aligned section's mesh, by its face-local origin, with the mesh
/// turned face-local (y mirrored in metres, a cell `CELL_H` tall; triangles re-wound on B).
fn mirror_world_lod(f: dwell_world::FaceFrame) -> HashMap<[i64; 4], SectionMeshes> {
    let t = std::sync::Arc::new(dwell_worldgen::BifacialTerrain::mirrored(7));
    let s = t.spawn_point();
    let mut host = Host {
        terrain: Some(t),
        ..Host::new()
    };
    let mut lod = LodSystem::new(LodOptions::new(8.0, 256 * 1_048_576, 16, 8));
    let eye = f.point([s[0], s[1] + 1.6, s[2]]);
    let cam = camera(eye, 30.0, -15.0 * f.sign_f64());
    let mut random = rng(5);
    for frame in 0..200 {
        lod.update(&cam, f64::from(frame) * 16.0, &mut host);
        finish(&mut lod, &mut host, &mut random, 1.0);
    }
    let flip = |mut m: dwell_mesh::FlatMesh| {
        if f.is_b() {
            for p in m.positions.iter_mut().skip(1).step_by(3) {
                *p = SECTION_CELLS as f32 * dwell_world::CELL_H as f32 - *p;
            }
            for n in m.normals.iter_mut().skip(1).step_by(3) {
                *n = -*n;
            }
            for t in m.indices.chunks_exact_mut(3) {
                t.swap(1, 2);
            }
        }
        m
    };
    let mut out = HashMap::default();
    for (_, (o, cell, m)) in std::mem::take(&mut host.sections) {
        let level = cell.log2().round() as i32;
        if level > MAX_ALIGNED_LEVEL {
            continue; // straddling sections are meshed for the viewer's face (§10)
        }
        let size = f64::from(SECTION_CELLS) * cell;
        // Sections are `CELL_H` tall a cell (HALF_HEIGHT_GRID.md §2).
        let y = if f.is_b() {
            f.y(o[1]) - size * dwell_world::CELL_H
        } else {
            o[1]
        };
        let [s0, s1, s2, s3, s4, s5] = m.skirts;
        // ±Y skirts swap with the mirror.
        let skirts = if f.is_b() {
            [s0, s1, s3, s2, s4, s5]
        } else {
            [s0, s1, s2, s3, s4, s5]
        };
        out.insert(
            [i64::from(level), o[0] as i64, y as i64, o[2] as i64],
            SectionMeshes {
                opaque: flip(m.opaque),
                water: flip(m.water),
                skirts: skirts.map(flip),
            },
        );
    }
    out
}

dwell_world::both_faces!(
    /// Face parity (BIFACIAL_WORLD.md §11): over the mirror world, a camera on face B selects,
    /// generates and meshes the mirror image of what the same camera on face A does — the same
    /// sections, cell for cell and triangle for triangle (face-B sections' rows, their face-local
    /// surfaces, the mirrored meshing and the swapped skirts).
    fn the_lod_draws_the_same_face_local_on_either_face(f: dwell_world::FaceFrame) {
        let a = mirror_world_lod(dwell_world::FaceFrame::A);
        let b = mirror_world_lod(f);
        assert!(a.len() > 50, "{} sections", a.len());
        let mut missing = 0;
        for (k, ma) in &a {
            let Some(mb) = b.get(k) else {
                missing += 1;
                continue;
            };
            for (name, x, y) in [
                ("opaque", &mb.opaque, &ma.opaque),
                ("water", &mb.water, &ma.water),
            ] {
                assert_eq!(
                    x.indices.len(),
                    y.indices.len(),
                    "{k:?} {name}: {:?}",
                    f.face
                );
                let close = |p: &[f32], q: &[f32]| {
                    p.len() == q.len() && p.iter().zip(q).all(|(a, b)| (a - b).abs() < 1e-3)
                };
                assert!(
                    close(&x.positions, &y.positions),
                    "{k:?} {name} positions: {:?}",
                    f.face
                );
                assert!(
                    close(&x.normals, &y.normals),
                    "{k:?} {name} normals: {:?}",
                    f.face
                );
                assert!(
                    close(&x.colors, &y.colors),
                    "{k:?} {name} colours: {:?}",
                    f.face
                );
                assert_eq!(x.indices, y.indices, "{k:?} {name} winding: {:?}", f.face);
            }
            for i in 0..6 {
                assert_eq!(
                    mb.skirts[i].indices.len(),
                    ma.skirts[i].indices.len(),
                    "{k:?} skirt {i}: {:?}",
                    f.face
                );
            }
        }
        assert_eq!(missing, 0, "{missing} of {} sections not mirrored", a.len());
    }
);

// --- smooth swaps (fade.rs) and hysteresis -------------------------------------------------------

/// How many swaps of the drawn sections (a section leaving or joining the selection) happen while
/// the camera rises and sinks between `low` and `high` m above the flat world, `cycles` times
/// after settling at both ends, with hysteresis `ratio`.
fn swaps_while_bobbing(ratio: f64, low: f64, high: f64, cycles: u32) -> usize {
    let mut host = Host::new();
    let mut options = LodOptions::new(4.0, 1024 * 1_048_576, 64, 64);
    options.coarsen_ratio = ratio;
    let mut lod = LodSystem::new(options);
    let mut now = 0.0;
    let at = |h: f64| camera([30.0, h, 30.0], 20.0, -35.0);
    // Settle at each end (everything the bob needs is loaded and meshed), then bob from the top.
    for h in [high, low, high] {
        run_for(&mut lod, &mut host, &mut now, &at(h), 4_000.0);
    }
    // The camera's face only: the other face's sections show within OTHER_FACE_NEAR_M of it, a
    // cull boundary the bob also crosses (not a swap between levels).
    let face_a = |s: &Selection| -> HashSet<LodCoord> {
        s.drawn
            .iter()
            .copied()
            .filter(|&c| !is_face_b_section(c))
            .collect()
    };
    let mut last = face_a(lod.last_selection());
    let mut swaps = 0;
    for _ in 0..cycles {
        for step in (0..40).rev().chain(0..40) {
            let h = low + (high - low) * f64::from(step) / 39.0;
            lod.update(&at(h), now, &mut host);
            finish(&mut lod, &mut host, &mut zero, 1.0);
            now += 16.0;
            let drawn = face_a(lod.last_selection());
            swaps += drawn.symmetric_difference(&last).count();
            last = drawn;
        }
    }
    swaps
}

#[test]
fn hysteresis_stops_sections_swapping_back_and_forth_on_a_boundary() {
    // Bobbing 10% in height: without hysteresis the sections whose boundary lies inside the bob
    // swap on every pass; with a 1.3× margin the first pass settles them.
    let without = swaps_while_bobbing(1.0, 200.0, 220.0, 4);
    let with = swaps_while_bobbing(1.3, 200.0, 220.0, 4);
    assert!(without > 20, "the bob should cross boundaries: {without}");
    assert_eq!(with, 0, "{with} swaps with hysteresis ({without} without)");
}

#[test]
fn hysteresis_still_coarsens_once_the_camera_is_well_past_the_boundary() {
    // The margin delays coarsening; it does not stop it: from 200 m up to 2 km the view coarsens.
    let mut host = Host::new();
    let mut options = LodOptions::new(4.0, 1024 * 1_048_576, 64, 64);
    options.coarsen_ratio = 1.3;
    let mut lod = LodSystem::new(options);
    let mut now = 0.0;
    let low = camera([0.0, 200.0, 0.0], 0.0, -90.0);
    run_for(&mut lod, &mut host, &mut now, &low, 6_000.0);
    let finest_low = lod.last_selection().drawn.iter().map(|c| c.level).min();
    let high = camera([0.0, 2_000.0, 0.0], 0.0, -90.0);
    run_for(&mut lod, &mut host, &mut now, &high, 6_000.0);
    let finest_high = lod.last_selection().drawn.iter().map(|c| c.level).min();
    assert!(finest_high > finest_low, "{finest_low:?} → {finest_high:?}");
}

/// The fades of the drawn items covering `p` this frame: the sections shown, the stand-ins and
/// the chunk-refined level-1 sections.
fn drawing(lod: &LodSystem, host: &Host, p: Vec3) -> Vec<Fade> {
    let sections = host
        .shown
        .iter()
        .filter(|(id, _, _)| contains(lod.nodes[id].coord, p))
        .map(|s| s.2);
    let stand_ins = host
        .stand_ins
        .iter()
        .filter(|s| (0..3).all(|a| p[a] >= s.lo[a] && p[a] < s.hi[a]))
        .map(|s| s.fade);
    let chunks = lod
        .chunk_fades
        .iter()
        .filter(|(id, _)| contains(lod.nodes[id].coord, p))
        .map(|(_, f)| *f);
    sections.chain(stand_ins).chain(chunks).collect()
}

#[test]
fn every_swap_cross_fades_and_no_frame_leaves_a_region_undrawn_or_drawn_twice() {
    // The selection test's walk and turn, a climb (coarsening) and back down (refining), with a
    // 400 ms fade and 16 ms frames, watched at fixed points around the path. No pixel threshold is
    // ever kept by two drawn items; and where the selection draws a point, the share of its
    // thresholds kept never drops by more than one fade step (1/25 of them) from one frame to the
    // next: the incoming level or the outgoing one keeps each pixel, so a swap never opens a hole.
    // (Where the finer level is empty the coarse one fades out to nothing, step by step.)
    let mut random = rng(11);
    let mut host = Host::with_chunks(|c| chebyshev(c, cc(0, 0, 0)) <= 3);
    let mut options = LodOptions::new(4.0, 64 * 1_048_576, 16, 8);
    options.fade_ms = 400.0;
    options.coarsen_ratio = 1.3;
    let mut lod = LodSystem::new(options);
    let mut path = Vec::new();
    for i in 0..60 {
        let i = f64::from(i);
        path.push(camera([0.5 + i * 3.0, 1.6, 0.5], i * 6.0, -10.0));
    }
    for i in (0..60).chain((0..60).rev()) {
        let i = f64::from(i);
        let alt = 1.6 * (2e4f64 / 1.6).powf(i / 59.0);
        path.push(camera([180.0, alt, 0.5 + i * 3.0], 30.0, -20.0 - i * 0.7));
    }
    // Points on and just under the flat world's ground, out to 4 km, denser near the path.
    let probes: Vec<Vec3> = (0..1500)
        .map(|_| {
            let r = random().powi(2) * 4_000.0;
            let a = random() * std::f64::consts::TAU;
            [
                180.0 + r * a.cos(),
                -0.5 - random() * 2.0,
                90.0 + r * a.sin(),
            ]
        })
        .collect();
    let thresholds: Vec<f32> = (0..16).map(|k| (k as f32 + 0.5) / 16.0).collect();
    let mut kept_before = vec![0usize; probes.len()];
    let (mut held, mut fading_frames, mut frames) = (0, 0, 0u32);
    for cam in &path {
        for _ in 0..3 {
            frames += 1;
            lod.update(cam, f64::from(frames) * 16.0, &mut host);
            finish(&mut lod, &mut host, &mut random, 0.5);
            if !lod.active {
                continue;
            }
            if lod.debug_stats().fades.swaps > 0 {
                fading_frames += 1;
            }
            let s = lod.last_selection();
            let mut filled: Vec<LodCoord> = s.drawn.clone();
            filled.extend(&s.chunks);
            filled.extend(s.stand_ins.iter().map(|x| x.hole));
            for (i, &p) in probes.iter().enumerate() {
                let fades = drawing(&lod, &host, p);
                let mut kept = 0;
                for &n in &thresholds {
                    let k = fades.iter().filter(|f| f.keeps(n)).count();
                    assert!(k <= 1, "frame {frames}: {k} items draw {p:?} at {n}");
                    kept += k;
                }
                if covering(&filled, p) > 0 {
                    assert!(
                        kept + 1 >= kept_before[i],
                        "frame {frames}: a hole at {p:?} ({} of 16 kept, then {kept})",
                        kept_before[i]
                    );
                    held += 1;
                }
                kept_before[i] = kept;
            }
        }
    }
    assert!(held > 100_000, "{held}");
    assert!(
        fading_frames > 50,
        "the path should swap often: {fading_frames}"
    );
    let stats = lod.debug_stats().fades;
    assert!(stats.begun > 20, "{stats:?}");
}

#[test]
fn a_fade_time_of_zero_draws_only_the_selection_as_before() {
    let mut random = rng(5);
    let mut host = Host::new();
    let mut lod = system(4.0, 64, 16, 8);
    for i in 0..120 {
        let alt = 1.6 * (2e4f64 / 1.6).powf(f64::from(i) / 119.0);
        let cam = camera([0.0, alt, 0.0], 0.0, -45.0);
        lod.update(&cam, f64::from(i) * 16.0, &mut host);
        finish(&mut lod, &mut host, &mut random, 0.5);
        let drawn: HashSet<LodId> = lod
            .last_selection()
            .drawn
            .iter()
            .map(|&c| id_of(c))
            .collect();
        let shown: HashSet<LodId> = host.shown.iter().map(|s| s.0).collect();
        assert_eq!(shown, drawn);
        assert!(host.shown.iter().all(|s| s.2 == Fade::Full));
    }
}

#[test]
fn a_section_fading_out_keeps_its_mesh_until_its_fade_ends() {
    // A tiny cache, so eviction runs every frame: a section fading out is touched each frame of
    // its fade and so never evicted while it draws; once the fades end nothing extra is held.
    let mut host = Host::new();
    host.mesh_bytes = 64 * 1024;
    let mut options = LodOptions::new(4.0, 1_048_576, 64, 64);
    options.fade_ms = 400.0;
    let mut lod = LodSystem::new(options);
    let mut now = 0.0;
    let high = camera([0.0, 5_000.0, 0.0], 0.0, -90.0);
    run_for(&mut lod, &mut host, &mut now, &high, 3_000.0);
    let low = camera([0.0, 300.0, 0.0], 0.0, -90.0);
    let mut seen_retiring = false;
    for _ in 0..200 {
        lod.update(&low, now, &mut host);
        // Every section shown, fading out or not, still has its mesh in the renderer.
        for (id, _, _) in &host.shown {
            assert!(host.meshed.contains(id), "a shown section lost its mesh");
        }
        seen_retiring |= host.shown.iter().any(|s| s.2.is_out());
        finish(&mut lod, &mut host, &mut zero, 1.0);
        now += 16.0;
    }
    assert!(seen_retiring);
    run_for(&mut lod, &mut host, &mut now, &low, 2_000.0);
    lod.update(&low, now, &mut host);
    assert!(host.shown.iter().all(|s| s.2 == Fade::Full));
    assert_eq!(lod.debug_stats().fades.retiring, 0);
}

#[test]
fn a_modified_section_is_meshed_with_its_generated_surface() {
    // face-a-only: the request harness views face A; a face-B section's surface takes the same
    // path (`on_generated` keeps `surface_b` for it, `surface_in_cells` mirrors it).
    // BUGS.md #43 (owner, 2026-11-06): an edited area's distant view was a coarse, blocky plateau.
    // A modified section (the server's content) was meshed with no surface, its columns drawn at
    // their cells' tops: kilometre-wide terraces at coarse levels, at any distance. It now asks
    // the generator for its surface (a pure function of where it is) and the mesher draws each
    // column its content still tops at the exact height. Red before: every modified section's
    // mesh had no surface.
    let mut r = Requests::new();
    r.host.river = true; // generated sections carry a surface
    let site = [100.0, 0.0, 100.0];
    let mut s = Server::new(site);
    s.mark = true;
    s.index(&mut r, 5);
    s.exchange(&mut r, 120);
    let modified: Vec<&MeshRecord> = r.host.meshes.iter().filter(|m| m.explicit).collect();
    assert!(!modified.is_empty(), "modified sections were meshed");
    assert!(
        modified.iter().any(|m| m.surface_head.is_some()),
        "a modified section is meshed with its generated surface"
    );
    // every modified section's latest mesh has it: after the first (blocky) mesh, none without
    let with = modified.iter().filter(|m| m.surface_head.is_some()).count();
    let without = modified.iter().filter(|m| m.surface_head.is_none()).count();
    assert!(
        with >= without,
        "{with} modified meshes with a surface, {without} without (the first, while it is asked)"
    );
}

#[test]
fn a_still_camera_with_nothing_loading_selects_nothing_new_a_moved_one_does() {
    // Standing still with everything loaded the selection cost ~1 ms a frame on the M1 Air
    // (docs/DEV_TOOLS.md "Flight loading"): it skips while it cannot change.
    let mut host = Host::with_chunks(|_| false);
    host.drawn_rev = Some(0);
    let mut lod = system(4.0, 256, 64, 64);
    let mut now = 0.0;
    let cam = camera([0.0, 40.0, 0.0], 0.0, -10.0);
    run_for(&mut lod, &mut host, &mut now, &cam, 30_000.0);
    let drawn = lod.last_selection().drawn.clone();
    assert!(!drawn.is_empty());
    let (selected, _) = lod.selections();
    run_for(&mut lod, &mut host, &mut now, &cam, 1_000.0);
    assert_eq!(lod.selections().0, selected, "a still camera reselected");
    assert_eq!(lod.last_selection().drawn, drawn);
    // A sub-cell sway and a hundredth of a degree are the same view.
    let sway = camera([0.1, 40.1, 0.1], 0.004, -10.0);
    run_for(&mut lod, &mut host, &mut now, &sway, 100.0);
    assert_eq!(lod.selections().0, selected);
    // Moved, turned, a chunk's change or a setting: selects again.
    let moved = camera([3.0, 40.0, 0.0], 0.0, -10.0);
    lod.update(&moved, now, &mut host);
    assert_eq!(lod.selections().0, selected + 1, "moved");
    run_for(&mut lod, &mut host, &mut now, &moved, 30_000.0);
    let (selected, _) = lod.selections();
    let turned = camera([3.0, 40.0, 0.0], 30.0, -10.0);
    lod.update(&turned, now, &mut host);
    assert_eq!(lod.selections().0, selected + 1, "turned");
    run_for(&mut lod, &mut host, &mut now, &turned, 30_000.0);
    let (selected, _) = lod.selections();
    host.drawn_rev = Some(1);
    lod.update(&turned, now, &mut host);
    assert_eq!(lod.selections().0, selected + 1, "a chunk changed");
    run_for(&mut lod, &mut host, &mut now, &turned, 30_000.0);
    let (selected, _) = lod.selections();
    lod.set_detail_distance(Some(64.0));
    lod.update(&turned, now, &mut host);
    assert_eq!(lod.selections().0, selected + 1, "a setting changed");
}

#[test]
fn without_a_chunk_revision_the_lod_selects_every_frame() {
    let mut host = Host::with_chunks(|_| false);
    let mut lod = system(4.0, 256, 64, 64);
    let mut now = 0.0;
    let cam = camera([0.0, 40.0, 0.0], 0.0, -10.0);
    run_for(&mut lod, &mut host, &mut now, &cam, 30_000.0);
    assert_eq!(lod.selections().1, 0);
}

/// The tall peak fixture world (`shared/worldgen/worlds/tall_peak.json`, by data alone) on both
/// faces of seed `seed`, its maps installed in the map cache as a test world's are in game.
fn tall_peak_terrain(
    seed: u64,
) -> (
    dwell_worldgen::BifacialTerrain,
    dwell_worldgen::tectonics::Volcano,
) {
    use dwell_worldgen::bifacial::face_seed;
    use dwell_worldgen::worldmap::{WorldMap, cache, codec};
    let h = dwell_worldgen::terrain::FIXTURE_WORLDS
        .iter()
        .find(|(n, _)| *n == "test:tall_peak")
        .expect("the tall peak fixture")
        .1;
    for face in [dwell_world::Face::A, dwell_world::Face::B] {
        let s = face_seed(seed, face);
        cache::install(&codec::encode(&WorldMap::for_height(s, h))).expect("installs");
    }
    (
        dwell_worldgen::BifacialTerrain::new(seed),
        h.tectonics.volcanoes()[0],
    )
}

dwell_world::both_faces!(
    /// BUGS.md #68: from 300 m above the tall peak's rim looking 45° down into the crater, with
    /// the player's chunks streamed on the rim and the game's options, every column of the cone in
    /// view is drawn up to its ground (within 64 m) by a section's surface, a skirt the renderer
    /// shows or drawn chunks — not left open, nor covered only by a lid (a top skirt) far under
    /// the ground.
    fn the_lod_covers_a_4800_m_cone_seen_from_its_summit(f: FaceFrame) {
        cone_from_summit(f, false);
    }
);

dwell_world::both_faces!(
    /// BUGS.md #68 as it was seen in game: the player flying where the camera is, 300 m over the
    /// rim, so the chunks streamed round it are all air — the cone is still drawn whole.
    fn the_lod_covers_the_cone_with_the_player_flying_over_the_summit(f: FaceFrame) {
        cone_from_summit(f, true);
    }
);

/// The summit view of BUGS.md #68 (both tests above): the player on the rim, or flying at the eye.
fn cone_from_summit(f: FaceFrame, player_flying: bool) {
    {
        let (t, v) = tall_peak_terrain(68);
        let t = std::sync::Arc::new(t);
        let rim = t
            .local(f.face)
            .column_at(v.x as i32, (v.z + v.crater_radius) as i32);
        let rim_y = f64::from(rim.height);
        // The player on the rim, its chunks streamed around it (the server's view radius).
        let feet = if player_flying {
            f.point([v.x, rim_y + 300.0, v.z + v.crater_radius + 900.0])
        } else {
            f.point([v.x, rim_y + 1.6, v.z + v.crater_radius])
        };
        let at = chunk_of(feet);
        let r = world::VIEW_RADIUS_CHUNKS as i32;
        let mut host = Host {
            terrain: Some(t.clone()),
            ..Host::with_chunks(move |c| {
                let (dx, dy, dz) = (c.x - at.x, c.y - at.y, c.z - at.z);
                dx * dx + dy * dy + dz * dz <= r * r + r
            })
        };
        // The game's options (game.rs start_lod) at the default preset's detail (3 px, 128 m,
        // 256 MB).
        let mut options = LodOptions::new(3.0, 256 * 1_048_576, 16, 8);
        options.request_chunks = true;
        let mut lod = LodSystem::new(options);
        lod.set_detail_distance(Some(128.0));
        // The camera 900 m south of the player and 300 m above, looking north (−Z) and down.
        let eye_local = [v.x, rim_y + 300.0, v.z + v.crater_radius + 900.0];
        let eye = f.point(eye_local);
        let cam = camera(eye, 180.0, -45.0 * f.sign_f64());
        let mut random = rng(5);
        for frame in 0..400 {
            lod.update(&cam, f64::from(frame) * 16.0, &mut host);
            finish(&mut lod, &mut host, &mut random, 1.0);
        }
        // Rasterise the drawn triangles onto the x-z plane, 8 m a sample.
        const STEP: f64 = 8.0;
        const HALF: i64 = 400; // 3.2 km each way
        let (cx, cz) = (v.x, v.z);
        let n = (2 * HALF) as usize;
        let mut covered = vec![f64::NEG_INFINITY; n * n];
        let mut mark = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
            let top = a[1].max(b[1]).max(c[1]);
            let (a, b, c) = ([a[0], a[2]], [b[0], b[2]], [c[0], c[2]]);
            let lo_x = a[0].min(b[0]).min(c[0]);
            let hi_x = a[0].max(b[0]).max(c[0]);
            let lo_z = a[1].min(b[1]).min(c[1]);
            let hi_z = a[1].max(b[1]).max(c[1]);
            let i0 = (((lo_x - cx) / STEP).floor() as i64 + HALF).max(0);
            let i1 = (((hi_x - cx) / STEP).ceil() as i64 + HALF).min(2 * HALF - 1);
            let k0 = (((lo_z - cz) / STEP).floor() as i64 + HALF).max(0);
            let k1 = (((hi_z - cz) / STEP).ceil() as i64 + HALF).min(2 * HALF - 1);
            let edge = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
                (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
            };
            let area = edge(a, b, c);
            if area.abs() < 1e-9 {
                return;
            }
            for k in k0..=k1 {
                for i in i0..=i1 {
                    let p = [
                        cx + (i - HALF) as f64 * STEP + STEP / 2.0,
                        cz + (k - HALF) as f64 * STEP + STEP / 2.0,
                    ];
                    let (w0, w1, w2) = (edge(b, c, p), edge(c, a, p), edge(a, b, p));
                    let inside = (w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0)
                        || (w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0);
                    if inside {
                        let at = &mut covered[k as usize * n + i as usize];
                        *at = at.max(top);
                    }
                }
            }
        };
        let mut drawn_levels = HashMap::<i32, usize>::default();
        for &(id, mask, _) in &host.shown {
            let Some((o, cell, m)) = host.sections.get(&id) else {
                continue;
            };
            *drawn_levels.entry(cell.log2().round() as i32).or_default() += 1;
            // The surfaces and the skirts the renderer shows (bit per side).
            let shown_skirts = (0..6)
                .filter(|s| mask & (1 << s) != 0)
                .map(|s| &m.skirts[s]);
            for mesh in [&m.opaque, &m.water].into_iter().chain(shown_skirts) {
                let at = |j: u32| {
                    let j = j as usize * 3;
                    // Face-local height (m): a cell is `CELL_H` tall (mirrored on face B).
                    f.point([
                        o[0] + f64::from(mesh.positions[j]) * cell,
                        o[1] + f64::from(mesh.positions[j + 1]) * cell,
                        o[2] + f64::from(mesh.positions[j + 2]) * cell,
                    ])
                };
                for tri in mesh.indices.chunks_exact(3) {
                    mark(at(tri[0]), at(tri[1]), at(tri[2]));
                }
            }
        }
        for &c in &lod.last_selection().chunks {
            let (lo, hi) = section_box(c);
            let y = f.y(hi[1]).max(f.y(lo[1]));
            mark([lo[0], y, lo[2]], [hi[0], y, lo[2]], [hi[0], y, hi[2]]);
            mark([lo[0], y, lo[2]], [hi[0], y, hi[2]], [lo[0], y, hi[2]]);
        }
        for s in &host.stand_ins {
            let y = f.y(s.hi[1]).max(f.y(s.lo[1]));
            mark(
                [s.lo[0], y, s.lo[2]],
                [s.hi[0], y, s.lo[2]],
                [s.hi[0], y, s.hi[2]],
            );
            mark(
                [s.lo[0], y, s.lo[2]],
                [s.hi[0], y, s.hi[2]],
                [s.lo[0], y, s.hi[2]],
            );
        }
        // The cone's columns in view: north of the eye, within the view's half-angle of its axis.
        let mut holes = Vec::new();
        let mut checked = 0;
        for k in 0..2 * HALF {
            for i in 0..2 * HALF {
                let x = cx + (i - HALF) as f64 * STEP + STEP / 2.0;
                let z = cz + (k - HALF) as f64 * STEP + STEP / 2.0;
                let g = f64::from(t.local(f.face).column_at(x as i32, z as i32).height);
                let d = [x - eye_local[0], g - eye_local[1], z - eye_local[2]];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                // The view axis (face-local): −Z, 45° down.
                let s = std::f64::consts::FRAC_1_SQRT_2;
                let cos = (-d[2] * s - d[1] * s) / len;
                if len < 50.0 || cos < (25.0f64).to_radians().cos() {
                    continue;
                }
                checked += 1;
                // Drawn up to the ground (within 64 m: a coarse cell's top), not a lid under it.
                let top = covered[k as usize * n + i as usize];
                if top < g - 64.0 {
                    holes.push((x as i64, g as i64, z as i64, top as i64));
                }
            }
        }
        assert!(checked > 1000, "{checked} columns in view");
        assert!(
            holes.is_empty(),
            "{:?}: {} of {checked} columns in view uncovered, e.g. {:?}; drawn by level {drawn_levels:?}",
            f.face,
            holes.len(),
            &holes[..holes.len().min(8)]
        );
    }
}

#[test]
fn a_fresh_view_far_over_the_cache_budget_fits_it_within_seconds_not_tens_of_them() {
    // Regression (BUGS.md, iOS: the starter world reloaded the tab while loading): a phone's 96 MB
    // budget was held 3.4× over (326 MB of sections) at the end of loading, the error scale stepping
    // ×1.15 a second from 1 and reaching the ×12 that fits only ~18 s later. The step now follows
    // the overshoot (sections ∝ 1 / scale²: ×√(in use / budget), at most ×2 a second).
    let mut host = Host::new();
    host.mesh_bytes = 64 * 1024;
    let budget = 24 * 1_048_576;
    let mut lod = system(4.0, 24, 64, 64);
    let mut now = 0.0;
    let low = camera([0.0, 40.0, 0.0], 0.0, -10.0);
    let (mut fitted_at, mut over) = (None, false);
    while now < 30_000.0 {
        run_for(&mut lod, &mut host, &mut now, &low, 500.0);
        let s = lod.debug_stats();
        over |= s.in_use_bytes > budget;
        if over && fitted_at.is_none() && s.in_use_bytes <= budget {
            fitted_at = Some(now);
        }
    }
    assert!(over, "the fixture's view overflows the budget at first");
    let fitted_at = fitted_at.expect("the view fits the budget");
    assert!(
        fitted_at <= 8_000.0,
        "the view fit its budget only after {:.1} s (scale {:.2})",
        fitted_at / 1000.0,
        lod.debug_stats().error_scale
    );
}

// --- big worlds (BUGS.md #108) -------------------------------------------------------------------

/// A world of a named size (BIG_MAP.md).
fn sized_world(name: &str) -> dwell_world::WorldBounds {
    dwell_world::WorldBounds::of(
        dwell_protocol::world_size::WorldSize::named(name).expect("a named size"),
    )
}

/// The bifacial test world at `world`'s size, every chunk drawable, settled for a camera at `cam`:
/// frames until no job is left (at most `frames`).
fn settle_big(
    world: dwell_world::WorldBounds,
    cam: &LodCamera,
    detail_m: Option<f64>,
    frames: usize,
) -> (LodSystem, Host) {
    let mut host = Host::with_chunks(|_| true);
    host.bifacial = true;
    host.world = world;
    host.mesh_bytes = 16 * 1024;
    let mut lod = system(4.0, BIG_BUDGET_MB, 16, 16);
    lod.set_world(world);
    lod.set_detail_distance(detail_m);
    let mut now = 0.0;
    for _ in 0..frames {
        lod.update(cam, now, &mut host);
        if lod.active && host.pending.is_empty() && lod.nothing_waiting() {
            break;
        }
        finish(&mut lod, &mut host, &mut zero, 1.0);
        now += 50.0;
    }
    // Past the forced chunks' grace period, then once more with everything answered.
    for _ in 0..40 {
        lod.update(cam, now, &mut host);
        finish(&mut lod, &mut host, &mut zero, 1.0);
        now += 50.0;
    }
    lod.update(cam, now, &mut host);
    (lod, host)
}

const BIG_BUDGET_MB: usize = 256;

/// The bifacial test world's ground on face `f` (its face-local top is row `CRUST`): a point just
/// under the surface at (x, z).
fn ground_at(f: FaceFrame, x: f64, z: f64) -> Vec3 {
    [x, f.y(dwell_world::m_of_row(CRUST as i32) - 0.01), z]
}

/// How a ground point is drawn by the selection: (by drawn leaves, chunks or stand-ins; by
/// leaves known to hold nothing).
fn ground_cover(s: &Selection, p: Vec3) -> (usize, usize) {
    (
        covering(&leaves(s, true), p) - covering(&s.empty, p),
        covering(&s.empty, p),
    )
}

fn big_world_tiles_the_view(f: FaceFrame, size: &str) {
    // Owner, 2026-11-12: "worlds bigger than 2x seem to give up loading chunks at some point, and
    // just cutoff". A camera 300 m over the ground three quarters of the way to a big world's rim
    // (far past a 1× world's 50 km): every ground column from under it out to 60 km is drawn by
    // exactly one level, and the sections stay within the cache budget.
    let world = sized_world(size);
    let r = 0.75 * world.radius() as f64;
    let cam_at = [r, f.y(300.0), 0.5];
    let cam = camera(cam_at, 90.0, -10.0 * f.sign_f64());
    let (lod, host) = settle_big(world, &cam, None, 4000);
    assert!(lod.active, "{size}: the root is ready");
    let s = lod.last_selection();
    let mut checked = 0;
    for d in [
        0.0, 40.0, 150.0, 600.0, 2_500.0, 10_000.0, 30_000.0, 60_000.0,
    ] {
        for a in 0..16 {
            let t = f64::from(a) * std::f64::consts::TAU / 16.0;
            let (x, z) = (r + d * t.cos(), 0.5 + d * t.sin());
            if x.hypot(z) > world.radius() as f64 - 2_000.0 {
                continue; // the rim's own shape is not this test's
            }
            let p = ground_at(f, x, z);
            let (drawn, empty) = ground_cover(s, p);
            assert_eq!(
                (drawn, empty),
                (1, 0),
                "{size} {:?}: the ground {d} m out at {p:?} is drawn by {drawn} leaves, {empty} empty",
                f.face
            );
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
    let st = lod.debug_stats();
    let budget = BIG_BUDGET_MB * 1_048_576;
    assert!(
        st.cache_bytes <= budget,
        "{size}: cache {} over {budget}",
        st.cache_bytes
    );
    assert!(
        st.in_use_bytes <= budget,
        "{size}: in use {} over {budget}",
        st.in_use_bytes
    );
    assert!(!host.shown.is_empty());
    // The counters (`__dwell.debug().lod`): nothing left wanted, and every drawn section built.
    let drawn: usize = st.drawn.iter().sum();
    assert_eq!(st.wanted, 0, "{size}: wanted");
    assert!(
        drawn > 0 && st.built >= drawn,
        "{size}: built {} for {drawn} drawn",
        st.built
    );
    assert_eq!(st.empty, s.empty.len());
}

dwell_world::both_faces!(
    fn a_4x_world_s_lod_tiles_the_view_out_to_60_km_with_no_holes(f: FaceFrame) {
        big_world_tiles_the_view(f, "4x");
    }
);

dwell_world::both_faces!(
    fn a_10x_world_s_lod_tiles_the_view_out_to_60_km_with_no_holes(f: FaceFrame) {
        big_world_tiles_the_view(f, "10x");
    }
);

fn big_world_draws_the_near_ring(f: FaceFrame, size: &str) {
    // Owner, 2026-11-12: "Sizes 8x and 10x for the map spawn you in the void where there's no
    // terrain only collision." Standing on the ground far out in a big world (where its spawn is),
    // every ground chunk within the full-detail distance is drawn as chunks.
    let world = sized_world(size);
    let r = 0.8 * world.radius() as f64;
    let feet = ground_at(f, r, 0.5);
    let eye = [
        feet[0],
        f.y(dwell_world::m_of_row(CRUST as i32) + 1.6),
        feet[2],
    ];
    let detail = 48.0;
    let cam = camera(eye, 0.0, -10.0 * f.sign_f64());
    let (lod, _) = settle_big(world, &cam, Some(detail), 4000);
    assert!(lod.active, "{size}: the root is ready");
    let mut checked = 0;
    for dz in -3..=3 {
        for dx in -3..=3 {
            let c = chunk_of_pos([
                feet[0] + f64::from(dx) * CHUNK_EXTENT_M[0],
                feet[1],
                feet[2] + f64::from(dz) * CHUNK_EXTENT_M[2],
            ]);
            let lo = chunk_origin_m(c);
            let hi: Vec3 = std::array::from_fn(|a| lo[a] + CHUNK_EXTENT_M[a]);
            if box_distance(eye, lo, hi) > detail {
                continue;
            }
            assert!(
                lod.chunk_visible(c),
                "{size} {:?}: the ground chunk {c:?} {} m away is not drawn",
                f.face,
                box_distance(eye, lo, hi)
            );
            assert!(
                !lod.shows_nothing_at(c),
                "{size}: {c:?} read as holding nothing"
            );
            checked += 1;
        }
    }
    assert!(checked >= 9, "{checked}");
}

dwell_world::both_faces!(
    fn an_8x_world_draws_the_chunks_round_a_far_out_player(f: FaceFrame) {
        big_world_draws_the_near_ring(f, "8x");
    }
);

dwell_world::both_faces!(
    fn a_10x_world_draws_the_chunks_round_a_far_out_player(f: FaceFrame) {
        big_world_draws_the_near_ring(f, "10x");
    }
);

#[test]
fn a_stale_section_by_the_eye_is_asked_before_far_ones_above_it() {
    // face-a-only: the request queue's order, face-independent.
    // The 64-block dam break (2026-12-01): its level-1 section by the camera, stale after the dam's
    // removal, waited behind the flood's higher sections re-staled by every index update (asked by
    // level alone), and a slab of the dam stood for 10 s and more. Red before: the far level-5
    // section first.
    let mut r = Requests::new();
    r.run(1);
    let eye = [100.0, 30.0, 100.0];
    let near = section_at(1, [110.0, 30.0, 110.0]);
    let far = section_at(5, [3000.0, 30.0, 3000.0]);
    let (n, f) = (r.lod.node(near, true), r.lod.node(far, true));
    r.lod.position = eye;
    let mut due = vec![f, n];
    r.lod.ask_order(&mut due);
    assert_eq!(due, vec![n, f], "the near section first");
    // A section holding the eye still goes before its children (top down on the path).
    let holding = section_at(6, eye);
    let h = r.lod.node(holding, true);
    let mut due = vec![n, h];
    r.lod.ask_order(&mut due);
    assert_eq!(due[0], h);
}
