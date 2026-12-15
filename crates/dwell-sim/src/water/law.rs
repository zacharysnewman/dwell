//! The face law over a whole awake chunk at once, eight faces to a SIMD vector (CPU step 3,
//! owner 2026-12-01: "Let's do SIMD and native threads and see where each land us").
//!
//! [`super::face`] is the law for one face; this is the same law, operation for operation, over
//! a chunk's 256 +x faces and 256 +z faces, read from a [`Halo`]: the chunk's layer with one
//! column round it from its neighbours, so no face looks a neighbour up. `wide`'s `f32x8` is
//! NEON on Apple silicon, SSE/AVX on x86 and simd128 in the browser's module.

use wide::{f32x8, i32x8};

use super::{CA, CS, DRY, G, Settings};

/// Columns a halo spans each way: the chunk's 16 and one each side.
const HW: usize = CS as usize + 2;
const HA: usize = HW * HW;

/// One layer of a chunk with one column round it: the four neighbours' edge columns and the two
/// corners the law reads (east's north and south's west). Where there is no chunk, the floor is
/// NaN (a wall to water) and the flows NaN (read as "none there" by each use).
pub(super) struct Halo {
    pub floor: [f32; HA],
    pub depth: [f32; HA],
    pub qx: [f32; HA],
    pub qz: [f32; HA],
    /// Momentum per metre (m²/s; the Riemann law, ADR 0081): 0 where there is no column.
    pub hu: [f32; HA],
    pub hv: [f32; HA],
}

impl Halo {
    pub fn new() -> Self {
        Halo {
            floor: [f32::NAN; HA],
            depth: [0.0; HA],
            qx: [f32::NAN; HA],
            qz: [f32::NAN; HA],
            hu: [0.0; HA],
            hv: [0.0; HA],
        }
    }

    /// The halo index of the chunk's column (x, z), each from −1 to 16.
    pub fn at(x: i32, z: i32) -> usize {
        (z + 1) as usize * HW + (x + 1) as usize
    }
}

#[derive(Clone)]
/// A chunk's faces this substep: the law's flows, the slosh clocks and the river's carried flows.
pub(super) struct Faces {
    pub nqx: Box<[f32; CA]>,
    pub nqz: Box<[f32; CA]>,
    pub tqx: Box<[f32; CA]>,
    pub tqz: Box<[f32; CA]>,
    /// The river's carried flow (`Water::carried`), one face at a time.
    pub npx: Box<[f32; CA]>,
    pub npz: Box<[f32; CA]>,
    /// The Riemann law's momentum fluxes over each column's +x and +z face (ADR 0081): the normal
    /// one as its low side and its high side take it (the bed's push differs), and the tangential.
    pub mxl: Box<[f32; CA]>,
    pub mxr: Box<[f32; CA]>,
    pub tx: Box<[f32; CA]>,
    pub mzl: Box<[f32; CA]>,
    pub mzr: Box<[f32; CA]>,
    pub tz: Box<[f32; CA]>,
}

impl Faces {
    pub fn new() -> Self {
        Faces {
            nqx: Box::new([0.0; CA]),
            nqz: Box::new([0.0; CA]),
            tqx: Box::new([0.0; CA]),
            tqz: Box::new([0.0; CA]),
            npx: Box::new([0.0; CA]),
            npz: Box::new([0.0; CA]),
            mxl: Box::new([0.0; CA]),
            mxr: Box::new([0.0; CA]),
            tx: Box::new([0.0; CA]),
            mzl: Box::new([0.0; CA]),
            mzr: Box::new([0.0; CA]),
            tz: Box::new([0.0; CA]),
        }
    }
}

fn ld(a: &[f32; HA], i: usize) -> f32x8 {
    f32x8::new(a[i..i + 8].try_into().expect("eight lanes"))
}

fn ld_ca(a: &[f32; CA], i: usize) -> f32x8 {
    f32x8::new(a[i..i + 8].try_into().expect("eight lanes"))
}

fn st(a: &mut [f32; CA], i: usize, v: f32x8) {
    a[i..i + 8].copy_from_slice(&v.to_array());
}

/// NaN (no column) as `or`.
fn or(v: f32x8, or: f32x8) -> f32x8 {
    v.simd_eq(v).select(v, or)
}

/// ∛h for h > 0 (other lanes are masked by the caller) without a division: 1/∛h from the float's
/// bits (the exponent thirded), four Newton steps y ← y·(4 − h·y³)/3, then h·y². Within a few
/// ulps of `f32::cbrt` (`the_cube_root_matches_the_scalar_one`).
fn cbrt(h: f32x8) -> f32x8 {
    let bits: i32x8 = wide::bytemuck::cast(h);
    let third = (bits.round_float() * f32x8::splat(1.0 / 3.0)).fast_trunc_int();
    let mut y: f32x8 = wide::bytemuck::cast(i32x8::splat(0x548c_2b4b) - third);
    let h3 = h * f32x8::splat(1.0 / 3.0);
    let four3 = f32x8::splat(4.0 / 3.0);
    for _ in 0..4 {
        y = y * (four3 - h3 * (y * y * y));
    }
    h * y * y
}

