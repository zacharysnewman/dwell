//! The client's side of terrain streaming (ARCHITECTURE.md §6.3) and voxel edits (§6.5): turns the
//! server's ChunkData and ChunkUnload messages into chunks in the client sim (Generated ones via the
//! worldgen workers, Explicit ones from the message), applies VoxelModifications in revision order
//! (a gap asks the server to resync the chunk), and keeps render meshes of the loaded chunks current
//! through the meshing workers.
//!
//! The TS awaited promises from the worldgen and mesher pools; here a job is started through
//! [`ChunkSource::generate`] / [`Mesher::mesh`] with a token, and the shell reports its result with
//! [`ChunkStreamer::on_generated`] (or [`ChunkStreamer::on_generate_failed`]) and
//! [`ChunkStreamer::on_meshed`]. A result whose token is no longer current is ignored.

use dwell_world::hash::{HashMap, HashSet};

use dwell_protocol::{CHUNK_SIZE, CHUNK_VOLUME, ChunkChanges, ChunkData, ChunkForm};
use dwell_world::edit::apply_chunk_changes;
use dwell_world::{
    BUILD_VOLUME, BuildVolume, Chunk, ChunkCoord, Face, VoxelWorld, face_of_chunk_y, local_index,
};
pub use dwell_world::{MAX_CHUNK_Y, MIN_CHUNK_Y};

use crate::chunk_diff::{PAD, PADDED_VOLUME, padded_index};
use crate::stream_budget::ItemCost;
pub use crate::stream_budget::StreamBudget;

/// A chunk coordinate as on the wire.
pub type Coord = [i32; 3];

/// Edit prediction (`edit_prediction.rs`) reads and writes the client's world through the
/// streamer: a write is a local change of loaded chunks, remeshed like a modification.
impl<G, M, V> crate::edit_prediction::PredictionWorld for ChunkStreamer<VoxelWorld, G, M, V>
where
    G: ChunkSource,
    M: Mesher,
    V: TerrainView<M::Meshes>,
{
    fn state(&mut self, c: [i32; 3]) -> u16 {
        self.store_mut().get_voxel(c[0], c[1], c[2])
    }
    fn show(&mut self, cells: &[([i32; 3], u16)]) {
        self.set_local(cells);
    }
}

/// The region tools read the client's world through the streamer (structures too): a box is loaded
/// when every chunk it covers is, Air chunks included — the client never stores those, and its
/// world reads them as air. (`region::read_box` on the bare world counts them as missing.) Chunks
/// wholly outside the build volume are never streamed: they read as air.
impl<G, M, V> crate::region_tools::BoxSource for ChunkStreamer<VoxelWorld, G, M, V>
where
    G: ChunkSource,
    M: Mesher,
    V: TerrainView<M::Meshes>,
{
    fn read_box(&mut self, min: [i32; 3], size: [i32; 3]) -> Option<Vec<u16>> {
        if size.iter().any(|&n| n < 1) {
            return Some(Vec::new());
        }
        if !self.box_loaded(min, size) {
            return None;
        }
        let world = self.store_mut();
        let mut out = Vec::with_capacity(size.iter().map(|&n| n as usize).product());
        for y in 0..size[1] {
            for z in 0..size[2] {
                for x in 0..size[0] {
                    out.push(world.get_voxel(min[0] + x, min[1] + y, min[2] + z));
                }
            }
        }
        Some(out)
    }
}

/// What the streamer needs from the client sim.
pub trait ChunkStore {
    fn set_chunk(&mut self, coord: Coord, revision: u32, voxels: &[u16]);
    fn remove_chunk(&mut self, coord: Coord);
    /// Applies the changes; the chunk takes their revision.
    fn edit_chunk(&mut self, changes: &ChunkChanges) {
        let mut relit = Vec::new();
        self.edit_chunk_unlit(changes, &mut relit);
        self.relight(&relit);
    }
    /// As [`Self::edit_chunk`], the cells whose light rules changed added to `relit` instead of
    /// relit now: a modification's chunks are relit together ([`Self::relight`]), their light's
    /// spread worked out once rather than once a chunk where it overlaps (the 64-block dam's flood,
    /// 2026-12-01: ~2.7 s of the page's first 8 s).
    fn edit_chunk_unlit(&mut self, changes: &ChunkChanges, relit: &mut Vec<[i32; 3]>);
    /// Relights the cells (world) whose light rules changed.
    fn relight(&mut self, _cells: &[[i32; 3]]) {}
    /// The chunk's voxels with a one-voxel apron (the mesher's layout).
    fn padded_chunk(&mut self, coord: Coord) -> Vec<u16>;
    /// The chunk's own voxels (none: not stored).
    fn chunk_voxels(&mut self, _coord: Coord) -> Option<Vec<u16>> {
        None
    }
    /// One of the chunk's own voxels (chunk-local `x | y << 5 | z << 10`; none: not stored).
    fn voxel(&mut self, _coord: Coord, _index: u16) -> Option<u16> {
        None
    }
    /// What a mesh job meshes: the chunk with the sky apron (`dwell_world::SKY_APRON`, for the
    /// baked ambient light's rays), or the one-voxel padded block (rays past it count as open).
    fn mesh_block(&mut self, coord: Coord) -> Vec<u16> {
        self.padded_chunk(coord)
    }
    /// Chunks are no longer held, in one update: `stored` ones are removed, and the flood light
    /// (docs/DAY_NIGHT.md §11), which held them and the all-air ones (`air`, nothing stored),
    /// relit once for all of them rather than once a chunk.
    fn unload_chunks(&mut self, stored: &[Coord], _air: &[Coord]) {
        for &c in stored {
            self.remove_chunk(c);
        }
    }
    /// Lights a chunk now held (stored, or all air): the streamer calls it within its per-frame
    /// budget, after the chunk arrived ([`ChunkStreamer::mesh_dirty`]).
    fn light_chunk(&mut self, _coord: Coord) {}
    /// Starts a chunk's light to be finished by [`Self::light_resume`] (docs/BUGS.md #72); by
    /// default lit at once.
    fn light_begin(&mut self, coord: Coord) {
        self.light_chunk(coord);
    }
    /// Goes on with the light begun, at most `steps` cells; whether it is done.
    fn light_resume(&mut self, _steps: usize) -> bool {
        true
    }
    /// Whether it keeps a flood light (chunks then wait to be lit before they are meshed).
    fn keeps_light(&self) -> bool {
        false
    }
    /// The flood light of the chunk with a one-cell apron, the mesher's padded layout (empty: no
    /// flood light, meshed as open sky).
    fn mesh_light(&mut self, _coord: Coord) -> Vec<u8> {
        Vec::new()
    }
    /// Chunk `coord`'s padded flood light as [`Self::mesh_light`] holds it, read a cell at a time
    /// (chunk-local cells, −1..=32 per axis; open sky without one): a water tile reads the few
    /// cells it needs.
    fn light_reader(&self, _coord: Coord) -> Box<dyn Fn([i32; 3]) -> u8 + '_> {
        Box::new(|_| dwell_world::light::OPEN)
    }
    /// The chunks whose meshes show a flood-light change since the last call.
    fn light_changed(&mut self) -> Vec<Coord> {
        Vec::new()
    }
    /// Whether a light worker works the light out (`dwell_world::light_remote`): a chunk's
    /// [`Self::light_begin`] sends its load, and it is lit once [`Self::light_waiting`] says so.
    fn light_remote(&self) -> bool {
        false
    }
    /// Whether chunk `coord`'s load went to the light worker and its light isn't back.
    fn light_waiting(&self, _coord: Coord) -> bool {
        false
    }
}

/// The cells a chunk's light goes on with between looks at the clock (`mesh_dirty`): ~0.1 ms
/// natively, ~0.5 ms on a phone's CPU.
pub const LIGHT_SLICE_CELLS: usize = 1024;

/// The client sim's voxel world is the store.
/// With [`VoxelWorld::enable_light`] (the client) it keeps the flood light of what it holds.
/// Why chunks are queued for a re-mesh (`ChunkStreamer::take_remesh_counts`, the dev tools):
/// a block changed in it or near its border, its water changed while it couldn't be redrawn from
/// its levels (no current mesh: busy), the view couldn't, its moving water settled, its light
/// changed, its chunk arrived, or anything else.
pub const REMESH_CAUSES: [&str; 10] = [
    "block",
    "flood",
    "block.near",
    "busy",
    "busy.near",
    "levels.view",
    "settled",
    "light",
    "chunk",
    "other",
];

/// Whether state `a` and `b` differ in what the light reads of a block: how much it filters
/// light and how much it gives (`light_filter`, `emits`).
pub fn light_differs(a: u16, b: u16) -> bool {
    let rules = |m: u16| dwell_blocks::try_info(m).map(|s| (s.light_filter, s.emits));
    a != b && rules(a) != rules(b)
}

impl ChunkStore for VoxelWorld {
    fn voxel(&mut self, coord: Coord, index: u16) -> Option<u16> {
        self.find(ChunkCoord::from_array(coord))
            .and_then(|c| c.voxels().get(usize::from(index)).copied())
    }
    fn chunk_voxels(&mut self, coord: Coord) -> Option<Vec<u16>> {
        self.find(ChunkCoord::from_array(coord))
            .map(|c| c.voxels().to_vec())
    }
    fn set_chunk(&mut self, coord: Coord, revision: u32, voxels: &[u16]) {
        if let Some(chunk) = Chunk::from_voxels(voxels, revision) {
            self.put(ChunkCoord::from_array(coord), chunk);
        }
    }
    fn remove_chunk(&mut self, coord: Coord) {
        let c = ChunkCoord::from_array(coord);
        self.remove(c);
        self.light_unload(c);
    }
    fn edit_chunk_unlit(&mut self, changes: &ChunkChanges, relit: &mut Vec<[i32; 3]>) {
        // Only the cells whose light rules changed are relit: a water level's rise or fall
        // (water to water) passes and gives light as it did (owner, 2026-11-24: a blown dam's flood
        // relit every cell of each of its writes).
        if self.light().is_some() {
            let base = changes.coord.map(|v| v * CHUNK_SIZE);
            for v in &changes.changes {
                if self
                    .voxel(changes.coord, v.index)
                    .is_none_or(|old| light_differs(old, v.material))
                {
                    let i = i32::from(v.index);
                    relit.push([
                        base[0] + (i & 31),
                        base[1] + ((i >> 5) & 31),
                        base[2] + ((i >> 10) & 31),
                    ]);
                }
            }
        }
        apply_chunk_changes(self, changes);
    }
    fn relight(&mut self, cells: &[[i32; 3]]) {
        if !cells.is_empty() {
            self.light_edited(cells);
        }
    }
    fn unload_chunks(&mut self, stored: &[Coord], air: &[Coord]) {
        for &c in stored {
            self.remove(ChunkCoord::from_array(c));
        }
        let all: Vec<ChunkCoord> = stored
            .iter()
            .chain(air)
            .map(|&c| ChunkCoord::from_array(c))
            .collect();
        self.light_unload_many(&all);
    }
    fn light_chunk(&mut self, coord: Coord) {
        self.light_load(ChunkCoord::from_array(coord));
    }
    fn light_begin(&mut self, coord: Coord) {
        VoxelWorld::light_begin(self, ChunkCoord::from_array(coord));
    }
    fn light_resume(&mut self, steps: usize) -> bool {
        VoxelWorld::light_resume(self, steps)
    }
    fn keeps_light(&self) -> bool {
        self.light().is_some()
    }
    fn mesh_light(&mut self, coord: Coord) -> Vec<u8> {
        self.padded_light(ChunkCoord::from_array(coord))
    }
    fn light_reader(&self, coord: Coord) -> Box<dyn Fn([i32; 3]) -> u8 + '_> {
        self.padded_light_reader(ChunkCoord::from_array(coord))
    }
    fn light_changed(&mut self) -> Vec<Coord> {
        self.light_mut()
            .map(|l| l.take_changed().into_iter().map(|c| c.to_array()).collect())
            .unwrap_or_default()
    }
    fn light_remote(&self) -> bool {
        self.remote_light()
    }
    fn light_waiting(&self, coord: Coord) -> bool {
        VoxelWorld::light_waiting(self, ChunkCoord::from_array(coord))
    }
    fn padded_chunk(&mut self, coord: Coord) -> Vec<u16> {
        padded_from_neighbours(self, coord)
    }
    fn mesh_block(&mut self, coord: Coord) -> Vec<u16> {
        self.padded_box(ChunkCoord::from_array(coord), dwell_world::SKY_APRON)
    }
}

/// The chunk at `coord` with its one-voxel apron from the 26 neighbours. Each of the 27 chunks is
/// looked up once (`read` first, so a world with a generator makes them, then `find`), and rows
/// are copied: a hash lookup per voxel (34³ of them) was most of the main thread's chunk meshing
/// time (docs/DEV_TOOLS.md profile, 2026-10-14). Equal to `get_voxel` per voxel.
pub fn padded_from_neighbours(world: &mut VoxelWorld, coord: Coord) -> Vec<u16> {
    let n = CHUNK_SIZE;
    let mut near: [Option<&[u16; CHUNK_VOLUME]>; 27] = [None; 27];
    let key = |dx: i32, dy: i32, dz: i32| ((dx + 1) + 3 * (dy + 1) + 9 * (dz + 1)) as usize;
    let coord_of =
        |dx: i32, dy: i32, dz: i32| ChunkCoord::new(coord[0] + dx, coord[1] + dy, coord[2] + dz);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                world.read(coord_of(dx, dy, dz));
            }
        }
    }
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                near[key(dx, dy, dz)] = world.find(coord_of(dx, dy, dz)).map(|c| c.voxels());
            }
        }
    }
    // Which chunk and local coordinate a padded coordinate (−1..=n) falls in.
    let split = |v: i32| -> (i32, i32) {
        if v < 0 {
            (-1, v + n)
        } else if v >= n {
            (1, v - n)
        } else {
            (0, v)
        }
    };
    let mut out = vec![0; PADDED_VOLUME];
    for y in -1..=n {
        let (dy, ly) = split(y);
        for z in -1..=n {
            let (dz, lz) = split(z);
            let row = padded_index(0, y, z);
            let local = |lx: i32| local_index(lx, ly, lz);
            // The row's middle from the chunk at (0, dy, dz), its two ends from the x neighbours.
            if let Some(c) = near[key(0, dy, dz)] {
                let start = local(0);
                out[row..row + n as usize].copy_from_slice(&c[start..start + n as usize]);
            }
            if let Some(c) = near[key(-1, dy, dz)] {
                out[row - 1] = c[local(n - 1)];
            }
            if let Some(c) = near[key(1, dy, dz)] {
                out[row + n as usize] = c[local(0)];
            }
        }
    }
    continue_fluids_into_missing(&mut out, &near, n);
    out
}

/// Where a horizontal neighbour is missing (beyond the streamed sphere, or not arrived yet) and the
/// chunk's own edge column holds a fluid (water, or a flooded block), the apron goes on with that
/// voxel: the water's side isn't drawn as a wall into the unknown, which showed as dark blue
/// rectangles in rows at the streamed view's edge (docs/BUGS.md 8). Everything else stays air, as
/// before (the ground's border faces, and the open water surface where no chunk is above). When the
/// neighbour arrives the chunk is meshed again with its real voxels.
fn continue_fluids_into_missing(
    out: &mut [u16],
    near: &[Option<&[u16; CHUNK_VOLUME]>; 27],
    n: i32,
) {
    let key = |dx: i32, dy: i32, dz: i32| ((dx + 1) + 3 * (dy + 1) + 9 * (dz + 1)) as usize;
    let missing = |dx: i32, dy: i32, dz: i32| (dx, dz) != (0, 0) && near[key(dx, dy, dz)].is_none();
    if !(-1..=1).any(|dy| (-1..=1).any(|dz| (-1..=1).any(|dx| missing(dx, dy, dz)))) {
        return;
    }
    let split = |v: i32| -> (i32, i32) {
        if v < 0 {
            (-1, v + n)
        } else if v >= n {
            (1, v - n)
        } else {
            (0, v)
        }
    };
    let edge = [-1, n];
    for y in -1..=n {
        let (dy, ly) = split(y);
        let Some(own) = near[key(0, dy, 0)] else {
            continue;
        };
        for z in -1..=n {
            let (dz, _) = split(z);
            for x in -1..=n {
                if !edge.contains(&x) && !edge.contains(&z) {
                    continue;
                }
                let (dx, _) = split(x);
                if !missing(dx, dy, dz) {
                    continue;
                }
                let v = own[local_index(x.clamp(0, n - 1), ly, z.clamp(0, n - 1))];
                let info = dwell_blocks::info(v);
                if info.liquid || info.flooded {
                    out[padded_index(x, y, z)] = v;
                }
            }
        }
    }
}

/// The worldgen workers: generate a Generated chunk's voxels.
pub trait ChunkSource {
    /// Starts generating `coord`; the shell answers with [`ChunkStreamer::on_generated`] and `token`.
    fn generate(&mut self, coord: Coord, token: u64);
    /// Drops a queued job; true if it was still queued.
    fn cancel(&mut self, coord: Coord) -> bool;
    /// Starts generating `coord` as generated, for the ground items' rules (ADR 0071: they read
    /// the terrain as generated) of a chunk that arrived edited; the shell answers with
    /// [`ChunkStreamer::on_generated_base`]. Nothing where the client does not generate.
    fn generate_base(&mut self, _coord: Coord) {}
}

/// A mesh job: the voxels of `coord` with their apron ([`ChunkStore::mesh_block`]), meshed
/// mirrored for face B's chunks.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshJob {
    pub coord: Coord,
    pub token: u64,
    pub padded: Vec<u16>,
    /// The flood light around it ([`ChunkStore::mesh_light`]; empty: open sky).
    pub light: Vec<u8>,
    pub mirror: bool,
    /// Its cut wood cells (ADR 0067 §11), chunk-local and world-oriented: meshed carved.
    pub cuts: Vec<([i32; 3], dwell_protocol::chopping::Cut)>,
    /// Its damaged cells (docs/BLOCK_DAMAGE.md), chunk-local and world-oriented: drawn struck.
    pub damage: Vec<([i32; 3], dwell_protocol::damage::DamageView)>,
    /// Its ground items (docs/adr/0071-ground-items.md): the world seed and its gone cells,
    /// chunk-local; none: the server keeps no ground items, none are drawn.
    pub ground: Option<(u64, Vec<[i32; 3]>)>,
    /// `padded` as generated, where a chunk it reads is edited (the ground items' rules read the
    /// terrain as generated); empty: as `padded`.
    pub generated: Vec<u16>,
    /// A drawn chunk re-meshed for a change that isn't its water's alone (a block placed or
    /// broken): the workers start it before the jobs already waiting (BUGS.md #249: a dam's
    /// removal drawn 30 s late behind a flood's water re-meshes).
    pub urgent: bool,
}

/// At most this share of the mesher's jobs in flight are re-meshes for the water alone, so the
/// rest always has room for block changes and new chunks (BUGS.md #249).
pub const WATER_JOBS_SHARE: f64 = 0.5;

/// The meshing workers.
pub trait Mesher {
    /// What a mesh job makes (handed to the [`TerrainView`]).
    type Meshes;
    /// Jobs in flight at once.
    fn capacity(&self) -> usize {
        DEFAULT_MESH_JOBS
    }
    /// Starts a job; the shell answers with [`ChunkStreamer::on_meshed`] and the job's coord and token.
    fn mesh(&mut self, job: MeshJob);
}

