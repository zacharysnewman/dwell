//! The moon world on the server (owner, 2026-12-07: "Make the moon the default world"): a player
//! joins a world of generator version 200, stands on its ground, and the server runs.

mod common;
use common::*;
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
