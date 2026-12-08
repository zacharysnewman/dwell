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
