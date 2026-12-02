//! The flood light (docs/DAY_NIGHT.md §11): tunnels and caves, edits undone, load order, chunk
//! borders, emitters, both faces; every incremental update checked against a relight from
//! scratch.

use super::*;
use crate::{FaceFrame, MIDPLANE_Y, VoxelWorld, empty_generator};

const NC: i32 = CHUNK_SIZE;
/// The face-local chunk row the fixtures stand in, and its first row.
const ROW: i32 = MIDPLANE_Y.div_euclid(NC) + 2;
const BASE: i32 = ROW * NC;
/// The ground's top (its first air row).
const GROUND: i32 = BASE + 8;

fn rock() -> StateId {
    dwell_blocks::require("dwell:sandbox_floor")
}

/// The fixture's emitter (`shared/blocks/fixtures/test.json` `test:lamp`), registered from its
/// data as a server mod would (ADR 0038): no build block emits light yet.
fn lamp() -> StateId {
    static ID: std::sync::OnceLock<StateId> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        dwell_blocks::state("test:lamp").unwrap_or_else(|| {
            let mut row = *dwell_blocks::fixture::STATES
                .iter()
                .find(|s| s.name == "test:lamp")
                .expect("the fixture has test:lamp");
            row.shape_index = dwell_blocks::info(rock()).shape_index;
            dwell_blocks::register(
                dwell_blocks::Origin::Server,
                dwell_blocks::NewBlock {
                    name: "test:lamp".into(),
                    properties: Vec::new(),
                    states: vec![row],
                },
            )
            .expect("registers")
        })
    })
}

/// Face-local cells built on face `f`, then held by a lit world chunk by chunk.
struct Fixture {
    f: FaceFrame,
    src: VoxelWorld,
}

impl Fixture {
    fn new(f: FaceFrame) -> Self {
        Self {
            f,
            src: VoxelWorld::new(empty_generator(), None),
        }
    }

    fn fill(&mut self, lo: [i32; 3], hi: [i32; 3], id: StateId) {
        for y in lo[1]..hi[1] {
            for z in lo[2]..hi[2] {
                for x in lo[0]..hi[0] {
                    let [wx, wy, wz] = self.f.cell([x, y, z]);
                    self.src.set_voxel(wx, wy, wz, id);
                }
            }
        }
    }

    /// The world chunks of face-local chunks x in `xs`, rows ROW + `dys`, z in `zs`.
    fn chunks(
        &self,
        xs: std::ops::RangeInclusive<i32>,
        dys: std::ops::RangeInclusive<i32>,
        zs: std::ops::RangeInclusive<i32>,
    ) -> Vec<ChunkCoord> {
        let mut out = Vec::new();
        for dy in dys {
            for z in zs.clone() {
                for x in xs.clone() {
                    out.push(self.f.chunk(ChunkCoord::new(x, ROW + dy, z)));
                }
            }
        }
        out
    }

    /// A lit world holding `order`'s chunks, loaded in that order.
    fn lit(&mut self, order: &[ChunkCoord]) -> VoxelWorld {
        let mut w = VoxelWorld::streamed();
        w.enable_light();
        for &c in order {
            self.load(&mut w, c);
        }
        w
    }

    fn load(&mut self, w: &mut VoxelWorld, c: ChunkCoord) {
        if let Some(chunk) = self.src.find(c) {
            w.put(c, chunk.clone());
        }
        w.light_load(c);
    }

    /// The sky and block light of face-local cell `p`.
    fn at(&self, w: &VoxelWorld, p: [i32; 3]) -> (u8, u8) {
        let v = w.light().expect("lit").get(self.f.cell(p)).expect("held");
        (sky_of(v), block_of(v))
    }
}

/// Every held cell's light, by world cell.
fn snapshot(w: &VoxelWorld, chunks: &[ChunkCoord]) -> Vec<u8> {
    snapshot_of(w.light().expect("lit"), chunks)
}

fn snapshot_of(l: &LightMap, chunks: &[ChunkCoord]) -> Vec<u8> {
    let mut out = Vec::with_capacity(chunks.len() * CHUNK_VOLUME);
    let mut sorted = chunks.to_vec();
    sorted.sort_by_key(|c| (c.x, c.y, c.z));
    for c in sorted {
        for i in 0..CHUNK_VOLUME as u16 {
            let [x, y, z] = coords(i);
            out.push(
                l.get([c.x * NC + x, c.y * NC + y, c.z * NC + z])
                    .expect("held"),
            );
        }
    }
    out
}

/// The world relit from nothing agrees with what the updates left.
fn assert_matches_scratch(w: &mut VoxelWorld, chunks: &[ChunkCoord], what: &str) {
    let before = snapshot(w, chunks);
    let voxels = w.chunk_table();
    let mut fresh = LightMap::new();
    for &c in chunks {
        fresh.load(voxels, c);
    }
    fresh.relit_from_scratch(voxels);
    let after = snapshot_of(&fresh, chunks);
    let differ = before.iter().zip(&after).filter(|(x, y)| x != y).count();
    assert_eq!(
        differ, 0,
        "{what}: {differ} cells differ from a relight from scratch"
    );
}

/// Ground, and a hill from x = 4 on, 10 m over the ground, with a 2 m × 2 m tunnel 20 m into it.
fn tunnel(f: FaceFrame) -> Fixture {
    let mut fx = Fixture::new(f);
    fx.fill([-40, BASE, -40], [72, GROUND, 72], rock());
    fx.fill([4, GROUND, -40], [72, GROUND + 20, 72], rock());
    fx.fill([4, GROUND, 15], [24, GROUND + 4, 17], 0);
    fx
}

