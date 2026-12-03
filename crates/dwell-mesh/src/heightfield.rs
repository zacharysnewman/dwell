//! The water's surface as a heightfield (proposals/WATER_GPU_SURFACE.md §3, step C6a): each near
//! water chunk is a tile of levels, filled from the eighths a client already has (no message), on
//! one shared grid mesh whose vertex shader (`dwell-client` `render/heightfield.rs`) reads them. A
//! water change rewrites the tile, not the chunk's mesh, once the chunk mesher leaves the liquid's
//! tops to it ([`crate::ChunkFlags`]`::water_tops`).
//!
//! Heights are face-local (+y up from the chunk's face-local floor, BIFACIAL_WORLD.md §11), so a
//! face-B chunk's tile matches its face-A twin's and the shader crosses into the world through
//! `face_y`.

use crate::mesher::{Kinds, PAD, outside_columns, water_levels_with};
use dwell_world::light::OPEN;

/// A tile's side in texels: the chunk's columns and a one-column apron (neighbours' edges), so
/// corners on a chunk's border are shared with its neighbour's tile.
pub const TILE: usize = PAD;
/// A tile's levels (`TILE` × `TILE`, x fastest, then z).
pub type Levels = Vec<f32>;
/// The level of a column with no surface in the chunk (far below any chunk-local height; the
/// shader tests `< DRY / 2`).
pub const DRY: f32 = -1.0e4;
/// The grid's columns per side (a chunk's).
pub const COLUMNS: usize = TILE - 2;
/// The grid's corners per side.
pub const CORNERS: usize = COLUMNS + 1;

/// The chunk's surface levels from its padded voxels ([`crate::padded_index`] order), face-local
/// (`mirror` for face B).
pub fn water_levels(padded: &[u16], mirror: bool) -> Levels {
    water_levels_with(Kinds::build(), padded, &[], &|_| OPEN, mirror).0
}

/// Packed light `light` (the mesher's padded layout, world-oriented; empty: open sky) as the
/// lookup a tile's build takes: chunk-local world-oriented cell (−1..=32 per axis) → packed light.
pub fn padded_light_at(light: &[u8]) -> impl Fn([i32; 3]) -> u8 + '_ {
    move |[x, y, z]: [i32; 3]| {
        let inside = [x, y, z]
            .iter()
            .all(|&a| (-1..=PAD as i32 - 2).contains(&a));
        if light.len() < crate::PADDED_VOLUME || !inside {
            return OPEN;
        }
        light[crate::padded_index(x, y, z)]
    }
}

/// A flood light (sky, block as shares of 15; the meshes' `light` stream) packed into one float:
/// sky × 16 + block, whole levels.
pub fn pack_light(l: [f32; 2]) -> f32 {
    (l[0] * 15.0).round() * 16.0 + (l[1] * 15.0).round()
}

/// A tile texel's second channel: the column's packed light ([`pack_light`], under
/// [`LIGHT_SPAN`]) plus [`LIGHT_SPAN`] × the face-local cell row of its water's floor (the run of
/// the same water under its surface, in the chunk): the skirts' bottom.
pub fn pack_column(l: [f32; 2], floor_cell: i32) -> f32 {
    pack_light(l) + LIGHT_SPAN * floor_cell as f32
}
/// The packed light's span in a texel's second channel ([`pack_column`]).
pub const LIGHT_SPAN: f32 = 256.0;
/// A texel's packed light ([`pack_light`]) from its second channel.
pub fn column_light(packed: f32) -> f32 {
    packed - LIGHT_SPAN * (packed / LIGHT_SPAN).floor()
}
/// A texel's water floor, face-local metres, from its second channel.
pub fn column_floor(packed: f32) -> f32 {
    (packed / LIGHT_SPAN).floor() * dwell_world::CELL_H as f32
}

/// A chunk's surface tile as the client's renderer takes it with the chunk's meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterTile {
    /// [`TILE`]² face-local levels ([`water_levels`]).
    pub levels: Levels,
    /// Each column's flood light at its surface ([`pack_light`]; open sky where dry).
    pub lights: Vec<f32>,
    /// The fluid drawn (its id in the registry's fluid table, as the meshes' `fluids` stream):
    /// the first wet column's in the chunk. A chunk holds one water today.
    pub fluid: f32,
    /// A face-B chunk (its tile face-local; the shader mirrors it back).
    pub face_b: bool,
}

