//! Flames in the renderer (docs/LIGHTS.md §6): where a light source with a `flame` burns — a placed
//! torch's top (`placed_flames`), other players' held torches and your own in the arms view — two
//! camera-facing billboards per flame, built on the CPU each frame (`quads`): a glow (and embers)
//! added behind it, and the flame itself, premultiplied. dwell-look `flames` holds the looks, the
//! billboard's axes and the shading's CPU twin; this module builds the quads and draws them.
//!
//! They draw in the near scene pass after its opaque draws, depth-tested against the depth buffer
//! and writing none: first a mask (`draw_mask`) that writes only the view depth, flagged self-lit
//! and uninked where the flame covers enough (`self_lit_depth`, so the time of day's desaturation
//! leaves the flame alone and the ink draws no outline round it), then the colour (`draw_colour`),
//! after the see-through water where the pass has it. Your own torch's flame draws in the arms
//! pass. A CPU adapter draws a still flame (no noise, no embers).
//!
//! Cost: at most `FLAME_TUNABLES.max_flames` flames, 12 vertices each, written once a frame; the
//! fragments are the flames' few pixels.

use std::ops::Range;

use dwell_look::flames::{
    FLAME_TUNABLES, FLAMES, FlameLook, QUAD_HALF_WIDTH, billboard, find, glow_extent, height_factor,
};
use dwell_world::FaceFrame;

use super::camera::Basis;
use super::characters::HeldLight;
use super::frame::{DEPTH, DEPTH_COMPARE, HDR, VIEW_DEPTH};

/// A placed light source's flame this frame: its base (world), its face, look and flicker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedFlame {
    pub base: [f64; 3],
    pub face: FaceFrame,
    pub source: &'static dwell_blocks::LightInfo,
    pub seed: u32,
}

/// A placed light source's flicker phase: its cell's (the placed light's own seed, so a placed
/// torch's light and flame pulse together).
pub fn cell_seed(c: [i32; 3]) -> u32 {
    (c[0] as u32).wrapping_mul(0x9e37_79b1)
        ^ (c[1] as u32).wrapping_mul(0x85eb_ca77)
        ^ (c[2] as u32).wrapping_mul(0xc2b2_ae3d)
}

/// The placed light sources' flames within `FLAME_TUNABLES.draw_m` of `eye`
/// (`VoxelWorld::light_sources_near`), nearest first: each one's base `base_m` over the floor of
/// the cell that gives off the light, on that cell's face.
pub fn placed_flames(world: &dwell_world::VoxelWorld, eye: [f64; 3]) -> Vec<PlacedFlame> {
    world
        .light_sources_near(eye, FLAME_TUNABLES.draw_m)
        .into_iter()
        .filter_map(|(c, m)| {
            let source = dwell_blocks::try_info(m)?.light?;
            let look = &FLAMES[find(source.flame?)?];
            let face = FaceFrame::at_row(c[1]);
            let lo = dwell_world::pos_of_cell(c);
            let up = face.up();
            let rise = f64::from(look.base_m) - 0.5 * dwell_world::CELL[1];
            // Over a wall torch's leaning stick (owner, 2026-11-18: "The flame doesn't line up over
            // the torch").
            let lean = dwell_blocks::lean_shift(m, f64::from(look.base_m));
            let base = std::array::from_fn(|k| {
                lo[k] + 0.5 * dwell_world::CELL[k] + up[k] * rise + lean[k]
            });
            Some(PlacedFlame {
                base,
                face,
                source,
                seed: cell_seed(c),
            })
        })
        .take(FLAME_TUNABLES.max_flames)
        .collect()
}

/// One flame to draw: its base relative to the eye, face, look, flicker source and phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flame {
    pub rel: [f64; 3],
    pub face: FaceFrame,
    pub look: usize,
    pub source: &'static dwell_blocks::LightInfo,
    pub seed: u32,
    /// Its size over the look's (a held flame's `held_scale`).
    pub scale: f64,
}

impl Flame {
    /// A held light's flame (its item's light point the base), on the face it is over; none for a
    /// light without a flame.
    pub fn held(h: &HeldLight, eye: [f64; 3]) -> Option<Self> {
        let rel = h.rel.map(f64::from);
        let look = find(h.source.flame?)?;
        Some(Self {
            rel,
            face: FaceFrame::at_height(eye[1] + rel[1]),
            look,
            source: h.source,
            seed: h.seed,
            scale: f64::from(FLAMES[look].held_scale),
        })
    }

    /// A placed flame relative to `eye`.
    pub fn placed(p: &PlacedFlame, eye: [f64; 3]) -> Option<Self> {
        Some(Self {
            rel: std::array::from_fn(|k| p.base[k] - eye[k]),
            face: p.face,
            look: find(p.source.flame?)?,
            source: p.source,
            seed: p.seed,
            scale: 1.0,
        })
    }
}

/// A vertex: its place relative to the eye, its quad coordinates (the flame's: −1 to 1 across, 0 to
/// 1 up; the glow's: metres from the base; an ember's: −1 to 1 across its disc), the time (s), the
/// light's flicker factor (an ember's: its brightness), the flame's height (m), the look | kind
/// << 8 (0 flame, 1 glow, 2 ember) and the flame's seed.
pub const VERTEX_FLOATS: usize = 10;
const VERTEX_BYTES: u64 = (VERTEX_FLOATS * 4) as u64;
const KIND_GLOW: u32 = 1;
const KIND_EMBER: u32 = 2;
/// A portal's mote (dwell-look `motes`): its look's index in `MOTES` in the low byte.
const KIND_MOTE: u32 = 3;
/// A fleck on moving water (crate::flecks; docs/WATER_SURFACE_GRID.md §2c): its liquid's index in
/// `dwell_look::waterflow::LIQUID_FLOWS` in the low byte; lit as the water's foam is, not self-lit.
const KIND_FLECK: u32 = 4;
/// Rain or snow falling near the eye (dwell-look `weather::fallers`): the low byte 1 for snow.
/// Lit as the world is, over what is behind (kinds 5–7 are the waterfalls', 8–12 the blasts').
const KIND_PRECIP: u32 = 13;

/// The rain or snow falling round `eye` (`rate` m of water a second): rain the drops' `streaks`
/// (their centres, world m; dwell-look `weather::rain_view`), each a thin streak upright along the
/// face's down, facing the camera across; snow (dwell-look `weather::fallers`) a small flake facing
/// it. Returns the vertices and the drops drawn (none when not `animated`: a CPU adapter draws no
/// weather).
pub fn precip_quads(
    rate: f64,
    snow: bool,
    streaks: &[[f64; 3]],
    eye: [f64; 3],
    basis: &Basis,
    seconds: f64,
    animated: bool,
) -> (Vec<f32>, usize) {
    if !animated || rate <= 0.0 {
        return (Vec::new(), 0);
    }
    let w = dwell_look::weather::WEATHER;
    let face = FaceFrame::at_height(eye[1]);
    let down = face.vector([0.0, -1.0, 0.0]);
    let t = wrapped(seconds);
    let mut out = Vec::new();
    let fallers: Vec<[f64; 3]> = if snow {
        dwell_look::weather::fallers(&w, eye, face, rate, snow, seconds)
            .iter()
            .map(|d| d.at)
            .collect()
    } else {
        streaks.to_vec()
    };
    for (i, at) in fallers.iter().enumerate() {
        let rel: [f64; 3] = std::array::from_fn(|k| at[k] - eye[k]);
        if snow {
            let s = 0.5 * w.flake_size_m;
            quad(
                &mut out,
                |x, y| {
                    std::array::from_fn(|k| {
                        rel[k]
                            + (basis.right[k] * (2.0 * x - 1.0) + basis.up[k] * (2.0 * y - 1.0)) * s
                    })
                },
                |x, y| [(2.0 * x - 1.0) as f32, (2.0 * y - 1.0) as f32],
                [t, 1.0, 0.0],
                1 | KIND_PRECIP << 8,
                i as u32,
            );
        } else {
            let (half_w, len) = (0.5 * w.rain_width_m, w.rain_length_m);
            quad(
                &mut out,
                |x, y| {
                    std::array::from_fn(|k| {
                        rel[k]
                            + basis.right[k] * (2.0 * x - 1.0) * half_w
                            + down[k] * (y - 0.5) * len
                    })
                },
                |x, y| [(2.0 * x - 1.0) as f32, (2.0 * y - 1.0) as f32],
                [t, 0.45, 0.0],
                KIND_PRECIP << 8,
                i as u32,
            );
        }
    }
    (out, fallers.len())
}

