//! Scenes through the server (docs/THEATER_MODE.md §6.3, `dwell_sim::scene`): the dam-break scene
//! built on the flat world makes its valley, dam and lake; the lake is held still at its level
//! from the start; its event deletes the dam and the lake runs down the valley.

mod common;

use common::*;
use dwell_sim::scene::Scene;
use dwell_world::{FaceFrame, row_of_m};

fn dam_break() -> Scene {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/theater/scenes/dam_break.json"
    );
    Scene::parse(&std::fs::read_to_string(path).expect("the scene file")).expect("valid")
}

fn water_level(f: &Fixture, x: i32, z: i32) -> Option<f64> {
    f.server.water().level_at(FaceFrame::A, x, z)
}

/// The topmost water cell's top (m) in column (x, z) of the world, if any.
fn water_top(f: &mut Fixture, x: i32, z: i32) -> Option<f64> {
    let w = f.server.world();
    // The flat world's ground is at 576 m: up to 700 m.
    (0..row_of_m(700.0))
        .rev()
        .find(|&r| dwell_blocks::info(w.get_voxel(x, r, z)).liquid)
        .map(|r| dwell_world::m_of_row(r + 1))
}

#[test]
fn the_dam_break_scene_builds_its_valley_dam_and_lake_and_the_flood_runs_down_it() {
    // face-a-only: the flat world the scene builds on is face A's; the scene's cells on both
    // faces are `scene::tests::the_scene_is_built_face_local`.
    let scene = dam_break();
    let mut f = Fixture::new(flat());
    let t0 = std::time::Instant::now();
    let report = f.server.build_scene(&scene);
    let built_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let r: serde_json::Value = serde_json::from_str(&report).expect("JSON");
    eprintln!("built in {built_ms:.0} ms: {report}");
    assert!(r["cells"].as_u64().unwrap() > 100_000, "{report}");
    assert!(r["waterCells"].as_u64().unwrap() > 40_000, "{report}");

    // The cells: the floor 12 m under the land (20 m); the dam 10 m over it 100 m down (rows
    // 40–59: 20–30 m), 4 m thick; the lake to 29 m behind it.
    let stone = dwell_blocks::require("dwell:stone");
    let sand = dwell_blocks::require("dwell:sand");
    let w = f.server.world();
    assert_eq!(
        w.get_voxel(0, row_of_m(19.5), 20),
        sand,
        "the bed at the head"
    );
    for z in 100..104 {
        assert_eq!(
            w.get_voxel(0, row_of_m(20.0), z),
            stone,
            "the dam's foot at z {z}"
        );
        assert_eq!(
            w.get_voxel(0, row_of_m(29.75), z),
            stone,
            "the dam's top row at z {z}"
        );
        assert_eq!(
            w.get_voxel(0, row_of_m(30.25), z),
            dwell_blocks::AIR,
            "over the dam at z {z}"
        );
    }
    assert_eq!(
        w.get_voxel(0, row_of_m(20.25), 104),
        dwell_blocks::AIR,
        "below the dam"
    );
    assert_eq!(water_top(&mut f, 0, 50), Some(29.0), "the lake's level");
    assert_eq!(water_top(&mut f, 0, 150), None, "dry below the dam");

    // Held still: after a few seconds the lake is at its level, nothing awake.
    for _ in 0..180 {
        f.server.step();
        f.take_all();
    }
    assert!(
        f.server.water().held_at(FaceFrame::A, 0, 50),
        "the lake is held"
    );
    let lake = water_level(&f, 0, 50).expect("the lake joined the grid");
    assert!((lake - 29.0).abs() < 0.01, "level {lake}");
    assert_eq!(f.server.water().awake_chunks(), 0, "still");
    assert_eq!(water_top(&mut f, 0, 150), None);

    // The event: the dam deleted at once; the lake falls and the flood runs down the valley.
    let e: serde_json::Value =
        serde_json::from_str(&f.server.scene_event(&scene, 0).expect("the event")).unwrap();
    let dam_cells = r["structures"][0]["cells"].as_u64().unwrap();
    assert_eq!(e["removed"].as_u64(), Some(dam_cells), "{e}");
    let mut reached = None;
    for tick in 0..60 * 20 {
        f.server.step();
        f.take_all();
        if reached.is_none() && water_top(&mut f, 0, 220).is_some() {
            reached = Some(f64::from(tick) / 60.0);
        }
    }
    let lake = water_level(&f, 0, 50).unwrap_or(0.0);
    eprintln!(
        "after 20 s: the lake at {lake:.2} m, the flood 116 m below the dam after {reached:?} s, {} chunks awake",
        f.server.water().awake_chunks()
    );
    assert!(lake < 28.0, "the lake fell: {lake}");
    assert!(
        reached.is_some(),
        "the flood reached 116 m below the dam within 20 s"
    );
    let world = f.server.world();
    for r in row_of_m(20.0)..row_of_m(30.0) {
        assert_ne!(
            world.get_voxel(0, r, 101),
            stone,
            "the dam is gone (row {r})"
        );
    }
}

