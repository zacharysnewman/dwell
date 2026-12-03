//! The heightfield's tile fill, corners, grid and atlas (proposals/WATER_GPU_SURFACE.md §3, C6a).

use super::*;
use crate::{ChunkFlags, MeshArrays, PADDED_VOLUME, mesh_chunk_flags, mirror_padded, padded_index};
use dwell_blocks::{liquid_at_fill, require};
use dwell_world::CELL_H;

fn water() -> u16 {
    require("dwell:water")
}
fn stone() -> u16 {
    require("dwell:stone")
}

fn voxels(cells: &[(i32, i32, i32, u16)]) -> Vec<u16> {
    let mut out = vec![0u16; PADDED_VOLUME];
    for &(x, y, z, m) in cells {
        out[padded_index(x, y, z)] = m;
    }
    out
}

fn level(levels: &[f32], x: i32, z: i32) -> f32 {
    levels[(x + 1) as usize + TILE * (z + 1) as usize]
}

/// A stone basin over the whole padded floor (y 0..=2 stone, walls at the apron) with water at
/// y 3 filled to `fill` (one column at `odd` instead, if given).
fn basin(fill: f64, odd: Option<(i32, i32, f64)>) -> Vec<(i32, i32, i32, u16)> {
    let mut cells = Vec::new();
    let n = COLUMNS as i32;
    for z in -1..=n {
        for x in -1..=n {
            for y in 0..3 {
                cells.push((x, y, z, stone()));
            }
            let wall = x == -1 || z == -1 || x == n || z == n;
            let f = match odd {
                Some((ox, oz, f)) if (ox, oz) == (x, z) => f,
                _ => fill,
            };
            let m = if wall {
                stone()
            } else {
                liquid_at_fill(water(), f)
            };
            cells.push((x, 3, z, m));
            if wall {
                cells.push((x, 4, z, stone()));
            }
        }
    }
    cells
}

#[test]
fn levels_come_from_the_eighths() {
    let w = water();
    let half = liquid_at_fill(w, 0.5);
    let full_top = water_levels(&voxels(&[(2, 3, 2, w)]), false);
    let half_top = water_levels(&voxels(&[(2, 3, 2, half)]), false);
    let (full, half_h) = (level(&full_top, 2, 2), level(&half_top, 2, 2));
    assert!(wet(full) && wet(half_h));
    assert!(
        full > (3.0 * CELL_H) as f32 && full <= (4.0 * CELL_H) as f32,
        "{full}"
    );
    assert!(
        half_h > (3.0 * CELL_H) as f32 && half_h < full,
        "{half_h} < {full}"
    );
    // A deeper column's level is its top cell's.
    let deep = water_levels(&voxels(&[(2, 2, 2, w), (2, 3, 2, w)]), false);
    assert_eq!(level(&deep, 2, 2), full);
    // Dry, covered by stone, or going on up into the chunk above: no surface in this tile.
    assert!(!wet(level(&full_top, 5, 5)));
    let covered = water_levels(&voxels(&[(2, 3, 2, w), (2, 4, 2, stone())]), false);
    assert!(!wet(level(&covered, 2, 2)));
    let n = COLUMNS as i32;
    let up = water_levels(&voxels(&[(2, n - 1, 2, w), (2, n, 2, w)]), false);
    assert!(!wet(level(&up, 2, 2)));
    // The apron reads the neighbours' edge columns.
    let edge = water_levels(&voxels(&[(-1, 3, 4, w), (n, 3, 4, w)]), false);
    assert_eq!(level(&edge, -1, 4), full);
    assert_eq!(level(&edge, n, 4), full);
}

// both-faces: face B's chunk (the fixture mirrored into world rows) gives face A's tile.
#[test]
fn a_face_b_tile_is_its_face_a_twins() {
    let cells = basin(1.0, Some((4, 7, 0.5)));
    let local = voxels(&cells);
    let a = water_levels(&local, false);
    let b = water_levels(&mirror_padded(&local), true);
    assert_eq!(a, b);
    assert!(level(&a, 4, 7) < level(&a, 5, 7));
}

#[test]
fn corners_join_close_levels_and_keep_drops() {
    assert_eq!(corner_height([DRY; 4], 0.2), DRY);
    assert_eq!(corner_height([1.0, DRY, DRY, DRY], 0.2), 1.0);
    assert!((corner_height([1.0, 1.1, DRY, 0.9], 0.25) - 1.0).abs() < 1e-6);
    // A column half a metre down is a drop: the corner keeps the upper water's level.
    assert_eq!(corner_height([1.0, 1.0, 0.5, 0.5], 0.2), 1.0);
    let flat = basin(1.0, None);
    let corners = corner_heights(&water_levels(&voxels(&flat), false), 0.2);
    assert_eq!(corners.len(), CORNERS * CORNERS);
    let top = corners[3 + CORNERS * 3];
    assert!(corners.iter().all(|h| *h == top), "a calm basin is flat");
}

#[test]
fn the_grid_covers_every_column_facing_up() {
    let idx = grid_indices();
    assert_eq!(idx.len(), COLUMNS * COLUMNS * 6);
    // Corner i at (x, z); a triangle faces +y when (b − a) × (c − a) has a positive y.
    let at = |i: u32| [(i as usize % CORNERS) as f64, (i as usize / CORNERS) as f64];
    for t in idx.chunks_exact(3) {
        let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
        let cross_y = (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1]);
        assert!(cross_y > 0.0, "{t:?}");
    }
}

fn up_quads(m: &MeshArrays, rise: f32) -> usize {
    (0..m.positions.len() / 12)
        .filter(|q| m.normals[q * 12 + 1] == rise)
        .count()
}