/// The raindrops' splashes (GROUND_WATER.md): each a small ring lying level where its drop landed
/// (`at`, world), spreading as it ages (0–1) and fading. Returns the vertices and the splashes drawn.
pub fn splash_quads(
    splashes: &[([f64; 3], f32)],
    eye: [f64; 3],
    animated: bool,
) -> (Vec<f32>, usize) {
    if !animated || splashes.is_empty() {
        return (Vec::new(), 0);
    }
    let s = 0.5 * dwell_look::weather::WEATHER.splash_size_m;
    let mut out = Vec::new();
    for (i, &(at, age)) in splashes.iter().enumerate() {
        let face = FaceFrame::at_height(at[1]);
        let (ex, ez) = (face.vector([1.0, 0.0, 0.0]), face.vector([0.0, 0.0, 1.0]));
        // a hair over the surface, so it lies on it
        let lift = face.vector([0.0, 0.01, 0.0]);
        let rel: [f64; 3] = std::array::from_fn(|k| at[k] - eye[k] + lift[k]);
        quad(
            &mut out,
            |x, y| {
                std::array::from_fn(|k| {
                    rel[k]
                        + (ex[k] * (2.0 * x - 1.0) + ez[k] * (2.0 * y - 1.0))
                            * s
                            * (0.5 + f64::from(age))
                })
            },
            |x, y| [(2.0 * x - 1.0) as f32, (2.0 * y - 1.0) as f32],
            [0.0, age, 0.0],
            2 | KIND_PRECIP << 8,
            i as u32,
        );
    }
    (out, splashes.len())
}

/// The rain's and snow's colour (WGSL): lit as the world is, premultiplied.
fn precip_wgsl() -> &'static str {
    "// Rain (look 0): a soft streak, its quad's x across and y along; snow (1): a round flake; a
// raindrop's splash (2): a ring spreading as it ages (`alpha` its age, 0–1), fading.
fn precip_colour(snow: u32, uv: vec2f, alpha: f32, rel: vec3f) -> vec4f {
    var a = 0.0;
    var c = vec3f(0.72, 0.78, 0.85);
    if (snow == 2u) {
        let r = length(uv);
        let ring = 0.25 + 0.65 * alpha;
        a = (1.0 - smoothstep(0.0, 0.18, abs(r - ring))) * (1.0 - alpha) * 0.8;
        c = vec3f(0.85, 0.9, 0.95);
        let y = frame.eye.x + rel.y;
        let up = face_up(face_at(y));
        var l = terrain_light(1.0, vec2f(1.0, 0.0));
        l.direct = shadow_light(rel, up, l.direct);
        return vec4f(lambert_lit(c, up, y, l) * a, a);
    }
    if (snow == 1u) {
        a = 1.0 - smoothstep(0.45, 1.0, length(uv));
        c = vec3f(0.95, 0.96, 0.98);
    } else {
        a = (1.0 - smoothstep(0.3, 1.0, abs(uv.x))) * (1.0 - smoothstep(0.6, 1.0, abs(uv.y)));
    }
    a = a * alpha;
    if (a < 0.01) {
        return vec4f(0.0);
    }
    let y = frame.eye.x + rel.y;
    let up = face_up(face_at(y));
    var l = terrain_light(1.0, vec2f(1.0, 0.0));
    l.direct = shadow_light(rel, up, l.direct);
    let lit = lambert_lit(c, up, y, l);
    return vec4f(lit * a, a);
}
"
}

/// The flecks' quads (relative to `eye`), each lying level on the water's surface, drawn out
/// along its current (`crate::flecks::fleck_shape`: its quad coordinates x along the flow, y
/// across, −1 to 1), at its opacity, its seed for its ragged outline; at most `max`, none faded
/// out (an old or young one, or one in slow water). Returns the vertices and the flecks drawn.
pub fn fleck_quads(
    flecks: &[crate::flecks::Fleck],
    eye: [f64; 3],
    seconds: f64,
    max: usize,
) -> (Vec<f32>, usize) {
    let mut out = Vec::new();
    let mut n = 0;
    let t = wrapped(seconds);
    for p in flecks {
        if n >= max {
            break;
        }
        let a = p.alpha();
        if a <= 0.01 {
            continue;
        }
        let look = &dwell_look::waterflow::LIQUID_FLOWS[p.look];
        let (along, half_len, half_wid) = crate::flecks::fleck_shape(look, p.vel);
        let across = [-along[1], along[0]];
        // Its own lift over the drawn surface, so the water's half-transparent body doesn't hide it.
        let rel: [f64; 3] = [p.at[0] - eye[0], p.at[1] - eye[1], p.at[2] - eye[2]];
        let up = FaceFrame::at_height(p.at[1]).sign_f64() * 0.01;
        // Level (the pipeline draws both sides: seen from above or below, on either face).
        quad(
            &mut out,
            |x, y| {
                let (u, v) = ((2.0 * x - 1.0) * half_len, (2.0 * y - 1.0) * half_wid);
                [
                    rel[0] + along[0] * u + across[0] * v,
                    rel[1] + up,
                    rel[2] + along[1] * u + across[1] * v,
                ]
            },
            |x, y| [(2.0 * x - 1.0) as f32, (2.0 * y - 1.0) as f32],
            [t, a, 0.0],
            p.look as u32 | KIND_FLECK << 8,
            p.seed,
        );
        n += 1;
    }
    (out, n)
}

/// The flecks' colours (linear) and outlines (`ragged`, `lumps`, `minPixels`), by `LIQUID_FLOWS`
/// index, in WGSL.
fn fleck_wgsl() -> String {
    let looks = dwell_look::waterflow::LIQUID_FLOWS;
    let colours: Vec<String> = looks
        .iter()
        .map(|l| {
            let [r, g, b] = [16, 8, 0].map(|k| {
                dwell_look::srgb_to_linear(f64::from((l.particle_color >> k) & 0xff) / 255.0) as f32
            });
            format!("vec3f({r:?}, {g:?}, {b:?})")
        })
        .collect();
    let shapes: Vec<String> = looks
        .iter()
        .map(|l| {
            format!(
                "vec4f({:?}, {:?}, {:?}, 0.0)",
                l.particle_ragged as f32, l.particle_lumps as f32, l.particle_min_pixels as f32
            )
        })
        .collect();
    let list = |v: Vec<String>, none: &str| {
        if v.is_empty() {
            none.to_string()
        } else {
            v.join(", ")
        }
    };
    format!(
        "const FLECK_COLOURS = array<vec3f, {n}>({});
const FLECK_SHAPES = array<vec4f, {n}>({});
fn fleck_hash(seed: u32, k: u32) -> f32 {{
    var h = seed * 747796405u + k * 2891336453u;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = h ^ (h >> 15u);
    return f32(h & 0xffffu) / 65535.0;
}}
// A fleck (crate::flecks): a scrap of foam, not a disc. Its quad is already drawn out along the
// flow; here its edge is broken into `lumps` lobes and finer tears (`ragged`, phases from its
// seed) and its inside mottled, at its opacity `alpha`; faded out where it is under `minPixels`
// wide on screen (`width_px`; gone at half: no shimmer far off). Lit as the water's surface is
// (the sky, the sun and moon by the shadow maps), premultiplied, never glowing.
fn fleck_colour(look: u32, uv: vec2f, alpha: f32, rel: vec3f, seed: u32, width_px: f32) -> vec4f {{
    let k = min(look, {last}u);
    let s = FLECK_SHAPES[k];
    let fine = smoothstep(0.5 * s.z, s.z, width_px);
    let ph = vec3f(fleck_hash(seed, 0u), fleck_hash(seed, 1u), fleck_hash(seed, 2u)) * 6.2831853;
    let th = atan2(uv.y, uv.x);
    let lobes = 0.55 * sin(s.y * th + ph.x) + 0.3 * sin((2.0 * s.y + 1.0) * th + ph.y)
        + 0.15 * sin(11.0 * th + ph.z);
    let edge = 1.0 - 0.4 * s.x * (0.5 + 0.5 * lobes);
    let d = length(uv) / edge;
    let mottle = 1.0 - 0.4 * s.x * (0.5 + 0.5 * sin(4.0 * uv.x + ph.y) * sin(5.0 * uv.y + ph.z));
    let a = (1.0 - smoothstep(0.55, 1.0, d)) * mottle * alpha * fine;
    if (a < 0.01) {{
        return vec4f(0.0);
    }}
    let y = frame.eye.x + rel.y;
    let up = face_up(face_at(y));
    var l = terrain_light(1.0, vec2f(1.0, 0.0));
    l.direct = shadow_light(rel, up, l.direct);
    let c = lambert_lit(FLECK_COLOURS[k], up, y, l);
    return vec4f(c * a, a);
}}
",
        list(colours, "vec3f(1.0)"),
        list(shapes, "vec4f(0.0)"),
        n = looks.len().max(1),
        last = looks.len().max(1) - 1,
    )
}

