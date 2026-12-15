//! A prototype (owner, 2026-12-13: "work on the Riemann solver"; docs/proposals/RIEMANN_WATER.md):
//! the shallow-water equations as finite volumes, each column holding its depth and its momentum
//! (`hu`, `hv`), the flux across each face from an approximate Riemann solver (HLL, Harten, Lax &
//! van Leer 1983) over states rebuilt to the face's higher bed (hydrostatic reconstruction, Audusse
//! et al. 2004: still water over steps stays still, no depth goes negative). No speed cap: water
//! runs faster than its waves where it does (a dam break's front, a chute). Manning friction,
//! semi-implicit. Not wired into the game: it is measured beside the local-inertial law
//! (`watergrid::Grid`) before the game's water changes.
//!
//! Pure data and rules (CLAUDE.md "simulations are pure data"): no world, no drawing.

/// The model's constants.
#[derive(Clone, Copy, Debug)]
pub struct FvParams {
    /// Gravity (m/s²).
    pub g: f32,
    /// Column width (m).
    pub cell: f32,
    /// Manning's roughness (s/m^⅓).
    pub manning: f32,
    /// A step's share of the time a column's signals, along x and z together, take to cross it
    /// (`step_limit`; at most 1).
    pub cfl: f32,
}

impl Default for FvParams {
    fn default() -> Self {
        Self {
            g: 9.81,
            cell: 1.0,
            manning: 0.03,
            cfl: std::env::var("FV_CFL")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.9),
        }
    }
}

/// Water shallower than this (m) is dry: no velocity.
const DRY: f32 = 1e-4;

/// A grid of columns: ground (m; walls very high), depth (m) and momentum per metre (m²/s).
#[derive(Clone, Debug)]
pub struct FvGrid {
    pub w: usize,
    pub h: usize,
    pub ground: Vec<f32>,
    pub depth: Vec<f32>,
    pub hu: Vec<f32>,
    pub hv: Vec<f32>,
    pub params: FvParams,
    /// Scratch: each column's change this step (depth, hu, hv), and its velocity this step.
    dh: Vec<f32>,
    dhu: Vec<f32>,
    dhv: Vec<f32>,
    u: Vec<f32>,
    v: Vec<f32>,
    /// Tiles of `TILE` × `TILE` columns holding water (`tw` × `th`), kept by each step: a step
    /// visits only these and the tiles beside them (dry country costs nothing).
    tw: usize,
    th: usize,
    wet: Vec<bool>,
}

/// The tiles' size (columns a side).
const TILE: usize = 32;

/// One side of a face: depth and the velocities along and across the face's normal.
#[derive(Clone, Copy, Debug, Default)]
struct Side {
    h: f32,
    un: f32,
    ut: f32,
}

/// The HLL flux across a face (the near water's Riemann law, `water/law.rs`, shares it): each side's
/// (depth, normal velocity, tangential velocity); mass, normal and tangential momentum per metre.
pub fn hll_flux(g: f32, l: (f32, f32, f32), r: (f32, f32, f32)) -> [f32; 3] {
    hll(
        g,
        Side {
            h: l.0,
            un: l.1,
            ut: l.2,
        },
        Side {
            h: r.0,
            un: r.1,
            ut: r.2,
        },
    )
}

/// The HLL flux across a face from `l` to `r` (normal along +n): mass, normal momentum, tangential
/// momentum (per metre of face).
fn hll(g: f32, l: Side, r: Side) -> [f32; 3] {
    if l.h <= DRY && r.h <= DRY {
        return [0.0; 3];
    }
    let (cl, cr) = ((g * l.h).sqrt(), (g * r.h).sqrt());
    // Wave speed estimates (Einfeldt-style bounds; a dry side's front runs at u ± 2c of the wet).
    let sl = if l.h <= DRY {
        r.un - 2.0 * cr
    } else if r.h <= DRY {
        l.un - cl
    } else {
        (l.un - cl).min(r.un - cr)
    };
    let sr = if r.h <= DRY {
        l.un + 2.0 * cl
    } else if l.h <= DRY {
        r.un + cr
    } else {
        (l.un + cl).max(r.un + cr)
    };
    let flux = |s: Side| {
        let q = s.h * s.un;
        [q, q * s.un + 0.5 * g * s.h * s.h, q * s.ut]
    };
    let state = |s: Side| [s.h, s.h * s.un, s.h * s.ut];
    if sl >= 0.0 {
        return flux(l);
    }
    if sr <= 0.0 {
        return flux(r);
    }
    let (fl, fr, ul, ur) = (flux(l), flux(r), state(l), state(r));
    let k = 1.0 / (sr - sl);
    [0, 1, 2].map(|i| (sr * fl[i] - sl * fr[i] + sl * sr * (ur[i] - ul[i])) * k)
}

