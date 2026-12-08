//! The moon world (owner, 2026-12-07: "Make the moon the default world", "Higher highs and lows
//! on the moon, still keeping 500m of underlayment per side", "increase the max elevation of the
//! moon up to 10km, scaling up the terrain, increase the moon radius to the same size as the
//! planet"): generator version 200's home disc.

use dwell_world::{Chunk, ChunkCoord, Face, GENERATOR_MOON};
use dwell_worldgen::grids::{CrateredTerrain, moon_world};

const RADIUS_M: f64 = 50_000.0;

dwell_world::both_faces!(
    /// Over the disc the ground stays between the 500 m underlayment and 10 km, with real highs
    /// and lows (the moon's 72 m datum scaled up, peaks over 5 km and basins under 2 km).
    fn the_moon_worlds_ground_lies_between_its_base_and_ten_km(f: FaceFrame) {
        let m = CrateredTerrain::moon_world(7, RADIUS_M);
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for k in 0..60 {
            for j in 0..60 {
                let (x, z) = (-30_000.0 + k as f64 * 1000.0, -30_000.0 + j as f64 * 1000.0);
                let h = m.height(f.face, x, z);
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
        let r = &moon_world().rules;
        assert!(lo >= r.min_m && hi <= r.max_m, "{lo}..{hi}");
        assert!(hi > 5000.0, "high peaks: {hi}");
        assert!(lo < 2000.0, "low basins: {lo}");
        assert_eq!((r.min_m, r.max_m), (500.0, 10_000.0));
    }
);

// face-a-only: the world generator's chunk at a surface column of face A.
#[test]
fn generator_version_200_builds_the_moon_worlds_chunks() {
    let g = dwell_worldgen::generator_for(GENERATOR_MOON, 7);
    let m = CrateredTerrain::moon_world(7, RADIUS_M);
    let h = m.height(Face::A, 100.5, 100.5);
    let row = (h / dwell_world::CELL_H).floor() as i32;
    let coord = ChunkCoord::new(3, row.div_euclid(32), 3);
    let mut chunk = Chunk::default();
    g(coord, &mut chunk);
    let dust = dwell_blocks::require("dwell:moon_dust");
    let mare = dwell_blocks::require("dwell:moon_mare_dust");
    let name = |v: u16| dwell_blocks::block_of(v).name;
    let (dust, mare) = (name(dust), name(mare));
    assert!(
        chunk
            .voxels()
            .iter()
            .any(|&v| name(v) == dust || name(v) == mare),
        "moon dust at the surface (row {row})"
    );
    assert_eq!(dwell_world::world_type(GENERATOR_MOON), "moon");
    assert_eq!(
        dwell_world::current_generator(GENERATOR_MOON),
        GENERATOR_MOON
    );
}

// face-a-only: the spawn is face A's.
#[test]
fn the_moon_world_spawns_on_its_ground_and_draws_its_distance() {
    let at = dwell_worldgen::spawn_point_for(GENERATOR_MOON, 7);
    let m = CrateredTerrain::moon_world(7, RADIUS_M);
    let ground = m.height(Face::A, at[0], at[2]);
    assert!(
        at[1] >= 500.0 && (at[1] - ground).abs() < 2.0,
        "{at:?} over {ground}"
    );
    // the distant terrain: a coarse section round the spawn holds the moon's ground
    let bounds = dwell_worldgen::lod_bounds_for(GENERATOR_MOON, 7);
    let chunk = dwell_world::chunk_of_pos(at);
    let c = dwell_world::lod::ancestor(dwell_world::lod::lod_of_chunk(chunk), 5);
    let b = bounds(c.level, c.i, c.k);
    assert!(b.any_inside, "the section is on the disc");
}

dwell_world::both_faces!(
    /// The world's air test (what the server and clients skip generating) holds the moon's ground:
    /// the chunk at a column's top is not air, one 200 m over it is (BUGS.md #257: the flat world's
    /// test called every chunk over the flat ground air, so the moon's hills were never generated).
    fn the_moon_worlds_air_test_holds_its_ground(f: FaceFrame) {
        let m = CrateredTerrain::moon_world(7, RADIUS_M);
        let air = dwell_worldgen::air_test_for(GENERATOR_MOON, 7);
        let (x, z) = (100, 100);
        let top = m.top_row(f.face, x, z).expect("on the disc") as i32;
        let at = |row: i32| dwell_world::chunk_of(x as i32, f.row(row), z as i32);
        assert!(!air(at(top)), "the top's chunk {:?} (row {top})", at(top));
        assert!(air(at(top + 400)), "200 m over the top");
    }
);
