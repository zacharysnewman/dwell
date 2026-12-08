//! The moon world on the server (owner, 2026-12-07: "Make the moon the default world"): a player
//! joins a world of generator version 200, stands on its ground, and the server runs.

mod common;
use common::*;
use dwell_protocol::*;
use dwell_sim::server::ServerConfig;

// face-a-only: the moon world's spawn is on face A.
#[test]
fn a_player_joins_the_moon_world_and_stands_on_its_ground() {
    let mut f = Fixture::new(ServerConfig {
        generator_version: dwell_world::GENERATOR_MOON,
        spawn: None,
        world_seed: 7,
        pregen_radius_chunks: 1,
        ..flat()
    });
    let w = f.join(1, &Client::new(1));
    for _ in 0..180 {
        f.server.step();
        f.take_all();
    }
    let feet = f.server.feet_of(w.player_id).expect("a live player");
    assert!(
        feet[1] >= 500.0 && feet[1] <= 16_500.0,
        "on the moon's ground: {feet:?}"
    );
}

// face-a-only: which grids a world has, no face.
#[test]
fn the_moon_world_has_no_orbiting_moon_and_the_planet_keeps_it() {
    use dwell_look::celestial::Celestial;
    use dwell_look::daynight::DAY_NIGHT;
    let names = |version: u32| {
        let f = Fixture::new(ServerConfig {
            generator_version: version,
            spawn: None,
            world_seed: 7,
            pregen_radius_chunks: 0,
            ..flat()
        });
        let all = dwell_worldgen::grids::grids();
        let built: Vec<String> = f
            .server
            .grids()
            .slots
            .iter()
            .map(|s| all[usize::from(s.index)].name.clone())
            .collect();
        let map: Vec<String> =
            dwell_sim::travel::TravelMap::new(7, 25_000.0, Celestial::new(DAY_NIGHT, None))
                .for_world(version)
                .grids
                .iter()
                .map(|g| g.1.name.clone())
                .collect();
        assert_eq!(built, map, "the client's travel map as the server's grids");
        built
    };
    let moon = names(dwell_world::GENERATOR_MOON);
    assert!(!moon.iter().any(|n| n == "dwell:moon"), "{moon:?}");
    assert!(moon.iter().any(|n| n == "dwell:sun"), "{moon:?}");
    let planet = names(dwell_world::GENERATOR_TERRAIN);
    assert!(planet.iter().any(|n| n == "dwell:moon"), "{planet:?}");
}

/// Feet height after `ticks` of a jump from standing (the server's own player).
fn jump_peak(version: u32) -> (f32, f64) {
    let mut f = Fixture::new(ServerConfig {
        generator_version: version,
        spawn: None,
        world_seed: 7,
        pregen_radius_chunks: 1,
        ..flat()
    });
    let w = f.join(1, &Client::new(1));
    for _ in 0..120 {
        f.server.step();
        f.take_all();
    }
    let h = f
        .server
        .player_handle_of(w.player_id)
        .expect("a live player");
    let scale = f.server.players().gravity_scale(h);
    let ground = f.server.feet_of(w.player_id).expect("live")[1];
    let mut peak = ground;
    for (t, seq) in (0..360).zip(1u32..) {
        let buttons = if t < 3 { input_buttons::JUMP } else { 0 };
        let m = Message::PlayerInput(PlayerInput {
            last_snapshot_tick: 0,
            inputs: vec![InputFrame {
                seq,
                move_x: 0,
                move_y: 0,
                buttons,
                yaw: 0,
                pitch: 0,
            }],
        });
        f.server.on_datagram(1, &m.encode());
        f.server.step();
        f.take_all();
        peak = peak.max(f.server.feet_of(w.player_id).expect("live")[1]);
    }
    (scale, peak - ground)
}

// face-a-only: the spawn is face A's; gravity is face-local.
#[test]
fn the_moon_world_has_the_moons_gravity() {
    // Owner, 2026-12-08: "Yes it should be moon gravity default."
    assert!(
        (dwell_worldgen::home_gravity_scale(dwell_world::GENERATOR_MOON) - 0.1667).abs() < 1e-9
    );
    let (moon, moon_jump) = jump_peak(dwell_world::GENERATOR_MOON);
    let (flat_scale, flat_jump) = jump_peak(dwell_world::GENERATOR_FLAT);
    assert!(
        (moon - 0.1667).abs() < 1e-6,
        "the moon world's player: {moon}"
    );
    assert_eq!(flat_scale, 1.0);
    assert!(
        moon_jump > 4.0 * flat_jump,
        "a jump on the moon {moon_jump} m, on the flat world {flat_jump} m"
    );
}

// face-a-only: the travel rules have no face.
#[test]
fn the_clients_travel_rules_give_the_moon_worlds_home_the_moons_gravity() {
    use dwell_look::celestial::Celestial;
    use dwell_look::daynight::DAY_NIGHT;
    use dwell_physics::predictor::GridTravel;
    let map = |v: u32| {
        dwell_sim::travel::TravelMap::new(7, 25_000.0, Celestial::new(DAY_NIGHT, None)).for_world(v)
    };
    assert!((map(dwell_world::GENERATOR_MOON).gravity_scale(0) - 0.1667).abs() < 1e-6);
    assert_eq!(map(dwell_world::GENERATOR_TERRAIN).gravity_scale(0), 1.0);
}