impl FvGrid {
    pub fn new(w: usize, h: usize) -> Self {
        let n = w * h;
        Self {
            w,
            h,
            ground: vec![0.0; n],
            depth: vec![0.0; n],
            hu: vec![0.0; n],
            hv: vec![0.0; n],
            params: FvParams::default(),
            dh: vec![0.0; n],
            dhu: vec![0.0; n],
            dhv: vec![0.0; n],
            u: vec![0.0; n],
            v: vec![0.0; n],
            tw: w.div_ceil(TILE),
            th: h.div_ceil(TILE),
            // all tiles looked at by the first step (depths set from outside)
            wet: vec![true; w.div_ceil(TILE) * h.div_ceil(TILE)],
        }
    }

    /// The tiles a step visits: those holding water and those beside them.
    fn active(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for ty in 0..self.th {
            for tx in 0..self.tw {
                let t = ty * self.tw + tx;
                let near = self.wet[t]
                    || (tx > 0 && self.wet[t - 1])
                    || (tx + 1 < self.tw && self.wet[t + 1])
                    || (ty > 0 && self.wet[t - self.tw])
                    || (ty + 1 < self.th && self.wet[t + self.tw]);
                if near {
                    out.push(t);
                }
            }
        }
        out
    }

    /// Tile `t`'s columns' x and z ranges.
    fn tile_span(&self, t: usize) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let (tx, ty) = (t % self.tw, t / self.tw);
        (
            tx * TILE..((tx + 1) * TILE).min(self.w),
            ty * TILE..((ty + 1) * TILE).min(self.h),
        )
    }

    pub fn at(&self, x: usize, z: usize) -> usize {
        z * self.w + x
    }

    /// The water held (m³).
    pub fn volume(&self) -> f64 {
        let a = f64::from(self.params.cell * self.params.cell);
        self.depth.iter().map(|&d| f64::from(d) * a).sum()
    }

    /// The longest step the fastest signal allows (s).
    pub fn step_limit(&self) -> f32 {
        let g = self.params.g;
        let mut fastest = 1e-3f32;
        for t in (0..self.wet.len()).filter(|&t| self.wet[t]) {
            let (xs, zs) = self.tile_span(t);
            for z in zs {
                for x in xs.clone() {
                    let i = z * self.w + x;
                    let d = self.depth[i];
                    if d <= DRY {
                        continue;
                    }
                    let c = (g * d).sqrt();
                    let (u, v) = (self.hu[i] / d, self.hv[i] / d);
                    // Both directions' signals together (the unsplit scheme's bound).
                    fastest = fastest.max(u.abs() + v.abs() + 2.0 * c);
                }
            }
        }
        self.params.cfl * self.params.cell / fastest
    }

    /// Velocity of column `i` (u, v), as found at the step's start.
    fn vel(&self, i: usize) -> (f32, f32) {
        (self.u[i], self.v[i])
    }

    /// One face between columns `a` (low side) and `b`, along x (`along_x`) or z: the fluxes
    /// added to each column's change.
    fn face(&mut self, a: usize, b: usize, along_x: bool) {
        let g = self.params.g;
        let (za, zb) = (self.ground[a], self.ground[b]);
        let (ha, hb) = (self.depth[a], self.depth[b]);
        if ha <= DRY && hb <= DRY {
            return;
        }
        // Hydrostatic reconstruction: each side's depth over the face's higher bed.
        let zf = za.max(zb);
        let ha_s = ((za - zf) + ha).max(0.0);
        let hb_s = ((zb - zf) + hb).max(0.0);
        let ((ua, va), (ub, vb)) = (self.vel(a), self.vel(b));
        let (una, uta, unb, utb) = if along_x {
            (ua, va, ub, vb)
        } else {
            (va, ua, vb, ub)
        };
        let f = hll(
            g,
            Side {
                h: ha_s,
                un: una,
                ut: uta,
            },
            Side {
                h: hb_s,
                un: unb,
                ut: utb,
            },
        );
        // The bed's push on each side (Audusse): the pressure of the depth cut off at the step.
        let pa = 0.5 * g * (ha * ha - ha_s * ha_s);
        let pb = 0.5 * g * (hb * hb - hb_s * hb_s);
        let (fa_n, fb_n) = (f[1] + pa, f[1] + pb);
        let k = 1.0 / self.params.cell;
        self.dh[a] -= f[0] * k;
        self.dh[b] += f[0] * k;
        let (na, ta) = if along_x {
            (&mut self.dhu, &mut self.dhv)
        } else {
            (&mut self.dhv, &mut self.dhu)
        };
        na[a] -= fa_n * k;
        na[b] += fb_n * k;
        ta[a] -= f[2] * k;
        ta[b] += f[2] * k;
    }

    /// A wall on column `i`'s side along x (`along_x`) or z, on its + side (`plus`) or − side:
    /// the flux against the column's mirror (no water through, the flow thrown back).
    fn wall(&mut self, i: usize, along_x: bool, plus: bool) {
        let h = self.depth[i];
        if h <= DRY {
            return;
        }
        let (u, v) = self.vel(i);
        let (un, ut) = if along_x { (u, v) } else { (v, u) };
        // In the face's own frame (normal from the column out to the wall).
        let un = if plus { un } else { -un };
        let me = Side { h, un, ut };
        let mirror = Side { h, un: -un, ut };
        let f = hll(self.params.g, me, mirror);
        let k = 1.0 / self.params.cell;
        let push = if plus { -f[1] } else { f[1] };
        if along_x {
            self.dhu[i] += push * k;
        } else {
            self.dhv[i] += push * k;
        }
    }

    /// One step of `dt` s (at most [`FvGrid::step_limit`]).
    pub fn step(&mut self, dt: f32) {
        let active = self.active();
        // Each column's velocity once (the faces read it twice).
        for &t in &active {
            let (xs, zs) = self.tile_span(t);
            for z in zs {
                for x in xs.clone() {
                    let i = z * self.w + x;
                    let d = self.depth[i];
                    let (u, v) = if d <= DRY {
                        (0.0, 0.0)
                    } else {
                        (self.hu[i] / d, self.hv[i] / d)
                    };
                    self.u[i] = u;
                    self.v[i] = v;
                }
            }
        }
        for &t in &active {
            let (xs, zs) = self.tile_span(t);
            for z in zs {
                for x in xs.clone() {
                    let i = z * self.w + x;
                    if x + 1 < self.w {
                        self.face(i, i + 1, true);
                    }
                    if z + 1 < self.h {
                        self.face(i, i + self.w, false);
                    }
                    // The grid's edges are walls.
                    if x == 0 {
                        self.wall(i, true, false);
                    }
                    if x + 1 == self.w {
                        self.wall(i, true, true);
                    }
                    if z == 0 {
                        self.wall(i, false, false);
                    }
                    if z + 1 == self.h {
                        self.wall(i, false, true);
                    }
                }
            }
        }
        let (g, n2) = (self.params.g, self.params.manning * self.params.manning);
        for &t in &active {
            let (xs, zs) = self.tile_span(t);
            let mut wet = false;
            for z in zs {
                for x in xs.clone() {
                    let i = z * self.w + x;
                    let d = (self.depth[i] + dt * self.dh[i]).max(0.0);
                    let (mut hu, mut hv) =
                        (self.hu[i] + dt * self.dhu[i], self.hv[i] + dt * self.dhv[i]);
                    self.dh[i] = 0.0;
                    self.dhu[i] = 0.0;
                    self.dhv[i] = 0.0;
                    if d <= DRY {
                        hu = 0.0;
                        hv = 0.0;
                    } else {
                        wet = true;
                        // Manning friction, semi-implicit: never reverses the flow (d^4/3 as
                        // d·∛d: powf was the step's dearest call).
                        let speed = (hu * hu + hv * hv).sqrt() / d;
                        let k = 1.0 + dt * g * n2 * speed / (d * crate::watergrid::fast_cbrt(d));
                        hu /= k;
                        hv /= k;
                    }
                    self.depth[i] = d;
                    self.hu[i] = hu;
                    self.hv[i] = hv;
                }
            }
            self.wet[t] = wet;
        }
    }

    /// Runs `secs` in steps as long as the water allows.
    pub fn run(&mut self, secs: f32) {
        let mut left = secs;
        while left > 1e-6 {
            let dt = self.step_limit().min(left);
            self.step(dt);
            left -= dt;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frictionless channel `w` columns long (one wide), water `h0` deep left of `dam`.
    fn channel(w: usize, dam: usize, h0: f32, right: f32) -> FvGrid {
        let mut g = FvGrid::new(w, 1);
        g.params.manning = 0.0;
        for x in 0..w {
            g.depth[x] = if x < dam { h0 } else { right };
        }
        g
    }

    // face-a-only: a dense grid of its own, no world or face.
    #[test]
    fn a_dam_break_on_a_dry_bed_matches_ritters_solution() {
        // Ritter (1892): the dam goes at t 0, 10 m of water behind it, dry ahead: 4/9 of the depth
        // stands at the dam for good, the front runs at 2√(g·h0) (19.8 m/s), the drawdown goes back
        // at √(g·h0) (9.9 m/s), the depth between h = (2c0 − ξ)² / 9g, ξ = x/t.
        let (w, dam, h0) = (2000, 1000, 10.0f32);
        let mut g = channel(w, dam, h0, 0.0);
        let t = 30.0;
        g.run(t);
        let c0 = (9.81 * h0).sqrt();
        let at_dam = g.depth[dam];
        assert!(
            (at_dam - 4.0 / 9.0 * h0).abs() < 0.05 * h0,
            "{at_dam} m at the dam, Ritter {}",
            4.0 / 9.0 * h0
        );
        for xi in [-0.6f32, 0.0, 0.8] {
            let x = dam as f32 + xi * c0 * t;
            let exact = (2.0 * c0 - xi * c0).powi(2) / (9.0 * 9.81);
            let got = g.depth[x as usize];
            assert!(
                (got - exact).abs() < 0.06 * h0,
                "ξ {xi}: {got} m, Ritter {exact} m"
            );
        }
        // The front (water 10 cm deep) within 5 % of its exact place (a first-order scheme
        // smears the thin tip ahead of it).
        let front = (dam..w).rev().find(|&x| g.depth[x] > 0.1).unwrap() as f32;
        let tip = (0.1f32 * 9.0 * 9.81).sqrt();
        let exact = dam as f32 + (2.0 * c0 - tip) * t;
        assert!(
            (front - exact).abs() < 0.05 * (exact - dam as f32),
            "the front at {front}, Ritter {exact}"
        );
    }

    // face-a-only: a dense grid of its own.
    #[test]
    fn water_is_conserved_and_still_water_over_steps_stays_still() {
        let mut g = FvGrid::new(40, 40);
        for z in 0..40 {
            for x in 0..40 {
                let i = g.at(x, z);
                g.ground[i] = ((x / 5 + z / 7) % 4) as f32 * 0.5;
                g.depth[i] = 3.0 - g.ground[i];
            }
        }
        let v0 = g.volume();
        g.run(60.0);
        let most =
            g.hu.iter()
                .chain(&g.hv)
                .fold(0.0f32, |m, &q| m.max(q.abs()));
        assert!(most < 1e-4, "still water moved: {most} m²/s");
        assert!((g.volume() - v0).abs() < 1e-6 * v0);
    }

    // face-a-only: a dense grid of its own.
    #[test]
    fn a_2d_dam_break_stays_smooth_and_conserves_water() {
        // A 20 m deep lake (x < 60) let go down a 40 m wide flat valley, thrown back by its far
        // wall: no column stands above or below both its neighbours by 25 cm or more (the
        // local-inertial law on the 64-block dam: thousands; here a few cm at the wall's splash).
        let (w, h) = (300, 40);
        let mut g = FvGrid::new(w, h);
        for z in 0..h {
            for x in 0..60 {
                let i = g.at(x, z);
                g.depth[i] = 20.0;
            }
        }
        let v0 = g.volume();
        for _ in 0..12 {
            g.run(5.0);
            let mut jag = 0;
            for z in 0..h {
                for x in 1..w - 1 {
                    let (a, c, b) = (
                        g.depth[g.at(x - 1, z)],
                        g.depth[g.at(x, z)],
                        g.depth[g.at(x + 1, z)],
                    );
                    if a > 0.3
                        && b > 0.3
                        && c > 0.3
                        && (c - a).min(c - b).max((a - c).min(b - c)) > 0.25
                    {
                        jag += 1;
                    }
                }
            }
            assert_eq!(jag, 0, "columns jagged by 25 cm or more");
        }
        let v = g.volume();
        assert!((v - v0).abs() < 1e-5 * v0, "{v0} m³ then {v}");
    }
}
