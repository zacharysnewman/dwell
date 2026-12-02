//! Dwell's meshers (ARCHITECTURE.md §5, §6.1, §6.6), ported from the TypeScript client
//! (`client/src/mesh/mesher.ts`, `lodMesher.ts`; ADR 0028, Phase 24e). Pure data: no threads,
//! clocks, I/O or GPU, so the same code runs in the meshing workers, natively and in tests, and
//! builds for `wasm32-unknown-unknown`.
//!
//! Blocks are looked up in the generated registry (`dwell-blocks`) by state id, and the mesher only
//! ever names one block itself (`dwell:water`, for flooded cells), by name.
//!
//! # Chunk meshes ([`mesh_chunk`])
//!
//! Input: a chunk's voxels with a one-voxel apron, [`PADDED_VOLUME`] state ids in
//! [`padded_index`] order (x fastest, then z, then y). Output: [`ChunkMeshes`], an opaque and a
//! transparent [`MeshArrays`], positions chunk-local in blocks (0..32). Per vertex, in separate
//! tightly packed `f32` streams:
//!
//! | stream      | floats | meaning                                                             |
//! |-------------|--------|---------------------------------------------------------------------|
//! | `positions` | 3      | x, y, z (chunk-local blocks)                                         |
//! | `normals`   | 3      | unit normal                                                         |
//! | `colors`    | 3      | face tint × flat colour (sRGB 0–1; white on textured faces)          |
//! | `uvs`       | 2      | texture coordinates in blocks (the shader repeats the tile per unit) |
//! | `tiles`     | 4      | atlas rectangle: u0, v0, width, height ([`tile_rect`])              |
//!
//! The transparent mesh adds `fluids` (1 per vertex): the id of the fluid whose look the face is
//! drawn with (an index into the registry's fluid table, `dwell_blocks::FLUIDS`), or [`NO_FLUID`]
//! for a see-through face that is no fluid's; the opaque mesh leaves it empty.
//!
//! `indices` (`u32`) are triangles, counter-clockwise seen from the side the normal points to.
//! Merged faces are quads of 4 vertices and 6 indices (0 1 2, 0 2 3 for a +axis face, 0 2 1,
//! 0 3 2 for −axis); shaped polygons are fans. The chunk shader samples
//! `tile.xy + fract(uv) × tile.zw` in the atlas of [`build_atlas`].
//!
//! # LOD meshes ([`mesh_section`])
//!
//! Input: a section's 34³ cells (its 32³ and an apron, `dwell_world::lod::cell_index` order) and
//! optional per-column surface data ([`MeshSectionOptions`]). Output: [`SectionMeshes`], each a
//! [`FlatMesh`] with `positions` (3), `normals` (3) and `colors` (3, **linear** light: face tint ×
//! the material's average texture colour) per vertex and `u32` triangle indices, positions in
//! cells (0..32); the `water` mesh adds `fluids` (1 per vertex, as the chunks' transparent mesh). `skirts[f]` holds the border faces the apron hides on face `f` (0 +X, 1 −X, 2 +Y,
//! 3 −Y, 4 +Z, 5 −Z), shown when the neighbour there is not drawn at the same level.

mod carve;
#[cfg(test)]
mod coplanar_tests;
mod flood;
#[cfg(test)]
mod flood_tests;
pub mod heightfield;
mod lod_mesher;
mod lod_trees;
pub mod water_seams;

/// A tree's leaf face in a chunk's cutout mesh carries this as its `plants` fade start and end
/// (a plant's are ≥ 0): the shader fades it out by the frame's far trees hand-over instead of a
/// fixed distance, the impostors taking over (docs/proposals/TREE_IMPOSTORS.md §5).
pub const TREE_LEAF_FADE: f32 = -1.0;

