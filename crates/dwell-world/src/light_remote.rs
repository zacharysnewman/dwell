//! The flood light worked out off the page's main thread (owner, 2026-12-01, asked how the flood's
//! relighting comes off it: "Light worker (Recommended)").
//!
//! The page's [`VoxelWorld`] keeps its [`LightMap`] as a **mirror** ([`VoxelWorld::enable_remote_light`]):
//! its light loads, unloads and edits become [`LightIn`] messages, sent in batches to a light
//! worker whose [`LightCore`] holds its own copy of the chunks and its own map and does the work;
//! the worker answers with a [`LightOut`]: the chunks whose loads are lit, the light of each chunk
//! whose own cells changed, and the chunks whose meshes may show a change. The mirror takes them
//! ([`VoxelWorld::light_out`]), so the page reads light (a mesh job's padded light, a character's
//! sample) as before, and relights nothing itself.
//!
//! The worker's copy is kept by the messages alone: a load carries the chunk's voxels as the page
//! holds them then, and an edit each changed cell's state. Messages go in order, so the copy is the
//! page's as of the last batch. An edit of a chunk the worker doesn't hold yet is skipped: its load,
//! sent later, carries it; an all-air chunk the worker holds (no voxels stored) is made as it is written.

use std::sync::{Arc, Mutex};

use crate::hash::HashMap;
use crate::light::{ChunkLight, LightMap, SkyTest};
use crate::{CHUNK_VOLUME, Chunk, ChunkCoord, VoxelWorld};

/// The page's message to its light worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LightIn {
    /// The world's sky test's key (opaque here: the page's encoding of its generator, seed and
    /// size; the worker's [`LightCore`] builds the test from it with the hook it was made with).
    World(Vec<u8>),
    /// The chunk is held: its voxels (none: all air) and its cells that see the sky down a portal's
    /// shaft (`light::ShaftSky`); lit, and its surroundings relit.
    Load {
        coord: ChunkCoord,
        voxels: Option<Vec<u16>>,
        shaft: Vec<u16>,
    },
    /// The chunks are no longer held.
    Unload(Vec<ChunkCoord>),
    /// These world cells now hold these states (those whose light rules changed).
    Edit(Vec<([i32; 3], u16)>),
}

/// The light worker's answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LightOut {
    /// The chunks whose loads are lit.
    pub lit: Vec<ChunkCoord>,
    /// The light of each held chunk whose own cells changed (the lit ones' included).
    pub lights: Vec<(ChunkCoord, ChunkLight)>,
    /// The chunks no longer held by the time of this answer (the mirror drops them too).
    pub dropped: Vec<ChunkCoord>,
    /// The chunks whose meshes may show a light change.
    pub changed: Vec<ChunkCoord>,
}

impl LightOut {
    pub fn is_empty(&self) -> bool {
        self.lit.is_empty()
            && self.lights.is_empty()
            && self.dropped.is_empty()
            && self.changed.is_empty()
    }
}

// ---- Wire --------------------------------------------------------------------------------------

const IN_WORLD: u8 = 1;
const IN_LOAD: u8 = 2;
const IN_UNLOAD: u8 = 3;
const IN_EDIT: u8 = 4;

struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend(v.to_le_bytes());
    }
    fn coord(&mut self, c: ChunkCoord) {
        self.i32(c.x);
        self.i32(c.y);
        self.i32(c.z);
    }
    fn len(&mut self, n: usize) {
        self.u32(u32::try_from(n).expect("under 4 G"));
    }
    fn u16s(&mut self, v: &[u16]) {
        self.len(v.len());
        for x in v {
            self.0.extend(x.to_le_bytes());
        }
    }
    fn coords(&mut self, v: &[ChunkCoord]) {
        self.len(v.len());
        for &c in v {
            self.coord(c);
        }
    }
}

struct R<'a>(&'a [u8]);

