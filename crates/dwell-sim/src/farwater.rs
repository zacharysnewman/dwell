//! The far water (docs/proposals/SPRING_RIVERS.md §10): one face's water over the whole disc on
//! big cells (32 m: one column of terrain chunks), by the same law as `watergrid.rs`
//! ([`face_flow`]), stored in tiles of [`T`] × [`T`] cells made only where water has been, so dry
//! country costs neither time nor memory. A tile's ground is sampled when it is made.
//!
//! Cells are addressed by face-local cell coordinates (`cx`, `cz`): cell (cx, cz) covers x in
//! `[cx·cell, (cx + 1)·cell)` and z likewise. Ground at or below `sea` is the sea: water reaching it
//! is taken (the sea is a held level). Ground at [`WALL`] or above (outside the disc) is a wall.

use std::collections::HashMap;

use dwell_world::Face;
use dwell_worldgen::TerrainGenerator;
use dwell_worldgen::worldmap::{NO_LAKE, RiverEnd, WorldMap};

use crate::watergrid::{Params, face_flow};

/// Cells a tile side.
pub const T: usize = 32;
const TA: usize = T * T;
/// The far water's part of the water record.
pub const FAR_MAGIC: &[u8; 4] = b"FARW";
/// The measured grounds' record, after both faces' (`FarWater::save`; older records end before it).
pub const FAR_GROUND_MAGIC: &[u8; 4] = b"FARG";
/// Ground at or above this is a wall (outside the world's disc).
pub const WALL: f32 = 1.0e4;

/// A tile: its cells' ground, depth and the discharges across their +x and +z faces.
struct Tile {
    ground: Box<[f32; TA]>,
    depth: Box<[f32; TA]>,
    qx: Box<[f32; TA]>,
    qz: Box<[f32; TA]>,
    /// Covered by loaded world (the near water's).
    cov: Box<[bool; TA]>,
    /// The cells' measured sills (`FarGrid::set_measured`: crossing x, crossing z; −∞ for none),
    /// only in a tile that has one.
    sill: Option<Box<[[f32; 2]; TA]>>,
    wet: bool,
    /// Asleep (SPRING_RIVERS.md §12, the near water's rule): its depths and inner flows frozen; what
    /// its edges toward awake tiles and its springs bring it is kept in `debt` (m³) and spread over
    /// it when it wakes. `win` and `calm_t`: the calm window's depths and length (s).
    asleep: bool,
    debt: f64,
    win: Box<[f32; TA]>,
    calm_t: f32,
}

/// The ground of a face's far cell (cx, cz): its surface (m, face-local), `WALL` outside.
pub type GroundFn = Box<dyn Fn(i64, i64) -> f32 + Send + Sync>;

/// A land tile's weather state (LIVING_WORLD.md release 1): per cell the soil's water and the
/// snowpack's (m of water), the water the ground holds before rain runs off (m) and its
/// temperature (°C; `NO_LAND` for sea and walls). Made the first time rain falls on its tile.
struct LandTile {
    soil: Box<[f32; TA]>,
    snow: Box<[f32; TA]>,
    cap: Box<[f32; TA]>,
    celsius: Box<[i8; TA]>,
}

/// A cell's temperature where it isn't land.
const NO_LAND: i8 = i8::MIN;

/// What rain falls at a point (face-local x, z m) at the storms' clock (s): m of water a second.
pub type PrecipFn = Box<dyn Fn(f64, f64, f64) -> f64 + Send + Sync>;
/// A land cell's (cx, cz) soil capacity (m) and temperature (°C), or None for sea and walls.
pub type LandFn = Box<dyn Fn(i64, i64) -> Option<(f32, f32)> + Send + Sync>;

/// A face's weather (LIVING_WORLD.md release 1, `shared/weather/weather.json`): rain and snow from
/// the storms over its land tiles, soaking into the soil, melting and drying, the excess running off
/// into the far water (or, on covered cells, handed to the near water). Pure data and rules.
pub struct Weather {
    precip: PrecipFn,
    land_of: LandFn,
    /// The tiles with any land (found at the world's start).
    land: Vec<(i64, i64)>,
    tiles: HashMap<(i64, i64), Box<LandTile>>,
    /// Water seconds run, and owed to the next weather step.
    pub clock: f64,
    owed: f64,
    /// m³ fallen as rain and snow, evaporated from the soil, and run off (into the far water or
    /// handed to the near).
    pub fallen: f64,
    pub evaporated: f64,
    pub run_off: f64,
    /// Run-off on covered cells, for the near water: (cell, m³).
    pub near: Vec<((i64, i64), f64)>,
    /// Each land tile's rate at its last step (m/s of water; debug water, docs/WATER_DEBUG.md).
    pub rates: HashMap<(i64, i64), f64>,
}

impl Weather {
    pub fn new(precip: PrecipFn, land_of: LandFn) -> Self {
        Self {
            precip,
            land_of,
            land: Vec::new(),
            tiles: HashMap::new(),
            clock: 0.0,
            owed: 0.0,
            fallen: 0.0,
            evaporated: 0.0,
            run_off: 0.0,
            near: Vec::new(),
            rates: HashMap::new(),
        }
    }

    /// The water held in soil and snow (m³).
    pub fn held(&self, area: f64) -> f64 {
        self.tiles
            .values()
            .map(|t| {
                (0..TA)
                    .filter(|&l| t.celsius[l] != NO_LAND)
                    .map(|l| f64::from(t.soil[l]) + f64::from(t.snow[l]))
                    .sum::<f64>()
                    * area
            })
            .sum()
    }

    /// Land tile `k`, made (its capacity and temperature from the terrain) if new.
    fn made(&mut self, k: (i64, i64)) -> &mut LandTile {
        if !self.tiles.contains_key(&k) {
            let (x0, z0) = (k.0 * T as i64, k.1 * T as i64);
            let mut tile = LandTile {
                soil: Box::new([0.0; TA]),
                snow: Box::new([0.0; TA]),
                cap: Box::new([0.0; TA]),
                celsius: Box::new([NO_LAND; TA]),
            };
            for l in 0..TA {
                if let Some((cap, c)) = (self.land_of)(x0 + (l % T) as i64, z0 + (l / T) as i64) {
                    tile.cap[l] = cap;
                    tile.celsius[l] = c.round().clamp(-127.0, 127.0) as i8;
                }
            }
            self.tiles.insert(k, Box::new(tile));
        }
        self.tiles.get_mut(&k).expect("made above")
    }

    /// Land tiles made so far.
    pub fn tiles(&self) -> usize {
        self.tiles.len()
    }

    /// The rate (m/s of water) on cell (cx, cz) at its tile's last step, and its temperature (°C;
    /// None for sea and walls), for debug water.
    pub fn rate_at(&self, cx: i64, cz: i64) -> (f64, Option<f32>) {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        let rate = self.rates.get(&(tx, tz)).copied().unwrap_or(0.0);
        let celsius = match self.tiles.get(&(tx, tz)) {
            Some(t) => {
                let c = t.celsius[z * T + x];
                (c != NO_LAND).then_some(f32::from(c))
            }
            None => (self.land_of)(cx, cz).map(|(_, c)| c),
        };
        (rate, celsius)
    }

    /// A cell's soil water, snow (m) and capacity, if its land tile is made.
    pub fn cell(&self, cx: i64, cz: i64) -> Option<(f32, f32, f32)> {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        let t = self.tiles.get(&(tx, tz))?;
        let l = z * T + x;
        Some((t.soil[l], t.snow[l], t.cap[l]))
    }
}

/// A step's working arrays for one active tile: its new flows and the scale on what it sends
/// (`FarGrid::step`), kept in a pool the size of the most tiles active at once, not in every tile.
struct Scratch {
    nqx: Box<[f32; TA]>,
    nqz: Box<[f32; TA]>,
    scale: Box<[f32; TA]>,
}

/// One face's far water.
pub struct FarGrid {
    pub params: Params,
    /// The sea's level (m, face-local): ground at or below it takes the water.
    pub sea: f32,
    tiles: Vec<Tile>,
    /// Cells whose sills the loaded blocks raised past the seed's ground (a dam; `set_measured`:
    /// crossing x, crossing z, −∞ for none), kept and saved: a tile made again takes them.
    measured: HashMap<(i64, i64), [f32; 2]>,
    index: HashMap<(i64, i64), usize>,
    ground_of: GroundFn,
    /// Springs: (cx, cz) and m³/s.
    pub springs: Vec<((i64, i64), f32)>,
    /// m³ brought in by springs and taken by the sea so far.
    pub brought: f64,
    pub taken: f64,
    /// Sleep: a tile whose cells all moved less than `sleep_band` m over `calm_s` s sleeps; it
    /// wakes when its debt would move a cell `wake_band` m (`calm_s` infinite: never sleeps).
    pub sleep_band: f32,
    pub calm_s: f32,
    pub wake_band: f32,
    /// The face's weather, when it has one.
    pub weather: Option<Weather>,
    /// The step's working arrays, one per active tile (`slot`: each tile's, `u32::MAX` when not
    /// active this step).
    scratch: Vec<Scratch>,
    slot: Vec<u32>,
}

fn split(c: i64) -> (i64, usize) {
    (c.div_euclid(T as i64), c.rem_euclid(T as i64) as usize)
}

