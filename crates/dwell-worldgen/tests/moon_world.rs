//! The moon world (owner, 2026-12-07: "Make the moon the default world", "Higher highs and lows
//! on the moon, still keeping 500m of underlayment per side", "increase the max elevation of the
//! moon up to 10km, scaling up the terrain, increase the moon radius to the same size as the
//! planet"): generator version 200's home disc.

use dwell_world::{Chunk, ChunkCoord, Face, GENERATOR_MOON};
use dwell_worldgen::grids::{CrateredTerrain, moon_world};

const RADIUS_M: f64 = 50_000.0;

dwell_world::both_faces!(
    /// Over the disc the ground stays between the 500 m of solid underlayment (the real moon's
    /// −8 km) and 16.5 km (+8 km), and fills much of that range (owner, 2026-12-08: "a solid 500
    /// [m] underlayment ... With full km range with -8km and +8km").
    fn the_moon_worlds_ground_spans_minus_8_to_plus_8_km_over_its_underlayment(f: FaceFrame) {
        let r = &moon_world().rules;
        assert_eq!((r.min_m, r.datum_m, r.max_m), (500.0, 8500.0, 16_500.0));
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for seed in [7u64, 42] {
            let m = CrateredTerrain::moon_world(seed, RADIUS_M);
            for k in 0..80 {
                for j in 0..80 {
                    let (x, z) = (-40_000.0 + k as f64 * 1000.0, -40_000.0 + j as f64 * 1000.0);
                    if x.hypot(z) > RADIUS_M {
                        continue;
                    }
                    let h = m.height(f.face, x, z);
                    lo = lo.min(h);
                    hi = hi.max(h);
                }
            }
        }
        assert!(lo >= r.min_m && hi <= r.max_m, "{lo}..{hi}");
        assert!(lo < 2000.0, "low basins near the underlayment: {lo}");
        assert!(hi > 14_000.0, "high ground near +8 km: {hi}");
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

// face-a-only: the crater profile is face-local, the same on both faces.
#[test]
fn a_complex_crater_has_a_flat_floor_terraced_walls_and_a_central_peak() {
    use dwell_worldgen::grids::Crater;
    let f = &moon_world().rules.craters;
    let k = f
        .complex
        .as_ref()
        .expect("the moon world's complex craters");
    let radius = 20_000.0;
    let c = Crater {
        x: 0.0,
        z: 0.0,
        radius,
        depth: (radius * k.depth_ratio).min(f.max_depth_m),
        rim: (radius * k.rim_ratio).min(f.max_rim_m),
        class: 0,
        complex: true,
    };
    let h = |share: f64| c.profile(share * radius, f);
    // Shallow for its width, as the real moon's large craters (depth about 0.06 of the width).
    assert!(c.depth / (2.0 * radius) < 0.1, "depth {}", c.depth);
    // The central peak stands over the floor, and the floor round it is flat.
    let floor = h(k.floor_fraction * 0.9);
    assert!(
        h(0.0) > floor + 0.3 * c.depth,
        "peak {} over floor {floor}",
        h(0.0)
    );
    assert!((h(k.peak_width * 1.2) - floor).abs() < 1.0, "flat floor");
    // The wall climbs in terraces: some stretches of it nearly level, others steep.
    let wall: Vec<f64> = (0..=200)
        .map(|i| h(k.floor_fraction + (1.0 - k.floor_fraction) * f64::from(i) / 200.0))
        .collect();
    let steps: Vec<f64> = wall.windows(2).map(|w| w[1] - w[0]).collect();
    let flat = steps.iter().filter(|d| d.abs() < 1.0).count();
    assert!(steps.iter().all(|d| *d >= -1e-6), "the wall climbs");
    assert!(flat > 40, "benches on the wall: {flat} level steps of 200");
    // And a simple bowl is about 0.2 as deep as it is wide.
    let d = 500.0 * f.depth_ratio;
    assert!(
        (d / 1000.0 - 0.2).abs() < 0.01,
        "a bowl's depth {d} for 1 km across"
    );
}

dwell_world::both_faces!(
    /// One or two giant craters a disc (the real moon's: a 100 km region holds one or two large
    /// complex craters), and no mountain ranges: over the disc steep ground (over 35°, a crater
    /// wall's or a peak's) stays under a seventh.
    fn the_moon_world_has_giant_craters_and_no_mountain_ranges(f: FaceFrame) {
        let mut giants = 0;
        for seed in 0..8u64 {
            let m = CrateredTerrain::moon_world(seed, RADIUS_M);
            giants += m
                .craters_near(f.face, 0.0, 0.0, RADIUS_M, 12_000.0)
                .iter()
                .filter(|c| c.complex && c.x.hypot(c.z) < RADIUS_M - c.radius * 0.5)
                .count();
        }
        assert!(
            (4..=24).contains(&giants),
            "giant craters over 8 discs: {giants}"
        );
        let m = CrateredTerrain::moon_world(7, RADIUS_M);
        let (mut steep, mut n) = (0, 0);
        for k in 0..40 {
            for j in 0..40 {
                let (x, z) = (-40_000.0 + k as f64 * 2000.0, -40_000.0 + j as f64 * 2000.0);
                if x.hypot(z) > RADIUS_M - 1000.0 {
                    continue;
                }
                let dh = (m.height(f.face, x + 10.0, z) - m.height(f.face, x, z)).abs();
                n += 1;
                if dh > 10.0 * 35f64.to_radians().tan() {
                    steep += 1;
                }
            }
        }
        assert!(steep * 7 < n, "steep ground: {steep} of {n} samples");
    }
);

// face-a-only: data validation, no face.
#[test]
fn a_bad_complex_crater_entry_fails_naming_it() {
    let text = include_str!("../../../shared/worldgen/moonworld.json");
    let bad = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        match dwell_worldgen::grids::parse_moon_world(&text.replacen(from, to, 1)) {
            Ok(_) => panic!("{to} accepted"),
            Err(e) => e,
        }
    };
    let e = bad("\"terraces\": 4", "\"terraces\": 2.5");
    assert!(e.contains("terraces"), "{e}");
    let e = bad("\"widthShare\": 0.18", "\"widthShare\": 0.9");
    assert!(e.contains("widthShare"), "{e}");
    let e = bad(
        "\"withoutGrids\": [\"dwell:moon\"]",
        "\"withoutGrids\": [\"dwell:mars\"]",
    );
    assert!(e.contains("dwell:mars"), "{e}");
    let e = bad(
        "\"withoutGrids\": [\"dwell:moon\"]",
        "\"withoutGrids\": [\"dwell:home\"]",
    );
    assert!(e.contains("home"), "{e}");
    assert!(dwell_worldgen::grids::parse_moon_world(text).is_ok());
}

// face-a-only: which grids a world has, no face.
#[test]
fn the_moon_world_goes_without_the_orbiting_moon() {
    use dwell_worldgen::world_has_grid;
    assert!(!world_has_grid(GENERATOR_MOON, "dwell:moon"));
    assert!(world_has_grid(GENERATOR_MOON, "dwell:sun"));
    for v in [dwell_world::GENERATOR_TERRAIN, dwell_world::GENERATOR_FLAT] {
        assert!(world_has_grid(v, "dwell:moon") && world_has_grid(v, "dwell:sun"));
    }
}
