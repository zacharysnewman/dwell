//! The water grid's tests (Phase 53 G2, docs/WATER_SURFACE_GRID.md): scenes built face-locally and
//! run on both faces.

use super::*;
use dwell_blocks::{info, require};
use dwell_world::{FLAT_TOP_Y, empty_generator};

/// A scene in face `f`'s local frame: x, a row offset from `BASE`, z. Stone below `BASE`, air above.
struct Scene {
    world: VoxelWorld,
    f: FaceFrame,
    water: Water,
}

const BASE: i32 = FLAT_TOP_Y + 40;

impl Scene {
    fn new(f: FaceFrame) -> Self {
        let mut s = Self {
            world: VoxelWorld::new(empty_generator(), None),
            f,
            water: Water::new(),
        };
        let stone = require("dwell:stone");
        s.fill([-24, -6, -24], [40, -1, 40], stone);
        s.fill([-24, 0, -24], [40, 12, 40], M.air);
        s
    }
    fn cell(&self, x: i32, r: i32, z: i32) -> [i32; 3] {
        self.f.cell([x, BASE + r, z])
    }
    fn set(&mut self, x: i32, r: i32, z: i32, m: StateId) {
        let c = self.cell(x, r, z);
        self.world.set_voxel(c[0], c[1], c[2], m);
    }
    fn get(&self, x: i32, r: i32, z: i32) -> StateId {
        self.world.get_voxel_if_loaded(self.cell(x, r, z))
    }
    fn fill(&mut self, lo: [i32; 3], hi: [i32; 3], m: StateId) {
        for x in lo[0]..=hi[0] {
            for r in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    self.set(x, r, z, m);
                }
            }
        }
    }
    /// An edit: the cells set, the water told what was there.
    fn edit(&mut self, cells: &[(i32, i32, i32)], m: StateId) {
        let mut old = Vec::new();
        for &(x, r, z) in cells {
            old.push((self.cell(x, r, z), self.get(x, r, z)));
            self.set(x, r, z, m);
        }
        self.water.touch(old);
    }
    /// `secs` of water time in ticks of 1 s.
    fn run(&mut self, secs: usize) -> usize {
        let mut writes = 0;
        for _ in 0..secs {
            writes += self.water.tick(&mut self.world, &[], 1.0).len();
        }
        writes
    }
    /// The level at face-local column (x, z), face-local m above `BASE`'s row.
    fn level(&self, x: i32, z: i32) -> Option<f64> {
        self.water
            .level_at(self.f, x, z)
            .map(|l| l - m_of_row(self.f.row(self.f.row(BASE))))
    }
    /// A walled basin: stone walls (rows 0..=4) around [x0, x1] × [z0, z1], water `rows` deep.
    fn basin(&mut self, x0: i32, x1: i32, z0: i32, z1: i32, rows: i32) {
        let stone = require("dwell:stone");
        for r in 0..=4 {
            for x in x0 - 1..=x1 + 1 {
                self.set(x, r, z0 - 1, stone);
                self.set(x, r, z1 + 1, stone);
            }
            for z in z0 - 1..=z1 + 1 {
                self.set(x0 - 1, r, z, stone);
                self.set(x1 + 1, r, z, stone);
            }
        }
        self.fill([x0, 0, z0], [x1, rows - 1, z1], M.water);
    }
}

dwell_world::both_faces!(
    fn generated_water_rests_and_costs_nothing(f: FaceFrame) {
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        let writes = s.run(30);
        assert_eq!(writes, 0, "water at rest writes nothing");
        assert_eq!(s.water.awake_chunks(), 0, "and isn't stepped");
        assert!(s.water.held_at(f, 3, 3), "it is held as found");
        let lv = s.level(3, 3).expect("water");
        assert!((lv - 1.5).abs() < 1e-3, "found at its level: {lv}");
    }
);

dwell_world::both_faces!(
    fn a_lake_cut_open_drains_into_a_pit_to_one_level(f: FaceFrame) {
        let mut s = Scene::new(f);
        // a lake 8 × 8, 3 rows (1.5 m) deep; a dry pit 8 × 8 beside it, 3 rows deep below the
        // lake's floor
        s.basin(0, 7, 0, 7, 3);
        let stone = require("dwell:stone");
        // the pit: its floor three rows down, its walls up to row 4
        s.fill([10, -3, 0], [17, -1, 7], M.air);
        for r in -3..=4 {
            for z in -1..=8 {
                s.set(18, r, z, stone);
            }
            for x in 9..=18 {
                s.set(x, r, -1, stone);
                s.set(x, r, 8, stone);
            }
        }
        // the lake's wall (x = 8) stands between: cut a gap 4 wide down to the lake's floor
        s.run(5);
        let cut: Vec<(i32, i32, i32)> = (2..=5)
            .flat_map(|z| (0..=4).map(move |r| (8, r, z)))
            .collect();
        s.edit(&cut, M.air);
        s.edit(
            &(2..=5)
                .flat_map(|z| (0..=4).map(move |r| (9, r, z)))
                .collect::<Vec<_>>(),
            M.air,
        );
        s.run(600);
        let (lake, pit) = (s.level(3, 3).expect("lake"), s.level(14, 3).expect("pit"));
        // one level, or (the Riemann law, ADR 0081) the lake drained to a film on its bed with
        // the pit at most at that bed's height: the water all in the pit
        assert!(
            (lake - pit).abs() < 0.05 || (lake < 0.05 && pit <= 0.01),
            "one level: lake {lake:.3}, pit {pit:.3}"
        );
        // the lake's 96 m³ shared over the lake, the pit, and the cut: the level well below its start
        assert!(lake < 1.0 && lake > -0.5, "the level fell: {lake:.3}");
        // the pit's cells are water blocks
        assert!(
            info(s.get(14, -3, 3)).liquid,
            "the pit's bottom cell is water"
        );
    }
);

dwell_world::both_faces!(
    fn free_water_is_conserved(f: FaceFrame) {
        let mut s = Scene::new(f);
        s.basin(0, 9, 0, 5, 4);
        // free it all: an edit inside it (a block set and taken away at once)
        let stone = require("dwell:stone");
        s.edit(&[(4, 0, 2)], stone);
        s.run(1);
        for x in 0..=9 {
            for z in 0..=5 {
                s.edit(&[(x, 5, z)], M.air);
            }
        }
        s.run(1);
        let v0 = s.water.free_volume();
        assert!(v0 > 50.0, "most of the basin is free: {v0}");
        // a wave: water taken from one end and set at the other changes nothing in sum
        s.run(120);
        let v1 = s.water.free_volume();
        assert!((v1 - v0).abs() < 0.01, "conserved: {v0:.4} → {v1:.4}");
    }
);

dwell_world::both_faces!(
    fn the_free_water_survives_a_save(f: FaceFrame) {
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        let stone = require("dwell:stone");
        // a block dropped in the lake frees it
        s.edit(&[(3, 0, 3)], stone);
        s.run(30);
        let bytes = s.water.save(|_| 0);
        let mut back = Water::new();
        assert!(back.restore(&bytes, |_| 0).is_some(), "the record reads");
        assert!(
            (back.free_volume() - s.water.free_volume()).abs() < 1e-3,
            "the same water"
        );
        let (a, b) = (s.water.level_at(f, 1, 1), back.level_at(f, 1, 1));
        assert_eq!(
            a.map(|v| (v * 1e4).round()),
            b.map(|v| (v * 1e4).round()),
            "the same level"
        );
        assert!(
            Water::new().restore(b"DWW5....", |_| 0).is_none(),
            "an older world's record isn't read"
        );
    }
);

impl Scene {
    /// A drawn river as the generator draws them: a channel 3 wide (z 0..=2) along x 0..40, its
    /// floor a row lower every 8 columns, each pool flat, 2 rows deep. Returns its cells' states.
    fn stepped_river(&mut self) {
        let stone = require("dwell:stone");
        for x in -1..=40 {
            let drop = x.max(0) / 8;
            for r in -6..=6 {
                for z in -1..=3 {
                    let wall = x == -1 || x == 40 || z == -1 || z == 3;
                    let bed = r < -drop;
                    let water = !wall && !bed && r < 2 - drop;
                    let m = if wall || bed {
                        stone
                    } else if water {
                        M.water
                    } else {
                        M.air
                    };
                    self.set(x, r, z, m);
                }
            }
        }
    }
    fn snapshot(&self) -> Vec<StateId> {
        let mut v = Vec::new();
        for x in -1..=40 {
            for r in -6..=6 {
                for z in -1..=3 {
                    v.push(self.get(x, r, z));
                }
            }
        }
        v
    }
}

dwell_world::both_faces!(
    fn a_drawn_rivers_steps_rest_when_an_edit_frees_them(f: FaceFrame) {
        // A generated river is drawn as flat pools in steps, not as a steady flow: freed as it is,
        // every step would pour, and the release spread the change down the whole river (a stone
        // set in a seed-0 river's bed emptied 844 cells). Stepped beside the water as generated,
        // the freed river rests exactly as drawn.
        let mut s = Scene::new(f);
        s.stepped_river();
        s.run(2);
        let before = s.snapshot();
        let stone = require("dwell:stone");
        // a stone in the second pool's bed (x 8..=15, its floor row -1), away from its steps
        s.edit(&[(11, -1, 1)], stone);
        s.run(600);
        let after = s.snapshot();
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        assert!(
            changed <= 2,
            "{changed} cells changed (the stone, and the water it lifted)"
        );
        assert_eq!(s.water.awake_chunks(), 0, "settled");
    }
);

dwell_world::both_faces!(
    fn a_dam_across_a_drawn_river_backs_it_up(f: FaceFrame) {
        // The flow the river was drawn with goes on: dammed, the pool above rises and the one
        // below falls. Two water minutes: the reach below is closed (its water stays in it since
        // 0.49.25, the rest's sinks no longer taking it, BUGS.md #41), and later the pool above,
        // spilling over the channel's walls onto the plain round it, fills the plain until it
        // comes back in.
        let mut s = Scene::new(f);
        // A drawn river (carved and flowing as generated) no world makes since 0.79 (rivers come
        // from rain): its carried flow is the inertial law's (ADR 0081; the Riemann law's
        // momentum doesn't take it yet, RISKS.md).
        s.water.cfg.riemann = false;
        s.stepped_river();
        s.run(2);
        let (up0, down0) = (
            s.level(12, 1).expect("above"),
            s.level(20, 1).expect("below"),
        );
        let stone = require("dwell:stone");
        let dam: Vec<(i32, i32, i32)> = (0..=2)
            .flat_map(|z| (-1..=12).map(move |r| (16, r, z)))
            .collect();
        s.edit(&dam, stone);
        s.run(120);
        let (up, down) = (
            s.level(12, 1).expect("above"),
            s.level(20, 1).expect("below"),
        );
        assert!(
            up > up0 + 0.05,
            "the pool above the dam rose: {up0:.3} → {up:.3}"
        );
        assert!(
            down < down0 - 0.05,
            "the pool below fell: {down0:.3} → {down:.3}"
        );
    }
);

impl Scene {
    /// A generated river's level reach, as the generator draws it since G1a: a channel 3 wide
    /// (z 0..=2) along x 0..40 between walls 3.5 m tall, its bed flat (row 0), its water `rows`
    /// deep and flat, no steps. The water is the river's by a fixture map running `Q` m²/s along
    /// +x (and its current that over the depth, as `TerrainGenerator::river_current`).
    fn flat_river(&mut self, rows: i32) {
        let stone = require("dwell:stone");
        for x in -1..=40 {
            for r in -6..=6 {
                for z in -1..=3 {
                    let wall = x == -1 || x == 40 || z == -1 || z == 3;
                    let m = if wall || r < 0 {
                        stone
                    } else if r < rows {
                        M.water
                    } else {
                        M.air
                    };
                    self.set(x, r, z, m);
                }
            }
        }
    }
    fn with_river_map(&mut self) {
        self.water = river_map(Water::new());
    }
    /// The current at face-local column (x, z), mid-river, from the current table.
    fn current(&self, x: i32, z: i32) -> [f32; 2] {
        self.world.currents.at(self.f.point([
            f64::from(x) + 0.5,
            m_of_row(BASE) + 0.2,
            f64::from(z) + 0.5,
        ]))
    }
    /// A dam across the flat river at x 24.
    fn dam_flat_river(&mut self) {
        let dam: Vec<(i32, i32, i32)> = (0..=2)
            .flat_map(|z| (0..=6).map(move |r| (24, r, z)))
            .collect();
        self.edit(&dam, require("dwell:stone"));
    }
}

/// The fixture river's flow (m²/s along +x).
const Q: f64 = 0.1;

fn river_map(w: Water) -> Water {
    w.with_rivers(std::sync::Arc::new(|_, _, _, depth| {
        (depth >= 0.05).then_some([(Q / depth).min(1.5), 0.0])
    }))
    .with_river_flow(std::sync::Arc::new(|_, _, _| Some([Q, 0.0])))
}

dwell_world::both_faces!(
    fn a_dam_across_a_flat_river_backs_it_up_by_the_maps_flow(f: FaceFrame) {
        // Owner, 2026-11-06 (BUGS.md #38): "damming should raise the water and does". A level
        // reach is drawn flat, so by the law alone the water as generated carried no flow and a
        // dam had nothing to back up (red: 0 cm). Carrying the map's flow, the reach above the
        // dam rises by it (0.3 m³/s over 72 m²) and the reach below it falls.
        let mut s = Scene::new(f);
        s.with_river_map();
        s.flat_river(2);
        s.run(2);
        let (up0, down0) = (
            s.level(12, 1).expect("above"),
            s.level(30, 1).expect("below"),
        );
        s.dam_flat_river();
        s.run(300);
        let (up, down) = (
            s.level(12, 1).expect("above"),
            s.level(30, 1).unwrap_or(0.0),
        );
        assert!(
            up > up0 + 0.25,
            "the reach above the dam rose: {up0:.3} → {up:.3}"
        );
        assert!(
            down < down0 - 0.05,
            "the reach below fell: {down0:.3} → {down:.3}"
        );
    }
);