// both-faces: the same fixture meshed as either face's chunk (world rows mirrored for face B).
#[test]
fn the_flag_drops_only_the_waters_tops() {
    for mirror in [false, true] {
        let cells = voxels(&[(2, 3, 2, water()), (3, 3, 2, water()), (2, 2, 2, stone())]);
        let cells = if mirror { mirror_padded(&cells) } else { cells };
        let mesh = |water_tops| {
            let flags = ChunkFlags {
                water_tops,
                ..Default::default()
            };
            mesh_chunk_flags(&cells, &[], mirror, [0; 3], &[], None, flags).expect("padded")
        };
        let (on, off) = (mesh(true), mesh(false));
        // Face B's mesh is turned back into world rows: its up is −y.
        let up = if mirror { -1.0 } else { 1.0 };
        assert!(up_quads(&on.transparent, up) > 0, "a water top meshed");
        assert_eq!(up_quads(&off.transparent, up), 0, "no water top");
        // Its sides all face open air: the skirts draw them (W2). Its bottoms stay meshed.
        let quads = |m: &MeshArrays| m.positions.len() / 12;
        assert_eq!(
            quads(&off.transparent),
            up_quads(&on.transparent, -up),
            "only the bottoms stay"
        );
        assert!(quads(&on.transparent) > quads(&off.transparent) + up_quads(&on.transparent, up));
        assert_eq!(
            on.opaque.positions, off.opaque.positions,
            "the ground is untouched"
        );
    }
}

#[test]
fn a_rising_pool_changes_the_tile_not_the_mesh() {
    let flags = ChunkFlags {
        water_tops: false,
        ..Default::default()
    };
    let mesh =
        |cells: &[u16]| mesh_chunk_flags(cells, &[], false, [0; 3], &[], None, flags).unwrap();
    let low = voxels(&basin(0.5, None));
    let high = voxels(&basin(1.0, None));
    let mut atlas = HeightAtlas::new();
    assert!(atlas.set([0, 0, 0], water_levels(&low, false)));
    assert_eq!(atlas.take_dirty().len(), 1);
    assert!(
        !atlas.set([0, 0, 0], water_levels(&low, false)),
        "unchanged: nothing to upload"
    );
    assert!(
        atlas.set([0, 0, 0], water_levels(&high, false)),
        "the level rose"
    );
    let slot = atlas.slot([0, 0, 0]).expect("a slot");
    let dirty = atlas.take_dirty();
    assert_eq!(dirty.len(), 1);
    assert_eq!(dirty[0].0, slot);
    let (a, b) = (mesh(&low), mesh(&high));
    assert_eq!(
        a.transparent.positions, b.transparent.positions,
        "no re-mesh needed"
    );
    assert_eq!(a.opaque.positions, b.opaque.positions);
    // A chunk that dries frees its slot for the next.
    assert!(atlas.set([0, 0, 0], water_levels(&voxels(&[]), false)));
    assert_eq!(atlas.slot([0, 0, 0]), None);
    atlas.set([1, 0, 0], water_levels(&high, false));
    assert_eq!(atlas.capacity(), 1);
}

// both-faces: the tile rides with either face's chunk meshes, its face named.
#[test]
fn the_meshes_carry_the_tile_only_without_tops() {
    for mirror in [false, true] {
        let cells = voxels(&basin(1.0, None));
        let cells = if mirror { mirror_padded(&cells) } else { cells };
        let mesh = |water_tops| {
            let flags = ChunkFlags {
                water_tops,
                ..Default::default()
            };
            mesh_chunk_flags(&cells, &[], mirror, [0; 3], &[], None, flags).expect("padded")
        };
        assert_eq!(mesh(true).water, None);
        let tile = mesh(false).water.expect("a tile");
        assert_eq!(tile.face_b, mirror);
        assert_eq!(tile.levels, water_levels(&cells, mirror));
        assert_ne!(tile.fluid, crate::NO_FLUID);
        // Open sky: the packed light is full sky.
        assert!(
            tile.lights
                .iter()
                .all(|l| column_light(*l) == pack_light([1.0, 0.0]))
        );
        // The basin's water (y 3) stands on its floor: the skirts' bottom.
        let inside = 5 + TILE * 5;
        assert_eq!(column_floor(tile.lights[inside]), 3.0 * CELL_H as f32);
    }
}

// both-faces: each face's winding is checked.
#[test]
fn dry_columns_draw_nothing_and_wet_ones_end_at_their_edge() {
    // One wet column at (5, 7) in an otherwise dry tile: its two triangles are drawn, flat at its
    // level and within its own square; every other column's six vertices collapse (no pixels,
    // so no fragment of a dry column is shaded, and the surface ends at the shoreline).
    for face_b in [false, true] {
        let mut levels = vec![DRY; TILE * TILE];
        levels[6 + TILE * 8] = 2.25;
        let drawn: Vec<(usize, [f32; 3])> = (0..GRID_VERTICES)
            .filter_map(|v| grid_vertex(&levels, 0.2, v, face_b).map(|p| (v, p)))
            .collect();
        assert_eq!(drawn.len(), COLUMN_VERTICES, "face_b {face_b}");
        for (v, [x, h, z]) in &drawn {
            assert_eq!(v / COLUMN_VERTICES, 5 + COLUMNS * 7);
            assert_eq!(*h, 2.25);
            assert!(
                (5.0..=6.0).contains(x) && (7.0..=8.0).contains(z),
                "{x} {z}"
            );
        }
    }
}

// both-faces: face B's column vertices are the re-wound grid's.
#[test]
fn a_columns_vertices_follow_the_grids_winding_on_both_faces() {
    let idx = grid_indices_both();
    let c = CORNERS as u32;
    for (face_b, first) in [(false, 0), (true, COLUMNS * COLUMNS * 6)] {
        for (k, [ox, oz]) in column_corners(face_b).iter().enumerate() {
            // Column (0, 0)'s corners are (0, 0) .. (1, 1): corner i + CORNERS × j.
            assert_eq!(idx[first + k], *ox as u32 + c * *oz as u32);
        }
    }
}

/// A tile's floors ([`column_floor`]) from its packed lights.
fn floors(tile: &WaterTile) -> Vec<f32> {
    tile.lights.iter().map(|l| column_floor(*l)).collect()
}

/// The skirt's quads drawn: for each, its six vertices.
fn skirts(levels: &[f32], floors: &[f32]) -> Vec<Vec<[f32; 3]>> {
    (0..SKIRT_VERTICES / COLUMN_VERTICES)
        .filter_map(|q| {
            (0..COLUMN_VERTICES)
                .map(|k| skirt_vertex(levels, floors, 0.2, q * COLUMN_VERTICES + k))
                .collect::<Option<Vec<_>>>()
        })
        .collect()
}