/// A tree leaf face's fade tree in its `plants` fade start (the third value; BUGS.md #197): its
/// anchor's column from the chunk's origin (`rel`, x and z cells, each within −128..127) packed as
/// a whole number (`(x + 128) × 256 + z + 128`), exact in an f32; the shader looks the tree's state
/// up there. [`unpack_tree_owner`] is its inverse (the WGSL `tree_owner_at`'s twin).
pub fn pack_tree_owner(rel: [i32; 2]) -> f32 {
    let q = |v: i32| (v.clamp(-128, 127) + 128) as u32;
    (q(rel[0]) * 256 + q(rel[1])) as f32
}

/// [`pack_tree_owner`]'s inverse: the anchor's column from the chunk's origin.
pub fn unpack_tree_owner(v: f32) -> [i32; 2] {
    let k = v as u32;
    [(k / 256) as i32 - 128, (k % 256) as i32 - 128]
}
mod mesher;
mod sky;
mod style;
mod textures;

pub use dwell_look::{Rgb, face_tint, normal_tint};
pub use lod_mesher::{
    FlatMesh, MeshSectionOptions, SKIRT_SINK, SURFACE_STEPS, SURFACE_STRIDE, SectionMeshes,
    lod_color, mesh_section, mesh_section_tinted, mesh_section_trees, mirror_rows, section_bytes,
};
pub use lod_trees::{has_leaves, has_tree_cells};
pub use mesher::relief;
pub use mesher::{
    ChunkFlags, ChunkMeshes, FACING_GROUPS, FACING_OTHER, GroundJob, MeshArrays, PAD,
    PADDED_VOLUME, SECOND_QUAD_U, Trees, face_covered, facing_mask, facing_mask_toward,
    facing_ranges, ground_scatter, group_by_facing, look_mesh, look_swatch, mesh_chunk,
    mesh_chunk_at, mesh_chunk_claimed, mesh_chunk_cut, mesh_chunk_damaged, mesh_chunk_flags,
    mesh_chunk_ground, mesh_chunk_lit, mesh_chunk_trees, mirror_padded, padded_index, plant_kept,
    second_quads_from, tree_leaf_ranges, tree_leaves_from, tree_log_ranges, tree_logs_range,
};
/// The `fluids` stream's value for a see-through face that is not a fluid's.
pub const NO_FLUID: f32 = 255.0;
/// A fluid vertex's value spans this per shore mask step: the value is the fluid id plus
/// `SHORE_SPAN` × its water top's shore mask (the mesher's `shore_mask`, WATER_RENDERING.md §21).
pub const SHORE_SPAN: f32 = 256.0;
/// A fluid vertex's value for fluid id `fluid` and shore mask `shore` (0..256).
pub fn fluid_with_shore(fluid: f32, shore: u32) -> f32 {
    fluid + SHORE_SPAN * shore as f32
}
/// A fluid vertex value's fluid id.
pub fn fluid_id(v: f32) -> f32 {
    v % SHORE_SPAN
}
/// A fluid vertex value's shore mask.
pub fn shore_of(v: f32) -> u32 {
    (v / SHORE_SPAN) as u32
}

pub use textures::{
    ATLAS_CELLS, ATLAS_SIZE, ATLAS_TILES, CELL, GUTTER, MISSING_TILE, PAINTERLY_TILE,
    PAINTERLY_TILES, TILE, TILE_ORDER, TileRect, average_tile_color, build_atlas, half_swatch,
    has_tile, linear_to_srgb_byte, srgb_to_linear, swatch, texel_of, tile_emissive,
    tile_glow_entry, tile_grids, tile_has_alpha, tile_molten, tile_rect,
};

/// Whether state `id` is drawn with the fallback look (the magenta and black checker, ADR 0038):
/// its look or textures are not this build's (a state synced from a server).
pub fn uses_fallback_look(id: dwell_blocks::StateId) -> bool {
    style::material_style(id)
        .textures
        .is_some_and(|t| t.top == MISSING_TILE)
}

#[cfg(test)]
mod fallback_tests {
    use super::*;
    use dwell_blocks::{FLUIDS, STATES};

