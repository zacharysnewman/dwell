//! The page's water seam check (docs/DEV_TOOLS.md "Water seams"; owner, 2026-12-01: "Can you
//! create tooling to help you validate and resolve the issues?"): while on, the water surface each
//! shown chunk was drawn with (its tile, or its meshed water) and when; the report compares them
//! where chunks meet (`dwell_mesh::water_seams`), and again rebuilt from the world as it is now: a
//! slot in the drawn surfaces that the rebuilt ones don't have is the timing's (neighbours drawn
//! from different moments), one in both is the rules'.

use std::cell::RefCell;
use std::collections::HashMap;

use dwell_mesh::ChunkMeshes;
use dwell_mesh::heightfield::WaterTile;
use dwell_mesh::water_seams::{ChunkSurface, meshed_surface, shown_columns, tile_surface};

/// How a chunk's water was drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn {
    Tile,
    Meshed,
}

/// The recorded chunks' surfaces, by chunk.
type Recorded = HashMap<[i32; 3], (Drawn, ChunkSurface)>;

thread_local! {
    static DRAWN: RefCell<Option<Recorded>> = const { RefCell::new(None) };
}

/// Starts (or restarts, empty) recording; chunks shown before it are recorded when next drawn.
pub fn start() {
    DRAWN.with(|d| *d.borrow_mut() = Some(HashMap::new()));
}

/// Stops recording.
pub fn stop() {
    DRAWN.with(|d| *d.borrow_mut() = None);
}

/// Whether it records.
pub fn on() -> bool {
    DRAWN.with(|d| d.borrow().is_some())
}

fn join_m() -> f32 {
    dwell_look::water_tiers::HEIGHTFIELD.join_m as f32
}

/// A chunk's meshes shown (`None`: removed): its water drawn from their tile if they carry one,
/// else from their meshed water.
pub fn record_meshes(coord: [i32; 3], meshes: Option<&ChunkMeshes>) {
    if !on() {
        return;
    }
    // A tile is recorded resolved where the renderer takes it (render/heightfield.rs).
    if meshes.is_some_and(|m| m.water.is_some()) {
        return;
    }
    let face_b = dwell_world::face_of_chunk_y(coord[1]) == dwell_world::Face::B;
    let entry = meshes.map(|m| (Drawn::Meshed, meshed_surface(coord, face_b, m, Vec::new())));
    put(coord, entry);
}

/// A chunk's tile rewritten alone (`None`: freed).
pub fn record_tile(coord: [i32; 3], tile: Option<&WaterTile>) {
    if !on() {
        return;
    }
    put(
        coord,
        tile.map(|t| (Drawn::Tile, tile_surface(coord, t, join_m()))),
    );
}

fn put(coord: [i32; 3], entry: Option<(Drawn, ChunkSurface)>) {
    let now = crate::telemetry::now_ms();
    DRAWN.with(|d| {
        if let Some(map) = d.borrow_mut().as_mut() {
            match entry {
                Some((how, mut s)) => {
                    s.at_ms = now;
                    if s.corners.is_empty() {
                        map.remove(&coord);
                    } else {
                        map.insert(coord, (how, s));
                    }
                }
                None => {
                    map.remove(&coord);
                }
            }
        }
    });
}

/// The recorded chunks.
pub fn drawn() -> Vec<(Drawn, ChunkSurface)> {
    DRAWN.with(|d| {
        d.borrow()
            .as_ref()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    })
}

/// Each chunk's surface rebuilt from its block (its sky volume) as it was drawn: a tile resolved
/// against its stacked neighbours' rebuilt tiles (`stack`: the padded blocks of the chunks over
/// and under the tiled ones that weren't drawn), as the renderer draws them.
pub fn rebuilt(
    blocks: &[(Drawn, [i32; 3], Vec<u16>)],
    stack: &[([i32; 3], Vec<u16>)],
) -> Vec<ChunkSurface> {
    let face_b = |c: [i32; 3]| dwell_world::face_of_chunk_y(c[1]) == dwell_world::Face::B;
    let mut stacked = dwell_mesh::heightfield::StackedTiles::default();
    let all = blocks
        .iter()
        .map(|(_, c, b)| (c, b))
        .chain(stack.iter().map(|(c, b)| (c, b)));
    for (coord, block) in all {
        let tile = dwell_mesh::heightfield::water_tile(block, &[], face_b(*coord));
        if tile.is_some() {
            stacked.set(*coord, tile);
        }
    }
    blocks
        .iter()
        .filter_map(|(how, coord, block)| match how {
            Drawn::Tile => stacked
                .resolved(*coord)
                .map(|t| tile_surface(*coord, &t, join_m())),
            Drawn::Meshed => {
                let flags = dwell_mesh::ChunkFlags {
                    smooth_water: dwell_look::water_tiers::SMOOTH_MESHED,
                    ..dwell_mesh::ChunkFlags::default()
                };
                let m = dwell_mesh::mesh_chunk_flags(
                    block,
                    &[],
                    face_b(*coord),
                    [0; 3],
                    &[],
                    None,
                    flags,
                )
                .ok()?;
                let tile = dwell_mesh::heightfield::water_tile(block, &[], face_b(*coord));
                Some(meshed_surface(
                    *coord,
                    face_b(*coord),
                    &m,
                    shown_columns(tile.as_ref()),
                ))
            }
        })
        .collect()
}