impl FarGrid {
    pub fn new(cell: f32, sea: f32, ground_of: GroundFn) -> Self {
        Self {
            params: Params {
                cell,
                ..Params::default()
            },
            sea,
            tiles: Vec::new(),
            measured: HashMap::new(),
            index: HashMap::new(),
            ground_of,
            springs: Vec::new(),
            brought: 0.0,
            taken: 0.0,
            sleep_band: 0.005,
            calm_s: f32::INFINITY,
            wake_band: 0.05,
            weather: None,
            scratch: Vec::new(),
            slot: Vec::new(),
        }
    }

    /// Finds the land tiles over the cells `lo` ..= `hi` (a tile with any land among a few samples
    /// of its ground), for the weather.
    pub fn find_land(&mut self, lo: (i64, i64), hi: (i64, i64)) {
        let Some(w) = self.weather.as_mut() else {
            return;
        };
        let t = T as i64;
        let (tx0, tz0) = (lo.0.div_euclid(t), lo.1.div_euclid(t));
        let (tx1, tz1) = (hi.0.div_euclid(t), hi.1.div_euclid(t));
        let f = &self.ground_of;
        let sea = self.sea;
        w.land.clear();
        for tz in tz0..=tz1 {
            for tx in tx0..=tx1 {
                let land = [
                    (0, 0),
                    (16, 16),
                    (31, 0),
                    (0, 31),
                    (31, 31),
                    (8, 24),
                    (24, 8),
                ]
                .iter()
                .any(|&(x, z)| {
                    let g = f(tx * t + x, tz * t + z);
                    g > sea && g < WALL
                });
                if land {
                    w.land.push((tx, tz));
                }
            }
        }
    }

    /// The weather over `dt` water seconds (run in steps of `stepS`): rain and snow on every land
    /// tile from the storms (at its centre, at storm clock `storm` s, the game clock), soaking into
    /// the soil up to its capacity, snow melting and soil drying by its temperature (`game_days`
    /// a water second), the excess running off into the far water, or to `Weather::near` on
    /// covered cells. Rain on standing water joins it.
    pub fn weather_tick(&mut self, dt: f64, storm_per_s: f64) {
        let rules = dwell_look::weather::WEATHER;
        let Some(mut w) = self.weather.take() else {
            return;
        };
        w.owed += dt;
        w.clock += dt;
        if w.owed < rules.step_s {
            self.weather = Some(w);
            return;
        }
        let step = std::mem::take(&mut w.owed);
        let storm = w.clock * storm_per_s;
        let game_days = step * storm_per_s / 86_400.0;
        let area = f64::from(self.params.cell * self.params.cell);
        let half = 0.5 * f64::from(self.params.cell);
        let snow_below = rules.snow_below_c as f32;
        let mut runoff: Vec<((i64, i64), f64)> = Vec::new();
        let (mut fallen, mut evaporated) = (0.0f64, 0.0f64);
        for k in 0..w.land.len() {
            let (tx, tz) = w.land[k];
            let (x0, z0) = (tx * T as i64, tz * T as i64);
            let centre = |c: i64| (c + T as i64 / 2) as f64 * f64::from(self.params.cell) + half;
            let rate = (w.precip)(centre(x0), centre(z0), storm).max(0.0);
            w.rates.insert((tx, tz), rate);
            if rate <= 0.0 && !w.tiles.contains_key(&(tx, tz)) {
                continue; // never rained on: nothing held, nothing to dry
            }
            let tile = w.made((tx, tz));
            let amount = (rate * step) as f32;
            for l in 0..TA {
                let c = tile.celsius[l];
                if c == NO_LAND {
                    continue;
                }
                let c = f32::from(c);
                let cell = (x0 + (l % T) as i64, z0 + (l / T) as i64);
                let covered = self.covered_known(cell.0, cell.1);
                let mut input = 0.0f32;
                if amount > 0.0 {
                    fallen += f64::from(amount) * area;
                    if c < snow_below {
                        tile.snow[l] += amount;
                    } else {
                        input += amount;
                    }
                }
                if tile.snow[l] > 0.0 {
                    let m = (dwell_look::weather::melt(&rules, f64::from(c), game_days) as f32)
                        .min(tile.snow[l]);
                    tile.snow[l] -= m;
                    input += m;
                }
                // Loaded ground (GROUND_WATER.md): its rain and melt go to the near water, which
                // soaks each column by its own ground; this cell's coarse soil waits as it is.
                if covered {
                    if input > 0.0 {
                        runoff.push((cell, f64::from(input) * area));
                    }
                    continue;
                }
                let soil = tile.soil[l] + input;
                let e = (dwell_look::weather::evaporation(&rules, f64::from(c), game_days) as f32)
                    .min(soil);
                evaporated += f64::from(e) * area;
                let soil = soil - e;
                if soil > tile.cap[l] {
                    let excess = soil - tile.cap[l];
                    tile.soil[l] = tile.cap[l];
                    runoff.push((
                        (x0 + (l % T) as i64, z0 + (l / T) as i64),
                        f64::from(excess) * area,
                    ));
                } else {
                    tile.soil[l] = soil;
                }
            }
        }
        w.fallen += fallen;
        w.evaporated += evaporated;
        for ((cx, cz), v) in runoff {
            w.run_off += v;
            if self.covered(cx, cz) {
                w.near.push(((cx, cz), v));
            } else {
                self.add_volume(cx, cz, v);
                self.brought += v;
            }
        }
        self.weather = Some(w);
    }

    /// Tiles asleep.
    pub fn asleep(&self) -> usize {
        self.tiles.iter().filter(|t| t.asleep).count()
    }

    /// Wakes tile `t`: its debt spread over its water.
    fn wake_tile(&mut self, t: usize) {
        let a = self.params.cell * self.params.cell;
        let tile = &mut self.tiles[t];
        if !tile.asleep {
            return;
        }
        tile.asleep = false;
        tile.calm_t = 0.0;
        let debt = std::mem::take(&mut tile.debt);
        // Spread over the wet cells (or every cell, if none is wet), never below dry.
        let wet: Vec<usize> = (0..TA).filter(|&l| tile.depth[l] > 0.0).collect();
        let cells: Vec<usize> = if wet.is_empty() {
            (0..TA).filter(|&l| tile.ground[l] < WALL).collect()
        } else {
            wet
        };
        if !cells.is_empty() && debt != 0.0 {
            let mut left = debt;
            let have: f64 = cells
                .iter()
                .map(|&l| f64::from(tile.depth[l]) * f64::from(a))
                .sum();
            for &l in &cells {
                let share = if debt < 0.0 && have > 0.0 {
                    debt * f64::from(tile.depth[l]) * f64::from(a) / have
                } else {
                    debt / cells.len() as f64
                };
                let before = f64::from(tile.depth[l]) * f64::from(a);
                let after = (before + share).max(0.0);
                tile.depth[l] = (after / f64::from(a)) as f32;
                left -= after - before;
            }
            // What couldn't be taken (a debt past the water there) stays owed.
            tile.debt = left;
        }
        tile.win.copy_from_slice(&tile.depth[..]);
        tile.wet = tile.depth.iter().any(|&d| d > 0.0) || tile.debt != 0.0;
    }

    /// Tiles made so far.
    pub fn tiles(&self) -> usize {
        self.tiles.len()
    }

    /// The tile at tile coordinates `k`, made (its ground sampled) if new.
    fn tile(&mut self, k: (i64, i64)) -> usize {
        if let Some(&t) = self.index.get(&k) {
            return t;
        }
        let mut ground = Box::new([0.0; TA]);
        let mut sill: Option<Box<[[f32; 2]; TA]>> = None;
        for (l, g) in ground.iter_mut().enumerate() {
            let c = (
                k.0 * T as i64 + (l % T) as i64,
                k.1 * T as i64 + (l / T) as i64,
            );
            *g = (self.ground_of)(c.0, c.1);
            if let Some(&m) = self.measured.get(&c) {
                sill.get_or_insert_with(|| Box::new([[f32::NEG_INFINITY; 2]; TA]))[l] = m;
            }
        }
        let z = || Box::new([0.0f32; TA]);
        self.tiles.push(Tile {
            ground,
            depth: z(),
            qx: z(),
            qz: z(),
            cov: Box::new([false; TA]),
            sill,
            wet: false,
            asleep: false,
            debt: 0.0,
            win: z(),
            calm_t: 0.0,
        });
        let t = self.tiles.len() - 1;
        self.index.insert(k, t);
        t
    }

    /// Cell (cx, cz)'s ground as the seed made it (m; `WALL` off the world).
    pub fn generated(&self, cx: i64, cz: i64) -> f32 {
        (self.ground_of)(cx, cz)
    }

    /// Cell (cx, cz)'s sills measured from the loaded blocks (m; `water.rs` `far_sill`: the
    /// lowest level water crosses the cell at, west to east and north to south): a sill above the
    /// seed's ground is kept and holds water back across the faces in its direction (a dam across
    /// a river), one at or under it is dropped (digging doesn't lower the ground yet). None leaves
    /// the cell as it is.
    pub fn set_measured(&mut self, cx: i64, cz: i64, sills: Option<[f32; 2]>) {
        let Some(sills) = sills else { return };
        let g0 = self.generated(cx, cz);
        if g0 >= WALL {
            return;
        }
        let m = sills.map(|s| if s > g0 + 0.01 { s } else { f32::NEG_INFINITY });
        if m.iter().all(|s| s.is_infinite()) {
            self.measured.remove(&(cx, cz));
        } else {
            self.measured.insert((cx, cz), m);
        }
        self.put_sill(cx, cz, m);
    }