// both-faces: the same face-local fixture as either face's chunk gives the same tile and skirts.
#[test]
fn a_lone_column_on_a_pillar_with_no_ground_in_reach_stays_level_and_draws_four_skirts() {
    // One water cell at (5, 3, 7) on a stone pillar, open air round it down through the chunk
    // and the block under it: its neighbours' ground is out of reach, unknown, so its corners stay
    // at its level and its four skirts draw down to its floor (row 3, 1.5 m). Sloping to the
    // chunk's floor instead (as for a time on 2026-12-01) put each of two stacked chunks' corners
    // on its own floor, 16 m apart (the water seam check).
    let local = voxels(&[(5, 3, 7, water()), (5, 2, 7, stone())]);
    for mirror in [false, true] {
        let cells = if mirror {
            mirror_padded(&local)
        } else {
            local.clone()
        };
        let tile = water_tile(&cells, &[], mirror).expect("a tile");
        let fl = floors(&tile);
        let corners: Vec<[f32; 3]> = (0..COLUMNS * COLUMNS * COLUMN_VERTICES)
            .filter_map(|v| grid_vertex_grounded(&tile.levels, &fl, 1000.0, v, mirror))
            .collect();
        assert_eq!(
            corners.len(),
            COLUMN_VERTICES,
            "one column, mirror {mirror}"
        );
        let level = level(&tile.levels, 5, 7);
        assert!(
            corners.iter().all(|p| (p[1] - level).abs() < 1e-6),
            "{corners:?}"
        );
        let q = skirts(&tile.levels, &fl);
        assert_eq!(q.len(), 4, "four skirts, mirror {mirror}");
        let floor = 3.0 * CELL_H as f32;
        for quad in q {
            let ys: Vec<f32> = quad.iter().map(|p| p[1]).collect();
            assert!(
                ys.iter()
                    .all(|&y| (y - level).abs() < 1e-6 || (y - floor).abs() < 1e-6),
                "{ys:?}"
            );
        }
        // The chunk mesh leaves those sides to the skirts: only the bottom-less column's
        // faces it still owns are none (stone under it hides its bottom).
        let flags = ChunkFlags {
            water_tops: false,
            ..Default::default()
        };
        let mesh = mesh_chunk_flags(&cells, &[], mirror, [0; 3], &[], None, flags).unwrap();
        assert_eq!(mesh.transparent.positions.len(), 0, "mirror {mirror}");
    }
}

#[test]
fn a_calm_pool_and_a_joined_step_draw_no_skirts_but_a_drop_does() {
    let flat = water_tile(&voxels(&basin(1.0, None)), &[], false).expect("a tile");
    assert!(skirts(&flat.levels, &floors(&flat)).iter().all(|q| {
        // Only along the basin's walls (the apron's stone columns are dry): hidden in the stone.
        q.iter()
            .any(|p| p[0] == 0.0 || p[2] == 0.0 || p[0] == COLUMNS as f32 || p[2] == COLUMNS as f32)
    }));
    // Within the join: no skirt between the two columns.
    assert_eq!(skirt_bottom(2.0, 1.0, 1.9, 0.2), None);
    // A real drop: down to the lower water; dry beside: down to the floor.
    assert_eq!(skirt_bottom(2.0, 1.0, 1.5, 0.2), Some(1.5));
    assert_eq!(skirt_bottom(2.0, 1.0, 0.5, 0.2), Some(1.0));
    assert_eq!(skirt_bottom(2.0, 1.0, DRY, 0.2), Some(1.0));
    assert_eq!(skirt_bottom(DRY, 1.0, DRY, 0.2), None);
}

/// The vertical (side) faces in a mesh: its triangles whose normal has no up or down part.
fn side_triangles(m: &MeshArrays) -> usize {
    let v = |i: u32| {
        let i = i as usize * 3;
        [m.positions[i], m.positions[i + 1], m.positions[i + 2]]
    };
    m.indices
        .chunks_exact(3)
        .filter(|t| {
            let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let n = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            len > 1e-9 && (n[1] / len).abs() < 0.1
        })
        .count()
}

// both-faces: the same face-local fixture as either face's chunk.
#[test]
fn steps_between_columns_of_one_water_are_the_surfaces_not_the_meshes() {
    // BUGS.md #177: a flood's columns stand at many levels. The heightfield joins a small step
    // (within `join_m`) into its slope and draws a bigger one as a skirt down to the lower
    // column, so the chunk mesh draws no side face between two columns of one water: one it did
    // stood across the joined slope or doubled the skirt, and, kept while only the levels change
    // (the client's re-mesh skip), stood inside the moving water as a streak.
    let mut local = basin(1.0, Some((5, 7, 0.75)));
    local.push((12, 4, 9, water()));
    let local = voxels(&local);
    for mirror in [false, true] {
        let cells = if mirror {
            mirror_padded(&local)
        } else {
            local.clone()
        };
        let mesh = |water_tops| {
            let flags = ChunkFlags {
                water_tops,
                ..Default::default()
            };
            mesh_chunk_flags(&cells, &[], mirror, [0; 3], &[], None, flags).expect("padded")
        };
        let surface = mesh(false);
        assert_eq!(
            side_triangles(&surface.transparent),
            0,
            "no side face inside the water (mirror {mirror})"
        );
        // The raised column's drop is the skirts': four, down to the pool beside it.
        let tile = surface.water.expect("a tile");
        let pool = level(&tile.levels, 11, 9);
        let raised: Vec<_> = skirts(&tile.levels, &floors(&tile))
            .into_iter()
            .filter(|q| {
                q.iter()
                    .all(|p| (12.0..=13.0).contains(&p[0]) && (9.0..=10.0).contains(&p[2]))
            })
            .collect();
        assert_eq!(raised.len(), 4, "mirror {mirror}");
        assert!(raised.iter().all(|q| q.iter().any(|p| p[1] == pool)));
        // Meshed with its tops (no heightfield), the mesh draws the steps itself.
        assert!(
            side_triangles(&mesh(true).transparent) > 0,
            "mirror {mirror}"
        );
    }
}