dwell_world::both_faces!(
    fn a_flowing_flat_river_rests_when_an_edit_frees_it(f: FaceFrame) {
        // The flow is carried through the water as generated as through the water as it is: an
        // untouched river, freed by a stone in its bed, stays as drawn (no drift, no release
        // down the river) and sleeps again.
        let mut s = Scene::new(f);
        s.with_river_map();
        s.flat_river(2);
        s.run(2);
        let before = s.snapshot();
        s.edit(&[(11, 0, 1)], require("dwell:stone"));
        s.run(600);
        let after = s.snapshot();
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        assert!(
            changed <= 2,
            "{changed} cells changed (the stone, and the water it lifted)"
        );
        assert_eq!(s.water.awake_chunks(), 0, "settled");
        let lv = s.level(30, 1).expect("water");
        assert!((lv - 1.0).abs() < 0.03, "the river kept its level: {lv:.3}");
    }
);

dwell_world::both_faces!(
    fn a_shallow_flat_reach_runs_downstream_held_and_freed(f: FaceFrame) {
        // Owner, 2026-11-06: "dead rivers ... the shallow ones missing currents". One cell deep
        // and level, the river still runs downstream in the current table (swimmers, bodies,
        // the flow shown): held, by its map; freed by an edit, by the flow it carries (red: the
        // law alone left a freed level reach still).
        let mut s = Scene::new(f);
        s.with_river_map();
        s.flat_river(1);
        s.run(1);
        let [u, v] = s.current(10, 1);
        assert!(
            u > 0.1 && v.abs() < 0.01,
            "held, it runs: {u:.3}, {v:.3} m/s"
        );
        // A wall beside it cut and set again: the water near it is free, the reach unchanged.
        s.edit(&[(10, 0, 3)], M.air);
        s.edit(&[(10, 0, 3)], require("dwell:stone"));
        s.run(5);
        assert!(!s.water.held_at(f, 10, 1), "freed");
        let [u, v] = s.current(10, 1);
        assert!(
            u > 0.1 && v.abs() < 0.05,
            "freed, it runs on downstream: {u:.3}, {v:.3} m/s"
        );
    }
);

dwell_world::both_faces!(
    fn a_world_saved_before_the_rivers_flow_backs_up_when_dammed(f: FaceFrame) {
        // Owner, 2026-11-06: existing worlds are fixed on load. A record saved by a build whose
        // water carried no river flow (its rest flows ~0) is restored as it is (the same record,
        // DWG1); the flow is the map's, found again for its generated columns, so the reach runs
        // and a dam backs it up.
        let mut s = Scene::new(f);
        s.flat_river(2);
        s.edit(&[(11, 0, 1)], require("dwell:stone"));
        s.run(30);
        assert!(!s.water.held_at(f, 12, 1), "free water to save");
        let bytes = s.water.save(|_| 0);
        let mut back = river_map(Water::new());
        assert!(
            back.restore(&bytes, |_| 0).is_some(),
            "the old record reads"
        );
        s.water = back;
        s.run(5);
        let [u, _] = s.current(12, 1);
        assert!(u > 0.04, "the restored reach runs: {u:.3} m/s");
        let up0 = s.level(12, 1).expect("above");
        s.dam_flat_river();
        s.run(300);
        let up = s.level(12, 1).expect("above");
        assert!(up > up0 + 0.25, "dammed, it rose: {up0:.3} → {up:.3}");
    }
);

#[test]
fn the_report_is_json() {
    // face-a-only: a diagnostic's format, not the water's behaviour
    let mut s = Scene::new(FaceFrame::A);
    s.basin(0, 3, 0, 3, 2);
    s.run(1);
    let at = s.cell(1, 0, 1);
    let v: serde_json::Value = serde_json::from_str(&s.water.report(at, 2)).expect("JSON");
    assert_eq!(v["held"], 16, "{v}");
    assert!(
        v["columns"].as_array().is_some_and(|c| !c.is_empty()),
        "{v}"
    );
}

dwell_world::both_faces!(
    fn a_lake_cut_open_has_a_current_toward_the_cut_until_it_settles(f: FaceFrame) {
        // Phase 53 G3a (docs/WATER_SURFACE_GRID.md §2c): the grid writes its awake water's
        // velocity into the world's currents, read by swimmers and floating bodies.
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        s.run(5);
        let at = |s: &Scene, x: i32| {
            s.world
                .currents
                .at(s.f.point([f64::from(x) + 0.5, m_of_row(BASE) + 0.75, 3.5]))
        };
        assert_eq!(at(&s, 6), [0.0; 2], "a lake at rest is still");
        // open its +x wall onto the ground beyond, down to the lake's floor
        let cut: Vec<(i32, i32, i32)> = (8..=9)
            .flat_map(|x| (2..=5).flat_map(move |z| (0..=4).map(move |r| (x, r, z))))
            .collect();
        s.edit(&cut, M.air);
        s.run(2);
        let [u, v] = at(&s, 6);
        assert!(
            u > 0.1,
            "the water by the cut runs toward it: {u:.3}, {v:.3} m/s"
        );
        assert!(v.abs() < u, "mostly toward the cut: {u:.3}, {v:.3} m/s");
    }
);

dwell_world::both_faces!(
    fn a_liquid_given_by_data_alone_runs_by_its_own_roughness(f: FaceFrame) {
        // G4 (WATER_SURFACE_GRID.md §4): the grid's liquids and settings are data. A fixture
        // liquid ten times as rough, given only as flow data, drains the same cut lake slower.
        use dwell_world::flow::{FLOW, FlowData, LiquidFlow};
        static ROUGH: [LiquidFlow; 1] = [LiquidFlow {
            block: "dwell:water",
            manning: 0.3,
            weir: 1.7,
            running: "dwell:running_water",
        }];
        let rough = FlowData {
            liquids: &ROUGH,
            ..FLOW
        };
        let drained = |water: Water| {
            let mut s = Scene::new(f);
            s.water = water;
            s.basin(0, 7, 0, 7, 3);
            s.run(2);
            // a gap in the far wall down to the lake's floor, onto the open ground beyond
            let cut: Vec<(i32, i32, i32)> = (2..=5)
                .flat_map(|z| (0..=4).map(move |r| (8, r, z)))
                .collect();
            s.edit(&cut, M.air);
            s.run(20);
            1.5 - s.level(3, 3).expect("the lake")
        };
        let (plain, slow) = (
            drained(Water::new()),
            drained(Water::with_settings(Settings::of(&rough))),
        );
        assert!(plain > 0.05, "the lake drains: {plain:.3} m");
        // the Riemann law (ADR 0081) drains a cut lake by its gap, as a weir does, friction less:
        // slower, not by as much
        let most = if dwell_world::flow::FLOW.riemann == 1 {
            0.9
        } else {
            0.7
        };
        assert!(
            slow < most * plain,
            "the rough liquid drains slower: {slow:.3} against {plain:.3} m"
        );
    }
);

dwell_world::both_faces!(
    fn held_water_runs_as_the_map_says_and_freed_water_by_the_law(f: FaceFrame) {
        // Phase 53 G3b: held (generated) water's current is the world map's river's, given here by
        // a fixture map running 0.4 m/s along +z; once an edit frees it, the law's.
        let mut s = Scene::new(f);
        s.water = Water::new().with_rivers(std::sync::Arc::new(|_, _, _, depth| {
            (depth >= 0.05).then_some([0.0, 0.4])
        }));
        s.basin(0, 7, 0, 7, 3);
        s.run(1);
        let at = |s: &Scene, x: i32| {
            s.world
                .currents
                .at(s.f.point([f64::from(x) + 0.5, m_of_row(BASE) + 0.75, 3.5]))
        };
        assert_eq!(at(&s, 3), [0.0, 0.4], "the held lake runs as its map says");
        // A wall cut by the lake: the water near it is free, and still (the law's: it is level).
        s.edit(&[(7, 0, 3)], M.air);
        s.edit(&[(7, 0, 3)], require("dwell:stone"));
        s.run(1);
        let [u, v] = at(&s, 6);
        assert!(
            u.abs() < 0.1 && v.abs() < 0.1,
            "freed, it moves by the law: {u:.3}, {v:.3} m/s"
        );
    }
);

dwell_world::both_faces!(
    fn a_water_tick_keeps_to_its_step_budget_however_much_water_is_awake(f: FaceFrame) {
        // Owner, 2026-11-05: damming a river stalled the game (the player stopped and started).
        // Water runs on game time (72 x real by the day's length): a water tick of 0.1 s was 7.2 s
        // of water, about 45 substeps over every awake chunk, 50 ms a tick on the server's thread.
        // A tick now does at most `stepBudget` column-substeps (at least one substep); the rest of
        // its water time is lost (the water runs slow), not the game.
        let mut s = Scene::new(f);
        s.basin(0, 30, 0, 30, 4);
        s.run(2);
        let cut: Vec<(i32, i32, i32)> = (31..=32)
            .flat_map(|x| (10..=20).flat_map(move |z| (0..=5).map(move |r| (x, r, z))))
            .collect();
        s.edit(&cut, M.air);
        let budget = s.water.cfg.step_budget;
        for _ in 0..20 {
            let (before, awake) = (s.water.substeps, s.water.awake_chunks());
            s.water.tick(&mut s.world, &[], 7.2);
            let steps = (s.water.substeps - before) as usize;
            assert!(
                steps <= (budget / (awake.max(1) * CA)).max(1),
                "{steps} substeps over {awake} awake chunks: past the budget of {budget} column-steps"
            );
        }
        assert!(s.water.awake_chunks() > 0, "the cut lake drains");
    }
);

/// A scene driven through a water host as the server drives it (ADR 0062): its chunks by the
/// mirror, its edits as `In::Edit`, a run a tick, the writes applied at the next tick's start
/// (dropped where the world has since made the cell solid).
struct Hosted {
    s: Scene,
    host: host::WaterHost,
    mirror: Mirror,
    pending: Vec<host::In>,
}

impl Hosted {
    fn new(f: FaceFrame, placement: host::Placement) -> Self {
        let s = Scene::new(f);
        Self {
            host: host::WaterHost::new(placement, Water::new()),
            s,
            mirror: Mirror::default(),
            pending: Vec::new(),
        }
    }
    fn apply(&mut self) {
        for o in self.host.poll() {
            if let host::Out::Ran { writes, .. } = o {
                for w in writes {
                    let loaded = self
                        .s
                        .world
                        .find(chunk_of(w.cell[0], w.cell[1], w.cell[2]))
                        .is_some();
                    if let Some(m) = w.apply_to(self.s.world.get_voxel_if_loaded(w.cell))
                        && loaded
                    {
                        self.s.world.write_voxel(w.cell[0], w.cell[1], w.cell[2], m);
                    }
                }
            }
        }
    }
    fn edit(&mut self, cells: &[(i32, i32, i32)], m: StateId) {
        for &(x, r, z) in cells {
            self.s.set(x, r, z, m);
            self.pending.push(host::In::Edit {
                cell: self.s.cell(x, r, z),
                byte: cells::byte_of(m),
            });
        }
    }
    /// `n` ticks of `dt` water s, each waited on (so the threaded host runs exactly as inline).
    fn run(&mut self, n: usize, dt: f64) {
        for _ in 0..n {
            self.apply();
            for ch in self.mirror.sync(&self.s.world) {
                self.pending.push(as_in(ch));
            }
            self.pending.push(host::In::Run(dt));
            self.host.send(std::mem::take(&mut self.pending));
            assert!(
                self.host.wait(std::time::Duration::from_secs(20)),
                "the water answers"
            );
        }
        self.apply();
    }
    fn record(&mut self) -> Vec<u8> {
        self.host.send(vec![host::In::Record]);
        assert!(self.host.wait(std::time::Duration::from_secs(20)));
        self.host
            .poll()
            .into_iter()
            .find_map(|o| match o {
                host::Out::Record(b) => Some(b),
                _ => None,
            })
            .expect("a record")
    }
    /// The scene's cells (rows -4..=6 over x, z in -2..=20).
    fn cells(&self) -> Vec<StateId> {
        let mut out = Vec::new();
        for x in -2..=20 {
            for r in -4..=6 {
                for z in -2..=20 {
                    out.push(self.s.get(x, r, z));
                }
            }
        }
        out
    }
}

fn as_in(ch: cells::Change) -> host::In {
    match ch {
        cells::Change::Load { at, cells, fresh } => host::In::Load { at, cells, fresh },
        cells::Change::Unload(at) => host::In::Unload(at),
    }
}

/// The pit scene of `a_lake_cut_open_drains_into_a_pit_to_one_level`, cut open, through a host.
fn pit_through(f: FaceFrame, placement: host::Placement) -> Hosted {
    let mut h = Hosted::new(f, placement);
    h.s.basin(0, 7, 0, 7, 3);
    let stone = require("dwell:stone");
    h.s.fill([10, -3, 0], [17, -1, 7], M.air);
    for r in -3..=4 {
        for z in -1..=8 {
            h.s.set(18, r, z, stone);
        }
        for x in 9..=18 {
            h.s.set(x, r, -1, stone);
            h.s.set(x, r, 8, stone);
        }
    }
    h.run(3, 1.0);
    let cut: Vec<(i32, i32, i32)> = (2..=5)
        .flat_map(|z| (0..=4).flat_map(move |r| [(8, r, z), (9, r, z)]))
        .collect();
    h.edit(&cut, M.air);
    h.run(60, 1.0);
    h
}

dwell_world::both_faces!(
    fn the_water_on_its_own_thread_runs_as_inline(f: FaceFrame) {
        // ADR 0062: the grid behind the host runs the same whether inline or on its thread (each
        // tick waited on here: the thread then sees exactly the batches inline does), and the cut
        // lake drains into the pit through either.
        let mut inline = pit_through(f, host::Placement::Inline);
        let mut thread = pit_through(f, host::Placement::Thread);
        assert!(
            info(inline.s.get(14, -3, 3)).liquid,
            "the lake ran into the pit"
        );
        assert!(
            inline.cells() == thread.cells(),
            "the same water in the world"
        );
        assert_eq!(inline.record(), thread.record(), "the same record");
    }
);