    #[test]
    fn every_build_state_draws_with_its_own_look() {
        for (i, s) in STATES.iter().enumerate() {
            assert!(style::drawable(s, &FLUIDS), "{}", s.name);
            assert!(
                !uses_fallback_look(i as dwell_blocks::StateId),
                "{}",
                s.name
            );
        }
    }

    /// Every texture tile a state asks for (its faces', its `sideUnder` skirts' and its log
    /// heart's) that the atlas layout lacks, as (state, tile).
    fn tiles_missing_from_atlas(
        states: &[dwell_blocks::StateInfo],
    ) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        for s in states {
            let mut asks: Vec<&'static str> = Vec::new();
            if let Some(t) = s.textures {
                asks.extend([t.top, t.side, t.bottom]);
            }
            asks.extend(s.side_under.iter().map(|r| r.side));
            asks.extend(s.cross_section.and_then(|c| c.heart));
            for tile in asks {
                if !has_tile(tile) && !out.contains(&(s.name, tile)) {
                    out.push((s.name, tile));
                }
            }
        }
        out
    }

    /// BUGS.md #133: 0.59.0 baked `redSand` but the hand-kept atlas layout lacked it, so every red
    /// sand cell and its ramps drew as the checker. Every tile any block (and its ramp family) asks
    /// for is in the layout.
    #[test]
    fn every_tile_a_block_asks_for_is_in_the_atlas_layout() {
        assert_eq!(tiles_missing_from_atlas(&STATES), []);
        for name in ["dwell:red_sand", "dwell:red_sand_ramp"] {
            let states = STATES
                .iter()
                .filter(|s| s.name.split('[').next() == Some(name));
            assert!(states.clone().count() > 0, "{name}");
            for s in states {
                assert_eq!(s.textures.map(|t| t.top), Some("redSand"), "{}", s.name);
                assert!(style::drawable(s, &FLUIDS), "{}", s.name);
            }
        }
    }

    /// The guard catches a block by data alone: the fixture's `test:glow`
    /// (`shared/blocks/fixtures/test.json`) asks for `testGlow`, a tile the set doesn't paint.
    #[test]
    fn a_fixture_block_with_an_unpainted_tile_fails_the_atlas_guard() {
        let missing = tiles_missing_from_atlas(&dwell_blocks::fixture::STATES);
        assert!(!missing.is_empty());
        assert!(
            missing
                .iter()
                .all(|(s, t)| s.starts_with("test:glow") && *t == "testGlow"),
            "{missing:?}"
        );
    }

    #[test]
    fn a_state_this_build_cannot_draw_gets_the_checker_on_its_own_shape() {
        let stone = *dwell_blocks::info(dwell_blocks::require("dwell:stone"));
        let mut unknown_tile = stone;
        unknown_tile.textures = Some(dwell_blocks::Textures {
            top: "modTile",
            side: "stone",
            bottom: "stone",
        });
        let mut unknown_look = stone;
        unknown_look.look = "mod:fancy";
        let mut fluid_without = stone;
        fluid_without.look = "fluid";
        fluid_without.fluid = None;
        for s in [unknown_tile, unknown_look, fluid_without] {
            assert!(!style::drawable(&s, &FLUIDS));
            let st = style::style_of(&s, &FLUIDS);
            assert_eq!(st.textures.map(|t| t.side), Some(MISSING_TILE));
            assert_eq!(st.shape, usize::from(stone.shape_index));
        }
        // A mod block reusing this build's look and tiles draws with them.
        assert!(style::drawable(&stone, &FLUIDS));
        assert!(has_tile(MISSING_TILE) && TILE_ORDER.contains(&MISSING_TILE));
    }
}

/// JavaScript's `Math.round`: the nearest integer, ties toward +∞ (Rust's `round` ties away from
/// zero, which differs for negative halves).
pub(crate) fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// A mesher's input had the wrong number of voxels or cells (the TS meshers throw a RangeError).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LengthError {
    pub expected: usize,
    pub got: usize,
}

impl std::fmt::Display for LengthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "expected {} entries, got {}", self.expected, self.got)
    }
}

impl std::error::Error for LengthError {}