// both-faces: the same face-local fixture as either face's chunk gives the same corners.
#[test]
fn the_waters_edge_meets_lower_dry_ground_and_stays_level_at_a_bank() {
    // Owner, 2026-12-01, asked how the water's edge over lower dry ground should look (its skirt
    // read white): "Slope down to the ground". A pool on a ledge (water rows 3..=4) with lower dry
    // ground beyond (x ≥ 10, its top at row 1) and a high bank before (x < 4): the grid's corners
    // at x = 10 are the low ground's, at x = 4 the water's level. Red before: the water's level at
    // x = 10 (a wall down to the floor).
    let mut cells = Vec::new();
    for z in 2..12 {
        for x in 0..14 {
            cells.push((x, 0, z, stone()));
            if x < 10 {
                cells.push((x, 1, z, stone()));
                cells.push((x, 2, z, stone()));
            }
            if x < 4 {
                for y in 3..=6 {
                    cells.push((x, y, z, stone()));
                }
            } else if x < 10 {
                cells.push((x, 3, z, water()));
                cells.push((x, 4, z, water()));
            }
        }
    }
    let local = voxels(&cells);
    for mirror in [false, true] {
        let cells = if mirror {
            mirror_padded(&local)
        } else {
            local.clone()
        };
        let tile = water_tile(&cells, &[], mirror).expect("a tile");
        let fl = floors(&tile);
        let join = 1000.0;
        let corner = |x: usize, z: usize| {
            (0..COLUMNS * COLUMNS * COLUMN_VERTICES)
                .filter_map(|v| grid_vertex_grounded(&tile.levels, &fl, join, v, mirror))
                .find(|p| p[0] as usize == x && p[2] as usize == z)
                .map(|p| p[1])
        };
        let edge = corner(10, 6).expect("a corner at x = 10");
        assert!(
            (edge - CELL_H as f32).abs() < 1e-4,
            "meets the low ground: {edge}, mirror {mirror}"
        );
        let bank = corner(4, 6).expect("a corner at x = 4");
        assert!(bank > 2.0, "level at the bank: {bank}, mirror {mirror}");
    }
}

/// Chunk `k`'s (0 the lower, 1 the one over it) mesh block as a page's jobs carry it (the sky
/// volume), from face-local `world(x, row, z)` (rows from the lower chunk's floor), as face A's or
/// face B's (`mirror`: world-oriented rows turned over, the states mirrored).
fn sky_block(world: &dyn Fn(i32, i32, i32) -> u16, k: i32, mirror: bool) -> Vec<u16> {
    use crate::mesher::N;
    use dwell_world::{SKY_APRON, SKY_EXTENT, SKY_VOLUME};
    let [ex, ey, ez] = SKY_EXTENT;
    let [ax, ay, az] = SKY_APRON;
    let mut out = vec![0u16; SKY_VOLUME];
    for j in 0..ey {
        for z in 0..ez {
            for x in 0..ex {
                let r = j - ay; // the block's world-oriented row from the chunk's floor
                let local = if mirror { N - 1 - r } else { r };
                let id = world(x - ax, k * N + local, z - az);
                out[(x + ex * (z + ez * j)) as usize] = if mirror {
                    crate::style::mirror_material(id)
                } else {
                    id
                };
            }
        }
    }
    out
}

// both-faces: the same face-local fixture as either face's chunks gives the same corners.
#[test]
fn a_surface_crossing_a_chunks_top_meets_itself_in_both_chunks_on_both_faces() {
    // Owner, 2026-12-01: tan rings in the flood, "gaps between columns that have vertical
    // separation"; the probe: a column whose surface lies in the chunk above (or below) counted
    // as dry in its neighbour's chunk, its ground the chunk's floor, and the corners between them
    // dropped there. Water on a floor at 10 m: to the top of the lower chunk (row 31) for x < 10,
    // two rows over it (row 33, the chunk above) for x ≥ 10. The corners at x = 10 must be the
    // same height drawn from either chunk: the heightfield's grid and the meshed smooth water.
    // Red before: the lower chunk's dropped to its own floor.
    let water = water();
    let world = move |x: i32, r: i32, z: i32| -> u16 {
        if !(2..12).contains(&z) || r < 0 {
            return 0;
        }
        let top = if x < 10 { 31 } else { 33 };
        if r < 20 {
            stone()
        } else if r <= top {
            water
        } else {
            0
        }
    };
    let chunk_m = CHUNK_M;
    for mirror in [false, true] {
        let blocks = [0, 1].map(|k| sky_block(&world, k, mirror));
        // each chunk's tile resolved against the other's (the renderer's `resolve_stacked`)
        let raw = [0, 1].map(|k| water_tile(&blocks[k], &[], mirror).expect("a tile"));
        let tiles = [
            resolve_stacked(&raw[0], &[&raw[1]], &[]),
            resolve_stacked(&raw[1], &[], &[&raw[0]]),
        ];
        // the heightfield's corners at x = 10, z 4..=9, in the lower chunk's metres
        let grid: Vec<Vec<f32>> = (0..2)
            .map(|k| {
                let tile = &tiles[k];
                let fl = floors(tile);
                let mut hs: Vec<(usize, f32)> = (0..GRID_VERTICES)
                    .filter_map(|v| grid_vertex_grounded(&tile.levels, &fl, 1000.0, v, mirror))
                    .filter(|p| p[0] == 10.0 && (4.0..=9.0).contains(&p[2]))
                    .map(|p| (p[2] as usize, p[1] + k as f32 * chunk_m))
                    .collect();
                hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                hs.dedup();
                hs.into_iter().map(|(_, h)| h).collect()
            })
            .collect();
        assert_eq!(
            grid[0].len(),
            6,
            "the lower chunk draws x = 9's corners: {grid:?}"
        );
        for (a, b) in grid[0].iter().zip(&grid[1]) {
            assert!(
                (a - b).abs() < 1e-4,
                "heightfield, mirror {mirror}: {grid:?}"
            );
        }
        // the meshed smooth water's vertices at x = 10, z 4..=9, in the lower chunk's metres
        let flags = ChunkFlags {
            smooth_water: true,
            ..ChunkFlags::default()
        };
        let meshed: Vec<Vec<f32>> = (0..2)
            .map(|k| {
                let m = mesh_chunk_flags(&blocks[k], &[], mirror, [0; 3], &[], None, flags)
                    .expect("meshes");
                let p = &m.transparent.positions;
                let mut hs: Vec<f32> = (0..p.len() / 3)
                    .filter(|&i| p[3 * i] == 10.0 && (4.0..=9.0).contains(&p[3 * i + 2]))
                    .map(|i| {
                        let y = if mirror {
                            chunk_m - p[3 * i + 1]
                        } else {
                            p[3 * i + 1]
                        };
                        y + k as f32 * chunk_m
                    })
                    .collect();
                hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                hs.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
                hs
            })
            .collect();
        assert!(!meshed[0].is_empty() && !meshed[1].is_empty(), "{meshed:?}");
        // a 1 m step, past the meshed water's join (0.2 m, owner 2026-12-02: "walls over
        // 0.2 m"): the upper chunk's wall comes down to the lower chunk's water and meets it
        for h in &meshed[0] {
            assert!(
                meshed[1].iter().any(|u| (u - h).abs() < 1e-4),
                "meshed, mirror {mirror}: {meshed:?}"
            );
        }
    }
}

