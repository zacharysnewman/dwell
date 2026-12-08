//! The generator's all-air test with its costly part apart (ARCHITECTURE.md §6.3): whether a chunk
//! is all air is cheap once its chunk column's sky floor is known, and the sky floor costs a
//! chunk's column heights (~1 ms natively, a few in the browser). The server asks `known` on its
//! tick, and has the columns it lacks computed elsewhere (`compute`, off the tick or within a
//! budget) and `insert`ed; [`AirColumns::test`] is the plain test that computes what it needs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use dwell_world::{
    AirChunkTest, CHUNK_SIZE, ChunkCoord, DiscOverlap, Face, SEA_LEVEL, WorldBounds,
    face_local_chunk, face_of_chunk_y, flat_is_air,
};

use crate::BifacialTerrain;
use crate::grids::CrateredTerrain;
use crate::terrain;

/// A chunk column of a face: what one sky floor is computed for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkyColumn {
    pub x: i32,
    pub z: i32,
    pub face: Face,
}

/// Sky floors kept (one f32 each); past this many the cache starts again.
const MAX_CACHED: usize = 16384;

/// The air test of a generator, its sky floors cached per chunk column and face.
pub struct AirColumns {
    terrain: Option<Arc<BifacialTerrain>>,
    /// The moon world's ground (generator version 200, both faces): a chunk column's "sky floor"
    /// is the highest top row of its columns (BUGS.md #257: with the flat world's test every chunk
    /// over the flat ground was called air, so the moon's hills were never generated).
    moon: Option<Arc<CrateredTerrain>>,
    /// The terrain's world (its size's disc and volume; a flat world's the build's).
    world: WorldBounds,
    cache: Mutex<HashMap<SkyColumn, f32>>,
}

impl AirColumns {
    /// For a generator version: the terrain's (sky floors), or the flat world's (none needed).
    pub fn for_generator(version: u32, world_seed: u64) -> Arc<Self> {
        Self::for_generator_sized(
            version,
            world_seed,
            dwell_protocol::world_size::WorldSize::DEFAULT,
        )
    }