dwell_world::both_faces!(
    fn the_record_survives_the_host(f: FaceFrame) {
        // ADR 0062: the record asked of a threaded host restores into a new one.
        let mut a = pit_through(f, host::Placement::Thread);
        let record = a.record();
        let mut b = Hosted::new(f, host::Placement::Thread);
        b.s.world = std::mem::replace(
            &mut a.s.world,
            VoxelWorld::new(dwell_world::empty_generator(), None),
        );
        b.host.send(vec![host::In::Restore(record.clone())]);
        assert!(b.host.wait(std::time::Duration::from_secs(20)));
        assert!(
            b.host
                .poll()
                .iter()
                .any(|o| matches!(o, host::Out::Restored(Some(n)) if *n > 0)),
            "restored"
        );
        b.run(1, 0.0);
        assert_eq!(
            b.record()[..16],
            record[..16],
            "the same clock and chunk count"
        );
    }
);

dwell_world::both_faces!(
    fn a_threaded_water_owes_what_it_hasnt_run_and_drops_past_the_cap(f: FaceFrame) {
        // ADR 0062: off the server's thread the water falls behind instead of losing time: what a
        // run's budget didn't reach is owed and run next, up to `max_owed`; past it, dropped.
        let mut s = Scene::new(f);
        s.basin(0, 30, 0, 30, 4);
        let mut core = host::WaterCore::new(
            Water::new(),
            host::CoreConfig {
                budget: 256,
                max_owed: 20.0,
                slow: std::time::Duration::ZERO,
            },
        );
        let mut mirror = Mirror::default();
        let mut items: Vec<host::In> = mirror.sync(&s.world).into_iter().map(as_in).collect();
        core.receive(1, items);
        core.work();
        // an edit frees the lake, then a long run: the budget (one substep a run) can't keep up
        let stone = require("dwell:stone");
        s.set(15, 0, 15, stone);
        items = vec![
            host::In::Edit {
                cell: s.cell(15, 0, 15),
                byte: cells::byte_of(stone),
            },
            host::In::Run(30.0),
        ];
        core.receive(2, items);
        let stats = |outs: Vec<host::Out>| {
            outs.into_iter()
                .find_map(|o| match o {
                    host::Out::Ran { stats, .. } => Some(stats),
                    _ => None,
                })
                .expect("a run")
        };
        let first = stats(core.work());
        assert!(
            first.ran_s < 30.0,
            "the budget stopped it short: {}",
            first.ran_s
        );
        assert!(core.busy(), "the rest is owed");
        assert!(
            (first.owed_s - 20.0).abs() < 1e-6 && first.dropped_s > 0.0,
            "owed up to the cap, the rest dropped: {first:?}"
        );
        let second = stats(core.work());
        assert!(
            second.ran_s > 0.0 && second.owed_s < first.owed_s,
            "it runs what it owes: {second:?}"
        );
    }
);

dwell_world::both_faces!(
    fn water_risen_over_a_steep_slope_floods_its_ramps_and_dries_them_when_it_goes(f: FaceFrame) {
        // Owner, 2026-11-06 (BUGS.md #36): "the bottom half of steep slopes is still either not
        // flooded or visually not flooded". A ramp (a shaped block with a `flooded` state) was solid
        // to the grid, so water rising over it never flooded its open part. The pit scene of
        // `a_lake_cut_open_drains_into_a_pit_to_one_level`, a steep slope (two ramps) standing in
        // the pit and a single ramp on its floor.
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        let stone = require("dwell:stone");
        s.fill([10, -3, 0], [17, -1, 7], M.air);
        for r in -3..=4 {
            for z in -1..=8 {
                s.set(18, r, z, stone);
            }
            for x in 9..=18 {
                s.set(x, r, -1, stone);
                s.set(x, r, 8, stone);
            }
        }
        let ramp = |shape: &str| {
            f.state(require(&format!(
                "dwell:stone_ramp[facing=east,flooded=false,half=bottom,shape={shape}]"
            )))
        };
        s.set(14, -3, 3, ramp("steep_lower"));
        s.set(14, -2, 3, ramp("steep_upper"));
        s.set(12, -3, 5, ramp("ramp"));
        // a ramp on a pedestal in the lake, its top at the lake's level, flooded as the sea's are
        // generated
        s.set(3, 0, 3, stone);
        s.set(3, 1, 3, stone);
        s.set(
            3,
            2,
            3,
            f.state(require(
                "dwell:stone_ramp[facing=east,flooded=true,half=bottom,shape=ramp]",
            )),
        );
        s.run(5);
        let flooded = |s: &Scene, x: i32, r: i32, z: i32| info(s.get(x, r, z)).flooded;
        assert!(!flooded(&s, 14, -3, 3), "dry before the water comes");
        let cut: Vec<(i32, i32, i32)> = (2..=5)
            .flat_map(|z| (0..=4).flat_map(move |r| [(8, r, z), (9, r, z)]))
            .collect();
        s.edit(&cut, M.air);
        s.run(600);
        let pit = s.level(15, 3).expect("the pit holds water");
        assert!(pit > -0.5, "the water stands over the slope: {pit:.3}");
        assert!(
            flooded(&s, 14, -3, 3),
            "the steep slope's lower ramp is flooded"
        );
        assert!(flooded(&s, 14, -2, 3), "and its upper");
        assert!(flooded(&s, 12, -3, 5), "the ramp on the floor is flooded");
        assert!(
            s.get(14, -3, 3)
                == f.state(require(
                    "dwell:stone_ramp[facing=east,flooded=true,half=bottom,shape=steep_lower]"
                )),
            "the same ramp, flooded"
        );
        // the lake's ramp, flooded as found, stands out of the lake now drained below it
        let lake = s.level(2, 3).expect("the lake");
        assert!(
            lake < 1.0,
            "the lake fell below its ramp's open part: {lake:.3}"
        );
        assert!(!flooded(&s, 3, 2, 3), "dried when the water left");
    }
);

dwell_world::both_faces!(
    fn a_film_on_the_ramps_high_side_leaves_it_dry(f: FaceFrame) {
        // Owner, 2026-12-15: "slopes with thin water is not rendered with a properly rotated thin
        // water render". A film running over a terrace flooded the ramps at its edge (the water
        // beside them stood over half a step into their cells), so each was drawn as a cell of
        // water, flat at the ramp's top. Their open part faces down the slope: only water standing
        // there from below fills it. A terrace one row up, ramps at its edge whose low side is
        // walled off, a film an eighth deep over both.
        let mut s = Scene::new(f);
        let stone = require("dwell:stone");
        let ramp = f.state(require(
            "dwell:stone_ramp[facing=east,flooded=false,half=bottom,shape=ramp]",
        ));
        s.fill([0, 0, 0], [5, 0, 4], stone);
        for z in 0..=4 {
            s.set(6, 0, z, ramp);
        }
        s.fill([7, 0, -1], [7, 2, 5], stone);
        s.fill([-1, 0, -1], [-1, 2, 5], stone);
        s.fill([-1, 0, -1], [7, 2, -1], stone);
        s.fill([-1, 0, 5], [7, 2, 5], stone);
        s.fill([0, 1, 0], [6, 1, 4], require("dwell:water[fill=1]"));
        s.run(2);
        // stirred, so the film moves (as run-off does) and its ramps are looked at
        s.water.wave(Wave {
            at: f.point([3.5, m_of_row(BASE) + 0.55, 2.5]),
            reach: 4.0,
            speed: 0.3,
            free: 16.0,
        });
        s.run(30);
        let lv = s.level(3, 2).expect("the film stays");
        assert!(
            lv > 0.5 && lv < 0.5 + 0.2,
            "a film over the terrace: {lv:.3}"
        );
        for z in 0..=4 {
            assert!(!info(s.get(6, 0, z)).flooded, "ramp at z {z} stays dry");
        }
    }
);

dwell_world::both_faces!(
    fn thin_water_at_a_ramps_foot_leaves_it_dry_and_deeper_water_floods_it(f: FaceFrame) {
        // Owner, 2026-12-16: "Take another look at ramps, they're still showing with sides and z
        // fighting. Maybe a flat top in some cases too?" Thin water (an eighth) at a ramp's foot
        // stood over half a step into its cell and flooded it: the ramp drawn as a cell of water
        // (sides, a flat top fighting the slope) instead of wet ground. Thin water (up to two
        // eighths, drawn as wet ground) floods no ramp; water deeper than that does.
        for (fill, floods) in [(1, false), (2, false), (4, true)] {
            let mut s = Scene::new(f);
            let stone = require("dwell:stone");
            let ramp = f.state(require(
                "dwell:stone_ramp[facing=east,flooded=false,half=bottom,shape=ramp]",
            ));
            s.fill([0, 0, 0], [5, 0, 4], stone);
            for z in 0..=4 {
                s.set(6, 0, z, ramp);
            }
            s.fill([7, -1, 0], [11, -1, 4], stone);
            s.fill([12, -1, -1], [12, 2, 5], stone);
            s.fill([-1, 0, -1], [-1, 2, 5], stone);
            s.fill([-1, -1, -1], [12, 2, -1], stone);
            s.fill([-1, -1, 5], [12, 2, 5], stone);
            s.fill(
                [7, 0, 0],
                [11, 0, 4],
                require(&format!("dwell:water[fill={fill}]")),
            );
            s.run(2);
            s.water.wave(Wave {
                at: f.point([9.5, m_of_row(BASE) + 0.05, 2.5]),
                reach: 4.0,
                speed: 0.3,
                free: 16.0,
            });
            s.run(30);
            assert!(s.level(9, 2).is_some(), "{fill}/8: the water stays");
            for z in 0..=4 {
                assert_eq!(
                    info(s.get(6, 0, z)).flooded,
                    floods,
                    "{fill}/8 at the foot: ramp at z {z}"
                );
            }
        }
    }
);

dwell_world::both_faces!(
    fn water_risen_over_leaves_floods_them_and_leaves_above_it_stay_dry(f: FaceFrame) {
        // Owner, 2026-11-07: "underwater leaves z fighting, I think they should be 'flooded'".
        // Leaves (a see-through full block with a `flooded` state) hold water in their gaps: the
        // pit scene of the ramp test, a leaf on its floor and one high over the water.
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        let stone = require("dwell:stone");
        s.fill([10, -3, 0], [17, -1, 7], M.air);
        for r in -3..=4 {
            for z in -1..=8 {
                s.set(18, r, z, stone);
            }
            for x in 9..=18 {
                s.set(x, r, -1, stone);
                s.set(x, r, 8, stone);
            }
        }
        let leaves = f.state(require("dwell:leaves"));
        s.set(12, -3, 5, leaves);
        s.set(15, 4, 3, leaves);
        s.run(5);
        let flooded = |s: &Scene, x: i32, r: i32, z: i32| info(s.get(x, r, z)).flooded;
        assert!(!flooded(&s, 12, -3, 5), "dry before the water comes");
        let cut: Vec<(i32, i32, i32)> = (2..=5)
            .flat_map(|z| (0..=4).flat_map(move |r| [(8, r, z), (9, r, z)]))
            .collect();
        s.edit(&cut, M.air);
        s.run(600);
        let pit = s.level(15, 3).expect("the pit holds water");
        assert!(
            pit > -2.0,
            "the water stands over the floor's leaf: {pit:.3}"
        );
        assert!(
            s.get(12, -3, 5) == f.state(require("dwell:leaves[flooded=true]")),
            "the leaf under the water is flooded"
        );
        assert!(!flooded(&s, 15, 4, 3), "the leaf over the water stays dry");
    }
);

impl Scene {
    /// A stone dam across the fixture river (z 0..=2) at column `x`, from the bed to row `top`.
    fn dam(&mut self, x: i32, top: i32) {
        let stone = require("dwell:stone");
        let cells: Vec<(i32, i32, i32)> = (0..=2)
            .flat_map(|z| (-6..=top).map(move |r| (x, r, z)))
            .filter(|&(x, r, z)| self.get(x, r, z) != stone)
            .collect();
        self.edit(&cells, stone);
    }
    /// The water standing on the dam at column `x` whose top is row `top`: its deepest (m) and the
    /// liquid cells drawn over it.
    fn on_dam(&self, x: i32, top: i32) -> (f64, usize) {
        let surface = m_of_row(top + 1);
        let deepest = (0..=2)
            .filter_map(|z| self.level(x, z))
            .map(|lv| lv - surface)
            .fold(0.0, f64::max);
        let cells = (0..=2)
            .flat_map(|z| (top + 1..=top + 4).map(move |r| (r, z)))
            .filter(|&(r, z)| info(self.get(x, r, z)).liquid)
            .count();
        (deepest, cells)
    }
    /// The flat river (2 rows deep) whose map flow begins below the dam site at x 24: none in the
    /// reach above (x ≤ 24), `Q` from x 25 on, as where a creek joins. The face between the two
    /// carries their mean, so the column at x 24 sends more than it gets: its rest-layer
    /// divergence is a spring of Q/2 (5 cm/s), as a river's columns have wherever its flow per
    /// metre changes (a narrowing, a junction, a drawn step).
    fn river_joined_below_the_dam(&mut self) {
        self.water = Water::new()
            .with_rivers(std::sync::Arc::new(|_, x, _, depth| {
                (x >= 25 && depth >= 0.05).then_some([(Q / depth).min(1.5), 0.0])
            }))
            .with_river_flow(std::sync::Arc::new(|_, x, _| (x >= 25).then_some([Q, 0.0])));
        self.flat_river(2);
        self.run(2);
    }
}

/// Water seconds the water standing on a dam has to drain off it (it does in seconds; the river
/// beside it goes on moving: BUGS.md #41).
const DRAIN_S: usize = 120;

dwell_world::both_faces!(
    fn water_on_a_raised_dam_drains_off_it(f: FaceFrame) {
        // Owner, 2026-11-06 (BUGS.md #40): "once water has entered the column (covered the top of
        // the dam with water) that water will never drain away even if you raise the height of
        // the dam ... standing water that continues to 'flow over' into the river bed beyond". A
        // dam column kept its rest-layer divergence (here the spring of a column whose flow
        // changes), which poured water onto the dam's top for ever, whatever its height (red:
        // water stood 4 cm on the raised dam, drawn over it, spilling both ways).
        let mut s = Scene::new(f);
        s.river_joined_below_the_dam();
        // A dam to the river's level: the water it displaced stands on it and spills.
        s.dam(24, 1);
        s.water.tick(&mut s.world, &[], 0.01);
        let (over, _) = s.on_dam(24, 1);
        assert!(over > 0.5, "the low dam was overtopped: {over:.3} m");
        s.run(60);
        // Raised 2 m: what stood on it drains off, and nothing more comes.
        s.dam(24, 5);
        s.run(DRAIN_S);
        let (deepest, cells) = s.on_dam(24, 5);
        assert!(
            deepest < 0.01 && cells == 0,
            "water stands on the raised dam: {deepest:.3} m, {cells} cells drawn over it"
        );
    }
);