/// Chunk `block`'s tile with its flood light (`light`: the mesh job's; empty: open sky), as the
/// mesher makes it; none where no column inside the chunk is wet. `block` is its padded block or
/// its sky volume (`dwell_world::SKY_VOLUME`: the columns' water over and under the chunk is
/// read, so the corners at its top and floor match the next chunk's). The client's re-mesh skip:
/// a chunk whose only changes are its water's levels gets its tile from this, not a mesh job.
pub fn water_tile(block: &[u16], light: &[u8], mirror: bool) -> Option<WaterTile> {
    water_tile_lit(block, &padded_light_at(light), mirror)
}

/// [`water_tile`] with its light read as needed (`light`: chunk-local world-oriented cell, −1..=32
/// per axis → packed light, as the padded light holds it): the cell over each column's surface,
/// not a copy of the chunk's 34³ (the streamer reads them from the world's light map).
pub fn water_tile_lit(
    block: &[u16],
    light: &dyn Fn([i32; 3]) -> u8,
    mirror: bool,
) -> Option<WaterTile> {
    let kinds = crate::mesher::Kinds::build();
    let inner = crate::mesher::inner_of(block);
    tile_with(
        kinds,
        &inner,
        &outside_columns(kinds, &inner, mirror),
        light,
        mirror,
    )
}

/// `base` (this chunk's raw tile as last built) with only the padded columns `columns` (index
/// x + 1 + [`TILE`] × (z + 1), x and z chunk-local −1..=32) rebuilt from `block` and `light`, as
/// [`water_tile_lit`] builds them: a water change redraws the columns it touched, not the 34²
/// (owner's step 1, 2026-12-02: a flood rewrites ~90 tiles a frame, most for an edge column).
/// The result is what a whole rebuild gives, but for its fluid, kept from `base` while it has one.
pub fn patch_tile(
    base: &WaterTile,
    block: &[u16],
    light: &dyn Fn([i32; 3]) -> u8,
    mirror: bool,
    columns: &[usize],
) -> Option<WaterTile> {
    let kinds = crate::mesher::Kinds::build();
    let inner = crate::mesher::inner_of(block);
    let mut mask = vec![false; TILE * TILE];
    for &c in columns {
        if let Some(m) = mask.get_mut(c) {
            *m = true;
        }
    }
    let outside = crate::mesher::outside_columns_in(kinds, &inner, mirror, Some(&mask));
    let (levels, lights, fluid) =
        crate::mesher::water_levels_in(kinds, &inner, &outside, light, mirror, Some((&mask, base)));
    // as a whole build: a fluid only while a column in the chunk shows its surface
    let shows = (1..=COLUMNS).any(|z| (1..=COLUMNS).any(|x| drawn(levels[x + TILE * z])));
    let fluid = if shows { fluid } else { crate::NO_FLUID };
    tile_from(levels, lights, fluid, mirror)
}

/// A level marking a column whose water runs on over the chunk's top ([`resolve_stacked`] reads
/// its surface in the chunk above's tile); dry to the shader if left.
pub const LOOK_UP: f32 = -2.0e4;
/// A level marking a column open through the chunk ([`resolve_stacked`] reads its water or ground
/// in the chunk below's tile); dry to the shader if left.
pub const LOOK_DOWN: f32 = -3.0e4;
/// A floor row marking a dry column whose ground runs on over the chunk's top
/// ([`resolve_stacked`] reads its top in the chunk above's tile).
pub const GROUND_UP_CELL: i32 = 8192;

/// The chunks' raw tiles (as [`water_tile`] and the mesh jobs make them), kept so each tile is
/// drawn resolved against its face-local stacked neighbours' as they are now
/// ([`resolve_stacked`]). The renderer's bookkeeping, kept here to be tested without a GPU.
#[derive(Default)]
pub struct StackedTiles {
    raw: std::collections::HashMap<[i32; 3], WaterTile>,
}

impl StackedTiles {
    /// The chunk face-locally `d` chunks over `coord` (world chunk coordinates).
    fn stacked(coord: [i32; 3], d: i32) -> [i32; 3] {
        let f = dwell_world::FaceFrame::at_chunk_y(coord[1]);
        [coord[0], f.chunk_y(f.chunk_y(coord[1]) + d), coord[2]]
    }

