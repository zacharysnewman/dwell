//! The water glides between its steps (owner, 2026-12-02: "interpolate water and other physics
//! objects on the client to make it look smoother, since now it's choppy with server physics
//! tick"; "Interpolate, ~100 ms behind"). The grid steps the water at `FLOW.tick_every` server
//! ticks (10 Hz) and a chunk's water mesh is replaced at each change, so the surface jumped. Now a
//! chunk keeps its columns' surface heights as last drawn; when a new water mesh arrives, each of
//! its vertices gets a rise (where the water was drawn minus where it is now, metres, the mesh's
//! own frame) and the shader draws it that far up, shrinking to nothing over one water step
//! (`glide`): the water moves from its old level to its new one, a step behind.
//!
//! The heights are read off the mesh itself (no change to the mesher or its job): a column's
//! height is the mean of its up-facing (or, on face B, down-facing) water triangles' centroids. A
//! vertex on the surface takes the mean rise of the columns round it at its height (within
//! [`JOIN_M`]), one on a wall the rise of the column whose surface it stands at (the wall's top
//! moves with the higher water, its foot with the lower), and one at neither (a wall's foot on the
//! ground) none. Columns past the chunk's edge are read from the neighbour's heights, so the
//! corners two chunks share rise alike.

use dwell_world::ChunkCoord;
use std::collections::HashMap;

/// Columns a side.
const N: usize = dwell_world::CHUNK_SIZE as usize;
/// A vertex within this of a column's surface height (m) is on that surface.
const JOIN_M: f32 = 0.35;

/// How long a glide takes (ms): one water step (`shared/fluids/flow.json` `tickEvery` server
/// ticks).
pub fn glide_ms() -> f64 {
    f64::from(dwell_world::flow::FLOW.tick_every) * 1000.0 / f64::from(dwell_protocol::SIM_HZ)
}

/// How much of a glide begun at `start_ms` is left at `now_ms` (1 at its start, 0 once done).
pub fn remaining(start_ms: f64, now_ms: f64) -> f32 {
    (1.0 - (now_ms - start_ms) / glide_ms()).clamp(0.0, 1.0) as f32
}

/// A chunk's water columns as last drawn.
#[derive(Clone, Debug)]
pub struct Columns {
    /// Each column's surface height now (chunk-local metres, the mesh's frame; NaN: none), x
    /// fastest.
    pub height: Vec<f32>,
    /// How far above `height` it was drawn when the glide began (m).
    pub rise: Vec<f32>,
    /// When the glide began (ms).
    pub start_ms: f64,
}

impl Columns {
    /// Where column `k` is drawn at `now_ms`.
    fn drawn(&self, k: usize, now_ms: f64) -> f32 {
        self.height[k] + self.rise[k] * remaining(self.start_ms, now_ms)
    }
}

/// Each column's surface height from a water mesh (positions and normals per vertex, triangles):
/// the mean of its level-facing triangles' centroid heights; NaN where it has none.
pub fn column_heights(positions: &[f32], normals: &[f32], indices: &[u32]) -> Vec<f32> {
    let mut sum = vec![0.0f32; N * N];
    let mut count = vec![0u32; N * N];
    for tri in indices.chunks_exact(3) {
        let v = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let up = (v.iter().map(|&i| normals[3 * i + 1]).sum::<f32>() / 3.0).abs();
        if up < 0.5 {
            continue; // a wall
        }
        let c = [0, 1, 2].map(|a| v.iter().map(|&i| positions[3 * i + a]).sum::<f32>() / 3.0);
        let (x, z) = (c[0].floor(), c[2].floor());
        if !(0.0..N as f32).contains(&x) || !(0.0..N as f32).contains(&z) {
            continue;
        }
        let k = x as usize + N * z as usize;
        sum[k] += c[1];
        count[k] += 1;
    }
    sum.iter()
        .zip(&count)
        .map(|(s, &n)| if n > 0 { s / n as f32 } else { f32::NAN })
        .collect()
}