    /// Sets cell (cx, cz)'s sills in its tile, waking it.
    fn put_sill(&mut self, cx: i64, cz: i64, m: [f32; 2]) {
        let (t, l) = self.at(cx, cz);
        self.wake_tile(t);
        let tile = &mut self.tiles[t];
        if tile.sill.is_none() && m.iter().all(|s| s.is_infinite()) {
            return;
        }
        tile.sill
            .get_or_insert_with(|| Box::new([[f32::NEG_INFINITY; 2]; TA]))[l] = m;
    }

    /// The cells with a measured sill (`set_measured`).
    pub fn measured(&self) -> &HashMap<(i64, i64), [f32; 2]> {
        &self.measured
    }

    /// Cell (cx, cz)'s ground and depth where its tile is made (reports).
    pub fn known_cell(&self, cx: i64, cz: i64) -> Option<(f32, f32)> {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        let t = *self.index.get(&(tx, tz))?;
        let l = z * T + x;
        Some((self.tiles[t].ground[l], self.tiles[t].depth[l]))
    }

    /// Cell (cx, cz) for debug water (docs/WATER_DEBUG.md), where its tile is made: its ground and
    /// depth (m), its flows (m²/s along x and z, through its east and south faces), whether loaded
    /// world covers it and whether its tile sleeps.
    pub fn debug_cell(&self, cx: i64, cz: i64) -> Option<(f32, f32, [f32; 2], bool, bool)> {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        let t = &self.tiles[*self.index.get(&(tx, tz))?];
        let l = z * T + x;
        Some((
            t.ground[l],
            t.depth[l],
            [t.qx[l], t.qz[l]],
            t.cov[l],
            t.asleep,
        ))
    }

    /// Cell (cx, cz)'s depth (m; 0 where no tile is made).
    pub fn cell_depth(&self, cx: i64, cz: i64) -> f32 {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        self.index
            .get(&(tx, tz))
            .map_or(0.0, |&t| self.tiles[t].depth[z * T + x])
    }

    /// Cell (cx, cz)'s ground and depth (m), its tile made if new.
    pub fn cell(&mut self, cx: i64, cz: i64) -> (f32, f32) {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        let t = self.tile((tx, tz));
        let l = z * T + x;
        (self.tiles[t].ground[l], self.tiles[t].depth[l])
    }

    /// Sets cell (cx, cz)'s depth (m); returns the volume it changed by (m³).
    pub fn set_depth(&mut self, cx: i64, cz: i64, d: f32) -> f64 {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        let t = self.tile((tx, tz));
        self.wake_tile(t);
        let l = z * T + x;
        let before = self.tiles[t].depth[l];
        self.tiles[t].depth[l] = d.max(0.0);
        if d > 0.0 {
            self.tiles[t].wet = true;
        }
        f64::from(d.max(0.0) - before) * f64::from(self.params.cell * self.params.cell)
    }

    /// The cell's index in its tile, its tile made if new.
    fn at(&mut self, cx: i64, cz: i64) -> (usize, usize) {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        (self.tile((tx, tz)), z * T + x)
    }

    /// A cell's area (m²).
    pub fn area(&self) -> f64 {
        f64::from(self.params.cell * self.params.cell)
    }

    /// Adds `v` m³ to cell (cx, cz) (taking, when negative, at most what it holds); returns the
    /// volume added (negative: taken).
    pub fn add_volume(&mut self, cx: i64, cz: i64, v: f64) -> f64 {
        let a = self.area();
        let (t, l) = self.at(cx, cz);
        self.wake_tile(t);
        let d = f64::from(self.tiles[t].depth[l]);
        let after = (d + v / a).max(0.0);
        self.tiles[t].depth[l] = after as f32;
        if after > 0.0 {
            self.tiles[t].wet = true;
        }
        (after - d) * a
    }

    /// Whether cell (cx, cz) is the sea (its ground at or below sea level).
    pub fn is_sea(&mut self, cx: i64, cz: i64) -> bool {
        self.cell(cx, cz).0 <= self.sea
    }

    /// Whether cell (cx, cz) is covered by loaded world, its tile not made if it has none.
    pub fn covered_known(&self, cx: i64, cz: i64) -> bool {
        let ((tx, x), (tz, z)) = (split(cx), split(cz));
        self.index
            .get(&(tx, tz))
            .is_some_and(|&t| self.tiles[t].cov[z * T + x])
    }

    /// Whether cell (cx, cz) is covered by loaded world.
    pub fn covered(&mut self, cx: i64, cz: i64) -> bool {
        let (t, l) = self.at(cx, cz);
        self.tiles[t].cov[l]
    }

    /// Covers cell (cx, cz): returns its water (m³), for the near water to hold (it pours what
    /// its reloaded blocks lack, or takes what they hold past it); the cell is emptied and steps no
    /// law until uncovered.
    pub fn cover(&mut self, cx: i64, cz: i64) -> f64 {
        let a = self.area();
        let (t, l) = self.at(cx, cz);
        self.wake_tile(t);
        let tile = &mut self.tiles[t];
        let v = f64::from(tile.depth[l]) * a;
        tile.depth[l] = 0.0;
        tile.cov[l] = true;
        v
    }

    /// Uncovers cell (cx, cz), handing it `v` m³ of the near water (spread over its cell).
    pub fn uncover(&mut self, cx: i64, cz: i64, v: f64) {
        let a = self.area();
        let (t, l) = self.at(cx, cz);
        self.wake_tile(t);
        let tile = &mut self.tiles[t];
        tile.cov[l] = false;
        tile.depth[l] = (v.max(0.0) / a) as f32;
        if v > 0.0 {
            tile.wet = true;
        }
    }

    /// The ready fill (SPRING_RIVERS.md §10, "rivers ready"): over the cells `lo` ..= `hi`, the
    /// water the springs settle to, in one pass: a priority flood from the sea gives each cell its
    /// spill level and its way down; each spring's flow is routed down it; every pond on a way is
    /// filled to its spill level plus the head its flow needs over the spill (a weir), and every
    /// other cell on a way runs at the depth its flow needs on its slope (Manning). Returns the
    /// volume put in (m³, counted as brought). Meant for a new world's dry grid.
    #[allow(clippy::needless_range_loop)] // one index into several dense arrays
    pub fn ready_fill(&mut self, lo: (i64, i64), hi: (i64, i64)) -> f64 {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        if hi.0 < lo.0 || hi.1 < lo.1 {
            return 0.0;
        }
        let (w, h) = ((hi.0 - lo.0 + 1) as usize, (hi.1 - lo.1 + 1) as usize);
        let n = w * h;
        let cell = f64::from(self.params.cell);
        // The ground, sampled on every core (natively; the browser's module on one).
        let mut ground = vec![WALL; n];
        {
            let f = &self.ground_of;
            let fill_row = |z: usize, row: &mut [f32]| {
                for (x, g) in row.iter_mut().enumerate() {
                    *g = f(lo.0 + x as i64, lo.1 + z as i64);
                }
            };
            #[cfg(target_arch = "wasm32")]
            for (z, row) in ground.chunks_mut(w).enumerate() {
                fill_row(z, row);
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let rows =
                    std::sync::Mutex::new(ground.chunks_mut(w).enumerate().collect::<Vec<_>>());
                std::thread::scope(|s| {
                    for _ in 0..std::thread::available_parallelism().map_or(4, |p| p.get()) {
                        s.spawn(|| {
                            loop {
                                let job = rows.lock().expect("rows").pop();
                                let Some((z, row)) = job else { break };
                                fill_row(z, row);
                            }
                        });
                    }
                });
            }
        }
        let sea = self.sea;
        // Spill levels and ways down: a priority flood from the sea.
        let mut level = vec![f32::INFINITY; n];
        let mut down = vec![u32::MAX; n];
        let key = |v: f32| {
            Reverse((v.to_bits() as i32 ^ (((v.to_bits() as i32) >> 31) & 0x7fff_ffff)) as i64)
        };
        let mut heap = BinaryHeap::new();
        for i in 0..n {
            if ground[i] <= sea {
                level[i] = ground[i];
                heap.push((key(level[i]), i as u32));
            }
        }
        while let Some((_, i)) = heap.pop() {
            let i = i as usize;
            let (x, z) = (i % w, i / w);
            for (ok, j) in [
                (x > 0, i.wrapping_sub(1)),
                (x + 1 < w, i + 1),
                (z > 0, i.wrapping_sub(w)),
                (z + 1 < h, i + w),
            ] {
                if ok && level[j].is_infinite() && ground[j] < WALL {
                    level[j] = ground[j].max(level[i]);
                    down[j] = i as u32;
                    heap.push((key(level[j]), j as u32));
                }
            }
        }
        // Each spring's flow down its way to the sea.
        let mut flow = vec![0.0f32; n];
        for &((cx, cz), rate) in &self.springs {
            let (x, z) = (cx - lo.0, cz - lo.1);
            if x < 0 || z < 0 || x >= w as i64 || z >= h as i64 {
                continue;
            }
            let mut c = z as usize * w + x as usize;
            for _ in 0..n {
                flow[c] += rate;
                if ground[c] <= sea || down[c] == u32::MAX {
                    break;
                }
                c = down[c] as usize;
            }
        }
        // Ponds on the ways: connected cells under their spill level, each filled to it plus the
        // head its throughflow needs over its spill.
        // The far law passes at most critical flow over a face, q = h·√(g·h): the head a pond
        // stands over its spill to pass its throughflow over one cell's width.
        let g = self.params.g;
        let mut depth = vec![0.0f32; n];
        let mut seen = vec![false; n];
        for i in 0..n {
            if seen[i] || flow[i] <= 0.0 || ground[i] <= sea || level[i] - ground[i] < 0.01 {
                continue;
            }
            let mut pond = vec![i];
            seen[i] = true;
            let mut k = 0;
            while k < pond.len() {
                let c = pond[k];
                k += 1;
                let (x, z) = (c % w, c / w);
                for (ok, j) in [
                    (x > 0, c.wrapping_sub(1)),
                    (x + 1 < w, c + 1),
                    (z > 0, c.wrapping_sub(w)),
                    (z + 1 < h, c + w),
                ] {
                    if ok && !seen[j] && ground[j] > sea && level[j] - ground[j] >= 0.01 {
                        seen[j] = true;
                        pond.push(j);
                    }
                }
            }
            let q = pond.iter().map(|&c| flow[c]).fold(0.0, f32::max);
            let head = (q / (cell as f32 * g.sqrt())).powf(2.0 / 3.0);
            for &c in &pond {
                depth[c] = level[c] + head - ground[c];
            }
        }
        // The rest of each way: Manning's normal depth on its slope to the next cell down.
        let n_man = self.params.manning;
        for i in 0..n {
            if flow[i] <= 0.0 || depth[i] > 0.0 || ground[i] <= sea || down[i] == u32::MAX {
                continue;
            }
            let slope = ((ground[i] - ground[down[i] as usize]) / cell as f32).max(1e-4);
            let q = flow[i] / cell as f32;
            depth[i] = (q * n_man / slope.sqrt()).powf(0.6);
        }
        let mut put = 0.0f64;
        for i in 0..n {
            if depth[i] > 0.0 {
                let (cx, cz) = (lo.0 + (i % w) as i64, lo.1 + (i / w) as i64);
                put += self.set_depth(cx, cz, depth[i]).max(0.0);
            }
        }
        self.brought += put;
        put
    }