/// BUGS.md #176: the dam break filmed from its take's camera (90 m up, ~95 m from the dam;
/// `.claude/skills/record/videos/dam-break/wide.json`) is heard: the still lake is silent, the
/// flood rushes once the dam goes, and its onset bursts once. The game's own hearing
/// (`dwell_game::rush`) over the server's water (the world's cells and current table).
#[test]
fn the_dam_break_is_heard_from_the_takes_camera() {
    // face-a-only: the flat world the scene builds on is face A's; the hearing on both faces is
    // `dwell_game::rush`'s tests.
    use dwell_game::rush::{RushSounds, hear};
    use dwell_game::sound::SoundKind;
    let scene = dam_break();
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    let camera = |t: f64| {
        let s = (t / 30.0).clamp(0.0, 1.0);
        [-62.0 - 4.0 * s, 90.0 + 4.0 * s, 86.0 + 128.0 * s]
    };
    let down = [0.0, -1.0, 0.0];
    let mut rush = RushSounds::new();
    let mut out = Vec::new();
    let mut levels = Vec::new();
    for tick in 0..60 * 20 {
        let t = f64::from(tick) / 60.0;
        if tick == 180 {
            f.server.scene_event(&scene, 0).expect("the event");
        }
        f.server.step();
        f.take_all();
        if tick % 15 == 14 {
            let heard = hear(f.server.world(), camera(t), &[]);
            levels.push((t, heard.level()));
            rush.update(camera(t), down, &heard, 0.25, &mut out);
        }
    }
    eprintln!("levels: {levels:.2?}");
    let before = levels.iter().filter(|(t, _)| *t < 3.0).map(|l| l.1);
    assert_eq!(before.fold(0.0, f64::max), 0.0, "the still lake is silent");
    let after = levels.iter().filter(|(t, _)| *t > 6.0).map(|l| l.1);
    let quietest = after.fold(1.0, f64::min);
    assert!(
        quietest > 0.2,
        "the flood is heard from 90 m up: {levels:.2?}"
    );
    let bursts: Vec<_> = out
        .iter()
        .filter(|e| e.kind == SoundKind::FloodBurst)
        .collect();
    assert_eq!(bursts.len(), 1, "{bursts:?}");
    assert!(
        out.iter().any(|e| e.kind == SoundKind::Rush),
        "the loop starts"
    );
}

/// BUGS.md #177: the water standing against the dam fell at once when it went, before the grid
/// had drawn its column, and the grid cleared its cells only up to the new level: a sheet of
/// water 2 m tall hung over the flood along the dam's old face for good, drawn as tall streaks
/// through the moving water. No water cell stands over an open one after the break.
#[test]
fn no_water_hangs_where_the_dam_stood() {
    // face-a-only: the flat world the scene builds on is face A's; the grid's columns are
    // face-local (`water::tests`).
    let scene = dam_break();
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    for tick in 0..60 * 6 {
        if tick == 180 {
            f.server.scene_event(&scene, 0).expect("the event");
        }
        f.server.step();
        f.take_all();
    }
    let w = f.server.world();
    let mut hanging = Vec::new();
    for z in 90..110 {
        for x in -24..24 {
            for r in row_of_m(20.0)..row_of_m(31.0) {
                if dwell_blocks::info(w.get_voxel(x, r, z)).liquid
                    && w.get_voxel(x, r - 1, z) == dwell_blocks::AIR
                {
                    hanging.push((x, r, z));
                }
            }
        }
    }
    assert!(
        hanging.is_empty(),
        "{} water cells over air, e.g. {:?}",
        hanging.len(),
        &hanging[..hanging.len().min(4)]
    );
}