    /// The tiles stacked over (`dir` 1) or under (−1) `coord`, nearest first, up to the first
    /// chunk with none ([`MAX_HOPS`] at most).
    fn chain(&self, coord: [i32; 3], dir: i32) -> Vec<[i32; 3]> {
        (1..=MAX_HOPS as i32)
            .map(|d| Self::stacked(coord, d * dir))
            .take_while(|c| self.raw.contains_key(c))
            .collect()
    }

    /// Chunk `coord`'s raw tile set (none: dropped): the tiles to draw now, resolved, for it and
    /// for the stacked chunks over and under it that read its columns (each chain of tiles
    /// within [`MAX_HOPS`]); none for a chunk whose tile is gone.
    pub fn set(
        &mut self,
        coord: [i32; 3],
        tile: Option<WaterTile>,
    ) -> Vec<([i32; 3], Option<WaterTile>)> {
        let mut out = Vec::with_capacity(3);
        match tile {
            Some(t) => {
                self.raw.insert(coord, t);
                out.push((coord, self.resolved(coord)));
            }
            None => {
                if self.raw.remove(&coord).is_some() {
                    out.push((coord, None));
                }
            }
        }
        for dir in [1, -1] {
            for c in self.chain(coord, dir) {
                out.push((c, self.resolved(c)));
            }
        }
        out
    }

    /// Chunk `coord`'s tile resolved against its stacked neighbours' raw tiles, if it has one.
    pub fn resolved(&self, coord: [i32; 3]) -> Option<WaterTile> {
        let raw = self.raw.get(&coord)?;
        let tiles = |dir| -> Vec<&WaterTile> {
            self.chain(coord, dir)
                .iter()
                .map(|c| &self.raw[c])
                .collect()
        };
        Some(resolve_stacked(raw, &tiles(1), &tiles(-1)))
    }

    /// Chunk `coord`'s raw tile, as set (the seam check's column probe).
    pub fn raw(&self, coord: [i32; 3]) -> Option<&WaterTile> {
        self.raw.get(&coord)
    }

    /// Forgets every tile.
    pub fn clear(&mut self) {
        self.raw.clear();
    }
}

/// A marked column's level and floor row in a tile (`water_levels_with`).
pub(crate) fn stacked_marker(toward: crate::mesher::Toward) -> (f32, i32) {
    use crate::mesher::{Toward, UNKNOWN_GROUND_CELL};
    match toward {
        Toward::WaterUp => (LOOK_UP, UNKNOWN_GROUND_CELL),
        Toward::Down => (LOOK_DOWN, UNKNOWN_GROUND_CELL),
        Toward::GroundUp => (DRY, GROUND_UP_CELL),
    }
}

/// How many stacked chunks a marked column reads through at most ([`resolve_stacked`]): 64 m.
pub const MAX_HOPS: usize = 4;

/// Tile `raw` (as [`water_tile`] makes it, from the padded chunk) with its marked columns read
/// from the face-local stacked chunks' raw tiles, `ups` (the chunk over it first) and `downs`
/// (the chunk under it first), each list ending at the first chunk with no tile — the owner's
/// "Read neighbour's tile" (2026-12-02): the corners at a chunk's top and floor are made from the
/// same levels in both chunks at the moment they are drawn. A column marked again in the next
/// chunk (water deeper than a chunk) reads on, up to [`MAX_HOPS`]; one that ends unknown (no tile
/// there, or covered water) stays unknown. The tile the renderer uploads and the shader reads.
pub fn resolve_stacked(raw: &WaterTile, ups: &[&WaterTile], downs: &[&WaterTile]) -> WaterTile {
    use crate::mesher::{N, UNKNOWN_GROUND_CELL};
    let mut out = raw.clone();
    let floor_cell = |packed: f32| (packed / LIGHT_SPAN).floor() as i32;
    let unknown = |packed: f32| column_light(packed) + LIGHT_SPAN * UNKNOWN_GROUND_CELL as f32;
    let with_floor = |packed: f32, cell: i32| column_light(packed) + LIGHT_SPAN * cell as f32;
    // a real ground row in a raw tile (a dry column, not a marker, not unknown)
    let real_ground = |t: &WaterTile, at: usize| {
        t.levels[at] == DRY && floor_cell(t.lights[at]) < UNKNOWN_GROUND_CELL
    };
    for at in 0..raw.levels.len() {
        let (h, packed) = (raw.levels[at], raw.lights[at]);
        let up_marked = h == LOOK_UP || (h == DRY && floor_cell(packed) == GROUND_UP_CELL);
        if !up_marked && h != LOOK_DOWN {
            continue;
        }
        out.levels[at] = DRY;
        out.lights[at] = unknown(packed);
        if up_marked {
            // its water or ground runs on up: the first chunk over it that holds its top
            for (k, t) in ups.iter().take(MAX_HOPS).enumerate() {
                let rise = (k + 1) as f32 * CHUNK_M;
                let (th, tp) = (t.levels[at], t.lights[at]);
                if wet(th) {
                    out.levels[at] = th + rise;
                    break;
                }
                if th == LOOK_UP || (th == DRY && floor_cell(tp) == GROUND_UP_CELL) {
                    continue;
                }
                if h != LOOK_UP && real_ground(t, at) {
                    out.lights[at] = with_floor(packed, floor_cell(tp) + N * (k as i32 + 1));
                }
                break;
            }
        } else {
            // open through the chunk: the first chunk under it that holds its water or ground
            for (k, t) in downs.iter().take(MAX_HOPS).enumerate() {
                let drop = (k + 1) as f32 * CHUNK_M;
                let (th, tp) = (t.levels[at], t.lights[at]);
                if wet(th) {
                    out.levels[at] = th - drop;
                    break;
                }
                if th == LOOK_DOWN {
                    continue;
                }
                if real_ground(t, at) {
                    out.lights[at] = with_floor(packed, floor_cell(tp) - N * (k as i32 + 1));
                }
                break;
            }
        }
    }
    out
}