    /// The weather's ground over the `n` × `n` cells from (`x0`, `z0`), row by row: each cell's soil
    /// water (mm, at most 255; 0 where no land tile is made) and its snow (mm of water / 2, at most
    /// 255). For `WeatherGround`.
    pub fn ground_cells(&self, x0: i64, z0: i64, n: usize) -> (Vec<u8>, Vec<u8>) {
        let mut soil = vec![0u8; n * n];
        let mut snow = vec![0u8; n * n];
        if let Some(w) = &self.weather {
            for j in 0..n {
                for i in 0..n {
                    if let Some((s, sn, _)) = w.cell(x0 + i as i64, z0 + j as i64) {
                        let k = j * n + i;
                        soil[k] = (s * 1000.0).round().clamp(0.0, 255.0) as u8;
                        snow[k] = (sn * 1000.0 / 2.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        (soil, snow)
    }

    /// The wet tiles' water and flows as bytes (the world's save; ground is the seed's, made
    /// again when a tile is). Covered cells hold none (the near water's own record has it).
    pub fn save(&self, out: &mut Vec<u8>) {
        let wet: Vec<(&(i64, i64), &usize)> = self
            .index
            .iter()
            .filter(|(_, t)| self.tiles[**t].wet)
            .collect();
        out.extend_from_slice(&(wet.len() as u32).to_le_bytes());
        for (&(tx, tz), &t) in wet {
            out.extend_from_slice(&tx.to_le_bytes());
            out.extend_from_slice(&tz.to_le_bytes());
            let tile = &self.tiles[t];
            for a in [&tile.depth, &tile.qx, &tile.qz] {
                for v in a.iter() {
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        // The weather's land tiles: soil and snow (capacity and temperature are the terrain's,
        // made again), and its clock.
        match &self.weather {
            Some(w) => {
                out.push(1);
                out.extend_from_slice(&w.clock.to_le_bytes());
                out.extend_from_slice(&(w.tiles.len() as u32).to_le_bytes());
                for (&(tx, tz), t) in &w.tiles {
                    out.extend_from_slice(&tx.to_le_bytes());
                    out.extend_from_slice(&tz.to_le_bytes());
                    for a in [&t.soil, &t.snow] {
                        for v in a.iter() {
                            out.extend_from_slice(&v.to_le_bytes());
                        }
                    }
                }
            }
            None => out.push(0),
        }
    }

    /// Restores [`FarGrid::save`]'s bytes from `b[*at..]`, moving `at` past them; None if short.
    pub fn restore(&mut self, b: &[u8], at: &mut usize) -> Option<()> {
        let mut take = |n: usize| -> Option<&[u8]> {
            let s = b.get(*at..*at + n)?;
            *at += n;
            Some(s)
        };
        let n = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
        let mut tiles = Vec::with_capacity(n);
        for _ in 0..n {
            let tx = i64::from_le_bytes(take(8)?.try_into().ok()?);
            let tz = i64::from_le_bytes(take(8)?.try_into().ok()?);
            let mut arrays = [[0.0f32; TA]; 3];
            for a in &mut arrays {
                for v in a.iter_mut() {
                    *v = f32::from_le_bytes(take(4)?.try_into().ok()?);
                }
            }
            tiles.push(((tx, tz), arrays));
        }
        for (k, [d, qx, qz]) in tiles {
            let t = self.tile(k);
            let tile = &mut self.tiles[t];
            tile.depth.copy_from_slice(&d);
            tile.qx.copy_from_slice(&qx);
            tile.qz.copy_from_slice(&qz);
            tile.wet = d.iter().any(|&v| v > 0.0);
        }
        // The weather's land tiles (a record from before 0.80 ends here: its land starts dry).
        let mut take = |n: usize| -> Option<&[u8]> {
            let s = b.get(*at..*at + n)?;
            *at += n;
            Some(s)
        };
        let Some(flag) = take(1) else { return Some(()) };
        if flag[0] == 1 {
            let clock = f64::from_le_bytes(take(8)?.try_into().ok()?);
            let n = u32::from_le_bytes(take(4)?.try_into().ok()?) as usize;
            let mut land = Vec::with_capacity(n);
            for _ in 0..n {
                let tx = i64::from_le_bytes(take(8)?.try_into().ok()?);
                let tz = i64::from_le_bytes(take(8)?.try_into().ok()?);
                let mut arrays = [[0.0f32; TA]; 2];
                for a in &mut arrays {
                    for v in a.iter_mut() {
                        *v = f32::from_le_bytes(take(4)?.try_into().ok()?);
                    }
                }
                land.push(((tx, tz), arrays));
            }
            if let Some(w) = self.weather.as_mut() {
                w.clock = clock;
                for ((tx, tz), [soil, snow]) in land {
                    let tile = w.made((tx, tz));
                    tile.soil.copy_from_slice(&soil);
                    tile.snow.copy_from_slice(&snow);
                }
            }
        }
        Some(())
    }

    /// The water stored (m³).
    pub fn stored(&self) -> f64 {
        let a = f64::from(self.params.cell * self.params.cell);
        self.tiles
            .iter()
            .map(|t| t.depth.iter().map(|&d| f64::from(d)).sum::<f64>() * a + t.debt)
            .sum()
    }

    /// Tiles holding water, and how many of them moved less than `band` m in any cell since
    /// `depths` was taken (`snapshot`): how much of the far water could sleep.
    pub fn calm_tiles(&self, depths: &[Box<[f32; TA]>], band: f32) -> (usize, usize) {
        let mut wet = 0;
        let mut calm = 0;
        for (t, tile) in self.tiles.iter().enumerate() {
            if !tile.wet {
                continue;
            }
            wet += 1;
            let before = depths.get(t);
            if before.is_some_and(|b| {
                b.iter()
                    .zip(tile.depth.iter())
                    .all(|(a, d)| (a - d).abs() < band)
            }) {
                calm += 1;
            }
        }
        (wet, calm)
    }

    /// Every tile's depths now, for [`FarGrid::calm_tiles`].
    pub fn snapshot(&self) -> Vec<Box<[f32; TA]>> {
        self.tiles.iter().map(|t| t.depth.clone()).collect()
    }

    /// Cells holding water (deeper than `min` m).
    pub fn wet_cells(&self, min: f32) -> usize {
        self.tiles
            .iter()
            .map(|t| t.depth.iter().filter(|&&d| d > min).count())
            .sum()
    }

    /// The deepest water anywhere (m): the first step's limit after water was put in (a fill, a
    /// restore, an exchange), which no step has seen yet.
    pub fn deepest(&self) -> f32 {
        self.tiles
            .iter()
            .filter(|t| t.wet)
            .flat_map(|t| t.depth.iter().copied())
            .fold(0.01, f32::max)
    }

    /// The longest stable step (s) with `deepest` m the deepest water.
    pub fn step_limit(&self, deepest: f32) -> f32 {
        0.7 * self.params.cell / (self.params.g * deepest.max(0.01)).sqrt()
    }

    /// One step of `dt` s over the wet tiles and their neighbours; returns the deepest water (m).
    #[allow(clippy::needless_range_loop)] // one index into several tiles' arrays
    pub fn step(&mut self, dt: f32) -> f32 {
        let area = self.params.cell * self.params.cell;
        let width = self.params.cell;
        for k in 0..self.springs.len() {
            let ((cx, cz), rate) = self.springs[k];
            let ((tx, x), (tz, z)) = (split(cx), split(cz));
            let t = self.tile((tx, tz));
            if self.tiles[t].cov[z * T + x] {
                continue; // the near water pours a covered cell's spring (`FarWater::springs`)
            }
            if self.tiles[t].asleep {
                self.tiles[t].debt += f64::from(rate * dt);
            } else {
                self.tiles[t].depth[z * T + x] += rate * dt / area;
            }
            self.tiles[t].wet = true;
            self.brought += f64::from(rate * dt);
        }
        // The active tiles: wet ones and their eight neighbours (made as needed), each with its
        // four neighbours' indices (east +x, west, south +z, north) where they exist.
        let wet: Vec<(i64, i64)> = self
            .index
            .iter()
            .filter(|(_, t)| self.tiles[**t].wet && !self.tiles[**t].asleep)
            .map(|(k, _)| *k)
            .collect();
        let mut keys: Vec<(i64, i64)> = Vec::with_capacity(wet.len() * 9);
        for (tx, tz) in wet {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    keys.push((tx + dx, tz + dz));
                }
            }
        }
        keys.sort_unstable();
        keys.dedup();
        let active: Vec<usize> = keys.iter().map(|&k| self.tile(k)).collect();
        let nbs: Vec<[Option<usize>; 4]> = keys
            .iter()
            .map(|&(tx, tz)| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .map(|(dx, dz)| self.index.get(&(tx + dx, tz + dz)).copied())
            })
            .collect();
        // Each active tile's working arrays.
        while self.scratch.len() < active.len() {
            let z = || Box::new([0.0f32; TA]);
            self.scratch.push(Scratch {
                nqx: z(),
                nqz: z(),
                scale: z(),
            });
        }
        self.slot.resize(self.tiles.len(), u32::MAX);
        for (i, &t) in active.iter().enumerate() {
            self.slot[t] = i as u32;
        }
        let p = self.params;
        // The cell east (+x) and south (+z) of l in tile t, west and north likewise.
        let east = |t: usize, nb: &[Option<usize>; 4], l: usize| {
            if l % T + 1 < T {
                Some((t, l + 1))
            } else {
                nb[0].map(|e| (e, l + 1 - T))
            }
        };
        let south = |t: usize, nb: &[Option<usize>; 4], l: usize| {
            if l / T + 1 < T {
                Some((t, l + T))
            } else {
                nb[2].map(|s| (s, l % T))
            }
        };
        let west = |t: usize, nb: &[Option<usize>; 4], l: usize| {
            if !l.is_multiple_of(T) {
                Some((t, l - 1))
            } else {
                nb[1].map(|w| (w, l + T - 1))
            }
        };
        let north = |t: usize, nb: &[Option<usize>; 4], l: usize| {
            if l / T > 0 {
                Some((t, l - T))
            } else {
                nb[3].map(|n| (n, (T - 1) * T + l))
            }
        };
        let mut bx = [0.0f32; TA];
        let mut bz = [0.0f32; TA];
        // The law on every +x and +z face.
        for (i, (&t, nb)) in active.iter().zip(&nbs).enumerate() {
            let tiles = &self.tiles;
            let tile = &tiles[t];
            // The face's crest: the cells' grounds and their sills in its direction (`a` 0 for x).
            let sill = |t: &Tile, l: usize, a: usize| {
                t.sill.as_ref().map_or(f32::NEG_INFINITY, |s| s[l][a])
            };
            let face = |n: Option<(usize, usize)>, l: usize, q: f32, a: usize| -> f32 {
                let Some((nt, nl)) = n else { return 0.0 };
                if tile.cov[l] || tiles[nt].cov[nl] {
                    return 0.0; // the near water's: the edge exchange moves water across it
                }
                let (g, d) = (tile.ground[l], tile.depth[l]);
                let (ng, nd) = (tiles[nt].ground[nl], tiles[nt].depth[nl]);
                if d <= 0.0 && nd <= 0.0 {
                    return 0.0;
                }
                let bed = g.max(ng).max(sill(tile, l, a)).max(sill(&tiles[nt], nl, a));
                face_flow(p, g + d, ng + nd, bed, q, dt)
            };
            let awake = |n: Option<(usize, usize)>| n.is_some_and(|(nt, _)| !tiles[nt].asleep);
            for l in 0..TA {
                let (e, so) = (east(t, nb, l), south(t, nb, l));
                // An asleep tile's own faces stay frozen, except toward awake tiles.
                bx[l] = if tile.asleep && !awake(e) {
                    tile.qx[l]
                } else {
                    face(e, l, tile.qx[l], 0)
                };
                bz[l] = if tile.asleep && !awake(so) {
                    tile.qz[l]
                } else {
                    face(so, l, tile.qz[l], 1)
                };
            }
            self.scratch[i].nqx.copy_from_slice(&bx);
            self.scratch[i].nqz.copy_from_slice(&bz);
        }
        // A neighbour's working value: its slot's this step, `none` if it isn't active.
        let (slot, scratch) = (&self.slot, &self.scratch);
        let nq = |a: usize, b: usize, x: bool| match slot[a] {
            u32::MAX => 0.0,
            s => {
                let s = &scratch[s as usize];
                if x { s.nqx[b] } else { s.nqz[b] }
            }
        };
        // No cell sends more than it holds.
        let mut scales: Vec<f32> = Vec::new();
        for (i, (&t, nb)) in active.iter().zip(&nbs).enumerate() {
            let tile = &self.tiles[t];
            let own = &scratch[i];
            if tile.asleep {
                scales.extend(std::iter::repeat_n(1.0, TA));
                continue;
            }
            for l in 0..TA {
                let w = west(t, nb, l).map_or(0.0, |(a, b)| nq(a, b, true));
                let n = north(t, nb, l).map_or(0.0, |(a, b)| nq(a, b, false));
                let out =
                    (own.nqx[l].max(0.0) + own.nqz[l].max(0.0) + (-w).max(0.0) + (-n).max(0.0))
                        * width
                        * dt;
                let have = tile.depth[l] * area;
                scales.push(if out > have { have / out } else { 1.0 });
            }
        }
        for (i, chunk) in scales.chunks(TA).enumerate() {
            self.scratch[i].scale.copy_from_slice(chunk);
        }
        let (slot, scratch) = (&self.slot, &self.scratch);
        let sc = |a: usize, b: usize| match slot[a] {
            u32::MAX => 1.0,
            s => scratch[s as usize].scale[b],
        };
        for (i, (&t, nb)) in active.iter().zip(&nbs).enumerate() {
            let own = &scratch[i];
            for l in 0..TA {
                let (qx, qz) = (own.nqx[l], own.nqz[l]);
                bx[l] = if qx > 0.0 {
                    qx * own.scale[l]
                } else {
                    qx * east(t, nb, l).map_or(1.0, |(a, b)| sc(a, b))
                };
                bz[l] = if qz > 0.0 {
                    qz * own.scale[l]
                } else {
                    qz * south(t, nb, l).map_or(1.0, |(a, b)| sc(a, b))
                };
            }
            self.tiles[t].qx.copy_from_slice(&bx);
            self.tiles[t].qz.copy_from_slice(&bz);
        }
        for &t in &active {
            self.slot[t] = u32::MAX;
        }
        let k = width * dt / area;
        let mut deepest = 0.01f32;
        let (band, calm_s) = (self.sleep_band, self.calm_s);
        // Tiles calm long enough: asleep after this step's accounts (its flow is in its depths).
        let mut falling: Vec<usize> = Vec::new();
        for (&t, nb) in active.iter().zip(&nbs) {
            if self.tiles[t].asleep {
                deepest = deepest.max(self.tiles[t].depth.iter().copied().fold(0.0, f32::max));
                continue;
            }
            {
                let tiles = &self.tiles;
                let tile = &tiles[t];
                for l in 0..TA {
                    let w = west(t, nb, l).map_or(0.0, |(a, b)| tiles[a].qx[b]);
                    let n = north(t, nb, l).map_or(0.0, |(a, b)| tiles[a].qz[b]);
                    bx[l] = w + n - tile.qx[l] - tile.qz[l];
                }
            }
            let sea = self.sea;
            let tile = &mut self.tiles[t];
            let mut wet = false;
            let mut moved = 0.0f32;
            for (l, &net) in bx.iter().enumerate() {
                let mut d = (tile.depth[l] + net * k).max(0.0);
                if tile.ground[l] <= sea && d > 0.0 {
                    self.taken += f64::from(d * area);
                    d = 0.0;
                }
                tile.depth[l] = d;
                wet |= d > 0.0;
                deepest = deepest.max(d);
                moved = moved.max((d - tile.win[l]).abs());
            }
            tile.wet = wet;
            // The calm window: past the band, it starts again; calm long enough, the tile sleeps.
            if moved > band {
                tile.win.copy_from_slice(&tile.depth[..]);
                tile.calm_t = 0.0;
            } else {
                tile.calm_t += dt;
                // Never a tile the sea or loaded world reaches (the sea takes water inside it; the
                // near water exchanges with covered cells).
                let sea = self.sea;
                if wet
                    && tile.calm_t >= calm_s
                    && !tile.cov.iter().any(|&c| c)
                    && !tile.ground.iter().any(|&g| g <= sea)
                {
                    falling.push(t);
                }
            }
        }
        // Each sleeping tile's account: what crosses its four edges this step (computed where the
        // neighbour is awake, frozen where it sleeps) less what leaves; its springs went on it.
        let sleeping: Vec<((i64, i64), usize)> = self
            .index
            .iter()
            .filter(|(_, t)| self.tiles[**t].asleep)
            .map(|(k, t)| (*k, *t))
            .collect();
        for ((tx, tz), t) in sleeping {
            let tiles = &self.tiles;
            let nb = |dx: i64, dz: i64| self.index.get(&(tx + dx, tz + dz)).map(|&o| &tiles[o]);
            let tile = &tiles[t];
            let mut inflow = 0.0f32;
            for i in 0..T {
                inflow -= tile.qx[i * T + T - 1] + tile.qz[(T - 1) * T + i];
                if let Some(w) = nb(-1, 0) {
                    inflow += w.qx[i * T + T - 1];
                }
                if let Some(n) = nb(0, -1) {
                    inflow += n.qz[(T - 1) * T + i];
                }
            }
            self.tiles[t].debt += f64::from(inflow * width * dt);
        }
        for t in falling {
            self.tiles[t].asleep = true;
        }
        let wake_at = f64::from(self.wake_band * area);
        let woke: Vec<usize> = (0..self.tiles.len())
            .filter(|&t| self.tiles[t].asleep && self.tiles[t].debt.abs() > wake_at)
            .collect();
        for t in woke {
            self.wake_tile(t);
        }
        deepest
    }
}

/// A river head's spring: face-local (x, z) and its rate (m³/s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadSpring {
    pub x: f64,
    pub z: f64,
    pub rate: f64,
}

/// A spring as the far water keeps it: where (face-local m), its far cell, its rate (m³/s) and
/// the natural ground there (m, face-local), for the near water to pour it when its cell is
/// covered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub x: f64,
    pub z: f64,
    pub cell: (i64, i64),
    pub rate: f32,
    pub ground: f32,
}

/// One spring per river head of a face's map (a river not leaving a lake), each its share of its
/// river system's discharge at the mouth by what its own river adds (SPRING_RIVERS.md §8 Q1).
pub fn head_springs(map: &WorldMap) -> Vec<HeadSpring> {
    let rivers = &map.rivers;
    let last = |i: usize| f64::from(rivers[i].path.last().map_or(0.0, |v| v.discharge));
    let first = |i: usize| f64::from(rivers[i].path.first().map_or(0.0, |v| v.discharge));
    // What each river adds of its own: its end's discharge less what flows into it.
    let mut own: Vec<f64> = (0..rivers.len()).map(last).collect();
    for (i, r) in rivers.iter().enumerate() {
        if let RiverEnd::Joins(j) = r.end
            && let Some(o) = own.get_mut(j as usize)
        {
            *o -= last(i);
        }
        if r.from_lake != NO_LAKE {
            own[i] -= first(i);
        }
    }
    // Downstream of each river: the river it joins, or the one leaving the lake it ends in.
    let down = |i: usize| match rivers[i].end {
        RiverEnd::Joins(j) => Some(j as usize),
        RiverEnd::Lake(l) => rivers.iter().position(|r| r.from_lake == l + 1),
        RiverEnd::Sea => None,
    };
    let root = |mut i: usize| {
        for _ in 0..rivers.len() {
            match down(i) {
                Some(j) if j != i && j < rivers.len() => i = j,
                _ => break,
            }
        }
        i
    };
    let heads: Vec<usize> = (0..rivers.len())
        .filter(|&i| rivers[i].from_lake == NO_LAKE && !rivers[i].path.is_empty())
        .collect();
    let mut weight = HashMap::<usize, f64>::new();
    for &h in &heads {
        *weight.entry(root(h)).or_default() += own[h].max(0.0);
    }
    heads
        .iter()
        .map(|&h| {
            let t = root(h);
            let w = weight[&t];
            let share = if w > 0.0 { own[h].max(0.0) / w } else { 0.0 };
            let v = rivers[h].path[0];
            HeadSpring {
                x: f64::from(v.x),
                z: f64::from(v.z),
                rate: last(t) * share,
            }
        })
        .collect()
}

/// A face's weather over its terrain (LIVING_WORLD.md): rain from the clouds' weather field (keyed
/// by the world seed and face, over the map's heights, as clients bake it) by the weather's rules;
/// each land cell's soil capacity by its ground's height and slope on the map, its temperature the
/// climate's (`celsius_at`, as the snow line reads it).
pub fn weather_for(world_seed: u64, face_b: bool, g: &TerrainGenerator, cell: f32) -> Weather {
    let rules = dwell_look::weather::WEATHER;
    let clouds = &dwell_look::clouds::CLOUDS;
    let seed = dwell_look::weather_field::face_seed(world_seed, face_b);
    let depth = (
        clouds.weather_field.depth_min,
        clouds.weather_field.depth_max,
    );
    let t = g.clone();
    let precip = move |x: f64, z: f64, storm: f64| {
        let ground = |x: f64, z: f64| t.map_height(x, z);
        let c = dwell_look::weather_field::cell_at(clouds, seed, x, z, storm, &ground);
        // Rain or snow is the cell's to decide (by its own temperature): here the amount.
        dwell_look::weather::precipitation(&rules, &c, depth, 10.0).rate
    };
    let t = g.clone();
    let c = f64::from(cell);
    let land_of = move |cx: i64, cz: i64| {
        let (x, z) = ((cx as f64 + 0.5) * c, (cz as f64 + 0.5) * c);
        let h = t.map_height(x, z)?;
        if h <= 0.0 {
            return None; // the sea
        }
        let dx = t.map_height(x + c, z).unwrap_or(h) - t.map_height(x - c, z).unwrap_or(h);
        let dz = t.map_height(x, z + c).unwrap_or(h) - t.map_height(x, z - c).unwrap_or(h);
        let slope = dx.hypot(dz) / (2.0 * c);
        let cap = dwell_look::weather::soil_capacity(&rules, h, slope) as f32;
        let celsius = t.celsius_at(x as i64, z as i64, h) as f32;
        Some((cap, celsius))
    };
    Weather::new(Box::new(precip), Box::new(land_of))
}

/// A world's far water: one [`FarGrid`] a face, over the face's natural ground (no carving), with
/// springs at its map's river heads.
pub struct FarWater {
    pub faces: [FarGrid; 2],
    /// Each face's springs (also in its grid's `springs`, by cell).
    pub springs: [Vec<Spring>; 2],
    /// The cells the world's disc spans (lo, hi): the ready fill's extent.
    pub bounds: ((i64, i64), (i64, i64)),
    /// A new world starts dry (springs only) rather than with its rivers ready (the New world
    /// option, SPRING_RIVERS.md §10).
    pub start_dry: bool,
    /// The world's start is done (the ready fill run, or a saved world's water restored).
    pub started: bool,
    deepest: [f32; 2],
}

impl FarWater {
    /// The far water of both faces of a world's terrain (world seed `world_seed`), on `cell` m
    /// cells, each face with its weather (rain and snow from the storms, LIVING_WORLD.md).
    pub fn for_terrain(
        world_seed: u64,
        a: &TerrainGenerator,
        b: &TerrainGenerator,
        cell: f32,
    ) -> Self {
        let face = |g: &TerrainGenerator| {
            let terrain = g.clone();
            let world = g.world();
            let c = f64::from(cell);
            let ground = move |cx: i64, cz: i64| {
                let (x, z) = ((cx as f64 + 0.5) * c, (cz as f64 + 0.5) * c);
                if !world.inside_disc(x as i64, z as i64) {
                    return WALL;
                }
                terrain
                    .ground_without_water(x as i32, z as i32)
                    .unwrap_or(WALL)
            };
            let mut grid = FarGrid::new(cell, dwell_world::SEA_LEVEL_M as f32, Box::new(ground));
            let flow = &dwell_world::flow::FLOW;
            grid.sleep_band = flow.sleep_band_m as f32;
            grid.calm_s = flow.calm_s as f32;
            grid.wake_band = flow.wake_band_m as f32;
            grid
        };
        let mut far = Self::new([face(a), face(b)]);
        for (fb, g) in [(false, a), (true, b)] {
            far.faces[usize::from(fb)].weather = Some(weather_for(world_seed, fb, g, cell));
        }
        let r = (a.map().size.world_radius_m() as f64 / f64::from(cell)).ceil() as i64;
        far.bounds = ((-r, -r), (r, r));
        // No springs (owner, 2026-12-13: "No springs, rain and snow only", LIVING_WORLD.md): the
        // weather is the water's only source. `head_springs` and `add_spring` stay for tools,
        // tests and scenes.
        far
    }

    /// The far water of two given grids (face A's, face B's): tests and tools.
    pub fn new(faces: [FarGrid; 2]) -> Self {
        Self {
            faces,
            springs: [Vec::new(), Vec::new()],
            bounds: ((0, 0), (-1, -1)),
            start_dry: false,
            started: false,
            deepest: [0.01; 2],
        }
    }

    /// A new world's start: unless it starts dry, each face's ready fill over the disc. Runs once.
    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let (lo, hi) = self.bounds;
        for g in &mut self.faces {
            g.find_land(lo, hi);
        }
        if self.start_dry {
            return;
        }
        let (lo, hi) = self.bounds;
        for g in &mut self.faces {
            g.ready_fill(lo, hi);
        }
    }

    /// Adds a spring on face `b` (true: face B) at face-local (x, z) over `ground` (m).
    pub fn add_spring(&mut self, b: bool, x: f64, z: f64, rate: f32, ground: f32) {
        let c = f64::from(self.faces[0].params.cell);
        let cell = ((x / c).floor() as i64, (z / c).floor() as i64);
        self.faces[usize::from(b)].springs.push((cell, rate));
        self.springs[usize::from(b)].push(Spring {
            x,
            z,
            cell,
            rate,
            ground,
        });
    }

    /// The water both faces hold (m³).
    pub fn stored(&self) -> f64 {
        self.faces.iter().map(FarGrid::stored).sum()
    }

    /// Both faces' water as bytes, after `FAR_MAGIC` (the water record's trailer).
    pub fn save(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(FAR_MAGIC);
        for g in &self.faces {
            g.save(out);
        }
        // The measured grounds (each face's cells: x, z, ground).
        out.extend_from_slice(FAR_GROUND_MAGIC);
        for g in &self.faces {
            let mut cells: Vec<(&(i64, i64), &[f32; 2])> = g.measured.iter().collect();
            cells.sort_by_key(|(k, _)| **k);
            out.extend_from_slice(&(cells.len() as u32).to_le_bytes());
            for (&(x, z), m) in cells {
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&z.to_le_bytes());
                for v in m {
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
    }

    /// Restores [`FarWater::save`]'s bytes from `b[*at..]` if they start there; None otherwise.
    pub fn restore(&mut self, b: &[u8], at: &mut usize) -> Option<()> {
        if b.get(*at..*at + 4)? != FAR_MAGIC {
            return None;
        }
        *at += 4;
        for g in &mut self.faces {
            g.restore(b, at)?;
        }
        self.started = true;
        // The measured grounds (a record from before 0.79.6 ends before them).
        if b.get(*at..*at + 4) == Some(FAR_GROUND_MAGIC) {
            *at += 4;
            for g in &mut self.faces {
                let n = u32::from_le_bytes(b.get(*at..*at + 4)?.try_into().ok()?) as usize;
                *at += 4;
                for _ in 0..n {
                    let e = b.get(*at..*at + 24)?;
                    *at += 24;
                    let x = i64::from_le_bytes(e[0..8].try_into().ok()?);
                    let z = i64::from_le_bytes(e[8..16].try_into().ok()?);
                    let m = [
                        f32::from_le_bytes(e[16..20].try_into().ok()?),
                        f32::from_le_bytes(e[20..24].try_into().ok()?),
                    ];
                    g.measured.insert((x, z), m);
                    g.put_sill(x, z, m);
                }
            }
        }
        Some(())
    }

    /// The face's grid.
    pub fn face(&self, f: Face) -> &FarGrid {
        &self.faces[usize::from(f == Face::B)]
    }

    /// Runs `dt` water seconds on both faces, each in steps as long as its deepest water allows.
    pub fn step(&mut self, dt: f64) {
        // The storms run on the game clock (the build's default day; a world's own day later).
        let storm_per_s = 86_400.0 / dwell_look::daynight::DAY_NIGHT.day_length_s().max(1.0);
        for g in &mut self.faces {
            g.weather_tick(dt, storm_per_s);
        }
        for (g, deepest) in self.faces.iter_mut().zip(self.deepest.iter_mut()) {
            // Water put in since the last step (an exchange, a fill) may be deeper than any step saw.
            *deepest = deepest.max(g.deepest());
            let mut left = dt;
            while left > 1e-6 {
                let h = f64::from(g.step_limit(*deepest)).min(left);
                *deepest = g.step(h as f32);
                left -= h;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watergrid::Grid;

    /// A valley falling toward +x into a sea at its foot, walled round (w × h cells).
    fn ground(w: i64, h: i64) -> impl Fn(i64, i64) -> f32 {
        move |x, z| {
            if x < 0 || z < 0 || x >= w || z >= h {
                return WALL;
            }
            let mid = h / 2;
            let off = (z - mid).unsigned_abs() as f32;
            let g = 10.0 - 0.2 * x as f32 + if off <= 1.0 { 0.0 } else { 0.5 + 0.25 * off };
            if x >= w - 3 { -1.0 } else { g }
        }
    }

    // face-a-only: one face's grid in its own face-local frame; nothing depends on which way is up.
    #[test]
    fn the_far_grid_steps_as_the_dense_grid_does() {
        let (w, h) = (80usize, 45usize);
        let gf = ground(w as i64, h as i64);
        let mut dense = Grid::new(w, h);
        dense.params.cell = 32.0;
        for z in 0..h {
            for x in 0..w {
                let i = dense.at(x, z);
                dense.ground[i] = gf(x as i64, z as i64);
                if dense.ground[i] <= 0.0 {
                    dense.sinks.push(i);
                }
            }
        }
        let head = dense.at(1, h / 2);
        dense.springs.push((head, 5.0));
        let mut far = FarGrid::new(32.0, 0.0, Box::new(ground(w as i64, h as i64)));
        far.springs.push(((1, (h / 2) as i64), 5.0));
        for _ in 0..4000 {
            dense.step_tiles(2.0);
            far.step(2.0);
        }
        assert!(dense.taken > 0.0, "the river reached the sea");
        let mut worst = 0.0f32;
        for z in 0..h {
            for x in 0..w {
                let (_, d) = far.cell(x as i64, z as i64);
                worst = worst.max((d - dense.depth[dense.at(x, z)]).abs());
            }
        }
        assert!(worst < 1e-4, "depths differ by up to {worst} m");
        assert!(
            (far.taken - dense.taken).abs() < 1e-3 * dense.taken,
            "{} vs {}",
            far.taken,
            dense.taken
        );
        let balance = far.stored() + far.taken - far.brought;
        assert!(
            balance.abs() < 1e-3 * far.brought,
            "unbalanced by {balance} m³"
        );
    }

    // face-a-only: as above.
    #[test]
    fn a_steady_river_sleeps_and_still_carries_its_flow_to_the_sea() {
        // A valley 6 km long falling 2 m a cell into a sea at its foot.
        let (w, h) = (200i64, 40i64);
        let gentle = move |x: i64, z: i64| {
            if x < 0 || z < 0 || x >= w || z >= h {
                return WALL;
            }
            let off = (z - h / 2).unsigned_abs() as f32;
            let g =
                1.0 + 0.06 * (w - 1 - x) as f32 + if off <= 1.0 { 0.0 } else { 0.5 + 0.25 * off };
            if x >= w - 3 { -1.0 } else { g }
        };
        let mut far = FarGrid::new(32.0, 0.0, Box::new(gentle));
        far.calm_s = 60.0;
        far.springs.push(((1, h / 2), 5.0));
        let mut deepest = 0.01;
        let run = |far: &mut FarGrid, deepest: &mut f32, secs: f32| {
            let mut t = 0.0;
            while t < secs {
                let dt = far.step_limit(*deepest).min(5.0);
                *deepest = far.step(dt);
                t += dt;
            }
        };
        run(&mut far, &mut deepest, 6.0 * 3600.0);
        let (brought, taken) = (far.brought, far.taken);
        run(&mut far, &mut deepest, 3600.0);
        let (inn, out) = (
            (far.brought - brought) / 3600.0,
            (far.taken - taken) / 3600.0,
        );
        let balance = far.stored() + far.taken - far.brought;
        let wet = far.tiles.iter().filter(|t| t.wet).count();
        assert!(wet >= 6, "the river runs the valley: {wet} wet tiles");
        assert!(
            2 * far.asleep() >= wet,
            "tiles asleep: {} of {wet} wet",
            far.asleep()
        );
        assert!(
            (out - inn).abs() < 0.05 * inn,
            "into the sea {out:.3} m³/s, the spring {inn:.3}"
        );
        assert!(
            balance.abs() < 1e-3 * far.brought,
            "unbalanced by {balance} m³"
        );
    }

    /// A valley falling toward +x into a sea, with a hollow across it (cells 30..40, 6 m deep):
    /// a spring's river must fill the hollow before it reaches the sea.
    fn hollow_valley(w: i64, h: i64) -> impl Fn(i64, i64) -> f32 {
        move |x, z| {
            if x < 0 || z < 0 || x >= w || z >= h {
                return WALL;
            }
            let off = (z - h / 2).unsigned_abs() as f32;
            let dip = if (30..40).contains(&x) { 6.0 } else { 0.0 };
            let g = 1.0 + 0.1 * (w - 1 - x) as f32 - dip
                + if off <= 1.0 { 0.0 } else { 0.5 + 0.25 * off };
            if x >= w - 3 { -1.0 } else { g }
        }
    }

    fn run_for(far: &mut FarGrid, secs: f32) {
        let mut deepest = far.deepest();
        let mut t = 0.0;
        while t < secs {
            let dt = far.step_limit(deepest).min(5.0);
            deepest = far.step(dt);
            t += dt;
        }
    }

    // face-a-only: as above.
    #[test]
    fn the_ready_fill_puts_the_river_where_it_runs_to_the_sea() {
        let (w, h) = (120i64, 30i64);
        let make = || {
            let mut far = FarGrid::new(32.0, 0.0, Box::new(hollow_valley(w, h)));
            far.springs.push(((1, h / 2), 5.0));
            far
        };
        // From dry, an hour isn't enough: the hollow must fill first.
        let mut dry = make();
        run_for(&mut dry, 3600.0);
        assert!(
            dry.taken < 0.1 * 5.0 * 3600.0,
            "from dry, {} m³ reached the sea in an hour",
            dry.taken
        );
        // Ready: the hollow full to its spill and the reaches at their depth.
        let mut ready = make();
        let put = ready.ready_fill((0, 0), (w - 1, h - 1));
        let (_, d) = ready.cell(35, h / 2);
        assert!(d > 5.0, "the hollow is full: {d} m");
        assert!(put > 0.0);
        // Its first half-hour carries over 40 % of the spring to the sea (from dry: none); the
        // reaches' side cells (the fill wets each way's own cells) fill over hours, to 90 %+.
        let taken = ready.taken;
        run_for(&mut ready, 1800.0);
        let first = (ready.taken - taken) / 1800.0;
        assert!(
            first > 2.0,
            "ready, the first half-hour carries {first:.2} m³/s to the sea (5)"
        );
        run_for(&mut ready, 4.0 * 3600.0);
        let taken = ready.taken;
        run_for(&mut ready, 1800.0);
        let rate = (ready.taken - taken) / 1800.0;
        assert!(
            rate > 4.5,
            "five hours on, the river carries {rate:.2} m³/s to the sea (5)"
        );
        let balance = ready.stored() + ready.taken - ready.brought;
        assert!(
            balance.abs() < 1e-3 * ready.brought,
            "unbalanced by {balance} m³"
        );
    }

    /// A flat walled patch of land (64 × 64 cells, 2 m up, no sea) under steady rain (`rate` m/s)
    /// at `celsius`, soil holding `cap` m.
    fn rained_on(rate: f64, celsius: f32, cap: f32) -> FarGrid {
        let ground = |x: i64, z: i64| {
            if (0..64).contains(&x) && (0..64).contains(&z) {
                2.0
            } else {
                WALL
            }
        };
        let mut far = FarGrid::new(32.0, -1.0e9, Box::new(ground));
        far.weather = Some(Weather::new(
            Box::new(move |_, _, _| rate),
            Box::new(move |x, z| {
                ((0..64).contains(&x) && (0..64).contains(&z)).then_some((cap, celsius))
            }),
        ));
        far.find_land((0, 0), (63, 63));
        far
    }

    // face-a-only: one face's grid in its own frame.
    #[test]
    fn a_measured_ground_holds_water_back_and_is_saved() {
        // Two cells of water at x 0 run east down the valley; a dam measured at x 3 holds them.
        let wall = |x: i64, z: i64| {
            if (0..8).contains(&x) && z == 0 {
                0.0
            } else {
                WALL
            }
        };
        let grid = || FarGrid::new(32.0, -1.0e9, Box::new(wall));
        let mut far = FarWater::new([grid(), grid()]);
        let g = &mut far.faces[0];
        g.set_measured(3, 0, Some([5.0, -1.0]));
        assert_eq!(g.measured()[&(3, 0)][0], 5.0, "the crest across x");
        assert!(g.measured()[&(3, 0)][1].is_infinite(), "none across z");
        g.set_measured(4, 0, Some([-2.0, -2.0]));
        assert!(
            !g.measured().contains_key(&(4, 0)),
            "never below the seed's"
        );
        g.set_depth(0, 0, 2.0);
        g.set_depth(1, 0, 2.0);
        for _ in 0..600 {
            far.step(1.0);
        }
        let g = &mut far.faces[0];
        assert!(g.cell(5, 0).1 < 1e-6, "past the dam: {} m", g.cell(5, 0).1);
        // Saved and restored: the dam is there again (a fresh grid has the seed's ground).
        let mut bytes = Vec::new();
        far.save(&mut bytes);
        let mut again = FarWater::new([grid(), grid()]);
        let mut at = 0;
        again.restore(&bytes, &mut at).unwrap();
        assert_eq!(at, bytes.len());
        assert_eq!(again.faces[0].measured()[&(3, 0)][0], 5.0);
        for _ in 0..600 {
            again.step(1.0);
        }
        assert!(again.faces[0].cell(5, 0).1 < 1e-6, "past the restored dam");
    }

    fn weather_for(far: &mut FarGrid, secs: f64) {
        let mut t = 0.0;
        while t < secs {
            far.weather_tick(1.0, 72.0);
            far.step(1.0);
            t += 1.0;
        }
    }

    // face-a-only: one face's grid in its own frame.
    #[test]
    fn rain_soaks_in_up_to_the_soils_capacity_then_runs_off() {
        // 36 mm an hour on soil holding 30 mm: dry for the first ~50 minutes (less what dries), then
        // standing water.
        let rate = 0.036 / 3600.0;
        let mut far = rained_on(rate, 20.0, 0.03);
        weather_for(&mut far, 1200.0);
        let w = far.weather.as_ref().unwrap();
        let (soil, snow, cap) = w.cell(10, 10).unwrap();
        assert!(
            soil > 0.0 && soil < cap && snow == 0.0,
            "soaking: {soil} m of {cap}"
        );
        assert_eq!(w.run_off, 0.0, "nothing runs off before the soil is full");
        assert_eq!(far.wet_cells(0.0), 0);
        weather_for(&mut far, 6000.0);
        let w = far.weather.as_ref().unwrap();
        let (soil, _, cap) = w.cell(10, 10).unwrap();
        assert!((soil - cap).abs() < 1e-6, "full: {soil}");
        assert!(
            w.run_off > 0.0 && far.wet_cells(0.0) > 0,
            "the excess stands as water"
        );
        // Every drop accounted for: held in the soil, dried, or run off into the far water.
        let area = 32.0 * 32.0;
        let held = w.held(area);
        let balance = w.fallen - held - w.evaporated - w.run_off;
        assert!(
            balance.abs() < 1e-3 * w.fallen,
            "unbalanced by {balance} m³ of {}",
            w.fallen
        );
        assert!((far.stored() + far.taken - w.run_off).abs() < 1e-3 * w.run_off);
    }

    // face-a-only: as above.
    #[test]
    fn soil_and_snow_are_saved_with_the_far_water() {
        let mut far = rained_on(0.036 / 3600.0, 20.0, 0.03);
        weather_for(&mut far, 1800.0);
        let mut bytes = Vec::new();
        far.save(&mut bytes);
        let mut back = rained_on(0.036 / 3600.0, 20.0, 0.03);
        let mut at = 0;
        back.restore(&bytes, &mut at).expect("the record");
        assert_eq!(at, bytes.len(), "read to its end");
        let (a, b) = (
            far.weather.as_ref().unwrap(),
            back.weather.as_ref().unwrap(),
        );
        assert!(a.held(1024.0) > 0.0);
        assert!(
            (a.held(1024.0) - b.held(1024.0)).abs() < 1e-6,
            "{} vs {}",
            a.held(1024.0),
            b.held(1024.0)
        );
        assert_eq!(a.clock, b.clock);
        assert_eq!(a.cell(10, 10), b.cell(10, 10));
    }

    // face-a-only: as above.
    #[test]
    fn below_freezing_it_snows_and_nothing_runs_off() {
        let mut far = rained_on(0.036 / 3600.0, -5.0, 0.0);
        weather_for(&mut far, 3600.0);
        let w = far.weather.as_ref().unwrap();
        let (soil, snow, _) = w.cell(10, 10).unwrap();
        assert!(snow > 0.03 && soil == 0.0, "snow {snow} m, soil {soil} m");
        assert_eq!(w.run_off, 0.0);
    }

    // face-a-only: as above.
    #[test]
    fn dry_country_makes_no_tiles() {
        let mut far = FarGrid::new(32.0, 0.0, Box::new(|_, _| 50.0));
        far.springs.push(((5000, 5000), 1.0));
        for _ in 0..100 {
            far.step(1.0);
        }
        assert_eq!(
            far.tiles(),
            9,
            "the spring's tile and its eight neighbours only"
        );
    }

    // face-a-only: one face's map; the springs are face-local.
    #[test]
    fn each_river_systems_springs_carry_its_mouth_flow() {
        let g = TerrainGenerator::new(0);
        let map = g.map();
        let springs = head_springs(map);
        assert!(!springs.is_empty(), "seed 0 has river heads");
        // Every system ends at a river that ends in the sea or a lake with no outlet.
        let mouths: f64 = map
            .rivers
            .iter()
            .filter(|r| match r.end {
                RiverEnd::Sea => true,
                RiverEnd::Lake(l) => !map.rivers.iter().any(|o| o.from_lake == l + 1),
                RiverEnd::Joins(_) => false,
            })
            .map(|r| f64::from(r.path.last().map_or(0.0, |v| v.discharge)))
            .sum();
        let total: f64 = springs.iter().map(|s| s.rate).sum();
        assert!(
            (total - mouths).abs() < 1e-3 * mouths.max(1.0),
            "the springs bring {total:.2} m³/s, the mouths carry {mouths:.2}"
        );
    }
}
