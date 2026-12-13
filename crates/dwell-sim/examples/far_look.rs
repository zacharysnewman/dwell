//! Why a spring shows no water in game (0.79 look, 2026-12-13): loads the world round seed 0's
//! biggest spring, runs the water (far water on) and prints what each part sees.
//! `cargo run --release -p dwell-sim --example far_look`

use dwell_world::{FaceFrame, GENERATOR_TERRAIN, VoxelWorld, row_of_m};

fn main() {
    let (sx, sz) = (12050i32, 9850i32);
    let g = dwell_worldgen::TerrainGenerator::new(0);
    let natural = g.ground_without_water(sx, sz).unwrap_or(f32::NAN);
    let col = g.column_at(sx, sz);
    println!(
        "spring ({sx}, {sz}): natural ground {natural:.1} m, the generated column's top {:.1} m",
        col.height
    );
    let mut w = VoxelWorld::new(
        dwell_worldgen::generator_for(GENERATOR_TERRAIN, 0),
        Some(dwell_worldgen::air_test_for(GENERATOR_TERRAIN, 0)),
    );
    let top = row_of_m(f64::from(col.height));
    for x in (sx - 96..=sx + 96).step_by(16) {
        for z in (sz - 96..=sz + 96).step_by(16) {
            for y in (top - 64..=top + 64).step_by(16) {
                w.get_voxel(x, y, z);
            }
        }
    }
    let t = std::time::Instant::now();
    let mut water = dwell_sim::water::Water::for_world(GENERATOR_TERRAIN, 0, true);
    println!("far water: {}", water.far.is_some());
    water.tick(&mut w, &[], 1.0);
    println!(
        "first tick (the ready fill): {:.1} s",
        t.elapsed().as_secs_f64()
    );
    if let Some(far) = water.far.as_mut() {
        let s = far.springs[0]
            .iter()
            .find(|s| (s.x - f64::from(sx)).abs() < 50.0 && (s.z - f64::from(sz)).abs() < 50.0)
            .copied();
        println!("the spring in the far water: {s:?}");
        if let Some(s) = s {
            let (gr, d) = far.faces[0].cell(s.cell.0, s.cell.1);
            println!(
                "its far cell {:?}: ground {gr:.1}, depth {d:.3}, covered {}",
                s.cell,
                far.faces[0].covered(s.cell.0, s.cell.1)
            );
        }
        println!("far stored {:.3e} m³", far.stored());
    }
    for k in 0..60 {
        water.tick(&mut w, &[], 1.0);
        if k % 20 == 19 {
            let wet: Vec<(i32, i32, f64)> = (sx - 8..=sx + 8)
                .flat_map(|x| (sz - 8..=sz + 8).map(move |z| (x, z)))
                .filter_map(|(x, z)| water.level_at(FaceFrame::A, x, z).map(|l| (x, z, l)))
                .collect();
            println!(
                "t {}: near free {:.1} m³ held {:.1}, far in {:.1} out {:.1}, wet columns by the spring {}{}",
                k + 1,
                water.free_volume(),
                water.held().1,
                water.far_in,
                water.far_out,
                wet.len(),
                wet.first()
                    .map(|w| format!(" (e.g. {w:?})"))
                    .unwrap_or_default()
            );
        }
    }
}
