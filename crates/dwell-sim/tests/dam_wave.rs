//! The dam break measured (owner, 2026-12-02: "water doesn't seem to drop first ... I want it to
//! be more realistic"): the surface along a scene valley's line at moments after its dam goes,
//! which columns are held, and the grid's columns and flows at the dam. Run by hand:
//! `DWELL_SCENE=dam_playground_64 DWELL_X=0 cargo test --release -p dwell-sim --test dam_wave --
//! --ignored --nocapture` (docs/DEV_TOOLS.md "Water seams" neighbours it).
mod common;
use common::*;
use dwell_sim::scene::Scene;
use dwell_world::FaceFrame;

fn scene_origin_x(path: &str) -> i32 {
    let text = std::fs::read_to_string(path).unwrap();
    let i = text.find("\"origin\"").unwrap();
    let rest = &text[i..];
    let open = rest.find('[').unwrap();
    let comma = rest.find(',').unwrap();
    rest[open + 1..comma].trim().parse::<f64>().unwrap() as i32
}

#[test]
#[ignore = "a measurement"]
fn dam_wave_profile() {
    let name = std::env::var("DWELL_SCENE").unwrap_or_else(|_| "dam_playground_64".into());
    let path = format!(
        "{}/../../shared/theater/scenes/{}.json",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let scene = Scene::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    for _ in 0..120 {
        f.server.step();
        f.take_all();
    }
    f.server.scene_event(&scene, 0).unwrap();
    // the valley's line through its origin, offset by DWELL_X (m)
    let x = scene_origin_x(&path)
        + std::env::var("DWELL_X")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
    let dam_z = 250;
    let mut t = 0.0;
    let marks = [0.0, 0.25, 0.5, 1.0, 2.0, 3.0, 5.0];
    let mut k = 0;
    while k < marks.len() {
        if t + 1e-9 >= marks[k] {
            let mut held = String::from("  held:");
            for z in (dam_z - 60..dam_z + 80).step_by(5) {
                held += if f.server.water().held_at(FaceFrame::A, x, z) {
                    "H"
                } else {
                    "."
                };
            }
            let mut line = format!("t={:>5.2}s:", t);
            for z in (dam_z - 60..dam_z + 80).step_by(5) {
                let l = f.server.water().level_at(FaceFrame::A, x, z);
                line += &match l {
                    Some(l) => format!(" {:6.1}", l - 576.0),
                    None => "      -".into(),
                };
            }
            println!("{line}{held}");
            for dz in [-2, -1, 0, 1] {
                println!(
                    "    z {dz}: column {:?} flows (+x, +z) {:?}",
                    f.server.water().column_at(FaceFrame::A, x, dam_z + dz),
                    f.server.water().flows_at(FaceFrame::A, x, dam_z + dz)
                );
            }
            k += 1;
        }
        f.server.step();
        f.take_all();
        t += 1.0 / 60.0;
    }
    // the dam's columns now: the world's highest solid row and the water grid's level
    for z in dam_z - 3..dam_z + 10 {
        let top = (0..1400)
            .rev()
            .find(|&y| {
                let m = f.server.world().get_voxel(x, y, z);
                m != 0 && !dwell_blocks::info(m).liquid
            })
            .unwrap_or(-1);
        let wet = (0..1400)
            .rev()
            .find(|&y| dwell_blocks::info(f.server.world().get_voxel(x, y, z)).liquid)
            .unwrap_or(-1);
        println!(
            "   grid column (floor, depth): {:?}",
            f.server.water().column_at(FaceFrame::A, x, z)
        );
        println!(
            "z {:>3}: top solid row {top} ({:.1} m rel), top water row {wet}, grid level {:?}",
            z - dam_z,
            top as f64 * 0.5 + 0.5 - 576.0,
            f.server
                .water()
                .level_at(FaceFrame::A, x, z)
                .map(|l| l - 576.0)
        );
    }
    for z in dam_z - 1..dam_z + 7 {
        let mut row = format!("z {:>2} x310..360:", z - dam_z);
        for xx in (300..372).step_by(3) {
            row += match f.server.water().level_at(FaceFrame::A, xx, z) {
                Some(l) if l - 576.0 > -30.0 => "#",
                Some(_) => "~",
                None => ".",
            };
        }
        println!("{row}");
    }
    let mut hdr = String::from("z rel dam:");
    for z in (dam_z - 60..dam_z + 80).step_by(5) {
        hdr += &format!(" {:6}", z - dam_z);
    }
    println!("{hdr}");
}

/// The flood's surface over minutes (owner, 2026-12-13: "Check the water columns heights over
/// time, I see a ton of chaotic heights"): every 30 s after the dam goes, over the valley's floor
/// and sides, how many neighbouring columns' levels differ by more than 0.25 m and 0.75 m (a drawn
/// fall), the most, and how many columns are held. Run by hand: `cargo test --release -p dwell-sim
/// --test dam_wave flood_surface -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn flood_surface_over_minutes() {
    let name = std::env::var("DWELL_SCENE").unwrap_or_else(|_| "dam_playground_64".into());
    let path = format!(
        "{}/../../shared/theater/scenes/{}.json",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let scene = Scene::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    for _ in 0..120 {
        f.server.step();
        f.take_all();
    }
    f.server.scene_event(&scene, 0).unwrap();
    let x0 = scene_origin_x(&path);
    let minutes: usize = std::env::var("DWELL_MIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let every: usize = std::env::var("DWELL_EVERY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30);
    for k in 1..=(minutes * 60 / every) {
        let t0 = std::time::Instant::now();
        for _ in 0..(every * 60) {
            f.server.step();
            f.take_all();
        }
        let w = f.server.water();
        let mut lv = std::collections::HashMap::new();
        let mut held = 0;
        for x in x0 - 90..x0 + 90 {
            for z in 0..600 {
                // Water at least 1 m deep whose floor is level with its neighbours' (not a film
                // running down the valley's sides).
                let Some((fl, d)) = w.column_at(FaceFrame::A, x, z) else {
                    continue;
                };
                if fl.is_nan() || d < 1.0 {
                    continue;
                }
                let flat = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(dx, dz)| {
                    w.column_at(FaceFrame::A, x + dx, z + dz)
                        .is_some_and(|(nf, _)| !nf.is_nan() && (nf - fl).abs() < 0.6)
                });
                if let (true, Some(l)) = (flat, w.level_at(FaceFrame::A, x, z)) {
                    lv.insert((x, z), l);
                    held += usize::from(w.held_at(FaceFrame::A, x, z));
                }
            }
        }
        let (mut d25, mut d75, mut most, mut at) = (0, 0, 0.0f64, (0, 0));
        for (&(x, z), &l) in &lv {
            for (dx, dz) in [(1, 0), (0, 1)] {
                if let Some(&m) = lv.get(&(x + dx, z + dz)) {
                    let d = (l - m).abs();
                    if d > most {
                        most = d;
                        at = (x, z);
                    }
                    d25 += usize::from(d > 0.25);
                    d75 += usize::from(d > 0.75);
                }
            }
        }
        // Jagged: a column above or below both its neighbours along x or z by more than 0.1 m.
        let mut jag = [0usize; 3];
        for (&(x, z), &l) in &lv {
            for (dx, dz) in [(1, 0), (0, 1)] {
                if let (Some(&a), Some(&b)) = (lv.get(&(x - dx, z - dz)), lv.get(&(x + dx, z + dz)))
                {
                    let up = (l - a).min(l - b);
                    let down = (a - l).min(b - l);
                    let e = up.max(down);
                    jag[0] += usize::from(e > 0.05);
                    jag[1] += usize::from(e > 0.1);
                    jag[2] += usize::from(e > 0.25);
                }
            }
        }
        println!(
            "      jagged columns: > 5 cm {}, > 10 cm {}, > 25 cm {}",
            jag[0], jag[1], jag[2]
        );
        if std::env::var("DWELL_SHOW").is_ok() && jag[2] > 5000 {
            let mut keys: Vec<(i32, i32)> = lv.keys().copied().collect();
            keys.sort();
            let j = keys
                .into_iter()
                .find(|&(x, z)| {
                    let l = lv[&(x, z)];
                    [(1, 0), (0, 1)].iter().any(|&(dx, dz)| {
                        match (lv.get(&(x - dx, z - dz)), lv.get(&(x + dx, z + dz))) {
                            (Some(&a), Some(&b)) => {
                                (l - a).min(l - b) > 0.25 || (a - l).min(b - l) > 0.25
                            }
                            _ => false,
                        }
                    })
                })
                .unwrap();
            println!("      at {j:?}:");
            for dz in -3..=3 {
                let mut row = String::from("       ");
                for dx in -4..=4 {
                    row += &match lv.get(&(j.0 + dx, j.1 + dz)) {
                        Some(l) => format!(" {:7.2}", l - 576.0),
                        None => "       -".into(),
                    };
                }
                let q = w.flows_at(FaceFrame::A, j.0, j.1 + dz);
                println!("{row}   q {q:?}");
            }
        }
        let c = w.cost;
        println!(
            "      the water's own time so far: flow {:.0} ms (law {:.0}), all {:.0} ms; {} column-substeps",
            c.flow_ms,
            c.law_ms,
            c.prep_ms + c.flow_ms + c.currents_ms + c.draw_ms,
            w.column_steps
        );
        println!(
            "{:>4} s: {} wet ({held} held, {} awake chunks), neighbours > 0.25 m: {d25}, > 0.75 m: {d75}, most {most:.2} m at {at:?} ({:.1} s to run)",
            k * every,
            lv.len(),
            w.awake_chunks(),
            t0.elapsed().as_secs_f64()
        );
    }
}

