//! Local mode's integrated server (ARCHITECTURE.md §2.1): the server core with its world file,
//! run in a worker and fed the same protocol bytes as a network server. Pure Rust: the worker glue
//! (web/local_worker.rs) and the native tests drive it the same way.

use std::time::Duration;

use dwell_protocol::{Channel, HostState, TransportKind};
use dwell_sim::app_version::{APP_VERSION, world_open_error};
use dwell_sim::entropy::Entropy;
use dwell_sim::fixed_step::FixedStep;
use dwell_sim::server::{EditPolicy, OutKind, Outgoing, Server, ServerConfig};
use dwell_storage::{StorageBackend, WorldDb, WorldStore};

/// How often a local world saves (a dedicated server saves less often).
pub const LOCAL_AUTOSAVE_SECONDS: u32 = 5;

/// The local player's session; friend-world guests get others.
pub const LOCAL_SESSION: u32 = 1;

#[derive(Debug, PartialEq, Eq)]
pub enum LocalError {
    /// The world file is locked to another version (RELEASES.md §6): no world was started.
    VersionLocked(String),
}

/// The systems a game's local world runs without (owner, 2026-11-30: "I want those systems disabled
/// by default for now, not to have to pass parameters in"): `dwell_sim::server::GAME_OFF`, or the page's
/// `?off=` list instead (`none`: all on; unknown names dropped). The browser's worker and the native
/// app call it; tests' worlds keep every system on.
pub fn game_off(c: &mut ServerConfig, page: Option<&str>) {
    c.off = match page {
        None => dwell_sim::server::game_off(),
        Some(list) => list
            .split(',')
            .map(str::trim)
            .filter(|n| dwell_sim::server::SIM_SWITCHES.contains(n))
            .map(str::to_string)
            .collect(),
    };
}

pub struct LocalCore {
    server: Server,
    /// The world's terrain for searches over its map (`find_on_map`), made on the first one.
    map: Option<Option<dwell_worldgen::BifacialTerrain>>,
    fixed: FixedStep,
    /// The world is saved to a file (§6.4).
    pub persisted: bool,
    /// Why it is not, when storage was given.
    pub storage_error: String,
    /// The bench's `carry` rig: a raft under the player moved at a set velocity (dev tools).
    carry: Option<Carry>,
    /// The scene last built (`scene_dev`), for its events.
    scene: Option<dwell_sim::scene::Scene>,
}

/// A body carrying the local player (the bench's `carry` step, docs/DEV_TOOLS.md): moved at
/// `velocity` (m/s, horizontal) at a held height for `ticks` more ticks, then stopped.
#[derive(Clone, Copy, Debug)]
struct Carry {
    body: u32,
    velocity: [f64; 2],
    /// The raft's height over the ground (or water) under and just ahead of it (m).
    lift: f64,
    ticks: u32,
}

/// The carrying raft: `CARRY_SIDE` × `CARRY_SIDE` logs one cell thick.
const CARRY_SIDE: i32 = 4;

/// The cache keys of a terrain world's maps, faces A then B (ADR 0049; the shell's `worldMapKeys`):
/// the build's map fingerprint, each face's seed, a test world's worldgen config and a bigger
/// world's size (BIG_MAP.md M2b), so a map kept for another build, config or size is never read.
pub fn world_map_keys(
    world_seed: u64,
    worldgen: &str,
    size: dwell_protocol::world_size::WorldSize,
) -> Vec<String> {
    [dwell_world::Face::A, dwell_world::Face::B]
        .into_iter()
        .map(|f| {
            dwell_worldgen::config::worldgen_map_key_sized(
                dwell_worldgen::bifacial::face_seed(world_seed, f),
                worldgen,
                size,
            )
        })
        .collect()
}

impl LocalCore {
    /// Starts the local server. With `storage` the world is loaded from and saved to it, and a
    /// saved world's seed and generator win over the arguments.
    pub fn create(
        world_seed: u64,
        generator_version: u32,
        storage: Option<impl StorageBackend>,
        entropy: Box<dyn Entropy>,
    ) -> Result<Self, LocalError> {
        Self::create_on(
            dwell_world::Face::A,
            world_seed,
            generator_version,
            storage,
            entropy,
        )
    }

    /// [`LocalCore::create`] with a new world's spawn on `face` (the dev link `?spawn=b`: face B's
    /// spawn point, to play and check face B; a saved world keeps its own spawn).
    pub fn create_on(
        face: dwell_world::Face,
        world_seed: u64,
        generator_version: u32,
        storage: Option<impl StorageBackend>,
        entropy: Box<dyn Entropy>,
    ) -> Result<Self, LocalError> {
        Self::create_spawning(
            face,
            false,
            None,
            false,
            false,
            world_seed,
            generator_version,
            storage,
            entropy,
            dwell_sim::water::host::Placement::Inline,
            false,
        )
    }

    /// [`LocalCore::create_on`], with `portal` by the opening of the portal nearest the centre on
    /// `face` (the dev link `?spawn=portal`, `portal-b`; BIFACIAL_WORLD.md §6), with `at` a spawn
    /// at that world point (feet, m; the dev link `?at=x,y,z`, its player starting there however
    /// the world was left), and with `at_spawn` a saved world's player starting at that spawn, not
    /// where it left (a spawn link). With `upgrade` (the player confirmed the warning, owner
    /// 2026-11-06) a world file from an older version line opens too. `water`: where the water
    /// grid runs (ADR 0062; the browser's water worker is `Remote`, its messages carried by the
    /// worker script: `take_water_outgoing`, `deliver_water`). With `jobs_worker` the chunks to
    /// generate and the LOD's sections are done in the server-jobs worker (`Server::take_job`,
    /// `deliver_job`), not on the tick.
    #[allow(clippy::too_many_arguments)]
    pub fn create_spawning(
        face: dwell_world::Face,
        portal: bool,
        at: Option<[f64; 3]>,
        at_spawn: bool,
        upgrade: bool,
        world_seed: u64,
        generator_version: u32,
        storage: Option<impl StorageBackend>,
        entropy: Box<dyn Entropy>,
        water: dwell_sim::water::host::Placement,
        jobs_worker: bool,
    ) -> Result<Self, LocalError> {
        Self::create_tuned(
            face,
            portal,
            at,
            at_spawn,
            upgrade,
            world_seed,
            generator_version,
            storage,
            entropy,
            water,
            jobs_worker,
            |_| {},
        )
    }

