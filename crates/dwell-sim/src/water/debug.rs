//! Debug water's view (docs/WATER_DEBUG.md; owner, 2026-12-18: "a simple and performant
//! representation of water that always shows where it actually is, at what volume, flowing in what
//! direction"): the grid's own state round a player, as boxes for clients to draw. A view: it reads
//! the water and changes nothing.
//!
//! - **Near columns:** within `fineM` each its own 1 m box, within `midM` 4 × 4 m boxes, within
//!   `coarseM` 16 × 16 m boxes (each column's box picked by its 16 m block's centre, then its 4 m
//!   block's, so boxes never overlap). A box's depth is its columns' water over its area (its volume
//!   ÷ its area), its floor the mean of its wet columns' floors, its flow their momentum over their
//!   water, its soil the mean fill of its soil columns; asleep if none of its chunks is awake, held
//!   if most of its water is.
//! - **Owed:** each near chunk owing water it has not put on its columns.
//! - **Far cells:** the far water's 32 m cells within `farM` that loaded world doesn't cover.
//! - **Rain:** the weather's cells within `radiusCells`, and what fell on the loaded columns over
//!   the last minute ([`RainLog`]).

use std::collections::VecDeque;

use dwell_look::water_debug::WATER_DEBUG;
use dwell_protocol::{
    WATER_DEBUG_ASLEEP, WATER_DEBUG_FAR, WATER_DEBUG_HELD, WaterDebug, WaterDebugBox,
    WaterDebugOwed, WaterDebugRain, WaterDebugTotals,
};

use super::*;

/// The window the rain's totals are over (s).
const WINDOW_S: f64 = 60.0;

/// What rain did on the loaded columns (m³, summed): fell, went into the soil as it fell, was left
/// standing on the ground; and samples of them over the last minute.
#[derive(Debug, Default)]
pub struct RainLog {
    pub fallen: f64,
    pub into_soil: f64,
    pub stood: f64,
    samples: VecDeque<(f64, [f64; 3])>,
}

impl RainLog {
    /// The counts now, standing water soaked since (`soaked`) counted as soaked.
    fn now(&self, soaked: f64) -> [f64; 3] {
        [self.fallen, self.into_soil + soaked, self.stood]
    }

    /// Keeps a sample at water time `t` (one a second at most) and drops those past the window.
    pub(super) fn sample(&mut self, t: f64, soaked: f64) {
        if self.samples.back().is_some_and(|s| t - s.0 < 1.0) {
            return;
        }
        let now = self.now(soaked);
        self.samples.push_back((t, now));
        while self.samples.front().is_some_and(|s| t - s.0 > WINDOW_S) {
            self.samples.pop_front();
        }
    }

    /// The span (s) the samples cover up to `t` and what fell, soaked and stood over it (m³).
    fn window(&self, t: f64, soaked: f64) -> (f32, [f32; 3]) {
        let now = self.now(soaked);
        match self.samples.front() {
            Some(&(t0, c)) => ((t - t0) as f32, [0, 1, 2].map(|i| (now[i] - c[i]) as f32)),
            None => (0.0, [0.0; 3]),
        }
    }
}

/// A box's sums while its columns are gathered.
#[derive(Default)]
struct Acc {
    wet: u32,
    floor_wet: f64,
    floor_all: f64,
    cols: u32,
    depth: f64,
    held: f64,
    mom: [f64; 2],
    awake: bool,
    soil: f64,
    soil_cols: u32,
}

