//! Weather as the water's source (docs/proposals/LIVING_WORLD.md; owner, 2026-12-13: "We should be
//! using weather systems to drive snow, snow melt, and rain to be the source of the water"): rain
//! and snow from the clouds' weather field (`crate::weather_field`, docs/CLOUDS.md §11) over the
//! climate's temperature, as pure rules over data (CLAUDE.md "simulations are pure data"): the
//! server's far water steps soil, snow and runoff by them; clients draw what falls by the same
//! rules, so they agree with nothing sent. Data: `shared/weather/weather.json` → `weather.gen.rs`.

#[path = "weather.gen.rs"]
mod generated;
pub use generated::WEATHER;

/// The weather's rules data (`shared/weather/weather.json`; each field's meaning is in its
/// `$comment`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherData {
    pub rain_from: f64,
    pub rain_max_mm_h: f64,
    pub rain_power: f64,
    pub depth_weight: f64,
    pub snow_below_c: f64,
    pub melt_mm_per_degree_day: f64,
    pub evaporation_mm_per_day: f64,
    pub soil_loam_m: f64,
    pub soil_shore_m: f64,
    pub soil_rock_m: f64,
    pub rock_slope: f64,
    pub shore_above_sea_m: f64,
    pub step_s: f64,
    pub view_radius_m: f64,
    pub view_height_m: f64,
    pub drops_per_mm_h: f64,
    pub max_drops: f64,
    pub rain_speed_ms: f64,
    pub rain_length_m: f64,
    /// Raindrop splashes on the ground and water near the eye (GROUND_WATER.md): within how far
    /// (m), each living how long (s) and how big (m).
    pub splash_radius_m: f64,
    pub splash_life_s: f64,
    pub splash_size_m: f64,
    /// The drops' schedule ([`drop_in`]): a cell this wide (m) with at most one drop a cycle this
    /// long (s), its ring spreading over the cycle.
    pub ripple_cell_m: f64,
    pub ripple_life_s: f64,
    pub rain_width_m: f64,
    pub snow_speed_ms: f64,
    pub flake_size_m: f64,
    pub snow_drift_m: f64,
    pub cover_dry_humidity: f64,
    pub cover_dry: f64,
    pub cover_rain: f64,
}

/// The sky's cloud cover over a place with weather `humidity` (the 2D deck's coverage): `cover_dry`
/// in dry air, `cover_rain` where it rains, eased between, so the clouds overhead follow the storms.
pub fn storm_cover(w: &WeatherData, humidity: f64) -> f64 {
    let lo = w.cover_dry_humidity;
    let t = ((humidity - lo) / (w.rain_from - lo).max(1e-6)).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    w.cover_dry + (w.cover_rain - w.cover_dry) * s
}

/// One drop or flake near the eye (a view of the weather, drawn by clients): where it is (world
/// m) and whether it is snow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Faller {
    pub at: [f64; 3],
    pub snow: bool,
}

/// The rain's drops (owner, 2026-12-15: "Rain drop ripples don't seem to align with the rain drops
/// hitting the ground?"): one schedule the streaks, the splashes and the water's rings all read, so
/// each ring spreads where a streak lands. The world's x and z are cut into square cells
/// ([`drop_cell_m`], `rippleCellM` adjusted to divide [`DROP_WRAP_M`], the water shader's wrap, so
/// the shader's wrapped cells are the same cells); each cell has at most one drop a cycle of
/// `rippleLifeS` (its cycles offset by a hash of the cell), landing at a hashed point in it, on the
/// share of the cycles ([`drop_density`]) that lands the rain's streaks (`dropsPerMmH`, at most
/// `maxDrops`, in the view box). The shader's twin is [`drops_wgsl`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    /// Where it lands: world x and z (m).
    pub at: [f64; 2],
    /// When it lands (s, on the caller's clock: the render clock, as the shader's).
    pub land_s: f64,
    /// Its cell (x, z, as wrapped) and cycle: a key for the caller's caches.
    pub key: (u32, u32, i64),
}

/// The wrap of the drops' cells (m): the water shader's (`render/water.rs` `WRAP_M`).
pub const DROP_WRAP_M: f64 = 1024.0;

/// The drops' cells across the wrap.
pub fn drop_cells(w: &WeatherData) -> u32 {
    (DROP_WRAP_M / w.ripple_cell_m.max(0.01)).round().max(1.0) as u32
}