dwell_world::both_faces!(
    fn a_world_saved_with_water_on_a_dam_drains_it_on_load(f: FaceFrame) {
        // Existing worlds heal on load (BUGS.md #40): a record saved with water standing on a dam
        // (DWG1, as before) is restored as it is, and the dam's column, its floor over the level
        // its water stood at as generated, no longer keeps that water's spring.
        let mut s = Scene::new(f);
        s.river_joined_below_the_dam();
        s.dam(24, 5);
        s.water.tick(&mut s.world, &[], 0.01);
        let (over, _) = s.on_dam(24, 5);
        assert!(
            over > 0.5,
            "saved with the water it lifted on it: {over:.3} m"
        );
        let bytes = s.water.save(|_| 0);
        let mut back = Water::new()
            .with_river_flow(std::sync::Arc::new(|_, x, _| (x >= 25).then_some([Q, 0.0])));
        assert!(back.restore(&bytes, |_| 0).is_some(), "the record reads");
        s.water = back;
        s.run(DRAIN_S);
        let (deepest, cells) = s.on_dam(24, 5);
        assert!(
            deepest < 0.01 && cells == 0,
            "water stands on the dam after loading: {deepest:.3} m, {cells} cells"
        );
    }
);

impl Scene {
    /// A generated river with a level reach and a step, running into a lake below it: a channel 3
    /// wide (z 0..=2) along x 0..=31, its bed row 0 to x 15 and row -1 from x 16 (a drawn step),
    /// its water 2 rows deep; `hollow`, a dip in the lower bed (x 20..=21, row -2) that holds its
    /// water. At x 31 it pours over a step into a lake (x 32..=39, z -20..=22, floor row -5, 1 m
    /// deep), its level 1 m under the lower bed. The map's flow `Q` runs along +x in the river,
    /// none in the lake.
    fn river_into_a_lake(&mut self, hollow: bool) {
        let stone = require("dwell:stone");
        for x in -1..=40 {
            for z in -21..=23 {
                for r in -6..=6 {
                    let m = if x <= 31 {
                        let floor = if x < 16 {
                            0
                        } else if hollow && (20..=21).contains(&x) {
                            -2
                        } else {
                            -1
                        };
                        let level = if x < 16 { 2 } else { 1 };
                        if x == -1 || !(0..=2).contains(&z) || r < floor {
                            stone
                        } else if r < level {
                            M.water
                        } else {
                            M.air
                        }
                    } else if x == 40 || !(-20..=22).contains(&z) || r < -5 {
                        stone
                    } else if r < -3 {
                        M.water
                    } else {
                        M.air
                    };
                    self.set(x, r, z, m);
                }
            }
        }
        self.water = Water::new()
            .with_rivers(std::sync::Arc::new(|_, x, _, depth| {
                (x <= 31 && depth >= 0.05).then_some([(Q / depth).min(1.5), 0.0])
            }))
            .with_river_flow(std::sync::Arc::new(|_, x, _| (x <= 31).then_some([Q, 0.0])));
        self.run(2);
    }
    /// The river's liquid cells from column `x0` down to the lake (x ≤ 31), skipping columns
    /// `skip`, and the deepest water among those columns (m).
    fn wet_below(&self, x0: i32, skip: &[i32]) -> (usize, f64) {
        let mut cells = 0;
        let mut deepest = 0.0f64;
        for x in (x0..=31).filter(|x| !skip.contains(x)) {
            for z in 0..=2 {
                for r in -3..=4 {
                    cells += usize::from(info(self.get(x, r, z)).liquid);
                }
                if let Some((c, l)) = self.water.find(self.f, x, z) {
                    let k = &self.water.chunks[c];
                    if !k.w.floor[l].is_nan() {
                        deepest = deepest.max(f64::from(k.w.depth[l]));
                    }
                }
            }
        }
        (cells, deepest)
    }
    /// The river's water chunks awake (x 0..=31, z 0..=2: two chunks; the lake's are others).
    fn river_awake(&self) -> usize {
        [0, 1]
            .into_iter()
            .filter(|&cx| {
                self.water
                    .index
                    .get(&(self.f, cx, 0))
                    .is_some_and(|&c| self.water.chunks[c as usize].awake)
            })
            .count()
    }
}

/// Water seconds a dammed river has to drain the reach below the dam (BUGS.md #41).
const DRY_S: usize = 900;

dwell_world::both_faces!(
    fn the_river_below_a_dam_dries_completely(f: FaceFrame) {
        // Owner, 2026-11-06 (BUGS.md #41): "Water never dries up below a dam ... Like
        // completely." With no other inflow, every water cell from the dam down to the lake goes,
        // and its chunks sleep; the lake takes what ran into it, no more and no less.
        let mut s = Scene::new(f);
        s.river_into_a_lake(false);
        assert!(s.wet_below(2, &[]).0 > 100, "the river as generated");
        s.dam(0, 6);
        s.dam(1, 6);
        s.run(DRY_S);
        let (cells, deepest) = s.wet_below(2, &[]);
        assert!(
            cells == 0 && deepest < f64::from(STEP) * 0.5,
            "below the dam: {cells} water cells, the deepest {deepest:.4} m"
        );
        assert_eq!(s.river_awake(), 0, "the dry river sleeps");
        let lake = s.level(36, 1).expect("the lake");
        assert!(
            lake > -1.5 && lake < -1.2,
            "the lake rose by the river it took: {lake:.3}"
        );
    }
);

dwell_world::both_faces!(
    fn a_hollow_below_a_dam_keeps_its_water_still(f: FaceFrame) {
        // A dip in the bed that can't drain keeps its water, still, and lets its chunk sleep; the
        // rest of the reach dries.
        let mut s = Scene::new(f);
        s.river_into_a_lake(true);
        s.dam(0, 6);
        s.dam(1, 6);
        s.run(DRY_S);
        // full to under its lip (row -1's floor, 0.5 m over the hollow's), and level
        let levels: Vec<f64> = (20..=21)
            .flat_map(|x| (0..=2).map(move |z| (x, z)))
            .map(|(x, z)| s.level(x, z).expect("the hollow's water"))
            .collect();
        let (lo, hi) = levels
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(
            lo > -0.6 && hi < -0.5 + f64::from(STEP) * 0.5 && hi - lo < 0.005,
            "the hollow holds its water, level: {levels:.3?}"
        );
        let (cells, deepest) = s.wet_below(2, &[20, 21]);
        assert!(
            cells == 0 && deepest < f64::from(STEP) * 0.5,
            "outside the hollow: {cells} water cells, the deepest {deepest:.4} m"
        );
        assert_eq!(s.river_awake(), 0, "the hollow's water sleeps");
        assert_eq!(s.run(60), 0, "and writes nothing");
    }
);

dwell_world::both_faces!(
    fn a_world_saved_below_a_dam_dries_on_load(f: FaceFrame) {
        // Existing worlds dry on load (BUGS.md #41): a record saved just after the dam (DWG1, as
        // before) is restored as it is, and the reach below leaves the rest from the dam down.
        let mut s = Scene::new(f);
        s.river_into_a_lake(false);
        s.dam(0, 6);
        s.dam(1, 6);
        s.run(2);
        let bytes = s.water.save(|_| 0);
        let mut back = Water::new()
            .with_river_flow(std::sync::Arc::new(|_, x, _| (x <= 31).then_some([Q, 0.0])));
        assert!(back.restore(&bytes, |_| 0).is_some(), "the record reads");
        s.water = back;
        s.run(DRY_S);
        let (cells, deepest) = s.wet_below(2, &[]);
        assert!(
            cells == 0 && deepest < f64::from(STEP) * 0.5,
            "below the dam after loading: {cells} water cells, the deepest {deepest:.4} m"
        );
    }
);

impl Scene {
    /// The water chunks with column x 0..48, z 0 awake (the fixture river's and basin's three).
    fn chunks_awake(&self) -> usize {
        (0..3)
            .filter(|&cx| {
                self.water
                    .index
                    .get(&(self.f, cx, 0))
                    .is_some_and(|&c| self.water.chunks[c as usize].awake)
            })
            .count()
    }
    /// Runs `secs` of water time; returns the seconds any of the three chunks was awake, and the
    /// cells written.
    fn awake_for(&mut self, secs: usize) -> (usize, usize) {
        let (mut awake, mut writes) = (0, 0);
        for _ in 0..secs {
            writes += self.run(1);
            awake += usize::from(self.chunks_awake() > 0);
        }
        (awake, writes)
    }
}

/// Water minutes a reservoir behind a dam has to fill to its spill (the fixture's, 1.1 m over
/// 72 m² at 0.3 m³/s: about 5) and to settle (BUGS.md #41).
const SPILL_S: usize = 1200;

fn reservoir_body(f: FaceFrame) {
    // BUGS.md #41's remaining part: the full reservoir behind a dam never slept. Its river
    // runs steadily over the crest and down to the loaded world's edge, and a sleeping chunk
    // was taken to carry no flow, so a chunk asleep beside an awake one owed the whole river
    // and woke at once, and the chain never slept together (red: awake all of the last 300 s,
    // 45 cells written). A sleeping chunk now keeps its edges' flows and owes only how far they
    // drift (BUGS.md #41b).
    let mut s = Scene::new(f);
    s.with_river_map();
    s.flat_river(2);
    s.run(2);
    s.dam(24, 3);
    s.run(SPILL_S);
    let up = s.level(12, 1).expect("the reservoir");
    assert!(up > 2.0, "filled to its spill (the crest at 2 m): {up:.3}");
    let (awake, writes) = s.awake_for(300);
    let now = s.level(12, 1).expect("the reservoir");
    assert!(
        awake <= 30 && writes == 0,
        "the spilling reservoir settles: awake {awake} of the last 300 s, {writes} cells written"
    );
    assert!(
        (now - up).abs() < 0.01,
        "its level steady: {up:.4} → {now:.4}"
    );
}

/// BUGS.md #41b.
#[test]
fn a_reservoir_filled_to_its_spill_falls_asleep() {
    // both-faces: runs the body on each face itself
    for f in [FaceFrame::A, FaceFrame::B] {
        reservoir_body(f);
    }
}

fn stirred_body(f: FaceFrame) {
    // Deep still water's slosh, which Manning's friction barely damps, keeps a stirred basin
    // awake: a 40 m basin 3.5 m deep, a block column dropped in at one end, sloshed ±30 cm, then
    // ±1-2 cm for all of 30 water minutes, awake (BUGS.md #41b; red: awake 300 of 300 s after
    // ten minutes). The slosh's drag (`sloshDampS`: a face whose flow reversed within
    // `sloshWindowS` is pulled toward still, the slower the more) leaves the big slosh running
    // for many crossings and takes the small one. A drag on all slow water (tried before), or on
    // a face's swing off its running mean (this fix's first draft), slowed a cut lake's last
    // levelling (`tests/water.rs` `a_lake_cut_open_drains_on_after_its_player_leaves`): a flow
    // one way never reverses, so it is not dragged.
    let mut s = Scene::new(f);
    s.fill([0, -5, 0], [39, -1, 7], M.water);
    s.basin(0, 39, 0, 7, 2);
    s.run(2);
    let col: Vec<(i32, i32, i32)> = (1..=3)
        .flat_map(|x| (2..=4).flat_map(move |z| (-5..=1).map(move |r| (x, r, z))))
        .collect();
    s.edit(&col, require("dwell:stone"));
    s.run(10);
    let v0 = s.water.free_volume();
    // the slosh is a wave the player sees, for a minute and more
    let mut swing: f64 = 0.0;
    for _ in 0..90 {
        s.run(1);
        if let (Some(a), Some(b)) = (s.level(0, 4), s.level(39, 4)) {
            swing = swing.max((a - b).abs());
        }
    }
    assert!(
        swing > 0.2,
        "the slosh runs on a while: {swing:.3} m end to end"
    );
    s.run(500);
    let (awake, writes) = s.awake_for(300);
    assert!(
        awake == 0 && writes == 0,
        "the stirred basin settles: awake {awake} of 300 s after ten minutes, {writes} cells"
    );
    let v1 = s.water.free_volume();
    assert!((v1 - v0).abs() < 0.01, "conserved: {v0:.4} → {v1:.4}");
}

/// BUGS.md #41b: stirred deep water settles and sleeps (the slosh's drag).
#[test]
fn stirred_deep_water_settles() {
    // both-faces: runs the body on each face itself
    for f in [FaceFrame::A, FaceFrame::B] {
        stirred_body(f);
    }
}

dwell_world::both_faces!(
    fn neighbours_falling_asleep_at_different_moments_of_a_swing_conserve_the_water(f: FaceFrame) {
        // BUGS.md #48: the stirred 3.5 m basin's three chunks fall asleep and wake through its
        // slosh, each at its own moment. Each kept the flow across a shared edge as it stood when
        // it fell asleep, so two sleepers kept different flows over one edge and made water (red:
        // +1.07 m³ in 900 s). A chunk falling asleep beside a sleeper now keeps that one's flow.
        let mut s = Scene::new(f);
        s.fill([0, -5, 0], [39, -1, 7], M.water);
        s.basin(0, 39, 0, 7, 2);
        s.run(2);
        let col: Vec<(i32, i32, i32)> = (1..=3)
            .flat_map(|x| (2..=4).flat_map(move |z| (-5..=1).map(move |r| (x, r, z))))
            .collect();
        s.edit(&col, require("dwell:stone"));
        s.run(10);
        let v0 = s.water.free_volume();
        s.run(900);
        let v1 = s.water.free_volume();
        assert!(
            (v1 - v0).abs() < 0.002,
            "the stirred basin keeps its water: {v0:.4} → {v1:.4} m³"
        );
    }
);