#[test]
fn the_dam_blast_scene_blows_its_dam_open_and_the_lake_floods_out() {
    // face-a-only: the flat world the scene builds on is face A's.
    // Owner, 2026-11-24: "building dams, and then blowing them up with yellow dynamite, and the
    // water rushes out": the `dam_blast` scene's 12 yellow dynamite go off, the dam is breached
    // through its top (the water is a surface grid), pieces fly, and within 6 s water stands past
    // the dam.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/theater/scenes/dam_blast.json"
    );
    let scene = Scene::parse(&std::fs::read_to_string(path).unwrap()).expect("valid");
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    for _ in 0..60 {
        f.server.step();
        f.take_all();
    }
    let e: serde_json::Value =
        serde_json::from_str(&f.server.scene_event(&scene, 0).expect("the blast")).unwrap();
    assert_eq!(e["charges"].as_u64(), Some(12), "{e}");
    let mut pieces = 0;
    let mut wet = false;
    for _ in 0..60 * 6 {
        f.server.step();
        f.take_all();
        pieces = pieces.max(f.server.body_count());
        wet |= (110..130).any(|z| water_level(&f, 0, z).is_some());
    }
    assert!(pieces > 50, "the blast flung pieces: {pieces}");
    assert!(wet, "water past the dam within 6 s");
}

/// A measurement (owner, 2026-11-24: "building dams, and then blowing them up with yellow
/// dynamite ... so incredibly laggy ... Imagine a 20m high dam. And 12 dynamite"): the
/// `dam_blast` scene (a 20 m dam, its lake a metre under the top, 12 yellow dynamite in its
/// downstream face lit at once), a player watching from the land beside it. Prints each second's
/// tick mean and max, where the time went by phase, the bodies, the water past the dam and what
/// went to the player. `DWELL_REMOVE=1`: the dam deleted instead of blown (the water's alone).
#[test]
#[ignore = "a measurement: cargo test --release -p dwell-sim --test scenes measure_a -- --ignored --nocapture"]
fn measure_a_20_m_dam_blown_with_12_yellow_dynamite() {
    // face-a-only: a measurement on the flat world's face A.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/theater/scenes/dam_blast.json"
    );
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let removing = std::env::var("DWELL_REMOVE").is_ok();
    if removing {
        json["events"] = serde_json::json!([{ "atS": 3, "do": "remove", "target": "dam" }]);
    }
    let scene = Scene::parse(&json.to_string()).expect("valid");
    let mut f = Fixture::new(flat());
    // A player on the land beside the dam (the owner watching it), so the world round it is live.
    let w = f.join(1, &Client::new(1));
    let mut v = dwell_world::Chunk::default();
    dwell_world::generate_flat_chunk(
        dwell_world::ChunkCoord::from_array(w.verification_chunk),
        &mut v,
    );
    f.send(
        1,
        dwell_protocol::Message::WorldgenCheck(dwell_world::chunk_hash(&v)),
    );
    let t0 = std::time::Instant::now();
    let report = f.server.build_scene(&scene);
    println!(
        "built in {:.0} ms: {report}",
        t0.elapsed().as_secs_f64() * 1000.0
    );
    let h = f.server.player_handle_of(1).expect("a player");
    {
        let (_, physics, players) = f.server.sim();
        players.teleport(
            physics,
            h,
            dwell_physics::DVec3::new(20.0, 577.0, 115.0),
            dwell_physics::Vec3::ZERO,
        );
    }
    for _ in 0..120 {
        f.server.step();
        f.take_all();
    }
    println!("{:?}", f.server.scene_event(&scene, 0));
    f.server.tick_phases();
    for second in 0..12 {
        let mut ms = Vec::new();
        let (mut bytes, mut mods, mut chunks, mut worst) = (0usize, 0usize, 0usize, 0usize);
        let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
        for _ in 0..60 {
            let t = std::time::Instant::now();
            f.server.step();
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
            let mut tick_chunks = 0;
            for (m, n) in f.take(1) {
                bytes += n;
                if let dwell_protocol::Message::VoxelModification(v) = &m {
                    mods += 1;
                    chunks += v.chunks.len();
                    tick_chunks += v.chunks.len();
                    // What a modification writes that isn't water or air (the client's water-only
                    // path takes a change only if every cell is one).
                    for c in &v.chunks {
                        for ch in &c.changes {
                            let i = dwell_blocks::info(ch.material);
                            if ch.material != dwell_blocks::AIR && !i.liquid {
                                *kinds.entry(i.name.to_string()).or_default() += 1;
                            }
                        }
                    }
                }
            }
            worst = worst.max(tick_chunks);
        }
        println!("  not water: {kinds:?}");
        let max = ms.iter().copied().fold(0.0, f64::max);
        let mean = ms.iter().sum::<f64>() / ms.len() as f64;
        let mut phases: Vec<(&str, f64)> = f
            .server
            .tick_phases()
            .into_iter()
            .filter(|&(_, v)| v > 1.0)
            .collect();
        phases.sort_by(|a, b| b.1.total_cmp(&a.1));
        let top: Vec<String> = phases
            .iter()
            .take(5)
            .map(|(n, v)| format!("{n} {v:.0}"))
            .collect();
        let past = {
            let w = f.server.world();
            let mut n = 0;
            for z in 104..200 {
                for x in -10..=10 {
                    for r in row_of_m(554.0)..row_of_m(574.0) {
                        if dwell_blocks::info(w.get_voxel(x, r, z)).liquid {
                            n += 1;
                        }
                    }
                }
            }
            n
        };
        println!(
            "second {second}: tick mean {mean:.1} ms, max {max:.1} ms, bodies {}, water cells past the dam {past}; sent {:.0} kB, {mods} modifications of {chunks} chunks (most in a tick {worst}); ms by phase: {}",
            f.server.body_count(),
            bytes as f64 / 1000.0,
            top.join(", ")
        );
    }
}