crate::both_faces!(
    /// Daylight falls off into a carved tunnel: a level a metre from its mouth, dark 15 m in.
    fn a_tunnel_darkens_with_depth(f: FaceFrame) {
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let w = fx.lit(&chunks);
        let floor = |x| fx.at(&w, [x, GROUND, 16]).0;
        assert_eq!(
            fx.at(&w, [0, GROUND, 16]).0,
            LIGHT_MAX,
            "open ground outside"
        );
        assert_eq!(floor(4), LIGHT_MAX - 1, "under the mouth's roof");
        for x in 5..=14 {
            assert!(floor(x) < floor(x - 1), "falls off at {x} m: {}", floor(x));
        }
        assert!(floor(9) <= 10, "5 m in: {}", floor(9));
        assert!(floor(14) <= 5, "10 m in: {}", floor(14));
        assert_eq!(floor(19), 0, "15 m in");
        assert!(
            LIGHT.sky(f64::from(floor(14))) < 0.15,
            "10 m in is near the floor"
        );
        assert_eq!(LIGHT.direct(f64::from(floor(14))), 0.0, "no sun 10 m in");
        // Its walls and ceiling fall off with it.
        assert_eq!(fx.at(&w, [19, GROUND + 3, 15]).0, 0);
    }
);

crate::both_faces!(
    /// A tunnel under a hill, across chunks and longer than any mesh job's data, is dark along
    /// its length but near its mouth.
    fn a_long_tunnel_under_a_hill_is_dark(f: FaceFrame) {
        let mut fx = Fixture::new(f);
        fx.fill([-40, BASE, -40], [104, GROUND, 72], rock());
        // A hill 30 m tall (rows into the chunk row above).
        fx.fill([4, GROUND, -40], [104, GROUND + 60, 72], rock());
        fx.fill([4, GROUND, 15], [96, GROUND + 4, 17], 0);
        let chunks = fx.chunks(-1..=3, -1..=2, -1..=1);
        let w = fx.lit(&chunks);
        for x in 19..96 {
            assert_eq!(fx.at(&w, [x, GROUND, 16]).0, 0, "{x} m");
        }
    }
);

crate::both_faces!(
    /// A cave roofed 10 m over its floor (no sky ray reaches the roof) is dark, and a shaft to the
    /// sky lights the floor under it.
    fn a_tall_cave_is_dark_and_a_shaft_lights_it(f: FaceFrame) {
        let mut fx = Fixture::new(f);
        fx.fill([-40, BASE, -40], [72, GROUND + 24, 72], rock());
        fx.fill([4, GROUND, 4], [28, GROUND + 20, 28], 0);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let mut w = fx.lit(&chunks);
        assert_eq!(fx.at(&w, [16, GROUND, 16]).0, 0);
        // A 1 m shaft from the cave's roof to the hill's top.
        let shaft: Vec<[i32; 3]> = (GROUND + 20..GROUND + 24)
            .map(|y| f.cell([16, y, 16]))
            .collect();
        for &[x, y, z] in &shaft {
            w.set_voxel(x, y, z, 0);
        }
        w.light_edited(&shaft);
        assert_eq!(fx.at(&w, [16, GROUND, 16]).0, LIGHT_MAX, "under the shaft");
        assert_eq!(fx.at(&w, [18, GROUND, 16]).0, LIGHT_MAX - 2, "beside it");
        assert_matches_scratch(&mut w, &chunks, "after the shaft");
    }
);

crate::both_faces!(
    /// Carving a tunnel and filling it back restores the light exactly (removal and addition).
    fn placing_a_block_back_restores_the_light(f: FaceFrame) {
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let mut w = fx.lit(&chunks);
        let before = snapshot(&w, &chunks);
        // Dig 3 m on, then put it back.
        let dig: Vec<[i32; 3]> = (24..27)
            .flat_map(|x| (GROUND..GROUND + 4).flat_map(move |y| (15..17).map(move |z| [x, y, z])))
            .map(|p| f.cell(p))
            .collect();
        for &[x, y, z] in &dig {
            w.set_voxel(x, y, z, 0);
        }
        w.light_edited(&dig);
        assert!(fx.at(&w, [26, GROUND, 16]).0 < fx.at(&w, [23, GROUND, 16]).0.max(1));
        assert_matches_scratch(&mut w, &chunks, "dug");
        for &[x, y, z] in &dig {
            w.set_voxel(x, y, z, rock());
        }
        w.light_edited(&dig);
        assert_eq!(snapshot(&w, &chunks), before, "filled back");
        // A block placed at the mouth darkens the tunnel; taken away, it lights it again.
        let mouth = [f.cell([4, GROUND + 1, 16])];
        let [x, y, z] = mouth[0];
        w.set_voxel(x, y, z, rock());
        w.light_edited(&mouth);
        assert_matches_scratch(&mut w, &chunks, "a block at the mouth");
        w.set_voxel(x, y, z, 0);
        w.light_edited(&mouth);
        assert_eq!(snapshot(&w, &chunks), before, "taken away");
    }
);

