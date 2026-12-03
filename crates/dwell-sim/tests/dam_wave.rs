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
