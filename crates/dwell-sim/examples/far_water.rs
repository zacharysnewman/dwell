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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let seed: u64 = args.first().and_then(|a| a.parse().ok()).unwrap_or(0);
    let cell: f64 = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(32.0);
    let hours: f64 = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(1.0);
    let out = args.get(3).cloned().unwrap_or_else(|| ".".into());

    if std::env::var("FAR_SPRINGS").is_ok() {
        // Each face A spring: where, its rate and the natural ground there (for a look in game).
        let g = TerrainGenerator::new(dwell_worldgen::bifacial::face_seed(seed, Face::A));
        let mut sp = dwell_sim::farwater::head_springs(g.map());
        sp.sort_by(|a, b| b.rate.total_cmp(&a.rate));
        for s in sp.iter().take(12) {
            let ground = g
                .ground_without_water(s.x as i32, s.z as i32)
                .unwrap_or(f32::NAN);
            println!(
                "spring x {:.0} z {:.0}: {:.2} m³/s, ground {ground:.1} m",
                s.x, s.z, s.rate
            );
        }
        // The biggest mouths (rivers ending in the sea).
        let mut mouths: Vec<_> = g
            .map()
            .rivers
            .iter()
            .filter(|r| r.end == dwell_worldgen::worldmap::RiverEnd::Sea)
            .filter_map(|r| r.path.last().copied())
            .collect();
        mouths.sort_by(|a, b| b.discharge.total_cmp(&a.discharge));
        for v in mouths.iter().take(4) {
            println!("mouth x {:.0} z {:.0}: {:.2} m³/s", v.x, v.z, v.discharge);
        }
        return;
    }
    if std::env::var("FAR_RAINSPOT").is_ok() {
        // Where it rains on face A from 60 to 240 world seconds in (the storms on the game clock
        // of the default 20-minute day): every km, the spots raining the whole time, wettest first.
        let terrain = dwell_worldgen::BifacialTerrain::new(seed);
        let local = terrain.local(Face::A);
        let clouds = &dwell_look::clouds::CLOUDS;
        let wseed = dwell_look::weather_field::face_seed(seed, false);
        let ground = |x: f64, z: f64| local.map_height(x, z);
        let depth = (
            clouds.weather_field.depth_min,
            clouds.weather_field.depth_max,
        );
        let mut spots = Vec::new();
        for zi in -45..=45 {
            for xi in -45..=45 {
                let (x, z) = (f64::from(xi) * 1000.0, f64::from(zi) * 1000.0);
                let Some(h) = ground(x, z) else { continue };
                if h <= 5.0 {
                    continue;
                }
                let mut least = f64::INFINITY;
                for t in [60.0, 120.0, 180.0, 240.0] {
                    let c =
                        dwell_look::weather_field::cell_at(clouds, wseed, x, z, t * 72.0, &ground);
                    let p = dwell_look::weather::precipitation(
                        &dwell_look::weather::WEATHER,
                        &c,
                        depth,
                        10.0,
                    );
                    least = least.min(p.rate * 3.6e6);
                }
                if least > 0.0 {
                    spots.push((least, x, z, h));
                }
            }
        }
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("{} km cells rain throughout", spots.len());
        for (r, x, z, h) in spots.iter().take(5) {
            println!("x {x} z {z}: at least {r:.1} mm/h, ground {h:.0} m over sea");
        }
        return;
    }
    if std::env::var("FAR_WEATHER").is_ok() {
        weather_run(
            seed,
            args.get(2).and_then(|a| a.parse().ok()).unwrap_or(1.0),
        );
        return;
    }
    if std::env::var("FAR_WORLD").is_ok() {
        world_start(seed);
        return;
    }
    let t0 = Instant::now();
    let g = TerrainGenerator::new(dwell_worldgen::bifacial::face_seed(seed, Face::A));
    let map = g.map().clone();
    let world = g.world();
    let radius = map.size.world_radius_m() as f64;
    let n = (2.0 * radius / cell).ceil() as usize;
    // Cell centres on whole multiples of the cell plus a half (the far grid's cells: cx·cell + cell/2).
    let x0 = -(radius / cell).ceil() * cell + 0.5 * cell;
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

    let sp = dwell_sim::farwater::head_springs(&map);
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

    if std::env::var("FAR_FILL").is_ok() {
        let depth = fill_analysis(&grid, &sea_mask(&grid), cell);
        if std::env::var("FAR_READY").is_err() {
            return;
        }
        grid.depth = depth;
        if std::env::var("FAR_SPARSE").is_ok() {
            sparse(&grid, &g, x0, cell, hours);
            return;
        }
    }
    let wet = |g: &Grid| g.depth.iter().filter(|&&d| d > 0.05).count();
    let end = hours * 3600.0;
    let report = 600.0;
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