    /// [`LocalCore::create_spawning`] with `tune` given the server's configuration last: the
    /// native harness (`dwell-native`, docs/DEV_TOOLS.md "Native harness") gives generation and
    /// the LOD native threads where the browser has its server-jobs worker.
    #[allow(clippy::too_many_arguments)]
    pub fn create_tuned(
        face: dwell_world::Face,
        portal: bool,
        at: Option<[f64; 3]>,
        at_spawn: bool,
        upgrade: bool,
        world_seed: u64,
        generator_version: u32,
        storage: Option<impl StorageBackend>,
        entropy: Box<dyn Entropy>,
        water: dwell_sim::water::host::Placement,
        jobs_worker: bool,
        tune: impl FnOnce(&mut ServerConfig),
    ) -> Result<Self, LocalError> {
        // The local player (player 1) lands on the point itself: its spawn spread taken back.
        let at_portal = portal
            .then(|| dwell_worldgen::portal_spawn_for(generator_version, world_seed, face))
            .flatten()
            .map(|[x, y, z]| {
                let [dx, dz] = dwell_sim::server::spawn_spread(1);
                [x - dx, y, z - dz]
            });
        // A point given: the local player's feet there (its spawn spread taken back too).
        let at_point = at.map(|[x, y, z]| {
            let [dx, dz] = dwell_sim::server::spawn_spread(1);
            [x - dx, y, z - dz]
        });
        let mut config = ServerConfig {
            spawn: at_point.or(at_portal).or_else(|| {
                (face == dwell_world::Face::B)
                    .then(|| dwell_worldgen::spawn_point_b_for(generator_version, world_seed))
            }),
            // A spawn link on a saved world: its player starts at the spawn (ServerConfig).
            join_at_spawn: at_spawn || at.is_some(),
            world_seed,
            generator_version,
            name: "Local world".into(),
            max_players: 1,
            // Single-threaded in the browser: generation and LOD run on the tick within budgets.
            worldgen_threads: 0,
            lod_threads: Some(0),
            jobs_remote: jobs_worker,
            // A browser tab can close at any moment: save often (and on hide or close, §6.4).
            autosave_seconds: LOCAL_AUTOSAVE_SECONDS,
            water,
            ..ServerConfig::default()
        };
        tune(&mut config);
        let (mut persisted, mut storage_error) = (false, String::new());
        if let Some(backend) = storage {
            match WorldDb::open_backend(backend) {
                Ok(db) => {
                    if let Some(meta) = db.load_meta() {
                        let locked = world_open_error(APP_VERSION, &meta.app_version_last, upgrade);
                        if !locked.is_empty() {
                            return Err(LocalError::VersionLocked(locked));
                        }
                    }
                    config.store = Some(WorldStore::new(db, false));
                    persisted = true;
                }
                Err(e) => storage_error = e,
            }
        }
        #[cfg_attr(not(target_arch = "wasm32"), allow(unused_mut))]
        let mut server = Server::new(config, entropy);
        // In the browser one WASM thread runs the whole tick: the phone tier's collision budgets
        // (priority 0, the owner's "the server never drops below 60fps").
        #[cfg(target_arch = "wasm32")]
        {
            let b = crate::render::streaming::StreamingBudgets::get();
            server.set_collision_budgets(b.collision_cells(true), b.collision_ahead(true));
            server.set_reach_generates(0);
        }
        Ok(Self {
            server,
            map: None,
            fixed: FixedStep::new(dwell_protocol::SIM_HZ),
            persisted,
            storage_error,
            carry: None,
            scene: None,
        })
    }

    pub fn connected(&mut self, session: u32, kind: TransportKind, binding: [u8; 32]) {
        self.server.on_connected(session, kind, binding);
    }
    pub fn disconnected(&mut self, session: u32) {
        self.server.on_disconnected(session);
    }
    pub fn reliable(&mut self, session: u32, channel: Channel, bytes: &[u8]) {
        self.server.on_reliable(session, channel, bytes);
    }
    pub fn datagram(&mut self, session: u32, bytes: &[u8]) {
        self.server.on_datagram(session, bytes);
    }