/// The fixture river with a map current faster than its flow over its depth, as a real river's
/// (Manning's on its course's mean fall, BUGS.md #42): 1 m/s along +x, carrying `Q`.
fn fast_river_map(w: Water) -> Water {
    w.with_rivers(std::sync::Arc::new(|_, _, _, depth| {
        (depth >= 0.05).then_some([1.0, 0.0])
    }))
    .with_river_flow(std::sync::Arc::new(|_, _, _| Some([Q, 0.0])))
}

dwell_world::both_faces!(
    fn a_freed_river_column_runs_as_its_held_neighbours(f: FaceFrame) {
        // 2026-11-06: a held river column runs at the map's current (1.28 m/s at the owner's
        // creek), a freed one at the flow it carries over its depth (~0.1 m/s), so right by an
        // edit the river visibly slowed. A column freed by an edit beside the channel (not in
        // it), still flowing with the river, shows the map's current (red: 0.1 of 1.0).
        let mut s = Scene::new(f);
        s.water = fast_river_map(Water::new());
        s.flat_river(2);
        s.run(1);
        let [held, _] = s.current(30, 1);
        assert!((held - 1.0).abs() < 0.01, "held, the map's: {held:.3} m/s");
        s.edit(&[(10, 0, 3)], M.air);
        s.edit(&[(10, 0, 3)], require("dwell:stone"));
        s.run(5);
        assert!(!s.water.held_at(f, 10, 1), "freed");
        assert!(s.water.held_at(f, 30, 1), "still held downstream");
        let [u, v] = s.current(10, 1);
        assert!(
            (u - held).abs() < 0.2 * held && v.abs() < 0.2 * held,
            "freed, it runs as the river round it: {u:.3}, {v:.3} m/s (held {held:.3})"
        );
        // A world saved so runs so on load (the map's current found again for its columns).
        let bytes = s.water.save(|_| 0);
        let mut back = fast_river_map(Water::new());
        assert!(back.restore(&bytes, |_| 0).is_some(), "the record reads");
        s.water = back;
        s.run(5);
        let [u, _] = s.current(10, 1);
        assert!(
            (u - held).abs() < 0.2 * held,
            "restored, it runs so: {u:.3} m/s"
        );
    }
);

dwell_world::both_faces!(
    fn a_dammed_reachs_pool_keeps_its_own_still_current(f: FaceFrame) {
        // The pool backed up behind a dam is no longer the river: it keeps its own (near still)
        // current, not the map's.
        let mut s = Scene::new(f);
        s.water = fast_river_map(Water::new());
        s.flat_river(2);
        s.run(2);
        s.dam_flat_river();
        s.run(300);
        let rise = s.level(20, 1).expect("pool") - 1.0;
        assert!(rise > 0.25, "the pool rose: {rise:.3} m");
        let [u, v] = s.current(20, 1);
        assert!(
            u.hypot(v) < 0.1,
            "the pool is near still: {u:.3}, {v:.3} m/s"
        );
    }
);

/// A long walled pond (x 0..=23, z 0..=5, 1.5 m deep) at rest, kicked outward at its west end by
/// a wave of `speed` m/s (`Water::wave`, as a blast gives it); the level at the far bank (x 22)
/// and the near one (x 1) every 0.1 s for `secs`, the water's volume before and after, and the
/// chunks awake at the end.
fn kicked_pond(f: FaceFrame, speed: f64, secs: usize) -> (Vec<f64>, Vec<f64>, f64, f64, usize) {
    kicked_pond_for(f, speed, secs, 40.0).0
}

/// [`kicked_pond`], and then up to `sleep_s` more water s: when (s after the kick) its chunks
/// were all asleep, if they were.
#[allow(clippy::type_complexity)]
fn kicked_pond_for(
    f: FaceFrame,
    speed: f64,
    secs: usize,
    sleep_s: f64,
) -> ((Vec<f64>, Vec<f64>, f64, f64, usize), Option<f64>) {
    let mut s = Scene::new(f);
    s.basin(0, 23, 0, 5, 3);
    s.run(3);
    let total = |w: &Water| w.free_volume() + w.held().1;
    let before = total(&s.water);
    let base = m_of_row(BASE);
    s.water.wave(Wave {
        at: f.point([0.5, base + 1.5, 3.0]),
        reach: 6.0,
        speed,
        free: 32.0,
    });
    let (mut far, mut near) = (Vec::new(), Vec::new());
    for _ in 0..secs * 10 {
        s.water.tick(&mut s.world, &[], 0.1);
        far.push(s.level(22, 3).unwrap_or(0.0));
        // The Riemann law (ADR 0081) pushes the water out from the blast as momentum: a hollow at
        // it and the crest running out, so the near crest is looked for 4 m out, not beside it.
        let nx = if s.water.cfg.riemann { 4 } else { 1 };
        near.push(s.level(nx, 3).unwrap_or(0.0));
    }
    let after = total(&s.water);
    let awake = s.water.awake_chunks();
    let mut asleep = None;
    let mut t = secs as f64;
    while t < secs as f64 + sleep_s {
        if s.water.awake_chunks() == 0 {
            asleep = Some(t);
            break;
        }
        s.water.tick(&mut s.world, &[], 1.0);
        t += 1.0;
    }
    ((far, near, before, after, awake), asleep)
}

/// The peaks (local maxima above `over`) of a series: (index, value).
fn peaks(v: &[f64], over: f64) -> Vec<(usize, f64)> {
    let mut out: Vec<(usize, f64)> = Vec::new();
    let mut i = 1;
    while i + 1 < v.len() {
        if v[i] > over && v[i] >= v[i - 1] && v[i] > v[i + 1] {
            // one peak per crest: the next must come after the level fell back below `over`
            if out
                .last()
                .is_none_or(|&(j, _)| v[j..i].iter().any(|&x| x < over))
            {
                out.push((i, v[i]));
            }
        }
        i += 1;
    }
    out
}

dwell_world::both_faces!(
    fn a_kick_makes_a_wave_that_reaches_the_far_bank_and_comes_back(f: FaceFrame) {
        // T2: 3000 water s (about 40 real s at the 72x day); it slept at 2082 when written, at 475
        // with the slosh's drag (BUGS.md #41b)
        let ((far, near, before, after, _), asleep) = kicked_pond_for(f, 3.0, 40, 3000.0);
        let rest = 1.5;
        let crest = rest + 0.02;
        let p = peaks(&far, crest);
        assert!(
            peaks(&near, crest).first().is_some_and(|&(i, _)| i < 30),
            "the kick raises a crest by the blast at once"
        );
        assert!(
            p.first().is_some_and(|&(i, v)| i < 100 && v > rest + 0.1),
            "the wave reaches the far bank (22 m) within 10 s: {p:?}"
        );
        assert!(p.len() >= 2, "and comes back to it (reflected): {p:?}");
        assert!(
            (after - before).abs() < 1e-3 * before,
            "the kick moves water, it makes none: {before} → {after}"
        );
        assert!(asleep.is_some(), "the pond falls asleep again");
    }
);

dwell_world::both_faces!(
    fn a_wave_sent_through_the_host_runs_as_inline(f: FaceFrame) {
        // The kick is a message (`In::Wave`): on the water's own thread it makes the same wave.
        let kicked = |placement| {
            let mut h = Hosted::new(f, placement);
            h.s.basin(0, 15, 0, 5, 3);
            h.run(3, 1.0);
            let still = h.cells();
            h.pending.push(host::In::Wave(Wave {
                at: f.point([0.5, m_of_row(BASE) + 1.5, 3.0]),
                reach: 6.0,
                speed: 3.0,
                free: 32.0,
            }));
            h.run(30, 0.1);
            (still, h.cells())
        };
        let (still, inline) = kicked(host::Placement::Inline);
        let (_, thread) = kicked(host::Placement::Thread);
        assert!(still != inline, "the wave moved the water's cells");
        assert!(inline == thread, "the same wave on the thread");
    }
);

dwell_world::both_faces!(
    fn no_kick_no_wave(f: FaceFrame) {
        let (far, _, before, after, _) = kicked_pond(f, 0.0, 5);
        assert!(
            far.iter().all(|&l| (l - 1.5).abs() < 1e-3),
            "still: {far:?}"
        );
        assert!((after - before).abs() < 1e-6);
    }
);

/// A lake 8 × 8 (1.5 m deep) cut open into a dry trough beside it (x 9..=20, as wide), with
/// `wall` across the trough at x 12 (rows 0..=4): after `secs`, the level at (16, 3), and the
/// scene.
fn lake_into_a_trough(f: FaceFrame, wall: StateId, secs: usize) -> (Option<f64>, Scene) {
    let mut s = Scene::new(f);
    s.basin(0, 7, 0, 7, 3);
    let stone = require("dwell:stone");
    for r in 0..=4 {
        for x in 8..=21 {
            s.set(x, r, -1, stone);
            s.set(x, r, 8, stone);
        }
        for z in -1..=8 {
            s.set(21, r, z, stone);
        }
        for z in 0..=7 {
            s.set(12, r, z, wall);
        }
    }
    s.run(2);
    let cut: Vec<(i32, i32, i32)> = (0..=7)
        .flat_map(|z| (0..=4).map(move |r| (8, r, z)))
        .collect();
    s.edit(&cut, M.air);
    s.run(secs);
    (s.level(16, 3), s)
}

dwell_world::both_faces!(
    /// Owner, 2026-11-12: "leaves also should let water flow through freely". A wall of leaves
    /// across a trough a lake drains into: the water beyond it stands as high, as soon, as with no
    /// wall (the leaves open to the grid's flow), and the leaves stay, flooded under the water.
    /// Red before: leaves were solid to the flow, and no water got past them.
    fn water_flows_through_a_wall_of_leaves_as_through_air(f: FaceFrame) {
        let leaves = require("dwell:leaves");
        let (open, _) = lake_into_a_trough(f, M.air, 40);
        let (through, s) = lake_into_a_trough(f, f.state(leaves), 40);
        let open = open.expect("water beyond the open trough's middle");
        let through = through.expect("water beyond the leaves");
        assert!(open > 0.05, "the trough filled: {open:.3}");
        assert!(
            (through - open).abs() < 1e-3,
            "as through air: {through:.4} vs {open:.4}"
        );
        let wet = info(s.get(12, 0, 3));
        assert!(
            wet.name.starts_with("dwell:leaves") && wet.flooded,
            "the leaves stay, flooded: {}",
            wet.name
        );
        assert!(
            info(s.get(12, 4, 3)).name.starts_with("dwell:leaves")
                && !info(s.get(12, 4, 3)).flooded,
            "dry over the water"
        );
    }
);

dwell_world::both_faces!(
    /// Leaves letting water through change only the flow, not the water as generated: a lake
    /// with flooded leaves on its bed and a crown standing in it at the shore (rows 0..=4) is
    /// found at the same level, held, at rest (nothing written, nothing stepped).
    fn generated_water_among_leaves_is_found_at_its_level_and_rests(f: FaceFrame) {
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        let leaves = f.state(require("dwell:leaves"));
        let wet = dwell_blocks::with_property(leaves, "flooded", "true").expect("floodable");
        for x in 2..=4 {
            s.set(x, 0, 3, wet);
        }
        for r in 0..=4 {
            for z in 0..=1 {
                s.set(0, r, z, if r < 3 { wet } else { leaves });
            }
        }
        let writes = s.run(30);
        assert_eq!(writes, 0, "at rest: nothing written");
        assert_eq!(s.water.awake_chunks(), 0, "nothing stepped");
        for (x, z) in [(3, 3), (5, 5)] {
            assert!(s.water.held_at(f, x, z), "({x}, {z}) held as found");
            let lv = s.level(x, z).expect("water");
            assert!((lv - 1.5).abs() < 1e-3, "({x}, {z}) at its level: {lv}");
        }
    }
);

#[test]
fn the_face_law_moves_a_film_alike_at_any_height() {
    // face-a-only: the law takes face-local heights; it has no face of its own.
    // BUGS.md #234: as surfaces (floor + depth) in f32 a column 577 m up is good to 6e-5 m, under a
    // film's depth (`DRY`), and a far corner of a lake cut open never drained at 0.76's flat top.
    // Red before: the same water across a face flowed differently at 577 m than at 32 m.
    let s = Settings::default();
    let flow = |floor: f32, step: f32, da: f32, db: f32| {
        face(
            &s,
            floor + step,
            da,
            floor,
            db,
            0.0,
            0.0,
            0.0,
            0.0,
            false,
            0.05,
        )
    };
    for (step, da, db) in [
        (0.0, 3e-4, 1.5e-4),
        (0.0, 2.5e-4, 0.0),
        (0.5, 2e-4, 0.5),
        (0.0, 0.012, 0.0101),
    ] {
        let low = flow(32.0, step, da, db);
        let high = flow(577.0, step, da, db);
        assert!(
            (low - high).abs() <= 1e-3 * low.abs().max(1e-9),
            "step {step}, depths {da}/{db}: {low} m²/s at 32 m, {high} at 577 m"
        );
    }
}

dwell_world::both_faces!(
    fn a_spring_pours_its_rate_down_a_channel_and_a_sink_takes_it(f: FaceFrame) {
        // Owner, 2026-11-30: "A real spring" for the aqueduct river. A channel 4 wide and 32 long on
        // dry stone, a spring of 0.5 m³/s at one end, a sink at the other.
        let mut s = Scene::new(f);
        let stone = require("dwell:stone");
        s.fill([-1, 0, -1], [32, 4, -1], stone);
        s.fill([-1, 0, 4], [32, 4, 4], stone);
        s.fill([-1, 0, -1], [-1, 4, 4], stone);
        s.fill([32, 0, -1], [32, 4, 4], stone);
        let top = m_of_row(BASE + 3);
        s.water.set_sources(vec![
            Source {
                f,
                at: [1.0, 2.0],
                top_m: top,
                radius: 1.0,
                rate: Some(0.5),
            },
            Source {
                f,
                at: [30.0, 2.0],
                top_m: top,
                radius: 1.5,
                rate: None,
            },
        ]);
        s.run(5);
        assert!(s.level(1, 2).is_some(), "the spring's column is wet");
        s.run(115);
        let (poured, sunk, free) = (s.water.poured, s.water.sunk, s.water.free_volume());
        assert!((poured - 60.0).abs() < 0.5, "0.5 m³/s over 120 s: {poured}");
        assert!(sunk > 5.0, "the sink took what reached it: {sunk}");
        assert!(
            (free - (poured - sunk)).abs() < 0.05,
            "conserved: {free} free of {poured} poured, {sunk} sunk"
        );
        let water = s.get(15, 0, 2);
        assert!(info(water).liquid, "the channel runs: {water}");
    }
);