/// Chunk `padded`'s tile over `kinds`; none where no column inside the chunk is wet.
pub(crate) fn tile_with(
    kinds: &Kinds,
    padded: &[u16],
    outside: &[crate::mesher::Outside],
    light: &dyn Fn([i32; 3]) -> u8,
    mirror: bool,
) -> Option<WaterTile> {
    let (levels, lights, fluid) = water_levels_with(kinds, padded, outside, light, mirror);
    tile_from(levels, lights, fluid, mirror)
}

/// A tile from its built levels, lights and fluid; none where it holds no water at all.
fn tile_from(levels: Levels, lights: Vec<f32>, fluid: f32, mirror: bool) -> Option<WaterTile> {
    // A chunk whose columns hold water but no surface it draws (water only in its padded ring,
    // a neighbour's edge column; whole water, under a deep surface) keeps a tile too, drawing
    // nothing ([`crate::NO_FLUID`]): the chunks under and over it read those columns there
    // ([`resolve_stacked`]).
    let holds_water = levels.iter().any(|&h| wet(h) || h == LOOK_UP);
    (fluid != crate::NO_FLUID || holds_water).then_some(WaterTile {
        levels,
        lights,
        fluid,
        face_b: mirror,
    })
}

/// The shared grid's indices for both faces: [`grid_indices`] (face A), then the same
/// triangles re-wound (face B: the mirrored grid's up side is −y), each `COLUMNS² × 6` long.
pub fn grid_indices_both() -> Vec<u32> {
    let a = grid_indices();
    let b: Vec<u32> = a.chunks_exact(3).flat_map(|t| [t[0], t[2], t[1]]).collect();
    [a, b].concat()
}

/// Whether column level `h` is wet (its surface in the chunk, or over or under it: [`drawn`]).
pub fn wet(h: f32) -> bool {
    h > DRY / 2.0
}

/// A chunk's height in face-local metres: a column's level in `(0, CHUNK_M]` is its surface in
/// the chunk.
pub const CHUNK_M: f32 = (crate::mesher::N as f64 * dwell_world::CELL_H) as f32;

/// Whether column level `h` is a surface this chunk draws: wet, and in the chunk (a level over
/// its top or under its floor is the next chunk's, kept so the corners round it match).
pub fn drawn(h: f32) -> bool {
    wet(h) && h > 0.0 && h <= CHUNK_M
}

/// A grid corner's height from the four columns around it: the mean of the wet ones within
/// `join_m` of the highest (the lower ones are a real drop, C6b's skirts); `DRY` if none is wet.
pub fn corner_height(columns: [f32; 4], join_m: f32) -> f32 {
    let top = columns
        .iter()
        .copied()
        .filter(|h| wet(*h))
        .fold(DRY, f32::max);
    if !wet(top) {
        return DRY;
    }
    let (sum, n) = columns
        .iter()
        .filter(|h| wet(**h) && top - **h <= join_m)
        .fold((0.0, 0.0), |(s, n), h| (s + h, n + 1.0));
    sum / n
}