impl R<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn coord(&mut self) -> Option<ChunkCoord> {
        Some(ChunkCoord::new(self.i32()?, self.i32()?, self.i32()?))
    }
    fn len(&mut self) -> Option<usize> {
        let n = self.u32()? as usize;
        // a length no longer than the bytes left (each item at least one byte): a bad batch fails
        // here, not in an allocation
        (n <= self.0.len()).then_some(n)
    }
    fn u16s(&mut self) -> Option<Vec<u16>> {
        let n = self.len()?;
        let b = self.take(2 * n)?;
        Some(
            b.chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect(),
        )
    }
    fn coords(&mut self) -> Option<Vec<ChunkCoord>> {
        let n = self.len()?;
        (0..n).map(|_| self.coord()).collect()
    }
}

/// A batch of the page's messages, for the worker.
pub fn encode_in(batch: &[LightIn]) -> Vec<u8> {
    let mut w = W(Vec::new());
    w.len(batch.len());
    for m in batch {
        match m {
            LightIn::World(key) => {
                w.u8(IN_WORLD);
                w.len(key.len());
                w.0.extend_from_slice(key);
            }
            LightIn::Load {
                coord,
                voxels,
                shaft,
            } => {
                w.u8(IN_LOAD);
                w.coord(*coord);
                match voxels {
                    Some(v) => {
                        w.u8(1);
                        w.u16s(v);
                    }
                    None => w.u8(0),
                }
                w.u16s(shaft);
            }
            LightIn::Unload(cs) => {
                w.u8(IN_UNLOAD);
                w.coords(cs);
            }
            LightIn::Edit(cells) => {
                w.u8(IN_EDIT);
                w.len(cells.len());
                for &(c, m) in cells {
                    w.i32(c[0]);
                    w.i32(c[1]);
                    w.i32(c[2]);
                    w.0.extend(m.to_le_bytes());
                }
            }
        }
    }
    w.0
}

/// [`encode_in`]'s batch back; None: not one this build reads.
pub fn decode_in(b: &[u8]) -> Option<Vec<LightIn>> {
    let mut r = R(b);
    let n = r.len()?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(match r.u8()? {
            IN_WORLD => {
                let k = r.len()?;
                LightIn::World(r.take(k)?.to_vec())
            }
            IN_LOAD => {
                let coord = r.coord()?;
                let voxels = match r.u8()? {
                    0 => None,
                    _ => Some(r.u16s()?),
                };
                LightIn::Load {
                    coord,
                    voxels,
                    shaft: r.u16s()?,
                }
            }
            IN_UNLOAD => LightIn::Unload(r.coords()?),
            IN_EDIT => {
                let k = r.len()?;
                let mut cells = Vec::with_capacity(k);
                for _ in 0..k {
                    let c = [r.i32()?, r.i32()?, r.i32()?];
                    let m = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
                    cells.push((c, m));
                }
                LightIn::Edit(cells)
            }
            _ => return None,
        });
    }
    r.0.is_empty().then_some(out)
}

/// The worker's answer, for the page.
pub fn encode_out(o: &LightOut) -> Vec<u8> {
    let mut w = W(Vec::new());
    w.coords(&o.lit);
    w.len(o.lights.len());
    for (c, l) in &o.lights {
        w.coord(*c);
        match l {
            ChunkLight::Uniform(v) => {
                w.u8(0);
                w.u8(*v);
            }
            ChunkLight::Cells(cells) => {
                w.u8(1);
                w.0.extend_from_slice(&cells[..]);
            }
        }
    }
    w.coords(&o.dropped);
    w.coords(&o.changed);
    w.0
}

/// [`encode_out`]'s answer back; None: not one this build reads.
pub fn decode_out(b: &[u8]) -> Option<LightOut> {
    let mut r = R(b);
    let lit = r.coords()?;
    let n = r.len()?;
    let mut lights = Vec::with_capacity(n);
    for _ in 0..n {
        let c = r.coord()?;
        let l = match r.u8()? {
            0 => ChunkLight::Uniform(r.u8()?),
            1 => {
                let cells: Box<[u8; CHUNK_VOLUME]> =
                    r.take(CHUNK_VOLUME)?.to_vec().try_into().ok()?;
                ChunkLight::Cells(cells)
            }
            _ => return None,
        };
        lights.push((c, l));
    }
    let dropped = r.coords()?;
    let changed = r.coords()?;
    r.0.is_empty().then_some(LightOut {
        lit,
        lights,
        dropped,
        changed,
    })
}

