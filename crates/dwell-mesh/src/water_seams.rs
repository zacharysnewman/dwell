//! The water seam check (owner, 2026-12-01: "Can you create tooling to help you validate and
//! resolve the issues?"; docs/DEV_TOOLS.md "Water seams"): the water surfaces chunks draw, as the
//! corners each draws, compared where two chunks draw the same corner (side by side, or one over
//! the other). A corner two chunks draw at different heights is a slot in the surface (the tan
//! lines, rings and sawtooth); a column whose water shows but which no chunk covers is a hole. One
//! analysis for the native check (every chunk from one moment of the water: the rules) and the
//! page's (what it drew, each chunk from the moment it was drawn: the timing).

use std::collections::HashMap;

use dwell_world::{CELL_H, FaceFrame};

use crate::ChunkMeshes;
use crate::heightfield::{
    COLUMNS, GRID_VERTICES, WaterTile, column_floor, drawn, grid_vertex_grounded,
};

/// Two heights for one corner closer than this (m) are the same corner.
pub const SAME_M: f32 = 0.05;

/// The water surface one chunk draws: its corners and the columns it covers, face-local.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChunkSurface {
    /// The chunk's coordinate (world chunk units).
    pub coord: [i32; 3],
    /// Whether it is a face-B chunk.
    pub face_b: bool,
    /// Its surface's corners: chunk-local (x, z) cells and face-local heights in metres from its
    /// own floor; a corner may appear at more than one height (water over water).
    pub corners: Vec<([i32; 2], f32)>,
    /// The columns (chunk-local x, z) its surface covers.
    pub covered: Vec<[i32; 2]>,
    /// The columns (chunk-local x, z) whose water shows in it (its surface should cover them).
    pub shown: Vec<[i32; 2]>,
    /// When it was drawn (ms, the page's clock; 0 natively).
    pub at_ms: f64,
    /// The join it was drawn with (owner, 2026-12-02: "walls over 0.2 m"): two surfaces apart at
    /// a corner by more than both their joins meet at a wall (the higher column's skirt or wall,
    /// down to the lower water or ground), not a slot; none: it slopes across every step.
    pub join_m: Option<f32>,
}

/// A slot or a hole, for the report and its map.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// `"side"` (two side-by-side chunks), `"stacked"` (one over the other) or `"hole"`.
    pub kind: &'static str,
    /// World cell (x, z) of the corner, or of the column for a hole.
    pub at: [i32; 2],
    /// Face-local height (m) of the corner (the higher of the two), or of the hole's water.
    pub y: f32,
    /// The gap (m) between the two chunks' heights; 0 for a hole.
    pub gap: f32,
    /// The chunks.
    pub chunks: Vec<[i32; 3]>,
    /// The time between the two chunks' drawing (ms; the page's).
    pub apart_ms: f64,
}

/// The check's result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Corners two side-by-side chunks both draw, and of those, how many differ.
    pub side: usize,
    pub side_apart: usize,
    /// Corners two chunks one over the other both draw, and how many differ.
    pub stacked: usize,
    pub stacked_apart: usize,
    /// Columns whose water shows that no chunk covers.
    pub holes: usize,
    /// The largest gap (m).
    pub worst_m: f32,
    /// Of the corners that differ, how many lie between chunks drawn at different times (the
    /// page's: more than a frame apart).
    pub apart_in_time: usize,
    /// The slots and holes (up to [`MAX_SPOTS`], the widest first).
    pub spots: Vec<Spot>,
}

/// The most spots a report lists.
pub const MAX_SPOTS: usize = 2000;

/// The face-local row of a chunk's floor (the face-local frame's chunk minimum).
fn floor_row(coord: [i32; 3], face_b: bool) -> i32 {
    let n = dwell_world::CHUNK_SIZE;
    if face_b {
        FaceFrame::B.row(coord[1] * n + n - 1)
    } else {
        coord[1] * n
    }
}