/// A portal near the eye whose motes draw this frame (BIFACIAL_WORLD.md §12.1): its shaft's axis
/// (world x, z), its mote look (index in `dwell_look::motes::MOTES`) and its seed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortalMotes {
    pub axis: [f64; 2],
    pub look: usize,
    pub seed: u32,
}

/// The portals within `MOTE_TUNABLES.draw_m` of `eye` (each one's crossing point, the axis at the
/// midplane), nearest first, with their look (by name: `look`) and a seed from their axis.
pub fn portals_near(axes: &[[f64; 2]], look: &str, eye: [f64; 3]) -> Vec<PortalMotes> {
    let Some(look) = dwell_look::motes::find(look) else {
        return Vec::new();
    };
    let r = dwell_look::motes::MOTE_TUNABLES.draw_m;
    let mid = FaceFrame::A.y(dwell_world::MIDPLANE_M);
    let d2 =
        |a: &[f64; 2]| (a[0] - eye[0]).powi(2) + (mid - eye[1]).powi(2) + (a[1] - eye[2]).powi(2);
    let mut near: Vec<&[f64; 2]> = axes.iter().filter(|a| d2(a) <= r * r).collect();
    near.sort_by(|a, b| d2(a).total_cmp(&d2(b)));
    near.into_iter()
        .map(|&axis| PortalMotes {
            axis,
            look,
            seed: cell_seed([axis[0].floor() as i32, 0, axis[1].floor() as i32]),
        })
        .collect()
}

/// The motes' quads at `seconds` (relative to `eye`, facing the camera of `basis`), at most
/// `MOTE_TUNABLES.max_motes`, a CPU adapter's few when not `animated`. Returns the vertices and
/// the motes drawn.
pub fn mote_quads(
    portals: &[PortalMotes],
    eye: [f64; 3],
    basis: &Basis,
    seconds: f64,
    animated: bool,
) -> (Vec<f32>, usize) {
    let mut out = Vec::new();
    let mut n = 0;
    let t = wrapped(seconds);
    for p in portals {
        let look = &dwell_look::motes::MOTES[p.look];
        let size = f64::from(look.size_m);
        for m in dwell_look::motes::portal_motes(look, p.axis, seconds, animated, p.seed) {
            if n >= dwell_look::motes::MOTE_TUNABLES.max_motes {
                return (out, n);
            }
            if m.brightness <= 0.01 {
                continue;
            }
            let rel: [f64; 3] = std::array::from_fn(|k| m.at[k] - eye[k]);
            quad(
                &mut out,
                |x, y| {
                    std::array::from_fn(|k| {
                        rel[k]
                            + (basis.right[k] * (2.0 * x - 1.0) + basis.up[k] * (2.0 * y - 1.0))
                                * size
                    })
                },
                |x, y| [(2.0 * x - 1.0) as f32, (2.0 * y - 1.0) as f32],
                [t, m.brightness, 0.0],
                p.look as u32 | KIND_MOTE << 8,
                p.seed,
            );
            n += 1;
        }
    }
    (out, n)
}
/// Vertices a quad.
#[cfg(test)]
const QUAD_VERTICES: usize = 6;

/// The time the shader animates with: seconds, wrapped (the noise is not periodic, so it jumps
/// once every wrap; f32 keeps its precision).
pub(super) fn wrapped(seconds: f64) -> f32 {
    seconds.rem_euclid(4096.0) as f32
}

/// One quad's six vertices: `corner(x, y)` its place for x, y in {0, 1}; `uv(x, y)` its quad
/// coordinates there.
pub(super) fn quad(
    out: &mut Vec<f32>,
    corner: impl Fn(f64, f64) -> [f64; 3],
    uv: impl Fn(f64, f64) -> [f32; 2],
    rest: [f32; 3],
    info: u32,
    seed: u32,
) {
    for (x, y) in [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0, 1.0),
        (0.0, 0.0),
        (1.0, 1.0),
        (0.0, 1.0),
    ] {
        let p = corner(x, y);
        let t = uv(x, y);
        out.extend([p[0] as f32, p[1] as f32, p[2] as f32, t[0], t[1]]);
        out.extend(rest);
        out.push(f32::from_bits(info));
        out.push(f32::from_bits(seed));
    }
}

/// The flames' quads at `seconds`, seen with `basis`, farthest first, in three runs: the glows
/// (added, never flagged), then the embers and the flames themselves (both flagged self-lit), so a
/// flame covers its glow and a nearer flame a farther one. Returns the vertices and the runs'
/// vertex counts (glows, embers).
pub fn quads(flames: &[Flame], basis: &Basis, seconds: f64) -> (Vec<f32>, usize, usize) {
    let mut order: Vec<&Flame> = flames.iter().collect();
    let d2 = |f: &Flame| f.rel.iter().map(|v| v * v).sum::<f64>();
    order.sort_by(|a, b| d2(b).total_cmp(&d2(a)).then(a.seed.cmp(&b.seed)));
    let t = wrapped(seconds);
    let mut glows = Vec::new();
    let mut embers = Vec::new();
    let mut bodies = Vec::new();
    for f in order {
        let look: &FlameLook = &FLAMES[f.look];
        let flicker = dwell_look::lights::flicker(
            seconds,
            f.seed,
            f64::from(f.source.flicker),
            f64::from(f.source.flicker_speed),
        );
        let height = look.height_m * height_factor(look, flicker);
        let b = billboard(f.face, basis.forward(), basis.up);
        // Laid out in the look's metres and scaled (the shading sees the look's own size).
        let sc = f.scale;
        let at = |x: f64, y: f64| -> [f64; 3] {
            std::array::from_fn(|k| f.rel[k] + (b.right[k] * x + b.up[k] * y) * sc)
        };
        let rest = [t, flicker as f32, height];
        let (half, below, above) = glow_extent(look, height);
        let (half, below, above) = (f64::from(half), f64::from(below), f64::from(above));
        quad(
            &mut glows,
            |x, y| at((2.0 * x - 1.0) * half, -below + y * (below + above)),
            |x, y| {
                [
                    ((2.0 * x - 1.0) * half) as f32,
                    (-below + y * (below + above)) as f32,
                ]
            },
            rest,
            f.look as u32 | KIND_GLOW << 8,
            f.seed,
        );
        // The embers: CPU-placed discs (none on a CPU adapter's still flames: `animated`).
        let size = f64::from(look.embers.size_m);
        for k in 0..look.embers.count {
            let (p, v) = dwell_look::flames::ember(look, k, height, t, f.seed);
            if v <= 0.01 {
                continue;
            }
            let (cx, cy) = (f64::from(p[0]), f64::from(p[1]));
            quad(
                &mut embers,
                |x, y| at(cx + (2.0 * x - 1.0) * size, cy + (2.0 * y - 1.0) * size),
                |x, y| [(2.0 * x - 1.0) as f32, (2.0 * y - 1.0) as f32],
                [t, v, height],
                f.look as u32 | KIND_EMBER << 8,
                f.seed,
            );
        }
        let w = f64::from(QUAD_HALF_WIDTH * look.width_m);
        quad(
            &mut bodies,
            |x, y| at((2.0 * x - 1.0) * w, y * f64::from(height)),
            |x, y| [(2.0 * x - 1.0) as f32, y as f32],
            rest,
            f.look as u32,
            f.seed,
        );
    }
    let n = glows.len() / VERTEX_FLOATS;
    let e = embers.len() / VERTEX_FLOATS;
    glows.extend(embers);
    glows.extend(bodies);
    (glows, n, e)
}