/// A drop cell's width (m): `rippleCellM` adjusted to divide [`DROP_WRAP_M`].
pub fn drop_cell_m(w: &WeatherData) -> f64 {
    DROP_WRAP_M / f64::from(drop_cells(w))
}

/// The share of a cell's cycles with a drop under rain `rate` (m a second; none in snow): the
/// streaks' count (`dropsPerMmH` a mm an hour, at most `maxDrops`) over the view box's ground,
/// each falling `viewHeightM` at `rainSpeedMs`, times a cell's area and cycle; at most 1.
pub fn drop_density(w: &WeatherData, rate: f64, snow: bool) -> f64 {
    if snow || rate <= 0.0 {
        return 0.0;
    }
    let mm_h = rate * 1000.0 * 3600.0;
    let streaks = (mm_h * w.drops_per_mm_h).min(w.max_drops).max(0.0);
    let ground = (2.0 * w.view_radius_m).powi(2);
    let fall_s = w.view_height_m / w.rain_speed_ms.max(0.01);
    let per_m2_s = streaks / (ground * fall_s);
    let cell = drop_cell_m(w);
    (per_m2_s * cell * cell * w.ripple_life_s).min(1.0)
}

/// A number in [0, 1) for drop cell (`x`, `z`, wrapped), `cycle` and `k`; [`drops_wgsl`]'s
/// `drop_hash` is its twin, bit for bit.
fn drop_hash(x: u32, z: u32, cycle: u32, k: u32) -> f64 {
    let mut h = x.wrapping_mul(0x8da6_b343)
        ^ z.wrapping_mul(0xd816_3841)
        ^ cycle.wrapping_mul(0xcb1a_b31f)
        ^ k.wrapping_mul(0x9e37_79b9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    f64::from(h) / 4_294_967_296.0
}

/// The drop of world cell (`cx`, `cz`) in its `cycle`, if it has one at `density`.
pub fn drop_in(w: &WeatherData, [cx, cz]: [i64; 2], cycle: i64, density: f64) -> Option<Drop> {
    let n = i64::from(drop_cells(w));
    let (x, z) = (cx.rem_euclid(n) as u32, cz.rem_euclid(n) as u32);
    let c = cycle as u32;
    if drop_hash(x, z, c, 1) >= density {
        return None;
    }
    let cell = drop_cell_m(w);
    let phase = drop_hash(x, z, 0, 0);
    Some(Drop {
        at: [
            (cx as f64 + 0.15 + 0.7 * drop_hash(x, z, c, 2)) * cell,
            (cz as f64 + 0.15 + 0.7 * drop_hash(x, z, c, 3)) * cell,
        ],
        land_s: (cycle as f64 - phase) * w.ripple_life_s,
        key: (x, z, cycle),
    })
}

/// The drops landing from `from_s` to `to_s` (the render clock) within `radius` (m, a square) of
/// world x, z `centre` under rain `rate` (m a second; none in snow).
pub fn drops(
    w: &WeatherData,
    rate: f64,
    snow: bool,
    centre: [f64; 2],
    radius: f64,
    (from_s, to_s): (f64, f64),
) -> Vec<Drop> {
    let density = drop_density(w, rate, snow);
    if density <= 0.0 || to_s < from_s {
        return Vec::new();
    }
    let cell = drop_cell_m(w);
    let n = i64::from(drop_cells(w));
    let life = w.ripple_life_s;
    let lo = |v: f64| ((v - radius) / cell).floor() as i64;
    let hi = |v: f64| ((v + radius) / cell).floor() as i64;
    let mut out = Vec::new();
    for cz in lo(centre[1])..=hi(centre[1]) {
        for cx in lo(centre[0])..=hi(centre[0]) {
            let phase = drop_hash(cx.rem_euclid(n) as u32, cz.rem_euclid(n) as u32, 0, 0);
            let first = (from_s / life + phase).floor() as i64;
            let last = (to_s / life + phase).floor() as i64;
            for cycle in first..=last {
                if let Some(d) = drop_in(w, [cx, cz], cycle, density)
                    && (from_s..=to_s).contains(&d.land_s)
                    && (d.at[0] - centre[0]).abs() <= radius
                    && (d.at[1] - centre[1]).abs() <= radius
                {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// What the rain's drops look like round the eye at render time `t` (GROUND_WATER.md): each drop
/// landing within `fallS` (`viewHeightM` at `rainSpeedMs`) a streak falling onto its spot, its
/// centre's world point; each landed within `splashLifeS` and `splashRadiusM` a splash there (world
/// point, age 0–1). `surface(drop)` finds where it lands (world point; none: nowhere loaded), and
/// may cache by [`Drop::key`]. `eye` is world m on face `face`; none in snow.
pub fn rain_view(
    w: &WeatherData,
    rate: f64,
    snow: bool,
    eye: [f64; 3],
    face: dwell_world::FaceFrame,
    t: f64,
    mut surface: impl FnMut(&Drop) -> Option<[f64; 3]>,
) -> RainView {
    let mut out = RainView::default();
    let speed = w.rain_speed_ms.max(0.01);
    let fall_s = w.view_height_m / speed;
    let life = w.splash_life_s.max(0.01);
    for d in drops(
        w,
        rate,
        snow,
        [eye[0], eye[2]],
        w.view_radius_m,
        (t - life, t + fall_s),
    ) {
        let Some(at) = surface(&d) else {
            continue;
        };
        if d.land_s > t {
            let up = speed * (d.land_s - t) + 0.5 * w.rain_length_m;
            let lift = face.vector([0.0, up, 0.0]);
            out.streaks.push(std::array::from_fn(|k| at[k] + lift[k]));
        } else if (d.at[0] - eye[0]).hypot(d.at[1] - eye[2]) <= w.splash_radius_m {
            out.splashes.push((at, ((t - d.land_s) / life) as f32));
        }
        out.keys.push(d.key);
    }
    out
}

/// [`rain_view`]'s result: the streaks (each one's centre, world m), the splashes (world point,
/// age 0–1) and the keys of the drops it drew (for the caller's cache).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RainView {
    pub streaks: Vec<[f64; 3]>,
    pub splashes: Vec<([f64; 3], f32)>,
    pub keys: Vec<(u32, u32, i64)>,
}

/// The drops' rings in WGSL (the water shader's and the wet ground's; GROUND_WATER.md): `drop_hash`
/// as [`drop_in`]'s, bit for bit, and `drop_rings(xz, t, density, cell, life, cells)` → the slope
/// (x, z) the rings of the drops round wrapped world point `xz` add at render time `t`.
pub fn drops_wgsl() -> &'static str {
    r"
fn drop_hash(x: u32, z: u32, cycle: u32, k: u32) -> f32 {
    var h = (x * 0x8da6b343u) ^ (z * 0xd8163841u) ^ (cycle * 0xcb1ab31fu) ^ (k * 0x9e3779b9u);
    h ^= h >> 16u;
    h *= 0x7feb352du;
    h ^= h >> 15u;
    h *= 0x846ca68bu;
    h ^= h >> 16u;
    return f32(h) / 4294967296.0;
}

fn drop_rings(xz: vec2f, t: f32, density: f32, cell: f32, life: f32, cells: f32) -> vec2f {
    let n = i32(cells);
    let base = vec2i(floor(xz / cell));
    var slope = vec2f(0.0);
    for (var dz = -1; dz <= 1; dz++) {
        for (var dx = -1; dx <= 1; dx++) {
            let c = base + vec2i(dx, dz);
            let w = vec2u(u32(((c.x % n) + n) % n), u32(((c.y % n) + n) % n));
            let phase = drop_hash(w.x, w.y, 0u, 0u);
            let cycle = i32(floor(t / life + phase));
            let k = bitcast<u32>(cycle);
            if (drop_hash(w.x, w.y, k, 1u) >= density) {
                continue;
            }
            let centre = (vec2f(c) + 0.15 + 0.7 * vec2f(drop_hash(w.x, w.y, k, 2u), drop_hash(w.x, w.y, k, 3u))) * cell;
            let age = t / life - (f32(cycle) - phase);
            let d = xz - centre;
            let r = length(d);
            let ring = age * 0.6 * cell;
            let width = 0.05 * cell;
            let f = exp(-((r - ring) * (r - ring)) / (width * width)) * (1.0 - age);
            if (r > 1e-4) {
                slope += d / r * f * sin((r - ring) / width * 3.0);
            }
        }
    }
    return slope * 0.7;
}
"
}

/// What is falling round `eye` (world m) on face `face` at `seconds` (any steady clock) under
/// `rate` (m of water a second) as snow (rain falls by [`drops`]): each drop has a place fixed in the world, folded
/// into the box `view_radius_m` round the eye and `view_height_m` tall, so it doesn't swim as the eye
/// turns or walks; it falls toward the face's ground at its speed, a flake swaying. Their count is
/// `drops_per_mm_h` a mm/h, at most `max_drops`.
pub fn fallers(
    w: &WeatherData,
    eye: [f64; 3],
    face: dwell_world::FaceFrame,
    rate: f64,
    snow: bool,
    seconds: f64,
) -> Vec<Faller> {
    let mm_h = rate * 1000.0 * 3600.0;
    let n = (mm_h * w.drops_per_mm_h).min(w.max_drops).max(0.0) as u32;
    let (r, h) = (w.view_radius_m, w.view_height_m);
    let local = face.point(eye);
    let wrap = |v: f64, span: f64| v - span * (v / span).floor();
    let speed = if snow {
        w.snow_speed_ms
    } else {
        w.rain_speed_ms
    };
    (0..n)
        .map(|i| {
            let hx = hash(i, 1) * 2.0 * r;
            let hz = hash(i, 2) * 2.0 * r;
            let hy = hash(i, 3) * h;
            let sway = if snow {
                w.snow_drift_m * (seconds * 0.7 + hash(i, 4) * std::f64::consts::TAU).sin()
            } else {
                0.0
            };
            let x = local[0] - r + wrap(hx - (local[0] - r) + sway, 2.0 * r);
            let z = local[2] - r + wrap(hz - (local[2] - r), 2.0 * r);
            let y = local[1] - 0.5 * h + wrap(hy - speed * seconds - (local[1] - 0.5 * h), h);
            Faller {
                at: face.point([x, y, z]),
                snow,
            }
        })
        .collect()
}

/// A number in [0, 1) from `i` and `k`.
fn hash(i: u32, k: u32) -> f64 {
    let mut h = i
        .wrapping_mul(747_796_405)
        .wrapping_add(k.wrapping_mul(2_891_336_453));
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    f64::from(h) / 4_294_967_296.0
}

/// What falls at a place and moment: the rate (m of water per real second) and whether as snow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Precip {
    pub rate: f64,
    pub snow: bool,
}

/// The storms' clock (s): the world's seconds on the game clock (owner, 2026-12-13: "Life on the
/// game clock, water real-time"), so a storm crosses the land as fast as the day turns.
pub fn storm_seconds(world_s: f64, day_length_s: f64) -> f64 {
    world_s * 86_400.0 / day_length_s.max(1.0)
}

/// What falls under weather cell `c` where the ground is `celsius` °C: rain past `rain_from`
/// humidity, heavier toward 1 and the deeper the cloud (its depth within `depth_range`), as snow
/// below `snow_below_c`.
pub fn precipitation(
    w: &WeatherData,
    c: &crate::weather_field::WeatherCell,
    depth_range: (f64, f64),
    celsius: f64,
) -> Precip {
    if c.humidity <= w.rain_from {
        return Precip::default();
    }
    let wet = ((c.humidity - w.rain_from) / (1.0 - w.rain_from)).clamp(0.0, 1.0);
    let (lo, hi) = depth_range;
    let deep = if hi > lo {
        ((c.depth - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let scale = (1.0 - w.depth_weight) + w.depth_weight * deep;
    Precip {
        rate: w.rain_max_mm_h / 1000.0 / 3600.0 * wet.powf(w.rain_power) * scale,
        snow: celsius < w.snow_below_c,
    }
}

/// The water (m) ground holds before rain runs off: bare rock where it is steeper than
/// `rock_slope` (rise per run), shore sand within `shore_above_sea_m` over sea level, else loam.
/// `height_over_sea` in m.
pub fn soil_capacity(w: &WeatherData, height_over_sea: f64, slope: f64) -> f64 {
    if slope > w.rock_slope {
        w.soil_rock_m
    } else if height_over_sea < w.shore_above_sea_m {
        w.soil_shore_m
    } else {
        w.soil_loam_m
    }
}

/// A snowpack's melt (m of water) over `game_days` at `celsius` (none at or below 0 °C).
pub fn melt(w: &WeatherData, celsius: f64, game_days: f64) -> f64 {
    w.melt_mm_per_degree_day / 1000.0 * celsius.max(0.0) * game_days
}

/// The soil's drying (m of water) over `game_days` at `celsius` (none at or below 0 °C).
pub fn evaporation(w: &WeatherData, celsius: f64, game_days: f64) -> f64 {
    if celsius <= 0.0 {
        0.0
    } else {
        w.evaporation_mm_per_day / 1000.0 * game_days
    }
}

#[cfg(test)]
mod tests {

    // face-a-only: x and z are the same on both faces; the streaks' rise is face-local (below).
    #[test]
    fn each_drop_falls_onto_its_spot_and_splashes_and_rings_there() {
        //! Owner, 2026-12-15: "Rain drop ripples don't seem to align with the rain drops hitting
        //! the ground?" The streaks, splashes and rings were three unrelated hashes. Now one
        //! schedule: a drop's streak falls straight onto the spot where it splashes, and the
        //! shader's rings (`drop_rings`, the same cells and hash) centre on the same spots.
        let w = WEATHER;
        let mm = 1.0 / 1000.0 / 3600.0;
        let f = FaceFrame::A;
        let eye = [100.3, 700.0, -40.6];
        let ground = |d: &Drop| Some([d.at[0], 690.0, d.at[1]]);
        let rate = 10.0 * mm;
        let t0 = 50.0;
        let before = rain_view(&w, rate, false, eye, f, t0, ground);
        assert!(!before.streaks.is_empty(), "streaks fall");
        let speed = w.rain_speed_ms;
        let mut matched = 0;
        for s in &before.streaks {
            // when this streak's foot reaches the ground it splashes at the same x, z
            let land = t0 + (s[1] - 0.5 * w.rain_length_m - 690.0) / speed;
            assert!(land > t0 - 1e-9);
            if (s[0] - eye[0]).hypot(s[2] - eye[2]) > w.splash_radius_m - 0.5 {
                continue;
            }
            let then = rain_view(&w, rate, false, eye, f, land + 0.01, ground);
            assert!(
                then.splashes
                    .iter()
                    .any(|(p, _)| (p[0] - s[0]).abs() < 1e-9 && (p[2] - s[2]).abs() < 1e-9),
                "the streak at {s:?} splashes where it lands"
            );
            matched += 1;
            if matched > 20 {
                break;
            }
        }
        assert!(matched > 5, "{matched}");
        // every drop lies inside its cell, and lands in the cycle it belongs to
        let cell = drop_cell_m(&w);
        for d in drops(&w, rate, false, [eye[0], eye[2]], 10.0, (t0, t0 + 3.0)) {
            let n = i64::from(drop_cells(&w));
            let cx = (d.at[0] / cell).floor() as i64;
            assert_eq!(cx.rem_euclid(n) as u32, d.key.0, "in its cell");
            assert!((t0..=t0 + 3.0).contains(&d.land_s));
        }
        // heavier rain lands more drops; none in snow or without rain
        let n = |r: f64| drops(&w, r, false, [0.0, 0.0], 10.0, (0.0, 2.0)).len();
        assert!(n(2.0 * mm) > 0 && n(20.0 * mm) > n(2.0 * mm));
        assert!(drops(&w, rate, true, [0.0, 0.0], 10.0, (0.0, 2.0)).is_empty());
        assert!(drops(&w, 0.0, false, [0.0, 0.0], 10.0, (0.0, 2.0)).is_empty());
        // the cells divide the shader's wrap
        assert!((cell * f64::from(drop_cells(&w)) - DROP_WRAP_M).abs() < 1e-9);
    }

    dwell_world::both_faces!(
        fn a_streak_falls_toward_its_faces_ground(f: FaceFrame) {
            let w = WEATHER;
            let eye = f.point([10.0, 700.0, 10.0]);
            let ground_y = f.y(690.0);
            let v = rain_view(
                &w,
                10.0 / 1000.0 / 3600.0,
                false,
                eye,
                f,
                20.0,
                |d: &Drop| Some([d.at[0], ground_y, d.at[1]]),
            );
            assert!(!v.streaks.is_empty());
            for s in &v.streaks {
                assert!(f.point(*s)[1] > 690.0, "above the face's ground: {s:?}");
            }
        }
    );

    use super::*;
    use crate::weather_field::WeatherCell;
    #[allow(unused_imports)] // used through the both_faces! modules' `use super::*`
    use dwell_world::FaceFrame;

    fn cell(humidity: f64, depth: f64) -> WeatherCell {
        WeatherCell {
            humidity,
            kind: 0.5,
            lift: 0.0,
            depth,
        }
    }

    // face-a-only: rules over numbers; nothing depends on which way is up.
    #[test]
    fn it_rains_only_past_the_threshold_and_harder_toward_saturation() {
        let w = WEATHER;
        let r = |h: f64| precipitation(&w, &cell(h, 1.0), (0.5, 1.0), 10.0).rate;
        assert_eq!(r(w.rain_from), 0.0);
        assert_eq!(r(0.1), 0.0);
        assert!(r(0.8) > 0.0 && r(0.8) < r(0.95));
        let full = w.rain_max_mm_h / 1000.0 / 3600.0;
        assert!((r(1.0) - full).abs() < 1e-12, "{} vs {full}", r(1.0));
    }

    // face-a-only: as above.
    #[test]
    fn deeper_clouds_rain_more_and_cold_makes_snow() {
        let w = WEATHER;
        let shallow = precipitation(&w, &cell(0.9, 0.5), (0.5, 1.0), 10.0);
        let deep = precipitation(&w, &cell(0.9, 1.0), (0.5, 1.0), 10.0);
        assert!(deep.rate > shallow.rate && !deep.snow);
        assert!(precipitation(&w, &cell(0.9, 1.0), (0.5, 1.0), -5.0).snow);
    }

    dwell_world::both_faces!(
        fn what_falls_stays_round_the_eye_and_falls(f: FaceFrame) {
            let w = WEATHER;
            let eye = f.point([100.5, 700.0, -40.0]);
            let rate = 10.0 / 1000.0 / 3600.0; // 10 mm/h
            let a = fallers(&w, eye, f, rate, false, 3.0);
            assert_eq!(
                a.len() as f64,
                (10.0 * w.drops_per_mm_h).min(w.max_drops).floor()
            );
            for d in &a {
                let p = f.point(d.at);
                let e = f.point(eye);
                assert!(
                    (p[0] - e[0]).abs() <= w.view_radius_m + 1e-6
                        && (p[2] - e[2]).abs() <= w.view_radius_m + 1e-6
                );
                assert!((p[1] - e[1]).abs() <= 0.5 * w.view_height_m + 1e-6);
            }
            // A moment later each drop is lower (face-locally), unless it wrapped to the top.
            let b = fallers(&w, eye, f, rate, false, 3.05);
            let fell = a
                .iter()
                .zip(&b)
                .filter(|(x, y)| f.point(y.at)[1] < f.point(x.at)[1])
                .count();
            assert!(fell * 10 > a.len() * 9, "{fell} of {} fell", a.len());
            assert!(fallers(&w, eye, f, 0.0, false, 3.0).is_empty());
        }
    );

    // face-a-only: as above.
    #[test]
    fn the_sky_is_overcast_where_it_rains_and_clearer_in_dry_air() {
        let w = WEATHER;
        assert_eq!(storm_cover(&w, 0.0), w.cover_dry);
        assert_eq!(storm_cover(&w, w.rain_from), w.cover_rain);
        assert_eq!(storm_cover(&w, 1.0), w.cover_rain);
        let mid = storm_cover(&w, 0.5 * (w.cover_dry_humidity + w.rain_from));
        assert!(mid > w.cover_dry && mid < w.cover_rain);
    }

    // face-a-only: as above.
    #[test]
    fn soil_holds_by_ground_and_melt_and_drying_need_warmth() {
        let w = WEATHER;
        assert_eq!(soil_capacity(&w, 100.0, 0.1), w.soil_loam_m);
        assert_eq!(soil_capacity(&w, 1.0, 0.1), w.soil_shore_m);
        assert_eq!(soil_capacity(&w, 100.0, 2.0), w.soil_rock_m);
        assert_eq!(melt(&w, -3.0, 1.0), 0.0);
        assert!(melt(&w, 5.0, 1.0) > 0.0);
        assert_eq!(evaporation(&w, 0.0, 1.0), 0.0);
        assert!(
            (evaporation(&w, 20.0, 2.0) - 2.0 * w.evaporation_mm_per_day / 1000.0).abs() < 1e-12
        );
        assert!((storm_seconds(100.0, 1200.0) - 7200.0).abs() < 1e-9);
    }
}