fn sea_mask(g: &Grid) -> Vec<bool> {
    let mut m = vec![false; g.w * g.h];
    for &i in &g.sinks {
        m[i] = true;
    }
    m
}

/// How long the springs take to reach the sea over the natural ground: a priority flood from the
/// sea gives each land cell its spill level and its way down (the cell it was reached from); the
/// ponds are the cells below their spill level. Each spring's way to the sea crosses ponds in
/// turn; a pond fills at the springs' rate that reach it, and a spring's water reaches the sea once
/// every pond on its way is full (an estimate: ponds in turn, the flow's own travel time ignored).
fn fill_analysis(g: &Grid, sea: &[bool], cell: f64) -> Vec<f32> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let (w, h) = (g.w, g.h);
    let n = w * h;
    let area = cell * cell;
    let t = Instant::now();
    let mut level = vec![f32::INFINITY; n];
    let mut down = vec![u32::MAX; n];
    let mut heap = BinaryHeap::new();
    let key = |v: f32| Reverse(v.to_bits() as i64 ^ if v < 0.0 { 0x7fff_ffff } else { 0 });
    for i in 0..n {
        if sea[i] {
            level[i] = g.ground[i];
            heap.push((key(level[i]), i as u32));
        }
    }
    while let Some((_, i)) = heap.pop() {
        let i = i as usize;
        let (x, z) = (i % w, i / w);
        let mut nb = [usize::MAX; 4];
        if x > 0 {
            nb[0] = i - 1;
        }
        if x + 1 < w {
            nb[1] = i + 1;
        }
        if z > 0 {
            nb[2] = i - w;
        }
        if z + 1 < h {
            nb[3] = i + w;
        }
        for j in nb {
            if j != usize::MAX && level[j].is_infinite() && g.ground[j] < 1e4 {
                level[j] = g.ground[j].max(level[i]);
                down[j] = i as u32;
                heap.push((key(level[j]), j as u32));
            }
        }
    }
    // Ponds: connected cells under their spill level.
    let mut pond = vec![u32::MAX; n];
    let mut volume: Vec<f64> = Vec::new();
    for i in 0..n {
        if pond[i] != u32::MAX || sea[i] || level[i].is_infinite() || level[i] - g.ground[i] < 0.01
        {
            continue;
        }
        let id = volume.len() as u32;
        let mut v = 0.0;
        let mut stack = vec![i];
        pond[i] = id;
        while let Some(c) = stack.pop() {
            v += f64::from(level[c] - g.ground[c]) * area;
            let (x, z) = (c % w, c / w);
            for (ok, j) in [
                (x > 0, c.wrapping_sub(1)),
                (x + 1 < w, c + 1),
                (z > 0, c.wrapping_sub(w)),
                (z + 1 < h, c + w),
            ] {
                if ok
                    && pond[j] == u32::MAX
                    && !sea[j]
                    && level[j].is_finite()
                    && level[j] - g.ground[j] >= 0.01
                {
                    pond[j] = id;
                    stack.push(j);
                }
            }
        }
        volume.push(v);
    }
    // Each spring's ponds on its way down, and each pond's inflow.
    let mut inflow = vec![0.0f64; volume.len()];
    let mut paths: Vec<(f64, Vec<u32>)> = Vec::new();
    for &(s, rate) in &g.springs {
        let mut seen = Vec::new();
        let mut c = s;
        for _ in 0..n {
            if sea[c] || down[c] == u32::MAX {
                break;
            }
            let p = pond[c];
            if p != u32::MAX && seen.last() != Some(&p) && !seen.contains(&p) {
                seen.push(p);
            }
            c = down[c] as usize;
        }
        for &p in &seen {
            inflow[p as usize] += f64::from(rate);
        }
        paths.push((f64::from(rate), seen));
    }
    let crossed: std::collections::BTreeSet<u32> =
        paths.iter().flat_map(|p| p.1.iter().copied()).collect();
    let vol: f64 = crossed.iter().map(|&p| volume[p as usize]).sum();
    let mut days: Vec<f64> = paths
        .iter()
        .map(|(_, ps)| {
            ps.iter()
                .map(|&p| volume[p as usize] / inflow[p as usize].max(1e-6))
                .sum::<f64>()
                / 86400.0
        })
        .collect();
    days.sort_by(f64::total_cmp);
    let q = |f: f64| days[((days.len() - 1) as f64 * f) as usize];
    let biggest = crossed
        .iter()
        .map(|&p| volume[p as usize])
        .fold(0.0, f64::max);
    println!(
        "fill: flood {:.1} s; {} ponds in all ({:.2e} m³), {} on the springs' ways ({vol:.2e} m³, the largest {biggest:.2e} m³)",
        t.elapsed().as_secs_f64(),
        volume.len(),
        volume.iter().sum::<f64>(),
        crossed.len()
    );
    println!(
        "time for a spring's water to reach the sea (days of play at real time): fastest {:.1}, 25% {:.1}, median {:.1}, 75% {:.1}, slowest {:.1}",
        q(0.0),
        q(0.25),
        q(0.5),
        q(0.75),
        q(1.0)
    );
    // The ready fill: the ponds on the springs' ways full to their spill levels.
    let mut depth = vec![0.0f32; n];
    let mut cells = 0usize;
    for i in 0..n {
        if pond[i] != u32::MAX && crossed.contains(&pond[i]) {
            depth[i] = level[i] - g.ground[i];
            cells += 1;
        }
    }
    println!(
        "ready fill: {cells} cells under water ({:.1} km²)",
        cells as f64 * area / 1e6
    );
    depth
}