crate::both_faces!(
    /// The light is the same whatever order the chunks arrive in, and the same as a relight from
    /// scratch, across chunk borders (the tunnel crosses into the next chunk and the hill into the
    /// row above).
    fn light_is_the_same_whatever_the_load_order(f: FaceFrame) {
        let mut fx = tunnel(f);
        // Leaves over open ground and an emitter in the tunnel, across borders.
        fx.fill(
            [-6, GROUND + 4, 28],
            [2, GROUND + 8, 36],
            dwell_blocks::require("dwell:leaves"),
        );
        fx.fill([22, GROUND, 16], [23, GROUND + 1, 17], lamp());
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let reference = {
            let mut w = fx.lit(&chunks);
            assert_matches_scratch(&mut w, &chunks, "in order");
            snapshot(&w, &chunks)
        };
        let mut seed = 12345u64;
        for round in 0..4 {
            let mut order = chunks.clone();
            for i in (1..order.len()).rev() {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                order.swap(i, (seed >> 33) as usize % (i + 1));
            }
            if round == 0 {
                order.reverse();
            }
            let w = fx.lit(&order);
            assert_eq!(snapshot(&w, &chunks), reference, "order {round}");
        }
        // Unloading the chunks above and loading them again, too.
        let mut w = fx.lit(&chunks);
        let above = fx.chunks(-1..=1, 1..=1, -1..=1);
        for &c in &above {
            w.remove(c);
            w.light_unload(c);
        }
        let rest: Vec<ChunkCoord> = chunks
            .iter()
            .copied()
            .filter(|c| !above.contains(c))
            .collect();
        assert_matches_scratch(&mut w, &rest, "the row above unloaded");
        for &c in &above {
            fx.load(&mut w, c);
        }
        assert_eq!(snapshot(&w, &chunks), reference, "loaded again");
    }
);

crate::both_faces!(
    /// Unloading relights only the light that came from the chunks that go (the 0.22.9 stalls:
    /// each dropped chunk cleared and refilled every open-air column beside and below it, a
    /// 1–2 s long task when a fast flight dropped a batch). The open air over a hill goes one
    /// chunk at a time from the top (flying down), and a column five chunks tall goes at once
    /// (flying past): the light agrees with a relight from scratch, and the chunks left, whose
    /// light doesn't change but where the column's lamp reached, are hardly written.
    fn unloading_relights_only_what_came_from_the_chunks(f: FaceFrame) {
        let mut fx = tunnel(f);
        // A lamp on the hill in the column that goes, its light reaching over the border.
        fx.fill([33, GROUND + 20, 16], [34, GROUND + 21, 17], lamp());
        let chunks = fx.chunks(-1..=1, -1..=3, -1..=1);
        let column = fx.chunks(1..=1, -1..=3, 0..=0);
        let rest: Vec<ChunkCoord> = chunks
            .iter()
            .copied()
            .filter(|c| !column.contains(c))
            .collect();
        // What the lamp lit outside the column, cleared and refilled dark: two writes a cell.
        let lamp_lit = {
            let w = fx.lit(&chunks);
            let l = w.light().expect("lit");
            snapshot_of(l, &rest)
                .iter()
                .filter(|&&v| block_of(v) > 0)
                .count() as u64
        };
        assert!(lamp_lit > 0, "the lamp lights across the border");
        // Generous: two writes for each cell of the column's four side faces, besides the lamp's.
        let bound = 2 * lamp_lit + 2 * 4 * 4 * (NC * NC) as u64;

        let mut w = fx.lit(&chunks);
        let before = w.light().expect("lit").writes();
        let air = fx.chunks(1..=1, 1..=3, 0..=0);
        for &c in air.iter().rev() {
            w.remove(c);
            w.light_unload(c);
        }
        let one_by_one = w.light().expect("lit").writes() - before;
        let left: Vec<ChunkCoord> = chunks
            .iter()
            .copied()
            .filter(|c| !air.contains(c))
            .collect();
        assert_matches_scratch(
            &mut w,
            &left,
            "the air unloaded from the top, one at a time",
        );

        let mut w = fx.lit(&chunks);
        let before = w.light().expect("lit").writes();
        for &c in &column {
            w.remove(c);
        }
        w.light_unload_many(&column);
        let together = w.light().expect("lit").writes() - before;
        assert_matches_scratch(&mut w, &rest, "the column unloaded at once");

        assert!(
            one_by_one <= bound && together <= bound,
            "unloading wrote {one_by_one} cells one at a time and {together} at once \
             (bound {bound}): the relight cascaded through chunks whose light didn't change"
        );
        // And loading the column back gives the light it had.
        let reference = snapshot(&fx.lit(&chunks), &chunks);
        for &c in &column {
            fx.load(&mut w, c);
        }
        assert_eq!(snapshot(&w, &chunks), reference, "loaded again");
    }
);