dwell_world::both_faces!(
    fn a_deep_pool_rising_redraws_only_the_rows_its_level_crossed(f: FaceFrame) {
        // Owner, 2026-11-30, the dam-break measurement: drawing the water cost ~900 ms a second at a
        // 64-block dam's peak, each changed column re-checked from its floor to its top. A pool 12 m
        // deep (24 rows) filled slowly by a spring: each column drawn again visits a few rows.
        let mut s = Scene::new(f);
        let stone = require("dwell:stone");
        s.fill([-1, 0, -1], [10, 30, -1], stone);
        s.fill([-1, 0, 8], [10, 30, 8], stone);
        s.fill([-1, 0, -1], [-1, 30, 8], stone);
        s.fill([10, 0, -1], [10, 30, 8], stone);
        s.fill([0, 0, 0], [9, 23, 7], M.water);
        s.run(1);
        // freed, as `free_water_is_conserved` frees its basin: an edit in it, then its top's air
        s.edit(&[(4, 0, 2)], stone);
        s.run(1);
        let top: Vec<_> = (0..=9)
            .flat_map(|x| (0..=7).map(move |z| (x, 24, z)))
            .collect();
        s.edit(&top, M.air);
        s.run(3);
        let lv0 = s.level(2, 2).expect("the pool");
        s.water.set_sources(vec![Source {
            f,
            at: [5.0, 4.0],
            top_m: m_of_row(BASE + 28),
            radius: 1.0,
            rate: Some(2.0),
        }]);
        let before = s.water.cost;
        s.run(30);
        let c = s.water.cost;
        let (cols, rows) = (
            c.draw_cols - before.draw_cols,
            c.draw_rows - before.draw_rows,
        );
        let lv = s.level(2, 2).expect("the pool");
        assert!(lv > lv0 + 0.5, "it rose: {lv0} → {lv}");
        assert!(cols > 50, "the pool was drawn again: {cols} columns");
        assert!(
            rows <= cols * 5,
            "a few rows a column drawn: {rows} rows over {cols} columns"
        );
    }
);

dwell_world::both_faces!(
    fn a_still_lakes_rest_is_not_stepped(f: FaceFrame) {
        // Owner, 2026-11-30, fix 3: the rest's law was ~30% of a 64-block dam break's flow, most of
        // it a lake's rest that never moves. A basin freed and sloshing: its rest (the water as
        // generated, flat and still) is stepped once, then skipped; the water, draining to a sink,
        // still moves.
        let mut s = Scene::new(f);
        s.basin(0, 20, 0, 20, 4);
        let stone = require("dwell:stone");
        s.edit(&[(4, 0, 2)], stone);
        s.run(1);
        let top: Vec<_> = (0..=20)
            .flat_map(|x| (0..=20).map(move |z| (x, 5, z)))
            .collect();
        s.edit(&top, M.air);
        // a sink in a corner: the water runs to it the whole time
        s.water.set_sources(vec![Source {
            f,
            at: [1.0, 1.0],
            top_m: m_of_row(BASE + 6),
            radius: 1.0,
            rate: None,
        }]);
        s.run(2);
        let (before, steps) = (s.water.cost.rest_law_chunks, s.water.substeps);
        s.run(10);
        let rest = s.water.cost.rest_law_chunks - before;
        assert!(s.water.substeps > steps, "it was stepped");
        assert!(s.water.awake_chunks() > 0, "awake");
        assert_eq!(rest, 0, "its still rest skipped ({rest} chunk-substeps)");
    }
);

dwell_world::both_faces!(
    fn an_awake_chunks_faces_eight_at_a_time_match_the_law_one_at_a_time(f: FaceFrame) {
        // CPU step 3 (owner, 2026-12-01: "Let's do SIMD"): an awake chunk's faces go eight at a
        // time from its halo (`law.rs`); each must be the face law one face at a time (`face_at`),
        // its neighbours' columns and the halo's corners included. A lake over four chunks, cut
        // open on two sides, mid-flood.
        let mut s = Scene::new(f);
        // the inertial law's own two paths (the Riemann law has its own, `law::riemann_face`)
        s.water.cfg.riemann = false;
        s.basin(-12, 27, -12, 27, 4);
        s.run(2);
        let mut cut = Vec::new();
        for r in 0..=4 {
            for j in -4..=20 {
                cut.push((28, r, j));
                cut.push((j, r, 28));
            }
        }
        s.edit(&cut, M.air);
        s.run(3);
        let w = &s.water;
        let dt = 0.05;
        let (mut h, mut out) = (Box::new(law::Halo::new()), Box::new(law::Faces::new()));
        let (mut faces, mut flowing, mut edges) = (0, 0, 0);
        for c in 0..w.chunks.len() {
            if !w.chunks[c].awake {
                continue;
            }
            for rest in [false, true] {
                w.law_faces(c, rest, dt, &mut h, &mut out);
                for l in 0..CA {
                    for (zf, d) in [(false, 0), (true, 2)] {
                        let (nq, np, t) = w.face_at(c, l, d, zf, rest, dt);
                        let (vq, vp, vt) = if zf {
                            (out.nqz[l], out.npz[l], out.tqz[l])
                        } else {
                            (out.nqx[l], out.npx[l], out.tqx[l])
                        };
                        let close = |a: f32, b: f32| {
                            a == b || (a - b).abs() <= 1e-5 * a.abs().max(b.abs()).max(1e-3)
                        };
                        assert!(
                            close(vq, nq) && vp == np && (vt == t || close(vt, t)),
                            "chunk {c} column {l} {} (rest {rest}): eight at a time {vq} {vp} \
                             {vt}, one at a time {nq} {np} {t}",
                            if zf { "+z" } else { "+x" }
                        );
                        faces += 1;
                        if nq != 0.0 {
                            flowing += 1;
                            let (x, z) = (l % 16, l / 16);
                            edges += usize::from(if zf { z == 15 } else { x == 15 });
                        }
                    }
                }
            }
        }
        assert!(
            flowing > 500,
            "the flood runs: {flowing} of {faces} faces flow"
        );
        assert!(edges > 20, "across chunk edges too: {edges}");
    }
);

dwell_world::both_faces!(
    fn the_law_shared_among_threads_moves_the_water_exactly_as_one_thread_does(f: FaceFrame) {
        // CPU step 4 (owner, 2026-12-01: "native threads"): natively the awake chunks' faces are
        // shared among threads, each filling its own chunks' faces from the layer as it was; the
        // water must move bit for bit as on one thread. A lake over four chunks cut open.
        let run = |threads: usize| {
            let mut s = Scene::new(f);
            s.water.max_threads = threads;
            s.basin(-12, 27, -12, 27, 4);
            s.run(2);
            let mut cut = Vec::new();
            for r in 0..=4 {
                for j in -4..=20 {
                    cut.push((28, r, j));
                    cut.push((j, r, 28));
                }
            }
            s.edit(&cut, M.air);
            s.run(4);
            s.water
                .chunks
                .iter()
                .flat_map(|k| k.w.depth.iter().map(|d| d.to_bits()))
                .collect::<Vec<u32>>()
        };
        let one = run(1);
        assert!(one.iter().any(|&d| d != 0), "water");
        assert_eq!(one, run(4), "four threads move it as one");
    }
);

dwell_world::both_faces!(
    /// Owner, 2026-12-02 ("water doesn't seem to drop first ... I want it to be more realistic"):
    /// a 64-block dam removed from a scene's lake left the columns it stood on closed to the water
    /// for 1–2 s, and then kept them empty while the lake poured into them (the water vanished).
    /// A deep held lake behind a wall that goes a row into its bed, the wall removed whole: within
    /// a few ticks the opened columns hold water, and none is lost.
    fn a_wall_removed_from_a_deep_lake_opens_at_once_and_loses_no_water(f: FaceFrame) {
        let mut s = Scene::new(f);
        let stone = require("dwell:stone");
        // the lake: x 0..=7, z 0..=7, 110 rows (55 m) deep, walls to row 112; the wall at x = 8
        // from row -1: deeper than the 48 m the edit's floor search reached
        s.fill([-2, 13, -2], [21, 113, 9], M.air);
        for r in 0..=112 {
            for x in -1..=9 {
                s.set(x, r, -1, stone);
                s.set(x, r, 8, stone);
            }
            for z in -1..=8 {
                s.set(-1, r, z, stone);
            }
        }
        for r in -1..=112 {
            for z in 0..=7 {
                s.set(8, r, z, stone);
            }
        }
        s.fill([0, 0, 0], [7, 109, 7], M.water);
        // below the wall, a dry channel x 9..=20 with walls, its floor at row 0
        for r in 0..=112 {
            for x in 9..=20 {
                s.set(x, r, -1, stone);
                s.set(x, r, 8, stone);
            }
        }
        s.run(3);
        let total = |s: &Scene| -> f64 {
            let mut v = 0.0;
            for x in -30..=46 {
                for z in -30..=46 {
                    if let Some((floor, depth)) = s.water.column_at(f, x, z)
                        && !floor.is_nan()
                    {
                        v += f64::from(depth);
                    }
                }
            }
            v
        };
        let before = total(&s);
        assert!(before > 3000.0, "the lake: {before:.1} m³");
        let wall: Vec<(i32, i32, i32)> = (0..=7)
            .flat_map(|z| (-1..=112).map(move |r| (8, r, z)))
            .collect();
        s.edit(&wall, M.air);
        let mut opened = None;
        for t in 1..=20 {
            s.water.tick(&mut s.world, &[], 0.1);
            let gap = s.water.column_at(f, 8, 3);
            if opened.is_none() && gap.is_some_and(|(fl, d)| !fl.is_nan() && d > 0.1) {
                opened = Some(t);
            }
        }
        assert!(
            opened.is_some_and(|t| t <= 3),
            "the gap holds water within 0.3 s: {opened:?}, {:?}",
            s.water.column_at(f, 8, 3)
        );
        let after = total(&s);
        assert!(
            (after - before).abs() < 0.01 * before,
            "no water lost: {before:.1} → {after:.1} m³"
        );
    }
);

dwell_world::both_faces!(
    fn a_sink_turned_down_drains_at_its_rate(f: FaceFrame) {
        // Owner, 2026-12-03 (the springs' panel: "Creative only, springs and sinks"): a sink took
        // every drop that reached it; turned down, it drains at most its rate (a negative `rate`),
        // a sink left at None as before. A freed basin, a sink in a corner: over 20 s the rated
        // one drains at most 0.5 m³/s × 20 s, the unrated one far more. Red before: no rated sink.
        let run = |rate: Option<f64>| {
            let mut s = Scene::new(f);
            s.basin(0, 20, 0, 20, 4);
            let stone = require("dwell:stone");
            s.edit(&[(4, 0, 2)], stone);
            s.run(1);
            let top: Vec<_> = (0..=20)
                .flat_map(|x| (0..=20).map(move |z| (x, 5, z)))
                .collect();
            s.edit(&top, M.air);
            s.run(1);
            s.water.set_sources(vec![Source {
                f,
                at: [1.0, 1.0],
                top_m: m_of_row(BASE + 6),
                radius: 1.0,
                rate,
            }]);
            let before = s.water.sunk;
            s.run(20);
            s.water.sunk - before
        };
        let rated = run(Some(-0.5));
        let all = run(None);
        assert!(
            rated > 0.0 && rated <= 0.5 * 20.0 + 1e-3,
            "rated: {rated} m³"
        );
        assert!(all > rated * 2.0, "unrated {all} m³ vs rated {rated} m³");
    }
);

/// The near and far water together (SPRING_RIVERS.md §10): a stone floor loaded over the far
/// cells x −1..=1 (chunks), z −1..=1; the far grid's ground flat at the floor beyond, walls past
/// x −4..8, z −4..8, no sea.
fn far_scene(f: FaceFrame) -> Scene {
    let mut s = Scene::new(f);
    let stone = require("dwell:stone");
    s.fill([-32, -6, -32], [63, -1, 63], stone);
    s.fill([-32, 0, -32], [63, 12, 63], M.air);
    let floor = m_of_row(BASE) as f32;
    let ground = move |cx: i64, cz: i64| {
        if (-4..8).contains(&cx) && (-4..8).contains(&cz) {
            floor
        } else {
            crate::farwater::WALL
        }
    };
    let grid = || crate::farwater::FarGrid::new(32.0, -1.0e9, Box::new(ground));
    s.water.far = Some(Box::new(crate::farwater::FarWater::new([grid(), grid()])));
    s
}

fn far_total(s: &Scene) -> f64 {
    s.water.free_volume() + s.water.held().1 + s.water.far.as_ref().map_or(0.0, |f| f.stored())
}

dwell_world::both_faces!(
    fn far_water_beside_the_loaded_world_flows_into_it(f: FaceFrame) {
        let mut s = far_scene(f);
        s.run(1);
        // A metre of water on the far cell east of the loaded world (x 64..96, z 0..32).
        let fi = usize::from(f.is_b());
        s.water.far.as_mut().unwrap().faces[fi].set_depth(2, 0, 1.0);
        let start = far_total(&s);
        s.run(120);
        assert!(
            s.water.far_in > 10.0,
            "the far water poured {} m³ into the near",
            s.water.far_in
        );
        assert!(
            s.water.free_volume() > 10.0,
            "the near water holds {} m³",
            s.water.free_volume()
        );
        assert!(s.level(63, 10).is_some(), "the near edge column is wet");
        let end = far_total(&s);
        assert!(
            (end - start).abs() < 1e-3 * start,
            "{start} m³ then {end} m³"
        );
    }
);