/// The ready state on the sparse far grid (`dwell_sim::farwater`), timed.
fn sparse(grid: &Grid, g: &TerrainGenerator, x0: f64, cell: f64, hours: f64) {
    use dwell_sim::farwater::{FarGrid, WALL};
    let terrain = g.clone();
    let world = g.world();
    let half = 0.5 * cell;
    let ground = move |cx: i64, cz: i64| {
        let (x, z) = (cx as f64 * cell + half, cz as f64 * cell + half);
        if !world.inside_disc(x as i64, z as i64) {
            return WALL;
        }
        terrain
            .ground_without_water(x as i32, z as i32)
            .unwrap_or(WALL)
    };
    let sea = dwell_world::SEA_LEVEL_M as f32;
    let mut far = FarGrid::new(cell as f32, sea, Box::new(ground));
    let flow = &dwell_world::flow::FLOW;
    far.sleep_band = flow.sleep_band_m as f32;
    far.calm_s = flow.calm_s as f32;
    far.wake_band = flow.wake_band_m as f32;
    // The dense grid's cell (i, j) is centred on x0 + i·cell: far cell cx = i + offset.
    let off = ((x0 - half) / cell).round() as i64;
    let t = Instant::now();
    for (i, &d) in grid.depth.iter().enumerate() {
        if d > 0.0 {
            far.set_depth((i % grid.w) as i64 + off, (i / grid.w) as i64 + off, d);
        }
    }
    for &(i, rate) in &grid.springs {
        far.springs
            .push((((i % grid.w) as i64 + off, (i / grid.w) as i64 + off), rate));
    }
    println!(
        "sparse: {} tiles made, {:.1} s; stored {:.3e} m³",
        far.tiles(),
        t.elapsed().as_secs_f64(),
        far.stored()
    );
    let end = hours * 3600.0;
    let (mut tt, mut wall, mut deepest) = (0.0f64, 0.0f64, 0.01f32);
    while tt < end {
        let dt = f64::from(far.step_limit(deepest)).min(5.0);
        let s = Instant::now();
        deepest = far.step(dt as f32);
        wall += s.elapsed().as_secs_f64();
        tt += dt;
    }
    // How much could sleep: tiles moving less than 5 mm over the next 10 water minutes.
    let snap = far.snapshot();
    let mut t2 = 0.0f64;
    while t2 < 3600.0 {
        let dt = f64::from(far.step_limit(deepest)).min(5.0);
        deepest = far.step(dt as f32);
        t2 += dt;
    }
    let (wet_tiles, calm) = far.calm_tiles(&snap, 0.005);
    println!("calm: {calm} of {wet_tiles} wet tiles moved under 5 mm in the last water hour");
    println!(
        "sparse: {hours} water h, {:.2} ms a water s, {} tiles ({:.0} MB), {} asleep, wet {} cells, into the sea {:.0} m³",
        1e3 * wall / tt,
        far.tiles(),
        far.tiles() as f64 * 32.0 * 32.0 * 4.0 * 7.0 / 1e6,
        far.asleep(),
        far.wet_cells(0.05),
        far.taken
    );
}