crate::both_faces!(
    /// Random batches of chunks unloaded and loaded again, in random order, over the tunnel, the
    /// hill, leaves and a lamp: the light after each agrees with a relight from scratch (the
    /// unload's and the load's shortcuts change nothing).
    fn random_loads_and_unloads_agree_with_a_relight_from_scratch(f: FaceFrame) {
        let mut fx = tunnel(f);
        fx.fill(
            [-6, GROUND + 4, 28],
            [2, GROUND + 8, 36],
            dwell_blocks::require("dwell:leaves"),
        );
        fx.fill([33, GROUND + 20, 16], [34, GROUND + 21, 17], lamp());
        fx.fill([22, GROUND, 16], [23, GROUND + 1, 17], lamp());
        let all = fx.chunks(-1..=1, -1..=2, -1..=1);
        let mut w = fx.lit(&all);
        let mut held = all.clone();
        let mut out: Vec<ChunkCoord> = Vec::new();
        let mut seed = 99u64;
        let mut next = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        for round in 0..6 {
            if round % 2 == 0 || out.is_empty() {
                let k = 1 + next(6);
                let batch: Vec<ChunkCoord> = (0..k).map(|_| held[next(held.len())]).collect();
                for &c in &batch {
                    w.remove(c);
                }
                w.light_unload_many(&batch);
                held.retain(|c| !batch.contains(c));
                for c in batch {
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            } else {
                for _ in 0..1 + next(out.len()) {
                    let c = out.swap_remove(next(out.len()));
                    fx.load(&mut w, c);
                    held.push(c);
                }
            }
            assert_matches_scratch(&mut w, &held, &format!("round {round}"));
        }
    }
);

crate::both_faces!(
    /// A chunk held over open air the sky lit (flying up: the chunks above arrive after the ones
    /// below) relights only the columns it covers: under its overhang, not the open air beside it,
    /// which kept the sky (0.22.9 cleared and refilled every column under it, 100–150 thousand
    /// cell writes, 5–9 ms native a chunk). Leaves in it filter the sky under them.
    fn a_chunk_over_open_air_relights_only_the_columns_it_covers(f: FaceFrame) {
        let mut fx = Fixture::new(f);
        fx.fill([-40, BASE, -40], [72, GROUND, 72], rock());
        // In the row above: an 8 × 8 overhang 4 m thick, and leaves beside it.
        fx.fill([4, BASE + NC + 2, 4], [12, BASE + NC + 6, 12], rock());
        fx.fill(
            [16, BASE + NC + 2, 4],
            [20, BASE + NC + 4, 8],
            dwell_blocks::require("dwell:leaves"),
        );
        let ground = fx.chunks(-1..=1, 0..=0, -1..=1);
        let top = f.chunk(ChunkCoord::new(0, ROW + 1, 0));
        let mut w = fx.lit(&ground);
        let before = w.light().expect("lit").writes();
        fx.load(&mut w, top);
        let writes = w.light().expect("lit").writes() - before;
        let mut all = ground.clone();
        all.push(top);
        assert_matches_scratch(&mut w, &all, "the chunk above loaded last");
        assert!(
            fx.at(&w, [8, GROUND, 8]).0 < LIGHT_MAX,
            "shaded under the overhang"
        );
        assert_eq!(fx.at(&w, [24, GROUND, 24]).0, LIGHT_MAX, "open ground");
        // Its own cells lit once, and the columns it shades (with what spreads beside them).
        let bound = CHUNK_VOLUME as u64 + 2 * 24 * 24 * (NC as u64);
        assert!(
            writes <= bound,
            "loading the chunk wrote {writes} cells (bound {bound}): the relight cascaded down \
             the open air under it"
        );
    }
);

crate::both_faces!(
    /// An emitter (the fixture lamp, `emits` by data alone) lights the cells around it, falling
    /// off with distance, through a dark tunnel and across a chunk border.
    fn the_fixture_lamp_lights_its_surroundings(f: FaceFrame) {
        let lamp = lamp();
        assert_eq!(dwell_blocks::info(lamp).emits, 14);
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let mut w = fx.lit(&chunks);
        assert_eq!(fx.at(&w, [20, GROUND, 16]).1, 0, "no block light before");
        let at = f.cell([22, GROUND + 3, 16]);
        w.set_voxel(at[0], at[1], at[2], lamp);
        w.light_edited(&[at]);
        assert_eq!(fx.at(&w, [22, GROUND + 3, 16]).1, 14, "its own cell");
        assert_eq!(fx.at(&w, [22, GROUND + 2, 16]).1, 13, "under it");
        assert_eq!(fx.at(&w, [20, GROUND + 3, 16]).1, 12, "2 m along");
        assert_eq!(
            fx.at(&w, [22, GROUND, 16]).1,
            11,
            "the floor under it, 1.5 m down"
        );
        assert_eq!(fx.at(&w, [22, GROUND, 16]).0, 0, "no sky there");
        assert_matches_scratch(&mut w, &chunks, "lamp placed");
        w.set_voxel(at[0], at[1], at[2], 0);
        w.light_edited(&[at]);
        assert_eq!(fx.at(&w, [20, GROUND, 16]).1, 0, "gone with it");
    }
);

crate::both_faces!(
    /// The torch (a build block, docs/LIGHTS.md), 1 m over two cells: placed on a tunnel's floor it
    /// lights the tunnel through the flood light from its flame (the upper cell's `emits`; both
    /// cells let the light through), and broken (either cell, both go) it takes its light with it,
    /// both as a relight from scratch has it.
    fn a_placed_torch_lights_the_tunnel_and_takes_its_light_when_broken(f: FaceFrame) {
        let torch = dwell_blocks::require("dwell:torch");
        let flame = dwell_blocks::info(dwell_blocks::require("dwell:torch_upper"));
        assert_eq!((flame.emits, flame.light_filter), (14, 0));
        assert_eq!(dwell_blocks::info(torch).light_filter, 0);
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let mut w = fx.lit(&chunks);
        let before = snapshot(&w, &chunks);
        let at = f.cell([22, GROUND, 16]);
        let put = crate::edit::edit_writes(&mut w, at, torch);
        assert_eq!(put.len(), 2, "both cells");
        let cells: Vec<[i32; 3]> = put.iter().map(|(c, _)| *c).collect();
        for &([x, y, z], m) in &put {
            w.set_voxel(x, y, z, m);
        }
        w.light_edited(&cells);
        assert_eq!(fx.at(&w, [22, GROUND + 1, 16]).1, 14, "the flame's cell");
        assert_eq!(fx.at(&w, [22, GROUND, 16]).1, 13, "the stick's, under it");
        assert_eq!(fx.at(&w, [19, GROUND, 16]).1, 10, "3 m along the floor");
        assert_matches_scratch(&mut w, &chunks, "torch placed");
        let gone = crate::edit::edit_writes(&mut w, at, 0);
        assert_eq!(gone.len(), 2, "breaking the stick takes the flame");
        for &([x, y, z], m) in &gone {
            w.set_voxel(x, y, z, m);
        }
        w.light_edited(&cells);
        assert_eq!(snapshot(&w, &chunks), before, "broken: the light as before");
    }
);

crate::both_faces!(
    /// The placed light sources are indexed with the flood light (docs/LIGHTS.md §4): a placed
    /// torch's flame cell is found near the eye, nearest first, and is gone once broken or its
    /// chunk unloaded.
    fn placed_light_sources_are_found_near_the_eye(f: FaceFrame) {
        let torch = dwell_blocks::require("dwell:torch");
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let mut w = fx.lit(&chunks);
        let at = f.cell([22, GROUND, 16]);
        let put = crate::edit::edit_writes(&mut w, at, torch);
        for &([x, y, z], m) in &put {
            w.set_voxel(x, y, z, m);
        }
        let cells: Vec<[i32; 3]> = put.iter().map(|(c, _)| *c).collect();
        w.light_edited(&cells);
        let flame = crate::edit::above(at);
        let eye = crate::pos_of_cell(f.cell([20, GROUND + 3, 16]));
        let found = w.light_sources_near(eye, 8.0);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, flame, "the flame's cell");
        assert_eq!(found[0].1, dwell_blocks::require("dwell:torch_upper"));
        assert!(w.light_sources_near(eye, 1.0).is_empty(), "out of reach");
        // A chunk loaded with one in it indexes it too.
        let coord = crate::chunk_of(flame[0], flame[1], flame[2]);
        w.light_load(coord);
        assert_eq!(w.light_sources_near(eye, 8.0).len(), 1);
        let gone = crate::edit::edit_writes(&mut w, flame, 0);
        for &([x, y, z], m) in &gone {
            w.set_voxel(x, y, z, m);
        }
        w.light_edited(&cells);
        assert!(w.light_sources_near(eye, 8.0).is_empty(), "broken");
    }
);