// ---- The worker's side -------------------------------------------------------------------------

/// Builds the sky test from [`LightIn::World`]'s key (the page's; None: every chunk not held is
/// open sky).
pub type SkyFor = Box<dyn Fn(&[u8]) -> Option<SkyTest> + Send>;

/// The light worker's state: its copy of the chunks it lights and its map.
pub struct LightCore {
    world: VoxelWorld,
    shafts: Arc<Mutex<HashMap<ChunkCoord, Vec<u16>>>>,
    sky_for: SkyFor,
    lit: Vec<ChunkCoord>,
    dropped: Vec<ChunkCoord>,
}

impl LightCore {
    pub fn new(sky_for: SkyFor) -> Self {
        let mut world = VoxelWorld::streamed();
        world.enable_light();
        let shafts: Arc<Mutex<HashMap<ChunkCoord, Vec<u16>>>> = Arc::default();
        let read = Arc::clone(&shafts);
        world
            .light_mut()
            .expect("enabled")
            .set_shaft_sky(Some(Arc::new(move |c| {
                read.lock()
                    .map(|m| m.get(&c).cloned().unwrap_or_default())
                    .unwrap_or_default()
            })));
        Self {
            world,
            shafts,
            sky_for,
            lit: Vec::new(),
            dropped: Vec::new(),
        }
    }

    /// The worker's map (tests compare it with a page's own).
    pub fn light(&self) -> &LightMap {
        self.world.light().expect("enabled")
    }

    /// Takes the page's messages, in order.
    pub fn apply(&mut self, batch: Vec<LightIn>) {
        for m in batch {
            match m {
                LightIn::World(key) => {
                    let test = (self.sky_for)(&key);
                    self.world.light_mut().expect("enabled").set_sky_test(test);
                }
                LightIn::Load {
                    coord,
                    voxels,
                    shaft,
                } => {
                    if let Ok(mut m) = self.shafts.lock() {
                        m.insert(coord, shaft);
                    }
                    match voxels.as_deref().and_then(|v| Chunk::from_voxels(v, 0)) {
                        Some(chunk) => self.world.put(coord, chunk),
                        None => self.world.remove(coord),
                    }
                    self.world.light_load(coord);
                    self.lit.push(coord);
                }
                LightIn::Unload(cs) => {
                    for &c in &cs {
                        self.world.remove(c);
                        if let Ok(mut m) = self.shafts.lock() {
                            m.remove(&c);
                        }
                    }
                    self.world.light_unload_many(&cs);
                    self.dropped.extend_from_slice(&cs);
                }
                LightIn::Edit(cells) => {
                    let mut held = Vec::with_capacity(cells.len());
                    for (c, m) in cells {
                        // A chunk the light holds (an all-air one has no voxels stored: made
                        // as it is written); one not held yet takes the edit with its load.
                        if self.light().holds(crate::chunk_of(c[0], c[1], c[2])) {
                            self.world.set_voxel(c[0], c[1], c[2], m);
                            held.push(c);
                        }
                    }
                    self.world.light_edited(&held);
                }
            }
        }
    }

    /// What changed since the last answer.
    pub fn take_out(&mut self) -> LightOut {
        let light = self.world.light_mut().expect("enabled");
        let changed = light.take_changed();
        let mut relit = light.take_relit();
        let lit = std::mem::take(&mut self.lit);
        relit.extend_from_slice(&lit);
        relit.sort_by_key(|c| (c.x, c.y, c.z));
        relit.dedup();
        let light = self.world.light().expect("enabled");
        let lights = relit
            .into_iter()
            .filter_map(|c| light.chunk_light(c).map(|l| (c, l)))
            .collect();
        LightOut {
            lit,
            lights,
            dropped: std::mem::take(&mut self.dropped),
            changed,
        }
    }
}