/// A corner's height as column `own` (its level) draws it: the mean of the wet columns round it
/// joined to `own` ([`join_group`]: chained in steps within `join_m`, its own among them), so a step bigger than that is no slope but a
/// wall: each side keeps its own level and the skirt draws the wall between (owner, 2026-12-02:
/// "Yes, walls over 0.2 m"; a corner shared across a big step stretched the lower column up to
/// the higher water in tall see-through sheets). Where a dry column round it has its ground below
/// the group's top, the corner is that ground (the highest such): the edge slopes down to meet it ("Slope
/// down to the ground", 2026-12-01). [`DRY`] for a dry `own`.
pub fn corner_for(columns: [f32; 4], grounds: [f32; 4], own: f32, join_m: f32) -> f32 {
    if !wet(own) {
        return DRY;
    }
    let (lo, hi) = join_group(columns, own, join_m);
    let low = (0..4)
        .filter(|&k| !wet(columns[k]) && grounds[k] < hi)
        .map(|k| grounds[k])
        .fold(f32::MIN, f32::max);
    if low > f32::MIN {
        return low;
    }
    let (sum, n) = columns
        .iter()
        .filter(|h| wet(**h) && **h >= lo && **h <= hi)
        .fold((0.0, 0.0), |(s, n), h| (s + h, n + 1.0));
    if n > 0.0 { sum / n } else { own }
}

/// The span of the wet columns round a corner joined to `own`: those reached from it in steps of
/// at most `join_m` (a chain, so every column in it draws the corner alike and two columns within
/// `join_m` of each other never part: no crack between them; a step past `join_m` between groups
/// is the skirt's wall).
pub fn join_group(columns: [f32; 4], own: f32, join_m: f32) -> (f32, f32) {
    let (mut lo, mut hi) = (own, own);
    for _ in 0..3 {
        for h in columns.iter().copied().filter(|h| wet(*h)) {
            if h >= lo - join_m && h <= hi + join_m {
                lo = lo.min(h);
                hi = hi.max(h);
            }
        }
    }
    (lo, hi)
}

/// [`corner_height`] meeting the ground: where a dry column round the corner has its ground
/// (`grounds`, face-local metres; [`column_floor`] of a dry texel; the chunk's floor, 0, where nothing in it is solid) below the water there, the
/// corner is that ground (the highest such), so the water's edge slopes down to meet lower dry
/// ground (owner, 2026-12-01: "Slope down to the ground"); a higher bank leaves it level.
pub fn corner_height_grounded(columns: [f32; 4], grounds: [f32; 4], join_m: f32) -> f32 {
    let h = corner_height(columns, join_m);
    if !wet(h) {
        return h;
    }
    let top = columns
        .iter()
        .copied()
        .filter(|v| wet(*v))
        .fold(DRY, f32::max);
    let low = (0..4)
        .filter(|&k| !wet(columns[k]) && grounds[k] < top)
        .map(|k| grounds[k])
        .fold(f32::MIN, f32::max);
    if low > f32::MIN { low } else { h }
}

/// The heights of a tile's [`CORNERS`]² grid corners (x fastest): corner (i, j) lies between
/// columns i − 1 and i (chunk-local), so its four columns are tile texels (i, j) to (i + 1, j + 1).
/// The vertex shader computes the same (`render/heightfield.rs`); this is its reference.
pub fn corner_heights(levels: &[f32], join_m: f32) -> Vec<f32> {
    let l = |x: usize, z: usize| levels[x + TILE * z];
    let mut out = Vec::with_capacity(CORNERS * CORNERS);
    for j in 0..CORNERS {
        for i in 0..CORNERS {
            out.push(corner_height(
                [l(i, j), l(i + 1, j), l(i, j + 1), l(i + 1, j + 1)],
                join_m,
            ));
        }
    }
    out
}

/// The shared grid mesh's triangles over [`CORNERS`]² corners (corner `i + CORNERS × j`),
/// counter-clockwise seen from face-local up, two per column. A column's triangles collapse in the
/// shader when it is dry.
pub fn grid_indices() -> Vec<u32> {
    let c = CORNERS as u32;
    let mut out = Vec::with_capacity(COLUMNS * COLUMNS * 6);
    for j in 0..COLUMNS as u32 {
        for i in 0..COLUMNS as u32 {
            let a = i + c * j;
            let (b, d, e) = (a + 1, a + c, a + c + 1);
            // Seen from +y with x right and z toward the viewer: a → d → e, a → e → b.
            out.extend_from_slice(&[a, d, e, a, e, b]);
        }
    }
    out
}