// both-faces: the same face-local fixture as either face's chunks gives the same corners.
#[test]
fn a_step_past_the_old_reach_meets_itself_in_both_stacked_chunks_on_both_faces() {
    // Owner, 2026-12-02 (step 3, "Read neighbour's tile"): the stacked slots left were steps over
    // the 8 m the sky volume reached. Water to the lower chunk's top (row 31) for x < 10 and 20
    // rows (10 m) higher, in the chunk above, for x >= 10: the corners at x = 10 must be the same
    // drawn from either chunk. Red before (tiles from the sky volume): the lower chunk didn't
    // know the upper surface and its corners stood at 16 m, the upper's at 21 m.
    // And 40 rows (20 m) higher, two chunks up: the lower chunk reads through the middle one,
    // whole water.
    let water = water();
    for (high, upper) in [(51, 1), (71, 2)] {
        let world = move |x: i32, r: i32, z: i32| -> u16 {
            if !(2..12).contains(&z) || r < 0 {
                return 0;
            }
            let top = if x < 10 { 31 } else { high };
            if r < 20 {
                stone()
            } else if r <= top {
                water
            } else {
                0
            }
        };
        for mirror in [false, true] {
            let raw: Vec<WaterTile> = (0..=upper)
                .map(|k| water_tile(&sky_block(&world, k, mirror), &[], mirror).unwrap())
                .collect();
            let refs: Vec<&WaterTile> = raw.iter().collect();
            let tiles = [
                resolve_stacked(&raw[0], &refs[1..], &[]),
                resolve_stacked(&raw[upper as usize], &[], &{
                    let mut d = refs[..upper as usize].to_vec();
                    d.reverse();
                    d
                }),
            ];
            let corners: Vec<Vec<f32>> = (0..2)
                .map(|k| {
                    let fl = floors(&tiles[k]);
                    let mut hs: Vec<(usize, f32)> = (0..GRID_VERTICES)
                        .filter_map(|v| {
                            grid_vertex_grounded(&tiles[k].levels, &fl, 1000.0, v, mirror)
                        })
                        .filter(|p| p[0] == 10.0 && (4.0..=9.0).contains(&p[2]))
                        .map(|p| (p[2] as usize, p[1] + (k as i32 * upper) as f32 * CHUNK_M))
                        .collect();
                    hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    hs.dedup();
                    hs.into_iter().map(|(_, h)| h).collect()
                })
                .collect();
            assert_eq!(corners[0].len(), 6, "{high}, mirror {mirror}: {corners:?}");
            assert_eq!(corners[0], corners[1], "{high}, mirror {mirror}");
        }
    }
}

// both-faces: the same face-local fixture as either face's chunk gives the same corners.
#[test]
fn water_running_on_over_a_one_cell_block_is_not_taken_for_ground() {
    // The stopgap (owner, 2026-12-01: "do 3 (1 and 2)"): from a padded block one cell deep, a
    // column whose water runs on over the chunk has no known surface; it is neither a level nor
    // dry ground, so the corners beside it keep the water's level, not its floor (10 m). Red
    // before: 10 m.
    let water = water();
    let mut cells = Vec::new();
    for z in 2..12 {
        for x in -1..=32 {
            for y in -1..20 {
                cells.push((x, y, z, stone()));
            }
            let top = if x < 10 { 31 } else { 32 };
            for y in 20..=top {
                cells.push((x, y, z, water));
            }
        }
    }
    let local = voxels(&cells);
    for mirror in [false, true] {
        let block = if mirror {
            mirror_padded(&local)
        } else {
            local.clone()
        };
        let tile = water_tile(&block, &[], mirror).expect("a tile");
        let fl = floors(&tile);
        let edge: Vec<f32> = (0..GRID_VERTICES)
            .filter_map(|v| grid_vertex_grounded(&tile.levels, &fl, 1000.0, v, mirror))
            .filter(|p| p[0] == 10.0 && (4.0..=9.0).contains(&p[2]))
            .map(|p| p[1])
            .collect();
        assert!(!edge.is_empty());
        assert!(edge.iter().all(|&h| h > 15.0), "mirror {mirror}: {edge:?}");
    }
}