/// What the streamer needs from the renderer.
pub trait TerrainView<M> {
    /// Shows a chunk's meshes at `origin`, or removes the chunk (`None`).
    fn set_terrain_chunk(&mut self, coord: Coord, origin: [i32; 3], meshes: Option<M>);
    /// Redraws only chunk `coord`'s water surface from its new voxels (its padded block) and
    /// flood light (`light`: chunk-local world-oriented cell, −1..=32 per axis → packed light, read
    /// as needed) (the GPU heightfield's tile, proposals/WATER_GPU_SURFACE.md §3), when only its
    /// water changed (levels, or cells wetting or drying; a tile made or freed); whether that
    /// stands in for a re-mesh (false: the chunk is re-meshed).
    fn set_water_levels(
        &mut self,
        _coord: Coord,
        _padded: &[u16],
        _light: &dyn Fn([i32; 3]) -> u8,
        _mirror: bool,
        _columns: Option<&[usize]>,
    ) -> bool {
        false
    }
    /// Whether it draws the water from tiles (the GPU heightfield): then a chunk's tile is rewritten
    /// from its water as it is now at every change, whatever re-mesh it waits for too.
    fn draws_tiles(&self) -> bool {
        false
    }
}

/// Mesh-dirty passes (about frames) a chunk whose water levels changed without a re-mesh waits,
/// with no further change, before it is re-meshed once: its water's sides and falls, which the
/// heightfield's tile does not hold, catch up when the water settles.
pub const WATER_SETTLE_PASSES: u32 = 60;

/// The least time (ms) between two re-meshes of a chunk for its water alone where the view draws
/// no water tiles (every tier today): the flood's writes come ten times a second, and re-meshing
/// each chunk at each kept a page at 3–7 fps behind its mesh queue (owner, 2026-11-30, the
/// 64-block dam break). The water's changes meanwhile wait and go in the next mesh together.
pub const WATER_REMESH_MS: f64 = 400.0;

/// Whether state `m` is a liquid at some fill.
fn is_liquid(m: u16) -> bool {
    dwell_blocks::STATES
        .get(usize::from(m))
        .is_some_and(|s| s.liquid)
}

/// Whether a cell going from `old` to `new` changes only the water: each air or a liquid, the same
/// liquid where both are, and at least one a liquid (the GPU heightfield's tile holds it,
/// proposals/WATER_GPU_SURFACE.md §3, W1).
/// Whether a cell going from `old` to `new` only floods or drains a block: the same block, only
/// its `flooded` property changed (a ramp's open half filling with water as a flood rises past it,
/// or emptying). Its solid part and what it hides of its neighbours are as they were: only its own
/// chunk's mesh (which draws a flooded block's water) need be made again.
pub fn floods_only(old: u16, new: u16) -> bool {
    old != new
        && dwell_blocks::state_property(new, "flooded")
            .is_some_and(|v| dwell_blocks::with_property(old, "flooded", v) == Some(new))
}

fn water_only(old: u16, new: u16) -> bool {
    let wet_or_air = |m: u16| m == dwell_blocks::AIR || is_liquid(m);
    wet_or_air(old)
        && wet_or_air(new)
        && (is_liquid(old) || is_liquid(new))
        && (!(is_liquid(old) && is_liquid(new))
            || dwell_blocks::liquid_full(old) == dwell_blocks::liquid_full(new))
}

/// A ChunkData message's parts the streamer reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkMessage {
    pub form: ChunkForm,
    pub coord: Coord,
    pub revision: u32,
    /// Explicit chunks' voxels.
    pub voxels: Option<Vec<u16>>,
}

impl From<ChunkData> for ChunkMessage {
    fn from(m: ChunkData) -> Self {
        let voxels = (m.form == ChunkForm::Explicit).then_some(m.voxels);
        Self {
            form: m.form,
            coord: m.coord,
            revision: m.revision,
            voxels,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamStats {
    pub loaded: usize,
    pub generating: usize,
    pub meshed: usize,
    pub dirty: usize,
    /// Chunks with a mesh job in a worker.
    pub meshing: usize,
    /// Chunks re-requested after a revision gap (§6.3).
    pub resyncs: u32,
}

/// How the streamer holds one chunk ([`ChunkStreamer::chunk_status`], the streaming report,
/// docs/DEV_TOOLS.md).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkStatus {
    /// The server sent it (or its generation was announced and arrived).
    pub loaded: bool,
    /// Sent as Air: known empty.
    pub air: bool,
    /// Announced as generated and still generating in a worker.
    pub generating: bool,
    /// Arrived and lit (or the store keeps no light).
    pub lit: bool,
    /// Has a mesh drawn.
    pub meshed: bool,
    /// A mesh job in flight.
    pub meshing: bool,
    /// Waiting to be (re-)meshed.
    pub dirty: bool,
    /// Its place in the dirty set's marking order (0 first), when dirty.
    pub dirty_position: Option<usize>,
    /// Loaded and drawable (meshed, or all air).
    pub drawable: bool,
    /// The six face neighbours a dirty chunk waits on before it is meshed: still generating or
    /// not lit yet.
    pub waits_on: Vec<Coord>,
    /// Face neighbours inside the build volume neither loaded nor generating: the server has not
    /// sent them (meshed without them, their borders read as air until they arrive).
    pub missing: Vec<Coord>,
    /// Its water surface was redrawn and is re-meshed once it settles.
    pub settling: bool,
}

/// The 26 chunks around a chunk.
const AROUND: [Coord; 26] = {
    let mut out = [[0; 3]; 26];
    let mut i = 0;
    let mut k = 0;
    while k < 27 {
        let d = [k % 3 - 1, (k / 3) % 3 - 1, k / 9 - 1];
        if d[0] != 0 || d[1] != 0 || d[2] != 0 {
            out[i] = d;
            i += 1;
        }
        k += 1;
    }
    out
};

const NEIGHBOURS: [Coord; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Mesh jobs in flight at once when the mesher does not say.
pub const DEFAULT_MESH_JOBS: usize = 8;

/// The chunks whose mesh block (the chunk and `dwell_world::SKY_APRON` round it) holds world
/// `cell`.
fn chunks_holding(cell: [i32; 3]) -> Vec<Coord> {
    let n = CHUNK_SIZE;
    let apron = dwell_world::SKY_APRON;
    let home = cell.map(|v| v.div_euclid(n));
    let local = cell.map(|v| v.rem_euclid(n));
    let sides = |a: usize| {
        [
            (local[a] < apron[a]).then_some(-1),
            Some(0),
            (local[a] >= n - apron[a]).then_some(1),
        ]
    };
    let mut out = Vec::new();
    for dz in sides(2).into_iter().flatten() {
        for dy in sides(1).into_iter().flatten() {
            for dx in sides(0).into_iter().flatten() {
                out.push(add(home, [dx, dy, dz]));
            }
        }
    }
    out
}

/// A chunk's mesh block (the one-voxel padded block, or the sky apron's) with the `hidden` world
/// cells in it as air.
fn mask_hidden(hidden: &HashSet<[i32; 3]>, coord: Coord, mut block: Vec<u16>) -> Vec<u16> {
    if hidden.is_empty() {
        return block;
    }
    let n = CHUNK_SIZE;
    let apron = if block.len() == PADDED_VOLUME {
        [1; 3]
    } else {
        dwell_world::SKY_APRON
    };
    let ext = apron.map(|a| n + 2 * a);
    if block.len() != (ext[0] * ext[1] * ext[2]) as usize {
        return block;
    }
    for h in hidden {
        let l: [i32; 3] = std::array::from_fn(|k| h[k] - coord[k] * n + apron[k]);
        if (0..3).all(|k| (0..ext[k]).contains(&l[k])) {
            block[(l[0] + ext[0] * (l[2] + ext[2] * l[1])) as usize] = 0;
        }
    }
    block
}

fn add(a: Coord, b: Coord) -> Coord {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The side-by-side neighbours (dx, dz; diagonals too) whose water tile reads a changed cell: a
/// tile's padded ring is one column past each edge, so only a cell in an edge column reaches one.
fn ring_neighbours(changes: &[dwell_protocol::VoxelChange]) -> Vec<[i32; 2]> {
    let mut out: Vec<[i32; 2]> = Vec::new();
    let sides = |v: i32| {
        [
            (v == 0).then_some(-1),
            Some(0),
            (v == CHUNK_SIZE - 1).then_some(1),
        ]
    };
    for c in changes {
        let i = i32::from(c.index);
        let (x, z) = (i & 31, (i >> 10) & 31);
        for dz in sides(z).into_iter().flatten() {
            for dx in sides(x).into_iter().flatten() {
                if [dx, dz] != [0, 0] && !out.contains(&[dx, dz]) {
                    out.push([dx, dz]);
                }
            }
        }
    }
    out
}

/// Chunks waiting to be meshed, in the order they were first marked (a JS `Map`'s order: marking
/// again keeps the place), so ties in distance go as they did in the TS.
#[derive(Clone, Debug, Default)]
struct DirtySet {
    order: HashMap<Coord, u64>,
    next: u64,
    /// Queued for its water alone (levels, the wet front, blocks flooded or drained): meshed after
    /// the chunks with other changes, and at most every [`WATER_REMESH_MS`] (owner, 2026-11-30:
    /// a dam's removal showed 15–25 s late behind the flood's re-meshes).
    water: HashSet<Coord>,
}

impl DirtySet {
    fn mark(&mut self, c: Coord) {
        self.water.remove(&c);
        if !self.order.contains_key(&c) {
            self.order.insert(c, self.next);
            self.next += 1;
        }
    }
    /// Queued for its water alone, unless it is queued for more already.
    fn mark_water(&mut self, c: Coord) {
        if !self.order.contains_key(&c) {
            self.order.insert(c, self.next);
            self.next += 1;
            self.water.insert(c);
        }
    }
    fn water_only(&self, c: &Coord) -> bool {
        self.water.contains(c)
    }
    fn remove(&mut self, c: &Coord) {
        self.order.remove(c);
        self.water.remove(c);
    }
    fn len(&self) -> usize {
        self.order.len()
    }
    fn contains(&self, c: &Coord) -> bool {
        self.order.contains_key(c)
    }
    fn in_order(&self) -> Vec<Coord> {
        let mut v: Vec<_> = self.order.iter().map(|(&c, &i)| (i, c)).collect();
        v.sort_unstable_by_key(|&(i, _)| i);
        v.into_iter().map(|(_, c)| c).collect()
    }
}

type ResyncFn = Box<dyn FnMut(&[Coord])>;

/// A second place whose chunks are lit and meshed right after the near ring around the player,
/// before the rest: the respawn preload's ring while the player is dead (ARCHITECTURE.md §6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecondCentre {
    /// The near ring around the player that still comes first (chunks, the server's sphere).
    pub near: i32,
    /// The second centre's chunk and the radius of its ring (chunks, the server's sphere).
    pub at: Coord,
    pub radius: i32,
}

/// Within the server's view sphere of `r` chunks around `centre` (`|d|² ≤ r² + r`).
fn in_sphere(c: Coord, centre: Coord, r: i32) -> bool {
    let d: i64 = (0..3).map(|i| i64::from(c[i] - centre[i]).pow(2)).sum();
    let r = i64::from(r);
    d <= r * r + r
}

/// The client's chunk store and streaming.
pub struct ChunkStreamer<S, G, M: Mesher, V> {
    store: S,
    source: G,
    mesher: M,
    view: V,
    /// Asks the server to send chunks again (ChunkResync).
    resync: ResyncFn,
    /// The world's build volume (BIG_MAP.md M2b: its size's, `set_volume`): chunks wholly outside
    /// it are never streamed and count as loaded.
    volume: BuildVolume,
    /// Loaded chunks and their revisions (Air chunks: revision 0).
    loaded: HashMap<Coord, u32>,
    /// Loaded chunks the server sent as Air: known empty, never generated or stored.
    air: HashSet<Coord>,
    /// Generated chunks announced by the server and not yet generated → (request token, revision).
    generating: HashMap<Coord, (u64, u32)>,
    /// Modifications of chunks still generating, applied once they arrive.
    held_edits: HashMap<Coord, Vec<ChunkChanges>>,
    dirty: DirtySet,
    /// When each chunk's last re-mesh for its water alone started (`mesh_dirty`'s clock, ms).
    water_meshed_at: HashMap<Coord, f64>,
    /// Chunks whose job in flight is a re-mesh for their water alone.
    water_meshing: HashSet<Coord>,
    meshed: HashSet<Coord>,
    /// Mesh jobs in flight → token (a newer job or an unload supersedes).
    meshing: HashMap<Coord, u64>,
    /// Chunks asked for again after a revision gap, until they arrive.
    resyncing: HashSet<Coord>,
    resyncs: u32,
    token: u64,
    /// Chunks that arrived and are not lit yet (`ChunkStore::light_chunk`), in arrival order: lit
    /// within `mesh_dirty`'s budget, and no chunk is meshed while it or a neighbour waits here.
    unlit: std::collections::VecDeque<Coord>,
    unlit_set: HashSet<Coord>,
    /// Chunks whose water changed, their tiles to rewrite from the water as it is now (where the
    /// view draws tiles): every one at the same pass, so neighbouring tiles agree at their seams.
    tiles_now: HashSet<Coord>,
    /// Each chunk's tile columns (padded index) changed since its tile was last built: patched
    /// there ([`TerrainView::set_water_levels`]'s `columns`); none (or no entry): rebuilt whole.
    tile_columns: HashMap<Coord, Option<Vec<u64>>>,
    /// With a light worker: the unlit chunks whose loads went to it, lit once their light is back.
    light_sent: HashSet<Coord>,
    /// Bumped whenever what is loaded, Air or meshed may have changed ([`Self::drawable_revision`]).
    drawn_revision: u64,
    /// Running estimates of a chunk's light and a mesh start (ms), to stop before the deadline.
    light_cost: ItemCost,
    mesh_cost: ItemCost,
    /// The frame's one item that runs past the deadline goes to the mesh starts next (BUGS.md #72):
    /// set when a light that ran past the deadline left them none, cleared once they start one.
    mesh_first: bool,
    /// The chunk whose light is part way (`ChunkStore::light_begin`; BUGS.md #72), still unlit
    /// for meshing (its own and its neighbours') until its light is done.
    lighting: Option<Coord>,
    /// Lit and meshed after the near ring, before the rest (`set_second_centre`).
    second: Option<SecondCentre>,
    /// World cells meshed as air while held here (`hide_cells`): a settling piece's blocks while
    /// its glide draws them (docs/FELLING.md §4). The world holds them (collision, targeting).
    hidden: HashSet<[i32; 3]>,
    /// The server's cuts on wood cells (`set_cut`, ADR 0067 §11), by world cell: meshed carved.
    cuts: HashMap<[i32; 3], dwell_protocol::chopping::Cut>,
    /// The server's block damage (`set_damage`, docs/BLOCK_DAMAGE.md), by world cell.
    damage: HashMap<[i32; 3], dwell_protocol::damage::DamageView>,
    /// The ground items (ADR 0071): the world seed and the gone cells, once the server keeps them.
    ground: Option<(u64, dwell_world::ground::GroundGone)>,
    /// The cells whose light rules the writes since the last [`Self::flush_relight`] changed, and
    /// whether those writes were all water alone (`relit_by_water`).
    relit_cells: Vec<[i32; 3]>,
    relit_by_water_only: bool,
    /// Loaded chunks as generated and not edited since (their voxels are their generation).
    pristine: HashSet<Coord>,
    /// Edited loaded chunks' voxels as generated (copied before their first edit, or generated
    /// again when one arrived edited): the ground items' rules read them (ADR 0071).
    generated: HashMap<Coord, Vec<u16>>,
    /// Chunks whose mesh job in flight began before a cell in them was hidden or shown: its result
    /// is dropped (the chunk is dirty again).
    stale: HashSet<Coord>,
    /// Chunks whose water surface was redrawn without a re-mesh → mesh-dirty passes since their
    /// last level change: re-meshed at [`WATER_SETTLE_PASSES`].
    settling: HashMap<Coord, u32>,
    /// Chunks whose water alone changed since the last `mesh_dirty`, to redraw from their levels
    /// there, once each (owner, 2026-11-24: a blown dam's flood lagged: each water write redrew
    /// its chunk and every neighbour it touched at once, the same chunks many times a frame).
    levels_pending: Vec<Coord>,
    /// Chunks newly queued for a re-mesh, by why ([`REMESH_CAUSES`]; the dev tools).
    remesh_counts: [u64; REMESH_CAUSES.len()],
    levels_pending_set: HashSet<Coord>,
    /// Chunks whose water alone changed while their mesh job ran: their surface is redrawn from
    /// their levels when it lands rather than meshed again (a moving flood kept such chunks
    /// re-meshing for as long as it moved).
    levels_after_mesh: HashSet<Coord>,
    level_redraws: u64,
    /// First worldgen failure (the workers are unusable).
    pub error: Option<String>,
}

impl<S, G, M, V> ChunkStreamer<S, G, M, V>
where
    S: ChunkStore,
    G: ChunkSource,
    M: Mesher,
    V: TerrainView<M::Meshes>,
{
    pub fn new(store: S, source: G, mesher: M, view: V) -> Self {
        Self::with_resync(store, source, mesher, view, |_| {})
    }

    /// `resync` asks the server to send chunks again (ChunkResync).
    pub fn with_resync(
        store: S,
        source: G,
        mesher: M,
        view: V,
        resync: impl FnMut(&[Coord]) + 'static,
    ) -> Self {
        Self {
            store,
            source,
            mesher,
            view,
            resync: Box::new(resync),
            loaded: HashMap::default(),
            air: HashSet::default(),
            generating: HashMap::default(),
            held_edits: HashMap::default(),
            dirty: DirtySet::default(),
            water_meshed_at: HashMap::default(),
            water_meshing: HashSet::default(),
            meshed: HashSet::default(),
            meshing: HashMap::default(),
            resyncing: HashSet::default(),
            resyncs: 0,
            token: 0,
            unlit: Default::default(),
            unlit_set: HashSet::default(),
            tiles_now: HashSet::default(),
            tile_columns: HashMap::default(),
            light_sent: HashSet::default(),
            drawn_revision: 0,
            volume: BUILD_VOLUME,
            light_cost: ItemCost::default(),
            mesh_cost: ItemCost::default(),
            mesh_first: false,
            lighting: None,
            second: None,
            hidden: HashSet::default(),
            cuts: HashMap::default(),
            damage: HashMap::default(),
            ground: None,
            relit_cells: Vec::new(),
            relit_by_water_only: true,
            pristine: HashSet::default(),
            generated: HashMap::default(),
            stale: HashSet::default(),
            settling: HashMap::default(),
            levels_pending: Vec::new(),
            remesh_counts: [0; REMESH_CAUSES.len()],
            levels_pending_set: HashSet::default(),
            levels_after_mesh: HashSet::default(),
            level_redraws: 0,
            error: None,
        }
    }

    pub fn store(&self) -> &S {
        &self.store
    }
    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }
    pub fn source(&self) -> &G {
        &self.source
    }
    pub fn source_mut(&mut self) -> &mut G {
        &mut self.source
    }
    pub fn mesher(&self) -> &M {
        &self.mesher
    }
    pub fn mesher_mut(&mut self) -> &mut M {
        &mut self.mesher
    }
    pub fn view(&self) -> &V {
        &self.view
    }
    pub fn view_mut(&mut self) -> &mut V {
        &mut self.view
    }

    /// Lights and meshes the ring around a second place right after the near ring around the
    /// player, before the rest (the respawn preload while dead, §6.3); None: nearest the player
    /// first, alone.
    pub fn set_second_centre(&mut self, second: Option<SecondCentre>) {
        self.second = second;
    }

    pub fn on_chunk_data(&mut self, m: ChunkMessage) {
        let key = m.coord;
        self.forget(key);
        self.resyncing.remove(&key);
        match m.form {
            ChunkForm::Air => {
                self.pristine.remove(&key);
                self.generated.remove(&key);
                self.put_air(key);
            }
            ChunkForm::Explicit => {
                if let Some(voxels) = &m.voxels {
                    // Edited: its generation is asked for (kept if known: a resync's).
                    if self.pristine.remove(&key)
                        && let Some(v) = self.store.chunk_voxels(key)
                    {
                        self.generated.insert(key, v);
                    }
                    if !self.generated.contains_key(&key) && self.ground.is_some() {
                        self.source.generate_base(key);
                    }
                    self.put(key, m.revision, voxels);
                }
            }
            ChunkForm::Generated => {
                self.token += 1;
                self.generating.insert(key, (self.token, m.revision));
                self.source.generate(key, self.token);
            }
        }
    }

    /// A generation job finished.
    pub fn on_generated(&mut self, coord: Coord, token: u64, voxels: &[u16]) {
        let Some(&(current, revision)) = self.generating.get(&coord) else {
            return; // unloaded meanwhile
        };
        if current != token {
            return; // replaced meanwhile
        }
        self.generating.remove(&coord);
        self.generated.remove(&coord);
        self.pristine.insert(coord);
        self.put(coord, revision, voxels);
        for changes in self.held_edits.remove(&coord).unwrap_or_default() {
            self.apply(coord, &changes);
        }
        self.flush_relight();
    }

    /// A chunk generated for the ground items' rules ([`ChunkSource::generate_base`]): kept while
    /// it is loaded and edited, and the chunks whose mesh reads it meshed again.
    pub fn on_generated_base(&mut self, coord: Coord, voxels: &[u16]) {
        if !self.loaded.contains_key(&coord)
            || self.pristine.contains(&coord)
            || self.air.contains(&coord)
            || self.generated.contains_key(&coord)
            || voxels.len() != CHUNK_VOLUME
        {
            return;
        }
        self.generated.insert(coord, voxels.to_vec());
        for dy in -1..=1 {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let n = add(coord, [dx, dy, dz]);
                    if self.meshed.contains(&n) || self.meshing.contains_key(&n) {
                        self.dirty.mark(n);
                    }
                }
            }
        }
    }