crate::both_faces!(
    /// Random edits across chunk borders, each followed by the incremental update, always agree
    /// with a relight from scratch.
    fn random_edits_agree_with_a_relight_from_scratch(f: FaceFrame) {
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=0, -1..=1, -1..=0);
        let mut w = fx.lit(&chunks);
        let leaves = dwell_blocks::require("dwell:leaves");
        let lamp = lamp();
        let ids = [0, rock(), leaves, lamp, 0, 0];
        let mut seed = 99u64;
        let mut rnd = |n: i32| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) % n as u64) as i32
        };
        for step in 0..60 {
            let mut cells = Vec::new();
            let id = ids[rnd(ids.len() as i32) as usize];
            let (x, y, z) = (rnd(16) - 2, GROUND - 2 + rnd(30), rnd(16) - 2);
            for k in 0..1 + rnd(6) {
                let c = f.cell([x + k, y, z]);
                w.set_voxel(c[0], c[1], c[2], id);
                cells.push(c);
            }
            w.light_edited(&cells);
            if step % 6 == 5 {
                assert_matches_scratch(&mut w, &chunks, &format!("step {step}"));
            }
        }
    }
);

crate::both_faces!(
    /// Under leaves the sky is dimmed, not shut out; under water it fades with depth.
    fn leaves_and_water_filter_the_sky(f: FaceFrame) {
        let mut fx = Fixture::new(f);
        fx.fill([-40, BASE, -40], [72, GROUND, 72], rock());
        fx.fill(
            [0, GROUND + 6, 0],
            [8, GROUND + 7, 8],
            dwell_blocks::require("dwell:leaves"),
        );
        fx.fill(
            [16, BASE + 2, 0],
            [24, GROUND, 8],
            dwell_blocks::require("dwell:water"),
        );
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let w = fx.lit(&chunks);
        let under = fx.at(&w, [4, GROUND, 4]).0;
        assert!(under > 0 && under < LIGHT_MAX, "under the canopy: {under}");
        let shallow = fx.at(&w, [20, GROUND - 1, 4]).0;
        let deep = fx.at(&w, [20, BASE + 2, 4]).0;
        assert!(shallow < LIGHT_MAX && deep < shallow, "{shallow} → {deep}");
    }
);

#[test]
fn the_brightness_curves_and_the_direct_ramp() {
    // face-a-only: functions of a level.
    let t = LIGHT;
    assert_eq!(t.sky(15.0), 1.0);
    assert_eq!(t.sky(0.0), 0.0);
    assert!(t.sky(14.0) < 1.0 && t.sky(7.0) < 0.5 * 7.0 / 15.0 + 0.1);
    assert_eq!(t.direct(15.0), 1.0);
    assert_eq!(t.direct(f64::from(t.direct_from)), 0.0);
    assert!(t.direct(13.0) > 0.0 && t.direct(13.0) < 1.0);
}

crate::both_faces!(
    /// A character's light (your arms, a player's body) follows the cells around it, smoothly as
    /// it moves, and eases over time: walking into the tunnel fades it rather than popping.
    fn a_characters_light_follows_the_cells_and_eases(f: FaceFrame) {
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let w = fx.lit(&chunks);
        let l = w.light().expect("lit");
        // An eye 1.6 m over the tunnel's floor (face-local x metres along it), world metres.
        let eye = |x: f64| f.point([x, f64::from(GROUND) * crate::CELL_H + 1.6, 16.0]);
        let outside = l.sample(eye(-4.0));
        let mouth = l.sample(eye(4.5));
        let five = l.sample(eye(9.0));
        let deep = l.sample(eye(19.0));
        assert_eq!(outside, [1.0, 0.0], "open sky");
        assert!(mouth[0] < 1.0 && mouth[0] > five[0], "{mouth:?} {five:?}");
        assert_eq!(deep, [0.0, 0.0], "15 m in");
        // Smooth: a small step moves it a little.
        let (a, b) = (l.sample(eye(6.0))[0], l.sample(eye(6.1))[0]);
        assert!((a - b).abs() < 0.02 && a > b, "{a} {b}");
        // Eased: from the mouth into the dark, a frame moves it a little, a second most of the way.
        let mut e = EasedLight::default();
        assert_eq!(
            e.update(outside, 1.0 / 60.0, LIGHT.character_ease_s),
            outside
        );
        let one = e.update(deep, 1.0 / 60.0, LIGHT.character_ease_s)[0];
        assert!(one < 1.0 && one > 0.9, "after a frame: {one}");
        let mut v = one;
        for _ in 0..59 {
            v = e.update(deep, 1.0 / 60.0, LIGHT.character_ease_s)[0];
        }
        assert!(v < 0.05, "after a second: {v}");
        // An emitter's glow reaches it too.
        let mut w = fx.lit(&chunks);
        let at = f.cell([19, GROUND + 3, 16]);
        w.set_voxel(at[0], at[1], at[2], lamp());
        w.light_edited(&[at]);
        assert!(w.light().expect("lit").sample(eye(19.0))[1] > 0.7);
    }
);