/// The surface a chunk's tile draws (the heightfield's: [`grid_vertex_grounded`], the shader's
/// reference), joining at `join_m`.
pub fn tile_surface(coord: [i32; 3], tile: &WaterTile, join_m: f32) -> ChunkSurface {
    let floors: Vec<f32> = tile.lights.iter().map(|l| column_floor(*l)).collect();
    let mut s = ChunkSurface {
        coord,
        face_b: tile.face_b,
        join_m: Some(join_m),
        ..ChunkSurface::default()
    };
    for v in 0..GRID_VERTICES {
        if let Some(p) = grid_vertex_grounded(&tile.levels, &floors, join_m, v, tile.face_b) {
            s.corners.push(([p[0] as i32, p[2] as i32], p[1]));
        }
    }
    let tile_side = COLUMNS + 2;
    for z in 0..COLUMNS {
        for x in 0..COLUMNS {
            if drawn(tile.levels[x + 1 + tile_side * (z + 1)]) {
                s.covered.push([x as i32, z as i32]);
                s.shown.push([x as i32, z as i32]);
            }
        }
    }
    dedup(&mut s);
    s
}

/// The surface a chunk's meshed water draws: its translucent triangles that face up (the smooth
/// surface's quads and the terraced tops), in metres (the meshes as a job returns them,
/// world-oriented: a face-B chunk's turned back face-local). `shown`: the columns whose water
/// shows ([`shown_columns`]).
pub fn meshed_surface(
    coord: [i32; 3],
    face_b: bool,
    meshes: &ChunkMeshes,
    shown: Vec<[i32; 2]>,
) -> ChunkSurface {
    let t = &meshes.transparent;
    let chunk_m = (f64::from(dwell_world::CHUNK_SIZE) * CELL_H) as f32;
    let p = |i: u32| -> [f32; 3] {
        let i = i as usize * 3;
        let y = t.positions[i + 1];
        [
            t.positions[i],
            if face_b { chunk_m - y } else { y },
            t.positions[i + 2],
        ]
    };
    let mut s = ChunkSurface {
        coord,
        face_b,
        shown,
        join_m: Some(dwell_look::water_tiers::HEIGHTFIELD.join_m as f32),
        ..ChunkSurface::default()
    };
    for tri in t.indices.chunks_exact(3) {
        let [a, b, c] = [p(tri[0]), p(tri[1]), p(tri[2])];
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let ny = u[2] * v[0] - u[0] * v[2];
        let area = (u[0] * v[2] - u[2] * v[0]).abs();
        if ny.abs() < 1e-6 || area < 1e-6 {
            continue; // a wall
        }
        for q in [a, b, c] {
            let (x, z) = (q[0].round(), q[2].round());
            if (q[0] - x).abs() < 1e-4 && (q[2] - z).abs() < 1e-4 {
                s.corners.push(([x as i32, z as i32], q[1]));
            }
        }
        let mid = [(a[0] + b[0] + c[0]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        s.covered
            .push([mid[0].floor() as i32, mid[1].floor() as i32]);
    }
    dedup(&mut s);
    s
}

/// The columns (chunk-local x, z) of a padded block whose top water shows in the chunk, as the
/// heightfield's tile has them (its [`drawn`] levels).
pub fn shown_columns(tile: Option<&WaterTile>) -> Vec<[i32; 2]> {
    let Some(tile) = tile else {
        return Vec::new();
    };
    let side = COLUMNS + 2;
    (0..COLUMNS * COLUMNS)
        .filter(|&k| drawn(tile.levels[k % COLUMNS + 1 + side * (k / COLUMNS + 1)]))
        .map(|k| [(k % COLUMNS) as i32, (k / COLUMNS) as i32])
        .collect()
}

fn dedup(s: &mut ChunkSurface) {
    s.corners
        .sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    s.corners
        .dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() < 1e-4);
    s.covered.sort_unstable();
    s.covered.dedup();
}

/// Compares the chunks' surfaces where they meet; `frame_ms`: two chunks drawn further apart
/// than this were drawn at different moments.
pub fn compare(surfaces: &[ChunkSurface], frame_ms: f64) -> Report {
    let n = dwell_world::CHUNK_SIZE;
    // world corner (face, x, z) → (chunk index, face-local height)
    let mut at: HashMap<(bool, i32, i32), Vec<(usize, f32)>> = HashMap::new();
    for (k, s) in surfaces.iter().enumerate() {
        let floor = floor_row(s.coord, s.face_b) as f32 * CELL_H as f32;
        for &([x, z], y) in &s.corners {
            at.entry((s.face_b, s.coord[0] * n + x, s.coord[2] * n + z))
                .or_default()
                .push((k, floor + y));
        }
    }
    let mut r = Report::default();
    let mut spots = Vec::new();
    for (&(_, x, z), hs) in &at {
        // each pair of chunks drawing the corner, at their nearest heights
        let mut chunks: Vec<usize> = hs.iter().map(|&(k, _)| k).collect();
        chunks.sort_unstable();
        chunks.dedup();
        for (i, &a) in chunks.iter().enumerate() {
            for &b in &chunks[i + 1..] {
                let (ca, cb) = (surfaces[a].coord, surfaces[b].coord);
                let stacked = ca[0] == cb[0] && ca[2] == cb[2] && (ca[1] - cb[1]).abs() == 1;
                if !stacked && ca[1] != cb[1] {
                    continue; // neither side by side nor one over the other
                }
                let (mut gap, mut y) = (f32::MAX, 0.0f32);
                for &(_, ha) in hs.iter().filter(|e| e.0 == a) {
                    for &(_, hb) in hs.iter().filter(|e| e.0 == b) {
                        if (ha - hb).abs() < gap {
                            gap = (ha - hb).abs();
                            y = ha.max(hb);
                        }
                    }
                }
                if stacked {
                    r.stacked += 1;
                } else {
                    r.side += 1;
                }
                if gap <= SAME_M {
                    continue;
                }
                // a step past both surfaces' joins: the wall between, as intended (chained
                // joins, heightfield.rs `join_group`: columns drawing a corner apart are in
                // different chains, more than the join apart, the higher one's wall between)
                if let (Some(ja), Some(jb)) = (surfaces[a].join_m, surfaces[b].join_m)
                    && gap > ja.max(jb) + 1e-3
                {
                    continue;
                }
                if stacked {
                    r.stacked_apart += 1;
                } else {
                    r.side_apart += 1;
                }
                r.worst_m = r.worst_m.max(gap);
                let apart_ms = (surfaces[a].at_ms - surfaces[b].at_ms).abs();
                if apart_ms > frame_ms {
                    r.apart_in_time += 1;
                }
                spots.push(Spot {
                    kind: if stacked { "stacked" } else { "side" },
                    at: [x, z],
                    y,
                    gap,
                    chunks: vec![ca, cb],
                    apart_ms,
                });
            }
        }
    }
    // holes: a column whose water shows in a chunk that no chunk covers
    let mut covered: HashMap<(bool, i32, i32), ()> = HashMap::new();
    for s in surfaces {
        for &[x, z] in &s.covered {
            covered.insert((s.face_b, s.coord[0] * n + x, s.coord[2] * n + z), ());
        }
    }
    for s in surfaces {
        let floor = floor_row(s.coord, s.face_b) as f32 * CELL_H as f32;
        for &[x, z] in &s.shown {
            let w = (s.face_b, s.coord[0] * n + x, s.coord[2] * n + z);
            if !covered.contains_key(&w) {
                r.holes += 1;
                spots.push(Spot {
                    kind: "hole",
                    at: [w.1, w.2],
                    y: floor,
                    gap: 0.0,
                    chunks: vec![s.coord],
                    apart_ms: 0.0,
                });
            }
        }
    }
    spots.sort_by(|a, b| b.gap.total_cmp(&a.gap));
    spots.truncate(MAX_SPOTS);
    r.spots = spots;
    r
}

impl Report {
    /// The report as JSON (the native check's output, the page's `__dwell.waterSeams`).
    pub fn to_json(&self) -> String {
        let spots: Vec<String> = self
            .spots
            .iter()
            .map(|s| {
                let chunks: Vec<String> = s
                    .chunks
                    .iter()
                    .map(|c| format!("[{},{},{}]", c[0], c[1], c[2]))
                    .collect();
                format!(
                    "{{\"kind\":\"{}\",\"at\":[{},{}],\"y\":{:.3},\"gap\":{:.3},\"chunks\":[{}],\"apartMs\":{:.0}}}",
                    s.kind,
                    s.at[0],
                    s.at[1],
                    s.y,
                    s.gap,
                    chunks.join(","),
                    s.apart_ms
                )
            })
            .collect();
        format!(
            "{{\"side\":{},\"sideApart\":{},\"stacked\":{},\"stackedApart\":{},\"holes\":{},\"worstM\":{:.3},\"apartInTime\":{},\"spots\":[{}]}}",
            self.side,
            self.side_apart,
            self.stacked,
            self.stacked_apart,
            self.holes,
            self.worst_m,
            self.apart_in_time,
            spots.join(",")
        )
    }
}

/// How a waterfall's sheet meets the surfaces round it (owner's step 2, 2026-12-02: the falls'
/// joins in the seam check): each fall face's lip edge, the drawn corners there against the
/// fall's lip (its top join) and its landing (its bottom join).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FallJoins {
    /// Fall faces checked (a fall `width` faces wide counts each).
    pub faces: usize,
    /// Of those, how many have no drawn corner within [`SAME_M`] of the lip at both ends of their
    /// edge (the sheet's top stands off the water it pours from).
    pub top_apart: usize,
    /// How many have no drawn corner within [`SAME_M`] of the landing at their edge (the lower
    /// water meets the edge at another height: it ramps up to the lip, or stops short).
    pub bottom_apart: usize,
    /// The largest top and bottom gaps (m).
    pub worst_top_m: f32,
    pub worst_bottom_m: f32,
}