    /// The voxel in world cell `c` as generated where its chunk is edited (its kept generation;
    /// the ground items' rules, ADR 0071). None: not edited (its voxel now is its generation) or
    /// not kept.
    pub fn generated_voxel(&self, c: [i32; 3]) -> Option<u16> {
        let key = c.map(|v| v.div_euclid(CHUNK_SIZE));
        let v = self.generated.get(&key)?;
        let l = c.map(|v| v.rem_euclid(CHUNK_SIZE));
        v.get(local_index(l[0], l[1], l[2])).copied()
    }

    /// A generation job failed: the workers are unusable. As in the TS, this drops the chunk's
    /// pending generation whatever its token.
    pub fn on_generate_failed(&mut self, coord: Coord, error: impl Into<String>) {
        self.generating.remove(&coord);
        self.held_edits.remove(&coord);
        if self.error.is_none() {
            self.error = Some(error.into());
        }
    }

    /// Every chunk held or generating, unloaded (MOON_WORLD.md §7.3: the player crossed onto another
    /// grid, whose chunks the server streams from nothing).
    pub fn unload_all(&mut self) {
        let mut all: Vec<Coord> = self
            .loaded
            .keys()
            .chain(self.generating.keys())
            .copied()
            .collect();
        all.sort();
        all.dedup();
        self.on_chunk_unload(&all);
    }

    pub fn on_chunk_unload(&mut self, coords: &[Coord]) {
        let (mut stored, mut air) = (Vec::new(), Vec::new());
        for &key in coords {
            self.forget(key);
            self.resyncing.remove(&key);
            self.unlit_set.remove(&key);
            self.light_sent.remove(&key);
            if self.lighting == Some(key) {
                self.lighting = None;
            }
            self.drawn_revision += 1;
            self.pristine.remove(&key);
            self.generated.remove(&key);
            if self.loaded.remove(&key).is_some() {
                if self.air.remove(&key) {
                    air.push(key);
                } else {
                    stored.push(key);
                }
            }
            self.dirty.remove(&key);
            self.water_meshed_at.remove(&key);
            self.meshing.remove(&key);
            self.water_meshing.remove(&key);
            self.water_meshing.remove(&key);
            self.levels_after_mesh.remove(&key);
            if self.meshed.remove(&key) {
                self.view.set_terrain_chunk(key, [0, 0, 0], None);
            }
        }
        if !stored.is_empty() || !air.is_empty() {
            self.store.unload_chunks(&stored, &air);
        }
        self.relit();
    }

    /// A VoxelModification's chunks (§6.5): applied in revision order.
    pub fn on_voxel_modification(&mut self, chunks: &[ChunkChanges]) {
        for changes in chunks {
            let key = changes.coord;
            if self.generating.contains_key(&key) {
                self.held_edits
                    .entry(key)
                    .or_default()
                    .push(changes.clone());
            } else if self.loaded.contains_key(&key) {
                self.apply(key, changes);
            }
            // Otherwise the chunk is not ours (unloaded meanwhile): the server streams it anew.
        }
        self.flush_relight();
    }

    /// The world's build volume (`WorldBounds::volume`, from its size; a 1× world's is the
    /// build's, the default).
    pub fn set_volume(&mut self, volume: BuildVolume) {
        self.volume = volume;
    }

    pub fn is_loaded(&self, coord: Coord) -> bool {
        self.loaded.contains_key(&coord)
    }