/// The flames' shader: the frame's lighting (`glow`, `frame_depth`, the frame uniforms) and
/// dwell-look's flame shading.
pub fn source(animated: bool) -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}\nconst FLAME_PEAK: f32 = {:?};\n{WGSL}",
        super::shaders::lighting_source(),
        dwell_look::flames::wgsl(animated),
        dwell_look::motes::wgsl(),
        fleck_wgsl(),
        precip_wgsl(),
        super::waterfalls::wgsl(),
        super::blasts::wgsl(),
        FLAME_TUNABLES.peak as f32,
    )
}

/// The CPU mirror of the shader's `flame_light`: the scene colour (linear) a flame of linear
/// colour `c` writes at `exposure`, so the canvas shows it as the tone curve shows `c` (its
/// brightest channel `FLAME_TUNABLES.peak` at most) at the reference exposure.
pub fn flame_light(c: [f32; 3], exposure: f32) -> [f32; 3] {
    let peak = c[0].max(c[1]).max(c[2]);
    let p = FLAME_TUNABLES.peak as f32;
    let k = if peak > p { p / peak } else { 1.0 };
    let enc = |x: f32| {
        if x <= 0.003_130_8 {
            x * 12.92
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        }
    };
    let dec = |x: f32| {
        if x <= 0.040_45 {
            x / 12.92
        } else {
            ((x.max(0.0) + 0.055) / 1.055).powf(2.4)
        }
    };
    let shown = super::water::aces(c.map(|v| v * k), 0.6).map(enc);
    super::water::inverse_aces(shown.map(dec), exposure)
}

const WGSL: &str = r"
struct FlameIn {
    @location(0) rel: vec3f,
    @location(1) uv: vec2f,
    @location(2) rest: vec3f,
    @location(3) info: u32,
    @location(4) seed: u32,
};

struct FlameVary {
    @builtin(position) clip: vec4f,
    @location(0) rel: vec3f,
    @location(1) uv: vec2f,
    // x the time (s), y the light's flicker factor, z the flame's height (m)
    @location(2) rest: vec3f,
    @location(3) @interpolate(flat) info: u32,
    @location(4) @interpolate(flat) seed: u32,
    // A blast's smoke or dust puff: the light at its centre (`puff_light`, render/blasts.rs), lit
    // once per puff here rather than per pixel; 0 for every other kind.
    @location(5) @interpolate(flat) lit: vec3f,
};

@vertex
fn flame_vs(v: FlameIn) -> FlameVary {
    var o: FlameVary;
    o.clip = frame.view_proj * vec4f(v.rel, 1.0);
    o.rel = v.rel;
    o.uv = v.uv;
    o.rest = v.rest;
    o.info = v.info;
    o.seed = v.seed;
    o.lit = vec3f(0.0);
    let kind = (v.info >> 8u) & 0xffu;
    if (kind == 8u || kind == 9u) {
        o.lit = puff_light(puff_centre(v.rel, v.uv, v.rest.z));
    }
    return o;
}

// What a flame of linear colour `c` gives off: as `glow` (render/lights.rs), its brightest channel
// FLAME_PEAK at most (`flame_light` in flames.rs mirrors it).
fn flame_light(c: vec3f) -> vec3f {
    let peak = max(max(c.r, c.g), c.b);
    let v = c * select(1.0, FLAME_PEAK / peak, peak > FLAME_PEAK);
    return inverse_display(srgb_encode(clamp(ACES_OUTPUT * rrt_odt_fit(ACES_INPUT * v), vec3f(0.0), vec3f(1.0))));
}

// The flame's, the glow's or an ember's colour, premultiplied: the flame over what is behind it,
// the glow and the embers added (alpha 0). All give off their colour whatever the light
// (`flame_light`, docs/LIGHTS.md §2).
fn flame_colour(i: FlameVary) -> vec4f {
    // A fleck's narrowest width on screen (px): its quad coordinates span 2 each way. Taken here,
    // before any branch, where derivatives are defined.
    let fw = fwidth(i.uv);
    let width_px = 2.0 / max(max(fw.x, fw.y), 1e-6);
    let look = flame_look(i.info & 0xffu);
    let kind = (i.info >> 8u) & 0xffu;
    if (kind == 1u) {
        let c = flame_glow(look, i.uv, i.rest.z, i.rest.y);
        if (max(max(c.r, c.g), c.b) < 1e-4) {
            discard;
        }
        return vec4f(flame_light(c), 0.0);
    }
    if (kind == 2u) {
        let c = flame_ember(look, i.uv, i.rest.y);
        if (max(max(c.r, c.g), c.b) < 0.02) {
            discard;
        }
        return vec4f(flame_light(c), 0.0);
    }
    if (kind == 13u) {
        // Rain or snow (dwell-look weather::fallers): lit, over what is behind.
        let c = precip_colour(i.info & 0xffu, i.uv, i.rest.y, i.rel);
        if (c.a < 0.01) {
            discard;
        }
        return c;
    }
    if (kind >= 8u) {
        // A blast's smoke, dust or fireball (render/blasts.rs): smoke and dust lit over what is
        // behind, the fireball added.
        let c = blast_colour(kind, i.info & 0xffu, i.uv, i.rest, i.rel, i.seed, i.info >> 16u, i.lit);
        if (max(c.a, max(max(c.r, c.g), c.b)) < 0.005) {
            discard;
        }
        return c;
    }
    if (kind >= 5u) {
        // A waterfall's sheet, foam or spray (render/waterfalls.rs): lit, over what is behind.
        let c = fall_colour(kind, i.info & 0xffu, i.uv, i.rest, i.rel);
        if (c.a < 0.01) {
            discard;
        }
        return c;
    }
    if (kind == 4u) {
        // A fleck on moving water (crate::flecks): lit, over what is behind.
        let c = fleck_colour(i.info & 0xffu, i.uv, i.rest.y, i.rel, i.seed, width_px);
        if (c.a < 0.01) {
            discard;
        }
        return c;
    }
    if (kind == 3u) {
        // A portal's mote (dwell-look motes.rs): added, self-lit, its look's index the low byte.
        let c = mote_shade(mote_look(i.info & 0xffu), i.uv, i.rest.y);
        if (max(max(c.r, c.g), c.b) < 0.02) {
            discard;
        }
        return vec4f(flame_light(c), 0.0);
    }
    let s = flame_shade(look, i.uv.x, i.uv.y, i.rest.x, i.seed);
    if (s.a < 0.004) {
        discard;
    }
    return vec4f(flame_light(s.rgb) * s.a, s.a);
}

// The view depth at a flame's (or an ember's) fragment, flagged self-lit (the time of day's
// desaturation leaves it alone) and uninked (no outline round it).
fn flame_depth(i: FlameVary) -> f32 {
    return self_lit_depth(frame_depth(view_depth(i.rel), false), true);
}