#[test]
fn the_dam_playground_holds_four_dams_8_16_32_and_64_blocks_high_over_lower_rivers() {
    // face-a-only: the flat world the scenes build on is face A's. Owner, 2026-11-30: "a dam with a
    // lot of water behind it, leading into a lower river", then "Let's do 8/16/32/64".
    let read = |name: &str| {
        let path = format!(
            "{}/../../shared/theater/scenes/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        Scene::parse(&std::fs::read_to_string(path).expect("the scene file")).expect("valid")
    };
    let main = read("dam_playground");
    assert_eq!(main.new_world.as_deref(), Some("Dam playground"));
    let mut f = Fixture::new(flat());
    let t0 = std::time::Instant::now();
    let mut scenes = vec![main.clone()];
    scenes.extend(main.also.iter().map(|n| read(n)));
    for s in &scenes {
        let report = f.server.build_scene(s);
        eprintln!("{:>5.0} ms {report}", t0.elapsed().as_secs_f64() * 1000.0);
    }
    let mut heights = Vec::new();
    for s in scenes.iter().filter(|s| !s.walls.is_empty()) {
        let x = s.origin[0] as i32;
        let dam = &s.walls[0];
        heights.push(dam.height_blocks);
        // Water behind its dam, dry just below it, a river at its end well below the lake.
        let lake = water_top(&mut f, x, 240).unwrap_or_else(|| panic!("{}: a lake", s.name));
        assert!(
            water_top(&mut f, x, 270).is_none(),
            "{}: dry below the dam",
            s.name
        );
        let river = water_top(&mut f, x, 580).unwrap_or_else(|| panic!("{}: a river", s.name));
        assert!(
            river + 4.0 < lake,
            "{}: river {river} m under the lake {lake} m",
            s.name
        );
        // The lake's top one metre under the dam's.
        let floor = s.valley.floor_m(dam.at_m);
        let top = floor + f64::from(dam.height_blocks) * dam.block_m;
        assert!(
            (lake - (top - 1.0)).abs() <= 1.0,
            "{}: lake {lake} m, dam top {top} m",
            s.name
        );
    }
    heights.sort_unstable();
    assert_eq!(heights, [8, 16, 32, 64]);
    // Owner, 2026-11-30 ("It looks like we're looking at the lake top?"): every playground's land is the
    // flat world's ground, so its valleys open to the sky (they had been carved ~500 m under it).
    for s in &scenes {
        assert_eq!(
            s.valley.land_m,
            dwell_world::FLAT_TOP_M,
            "{}: its land at the flat world's ground",
            s.name
        );
    }
    // The spawn stands on the land beside the 16-block dam: ground under its feet, air at them.
    let [x, y, z] = main.spawn.expect("a spawn");
    let w = f.server.world();
    let (x, z) = (x.floor() as i32, z.floor() as i32);
    assert_eq!(
        w.get_voxel(x, row_of_m(y), z),
        dwell_blocks::AIR,
        "air at the feet"
    );
    let ground = (0..row_of_m(y))
        .rev()
        .find(|&r| w.get_voxel(x, r, z) != dwell_blocks::AIR);
    assert!(
        ground.is_some_and(|g| row_of_m(y) - g < 8),
        "ground just under the feet"
    );
    for up in [2.0, 10.0, 40.0] {
        assert_eq!(
            w.get_voxel(x, row_of_m(y + up), z),
            dwell_blocks::AIR,
            "open sky {up} m over the spawn"
        );
    }
}

/// A measurement (owner, 2026-11-30: "Let's measure cost right now for really heavy water flows
/// and where the costs are mainly"): the Dam playground's dam (`DWELL_DAM`: 8, 16, 32 or 64,
/// default 64) deleted at once, a player on the land beside it. Each second prints the server's
/// tick (mean, max, the top phases), the water's own time split (taking in edits, the flow's
/// substeps, the currents, drawing its cells), the water time run against the game time, what
/// went to the player (modifications, chunk changes, distinct chunks, cells) and what re-meshing
/// those chunks costs a client (each chunk meshed once per modification that touches it, as the
/// client does, unlit: `dwell_mesh::mesh_chunk_at`). The water runs inline with no step budget
/// (what keeping up in real time costs) unless `DWELL_BUDGET` gives one (the thread's: 200000).
#[test]
#[ignore = "a measurement: cargo test --release -p dwell-sim --test scenes measure_the_dam -- --ignored --nocapture"]
fn measure_the_dam_playgrounds_dam_break() {
    // face-a-only: a measurement on the flat world's face A.
    use dwell_sim::water::host::{CoreConfig, Placement, WaterHost};
    let dam = std::env::var("DWELL_DAM").unwrap_or_else(|_| "64".into());
    let name = if dam == "16" {
        "dam_playground".to_string()
    } else {
        format!("dam_playground_{dam}")
    };
    let path = format!(
        "{}/../../shared/theater/scenes/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    json["events"] = serde_json::json!([{ "atS": 0, "do": "remove", "target": "dam" }]);
    json["also"] = serde_json::json!([]);
    json.as_object_mut().unwrap().remove("spawn");
    json.as_object_mut().unwrap().remove("newWorld");
    let scene = Scene::parse(&json.to_string()).expect("valid");
    let budget = std::env::var("DWELL_BUDGET")
        .ok()
        .and_then(|b| b.parse().ok())
        .unwrap_or(usize::MAX / 4);
    let mut f = Fixture::new(flat());
    f.server.set_water_host(WaterHost::with_config(
        Placement::Inline,
        dwell_sim::water::Water::new(),
        CoreConfig {
            budget,
            max_owed: 0.0,
            slow: std::time::Duration::ZERO,
        },
    ));
    let w = f.join(1, &Client::new(1));
    let mut v = dwell_world::Chunk::default();
    dwell_world::generate_flat_chunk(
        dwell_world::ChunkCoord::from_array(w.verification_chunk),
        &mut v,
    );
    f.send(
        1,
        dwell_protocol::Message::WorldgenCheck(dwell_world::chunk_hash(&v)),
    );
    let t0 = std::time::Instant::now();
    let report = f.server.build_scene(&scene);
    println!(
        "built in {:.0} ms: {report}",
        t0.elapsed().as_secs_f64() * 1000.0
    );
    // On the land beside the dam, 110 m out from its axis (past the 64-block valley's rim).
    let x0 = scene.origin[0];
    let land = scene.valley.land_m;
    let h = f.server.player_handle_of(1).expect("a player");
    {
        let (_, physics, players) = f.server.sim();
        players.teleport(
            physics,
            h,
            dwell_physics::DVec3::new(x0 + 110.0, land + 1.0, 250.0),
            dwell_physics::Vec3::ZERO,
        );
    }
    for _ in 0..240 {
        f.server.step();
        f.take_all();
    }
    // A client's copy of the world near the dam, lit as a page's is (`enable_light`): the
    // water's modifications are applied to it as the page's chunk streamer does (`edit_chunk`,
    // then `light_changed`), and timed (the page's `mod.streamer`).
    let mut client = dwell_world::VoxelWorld::streamed();
    client.enable_light();
    let near: std::collections::HashSet<[i32; 3]> = {
        let near: Vec<(dwell_world::ChunkCoord, dwell_world::Chunk)> = f
            .server
            .world()
            .chunks()
            .filter(|(c, _)| {
                (f64::from(c.x * 32) - x0).abs() < 400.0 && c.z * 32 > -300 && c.z * 32 < 800
            })
            .map(|(c, k)| (*c, k.clone()))
            .collect();
        for (c, k) in &near {
            client.put(*c, k.clone());
        }
        let t = std::time::Instant::now();
        for (c, _) in &near {
            client.light_load(*c);
        }
        println!(
            "client copy: {} chunks lit in {:.0} ms",
            near.len(),
            t.elapsed().as_secs_f64() * 1000.0
        );
        near.iter().map(|(c, _)| c.to_array()).collect()
    };
    println!("{:?}", f.server.scene_event(&scene, 0));
    f.server.tick_phases();
    let cost0 = f.server.water().cost;
    let (mut cost_was, mut cols_was, mut t_was) = (
        cost0,
        f.server.water().column_steps,
        f.server.water().time(),
    );
    let mut total_mesh_ms = 0.0;
    let mut lod_was = f.server.lod().written_by_level;
    for second in 0..20 {
        let mut ms = Vec::new();
        let (mut bytes, mut mods, mut changes, mut cells) = (0usize, 0usize, 0usize, 0usize);
        let (mut client_ms, mut client_relit) = (0.0f64, 0usize);
        let mut distinct: std::collections::HashSet<[i32; 3]> = Default::default();
        let mut touched: Vec<[i32; 3]> = Vec::new();
        for _ in 0..60 {
            let t = std::time::Instant::now();
            f.server.step();
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
            for (m, n) in f.take(1) {
                bytes += n;
                if let dwell_protocol::Message::VoxelModification(v) = &m {
                    let t = std::time::Instant::now();
                    let mut relit = Vec::new();
                    for c in &v.chunks {
                        if near.contains(&c.coord) {
                            dwell_game::chunk_stream::ChunkStore::edit_chunk_unlit(
                                &mut client,
                                c,
                                &mut relit,
                            );
                        }
                    }
                    dwell_game::chunk_stream::ChunkStore::relight(&mut client, &relit);
                    let relit =
                        dwell_game::chunk_stream::ChunkStore::light_changed(&mut client).len();
                    client_ms += t.elapsed().as_secs_f64() * 1000.0;
                    client_relit += relit;
                    mods += 1;
                    changes += v.chunks.len();
                    for c in &v.chunks {
                        cells += c.changes.len();
                        distinct.insert(c.coord);
                        touched.push(c.coord);
                    }
                }
            }
        }
        // A client's re-meshing: each chunk once per modification that touched it.
        let mesh_ms = {
            let server_world = f.server.world();
            let mut t = 0.0;
            for c in &touched {
                let coord = dwell_world::ChunkCoord::from_array(*c);
                let padded = server_world.padded_box(coord, dwell_world::SKY_APRON);
                let s = std::time::Instant::now();
                let _ = dwell_mesh::mesh_chunk_at(
                    &padded,
                    false,
                    [coord.x * 32, coord.y * 32, coord.z * 32],
                );
                t += s.elapsed().as_secs_f64() * 1000.0;
            }
            t
        };
        total_mesh_ms += mesh_ms;
        let water = f.server.water();
        let c = water.cost;
        let cols = water.column_steps - cols_was;
        let water_s = water.time() - t_was;
        t_was = water.time();
        cols_was = water.column_steps;
        let awake = water.awake_chunks();
        let max = ms.iter().copied().fold(0.0, f64::max);
        let mean = ms.iter().sum::<f64>() / ms.len() as f64;
        let mut phases: Vec<(&str, f64)> = f
            .server
            .tick_phases()
            .into_iter()
            .filter(|&(_, v)| v > 1.0)
            .collect();
        phases.sort_by(|a, b| b.1.total_cmp(&a.1));
        let top: Vec<String> = phases
            .iter()
            .take(5)
            .map(|(n, v)| format!("{n} {v:.0}"))
            .collect();
        {
            let w = f.server.lod().written_by_level;
            let d: Vec<u64> = (0..16).map(|i| w[i] - lod_was[i]).collect();
            lod_was = w;
            println!(
                "s{second:>2}: lod sections written by level {:?}, {} dirty, {} held",
                &d[1..16],
                f.server.lod().dirty().len(),
                f.server.lod().held()
            );
        }
        println!(
            "s{second:>2}: client applies the modifications in {client_ms:.0} ms ({client_relit} chunks relit)"
        );
        println!(
            "s{second:>2}: tick mean {mean:.1} max {max:.1} ms | water {water_s:.2} s run, {awake} chunks awake, {:.1} M column-steps; ms: prep {:.0}, flow {:.0} (law {:.0}, rest law {:.0}, settle {:.0}, balance {:.0}), currents {:.0}, draw {:.0} ({} cols, {} rows); {} writes | sent {:.0} kB, {mods} mods, {changes} chunk changes ({} distinct), {cells} cells | client mesh {mesh_ms:.0} ms | phases ms: {}",
            cols as f64 / 1e6,
            c.prep_ms - cost_was.prep_ms,
            c.flow_ms - cost_was.flow_ms,
            c.law_ms - cost_was.law_ms,
            c.rest_law_ms - cost_was.rest_law_ms,
            c.settle_ms - cost_was.settle_ms,
            c.balance_ms - cost_was.balance_ms,
            c.currents_ms - cost_was.currents_ms,
            c.draw_ms - cost_was.draw_ms,
            c.draw_cols - cost_was.draw_cols,
            c.draw_rows - cost_was.draw_rows,
            c.writes - cost_was.writes,
            bytes as f64 / 1000.0,
            distinct.len(),
            top.join(", ")
        );
        cost_was = c;
    }
    println!("client meshing in all: {total_mesh_ms:.0} ms over 20 s");
}

/// The aqueduct river built (`dam_playground_aqueduct.json`) and run `secs` s of water.
fn aqueduct(secs: usize) -> Fixture {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/theater/scenes/dam_playground_aqueduct.json"
    );
    let scene = Scene::parse(&std::fs::read_to_string(path).unwrap()).expect("valid");
    let mut f = Fixture::new(flat());
    eprintln!("{}", f.server.build_scene(&scene));
    for _ in 0..60 * secs {
        f.server.step();
        f.take_all();
    }
    f
}

/// The aqueduct's crossing: 150 m down its axis (world x, z).
const CROSSING: (i32, i32) = (-300, 150);

fn liquid_at(f: &mut Fixture, (x, z): (i32, i32), m: f64) -> bool {
    dwell_blocks::info(f.server.world().get_voxel(x, row_of_m(m), z)).liquid
}

#[test]
fn the_aqueduct_river_splits_and_its_shallow_branch_crosses_over_the_steep_one() {
    // face-a-only: the flat world the scenes build on is face A's; the spring and sink on both
    // faces are `water::tests::a_spring_pours_its_rate_down_a_channel_and_a_sink_takes_it`.
    // Owner, 2026-11-30: "a new test river where it splits and crosses over itself, one is steeper
    // and then goes under the other, the other is shallower and crosses over, like an aquaduct".
    let mut f = aqueduct(0);
    // The crossing: the steep branch's sand bed 562 m up, the shallow branch's stone trough over it
    // (its slab under its 571.3 m floor), open air between.
    let (x, z) = CROSSING;
    let stone = dwell_blocks::require("dwell:stone");
    let sand = dwell_blocks::require("dwell:sand");
    let w = f.server.world();
    assert_eq!(w.get_voxel(x, row_of_m(561.75), z), sand, "the steep bed");
    assert_eq!(
        w.get_voxel(x, row_of_m(570.75), z),
        stone,
        "the trough's slab"
    );
    for m in [563.0, 566.0, 570.0] {
        assert_eq!(
            w.get_voxel(x, row_of_m(m), z),
            dwell_blocks::AIR,
            "open under the trough at {m} m"
        );
    }
    // The spring runs: after five minutes the shallow branch runs over the crossing in its trough
    // and on to its sink, which takes it; the steep branch runs down its cut toward the crossing.
    for _ in 0..60 * 300 {
        f.server.step();
        f.take_all();
    }
    let water = f.server.water();
    eprintln!(
        "poured {:.0} m³, sunk {:.0} m³, {} chunks awake",
        water.poured,
        water.sunk,
        water.awake_chunks()
    );
    assert!(water.poured > 2900.0, "the spring poured: {}", water.poured);
    assert!(
        water.sunk > 100.0,
        "the shallow branch's sink took water: {}",
        water.sunk
    );
    assert!(
        liquid_at(&mut f, CROSSING, 571.75),
        "water in the trough over the crossing"
    );
    assert!(!liquid_at(&mut f, CROSSING, 566.0), "air under it");
    let steep = f
        .server
        .water()
        .level_at(dwell_world::FaceFrame::A, -320, 130);
    assert!(
        steep.is_some_and(|l| l < 568.0),
        "the steep branch runs in its cut toward the crossing: {steep:?}"
    );
}

/// Owner, 2026-11-30, the aqueduct river: the steep branch "goes under the other". It can't yet:
/// the water is one surface per 1 m column (docs/WATER_SURFACE_GRID.md), and under the trough the
/// column's water is the trough's, so the steep branch stops where the trough starts (BUGS.md).
#[test]
#[ignore = "the water grid holds one surface per column: water can't run under the aqueduct's (BUGS.md)"]
fn the_aqueduct_rivers_steep_branch_runs_under_the_trough_to_its_sink() {
    // face-a-only: the flat world the scenes build on is face A's.
    let mut f = aqueduct(300);
    assert!(
        liquid_at(&mut f, CROSSING, 562.25),
        "water in the steep branch under the trough"
    );
    let below = f
        .server
        .water()
        .level_at(dwell_world::FaceFrame::A, -280, 170);
    assert!(below.is_some(), "the steep branch past the crossing");
}

#[test]
#[ignore = "a probe (BUGS.md #249)"]
fn probe_the_64_dams_cells_after_its_removal() {
    // face-a-only: a probe on the flat world's face A.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/theater/scenes/dam_playground_64.json"
    );
    let scene = Scene::parse(&std::fs::read_to_string(path).unwrap()).expect("valid");
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    let plan = scene.cells(|_| dwell_blocks::AIR);
    let dam: Vec<[i32; 3]> = plan.structures[0].1.clone();
    let stone = dwell_blocks::require("dwell:stone");
    let count = |f: &mut Fixture| {
        let w = f.server.world();
        let mut by: std::collections::BTreeMap<String, usize> = Default::default();
        for c in &dam {
            *by.entry(
                dwell_blocks::info(w.get_voxel(c[0], c[1], c[2]))
                    .name
                    .to_string(),
            )
            .or_default() += 1;
        }
        by
    };
    eprintln!("{} dam cells; before: {:?}", dam.len(), count(&mut f));
    eprintln!("{:?}", f.server.scene_event(&scene, 0));
    eprintln!("after the event: {:?}", count(&mut f));
    for _ in 0..600 {
        f.server.step();
        f.take_all();
    }
    eprintln!("10 s later: {:?}", count(&mut f));
    let w = f.server.world();
    let left: Vec<_> = dam
        .iter()
        .filter(|c| w.get_voxel(c[0], c[1], c[2]) == stone)
        .take(5)
        .collect();
    eprintln!("stone left, first few: {left:?}");
}

