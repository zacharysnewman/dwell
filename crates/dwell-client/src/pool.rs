//! The main thread's side of the background jobs: a queue per kind (generation, meshing) that keeps
//! at most the workers' capacity in flight, remembers what each job is for, and hands the
//! streamer, the LOD system and the debug tools their collaborator traits.

use dwell_world::hash::HashMap;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use dwell_game::chunk_stream::{ChunkSource, Coord, MeshJob, Mesher};
use dwell_world::lod::LodCoord;

use crate::jobs::{Job, Output, Runner};

/// Where jobs run: Web Workers in the browser, inline natively.
pub trait Jobs {
    /// Jobs of this kind (meshing or generation) that may be in flight at once.
    fn capacity(&self, mesh: bool) -> usize;
    fn submit(&mut self, id: u32, job: Job);
    /// Runs `job` on every worker, before anything submitted after it (`Job::Registry`); its
    /// results are dropped.
    fn broadcast(&mut self, job: Job);
    /// Finished jobs.
    fn poll(&mut self) -> Vec<(u32, Output)>;
    /// Each worker's memory (bytes), where the jobs run in workers.
    fn memory(&self) -> Vec<f64> {
        Vec::new()
    }
    /// Sets what to call when a job finishes between frames (Web Workers answer whenever they
    /// are done): the pool collects the result and starts the next queued job then, so a slow
    /// page's workers don't sit idle until its next frame.
    fn on_done(&mut self, _wake: Rc<dyn Fn()>) {}
    /// Installs a retuned world's maps where the generation jobs run (Chisel in the game, Phase 56
    /// B7): each generation worker installs them and makes its generator again. Inline jobs share
    /// this instance's maps, so they need nothing.
    fn install_maps(&mut self, _maps: &[Vec<u8>]) {}
}

/// Runs jobs on the calling thread when polled (tests, and a fallback without workers).
pub struct InlineJobs {
    runner: Runner,
    queue: VecDeque<(u32, Job)>,
    /// Jobs run per poll.
    pub per_poll: usize,
}

impl InlineJobs {
    pub fn new(runner: Runner) -> Self {
        Self {
            runner,
            queue: VecDeque::new(),
            per_poll: usize::MAX,
        }
    }
}

impl Jobs for InlineJobs {
    fn capacity(&self, _mesh: bool) -> usize {
        4
    }
    fn submit(&mut self, id: u32, job: Job) {
        self.queue.push_back((id, job));
    }
    fn broadcast(&mut self, job: Job) {
        self.runner.run(job);
    }
    fn poll(&mut self) -> Vec<(u32, Output)> {
        let n = self.per_poll.min(self.queue.len());
        self.queue
            .drain(..n)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(id, job)| (id, self.runner.run(job)))
            .collect()
    }
}

/// What a job is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Purpose {
    Chunk(Coord, u64),
    ChunkMesh(Coord, u64),
    /// A portal shaft's stand-in chunk drawn from the portals' data (BUGS.md #236).
    StandIn(Coord),
    Bounds(i32, i32, i32),
    Section(u64),
    SectionMesh(u64),
    /// A grid LOD's jobs (`crate::grid_lod`), each with its instance's epoch.
    GridBounds(u64, i32, i32, i32),
    GridSection(u64, u64),
    GridSectionMesh(u64, u64),
    /// The verification chunk's hash (§6.3).
    Verify,
    /// The F4 map.
    Map,
    /// A town cell's site for the map (face B, cell i, k).
    Town(bool, i32, i32),
    /// The big map's debug layer of a field on a face (`Job::Map`'s `layer`, REALISTIC_WORLD.md R6).
    MapLayer(u8, u8),
    /// The F3 overlay's regenerate-and-diff of a chunk.
    Diff(Coord),
    /// An edited chunk as generated, for the ground items' rules (ADR 0071).
    Base(Coord),
    /// A strip of the LOD colour map (`crate::lod_map`).
    LodMap(crate::lod_map::TileJob),
    /// A slab of the clouds' shape noise: the detail texture's (else the base's), from slice z0.
    CloudNoise(bool, u32),
    /// The clouds' weather field (docs/CLOUDS.md §11).
    CloudWeather,
    /// An impostor atlas layer's bake (`Job::ImpostorBake`).
    ImpostorBake(u32),
    /// A tile of far trees (`Job::FarTrees`): face (0 A, 1 B) and the tile's indices.
    FarTrees(u8, i32, i32),
    /// A tile of the big map (`crate::map_reveal`): face (0 A, 1 B), tile indices and its zoom
    /// level's cell side (m).
    Reveal(u8, i32, i32, i32),
    /// A tile of generated colours for explored cells the terrain has not shown (ADR 0068):
    /// face (0 A, 1 B) and tile indices, the same job as [`Purpose::Reveal`]'s.
    ExploreTile(u8, i32, i32),
}