struct FlameOut {
    @location(0) color: vec4f,
};

// The colour into a pass with the colour target alone (the see-through water's half; the mask
// flagged the view depth before it).
@fragment
fn flame_fs(i: FlameVary) -> FlameOut {
    return FlameOut(flame_colour(i));
}

// The colour into a scene pass, the view depth's target not written (the glows).
@fragment
fn flame_scene_fs(i: FlameVary) -> SceneOut {
    var o: SceneOut;
    o.color = flame_colour(i);
    o.depth = 0.0;
    return o;
}

// The colour and the flagged view depth in one (the flames and embers into a scene pass without
// see-through water, and the arms').
@fragment
fn flame_lit_fs(i: FlameVary) -> SceneOut {
    var o: SceneOut;
    o.color = flame_colour(i);
    o.depth = flame_depth(i);
    return o;
}

// The mask, before see-through water draws over the pass: where the flame (or an ember) covers
// enough, the flagged view depth. Its colour target is not written.
@fragment
fn flame_mask_fs(i: FlameVary) -> SceneOut {
    let look = flame_look(i.info & 0xffu);
    if (((i.info >> 8u) & 0xffu) >= 4u) {
        discard;
    }
    if (((i.info >> 8u) & 0xffu) == 3u) {
        let c = mote_shade(mote_look(i.info & 0xffu), i.uv, i.rest.y);
        if (max(max(c.r, c.g), c.b) < 0.1) {
            discard;
        }
    } else if (((i.info >> 8u) & 0xffu) == 2u) {
        if (max(flame_ember(look, i.uv, i.rest.y).r, 0.0) < 0.1) {
            discard;
        }
    } else if (flame_shade(look, i.uv.x, i.uv.y, i.rest.x, i.seed).a < 0.35) {
        discard;
    }
    var o: SceneOut;
    o.color = vec4f(0.0);
    o.depth = flame_depth(i);
    return o;
}
";

/// Which flames a draw is for: the scene's (placed and other players') or your arms'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Scene,
    Arms,
}

/// The flames' pipelines and this frame's vertices.
pub struct FlameRenderer {
    mask: crate::render::pipeline::Lazy,
    scene: crate::render::pipeline::Lazy,
    lit: crate::render::pipeline::Lazy,
    colour_only: crate::render::pipeline::Lazy,
    vertices: wgpu::Buffer,
    capacity: u64,
    /// Per group, its glows' and its embers' and flames' vertex ranges.
    ranges: [(Range<u32>, Range<u32>); 2],
    /// Per group, where its mask's vertices end: the flames, embers and motes only. The flecks,
    /// waterfalls and blast puffs after them never flag the view depth (`flame_mask_fs` would
    /// discard every fragment of theirs), so the mask leaves them out: a chain of blasts' hundreds
    /// of big puffs were rasterised again only to be discarded (docs/DEV_TOOLS.md, Worst-case blasts).
    mask_ends: [u32; 2],
    /// Flames drawn this frame (telemetry).
    pub drawn: usize,
    /// Portal motes drawn this frame (telemetry).
    pub motes_drawn: usize,
    /// Flecks on moving water drawn this frame.
    pub flecks_drawn: usize,
    /// Waterfalls drawn this frame.
    pub falls_drawn: usize,
    /// Blast puffs drawn this frame.
    pub puffs_drawn: usize,
    /// What falls near the eye this frame (m of water a second, as snow) and the drops drawn.
    pub precip: (f64, bool),
    /// The raindrops' splashes (world point, age 0–1; `Scene::set_splashes`).
    pub splashes: Vec<([f64; 3], f32)>,
    /// The raindrops falling (each streak's centre, world m; `Scene::set_streaks`).
    pub streaks: Vec<[f64; 3]>,
    pub precip_drawn: usize,
    /// Whether the motes move (a CPU adapter draws its few, still: `cpu_count`).
    pub(crate) animated: bool,
}

const PREMULTIPLIED: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

impl FlameRenderer {
    /// Its pipelines, for the renderer's warm-up (pipeline.rs).
    pub(crate) fn pipelines(&self) -> [&crate::render::pipeline::Lazy; 4] {
        [&self.mask, &self.scene, &self.lit, &self.colour_only]
    }