/// The glides of the chunks' water.
#[derive(Default)]
pub struct Glides {
    chunks: HashMap<ChunkCoord, Columns>,
}

impl Glides {
    /// A chunk's new water mesh arrived at `now_ms`: its columns' rises (from where they were
    /// drawn to their new heights) and each vertex's rise for the mesh's `rise` stream.
    pub fn arrive(
        &mut self,
        coord: ChunkCoord,
        positions: &[f32],
        normals: &[f32],
        indices: &[u32],
        now_ms: f64,
    ) -> Vec<f32> {
        let height = column_heights(positions, normals, indices);
        let rise: Vec<f32> = match self.chunks.get(&coord) {
            Some(old) => (0..N * N)
                .map(|k| {
                    let was = old.drawn(k, now_ms);
                    if was.is_finite() && height[k].is_finite() {
                        was - height[k]
                    } else {
                        0.0
                    }
                })
                .collect(),
            None => vec![0.0; N * N],
        };
        let columns = Columns {
            height,
            rise,
            start_ms: now_ms,
        };
        let vertex_rise = self.vertex_rises(coord, &columns, positions, normals);
        self.chunks.insert(coord, columns);
        vertex_rise
    }

    /// The chunk's water is gone.
    pub fn remove(&mut self, coord: ChunkCoord) {
        self.chunks.remove(&coord);
    }

    /// How much of the chunk's glide is left at `now_ms` (0: none, or no glide).
    pub fn remaining(&self, coord: ChunkCoord, now_ms: f64) -> f32 {
        self.chunks
            .get(&coord)
            .map_or(0.0, |c| remaining(c.start_ms, now_ms))
    }

    /// Column (x, z) chunk-local, past the edge into the neighbour (same row): its height and rise.
    fn column(&self, coord: ChunkCoord, own: &Columns, x: i32, z: i32) -> Option<(f32, f32)> {
        let n = N as i32;
        let (cx, cz) = (x.div_euclid(n), z.div_euclid(n));
        let k = x.rem_euclid(n) as usize + N * z.rem_euclid(n) as usize;
        let cols = if cx == 0 && cz == 0 {
            own
        } else {
            self.chunks
                .get(&ChunkCoord::new(coord.x + cx, coord.y, coord.z + cz))?
        };
        let h = cols.height[k];
        h.is_finite().then(|| (h, cols.rise[k]))
    }