    /// Starts hosting (§10.2): up to `max_players` players (the host included), the edit and
    /// flight policies, and the host's device key as an op.
    pub fn host(
        &mut self,
        max_players: u16,
        edits: EditPolicy,
        flight: EditPolicy,
        host_key: [u8; 32],
    ) {
        self.server
            .set_hosting(max_players, edits, flight, host_key);
    }
    /// The host changes the world's game mode (ADR 0065): at once for everyone in it, saved with
    /// the world. False for a name not in `shared/modes/modes.json`.
    pub fn set_mode(&mut self, name: &str) -> bool {
        self.server.set_mode(name)
    }
    /// The host turns theater mode on or off for guests (THEATER_MODE.md §7): at once, saved
    /// with the world.
    pub fn set_theater_guests(&mut self, on: bool) {
        self.server.set_theater_guests(on);
    }
    /// Whether guests may use theater mode in this world.
    pub fn theater_guests(&self) -> bool {
        self.server.world_settings().theater_guests
    }
    /// The world's size (BIG_MAP.md M2b): a saved world's own, else the size it was created at.
    pub fn world_size(&self) -> dwell_protocol::world_size::WorldSize {
        self.server.world_settings().size
    }
    /// The host retunes the world's worldgen config (Chisel in the game, Phase 56 B7): the chunks
    /// within `radius` chunks of the local player generated again under `config`, their edits kept,
    /// the config saved with the world (`Server::retune_worldgen`). Returns each face's new map
    /// bytes, for the page's instances to install.
    pub fn retune_worldgen(&mut self, config: &str, radius: i32) -> Result<Vec<Vec<u8>>, String> {
        let center = self
            .server
            .player_of_session(LOCAL_SESSION)
            .and_then(|p| self.server.feet_of(p))
            .ok_or("no local player to tune around")?;
        let r = self.server.retune_worldgen(config, center, radius)?;
        Ok(r.maps)
    }
    /// The world's game mode's name.
    pub fn mode(&self) -> &'static str {
        self.server.world_settings().mode
    }
    /// Tells the guests the host paused or resumed.
    pub fn host_status(&mut self, state: HostState) {
        self.server.broadcast_host_status(state);
    }
    /// Stops hosting: guests get Reject(ServerClosing); the host keeps playing.
    pub fn close_guests(&mut self) {
        self.server
            .close_sessions("The host stopped hosting.", true);
    }

    /// Saves the world now (the page is closing). True if the save committed.
    pub fn save(&mut self) -> bool {
        if !self.persisted {
            return false;
        }
        let failed = self.server.save_stats().failed;
        self.server.save_now();
        self.server.flush_store();
        self.server.save_stats().failed == failed
    }

    /// Runs the simulation steps due for `elapsed_seconds` of real time; returns the tick.
    pub fn advance(&mut self, elapsed_seconds: f64) -> u32 {
        for _ in 0..self.fixed.advance(elapsed_seconds) {
            self.drive_carry();
            self.server.step();
        }
        self.server.tick()
    }

    /// Steps the server exactly `ticks` times whatever the wall clock (a cinematic take, the record
    /// skill's `render: "cinematic"`: the game moves 1 / fps a captured frame), with no catch-up cap;
    /// the real-time accumulator is left as it was. Returns the server's tick.
    pub fn step_ticks(&mut self, ticks: u32) -> u32 {
        for _ in 0..ticks {
            self.drive_carry();
            self.server.step();
        }
        self.server.tick()
    }

    pub fn take_outbox(&mut self) -> Vec<Outgoing> {
        self.server.take_outbox()
    }

    /// Puts a raft under the local player's feet, `lift_m` above them, stands the player on it
    /// and moves it at `speed` m/s toward `yaw_deg` (0 = +Z, 90 = +X) for `seconds`, at a held
    /// height (the bench's `carry` step: "carried by a moving body" bugs, docs/DEV_TOOLS.md). A
    /// carry already running is replaced (its raft stops where it is). False without a living
    /// local player.
    /// face-a-only: a dev rig; the raft's cells and the held height are face A's (+y up), and a
    /// player on face B is refused rather than carried upside down.
    pub fn carry_local_player(
        &mut self,
        speed: f64,
        yaw_deg: f64,
        seconds: f64,
        lift_m: f64,
    ) -> bool {
        let Some(p) = self.server.player_of_session(LOCAL_SESSION) else {
            return false;
        };
        let Some(feet) = self.server.feet_of(p) else {
            return false;
        };
        if dwell_world::FaceFrame::at_height(feet[1]) != dwell_world::FaceFrame::A
            || ![speed, yaw_deg, seconds, lift_m]
                .iter()
                .all(|v| v.is_finite())
        {
            return false;
        }
        let log = dwell_blocks::require("dwell:log[axis=y]");
        let cells: Vec<([i32; 3], u16)> = (0..CARRY_SIDE)
            .flat_map(|x| (0..CARRY_SIDE).map(move |z| ([x, 0, z], log)))
            .collect();
        let half = f64::from(CARRY_SIDE - 1) / 2.0;
        let top = feet[1] + lift_m.max(0.0);
        let cell_h = dwell_world::CELL_H;
        let y = top - cell_h / 2.0;
        let body = self
            .server
            .add_body(1, cells, [feet[0] - half, y, feet[2] - half]);
        let yaw = yaw_deg.to_radians();
        self.carry = Some(Carry {
            body,
            velocity: [speed * yaw.sin(), speed * yaw.cos()],
            lift: lift_m.max(0.0),
            ticks: (seconds.max(0.0) * f64::from(dwell_protocol::SIM_HZ)).round() as u32,
        });
        self.teleport_local_player([feet[0], top + 0.05, feet[2]])
    }

    /// Whether a carry is still moving its raft.
    pub fn carrying(&self) -> bool {
        self.carry.is_some_and(|c| c.ticks > 0)
    }

    /// Before a step: the carrying raft's velocity, flat and unturned, its height held.
    fn drive_carry(&mut self) {
        let Some(c) = &mut self.carry else { return };
        let moving = c.ticks > 0;
        c.ticks = c.ticks.saturating_sub(1);
        let (id, [vx, vz], lift) = (c.body, c.velocity, c.lift);
        let Some(h) = self.server.body_handle(id) else {
            self.carry = None;
            return;
        };
        let (world, physics, _) = self.server.sim();
        let at = physics.position(h);
        let hz = f64::from(dwell_protocol::SIM_HZ);
        // The highest filled cell under the raft and up to 3 m ahead of it, from 16 m above.
        let half = f64::from(CARRY_SIDE - 1) / 2.0;
        let speed = vx.hypot(vz).max(1e-9);
        let row = dwell_world::row_of_m(at.y);
        let mut ground = None;
        for ahead in [0.0, 1.5, 3.0] {
            for (ox, oz) in [
                (-half, -half),
                (half, -half),
                (-half, half),
                (half, half),
                (0.0, 0.0),
            ] {
                let x = (at.x + half + ox + vx / speed * ahead).floor() as i32;
                let z = (at.z + half + oz + vz / speed * ahead).floor() as i32;
                if let Some(top) = (row - 32..row + 32)
                    .rev()
                    .find(|&y| world.get_voxel(x, y, z) != dwell_blocks::AIR)
                {
                    ground = ground.max(Some(top));
                }
            }
        }
        let cell_h = dwell_world::CELL_H;
        let y = ground.map_or(at.y, |g| f64::from(g + 1) * cell_h + lift + cell_h / 2.0);
        // Back to the held height within a few ticks, against gravity's pull this step.
        let vy = (y - at.y) * hz / 4.0 + physics.gravity() / hz;
        let v = if moving { [vx, vy, vz] } else { [0.0, vy, 0.0] };
        physics.set_velocity(h, dwell_physics::DVec3::from_array(v));
        physics.set_angular_velocity(h, dwell_physics::DVec3::ZERO);
        physics.set_rotation(h, dwell_physics::DQuat::IDENTITY);
    }

    /// Gives the local player `count` of `item` (the bench's `give` step; dev tools): what didn't
    /// fit (all of it without a local player).
    pub fn give_local_player(&mut self, item: &str, count: u16) -> u16 {
        match self.server.player_of_session(LOCAL_SESSION) {
            Some(p) => self.server.give(p, item, count),
            None => count,
        }
    }

    /// Kills the local player (the bench's `die` step; dev tools).
    pub fn kill_local_player(&mut self) {
        if let Some(p) = self.server.player_of_session(LOCAL_SESSION) {
            self.server.kill_player(p);
        }
    }

    /// The scenes' dev tools (docs/THEATER_MODE.md §6.3, `dwell_sim::scene`), JSON back:
    /// `"build"` with a scene file's text builds it into this world (`Server::build_scene`) and
    /// keeps it for its events; `"sources"` gives a built scene's springs and sinks to the water
    /// again; `"event"` with an event's index runs it (`Server::scene_event`);
    /// `"status"` the water's figures (its chunks awake: the build's lake is still once none are);
    /// `"farfill"` with `[x, z, cells, rise]` (and `"b"` for face B: `[x, z, cells, rise, 1]`) fills
    /// the far cells within `cells` of the one under (x, z) to `rise` m over its ground (a pond the
    /// far water made while no one was near, to walk to; `Server::far_fill`).
    pub fn scene_dev(&mut self, op: &str, text: &str) -> String {
        let error = |e: String| serde_json::json!({ "error": e }).to_string();
        match op {
            "build" => match dwell_sim::scene::Scene::parse(text) {
                Ok(scene) => {
                    let out = self.server.build_scene(&scene);
                    self.scene = Some(scene);
                    out
                }
                Err(e) => error(e),
            },
            // A scene's springs and sinks given to the water again (its world opened again: they
            // aren't saved with it), without building it.
            "sources" => match dwell_sim::scene::Scene::parse(text) {
                Ok(scene) => {
                    serde_json::json!({ "sources": self.server.scene_sources(&scene) }).to_string()
                }
                Err(e) => error(e),
            },
            "event" => {
                let Some(scene) = &self.scene else {
                    return error("no scene built".into());
                };
                match text.trim().parse::<usize>() {
                    Ok(i) => self.server.scene_event(scene, i).unwrap_or_else(error),
                    Err(_) => error(format!("event {text:?} is not an index")),
                }
            }
            "farfill" => match serde_json::from_str::<Vec<f64>>(text) {
                Ok(v) if v.len() >= 4 => {
                    let b = v.get(4).is_some_and(|&b| b != 0.0);
                    self.server
                        .far_fill(b, v[0], v[1], v[2] as i32, v[3] as f32);
                    serde_json::json!({ "farfill": v }).to_string()
                }
                _ => error(format!("farfill wants [x, z, cells, rise]: {text:?}")),
            },
            "status" => {
                let (stats, _) = self.server.water_stats();
                serde_json::json!({
                    "scene": self.scene.as_ref().map(|s| s.name.clone()),
                    "awake": stats.last.awake,
                    "chunks": stats.last.chunks,
                    "waterS": stats.last.t,
                    "queue": stats.queue,
                    "tick": self.server.tick(),
                })
                .to_string()
            }
            // `body` {kind, at: [x, y, z] (its reference cell's centre), yaw (degrees about the
            // face's up), cells: [[x, y, z, "state name"], …] (its grid)}: a moving body, its id
            // back (recordings and tests: rafts and boats, docs/CANNONS.md; the copy-paste tooling
            // is to make these later).
            "body" => {
                let v: serde_json::Value = match serde_json::from_str(text) {
                    Ok(v) => v,
                    Err(e) => return error(e.to_string()),
                };
                let num = |p: &serde_json::Value| p.as_f64();
                let at: Vec<f64> = v["at"]
                    .as_array()
                    .map(|a| a.iter().filter_map(num).collect())
                    .unwrap_or_default();
                if at.len() != 3 {
                    return error("at: expected [x, y, z]".into());
                }
                let f = dwell_world::FaceFrame::at_height(at[1]);
                let mut cells = Vec::new();
                for c in v["cells"].as_array().into_iter().flatten() {
                    let Some(c) = c.as_array().filter(|c| c.len() == 4) else {
                        return error("cells: expected [x, y, z, \"state\"] each".into());
                    };
                    let o: Vec<i32> = c[..3]
                        .iter()
                        .filter_map(|n| n.as_i64())
                        .map(|n| n as i32)
                        .collect();
                    let name = c[3].as_str().unwrap_or("");
                    let Some(m) = dwell_blocks::state(name) else {
                        return error(format!("cells: no state {name:?}"));
                    };
                    if o.len() != 3 {
                        return error("cells: expected whole offsets".into());
                    }
                    cells.push(([o[0], o[1], o[2]], f.state(m)));
                }
                let up = dwell_physics::DVec3::from(f.vector([0.0, 1.0, 0.0]));
                let yaw = v["yaw"].as_f64().unwrap_or(0.0).to_radians();
                let turn = dwell_physics::DQuat::from_axis_angle(up, yaw);
                let kind = v["kind"].as_u64().unwrap_or(1) as u8;
                let id = self
                    .server
                    .add_body_turned(kind, cells, [at[0], at[1], at[2]], turn);
                serde_json::json!({ "id": id }).to_string()
            }
            // `bodies`: every moving body's id, kind, pose and cells (the dev tools: BUGS.md #208).
            "bodies" => self.server.bodies_report(),
            // `use` {body, cell: [x, y, z]}: the local player's Use of that body's block (a cannon
            // fires, a helm takes them), as a click on it would, wherever they stand.
            "use" => {
                let v: serde_json::Value = match serde_json::from_str(text) {
                    Ok(v) => v,
                    Err(e) => return error(e.to_string()),
                };
                let cell: Vec<i32> = v["cell"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|n| n.as_i64())
                            .map(|n| n as i32)
                            .collect()
                    })
                    .unwrap_or_default();
                let (Some(body), [x, y, z]) = (v["body"].as_u64(), cell.as_slice()) else {
                    return error("expected {body, cell: [x, y, z]}".into());
                };
                let used = self
                    .server
                    .use_body_cell(LOCAL_SESSION, body as u32, [*x, *y, *z]);
                serde_json::json!({ "used": used, "shots": self.server.shots_fired() }).to_string()
            }
            _ => error(format!("unknown scene op {op:?}")),
        }
    }

    /// Moves the local player's feet to world point `feet` (m), at rest (the dev tools' `goto`,
    /// docs/DEV_TOOLS.md): the server moves the body, the client's prediction snaps to it and the
    /// chunks stream around it. Only on the face the player is on (crossing has its own path,
    /// BIFACIAL_WORLD.md §6). False without a living local player or across the faces.
    /// The lava's dev tools (docs/DEV_TOOLS.md, VOLCANOES.md §6.3), JSON back: `"report"` the
    /// fields (`Server::lava_report`); `"rate"` [k] every vent's rate × k (a lake fills fast);
    /// `"vent"` [x, y, z, rateM3s, depthM] a lake vent at the world point (its face's), a
    /// 12-column field.
    pub fn lava_dev(&mut self, op: &str, args: &[f64]) -> String {
        match (op, args) {
            ("report", _) => self.server.lava_report(),
            ("rate", [k]) => format!(r#"{{"vents":{}}}"#, self.server.scale_lava_rate(*k as f32)),
            ("ventNear", [dx, dz, rate, depth]) => {
                // `ventNear` [dx, dz, rate, depth]: a vent `dx`, `dz` m off the local player's
                // feet, its bed looked for round their height.
                let Some(feet) = self
                    .server
                    .player_of_session(LOCAL_SESSION)
                    .and_then(|p| self.server.feet_of(p))
                else {
                    return r#"{"error":"no local player"}"#.into();
                };
                self.lava_dev(
                    "vent",
                    &[feet[0] + dx, feet[1], feet[2] + dz, *rate, *depth],
                )
            }
            ("vent", [x, y, z, rate, depth]) => {
                let f = dwell_world::FaceFrame::at_height(*y);
                let spot = dwell_sim::lava::VentSpot {
                    fluid: "dwell:lava".into(),
                    kind: dwell_sim::lava::VentKind::Lake,
                    rate_m3s: *rate as f32,
                    depth_m: *depth as f32,
                    radius: 12,
                };
                let row = f.row(dwell_world::row_of_m(*y));
                match self.server.place_lava_vent(
                    f,
                    [x.floor() as i32, z.floor() as i32],
                    row,
                    &spot,
                ) {
                    Ok(i) => format!(r#"{{"field":{i}}}"#),
                    Err(e) => format!(r#"{{"error":{e:?}}}"#),
                }
            }
            ("moonApproach", [margin, face]) => self.moon_approach(*margin, *face),
            ("moonLand", [face]) => self.moon_land(*face),
            ("sunLand", [face]) => self.grid_land("dwell:sun", *face),
            // Beside a river head, where its lava field runs (BUGS.md #146).
            ("sunLand", [face, river]) if *river != 0.0 => {
                self.grid_land_by_river("dwell:sun", *face)
            }
            ("sunLand", [face, _]) => self.grid_land("dwell:sun", *face),
            ("sunApproach", [margin, face]) => self.grid_approach("dwell:sun", *margin, *face),
            ("placeHome", [x, y, z]) => self.place_home([*x, *y, *z]),
            // `__dwell.teleport`, answered (BUGS.md #148: it failed silently).
            ("teleport", [x, y, z]) => match self.teleport_checked([*x, *y, *z]) {
                Ok(()) => serde_json::json!({ "at": [x, y, z] }).to_string(),
                Err(e) => serde_json::json!({ "error": e }).to_string(),
            },
            ("npcsFight", []) => {
                // Every NPC turns on the local player as if struck by it (its `npc.fight` rules
                // then block and strike back; DEV_TOOLS.md): a duel without the first blow.
                let Some(p) = self.server.player_of_session(LOCAL_SESSION) else {
                    return r#"{"error":"no local player"}"#.into();
                };
                let Some(feet) = self.server.feet_of(p) else {
                    return r#"{"error":"no local player"}"#.into();
                };
                let ids: Vec<u32> = self.server.creatures().iter().map(|c| c.id).collect();
                let cs = self.server.creatures_mut();
                let n = ids
                    .into_iter()
                    .filter(|&id| {
                        let on = cs.attacked(id, feet);
                        if on {
                            cs.set_foe_player(id, p);
                        }
                        on
                    })
                    .count();
                format!(r#"{{"fighting":{n}}}"#)
            }
            ("animalPose", [pose]) => {
                // Every near animal drawn in pose `pose` (CREATURE_POSES' index; -1: as it
                // idles), to judge a pose by eye (DEV_TOOLS.md).
                let p = (*pose >= 0.0 && *pose < dwell_protocol::CREATURE_POSES.len() as f64)
                    .then_some(*pose as u8);
                self.server.force_animal_pose(p);
                format!(r#"{{"pose":{p:?}}}"#)
            }
            ("animalsIgnorePlayers", [on]) => {
                // The near animals see no player (filming their idles up close; DEV_TOOLS.md).
                self.server.set_animals_ignore_players(*on != 0.0);
                format!(r#"{{"ignore":{}}}"#, *on != 0.0)
            }
            ("spawnHerd", [kind, size, offset]) => {
                // A herd (`kind` 0, deer) or a pack (1, wolves) of `size` put `offset` m along +x
                // from the local player, brought in by the near ecology (DEV_TOOLS.md).
                let Some(feet) = self
                    .server
                    .player_of_session(LOCAL_SESSION)
                    .and_then(|p| self.server.feet_of(p))
                else {
                    return r#"{"error":"no local player"}"#.into();
                };
                let species = if *kind >= 1.0 {
                    "dwell:wolf"
                } else {
                    "dwell:deer"
                };
                match self.server.spawn_group_dev(species, feet, *size, *offset) {
                    Ok(id) => format!(r#"{{"record":{id}}}"#),
                    Err(e) => format!(r#"{{"error":{e:?}}}"#),
                }
            }
            ("goToHerd", [kind, back]) => {
                // The finder (WORK_QUEUE item 46; DEV_TOOLS.md): the local player stood `back` m
                // short of the nearest far herd (`kind` 0, deer) or pack (1, wolves; -1 either)
                // on its face, on the generator's ground, so the group comes near.
                self.go_to_herd(*kind, *back)
            }
            ("spawnNpcs", [n, radius, variant]) => {
                // Not lava: the local server's dev ops share this channel. `n` villagers in a
                // ring `radius` m round the local player's feet (DEV_TOOLS.md).
                let Some(feet) = self
                    .server
                    .player_of_session(LOCAL_SESSION)
                    .and_then(|p| self.server.feet_of(p))
                else {
                    return r#"{"error":"no local player"}"#.into();
                };
                let ids = self.server.spawn_npcs_dev(
                    "dwell:villager",
                    feet,
                    (*n as usize).min(16),
                    *radius,
                    *variant as u32,
                );
                format!(r#"{{"ids":{ids:?}}}"#)
            }
            _ => format!(
                r#"{{"error":"unknown lava op {op:?} with {} args"}}"#,
                args.len()
            ),
        }
    }

    fn go_to_herd(&mut self, kind: f64, back: f64) -> String {
        let Some(feet) = self
            .server
            .player_of_session(LOCAL_SESSION)
            .and_then(|p| self.server.feet_of(p))
        else {
            return r#"{"error":"no local player"}"#.into();
        };
        let Some(snapshot) = self.server.ecology_message_from(Some(feet)) else {
            return r#"{"error":"the ecology is not running"}"#.into();
        };
        let species = match kind {
            k if k < 0.0 => None,
            k if k >= 1.0 => Some("dwell:wolf"),
            _ => Some("dwell:deer"),
        };
        let Some(h) = crate::far_herds::find(&snapshot, feet, species)
            .into_iter()
            .next()
        else {
            return "null".into();
        };
        let (version, seed) = {
            let c = self.server.config();
            (c.generator_version, c.world_seed)
        };
        let terrain = self
            .map
            .get_or_insert_with(|| dwell_worldgen::BifacialTerrain::for_generator(version, seed));
        let Some(terrain) = terrain else {
            return r#"{"error":"this world has no map (not the terrain generator)"}"#.into();
        };
        let f = dwell_world::FaceFrame::at_height(feet[1]);
        let local = f.point(feet);
        let (x, z) = crate::far_herds::approach((local[0], local[2]), (h.x, h.z), back.max(0.0));
        let c = terrain
            .local(f.face)
            .column_at(x.floor() as i32, z.floor() as i32);
        // Over the ground (and any water on it), a little up: the teleport stands it there.
        let water = c.water != dwell_worldgen::terrain::Water::None;
        let top = f64::from(if water {
            c.height.max(c.level)
        } else {
            c.height
        }) + 0.5;
        let at = f.point([x, top, z]);
        if !self.teleport_local_player(at) {
            return r#"{"error":"could not move the player"}"#.into();
        }
        format!(
            r#"{{"id":{},"species":{:?},"size":{:.1},"distance":{:.1},"at":[{:.1},{:.1},{:.1}]}}"#,
            h.id, h.species, h.size, h.distance, at[0], at[1], at[2]
        )
    }

    /// The bench's `flyTo: "moon"` (docs/DEV_TOOLS.md "The moon"): the local player, at home,
    /// placed `margin_m` outside the moon's capture sphere over its spawn on face `face` (1 A, −1
    /// B), moving with the moon, so a short real flight at it is captured (MOON_WORLD.md §7.3).
    /// JSON `{"at":[x,y,z],"grid":[x,y,z],"distance":m}` (world and moon-local), or `{"error":…}`.
    pub fn moon_approach(&mut self, margin_m: f64, face: f64) -> String {
        self.grid_approach("dwell:moon", margin_m, face)
    }

    /// [`Self::moon_approach`] for any grid by name (`dwell:sun`: `sunApproach`).
    pub fn grid_approach(&mut self, name: &str, margin_m: f64, face: f64) -> String {
        let Some(id) = self.local_player_id() else {
            return r#"{"error":"no local player"}"#.into();
        };
        if self.server.grid_state_of(id).is_some_and(|g| g.0 != 0) {
            return r#"{"error":"not at home: on another grid already"}"#.into();
        }
        let f = if face < 0.0 {
            dwell_world::FaceFrame::B
        } else {
            dwell_world::FaceFrame::A
        };
        let map = self.server.grids().travel_map();
        let seed = self.server.config().world_seed;
        let none = format!(r#"{{"error":"this world has no {name}"}}"#);
        let Some(local) = crate::moon_probe::grid_approach_point(&map, seed, name, f, margin_m)
        else {
            return none;
        };
        let Some(&(index, ..)) = map.grids.iter().find(|g| g.1.name == name) else {
            return none;
        };
        let t = f64::from(self.server.tick()) / f64::from(dwell_protocol::SIM_HZ);
        let (at, v) = map.frame(index, t).release(local, [0.0; 3]);
        if !self.server.place_on_grid(id, at, v) {
            return r#"{"error":"could not move the player"}"#.into();
        }
        let c = dwell_sim::travel::GRID_CENTRE;
        let d = [0, 1, 2].map(|k| local[k] - c[k]);
        serde_json::json!({
            "at": at,
            "grid": local,
            "distance": (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(),
        })
        .to_string()
    }

    /// The bench's `moonLand` (docs/DEV_TOOLS.md "The moon"): a dev teleport onto the moon, no
    /// flight (owner, 2026-11-13: "We should just teleport to the moon to see if ground draws").
    /// The local player, at home, is put 1.5 m over the moon's spawn on face `face` (1 A, −1 B),
    /// carried onto the moon at once (flying or not), so it stands on the moon's ground. JSON `{"at":[x,y,z],"grid":[x,y,z]}` (world and moon-local),
    /// or `{"error":…}`.
    pub fn moon_land(&mut self, face: f64) -> String {
        self.grid_land("dwell:moon", face)
    }

    /// [`Self::moon_land`] for any grid by name (`dwell:sun`: the bench's `sunLand`, SUN_WORLD.md:
    /// 1.5 m over its stand point, dry crust away from lava).
    pub fn grid_land(&mut self, name: &str, face: f64) -> String {
        self.grid_land_at(name, face, false)
    }

    /// [`Self::grid_land`] beside the river head nearest the grid's stand point, on dry ground
    /// (`moon_probe::grid_river_bank_point`): the bench's `sunLand` with `river`, where the head's
    /// lava field is placed and runs (BUGS.md #146: from the stand point, 390 m from the nearest
    /// head on seed 7, none ran).
    pub fn grid_land_by_river(&mut self, name: &str, face: f64) -> String {
        self.grid_land_at(name, face, true)
    }

    fn grid_land_at(&mut self, name: &str, face: f64, river: bool) -> String {
        let Some(id) = self.local_player_id() else {
            return r#"{"error":"no local player"}"#.into();
        };
        if self.server.grid_state_of(id).is_some_and(|g| g.0 != 0) {
            return r#"{"error":"not at home: on another grid already"}"#.into();
        }
        let f = if face < 0.0 {
            dwell_world::FaceFrame::B
        } else {
            dwell_world::FaceFrame::A
        };
        let map = self.server.grids().travel_map();
        let seed = self.server.config().world_seed;
        let landing = if river {
            crate::moon_probe::grid_river_bank_point(seed, name, f, 1.5)
        } else {
            crate::moon_probe::grid_landing_point(&map, seed, name, f, 1.5)
        };
        let (Some(local), Some(&(index, ..))) =
            (landing, map.grids.iter().find(|g| g.1.name == name))
        else {
            return if river {
                format!(r#"{{"error":"no river head with a dry bank by {name}'s stand point"}}"#)
            } else {
                format!(r#"{{"error":"this world has no {name}"}}"#)
            };
        };
        let t = f64::from(self.server.tick()) / f64::from(dwell_protocol::SIM_HZ);
        let (at, _) = map.frame(index, t).release(local, [0.0; 3]);
        // Carried onto the grid here, not left to the tick's capture, which takes only fliers
        // (BUGS.md #147: from a fresh spawn the player stayed at home, out in space).
        if !self.server.carry_onto_grid(id, index, local, [0.0; 3]) {
            return format!(r#"{{"error":"could not move the player onto {name}"}}"#);
        }
        serde_json::json!({ "at": at, "grid": local }).to_string()
    }

    /// The local player, at home, stood with its feet at `feet` (world m, either face), at rest:
    /// the bench's way back to where a trip started (`flyTo: "home"`). JSON `{"at":…}` or an error.
    pub fn place_home(&mut self, feet: [f64; 3]) -> String {
        let Some(id) = self.local_player_id() else {
            return r#"{"error":"no local player"}"#.into();
        };
        if self.server.grid_state_of(id).is_some_and(|g| g.0 != 0) {
            return r#"{"error":"not at home"}"#.into();
        }
        let Some(h) = self
            .server
            .player_of_session(LOCAL_SESSION)
            .and_then(|p| self.server.player_handle_of(p))
        else {
            return r#"{"error":"no local player"}"#.into();
        };
        if !feet.iter().all(|v| v.is_finite()) {
            return r#"{"error":"feet must be finite"}"#.into();
        }
        let f = dwell_world::FaceFrame::at_height(feet[1]);
        let half = {
            let (_, _, players) = self.server.sim();
            f64::from(players.half_height(h))
        };
        let centre = [feet[0], f.y(f.y(feet[1]) + half), feet[2]];
        if !self.server.place_on_grid(id, centre, [0.0; 3]) {
            return r#"{"error":"could not move the player"}"#.into();
        }
        serde_json::json!({ "at": feet }).to_string()
    }

    fn local_player_id(&self) -> Option<u16> {
        self.server.player_of_session(LOCAL_SESSION)
    }

    pub fn teleport_local_player(&mut self, feet: [f64; 3]) -> bool {
        self.teleport_checked(feet).is_ok()
    }

    /// [`Self::teleport_local_player`], saying why when it can't (the dev tools' `teleport`,
    /// BUGS.md #148: a point far outside the disc was taken, the player left past the rim where
    /// no world streams, and nothing said so). Refused: no local player at home, feet not finite,
    /// a point on the other face (a teleport keeps the face), or one past the disc's rim.
    pub fn teleport_checked(&mut self, feet: [f64; 3]) -> Result<(), String> {
        if !feet.iter().all(|v| v.is_finite()) {
            return Err("feet must be finite".into());
        }
        let Some(p) = self.server.player_of_session(LOCAL_SESSION) else {
            return Err("no local player".into());
        };
        let (Some(h), Some(now)) = (self.server.player_handle_of(p), self.server.feet_of(p)) else {
            return Err("no local player at home (on another grid?)".into());
        };
        let f = dwell_world::FaceFrame::at_height(feet[1]);
        if dwell_world::FaceFrame::at_height(now[1]) != f {
            return Err(format!(
                "y {:.1} is on face {}, the player on face {} (a teleport keeps the face)",
                feet[1],
                if f.is_b() { "B" } else { "A" },
                if f.is_b() { "A" } else { "B" },
            ));
        }
        let rim = dwell_world::WorldBounds::of(self.server.config().world_size).radius() as f64;
        let out = feet[0].hypot(feet[2]);
        if out > rim {
            return Err(format!(
                "({:.0}, {:.0}) is {out:.0} m from the disc's centre, past its rim ({rim:.0} m): no world there",
                feet[0], feet[2]
            ));
        }
        let (_, physics, players) = self.server.sim();
        let half = f64::from(players.half_height(h));
        let centre = [feet[0], f.y(f.y(feet[1]) + half), feet[2]];
        players.teleport(
            physics,
            h,
            dwell_physics::DVec3::from_array(centre),
            dwell_physics::Vec3::ZERO,
        );
        Ok(())
    }

    /// The camera clearance check (THEATER_MODE.md §6.2, `camera_clearance`) against this world's
    /// voxels, its chunks loaded or generated as needed: per eye (`[x, y, z, …]`, m) its code (1 within
    /// `radius_m` of a solid, 0 clear) and, for a solid one, the rise (m, along its face's up, in
    /// `lift_step_m` steps up to `lift_max_m`) that clears it, NaN otherwise or when none does.
    pub fn camera_clearance(
        &mut self,
        eyes: &[f64],
        radius_m: f64,
        lift_step_m: f64,
        lift_max_m: f64,
    ) -> (Vec<i8>, Vec<f64>) {
        use crate::camera_clearance::{Clearance, lift, probe};
        let world = self.server.world();
        let mut read = |c: [i32; 3]| Some(world.get_voxel(c[0], c[1], c[2]));
        let mut codes = Vec::with_capacity(eyes.len() / 3);
        let mut lifts = Vec::with_capacity(eyes.len() / 3);
        for p in eyes.chunks_exact(3) {
            let p = [p[0], p[1], p[2]];
            let c = probe(&mut read, p, radius_m);
            codes.push(c.code());
            lifts.push(if c == Clearance::Solid {
                lift(&mut read, p, radius_m, lift_step_m, lift_max_m).unwrap_or(f64::NAN)
            } else {
                f64::NAN
            });
        }
        (codes, lifts)
    }

    /// The nearest water of `kind` (`water` any, `sea`, `river`, `lake`) on the world map (the
    /// generator's columns, loaded or not) from world point `from` (m), within `radius_m`, on
    /// `face` (None: `from`'s), at least `min_depth_m` deep (the map's level over its ground; a
    /// sea's first column off the beach is a few centimetres): JSON `{"at":[x,y,z],"kind","face","ground","distance"}` with `at`
    /// its column's centre at the water's level (world m), or `null`; an unknown kind is an error
    /// (`{"error":…}`). For the dev tools' `goto` (docs/DEV_TOOLS.md): a coarse search to move the
    /// player near, then a search of the cells (`find`).
    pub fn find_on_map(
        &mut self,
        kind: &str,
        from: [f64; 3],
        radius_m: f64,
        face: Option<dwell_world::FaceFrame>,
        min_depth_m: f64,
    ) -> String {
        use dwell_worldgen::terrain::Water;
        let want: &[Water] = match kind {
            "water" => &[Water::Sea, Water::River, Water::Lake],
            "sea" => &[Water::Sea],
            "river" => &[Water::River],
            "lake" => &[Water::Lake],
            _ => {
                return format!(
                    "{{\"error\":\"unknown water kind {kind:?} (water, sea, river or lake)\"}}"
                );
            }
        };
        let (version, seed) = {
            let c = self.server.config();
            (c.generator_version, c.world_seed)
        };
        let terrain = self
            .map
            .get_or_insert_with(|| dwell_worldgen::BifacialTerrain::for_generator(version, seed));
        let Some(terrain) = terrain else {
            return "{\"error\":\"this world has no map (not the terrain generator)\"}".into();
        };
        let f = face.unwrap_or_else(|| dwell_world::FaceFrame::at_height(from[1]));
        let local = terrain.local(f.face);
        let hit = crate::find::nearest_column([from[0], from[2]], radius_m, |x, z| {
            let c = local.column_at(x, z);
            (!c.outside && want.contains(&c.water) && f64::from(c.level - c.height) >= min_depth_m)
                .then_some(c)
        });
        let Some(([x, z], c)) = hit else {
            return "null".into();
        };
        let name = match c.water {
            Water::Sea => "sea",
            Water::River => "river",
            Water::Lake => "lake",
            Water::None => "none",
        };
        let (cx, cz) = (f64::from(x) + 0.5, f64::from(z) + 0.5);
        let distance = (cx - from[0]).hypot(cz - from[2]);
        format!(
            "{{\"at\":[{cx},{},{cz}],\"kind\":\"{name}\",\"face\":\"{}\",\"ground\":{},\"distance\":{distance:.1}}}",
            f.y(f64::from(c.level)),
            if f.is_b() { "b" } else { "a" },
            f.y(f64::from(c.height)),
        )
    }

    /// The respawn preload (ARCHITECTURE.md §6.3) on (its radius from `shared/look/loading.json`)
    /// or off (`?respawnPreload=off`, the bench's comparison).
    pub fn set_respawn_preload(&mut self, on: bool) {
        self.server
            .set_respawn_preload(dwell_sim::server::RESPAWN_PRELOAD_RADIUS_CHUNKS.filter(|_| on));
    }

    /// The water near cell `at` as the local server has it (a diagnostic, `Water::report`), with
    /// the last block edits (`edits`, `Server::edit_log_json`) so a dump can be replayed.
    /// None while a remote water's report is on its way (`take_water_report`).
    pub fn water_report(&mut self, at: [i32; 3], radius: i32) -> Option<String> {
        let water = self.server.water_report(at, radius)?;
        Some(self.with_edits(water))
    }

    /// A remote water's report come back (with the edits, as `water_report`).
    pub fn take_water_report(&mut self) -> Option<String> {
        let water = self.server.take_water_report()?;
        Some(self.with_edits(water))
    }

    fn with_edits(&self, water: String) -> String {
        let edits = self.server.edit_log_json();
        match water.strip_suffix('}') {
            Some(body) => format!("{body},\"edits\":{edits}}}"),
            None => water,
        }
    }

    pub fn server(&mut self) -> &mut Server {
        &mut self.server
    }
}

/// Encodes an outbox for a worker message: count, then per message session (u32), kind (u8:
/// 0 reliable, 1 datagram, 2 close), channel (u8) and length-prefixed bytes (all little-endian).
pub fn encode_outbox(out: &[Outgoing]) -> Vec<u8> {
    let mut b = (out.len() as u32).to_le_bytes().to_vec();
    for o in out {
        let (kind, channel) = match o.kind {
            OutKind::Reliable(c) => (0u8, c as u8),
            OutKind::Datagram => (1, 0),
            OutKind::Close => (2, 0),
        };
        b.extend_from_slice(&o.session.to_le_bytes());
        b.extend_from_slice(&[kind, channel]);
        b.extend_from_slice(&(o.bytes.len() as u32).to_le_bytes());
        b.extend_from_slice(&o.bytes);
    }
    b
}

/// The app version that last saved a world file (its bytes), or None (not a world file, no meta).
pub fn world_file_version(bytes: Vec<u8>) -> Option<String> {
    let db = WorldDb::open_backend(dwell_storage::BytesFile::new(bytes)).ok()?;
    db.load_meta().map(|m| m.app_version_last)
}

/// A world file's bytes rewritten to say `version` last saved it (debug tools and the e2e suite: a
/// world "saved by another version", RELEASES.md §6). Errors when the bytes are not a world file.
pub fn with_world_file_version(bytes: Vec<u8>, version: &str) -> Result<Vec<u8>, String> {
    let file = dwell_storage::BytesFile::new(bytes);
    let db = WorldDb::open_backend(file.clone())?;
    if db.load_meta().is_none() {
        return Err("not a saved world (no meta)".into());
    }
    db.set_app_version_last(version)?;
    drop(db);
    Ok(file.bytes())
}

/// Wall-clock budget hint for hosts that cannot measure time (see dwell_sim::clock).
pub const TICK_BUDGET: Duration = Duration::from_millis(4);

/// How far south of a town site's centre the dev link `?spawn=town` stands the player (m): outside
/// the hamlet's wall, looking north at it.
pub const TOWN_SPAWN_BACK_M: f64 = 24.0;

/// The face a dev town spawn key names: `town` face A, `town-b` face B (docs/DEV_TOOLS.md).
pub fn town_spawn_face(key: &str) -> Option<dwell_world::Face> {
    match key {
        "town" => Some(dwell_world::Face::A),
        "town-b" => Some(dwell_world::Face::B),
        _ => None,
    }
}

/// The dev link `?spawn=town`: the world's spawn by the town site nearest the face's spawn
/// ([`TOWN_SPAWN_BACK_M`] south of it, so a player there founds it) and the player starting there.
/// False (the config as it was) for a world without towns.
pub fn spawn_by_town(c: &mut ServerConfig, face: dwell_world::Face) -> bool {
    let Some([x, y, z]) = dwell_worldgen::town_spawn_for_sized(
        c.generator_version,
        c.world_seed,
        c.world_size,
        face,
        TOWN_SPAWN_BACK_M,
    ) else {
        return false;
    };
    // The local player (player 1) lands on the point itself: its spawn spread taken back.
    let [dx, dz] = dwell_sim::server::spawn_spread(1);
    c.spawn = Some([x - dx, y, z - dz]);
    c.join_at_spawn = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    dwell_world::both_faces!(
        fn the_town_link_spawns_by_a_town_site(f: FaceFrame) {
            let key = if f.is_b() { "town-b" } else { "town" };
            let face = town_spawn_face(key).expect("a town key");
            assert_eq!(face, f.face);
            let mut c = ServerConfig {
                world_seed: 0,
                generator_version: dwell_world::GENERATOR_TERRAIN,
                ..ServerConfig::default()
            };
            assert!(spawn_by_town(&mut c, face));
            let spawn = c.spawn.expect("a spawn");
            assert_eq!(dwell_world::FaceFrame::at_height(spawn[1]), f);
            assert!(c.join_at_spawn);
            // The flat world has no towns: the config is left as it was.
            let mut flat = ServerConfig {
                generator_version: dwell_world::GENERATOR_FLAT,
                ..ServerConfig::default()
            };
            assert!(!spawn_by_town(&mut flat, face));
            assert!(flat.spawn.is_none());
            assert_eq!(town_spawn_face("moon"), None);
        }
    );

    use dwell_protocol::*;
    use dwell_sim::entropy::SeededEntropy;
    use ed25519_dalek::{Signer, SigningKey};

    /// A world "file" that outlives the core using it.
    type SharedBytes = dwell_storage::BytesFile;

    fn join(core: &mut LocalCore) -> u16 {
        let key = SigningKey::from_bytes(&[3; 32]);
        let public_key = key.verifying_key().to_bytes();
        core.connected(LOCAL_SESSION, TransportKind::Loopback, [0; 32]);
        let hello = ClientHello {
            protocol_version: PROTOCOL_VERSION,
            client_version: "t".into(),
            public_key,
            display_name: "Me".into(),
        };
        core.reliable(
            LOCAL_SESSION,
            Channel::Control,
            &Message::ClientHello(hello).encode(),
        );
        let nonce = core
            .take_outbox()
            .iter()
            .find_map(|o| match Message::decode(&o.bytes) {
                Some(Message::Challenge(n)) => Some(n),
                _ => None,
            });
        let sig = key
            .sign(&auth_transcript(
                &nonce.expect("challenge"),
                &[0; 32],
                &public_key,
            ))
            .to_bytes();
        core.reliable(
            LOCAL_SESSION,
            Channel::Control,
            &Message::ClientAuth(sig).encode(),
        );
        core.take_outbox()
            .iter()
            .find_map(|o| match Message::decode(&o.bytes) {
                Some(Message::Welcome(w)) => Some(w.player_id),
                _ => None,
            })
            .expect("welcome")
    }

    #[test]
    fn the_games_worlds_start_with_the_owners_systems_off() {
        // face-a-only: config only. Owner, 2026-11-30: "I want those systems disabled by default
        // for now, not to have to pass parameters in."
        let mut c = ServerConfig::default();
        game_off(&mut c, None);
        for name in ["lava", "trees", "grass", "ecology", "creatures", "builders"] {
            assert!(c.off.iter().any(|o| o == name), "{name} on");
        }
        // The page's `?off=` replaces the default: `none` all on, a list just those.
        game_off(&mut c, Some("none"));
        assert!(c.off.is_empty());
        game_off(&mut c, Some("lava, wings,trees"));
        assert_eq!(c.off, ["lava", "trees"]);
    }

    #[test]
    fn a_local_world_starts_admits_its_player_and_steps_in_real_time() {
        let mut core = LocalCore::create(
            0,
            dwell_world::GENERATOR_FLAT,
            None::<SharedBytes>,
            Box::new(SeededEntropy(1)),
        )
        .unwrap();
        assert!(!core.persisted);
        assert_eq!(join(&mut core), 1);
        // The worker advances every few milliseconds; a long gap is capped at 8 steps.
        let tick = (0..30).map(|_| core.advance(1.0 / 60.0)).last().unwrap();
        assert_eq!(tick, 30);
        assert_eq!(core.advance(10.0), 38);
        let out = core.take_outbox();
        assert!(
            out.iter().any(|o| o.kind == OutKind::Datagram),
            "snapshots flow"
        );
        // The outbox encoding round-trips its header.
        let bytes = encode_outbox(&out);
        assert_eq!(
            u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize,
            out.len()
        );
    }

    #[test]
    fn a_stepped_world_runs_exactly_the_ticks_asked_for_with_no_cap() {
        let mut core = LocalCore::create(
            0,
            dwell_world::GENERATOR_FLAT,
            None::<SharedBytes>,
            Box::new(SeededEntropy(1)),
        )
        .unwrap();
        assert_eq!(join(&mut core), 1);
        let t0 = core.step_ticks(0);
        // A cinematic take at 30 fps: 2 ticks a frame for 900 frames (30 s), however long each took.
        let mut t = t0;
        for _ in 0..900 {
            t = core.step_ticks(2);
        }
        assert_eq!(t - t0, 1800);
        // No catch-up cap (real time's `advance` caps a call at 8 steps).
        assert_eq!(core.step_ticks(40) - t, 40);
    }

    #[test]
    fn a_local_world_autosaves_every_few_seconds() {
        // Local mode saves often (a browser tab can close at any moment): within 6 s of play.
        let file = SharedBytes::default();
        let mut core = LocalCore::create(
            1,
            dwell_world::GENERATOR_FLAT,
            Some(file),
            Box::new(SeededEntropy(1)),
        )
        .unwrap();
        join(&mut core);
        let before = core.server().save_stats().saves;
        for _ in 0..6 * 60 {
            core.advance(1.0 / 60.0);
        }
        assert!(
            core.server().save_stats().saves > before,
            "no autosave within 6 s"
        );
    }

    #[test]
    fn a_world_files_version_is_read_and_rewritten_through_its_format() {
        let file = SharedBytes::default();
        let mut core = LocalCore::create(
            1,
            dwell_world::GENERATOR_FLAT,
            Some(file.clone()),
            Box::new(SeededEntropy(1)),
        )
        .unwrap();
        join(&mut core);
        core.advance(0.1);
        assert!(core.save());
        drop(core);
        assert_eq!(
            world_file_version(file.bytes()).as_deref(),
            Some(APP_VERSION)
        );
        let rewritten = with_world_file_version(file.bytes(), "9.9.9").unwrap();
        assert_eq!(
            world_file_version(rewritten.clone()).as_deref(),
            Some("9.9.9")
        );
        let refused = LocalCore::create(
            1,
            dwell_world::GENERATOR_FLAT,
            Some(SharedBytes::new(rewritten)),
            Box::new(SeededEntropy(1)),
        );
        assert!(matches!(refused, Err(LocalError::VersionLocked(m)) if m.contains("9.9.9")));
        // Bytes that are not a world file are refused, not rewritten.
        assert!(with_world_file_version(vec![0; 64], "9.9.9").is_err());
        assert_eq!(world_file_version(Vec::new()), None);
    }

    #[test]
    fn an_edited_world_survives_a_restart_and_another_line_is_refused() {
        let file = SharedBytes::default();
        let mut core = LocalCore::create(
            42,
            dwell_world::GENERATOR_FLAT,
            Some(file.clone()),
            Box::new(SeededEntropy(1)),
        )
        .unwrap();
        assert!(core.persisted);
        join(&mut core);
        core.advance(0.2);
        core.server()
            .world()
            .set_voxel(3, 5, 3, dwell_blocks::require("dwell:stone"));
        assert!(core.save());
        drop(core);
        // Reopened with other arguments: the saved seed wins.
        let mut again = LocalCore::create(
            7,
            dwell_world::GENERATOR_FLAT,
            Some(file.clone()),
            Box::new(SeededEntropy(2)),
        )
        .unwrap();
        assert_eq!(again.server().config().world_seed, 42);
        drop(again);
        // A world last saved by another compatibility line is refused, naming the version.
        let db = WorldDb::open_backend(file.clone()).unwrap();
        let mut meta = db.load_meta().unwrap();
        meta.app_version_last = "99.0.0".into();
        db.save(&dwell_storage::SaveBatch {
            meta: Some(meta),
            ..Default::default()
        })
        .unwrap();
        drop(db);
        let refused = LocalCore::create(
            42,
            dwell_world::GENERATOR_FLAT,
            Some(file),
            Box::new(SeededEntropy(3)),
        );
        assert!(matches!(refused, Err(LocalError::VersionLocked(m)) if m.contains("99.0.0")));
    }

    #[test]
    fn hosting_raises_the_player_limit_and_closing_keeps_the_host() {
        let mut core = LocalCore::create(
            0,
            dwell_world::GENERATOR_FLAT,
            None::<SharedBytes>,
            Box::new(SeededEntropy(1)),
        )
        .unwrap();
        join(&mut core);
        core.host(4, EditPolicy::Everyone, EditPolicy::Ops, [3; 32]);
        assert_eq!(core.server().config().max_players, 4);
        core.close_guests();
        assert_eq!(core.server().joined_players(), 1, "the loopback host stays");
    }
}