impl Purpose {
    /// The telemetry names of this kind of job's wait (queued in the pool) and run (from
    /// submitting to a worker until its result is polled, the trip included).
    fn telemetry_names(&self) -> (&'static str, &'static str) {
        match self {
            Purpose::Chunk(..) => ("job.chunk.wait", "job.chunk.run"),
            Purpose::ChunkMesh(..) => ("job.chunk_mesh.wait", "job.chunk_mesh.run"),
            Purpose::StandIn(..) => ("job.stand_in.wait", "job.stand_in.run"),
            Purpose::Bounds(..) => ("job.bounds.wait", "job.bounds.run"),
            Purpose::Section(..) => ("job.section.wait", "job.section.run"),
            Purpose::SectionMesh(..) => ("job.section_mesh.wait", "job.section_mesh.run"),
            Purpose::GridBounds(..) => ("job.grid_bounds.wait", "job.grid_bounds.run"),
            Purpose::GridSection(..) => ("job.grid_section.wait", "job.grid_section.run"),
            Purpose::GridSectionMesh(..) => {
                ("job.grid_section_mesh.wait", "job.grid_section_mesh.run")
            }
            Purpose::Verify => ("job.verify.wait", "job.verify.run"),
            Purpose::Map => ("job.map.wait", "job.map.run"),
            Purpose::Town(..) => ("job.town.wait", "job.town.run"),
            Purpose::MapLayer(..) => ("job.map_layer.wait", "job.map_layer.run"),
            Purpose::Diff(..) => ("job.diff.wait", "job.diff.run"),
            Purpose::Base(..) => ("job.base.wait", "job.base.run"),
            Purpose::LodMap(..) => ("job.lod_map.wait", "job.lod_map.run"),
            Purpose::CloudNoise(..) => ("job.cloud_noise.wait", "job.cloud_noise.run"),
            Purpose::CloudWeather => ("job.cloud_weather.wait", "job.cloud_weather.run"),
            Purpose::Reveal(..) => ("job.reveal.wait", "job.reveal.run"),
            Purpose::ImpostorBake(..) => ("job.impostor_bake.wait", "job.impostor_bake.run"),
            Purpose::FarTrees(..) => ("job.far_trees.wait", "job.far_trees.run"),
            Purpose::ExploreTile(..) => ("job.explore_tile.wait", "job.explore_tile.run"),
        }
    }
}

/// A finished job with its purpose.
pub type Done = (Purpose, Output);

pub struct Pool {
    jobs: Box<dyn Jobs>,
    next: u32,
    purposes: HashMap<u32, (Purpose, bool)>,
    /// When each job was queued and started (telemetry).
    times: HashMap<u32, (f64, f64)>,
    /// Waiting for room: generation, meshing.
    queued: [VecDeque<(u32, Job)>; 2],
    in_flight: [usize; 2],
    /// Results collected between frames ([`Jobs::on_done`]), for the next [`Self::poll`].
    ready: Vec<Done>,
    /// Chunk meshes take their liquid tops (false while the scene draws the heightfield).
    pub water_tops: bool,
    /// Chunk meshes carry leaf cards (false on a CPU adapter, `Scene::draws_cards`).
    pub cards: bool,
    /// The share of cross plants chunk meshes carry, percent (Graphics → Tall grass,
    /// `Scene::plant_percent`).
    pub plants: u8,
    /// The meshed water's look switches (`jobs::WaterLook`).
    pub water_look: crate::jobs::WaterLook,
    /// LOD sections draw their trees (Graphics → Far trees, `Scene::draws_far_trees`).
    pub trees: bool,
    /// The world's growth day (the server's ticks over the day's length): chunk meshes hand each
    /// tree cell over with the trees grown there by then (`Job::MeshChunk::day`, BUGS.md #197).
    pub day: f64,
    /// Where the player is (m; [`Self::set_focus`]): chunk jobs near it start first.
    focus: Option<[f64; 3]>,
    /// How many times the usual chunk meshes are in flight (`set_frame_ms`).
    frame_scale: usize,
}