dwell_world::both_faces!(
    fn near_water_at_the_loaded_edge_flows_out_to_the_far_water(f: FaceFrame) {
        let mut s = far_scene(f);
        s.run(1);
        let cols: Vec<(i32, i32)> = (56..64)
            .flat_map(|x| (8..24).map(move |z| (x, z)))
            .collect();
        let top = m_of_row(BASE) + 2.0;
        let put = s.water.far_pour(f, &cols, top, 128.0, false);
        assert!((put - 128.0).abs() < 1e-6, "poured {put}");
        let start = far_total(&s);
        s.run(120);
        assert!(
            s.water.far_out > 10.0,
            "the near water gave {} m³ to the far",
            s.water.far_out
        );
        let fi = usize::from(f.is_b());
        let (_, d) = s.water.far.as_mut().unwrap().faces[fi].cell(2, 0);
        assert!(d > 0.0, "the far cell beside the edge is wet: {d} m");
        let end = far_total(&s);
        assert!(
            (end - start).abs() < 1e-3 * start,
            "{start} m³ then {end} m³"
        );
    }
);

dwell_world::both_faces!(
    fn unloading_a_chunk_column_hands_its_water_to_the_far_cell(f: FaceFrame) {
        let mut s = far_scene(f);
        s.run(1);
        let cols: Vec<(i32, i32)> = (40..48)
            .flat_map(|x| (8..16).map(move |z| (x, z)))
            .collect();
        let top = m_of_row(BASE) + 1.0;
        s.water.far_pour(f, &cols, top, 32.0, false);
        let start = far_total(&s);
        // Unload every chunk of the column x 32..64, z 0..32.
        let mut chunks: Vec<ChunkCoord> = Vec::new();
        for r in -6..=12 {
            let c = chunk_of(32, s.cell(32, r, 0)[1], 0);
            if !chunks.contains(&c) {
                chunks.push(c);
            }
        }
        for c in chunks {
            s.water.unload(c);
        }
        let fi = usize::from(f.is_b());
        let far = s.water.far.as_mut().unwrap();
        let (_, d) = far.faces[fi].cell(1, 0);
        assert!(
            (f64::from(d) * 1024.0 - 32.0).abs() < 1e-3,
            "the far cell took {} m³",
            f64::from(d) * 1024.0
        );
        let end = far_total(&s);
        assert!(
            (end - start).abs() < 1e-6 * start.max(1.0),
            "{start} m³ then {end} m³"
        );
    }
);

dwell_world::both_faces!(
    fn a_reloaded_chunk_column_takes_only_what_the_far_water_gained_meanwhile(f: FaceFrame) {
        let mut s = far_scene(f);
        s.run(1);
        let cols: Vec<(i32, i32)> = (40..48)
            .flat_map(|x| (8..16).map(move |z| (x, z)))
            .collect();
        s.water
            .far_pour(f, &cols, m_of_row(BASE) + 1.0, 32.0, false);
        s.run(30);
        let mut chunks: Vec<ChunkCoord> = Vec::new();
        for r in -6..=12 {
            let c = chunk_of(32, s.cell(32, r, 0)[1], 0);
            if !chunks.contains(&c) {
                chunks.push(c);
            }
        }
        for &c in &chunks {
            s.water.unload(c);
            s.water.mirror.forget(c);
        }
        // While it is unloaded a flood brings the far cell 100 m³ more.
        let fi = usize::from(f.is_b());
        s.water.far.as_mut().unwrap().faces[fi].add_volume(1, 0, 100.0);
        let start = far_total(&s);
        // Reloaded (with the water its blocks were drawn with): only the 100 m³ is poured.
        s.run(2);
        let poured = s.water.far_in;
        assert!(
            poured >= 100.0 - 1e-6,
            "the far water poured {poured} m³ (the flood's 100 at least)"
        );
        let end = far_total(&s);
        // The blocks hold the water as drawn (in fill steps), so the reloaded water is within a
        // few per cent of what was handed back.
        assert!(
            (end - start).abs() < 0.05 * start,
            "{start} m³ then {end} m³"
        );
    }
);

dwell_world::both_faces!(
    fn a_reloaded_far_cell_pours_at_once_to_its_level_and_gives_the_rest_back(f: FaceFrame) {
        // BUGS.md #259 (owner, 2026-12-13: "Ready cells + exact level"): a far cell's water is
        // handed to the near water at once, at its level and no higher; what the ground there has
        // no room for under that level goes back to the far water beside it, not on top.
        let mut s = far_scene(f);
        s.run(1);
        let mut chunks: Vec<ChunkCoord> = Vec::new();
        for r in -6..=12 {
            let c = chunk_of(32, s.cell(32, r, 0)[1], 0);
            if !chunks.contains(&c) {
                chunks.push(c);
            }
        }
        for &c in &chunks {
            s.water.unload(c);
            s.water.mirror.forget(c);
        }
        // Meanwhile a mound fills most of the cell 2 m up (only x 32..40 stays low), and the far
        // cell gains 1000 m³: a metre over its ground, which the low strip can't hold.
        s.fill([40, 0, 0], [63, 3, 31], require("dwell:stone"));
        let fi = usize::from(f.is_b());
        let far = s.water.far.as_mut().unwrap();
        far.faces[fi].add_volume(1, 0, 1000.0);
        let (g, d) = far.faces[fi].cell(1, 0);
        let level = f64::from(g + d);
        let east = far.faces[fi].cell(2, 0).1;
        let start = far_total(&s);
        s.run(1);
        let poured = s.water.far_in;
        assert!(poured > 200.0, "poured at once: {poured} m³");
        let top = (32..40)
            .flat_map(|x| (0..32).map(move |z| (x, z)))
            .filter_map(|(x, z)| s.water.level_at(f, x, z))
            .fold(f64::MIN, f64::max);
        assert!(
            top <= level + 0.02,
            "the near water stands at {top} m, the far level {level} m"
        );
        let far = s.water.far.as_ref().unwrap();
        let back = far.faces[fi].cell_depth(2, 0) - east;
        assert!(
            back > 0.1,
            "the rest went back to the far cell beside it: {back} m"
        );
        let end = far_total(&s);
        assert!(
            (end - start).abs() < 0.02 * start,
            "{start} m³ then {end} m³"
        );
    }
);

dwell_world::both_faces!(
    fn the_far_water_is_saved_with_the_world(f: FaceFrame) {
        let mut s = far_scene(f);
        s.run(1);
        let fi = usize::from(f.is_b());
        s.water.far.as_mut().unwrap().faces[fi].set_depth(5, 3, 0.7);
        s.run(20);
        let bytes = s.water.save(|_| 0);
        let before = s.water.far.as_ref().unwrap().stored();
        assert!(before > 100.0, "far water to save: {before} m³");
        let mut back = far_scene(f);
        back.water.restore(&bytes, |_| 0).expect("the record");
        let after = back.water.far.as_ref().unwrap().stored();
        assert!(
            (after - before).abs() < 1e-6 * before,
            "{before} m³ saved, {after} restored"
        );
        // Without far water the same record still restores its chunks (an older build reads it).
        let mut plain = Scene::new(f);
        assert!(plain.water.restore(&bytes, |_| 0).is_some());
    }
);

dwell_world::both_faces!(
    fn a_spring_in_loaded_world_pours_into_the_near_water(f: FaceFrame) {
        let mut s = far_scene(f);
        s.run(1);
        let floor = m_of_row(BASE) as f32;
        let b = f.is_b();
        s.water
            .far
            .as_mut()
            .unwrap()
            .add_spring(b, 40.5, 8.5, 0.5, floor);
        s.run(60);
        let far = s.water.far.as_ref().unwrap();
        let brought = far.faces[usize::from(b)].brought;
        assert!(
            (brought - 30.0).abs() < 0.5,
            "0.5 m³/s for 60 s: {brought} m³"
        );
        assert!(s.level(40, 8).is_some(), "the spring's column is wet");
        let total = far_total(&s);
        assert!(
            (total - brought).abs() < 1e-3 * brought,
            "{brought} m³ brought, {total} held"
        );
    }
);

dwell_world::both_faces!(
    fn rain_on_loaded_ground_runs_off_into_the_near_water(f: FaceFrame) {
        let mut s = far_scene(f);
        let fi = usize::from(f.is_b());
        {
            let far = s.water.far.as_mut().unwrap();
            let g = &mut far.faces[fi];
            g.weather = Some(crate::farwater::Weather::new(
                Box::new(|_, _, _| 0.036 / 3600.0),
                Box::new(|x, z| {
                    ((-4..8).contains(&x) && (-4..8).contains(&z)).then_some((0.0, 15.0))
                }),
            ));
            g.find_land((-4, -4), (7, 7));
            far.started = true;
        }
        s.run(1);
        s.run(120);
        let w = s.water.far.as_ref().unwrap().faces[fi]
            .weather
            .as_ref()
            .unwrap();
        assert!(
            w.fallen > 0.0 && w.run_off > 0.0,
            "it rained ({} m³) and ran off ({} m³)",
            w.fallen,
            w.run_off
        );
        let near = s.water.free_volume() + s.water.held().1;
        assert!(
            near > 0.0,
            "the loaded ground's run-off is near water: {near} m³"
        );
        // What fell is in the soil, dried, or water (near or far, owed included).
        let owed: f64 = s.water.far_owed.values().map(|o| o.0).sum();
        let held = w.held(1024.0);
        let total = far_total(&s) + owed + held + w.evaporated;
        assert!(
            (total - w.fallen).abs() < 1e-3 * w.fallen,
            "{} m³ fell, {total} accounted",
            w.fallen
        );
    }
);

/// `far_scene` with deep stone (the sill reads each column from 16 m under the far ground): the
/// far cell x 32..64, z 0..32's sill across x after `build` and one tick (the far ground where
/// none is measured), and the far ground.
fn far_ground_after(f: FaceFrame, build: impl FnOnce(&mut Scene)) -> (f32, f32) {
    let mut s = far_scene(f);
    s.fill([-32, -40, -32], [63, -1, 63], require("dwell:stone"));
    s.run(1);
    build(&mut s);
    s.run(1);
    let fi = usize::from(f.is_b());
    let far = &s.water.far.as_ref().unwrap().faces[fi];
    let floor = m_of_row(BASE) as f32;
    let g = far
        .measured()
        .get(&(1, 0))
        .map_or(floor, |m| m[0].max(floor));
    (g, floor)
}

/// A wall of stone at x 40, z `zs`, rows 0..6 (3 m), set as an edit.
fn wall(s: &mut Scene, zs: std::ops::Range<i32>) {
    let cells: Vec<(i32, i32, i32)> = zs.flat_map(|z| (0..6).map(move |r| (40, r, z))).collect();
    s.edit(&cells, require("dwell:stone"));
}

dwell_world::both_faces!(
    fn a_dam_across_a_far_cell_raises_its_ground_to_the_crest(f: FaceFrame) {
        // 0.79 problem 6: a dam built and left didn't hold back the far water.
        let (g, floor) = far_ground_after(f, |s| wall(s, 0..32));
        assert!(
            (g - (floor + 3.0)).abs() < 0.01,
            "the far cell's sill across x is {g} m, the dam's crest {} m",
            floor + 3.0
        );
    }
);

dwell_world::both_faces!(
    fn a_wall_with_a_gap_or_a_bridge_leaves_the_far_ground(f: FaceFrame) {
        let (g, floor) = far_ground_after(f, |s| wall(s, 0..28));
        assert!(
            (g - floor).abs() < 0.01,
            "a gap: the ground {g} m, not {floor} m"
        );
        // A deck at rows 4..6 spanning the cell west to east, open under it.
        let (g, floor) = far_ground_after(f, |s| {
            let cells: Vec<(i32, i32, i32)> = (32..64)
                .flat_map(|x| (4..6).flat_map(move |r| (0..32).map(move |z| (x, r, z))))
                .collect();
            s.edit(&cells, require("dwell:stone"));
        });
        assert!(
            (g - floor).abs() < 0.01,
            "a bridge: the ground {g} m, not {floor} m"
        );
    }
);

dwell_world::both_faces!(
    fn a_dam_taken_down_gives_the_far_cell_its_ground_back(f: FaceFrame) {
        let (g, floor) = far_ground_after(f, |s| {
            wall(s, 0..32);
            s.run(1);
            let cells: Vec<(i32, i32, i32)> = (0..32)
                .flat_map(|z| (0..6).map(move |r| (40, r, z)))
                .collect();
            s.edit(&cells, M.air);
        });
        assert!((g - floor).abs() < 0.01, "the ground {g} m, not {floor} m");
    }
);