// both-faces: the same face-local fixture as either face's chunks gives the same report.
#[test]
fn the_seam_check_passes_matching_chunks_and_finds_a_stale_ones_slot() {
    // The water seam check (owner, 2026-12-01: "create tooling to help you validate and resolve
    // the issues"): the fixture of a surface crossing a chunk's top, both chunks from one moment,
    // has no slot, in the tile and in the meshed water; with the upper chunk drawn from a moment
    // its water stood a row higher (stale), the tiles' shared corners are reported apart (the
    // meshed water's wall bridges it).
    use crate::water_seams::{compare, meshed_surface, shown_columns, tile_surface};
    let water = water();
    let world = |raised: i32| {
        move |x: i32, r: i32, z: i32| -> u16 {
            if !(2..12).contains(&z) || r < 0 {
                return 0;
            }
            let top = if x < 10 { 31 } else { 33 + raised };
            if r < 20 {
                stone()
            } else if r <= top {
                water
            } else {
                0
            }
        }
    };
    let flags = ChunkFlags {
        smooth_water: true,
        ..ChunkFlags::default()
    };
    for mirror in [false, true] {
        let y = |k: i32| if mirror { -1 - k } else { k };
        let now = world(0);
        let stale = world(1);
        let block = |w: &dyn Fn(i32, i32, i32) -> u16, k: i32| sky_block(w, k, mirror);
        // The lower tile resolved against the upper chunk's raw tile as it is now, the upper one
        // drawn from `upper` (stale: the lower one not re-resolved since the upper one changed).
        let tiles = |upper: &dyn Fn(i32, i32, i32) -> u16| {
            let lower = water_tile(&block(&now, 0), &[], mirror).unwrap();
            let above_now = water_tile(&block(&now, 1), &[], mirror).unwrap();
            let above = water_tile(&block(upper, 1), &[], mirror).unwrap();
            vec![
                tile_surface(
                    [0, y(0), 0],
                    &resolve_stacked(&lower, &[&above_now], &[]),
                    1000.0,
                ),
                tile_surface(
                    [0, y(1), 0],
                    &resolve_stacked(&above, &[], &[&lower]),
                    1000.0,
                ),
            ]
        };
        let meshed = |upper: &dyn Fn(i32, i32, i32) -> u16| {
            [(&now as &dyn Fn(i32, i32, i32) -> u16, 0), (upper, 1)]
                .iter()
                .map(|&(w, k)| {
                    let b = block(w, k);
                    let m = mesh_chunk_flags(&b, &[], mirror, [0; 3], &[], None, flags).unwrap();
                    let shown = shown_columns(water_tile(&b, &[], mirror).as_ref());
                    meshed_surface([0, y(k), 0], mirror, &m, shown)
                })
                .collect::<Vec<_>>()
        };
        // the meshed water joins at the data's 0.2 m (owner, 2026-12-02: "walls over 0.2 m"):
        // the 1 m step is a wall, whose foot meets the lower water however high the stale upper
        // chunk draws its top, so it has no slot; the tiles here slope across it (join 1000)
        let stale_meshed = compare(&meshed(&stale), 0.0);
        assert_eq!(
            stale_meshed.stacked_apart + stale_meshed.holes,
            0,
            "meshed stale, mirror {mirror}: {}",
            stale_meshed.to_json()
        );
        for (what, same, slot) in [
            (
                "tile",
                compare(&tiles(&now), 0.0),
                compare(&tiles(&stale), 0.0),
            ),
            (
                "meshed",
                compare(&meshed(&now), 0.0),
                compare(&tiles(&stale), 0.0),
            ),
        ] {
            assert!(
                same.stacked > 0,
                "{what}, mirror {mirror}: {}",
                same.to_json()
            );
            assert_eq!(
                same.stacked_apart + same.holes,
                0,
                "{what}, mirror {mirror}: {}",
                same.to_json()
            );
            assert!(
                slot.stacked_apart > 0,
                "{what}, mirror {mirror}: {}",
                slot.to_json()
            );
            assert!(
                slot.spots
                    .iter()
                    .all(|s| s.at[0] == 10 || s.at[0] == 9 || s.at[0] == 11),
                "{}",
                slot.to_json()
            );
        }
    }
}

dwell_world::both_faces!(
    fn a_tile_is_redrawn_resolved_when_the_chunk_over_it_changes(f: FaceFrame) {
        // Owner, 2026-12-02 (step 3): a tile reads its stacked neighbours' columns as they are
        // when drawn, so the chunk under one whose water changed is redrawn with it, in the same
        // call (no slot between them while one waits). The fixture of the step past the old reach,
        // the upper chunk's water then a row lower.
        let water = water();
        let mirror = f.is_b();
        let world = |top_hi: i32| {
            move |x: i32, r: i32, z: i32| -> u16 {
                if !(2..12).contains(&z) || r < 0 {
                    return 0;
                }
                let top = if x < 10 { 31 } else { top_hi };
                if r < 20 {
                    stone()
                } else if r <= top {
                    water
                } else {
                    0
                }
            }
        };
        let tile = |w: &dyn Fn(i32, i32, i32) -> u16, k: i32| {
            water_tile(&sky_block(w, k, mirror), &[], mirror).unwrap()
        };
        // face-local chunk rows 0 and 1, in world chunk coordinates
        let at = |k: i32| [0, f.chunk_y(k), 0];
        let mut stacked = StackedTiles::default();
        stacked.set(at(0), Some(tile(&world(51), 0)));
        let both = stacked.set(at(1), Some(tile(&world(51), 1)));
        let coords: Vec<[i32; 3]> = both.iter().map(|(c, _)| *c).collect();
        assert_eq!(
            coords,
            vec![at(1), at(0)],
            "the lower redrawn with the upper"
        );
        let lower = |s: &StackedTiles| s.resolved(at(0)).unwrap().levels[11 + TILE * 5];
        assert!(
            (lower(&stacked) - (51.0 + 1.0) * 0.5).abs() < 0.1,
            "{}",
            lower(&stacked)
        );
        stacked.set(at(1), Some(tile(&world(50), 1)));
        assert!(
            (lower(&stacked) - (50.0 + 1.0) * 0.5).abs() < 0.1,
            "{}",
            lower(&stacked)
        );
        // the upper chunk's tile dropped: the lower one's column is unknown again
        let gone = stacked.set(at(1), None);
        assert_eq!(gone.len(), 2);
        assert!(!wet(lower(&stacked)));
    }
);