/// The law's constants for one substep.
struct K {
    friction: f32x8,
    theta: f32x8,
    avg: f32x8,
    g: f32x8,
    dt: f32x8,
    dry: f32x8,
    slosh: bool,
    window: f32x8,
    speed: f32x8,
    damp: f32x8,
}

/// [`super::face`] over eight faces: column a's floor and depth, b's, the face's flow, the one
/// before it and after it, the cross flow, and each face's slosh clock.
#[allow(clippy::too_many_arguments)]
#[inline]
fn law(
    k: &K,
    ga: f32x8,
    da: f32x8,
    gb: f32x8,
    db: f32x8,
    q: f32x8,
    qa: f32x8,
    qb: f32x8,
    qp: f32x8,
    t: f32x8,
) -> f32x8 {
    let zero = f32x8::ZERO;
    let bed = ga.max(gb);
    let (ea, eb) = ((ga - bed) + da, (gb - bed) + db);
    let h = ea.max(eb);
    let wet = da.simd_gt(zero) | db.simd_gt(zero);
    let valid = ga.simd_eq(ga) & gb.simd_eq(gb) & wet & h.simd_gt(k.dry) & h.is_finite();
    if valid.none() {
        return zero;
    }
    let speed = (q * q + qp * qp).sqrt();
    let d = h * h * cbrt(h);
    let qt = k.theta * q + k.avg * (qa + qb);
    let mut nq = (qt - k.g * h * k.dt * (eb - ea)) * d / (d + k.friction * speed);
    if k.slosh {
        let sloshing = t.simd_le(k.window) & valid;
        if sloshing.any() {
            let a = h * k.speed;
            let a2 = a * a;
            let e = a2 + nq * nq;
            let dragged = nq * e / (e + a2 * k.dt / k.damp);
            nq = sloshing.select(dragged, nq);
        }
    }
    let limit = h * (k.g * h).sqrt();
    let nq = nq.max(zero - limit).min(limit);
    valid.select(nq, zero)
}

/// Every +x and +z face of a chunk from its halo; `tqx`/`tqz` are its slosh clocks before this
/// substep (`slosh`: the water as it is, whose faces can slosh; the rest's never do).
pub(super) fn faces(
    s: &Settings,
    h: &Halo,
    tqx: &[f32; CA],
    tqz: &[f32; CA],
    slosh: bool,
    dt: f32,
    out: &mut Faces,
) {
    let k = K {
        friction: f32x8::splat(G * dt * s.manning * s.manning),
        theta: f32x8::splat(s.theta),
        avg: f32x8::splat((1.0 - s.theta) * 0.5),
        g: f32x8::splat(G),
        dt: f32x8::splat(dt),
        dry: f32x8::splat(DRY),
        slosh: slosh && s.slosh_damp > 0.0,
        window: f32x8::splat(s.slosh_window),
        speed: f32x8::splat(s.slosh_speed),
        damp: f32x8::splat(s.slosh_damp),
    };
    let (zero, half) = (f32x8::ZERO, f32x8::splat(0.5));
    let dt8 = f32x8::splat(dt);
    // a face's slosh clock: back to 0 where its flow reversed, else on by dt
    let clock = |q: f32x8, nq: f32x8, t: f32x8| (q * nq).simd_lt(zero).select(zero, t + dt8);
    for z in 0..CS {
        for x0 in [0, 8] {
            let i = Halo::at(x0, z);
            let l = (z * CS + x0) as usize;
            let (ga, da) = (ld(&h.floor, i), ld(&h.depth, i));
            // +x: to the column east; the cross flow the +z faces about both columns
            {
                let q = ld(&h.qx, i);
                let qa = or(ld(&h.qx, i - 1), q);
                let qb = ld(&h.qx, i + 1);
                let pa = half * (or(ld(&h.qz, i), zero) + or(ld(&h.qz, i - HW), zero));
                let pb = half * (or(ld(&h.qz, i + 1), zero) + or(ld(&h.qz, i + 1 - HW), zero));
                let t = ld_ca(tqx, l);
                let nq = law(
                    &k,
                    ga,
                    da,
                    ld(&h.floor, i + 1),
                    ld(&h.depth, i + 1),
                    q,
                    qa,
                    qb,
                    half * (pa + pb),
                    t,
                );
                st(&mut out.nqx, l, nq);
                st(&mut out.tqx, l, clock(q, nq, t));
            }
            // +z: to the column south; the cross flow the +x faces about both columns
            {
                let q = ld(&h.qz, i);
                let qa = or(ld(&h.qz, i - HW), q);
                let qb = ld(&h.qz, i + HW);
                let pa = half * (or(ld(&h.qx, i), zero) + or(ld(&h.qx, i - 1), zero));
                let pb = half * (or(ld(&h.qx, i + HW), zero) + or(ld(&h.qx, i + HW - 1), zero));
                let t = ld_ca(tqz, l);
                let nq = law(
                    &k,
                    ga,
                    da,
                    ld(&h.floor, i + HW),
                    ld(&h.depth, i + HW),
                    q,
                    qa,
                    qb,
                    half * (pa + pb),
                    t,
                );
                st(&mut out.nqz, l, nq);
                st(&mut out.tqz, l, clock(q, nq, t));
            }
        }
    }
}

