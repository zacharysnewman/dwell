//! The water seam check, native (docs/DEV_TOOLS.md "Water seams"; owner, 2026-12-01: "Can you
//! create tooling to help you validate and resolve the issues?"): a scene run to a moment, every
//! chunk's water surface built from that one moment as the page's jobs build it (its sky volume),
//! as the heightfield's tile and as the meshed smooth water, and compared where chunks meet
//! (`dwell_mesh::water_seams`). From one moment the timing can't open a seam: what it finds is
//! the rules'. Run by hand (`npm run water-seams` in client/ draws the map):
//!
//! ```sh
//! DWELL_SCENE=dam_playground_64 DWELL_AT_S=12 DWELL_OUT=/tmp/seams.json \
//!   cargo test --release -p dwell-sim --test water_seams -- --ignored --nocapture
//! ```

mod common;

use common::*;
use dwell_mesh::water_seams::{ChunkSurface, compare, meshed_surface, shown_columns, tile_surface};
use dwell_sim::scene::Scene;
use dwell_world::{SKY_APRON, SKY_EXTENT, SKY_VOLUME};

#[test]
#[ignore = "a measurement: run by hand"]
fn water_seams_in_a_scene() {
    // face-a-only: the scenes build on the flat world's face A; the analysis is both faces'
    // (`heightfield::tests::the_seam_check_passes_matching_chunks_and_finds_a_stale_ones_slot`).
    let name = std::env::var("DWELL_SCENE").unwrap_or_else(|_| "dam_playground_64".into());
    let at_s: f64 = std::env::var("DWELL_AT_S")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(12.0);
    let path = format!(
        "{}/../../shared/theater/scenes/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let scene = Scene::parse(&std::fs::read_to_string(&path).expect("the scene")).expect("valid");
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    if !scene.events.is_empty() {
        f.server
            .scene_event(&scene, 0)
            .expect("the scene's first event");
    }
    for _ in 0..(at_s * 60.0) as usize {
        f.server.step();
        f.take_all();
    }
    let coords: Vec<[i32; 3]> = f
        .server
        .world()
        .chunks()
        .map(|(c, _)| c.to_array())
        .collect();
    let w = f.server.world();
    let [ex, ey, ez] = SKY_EXTENT;
    let [ax, ay, az] = SKY_APRON;
    let flags = dwell_mesh::ChunkFlags {
        smooth_water: true,
        ..dwell_mesh::ChunkFlags::default()
    };
    let (mut tiles, mut meshed): (Vec<ChunkSurface>, Vec<ChunkSurface>) = (vec![], vec![]);
    // Every chunk's raw tile first, then each resolved against its stacked neighbours' as the
    // renderer draws them (`StackedTiles`).
    let mut stacked = dwell_mesh::heightfield::StackedTiles::default();
    let mut wet = Vec::new();
    for c in coords {
        let mut block = vec![0u16; SKY_VOLUME];
        for j in 0..ey {
            for z in 0..ez {
                for x in 0..ex {
                    block[(x + ex * (z + ez * j)) as usize] =
                        w.get_voxel(c[0] * 32 + x - ax, c[1] * 32 + j - ay, c[2] * 32 + z - az);
                }
            }
        }
        let Some(tile) = dwell_mesh::heightfield::water_tile(&block, &[], false) else {
            continue;
        };
        let m = dwell_mesh::mesh_chunk_flags(&block, &[], false, [0; 3], &[], None, flags)
            .expect("meshes");
        meshed.push(meshed_surface(c, false, &m, shown_columns(Some(&tile))));
        stacked.set(c, Some(tile));
        wet.push(c);
    }
    // DWELL_PROBE="x,z,cy1,cy2;…": the four columns round world corner (x, z), raw and resolved
    // (level / floor, m) in each of the two chunks cy1 and cy2 (docs/DEV_TOOLS.md "Water seams").
    if let Ok(probe) = std::env::var("DWELL_PROBE") {
        for spot in probe.split(';') {
            let v: Vec<i32> = spot.split(',').map(|t| t.parse().unwrap()).collect();
            let (x, z) = (v[0], v[1]);
            for cy in [v[2], v[3]] {
                let c = [x.div_euclid(32), cy, z.div_euclid(32)];
                let (lx, lz) = (x.rem_euclid(32), z.rem_euclid(32));
                println!("chunk {c:?} corner local ({lx},{lz})");
                let raw = stacked.raw(c);
                let res = stacked.resolved(c);
                for (dz, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let at = (lx + dx) as usize + 34 * (lz + dz) as usize;
                    let show = |t: Option<&dwell_mesh::heightfield::WaterTile>| {
                        t.map(|t| {
                            format!(
                                "{:.2}/{:.1}",
                                t.levels[at],
                                dwell_mesh::heightfield::column_floor(t.lights[at])
                            )
                        })
                        .unwrap_or("-".into())
                    };
                    println!(
                        "  col ({},{}): raw {} resolved {}",
                        lx + dx - 1,
                        lz + dz - 1,
                        show(raw),
                        show(res.as_ref())
                    );
                }
            }
        }
    }
    for c in wet {
        let tile = stacked.resolved(c).expect("a tile");
        tiles.push(tile_surface(
            c,
            &tile,
            dwell_look::water_tiers::HEIGHTFIELD.join_m as f32,
        ));
    }
    let (t, m) = (compare(&tiles, 0.0), compare(&meshed, 0.0));
    // the waterfalls' joins (owner's step 2): the falls round the scene's origin
    let origin = scene.origin;
    let eye = [origin[0], 560.0, origin[1] + 250.0];
    let falls = dwell_world::falls::falls_near(f.server.world(), eye, 300.0);
    let (tf, mf) = (
        dwell_mesh::water_seams::fall_joins(&tiles, &falls),
        dwell_mesh::water_seams::fall_joins(&meshed, &falls),
    );
    println!("falls: {} ({} faces)", falls.len(), tf.faces);
    if std::env::var("DWELL_FALLS_DEBUG").is_ok() {
        for fl in falls.iter().take(3) {
            println!("fall {:?}", fl);
        }
        let n = 32;
        let fl = falls[0];
        for t in &tiles {
            for &([x, z], h) in &t.corners {
                let (wx, wz) = (t.coord[0] * n + x, t.coord[2] * n + z);
                if (wx - fl.x).abs() <= 1 && (wz - fl.z).abs() <= 1 {
                    println!(
                        "  corner ({wx},{wz}) chunk {:?} h {:.2} abs {:.2}",
                        t.coord,
                        h,
                        (t.coord[1] * n) as f32 * 0.5 + h
                    );
                }
            }
        }
    }
    println!("heightfield falls: {}", tf.to_json());
    println!("meshed falls: {}", mf.to_json());
    let line = |what: &str, r: &dwell_mesh::water_seams::Report| {
        println!(
            "{what}: side {} apart {}, stacked {} apart {}, holes {}, worst {:.2} m",
            r.side, r.side_apart, r.stacked, r.stacked_apart, r.holes, r.worst_m
        )
    };
    println!("{name} at {at_s} s, {} chunks with water", tiles.len());
    line("heightfield", &t);
    line("meshed", &m);
    if let Ok(out) = std::env::var("DWELL_OUT") {
        let json = format!(
            "{{\"scene\":\"{name}\",\"atS\":{at_s},\"source\":\"native\",\"heightfield\":{},\"meshed\":{},\"falls\":{{\"heightfield\":{},\"meshed\":{}}}}}",
            t.to_json(),
            m.to_json(),
            tf.to_json(),
            mf.to_json()
        );
        std::fs::write(&out, json).expect("write the report");
        println!("report: {out}");
    }
}
