//! The water behaviour suite (docs/WATER_BEHAVIOUR_SUITE.md; owner, 2026-12-18: "get how it should
//! behave nailed down with dump tests, flow tests, multilayer flow tests (aquaduct over river),
//! absorption into the ground, flowing etc"). Each scenario in `shared/water/scenarios/` is a scene
//! (THEATER_MODE.md §6.3) with an `expect` block.
//!
//! **The water alone** (owner: "No need to run/test parts of the game that aren't being tested"; "Any
//! test that takes over 1 minute is not ideal. 2 minutes max"): each scenario is built into a small
//! flat world of its own (only the chunks it touches) and run on the [`Water`] directly, in water
//! ticks of `TICK_S`: no server, players, physics or networking. Pours are springs switched on and
//! off; the walk-away and back (`handover`) is the water told the scenario's chunks are unloaded and
//! then loaded again, as when every player leaves and one returns (the owner: "You can teleport and
//! back if that's more efficient").
//!
//! It prints one table, scenario × check, with what was measured and how long each scenario took,
//! and saves it to `target/water-behaviour/` (the owner: "Record test runs and share here"). Today's
//! water is judged by what water should do ("anything in water currently is up for debate and
//! rework"), so a failing check reports and doesn't fail the run; `DWELL_WATER_STRICT=1` makes every
//! check binding. `DWELL_WATER_ONLY=a,b` runs the scenarios whose names hold one of those.

use std::collections::HashSet as StdHashSet;
use std::fmt::Write as _;

use dwell_sim::scene::{Action, Scene, WaterClock};
use dwell_sim::water::{Region, Source, Water};
use dwell_world::{ChunkCoord, VoxelWorld, flat_generator, hash::HashSet};
use serde_json::Value;

/// A water tick (water s).
const TICK_S: f64 = 0.25;
/// The longest a scenario may take (s of wall clock; the owner's maximum).
const MAX_WALL_S: f64 = 120.0;

fn scenarios() -> Vec<Scene> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../shared/water/scenarios");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("shared/water/scenarios")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("readable");
            Scene::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        })
        .collect()
}

struct Outcome {
    label: String,
    pass: bool,
    got: String,
}

fn range(v: &Value) -> (f64, f64) {
    let a = v.as_array().expect("[lo, hi]");
    (a[0].as_f64().unwrap(), a[1].as_f64().unwrap())
}

/// One scenario's world and water.
struct Run<'a> {
    s: &'a Scene,
    world: VoxelWorld,
    water: Water,
    /// Water s per scene s (72 on the game clock: a play second is 72 water s).
    speed: f64,
    /// Water time (s).
    t: f64,
    /// Each pour: (start, end) water s and its spring.
    pours: Vec<(f64, f64, Source)>,
    sinks: Vec<Source>,
    on: Vec<bool>,
    start: f64,
    worst_balance: f64,
}