/// Chunk generations (and the ground items' bases) within this distance (m) of the focus start
/// before every other queued generation job, nearest first; the rest, and every mesh job (the
/// streamer starts its chunk meshes nearest first), start in the order they were queued. BUGS #54:
/// on a long trip the chunks coming into the near ring waited seconds behind far chunks' and the
/// LOD's generations queued first.
pub const NEAR_JOBS_M: f64 = 128.0;

/// A slow page's chunk meshes in flight grow with its frame interval, up to this many times the
/// usual (`Pool::set_frame_ms`): the streamer starts its meshes in the frame and takes them in at
/// the next, so at CI's ~5 fps (or a slow phone's) the usual few a frame left the workers idle most
/// of each frame, and the loading screen waited its whole timeout for the near ring's level-1
/// sections (their chunks beyond the ring included) to be meshed. The pool queues the extra and
/// starts each as a worker frees, between frames.
pub const SLOW_FRAME_MESHES_MAX: f64 = 8.0;
/// The frame interval (ms) at which the usual number is in flight.
const USUAL_FRAME_MS: f64 = 1000.0 / 60.0;

/// How many times the usual chunk meshes a frame interval of `frame_ms` keeps in flight.
pub fn slow_frame_scale(frame_ms: f64) -> usize {
    let s = (frame_ms / USUAL_FRAME_MS).clamp(1.0, SLOW_FRAME_MESHES_MAX);
    if s.is_finite() { s.floor() as usize } else { 1 }
}

pub type PoolRef = Rc<RefCell<Pool>>;

impl Pool {
    /// [`Jobs::install_maps`].
    pub fn install_maps(&mut self, maps: &[Vec<u8>]) {
        self.jobs.install_maps(maps);
    }
}