/// The 64-block dam's flood on both laws (docs/proposals/RIEMANN_WATER.md): the scene's ground and
/// lake taken right after the dam goes, then run as finite volumes (`watergrid_fv`, HLL) and as the
/// local-inertial law (`watergrid::Grid`, the game's law on a dense grid), every 30 s each one's
/// jagged columns (as `flood_surface_over_minutes` counts them), how far down the valley water 10 cm
/// deep has reached, and its CPU time. Run by hand: `cargo test --release -p dwell-sim --test
/// dam_wave flood_schemes -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn flood_schemes_compared() {
    let name = std::env::var("DWELL_SCENE").unwrap_or_else(|_| "dam_playground_64".into());
    let path = format!(
        "{}/../../shared/theater/scenes/{}.json",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let scene = Scene::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    for _ in 0..120 {
        f.server.step();
        f.take_all();
    }
    f.server.scene_event(&scene, 0).unwrap();
    f.server.step();
    f.take_all();
    let x0 = scene_origin_x(&path);
    let (w, h, xs, zs) = (180usize, 620usize, x0 - 90, 0i32);
    let mut ground = vec![1.0e4f32; w * h];
    let mut depth = vec![0.0f32; w * h];
    {
        let levels: Vec<Option<f64>> = (0..w * h)
            .map(|i| {
                let (x, z) = (xs + (i % w) as i32, zs + (i / w) as i32);
                f.server.water().level_at(FaceFrame::A, x, z)
            })
            .collect();
        let world = f.server.world();
        for i in 0..w * h {
            let (x, z) = (xs + (i % w) as i32, zs + (i / w) as i32);
            if let Some(r) = (900..1400).rev().find(|&r| {
                dwell_blocks::try_info(world.get_voxel_if_loaded([x, r, z]))
                    .is_some_and(|s| s.solid)
            }) {
                ground[i] = dwell_world::m_of_row(r + 1) as f32;
                if let Some(l) = levels[i] {
                    depth[i] = (l as f32 - ground[i]).max(0.0);
                }
            }
        }
    }
    let lake: f64 = depth.iter().map(|&d| f64::from(d)).sum();
    println!(
        "the lake: {lake:.0} m³ over {} columns",
        depth.iter().filter(|&&d| d > 0.0).count()
    );
    let jag = |g: &[f32], d: &[f32]| {
        let mut n = 0;
        for z in 1..h - 1 {
            for x in 1..w - 1 {
                let i = z * w + x;
                if d[i] < 1.0 {
                    continue;
                }
                for (a, b) in [(i - 1, i + 1), (i - w, i + w)] {
                    if d[a] < 1.0
                        || d[b] < 1.0
                        || (g[a] - g[i]).abs() > 0.6
                        || (g[b] - g[i]).abs() > 0.6
                    {
                        continue;
                    }
                    let (l, la, lb) = (g[i] + d[i], g[a] + d[a], g[b] + d[b]);
                    if (l - la).min(l - lb).max((la - l).min(lb - l)) > 0.25 {
                        n += 1;
                    }
                }
            }
        }
        n
    };
    let reach = |d: &[f32]| {
        (0..h)
            .rev()
            .find(|&z| (0..w).any(|x| d[z * w + x] > 0.1))
            .unwrap_or(0)
    };
    let minutes: usize = std::env::var("DWELL_MIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    // Finite volumes.
    let mut fv = dwell_sim::watergrid_fv::FvGrid::new(w, h);
    fv.ground.copy_from_slice(&ground);
    fv.depth.copy_from_slice(&depth);
    let mut li = dwell_sim::watergrid::Grid::new(w, h);
    li.ground.copy_from_slice(&ground);
    li.depth.copy_from_slice(&depth);
    let (mut cpu_fv, mut cpu_li) = (0.0, 0.0);
    for k in 1..=(minutes * 2) {
        let t0 = std::time::Instant::now();
        fv.run(30.0);
        cpu_fv += t0.elapsed().as_secs_f64();
        let t0 = std::time::Instant::now();
        let mut left = 30.0f32;
        while left > 1e-6 {
            let deepest = li.depth.iter().fold(0.01f32, |m, &d| m.max(d));
            let dt = li.step_limit(deepest).min(left);
            li.step(dt);
            left -= dt;
        }
        cpu_li += t0.elapsed().as_secs_f64();
        println!(
            "{:>4} s: finite volumes jagged {:>5}, front z {:>3}, {:.0} ms a water s | local-inertial jagged {:>5}, front z {:>3}, {:.0} ms a water s",
            k * 30,
            jag(&fv.ground, &fv.depth),
            reach(&fv.depth),
            cpu_fv * 1000.0 / (k as f64 * 30.0),
            jag(&li.ground, &li.depth),
            reach(&li.depth),
            cpu_li * 1000.0 / (k as f64 * 30.0)
        );
    }
}
