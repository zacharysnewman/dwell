//! A river's pond on real terrain, measured (owner, 2026-12-13: "we were seeing these chaotic
//! columns in the regular river flowing in ponds with trees"; BUGS.md #259): seed 0's terrain at
//! the 0.79.1 spring pond (12050, 9850), a 2 m³/s inflow where its spring was, and every 30 s the
//! water round it: how many columns stand above or below both neighbours, the water grid's and the
//! drawn blocks'. Run by hand: `cargo test --release -p dwell-sim --test pond_levels --
//! --ignored --nocapture` (`DWELL_RATE`, `DWELL_MIN`).
mod common;
use common::*;
use dwell_sim::server::ServerConfig;
use dwell_world::FaceFrame;

const AT: (i32, i32) = (12050, 9850);
const R: i32 = 70;

fn jagged(lv: &std::collections::HashMap<(i32, i32), f64>) -> [usize; 3] {
    let mut jag = [0usize; 3];
    for (&(x, z), &l) in lv {
        for (dx, dz) in [(1, 0), (0, 1)] {
            if let (Some(&a), Some(&b)) = (lv.get(&(x - dx, z - dz)), lv.get(&(x + dx, z + dz))) {
                let e = (l - a).min(l - b).max((a - l).min(b - l));
                jag[0] += usize::from(e > 0.05);
                jag[1] += usize::from(e > 0.25);
                jag[2] += usize::from(e > 0.75);
            }
        }
    }
    jag
}

