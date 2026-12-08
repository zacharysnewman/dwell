//! The spawn is never inside the ground (owner, 2026-12-08: "We should have tests that prove you're
//! not inside the ground when you spawn, fast failure. Like it should be a simple chunk test, if all
//! blocks are solid."). Each check generates only the chunks the player's body touches at the spawn
//! (no world map, no LOD) and fails at once if a body cell is solid or the feet stand on nothing.

use std::collections::HashMap;

use dwell_protocol::world_size::WorldSize;
use dwell_world::{CHUNK_SIZE, Chunk, ChunkCoord, ChunkGenerator, GENERATOR_MOON};

/// The standing player's height (`dwell-physics` `standing_height` 1.8 m), rounded up to cells.
const BODY_M: f64 = 2.0;

/// The block at world cell (x, y, z), generating its chunk once.
fn cell(g: &ChunkGenerator, cache: &mut HashMap<ChunkCoord, Chunk>, [x, y, z]: [i32; 3]) -> u16 {
    let c = dwell_world::chunk_of(x, y, z);
    let chunk = cache.entry(c).or_insert_with(|| {
        let mut ch = Chunk::default();
        g(c, &mut ch);
        ch
    });
    let s = CHUNK_SIZE;
    chunk.get(x.rem_euclid(s), y.rem_euclid(s), z.rem_euclid(s))
}

/// Panics, naming the cell, if the spawn of `version` puts the body in solid blocks or over air.
fn assert_spawn_clear(version: u32, seed: u64, size: WorldSize) {
    let at = dwell_worldgen::spawn_point_for_sized(version, seed, size);
    let g = dwell_worldgen::generator_for_sized(version, seed, size);
    let mut cache = HashMap::new();
    let [x, feet, z] = dwell_world::cell_of_pos(at);
    let rows = (BODY_M / dwell_world::CELL_H).ceil() as i32;
    let ctx = format!("generator {version}, seed {seed}, size {size:?}, spawn {at:?}");
    // The spawn's own chunk entirely solid: the fastest, plainest failure.
    let solid = |v: u16| dwell_blocks::info(v).solid;
    {
        cell(&g, &mut cache, [x, feet, z]);
        let c = dwell_world::chunk_of(x, feet, z);
        assert!(
            !cache[&c].voxels().iter().all(|&v| solid(v)),
            "{ctx}: the spawn's chunk {c:?} is all solid (the player spawns inside the ground)"
        );
    }
    for dy in 0..rows {
        let v = cell(&g, &mut cache, [x, feet + dy, z]);
        assert!(
            !solid(v),
            "{ctx}: the body's cell {:?} is {} (inside the ground)",
            [x, feet + dy, z],
            dwell_blocks::info(v).name
        );
    }
    // Standing on something: a solid cell within a metre under the feet.
    let floor = (1..=(1.0 / dwell_world::CELL_H) as i32 + 1)
        .find(|&d| solid(cell(&g, &mut cache, [x, feet - d, z])));
    let Some(d) = floor else {
        panic!("{ctx}: nothing solid under the feet");
    };
    // The world's air test (what the server and clients skip generating) must not call the chunks
    // round the feet empty: one that does is never generated, so the player falls through it and
    // only the distant terrain is drawn (BUGS.md #257).
    let air = dwell_worldgen::air_test_for_sized(version, seed, size);
    for y in [feet - d, feet] {
        let c = dwell_world::chunk_of(x, y, z);
        assert!(
            !air(c) || !cache[&c].voxels().iter().any(|&v| solid(v)),
            "{ctx}: the air test calls chunk {c:?} (row {y}) all air, but it holds the ground"
        );
    }
}

const SEEDS: [u64; 5] = [0, 1, 7, 42, 0xdead_beef];

// face-a-only: every spawn is face A's.
#[test]
fn the_moon_worlds_spawn_is_on_its_ground_not_in_it() {
    for seed in SEEDS {
        assert_spawn_clear(GENERATOR_MOON, seed, WorldSize::DEFAULT);
    }
    assert_spawn_clear(GENERATOR_MOON, 7, WorldSize { radius_scale: 2 });
}

// face-a-only: every spawn is face A's.
#[test]
fn the_flat_and_sandbox_worlds_spawn_on_their_ground_not_in_it() {
    for version in [0, 100] {
        for seed in [0, 7] {
            assert_spawn_clear(version, seed, WorldSize::DEFAULT);
        }
    }
}
