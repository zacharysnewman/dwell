//! F1 of the far water (docs/proposals/SPRING_RIVERS.md §10): the coarse grid alone, headless, on a
//! face's natural ground (no river or lake carving), with springs at the map's river heads and the
//! sea a sink. Measures its cost a water second, its memory, how much of the springs' water reaches
//! the sea over time, and writes a map of the water.
//!
//! `cargo run --release -p dwell-sim --example far_water -- [seed] [cell m] [water hours] [out dir]`

use std::time::Instant;

use dwell_sim::watergrid::Grid;
use dwell_world::Face;
use dwell_worldgen::TerrainGenerator;
use dwell_worldgen::worldmap::{NO_LAKE, RiverEnd, WorldMap};

/// A head spring: face-local (x, z) and its rate (m³/s).
struct Spring {
    x: f64,
    z: f64,
    rate: f64,
}

/// One spring per river head (a river not leaving a lake), each its share of its river system's
/// discharge at the mouth by what its own river adds (SPRING_RIVERS.md §8 Q1).
fn springs(map: &WorldMap) -> Vec<Spring> {
    let rivers = &map.rivers;
    let last = |i: usize| f64::from(rivers[i].path.last().map_or(0.0, |v| v.discharge));
    let first = |i: usize| f64::from(rivers[i].path.first().map_or(0.0, |v| v.discharge));
    // What each river adds of its own: its end's discharge less what flows into it.
    let mut own: Vec<f64> = (0..rivers.len()).map(last).collect();
    for (i, r) in rivers.iter().enumerate() {
        if let RiverEnd::Joins(j) = r.end {
            own[j as usize] -= last(i);
        }
        if r.from_lake != NO_LAKE {
            own[i] -= first(i);
        }
    }
    // Downstream of each river: the river it joins, or the one leaving the lake it ends in.
    let out_of_lake = |l: u16| rivers.iter().position(|r| r.from_lake == l + 1);
    let down = |i: usize| match rivers[i].end {
        RiverEnd::Joins(j) => Some(j as usize),
        RiverEnd::Lake(l) => out_of_lake(l),
        RiverEnd::Sea => None,
    };
    let root = |mut i: usize| {
        for _ in 0..rivers.len() {
            match down(i) {
                Some(j) if j != i => i = j,
                _ => break,
            }
        }
        i
    };
    let heads: Vec<usize> = (0..rivers.len())
        .filter(|&i| rivers[i].from_lake == NO_LAKE && !rivers[i].path.is_empty())
        .collect();
    let mut weight = std::collections::HashMap::<usize, f64>::new();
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
            Spring {
                x: f64::from(v.x),
                z: f64::from(v.z),
                rate: last(t) * share,
            }
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seed: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
    let cell: f64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(32.0);
    let hours: f64 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(1.0);
    let out = args.get(3).cloned().unwrap_or_else(|| ".".into());

    let t0 = Instant::now();
    let g = TerrainGenerator::new(dwell_worldgen::bifacial::face_seed(seed, Face::A));
    let map = g.map().clone();
    let world = g.world();
    let radius = map.size.world_radius_m() as f64;
    let n = (2.0 * radius / cell).ceil() as usize;
    let x0 = -radius + 0.5 * cell;
    println!(
        "seed {seed}, face A, cell {cell} m, grid {n} × {n}, map {:.1} s",
        t0.elapsed().as_secs_f64()
    );

    let t1 = Instant::now();
    let mut grid = Grid::new(n, n);
    grid.params.cell = cell as f32;
    let sea = dwell_world::SEA_LEVEL_M as f32;
    let mut land = 0usize;
    let rows: Vec<Vec<(f32, bool)>> = {
        use std::sync::Mutex;
        let rows = Mutex::new(vec![Vec::new(); n]);
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..std::thread::available_parallelism().map_or(4, |p| p.get()) {
                s.spawn(|| {
                    loop {
                        let z = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if z >= n {
                            break;
                        }
                        let row: Vec<(f32, bool)> = (0..n)
                            .map(|x| {
                                let (wx, wz) = (x0 + x as f64 * cell, x0 + z as f64 * cell);
                                let inside = world.inside_disc(wx as i64, wz as i64);
                                let h = if inside {
                                    g.ground_without_water(wx as i32, wz as i32).unwrap_or(1e4)
                                } else {
                                    1e4
                                };
                                (h, inside)
                            })
                            .collect();
                        rows.lock().unwrap()[z] = row;
                    }
                });
            }
        });
        rows.into_inner().unwrap()
    };
    for (z, row) in rows.iter().enumerate() {
        for (x, &(h, inside)) in row.iter().enumerate() {
            let i = grid.at(x, z);
            grid.ground[i] = h;
            if inside && h <= sea {
                grid.sinks.push(i);
            } else if inside {
                land += 1;
            }
        }
    }
    println!(
        "ground: {land} land cells of {}, {:.1} s; grid memory {:.0} MB",
        n * n,
        t1.elapsed().as_secs_f64(),
        (n * n * 4 * 7) as f64 / 1e6
    );

    let sp = springs(&map);
    let total: f64 = sp.iter().map(|s| s.rate).sum();
    for s in &sp {
        let x = ((s.x - x0) / cell).round() as usize;
        let z = ((s.z - x0) / cell).round() as usize;
        if x < n && z < n {
            let i = grid.at(x, z);
            grid.springs.push((i, s.rate as f32));
        }
    }
    println!(
        "springs: {} at the river heads, {total:.0} m³/s in all",
        grid.springs.len()
    );

    let wet = |g: &Grid| g.depth.iter().filter(|&&d| d > 0.05).count();
    let end = hours * 3600.0;
    let report = 3600.0;
    let (mut t, mut next) = (0.0f64, report);
    let (mut taken0, mut brought0) = (0.0, 0.0);
    let run = Instant::now();
    let mut wall = 0.0;
    let mut deepest = 0.01f32;
    while t < end {
        let dt = f64::from(grid.step_limit(deepest)).min(5.0);
        let s = Instant::now();
        deepest = grid.step_tiles(dt as f32);
        wall += s.elapsed().as_secs_f64();
        t += dt;
        if t >= next {
            println!(
                "t {:>5.1} h: {:.2} ms a water s, wet {} cells, stored {:.2e} m³, into the sea {:.0} m³/s ({:.0}% of the springs)",
                t / 3600.0,
                1e3 * wall / t,
                wet(&grid),
                grid.stored(),
                (grid.taken - taken0) / report,
                100.0 * (grid.taken - taken0) / (grid.brought - brought0).max(1.0)
            );
            taken0 = grid.taken;
            brought0 = grid.brought;
            next += report;
        }
    }
    println!(
        "ran {hours} water h in {:.1} s wall",
        run.elapsed().as_secs_f64()
    );

    // The map: land grey by height, the sea dark, water blue by depth, springs red.
    let mut ppm = format!("P6 {n} {n} 255\n").into_bytes();
    let spring_cells: std::collections::HashSet<usize> = grid.springs.iter().map(|s| s.0).collect();
    for i in 0..n * n {
        let (h, d) = (grid.ground[i], grid.depth[i]);
        let px = if h >= 1e4 {
            [0, 0, 0]
        } else if spring_cells.contains(&i) {
            [230, 40, 40]
        } else if h <= sea {
            [20, 30, 70]
        } else if d > 0.05 {
            let k = (d / 5.0).min(1.0);
            [
                (60.0 * (1.0 - k)) as u8,
                (140.0 * (1.0 - k) + 60.0) as u8,
                255,
            ]
        } else {
            let v = (90.0 + (h - sea) / 6.0).clamp(60.0, 240.0) as u8;
            [v, v, v]
        };
        ppm.extend_from_slice(&px);
    }
    let path = format!("{out}/far_water_seed{seed}_{cell}m_{hours}h.ppm");
    std::fs::write(&path, ppm).expect("write the map");
    println!("map: {path}");
}