    pub fn new(
        device: &wgpu::Device,
        frame_layout: &wgpu::BindGroupLayout,
        samples: u32,
        animated: bool,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flames"),
            source: wgpu::ShaderSource::Wgsl(source(animated).into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("flames"),
            bind_group_layouts: &[Some(frame_layout)],
            immediate_size: 0,
        });
        let attributes = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 12,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 20,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32,
                offset: 32,
                shader_location: 3,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Uint32,
                offset: 36,
                shader_location: 4,
            },
        ];
        // Made on first use (pipeline.rs, bug #71).
        let make = |label: &'static str,
                    fs: &'static str,
                    targets: Vec<Option<wgpu::ColorTargetState>>| {
            let (device, layout, module) = (device.clone(), layout.clone(), module.clone());
            crate::render::pipeline::Lazy::new(move || {
                let buffers = [Some(wgpu::VertexBufferLayout {
                    array_stride: VERTEX_BYTES,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })];
                crate::render::pipeline::create(
                    &device,
                    &wgpu::RenderPipelineDescriptor {
                        label: Some(label),
                        layout: Some(&layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some("flame_vs"),
                            compilation_options: Default::default(),
                            buffers: &buffers,
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(fs),
                            compilation_options: Default::default(),
                            targets: &targets,
                        }),
                        primitive: wgpu::PrimitiveState {
                            topology: wgpu::PrimitiveTopology::TriangleList,
                            cull_mode: None,
                            ..Default::default()
                        },
                        depth_stencil: Some(wgpu::DepthStencilState {
                            format: DEPTH,
                            depth_write_enabled: Some(false),
                            depth_compare: Some(DEPTH_COMPARE),
                            stencil: Default::default(),
                            bias: Default::default(),
                        }),
                        multisample: wgpu::MultisampleState {
                            count: samples,
                            ..Default::default()
                        },
                        multiview_mask: None,
                        cache: None,
                    },
                )
            })
        };
        let colour = |write: bool| wgpu::ColorTargetState {
            format: HDR,
            blend: Some(PREMULTIPLIED),
            write_mask: if write {
                wgpu::ColorWrites::ALL
            } else {
                wgpu::ColorWrites::empty()
            },
        };
        let view_depth = |write: bool| wgpu::ColorTargetState {
            format: VIEW_DEPTH,
            blend: None,
            write_mask: if write {
                wgpu::ColorWrites::ALL
            } else {
                wgpu::ColorWrites::empty()
            },
        };
        let mask = make(
            "flame mask",
            "flame_mask_fs",
            vec![Some(colour(false)), Some(view_depth(true))],
        );
        let scene = make(
            "flames",
            "flame_scene_fs",
            vec![Some(colour(true)), Some(view_depth(false))],
        );
        let lit = make(
            "flames (lit)",
            "flame_lit_fs",
            vec![Some(colour(true)), Some(view_depth(true))],
        );
        let colour_only = make("flames (water)", "flame_fs", vec![Some(colour(true))]);
        let capacity = 64;
        Self {
            mask,
            scene,
            lit,
            colour_only,
            vertices: vertex_buffer(device, capacity),
            capacity,
            ranges: [(0..0, 0..0), (0..0, 0..0)],
            mask_ends: [0, 0],
            drawn: 0,
            motes_drawn: 0,
            flecks_drawn: 0,
            falls_drawn: 0,
            puffs_drawn: 0,
            precip: (0.0, false),
            splashes: Vec::new(),
            streaks: Vec::new(),
            precip_drawn: 0,
            animated,
        }
    }

    /// This frame's flames: the scene's (`scene`) and your arms' (`arms`), and the portals' motes
    /// (`portals`, drawn with the scene's embers), at `seconds`, seen from `eye` with `basis`.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        basis: &Basis,
        scene: &[Flame],
        arms: Option<Flame>,
        portals: &[PortalMotes],
        flecks: &[crate::flecks::Fleck],
        falls: &[dwell_world::falls::Fall],
        puffs: &[crate::blasts::Puff],
        eye: [f64; 3],
        seconds: f64,
    ) {
        let mut scene: Vec<Flame> = scene.to_vec();
        let d2 = |f: &Flame| f.rel.iter().map(|v| v * v).sum::<f64>();
        scene.retain(|f| d2(f) <= FLAME_TUNABLES.draw_m * FLAME_TUNABLES.draw_m);
        scene.sort_by(|a, b| d2(a).total_cmp(&d2(b)));
        scene.truncate(FLAME_TUNABLES.max_flames);
        let (mut data, scene_glows, _) = quads(&scene, basis, seconds);
        let (motes, n) = mote_quads(portals, eye, basis, seconds, self.animated);
        data.extend(motes);
        self.motes_drawn = n;
        let scene_mask_end = (data.len() / VERTEX_FLOATS) as u32;
        // The flecks on moving water, a CPU adapter's few (`particle_cpu_count`).
        let max = dwell_look::waterflow::LIQUID_FLOWS
            .iter()
            .map(|l| {
                if self.animated {
                    l.particle_count
                } else {
                    l.particle_cpu_count
                }
            })
            .sum::<u32>() as usize;
        let (fl, fn_) = fleck_quads(flecks, eye, seconds, max);
        data.extend(fl);
        self.flecks_drawn = fn_;
        // The waterfalls near the eye (render/waterfalls.rs): a CPU adapter's still and sprayless.
        let (fq, nf) = super::waterfalls::fall_quads(falls, eye, basis, seconds, self.animated);
        data.extend(fq);
        self.falls_drawn = nf;
        // The blasts' smoke, dust and fireballs (render/blasts.rs).
        let (bq, nb) = super::blasts::blast_quads(puffs, eye, basis);
        data.extend(bq);
        self.puffs_drawn = nb;
        // Rain or snow near the eye (LIVING_WORLD.md release 1).
        let (pq, np) = precip_quads(
            self.precip.0,
            self.precip.1,
            &self.streaks,
            eye,
            basis,
            seconds,
            self.animated,
        );
        data.extend(pq);
        self.precip_drawn = np;
        let (sq, _) = splash_quads(&self.splashes, eye, self.animated);
        data.extend(sq);
        let scene_end = (data.len() / VERTEX_FLOATS) as u32;
        let (arms_data, arms_glows, _) = quads(arms.as_slice(), basis, seconds);
        data.extend(arms_data);
        let end = (data.len() / VERTEX_FLOATS) as u32;
        let g = scene_glows as u32;
        let a = scene_end + arms_glows as u32;
        self.ranges = [(0..g, g..scene_end), (scene_end..a, a..end)];
        self.mask_ends = [scene_mask_end, end];
        self.drawn = scene.len() + usize::from(arms.is_some());
        let count = u64::from(end);
        if count > self.capacity {
            self.capacity = count.next_power_of_two();
            self.vertices.destroy();
            self.vertices = vertex_buffer(device, self.capacity);
        }
        if !data.is_empty() {
            queue.write_buffer(&self.vertices, 0, bytemuck::cast_slice(&data));
        }
    }

    /// A group's vertices the mask draws: its embers, flames and motes (`mask_ends`).
    pub(super) fn mask_range(&self, group: Group) -> Range<u32> {
        let lit = &self.ranges[group as usize].1;
        lit.start..self.mask_ends[group as usize].clamp(lit.start, lit.end)
    }

    /// Whether a group has flames this frame.
    pub fn has(&self, group: Group) -> bool {
        !self.ranges[group as usize].1.is_empty()
    }

    /// The mask (into a scene pass with see-through water, after its opaque draws): the view
    /// depth flagged self-lit where the flames and their embers cover.
    pub fn draw_mask(&self, pass: &mut wgpu::RenderPass<'_>, group: Group, calls: &mut u32) {
        let lit = self.mask_range(group);
        if lit.is_empty() {
            return;
        }
        pass.set_pipeline(&self.mask);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(lit, 0..1);
        *calls += 1;
    }

    /// The colour: the glows then the embers and flames, into a scene pass (`scene`: the flames
    /// and embers flag the view depth as they draw) or the see-through water's half (colour target
    /// only, after `draw_mask`).
    pub fn draw_colour(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        group: Group,
        scene: bool,
        calls: &mut u32,
    ) {
        let (glows, lit) = self.ranges[group as usize].clone();
        if lit.is_empty() {
            return;
        }
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        if scene {
            pass.set_pipeline(&self.scene);
            pass.draw(glows, 0..1);
            pass.set_pipeline(&self.lit);
            pass.draw(lit, 0..1);
            *calls += 2;
        } else {
            pass.set_pipeline(&self.colour_only);
            pass.draw(glows.start..lit.end, 0..1);
            *calls += 1;
        }
    }
}