#[test]
#[ignore = "a measurement: run by hand"]
fn probe_heightfield_corners_across_chunk_boundaries_in_the_dam_break() {
    // face-a-only: a probe on the flat world's face A (owner, 2026-12-01, the tan rings): the
    // 64-block dam break at 12 s; every chunk's tile from its sky volume as a page's jobs carry it;
    // every world corner two chunks one over the other both draw, and whether they agree.
    use dwell_mesh::heightfield::*;
    use dwell_world::{SKY_APRON, SKY_EXTENT, SKY_VOLUME};
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../shared/theater/scenes/dam_playground_64.json"
    );
    let scene = Scene::parse(&std::fs::read_to_string(path).unwrap()).expect("valid");
    let mut f = Fixture::new(flat());
    f.server.build_scene(&scene);
    f.server.scene_event(&scene, 0).expect("the dam's removal");
    for _ in 0..720 {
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
    // world corner (x, z) → [(chunk y, height in world metres)]
    let mut at: std::collections::HashMap<[i32; 2], Vec<(i32, f32)>> = Default::default();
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
        let Some(tile) = water_tile(&block, &[], false) else {
            continue;
        };
        let fl: Vec<f32> = tile.lights.iter().map(|l| column_floor(*l)).collect();
        for v in 0..GRID_VERTICES {
            if let Some(p) = grid_vertex_grounded(&tile.levels, &fl, 1000.0, v, false) {
                let e = at
                    .entry([c[0] * 32 + p[0] as i32, c[2] * 32 + p[2] as i32])
                    .or_default();
                let h = c[1] as f32 * CHUNK_M + p[1];
                if !e.iter().any(|&(y, g)| y == c[1] && (g - h).abs() < 1e-4) {
                    e.push((c[1], h));
                }
            }
        }
    }
    let (mut shared, mut apart, mut worst) = (0usize, 0usize, 0f32);
    for hs in at.values() {
        for &(y, h) in hs {
            for &(y2, h2) in hs {
                if y2 == y + 1 {
                    shared += 1;
                    let d = (h - h2).abs();
                    if d > 0.05 {
                        apart += 1;
                        worst = worst.max(d);
                    }
                }
            }
        }
    }
    eprintln!(
        "corners drawn by two chunks one over the other: {shared}; apart > 5 cm: {apart}; worst {worst:.2} m"
    );
}