impl<'a> Run<'a> {
    fn new(s: &'a Scene) -> Self {
        let mut world = VoxelWorld::new(flat_generator(), None);
        let plan = s.cells(|[x, y, z]| world.get_voxel(x, y, z));
        for (c, m) in plan.cells {
            world.set_voxel(c[0], c[1], c[2], m);
        }
        let speed = match s.water_clock {
            WaterClock::Real => 1.0,
            WaterClock::Game => 86_400.0 / dwell_look::daynight::DAY_NIGHT.day_length_s(),
        };
        let pours = s
            .events
            .iter()
            .filter_map(|e| match &e.action {
                Action::Pour(p) => {
                    let (x, z) = s.axis_xz(p.at[0], p.at[2]);
                    let t0 = e.at_s * speed;
                    Some((
                        t0,
                        t0 + p.for_s,
                        Source {
                            f: s.frame,
                            at: [x, z],
                            top_m: p.at[1],
                            radius: p.radius_m,
                            rate: Some(p.rate_m3s),
                        },
                    ))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let on = vec![false; pours.len()];
        let mut run = Self {
            s,
            world,
            water: Water::new(),
            speed,
            t: 0.0,
            sinks: s
                .sources()
                .into_iter()
                .filter(|x| x.rate.is_none())
                .collect(),
            pours,
            on,
            start: 0.0,
            worst_balance: 0.0,
        };
        run.water.set_sources(run.sinks.clone());
        run.water.tick(&mut run.world, &[], TICK_S);
        run.start = run.balance();
        run
    }

    /// Everything the water holds or has given away, net of what was poured (m³): constant if no
    /// water is lost or made.
    fn balance(&self) -> f64 {
        let w = &self.water;
        w.free_volume()
            + w.held().1
            + w.soil_volume()
            + w.far.as_ref().map_or(0.0, |x| x.stored())
            + w.evaporated
            + w.sunk
            - w.poured
    }

    /// Runs the water to scene time `t` (s).
    fn run_to(&mut self, t: f64) {
        let end = t * self.speed;
        while self.t + TICK_S / 2.0 < end {
            let on: Vec<bool> = self
                .pours
                .iter()
                .map(|&(a, b, _)| self.t >= a && self.t < b)
                .collect();
            if on != self.on {
                let mut src = self.sinks.clone();
                src.extend(
                    self.pours
                        .iter()
                        .zip(&on)
                        .filter(|(_, o)| **o)
                        .map(|(p, _)| p.2),
                );
                self.water.set_sources(src);
                self.on = on;
            }
            self.water.tick(&mut self.world, &[], TICK_S);
            self.t += TICK_S;
            let off = (self.balance() - self.start).abs();
            self.worst_balance = self.worst_balance.max(off);
        }
    }

    fn region(&self, r: &Value, min_depth: f32) -> Region {
        let p = |k: &str| {
            let a = r[k].as_array().expect("region from/to");
            (a[0].as_f64().unwrap(), a[1].as_f64().unwrap())
        };
        let (a, b) = (p("from"), p("to"));
        let (x0, z0) = self.s.axis_xz(a.0, a.1);
        let (x1, z1) = self.s.axis_xz(b.0, b.1);
        let lo = [x0.min(x1).round() as i32, z0.min(z1).round() as i32];
        let hi = [x0.max(x1).round() as i32, z0.max(z1).round() as i32];
        self.water.region(self.s.frame, lo, hi, min_depth)
    }

    fn check(&self, c: &Value) -> (bool, String) {
        let min_depth = c["minDepthM"].as_f64().unwrap_or(0.001) as f32;
        let g = self.region(&c["region"], min_depth);
        let n = f64::from(g.columns.max(1));
        match c["check"].as_str().unwrap_or("?") {
            "level" => {
                let band = c["bandM"].as_f64().unwrap_or(0.01);
                let spread = if g.wet == 0 {
                    f64::INFINITY
                } else {
                    g.hi - g.lo
                };
                (
                    spread <= band,
                    format!("surface spread {spread:.4} m over {} wet", g.wet),
                )
            }
            "asleep" => (!g.awake && g.columns > 0, format!("awake: {}", g.awake)),
            "dry" => (
                g.wet == 0,
                format!("{} wet columns, {:.4} m³", g.wet, g.water),
            ),
            "at" => {
                if let Some(v) = c.get("waterM3") {
                    let (lo, hi) = range(v);
                    (g.water >= lo && g.water <= hi, format!("{:.4} m³", g.water))
                } else {
                    let (lo, hi) = range(&c["depthM"]);
                    let d = g.water / n;
                    (
                        d >= lo && d <= hi,
                        format!("mean depth {d:.4} m over {} cols", g.columns),
                    )
                }
            }
            "soil" => {
                let (lo, hi) = range(&c["mm"]);
                let mm = g.soil / n * 1000.0;
                (mm >= lo && mm <= hi, format!("mean soil {mm:.2} mm"))
            }
            "speed" => {
                let (lo, hi) = range(&c["ms"]);
                (
                    g.speed >= lo && g.speed <= hi,
                    format!("fastest {:.3} m/s", g.speed),
                )
            }
            other => (false, format!("unknown check {other:?}")),
        }
    }

    /// The chunks the scenario's columns lie in (every row the world holds there).
    fn chunks(&self) -> HashSet<ChunkCoord> {
        let ([x0, z0], [x1, z1]) = self.s.columns();
        let cs = dwell_world::CHUNK_SIZE;
        self.world
            .chunks()
            .map(|(&c, _)| c)
            .filter(|c| {
                let (cx, cz) = (c.x * cs, c.z * cs);
                cx + cs > x0 && cx < x1 && cz + cs > z0 && cz < z1
            })
            .collect()
    }
}

fn label(c: &Value, t: f64) -> String {
    c["label"].as_str().map_or_else(
        || format!("{} @{t}s", c["check"].as_str().unwrap_or("?")),
        str::to_string,
    )
}

fn run_scenario(s: &Scene) -> Vec<Outcome> {
    let expect = s.expect.as_ref().expect("the scenario's expect block");
    let run_s = expect["runS"].as_f64().expect("expect.runS");
    let checks: Vec<Value> = expect["checks"].as_array().cloned().unwrap_or_default();
    let when = |c: &Value| c["atS"].as_f64().or(c["byS"].as_f64());
    let mut times: Vec<f64> = checks.iter().filter_map(when).collect();
    times.push(run_s);
    times.sort_by(f64::total_cmp);
    times.dedup();
    let mut run = Run::new(s);
    let mut out = Vec::new();
    let tol = checks
        .iter()
        .find(|c| c["check"] == "conserved")
        .and_then(|c| c["tolM3"].as_f64());
    for &t in &times {
        run.run_to(t);
        for c in checks
            .iter()
            .filter(|c| c["check"] != "conserved" && when(c) == Some(t))
        {
            let (pass, got) = run.check(c);
            out.push(Outcome {
                label: label(c, t),
                pass,
                got,
            });
        }
    }
    if let Some(tol) = tol {
        out.push(Outcome {
            label: format!("conserved to {run_s}s"),
            pass: run.worst_balance <= tol,
            got: format!("worst imbalance {:.6} m³", run.worst_balance),
        });
    }
    // The walk-away and back (owner, Q4: "Near + handover").
    let away_s = expect["handover"]["awayS"].as_f64().unwrap_or(20.0);
    let back_s = expect["handover"]["backS"].as_f64().unwrap_or(10.0);
    let before = run.balance();
    run.water.away = run.chunks();
    let n_away = run.water.away.len();
    run.run_to(run_s + away_s);
    run.water.away = HashSet::default();
    run.run_to(run_s + away_s + back_s);
    let lost = run.balance() - before;
    out.push(Outcome {
        label: format!("handover: nothing lost or made ({n_away} chunks)"),
        pass: lost.abs() <= tol.unwrap_or(1e-3).max(1e-3),
        got: format!("{lost:+.4} m³ across the walk-away"),
    });
    let w = &run.water;
    out.push(Outcome {
        label: "totals (info)".into(),
        pass: true,
        got: format!(
            "poured {:.3}, sunk {:.3}, standing {:.3}, held {:.3}, soil {:.3}, evaporated {:.3} m³; {} chunks awake",
            w.poured,
            w.sunk,
            w.free_volume(),
            w.held().1,
            w.soil_volume(),
            w.evaporated,
            w.awake_chunks()
        ),
    });
    for c in checks.iter().filter(|c| {
        when(c) == Some(run_s)
            && ["at", "level", "dry", "soil"].contains(&c["check"].as_str().unwrap_or(""))
    }) {
        let (pass, got) = run.check(c);
        out.push(Outcome {
            label: format!("handover: {}", label(c, run_s)),
            pass,
            got,
        });
    }
    out
}

#[test]
fn water_behaviour_suite() {
    // face-a-only: the scenarios are face A's (their `face`); the water's laws on both faces are
    // water::tests'.
    let only: Vec<String> = std::env::var("DWELL_WATER_ONLY")
        .map(|v| v.split(',').map(str::to_string).collect())
        .unwrap_or_default();
    let strict = std::env::var("DWELL_WATER_STRICT").is_ok_and(|v| v == "1");
    let (mut failed, mut total) = (0, 0);
    let mut slow: Vec<String> = Vec::new();
    let mut table = String::new();
    let t_all = std::time::Instant::now();
    for s in scenarios() {
        if !only.is_empty() && !only.iter().any(|o| s.name.contains(o.as_str())) {
            continue;
        }
        let t0 = std::time::Instant::now();
        let outcomes = run_scenario(&s);
        let wall = t0.elapsed().as_secs_f64();
        if wall > MAX_WALL_S {
            slow.push(format!("{} {wall:.1} s", s.name));
        }
        let pass = outcomes.iter().filter(|o| o.pass).count();
        let _ = writeln!(
            table,
            "\n{} — {pass}/{} pass, {wall:.1} s",
            s.name,
            outcomes.len()
        );
        for o in outcomes {
            total += 1;
            failed += usize::from(!o.pass);
            let _ = writeln!(
                table,
                "  {} {:<48} {}",
                if o.pass { "PASS" } else { "FAIL" },
                o.label,
                o.got
            );
        }
    }
    let _ = writeln!(
        table,
        "\n{} of {total} checks pass; {:.1} s in all",
        total - failed,
        t_all.elapsed().as_secs_f64()
    );
    eprintln!("{table}");
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/water-behaviour");
    let _ = std::fs::create_dir_all(dir);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let _ = std::fs::write(format!("{dir}/run-{stamp}.txt"), &table);
    let _ = std::fs::write(format!("{dir}/latest.txt"), &table);
    assert!(slow.is_empty(), "scenarios over {MAX_WALL_S} s: {slow:?}");
    if strict {
        assert_eq!(failed, 0, "{failed} checks fail (DWELL_WATER_STRICT=1)");
    }
    let _: StdHashSet<u8> = StdHashSet::new();
}