fn vertex_buffer(device: &wgpu::Device, capacity: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("flame vertices"),
        size: capacity * VERTEX_BYTES,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dwell_look::flames::flame_shade;

    fn torch() -> &'static dwell_blocks::LightInfo {
        dwell_blocks::light("dwell:torch").expect("the torch light")
    }

    fn basis() -> Basis {
        Basis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            back: [0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn a_portals_motes_draw_near_it_on_either_face_and_a_cpu_adapter_draws_its_few() {
        // BIFACIAL_WORLD.md §12.1: from a portal's axes and look name (worldgen data), the portals
        // within the draw distance of the eye, nearest first, on either face's side.
        let look = dwell_look::motes::MOTES[0];
        let axes = [[100.5, 200.5], [5000.5, 0.5]];
        for f in FaceFrame::under_test() {
            let eye = f.point([100.0, 20.0, 190.0]);
            let near = portals_near(&axes, look.name, eye);
            assert_eq!(near.len(), 1);
            assert_eq!(near[0].axis, axes[0]);
            let (v, n) = mote_quads(&near, eye, &basis(), 12.0, true);
            assert!(n > 0 && n <= look.count as usize);
            assert_eq!(v.len(), n * 6 * VERTEX_FLOATS);
            // Each a mote: its kind and look in the info.
            assert_eq!(v[8].to_bits() >> 8, KIND_MOTE);
            let (_, cpu) = mote_quads(&near, eye, &basis(), 12.0, false);
            assert!(cpu <= look.cpu_count as usize);
        }
        // Far from every portal (or an unknown look): none.
        assert!(portals_near(&axes, look.name, [0.0, 500.0, 0.0]).is_empty());
        assert!(portals_near(&axes, "test:none", [100.0, 0.0, 200.0]).is_empty());
    }

    #[test]
    fn the_shader_draws_a_mote_self_lit_and_masks_it() {
        // A mote is the embers' kind of quad: added in the colour, flagged in the mask.
        let colour = WGSL.split("fn flame_colour").nth(1).expect("the colour");
        assert!(colour.contains("if (kind == 3u)") && colour.contains("mote_shade(mote_look("));
        let mask = WGSL.split("fn flame_mask_fs").nth(1).expect("the mask");
        assert!(mask.contains("== 3u") && mask.contains("mote_shade("));
    }

    #[test]
    fn a_fleck_draws_one_flat_quad_on_the_water() {
        // docs/WATER_SURFACE_GRID.md §2c: a fleck lies on the surface (its quad level, a centimetre
        // over it), its liquid's size, faded in by its age.
        let look = &dwell_look::waterflow::LIQUID_FLOWS[0];
        let f = crate::flecks::Fleck {
            at: [10.0, 50.0, -4.0],
            age: look.particle_fade_in_s + 0.5,
            look: 0,
            vel: [1.5, 0.0],
            seed: 7,
        };
        let (v, n) = fleck_quads(&[f], [0.0, 48.0, 0.0], 3.0, 16);
        assert_eq!((n, v.len()), (1, QUAD_VERTICES * VERTEX_FLOATS));
        let (_, half_len, half_wid) = crate::flecks::fleck_shape(look, f.vel);
        for c in v.chunks_exact(VERTEX_FLOATS) {
            assert!((f64::from(c[1]) - 2.01).abs() < 1e-4, "level: {}", c[1]);
            assert!((f64::from(c[0]) - 10.0).abs() <= half_len + 1e-4);
            assert!((f64::from(c[2]) + 4.0).abs() <= half_wid + 1e-4);
            assert_eq!(c[9].to_bits(), 7, "its seed, for its outline");
        }
        let young = crate::flecks::Fleck { age: 0.0, ..f };
        assert_eq!(
            fleck_quads(&[young], [0.0; 3], 3.0, 16).1,
            0,
            "not yet faded in"
        );
        assert_eq!(
            fleck_quads(&[f], [0.0; 3], 3.0, 0).1,
            0,
            "none past the cap"
        );
    }

    #[test]
    fn a_fleck_is_drawn_out_along_its_current_and_not_in_slow_water() {
        // Owner, 2026-11-06: "perfect white circles on top of flowing water". A fleck's quad lies
        // along its current, longer along than across in fast water (round in slow), smaller than
        // the 0.1 m discs; one in water at or under `particle_from_ms` is not drawn.
        let look = &dwell_look::waterflow::LIQUID_FLOWS[0];
        let fleck = |vel: [f32; 2]| crate::flecks::Fleck {
            at: [0.0, 50.0, 0.0],
            age: 0.5 * look.particle_life_s,
            look: 0,
            vel,
            seed: 1,
        };
        // Flowing +z (along) at full speed: the quad spans more in z than in x.
        let (v, n) = fleck_quads(&[fleck([0.0, 1.5])], [0.0; 3], 0.0, 16);
        assert_eq!(n, 1);
        let span = |k: usize| {
            let c: Vec<f32> = v.chunks_exact(VERTEX_FLOATS).map(|c| c[k]).collect();
            f64::from(
                c.iter().cloned().fold(f32::MIN, f32::max)
                    - c.iter().cloned().fold(f32::MAX, f32::min),
            )
        };
        let (along, across) = (span(2), span(0));
        assert!(
            across < 0.2 - 1e-3,
            "smaller than the old discs: {across} m across"
        );
        assert!(
            along >= 2.0 * across,
            "drawn out along the flow: {along} by {across}"
        );
        // Just over the threshold: barely stretched; at it or under: not drawn.
        let (_, l, w) =
            crate::flecks::fleck_shape(look, [0.0, (look.particle_from_ms + 0.01) as f32]);
        assert!(l / w < 1.05, "slow water's are not stretched: {}", l / w);
        for s in [0.0, 0.5 * look.particle_from_ms, look.particle_from_ms] {
            assert_eq!(
                fleck_quads(&[fleck([s as f32, 0.0])], [0.0; 3], 0.0, 16).1,
                0,
                "{s} m/s"
            );
        }
    }

    #[test]
    fn the_fleck_shader_breaks_its_outline_lights_it_and_fades_it_by_footprint() {
        // Not a smooth disc: the outline by the seed's lobes; lit with the shadow maps as the
        // water's surface is; faded by its width on screen, taken where derivatives are defined.
        let src = fleck_wgsl();
        let body = src.split("fn fleck_colour").nth(1).expect("fleck_colour");
        assert!(body.contains("atan2(uv.y, uv.x)") && body.contains("fleck_hash(seed"));
        assert!(body.contains("shadow_light(rel, up"));
        assert!(body.contains("smoothstep(0.5 * s.z, s.z, width_px)"));
        let colour = WGSL.split("fn flame_colour").nth(1).expect("the colour");
        let first_if = colour.find("if (").expect("a branch");
        assert!(colour.find("fwidth(i.uv)").expect("the footprint") < first_if);
    }

    #[test]
    fn rain_and_snow_draw_their_drops_and_none_without_animation() {
        // face-a-only: drops round an eye on face A; dwell-look's own test covers both faces.
        let basis = Basis {
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            back: [0.0, 0.0, -1.0],
        };
        let eye = [10.0, 700.0, 10.0];
        let rate = 10.0 / 1000.0 / 3600.0;
        // rain draws the drops' streaks it is given (dwell-look `weather::rain_view`)
        let streaks = [[11.0, 705.0, 12.0], [9.0, 702.0, 8.0]];
        let (v, n) = precip_quads(rate, false, &streaks, eye, &basis, 2.0, true);
        assert!(n == 2 && v.len() == n * QUAD_VERTICES * VERTEX_FLOATS);
        let (_, s) = precip_quads(rate, true, &[], eye, &basis, 2.0, true);
        assert!(s > 0, "snow falls by its own fallers");
        assert_eq!(
            precip_quads(rate, false, &streaks, eye, &basis, 2.0, false).1,
            0
        );
        assert_eq!(
            precip_quads(0.0, false, &streaks, eye, &basis, 2.0, true).1,
            0
        );
    }

    #[test]
    fn the_shader_validates_in_both_tiers() {
        for animated in [true, false] {
            let module = naga::front::wgsl::parse_str(&source(animated)).expect("WGSL parses");
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .expect("WGSL validates");
        }
    }

    #[test]
    fn the_mask_flags_the_flame_self_lit_and_uninked() {
        // docs/LIGHTS.md §2, §6: the flame's pixels are flagged in the view depth, so the time of
        // day's desaturation leaves them alone (the composite's `scene_self_lit_at`) and the ink
        // draws no outline round them; the glows (`flame_scene_fs`) never write the view depth.
        let depth = WGSL
            .split("fn flame_depth")
            .nth(1)
            .expect("the flagged depth");
        assert!(
            depth.contains("return self_lit_depth(frame_depth(view_depth(i.rel), false), true);")
        );
        for entry in ["fn flame_mask_fs", "fn flame_lit_fs"] {
            let body = WGSL.split(entry).nth(1).expect(entry);
            let body = body.split("@fragment").next().unwrap();
            assert!(
                body.contains("o.depth = flame_depth(i);"),
                "{entry} flags the view depth"
            );
        }
        // The pipelines that run them write the view depth's target; the glows' does not.
        let src = include_str!("flames.rs");
        assert!(src.contains(
            "\"flame_mask_fs\",\n            vec![Some(colour(false)), Some(view_depth(true))]"
        ));
        assert!(src.contains(
            "\"flame_lit_fs\",\n            vec![Some(colour(true)), Some(view_depth(true))]"
        ));
        let scene = WGSL
            .split("fn flame_scene_fs")
            .nth(1)
            .expect("the scene entry");
        let scene = scene.split("@fragment").next().unwrap();
        assert!(!scene.contains("self_lit_depth"));
    }

    /// The hue (degrees) and saturation (HSV) of a display colour (0–1, sRGB-encoded).
    fn hue_sat(c: [f32; 3]) -> (f64, f64) {
        let [r, g, b] = c.map(f64::from);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let d = hi - lo;
        let h = if d <= 0.0 {
            0.0
        } else if hi == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if hi == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (h, if hi > 0.0 { d / hi } else { 0.0 })
    }

    #[test]
    fn the_flame_stays_lit_and_warm_by_day_at_night_and_in_a_cave() {
        // Owner (2026-10-21): "the flame should stay illuminated regardless of brightness since
        // it's the source of the light". The flame's colours (its body, mid-height, through the
        // CPU twin) through `glow`, the tone curve and the time of day's saturation, which a
        // flagged pixel skips (render/lights.rs's mirrors): by day, at midnight and at a bright
        // exposure the same warm, saturated colour, never cream.
        use super::super::lights::displayed;
        let look = &FLAMES[find("dwell:torch").expect("the torch's flame")];
        let sample = |solar: f64| {
            let s = dwell_look::daynight::DAY_NIGHT.sample(solar);
            (
                (dwell_look::DEFAULT_EXPOSURE * s.exposure) as f32,
                s.saturation as f32,
            )
        };
        let (day, day_sat) = sample(60.0);
        let (night, night_sat) = sample(-90.0);
        assert!(
            night_sat < 1.0,
            "moonlight is desaturated (the case that washed it to cream)"
        );
        for (x, y) in [(0.0, 0.12), (0.35, 0.3), (0.0, 0.5)] {
            let (c, a) = flame_shade(look, x, y, 0.0, 7, true);
            assert!(a > 0.9, "({x}, {y}) is in the flame");
            let show = |e: f32, s: f32| displayed(flame_light(c, e), e, s, true);
            let base = show(day, day_sat);
            for (when, e, s) in [
                ("noon", day, day_sat),
                ("midnight", night, night_sat),
                ("bright", 2.5, 1.0),
            ] {
                let shown = show(e, s);
                let (h, sat) = hue_sat(shown);
                assert!(
                    (5.0..60.0).contains(&h),
                    "({x}, {y}) {when}: hue {h:.0}° ({shown:?})"
                );
                assert!(
                    sat >= 0.3,
                    "({x}, {y}) {when}: saturation {sat:.2} ({shown:?})"
                );
                for k in 0..3 {
                    assert!(
                        (shown[k] - base[k]).abs() < 0.02,
                        "({x}, {y}) {when}: {shown:?} vs noon {base:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_placed_flame_rises_from_the_sticks_tip_no_wider_than_it() {
        // Owner (2026-10-21): "the flame extends sideways beyond the torch base which doesn't look
        // realistic at all, flame originated from the base not around it". The torch's upper tile
        // is a plain stick (no flame texels: nothing warm and bright), its tip the top of its
        // highest opaque row; the flame's base sits at that tip, and its bottom is no wider than
        // the tip (a small margin), whatever the noise does.
        let tile = dwell_blocks::info(dwell_blocks::require("dwell:torch_upper"))
            .textures
            .expect("textured")
            .side;
        let n = dwell_mesh::TILE as i64;
        let opaque = |x: i64, y: i64| dwell_mesh::texel_of(tile, x, y)[3] > 128;
        let row = (0..n)
            .rev()
            .find(|&y| (0..n).any(|x| opaque(x, y)))
            .expect("a stick");
        let px = (0..n).filter(|&x| opaque(x, row)).count();
        for y in 0..n {
            for x in 0..n {
                let t = dwell_mesh::texel_of(tile, x, y);
                let (hi, lo) = (t[0].max(t[1]).max(t[2]), t[0].min(t[1]).min(t[2]));
                assert!(
                    !(t[3] > 128 && hi > 170 && f64::from(hi - lo) > 0.6 * f64::from(hi)),
                    "a flame texel at ({x}, {y}): {t:?}"
                );
            }
        }
        // A cross's quad runs corner to corner (√2 m) over the tile's width; the cell's height
        // over its height (row 0 the bottom).
        let across = std::f64::consts::SQRT_2 / n as f64;
        let up = dwell_world::CELL[1] / n as f64;
        let tip = (row + 1) as f64 * up;
        let tip_width = px as f64 * across;
        let look = &FLAMES[find("dwell:torch").expect("the torch's flame")];
        assert!(
            (f64::from(look.base_m) - tip).abs() <= 1.5 * up,
            "the flame's base {} m at the stick's tip {tip} m",
            look.base_m
        );
        let half_quad = f64::from(QUAD_HALF_WIDTH * look.width_m);
        let mut widest = 0.0f64;
        for frame in 0..48 {
            let t = frame as f32 / 24.0;
            for y in [0.01f32, 0.04, 0.08] {
                for i in 0..=200 {
                    let x = i as f32 / 100.0 - 1.0;
                    if flame_shade(look, x, y, t, 11, true).1 > 0.05 {
                        widest = widest.max(f64::from(x.abs()) * half_quad * 2.0);
                    }
                }
            }
        }
        assert!(
            widest <= tip_width + 0.02,
            "the flame's bottom {widest:.3} m wide over the stick's tip {tip_width:.3} m"
        );
        assert!(
            widest > tip_width * 0.4,
            "it does rise from the tip ({widest:.3} m)"
        );
    }

    fn basis_of(face: FaceFrame, yaw: f64, pitch: f64) -> Basis {
        super::super::camera::aim(yaw, pitch, face, 0.0)
    }

    dwell_world::both_faces!(
        fn a_flames_quads_rise_along_its_faces_up_and_face_the_eye(f: FaceFrame) {
            let basis = basis_of(f, 30.0, -20.0);
            let flame = Flame {
                rel: f.vector([0.0, -0.5, -2.0]),
                face: f,
                look: find("dwell:torch").unwrap(),
                source: torch(),
                seed: 3,
                scale: 1.0,
            };
            let (v, glows, embers) = quads(&[flame], &basis, 1.0);
            assert_eq!(glows, QUAD_VERTICES, "one glow");
            assert_eq!(embers % QUAD_VERTICES, 0);
            assert_eq!(
                v.len() / VERTEX_FLOATS,
                glows + embers + QUAD_VERTICES,
                "and the flame"
            );
            let first = glows + embers;
            let at = |i: usize| -> [f64; 3] {
                std::array::from_fn(|k| f64::from(v[i * VERTEX_FLOATS + k]))
            };
            // The flame quad (vertices 6..12): its top corners (uv.y 1) over its base along the
            // face's up, and every corner on the plane facing the view.
            let up = f.up();
            let fwd = basis.forward();
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            for i in first..first + QUAD_VERTICES {
                let uv_y = v[i * VERTEX_FLOATS + 4];
                let p = at(i);
                let d: [f64; 3] = std::array::from_fn(|k| p[k] - flame.rel[k]);
                if uv_y > 0.5 {
                    assert!(dot(d, up) > 0.2, "the top rises along the face's up: {d:?}");
                } else {
                    assert!(dot(d, up).abs() < 1e-5);
                }
                assert!(dot(d, fwd).abs() < 1e-5, "on the view plane");
            }
        }
    );

    dwell_world::both_faces!(
        fn a_placed_torch_burns_on_its_stick(f: FaceFrame) {
            // A placed torch (two cells): the flame's base `base_m` over its upper cell's floor,
            // face-locally, and none past the draw distance.
            let mut w = dwell_world::VoxelWorld::new(dwell_world::empty_generator(), None);
            w.enable_light();
            let ground = f.cell([3, 30, 3]);
            w.set_voxel(
                ground[0],
                ground[1],
                ground[2],
                dwell_blocks::require("dwell:stone"),
            );
            let lower = f.cell([3, 31, 3]);
            let upper = f.cell([3, 32, 3]);
            w.set_voxel(
                lower[0],
                lower[1],
                lower[2],
                dwell_blocks::require("dwell:torch"),
            );
            w.set_voxel(
                upper[0],
                upper[1],
                upper[2],
                dwell_blocks::require("dwell:torch_upper"),
            );
            w.light_edited(&[ground, lower, upper]);
            // pos_of_cell is the cell's world corner; face-locally its floor is the lower end.
            let y0 = dwell_world::pos_of_cell(upper)[1];
            let cell_floor = f.y(y0).min(f.y(y0 + dwell_world::CELL[1]));
            let eye = f.point([3.5, cell_floor + 1.6, 6.0]);
            let flames = placed_flames(&w, eye);
            assert_eq!(flames.len(), 1, "the upper cell burns");
            let look = &FLAMES[find("dwell:torch").unwrap()];
            let base = f.point(flames[0].base);
            assert!((base[0] - 3.5).abs() < 1e-9 && (base[2] - 3.5).abs() < 1e-9);
            assert!(
                (base[1] - cell_floor - f64::from(look.base_m)).abs() < 1e-6,
                "{base:?} over {cell_floor}"
            );
            assert_eq!(flames[0].face, f);
            assert_eq!(flames[0].seed, cell_seed(upper));
            let far = f.point([3.5, cell_floor, 3.5 + FLAME_TUNABLES.draw_m + 4.0]);
            assert!(placed_flames(&w, far).is_empty());
        }
    );
}