impl FallJoins {
    /// The joins as JSON (the seam check's reports).
    pub fn to_json(&self) -> String {
        format!(
            "{{\"faces\":{},\"topApart\":{},\"bottomApart\":{},\"worstTopM\":{:.3},\"worstBottomM\":{:.3}}}",
            self.faces, self.top_apart, self.bottom_apart, self.worst_top_m, self.worst_bottom_m
        )
    }
}

/// [`FallJoins`] of `falls` against the drawn `surfaces` (face-local, each corner placed in its
/// face's frame by its chunk's floor).
pub fn fall_joins(surfaces: &[ChunkSurface], falls: &[dwell_world::falls::Fall]) -> FallJoins {
    let n = dwell_world::CHUNK_SIZE;
    // every drawn corner by face and world cell (x, z), at face-local heights (m)
    let mut at: HashMap<(bool, [i32; 2]), Vec<f32>> = HashMap::new();
    for s in surfaces {
        let floor = (f64::from(floor_row(s.coord, s.face_b)) * CELL_H) as f32;
        for &([x, z], h) in &s.corners {
            at.entry((s.face_b, [s.coord[0] * n + x, s.coord[2] * n + z]))
                .or_default()
                .push(floor + h);
        }
    }
    let mut out = FallJoins::default();
    for fall in falls {
        let [dx, dz] = dwell_world::falls::DIRS[usize::from(fall.dir)];
        let along = if dx == 0 { [1, 0] } else { [0, 1] };
        for k in 0..fall.width as i32 {
            let (x, z) = (fall.x + along[0] * k, fall.z + along[1] * k);
            // the edge between the high column and the one it falls toward: its two corners
            let (ex, ez) = (x + dx.max(0), z + dz.max(0));
            let ends = if dx == 0 {
                [[x, ez], [x + 1, ez]]
            } else {
                [[ex, z], [ex, z + 1]]
            };
            let gap = |target: f64| -> f32 {
                ends.iter()
                    .map(|c| {
                        at.get(&(fall.face.is_b(), *c)).map_or(f32::MAX, |hs| {
                            hs.iter()
                                .map(|h| (h - target as f32).abs())
                                .fold(f32::MAX, f32::min)
                        })
                    })
                    .fold(0.0, f32::max)
            };
            let (top, bottom) = (gap(fall.lip), gap(fall.land));
            out.faces += 1;
            if top > SAME_M {
                out.top_apart += 1;
                out.worst_top_m = out.worst_top_m.max(top.min(1000.0));
            }
            if bottom > SAME_M {
                out.bottom_apart += 1;
                out.worst_bottom_m = out.worst_bottom_m.max(bottom.min(1000.0));
            }
        }
    }
    out
}
