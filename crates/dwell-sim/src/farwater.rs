//! The far water (docs/proposals/SPRING_RIVERS.md §10): one face's water over the whole disc on
//! big cells (32 m: one column of terrain chunks), by the same law as `watergrid.rs`
//! ([`face_flow`]), stored in tiles of [`T`] × [`T`] cells made only where water has been, so dry
//! country costs neither time nor memory. A tile's ground is sampled when it is made.
//!
//! Cells are addressed by face-local cell coordinates (`cx`, `cz`): cell (cx, cz) covers x in
//! `[cx·cell, (cx + 1)·cell)` and z likewise. Ground at or below `sea` is the sea: water reaching it
//! is taken (the sea is a held level). Ground at [`WALL`] or above (outside the disc) is a wall.

use std::collections::HashMap;

use crate::watergrid::{Params, face_flow};

/// Cells a tile side.
pub const T: usize = 32;
const TA: usize = T * T;
/// Ground at or above this is a wall (outside the world's disc).
pub const WALL: f32 = 1.0e4;

/// A tile: its cells' ground, depth and the discharges across their +x and +z faces.
struct Tile {
    ground: Box<[f32; TA]>,
    depth: Box<[f32; TA]>,
    qx: Box<[f32; TA]>,
    qz: Box<[f32; TA]>,
    /// This step's flows and scales (scratch).
    nqx: Box<[f32; TA]>,
    nqz: Box<[f32; TA]>,
    scale: Box<[f32; TA]>,
    wet: bool,
}

/// The ground of a face's far cell (cx, cz): its surface (m, face-local), `WALL` outside.
pub type GroundFn = Box<dyn Fn(i64, i64) -> f32 + Send + Sync>;

/// One face's far water.
pub struct FarGrid {
    pub params: Params,
    /// The sea's level (m, face-local): ground at or below it takes the water.
    pub sea: f32,
    tiles: Vec<Tile>,
    index: HashMap<(i64, i64), usize>,
    ground_of: GroundFn,
    /// Springs: (cx, cz) and m³/s.
    pub springs: Vec<((i64, i64), f32)>,
    /// m³ brought in by springs and taken by the sea so far.
    pub brought: f64,
    pub taken: f64,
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
            index: HashMap::new(),
            ground_of,
            springs: Vec::new(),
            brought: 0.0,
            taken: 0.0,
        }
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
        for (l, g) in ground.iter_mut().enumerate() {
            *g = (self.ground_of)(
                k.0 * T as i64 + (l % T) as i64,
                k.1 * T as i64 + (l / T) as i64,
            );
        }
        let z = || Box::new([0.0f32; TA]);
        self.tiles.push(Tile {
            ground,
            depth: z(),
            qx: z(),
            qz: z(),
            nqx: z(),
            nqz: z(),
            scale: Box::new([1.0; TA]),
            wet: false,
        });
        let t = self.tiles.len() - 1;
        self.index.insert(k, t);
        t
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
        let l = z * T + x;
        let before = self.tiles[t].depth[l];
        self.tiles[t].depth[l] = d.max(0.0);
        if d > 0.0 {
            self.tiles[t].wet = true;
        }
        f64::from(d.max(0.0) - before) * f64::from(self.params.cell * self.params.cell)
    }

    /// The water stored (m³).
    pub fn stored(&self) -> f64 {
        let a = f64::from(self.params.cell * self.params.cell);
        self.tiles
            .iter()
            .map(|t| t.depth.iter().map(|&d| f64::from(d)).sum::<f64>() * a)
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
            self.tiles[t].depth[z * T + x] += rate * dt / area;
            self.tiles[t].wet = true;
            self.brought += f64::from(rate * dt);
        }
        // The active tiles: wet ones and their eight neighbours (made as needed), each with its
        // four neighbours' indices (east +x, west, south +z, north) where they exist.
        let wet: Vec<(i64, i64)> = self
            .index
            .iter()
            .filter(|(_, t)| self.tiles[**t].wet)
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
        for (&t, nb) in active.iter().zip(&nbs) {
            let tiles = &self.tiles;
            let tile = &tiles[t];
            let face = |n: Option<(usize, usize)>, l: usize, q: f32| -> f32 {
                let Some((nt, nl)) = n else { return 0.0 };
                let (g, d) = (tile.ground[l], tile.depth[l]);
                let (ng, nd) = (tiles[nt].ground[nl], tiles[nt].depth[nl]);
                if d <= 0.0 && nd <= 0.0 {
                    return 0.0;
                }
                face_flow(p, g + d, ng + nd, g.max(ng), q, dt)
            };
            for l in 0..TA {
                bx[l] = face(east(t, nb, l), l, tile.qx[l]);
                bz[l] = face(south(t, nb, l), l, tile.qz[l]);
            }
            self.tiles[t].nqx.copy_from_slice(&bx);
            self.tiles[t].nqz.copy_from_slice(&bz);
        }
        // No cell sends more than it holds.
        for (&t, nb) in active.iter().zip(&nbs) {
            let tiles = &self.tiles;
            let tile = &tiles[t];
            for l in 0..TA {
                let w = west(t, nb, l).map_or(0.0, |(a, b)| tiles[a].nqx[b]);
                let n = north(t, nb, l).map_or(0.0, |(a, b)| tiles[a].nqz[b]);
                let out =
                    (tile.nqx[l].max(0.0) + tile.nqz[l].max(0.0) + (-w).max(0.0) + (-n).max(0.0))
                        * width
                        * dt;
                let have = tile.depth[l] * area;
                bx[l] = if out > have { have / out } else { 1.0 };
            }
            self.tiles[t].scale.copy_from_slice(&bx);
        }
        for (&t, nb) in active.iter().zip(&nbs) {
            let tiles = &self.tiles;
            let tile = &tiles[t];
            for l in 0..TA {
                let (qx, qz) = (tile.nqx[l], tile.nqz[l]);
                bx[l] = if qx > 0.0 {
                    qx * tile.scale[l]
                } else {
                    qx * east(t, nb, l).map_or(1.0, |(a, b)| tiles[a].scale[b])
                };
                bz[l] = if qz > 0.0 {
                    qz * tile.scale[l]
                } else {
                    qz * south(t, nb, l).map_or(1.0, |(a, b)| tiles[a].scale[b])
                };
            }
            // The scaled flows go into nqx/nqz (no one reads the scale's inputs again), then qx.
            self.tiles[t].nqx.copy_from_slice(&bx);
            self.tiles[t].nqz.copy_from_slice(&bz);
        }
        for &t in &active {
            let tile = &mut self.tiles[t];
            std::mem::swap(&mut tile.qx, &mut tile.nqx);
            std::mem::swap(&mut tile.qz, &mut tile.nqz);
        }
        let k = width * dt / area;
        let mut deepest = 0.01f32;
        for (&t, nb) in active.iter().zip(&nbs) {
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
            for (l, &net) in bx.iter().enumerate() {
                let mut d = (tile.depth[l] + net * k).max(0.0);
                if tile.ground[l] <= sea && d > 0.0 {
                    self.taken += f64::from(d * area);
                    d = 0.0;
                }
                tile.depth[l] = d;
                wet |= d > 0.0;
                deepest = deepest.max(d);
            }
            tile.wet = wet;
        }
        deepest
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
}