/// The tunnel with a lamp in it, held chunk by chunk with each chunk's light resumed `steps`
/// cells at a time (docs/BUGS.md #72); returns the world, the most cell writes one resume made
/// and how many resumes the slowest chunk took.
fn lit_in_slices(fx: &mut Fixture, order: &[ChunkCoord], steps: usize) -> (VoxelWorld, u64, usize) {
    let mut w = VoxelWorld::streamed();
    w.enable_light();
    let (mut most, mut longest) = (0, 0);
    for &c in order {
        if let Some(chunk) = fx.src.find(c) {
            w.put(c, chunk.clone());
        }
        w.light_begin(c);
        let mut n = 0;
        loop {
            let before = w.light().expect("lit").writes();
            let done = w.light_resume(steps);
            most = most.max(w.light().expect("lit").writes() - before);
            n += 1;
            if done {
                break;
            }
            assert_eq!(w.light_pending(), Some(c), "part way");
        }
        longest = longest.max(n);
    }
    (w, most, longest)
}

fn lamp_tunnel(f: FaceFrame) -> Fixture {
    let mut fx = tunnel(f);
    fx.fill([10, GROUND, 16], [11, GROUND + 1, 17], lamp());
    fx
}

crate::both_faces!(
    /// A chunk's light resumed a slice at a time ends as the one-shot load's, and no slice does
    /// more than its share (BUGS.md #72: one chunk's light was 15–20 ms of a frame at CPU 6×).
    fn a_chunk_lit_a_slice_at_a_time_ends_as_the_one_shot_light(f: FaceFrame) {
        let mut fx = lamp_tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let whole = snapshot(&fx.lit(&chunks), &chunks);
        let steps = 512;
        let (w, most, longest) = lit_in_slices(&mut fx, &chunks, steps);
        assert!(
            longest > 4,
            "the biggest chunk took {longest} slices: not sliced"
        );
        // A cell's step writes itself and at most its six neighbours.
        assert!(most <= 7 * steps as u64, "a slice wrote {most} cells");
        let sliced = snapshot(&w, &chunks);
        let differ = whole.iter().zip(&sliced).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 0, "{differ} cells differ from the one-shot light");
    }
);

crate::both_faces!(
    /// An edit while a chunk's light is part way finishes that light first: the light is the one
    /// of the load then the edit, one shot each.
    fn an_edit_while_a_chunk_lights_gives_the_light_of_the_load_then_the_edit(f: FaceFrame) {
        let mut fx = lamp_tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let (last, first) = chunks.split_last().expect("chunks");
        // The lamp moved deeper into the tunnel.
        let edits = [([10, GROUND, 16], 0), ([16, GROUND, 16], lamp())];
        let apply = |w: &mut VoxelWorld| {
            let cells: Vec<[i32; 3]> = edits
                .iter()
                .map(|&(p, id)| {
                    let [x, y, z] = f.cell(p);
                    w.set_voxel(x, y, z, id);
                    [x, y, z]
                })
                .collect();
            w.light_edited(&cells);
        };
        // One shot: everything held, then the edit.
        let mut want = fx.lit(&chunks);
        apply(&mut want);
        // Sliced: the last chunk's light part way when the edit comes.
        let mut w = fx.lit(first);
        if let Some(chunk) = fx.src.find(*last) {
            w.put(*last, chunk.clone());
        }
        w.light_begin(*last);
        assert!(!w.light_resume(64), "still part way");
        // A chunk arriving beside it, not held yet (the chunks streaming in all round), leaves it
        // part way: the light reads only the chunks it holds.
        let beside = ChunkCoord::new(last.x + 1, last.y, last.z);
        assert!(!chunks.contains(&beside));
        w.put(beside, Chunk::default());
        assert_eq!(
            w.light_pending(),
            Some(*last),
            "a new chunk's arrival finished it"
        );
        apply(&mut w);
        assert_eq!(w.light_pending(), None, "finished by the edit");
        let (a, b) = (snapshot(&want, &chunks), snapshot(&w, &chunks));
        let differ = a.iter().zip(&b).filter(|(x, y)| x != y).count();
        assert_eq!(
            differ, 0,
            "{differ} cells differ from the load then the edit"
        );
        assert_matches_scratch(&mut w, &chunks, "the edit mid-light");
    }
);

/// Rock from three chunk rows under the ground's row up to the ground, a 2 × 2 shaft down it, and a
/// sky test that knows the chunk rows up to the ground's are not open (their column's sky floor).
fn shaft(f: FaceFrame) -> (Fixture, SkyTest) {
    let mut fx = Fixture::new(f);
    fx.fill([-40, BASE - 3 * NC, -40], [72, GROUND, 72], rock());
    fx.fill([0, BASE - 3 * NC, 0], [2, GROUND, 2], 0);
    let test: SkyTest = std::sync::Arc::new(move |c: ChunkCoord| f.chunk(c).y > ROW);
    (fx, test)
}