/// The client's atlas of tiles: one slot per near water chunk, its levels kept so an unchanged
/// rewrite uploads nothing. Keys are the caller's (chunk coordinates).
#[derive(Debug, Default)]
pub struct HeightAtlas<K: std::hash::Hash + Eq + Copy> {
    slots: std::collections::HashMap<K, (usize, Levels)>,
    free: Vec<usize>,
    next: usize,
    dirty: Vec<usize>,
}

impl<K: std::hash::Hash + Eq + Copy> HeightAtlas<K> {
    pub fn new() -> Self {
        Self {
            slots: std::collections::HashMap::new(),
            free: Vec::new(),
            next: 0,
            dirty: Vec::new(),
        }
    }

    /// Sets chunk `key`'s levels: a chunk with no wet column frees its slot. Returns whether the
    /// tile changed (and is queued for upload).
    pub fn set(&mut self, key: K, levels: Levels) -> bool {
        if !levels.iter().any(|h| wet(*h)) {
            return self.remove(key);
        }
        if let Some((slot, old)) = self.slots.get_mut(&key) {
            if *old == levels {
                return false;
            }
            *old = levels;
            let slot = *slot;
            self.dirty.push(slot);
            return true;
        }
        let slot = self.free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        });
        self.slots.insert(key, (slot, levels));
        self.dirty.push(slot);
        true
    }

    /// Drops chunk `key`'s tile; whether it had one.
    pub fn remove(&mut self, key: K) -> bool {
        match self.slots.remove(&key) {
            Some((slot, _)) => {
                self.free.push(slot);
                self.dirty.retain(|s| *s != slot);
                true
            }
            None => false,
        }
    }

    /// Chunk `key`'s slot.
    pub fn slot(&self, key: K) -> Option<usize> {
        self.slots.get(&key).map(|(s, _)| *s)
    }

    /// The slots most ever used (the atlas texture's size).
    pub fn capacity(&self) -> usize {
        self.next
    }

    /// The tiles changed since the last call, each slot once, with their levels.
    pub fn take_dirty(&mut self) -> Vec<(usize, &[f32])> {
        let mut dirty = std::mem::take(&mut self.dirty);
        dirty.sort_unstable();
        dirty.dedup();
        let by_slot: std::collections::HashMap<usize, &[f32]> =
            self.slots.values().map(|(s, l)| (*s, &l[..])).collect();
        dirty
            .into_iter()
            .filter_map(|s| by_slot.get(&s).map(|l| (s, *l)))
            .collect()
    }
}

/// The grid's vertices per column: its two triangles, unshared, so a dry column's six collapse
/// to one point and draw nothing (the vertex shader decides per column, not per corner).
pub const COLUMN_VERTICES: usize = 6;
/// The grid's vertices in one draw: every column's [`COLUMN_VERTICES`].
pub const GRID_VERTICES: usize = COLUMNS * COLUMNS * COLUMN_VERTICES;

/// The corner offsets (x, z from the column's own corner) of a column's six vertices, in
/// [`grid_indices`]' order (face A) or re-wound as [`grid_indices_both`]' second half (face B).
pub fn column_corners(face_b: bool) -> [[usize; 2]; COLUMN_VERTICES] {
    let both = grid_indices_both();
    let first = if face_b { COLUMNS * COLUMNS * 6 } else { 0 };
    std::array::from_fn(|k| {
        let i = both[first + k] as usize;
        [i % CORNERS, i / CORNERS]
    })
}

/// Grid vertex `vertex` of a tile, face-local (x, height, z in chunk-local metres), as
/// `heightfield_vs` places it: none (collapsed to one point, no pixels) where its column is dry,
/// else its corner at [`corner_height`]. A wet column's corners are all wet, so the surface ends
/// at the shoreline's column edge as the meshed water's tops do. The shader's reference.
pub fn grid_vertex(levels: &[f32], join_m: f32, vertex: usize, face_b: bool) -> Option<[f32; 3]> {
    grid_vertex_grounded(levels, &[], join_m, vertex, face_b)
}