    /// [`AirColumns::for_generator`] in a world of `size` (BIG_MAP.md M2).
    pub fn for_generator_sized(
        version: u32,
        world_seed: u64,
        size: dwell_protocol::world_size::WorldSize,
    ) -> Arc<Self> {
        let terrain = BifacialTerrain::for_generator_sized(version, world_seed, size).map(Arc::new);
        let moon = (terrain.is_none() && version == dwell_world::GENERATOR_MOON).then(|| {
            Arc::new(CrateredTerrain::moon_world(
                world_seed,
                size.world_radius_m() as f64,
            ))
        });
        Arc::new(Self {
            world: terrain.as_ref().map_or(
                if moon.is_some() {
                    WorldBounds::of(size)
                } else {
                    WorldBounds::DEFAULT
                },
                |t| t.world(),
            ),
            terrain,
            moon,
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// The column whose sky floor chunk `c`'s test needs (None: it needs none).
    fn column_of(&self, c: ChunkCoord) -> Option<SkyColumn> {
        if let Some(moon) = &self.moon {
            return (self.moon_trivial(moon, c).is_none()).then(|| SkyColumn {
                x: c.x,
                z: c.z,
                face: face_of_chunk_y(c.y),
            });
        }
        self.terrain.as_ref()?;
        let y0 = face_local_chunk(c).y * CHUNK_SIZE;
        if !(SEA_LEVEL..terrain::FACE_MAX_Y).contains(&y0)
            || self.world.chunk_disc_overlap(c.x, c.z) == DiscOverlap::Outside
        {
            return None;
        }
        Some(SkyColumn {
            x: c.x,
            z: c.z,
            face: face_of_chunk_y(c.y),
        })
    }

    /// Whether chunk `c` is all air, without computing: `Err` with the column whose sky floor it
    /// waits for.
    pub fn known(&self, c: ChunkCoord) -> Result<bool, SkyColumn> {
        if let Some(moon) = &self.moon {
            if let Some(air) = self.moon_trivial(moon, c) {
                return Ok(air);
            }
            let col = self.column_of(c).expect("a moon column");
            return match self.cache.lock().expect("air cache").get(&col) {
                Some(&top) => Ok(Self::moon_air_with(c, top)),
                None => Err(col),
            };
        }
        let Some(terrain) = &self.terrain else {
            return Ok(flat_is_air(c));
        };
        let Some(col) = self.column_of(c) else {
            return Ok(terrain.is_air_chunk(c));
        };
        match self.cache.lock().expect("air cache").get(&col) {
            Some(&floor) => Ok(BifacialTerrain::is_air_chunk_with(&self.world, c, floor)),
            None => Err(col),
        }
    }

    /// A column's sky floor (the costly part; the cache untouched).
    pub fn compute(&self, col: SkyColumn) -> f32 {
        if let Some(moon) = &self.moon {
            return Self::moon_top(moon, col);
        }
        self.terrain
            .as_ref()
            .map_or(0.0, |t| t.sky_floor_at(col.x, col.z, col.face))
    }

    /// A sky floor computed elsewhere, kept.
    pub fn insert(&self, col: SkyColumn, floor: f32) {
        let mut cache = self.cache.lock().expect("air cache");
        if cache.len() >= MAX_CACHED && !cache.contains_key(&col) {
            cache.clear();
        }
        cache.insert(col, floor);
    }

    /// Whether chunk `c` is all air, computing its column's sky floor if it isn't known.
    pub fn is_air(&self, c: ChunkCoord) -> bool {
        match self.known(c) {
            Ok(air) => air,
            Err(col) => {
                let floor = self.compute(col);
                self.insert(col, floor);
                if self.moon.is_some() {
                    Self::moon_air_with(c, floor)
                } else {
                    BifacialTerrain::is_air_chunk_with(&self.world, c, floor)
                }
            }
        }
    }

    /// The moon's answer where no column is needed: off the disc or out of the build volume air;
    /// wholly over the highest ground (`maxM`) air; reaching down to the floor (`minM`) not.
    fn moon_trivial(&self, moon: &CrateredTerrain, c: ChunkCoord) -> Option<bool> {
        if self.world.chunk_disc_overlap(c.x, c.z) == DiscOverlap::Outside
            || !dwell_world::BUILD_VOLUME.chunk_may_hold(c)
        {
            return Some(true);
        }
        let y0 = face_local_chunk(c).y * CHUNK_SIZE;
        let rules = moon.rules();
        if f64::from(y0) * dwell_world::CELL_H > rules.max_m + 1.0 {
            return Some(true);
        }
        if f64::from(y0) * dwell_world::CELL_H < rules.min_m - 1.0 {
            return Some(false);
        }
        None
    }

    /// The highest top row (face-local) of a chunk column's cells on the moon, as f32.
    fn moon_top(moon: &CrateredTerrain, col: SkyColumn) -> f32 {
        let (x0, z0) = (
            i64::from(col.x) * i64::from(CHUNK_SIZE),
            i64::from(col.z) * i64::from(CHUNK_SIZE),
        );
        let mut top = i64::MIN;
        for z in 0..i64::from(CHUNK_SIZE) {
            for x in 0..i64::from(CHUNK_SIZE) {
                if let Some(t) = moon.top_row(col.face, x0 + x, z0 + z) {
                    top = top.max(t);
                }
            }
        }
        if top == i64::MIN { -1.0 } else { top as f32 }
    }

    /// A moon chunk is air when its lowest face-local row is over its column's highest top.
    fn moon_air_with(c: ChunkCoord, top: f32) -> bool {
        let y0 = face_local_chunk(c).y * CHUNK_SIZE;
        y0 as f32 > top
    }

    /// The plain air test, sharing this cache.
    pub fn test(self: &Arc<Self>) -> AirChunkTest {
        let me = self.clone();
        Arc::new(move |c| me.is_air(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dwell_world::GENERATOR_TERRAIN;

    dwell_world::both_faces!(
        /// A chunk's answer is known once its column's sky floor is inserted, and it is the plain
        /// test's.
        fn a_column_computed_elsewhere_answers_as_the_plain_test(f: FaceFrame) {
            let air = AirColumns::for_generator(GENERATOR_TERRAIN, 0);
            let plain = AirColumns::for_generator(GENERATOR_TERRAIN, 0);
            let cx = 2364 / CHUNK_SIZE;
            let cz = 7443 / CHUNK_SIZE;
            let mut asked = 0;
            for local_cy in (SEA_LEVEL / CHUNK_SIZE)..(terrain::FACE_MAX_Y / CHUNK_SIZE) {
                let c = f.chunk(ChunkCoord::new(cx, local_cy, cz));
                match air.known(c) {
                    Ok(a) => assert_eq!(a, plain.is_air(c), "{c:?}"),
                    Err(col) => {
                        asked += 1;
                        assert_eq!(col.face, f.face);
                        air.insert(col, air.compute(col));
                        assert_eq!(air.known(c), Ok(plain.is_air(c)), "{c:?}");
                    }
                }
            }
            assert_eq!(asked, 1, "one column's sky floor for the whole column");
        }
    );
}
