//! TEMP probe (owner, 2026-12-02: "water doesn't seem to drop first"): the dam break's surface
//! along the valley's centre line at moments after the dam goes.
mod common;
use common::*;
use dwell_sim::scene::Scene;
use dwell_world::FaceFrame;

#[test]
#[ignore = "a measurement"]
fn dam_wave_profile() {
    let path = format!(
        "{}/../../shared/theater/scenes/dam_playground_64.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let scene = Scene::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    for _ in 0..120 {
        f.server.step();
        f.take_all();
    }
    f.server.scene_event(&scene, 0).unwrap();
    let x = 310 + 25; // the valley's centre (origin 310, floor 50 m wide)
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