/// [`grid_vertex`] with each texel's [`column_floor`] (`floors`; empty: no ground known), its
/// corners meeting lower dry ground ([`corner_height_grounded`]).
pub fn grid_vertex_grounded(
    levels: &[f32],
    floors: &[f32],
    join_m: f32,
    vertex: usize,
    face_b: bool,
) -> Option<[f32; 3]> {
    let column = vertex / COLUMN_VERTICES;
    let (cx, cz) = (column % COLUMNS, column / COLUMNS);
    let l = |x: usize, z: usize| levels[x + TILE * z];
    if !drawn(l(cx + 1, cz + 1)) {
        return None;
    }
    let [ox, oz] = column_corners(face_b)[vertex % COLUMN_VERTICES];
    let (i, j) = (cx + ox, cz + oz);
    let g = |x: usize, z: usize| floors.get(x + TILE * z).copied().unwrap_or(f32::MAX);
    let h = corner_for(
        [l(i, j), l(i + 1, j), l(i, j + 1), l(i + 1, j + 1)],
        [g(i, j), g(i + 1, j), g(i, j + 1), g(i + 1, j + 1)],
        l(cx + 1, cz + 1),
        join_m,
    );
    Some([i as f32, h, j as f32])
}

/// A column's sides (W2): −x, +x, −z, +z, each a skirt quad of six vertices.
pub const SIDES: [[i32; 2]; 4] = [[-1, 0], [1, 0], [0, -1], [0, 1]];
/// The skirts' vertices per column: four sides of [`COLUMN_VERTICES`].
pub const SKIRT_COLUMN_VERTICES: usize = SIDES.len() * COLUMN_VERTICES;
/// The skirts' vertices in one draw, after the grid's [`GRID_VERTICES`].
pub const SKIRT_VERTICES: usize = COLUMNS * COLUMNS * SKIRT_COLUMN_VERTICES;
/// One heightfield draw's vertices: the grid's, then the skirts'.
pub const DRAW_VERTICES: usize = GRID_VERTICES + SKIRT_VERTICES;

/// The bottom (face-local metres) of the skirt of a column at `level` with water floor `floor`
/// beside a neighbour column at `beside` (its level, or [`DRY`]): none where the neighbour's water
/// joins this one (within `join_m`, the shared corners draw the step) or none shows. Down to the
/// neighbour's lower water, else to the column's own floor (a bank in front hides the rest).
pub fn skirt_bottom(level: f32, floor: f32, beside: f32, join_m: f32) -> Option<f32> {
    skirt_bottom_grounded(level, floor, beside, f32::MIN, join_m)
}

/// A column floor (m) at or past this is no known ground (`UNKNOWN_GROUND_CELL`'s, a marker's).
pub const KNOWN_GROUND_M: f32 = 1000.0;

/// [`skirt_bottom`] beside a dry neighbour whose ground's top is `beside_ground` (its
/// [`column_floor`]; past [`KNOWN_GROUND_M`]: unknown): the skirt stops there, so none stands in
/// front of a bank or a wall over the water (BUGS.md #254: it lay in the wall's face and z-fought).
pub fn skirt_bottom_grounded(
    level: f32,
    floor: f32,
    beside: f32,
    beside_ground: f32,
    join_m: f32,
) -> Option<f32> {
    if !wet(level) || (wet(beside) && level - beside <= join_m) {
        return None;
    }
    let bottom = if wet(beside) {
        beside.max(floor)
    } else if beside_ground < KNOWN_GROUND_M {
        floor.max(beside_ground)
    } else {
        floor
    };
    (bottom < level).then_some(bottom)
}