impl Pool {
    pub fn new(jobs: Box<dyn Jobs>) -> PoolRef {
        let pool = Rc::new(RefCell::new(Self {
            jobs,
            next: 1,
            purposes: HashMap::default(),
            times: HashMap::default(),
            queued: Default::default(),
            in_flight: [0; 2],
            ready: Vec::new(),
            water_tops: true,
            cards: true,
            plants: 100,
            water_look: Default::default(),
            day: 0.0,
            trees: true,
            focus: None,
            frame_scale: 1,
        }));
        let weak = Rc::downgrade(&pool);
        // A result between frames: collected, and the worker given the next queued job. Never
        // while the pool is in use (a wake from inside it waits for the next poll).
        let wake: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(pool) = weak.upgrade()
                && let Ok(mut pool) = pool.try_borrow_mut()
            {
                pool.collect();
            }
        });
        pool.borrow_mut().jobs.on_done(wake);
        pool
    }

    /// No generation job waits to start (the map's town cells go only then: they never delay the
    /// terrain).
    pub fn generation_idle(&self) -> bool {
        self.queued[0].is_empty()
    }

    pub fn capacity(&self, mesh: bool) -> usize {
        self.jobs.capacity(mesh)
    }

    /// Queues a job; it starts when its kind has room.
    pub fn submit(&mut self, purpose: Purpose, job: Job) {
        self.submit_at(purpose, job, false);
    }

    /// Queues a job, ahead of every job of its kind waiting if `first` (an urgent chunk re-mesh,
    /// `MeshJob::urgent`).
    pub fn submit_at(&mut self, purpose: Purpose, job: Job, first: bool) {
        let id = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        let mesh = job.is_mesh();
        self.purposes.insert(id, (purpose, mesh));
        let now = crate::telemetry::now_ms();
        self.times.insert(id, (now, now));
        if first {
            self.queued[usize::from(mesh)].push_front((id, job));
        } else {
            self.queued[usize::from(mesh)].push_back((id, job));
        }
        self.pump();
    }

    /// Runs a job on every worker ahead of every job not yet started (`Job::Registry`).
    pub fn broadcast(&mut self, job: Job) {
        self.jobs.broadcast(job);
    }

    /// Drops a queued (not yet started) chunk generation; true if there was one.
    pub fn cancel_chunk(&mut self, coord: Coord) -> bool {
        let q = &mut self.queued[0];
        let Some(at) = q.iter().position(|(id, _)| matches!(self.purposes.get(id), Some((Purpose::Chunk(c, _), _)) if *c == coord)) else {
            return false;
        };
        if let Some((id, _)) = q.remove(at) {
            self.purposes.remove(&id);
            self.times.remove(&id);
        }
        true
    }

    /// Sets where the player is (m): queued chunk generations within [`NEAR_JOBS_M`] of it start
    /// first, nearest first. None: every job in the order queued (the respawn preload, whose
    /// second ring the streamer and the LOD order).
    pub fn set_focus(&mut self, at: Option<[f64; 3]>) {
        self.focus = at;
    }

    /// Sets the last frame's interval (ms): a slow page keeps more chunk meshes in flight
    /// ([`SLOW_FRAME_MESHES_MAX`]).
    pub fn set_frame_ms(&mut self, frame_ms: f64) {
        self.frame_scale = slow_frame_scale(frame_ms);
    }

    /// The queued job of `kind` to start next: the chunk generation within [`NEAR_JOBS_M`] nearest
    /// the focus, else the oldest.
    fn next_of(&mut self, kind: usize) -> Option<(u32, Job)> {
        let Some(f) = self.focus else {
            return self.queued[kind].pop_front();
        };
        let q = &self.queued[kind];
        let first = q
            .iter()
            .enumerate()
            .filter_map(|(at, (id, _))| match self.purposes.get(id)?.0 {
                Purpose::Chunk(c, _) | Purpose::Base(c) => {
                    let m = dwell_world::chunk_centre_m(dwell_world::ChunkCoord::from_array(c));
                    let d: f64 = (0..3).map(|i| (m[i] - f[i]).powi(2)).sum();
                    (d <= NEAR_JOBS_M * NEAR_JOBS_M).then_some((d, at))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at)| at);
        match first {
            Some(at) => self.queued[kind].remove(at),
            None => self.queued[kind].pop_front(),
        }
    }

    fn pump(&mut self) {
        for kind in 0..2 {
            while self.in_flight[kind] < self.jobs.capacity(kind == 1) {
                let Some((id, job)) = self.next_of(kind) else {
                    break;
                };
                self.in_flight[kind] += 1;
                if let Some(t) = self.times.get_mut(&id) {
                    t.1 = crate::telemetry::now_ms();
                }
                self.jobs.submit(id, job);
            }
        }
    }

    /// Finished jobs, oldest first (those collected between frames too); starts queued ones in
    /// their place.
    pub fn poll(&mut self) -> Vec<Done> {
        self.collect();
        std::mem::take(&mut self.ready)
    }

    /// Takes the finished jobs' results and starts queued jobs in their place.
    fn collect(&mut self) {
        for (id, output) in self.jobs.poll() {
            let Some((purpose, mesh)) = self.purposes.remove(&id) else {
                continue;
            };
            self.in_flight[usize::from(mesh)] -= 1;
            if let Some((queued, started)) = self.times.remove(&id) {
                let (wait, run) = purpose.telemetry_names();
                crate::telemetry::sample(wait, started - queued);
                crate::telemetry::sample(run, crate::telemetry::now_ms() - started);
            }
            self.ready.push((purpose, output));
        }
        self.pump();
    }

    /// The workers' memory (bytes).
    pub fn memory(&self) -> Vec<f64> {
        self.jobs.memory()
    }

    /// The pool for the streaming report (docs/DEV_TOOLS.md): per kind of job (`chunk`,
    /// `chunk_mesh`, `section`, …) how many are queued and running, and the oldest one's age (ms,
    /// from `now_ms`); the focus, the slow-frame scale and the workers' capacity.
    pub fn report(&self, now_ms: f64) -> serde_json::Value {
        use serde_json::json;
        let mut kinds: std::collections::BTreeMap<&str, [f64; 3]> = Default::default();
        let queued: std::collections::HashSet<u32> =
            self.queued.iter().flatten().map(|(id, _)| *id).collect();
        for (id, (purpose, _)) in &self.purposes {
            let name = purpose.telemetry_names().0;
            let name = name
                .strip_prefix("job.")
                .and_then(|n| n.strip_suffix(".wait"))
                .unwrap_or(name);
            let e = kinds.entry(name).or_default();
            e[usize::from(!queued.contains(id))] += 1.0;
            if let Some((at, _)) = self.times.get(id) {
                e[2] = e[2].max(now_ms - at);
            }
        }
        let queues: serde_json::Map<String, serde_json::Value> = kinds
            .into_iter()
            .map(|(k, [q, f, age])| {
                (
                    k.to_string(),
                    json!({ "queued": q, "inFlight": f, "oldestMs": age.round() }),
                )
            })
            .collect();
        json!({
            "queues": queues,
            "queued": [self.queued[0].len(), self.queued[1].len()],
            "inFlight": self.in_flight,
            "capacity": [self.jobs.capacity(false), self.jobs.capacity(true)],
            // To the centimetre: an f32 position widened to f64 is 15 digits at 928 m, which
            // serde_json's parser doesn't read back to the same bits (the report's round trip).
            "focus": self.focus.map(|f| f.map(|v| (v * 100.0).round() / 100.0)),
            "nearJobsM": NEAR_JOBS_M,
            "slowFrameScale": self.frame_scale,
            "workers": self.jobs.memory().len(),
        })
    }

    /// Where a chunk's generation (`mesh` false) or mesh job stands: Some((position in its queue,
    /// or None once started, kind)) while the pool holds one.
    pub fn chunk_job(&self, coord: Coord, mesh: bool) -> Option<Option<usize>> {
        let is = |p: &Purpose| match p {
            Purpose::Chunk(c, _) | Purpose::Base(c) => !mesh && *c == coord,
            Purpose::ChunkMesh(c, _) => mesh && *c == coord,
            _ => false,
        };
        let id = self
            .purposes
            .iter()
            .find(|(_, (p, _))| is(p))
            .map(|(id, _)| *id)?;
        Some(
            self.queued[usize::from(mesh)]
                .iter()
                .position(|(q, _)| *q == id),
        )
    }

    /// Jobs queued or running: generation, meshing.
    pub fn pending(&self) -> [usize; 2] {
        [
            self.queued[0].len() + self.in_flight[0],
            self.queued[1].len() + self.in_flight[1],
        ]
    }
}

