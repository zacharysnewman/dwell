//! The terrain's behaviour beyond the goldens (ported from the C++ worldgen, island and bifacial
//! tests): noise precision, heights, purity, point queries, bounds, the air test, the fill, spawn,
//! and the two faces.

use dwell_blocks::{StateId, info, mirror, require};
use dwell_world::*;
use dwell_worldgen::noise::{fbm2, lattice, perlin2, perlin2f};
use dwell_worldgen::*;

const S: i32 = CHUNK_SIZE;

/// A solid cell (the registry's data): decorations such as tall grass are not.
fn solid(m: StateId) -> bool {
    dwell_blocks::info(m).solid
}

/// What the generator puts over the ground: one of `shared/worldgen/decorations.json`'s blocks.
fn decoration(m: StateId) -> bool {
    dwell_worldgen::decorations::DECORATIONS
        .iter()
        .any(|d| dwell_blocks::require(d.block) == m)
}

/// The block a state is made of: a stored ramp (`dwell:grass_ramp[...]`) is its base material's.
fn material(m: StateId) -> StateId {
    let name = dwell_blocks::block_of(m).name;
    match name.strip_suffix("_ramp") {
        Some(base) => require(base),
        None => m,
    }
}

/// What the generator's structure placements put over the ground (the pines' log and leaves).
fn placed(m: StateId) -> bool {
    // Any state of a tree's blocks (species logs and leaves carry their own properties).
    matches!(dwell_blocks::block_of(m).name, "dwell:log" | "dwell:leaves")
}

/// The core's fill at face-local row `y` (from the midplane): the bedrock in its first rows
/// (`shared/worldgen/midplane.json`), stone over it.
fn core_at(y: i32) -> StateId {
    let rows = dwell_worldgen::portals::MIDPLANE.bedrock_rows;
    // face-boundary: a face-local row's height over the midplane (these tests are face A's)
    if y - MIDPLANE_Y < rows {
        require(dwell_worldgen::portals::MIDPLANE.bedrock)
    } else {
        M.stone
    }
}

fn gen_chunk(g: &TerrainGenerator, c: ChunkCoord) -> Chunk {
    let mut chunk = Chunk::default();
    g.generate(c, &mut chunk);
    chunk
}

fn gen_world(g: &BifacialTerrain, c: ChunkCoord) -> Chunk {
    let mut chunk = Chunk::default();
    g.generate(c, &mut chunk);
    chunk
}

/// The steepest column of a 250 m grid within 12 km of the centre (by its slope over ±4 m).
fn steepest_near_centre(g: &TerrainGenerator) -> (i32, i32) {
    let mut best = (0.0f32, (0, 0));
    for z in (-12_000..=12_000).step_by(250) {
        for x in (-12_000..=12_000).step_by(250) {
            let dx = g.column_at(x + 4, z).height - g.column_at(x - 4, z).height;
            let dz = g.column_at(x, z + 4).height - g.column_at(x, z - 4).height;
            let slope = dx.hypot(dz) / 8.0;
            if slope > best.0 {
                best = (slope, (x, z));
            }
        }
    }
    best.1
}

/// Where the island's coast crosses the +x axis (the first sea column, 16 m steps).
fn coast_on_axis(g: &TerrainGenerator) -> (i32, i32) {
    let mut x = 0;
    while g.column_at(x, 0).height >= (dwell_world::SEA_LEVEL_M as f32) {
        x += 16;
    }
    (x, 0)
}

#[test]
fn gradient_noise_is_zero_on_the_lattice_bounded_and_continuous() {
    for i in -3..=3 {
        assert_eq!(perlin2f(7, i as f32, (2 * i) as f32), 0.0);
    }
    let (mut lo, mut hi, mut max_step) = (0f32, 0f32, 0f32);
    let mut prev = perlin2f(3, -50.0, 0.7);
    for i in 1..20000 {
        let v = perlin2f(3, -50.0 + i as f32 * 0.005, 0.7);
        lo = lo.min(v);
        hi = hi.max(v);
        max_step = max_step.max((v - prev).abs());
        prev = v;
    }
    assert!(
        lo > -1.1 && hi < 1.1 && hi - lo > 0.8 && max_step < 0.02,
        "{lo} {hi} {max_step}"
    );
    assert_ne!(perlin2f(3, 1.25, -3.75), perlin2f(4, 1.25, -3.75));
}

#[test]
fn noise_is_as_detailed_8000_km_out_as_at_the_origin() {
    const FAR: i64 = 7_999_488;
    for origin in [0, FAR, -FAR] {
        let mut repeats = 0;
        let mut largest = 0f32;
        for i in 0..1024 {
            let a = fbm2(9, origin + i, 17, 28, 3, None);
            let b = fbm2(9, origin + i + 1, 17, 28, 3, None);
            repeats += i32::from(a == b);
            largest = largest.max((b - a).abs());
        }
        assert_eq!(repeats, 0, "{origin}");
        assert!(largest < 0.2, "{origin}: {largest}");
        // The split is exact: the offset of x equals that of x's offset in its cell.
        let l = lattice(origin + 13, 28, 2);
        assert_eq!(l.frac, lattice((origin + 13).rem_euclid(28), 28, 2).frac);
    }
    let _ = perlin2;
}

#[test]
fn fractal_sums_stay_in_range() {
    for i in 0..5000i64 {
        assert!(fbm2(11, i * 37, i * -21, 100, 5, None).abs() <= 1.1);
    }
}

#[test]
fn heights_a_low_shore_land_rising_inland_a_deep_sea_floor() {
    let g = TerrainGenerator::new(0);
    let (cx, cz) = coast_on_axis(&g);
    let (mut highest, mut lowest) = (f32::MIN, f32::MAX);
    for z in (-30_000..=30_000).step_by(500) {
        for x in (-30_000..=30_000).step_by(500) {
            let h = g.column_at(x, z).height;
            highest = highest.max(h);
            lowest = lowest.min(h);
        }
    }
    // Face-local heights from the midplane: sea level 72 (32 before 0.76), the core's top 10.
    let sea = dwell_world::SEA_LEVEL_M as f32;
    // The world map's mountains (ADR 0049): the uplift layer's ranges, ~2,300–2,600 m.
    assert!(
        highest > sea + 1800.0 && highest < sea + 3000.0,
        "{highest}"
    );
    // The deep sea of 0.76 (owner, 2026-11-18: "Sea level +40m and a steeper shelf"): its floor
    // reaches the ground's least height, on the core.
    assert!(
        lowest >= dwell_worldgen::GROUND_MIN_M as f32 - 0.01 && lowest < sea - 50.0,
        "{lowest}"
    );
    assert!((g.column_at(cx, cz).height - sea).abs() < 6.0);
}

#[test]
fn a_chunk_is_a_pure_function_of_seed_and_coordinate() {
    let (a, b, c) = (
        TerrainGenerator::new(123),
        TerrainGenerator::new(123),
        TerrainGenerator::new(124),
    );
    // The chunk at the ground (rows) of column (48, −16), which the seed moves (the hills reach
    // ~500 m).
    let cy = floor_div(a.ground_y(48, -16).expect("inside"), S);
    let coord = ChunkCoord::new(1, cy, -1);
    assert_eq!(gen_chunk(&a, coord).voxels(), gen_chunk(&b, coord).voxels());
    assert_ne!(gen_chunk(&a, coord).voxels(), gen_chunk(&c, coord).voxels());
    let n = ChunkCoord::new(2, cy, -1);
    let mut w1 = VoxelWorld::new(generator_for(GENERATOR_TERRAIN, 123), None);
    let mut w2 = VoxelWorld::new(generator_for(GENERATOR_TERRAIN, 123), None);
    w1.get_or_create(coord);
    w1.get_or_create(n);
    w2.get_or_create(n);
    w2.get_or_create(coord);
    assert_eq!(
        w1.find(coord).map(Chunk::voxels),
        w2.find(coord).map(Chunk::voxels)
    );
    assert_eq!(w1.find(n).map(Chunk::voxels), w2.find(n).map(Chunk::voxels));
}