impl Water {
    /// Debug water's view round the point (`x`, `z`) on face B (`face_b`) or A (face-local m).
    pub fn debug_view(&self, face_b: bool, x: f64, z: f64) -> WaterDebug {
        let tun = WATER_DEBUG;
        let (ox, oz) = (x.floor() as i32, z.floor() as i32);
        let dist = |cx: f64, cz: f64| ((cx - x).powi(2) + (cz - z).powi(2)).sqrt() as f32;
        let min_depth = tun.min_depth_m;
        let mut acc: HashMap<(i32, i32, i32), Acc> = HashMap::default();
        let mut owed = Vec::new();
        let reach = tun.coarse_m + CS as f32 * 1.5;
        for k in &self.chunks {
            if k.f.is_b() != face_b {
                continue;
            }
            let (kx, kz) = (k.cx * CS, k.cz * CS);
            let half = CS as f64 / 2.0;
            if dist(f64::from(kx) + half, f64::from(kz) + half) > reach {
                continue;
            }
            let mut floors = (0.0f64, 0u32);
            for l in 0..CA {
                let floor = k.w.floor[l];
                if floor.is_nan() {
                    continue;
                }
                floors.0 += f64::from(floor);
                floors.1 += 1;
                let (cx, cz) = k.xz(l);
                let depth = k.w.depth[l];
                let below = row_of_m(f64::from(floor)) - 1;
                let fill = self
                    .cells
                    .get(cell(k.f, cx, below, cz))
                    .and_then(cells::soil_of)
                    .filter(|&(_, cap)| cap > 0.0)
                    .map(|(_, cap)| (k.soil[l] / cap).clamp(0.0, 1.0));
                if depth <= min_depth && fill.is_none() {
                    continue;
                }
                let Some(size) = box_size(cx, cz, &dist) else {
                    continue;
                };
                let key = (cx.div_euclid(size) * size, cz.div_euclid(size) * size, size);
                let a = acc.entry(key).or_default();
                a.cols += 1;
                a.floor_all += f64::from(floor);
                a.awake |= k.awake;
                if let Some(fill) = fill {
                    a.soil += f64::from(fill);
                    a.soil_cols += 1;
                }
                if depth > min_depth {
                    let d = f64::from(depth);
                    a.wet += 1;
                    a.floor_wet += f64::from(floor);
                    a.depth += d;
                    let v = if k.held[l] {
                        a.held += d;
                        k.river[l].map(|v| f64::from(v) * d)
                    } else {
                        [f64::from(k.w.hu[l]), f64::from(k.w.hv[l])]
                    };
                    a.mom[0] += v[0];
                    a.mom[1] += v[1];
                }
            }
            if k.owed.abs() > 1e-6 && floors.1 > 0 {
                owed.push(WaterDebugOwed {
                    dx: clamp16(kx - ox),
                    dz: clamp16(kz - oz),
                    size: CS as u8,
                    level: (floors.0 / f64::from(floors.1)) as f32,
                    owed: k.owed as f32,
                });
            }
        }
        let mut boxes: Vec<(f32, WaterDebugBox)> = acc
            .into_iter()
            .map(|((bx, bz, size), a)| {
                let area = f64::from(size * size);
                let floor = if a.wet > 0 {
                    a.floor_wet / f64::from(a.wet)
                } else {
                    a.floor_all / f64::from(a.cols)
                };
                let flow = if a.depth > 0.0 {
                    a.mom.map(|m| (m / a.depth) as f32)
                } else {
                    [0.0; 2]
                };
                let mut flags = 0;
                if !a.awake {
                    flags |= WATER_DEBUG_ASLEEP;
                }
                if a.held * 2.0 > a.depth && a.depth > 0.0 {
                    flags |= WATER_DEBUG_HELD;
                }
                let soil = if a.soil_cols > 0 {
                    1 + (254.0 * a.soil / f64::from(a.soil_cols)).round() as u8
                } else {
                    0
                };
                let h = size as f64 / 2.0;
                (
                    dist(f64::from(bx) + h, f64::from(bz) + h),
                    WaterDebugBox {
                        dx: clamp16(bx - ox),
                        dz: clamp16(bz - oz),
                        size: size as u8,
                        flags,
                        floor: floor as f32,
                        depth: (a.depth / area) as f32,
                        flow,
                        soil,
                    },
                )
            })
            .collect();
        let mut rain = Vec::new();
        let mut totals = WaterDebugTotals::default();
        if let Some(far) = &self.far {
            let g = &far.faces[usize::from(face_b)];
            let cell = g.params.cell;
            let (pcx, pcz) = (
                (x / f64::from(cell)).floor() as i64,
                (z / f64::from(cell)).floor() as i64,
            );
            let r = (tun.far_m / cell).ceil() as i64;
            for cz in pcz - r..=pcz + r {
                for cx in pcx - r..=pcx + r {
                    let h = f64::from(cell) / 2.0;
                    let (mx, mz) = (cx as f64 * f64::from(cell), cz as f64 * f64::from(cell));
                    let d = dist(mx + h, mz + h);
                    if d > tun.far_m {
                        continue;
                    }
                    let Some((ground, depth, q, covered, asleep)) = g.debug_cell(cx, cz) else {
                        continue;
                    };
                    if covered || depth <= min_depth || ground >= crate::farwater::WALL {
                        continue;
                    }
                    let mut flags = WATER_DEBUG_FAR;
                    if asleep {
                        flags |= WATER_DEBUG_ASLEEP;
                    }
                    boxes.push((
                        d,
                        WaterDebugBox {
                            dx: clamp16(mx as i32 - ox),
                            dz: clamp16(mz as i32 - oz),
                            size: cell.clamp(1.0, 255.0) as u8,
                            flags,
                            floor: ground,
                            depth,
                            flow: q.map(|q| q / depth.max(0.01)),
                            soil: 0,
                        },
                    ));
                }
            }
            if let Some(w) = &g.weather {
                let mm_h = |rate: f64| (rate * 1000.0 * 3600.0) as f32;
                let snow_below = dwell_look::weather::WEATHER.snow_below_c as f32;
                let r = i64::from(tun.rain.radius_cells);
                for cz in pcz - r..=pcz + r {
                    for cx in pcx - r..=pcx + r {
                        let ground = g.generated(cx, cz);
                        if ground >= crate::farwater::WALL {
                            continue;
                        }
                        let (rate, celsius) = w.rate_at(cx, cz);
                        let snow = celsius.is_some_and(|c| c < snow_below);
                        if cx == pcx && cz == pcz {
                            totals.here_mm_h = mm_h(rate);
                            totals.here_snow = snow;
                        }
                        rain.push(WaterDebugRain {
                            cx: cx as i32,
                            cz: cz as i32,
                            cell: cell.clamp(1.0, 255.0) as u8,
                            ground,
                            mm_h: mm_h(rate),
                            snow,
                        });
                    }
                }
            }
        }
        boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
        boxes.truncate(tun.max_entries as usize);
        let (window_s, [fallen, soaked, run_off]) = self.rain_log.window(self.t, self.soaked);
        totals.window_s = window_s;
        totals.fallen = fallen;
        totals.soaked = soaked;
        totals.run_off = run_off;
        WaterDebug {
            face_b,
            x0: ox,
            z0: oz,
            boxes: boxes.into_iter().map(|b| b.1).collect(),
            owed,
            rain,
            totals,
        }
    }
}

/// The side (m) of the box column (`cx`, `cz`) goes into by its distance (`dist` of a point), or
/// None past `coarseM`: its 16 m block's centre picks 16 or finer, then its 4 m block's 4 or 1.
fn box_size(cx: i32, cz: i32, dist: &impl Fn(f64, f64) -> f32) -> Option<i32> {
    let tun = WATER_DEBUG;
    let centre = |s: i32| {
        let h = f64::from(s) / 2.0;
        dist(
            f64::from(cx.div_euclid(s) * s) + h,
            f64::from(cz.div_euclid(s) * s) + h,
        )
    };
    let d16 = centre(16);
    if d16 > tun.coarse_m {
        return None;
    }
    if d16 > tun.mid_m {
        return Some(16);
    }
    Some(if centre(4) > tun.fine_m { 4 } else { 1 })
}

fn clamp16(v: i32) -> i16 {
    v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}
