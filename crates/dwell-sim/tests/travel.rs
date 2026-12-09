//! Flying to the moon (MOON_WORLD.md §7, M-7), natively: a flier waiting in the moon's path (it
//! moves faster than flight's top speed) is captured, lands on each of the moon's faces, jumps
//! under its ⅙ g, and flies out again until released home. At capture and
//! release the world position doesn't jump (≤ 1 cm), nor the world velocity.

use std::sync::Arc;

use dwell_look::celestial::Celestial;
use dwell_look::daynight::DAY_NIGHT;
use dwell_physics::DVec3;
use dwell_physics::config::PlayerControllerConfig;
use dwell_physics::controller::Input;
use dwell_sim::travel::{GRID_CENTRE, GridSpace, Transfer, Travel, Traveller, grid_generator};
use dwell_world::{ChunkGenerator, FaceFrame, MIDPLANE_M};
use dwell_worldgen::grids::{CrateredTerrain, grid, travel};

const DT: f64 = 1.0 / 60.0;
const SEED: u64 = 7;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn len(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn travel_world() -> Travel {
    let home = grid("dwell:home").unwrap();
    let moon = grid("dwell:moon").unwrap();
    // Home's terrain doesn't matter here: the flight starts in the air over it.
    let air: ChunkGenerator = Arc::new(|_, _| {});
    let (moon_gen, moon_air) = grid_generator(moon, SEED).unwrap();
    Travel {
        spaces: vec![
            GridSpace::new(home, 25_000.0, air, Some(Arc::new(|_| true))),
            GridSpace::new(moon, moon.radius_m.unwrap(), moon_gen, Some(moon_air)),
        ],
        celestial: Celestial::new(DAY_NIGHT, None),
        rules: travel(),
    }
}

/// A clock time with the moon high over face A (so the flight goes up and out).
fn moon_high(c: &Celestial) -> f64 {
    (0..2000)
        .map(|i| f64::from(i) * 7.0)
        .find(|&t| c.moon_direction(t)[1] > 0.8)
        .expect("the moon rises")
}

/// Fly input steering toward a target in the current space's local frame.
fn steer(face: FaceFrame, from: V3, to: V3) -> Input {
    let d = face.vector(sub(to, from));
    let h = d[0].hypot(d[2]);
    let yaw = d[0].atan2(d[2]).to_degrees() as f32;
    // The slider's level slows the flight near the target (about its distance a second).
    let dist = len(d);
    let level = (2.0 * (dist / 20.0).max(1.0).log2()).clamp(0.0, 11.0) as u8;
    Input {
        move_y: if h > 0.4 * d[1].abs() && h > 3.0 {
            1.0
        } else {
            0.0
        },
        look_yaw: yaw,
        // Climb or sink whenever off the target's height (a level flight low over the ground
        // would run into a crater's rim).
        jump: d[1] > 1.5,
        crouch: d[1] < -1.5,
        run: true,
        fly: true,
        fly_speed: level,
        ..Input::default()
    }
}

struct Flight {
    tr: Travel,
    p: Traveller,
    t: f64,
    transfers: Vec<Transfer>,
    /// The world position each tick.
    path: Vec<V3>,
}

impl Flight {
    /// A flight starting at a home-space point (given the travel world and the clock).
    fn at(start: impl Fn(&Travel, f64) -> V3) -> Self {
        let mut tr = travel_world();
        let t = moon_high(&tr.celestial);
        let p = start(&tr, t);
        let s = &mut tr.spaces[0];
        let h = s.players.spawn(
            &mut s.physics,
            PlayerControllerConfig::default(),
            DVec3::new(p[0], p[1], p[2]),
            0.0,
        );
        Self {
            tr,
            p: Traveller { grid: 0, handle: h },
            t,
            transfers: Vec::new(),
            path: Vec::new(),
        }
    }

    fn face(&self) -> FaceFrame {
        self.tr.spaces[self.p.grid]
            .players
            .controller(self.p.handle)
            .face
    }
    fn local(&self) -> V3 {
        self.tr.local(self.p).0
    }

    fn tick(&mut self, input: Input) {
        if let Some(x) = self.tr.update(&mut self.p, self.t) {
            eprintln!(
                "transfer {}→{} at {:.1} s: now {:?}",
                x.from,
                x.to,
                self.t,
                self.local()
            );
            self.transfers.push(x);
        }
        let s = &mut self.tr.spaces[self.p.grid];
        s.players.set_input(self.p.handle, input);
        s.step(DT);
        self.t += DT;
        self.path.push(self.tr.world(self.p, self.t).0);
    }

    /// Flies toward a grid-local target of `grid` (the current space's) until within `m`.
    fn fly_to(&mut self, grid: usize, target: impl Fn(&Travel, f64) -> V3, m: f64, max_s: f64) {
        let start = self.t;
        loop {
            let goal = target(&self.tr, self.t);
            let here = if self.p.grid == grid {
                self.local()
            } else {
                // Not in that space yet: steer at the target's world point from this space.
                let w = self.tr.frame(grid, self.t).to_world(goal);
                let f = self.tr.frame(self.p.grid, self.t);
                let goal_here = f.to_grid(w);
                let here = self.local();
                self.tick(steer(self.face(), here, goal_here));
                assert!(self.t - start < max_s, "no arrival in {max_s} s");
                continue;
            };
            if len(sub(goal, here)) < m {
                return;
            }
            self.tick(steer(self.face(), here, goal));
            assert!(
                self.t - start < max_s,
                "no arrival in {max_s} s, {} m left",
                len(sub(goal, here))
            );
        }
    }

    /// Hovers two seconds (flight's drag stops the body), then lets go until standing.
    fn land(&mut self) {
        for _ in 0..120 {
            self.tick(Input {
                fly: true,
                ..Input::default()
            });
        }
        for _ in 0..(60 * 120) {
            self.tick(Input::default());
            if self.tr.spaces[self.p.grid]
                .players
                .controller(self.p.handle)
                .ground
                .grounded
            {
                return;
            }
        }
        panic!(
            "never landed: {:?} on {:?}, v {:?}",
            self.local(),
            self.face(),
            self.tr.local(self.p).1
        );
    }

    /// One jump's rise (m, along the face's up).
    fn jump(&mut self) -> f64 {
        for _ in 0..30 {
            self.tick(Input::default());
        }
        let face = self.face();
        let ground = face.y(self.local()[1]);
        let mut peak = ground;
        for i in 0..(60 * 15) {
            self.tick(Input {
                jump: i < 3,
                ..Input::default()
            });
            peak = peak.max(face.y(self.local()[1]));
        }
        peak - ground
    }

    /// No jump at any transfer: the world position kept (≤ 1 cm) and the world velocity (≤ 1 cm/s)
    /// at the switch's instant. From then on flight steers relative to the new grid (its wish is a
    /// speed in that grid), which turns the path over the next ticks as a change of heading does.
    fn check_transfers(&self) {
        for x in &self.transfers {
            let d = len(sub(x.world_after, x.world_before));
            assert!(d <= 0.01, "transfer {}→{} jumped {d} m", x.from, x.to);
            let dv = len(sub(x.velocity_after, x.velocity_before));
            assert!(
                dv <= 0.01,
                "transfer {}→{}: the velocity jumped {dv} m/s",
                x.from,
                x.to
            );
        }
    }
}

fn spawn_over(face: FaceFrame, up: f64) -> impl Fn(&Travel, f64) -> V3 {
    let moon = CrateredTerrain::for_grid("dwell:moon", SEED).unwrap();
    // Face-local (x, ground, z) to the grid's space.
    let s = moon.spawn_point(face.face);
    let p = face.point([s[0], s[1] + up, s[2]]);
    move |_, _| p
}

/// The home-space point where the moon's centre will be `ahead_s` s later: the moon goes round at
/// ~4.6 km/s, faster than flight's top speed (owner, 2026-12-08: "Exact, accept no moon trips"), so
/// a flier waits in its path and is swept up.
fn in_moons_path(ahead_s: f64) -> impl Fn(&Travel, f64) -> V3 {
    move |tr, t| tr.frame(1, t + ahead_s).to_world(GRID_CENTRE)
}

fn round_trip(face: FaceFrame) {
    let mut f = Flight::at(in_moons_path(12.0));
    // Out to the moon's near side, then (for face B) round its rim to the far side.
    if face == FaceFrame::B {
        f.fly_to(1, |_, _| [16_000.0, MIDPLANE_M + 400.0, 0.0], 300.0, 400.0);
        f.fly_to(1, |_, _| [16_000.0, MIDPLANE_M - 400.0, 0.0], 100.0, 120.0);
    }
    f.fly_to(1, spawn_over(face, 40.0), 4.0, 400.0);
    assert_eq!(f.p.grid, 1, "captured by the moon");
    assert_eq!(f.face(), face, "on the moon's face {face:?}");
    f.land();
    let s = &f.tr.spaces[1];
    assert!((s.players.gravity_scale(f.p.handle) - 0.1667).abs() < 1e-6);
    // No air on the moon (grids.json `airDensity`, owner 2026-11-25): no drag there.
    assert_eq!(s.players.air_density(f.p.handle), 0.0, "the moon's air");
    // ⅙ g: the jump rises 1/0.1667 × the config's height.
    let rise = f.jump();
    let want = f64::from(PlayerControllerConfig::default().jump.height) / 0.1667;
    assert!(
        (rise - want).abs() < 0.05 * want,
        "moon jump {rise} m, want {want}"
    );
    // Home again: (from face B round the rim first) up off the moon until released, then home.
    if face == FaceFrame::B {
        f.fly_to(1, |_, _| [16_000.0, MIDPLANE_M - 400.0, 0.0], 300.0, 200.0);
        f.fly_to(1, |_, _| [16_000.0, MIDPLANE_M + 400.0, 0.0], 100.0, 120.0);
    }
    // Straight up off face A until released.
    let out = [0.0, MIDPLANE_M + 1e6, 0.0];
    let start = f.t;
    while f.p.grid == 1 {
        let here = f.local();
        f.tick(steer(f.face(), here, out));
        assert!(f.t - start < 400.0, "never released: {here:?}");
    }
    assert_eq!(f.p.grid, 0, "released to home");
    assert_eq!(
        f.tr.spaces[0].players.gravity_scale(f.p.handle),
        1.0,
        "home gravity"
    );
    // Home's air is the controller's own (players spawn at home with the config's).
    assert_eq!(
        f.tr.spaces[0].def.air_density as f32,
        PlayerControllerConfig::default().air.density,
        "grids.json home `airDensity` and `air.density` agree"
    );
    assert_eq!(
        f.tr.spaces[0].players.air_density(f.p.handle),
        PlayerControllerConfig::default().air.density,
        "home's air again"
    );
    assert_eq!(f.transfers.len(), 2, "one capture, one release");
    f.check_transfers();
    eprintln!(
        "face {face:?}: moon jump {rise:.2} m, {} ticks",
        f.path.len()
    );
}

#[test]
#[ignore = "planet travel parked: flight is the slider speed (owner, 2026-12-08), the moon outruns it"]
fn a_flier_swept_up_by_the_moon_lands_on_its_face_a_and_flies_out_without_a_jump() {
    round_trip(FaceFrame::A);
}

#[test]
#[ignore = "planet travel parked: flight is the slider speed (owner, 2026-12-08), the moon outruns it"]
fn a_flier_swept_up_by_the_moon_lands_on_its_face_b_and_flies_out_without_a_jump() {
    round_trip(FaceFrame::B);
}

// face-a-only: flight's speed has no face; the flier is in space over face A.
#[test]
fn flight_in_space_goes_the_sliders_speed() {
    // Owner, 2026-12-08: "align perfectly with the number it says is selected on screen 11m/s etc,
    // not based on distance". Run keeps its boost (owner: "Keep 2.5× boost").
    let cfg = PlayerControllerConfig::default();
    for (level, run, far) in [
        (1u8, false, 150_000.0),
        (11, false, 150_000.0),
        (1, true, 60_000.0),
    ] {
        let mut f = Flight::at(move |_, _| [0.0, far, 0.0]);
        let mut last = f.tr.world(f.p, f.t).0;
        let mut speed = 0.0;
        for _ in 0..180 {
            f.tick(Input {
                move_y: 1.0,
                run,
                fly: true,
                fly_speed: level,
                ..Input::default()
            });
            let now = f.tr.world(f.p, f.t).0;
            speed = len(sub(now, last)) / DT;
            last = now;
        }
        let want = f64::from(cfg.fly.speed)
            * if run {
                f64::from(cfg.fly.run_factor)
            } else {
                1.0
            }
            * f64::from(dwell_physics::controller::fly_speed_factor(level));
        assert!(
            (speed - want).abs() < 0.01 * want,
            "level {level}, run {run}, {far} m out: {speed} m/s, the slider says {want}"
        );
    }
}