crate::both_faces!(
    /// BUGS.md #236: chunks not held above a portal's shaft read as open sky, so the shaft under
    /// them lit up as a player fell (the chunks above dropped behind them). With a sky test, a
    /// chunk known not open lets no sky in: the shaft's cells under it are dark, held from the
    /// start or after the chunks over them unload; without one, as before (open sky).
    fn chunks_known_not_open_let_no_sky_into_a_shaft_under_them(f: FaceFrame) {
        let (mut fx, test) = shaft(f);
        let deep = fx.chunks(-1..=1, -3..=-2, -1..=1);
        let cell = [0, BASE - 2 * NC + 4, 0];
        // Held from the start, nothing over them.
        let w = fx.lit(&deep);
        assert_eq!(fx.at(&w, cell).0, LIGHT_MAX, "no test: open sky, as before");
        let mut w = VoxelWorld::streamed();
        w.enable_light();
        w.light_mut().expect("lit").set_sky_test(Some(test.clone()));
        for &c in &deep {
            fx.load(&mut w, c);
        }
        assert_eq!(fx.at(&w, cell).0, 0, "under chunks known not open: dark");
        // The whole column held (the sky comes down the shaft), then its top unloaded.
        let all = fx.chunks(-1..=1, -3..=1, -1..=1);
        let mut w = VoxelWorld::streamed();
        w.enable_light();
        w.light_mut().expect("lit").set_sky_test(Some(test.clone()));
        for &c in &all {
            fx.load(&mut w, c);
        }
        assert_eq!(
            fx.at(&w, cell).0,
            LIGHT_MAX,
            "down the open shaft: full sky"
        );
        let top = fx.chunks(-1..=1, -1..=1, -1..=1);
        for &c in &top {
            w.remove(c);
        }
        w.light_unload_many(&top);
        assert_eq!(fx.at(&w, cell).0, 0, "its top dropped: dark");
        // The same as lighting what is left from nothing.
        let mut fresh = LightMap::new();
        fresh.set_sky_test(Some(test));
        let voxels = w.chunk_table();
        for &c in &deep {
            fresh.load(voxels, c);
        }
        assert_eq!(
            snapshot(&w, &deep),
            snapshot_of(&fresh, &deep),
            "as lit from nothing"
        );
        // And the mesher's apron reads the chunk over them as dark, not open sky.
        let under = f.chunk(ChunkCoord::new(0, ROW - 2, 0));
        let padded = w.light().expect("lit").padded(under);
        assert!(
            padded.iter().all(|&v| v != OPEN),
            "no open sky in the apron"
        );
    }
);

crate::both_faces!(
    /// Owner, 2026-11-24: "the structure arches will mostly block the sky/light for the tube". A
    /// roof over a shaft's opening (the portal's arch) left it dark under it; the cells the portals'
    /// data says see the sky down it ([`ShaftSky`]) are lit full the whole way, held from the
    /// start or loaded again after their top was dropped, and the light agrees with lighting from
    /// nothing.
    fn a_shaft_sees_the_sky_by_the_portals_data_under_a_roof(f: FaceFrame) {
        let (mut fx, test) = shaft(f);
        // The arch: a slab over the opening.
        fx.fill([-2, GROUND + 4, -2], [4, GROUND + 5, 4], rock());
        let all = fx.chunks(-1..=1, -3..=1, -1..=1);
        let cell = [0, BASE - 2 * NC + 4, 0];
        let plain = fx.lit(&all);
        assert!(fx.at(&plain, cell).0 < LIGHT_MAX - 4, "under the roof: dim");
        // The shaft's cells (face-local x, z in 0..2, from the bottom up to the ground).
        let sky: ShaftSky = std::sync::Arc::new(move |c: ChunkCoord| {
            let mut out = Vec::new();
            for i in 0..CHUNK_VOLUME as u16 {
                let [x, y, z] = coords(i);
                let l = f.cell([c.x * NC + x, c.y * NC + y, c.z * NC + z]);
                if (0..2).contains(&l[0])
                    && (0..2).contains(&l[2])
                    && (BASE - 3 * NC..GROUND).contains(&l[1])
                {
                    out.push(i);
                }
            }
            out
        });
        let lit = |fx: &mut Fixture, order: &[ChunkCoord]| {
            let mut w = VoxelWorld::streamed();
            w.enable_light();
            let l = w.light_mut().expect("lit");
            l.set_sky_test(Some(test.clone()));
            l.set_shaft_sky(Some(sky.clone()));
            for &c in order {
                fx.load(&mut w, c);
            }
            w
        };
        let mut w = lit(&mut fx, &all);
        for dy in [0, NC, 2 * NC] {
            let c = [1, BASE - 3 * NC + 2 + dy, 1];
            assert_eq!(fx.at(&w, c).0, LIGHT_MAX, "down the shaft at {c:?}");
        }
        // Its wall's face (the cell beside it) takes the light a step down.
        assert!(fx.at(&w, cell).0 == LIGHT_MAX);
        // Only the deep part held (fallen in): still lit.
        let deep = fx.chunks(-1..=1, -3..=-2, -1..=1);
        let w2 = lit(&mut fx, &deep);
        assert_eq!(fx.at(&w2, cell).0, LIGHT_MAX, "deep, its top not held");
        // Its top dropped and loaded again: as lit from nothing.
        let top = fx.chunks(-1..=1, -1..=1, -1..=1);
        for &c in &top {
            w.remove(c);
        }
        w.light_unload_many(&top);
        assert_eq!(fx.at(&w, cell).0, LIGHT_MAX, "its top dropped");
        for &c in &top {
            fx.load(&mut w, c);
        }
        let fresh = lit(&mut fx, &all);
        assert_eq!(snapshot(&w, &all), snapshot(&fresh, &all), "loaded again");
    }
);