// both-faces: the same face-local fixture as either face's chunks gives the same corners.
#[test]
fn water_on_ground_ending_at_a_chunks_top_is_wet_in_the_chunk_under_it_on_both_faces() {
    // The seam check's last stacked slots (2026-12-02): ground up to the lower chunk's top (row
    // 31) with water on it in the chunk above (row 32, its surface 16.5 m) for x >= 10, beside
    // water whose surface is in the lower chunk (rows 20–30, 15.5 m) for x < 10. The lower chunk
    // took the column for dry ground at its top; the upper saw it wet. Red before: the corners at
    // x = 10 stood at 15.5 m drawn from the lower chunk, 16.5 m from the upper.
    let water = water();
    let world = move |x: i32, r: i32, z: i32| -> u16 {
        if !(2..12).contains(&z) || r < 0 {
            return 0;
        }
        let (ground, top) = if x < 10 { (19, 30) } else { (31, 32) };
        if r <= ground {
            stone()
        } else if r <= top {
            water
        } else {
            0
        }
    };
    for mirror in [false, true] {
        let raw = [0, 1].map(|k| water_tile(&sky_block(&world, k, mirror), &[], mirror).unwrap());
        let tiles = [
            resolve_stacked(&raw[0], &[&raw[1]], &[]),
            resolve_stacked(&raw[1], &[], &[&raw[0]]),
        ];
        let corners: Vec<Vec<f32>> = (0..2)
            .map(|k| {
                let fl = floors(&tiles[k]);
                let mut hs: Vec<(usize, f32)> = (0..GRID_VERTICES)
                    .filter_map(|v| grid_vertex_grounded(&tiles[k].levels, &fl, 0.2, v, mirror))
                    .filter(|p| p[0] == 10.0 && (4.0..=9.0).contains(&p[2]))
                    .map(|p| (p[2] as usize, p[1] + k as f32 * CHUNK_M))
                    .collect();
                hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                hs.dedup();
                hs.into_iter().map(|(_, h)| h).collect()
            })
            .collect();
        assert_eq!(corners[0].len(), 6, "mirror {mirror}: {corners:?}");
        assert_eq!(corners[1].len(), 6, "mirror {mirror}: {corners:?}");
        // the lower chunk sees the column on the ground as wet, at the upper water's level (it
        // took it for dry ground at its top before), so its own corners stay at its own level:
        // a 1 m step is a wall (2026-12-02, "walls over 0.2 m"), each side at its own level
        let wet_col = tiles[0].levels[11 + TILE * 6];
        assert!(
            (wet_col - corners[1][0]).abs() < 0.1,
            "mirror {mirror}: the column on the ground {wet_col} vs {:?}",
            corners[1]
        );
        assert!(corners[0].iter().all(|&h| (h - corners[0][0]).abs() < 1e-4));
        assert!(corners[1].iter().all(|&h| (h - corners[1][0]).abs() < 1e-4));
        // and the upper column's skirt closes the wall down to the lower water's edge, or to its
        // own floor where that is higher (here its ground's top, 16 m: stone below)
        let fl = floors(&tiles[1]);
        let foot = (0..SKIRT_VERTICES)
            .filter_map(|v| skirt_vertex(&tiles[1].levels, &fl, 0.2, v))
            .filter(|p| p[0] == 10.0 && (4.0..=9.0).contains(&p[2]))
            .map(|p| p[1] + CHUNK_M)
            .fold(f32::MAX, f32::min);
        let expect = corners[0][0].max(CHUNK_M);
        assert!(
            (foot - expect).abs() < 1e-3,
            "mirror {mirror}: the wall's foot {foot}, expected {expect}"
        );
    }
}

dwell_world::both_faces!(
    /// A tile patched where the water changed (`patch_tile`) is the tile rebuilt whole: random
    /// water changes over a pool and its ring, the patch given the changed cells' columns
    /// (owner's step 1, 2026-12-02: a flood's tiles rebuilt whole were most of its main thread).
    fn a_patched_tile_is_the_tile_rebuilt_whole(f: FaceFrame) {
        let mirror = f.is_b();
        let water = water();
        let low = liquid_at_fill(water, 0.5);
        let mut cells = Vec::new();
        for z in -1..=32 {
            for x in -1..=32 {
                for y in -1..6 {
                    cells.push((x, y, z, stone()));
                }
                if (4..28).contains(&x) && (4..28).contains(&z) {
                    for y in 6..14 {
                        cells.push((x, y, z, water));
                    }
                }
            }
        }
        let mut local = voxels(&cells);
        let light = |_: [i32; 3]| dwell_world::light::OPEN;
        let block = |l: &Vec<u16>| if mirror { mirror_padded(l) } else { l.clone() };
        let mut tile = water_tile_lit(&block(&local), &light, mirror).expect("a tile");
        let mut seed = 0x2545_f491_u32;
        let mut rand = move |n: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % n as u32) as i32
        };
        for round in 0..40 {
            let mut columns = Vec::new();
            for _ in 0..1 + rand(12) {
                let (x, y, z) = (rand(34) - 1, 4 + rand(16), rand(34) - 1);
                let m = [0, water, low, stone()][rand(4) as usize];
                local[padded_index(x, y, z)] = m;
                columns.push((x + 1) as usize + TILE * (z + 1) as usize);
            }
            let whole = water_tile_lit(&block(&local), &light, mirror);
            let patched = patch_tile(&tile, &block(&local), &light, mirror, &columns);
            assert_eq!(patched, whole, "round {round}, face b {mirror}");
            if let Some(t) = whole {
                tile = t;
            }
        }
    }
);