/// The Riemann law (ADR 0081) over a chunk's +x and +z faces: each face's mass flux (into `nqx`,
/// `nqz`: the discharge the rest of the water reads) and momentum fluxes, from an HLL solver over
/// the two columns rebuilt to the face's higher floor (hydrostatic reconstruction; the prototype
/// is `crate::watergrid_fv`). A face to no column is a wall: no mass, the wet side pushed back by
/// its own water's pressure. No speed cap.
/// One face of the Riemann law (ADR 0081) from column a to b (floor, depth, momentum along x and
/// z each), its normal along x (`x`) or z: (mass, normal momentum as a takes it, as b takes it,
/// tangential). A NaN floor is a wall.
#[allow(clippy::too_many_arguments)]
pub(super) fn riemann_face(
    fa: f32,
    da: f32,
    ma: (f32, f32),
    fb: f32,
    db: f32,
    mb: (f32, f32),
    x: bool,
) -> [f32; 4] {
    let g = G;
    let (da, db) = (da.max(0.0), db.max(0.0));
    if !fa.is_finite() || !fb.is_finite() {
        // a wall: each wet side held by its own pressure
        let pa = if fa.is_finite() {
            0.5 * g * da * da
        } else {
            0.0
        };
        let pb = if fb.is_finite() {
            0.5 * g * db * db
        } else {
            0.0
        };
        return [0.0, pa, pb, 0.0];
    }
    if da <= DRY && db <= DRY {
        return [0.0; 4];
    }
    let vel = |d: f32, m: (f32, f32)| {
        if d <= DRY {
            (0.0, 0.0)
        } else {
            (m.0 / d, m.1 / d)
        }
    };
    let zf = fa.max(fb);
    let ha = ((fa - zf) + da).max(0.0);
    let hb = ((fb - zf) + db).max(0.0);
    let ((ua, va), (ub, vb)) = (vel(da, ma), vel(db, mb));
    let (una, uta, unb, utb) = if x {
        (ua, va, ub, vb)
    } else {
        (va, ua, vb, ub)
    };
    let f = crate::watergrid_fv::hll_flux(g, (ha, una, uta), (hb, unb, utb));
    let pa = 0.5 * g * (da * da - ha * ha);
    let pb = 0.5 * g * (db * db - hb * hb);
    [f[0], f[1] + pa, f[1] + pb, f[2]]
}

/// The Riemann law (ADR 0081) over a chunk's +x and +z faces ([`riemann_face`]): each face's mass
/// flux into `nqx`, `nqz` (the discharge the rest of the water reads) and its momentum fluxes.
pub(super) fn riemann_faces(h: &Halo, out: &mut Faces) {
    let face = |a: usize, b: usize, x: bool| {
        riemann_face(
            h.floor[a],
            h.depth[a],
            (h.hu[a], h.hv[a]),
            h.floor[b],
            h.depth[b],
            (h.hu[b], h.hv[b]),
            x,
        )
    };
    for z in 0..CS {
        for x in 0..CS {
            let i = Halo::at(x, z);
            let l = (z * CS + x) as usize;
            let fx = face(i, i + 1, true);
            out.nqx[l] = fx[0];
            out.mxl[l] = fx[1];
            out.mxr[l] = fx[2];
            out.tx[l] = fx[3];
            let fz = face(i, i + HW, false);
            out.nqz[l] = fz[0];
            out.mzl[l] = fz[1];
            out.mzr[l] = fz[2];
            out.tz[l] = fz[3];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cube_root_matches_the_scalar_one() {
        // face-a-only: arithmetic, no up.
        let mut worst = 0.0f32;
        let mut h = 1e-5f32;
        while h < 4096.0 {
            let v = cbrt(f32x8::splat(h)).to_array()[3];
            worst = worst.max((v - h.cbrt()).abs() / h.cbrt());
            h *= 1.013;
        }
        assert!(worst < 1e-6, "relative error {worst}");
    }
}