/// A new world's far water as the game makes it: both faces built and the ready fill run, timed,
/// then a water minute stepped.
fn world_start(seed: u64) {
    let t = Instant::now();
    let terrain = dwell_worldgen::BifacialTerrain::new(seed);
    println!("terrain: {:.1} s", t.elapsed().as_secs_f64());
    let t = Instant::now();
    let mut far = dwell_sim::farwater::FarWater::for_terrain(
        seed,
        terrain.local(Face::A),
        terrain.local(Face::B),
        dwell_world::flow::FLOW.far_cell_m as f32,
    );
    println!(
        "far water built: {:.2} s, springs {} + {}",
        t.elapsed().as_secs_f64(),
        far.springs[0].len(),
        far.springs[1].len()
    );
    let t = Instant::now();
    far.start();
    let tiles: usize = far.faces.iter().map(|g| g.tiles()).sum();
    println!(
        "ready fill: {:.1} s, {:.3e} m³, {} tiles ({:.0} MB)",
        t.elapsed().as_secs_f64(),
        far.stored(),
        tiles,
        tiles as f64 * 32.0 * 32.0 * 4.0 * 10.0 / 1e6
    );
    let t = Instant::now();
    for _ in 0..60 {
        far.step(1.0);
    }
    println!(
        "a water minute: {:.0} ms ({:.1} ms a water s)",
        1e3 * t.elapsed().as_secs_f64(),
        1e3 * t.elapsed().as_secs_f64() / 60.0
    );
}

/// A new bare world under its weather (LIVING_WORLD.md release 1): both faces' far water with
/// their storms, run `hours` water hours; every 10 water minutes what fell, soaked in and ran off,
/// the tiles made and the cost.
fn weather_run(seed: u64, hours: f64) {
    let terrain = dwell_worldgen::BifacialTerrain::new(seed);
    let mut far = dwell_sim::farwater::FarWater::for_terrain(
        seed,
        terrain.local(Face::A),
        terrain.local(Face::B),
        dwell_world::flow::FLOW.far_cell_m as f32,
    );
    let t = Instant::now();
    far.start();
    println!("start (land found): {:.1} s", t.elapsed().as_secs_f64());
    let area = 32.0 * 32.0;
    let (mut wall, mut done) = (0.0f64, 0.0f64);
    while done < hours * 3600.0 {
        let s = Instant::now();
        for _ in 0..600 {
            far.step(1.0);
        }
        wall += s.elapsed().as_secs_f64();
        done += 600.0;
        let (mut fell, mut held, mut off, mut land) = (0.0, 0.0, 0.0, 0);
        for g in &far.faces {
            if let Some(w) = &g.weather {
                fell += w.fallen;
                held += w.held(area);
                off += w.run_off;
                land += w.tiles();
            }
        }
        let tiles: usize = far.faces.iter().map(|g| g.tiles()).sum();
        let wet: usize = far.faces.iter().map(|g| g.wet_cells(0.01)).sum();
        println!(
            "{:>4.0} min: fell {:.2e} m³, soil+snow {:.2e}, ran off {:.2e}; {wet} cells wet; land tiles {land} ({:.0} MB), water tiles {tiles} ({:.0} MB); {:.1} ms a water s",
            done / 60.0,
            fell,
            held,
            off,
            land as f64 * 13.0 / 1000.0,
            tiles as f64 * 21.0 / 1000.0,
            1e3 * wall / done
        );
    }
}