/// A measurement, not a check (run by hand with `--ignored --nocapture`): a walled stone basin
/// (56 × 56 m, 6 m walls) filled by a 2 m³/s inflow at its middle, as the 0.79 spring pond was;
/// every 10 s of water the spread of the wet columns' levels and how many neighbours differ by
/// more than 0.25 m and 0.75 m (a drawn fall).
// face-a-only: a measurement on one face.
#[test]
#[ignore]
fn measure_a_fed_ponds_levels_over_time() {
    let f = FaceFrame::A;
    let mut s = Scene::new(f);
    let stone = require("dwell:stone");
    s.fill([-21, 0, -21], [37, 12, -21], stone);
    s.fill([-21, 0, 37], [37, 12, 37], stone);
    s.fill([-21, 0, -21], [-21, 12, 37], stone);
    s.fill([37, 0, -21], [37, 12, 37], stone);
    let walls: i32 = std::env::var("WALLS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12);
    if walls > 12 {
        s.fill([-21, 13, -21], [37, walls, -21], stone);
        s.fill([-21, 13, 37], [37, walls, 37], stone);
        s.fill([-21, 13, -21], [-21, walls, 37], stone);
        s.fill([37, 13, -21], [37, walls, 37], stone);
    }
    if std::env::var("TREES").is_ok() {
        let log = require("dwell:log");
        let leaves = require("dwell:leaves");
        for &(tx, tz) in &[(0, 0), (20, 4), (6, 24), (26, 26)] {
            s.fill([tx - 2, 8, tz - 2], [tx + 2, 14, tz + 2], leaves);
            s.fill([tx, 0, tz], [tx, 16, tz], log);
        }
    }
    s.run(1);
    let rate: f64 = std::env::var("RATE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0);
    let dt: f64 = std::env::var("DT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.1);
    s.water.set_sources(vec![Source {
        f,
        at: [8.0, 8.0],
        top_m: m_of_row(BASE + 8),
        radius: 1.0,
        rate: Some(rate),
    }]);
    let ticks = (10.0 / dt).round() as usize;
    for k in 1..=60 {
        for _ in 0..ticks {
            s.water.tick(&mut s.world, &[], dt);
        }
        let mut lv = std::collections::HashMap::new();
        for x in -20..37 {
            for z in -20..37 {
                if let Some(l) = s.level(x, z) {
                    lv.insert((x, z), l);
                }
            }
        }
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        let (mut d25, mut d75, mut dmax) = (0, 0, 0.0f64);
        for (&(x, z), &l) in &lv {
            lo = lo.min(l);
            hi = hi.max(l);
            for (dx, dz) in [(1, 0), (0, 1)] {
                if let Some(&m) = lv.get(&(x + dx, z + dz)) {
                    let d = (l - m).abs();
                    dmax = dmax.max(d);
                    d25 += usize::from(d > 0.25);
                    d75 += usize::from(d > 0.75);
                }
            }
        }
        // The drawn water: each column's top water block and its fill.
        let mut bl = std::collections::HashMap::new();
        for x in -20..37 {
            for z in -20..37 {
                for r in (-2..walls + 2).rev() {
                    let m = s.get(x, r, z);
                    if dwell_blocks::try_info(m).is_some_and(|i| i.fluid.is_some()) {
                        let fill = dwell_blocks::try_info(m)
                            .map_or(1.0, |i| f64::from(i.fill))
                            .clamp(0.0, 1.0);
                        let fill = if fill <= 0.0 { 1.0 } else { fill };
                        bl.insert((x, z), (f64::from(r) + fill) * dwell_world::CELL_H);
                        break;
                    }
                }
            }
        }
        let (mut b25, mut b75, mut bmax) = (0, 0, 0.0f64);
        for (&(x, z), &l) in &bl {
            for (dx, dz) in [(1, 0), (0, 1)] {
                if let Some(&m) = bl.get(&(x + dx, z + dz)) {
                    let d = (l - m).abs();
                    bmax = bmax.max(d);
                    b25 += usize::from(d > 0.25);
                    b75 += usize::from(d > 0.75);
                }
            }
        }
        if k % 3 == 0 {
            println!(
                "{:>4} s: {} wet, levels {:.2}..{:.2} m, neighbours > 0.25 m: {d25}, > 0.75 m: {d75}, most {dmax:.2} m; blocks: {} cols, > 0.25 m: {b25}, > 0.75 m: {b75}, most {bmax:.2} m",
                k * 10,
                lv.len(),
                lo,
                hi,
                bl.len()
            );
        }
    }
}

dwell_world::both_faces!(
    fn ground_over_the_far_level_is_ready_unloaded_above(f: FaceFrame) {
        // BUGS.md #259: in the browser a far pond never came: a corner of its cell lay on the
        // slope above the pond's level, the chunk over that ground wasn't loaded, and the check
        // asked for the ground's top there (a floor under the level it never found).
        use super::cells::{Cells, ChunkCells, OPEN, SOLID};
        let row = 40;
        let level = m_of_row(row) + 0.25;
        // Solid round the level's row, nothing loaded above it.
        let mut solid = Cells::default();
        let at = chunk_of(0, f.row(row), 0);
        solid.insert(at, ChunkCells::Uniform(SOLID));
        assert!(
            super::far_column_ready(&solid, f, 3, 3, level),
            "ground over the level"
        );
        // Open at the level and nothing loaded under it: waits.
        let mut open = Cells::default();
        open.insert(at, ChunkCells::Uniform(OPEN));
        let floor_chunk = chunk_of(0, f.row(row - 64), 0);
        assert!(floor_chunk != at);
        assert!(
            !super::far_column_ready(&open, f, 3, 3, level),
            "no floor known yet"
        );
        // Not loaded at the level: waits.
        assert!(!super::far_column_ready(&Cells::default(), f, 3, 3, level));
    }
);

/// A trace (by hand: `--ignored --nocapture`): the lake cut into a pit, the water's total and
/// the two levels every 10 s, to find where the Riemann law (ADR 0081) loses water.
// face-a-only: a trace on one face.
#[test]
#[ignore]
fn trace_lake_into_pit() {
    let f = FaceFrame::A;
    let mut s = Scene::new(f);
    s.basin(0, 7, 0, 7, 3);
    let stone = require("dwell:stone");
    s.fill([10, -3, 0], [17, -1, 7], M.air);
    for r in -3..=4 {
        for z in -1..=8 {
            s.set(18, r, z, stone);
        }
        for x in 9..=18 {
            s.set(x, r, -1, stone);
            s.set(x, r, 8, stone);
        }
    }
    s.run(5);
    let total = |s: &Scene| s.water.free_volume() + s.water.held().1;
    println!(
        "start: {:.2} m³ (free {:.2})",
        total(&s),
        s.water.free_volume()
    );
    for x in [8, 9] {
        let cut: Vec<(i32, i32, i32)> = (2..=5)
            .flat_map(|z| (0..=4).map(move |r| (x, r, z)))
            .collect();
        s.edit(&cut, M.air);
    }
    for k in 0..12 {
        s.run(if k == 0 { 1 } else { 10 });
        println!(
            "{:>4} s: total {:.2} m³ (free {:.2}, held {:.2}), lake {:?}, cut {:?}, pit {:?}",
            if k == 0 { 1 } else { 1 + 10 * k },
            total(&s),
            s.water.free_volume(),
            s.water.held().1,
            s.level(3, 3),
            s.level(9, 3),
            s.level(14, 3)
        );
        let row: Vec<String> = (0..18)
            .map(|x| s.level(x, 3).map_or(" -".into(), |l| format!("{l:.2}")))
            .collect();
        println!("      z 3, x 0..17: {}", row.join(" "));
        let mut sums = std::collections::BTreeMap::new();
        for x in -30..60 {
            for z in -30..40 {
                if let Some((_, d)) = s.water.column_at(f, x, z) {
                    let region = if (0..8).contains(&x) && (0..8).contains(&z) {
                        "lake"
                    } else if (8..10).contains(&x) && (0..8).contains(&z) {
                        "cut"
                    } else if (10..18).contains(&x) && (0..8).contains(&z) {
                        "pit"
                    } else {
                        "elsewhere"
                    };
                    *sums.entry(region).or_insert(0.0f64) += f64::from(d);
                }
            }
        }
        println!("      m³ by region: {sums:?}");
        let col: Vec<String> = (0..8)
            .map(|z| s.level(14, z).map_or(" -".into(), |l| format!("{l:.2}")))
            .collect();
        println!("      x 14, z 0..7: {}", col.join(" "));
        println!(
            "      pit column (14, 3): {:?}, base {}",
            s.water.column_at(f, 14, 3),
            m_of_row(f.row(f.row(BASE)))
        );
    }
}

dwell_world::both_faces!(
    fn the_water_s_momentum_is_saved_with_the_world(f: FaceFrame) {
        // ADR 0081 stage 4 (owner, 2026-12-15: "Yes save momentum"): a world saved mid-flow opens
        // with its water still moving, not from rest.
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        s.run(2);
        let cut: Vec<(i32, i32, i32)> = (2..=5)
            .flat_map(|z| (0..=4).map(move |r| (8, r, z)))
            .collect();
        s.edit(&cut, M.air);
        s.run(3);
        let moving = |w: &Water| -> f32 {
            (0..8)
                .flat_map(|x| (0..8).map(move |z| (x, z)))
                .filter_map(|(x, z)| w.find(f, x, z))
                .map(|(c, l)| w.chunks[c].w.hu[l].abs() + w.chunks[c].w.hv[l].abs())
                .sum()
        };
        let before = moving(&s.water);
        assert!(before > 0.1, "the lake drains: momentum {before}");
        let bytes = s.water.save(|_| 0);
        let mut back = Scene::new(f);
        back.basin(0, 7, 0, 7, 3);
        back.edit(&cut, M.air);
        back.water.restore(&bytes, |_| 0).expect("the record");
        let after = moving(&back.water);
        assert!(
            (after - before).abs() < 1e-3 * before,
            "saved {before}, restored {after}"
        );
    }
);

dwell_world::both_faces!(
    fn rain_soaks_into_sand_and_stands_on_stone(f: FaceFrame) {
        // GROUND_WATER.md (owner, 2026-12-15: "Real rain at a certain rate, soaks in, and at a
        // certain rate or ground capacity begins to flow over, not flood"): 10 mm of rain over the
        // far cell x 0..32 (sand: holds 25 mm) and x 32..64 (stone: none).
        let mut s = far_scene(f);
        s.fill([0, -1, 0], [31, -1, 31], require("dwell:sand"));
        s.run(1);
        let ground = m_of_row(BASE) as f32;
        let b = f.is_b();
        s.water.rain_on(b, 0, 0, 0.010 * 1024.0, ground);
        s.water.rain_on(b, 1, 0, 0.010 * 1024.0, ground);
        let soil = |s: &Scene, x: i32, z: i32| {
            let (c, l) = s.water.find(f, x, z).expect("a column");
            s.water.chunks[c].soil[l]
        };
        let depth = |s: &Scene, x: i32, z: i32| s.water.column_at(f, x, z).map_or(0.0, |c| c.1);
        assert!(
            (soil(&s, 10, 10) - 0.010).abs() < 1e-5,
            "the sand took it all: {}",
            soil(&s, 10, 10)
        );
        assert!(depth(&s, 10, 10) < 1e-6, "none stands on the sand");
        assert!(soil(&s, 40, 10) == 0.0, "the stone took none");
        // on the stone it stands (or, its chunk asleep, is owed to it: rain doesn't wake still water)
        let stood = s.water.free_volume();
        assert!(
            (stood - 10.24).abs() < 0.05,
            "the stone's 10 mm stands: {stood} m³"
        );
        let _ = depth;
        // water standing on the sand soaks in at its permeability (120 mm an hour) while it has room
        let cols: Vec<(i32, i32)> = (4..12).flat_map(|x| (4..12).map(move |z| (x, z))).collect();
        let put = s
            .water
            .far_pour(f, &cols, m_of_row(BASE) + 1.0, 0.64, false);
        assert!(put > 0.6, "poured {put}");
        let before = s.water.free_volume() + s.water.soaked;
        s.run(60);
        let soaked = s.water.soaked;
        // 64 m² × 120 mm/h × 60 s at most (the sand had 15 mm of room left)
        assert!(
            soaked > 0.05 && soaked <= 64.0 * 0.12 / 3600.0 * 61.0,
            "soaked {soaked} m³"
        );
        let after = s.water.free_volume() + s.water.soaked;
        assert!(
            (after - before).abs() < 1e-3 * before.max(1.0),
            "{before} m³ then {after}"
        );
    }
);

/// Debug water's boxes' volume (each box's depth over its area) and the free water's, within the view.
fn debug_volume(v: &dwell_protocol::WaterDebug) -> f64 {
    v.boxes
        .iter()
        .filter(|b| b.flags & dwell_protocol::WATER_DEBUG_FAR == 0)
        .map(|b| f64::from(b.depth) * f64::from(b.size) * f64::from(b.size))
        .sum()
}

dwell_world::both_faces!(
    fn debug_water_shows_every_columns_water_alone_near_and_merged_further(f: FaceFrame) {
        // docs/WATER_DEBUG.md (owner, 2026-12-18: "always shows where it actually is, at what
        // volume ... in a given column or at lower LODs multiple columns")
        let mut s = Scene::new(f);
        s.basin(0, 7, 0, 7, 3);
        s.run(2);
        let free = s.water.free_volume() + s.water.held().1;
        assert!(free > 1.0, "a basin of water: {free} m³");
        for (at, sizes) in [
            ((4.0, 4.0), [1u8].as_slice()),
            ((-40.0, 4.0), &[4]),
            ((-150.0, 4.0), &[16]),
        ] {
            let v = s.water.debug_view(f.is_b(), at.0, at.1);
            let got = debug_volume(&v);
            assert!(
                (got - free).abs() < 1e-3 * free,
                "from {at:?}: the boxes hold {got} m³ of {free}"
            );
            assert!(
                v.boxes.iter().all(|b| sizes.contains(&b.size)),
                "from {at:?}: sizes {:?}",
                v.boxes
                    .iter()
                    .map(|b| b.size)
                    .collect::<std::collections::BTreeSet<_>>()
            );
            // each box stands on the basin's floor (face-local)
            let floor = m_of_row(BASE) as f32;
            for b in &v.boxes {
                assert!(
                    (b.floor - floor).abs() < 0.01,
                    "floor {} vs {floor}",
                    b.floor
                );
            }
        }
        assert!(
            s.water.debug_view(f.is_b(), 400.0, 4.0).boxes.is_empty(),
            "none past coarseM"
        );
    }
);

dwell_world::both_faces!(
    fn debug_water_shows_rain_a_sleeping_chunk_owes_and_what_fell(f: FaceFrame) {
        // BUGS.md #265's repro: rain on a sleeping chunk is owed, not on its columns; debug water
        // shows it, and the rain's totals count what fell, soaked and stood.
        let mut s = far_scene(f);
        s.fill([0, -1, 0], [31, -1, 31], require("dwell:dirt"));
        s.run(1);
        let ground = m_of_row(BASE) as f32;
        let b = f.is_b();
        // 10 mm on the dirt (its soil holds 40 mm: all soaks in), then the soil filled and 10 mm more
        s.water.rain_on(b, 0, 0, 0.010 * 1024.0, ground);
        s.run(2);
        for k in s.water.chunks.iter_mut() {
            k.soil.fill(0.04);
        }
        s.water.rain_on(b, 0, 0, 0.010 * 1024.0, ground);
        s.run(2);
        let v = s.water.debug_view(b, 16.0, 16.0);
        let owed: f32 = v.owed.iter().map(|o| o.owed).sum();
        let stood = debug_volume(&v) as f32 + owed;
        assert!(
            (stood - 10.24).abs() < 0.1,
            "the second 10 mm stands or is owed: boxes and owed {stood} m³ ({owed} owed)"
        );
        let t = v.totals;
        assert!((t.fallen - 20.48).abs() < 0.05, "fell {}", t.fallen);
        assert!((t.soaked - 10.24).abs() < 0.05, "soaked {}", t.soaked);
        assert!((t.run_off - 10.24).abs() < 0.05, "stood {}", t.run_off);
        // the dirt's soil shows full
        assert!(
            v.boxes.iter().any(|b| b.soil == 255),
            "a full soil column shows"
        );
    }
);