/// Skirt vertex `vertex` (of [`SKIRT_VERTICES`]) of a tile, face-local (x, height, z in
/// chunk-local metres), as `heightfield_vs` places it past the grid's vertices: the vertical
/// quad from the column's surface edge (its two corners' [`corner_height`]s) down to its
/// [`skirt_bottom`] on that side; none (collapsed) where the side has no skirt. `floors` is each
/// texel's [`column_floor`]. The shader's reference.
pub fn skirt_vertex(
    levels: &[f32],
    floors: &[f32],
    join_m: f32,
    vertex: usize,
) -> Option<[f32; 3]> {
    let column = vertex / SKIRT_COLUMN_VERTICES;
    let side = (vertex / COLUMN_VERTICES) % SIDES.len();
    let (cx, cz) = ((column % COLUMNS) as i32, (column / COLUMNS) as i32);
    let texel = |x: i32, z: i32| (x + 1) as usize + TILE * (z + 1) as usize;
    let own = texel(cx, cz);
    if !drawn(levels[own]) {
        return None;
    }
    let [dx, dz] = SIDES[side];
    let bottom = skirt_bottom_grounded(
        levels[own],
        floors[own],
        levels[texel(cx + dx, cz + dz)],
        floors[texel(cx + dx, cz + dz)],
        join_m,
    )?;
    let [a, b] = skirt_edge(side);
    let corner = [a, b, b, a, b, a][vertex % COLUMN_VERTICES];
    let up = [true, true, false, true, false, false][vertex % COLUMN_VERTICES];
    let (i, j) = (cx as usize + corner[0], cz as usize + corner[1]);
    let l = |x: usize, z: usize| levels[x + TILE * z];
    let g = |x: usize, z: usize| floors[x + TILE * z];
    let cols = [l(i, j), l(i + 1, j), l(i, j + 1), l(i + 1, j + 1)];
    let grounds = [g(i, j), g(i + 1, j), g(i, j + 1), g(i + 1, j + 1)];
    // the wall from this column's own edge down to the lower water's own edge there (each side
    // keeps its level: the two surfaces meet the wall exactly), or to the floor or ground
    let top = corner_for(cols, grounds, levels[own], join_m);
    let beside = levels[texel(cx + dx, cz + dz)];
    let foot = if wet(beside) {
        corner_for(cols, grounds, beside, join_m).max(bottom)
    } else {
        bottom
    };
    Some([i as f32, if up { top } else { foot.min(top) }, j as f32])
}

/// The two corners (offsets from the column's own corner) of side `side`'s edge.
pub fn skirt_edge(side: usize) -> [[usize; 2]; 2] {
    match side {
        0 => [[0, 0], [0, 1]],
        1 => [[1, 0], [1, 1]],
        2 => [[0, 0], [1, 0]],
        _ => [[0, 1], [1, 1]],
    }
}

/// Whether the skirts draw the side face of liquid cell `cell` (face-local, chunk-local) toward
/// neighbour column `beside` (padded x, z), so the chunk mesher leaves it out while the
/// heightfield draws: the neighbour cell is open air (`open`), the cell is in its column's top
/// water ([`crate::mesher::water_runs`]), and it lies wholly above that side's skirt bottom.
pub(crate) fn skirt_covers(
    runs: &[Option<crate::mesher::WaterRun>],
    [x, y, z]: [i32; 3],
    [bx, bz]: [i32; 2],
    open: bool,
) -> bool {
    let run = |x: i32, z: i32| runs[(x + 1) as usize + TILE * (z + 1) as usize];
    let Some(own) = run(x, z) else { return false };
    if !open || y < own.floor || y > own.top {
        return false;
    }
    let beside = run(bx, bz).map_or(DRY, |r| r.level);
    let floor = own.floor as f32 * dwell_world::CELL_H as f32;
    let join = dwell_look::water_tiers::HEIGHTFIELD.join_m as f32;
    skirt_bottom(own.level, floor, beside, join)
        .is_some_and(|b| y as f32 * dwell_world::CELL_H as f32 >= b - 1e-4)
}

/// Whether the heightfield draws the step between liquid cell `cell` (face-local, chunk-local)
/// and the same water's cell beside it in column `beside` (padded x, z), so the chunk mesher
/// leaves out the side face it would draw between them (BUGS.md #177): both cells lie in their
/// columns' top water ([`crate::mesher::water_runs`]), whose surfaces the grid joins (a step within
/// `join_m`) or whose skirt runs down to the lower one. A side face the mesh kept there stood across
/// the joined slope or doubled the skirt, and stayed inside the water while only its levels changed.
pub(crate) fn surface_draws_step(
    runs: &[Option<crate::mesher::WaterRun>],
    [x, y, z]: [i32; 3],
    [bx, bz]: [i32; 2],
) -> bool {
    let run = |x: i32, z: i32| runs[(x + 1) as usize + TILE * (z + 1) as usize];
    let in_run =
        |r: Option<crate::mesher::WaterRun>| r.is_some_and(|r| (r.floor..=r.top).contains(&y));
    in_run(run(x, z)) && in_run(run(bx, bz))
}

#[cfg(test)]
#[path = "heightfield_tests.rs"]
mod tests;