#[test]
#[ignore = "a measurement"]
fn a_river_pond_on_terrain_over_minutes() {
    let mut f = Fixture::new(ServerConfig {
        spawn: Some([f64::from(AT.0) + 0.5, 900.0, f64::from(AT.1) + 0.5]),
        ..ServerConfig::default()
    });
    f.join(1, &Client::new(1));
    for _ in 0..1200 {
        f.server.step();
        f.take_all();
    }
    // The spring's top: a metre over the ground at its column.
    let ground = (0..2400)
        .rev()
        .find(|&r| {
            let m = f.server.world().get_voxel_if_loaded([AT.0, r, AT.1]);
            dwell_blocks::try_info(m).is_some_and(|i| i.solid)
        })
        .expect("the spring's column is loaded");
    let top = dwell_world::m_of_row(ground + 1) + 1.0;
    let rate: f64 = std::env::var("DWELL_RATE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0);
    println!("ground row {ground}, spring top {top:.1} m, {rate} m³/s");
    f.server.set_named_sources(
        "measure",
        vec![dwell_sim::water::Source {
            f: FaceFrame::A,
            at: [f64::from(AT.0) + 0.5, f64::from(AT.1) + 0.5],
            top_m: top,
            radius: 1.0,
            rate: Some(rate),
        }],
    );
    let minutes: usize = std::env::var("DWELL_MIN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    for k in 1..=(minutes * 2) {
        for _ in 0..(30 * 60) {
            f.server.step();
            f.take_all();
        }
        let mut grid = std::collections::HashMap::new();
        {
            let w = f.server.water();
            for x in AT.0 - R..AT.0 + R {
                for z in AT.1 - R..AT.1 + R {
                    let Some((_, d)) = w.column_at(FaceFrame::A, x, z) else {
                        continue;
                    };
                    if d < 0.3 {
                        continue;
                    }
                    if let Some(l) = w.level_at(FaceFrame::A, x, z) {
                        grid.insert((x, z), l);
                    }
                }
            }
        }
        // the drawn water: each such column's top water block and its fill
        let mut drawn = std::collections::HashMap::new();
        let world = f.server.world();
        for &(x, z) in grid.keys() {
            for r in (ground - 200..ground + 60).rev() {
                let m = world.get_voxel_if_loaded([x, r, z]);
                if let Some(i) = dwell_blocks::try_info(m).filter(|i| i.fluid.is_some()) {
                    let fill = if i.fill <= 0.0 {
                        1.0
                    } else {
                        f64::from(i.fill).min(1.0)
                    };
                    drawn.insert(
                        (x, z),
                        dwell_world::m_of_row(r) + fill * dwell_world::CELL_H,
                    );
                    break;
                }
            }
        }
        let (g, d) = (jagged(&grid), jagged(&drawn));
        println!(
            "{:>4} s: {} columns 30 cm+ deep; jagged by 5/25/75 cm: grid {:?}, drawn {:?} of {}",
            k * 30,
            grid.len(),
            g,
            d,
            drawn.len()
        );
    }
}

/// A pond the far water filled while no one was near, then walked to (the common case since rain
/// fills ponds far away): the far cells round the old spring pond given water to `DWELL_LEVEL` m
/// over the spring's ground while the player is 3 km off, then the player goes there, and every
/// 10 s the near water there measured as above.
#[test]
#[ignore = "a measurement"]
fn a_far_pond_walked_to() {
    let away = [f64::from(AT.0) + 3000.5, 900.0, f64::from(AT.1) + 0.5];
    let mut f = Fixture::new(ServerConfig {
        spawn: Some(away),
        ..ServerConfig::default()
    });
    let w = f.join(1, &Client::new(1));
    for _ in 0..600 {
        f.server.step();
        f.take_all();
    }
    let rise: f32 = std::env::var("DWELL_LEVEL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6.0);
    let (cx, cz) = (i64::from(AT.0 / 32), i64::from(AT.1 / 32));
    let mut put = 0.0;
    {
        let far = f.server.water_mut().far.as_mut().expect("far water on");
        let g = &mut far.faces[0];
        let (g0, _) = g.cell(cx, cz);
        for dz in -3..=3 {
            for dx in -3..=3 {
                let (gr, _) = g.cell(cx + dx, cz + dz);
                let d = (g0 + rise - gr).max(0.0);
                if d > 0.0 {
                    put += g.set_depth(cx + dx, cz + dz, d);
                }
            }
        }
        println!(
            "far pond: ground {g0:.1} m, level {:.1} m, {put:.0} m³",
            g0 + rise
        );
    }
    // a minute for it to settle in the far water (`DWELL_WAIT` s), then go there
    let wait: usize = std::env::var("DWELL_WAIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    for _ in 0..(wait * 60) {
        f.server.step();
        f.take_all();
    }
    f.move_to(
        w.player_id,
        f64::from(AT.0) + 0.5,
        900.0,
        f64::from(AT.1) + 0.5,
    );
    let ground = (0..2400).rev().find(|_| false).unwrap_or(1525);
    let every: usize = std::env::var("DWELL_EVERY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let samples: usize = std::env::var("DWELL_SAMPLES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(18);
    for k in 1..=samples {
        for _ in 0..(every * 60) {
            f.server.step();
            f.take_all();
        }
        let mut grid = std::collections::HashMap::new();
        {
            let w = f.server.water();
            for x in AT.0 - R..AT.0 + R {
                for z in AT.1 - R..AT.1 + R {
                    let Some((_, d)) = w.column_at(FaceFrame::A, x, z) else {
                        continue;
                    };
                    if d < 0.3 {
                        continue;
                    }
                    if let Some(l) = w.level_at(FaceFrame::A, x, z) {
                        grid.insert((x, z), l);
                    }
                }
            }
        }
        let mut drawn = std::collections::HashMap::new();
        let world = f.server.world();
        for &(x, z) in grid.keys() {
            for r in (ground - 200..ground + 80).rev() {
                let m = world.get_voxel_if_loaded([x, r, z]);
                if let Some(i) = dwell_blocks::try_info(m).filter(|i| i.fluid.is_some()) {
                    let fill = if i.fill <= 0.0 {
                        1.0
                    } else {
                        f64::from(i.fill).min(1.0)
                    };
                    drawn.insert(
                        (x, z),
                        dwell_world::m_of_row(r) + fill * dwell_world::CELL_H,
                    );
                    break;
                }
            }
        }
        if k == 1 && std::env::var("DWELL_MAP").is_ok() {
            // The grid's level less the far pond's (dm), every 4 m; ' .' dry or shallow.
            for z in (AT.1 - R..AT.1 + R).step_by(4) {
                let mut row = String::new();
                for x in (AT.0 - R..AT.0 + R).step_by(4) {
                    row += &match grid.get(&(x, z)) {
                        Some(&l) => format!("{:>4}", ((l - 770.0) * 10.0).round() as i64),
                        None => "   .".into(),
                    };
                }
                println!("{row}");
            }
        }
        if k == samples && std::env::var("DWELL_ODD").is_ok() {
            // The drawn columns off their neighbours by 75 cm or more: what is there.
            for (&(x, z), &l) in &drawn {
                let odd = [(1, 0), (0, 1)].iter().any(|&(dx, dz)| {
                    match (drawn.get(&(x - dx, z - dz)), drawn.get(&(x + dx, z + dz))) {
                        (Some(&a), Some(&b)) => (l - a).min(l - b).max((a - l).min(b - l)) > 0.75,
                        _ => false,
                    }
                });
                if odd {
                    let g = grid.get(&(x, z)).copied().unwrap_or(f64::NAN);
                    let mut stack = String::new();
                    let top = dwell_world::row_of_m(l) + 1;
                    for r in (top - 6..=top + 1).rev() {
                        let m = world.get_voxel_if_loaded([x, r, z]);
                        stack += &format!(
                            " {}",
                            dwell_blocks::try_info(m).map_or("?".into(), |i| i.name.to_string())
                        );
                    }
                    println!(
                        "      odd ({x}, {z}): drawn {:.2}, grid {:.2}; rows down from {}:{stack}",
                        l - 770.0,
                        g - 770.0,
                        top + 1
                    );
                }
            }
        }
        let (g, d) = (jagged(&grid), jagged(&drawn));
        println!(
            "{:>4} s there: {} columns 30 cm+ deep; jagged by 5/25/75 cm: grid {:?}, drawn {:?} of {}",
            k * every,
            grid.len(),
            g,
            d,
            drawn.len()
        );
    }
}