    fn vertex_rises(
        &self,
        coord: ChunkCoord,
        own: &Columns,
        positions: &[f32],
        normals: &[f32],
    ) -> Vec<f32> {
        (0..positions.len() / 3)
            .map(|i| {
                let [x, y, z] = [0, 1, 2].map(|a| positions[3 * i + a]);
                let up = normals[3 * i + 1].abs() >= 0.5;
                // the columns touching the vertex: round a corner, or the one it lies in
                let (ix, iz) = (x.round(), z.round());
                let corner = (x - ix).abs() < 1e-3 && (z - iz).abs() < 1e-3;
                let cells: Vec<(i32, i32)> = if corner {
                    let (ix, iz) = (ix as i32, iz as i32);
                    vec![(ix - 1, iz - 1), (ix, iz - 1), (ix - 1, iz), (ix, iz)]
                } else {
                    vec![(x.floor() as i32, z.floor() as i32)]
                };
                let near: Vec<(f32, f32)> = cells
                    .iter()
                    .filter_map(|&(cx, cz)| self.column(coord, own, cx, cz))
                    .filter(|(h, _)| (h - y).abs() <= JOIN_M)
                    .collect();
                if near.is_empty() {
                    return 0.0;
                }
                if up {
                    near.iter().map(|(_, r)| r).sum::<f32>() / near.len() as f32
                } else {
                    // a wall: the column whose surface it stands at
                    near.iter()
                        .min_by(|a, b| (a.0 - y).abs().total_cmp(&(b.0 - y).abs()))
                        .map_or(0.0, |(_, r)| *r)
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat water quad over columns x0..x1, z 0..16 at height `h` (two triangles a column).
    fn sheet(h: f32, x0: usize, x1: usize) -> (Vec<f32>, Vec<f32>, Vec<u32>) {
        let (mut p, mut n, mut idx) = (Vec::new(), Vec::new(), Vec::new());
        for z in 0..N {
            for x in x0..x1 {
                let base = (p.len() / 3) as u32;
                for (dx, dz) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                    p.extend([(x + dx) as f32, h, (z + dz) as f32]);
                    n.extend([0.0, 1.0, 0.0]);
                }
                idx.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
            }
        }
        (p, n, idx)
    }

    // face-a-only: heights in the mesh's own frame; face B's down-facing tops count alike (abs).
    #[test]
    fn a_risen_waters_new_mesh_starts_where_the_old_was_drawn_and_glides_down_a_step() {
        // Owner, 2026-12-02 ("Interpolate, ~100 ms behind"): a chunk's water jumped to each new
        // level. A mesh 0.5 m lower than the last starts drawn where the last one was and reaches
        // its own height after one water step. Red before: no glide (drawn at once at the new).
        let mut g = Glides::default();
        let c = ChunkCoord::new(0, 0, 0);
        let (p, n, i) = sheet(5.0, 0, N);
        assert!(
            g.arrive(c, &p, &n, &i, 0.0).iter().all(|r| *r == 0.0),
            "the first: none"
        );
        let (p, n, i) = sheet(4.5, 0, N);
        let t = 1000.0;
        let rise = g.arrive(c, &p, &n, &i, t);
        assert!(
            rise.iter().all(|r| (r - 0.5).abs() < 1e-5),
            "{:?}",
            &rise[..4]
        );
        assert_eq!(g.remaining(c, t), 1.0);
        assert!((g.remaining(c, t + glide_ms() / 2.0) - 0.5).abs() < 1e-5);
        assert_eq!(g.remaining(c, t + glide_ms()), 0.0);
        // A new mesh mid-glide starts where the water was drawn then (4.75), not its old height.
        let (p, n, i) = sheet(4.0, 0, N);
        let rise = g.arrive(c, &p, &n, &i, t + glide_ms() / 2.0);
        assert!(
            rise.iter().all(|r| (r - 0.75).abs() < 1e-4),
            "{:?}",
            &rise[..4]
        );
    }

    // face-a-only: as above.
    #[test]
    fn a_wall_between_two_levels_moves_its_top_with_the_upper_water_and_its_foot_with_the_lower() {
        let mut g = Glides::default();
        let c = ChunkCoord::new(0, 0, 0);
        // upper water over x 0..8 at 6 m, lower over 8..16 at 2 m, then upper 5.5, lower 2.5
        let mesh = |hi: f32, lo: f32| {
            let (mut p, mut n, mut i) = sheet(hi, 0, 8);
            let (p2, n2, i2) = sheet(lo, 8, N);
            let off = (p.len() / 3) as u32;
            p.extend(p2);
            n.extend(n2);
            i.extend(i2.iter().map(|k| k + off));
            // the wall at x = 8, z 0..1: top at hi, foot at lo
            let base = (p.len() / 3) as u32;
            for (y, z) in [(lo, 0.0), (lo, 1.0), (hi, 1.0), (hi, 0.0)] {
                p.extend([8.0, y, z]);
                n.extend([1.0, 0.0, 0.0]);
            }
            i.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            (p, n, i)
        };
        let (p, n, i) = mesh(6.0, 2.0);
        g.arrive(c, &p, &n, &i, 0.0);
        let (p, n, i) = mesh(5.5, 2.5);
        let rise = g.arrive(c, &p, &n, &i, 100.0);
        let wall = rise.len() - 4;
        assert!(
            (rise[wall] + 0.5).abs() < 1e-5,
            "the foot rose with the lower water: {}",
            rise[wall]
        );
        assert!(
            (rise[wall + 2] - 0.5).abs() < 1e-5,
            "the top fell with the upper: {}",
            rise[wall + 2]
        );
    }
}