    /// Whether every chunk a box of cells covers is loaded (Air chunks included; chunks wholly
    /// outside the build volume are never streamed and count as loaded): the region tools and
    /// brushes can read it.
    pub fn box_loaded(&self, min: [i32; 3], size: [i32; 3]) -> bool {
        let lo = min.map(|v| v.div_euclid(CHUNK_SIZE));
        let hi: [i32; 3] = std::array::from_fn(|i| (min[i] + size[i] - 1).div_euclid(CHUNK_SIZE));
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                for x in lo[0]..=hi[0] {
                    if !self.is_loaded([x, y, z])
                        && self.volume.chunk_may_hold(ChunkCoord::new(x, y, z))
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Loaded and drawable (meshed, or all air): it can stand in for level 0 of the LOD (§6.6).
    /// A counter that changes whenever [`Self::drawable`] or [`Self::is_loaded`] may answer
    /// differently for some chunk: the LOD skips its selection while it and the camera hold.
    pub fn drawable_revision(&self) -> u64 {
        self.drawn_revision
    }

    pub fn drawable(&self, coord: Coord) -> bool {
        self.loaded.contains_key(&coord)
            && (self.air.contains(&coord) || self.meshed.contains(&coord))
    }

    /// Revision of a loaded chunk (Air: 0), or None.
    pub fn revision(&self, coord: Coord) -> Option<u32> {
        self.loaded.get(&coord).copied()
    }

    /// True when the chunks around `position` (±1 chunk, not wholly outside the build volume) are
    /// loaded.
    pub fn ready_around(&self, position: [f64; 3]) -> bool {
        let c = dwell_world::chunk_of_pos(position);
        let [cx, cy, cz] = [c.x, c.y, c.z];
        for y in (cy - 1).max(MIN_CHUNK_Y)..=(cy + 1).min(MAX_CHUNK_Y) {
            for z in cz - 1..=cz + 1 {
                for x in cx - 1..=cx + 1 {
                    if !self.loaded.contains_key(&[x, y, z])
                        && self.volume.chunk_may_hold(ChunkCoord::new(x, y, z))
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// The loading screen's near ring around `position` (`loading::near_ring_offsets`, the chunks
    /// not wholly outside the build volume): how many are drawable and `shown` (drawn: the LOD
    /// shows them as chunks) out of those needed. Wherever the camera looks.
    pub fn near_progress(
        &self,
        position: [f64; 3],
        offsets: &[Coord],
        mut shown: impl FnMut(Coord) -> bool,
    ) -> crate::loading::NearProgress {
        let c = dwell_world::chunk_of_pos(position);
        let mut p = crate::loading::NearProgress::default();
        for o in offsets {
            let k = [c.x + o[0], c.y + o[1], c.z + o[2]];
            if !(MIN_CHUNK_Y..=MAX_CHUNK_Y).contains(&k[1])
                || !self.volume.chunk_may_hold(ChunkCoord::from_array(k))
            {
                continue;
            }
            p.needed += 1;
            if self.drawable(k) && shown(k) {
                p.ready += 1;
            }
        }
        p
    }

    /// Lights chunks that arrived (`ChunkStore::light_chunk`), nearest to `center` first, then
    /// starts mesh jobs for changed chunks, nearest first, while the mesher has room: both within
    /// one `budget` of `now()` (`stream_budget.rs`), the light stopping short of the part kept for
    /// the mesh starts while there are chunks to mesh, so lighting doesn't starve the meshing
    /// (0.22.9 started 2–4 mesh jobs a frame at load where 0.22.8 kept 16 running). Each stops
    /// before an item its running cost estimate says would pass the deadline, and runs at least
    /// one. A chunk waits while a neighbour is still being generated or lit, so it is meshed once
    /// with its borders known rather than again when each neighbour arrives. Returns the number of
    /// jobs started.
    pub fn mesh_dirty(
        &mut self,
        center: [f64; 3],
        budget: StreamBudget,
        mut now: impl FnMut() -> f64,
    ) -> usize {
        let start = now();
        let deadline = start + budget.ms;
        self.redraw_pending_levels();
        self.rewrite_tiles_now();
        // Water redrawn from its levels alone is re-meshed once it has settled.
        let mut settled = Vec::new();
        self.settling.retain(|c, passes| {
            *passes += 1;
            let done = *passes >= WATER_SETTLE_PASSES;
            if done {
                settled.push(*c);
            }
            !done
        });
        for c in settled {
            if self.loaded.contains_key(&c) {
                self.mark_for(c, 6);
            }
        }
        let distance_to = |c: &Coord, to: [f64; 3]| -> f64 {
            let m = dwell_world::chunk_centre_m(ChunkCoord::from_array(*c));
            (0..3).map(|i| (m[i] - to[i]).powi(2)).sum()
        };
        // Nearest the player first; with a second centre, the near ring around the player, then
        // the second ring nearest its centre, then the rest.
        let me = dwell_world::chunk_of_pos(center).to_array();
        let second = self
            .second
            .map(|s| (s, dwell_world::chunk_centre_m(ChunkCoord::from_array(s.at))));
        let key = |c: &Coord| -> (u8, f64) {
            match second {
                Some((s, _)) if in_sphere(*c, me, s.near) => (0, distance_to(c, center)),
                Some((s, at)) if in_sphere(*c, s.at, s.radius) => (1, distance_to(c, at)),
                Some(_) => (2, distance_to(c, center)),
                None => (0, distance_to(c, center)),
            }
        };
        let order_of = |a: &(u8, f64), b: &(u8, f64)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
        // A frame runs one item past its deadline at most, the light's or a mesh start's, not one
        // of each (BUGS.md #72: on a phone's CPU a chunk's light and a mesh start past an 8 ms
        // deadline made `mesh_dirty` 14–17 ms). A frame whose light took it leaves it to the mesh
        // starts next, so neither starves.
        let to_mesh = self.dirty.len() > 0 && self.mesher.capacity() > self.meshing.len();
        let light_forces = !(self.mesh_first && to_mesh);
        let mut lit_past = false;
        if self.store.light_remote() {
            // A light worker's: every unlit chunk's load goes at once, nearest first; each is lit
            // (meshed) once its light is back (owner, 2026-12-01: "Light worker").
            let mut keyed: Vec<((u8, f64), Coord)> = std::mem::take(&mut self.unlit)
                .into_iter()
                .filter(|c| self.unlit_set.contains(c) && !self.light_sent.contains(c))
                .map(|c| (key(&c), c))
                .collect();
            keyed.sort_by(|a, b| order_of(&a.0, &b.0));
            for (_, c) in keyed {
                self.store.light_begin(c);
                self.light_sent.insert(c);
            }
            let back: Vec<Coord> = self
                .light_sent
                .iter()
                .copied()
                .filter(|c| !self.store.light_waiting(*c))
                .collect();
            for c in back {
                self.light_sent.remove(&c);
                self.unlit_set.remove(&c);
            }
            self.relit();
        } else if !self.unlit.is_empty() || self.lighting.is_some() {
            let light_deadline = if to_mesh {
                deadline - budget.mesh_ms
            } else {
                deadline
            };
            let mut t = start;
            let mut ran = 0;
            let order: Vec<Coord> = std::mem::take(&mut self.unlit)
                .into_iter()
                .filter(|c| self.unlit_set.contains(c))
                .collect();
            // Stable: equal distances keep their arrival order.
            let mut keyed: Vec<((u8, f64), Coord)> =
                order.into_iter().map(|c| (key(&c), c)).collect();
            keyed.sort_by(|a, b| order_of(&a.0, &b.0));
            let rest = keyed.into_iter().map(|(_, c)| c);
            let mut rest = rest.peekable();
            // A chunk's light goes on a slice (`LIGHT_SLICE_CELLS`) at a time while the next fits
            // before the deadline, across frames (BUGS.md #72: one chunk's light was 15–20 ms
            // of a frame at CPU 6×); the chunk stays unlit for meshing until it is done.
            while (self.lighting.is_some() || rest.peek().is_some())
                && self
                    .light_cost
                    .fits(ran + usize::from(!light_forces), t, light_deadline)
            {
                let c = match self.lighting {
                    Some(c) => c,
                    None => {
                        let c = rest.next().expect("peeked");
                        self.store.light_begin(c);
                        self.lighting = Some(c);
                        c
                    }
                };
                if self.store.light_resume(LIGHT_SLICE_CELLS) {
                    self.lighting = None;
                    self.unlit_set.remove(&c);
                }
                let t1 = now();
                self.light_cost.took(t1 - t);
                t = t1;
                ran += 1;
            }
            lit_past = ran > 0 && t > deadline;
            self.unlit = rest.collect();
            self.relit();
        }
        let room = self.mesher.capacity().saturating_sub(self.meshing.len());
        if self.dirty.len() == 0 || room == 0 {
            return 0;
        }
        let mut t = now();
        let ready: Vec<Coord> = self
            .dirty
            .in_order()
            .into_iter()
            .filter(|c| {
                (!self.dirty.water_only(c)
                    || self
                        .water_meshed_at
                        .get(c)
                        .is_none_or(|&at| t - at >= WATER_REMESH_MS))
                    && !self.meshing.contains_key(c)
                    && !self.unlit_set.contains(c)
                    && !NEIGHBOURS.iter().any(|d| {
                        let n = add(*c, *d);
                        self.generating.contains_key(&n) || self.unlit_set.contains(&n)
                    })
            })
            .collect();
        // Within each of those, without a second centre, a chunk in the server's view
        // (VIEW_RADIUS_CHUNKS) not drawn yet goes before the re-meshes of chunks already drawn, which show their last mesh meanwhile
        // (BUGS #54: on a long trip each chunk arriving re-meshed its drawn neighbours, and the
        // chunks just come into the view, a level-1 section's partners of the near ring's, waited
        // seconds behind them). Stable: equal distances keep their order.
        let view = dwell_protocol::world::VIEW_RADIUS_CHUNKS as i32;
        let mut keyed: Vec<((u8, f64), Coord)> = ready
            .into_iter()
            .map(|c| {
                let (class, d) = key(&c);
                let redraw =
                    second.is_some() || self.meshed.contains(&c) || !in_sphere(c, me, view);
                // A chunk queued for its water alone after those with other changes.
                let water = self.dirty.water_only(&c);
                ((4 * class + 2 * u8::from(redraw) + u8::from(water), d), c)
            })
            .collect();
        keyed.sort_by(|a, b| order_of(&a.0, &b.0));
        let mut count = 0;
        let mesh_forces = !lit_past;
        let waiting = !keyed.is_empty();
        let water_max =
            ((self.mesher.capacity() as f64 * WATER_JOBS_SHARE).floor() as usize).max(1);
        let mut water_jobs = self
            .meshing
            .keys()
            .filter(|c| self.water_meshing.contains(*c))
            .count();
        for (_, c) in keyed {
            let water = self.dirty.water_only(&c);
            if water && water_jobs >= water_max {
                continue; // the water's share of the workers is full: it waits
            }
            if count >= room
                || !self
                    .mesh_cost
                    .fits(count + usize::from(!mesh_forces), t, deadline)
            {
                break;
            }
            let urgent = !water && self.meshed.contains(&c);
            if water {
                self.water_meshed_at.insert(c, t);
                self.water_meshing.insert(c);
                water_jobs += 1;
            } else {
                self.water_meshing.remove(&c);
            }
            self.dirty.remove(&c);
            self.token += 1;
            self.meshing.insert(c, self.token);
            let padded = mask_hidden(&self.hidden, c, self.store.mesh_block(c));
            let light = self.store.mesh_light(c);
            let cuts = self.cuts_in(c);
            let damage = self.damage_in(c);
            let ground = self
                .ground
                .as_ref()
                .map(|(seed, gone)| (*seed, gone.in_chunk(c)));
            let generated = if ground.is_some() {
                self.generated_block(c, &padded)
            } else {
                Vec::new()
            };
            self.mesher.mesh(MeshJob {
                ground,
                generated,
                coord: c,
                token: self.token,
                padded,
                light,
                mirror: face_of_chunk_y(c[1]) == Face::B,
                cuts,
                damage,
                urgent,
            });
            count += 1;
            let t1 = now();
            self.mesh_cost.took(t1 - t);
            t = t1;
        }
        if count > 0 {
            self.mesh_first = false;
        } else if waiting && lit_past {
            self.mesh_first = true;
        }
        count
    }

    /// `padded` (chunk `c`'s sky volume, `dwell_world::SKY_EXTENT` from `SKY_APRON` below its
    /// corner) with the edited chunks it reads as generated; empty where none is edited or it is
    /// not a sky volume.
    fn generated_block(&self, c: Coord, padded: &[u16]) -> Vec<u16> {
        use dwell_world::{SKY_APRON, SKY_EXTENT, SKY_VOLUME};
        if padded.len() != SKY_VOLUME || self.generated.is_empty() {
            return Vec::new();
        }
        let o: [i32; 3] = std::array::from_fn(|k| c[k] * CHUNK_SIZE - SKY_APRON[k]);
        let lo: [i32; 3] = std::array::from_fn(|k| o[k].div_euclid(CHUNK_SIZE));
        let hi: [i32; 3] =
            std::array::from_fn(|k| (o[k] + SKY_EXTENT[k] - 1).div_euclid(CHUNK_SIZE));
        let mut out: Option<Vec<u16>> = None;
        for cy in lo[1]..=hi[1] {
            for cz in lo[2]..=hi[2] {
                for cx in lo[0]..=hi[0] {
                    let Some(v) = self.generated.get(&[cx, cy, cz]) else {
                        continue;
                    };
                    let out = out.get_or_insert_with(|| padded.to_vec());
                    let base = [cx * CHUNK_SIZE, cy * CHUNK_SIZE, cz * CHUNK_SIZE];
                    for y in 0..SKY_EXTENT[1] {
                        let ly = o[1] + y - base[1];
                        if !(0..CHUNK_SIZE).contains(&ly) {
                            continue;
                        }
                        for z in 0..SKY_EXTENT[2] {
                            let lz = o[2] + z - base[2];
                            if !(0..CHUNK_SIZE).contains(&lz) {
                                continue;
                            }
                            for x in 0..SKY_EXTENT[0] {
                                let lx = o[0] + x - base[0];
                                if (0..CHUNK_SIZE).contains(&lx) {
                                    out[(x + SKY_EXTENT[0] * (z + SKY_EXTENT[2] * y)) as usize] =
                                        v[local_index(lx, ly, lz)];
                                }
                            }
                        }
                    }
                }
            }
        }
        out.unwrap_or_default()
    }

    /// A mesh job finished.
    pub fn on_meshed(&mut self, coord: Coord, token: u64, meshes: M::Meshes) {
        if self.meshing.get(&coord) != Some(&token) {
            return; // unloaded or superseded meanwhile
        }
        self.meshing.remove(&coord);
        self.water_meshing.remove(&coord);
        let water_moved = self.levels_after_mesh.remove(&coord);
        // its tile is the job's snapshot now: the next one is built whole, not patched over it
        self.tile_columns.insert(coord, None);
        if self.stale.remove(&coord) {
            return; // a cell in it was hidden or shown since: meshed again
        }
        if !self.loaded.contains_key(&coord) || self.air.contains(&coord) {
            return;
        }
        self.view
            .set_terrain_chunk(coord, coord.map(|c| c * CHUNK_SIZE), Some(meshes));
        self.drawn_revision += 1;
        self.meshed.insert(coord);
        // its water changed again while it was meshed: its tile from the water as it is now, not
        // the job's older snapshot
        if self.view.draws_tiles() && self.dirty.contains(&coord) {
            self.rewrite_tile(coord);
        }
        // Its water changed while it was meshed: its surface from its levels now, as a level
        // change would have (queued for the frame's mesh pump).
        if water_moved && !self.dirty.contains(&coord) && self.levels_pending_set.insert(coord) {
            self.levels_pending.push(coord);
        }
    }

    /// Sets world cell `cell`'s cut (none: uncut), as the server sent it (ADR 0067 §11): its
    /// chunk is meshed again with the cell carved (a job in flight for it is dropped).
    pub fn set_cut(&mut self, cell: [i32; 3], cut: Option<dwell_protocol::chopping::Cut>) {
        let changed = match cut.filter(|c| !c.is_empty()) {
            Some(c) => self.cuts.insert(cell, c) != Some(c),
            None => self.cuts.remove(&cell).is_some(),
        };
        if !changed {
            return;
        }
        let k = cell.map(|v| v.div_euclid(CHUNK_SIZE));
        if self.loaded.contains_key(&k) && !self.air.contains(&k) {
            self.dirty.mark(k);
            if self.meshing.contains_key(&k) {
                self.stale.insert(k);
            }
        }
    }

    /// Draws the ground items scattered from `seed` (ADR 0071; the server keeps them): every
    /// chunk is meshed again with them.
    pub fn set_ground(&mut self, seed: u64) {
        if self.ground.as_ref().is_some_and(|(s, _)| *s == seed) {
            return;
        }
        let gone = self.ground.take().map(|(_, g)| g).unwrap_or_default();
        self.ground = Some((seed, gone));
        let all: Vec<Coord> = self.loaded.keys().copied().collect();
        for k in all {
            self.remesh(k);
        }
    }

    /// The ground items' seed and gone cells (none: not drawn).
    pub fn ground(&self) -> Option<&(u64, dwell_world::ground::GroundGone)> {
        self.ground.as_ref()
    }

    /// Ground items gone (the server's `GroundGone`): their chunks are meshed again without them.
    pub fn ground_gone(&mut self, cells: &[[i32; 3]]) {
        let Some((_, gone)) = &mut self.ground else {
            return;
        };
        let mut chunks = Vec::new();
        for &c in cells {
            if gone.insert(c) {
                chunks.push(c.map(|v| v.div_euclid(CHUNK_SIZE)));
            }
        }
        chunks.sort_unstable();
        chunks.dedup();
        for k in chunks {
            self.remesh(k);
        }
    }

    /// Chunk `k` is meshed again (a job in flight for it is superseded).
    fn remesh(&mut self, k: Coord) {
        if self.loaded.contains_key(&k) && !self.air.contains(&k) {
            self.dirty.mark(k);
            if self.meshing.contains_key(&k) {
                self.stale.insert(k);
            }
        }
    }

    /// The damage drawn on `cell`, if any.
    pub fn damage_at(&self, cell: [i32; 3]) -> Option<&dwell_protocol::damage::DamageView> {
        self.damage.get(&cell)
    }

    /// Sets world cell `cell`'s damage (none: undamaged), as the server sent it
    /// (docs/BLOCK_DAMAGE.md): its chunk is meshed again with the marks drawn.
    pub fn set_damage(
        &mut self,
        cell: [i32; 3],
        damage: Option<dwell_protocol::damage::DamageView>,
    ) {
        let changed = match damage {
            // Every bite seen stays (BUGS.md #188): the wire holds only the newest few marks.
            Some(d) => {
                let seen = match self.damage.get(&cell) {
                    Some(old) => old.seen_after(&d),
                    None => d,
                };
                self.damage.insert(cell, seen.clone()) != Some(seen)
            }
            None => self.damage.remove(&cell).is_some(),
        };
        if !changed {
            return;
        }
        // Its chunk, and a neighbour it borders: that one's faces against it draw once its
        // mask carves into them (BUGS.md #187).
        let k = cell.map(|v| v.div_euclid(CHUNK_SIZE));
        let l = cell.map(|v| v.rem_euclid(CHUNK_SIZE));
        let mut chunks = vec![k];
        for a in 0..3 {
            for (edge, step) in [(0, -1), (CHUNK_SIZE - 1, 1)] {
                if l[a] == edge {
                    let mut n = k;
                    n[a] += step;
                    chunks.push(n);
                }
            }
        }
        for k in chunks {
            if self.loaded.contains_key(&k) && !self.air.contains(&k) {
                self.dirty.mark(k);
            }
        }
    }

    /// The damaged cells in chunk `c` and its one-cell border, chunk-local (a mesh job's `damage`;
    /// the border's let its faces against them draw, BUGS.md #187).
    fn damage_in(&self, c: Coord) -> Vec<([i32; 3], dwell_protocol::damage::DamageView)> {
        if self.damage.is_empty() {
            return Vec::new();
        }
        let o = c.map(|v| v * CHUNK_SIZE);
        let mut out: Vec<_> = self
            .damage
            .iter()
            .filter(|(w, _)| (0..3).all(|k| (-1..=CHUNK_SIZE).contains(&(w[k] - o[k]))))
            .map(|(w, d)| ([w[0] - o[0], w[1] - o[1], w[2] - o[2]], d.clone()))
            .collect();
        out.sort_by_key(|(l, _)| *l);
        out
    }

    /// The cuts in chunk `c`, chunk-local (a mesh job's `cuts`).
    fn cuts_in(&self, c: Coord) -> Vec<([i32; 3], dwell_protocol::chopping::Cut)> {
        if self.cuts.is_empty() {
            return Vec::new();
        }
        let o = c.map(|v| v * CHUNK_SIZE);
        let mut out: Vec<_> = self
            .cuts
            .iter()
            .filter(|(w, _)| (0..3).all(|k| w[k].div_euclid(CHUNK_SIZE) == c[k]))
            .map(|(w, cut)| ([w[0] - o[0], w[1] - o[1], w[2] - o[2]], *cut))
            .collect();
        out.sort_by_key(|(l, _)| *l);
        out
    }

    /// Leaves world `cells` out of the terrain meshes (`hide`), or draws them again: the chunks
    /// whose mesh block holds one mesh again, and a job in flight for one is dropped.
    pub fn hide_cells(&mut self, cells: &[[i32; 3]], hide: bool) {
        for &c in cells {
            let changed = if hide {
                self.hidden.insert(c)
            } else {
                self.hidden.remove(&c)
            };
            if !changed {
                continue;
            }
            for k in chunks_holding(c) {
                if self.loaded.contains_key(&k) && !self.air.contains(&k) {
                    self.dirty.mark(k);
                    if self.meshing.contains_key(&k) {
                        self.stale.insert(k);
                    }
                }
            }
        }
    }

    /// Whether the terrain draws `cells` as they are now: the chunk holding each has no mesh job
    /// waiting or in flight (or isn't drawn here).
    pub fn cells_drawn(&self, cells: &[[i32; 3]]) -> bool {
        cells.iter().all(|c| {
            let k = c.map(|v| v.div_euclid(CHUNK_SIZE));
            !self.loaded.contains_key(&k)
                || !(self.dirty.contains(&k) || self.meshing.contains_key(&k))
        })
    }

    /// How the streamer holds `coord` (the streaming report).
    pub fn chunk_status(&self, coord: Coord) -> ChunkStatus {
        let loaded = self.loaded.contains_key(&coord);
        let dirty = self.dirty.contains(&coord);
        let in_volume = |c: Coord| {
            (MIN_CHUNK_Y..=MAX_CHUNK_Y).contains(&c[1])
                && self.volume.chunk_may_hold(ChunkCoord::from_array(c))
        };
        let neighbours = NEIGHBOURS.iter().map(|d| add(coord, *d));
        ChunkStatus {
            loaded,
            air: self.air.contains(&coord),
            generating: self.generating.contains_key(&coord),
            lit: loaded && !self.unlit_set.contains(&coord),
            meshed: self.meshed.contains(&coord),
            meshing: self.meshing.contains_key(&coord),
            dirty,
            dirty_position: dirty
                .then(|| self.dirty.in_order().iter().position(|c| *c == coord))
                .flatten(),
            drawable: self.drawable(coord),
            waits_on: neighbours
                .clone()
                .filter(|n| self.generating.contains_key(n) || self.unlit_set.contains(n))
                .collect(),
            missing: neighbours
                .filter(|n| {
                    in_volume(*n)
                        && !self.loaded.contains_key(n)
                        && !self.generating.contains_key(n)
                })
                .collect(),
            settling: self.settling.contains_key(&coord),
        }
    }

    /// Chunks waiting to be lit (`mesh_dirty` lights them nearest first).
    pub fn unlit_len(&self) -> usize {
        self.unlit_set.len()
    }

    /// Chunks whose water surface waits to settle before a re-mesh.
    pub fn settling_len(&self) -> usize {
        self.settling.len()
    }

    pub fn stats(&self) -> StreamStats {
        StreamStats {
            loaded: self.loaded.len(),
            generating: self.generating.len(),
            meshed: self.meshed.len(),
            dirty: self.dirty.len(),
            meshing: self.meshing.len(),
            resyncs: self.resyncs,
        }
    }

    fn put(&mut self, key: Coord, revision: u32, voxels: &[u16]) {
        self.store.set_chunk(key, revision, voxels);
        self.drawn_revision += 1;
        self.air.remove(&key);
        self.loaded.insert(key, revision);
        self.mark_for(key, 8);
        self.neighbours_changed(key);
        self.queue_light(key);
    }

    /// The chunk arrived: lit later, within `mesh_dirty`'s budget.
    fn queue_light(&mut self, key: Coord) {
        if !self.store.keeps_light() {
            return;
        }
        // Its light part way read the voxels it had (the store finishes it before they change):
        // lit again from the start.
        if self.lighting == Some(key) {
            self.lighting = None;
            self.unlit.push_back(key);
            return;
        }
        // Its load sent to a light worker with the voxels it had: sent again.
        if self.light_sent.remove(&key) {
            self.unlit.push_back(key);
            return;
        }
        if self.unlit_set.insert(key) {
            self.unlit.push_back(key);
        }
    }

    /// Marks the chunks whose flood light changed for meshing (docs/DAY_NIGHT.md §11): light
    /// reaches farther than the neighbours (a roof darkens the column under it all the way down).
    /// [`Self::relit`] after the water alone changed (levels, the wet front, blocks flooded or
    /// drained): a shown chunk whose light it changed waits as moving water does
    /// (`WATER_SETTLE_PASSES` with no further change) and is meshed once then, rather than at
    /// every write of a moving flood (owner, 2026-11-24: "so many chunk re-meshes").
    fn relit_by_water(&mut self) {
        for c in self.store.light_changed() {
            if !self.loaded.contains_key(&c) || self.air.contains(&c) {
                continue;
            }
            if self.meshed.contains(&c) && !self.dirty.contains(&c) {
                self.settling.insert(c, 0);
            } else {
                self.mark_for(c, 7);
            }
        }
    }

    fn relit(&mut self) {
        for c in self.store.light_changed() {
            if self.loaded.contains_key(&c) && !self.air.contains(&c) {
                self.mark_for(c, 7);
            }
        }
    }

    /// An all-air chunk: the client sim reads a missing chunk as air, so nothing is stored.
    fn put_air(&mut self, key: Coord) {
        let replaced = self.loaded.contains_key(&key) && !self.air.contains(&key);
        if replaced {
            self.store.remove_chunk(key);
        }
        self.drawn_revision += 1;
        self.loaded.insert(key, 0);
        if self.air.insert(key) {
            self.queue_light(key);
        }
        self.dirty.remove(&key);
        self.meshing.remove(&key);
        self.water_meshing.remove(&key);
        if self.meshed.remove(&key) {
            self.view.set_terrain_chunk(key, [0, 0, 0], None);
        }
        if replaced {
            self.neighbours_changed(key);
        }
    }

    /// Writes cells on the client alone (edit prediction, §6.5): in loaded chunks only (an Air
    /// chunk is stored from then on), each chunk keeping its revision, remeshed like a
    /// modification. Cells of chunks not loaded, or still generating, are left. The cells written.
    pub fn set_local(&mut self, cells: &[([i32; 3], u16)]) -> usize {
        let mut by_chunk: Vec<ChunkChanges> = Vec::new();
        for &(c, m) in cells {
            let key = c.map(|v| v.div_euclid(CHUNK_SIZE));
            let Some(&revision) = self.loaded.get(&key) else {
                continue;
            };
            if self.generating.contains_key(&key) {
                continue;
            }
            let l = c.map(|v| v.rem_euclid(CHUNK_SIZE));
            let change = dwell_protocol::VoxelChange {
                index: (l[0] | l[1] << 5 | l[2] << 10) as u16,
                material: m,
            };
            match by_chunk.iter_mut().find(|ch| ch.coord == key) {
                Some(ch) => ch.changes.push(change),
                None => by_chunk.push(ChunkChanges {
                    coord: key,
                    revision,
                    changes: vec![change],
                }),
            }
        }
        let mut n = 0;
        for changes in by_chunk {
            n += changes.changes.len();
            self.write(changes.coord, &changes);
        }
        self.flush_relight();
        n
    }

    /// Applies one chunk's changes if they are the next revision; a gap asks for a resync.
    fn apply(&mut self, key: Coord, changes: &ChunkChanges) {
        let Some(&revision) = self.loaded.get(&key) else {
            return;
        };
        if self.resyncing.contains(&key) {
            return; // a resync brings the current state
        }
        if changes.revision <= revision {
            return; // stale
        }
        if changes.revision != revision + 1 {
            self.resyncing.insert(key);
            self.resyncs += 1;
            (self.resync)(&[changes.coord]);
            return;
        }
        self.write(key, changes);
    }

    /// Writes a loaded chunk's changes (it takes their revision) and marks it and the neighbours
    /// they touch for meshing.
    fn write(&mut self, key: Coord, changes: &ChunkChanges) {
        self.drawn_revision += 1;
        if self.air.remove(&key) {
            self.store.set_chunk(changes.coord, 0, &[0; CHUNK_VOLUME]);
            self.generated.insert(key, vec![0; CHUNK_VOLUME]);
        } else if self.pristine.remove(&key)
            && let Some(v) = self.store.chunk_voxels(key)
        {
            // Its first edit: its voxels till now are its generation (ADR 0071's rules read it).
            self.generated.insert(key, v);
        }
        // Only the water changes (each cell air or liquid before and after, one liquid where both
        // are: a level, or the wet front advancing or drying, no block placed or broken): the
        // chunk and the neighbours it touches may redraw their surface tiles instead.
        // Blocks only flooded or drained among them (a flood rising past ramps): this chunk is
        // made again (its mesh draws a flooded block's water), its neighbours take it as water.
        let (mut levels_only, mut floods) = (!changes.changes.is_empty(), false);
        for v in &changes.changes {
            match self.store.voxel(key, v.index) {
                Some(old) if water_only(old, v.material) => {}
                Some(old) if floods_only(old, v.material) => floods = true,
                _ => {
                    levels_only = false;
                    floods = false;
                    break;
                }
            }
        }
        let near_levels_only = levels_only;
        let levels_only = levels_only && !floods;
        self.store.edit_chunk_unlit(changes, &mut self.relit_cells);
        self.loaded.insert(key, changes.revision);
        if !(levels_only && self.levels_later(key)) {
            let cause = if levels_only {
                3
            } else if floods {
                1
            } else {
                0
            };
            self.mark_for(changes.coord, cause);
        }
        // Neighbours whose mesh block holds a changed voxel, diagonals included: their border
        // faces, and their baked ambient light, whose sky rays read `SKY_APRON` cells past their
        // borders (`ChunkStore::mesh_block`), may change. In the order first touched.
        // Water alone (levels, the wet front, blocks flooded or drained) stops no sky ray (only
        // solid, opaque cubes do, dwell-mesh sky.rs): it changes a neighbour's mesh only at the
        // face they share, so only a cell on this chunk's edge reaches one (owner, 2026-11-24: a
        // flood re-meshed every chunk within the sky apron of each write).
        let apron = if near_levels_only {
            [1, 1, 1]
        } else {
            dwell_world::SKY_APRON
        };
        let mut touched: Vec<Coord> = Vec::with_capacity(7);
        for v in &changes.changes {
            let index = i32::from(v.index);
            let local = [index & 31, (index >> 5) & 31, (index >> 10) & 31];
            // Per axis, the neighbours (−1, 0, +1) whose apron reaches the voxel.
            let sides = |a: usize| {
                [
                    (local[a] < apron[a]).then_some(-1),
                    Some(0),
                    (local[a] >= CHUNK_SIZE - apron[a]).then_some(1),
                ]
            };
            for dz in sides(2).into_iter().flatten() {
                for dy in sides(1).into_iter().flatten() {
                    for dx in sides(0).into_iter().flatten() {
                        let n = [dx, dy, dz];
                        if n != [0, 0, 0] && !touched.contains(&n) {
                            touched.push(n);
                        }
                    }
                }
            }
        }
        for n in touched {
            let c = add(changes.coord, n);
            if self.loaded.contains_key(&c)
                && !self.air.contains(&c)
                && !(near_levels_only && self.levels_later(c))
            {
                self.mark_for(c, if near_levels_only { 4 } else { 2 });
            }
        }
        self.relit_by_water_only &= near_levels_only;
        // Its tile and its neighbours' rewritten now from the water as it is (the heightfield),
        // whatever re-mesh they wait for: a re-mesh's tile is its job's snapshot, older than its
        // neighbours' rewritten tiles, and the seams between them opened.
        // A neighbour's tile reads this chunk's edge columns only (its padded ring): it is
        // rewritten when a changed cell lies on the edge it shares, not for every change (each
        // of the eight rewritten every time was most of a flood's main-thread time, owner's
        // step 1, 2026-12-02).
        // Each tile is patched where the water changed: the columns noted here (the changed
        // cells' in it, its ring's in the neighbours beside it); one over or under it is rebuilt.
        if near_levels_only && self.view.draws_tiles() {
            self.tiles_now.insert(key);
            for n in ring_neighbours(&changes.changes) {
                self.tiles_now
                    .insert([key[0] + n[0], key[1], key[2] + n[1]]);
            }
            for v in &changes.changes {
                let i = i32::from(v.index);
                let (x, y, z) = (i & 31, (i >> 5) & 31, (i >> 10) & 31);
                let sides = |a: i32| {
                    [
                        (a == 0).then_some(-1),
                        Some(0),
                        (a == CHUNK_SIZE - 1).then_some(1),
                    ]
                };
                // a column's tile texel reads that column only (one row past the chunk too): the
                // chunks over and under read this row-0 or row-31 cell in the same column
                for dy in sides(y).into_iter().flatten() {
                    for dz in sides(z).into_iter().flatten() {
                        for dx in sides(x).into_iter().flatten() {
                            let (px, pz) = (x - CHUNK_SIZE * dx + 1, z - CHUNK_SIZE * dz + 1);
                            let column = (px + PAD as i32 * pz) as usize;
                            self.note_tile_column([key[0] + dx, key[1] + dy, key[2] + dz], column);
                        }
                    }
                }
            }
        }
    }

    /// Chunk `c`'s tile columns changed since its last build, taken (none: build it whole).
    fn changed_tile_columns(&mut self, c: Coord) -> Option<Vec<usize>> {
        let bits = self.tile_columns.remove(&c).flatten()?;
        Some(
            (0..PAD * PAD)
                .filter(|&i| bits[i / 64] & (1 << (i % 64)) != 0)
                .collect(),
        )
    }

    /// Notes padded column `column` of chunk `c`'s tile as changed since its last build (a chunk
    /// already to be rebuilt whole stays so).
    fn note_tile_column(&mut self, c: Coord, column: usize) {
        // a bit a column: a flood notes thousands of cells a frame
        if let Some(bits) = self
            .tile_columns
            .entry(c)
            .or_insert_with(|| Some(vec![0; (PAD * PAD).div_ceil(64)]))
        {
            bits[column / 64] |= 1 << (column % 64);
        }
    }

    /// Relights the cells the writes since the last call changed, all together (`ChunkStore::
    /// relight`), and queues the chunks whose light changed.
    fn flush_relight(&mut self) {
        let cells = std::mem::take(&mut self.relit_cells);
        self.store.relight(&cells);
        if std::mem::replace(&mut self.relit_by_water_only, true) {
            self.relit_by_water();
        } else {
            self.relit();
        }
    }

    /// Queues chunk `c` for a re-mesh, counting why (`REMESH_CAUSES[cause]`) if it wasn't queued.
    fn mark_for(&mut self, c: Coord, cause: usize) {
        if !self.dirty.contains(&c) {
            self.remesh_counts[cause] += 1;
        }
        // flood, busy, busy.near, levels.view, settled: the water's alone
        if matches!(cause, 1 | 3..=6) {
            self.dirty.mark_water(c);
        } else {
            self.dirty.mark(c);
        }
    }

    /// The re-mesh counts by cause since the last call ([`REMESH_CAUSES`]; the dev tools).
    pub fn take_remesh_counts(&mut self) -> [u64; REMESH_CAUSES.len()] {
        std::mem::take(&mut self.remesh_counts)
    }

    /// Whether chunk `c`'s water surface may be redrawn alone, at the next `mesh_dirty` (queued
    /// once however many writes touch it before then): its shown mesh is current. Whether the view
    /// can is asked there; if not, it is re-meshed then.
    fn levels_later(&mut self, c: Coord) -> bool {
        // Queued for a mesh: the job reads its water as it is then. Its job running: its surface
        // is redrawn from its levels when it lands (the shown mesh leaves the water's tops and
        // sides to the tile).
        if self.dirty.contains(&c) {
            return true;
        }
        if self.meshing.contains_key(&c) {
            self.levels_after_mesh.insert(c);
            return true;
        }
        if !self.meshed.contains(&c) {
            return false;
        }
        if self.levels_pending_set.insert(c) {
            self.levels_pending.push(c);
        }
        true
    }

    /// The water surfaces queued by [`Self::levels_later`]: each redrawn from its levels, or
    /// re-meshed if it no longer can be.
    fn redraw_pending_levels(&mut self) {
        let pending = std::mem::take(&mut self.levels_pending);
        self.levels_pending_set.clear();
        for c in pending {
            if !self.loaded.contains_key(&c) || self.air.contains(&c) || self.dirty.contains(&c) {
                continue; // queued for a mesh since: it reads the water as it is
            }
            if self.meshing.contains_key(&c) {
                self.levels_after_mesh.insert(c);
                continue;
            }
            if self.levels_only(c) {
                self.tiles_now.remove(&c); // redrawn now already
            } else {
                self.mark_for(c, 5);
            }
        }
    }

    /// Rewrites the changed chunks' tiles from the water as it is now ([`Self::tiles_now`]).
    fn rewrite_tiles_now(&mut self) {
        let now: Vec<Coord> = self.tiles_now.drain().collect();
        for c in now {
            self.rewrite_tile(c);
        }
    }

    /// Rewrites chunk `c`'s tile from its water as it is now, if it is shown.
    fn rewrite_tile(&mut self, c: Coord) {
        if !self.meshed.contains(&c) || !self.loaded.contains_key(&c) || self.air.contains(&c) {
            return;
        }
        // the padded chunk: what lies over and under it is read from the stacked chunks' tiles
        // when drawn (`dwell_mesh::heightfield::StackedTiles`)
        let padded = self.store.padded_chunk(c);
        let columns = self.changed_tile_columns(c);
        let light = self.store.light_reader(c);
        let mirror = face_of_chunk_y(c[1]) == Face::B;
        self.view
            .set_water_levels(c, &padded, &*light, mirror, columns.as_deref());
    }

    /// Redraws chunk `c`'s water surface alone (its tile) when the view can and the chunk's
    /// shown mesh is current; it is re-meshed once its water settles ([`WATER_SETTLE_PASSES`]).
    fn levels_only(&mut self, c: Coord) -> bool {
        if !self.meshed.contains(&c) || self.dirty.contains(&c) || self.meshing.contains_key(&c) {
            return false;
        }
        // the padded chunk: what lies over and under it is read from the stacked chunks' tiles
        // when drawn (`dwell_mesh::heightfield::StackedTiles`)
        let padded = self.store.padded_chunk(c);
        let columns = self.changed_tile_columns(c);
        let light = self.store.light_reader(c);
        let mirror = face_of_chunk_y(c[1]) == Face::B;
        if !self
            .view
            .set_water_levels(c, &padded, &*light, mirror, columns.as_deref())
        {
            return false;
        }
        self.settling.insert(c, 0);
        self.level_redraws += 1;
        true
    }

    /// Chunks redrawn from their water levels alone, without a re-mesh (telemetry, tests).
    pub fn level_redraws(&self) -> u64 {
        self.level_redraws
    }

    /// Neighbours' border faces may now be hidden (or exposed) by this chunk, and their adaptive
    /// blocks' shapes changed (diagonal neighbours too).
    fn neighbours_changed(&mut self, coord: Coord) {
        for d in AROUND {
            let n = add(coord, d);
            if self.loaded.contains_key(&n) && !self.air.contains(&n) {
                self.dirty.mark(n);
            }
        }
    }

    /// Drops a pending generation of the chunk (the new message or an unload supersedes it).
    fn forget(&mut self, key: Coord) {
        self.held_edits.remove(&key);
        if self.generating.remove(&key).is_some() {
            self.source.cancel(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_from_neighbours_equals_reading_each_voxel() {
        // A generated world (flat terrain: ground at the chunk border) with edits scattered over
        // the chunk and all its neighbours, and a streamed one with chunks missing (air).
        let mut flat = VoxelWorld::flat();
        let mut seed = 0x9e37_79b9_u32;
        let mut rand = move |n: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % n as u32) as i32
        };
        for _ in 0..4000 {
            let (x, y, z) = (rand(96) - 48, rand(96) - 48, rand(96) - 48);
            flat.set_voxel(x, y, z, (1 + rand(5)) as u16);
        }
        let mut streamed = VoxelWorld::streamed();
        let mut chunk = Chunk::default();
        for i in 0..CHUNK_VOLUME {
            chunk.set_at(i, (i % 7) as u16);
        }
        streamed.put(ChunkCoord::new(0, 0, 0), chunk.clone());
        streamed.put(ChunkCoord::new(1, 0, 0), chunk.clone());
        streamed.put(ChunkCoord::new(0, -1, 1), chunk);
        check_padding(&mut flat, [0, 0, 0]);
        check_padding(&mut flat, [-1, -1, 0]);
        check_padding(&mut streamed, [0, 0, 0]);
    }

    #[test]
    fn a_water_chunk_at_the_streamed_edge_has_no_wall_into_the_unknown() {
        // docs/BUGS.md 8: a chunk of water whose horizontal neighbours aren't loaded (beyond the
        // streamed sphere) read air beyond its border and meshed the water's side there: rows of
        // dark blue rectangles across lakes and the sea. Its apron goes on with the water instead;
        // the ground and the air over the water stay as they were.
        let water = dwell_blocks::require("dwell:water");
        let stone = dwell_blocks::require("dwell:stone");
        let n = CHUNK_SIZE;
        let mut chunk = Chunk::default();
        for y in 0..n {
            for z in 0..n {
                for x in 0..n {
                    let v = if y < 4 {
                        stone
                    } else if y < 20 {
                        water
                    } else {
                        0
                    };
                    chunk.set_at(local_index(x, y, z), v);
                }
            }
        }
        let mut streamed = VoxelWorld::streamed();
        streamed.put(ChunkCoord::new(0, 0, 0), chunk);
        let padded = padded_from_neighbours(&mut streamed, [0, 0, 0]);
        for (x, z) in [(-1, 5), (n, 5), (7, -1), (7, n), (-1, -1), (n, n)] {
            assert_eq!(
                padded[padded_index(x, 10, z)],
                water,
                "water beside at ({x}, {z})"
            );
            assert_eq!(
                padded[padded_index(x, 2, z)],
                0,
                "the ground's border as before"
            );
            assert_eq!(padded[padded_index(x, 25, z)], 0, "air over the water");
        }
        // Over and under (no chunk there), air as before: the surface is drawn.
        assert_eq!(padded[padded_index(5, n, 5)], 0);
        assert_eq!(padded[padded_index(5, -1, 5)], 0);
    }

    fn check_padding(world: &mut VoxelWorld, coord: Coord) {
        let fast = padded_from_neighbours(world, coord);
        let origin = coord.map(|c| c * CHUNK_SIZE);
        let p = PAD as i32;
        let n = CHUNK_SIZE;
        for y in -1..p - 1 {
            for z in -1..p - 1 {
                for x in -1..p - 1 {
                    let mut at = |x: i32, y: i32, z: i32| {
                        let c = [origin[0] + x, origin[1] + y, origin[2] + z];
                        (
                            world
                                .find(dwell_world::chunk_of(c[0], c[1], c[2]))
                                .is_some(),
                            world.get_voxel(c[0], c[1], c[2]),
                        )
                    };
                    let (loaded, v) = at(x, y, z);
                    // Where the chunk is missing beside the chunk's own column, a fluid at its
                    // edge goes on (continue_fluids_into_missing); else it reads as each voxel.
                    let (own_loaded, edge) = at(x.clamp(0, n - 1), y, z.clamp(0, n - 1));
                    let fluid =
                        |s: u16| dwell_blocks::info(s).liquid || dwell_blocks::info(s).flooded;
                    let horizontal = !(0..n).contains(&x) || !(0..n).contains(&z);
                    let want = if !loaded && horizontal && own_loaded && fluid(edge) {
                        edge
                    } else {
                        v
                    };
                    assert_eq!(
                        fast[padded_index(x, y, z)],
                        want,
                        "{coord:?} at {x},{y},{z}"
                    );
                }
            }
        }
    }
    use dwell_protocol::VoxelChange;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Chunk source whose jobs the test completes by hand.
    #[derive(Default)]
    struct ManualSource {
        jobs: HashMap<Coord, u64>,
        cancelled: Vec<Coord>,
        /// Chunks asked for as generated (`generate_base`).
        bases: Vec<Coord>,
    }
    impl ManualSource {
        fn pending(&self) -> usize {
            self.jobs.len()
        }
    }
    impl ChunkSource for ManualSource {
        fn generate(&mut self, coord: Coord, token: u64) {
            self.jobs.insert(coord, token);
        }
        fn cancel(&mut self, coord: Coord) -> bool {
            self.cancelled.push(coord);
            self.jobs.remove(&coord).is_some()
        }
        fn generate_base(&mut self, coord: Coord) {
            self.bases.push(coord);
        }
    }

    #[derive(Default)]
    struct FakeStore {
        /// coord → (revision, first voxel)
        chunks: HashMap<Coord, (u32, u16)>,
        /// The chunks its next edit's light changes (`light_changed`).
        light_next: Vec<Coord>,
        edits: Vec<(Coord, u32, Vec<u16>)>,
        meshed_from: Vec<Coord>,
        /// A flood light whose lighting of a chunk takes 10 ms of this clock.
        light_clock: Option<Rc<std::cell::Cell<f64>>>,
        lit: Vec<Coord>,
        /// Each `unload_chunks` call: (stored, air).
        unloads: Vec<(Vec<Coord>, Vec<Coord>)>,
        /// What every padded block holds.
        fill: u16,
        /// A resumable light (BUGS.md #72): a chunk's light is this many 1 ms slices (0: lit at
        /// once in `light_chunk`), and the slices left of the one begun.
        light_slices: usize,
        slices_left: Option<(Coord, usize)>,
    }
    impl ChunkStore for FakeStore {
        fn light_begin(&mut self, coord: Coord) {
            if self.light_slices == 0 {
                self.light_chunk(coord);
            } else {
                self.slices_left = Some((coord, self.light_slices));
            }
        }
        fn light_resume(&mut self, _steps: usize) -> bool {
            let Some((c, left)) = self.slices_left else {
                return true;
            };
            if let Some(clock) = &self.light_clock {
                clock.set(clock.get() + 1.0);
            }
            if left <= 1 {
                self.slices_left = None;
                self.lit.push(c);
                true
            } else {
                self.slices_left = Some((c, left - 1));
                false
            }
        }
        fn keeps_light(&self) -> bool {
            self.light_clock.is_some()
        }
        fn light_chunk(&mut self, coord: Coord) {
            self.lit.push(coord);
            if let Some(c) = &self.light_clock {
                // The whole light at once: a resumable one's slices, or 10 ms.
                let ms = if self.light_slices == 0 {
                    10.0
                } else {
                    self.light_slices as f64
                };
                c.set(c.get() + ms);
            }
        }
        fn unload_chunks(&mut self, stored: &[Coord], air: &[Coord]) {
            for c in stored {
                self.chunks.remove(c);
            }
            self.unloads.push((stored.to_vec(), air.to_vec()));
        }
        fn set_chunk(&mut self, coord: Coord, revision: u32, voxels: &[u16]) {
            self.chunks.insert(coord, (revision, voxels[0]));
        }
        fn voxel(&mut self, coord: Coord, _index: u16) -> Option<u16> {
            self.chunks.get(&coord).map(|c| c.1)
        }
        fn remove_chunk(&mut self, coord: Coord) {
            self.chunks.remove(&coord);
        }
        fn light_changed(&mut self) -> Vec<Coord> {
            std::mem::take(&mut self.light_next)
        }
        fn edit_chunk_unlit(&mut self, c: &ChunkChanges, _relit: &mut Vec<[i32; 3]>) {
            let pairs = c
                .changes
                .iter()
                .flat_map(|v| [v.index, v.material])
                .collect();
            self.edits.push((c.coord, c.revision, pairs));
            if let Some(chunk) = self.chunks.get_mut(&c.coord) {
                chunk.0 = c.revision;
            }
        }
        fn padded_chunk(&mut self, coord: Coord) -> Vec<u16> {
            self.meshed_from.push(coord);
            vec![self.fill; PADDED_VOLUME]
        }
    }

    /// Mesher whose jobs finish on [`flush`] (as the TS InlineMesher's promises did).
    #[derive(Default)]
    struct FakeMesher {
        capacity: Option<usize>,
        jobs: Vec<MeshJob>,
        received: Vec<bool>,
    }
    impl Mesher for FakeMesher {
        type Meshes = ();
        fn capacity(&self) -> usize {
            self.capacity.unwrap_or(DEFAULT_MESH_JOBS)
        }
        fn mesh(&mut self, job: MeshJob) {
            self.received.push(job.mirror);
            self.jobs.push(job);
        }
    }

    #[derive(Default)]
    struct FakeView {
        chunks: HashMap<Coord, [i32; 3]>,
        /// It draws the water from tiles (takes level-only changes).
        tiles: bool,
        /// Each tile redrawn without a re-mesh.
        tiled: Vec<Coord>,
        /// Each redraw's mirror (face B).
        mirrors: Vec<bool>,
        /// Each redraw's columns to patch (none: built whole).
        columns: Vec<Option<Vec<usize>>>,
    }
    impl TerrainView<()> for FakeView {
        fn set_terrain_chunk(&mut self, coord: Coord, origin: [i32; 3], meshes: Option<()>) {
            match meshes {
                Some(()) => self.chunks.insert(coord, origin),
                None => self.chunks.remove(&coord),
            };
        }
        fn draws_tiles(&self) -> bool {
            self.tiles
        }
        fn set_water_levels(
            &mut self,
            coord: Coord,
            _: &[u16],
            _: &dyn Fn([i32; 3]) -> u8,
            mirror: bool,
            columns: Option<&[usize]>,
        ) -> bool {
            if self.tiles {
                self.tiled.push(coord);
                self.mirrors.push(mirror);
                self.columns.push(columns.map(<[usize]>::to_vec));
            }
            self.tiles
        }
    }

    type Streamer = ChunkStreamer<FakeStore, ManualSource, FakeMesher, FakeView>;

    /// Completes the job for `coord` with voxels filled with the chunk's x coordinate + 1.
    fn finish(s: &mut Streamer, coord: Coord) {
        let token = s
            .source_mut()
            .jobs
            .remove(&coord)
            .unwrap_or_else(|| panic!("no job for {coord:?}"));
        s.on_generated(coord, token, &vec![(coord[0] + 1) as u16; CHUNK_VOLUME]);
    }

    /// Finishes every mesh job in flight.
    fn flush(s: &mut Streamer) {
        for job in std::mem::take(&mut s.mesher_mut().jobs) {
            s.on_meshed(job.coord, job.token, ());
        }
    }

    fn setup() -> (Streamer, Rc<RefCell<Vec<Coord>>>) {
        let resyncs = Rc::new(RefCell::new(Vec::new()));
        let sink = resyncs.clone();
        let streamer = ChunkStreamer::with_resync(
            FakeStore::default(),
            ManualSource::default(),
            FakeMesher::default(),
            FakeView::default(),
            move |coords| sink.borrow_mut().extend_from_slice(coords),
        );
        (streamer, resyncs)
    }

    fn no_clock() -> f64 {
        0.0
    }

    fn modification(coord: Coord, revision: u32, pairs: &[u16]) -> ChunkChanges {
        ChunkChanges {
            coord,
            revision,
            changes: pairs
                .chunks(2)
                .map(|p| VoxelChange {
                    index: p[0],
                    material: p[1],
                })
                .collect(),
        }
    }

    fn generated(coord: Coord) -> ChunkMessage {
        ChunkMessage {
            form: ChunkForm::Generated,
            coord,
            revision: 0,
            voxels: None,
        }
    }

    fn air(coord: Coord) -> ChunkMessage {
        ChunkMessage {
            form: ChunkForm::Air,
            coord,
            revision: 0,
            voxels: None,
        }
    }

    fn explicit(coord: Coord, revision: u32, fill: u16) -> ChunkMessage {
        ChunkMessage {
            form: ChunkForm::Explicit,
            coord,
            revision,
            voxels: Some(vec![fill; CHUNK_VOLUME]),
        }
    }

    dwell_world::both_faces!(
        /// The streaming report's chunk status (docs/DEV_TOOLS.md): a chunk whose neighbour is
        /// still generating says it waits on that neighbour, and one whose neighbour never came
        /// names it missing; once the neighbour arrives and it is meshed it is drawable.
        fn a_chunk_status_names_the_neighbour_it_waits_on(f: dwell_world::FaceFrame) {
            let row = dwell_world::MIDPLANE_Y.div_euclid(CHUNK_SIZE) + 2;
            let me = f.chunk(ChunkCoord::new(0, row, 0)).to_array();
            let east = f.chunk(ChunkCoord::new(1, row, 0)).to_array();
            let west = f.chunk(ChunkCoord::new(-1, row, 0)).to_array();
            let rock = dwell_blocks::require("dwell:sandbox_floor");
            let mut s = ChunkStreamer::new(
                VoxelWorld::streamed(),
                ManualSource::default(),
                FakeMesher::default(),
                FakeView::default(),
            );
            s.on_chunk_data(explicit(me, 1, rock));
            s.on_chunk_data(generated(east));
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let st = s.chunk_status(me);
            assert!(
                st.loaded && st.dirty && !st.meshing && !st.drawable,
                "{st:?}"
            );
            assert_eq!(st.dirty_position, Some(0));
            assert_eq!(st.waits_on, vec![east], "waits on the generating neighbour");
            assert!(st.missing.contains(&west), "{:?}", st.missing);
            assert!(
                !st.missing.contains(&east),
                "a generating chunk is announced"
            );
            assert!(s.chunk_status(east).generating);
            // The neighbour arrives: the chunk is meshed and drawable.
            let token = s.source().jobs[&east];
            s.on_generated(east, token, &vec![rock; CHUNK_VOLUME]);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let jobs = std::mem::take(&mut s.mesher_mut().jobs);
            for job in jobs {
                s.on_meshed(job.coord, job.token, ());
            }
            let st = s.chunk_status(me);
            assert!(st.waits_on.is_empty() && st.meshed && st.drawable, "{st:?}");
        }
    );

    fn sorted(mut v: Vec<Coord>) -> Vec<Coord> {
        v.sort();
        v
    }

    /// The light worker's side for a streamer test: its batches answered at once.
    fn pump_light(
        s: &mut ChunkStreamer<VoxelWorld, ManualSource, FakeMesher, FakeView>,
        core: &mut dwell_world::light_remote::LightCore,
    ) {
        let batch = s.store_mut().take_light_in();
        if !batch.is_empty() {
            core.apply(batch);
            let out = core.take_out();
            s.store_mut().light_out(out);
        }
    }

    dwell_world::both_faces!(
        /// The flood light off the page's main thread (owner, 2026-12-01: "Light worker"): with a
        /// light worker a chunk isn't meshed until its light is back, then is meshed with it; a roof
        /// predicted over it is relit by the worker and the ground re-meshed dark.
        fn with_a_light_worker_a_chunk_waits_for_its_light(f: dwell_world::FaceFrame) {
            let row = dwell_world::MIDPLANE_Y.div_euclid(CHUNK_SIZE) + 2;
            let ground = f.chunk(ChunkCoord::new(0, row, 0)).to_array();
            let sky = f.chunk(ChunkCoord::new(0, row + 1, 0)).to_array();
            let rock = dwell_blocks::require("dwell:sandbox_floor");
            let mut voxels = vec![0u16; CHUNK_VOLUME];
            for ly in 0..8 {
                let wy = f.cell([0, row * CHUNK_SIZE + ly, 0])[1] - ground[1] * CHUNK_SIZE;
                for i in 0..1024 {
                    voxels[(i & 31) | ((wy as usize) << 5) | ((i >> 5) << 10)] = rock;
                }
            }
            let mut world = VoxelWorld::streamed();
            world.enable_remote_light();
            let mut core = dwell_world::light_remote::LightCore::new(Box::new(|_| None));
            let mut s = ChunkStreamer::new(
                world,
                ManualSource::default(),
                FakeMesher::default(),
                FakeView::default(),
            );
            s.on_chunk_data(ChunkMessage {
                form: ChunkForm::Explicit,
                coord: ground,
                revision: 1,
                voxels: Some(voxels),
            });
            s.on_chunk_data(air(sky));
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            assert!(
                s.mesher().jobs.is_empty(),
                "nothing meshed before its light is back"
            );
            pump_light(&mut s, &mut core);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let floor = f.cell([16, row * CHUNK_SIZE + 8, 16]);
            let light_at = |job: &MeshJob, c: [i32; 3]| {
                let l = [0, 1, 2].map(|a| c[a] - job.coord[a] * CHUNK_SIZE);
                job.light[padded_index(l[0], l[1], l[2])]
            };
            let job = s
                .mesher()
                .jobs
                .iter()
                .find(|j| j.coord == ground)
                .expect("meshed once lit");
            assert_eq!(light_at(job, floor) >> 4, 15, "open sky over the ground");
            let jobs = std::mem::take(&mut s.mesher_mut().jobs);
            for job in jobs {
                s.on_meshed(job.coord, job.token, ());
            }
            let roof: Vec<([i32; 3], u16)> = (0..CHUNK_SIZE * CHUNK_SIZE)
                .map(|i| {
                    let p = [i % CHUNK_SIZE, (row + 1) * CHUNK_SIZE + 20, i / CHUNK_SIZE];
                    (f.cell(p), rock)
                })
                .collect();
            assert_eq!(s.set_local(&roof), roof.len());
            pump_light(&mut s, &mut core);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let job = s
                .mesher()
                .jobs
                .iter()
                .find(|j| j.coord == ground)
                .expect("the ground re-meshed for its light");
            assert_eq!(light_at(job, floor) >> 4, 0, "dark under the roof");
        }
    );

    dwell_world::both_faces!(
        /// A predicted edit (§6.5) relights at once and remeshes what its light reaches, with the
        /// light in the jobs: a roof built in the air chunk over the ground, higher than any sky
        /// ray reaches (no apron rule re-meshes the ground for it), darkens the ground's mesh.
        fn a_predicted_edit_relights_and_remeshes_with_its_light(f: dwell_world::FaceFrame) {
            let row = dwell_world::MIDPLANE_Y.div_euclid(CHUNK_SIZE) + 2;
            let ground = f.chunk(ChunkCoord::new(0, row, 0)).to_array();
            let sky = f.chunk(ChunkCoord::new(0, row + 1, 0)).to_array();
            let rock = dwell_blocks::require("dwell:sandbox_floor");
            // The ground chunk: rock up to face-local row 8.
            let mut voxels = vec![0u16; CHUNK_VOLUME];
            for ly in 0..8 {
                let wy = f.cell([0, row * CHUNK_SIZE + ly, 0])[1] - ground[1] * CHUNK_SIZE;
                for i in 0..1024 {
                    voxels[(i & 31) | ((wy as usize) << 5) | ((i >> 5) << 10)] = rock;
                }
            }
            let mut world = VoxelWorld::streamed();
            world.enable_light();
            let mut s = ChunkStreamer::new(
                world,
                ManualSource::default(),
                FakeMesher::default(),
                FakeView::default(),
            );
            s.on_chunk_data(ChunkMessage {
                form: ChunkForm::Explicit,
                coord: ground,
                revision: 1,
                voxels: Some(voxels),
            });
            s.on_chunk_data(air(sky));
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let floor = f.cell([16, row * CHUNK_SIZE + 8, 16]);
            let light_at = |job: &MeshJob, c: [i32; 3]| {
                let l = [0, 1, 2].map(|a| c[a] - job.coord[a] * CHUNK_SIZE);
                job.light[padded_index(l[0], l[1], l[2])]
            };
            let job = s
                .mesher()
                .jobs
                .iter()
                .find(|j| j.coord == ground)
                .expect("meshed");
            assert_eq!(light_at(job, floor) >> 4, 15, "open sky over the ground");
            let jobs = std::mem::take(&mut s.mesher_mut().jobs);
            for job in jobs {
                s.on_meshed(job.coord, job.token, ());
            }
            // A roof over the whole chunk, 10 m up (face-local row 20 of the chunk above).
            let roof: Vec<([i32; 3], u16)> = (0..CHUNK_SIZE * CHUNK_SIZE)
                .map(|i| {
                    let p = [i % CHUNK_SIZE, (row + 1) * CHUNK_SIZE + 20, i / CHUNK_SIZE];
                    (f.cell(p), rock)
                })
                .collect();
            assert_eq!(s.set_local(&roof), roof.len());
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let job = s
                .mesher()
                .jobs
                .iter()
                .find(|j| j.coord == ground)
                .expect("the ground re-meshed for its light");
            assert_eq!(light_at(job, floor) >> 4, 0, "dark under the roof");
            // Taken away again (the server refused it): lit again.
            let jobs = std::mem::take(&mut s.mesher_mut().jobs);
            for job in jobs {
                s.on_meshed(job.coord, job.token, ());
            }
            let gone: Vec<([i32; 3], u16)> = roof.iter().map(|&(c, _)| (c, 0)).collect();
            s.set_local(&gone);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let job = s
                .mesher()
                .jobs
                .iter()
                .find(|j| j.coord == ground)
                .expect("re-meshed");
            assert_eq!(light_at(job, floor) >> 4, 15);
        }
    );

    dwell_world::both_faces!(
        /// The ground items' rules read the terrain as generated (owner, 2026-11-09: "keep sticks
        /// under cleared leaves"): a mesh job carries its sky volume as generated once a chunk in
        /// it is edited (the voxels before the first edit), and a chunk that arrives edited is
        /// generated again for it.
        fn mesh_jobs_carry_the_terrain_as_generated_once_edited(f: dwell_world::FaceFrame) {
            let row = dwell_world::MIDPLANE_Y.div_euclid(CHUNK_SIZE) + 2;
            let c = f.chunk(ChunkCoord::new(0, row, 0)).to_array();
            let leaves = dwell_blocks::require("dwell:leaves");
            let cell = f.cell([5, row * CHUNK_SIZE + 20, 7]);
            let l = [0, 1, 2].map(|a| cell[a] - c[a] * CHUNK_SIZE);
            let mut voxels = vec![0u16; CHUNK_VOLUME];
            voxels[local_index(l[0], l[1], l[2])] = leaves;
            let mut s = ChunkStreamer::new(
                VoxelWorld::streamed(),
                ManualSource::default(),
                FakeMesher::default(),
                FakeView::default(),
            );
            s.set_ground(7);
            s.on_chunk_data(generated(c));
            let token = s.source_mut().jobs.remove(&c).expect("generating");
            s.on_generated(c, token, &voxels);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let job = s
                .mesher()
                .jobs
                .iter()
                .find(|j| j.coord == c)
                .expect("meshed");
            assert!(job.generated.is_empty(), "unedited: as it is");
            for job in std::mem::take(&mut s.mesher_mut().jobs) {
                s.on_meshed(job.coord, job.token, ());
            }
            // The leaves cleared: meshed with them gone, its rules reading them as generated.
            assert_eq!(s.set_local(&[(cell, 0)]), 1);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            let job = s
                .mesher()
                .jobs
                .iter()
                .find(|j| j.coord == c)
                .expect("re-meshed");
            let [ax, ay, az] = dwell_world::SKY_APRON;
            let [ex, _, ez] = dwell_world::SKY_EXTENT;
            let at = (l[0] + ax + ex * (l[2] + az + ez * (l[1] + ay))) as usize;
            assert_eq!(job.padded[at], 0, "cleared now");
            assert_eq!(job.generated[at], leaves, "leaves as generated");
            assert_eq!(s.generated_voxel(cell), Some(leaves));
            for job in std::mem::take(&mut s.mesher_mut().jobs) {
                s.on_meshed(job.coord, job.token, ());
            }
            // A chunk that arrives edited is generated again for its rules.
            let d = f.chunk(ChunkCoord::new(1, row, 0)).to_array();
            s.on_chunk_data(explicit(d, 3, 0));
            assert_eq!(s.source_mut().bases, vec![d]);
            s.on_generated_base(d, &voxels);
            let other = [cell[0] + CHUNK_SIZE, cell[1], cell[2]];
            assert_eq!(s.generated_voxel(other), Some(leaves));
        }
    );

    /// The region tools and the structures store read a box through the streamer: an Air chunk the
    /// server sent is loaded (all air), though the client never stores it; a chunk not sent is not.
    #[test]
    fn a_box_over_an_air_chunk_reads_as_loaded_air() {
        use crate::region_tools::BoxSource;
        let mut s = ChunkStreamer::new(
            VoxelWorld::streamed(),
            ManualSource::default(),
            FakeMesher::default(),
            FakeView::default(),
        );
        s.on_chunk_data(explicit([0, -1, 0], 1, 7));
        s.on_chunk_data(air([0, 0, 0]));
        // A 1 × 2 × 1 box across the border: the top of the stored chunk and the bottom of the Air one.
        assert_eq!(s.read_box([3, -1, 3], [1, 2, 1]), Some(vec![7, 0]));
        // Into a chunk the server hasn't sent: not loaded.
        assert_eq!(s.read_box([3, 31, 3], [1, 2, 1]), None);
    }

    #[test]
    fn treats_air_chunks_as_loaded_without_generating_storing_or_meshing_them() {
        let (mut s, _) = setup();
        for y in -1..=1 {
            for z in -1..=1 {
                for x in -1..=1 {
                    s.on_chunk_data(air([x, y, z]));
                }
            }
        }
        assert_eq!(s.source().pending(), 0);
        assert_eq!(s.store().chunks.len(), 0);
        assert!(s.ready_around([16.0, dwell_world::m_of_row(16), 16.0]));
        assert_eq!(
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock),
            0
        );
        assert_eq!(s.view().chunks.len(), 0);
        // Unloading an Air chunk removes nothing from the store; a stored chunk replaced by Air is
        // dropped from the store and the view.
        s.on_chunk_data(explicit([5, 0, 0], 1, 2));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        assert!(s.view().chunks.contains_key(&[5, 0, 0]));
        s.on_chunk_data(air([5, 0, 0]));
        assert!(!s.store().chunks.contains_key(&[5, 0, 0]));
        assert!(!s.view().chunks.contains_key(&[5, 0, 0]));
        s.on_chunk_unload(&[[0, 0, 0]]);
        assert!(!s.is_loaded([0, 0, 0]));
        assert!(!s.ready_around([16.0, 16.0, 16.0]));
    }

    #[test]
    fn stores_explicit_chunks_directly_and_generated_ones_once_generated() {
        let (mut s, _) = setup();
        s.on_chunk_data(explicit([5, 0, 0], 3, 9));
        assert_eq!(s.store().chunks.get(&[5, 0, 0]), Some(&(3, 9)));

        s.on_chunk_data(generated([1, 0, 0]));
        assert!(!s.store().chunks.contains_key(&[1, 0, 0]));
        assert_eq!(s.stats().generating, 1);
        finish(&mut s, [1, 0, 0]);
        assert_eq!(s.store().chunks.get(&[1, 0, 0]), Some(&(0, 2)));
        assert!(s.is_loaded([1, 0, 0]));
    }

    #[test]
    fn unloads_chunks_from_the_sim_from_the_renderer_and_cancels_pending_generation() {
        let (mut s, _) = setup();
        s.on_chunk_data(generated([0, 0, 0]));
        finish(&mut s, [0, 0, 0]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(20.0, 10.0), no_clock);
        flush(&mut s);
        assert!(s.view().chunks.contains_key(&[0, 0, 0]));
        s.on_chunk_data(generated([3, 0, 0]));

        s.on_chunk_unload(&[[0, 0, 0], [3, 0, 0]]);
        assert_eq!(s.store().chunks.len(), 0);
        assert_eq!(s.view().chunks.len(), 0);
        assert!(s.source().cancelled.contains(&[3, 0, 0]));
        assert_eq!(s.stats(), StreamStats::default());
    }

    #[test]
    fn ignores_a_generation_that_finishes_after_its_chunk_was_unloaded() {
        let (mut s, _) = setup();
        s.on_chunk_data(generated([2, 0, 0]));
        let token = s.source().jobs[&[2, 0, 0]];
        s.on_chunk_unload(&[[2, 0, 0]]);
        s.on_generated([2, 0, 0], token, &[0; CHUNK_VOLUME]);
        assert_eq!(s.store().chunks.len(), 0);
        // Nor one superseded by a newer message for the chunk.
        s.on_chunk_data(generated([2, 0, 0]));
        s.on_chunk_data(generated([2, 0, 0]));
        s.on_generated([2, 0, 0], token + 1, &[0; CHUNK_VOLUME]);
        assert_eq!(s.store().chunks.len(), 0);
    }

    #[test]
    fn lighting_leaves_the_mesh_starts_their_share_goes_nearest_first_and_stops_before_overrunning()
    {
        // 0.22.9: the light took the mesh budget (in arrival order), and a frame that lit one
        // chunk started one mesh job: 2–4 jobs ran at load where 16 had. Since 0.50.14 the two
        // share one budget, the light stopping short of the mesh starts' part, and before a chunk
        // its estimate says would pass its deadline.
        let (mut s, _) = setup();
        let clock = Rc::new(std::cell::Cell::new(0.0));
        s.store_mut().light_clock = Some(clock.clone());
        // Arriving farthest first.
        for c in [[12, 0, 0], [8, 0, 0], [4, 0, 0], [0, 0, 0]] {
            s.on_chunk_data(generated(c));
            finish(&mut s, c);
        }
        let t = clock.clone();
        let started = s.mesh_dirty(
            [16.0, 16.0, 16.0],
            StreamBudget::new(25.0, 5.0),
            move || t.get(),
        );
        // Two lit (10 ms each) in the light's 20 ms, the nearest, and the third not begun (it would
        // end at 30); both meshed in the rest (the others wait to be lit).
        assert_eq!(s.store().lit, vec![[0, 0, 0], [4, 0, 0]]);
        assert_eq!(clock.get(), 20.0);
        assert_eq!(started, 2);
        let t = clock.clone();
        s.mesh_dirty(
            [16.0, 16.0, 16.0],
            StreamBudget::new(105.0, 5.0),
            move || t.get(),
        );
        assert_eq!(s.store().lit.len(), 4);
        assert_eq!(sorted(s.store().meshed_from.clone()).len(), 4);
    }

    #[test]
    fn a_late_frame_runs_one_item_past_its_deadline_and_the_light_and_meshing_take_turns() {
        // BUGS.md #72: on the phone page (CPU 4×) a chunk's light ran past the deadline and then a
        // mesh start ran too, each as its kind's first of the frame: `mesh_dirty` 14–17 ms. Now
        // one item a frame may run past it, the light's or the mesh starts', in turn.
        let (mut s, _) = setup();
        let clock = Rc::new(std::cell::Cell::new(0.0));
        s.store_mut().light_clock = Some(clock.clone());
        // Three chunks to light (10 ms each) and mesh, none lit yet.
        for c in [[8, 0, 0], [0, 0, 0], [12, 0, 0]] {
            s.on_chunk_data(generated(c));
            finish(&mut s, c);
        }
        let meshed = s.store().meshed_from.len();
        // A 4 ms budget (2 of it the mesh starts'): the light's 10 ms runs past it, alone.
        let t = clock.clone();
        let started = s.mesh_dirty([16.0; 3], StreamBudget::new(4.0, 2.0), move || t.get());
        assert_eq!(s.store().lit, vec![[0, 0, 0]], "one chunk lit, the nearest");
        assert_eq!(
            started, 0,
            "no mesh start after the light ran past the deadline"
        );
        // The next late frame is the mesh starts': no light past the deadline, a mesh started.
        let t = clock.clone();
        let started = s.mesh_dirty([16.0; 3], StreamBudget::new(4.0, 2.0), move || t.get());
        assert_eq!(s.store().lit.len(), 1, "the light waits its turn");
        assert!(started >= 1, "the mesh starts' turn");
        assert!(s.store().meshed_from.len() > meshed);
        // Then the light's again.
        let t = clock.clone();
        s.mesh_dirty([16.0; 3], StreamBudget::new(4.0, 2.0), move || t.get());
        assert_eq!(s.store().lit.len(), 2);
    }

    #[test]
    fn a_big_chunks_light_runs_across_frames_within_their_budget_and_meshes_once_lit() {
        // BUGS.md #72: one chunk's light was 15–20 ms of a frame at CPU 6×, the worst frames
        // left. Lit a slice at a time, no frame spends more than its light budget (one slice
        // over it at most), and the chunk isn't meshed on half its light.
        let (mut s, _) = setup();
        let clock = Rc::new(std::cell::Cell::new(0.0));
        s.store_mut().light_clock = Some(clock.clone());
        s.store_mut().light_slices = 30; // 30 ms of light
        s.on_chunk_data(generated([0, 0, 0]));
        finish(&mut s, [0, 0, 0]);
        let mut frames = 0;
        while s.store().lit.is_empty() {
            let before = clock.get();
            let t = clock.clone();
            // An 8 ms budget, 3.2 of it the mesh starts': the light stops at 4.8 ms.
            s.mesh_dirty([16.0; 3], StreamBudget::new(8.0, 3.2), move || t.get());
            let spent = clock.get() - before;
            assert!(
                spent <= 4.8 + 1.0,
                "frame {frames} spent {spent} ms on light"
            );
            if s.store().lit.is_empty() {
                assert!(s.store().meshed_from.is_empty(), "meshed on half its light");
            }
            frames += 1;
            assert!(frames < 20, "the light never finished");
        }
        assert!(frames >= 5, "lit in {frames} frames: not spread");
        let t = clock.clone();
        s.mesh_dirty([16.0; 3], StreamBudget::new(8.0, 3.2), move || t.get());
        assert!(
            s.store().meshed_from.contains(&[0, 0, 0]),
            "meshed once lit"
        );
    }

    #[test]
    fn chunks_unloaded_together_go_in_one_store_update() {
        // The flood light relights once for a batch (a relight a chunk was 1–2 s long tasks).
        let (mut s, _) = setup();
        for c in [[0, 0, 0], [1, 0, 0]] {
            s.on_chunk_data(generated(c));
            finish(&mut s, c);
        }
        s.on_chunk_data(air([2, 0, 0]));
        s.on_chunk_unload(&[[0, 0, 0], [1, 0, 0], [2, 0, 0], [9, 9, 9]]);
        assert_eq!(
            s.store().unloads,
            vec![(vec![[0, 0, 0], [1, 0, 0]], vec![[2, 0, 0]])]
        );
        assert!(s.store().chunks.is_empty());
        s.on_chunk_unload(&[[9, 9, 9]]);
        assert_eq!(s.store().unloads.len(), 1, "nothing held: no update");
    }

    #[test]
    fn meshes_nearest_first_within_the_budget_after_neighbours_being_generated_arrive() {
        let (mut s, _) = setup();
        for c in [[0, 0, 0], [4, 0, 0], [8, 0, 0]] {
            s.on_chunk_data(generated(c));
            finish(&mut s, c);
        }
        s.on_chunk_data(generated([5, 0, 0])); // a neighbour of [4, 0, 0], still generating
        // A clock that runs out after every chunk: one chunk per call.
        let mut t = 0.0;
        let center = [8.0 * 32.0 + 16.0, 16.0, 16.0];
        let mut clock = || {
            t += 10.0;
            t
        };
        assert_eq!(
            s.mesh_dirty(center, StreamBudget::new(10.0, 5.0), &mut clock),
            1
        );
        assert_eq!(s.store().meshed_from, vec![[8, 0, 0]]);
        assert_eq!(
            s.mesh_dirty(center, StreamBudget::new(10.0, 5.0), &mut clock),
            1
        );
        // [4, 0, 0] waits for [5, 0, 0].
        assert_eq!(s.store().meshed_from, vec![[8, 0, 0], [0, 0, 0]]);
        assert_eq!(
            s.mesh_dirty(center, StreamBudget::new(10.0, 5.0), &mut clock),
            0
        );
        finish(&mut s, [5, 0, 0]);
        flush(&mut s);
        s.mesh_dirty(center, StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(
            sorted(s.store().meshed_from[2..].to_vec()),
            vec![[4, 0, 0], [5, 0, 0]]
        );
    }

    #[test]
    fn a_second_centres_ring_is_meshed_after_the_near_ring_before_the_rest() {
        // The respawn preload (§6.3): the player at chunk 0, the respawn's ring around chunk 20.
        // Order: the near ring (chunk 2), then the second ring nearest its centre (20, then 22),
        // then the rest nearest the player (6, then 12). Without it: nearest the player alone.
        let chunks = [[12, 0, 0], [22, 0, 0], [6, 0, 0], [20, 0, 0], [2, 0, 0]];
        let order = |second: Option<SecondCentre>| {
            let (mut s, _) = setup();
            s.set_second_centre(second);
            for c in chunks {
                s.on_chunk_data(generated(c));
                finish(&mut s, c);
            }
            let mut t = 0.0;
            let mut clock = || {
                t += 10.0;
                t
            };
            while s.mesh_dirty([16.0, 16.0, 16.0], StreamBudget::new(10.0, 5.0), &mut clock) > 0 {}
            s.store().meshed_from.clone()
        };
        let second = SecondCentre {
            near: 3,
            at: [20, 0, 0],
            radius: 3,
        };
        assert_eq!(
            order(Some(second)),
            vec![[2, 0, 0], [20, 0, 0], [22, 0, 0], [6, 0, 0], [12, 0, 0]]
        );
        assert_eq!(
            order(None),
            vec![[2, 0, 0], [6, 0, 0], [12, 0, 0], [20, 0, 0], [22, 0, 0]]
        );
    }

    #[test]
    fn re_meshes_loaded_neighbours_when_a_chunk_arrives() {
        let (mut s, _) = setup();
        s.on_chunk_data(generated([0, 0, 0]));
        finish(&mut s, [0, 0, 0]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        s.on_chunk_data(generated([0, 1, 0]));
        finish(&mut s, [0, 1, 0]);
        flush(&mut s);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(
            sorted(s.store().meshed_from.clone()),
            vec![[0, 0, 0], [0, 0, 0], [0, 1, 0]]
        );
    }

    #[test]
    fn an_edit_beside_a_plants_support_across_a_chunk_border_re_meshes_the_plants_chunk() {
        // A plant at the bottom row of chunk (0, 1, 0) sits on its support at the top row of
        // (0, 0, 0) (TRANSPARENT_BLOCKS.md §4); a block put beside the support (in the lower
        // chunk, one cell over) reshapes it, so the plant's chunk re-meshes to follow it.
        let (mut s, _) = setup();
        s.on_chunk_data(explicit([0, 0, 0], 3, 0));
        s.on_chunk_data(explicit([0, 1, 0], 0, 0));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        s.store_mut().meshed_from.clear();
        let beside_support = 6 | (31 << 5) | (5 << 10);
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[beside_support, 2])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(
            sorted(s.store().meshed_from.clone()),
            vec![[0, 0, 0], [0, 1, 0]]
        );
    }

    #[test]
    fn keeps_at_most_the_meshers_capacity_of_jobs_in_flight() {
        let mesher = FakeMesher {
            capacity: Some(2),
            ..FakeMesher::default()
        };
        let mut s = ChunkStreamer::new(
            FakeStore::default(),
            ManualSource::default(),
            mesher,
            FakeView::default(),
        );
        for x in [0, 2, 4] {
            s.on_chunk_data(explicit([x, 0, 0], 0, 0));
        }
        assert_eq!(
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock),
            2
        );
        assert_eq!(
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock),
            0
        );
        flush(&mut s);
        assert_eq!(s.view().chunks.len(), 2);
        assert_eq!(
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock),
            1
        );
    }

    fn jobs(s: &Streamer) -> Vec<Coord> {
        s.mesher().jobs.iter().map(|j| j.coord).collect()
    }

    // face-a-only: the streamer's bookkeeping is face-blind (the view takes the face's mirror).
    #[test]
    fn a_water_level_change_redraws_the_tile_and_re_meshes_only_once_settled() {
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        assert_ne!(low, water, "water has fills");
        let stone = dwell_blocks::require("dwell:stone");
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        s.on_chunk_data(explicit([0, 0, 0], 3, water));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);

        // A level change inside the chunk: its tile is redrawn at the frame's mesh pump, no mesh
        // job is queued.
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[5 | (5 << 5), low])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(s.view().tiled, vec![[0, 0, 0]]);
        assert_eq!(s.level_redraws(), 1);
        assert!(s.mesher().jobs.is_empty(), "no re-mesh while it moves");
        // Once it has been still for the settle passes it is re-meshed once (its sides catch up).
        for _ in 1..WATER_SETTLE_PASSES {
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        }
        assert_eq!(jobs(&s), vec![[0, 0, 0]]);
        flush(&mut s);

        // A block change in the water still re-meshes at once.
        s.on_voxel_modification(&[modification([0, 0, 0], 5, &[5 | (5 << 5), stone])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(jobs(&s), vec![[0, 0, 0]]);
        assert_eq!(s.view().tiled.len(), 1);
        flush(&mut s);

        // A view that draws no tiles (the meshed water's tier) re-meshes on a level change.
        s.view_mut().tiles = false;
        s.on_voxel_modification(&[modification([0, 0, 0], 6, &[5 | (5 << 5), low])]);
        // (past WATER_REMESH_MS since its settled re-mesh)
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1000.0);
        assert_eq!(jobs(&s), vec![[0, 0, 0]]);
    }

    // face-a-only: the streamer's bookkeeping is face-blind (the view takes the face's mirror).
    #[test]
    fn the_waters_re_meshes_wait_behind_block_changes_and_come_at_most_every_400_ms() {
        // Owner, 2026-11-30, the 64-block dam break: the page re-meshed each flooded chunk at each of
        // the water's writes (10 a second) and showed the dam's removal 15–25 s late behind them.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let stone = dwell_blocks::require("dwell:stone");
        let (mut s, _) = setup();
        s.view_mut().tiles = false; // no water tiles: every tier today
        for x in [0, 2] {
            s.on_chunk_data(explicit([x, 0, 0], 3, water));
        }
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        let budget = StreamBudget::new(200.0, 100.0);
        // The water's writes ten times a second to chunk (0, 0, 0): meshed at the first, then at
        // most once every WATER_REMESH_MS, its writes meanwhile going in together.
        let mut meshes = 0;
        for i in 0..10u32 {
            let fill = if i % 2 == 0 { low } else { water };
            s.on_voxel_modification(&[modification([0, 0, 0], 4 + i, &[5 | (5 << 5), fill])]);
            let at = f64::from(i) * 100.0;
            meshes += s.mesh_dirty([0.0; 3], budget, || at);
            flush(&mut s);
        }
        assert_eq!(meshes, 3, "at 0, 400 and 800 ms, not ten times");
        // A block change in another chunk queued after the water's: meshed first.
        s.on_voxel_modification(&[modification([0, 0, 0], 14, &[5 | (5 << 5), low])]);
        s.on_voxel_modification(&[modification([2, 0, 0], 4, &[5 | (5 << 5), stone])]);
        let mut cap = s;
        cap.mesher_mut().capacity = Some(1);
        cap.mesh_dirty([0.0; 3], budget, || 1200.0);
        assert_eq!(jobs(&cap), vec![[2, 0, 0]], "the block change first");
    }

    // face-a-only: the streamer's bookkeeping is face-blind (the view takes the face's mirror).
    #[test]
    fn a_tile_is_rewritten_at_its_waters_change_while_its_re_mesh_is_in_flight() {
        // The heightfield (owner, 2026-12-01: "work on all 5", the seams): a chunk whose re-mesh
        // was in flight kept its old tile until the job landed, a square out of step with its
        // neighbours' rewritten tiles. Its tile is rewritten in the pass its water changes. Red
        // before: no tile until the job landed.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        s.on_chunk_data(explicit([0, 0, 0], 3, water));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        // a block change: re-meshing, its job in flight
        let stone = dwell_blocks::require("dwell:stone");
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[1, stone])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1000.0);
        assert_eq!(jobs(&s), vec![[0, 0, 0]], "in flight");
        s.view_mut().tiled.clear();
        // its water changes meanwhile
        s.on_voxel_modification(&[modification([0, 0, 0], 5, &[5 | (5 << 5), low])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1100.0);
        assert!(
            s.view().tiled.contains(&[0, 0, 0]),
            "rewritten at once: {:?}",
            s.view().tiled
        );
    }

    // face-a-only: the streamer's bookkeeping is face-blind (the view takes the face's mirror).
    #[test]
    fn a_level_change_rewrites_a_neighbours_tile_only_from_the_edge_they_share() {
        // Owner's step 1 (2026-12-02): every level change rewrote the eight neighbours' tiles
        // too, most of a flood's main-thread time on the height grid. A neighbour's tile reads
        // only this chunk's edge columns. Red before: all nine rewritten for a mid-chunk change.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        for x in -1..=1 {
            for z in -1..=1 {
                s.on_chunk_data(explicit([x, 0, z], 3, water));
            }
        }
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        s.view_mut().tiled.clear();
        // mid-chunk: its own tile alone
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[5 | (5 << 5) | (5 << 10), low])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1000.0);
        let mut tiled = s.view().tiled.clone();
        tiled.sort_unstable();
        tiled.dedup();
        assert_eq!(tiled, vec![[0, 0, 0]], "a mid-chunk change");
        s.view_mut().tiled.clear();
        // on its +x edge: the +x neighbour's tile too, no other
        s.on_voxel_modification(&[modification(
            [0, 0, 0],
            5,
            &[31 | (5 << 5) | (5 << 10), low],
        )]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 2000.0);
        let mut tiled = s.view().tiled.clone();
        tiled.sort_unstable();
        tiled.dedup();
        assert_eq!(tiled, vec![[0, 0, 0], [1, 0, 0]], "an edge change");
    }

    // face-a-only: the streamer's bookkeeping is face-blind (the view takes the face's mirror).
    #[test]
    fn a_tile_is_patched_at_the_columns_its_water_changed() {
        // Owner's step 1 (2026-12-02, "Both": a faster builder): a flood's ~90 tiles a frame were
        // each rebuilt whole (34² columns) where a few changed. Red before: every redraw whole.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        for x in -1..=1 {
            s.on_chunk_data(explicit([x, 0, 0], 3, water));
        }
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        // each chunk's first redraw after its mesh landed is whole (its tile the job's snapshot)
        for x in -1..=1 {
            s.on_voxel_modification(&[modification([x, 0, 0], 4, &[3 | (3 << 5), low])]);
        }
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 500.0);
        assert!(
            s.view().columns.iter().all(Option::is_none),
            "whole after landing"
        );
        s.view_mut().tiled.clear();
        s.view_mut().columns.clear();
        let column = |x: i32, z: i32| (x + 1 + 34 * (z + 1)) as usize;
        // two cells of one column mid-chunk, one at its +x edge
        s.on_voxel_modification(&[modification(
            [0, 0, 0],
            5,
            &[
                5 | (5 << 5) | (6 << 10),
                low,
                5 | (6 << 5) | (6 << 10),
                low,
                31 | (5 << 5) | (9 << 10),
                low,
            ],
        )]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1000.0);
        let v = s.view();
        let of = |c: Coord| {
            let i = v.tiled.iter().position(|t| *t == c).expect("redrawn");
            v.columns[i].clone()
        };
        let mut own = of([0, 0, 0]).expect("patched");
        own.sort_unstable();
        assert_eq!(
            own,
            vec![column(5, 6), column(31, 9)],
            "its changed columns"
        );
        assert_eq!(
            of([1, 0, 0]),
            Some(vec![column(-1, 9)]),
            "the +x neighbour's ring column"
        );
        // a mesh landing: its next tile is built whole
        s.on_voxel_modification(&[modification(
            [0, 0, 0],
            6,
            &[5 | (5 << 5), dwell_blocks::require("dwell:stone")],
        )]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 2000.0);
        flush(&mut s);
        s.view_mut().tiled.clear();
        s.view_mut().columns.clear();
        s.on_voxel_modification(&[modification([0, 0, 0], 7, &[7 | (5 << 5) | (7 << 10), low])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 3000.0);
        let v = s.view();
        let i = v
            .tiled
            .iter()
            .position(|t| *t == [0, 0, 0])
            .expect("redrawn");
        assert_eq!(v.columns[i], None, "built whole after its mesh landed");
    }

    // face-a-only: the streamer's bookkeeping is face-blind (the view takes the face's mirror).
    #[test]
    fn the_water_takes_at_most_half_the_mesh_jobs_and_a_block_change_is_urgent() {
        // BUGS.md #249: a flood's water re-meshes filled the job pool and a dam's removal waited
        // 30 s behind them.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let stone = dwell_blocks::require("dwell:stone");
        let (mut s, _) = setup();
        s.view_mut().tiles = false;
        for x in 0..6 {
            s.on_chunk_data(explicit([2 * x, 0, 0], 3, water));
        }
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        s.mesher_mut().capacity = Some(4);
        for x in 0..6 {
            s.on_voxel_modification(&[modification([2 * x, 0, 0], 4, &[5 | (5 << 5), low])]);
        }
        let started = s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1000.0);
        assert_eq!(started, 2, "the water's half of 4");
        assert!(s.mesher().jobs.iter().all(|j| !j.urgent));
        // A block broken in a drawn chunk: started with the water's jobs still in flight, urgent.
        s.on_voxel_modification(&[modification([10, 0, 0], 5, &[5 | (5 << 5), stone])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1000.0);
        let last = s.mesher().jobs.last().expect("a job");
        assert_eq!(last.coord, [10, 0, 0]);
        assert!(last.urgent, "ahead of the waiting jobs");
    }

    #[test]
    fn a_water_level_change_needs_no_relight_and_the_wet_front_does() {
        // Owner, 2026-11-24: a blown dam's flood relit every cell it wrote. Water to water at
        // another fill passes and gives light as before; air to water does not, nor stone to air.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let stone = dwell_blocks::require("dwell:stone");
        assert!(!light_differs(water, low), "a level change");
        assert!(!light_differs(water, water));
        assert!(light_differs(stone, dwell_blocks::AIR), "a block broken");
        let air_to_water = light_differs(dwell_blocks::AIR, water);
        let filters = dwell_blocks::info(water).light_filter
            != dwell_blocks::info(dwell_blocks::AIR).light_filter;
        assert_eq!(
            air_to_water, filters,
            "the wet front relights where water filters light"
        );
    }

    #[test]
    fn a_ramp_flooding_at_a_chunks_edge_re_meshes_its_chunk_and_not_its_neighbour() {
        // Owner, 2026-11-24: "Why are there so many chunk re-meshes though, that seems wrong since
        // only the water is changing?" A flood rising past a valley's ramps floods and drains them
        // (their `flooded` property): each was a block change, its chunk and every neighbour its
        // apron reaches re-meshed. Only its own chunk's mesh draws a flooded block's water; the
        // neighbour takes it as water (its tile redrawn).
        let water = dwell_blocks::require("dwell:water");
        let dry = dwell_blocks::parse_state(
            "dwell:grass_ramp[facing=east,flooded=false,half=bottom,shape=ramp]",
        )
        .expect("a ramp");
        let wet = dwell_blocks::with_property(dry, "flooded", "true").expect("a flooded ramp");
        assert!(floods_only(dry, wet) && floods_only(wet, dry));
        assert!(!floods_only(dry, water), "a ramp gone is a block change");
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        // Chunk 0 of dry ramps (the fake store holds one state a chunk), chunk 1 water beside it.
        s.on_chunk_data(explicit([0, 0, 0], 3, dry));
        s.on_chunk_data(explicit([1, 0, 0], 3, water));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        s.take_remesh_counts();
        // The ramp on chunk 0's +x edge (x 31) flooded as the water rises past it.
        let edge = 31 | (5 << 5);
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[edge, wet])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        let counts = s.take_remesh_counts();
        let why: Vec<_> = REMESH_CAUSES
            .iter()
            .zip(counts)
            .filter(|c| c.1 > 0)
            .collect();
        assert_eq!(jobs(&s), vec![[0, 0, 0]], "its own chunk only: {why:?}");
        assert_eq!(
            counts[REMESH_CAUSES
                .iter()
                .position(|&c| c == "block.near")
                .unwrap()],
            0
        );
        assert!(
            s.view().tiled.contains(&[1, 0, 0]),
            "the neighbour's tile redrawn"
        );
    }

    #[test]
    fn water_changing_while_a_chunk_is_meshed_redraws_its_tile_when_the_mesh_lands() {
        // Owner, 2026-11-24 (a blown dam's flood re-meshed thousands of chunks): water changing in
        // a chunk while its mesh job ran queued it to be meshed again, and the flood's next write
        // found that job running too; a chunk under moving water re-meshed for as long as it moved.
        // The mesh leaves the water's tops and sides to the tile: its tile is redrawn as it lands.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        s.on_chunk_data(explicit([0, 0, 0], 3, water));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(jobs(&s), vec![[0, 0, 0]], "its first mesh, running");
        for k in 0..4u16 {
            let fill = if k % 2 == 0 { low } else { water };
            s.on_voxel_modification(&[modification(
                [0, 0, 0],
                4 + u32::from(k),
                &[(5 + k) | (5 << 5), fill],
            )]);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        }
        assert_eq!(jobs(&s), vec![[0, 0, 0]], "no other mesh job while it runs");
        flush(&mut s);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert!(jobs(&s).is_empty(), "not meshed again as it lands");
        assert_eq!(s.view().tiled, vec![[0, 0, 0]], "its tile redrawn");
    }

    #[test]
    fn a_light_change_from_the_water_alone_re_meshes_once_the_water_settles() {
        // Owner, 2026-11-24: a flood's front relit the chunks round it (water dims the sky's
        // light) and each was re-meshed at every write. Changed by the water alone, a shown
        // chunk's light waits as moving water does and is meshed once it settles; a block's light
        // change (a torch, a hole to the sky) is meshed at once.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let stone = dwell_blocks::require("dwell:stone");
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        s.on_chunk_data(explicit([0, 0, 0], 3, water));
        s.on_chunk_data(explicit([0, -1, 0], 3, stone));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        // A level change that relights the bed's chunk below.
        s.store_mut().light_next = vec![[0, -1, 0]];
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[5 | (5 << 5), low])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert!(!jobs(&s).contains(&[0, -1, 0]), "not at once");
        for _ in 1..WATER_SETTLE_PASSES {
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        }
        assert!(
            jobs(&s).contains(&[0, -1, 0]),
            "once settled: {:?}",
            jobs(&s)
        );
        flush(&mut s);
        // A block placed that relights it: at once.
        s.store_mut().light_next = vec![[0, -1, 0]];
        s.on_voxel_modification(&[modification([0, 0, 0], 5, &[6 | (5 << 5), stone])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert!(jobs(&s).contains(&[0, -1, 0]), "a block's light at once");
    }

    #[test]
    fn a_water_change_away_from_a_chunks_edge_re_meshes_no_neighbour() {
        // Owner, 2026-11-24: "Why are there so many chunk re-meshes though ... only the water is
        // changing?" Water changes no neighbour's sky shading, only the face two chunks share: a
        // change 3 cells from the edge (inside the 6-cell sky apron) re-meshes its chunk alone,
        // one on the edge its neighbour too; a block there re-meshes the neighbour (its sky rays).
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let stone = dwell_blocks::require("dwell:stone");
        let (mut s, _) = setup();
        s.on_chunk_data(explicit([0, 0, 0], 3, water));
        s.on_chunk_data(explicit([1, 0, 0], 3, water));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        let near_edge = 28 | (5 << 5) | (5 << 10);
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[near_edge, low])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(jobs(&s), vec![[0, 0, 0]], "water 3 cells in: its own chunk");
        flush(&mut s);
        let edge = 31 | (5 << 5) | (5 << 10);
        s.on_voxel_modification(&[modification([0, 0, 0], 5, &[edge, low])]);
        // (past WATER_REMESH_MS since the first)
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), || 1000.0);
        let mut j = jobs(&s);
        j.sort();
        assert_eq!(
            j,
            vec![[0, 0, 0], [1, 0, 0]],
            "water on the edge: the neighbour too"
        );
        flush(&mut s);
        s.on_voxel_modification(&[modification([0, 0, 0], 6, &[near_edge, stone])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        let mut j = jobs(&s);
        j.sort();
        assert_eq!(
            j,
            vec![[0, 0, 0], [1, 0, 0]],
            "a block 3 cells in: its sky rays reach"
        );
    }

    #[test]
    fn many_water_writes_to_a_chunk_in_a_frame_redraw_its_tile_once() {
        // Owner, 2026-11-24: a dam blown open lagged. The flood's writes come several times a
        // second, many to the same chunks: each redrew its chunk's tile (and its neighbours') as
        // it arrived. Queued, a chunk is redrawn once at the frame's mesh pump.
        let water = dwell_blocks::require("dwell:water");
        let low = dwell_blocks::liquid_at_fill(water, 0.5);
        let (mut s, _) = setup();
        s.view_mut().tiles = true;
        s.on_chunk_data(explicit([0, 0, 0], 3, water));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        for k in 0..8u16 {
            let fill = if k % 2 == 0 { low } else { water };
            s.on_voxel_modification(&[modification(
                [0, 0, 0],
                4 + u32::from(k),
                &[(5 + k) | (5 << 5), fill],
            )]);
        }
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(s.level_redraws(), 1, "redrawn once for its 8 writes");
        assert_eq!(s.view().tiled, vec![[0, 0, 0]]);
    }

    dwell_world::both_faces!(
        /// W1 (proposals/WATER_GPU_SURFACE.md §3): the wet front advancing (air → water) or
        /// drying (water → air) in a chunk drawn from tiles rewrites its tile (on its face's
        /// mirror) and queues no mesh job; a block placed in the water still re-meshes at once.
        fn the_wet_front_redraws_the_tile_without_a_re_mesh(f: FaceFrame) {
            let water = dwell_blocks::require("dwell:water");
            let low = dwell_blocks::liquid_at_fill(water, 0.5);
            let stone = dwell_blocks::require("dwell:stone");
            let c = [0, f.row(16).div_euclid(CHUNK_SIZE), 0];
            let (mut s, _) = setup();
            s.view_mut().tiles = true;
            // A dry chunk (no tile yet): its first water makes one.
            s.on_chunk_data(explicit(c, 3, dwell_blocks::AIR));
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            flush(&mut s);
            let cell = 5 | (5 << 5) | (5 << 10);
            s.on_voxel_modification(&[modification(c, 4, &[cell, low])]);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            assert!(s.mesher().jobs.is_empty(), "air → water: no re-mesh");
            assert_eq!(s.view().tiled, vec![c]);
            assert_eq!(s.view().mirrors, vec![f.face == Face::B]);
            // Drying: water → air in a water chunk, its tile rewritten (freed by the view once
            // dry), no re-mesh. (The fake store reads every cell as its chunk's fill.)
            let d = [3, c[1], 0];
            s.on_chunk_data(explicit(d, 3, water));
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            flush(&mut s);
            s.on_voxel_modification(&[modification(d, 4, &[cell, dwell_blocks::AIR])]);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            assert!(s.mesher().jobs.is_empty(), "water → air: no re-mesh");
            assert_eq!(s.view().tiled, vec![c, d]);
            // A change mixing a block with water re-meshes at once.
            s.on_voxel_modification(&[modification(c, 5, &[cell, water, cell + 1, stone])]);
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
            assert_eq!(jobs(&s), vec![c]);
            assert_eq!(s.view().tiled.len(), 2);
        }
    );

    #[test]
    fn applies_voxel_modifications_in_revision_order_and_re_meshes_the_chunk_and_its_neighbours() {
        let (mut s, resyncs) = setup();
        s.on_chunk_data(explicit([0, 0, 0], 3, 0));
        s.on_chunk_data(explicit([1, 0, 0], 0, 0));
        s.on_chunk_data(explicit([0, 1, 0], 0, 0));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        s.store_mut().meshed_from.clear();
        // A voxel on the +X border (x = 31): the chunk and its +X neighbour re-mesh.
        let border = 31 | (5 << 5);
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[border, 2])]);
        assert_eq!(s.store().edits, vec![([0, 0, 0], 4, vec![border, 2])]);
        assert_eq!(s.revision([0, 0, 0]), Some(4));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(
            sorted(s.store().meshed_from.clone()),
            vec![[0, 0, 0], [1, 0, 0]]
        );
        // Stale revisions are ignored; unknown chunks too.
        s.on_voxel_modification(&[modification([0, 0, 0], 4, &[0, 3])]);
        s.on_voxel_modification(&[modification([9, 9, 9], 1, &[0, 3])]);
        assert_eq!(s.store().edits.len(), 1);
        // A gap asks for a resync (once), and nothing is applied until the chunk comes again.
        s.on_voxel_modification(&[modification([0, 0, 0], 6, &[0, 3])]);
        s.on_voxel_modification(&[modification([0, 0, 0], 7, &[0, 3])]);
        assert_eq!(*resyncs.borrow(), vec![[0, 0, 0]]);
        assert_eq!(s.store().edits.len(), 1);
        assert_eq!(s.stats().resyncs, 1);
        s.on_chunk_data(explicit([0, 0, 0], 7, 0));
        s.on_voxel_modification(&[modification([0, 0, 0], 8, &[0, 3])]);
        assert_eq!(s.store().edits.len(), 2);
        assert_eq!(s.revision([0, 0, 0]), Some(8));
    }

    #[test]
    fn hidden_cells_mesh_as_air_until_shown_and_a_job_in_flight_is_dropped() {
        // docs/FELLING.md §4.1: a settling piece's blocks are left out of the terrain meshes while
        // its glide draws them; the world (and so collision) holds them all along.
        let (mut s, _) = setup();
        s.store_mut().fill = 7;
        s.on_chunk_data(explicit([0, 0, 0], 0, 0));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        // A job in flight when a cell is hidden: its result (unmasked) is dropped.
        s.on_voxel_modification(&[modification([0, 0, 0], 1, &[0, 2])]);
        flush(&mut s);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(s.mesher_mut().jobs.len(), 1);
        let cell = [3, 4, 5];
        s.hide_cells(&[cell], true);
        assert!(!s.cells_drawn(&[cell]));
        flush(&mut s);
        assert!(
            !s.cells_drawn(&[cell]),
            "the dropped job's chunk meshes again"
        );
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        let job = s.mesher_mut().jobs.pop().expect("a job");
        assert_eq!(job.padded[padded_index(3, 4, 5)], 0, "hidden: air");
        assert_eq!(job.padded[padded_index(3, 4, 6)], 7, "the rest as stored");
        s.on_meshed(job.coord, job.token, ());
        assert!(s.cells_drawn(&[cell]));
        // Shown again: meshed with it.
        s.hide_cells(&[cell], false);
        assert!(!s.cells_drawn(&[cell]));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        let job = s.mesher_mut().jobs.pop().expect("a job");
        assert_eq!(job.padded[padded_index(3, 4, 5)], 7);
        s.on_meshed(job.coord, job.token, ());
        assert!(s.cells_drawn(&[cell]));
    }

    #[test]
    fn a_cut_change_meshes_its_chunk_again_with_the_cut_and_drops_a_job_in_flight() {
        // ADR 0067 §11: a cut wood cell is carved into its chunk's mesh, so each cut the server
        // sends meshes that chunk again (only that one), its job carrying the chunk's cuts.
        use dwell_protocol::chopping::Cut;
        let (mut s, _) = setup();
        s.on_chunk_data(explicit([0, 0, 0], 0, 0));
        s.on_chunk_data(explicit([1, 0, 0], 0, 0));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        let mut cut = Cut::default();
        cut.notch[0] = 0.1;
        let cell = [33, 4, 5];
        s.set_cut(cell, Some(cut));
        assert!(!s.cells_drawn(&[cell]));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        let job = s.mesher_mut().jobs.pop().expect("a job");
        assert!(s.mesher_mut().jobs.is_empty(), "only the cell's chunk");
        assert_eq!(job.coord, [1, 0, 0]);
        assert_eq!(job.cuts, vec![([1, 4, 5], cut)], "chunk-local");
        // Deeper while that job is in flight: its result is dropped and the chunk meshed again.
        cut.notch[0] = 0.2;
        s.set_cut(cell, Some(cut));
        s.on_meshed(job.coord, job.token, ());
        assert!(!s.cells_drawn(&[cell]));
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        let job = s.mesher_mut().jobs.pop().expect("a job");
        assert_eq!(job.cuts, vec![([1, 4, 5], cut)]);
        s.on_meshed(job.coord, job.token, ());
        assert!(s.cells_drawn(&[cell]));
        // The same cut again changes nothing; gone, the chunk meshes without it.
        s.set_cut(cell, Some(cut));
        assert!(s.cells_drawn(&[cell]));
        s.set_cut(cell, None);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        let job = s.mesher_mut().jobs.pop().expect("a job");
        assert!(job.cuts.is_empty());
    }

    #[test]
    fn an_edit_re_meshes_the_neighbours_whose_sky_rays_reach_it() {
        // The baked sky visibility's rays reach dwell_world::SKY_APRON cells into the neighbours:
        // an edit that far from a border changes the light of the chunk across it.
        let [ax, ay, _] = dwell_world::SKY_APRON;
        let (mut s, _) = setup();
        for c in [[0, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0]] {
            s.on_chunk_data(explicit(c, 0, 0));
        }
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        flush(&mut s);
        s.store_mut().meshed_from.clear();
        // Inside the +X apron (not touching the border), low in the chunk: the +X and −Y
        // neighbours' rays reach it, the others' do not.
        let (x, y) = (CHUNK_SIZE - ax, ay - 1);
        s.on_voxel_modification(&[modification([0, 0, 0], 1, &[(x | (y << 5)) as u16, 2])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(
            sorted(s.store().meshed_from.clone()),
            vec![[0, -1, 0], [0, 0, 0], [1, 0, 0]]
        );
        // Just outside the X aprons, high in the chunk: the chunk and the +Y neighbour (the
        // vertical apron is half a chunk: every voxel is in one vertical neighbour's reach).
        flush(&mut s);
        s.store_mut().meshed_from.clear();
        let (x, y) = (CHUNK_SIZE - ax - 1, ay);
        s.on_voxel_modification(&[modification([0, 0, 0], 2, &[(x | (y << 5)) as u16, 2])]);
        s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock);
        assert_eq!(
            sorted(s.store().meshed_from.clone()),
            vec![[0, 0, 0], [0, 1, 0]]
        );
    }

    #[test]
    fn holds_modifications_of_a_chunk_still_generating_and_edits_air_chunks_into_stored_ones() {
        let (mut s, resyncs) = setup();
        s.on_chunk_data(generated([2, 0, 0]));
        s.on_voxel_modification(&[modification([2, 0, 0], 1, &[7, 2])]);
        s.on_voxel_modification(&[modification([2, 0, 0], 2, &[8, 2])]);
        assert!(s.store().edits.is_empty());
        finish(&mut s, [2, 0, 0]);
        let revisions: Vec<_> = s.store().edits.iter().map(|e| e.1).collect();
        assert_eq!(revisions, vec![1, 2]);
        assert!(resyncs.borrow().is_empty());

        s.on_chunk_data(air([0, 5, 0]));
        s.on_voxel_modification(&[modification([0, 5, 0], 1, &[0, 2])]);
        assert_eq!(s.store().chunks.get(&[0, 5, 0]), Some(&(1, 0)));
        s.mesh_dirty([0.0, 160.0, 0.0], StreamBudget::new(200.0, 100.0), no_clock);
        assert!(s.store().meshed_from.contains(&[0, 5, 0]));
    }

    dwell_world::both_faces!(
        /// The loading screen's near ring (`loading.rs`): every chunk of the server's view sphere
        /// around the player counts, behind as much as ahead (the streamer has no view), and is
        /// ready once drawable: meshed, or air.
        fn the_near_ring_is_ready_once_every_chunk_round_is_drawn(f: dwell_world::FaceFrame) {
            let (mut s, _) = setup();
            let row = dwell_world::MIDPLANE_Y.div_euclid(CHUNK_SIZE) + 4;
            let at = f.point([16.5, dwell_world::m_of_row(row * CHUNK_SIZE + 8), 16.5]);
            let me = dwell_world::chunk_of_pos(at).to_array();
            let ring = crate::loading::near_ring_offsets(2);
            let all = |_: Coord| true;
            let p0 = s.near_progress(at, &ring, all);
            assert_eq!(
                p0,
                crate::loading::NearProgress {
                    ready: 0,
                    needed: ring.len()
                }
            );
            // Ground below the player's chunk row, air above (face-local).
            for o in &ring {
                let c = [me[0] + o[0], me[1] + o[1], me[2] + o[2]];
                let local = f.chunk(ChunkCoord::from_array(c)).y - row;
                if local < 0 {
                    s.on_chunk_data(explicit(c, 0, 1));
                } else {
                    s.on_chunk_data(air(c));
                }
            }
            // Loaded but not meshed: only the air is drawable.
            let loaded = s.near_progress(at, &ring, all);
            assert!(loaded.ready > 0 && !loaded.complete());
            while s.mesh_dirty(at, StreamBudget::new(200.0, 100.0), no_clock) > 0 {
                flush(&mut s);
            }
            let done = s.near_progress(at, &ring, all);
            assert!(done.complete(), "{done:?}");
            // Behind (−X) as much as ahead: what the LOD does not show yet is not ready.
            let behind = s.near_progress(at, &ring, |c| c[0] >= me[0]);
            let ahead = s.near_progress(at, &ring, |c| c[0] <= me[0]);
            assert_eq!(behind.ready, ahead.ready);
            assert!(behind.ready < done.ready);
        }
    );

    #[test]
    fn is_ready_once_the_chunks_around_the_player_are_loaded() {
        let (mut s, _) = setup();
        let at = [10.0, dwell_world::m_of_row(70), -5.0]; // chunk (0, 2, -1)
        assert!(!s.ready_around(at));
        for y in 1..=3 {
            for z in -2..=0 {
                for x in -1..=1 {
                    s.on_chunk_data(explicit([x, y, z], 0, 0));
                }
            }
        }
        assert!(s.ready_around(at));
    }

    #[test]
    fn only_needs_rows_inside_the_world_at_its_bottom() {
        let (mut s, _) = setup();
        let at = [
            0.0,
            dwell_world::m_of_row(MIN_CHUNK_Y * CHUNK_SIZE + 8),
            0.0,
        ]; // the lowest chunk row
        for y in MIN_CHUNK_Y..=MIN_CHUNK_Y + 1 {
            for z in -1..=1 {
                for x in -1..=1 {
                    s.on_chunk_data(explicit([x, y, z], 0, 0));
                }
            }
        }
        assert!(s.ready_around(at));
    }

    #[test]
    fn meshes_face_bs_chunks_as_mirror_images_face_as_as_they_are() {
        let mut s = ChunkStreamer::new(
            FakeStore::default(),
            ManualSource::default(),
            FakeMesher::default(),
            FakeView::default(),
        );
        s.on_chunk_data(explicit([3, 0, 4], 1, 2));
        assert_eq!(
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock),
            1
        );
        // A chunk row below the midplane (face B).
        s.on_chunk_data(explicit([3, dwell_world::MIDPLANE_CHUNK_Y - 6, 4], 1, 2));
        assert_eq!(
            s.mesh_dirty([0.0; 3], StreamBudget::new(200.0, 100.0), no_clock),
            1
        );
        assert_eq!(s.mesher().received, vec![false, true]);
    }

    // Beyond the TS suite: the client's voxel world as the store, and a worldgen failure.
    #[test]
    fn the_voxel_world_stores_edits_and_pads_chunks() {
        let stone = dwell_blocks::require("dwell:stone");
        let mut world = VoxelWorld::streamed();
        world.set_chunk([0, 0, 0], 2, &[stone; CHUNK_VOLUME]);
        world.edit_chunk(&modification([0, 0, 0], 3, &[0, 0]));
        assert_eq!(
            world.find(ChunkCoord::new(0, 0, 0)).map(Chunk::revision),
            Some(3)
        );
        let padded = world.padded_chunk([0, 0, 0]);
        assert_eq!(padded[padded_index(0, 0, 0)], 0);
        assert_eq!(padded[padded_index(1, 0, 0)], stone);
        assert_eq!(padded[padded_index(-1, 0, 0)], 0); // apron: a missing chunk reads as air
        world.remove_chunk([0, 0, 0]);
        assert_eq!(world.loaded_chunks(), 0);
    }

    #[test]
    fn a_worldgen_failure_is_kept_and_drops_the_pending_chunk() {
        let (mut s, _) = setup();
        s.on_chunk_data(generated([1, 0, 0]));
        s.on_generate_failed([1, 0, 0], "worker failed");
        s.on_generate_failed([1, 0, 0], "later");
        assert_eq!(s.error.as_deref(), Some("worker failed"));
        assert_eq!(s.stats().generating, 0);
    }
}