/// The streamer's worldgen.
#[derive(Clone)]
pub struct ChunkJobs(pub PoolRef);

impl ChunkSource for ChunkJobs {
    fn generate(&mut self, coord: Coord, token: u64) {
        self.0.borrow_mut().submit(
            Purpose::Chunk(coord, token),
            Job::Generate {
                coord: dwell_world::ChunkCoord::from_array(coord),
            },
        );
    }
    fn cancel(&mut self, coord: Coord) -> bool {
        self.0.borrow_mut().cancel_chunk(coord)
    }
    fn generate_base(&mut self, coord: Coord) {
        self.0.borrow_mut().submit(
            Purpose::Base(coord),
            Job::Generate {
                coord: dwell_world::ChunkCoord::from_array(coord),
            },
        );
    }
}

/// The streamer's mesher.
#[derive(Clone)]
pub struct MeshJobs(pub PoolRef);

impl Mesher for MeshJobs {
    type Meshes = dwell_mesh::ChunkMeshes;
    fn capacity(&self) -> usize {
        // Enough in flight to keep every worker busy while results travel back, and on a slow
        // page through the frame (`SLOW_FRAME_MESHES_MAX`).
        let pool = self.0.borrow();
        2 * pool.capacity(true) * pool.frame_scale
    }
    fn mesh(&mut self, job: MeshJob) {
        let (water_tops, cards, plants, day, water_look) = {
            let p = self.0.borrow();
            (p.water_tops, p.cards, p.plants, p.day, p.water_look)
        };
        self.0.borrow_mut().submit_at(
            Purpose::ChunkMesh(job.coord, job.token),
            Job::MeshChunk {
                padded: job.padded,
                light: job.light,
                mirror: job.mirror,
                origin: job.coord.map(|c| c * dwell_world::CHUNK_SIZE),
                cuts: job.cuts,
                damage: job.damage,
                ground: job.ground.map(|(seed, gone)| (seed, gone, job.generated)),
                water_tops,
                cards,
                plants,
                day,
                water_look,
            },
            job.urgent,
        );
    }
}

impl dwell_lod::SectionSource for ChunkJobs {
    fn lod_bounds(&mut self, level: i32, i: i32, k: i32) {
        self.0
            .borrow_mut()
            .submit(Purpose::Bounds(level, i, k), Job::LodBounds { level, i, k });
    }
    fn lod(&mut self, c: LodCoord, token: u64) {
        self.0
            .borrow_mut()
            .submit(Purpose::Section(token), Job::Lod { coord: c });
    }
}