/// Pumps a page's remote light through a light worker until both are quiet (`light_remote`).
fn pump(page: &mut VoxelWorld, worker: &mut crate::light_remote::LightCore) {
    loop {
        let batch = page.take_light_in();
        if batch.is_empty() {
            break;
        }
        let wire = crate::light_remote::encode_in(&batch);
        worker.apply(crate::light_remote::decode_in(&wire).expect("reads its own batch"));
        let out = worker.take_out();
        let wire = crate::light_remote::encode_out(&out);
        page.light_out(crate::light_remote::decode_out(&wire).expect("reads its own answer"));
    }
}

crate::both_faces!(
    /// The flood light off the page's main thread (owner, 2026-12-01: "Light worker"): a page whose
    /// light a light worker works out (`light_remote`) holds the same light as a page that lights
    /// itself, through loads, a flood's edits (water dims the light under it), a dug tunnel and
    /// unloads, and is told the same chunks changed; a chunk's light is waited for until it comes.
    fn a_light_workers_light_is_the_pages_own(f: FaceFrame) {
        let mut fx = tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let mut own = fx.lit(&chunks);
        let mut page = VoxelWorld::streamed();
        page.enable_remote_light();
        let mut worker = crate::light_remote::LightCore::new(Box::new(|_| None));
        for &c in &chunks {
            fx.load(&mut page, c);
        }
        assert!(page.light_waiting(chunks[0]), "waits for the worker");
        pump(&mut page, &mut worker);
        assert!(!page.light_waiting(chunks[0]), "lit");
        assert_eq!(snapshot(&page, &chunks), snapshot(&own, &chunks), "loaded");
        let _ = (
            own.light_mut().expect("lit").take_changed(),
            page.light_mut().expect("lit").take_changed(),
        );
        // A flood over the ground before the hill, a metre deep, then the tunnel dug on.
        let water = dwell_blocks::require("dwell:water");
        let mut steps: Vec<(Vec<[i32; 3]>, StateId)> = Vec::new();
        for x0 in [-30, -20, -10] {
            let cells: Vec<[i32; 3]> = (x0..x0 + 10)
                .flat_map(|x| {
                    (GROUND..GROUND + 2).flat_map(move |y| (-30..30).map(move |z| [x, y, z]))
                })
                .map(|p| f.cell(p))
                .collect();
            steps.push((cells, water));
        }
        let dig: Vec<[i32; 3]> = (24..30)
            .flat_map(|x| (GROUND..GROUND + 4).flat_map(move |y| (15..17).map(move |z| [x, y, z])))
            .map(|p| f.cell(p))
            .collect();
        steps.push((dig, 0));
        let mut any = 0;
        for (cells, m) in steps {
            for w in [&mut own, &mut page] {
                for &[x, y, z] in &cells {
                    w.set_voxel(x, y, z, m);
                }
                w.light_edited(&cells);
            }
            pump(&mut page, &mut worker);
            assert_eq!(snapshot(&page, &chunks), snapshot(&own, &chunks), "an edit");
            let mut a = own.light_mut().expect("lit").take_changed();
            let mut b = page.light_mut().expect("lit").take_changed();
            a.sort_by_key(|c| (c.x, c.y, c.z));
            b.sort_by_key(|c| (c.x, c.y, c.z));
            assert_eq!(b, a, "the same chunks changed");
            any += a.len();
        }
        assert!(any > 0, "the edits changed the light");
        for &c in &chunks[..3] {
            assert_eq!(
                page.light().expect("lit").padded(c),
                own.light().expect("lit").padded(c),
                "a mesh job's light"
            );
        }
        // The top row unloaded: the rest relit the same.
        let top: Vec<ChunkCoord> = fx.chunks(-1..=1, 1..=1, -1..=1);
        for w in [&mut own, &mut page] {
            for &c in &top {
                w.remove(c);
            }
            w.light_unload_many(&top);
        }
        pump(&mut page, &mut worker);
        let rest: Vec<ChunkCoord> = chunks
            .iter()
            .copied()
            .filter(|c| !top.contains(c))
            .collect();
        assert_eq!(snapshot(&page, &rest), snapshot(&own, &rest), "unloaded");
        assert!(
            !page.light().expect("lit").holds(top[0]),
            "the mirror drops them"
        );
    }
);

crate::both_faces!(
    /// A cell's packed light read alone (`LightMap::packed_at`, `VoxelWorld::light_at`, and through
    /// `padded_light_reader`) is what the
    /// padded block holds there, held chunks and not: a water tile reads the few cells it needs
    /// instead of copying the 34³ (owner's step 1, 2026-12-02: ~40% of a tile's build).
    fn a_cells_light_read_alone_is_the_padded_blocks(f: FaceFrame) {
        let mut fx = lamp_tunnel(f);
        let chunks = fx.chunks(-1..=1, -1..=1, -1..=1);
        let w = fx.lit(&chunks);
        // the middle chunk (its neighbours held) and a corner one (some of its apron not held)
        for c in [chunks[chunks.len() / 2], chunks[0]] {
            let padded = w.padded_light(c);
            let reader = w.padded_light_reader(c);
            let n = CHUNK_SIZE;
            for y in -1..=n {
                for z in -1..=n {
                    for x in -1..=n {
                        let i = ((x + 1) + (n + 2) * ((z + 1) + (n + 2) * (y + 1))) as usize;
                        let cell = [c.x * n + x, c.y * n + y, c.z * n + z];
                        assert_eq!(w.light_at(cell), padded[i], "{c:?} ({x}, {y}, {z})");
                        assert_eq!(reader([x, y, z]), padded[i], "reader {c:?} ({x}, {y}, {z})");
                    }
                }
            }
        }
    }
);