#[test]
fn point_queries_agree_with_the_chunk_path() {
    let g = TerrainGenerator::new(0);
    let (cx, cz) = coast_on_axis(&g);
    let mut coords = vec![
        ChunkCoord::new(0, 0, 0),
        ChunkCoord::new(0, 2, 0),
        ChunkCoord::new(-1, 1, 3),
        ChunkCoord::new(-1, -3, 3),
    ];
    for (x, z) in [(cx, cz), (cx + 600, cz), (-9000, 4000)] {
        coords.push(chunk_of(x, g.ground_y(x, z).expect("inside"), z));
    }
    for c in coords {
        let chunk = gen_chunk(&g, c);
        for z in (0..S).step_by(3) {
            for y in (0..S).step_by(2) {
                for x in (0..S).step_by(3) {
                    // The point query is the terrain's: placed trees stand over it.
                    if placed(chunk.get(x, y, z)) {
                        continue;
                    }
                    assert_eq!(
                        solid(chunk.get(x, y, z)),
                        g.solid_at(c.x * S + x, c.y * S + y, c.z * S + z),
                        "{c:?} {x},{y},{z}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_core_is_stone_nothing_below_the_face_or_over_the_build_volume() {
    let g = TerrainGenerator::new(5);
    let bottom = MIDPLANE_Y / S;
    // The core (ADR 0025 D1; 512 m since 0.76) under land, the coast and the open sea: every
    // chunk it fills, row by row.
    for column in [(0, 0), (780, 0), (0, -1400), (1200, 300)] {
        for cy in 0..(CORE_LAYERS + S - 1) / S {
            let floor = gen_chunk(&g, ChunkCoord::new(column.0, bottom + cy, column.1));
            for y in (0..S).take_while(|&y| cy * S + y < CORE_LAYERS) {
                for z in 0..S {
                    for x in 0..S {
                        assert_eq!(
                            floor.get(x, y, z),
                            core_at(cy * S + y),
                            "{column:?} row {}",
                            cy * S + y
                        );
                    }
                }
            }
        }
    }
    for cy in [
        bottom - 1,
        dwell_worldgen::terrain::FACE_MAX_Y / S,
        MAX_CHUNK_Y + 1,
    ] {
        assert!(
            gen_chunk(&g, ChunkCoord::new(0, cy, 0))
                .voxels()
                .iter()
                .all(|&v| v == M.air)
        );
    }
}

#[test]
fn beyond_the_rim_nothing_is_generated() {
    let g = TerrainGenerator::new(5);
    let column = ChunkCoord::new(1104, 0, 1104);
    assert_eq!(chunk_disc_overlap(column.x, column.z), DiscOverlap::Partial);
    let bottom = MIDPLANE_Y / S;
    let (mut inside, mut outside) = (0, 0);
    for cy in [bottom, 1] {
        let chunk = gen_chunk(&g, ChunkCoord::new(column.x, cy, column.z));
        for z in 0..S {
            for x in 0..S {
                let inn =
                    inside_world_disc(i64::from(column.x * S + x), i64::from(column.z * S + z));
                if cy == bottom {
                    if inn { inside += 1 } else { outside += 1 }
                }
                for y in 0..S {
                    let wx = i64::from(column.x * S + x);
                    let wz = i64::from(column.z * S + z);
                    if !inn || !inside_build_volume(wx, i64::from(cy * S + y), wz) {
                        assert_eq!(chunk.get(x, y, z), M.air);
                    } else if cy == bottom && y < CORE_LAYERS {
                        assert_eq!(chunk.get(x, y, z), core_at(y));
                    }
                }
            }
        }
    }
    assert!(inside > 0 && outside > 0);
    let air = air_test_for(GENERATOR_TERRAIN, 5);
    for cy in [bottom, -1, 1, 3] {
        let c = ChunkCoord::new(1563, cy, 0);
        assert_eq!(chunk_disc_overlap(c.x, c.z), DiscOverlap::Outside);
        assert!(gen_chunk(&g, c).voxels().iter().all(|&v| v == M.air));
        assert!(air(c) && g.is_air_chunk(c));
    }
    assert!(g.column_at(1563 * S, 0).outside);
    assert!(!g.solid_at(1563 * S, MIDPLANE_Y, 0));
    assert!(g.solid_at(1560 * S, MIDPLANE_Y, 0));
}

#[test]
fn chunks_the_air_test_calls_air_generate_as_air() {
    for seed in [0u64, 20_260_925] {
        let g = TerrainGenerator::new(seed)
            .with_volume(dwell_worldgen::volume::terrain_volume().expect("the terrain's volume"));
        let air = air_test_for(GENERATOR_TERRAIN, seed);
        let (mut sky, mut checked) = (0, 0);
        for (cx, cz) in [
            (0, 0),
            (5, -3),
            (-14, -36),
            (700, -12),
            (1560, 10),
            (-3, 1550),
        ] {
            let surface = floor_div(
                dwell_world::row_of_m(g.column_at(cx * S, cz * S).height.into()),
                S,
            );
            for cy in (surface - 2).max(0)..=surface + 6 {
                let c = ChunkCoord::new(cx, cy, cz);
                let is_air = air(c);
                assert_eq!(is_air, g.is_air_chunk(c), "{c:?}");
                checked += 1;
                if is_air {
                    sky += 1;
                    assert!(
                        gen_chunk(&g, c).voxels().iter().all(|&v| v == M.air),
                        "{c:?}"
                    );
                }
            }
        }
        assert!(sky > checked / 4);
    }
    let generate = generator_for(GENERATOR_FLAT, 0);
    let air = air_test_for(GENERATOR_FLAT, 0);
    for cy in -3..=2 {
        for cx in -2..=1 {
            let c = ChunkCoord::new(cx, cy, 0);
            if air(c) {
                let mut chunk = Chunk::default();
                generate(c, &mut chunk);
                assert!(chunk.voxels().iter().all(|&v| v == M.air));
            }
        }
    }
    assert!(air(ChunkCoord::new(0, FLAT_TOP_Y / S, 0)));
    assert!(!air(ChunkCoord::new(0, FLAT_TOP_Y / S - 1, 0)));
    assert!(air(ChunkCoord::new(0, -1, 0)));
}

#[test]
fn the_sandbox_is_the_flat_world_in_its_indestructible_floor_block() {
    let floor = require(SANDBOX_FLOOR);
    assert!(info(floor).indestructible && info(floor).solid && !info(floor).placeable);
    let sandbox = generator_for(GENERATOR_SANDBOX, 7);
    let flat = generator_for(GENERATOR_FLAT, 7);
    let air = air_test_for(GENERATOR_SANDBOX, 7);
    for c in [
        (0, 0, 0),
        (0, 1, 0),
        (3, -5, -2),
        (0, MIDPLANE_Y / S - 1, 0),
    ] {
        let c = ChunkCoord::new(c.0, c.1, c.2);
        let (mut a, mut b) = (Chunk::default(), Chunk::default());
        sandbox(c, &mut a);
        flat(c, &mut b);
        // The same shape as the flat world, every solid cell of it the floor.
        for (&s, &f) in a.voxels().iter().zip(b.voxels().iter()) {
            assert_eq!(s, if f == M.air { M.air } else { floor }, "{c:?}");
        }
        if air(c) {
            assert!(a.voxels().iter().all(|&v| v == M.air));
        }
    }
    let mut world = VoxelWorld::new(sandbox, None);
    assert_eq!(world.get_voxel(3, FLAT_TOP_Y - 1, 3), floor);
    assert_eq!(world.get_voxel(3, MIDPLANE_Y, 3), floor);
    assert_eq!(world.get_voxel(3, FLAT_TOP_Y, 3), M.air);
    assert_eq!(world.get_voxel(3, MIDPLANE_Y - 1, 3), M.air);
    // The floor is a full cube (not an adaptive natural block like the flat world's grass, which
    // rests at half height): the spawn stands on top of it, not half a metre inside it.
    assert_eq!(
        spawn_point_for(GENERATOR_SANDBOX, 7),
        [0.5, FLAT_TOP_M, 0.5]
    );
}

#[test]
fn the_flat_world_and_retired_versions_are_unchanged_by_the_sandbox() {
    // The flat world's ground chunk, what every version but terrain and sandbox generates.
    let mut chunk = Chunk::default();
    let ground = ChunkCoord::new(0, FLAT_TOP_Y / S - 1, 0);
    generate_flat_chunk(ground, &mut chunk);
    let flat_hash = chunk_hash(&chunk);
    for version in [GENERATOR_FLAT, 1, 2, 7, 9, 99] {
        let mut c = Chunk::default();
        generator_for(version, 3)(ground, &mut c);
        assert_eq!(chunk_hash(&c), flat_hash, "version {version}");
    }
    assert_eq!(chunk.get(0, 31, 0), M.grass);
    assert_eq!(chunk.get(0, 30, 0), M.dirt);
    assert_eq!(chunk.get(0, 27, 0), M.stone);
}

#[test]
fn the_fill_grass_over_dirt_sand_at_the_shore_sea_to_its_level() {
    use dwell_worldgen::terrain::Band;
    let g = TerrainGenerator::new(0);
    let snow = require("dwell:snowy_grass");
    let (cx, cz) = coast_on_axis(&g);
    let (mut water, mut grass, mut sand, mut decorated) = (0, 0, 0, 0);
    // Depths and the shore in rows of cells.
    let r = |m: f64| rows_for_m(m);
    // From the coastal plain's grass out over its beach into the sea.
    for x in (cx - 1600..=cx + 200).step_by(60) {
        let h = g.ground_y(x, cz).expect("inside");
        // Up to the sea's own row too: off the steep shelf (0.76) the water stands far over the bed.
        let top = (floor_div(h, S) + 1).max(floor_div(SEA_LEVEL, S));
        for cy in floor_div(h, S) - 1..=top {
            let c = chunk_of(x, cy * S, cz);
            let chunk = gen_chunk(&g, c);
            // A trunk's pad levels its columns (WORK_QUEUE item 44): their fill is the pad's.
            let (lo, hi) = ((c.x * S, c.z * S), (c.x * S + S - 1, c.z * S + S - 1));
            let pads =
                dwell_worldgen::placements::pads_over(g.planters(), &g.trees_in(lo, hi), lo, hi);
            for z in 0..S {
                for lx in 0..S {
                    if pads[(z * S + lx) as usize].is_some() {
                        continue;
                    }
                    let ground = g.ground_y(c.x * S + lx, c.z * S + z).expect("inside");
                    let col = g.column_at(c.x * S + lx, c.z * S + z);
                    let water_row = col.water_row();
                    for y in 0..S {
                        let wy = c.y * S + y;
                        // face-boundary: this test is of face A's generator alone
                        if wy < MIDPLANE_Y {
                            continue; // face B's rows: this is face A's generator
                        }
                        // A stored ramp topping a column is its material, shaped.
                        let m = material(chunk.get(lx, y, z));
                        let depth = ground - wy;
                        // A decoration stands on the ground up to 2 m (4 rows) tall: 2 m grass.
                        if (-4..=-1).contains(&depth) && wy >= water_row && decoration(m) {
                            decorated += 1;
                        } else if depth < 0 && wy >= water_row && placed(m) {
                            // A placed structure's (tests/placements.rs).
                        } else if depth < 0 {
                            assert_eq!(
                                m,
                                if wy < water_row { M.water } else { M.air },
                                "{} at depth {depth}, water {}",
                                dwell_blocks::block_of(m).name,
                                wy - water_row
                            );
                            water += i32::from(m == M.water);
                        } else if wy < MIDPLANE_Y + CORE_LAYERS {
                            // face-boundary: face A's core
                            assert_eq!(m, core_at(wy)); // the core, on the bedrock
                        } else if col.band == Band::Shore {
                            // The shore and every bed under water (the top holds the water: its
                            // flooded state; any block); low shores only by the sea.
                            assert!(
                                ground < SEA_LEVEL + r(2.0) || col.water != terrain::Water::None
                            );
                            let m = dwell_blocks::with_property(m, "flooded", "false").unwrap_or(m);
                            assert_eq!(m, if depth < r(3.0) { M.sand } else { M.stone });
                            sand += i32::from(m == M.sand);
                        } else if col.band == Band::Rock {
                            assert_eq!(m, M.stone);
                        } else {
                            // The default biome's upper band (over the snow line) is snow.
                            let top = if col.palette == 1 { snow } else { M.grass };
                            let want = if depth == 0 {
                                top
                            } else if depth <= r(3.0) {
                                M.dirt
                            } else {
                                M.stone
                            };
                            assert_eq!(
                                m,
                                want,
                                "{} for {} at depth {depth}, ({}, {wy}, {}): state_at {}",
                                dwell_blocks::block_of(m).name,
                                dwell_blocks::block_of(want).name,
                                c.x * S + lx,
                                c.z * S + z,
                                dwell_blocks::block_of(g.state_at(c.x * S + lx, wy, c.z * S + z))
                                    .name
                            );
                            grass += i32::from(m == M.grass);
                        }
                    }
                }
            }
        }
    }
    assert!(
        water > 100 && grass > 100 && sand > 100 && decorated > 10,
        "{water} {grass} {sand} {decorated}"
    );
}

#[test]
fn players_spawn_on_level_dry_ground_by_a_river_not_on_a_peak() {
    // terrain.json `spawn` (ADR 0049): level dry land, low (not a peak), by a river when one is
    // near, the suitable land nearest the disc's centre first.
    let rule = dwell_worldgen::terrain::SURFACE;
    let mut by_river = 0;
    // The spawn search's point (since 0.58 the spawn is the shrine nearest it, tests/shrines.rs).
    for seed in 0..16u64 {
        let t = dwell_worldgen::BifacialTerrain::new(seed);
        let a = t.local(dwell_world::Face::A);
        let s = a.spawn_search_point();
        // With no grid shrine near the point, the spawn's own shrine stands on the patch (seed 3):
        // the patch is then the shrine's floor, not open air (tests/shrines.rs checks its stand).
        let sh = a.shrines().expect("shrines");
        let spawn = sh.spawn_shrine(a);
        let built_here = (f64::from(spawn.x) + 0.5 - s[0]).hypot(f64::from(spawn.z) + 0.5 - s[2])
            <= f64::from(sh.reach() + 6);
        let mut world = VoxelWorld::new(generator_for(GENERATOR_TERRAIN, seed), None);
        // The feet stand on the top of a level patch's top cell (row g): no ramp tops it.
        let (x, g, z) = (s[0].floor() as i32, row_of_m(s[1]) - 1, s[2].floor() as i32);
        assert_eq!(s[1], m_of_row(g + 1), "seed {seed}: {s:?}");
        let above = s[1] - SEA_LEVEL_M;
        assert!(
            x.abs() < 20_000
                && z.abs() < 20_000
                && g >= SEA_LEVEL
                && above <= 2.0 * rule.spawn_max_height,
            "seed {seed}: {s:?}"
        );
        let col = TerrainGenerator::new(seed).column_at(x, z);
        assert!(
            !col.wet() && col.water == terrain::Water::None,
            "seed {seed}: dry"
        );
        let map = worldmap::for_seed(seed);
        let near = map.rivers.iter().flat_map(|r| &r.path).any(|v| {
            let (dx, dz) = (f64::from(v.x) - s[0], f64::from(v.z) - s[2]);
            dx.hypot(dz) <= rule.spawn_near_river + 200.0
        });
        by_river += i32::from(near);
        for dz in -4..=4 {
            for dx in -4..=4 {
                assert!(solid(world.get_voxel(x + dx, g, z + dz)), "seed {seed}");
                // Open: air, or a decoration players walk through (tall grass).
                if built_here {
                    continue;
                }
                let at = world.get_voxel(x + dx, g + 1, z + dz);
                assert!(at == M.air || (decoration(at) && !solid(at)), "seed {seed}");
                // Headroom: 2 m clear above the plant's cell.
                for row in g + 2..=g + 1 + rows_for_m(2.0) {
                    let above = world.get_voxel(x + dx, row, z + dz);
                    assert!(above == M.air || !solid(above), "seed {seed}");
                }
            }
        }
        assert_eq!(
            world.shape_at(x, g, z).max_y,
            1.0,
            "seed {seed}: a level patch's top is a full cell"
        );
    }
    assert!(by_river >= 12, "{by_river} of 16 spawn by a river");
    // The flat world's grass top is its top layer's.
    assert_eq!(spawn_point_for(GENERATOR_FLAT, 9)[1], FLAT_TOP_M);
}

#[test]
fn one_island_at_the_origin_with_sea_all_round() {
    for seed in [0u64, 7, 20_260_925] {
        let g = TerrainGenerator::new(seed);
        assert!(g.coast_at(0, 0) > 0.0, "the origin is land");
        // Sea all round at 40 km, land inside 15 km.
        for a in 0..32 {
            let t = a as f64 * std::f64::consts::TAU / 32.0;
            let (c, s) = (t.cos(), t.sin());
            assert!(
                g.coast_at((40_000.0 * c) as i32, (40_000.0 * s) as i32) < 0.0,
                "seed {seed}"
            );
            assert!(
                g.coast_at((12_000.0 * c) as i32, (12_000.0 * s) as i32) > 0.0,
                "seed {seed}"
            );
        }
    }
}

#[test]
fn the_mirror_maps_voxels_and_chunks_and_is_its_own_inverse() {
    // The midplane at y = 0 (ADR 0025 D9): face B's h = −1 − y.
    assert_eq!(MIDPLANE_Y, 0);
    assert_eq!(
        (mirror_y(0), mirror_y(-1), mirror_y(31), mirror_y(-33)),
        (-1, 0, -32, 32)
    );
    assert_eq!((mirror_chunk_y(0), mirror_chunk_y(-1)), (-1, 0));
    for y in [-50_000, -5000, -33, -1, 0, 32, 49_999] {
        assert_eq!(mirror_y(mirror_y(y)), y);
        let cy = floor_div(y, S);
        let local = mirror_y(y);
        assert!(mirror_chunk_y(cy) * S <= local && local < (mirror_chunk_y(cy) + 1) * S);
    }
    assert_eq!((face_of_y(0), face_of_y(-1)), (Face::A, Face::B));
    let (lo, hi) = BUILD_VOLUME.y_range();
    assert_eq!(i64::from(mirror_y(lo as i32)), hi - 1);
    assert_eq!((MIN_CHUNK_Y, MAX_CHUNK_Y), (-1563, 1562));
    assert_eq!(mirror_chunk_y(MIN_CHUNK_Y), MAX_CHUNK_Y);
    assert_eq!(
        face_local_chunk(ChunkCoord::new(3, -70, -4)),
        ChunkCoord::new(3, 69, -4)
    );
    // The build sphere is symmetric under the mirror: a chunk and its face-local chunk agree.
    for c in [
        (1562, -1, 0),
        (0, -1563, 0),
        (1104, -2, 1104),
        (1560, -89, 0),
    ] {
        let c = ChunkCoord::new(c.0, c.1, c.2);
        assert_eq!(
            BUILD_VOLUME.chunk_overlap(c),
            BUILD_VOLUME.chunk_overlap(face_local_chunk(c))
        );
    }
    for m in 0..dwell_blocks::STATES.len() as StateId {
        assert_eq!(mirror(mirror(m)), m);
    }
}

#[test]
fn a_chunk_of_face_b_is_the_flip_of_its_face_local_chunk() {
    for seed in [0u64, 20_260_925] {
        let g = BifacialTerrain::height_field(seed);
        for c in [
            (0, -1, 0),
            (4, -2, -7),
            (-3, -1, 5),
            (0, -2, 0),
            (9, -1, 2),
            (780, -1, 0),
        ] {
            let c = ChunkCoord::new(c.0, c.1, c.2);
            let flipped = gen_world(&g, c);
            let local = gen_chunk(g.local(Face::B), face_local_chunk(c));
            let mut solid_count = 0;
            for z in 0..S {
                for y in 0..S {
                    for x in 0..S {
                        let expect = mirror(local.get(x, S - 1 - y, z));
                        assert_eq!(flipped.get(x, y, z), expect, "{c:?} {x},{y},{z}");
                        solid_count += i32::from(solid(expect));
                    }
                }
            }
            assert!(solid_count > 0, "{c:?}");
        }
    }
}

#[test]
fn face_b_is_its_own_landscape() {
    for seed in [0u64, 5] {
        let g = BifacialTerrain::height_field(seed);
        assert_ne!(
            bifacial::face_seed(seed, Face::A),
            bifacial::face_seed(seed, Face::B)
        );
        let (mut differing, mut columns) = (0, 0);
        for i in -20..=20 {
            for j in -20..=20 {
                let (a, b) = (
                    g.local(Face::A).column_at(i * 1500, j * 1500),
                    g.local(Face::B).column_at(i * 1500, j * 1500),
                );
                let sea = dwell_world::SEA_LEVEL_M as f32;
                if a.outside || b.outside || (a.height < sea && b.height < sea) {
                    continue;
                }
                columns += 1;
                differing += i32::from((a.height - b.height).abs() > 8.0);
            }
        }
        assert!(
            columns > 500 && differing > columns / 2,
            "{columns} {differing}"
        );
    }
}

#[test]
fn the_bedrock_lies_either_side_of_the_midplane_and_no_edit_breaks_it() {
    // both-faces: the chunks checked straddle the midplane, each row on its own face.
    // Owner, 2026-10-21: bedrock back between the faces (midplane.json `bedrock`): its rows on
    // each face are the indestructible bedrock, the core's stone over them.
    let rows = dwell_worldgen::portals::MIDPLANE.bedrock_rows;
    assert!(rows > 0);
    let bedrock = require(dwell_worldgen::portals::MIDPLANE.bedrock);
    assert!(info(bedrock).indestructible && dwell_world::edit::unbreakable(bedrock));
    for seed in [0u64, 3] {
        let g = BifacialTerrain::height_field(seed);
        for c in [(0, 0, 0), (0, -1, 0), (200, 0, -30), (200, -1, -30)] {
            let chunk = gen_world(&g, ChunkCoord::new(c.0, c.1, c.2));
            for z in 0..S {
                for x in 0..S {
                    for ly in 0..S {
                        let y = c.1 * S + ly;
                        // Face-local row from the midplane, on either face.
                        let h = FaceFrame::at_row(y).row(y) - MIDPLANE_Y;
                        let want = if h < rows {
                            bedrock
                        } else if h < CORE_LAYERS {
                            M.stone
                        } else {
                            continue;
                        };
                        assert_eq!(chunk.get(x, ly, z), want, "{c:?} {x} {ly} {z}");
                    }
                }
            }
        }
        for (x, z) in [
            (0, 0),
            (32 * 200 + 5, -30 * 32 + 3),
            (-32 * 12 + 9, 40 * 32 + 1),
        ] {
            assert!(g.solid_at(x, -1, z) && g.solid_at(x, 0, z));
        }
    }
}

#[test]
fn point_queries_by_face_agree_with_the_chunk_path() {
    let g = BifacialTerrain::height_field(11);
    for c in [(0, -2, 0), (5, -1, 5), (0, -3, 0), (0, -4, 0), (780, -1, 0)] {
        let c = ChunkCoord::new(c.0, c.1, c.2);
        let chunk = gen_world(&g, c);
        for z in (0..S).step_by(3) {
            for y in 0..S {
                for x in (0..S).step_by(3) {
                    assert_eq!(
                        g.solid_at(c.x * S + x, c.y * S + y, c.z * S + z),
                        solid(chunk.get(x, y, z)),
                        "{c:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_air_test_knows_face_bs_sky_and_rows_outside_the_world() {
    let seed = 5;
    let air = air_test_for(GENERATOR_TERRAIN, seed);
    let g = BifacialTerrain::new(seed);
    let (mut sky, mut checked) = (0, 0);
    for cx in -3..=3 {
        for cz in -3..=3 {
            for cy in [1, 0, -1, -2, -3, -4, -6, -100, MIN_CHUNK_Y, MIN_CHUNK_Y - 1] {
                let c = ChunkCoord::new(cx * 300, cy, cz * 313);
                let is_air = air(c);
                checked += 1;
                sky += i32::from(is_air);
                assert_eq!(is_air, g.is_air_chunk(c), "{c:?}");
                if is_air {
                    assert!(
                        gen_world(&g, c).voxels().iter().all(|&m| m == M.air),
                        "{c:?}"
                    );
                }
            }
        }
    }
    assert!(sky > 0 && sky < checked);
    // Far below face B's highest ground (its mountains reach ~2.6 km, face-local chunk 164).
    for cy in [-200, -240, MIN_CHUNK_Y] {
        assert!(air(ChunkCoord::new(0, cy, 0)) && air(ChunkCoord::new(300, cy, -300)));
    }
    assert!(
        air(ChunkCoord::new(0, MIN_CHUNK_Y - 1, 0)) && air(ChunkCoord::new(0, MAX_CHUNK_Y + 1, 0))
    );
    let _ = require("dwell:air");
}

#[test]
fn meadows_of_tall_grass_grow_on_grass_by_the_decoration_data() {
    // shared/worldgen/decorations.json: each plant stands in the air cell over a grass block,
    // within the rule's slope and height; a cell's answer is its own (no other chunk is read), so
    // chunk borders agree and chunks generate in any order.
    let g = TerrainGenerator::new(7);
    let rule = &dwell_worldgen::decorations::DECORATIONS[0];
    let tall = require(rule.block);
    let (mut plants, mut grass_tops) = (0, 0);
    for (cx, cz) in [(0, 0), (1, 0), (0, 1), (-3, 5), (12, -7)] {
        let h = g.ground_y(cx * S + 16, cz * S + 16).expect("inside");
        for cy in [floor_div(h, S), floor_div(h, S) + 1] {
            let c = ChunkCoord::new(cx, cy, cz);
            let chunk = gen_chunk(&g, c);
            assert_eq!(chunk.voxels(), gen_chunk(&g, c).voxels());
            for z in 0..S {
                for x in 0..S {
                    let (wx, wz) = (c.x * S + x, c.z * S + z);
                    let top = g.ground_y(wx, wz).expect("inside");
                    if (c.y * S..c.y * S + S).contains(&top)
                        && chunk.get(x, top - c.y * S, z) == M.grass
                    {
                        grass_tops += 1;
                    }
                    for y in 0..S {
                        if chunk.get(x, y, z) != tall {
                            continue;
                        }
                        plants += 1;
                        assert_eq!(c.y * S + y, top + 1, "over the ground");
                        // The rule is in metres, the grid in rows.
                        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            let n = g.ground_y(wx + dx, wz + dz).expect("inside");
                            assert!((n - top).abs() <= rows_for_m(f64::from(rule.max_slope)));
                        }
                        // The rule's heights are metres above sea level.
                        let (lo, hi) = (rule.min_height, rule.max_height);
                        let band = rows_for_m(lo.into())..=rows_for_m(hi.into());
                        assert!(band.contains(&(top - SEA_LEVEL)));
                    }
                }
            }
        }
    }
    // Meadows, not a lawn: some of the grass, not all of it.
    assert!(
        plants > 20 && plants < grass_tops,
        "{plants} of {grass_tops}"
    );
}

both_faces!(
    /// WORK_QUEUE item 21 (owner, 2026-11-11: "Yes make the meadow grass fix"): tall grass grows over
    /// the meadow's ½ m grass ramps too (decorations.json `onRamps`), in the cell over the ramp, at
    /// about the share it grows on flat grass; never over a 1 m ramp. Red before: no ramp had any,
    /// so ~40 % of a meadow's surface showed bare stripes. Read through the world on either face.
    fn tall_grass_grows_over_half_metre_grass_ramps(f: FaceFrame) {
        use dwell_blocks::state_property;
        let seed = 7;
        let terrain = bifacial::BifacialTerrain::for_generator(GENERATOR_TERRAIN, seed).unwrap();
        let g = terrain.local(f.face);
        let mut world = VoxelWorld::new(generator_for(GENERATOR_TERRAIN, seed), None);
        let tall = require("dwell:tall_grass");
        let grass_ramp = dwell_blocks::find_block("dwell:grass_ramp").expect("grass ramps");
        let (mut flat, mut flat_tufts, mut ramps, mut ramp_tufts, mut steep_tufts) =
            (0, 0, 0, 0, 0);
        for (cx, cz) in [(0, 0), (1, 0), (0, 1), (-3, 5), (12, -7), (5, 5), (-6, -2)] {
            for z in cz * S..cz * S + S {
                for x in cx * S..cx * S + S {
                    let top = g.ground_y(x, z).expect("inside");
                    let mut at = |y: i32| {
                        let [wx, wy, wz] = f.cell([x, y, z]);
                        f.state(world.get_voxel(wx, wy, wz))
                    };
                    let (m, over) = (at(top), at(top + 1));
                    let tuft = over == tall;
                    if m == M.grass {
                        flat += 1;
                        flat_tufts += i32::from(tuft);
                    } else if dwell_blocks::block_of(m).name == grass_ramp.name {
                        match state_property(m, "shape") {
                            Some("ramp") => {
                                ramps += 1;
                                ramp_tufts += i32::from(tuft);
                            }
                            _ => steep_tufts += i32::from(tuft),
                        }
                    }
                }
            }
        }
        assert!(
            flat > 500 && ramps > 200,
            "{flat} flat, {ramps} ramp grass tops"
        );
        let (on_flat, on_ramps) = (
            f64::from(flat_tufts) / f64::from(flat),
            f64::from(ramp_tufts) / f64::from(ramps),
        );
        assert!(
            ramp_tufts > 20 && on_ramps > 0.5 * on_flat,
            "tufts on {ramp_tufts} of {ramps} ramps ({on_ramps:.3}) against {on_flat:.3} on flat"
        );
        assert_eq!(steep_tufts, 0, "none over a 1 m ramp");
    }
);

#[test]
fn generated_ramps_follow_the_rule_across_chunk_borders_and_hold_the_sea_at_the_shore() {
    // HALF_HEIGHT_GRID.md §4: each natural top is the rule's answer over its 9 columns' heights,
    // whichever chunk asks (the strip crosses chunk borders every 32 m), and a ramp whose cell is
    // below sea level is flooded (WATER_RENDERING.md §9: regression, owner 2026-10-20 — a ramp in
    // the sea's top row was dry, with the water piled beside it). A world generates the chunks;
    // the heights come from the point query.
    use dwell_blocks::state_property;
    use dwell_worldgen::ramps::{Around, Top, top_of};
    let seed = 0;
    let g = TerrainGenerator::new(seed)
        .with_volume(dwell_worldgen::volume::terrain_volume().expect("the terrain's volume"));
    let mut world = VoxelWorld::new(generator_for(GENERATOR_TERRAIN, seed), None);
    let (cx, cz) = coast_on_axis(&g);
    let (mut gentle, mut steep, mut flooded, mut on_borders) = (0, 0, 0, 0);
    // From 3 km inland out past the coast, across the chunk border at z = 0; and a strip of
    // 600 m across the steepest mountainside near the centre (the world map's ranges).
    let (sx, sz) = steepest_near_centre(&g);
    let strips = [(cx - 3000, cx + 40, cz), (sx - 300, sx + 300, sz)];
    for (x0, x1, zc) in strips {
        // A tree's trunk stands on a flat pad, no ramp (WORK_QUEUE item 44): its columns are not
        // the rule's.
        let pads: std::collections::HashSet<(i32, i32)> = g
            .trees_in((x0, zc - 8), (x1 - 1, zc + 7))
            .iter()
            .flat_map(|t| g.planters()[t.planter as usize].pad(t).0)
            .collect();
        for z in zc - 8..zc + 8 {
            for x in x0..x1 {
                if pads.contains(&(x, z)) {
                    continue;
                }
                let top = g.ground_y(x, z).expect("inside");
                let around: Around = std::array::from_fn(|r| {
                    std::array::from_fn(|c| {
                        g.ground_y(x + c as i32 - 1, z + r as i32 - 1)
                            .expect("inside")
                            + 1
                    })
                });
                let m = world.get_voxel(x, top, z);
                let shape = state_property(m, "shape");
                let facing = state_property(m, "facing");
                match top_of(&around, rows_for_m(1.0)) {
                    Top::Flat => assert_eq!(shape, None, "({x}, {z})"),
                    Top::Gentle(f) => {
                        assert_eq!(
                            (shape, facing),
                            (Some("ramp"), Some(f.name())),
                            "({x}, {z})"
                        );
                        gentle += 1;
                    }
                    Top::Steep(f) => {
                        let below = world.get_voxel(x, top - 1, z);
                        assert_eq!((shape, facing), (Some("steep_upper"), Some(f.name())));
                        assert_eq!(state_property(below, "shape"), Some("steep_lower"));
                        steep += 1;
                    }
                }
                if shape.is_some() {
                    let wet = top < g.column_at(x, z).flood_row();
                    assert_eq!(
                        state_property(m, "flooded"),
                        Some(if wet { "true" } else { "false" })
                    );
                    flooded += i32::from(wet);
                    on_borders += i32::from(x.rem_euclid(S) == 0 || x.rem_euclid(S) == S - 1);
                }
            }
        }
    }
    // The steep hills (a column 1 m above its downhill neighbour) make 1 m ramps too.
    assert!(
        gentle > 100 && steep > 100 && flooded > 10 && on_borders > 10,
        "{gentle} {steep} {flooded} {on_borders}"
    );
}

#[test]
fn a_decorations_height_band_is_metres_above_sea_level() {
    // decorations.json gives `height` in metres above sea level, but the generator compared it
    // with the face-local top (sea level 32 since Phase 16), so meadow grass grew from 29 m below
    // its band's foot and stopped 32 m short of its top. Here: the grass at the shore's top edge
    // (2 m above sea level, below the band's 3 m) along the coast of three seeds gets none.
    let rule = &dwell_worldgen::decorations::DECORATIONS[0];
    let tall = require(rule.block);
    let (mut low, mut planted) = (0, 0);
    for seed in [1u64, 7, 42] {
        let g = TerrainGenerator::new(seed);
        for ray in 0..12 {
            let a = f64::from(ray * 30).to_radians();
            // The first sea column out from 15 km, in 16 m steps.
            let mut r = 15_000.0;
            let at = |r: f64| ((r * a.cos()) as i32, (r * a.sin()) as i32);
            while f64::from(g.column_at(at(r).0, at(r).1).height) >= SEA_LEVEL_M && r < 40_000.0 {
                r += 16.0;
            }
            let (x, z) = at(r);
            for dz in -2..=2 {
                for dx in -2..=2 {
                    let (cx, cz) = (floor_div(x, S) + dx, floor_div(z, S) + dz);
                    // The chunks the low ground's tops stand in (the sea level need not sit low in
                    // one: 0.76's lies 4 rows under a chunk's top).
                    let cy0 = floor_div(SEA_LEVEL, S);
                    let cy1 = floor_div(SEA_LEVEL + rows_for_m(rule.min_height.into()), S);
                    let chunks: Vec<_> = (cy0..=cy1)
                        .map(|cy| gen_chunk(&g, ChunkCoord::new(cx, cy, cz)))
                        .collect();
                    for lz in 0..S {
                        for lx in 0..S {
                            let top = g.ground_y(cx * S + lx, cz * S + lz).expect("inside");
                            let cy = floor_div(top + 1, S);
                            if top - SEA_LEVEL >= rows_for_m(rule.min_height.into())
                                || g.state_at(cx * S + lx, top, cz * S + lz) != M.grass
                                || !(cy0..=cy1).contains(&cy)
                            {
                                continue;
                            }
                            let chunk = &chunks[(cy - cy0) as usize];
                            low += 1;
                            planted += usize::from(chunk.get(lx, top + 1 - cy * S, lz) == tall);
                        }
                    }
                }
            }
        }
    }
    assert!(low > 200, "{low} low grass cells checked");
    assert_eq!(
        planted, 0,
        "{planted} of {low} grass cells below the band have a plant"
    );
}

#[test]
fn the_island_keeps_its_phase_15_size_in_the_50_km_world() {
    // Owner, 2026-10-15: shrinking the world to 50 km must not shrink the island. Its mean coast
    // lay 24.8–25.7 km out over seeds before the resize (`--example island`): within ±10% of that,
    // and well clear of the rim.
    for seed in [1u64, 42, 12345] {
        let g = TerrainGenerator::new(seed);
        let mut sum = 0.0;
        for ray in 0..72 {
            let a = f64::from(ray * 5).to_radians();
            let mut last_land = 0.0;
            let mut r = 0.0;
            while r < 45_000.0 {
                if g.coast_at((r * a.cos()) as i32, (r * a.sin()) as i32) > 0.0 {
                    last_land = r;
                }
                r += 200.0;
            }
            assert!(last_land < f64::from(WORLD_RADIUS) - 8_000.0, "seed {seed}");
            sum += last_land;
        }
        let mean = sum / 72.0;
        assert!((mean - 25_000.0).abs() < 2_500.0, "seed {seed}: {mean}");
    }
}

#[test]
fn the_mountains_reach_about_2400_m_and_some_ground_is_steep_enough_to_slide() {
    // both-faces: measures each face's terrain in turn, with a band per face.
    // Owner, 2026-10-19: "I want terrain steep enough to slide on" — about 15 % of the land's
    // surface steeper than the slide's 44° (on the half-height branch, the land columns topped by
    // a 45° ramp, HALF_HEIGHT_GRID.md §4), everywhere, and peaks up to about 500 m above sea level
    // (generator version 16, `shared/worldgen/terrain.json`). Land columns on a 499 m grid over
    // three seeds, both faces; each column's shaped top block sampled at four points, as
    // `--example relief` does. Version 15 measured ~0.01 % sliding, a highest column ~190 m and a
    // mean slope of ~5.9°; version 16 ~15 %, ~500 m and ~22°, with the island under water
    // (hollows below sea level) still under 1.5 %. Half-height generator 1019 (option A: no 1 m
    // step snap, the Sobel facing) slides on ~10.6 % (A) where 1018's steps slid on ~12.9 %: the
    // band's floor is 9 % on this branch. Generator 1020 (V2, the owner's choice: the old ramp rule, no 1 m snap) slides on ~3.2 % (A),
    // ~3.0 % (B): the old rule makes few 45° ramps, so the band is 2–5 % on this branch.
    // Generator 21 (ADR 0049, the world map: eroded mountain ranges, broad valleys and coastal
    // plains, ranges retuned to ~2,400 m, owner 2026-10-21: "up to 8000ft") measured ~5.3 %
    // sliding, highest ~2,470 m, mean slope ~24°, ~1.4 % of the base field's island under the sea
    // or lakes (B: ~6.0 %, ~2,450 m, ~25°, ~1.3 %); the band is 3.5–8 %, 2,200–2,800 m, 18–30°.
    use dwell_worldgen::ramps::{Around, Top, top_of};
    for face in [Face::A, Face::B] {
        let (mut highest, mut slope, mut land) = (0.0f64, 0.0f64, 0usize);
        let (mut samples, mut slides, mut island, mut flooded) = (0usize, 0usize, 0usize, 0usize);
        for seed in [1u64, 42, 12345] {
            let terrain = BifacialTerrain::height_field(seed);
            let g = terrain.local(face);
            for z in (-30_000..=30_000).step_by(499) {
                for x in (-30_000..=30_000).step_by(499) {
                    let col = g.column_at(x, z);
                    let h = f64::from(col.height) - SEA_LEVEL_M;
                    if g.coast_at(x, z) > 0.0 {
                        island += 1;
                        flooded += usize::from(h <= 0.0);
                    }
                    if col.outside || h <= 0.0 {
                        continue;
                    }
                    land += 1;
                    highest = highest.max(h);
                    let dx = g.column_at(x + 1, z).height - g.column_at(x - 1, z).height;
                    let dz = g.column_at(x, z + 1).height - g.column_at(x, z - 1).height;
                    slope += f64::from((dx * 0.5).hypot(dz * 0.5)).atan().to_degrees();
                    // The top's stored piece, by the generation rule over its 3 × 3 columns
                    // (HALF_HEIGHT_GRID.md §4): only the 45° pieces slide.
                    let around: Around = std::array::from_fn(|j| {
                        std::array::from_fn(|i| {
                            g.ground_y(x + i as i32 - 1, z + j as i32 - 1)
                                .expect("inside")
                                + 1
                        })
                    });
                    samples += 1;
                    slides +=
                        usize::from(matches!(top_of(&around, rows_for_m(1.0)), Top::Steep(_)));
                }
            }
        }
        let sliding = slides as f64 / samples as f64;
        let slope = slope / land as f64;
        let wet = flooded as f64 / island as f64;
        let at = format!(
            "{face:?}: sliding {:.2} %, highest {highest:.1} m, slope {slope:.2}°, wet {:.2} %",
            100.0 * sliding,
            100.0 * wet
        );
        println!("{at}");
        assert!((0.035..0.08).contains(&sliding), "{at}");
        assert!((2200.0..2800.0).contains(&highest), "{at}");
        assert!((18.0..30.0).contains(&slope), "{at}");
        assert!(wet < 0.025, "{at}");
    }
}

/// The generated world (face A) and where the island's coast crosses the four axes.
fn shore_world(seed: u64) -> (VoxelWorld, Vec<(i32, i32)>) {
    let g = TerrainGenerator::new(seed);
    let mut coasts = Vec::new();
    for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
        let mut d = 0;
        while g
            .ground_y(d * dx, d * dz)
            .is_some_and(|t| t >= SEA_LEVEL - 2)
        {
            d += 8;
        }
        coasts.push((d * dx, d * dz));
    }
    let world = VoxelWorld::new(
        generator_for(GENERATOR_TERRAIN, seed),
        Some(air_test_for(GENERATOR_TERRAIN, seed)),
    );
    (world, coasts)
}

/// The water's drawn top in the sea's top row (cells): sea level less the surface drop.
fn drawn_sea_top() -> f64 {
    let drop = dwell_blocks::require_fluid("dwell:water").surface_drop;
    f64::from(SEA_LEVEL) - drop
}

/// A solid cell's shape that leaves part of the cell open: a slope, a ramp or a slab — derived
/// (main's adaptive tops) or stored (the half-height grid's ramps).
fn open_shape(s: &dwell_blocks::ShapeInfo) -> bool {
    s.face_count > 0 && (s.fan || s.corners != [2; 4])
}

#[test]
fn the_sea_floods_the_open_part_of_every_shaped_cell_below_sea_level() {
    //! Regression (owner, 2026-10-20: water piled up against the beach): the generator filled
    //! only empty cells below sea level, so a shaped top in the sea's top row (a ramp, a slope)
    //! was dry, its open part air under the water line, with the water beside it standing above
    //! it. Every solid cell below sea level whose shape leaves part of it open holds the sea there
    //! now (WATER_RENDERING.md §9).
    for seed in [0, 7] {
        let (mut w, coasts) = shore_world(seed);
        let (mut checked, mut dry) = (0, Vec::new());
        for &(cx, cz) in &coasts {
            for z in cz - 24..cz + 24 {
                for x in cx - 24..cx + 24 {
                    for y in SEA_LEVEL - 4..SEA_LEVEL {
                        let m = w.get_voxel(x, y, z);
                        if !info(m).solid || !open_shape(w.shape_at(x, y, z)) {
                            continue;
                        }
                        checked += 1;
                        if !w.flooded_at(x, y, z) {
                            dry.push((x, y, z));
                        }
                    }
                }
            }
        }
        assert!(checked > 200, "seed {seed}: {checked}");
        assert!(
            dry.is_empty(),
            "seed {seed}: {} of {checked} shaped cells below sea level are dry, e.g. {:?}",
            dry.len(),
            &dry[..dry.len().min(5)]
        );
    }
}

#[test]
fn no_shore_column_has_drawn_water_higher_than_the_dry_land_beside_it() {
    //! The rule of WATER_RENDERING.md §9: wherever drawn water (a water cell's or a flooded
    //! cell's, in the sea's top row) is beside a dry column, that column's surface on the side
    //! they share is at or above the water's.
    let top = drawn_sea_top();
    for seed in [0, 7] {
        let (mut w, coasts) = shore_world(seed);
        let water = require("dwell:water");
        let (mut pairs, mut piled) = (0, Vec::new());
        for &(cx, cz) in &coasts {
            // ±48 m: the steeper sea of 0.76 leaves less shore in a patch (seed 7: 6 pairs at ±24).
            for z in cz - 48..cz + 48 {
                for x in cx - 48..cx + 48 {
                    let y = SEA_LEVEL - 1;
                    let m = w.get_voxel(x, y, z);
                    let wet = m == water || (m != 0 && w.flooded_at(x, y, z));
                    if !wet {
                        continue;
                    }
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (nx, nz) = (x + dx, z + dz);
                        // The neighbour column's top cell, in this row or above.
                        let mut ny = y;
                        while info(w.get_voxel(nx, ny + 1, nz)).solid {
                            ny += 1;
                        }
                        let n = w.get_voxel(nx, ny, nz);
                        if !info(n).solid || w.flooded_at(nx, ny, nz) {
                            continue;
                        }
                        pairs += 1;
                        let shape = w.shape_at(nx, ny, nz);
                        // Its side toward the water (profiles +X −X +Z −Z, in quarters).
                        let side = match (dx, dz) {
                            (1, 0) => 1,
                            (-1, 0) => 0,
                            (0, 1) => 3,
                            _ => 2,
                        };
                        let low = shape.sides[side].iter().copied().min().unwrap_or(0);
                        let land = f64::from(ny) + f64::from(low) / 4.0;
                        if land < top - 1e-6 {
                            piled.push(((x, z), (nx, ny, nz), land));
                        }
                    }
                }
            }
        }
        // Generator 21 measured 116 (seed 0) and 41 (seed 7): fewer flat shores under the ranges.
        assert!(pairs > 30, "seed {seed}: {pairs}");
        assert!(
            piled.is_empty(),
            "seed {seed}: {} of {pairs} shore pairs have the water at {top} above the land, e.g. {:?}",
            piled.len(),
            &piled[..piled.len().min(5)]
        );
    }
}

dwell_world::both_faces!(
    /// The owner (2026-10-26): no random splotches of stone. Where a grass or snow column of the
    /// distant terrain (LOD cells of 2–16 m) stands higher than a neighbour, the cells its step
    /// shows are soil, never stone: stone shows on its own only where the rock band is. (The LOD's
    /// cells reach deeper than `underDepth` under a column's top, and its risers took the stone.)
    fn lod_risers_show_soil_not_stone(f: FaceFrame) {
        use dwell_world::lod::{self, LodCells, LodCoord};
        let t = BifacialTerrain::height_field(7);
        let g = t.local(f.face);
        let stone = require("dwell:stone");
        let (mut risers, mut bad) = (0, 0);
        for level in 1..=4 {
            let s = lod::section_size(level);
            let cell = lod::cell_size(level);
            for (x, z) in [(23_700i64, 2_300i64), (21_300, 2_700), (6_400, 21_100)] {
                let h = i64::from(g.ground_y(x as i32, z as i32).unwrap_or(0));
                let at = |v: i64, o: i64| (v - o).div_euclid(s) as i32;
                let c = LodCoord::new(
                    level,
                    at(x, lod::ORIGIN_X),
                    at(h, lod::ORIGIN_Y),
                    at(z, lod::ORIGIN_Z),
                );
                let mut cells = LodCells::new();
                g.generate_lod(c, &mut cells, None);
                if cells.len() != lod::VOLUME {
                    continue;
                }
                let n = lod::SECTION_CELLS;
                let top = |x: i32, z: i32| {
                    (-1..=n).rev().find(|&y| {
                        cells[lod::cell_index(x, y, z)] != M.air
                            && cells[lod::cell_index(x, y, z)] != M.water
                    })
                };
                for zi in 0..n {
                    for xi in 0..n {
                        let Some(ty) = top(xi, zi) else { continue };
                        let m = cells[lod::cell_index(xi, ty, zi)];
                        if m == stone || ty >= n {
                            continue; // a rock column, or its top past the section
                        }
                        let lowest = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .iter()
                            .filter_map(|(dx, dz)| top(xi + dx, zi + dz))
                            .min()
                            .unwrap_or(ty);
                        for y in (lowest + 1).max(-1)..ty {
                            risers += 1;
                            if cells[lod::cell_index(xi, y, zi)] == stone {
                                bad += 1;
                            }
                        }
                    }
                }
                let _ = cell;
            }
        }
        assert!(risers > 50, "risers checked: {risers}");
        assert_eq!(
            bad, 0,
            "{bad} of {risers} LOD riser cells under a soil top are stone"
        );
    }
);

dwell_world::both_faces!(
    /// The owner (2026-10-26): rock in whole faces, not random splotches. Bare rock is where the
    /// landform is steep (its slope over a hillside's window, the soil thinner higher up), so it
    /// comes in large connected areas: patches under 50 × 50 m hold under 1 % of it, over seed 7's
    /// mountains (8 × 4 km, every 8 m).
    fn rock_comes_in_whole_faces_not_splotches(f: FaceFrame) {
        use dwell_worldgen::terrain::Band;
        let g = BifacialTerrain::height_field(7);
        let g = g.local(f.face);
        // A mountainous square of this face: the first point of a 1 km grid with rock round it.
        let (cx, cz) = (-20..=20)
            .flat_map(|j| (-20..=20).map(move |i| (i * 1000, j * 1000)))
            .find(|&(x, z)| {
                (0..16)
                    .filter(|k| {
                        g.column_at(x + (k % 4) * 500, z + (k / 4) * 250).band == Band::Rock
                    })
                    .count()
                    >= 6
            })
            .expect("mountains on this face");
        let (x0, z0, step, w, l) = (cx - 2000, cz - 1000, 8, 1000, 500);
        let grid: Vec<bool> = (0..l)
            .flat_map(|j| (0..w).map(move |i| (i, j)))
            .map(|(i, j)| g.column_at(x0 + i * step, z0 + j * step).band == Band::Rock)
            .collect();
        let mut seen = vec![false; grid.len()];
        let (mut total, mut small) = (0usize, 0usize);
        for s in 0..grid.len() {
            if !grid[s] || seen[s] {
                continue;
            }
            let (mut stack, mut n) = (vec![s], 0usize);
            seen[s] = true;
            while let Some(c) = stack.pop() {
                n += 1;
                let (i, j) = ((c as i32) % w, (c as i32) / w);
                for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (a, b) = (i + di, j + dj);
                    if a >= 0 && b >= 0 && a < w && b < l {
                        let k = (b * w + a) as usize;
                        if grid[k] && !seen[k] {
                            seen[k] = true;
                            stack.push(k);
                        }
                    }
                }
            }
            total += n;
            if (n as i32) * step * step < 50 * 50 {
                small += n;
            }
        }
        assert!(total > 1000, "the mountains have rock: {total}");
        assert!(
            (small as f64) < 0.01 * total as f64,
            "{small} of {total} rock samples in patches under 50 × 50 m"
        );
    }
);

/// The ends of the rivers of `g`'s map that join another river (on its course), with the joined
/// course's width there: (x, z, width).
fn confluences(g: &TerrainGenerator) -> Vec<(i32, i32, f64)> {
    let ch = &g.map().channels;
    let mut out = Vec::new();
    for (k, c) in ch.courses.iter().enumerate() {
        let Some(last) = c.last() else { continue };
        let main = ch.courses.iter().enumerate().find_map(|(j, o)| {
            (j != k)
                .then(|| {
                    o.iter()
                        .find(|p| (p.x - last.x).abs() < 20.0 && (p.z - last.z).abs() < 20.0)
                })
                .flatten()
        });
        if let Some(m) = main
            && last.s > 1.0
        {
            out.push((last.x as i32, last.z as i32, m.w));
        }
    }
    out
}

dwell_world::both_faces!(
    /// The owner (2026-10-27): "weird tall edges … where rivers meet". Where a river joins another,
    /// the water meets at one level: inside the joined river's channel no column's water stands
    /// more than one cell above a neighbouring column's water. (The joining river's level fell to
    /// the other's only at the other's centreline, so across the other's channel it stood metres
    /// above the water beside it: a wall of water.)
    #[ignore = "rivers and lakes are not carved since 0.79 (terrain.json rivers.carve and lakes.carve 0, docs/proposals/SPRING_RIVERS.md)"]
    fn rivers_meet_at_one_level(f: FaceFrame) {
        let t = BifacialTerrain::height_field(7);
        let g = t.local(f.face);
        let joins = confluences(g);
        assert!(
            joins.len() >= 3,
            "seed 7 has rivers that meet: {}",
            joins.len()
        );
        let mut walls = Vec::new();
        for &(x0, z0, w) in &joins {
            let r = (w * 0.5) as i32 + 4;
            for z in z0 - r..=z0 + r {
                for x in x0 - r..=x0 + r {
                    let c = g.column_at(x, z);
                    if c.water == terrain::Water::None {
                        continue;
                    }
                    for (dx, dz) in [(1, 0), (0, 1)] {
                        let n = g.column_at(x + dx, z + dz);
                        if n.water != terrain::Water::None
                            && (c.water_row() - n.water_row()).abs() > 1
                        {
                            walls.push((x, z, c.water_row() - n.water_row()));
                        }
                    }
                }
            }
        }
        assert!(
            walls.is_empty(),
            "{} water walls round {} confluences, e.g. {:?}",
            walls.len(),
            joins.len(),
            &walls[..walls.len().min(5)]
        );
    }
);

dwell_world::both_faces!(
    /// The owner (2026-10-27): rivers "have a 1-2 block high, 1-2 block wide edge along the whole
    /// thing and block off access to the ocean". A river's banks are never a ridge: no dry column
    /// beside a river's water stands a cell above that water with dry ground lower than the
    /// water, or the sea, on its other side. (Banks were raised ½ m over the water wherever the
    /// land was lower, out into the sea at the mouths.)
    #[ignore = "rivers and lakes are not carved since 0.79 (terrain.json rivers.carve and lakes.carve 0, docs/proposals/SPRING_RIVERS.md)"]
    fn river_banks_are_not_ridges(f: FaceFrame) {
        use terrain::Water;
        let t = BifacialTerrain::height_field(7);
        let g = t.local(f.face);
        let ch = &g.map().channels;
        let (mut seen, mut ridges) = (0usize, Vec::new());
        for c in ch.courses.iter().take(60) {
            for p in c.iter().step_by(6) {
                let (x0, z0) = (p.x as i32, p.z as i32);
                let r = (p.w * 0.5) as i32 + 4;
                for z in z0 - r..=z0 + r {
                    for x in x0 - r..=x0 + r {
                        let col = g.column_at(x, z);
                        if col.outside || col.water != Water::None {
                            continue;
                        }
                        let top = g.ground_y(x, z).expect("inside the disc");
                        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            let wet = g.column_at(x + dx, z + dz);
                            if wet.water != Water::River {
                                continue;
                            }
                            seen += 1;
                            let surface = wet.water_row();
                            let back = g.column_at(x - dx, z - dz);
                            // Behind the bank: the sea, or dry ground lower than the water.
                            let lower = back.water == Water::Sea
                                || (back.water == Water::None
                                    && g.ground_y(x - dx, z - dz).is_some_and(|b| b < surface - 1));
                            // Not where that lower ground is the bank of the river's own water
                            // further down: a reach falling a row a cell (no dry chutes since
                            // BUGS.md #62) is banked by a stair down beside it, not a ridge.
                            let down_bank = || {
                                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                                    .into_iter()
                                    .any(|(ex, ez)| {
                                        let n = g.column_at(x - dx + ex, z - dz + ez);
                                        n.water == Water::River && n.water_row() < surface
                                    })
                            };
                            if top >= surface && lower && (back.water == Water::Sea || !down_bank())
                            {
                                ridges.push((x, z));
                            }
                        }
                    }
                }
            }
        }
        assert!(seen > 1000, "banks checked: {seen}");
        // A natural beach cell (land under ½ m over the sea) between a river at sea level and the
        // sea stays: at most 1 in 10,000 banks (the rule's levees were 1.6 %).
        assert!(
            ridges.len() * 10_000 <= seen,
            "{} of {seen} banks are ridges, e.g. {:?}",
            ridges.len(),
            &ridges[..ridges.len().min(5)]
        );
    }
);

/// Steps in the dry ground within `r` m of (x0, z0): columns where the height changes by more than
/// `limit` m against the slope on either side of it (a seam, not a steep hillside), away from any
/// water (whose banks are steps by design).
fn ground_steps(
    g: &TerrainGenerator,
    (x0, z0): (i32, i32),
    r: i32,
    limit: f32,
) -> Vec<(i32, i32, f32)> {
    use terrain::Water;
    let dry = |x: i32, z: i32| {
        (-3..=3).all(|dz| (-3..=3).all(|dx| g.column_at(x + dx, z + dz).water == Water::None))
            && !g.column_at(x, z).outside
    };
    let h = |x: i32, z: i32| g.column_at(x, z).height;
    let mut out = Vec::new();
    for z in z0 - r..=z0 + r {
        for x in x0 - r..=x0 + r {
            for (dx, dz) in [(1, 0), (0, 1)] {
                let step = h(x + dx, z + dz) - h(x, z);
                let before = h(x, z) - h(x - dx, z - dz);
                let after = h(x + 2 * dx, z + 2 * dz) - h(x + dx, z + dz);
                let jump = (step - 0.5 * (before + after)).abs();
                if jump > limit && dry(x, z) && dry(x + dx, z + dz) {
                    out.push((x, z, jump));
                }
            }
        }
    }
    out
}

dwell_world::both_faces!(
    /// The owner (2026-10-27, 0.31.4, a phone): where two rivers' valleys meet, "it's pushing up a
    /// steep edge at the join point of the terrain, though not by the water, but up the hills
    /// adjacent". Each column carved its valley toward the nearest channel alone, so where the
    /// nearest switched from one river to the other the ground jumped by the difference in their
    /// levels, up the hillsides out to the valleys' reach. Round every confluence of seed 7, no
    /// dry column steps from its neighbour against the slope either side of it.
    #[ignore = "rivers and lakes are not carved since 0.79 (terrain.json rivers.carve and lakes.carve 0, docs/proposals/SPRING_RIVERS.md)"]
    fn no_seam_where_river_valleys_meet(f: FaceFrame) {
        let t = BifacialTerrain::height_field(7);
        let g = t.local(f.face);
        let joins = confluences(g);
        assert!(
            joins.len() >= 3,
            "seed 7 has rivers that meet: {}",
            joins.len()
        );
        let steps: Vec<_> = joins
            .iter()
            .flat_map(|&(x, z, w)| ground_steps(g, (x, z), 30 + (2.0 * w) as i32, 1.0))
            .collect();
        assert!(
            steps.is_empty(),
            "{} steps round {} confluences, e.g. {:?}",
            steps.len(),
            joins.len(),
            &steps[..steps.len().min(5)]
        );
    }
);

#[test]
fn no_seam_at_the_reported_meeting_of_valleys() {
    // face-a-only: the owner's report is a spot on face A of seed 1397629041 (feet at
    // (-7464, 106, 8376), a block dump from 0.31.4); the edge they looked at stands ~100 m north,
    // a 12 m step at (-7527, 8451).
    let t = BifacialTerrain::height_field(1_397_629_041);
    let g = t.local(FaceFrame::A.face);
    let steps = ground_steps(g, (-7467, 8374), 120, 1.0);
    assert!(
        steps.is_empty(),
        "{} steps, e.g. {:?}",
        steps.len(),
        &steps[..steps.len().min(5)]
    );
}

dwell_world::both_faces!(
    /// Biomes (ADR 0074, B1): a fixture biome made by data alone (the default's fields with
    /// another ground block) changes the generated columns' tops where the default puts its
    /// ground, and nothing else; the default biome is the generator's own.
    fn a_fixture_biome_changes_the_generated_columns(f: FaceFrame) {
        use dwell_worldgen::terrain::{BIOMES, Biome, ElevationBand, SURFACE, find_biome};
        let default = find_biome("dwell:default").expect("the default biome");
        assert_eq!(BIOMES[0], *default, "the default biome is first");
        assert_eq!(default.surface, SURFACE, "SURFACE is the default biome's");
        let bands: Vec<ElevationBand> = default
            .bands
            .iter()
            .map(|b| ElevationBand {
                ground: if b.name == "meadow" {
                    "dwell:sand"
                } else {
                    b.ground
                },
                ..*b
            })
            .collect();
        let fixture = Biome {
            name: "dwell:fixture",
            bands: Box::leak(bands.into_boxed_slice()),
            ..*default
        };
        let t = BifacialTerrain::height_field(7);
        let g = t.local(f.face).clone();
        let same = g.clone().with_biome(default);
        let other = g.clone().with_biome(&fixture);
        let (grass, sand) = (require("dwell:grass"), require("dwell:sand"));
        let mut changed = 0;
        for i in 0..400 {
            let (x, z) = (21_000 + (i % 20) * 37, 2_000 + (i / 20) * 41);
            let Some(y) = g.ground_y(x, z) else { continue };
            for dy in [-1, 0] {
                let base = g.state_at(x, y + dy, z);
                assert_eq!(
                    same.state_at(x, y + dy, z),
                    base,
                    "the default biome is the generator's"
                );
                let got = other.state_at(x, y + dy, z);
                if base == grass {
                    assert_eq!(got, sand, "the fixture's ground at ({x}, {}, {z})", y + dy);
                    changed += 1;
                } else {
                    assert_eq!(
                        got,
                        base,
                        "only the ground block changes at ({x}, {}, {z})",
                        y + dy
                    );
                }
            }
        }
        assert!(changed > 20, "grass tops found to change: {changed}");
    }
);

dwell_world::both_faces!(
    /// The biome map (ADR 0074 B2): with the desert fixture (`biomes/fixtures/desert.json`, added
    /// by data alone) beside the default, both appear on one world, placed by geography; every
    /// column's weights sum to 1; a transect from one to the other changes the weights gradually
    /// (no single-column flip); the desert's highest band is tundra, its lowest dunes; the world
    /// height field is the same under either (biomes add only their bounded fine relief).
    fn a_second_biome_blends_in_by_geography(f: FaceFrame) {
        use dwell_worldgen::terrain::{BIOMES, FIXTURE_BIOMES};
        let desert = *FIXTURE_BIOMES
            .iter()
            .find(|b| b.name == "test:desert")
            .expect("the desert fixture");
        let t = BifacialTerrain::height_field(7);
        let g = t.local(f.face).clone().with_biomes(&[BIOMES[0], desert]);
        let r = i64::from(WORLD_RADIUS) * 9 / 10;
        let step = 512;
        let mut samples = Vec::new();
        for x in (-r..=r).step_by(step) {
            for z in (-r..=r).step_by(step) {
                if x * x + z * z > r * r {
                    continue;
                }
                let m = g.biome_mix(x, z);
                let sum: f64 = m.iter().map(|(_, w)| w).sum();
                assert!(
                    (sum - 1.0).abs() < 1e-5,
                    "weights sum to 1 at ({x}, {z}): {sum}"
                );
                samples.push((x, z, m.weight(1)));
            }
        }
        let deserts = samples.iter().filter(|s| s.2 > 0.95).count();
        let defaults = samples.iter().filter(|s| s.2 < 0.05).count();
        assert!(
            deserts > 20 && defaults > 20,
            "both biomes appear: {deserts} desert, {defaults} default of {}",
            samples.len()
        );
        // A transect from a default column to its nearest desert one, metre by metre.
        let (ax, az, _) = *samples
            .iter()
            .find(|s| {
                s.2 < 0.05
                    && samples.iter().any(|d| {
                        d.2 > 0.95 && (d.0 - s.0).abs() + (d.1 - s.1).abs() <= 2 * step as i64
                    })
            })
            .expect("a border");
        let &(bx, bz, _) = samples
            .iter()
            .filter(|d| d.2 > 0.95)
            .min_by_key(|d| (d.0 - ax).abs() + (d.1 - az).abs())
            .expect("a desert column");
        let n = (bx - ax).abs().max((bz - az).abs());
        let (mut last, mut biggest, mut between) = (g.biome_mix(ax, az).weight(1), 0.0f64, 0);
        for k in 1..=n {
            let (x, z) = (ax + (bx - ax) * k / n, az + (bz - az) * k / n);
            let w = g.biome_mix(x, z).weight(1);
            biggest = biggest.max((w - last).abs());
            between += i32::from(w > 0.1 && w < 0.9);
            last = w;
        }
        assert!(
            biggest < 0.05,
            "a gradual transition: the biggest step was {biggest}"
        );
        assert!(between > 30, "a wide transition: {between} columns between");
        // The desert's bands by its columns' tops: dunes low, tundra high.
        let (sand, tundra) = (require("dwell:sand"), require("dwell:snowy_grass"));
        let first = BIOMES[0].bands.len() as u16;
        let (mut dunes, mut cold) = (0, 0);
        for &(x, z, w) in samples.iter().filter(|s| s.2 > 0.95) {
            let _ = w;
            let col = g.column_at(x as i32, z as i32);
            if col.band != dwell_worldgen::terrain::Band::Ground
                || col.water_row() > g.ground_y(x as i32, z as i32).unwrap_or(0) + 1
            {
                continue;
            }
            let y = g.ground_y(x as i32, z as i32).expect("inside");
            let top = material(g.state_at(x as i32, y, z as i32));
            match col.palette.checked_sub(first) {
                Some(0) => {
                    assert_eq!(top, sand, "dunes at ({x}, {z})");
                    dunes += 1;
                }
                Some(2) => {
                    assert_eq!(top, tundra, "tundra at ({x}, {z})");
                    cold += 1;
                }
                _ => {}
            }
        }
        assert!(dunes > 5, "dune columns: {dunes}");
        assert!(cold > 0, "tundra columns on the desert's heights: {cold}");
        // The world's height field is the biomes' input, not their output.
        assert_eq!(g.map().digest(), t.local(f.face).map().digest());
    }
);

/// The default biome is a fallback (ADR 0074 B3): a biome that fits a place takes it at an ordinary
/// weight of 1 (before B3 the default, fitting everywhere at weight 1, kept half of it, so a new
/// biome needed weight 100 to dominate), the default takes only what is left, and where nothing
/// else fits the default has it all.
#[test]
fn the_default_biome_takes_only_the_weight_left() {
    // both-faces: pure arithmetic over a geography, no face.
    use dwell_worldgen::biomemap::{Geography, fallback_weights};
    use dwell_worldgen::terrain::{BIOMES, FIXTURE_BIOMES};
    let desert = *FIXTURE_BIOMES
        .iter()
        .find(|b| b.name == "test:desert")
        .expect("the desert fixture");
    assert_eq!(
        desert.place.weight, 1.0,
        "the fixture is at an ordinary weight"
    );
    let set = [BIOMES[0], desert];
    let hot_dry = Geography {
        temperature: 0.9,
        wetness: 0.0,
        elevation: 50.0,
        coast: 500.0,
        ..Geography::default()
    };
    let w = fallback_weights(&set, &hot_dry);
    assert_eq!(
        w[0].1, 0.0,
        "the default takes none where the desert fits fully: {w:?}"
    );
    assert_eq!(w[1].1, 1.0);
    let cold = Geography {
        temperature: 0.0,
        ..hot_dry
    };
    let w = fallback_weights(&set, &cold);
    assert_eq!(
        (w[0].1, w[1].1),
        (1.0, 0.0),
        "nothing fits: the default has it"
    );
    // On the desert's eased edge the two share it.
    let edge = Geography {
        temperature: 0.4,
        ..hot_dry
    };
    let w = fallback_weights(&set, &edge);
    assert!(
        (w[0].1 + w[1].1 - 1.0).abs() < 1e-9 && w[1].1 > 0.2 && w[1].1 < 0.8,
        "{w:?}"
    );
}

dwell_world::both_faces!(
    /// Banks per biome (ADR 0074 B4): the elevation places the rivers, the biome shapes their
    /// banks. The default biome with a beach and gentler valley sides (data alone, as a fixture
    /// biome would set them) turns dry bank columns to its shore block and reshapes the valley,
    /// on the same rivers; the map is the same.
    #[ignore = "rivers and lakes are not carved since 0.79 (terrain.json rivers.carve and lakes.carve 0, docs/proposals/SPRING_RIVERS.md)"]
    fn a_biomes_banks_change_the_bank_columns(f: FaceFrame) {
        use dwell_worldgen::terrain::{BIOMES, Band};
        let t = BifacialTerrain::height_field(7);
        let g0 = t.local(f.face).clone();
        let mut sandy = BIOMES[0];
        sandy.surface.beach = 8.0;
        sandy.surface.river_valley_slope = 0.12;
        let g1 = g0.clone().with_biome(&sandy);
        let (mut beach0, mut beach1, mut reshaped, mut seen) = (0, 0, 0, 0);
        for river in g0.map().rivers.iter().take(12) {
            for v in river.path.iter().step_by(8).take(12) {
                if v.surface < 2.0 {
                    continue;
                }
                for dx in -40..=40 {
                    let (x, z) = (v.x as i32 + dx, v.z as i32);
                    let (a, b) = (g0.column_at(x, z), g1.column_at(x, z));
                    seen += 1;
                    beach0 += i32::from(a.band == Band::Shore && !a.wet());
                    beach1 += i32::from(b.band == Band::Shore && !b.wet());
                    reshaped += i32::from(a.height != b.height);
                }
            }
        }
        assert!(seen > 500, "bank columns sampled: {seen}");
        assert!(
            beach1 > beach0 + 50,
            "the beach turns dry bank columns to shore: {beach0} -> {beach1}"
        );
        assert!(
            reshaped > 50,
            "the gentler valley reshapes the banks: {reshaped}"
        );
        assert_eq!(g0.map().digest(), g1.map().digest());
    }
);

dwell_world::both_faces!(
    /// Water looks per biome (ADR 0074 B4): the default water is the fluid's own look exactly; the
    /// archipelago fixture's `waterLook` resolves where it is, and the look blends across its
    /// border (the archipelago's weight between 0 and 1 gives a look between the two).
    fn a_biomes_water_look_resolves_and_blends(f: FaceFrame) {
        use dwell_worldgen::terrain::{BIOMES, FIXTURE_BIOMES, water_tint_of};
        let fluid = dwell_blocks::require_fluid("dwell:water");
        let plain = water_tint_of(&BIOMES[0]);
        assert_eq!(
            plain.absorption, fluid.absorption,
            "the default water is today's"
        );
        let isles = *FIXTURE_BIOMES
            .iter()
            .find(|b| b.name == "test:archipelago")
            .expect("the archipelago fixture");
        let teal = water_tint_of(&isles);
        assert_ne!(teal.scatter, plain.scatter);
        let t = BifacialTerrain::height_field(7);
        let g0 = t.local(f.face).clone();
        let g = g0.clone().with_biomes(&[BIOMES[0], isles]);
        let r = i64::from(WORLD_RADIUS) * 9 / 10;
        let (mut full, mut between) = (0, 0);
        for x in (-r..=r).step_by(256) {
            for z in (-r..=r).step_by(256) {
                if x * x + z * z > r * r {
                    continue;
                }
                assert_eq!(
                    g0.water_look_at(x, z),
                    plain,
                    "one biome: the default's look"
                );
                let w = g.biome_mix(x, z).weight(1) as f32;
                let at = g.water_look_at(x, z);
                for k in 0..3 {
                    let want = plain.scatter[k] * (1.0 - w) + teal.scatter[k] * w;
                    assert!(
                        (at.scatter[k] - want).abs() < 1e-4,
                        "blended by weight at ({x}, {z})"
                    );
                }
                full += i32::from(w > 0.99);
                between += i32::from(w > 0.05 && w < 0.95);
            }
        }
        assert!(
            full > 0 && between > 0,
            "the look appears and blends: {full} full, {between} between"
        );
    }
);

dwell_world::both_faces!(
    /// The archipelago (ADR 0074 B4): the example world setting (`shared/worldgen/worlds/
    /// archipelago.json`, the coast's `islands` knob, a shallow shelf) breaks the land into many
    /// islands in a shallow sea, where the default world's knobs give the one island.
    fn the_archipelago_setting_makes_many_islands(f: FaceFrame) {
        use dwell_worldgen::base::BaseField;
        use dwell_worldgen::terrain::{FIXTURE_WORLDS, HEIGHT};
        let (_, h) = *FIXTURE_WORLDS
            .iter()
            .find(|(n, _)| *n == "test:archipelago")
            .expect("the archipelago world");
        let seed = bifacial::face_seed(7, f.face);
        let islands = |field: &BaseField| {
            // A 24 km square round the centre on a 100 m grid (the world map's), land's components.
            let (n, cell) = (240i64, 100i64);
            let land: Vec<bool> = (0..n * n)
                .map(|k| {
                    let (x, z) = ((k % n - n / 2) * cell, (k / n - n / 2) * cell);
                    field
                        .height_lod(x, z, cell)
                        .is_some_and(|y| f64::from(y) > SEA_LEVEL_M)
                })
                .collect();
            let mut seen = vec![false; land.len()];
            let (mut count, mut shallow) = (0, 0usize);
            for s in 0..land.len() {
                if !land[s] || seen[s] {
                    continue;
                }
                let mut stack = vec![s];
                seen[s] = true;
                let mut size = 0;
                while let Some(k) = stack.pop() {
                    size += 1;
                    let (i, j) = ((k as i64) % n, (k as i64) / n);
                    for (di, dj) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (a, b) = (i + di, j + dj);
                        if a < 0 || b < 0 || a >= n || b >= n {
                            continue;
                        }
                        let q = (b * n + a) as usize;
                        if land[q] && !seen[q] {
                            seen[q] = true;
                            stack.push(q);
                        }
                    }
                }
                count += i32::from(size >= 4);
            }
            for (k, l) in land.iter().enumerate() {
                let (x, z) = ((k as i64 % n - n / 2) * cell, (k as i64 / n - n / 2) * cell);
                let y = field.height_lod(x, z, cell).unwrap_or(0.0);
                shallow += usize::from(!l && f64::from(y) > SEA_LEVEL_M - 12.0);
            }
            (count, shallow, land.iter().filter(|l| !**l).count())
        };
        let (many, shallow, sea) = islands(&BaseField::with_height(seed, h));
        let (one, _, _) = islands(&BaseField::with_height(seed, HEIGHT));
        assert!(many >= 12, "the archipelago's islands: {many}");
        assert!(one <= 2, "the default world's: {one}");
        assert!(
            sea > 0 && shallow * 10 >= sea * 9,
            "a shallow sea: {shallow} of {sea} sea cells"
        );
    }
);

#[test]
fn existing_seeds_spawn_where_they_did() {
    // both-faces: pins each face's spawn. WORLD_SCALE.md §3.2's bounded spawn search changes only
    // searches that failed: seeds 0 and 7 spawn where they did before it (0.51.20), on both faces.
    // Since 0.58 the spawn is the shrine nearest the search's point (tests/shrines.rs): the pin is
    // the search's, which is unchanged.
    for (seed, a, b) in [
        // 0.79: no river is carved (SPRING_RIVERS.md), so the search finds no river to stand
        // near and takes the first level land (`examples/spawn_pins` prints these).
        (0u64, [4950.5, 651.0, 9042.5], [9510.5, -634.5, -965.5]),
        (7, [1350.5, 641.0, 10250.5], [-10549.5, -616.0, 1510.5]),
    ] {
        let t = dwell_worldgen::BifacialTerrain::new(seed);
        assert_eq!(
            t.local(dwell_world::Face::A).spawn_search_point(),
            a,
            "seed {seed} face A"
        );
        let [x, y, z] = t.local(dwell_world::Face::B).spawn_search_point();
        assert_eq!(
            [x, dwell_world::FaceFrame::B.y(y), z],
            b,
            "seed {seed} face B"
        );
    }
}