// both-faces: the same face-local fixture on either face draws nothing in the wall's plane.
#[test]
fn water_draws_no_face_in_a_wall_standing_over_it_on_both_faces() {
    // BUGS.md #254 (owner, 2026-12-02): "we started getting z fighting on walls where water
    // touches walls." A pool (x 2..10, rows 4..=12) against a stone wall (x 10..12, up to row 20):
    // the smooth meshed water drew its edge's wall down to the water's floor in the stone's face
    // (x = 10), and the heightfield's skirt the same. Red before: 56 triangles there.
    let water = water();
    let mut cells = Vec::new();
    for z in -1..=32 {
        for x in -1..=32 {
            for y in -1..4 {
                cells.push((x, y, z, stone()));
            }
            if (10..12).contains(&x) {
                for y in 4..20 {
                    cells.push((x, y, z, stone()));
                }
            }
            if (2..10).contains(&x) && (2..30).contains(&z) {
                for y in 4..=12 {
                    cells.push((x, y, z, water));
                }
            }
        }
    }
    let local = voxels(&cells);
    for mirror in [false, true] {
        let block = if mirror {
            mirror_padded(&local)
        } else {
            local.clone()
        };
        let flags = ChunkFlags {
            smooth_water: true,
            ..ChunkFlags::default()
        };
        let m = mesh_chunk_flags(&block, &[], mirror, [0; 3], &[], None, flags).unwrap();
        let p = &m.transparent.positions;
        let in_wall = m
            .transparent
            .indices
            .chunks(3)
            .filter(|t| t.iter().all(|&i| (p[3 * i as usize] - 10.0).abs() < 1e-4))
            .count();
        assert_eq!(in_wall, 0, "meshed, mirror {mirror}");
        let tile = water_tile(&block, &[], mirror).expect("a tile");
        let fl = floors(&tile);
        // whole triangles (three vertices in a row) lying in the wall's plane
        let skirts = (0..SKIRT_VERTICES / 3)
            .filter(|t| {
                (0..3).all(|k| {
                    skirt_vertex(&tile.levels, &fl, 0.2, 3 * t + k)
                        .is_some_and(|p| (p[0] - 10.0).abs() < 1e-4)
                })
            })
            .count();
        assert_eq!(skirts, 0, "skirts, mirror {mirror}");
    }
}

// both-faces: the same face-local fixture on either face draws the same corners.
#[test]
fn a_step_over_the_join_is_a_wall_not_a_sheet_on_both_faces() {
    // Owner, 2026-12-02 ("Yes, walls over 0.2 m"): a grid corner shared by four columns took
    // the highest water, so a low column beside one 5 m higher stretched two corners up to it, a
    // tall see-through sheet (most of a flood's GPU worst frames). Each column now keeps corners
    // within the join of its own level; the step between is the higher column's skirt, down to
    // the lower water. Red before: the low pool's corners at x = 10 stood at the lake's level.
    let water = water();
    let mut cells = Vec::new();
    for z in -1..=32 {
        for x in -1..=32 {
            for y in -1..4 {
                cells.push((x, y, z, stone()));
            }
            if (2..10).contains(&x) && (2..20).contains(&z) {
                // the lake: its floor at row 4, water to row 15
                for y in 4..=15 {
                    cells.push((x, y, z, water));
                }
            }
            if (10..20).contains(&x) && (2..20).contains(&z) {
                // the pool beside it, 5 m lower: water to row 5
                for y in 4..=5 {
                    cells.push((x, y, z, water));
                }
            }
        }
    }
    let local = voxels(&cells);
    for mirror in [false, true] {
        let block = if mirror {
            mirror_padded(&local)
        } else {
            local.clone()
        };
        let tile = water_tile(&block, &[], mirror).expect("a tile");
        let fl = floors(&tile);
        let pool = tile.levels[11 + TILE * 6];
        let lake = tile.levels[9 + TILE * 6];
        assert!(lake - pool > 4.0, "a 5 m step: {lake} over {pool}");
        let pool_corners: Vec<f32> = (0..GRID_VERTICES)
            .filter(|v| (v / COLUMN_VERTICES) % COLUMNS == 10)
            .filter_map(|v| grid_vertex_grounded(&tile.levels, &fl, 0.2, v, mirror))
            // the pool's ends slope down to the dry ground beside them: its middle rows
            .filter(|p| (4.0..=16.0).contains(&p[2]))
            .map(|p| p[1])
            .collect();
        assert!(!pool_corners.is_empty());
        assert!(
            pool_corners.iter().all(|&h| (h - pool).abs() < 0.2 + 1e-4),
            "mirror {mirror}: the pool's corners {:?} stay at its level {pool}",
            pool_corners.iter().fold(f32::MIN, |a, &b| a.max(b))
        );
        // the lake's skirt toward the pool reaches down to the pool's surface
        let foot = (0..SKIRT_VERTICES)
            .filter_map(|v| skirt_vertex(&tile.levels, &fl, 0.2, v))
            .filter(|p| p[0] == 10.0 && (4.0..=17.0).contains(&p[2]))
            .map(|p| p[1])
            .fold(f32::MAX, f32::min);
        assert!(
            (foot - pool).abs() < 0.2 + 1e-4,
            "mirror {mirror}: the wall's foot {foot}, pool {pool}"
        );
    }
}

// both-faces: corner_for takes face-local levels, the same numbers on either face.
#[test]
fn columns_within_the_join_draw_their_shared_corner_alike() {
    // Owner, 2026-12-02 ("Yes, walls over 0.2 m"): each column took the mean of the columns within
    // the join of its own level, so two columns 0.15 m apart, one also within 0.2 m of a third and
    // the other not, drew their shared corner at different heights: a crack in a gentle slope with
    // no skirt to close it (the seam check's 185 side corners apart, worst 0.25 m). Columns now
    // join in chains within the join, so every column of a chain draws the corner alike. Red
    // before: 5.075 vs 5.1875.
    let join: f32 = 0.2;
    let grounds = [f32::MIN; 4];
    for cols in [
        [5.0f32, 5.15, 5.3, 5.3],
        [5.0, 5.15, 5.3, 9.0],
        [1.0, 1.1, 1.25, 1.4],
        [2.0, 2.1, 6.0, 6.15],
    ] {
        for a in 0..4 {
            for b in 0..4 {
                if (cols[a] - cols[b]).abs() <= join {
                    let ca = corner_for(cols, grounds, cols[a], join);
                    let cb = corner_for(cols, grounds, cols[b], join);
                    assert!(
                        (ca - cb).abs() < 1e-6,
                        "{cols:?}: column {a} draws {ca}, column {b} {cb}"
                    );
                }
            }
        }
    }
    // a step past the join between chains is still a wall: each side keeps its own level
    let cols = [2.0f32, 2.1, 6.0, 6.15];
    assert!(corner_for(cols, grounds, 2.0, join) < 2.2);
    assert!(corner_for(cols, grounds, 6.0, join) > 5.9);
}