impl dwell_lod::SectionMesher for MeshJobs {
    fn mesh_section(&mut self, job: dwell_lod::LodMeshJob, token: u64) {
        let trees = self.0.borrow().trees;
        self.0.borrow_mut().submit(
            Purpose::SectionMesh(token),
            Job::MeshSection {
                cells: job.cells,
                surface: job.surface,
                water_drop: job.water_drop,
                mirror: job.mirror,
                tints: job.tints,
                trees,
            },
        );
    }
}

/// A grid LOD's jobs in the pool (`crate::grid_lod`).
pub struct GridPool(pub PoolRef);

impl crate::grid_lod::GridJobs for GridPool {
    fn bounds(&mut self, grid: u8, epoch: u64, level: i32, i: i32, k: i32) {
        self.0.borrow_mut().submit(
            Purpose::GridBounds(epoch, level, i, k),
            Job::GridLodBounds { grid, level, i, k },
        );
    }
    fn section(&mut self, grid: u8, epoch: u64, c: LodCoord, token: u64) {
        self.0.borrow_mut().submit(
            Purpose::GridSection(epoch, token),
            Job::GridLod { grid, coord: c },
        );
    }
    fn mesh(&mut self, epoch: u64, job: dwell_lod::LodMeshJob, token: u64) {
        let trees = self.0.borrow().trees;
        self.0.borrow_mut().submit(
            Purpose::GridSectionMesh(epoch, token),
            Job::MeshSection {
                cells: job.cells,
                surface: job.surface,
                water_drop: job.water_drop,
                mirror: job.mirror,
                tints: job.tints,
                trees,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_page_keeps_more_chunk_meshes_in_flight() {
        assert_eq!(slow_frame_scale(8.3), 1);
        assert_eq!(slow_frame_scale(16.7), 1);
        assert_eq!(slow_frame_scale(40.0), 2);
        assert_eq!(slow_frame_scale(200.0), 8, "CI's ~5 fps: the most");
        assert_eq!(slow_frame_scale(1500.0), 8);
        assert_eq!(slow_frame_scale(f64::NAN), 1);
    }

    #[derive(Default)]
    struct Held {
        cap: usize,
        started: Vec<u32>,
        done: Vec<(u32, Output)>,
        wake: Option<Rc<dyn Fn()>>,
    }
    impl Jobs for Rc<RefCell<Held>> {
        fn capacity(&self, _mesh: bool) -> usize {
            self.borrow().cap
        }
        fn submit(&mut self, id: u32, _job: Job) {
            self.borrow_mut().started.push(id);
        }
        fn broadcast(&mut self, _job: Job) {}
        fn poll(&mut self) -> Vec<(u32, Output)> {
            std::mem::take(&mut self.borrow_mut().done)
        }
        fn on_done(&mut self, wake: Rc<dyn Fn()>) {
            self.borrow_mut().wake = Some(wake);
        }
    }

    /// A worker finishing: its result arrives, and the pool is woken as a Web Worker's message
    /// would wake it.
    fn finish(held: &Rc<RefCell<Held>>, id: u32) {
        held.borrow_mut()
            .done
            .push((id, Output::Failed("x".into())));
        let wake = held.borrow().wake.clone();
        if let Some(w) = wake {
            w();
        }
    }

    #[test]
    fn a_job_finishing_between_frames_starts_the_next_one_at_once() {
        // On CI's software renderer frames took 2–15 s, and the workers were refilled only at a
        // frame's poll: two generation jobs per worker a frame, chunks waited 5–17 s for one
        // (job.chunk.wait) though each ran in ~0.1 s, and the native-server e2e tests' terrain
        // never finished generating (play.spec:129, edit.spec:204).
        let held = Rc::new(RefCell::new(Held {
            cap: 1,
            ..Default::default()
        }));
        let pool = Pool::new(Box::new(held.clone()));
        let mut source = ChunkJobs(pool.clone());
        for (x, token) in [(0, 1), (1, 2), (2, 3)] {
            source.generate([x, 0, 0], token);
        }
        assert_eq!(held.borrow().started, vec![1]);
        finish(&held, 1);
        assert_eq!(held.borrow().started, vec![1, 2], "started between frames");
        finish(&held, 2);
        assert_eq!(held.borrow().started, vec![1, 2, 3]);
        // The frame's poll hands over both results, oldest first.
        let done: Vec<Purpose> = pool.borrow_mut().poll().into_iter().map(|d| d.0).collect();
        assert_eq!(
            done,
            vec![Purpose::Chunk([0, 0, 0], 1), Purpose::Chunk([1, 0, 0], 2)]
        );
        assert_eq!(pool.borrow().pending(), [1, 0]);
        assert!(pool.borrow_mut().poll().is_empty());
    }

    #[test]
    fn a_wake_while_the_pool_is_in_use_waits_for_the_next_poll() {
        let held = Rc::new(RefCell::new(Held {
            cap: 1,
            ..Default::default()
        }));
        let pool = Pool::new(Box::new(held.clone()));
        let mut source = ChunkJobs(pool.clone());
        source.generate([0, 0, 0], 1);
        source.generate([1, 0, 0], 2);
        {
            let _busy = pool.borrow_mut();
            finish(&held, 1); // no panic: the pool is borrowed
        }
        assert_eq!(held.borrow().started, vec![1]);
        assert_eq!(pool.borrow_mut().poll().len(), 1);
        assert_eq!(held.borrow().started, vec![1, 2]);
    }

    #[test]
    fn an_urgent_chunk_mesh_starts_before_the_meshes_waiting() {
        // BUGS.md #249: a dam's removal drawn 30 s late, its re-mesh queued behind a flood's.
        let held = Rc::new(RefCell::new(Held {
            cap: 1,
            ..Default::default()
        }));
        let pool = Pool::new(Box::new(held.clone()));
        let mut mesher = MeshJobs(pool.clone());
        let job = |c: Coord, urgent: bool| MeshJob {
            coord: c,
            token: 1,
            padded: Vec::new(),
            light: Vec::new(),
            mirror: false,
            cuts: Vec::new(),
            damage: Vec::new(),
            ground: None,
            generated: Vec::new(),
            urgent,
        };
        for x in 0..4 {
            mesher.mesh(job([x, 0, 0], false));
        }
        mesher.mesh(job([9, 0, 0], true));
        // the first in flight; the urgent one next, ahead of the three waiting before it
        held.borrow_mut().done.push((1, Output::Failed("x".into())));
        pool.borrow_mut().poll();
        assert_eq!(held.borrow().started, vec![1, 5]);
    }

    #[test]
    fn keeps_capacity_in_flight_and_cancels_only_queued_chunks() {
        let held = Rc::new(RefCell::new(Held {
            cap: 1,
            ..Default::default()
        }));
        let pool = Pool::new(Box::new(held.clone()));
        let mut source = ChunkJobs(pool.clone());
        source.generate([0, 0, 0], 1);
        source.generate([1, 0, 0], 2);
        source.generate([2, 0, 0], 3);
        assert_eq!(held.borrow().started, vec![1]);
        assert!(!source.cancel([0, 0, 0]), "a started job runs on");
        assert!(source.cancel([2, 0, 0]));
        assert_eq!(pool.borrow().pending(), [2, 0]);
        held.borrow_mut().done.push((1, Output::Failed("x".into())));
        let done = pool.borrow_mut().poll();
        assert_eq!(done[0].0, Purpose::Chunk([0, 0, 0], 1));
        assert_eq!(
            held.borrow().started,
            vec![1, 2],
            "the next queued job starts"
        );
    }

    #[test]
    fn near_chunk_jobs_start_before_older_far_and_lod_ones_nearest_first() {
        // BUGS #54: FIFO queues left the chunks coming into the near ring behind far chunks' and
        // the LOD's jobs queued first.
        let held = Rc::new(RefCell::new(Held {
            cap: 1,
            ..Default::default()
        }));
        let pool = Pool::new(Box::new(held.clone()));
        pool.borrow_mut().set_focus(Some([16.0, 8.0, 16.0]));
        let mut source = ChunkJobs(pool.clone());
        source.generate([0, 0, 0], 1); // id 1, started at once
        dwell_lod::SectionSource::lod_bounds(&mut source, 1, 0, 0); // id 2
        source.generate([40, 0, 0], 2); // id 3: past NEAR_JOBS_M
        source.generate([2, 0, 0], 3); // id 4
        source.generate([1, 0, 0], 4); // id 5
        for id in 1..=4 {
            finish(&held, id);
        }
        let started = held.borrow().started.clone();
        assert_eq!(
            started,
            vec![1, 5, 4, 2, 3],
            "near nearest first, then in order"
        );
    }
}
