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
    /// Raindrop splashes on the ground and water near the eye (GROUND_WATER.md): how many a mm an
    /// hour of rain, at most, within how far (m), each living how long (s) and how big (m).
    pub splashes_per_mm_h: f64,
    pub max_splashes: f64,
    pub splash_radius_m: f64,
    pub splash_life_s: f64,
    pub splash_size_m: f64,
    /// Raindrop ripples on water: full at this rain (mm an hour); one drop's ring a cell this wide
    /// (m), spreading over this long (s).
    pub ripple_full_mm_h: f64,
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

/// What is falling round `eye` (world m) on face `face` at `seconds` (any steady clock) under
/// `rate` (m of water a second) as rain or `snow`: each drop has a place fixed in the world, folded
/// into the box `view_radius_m` round the eye and `view_height_m` tall, so it doesn't swim as the eye
/// turns or walks; it falls toward the face's ground at its speed, a flake swaying. Their count is
/// `drops_per_mm_h` a mm/h, at most `max_drops`.
/// A raindrop's splash near the eye: where it lands (x, z offsets from the eye, face-local m), its
/// age (0 new, 1 gone) and its slot (a new spot each slot, for the caller's surface cache).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splash {
    pub at: [f64; 2],
    pub age: f64,
    pub key: (u32, i64),
}

/// The splashes round the eye at `seconds` for rain `rate` (m a second; GROUND_WATER.md): as many
/// alive as the rain brings in a splash's life (`splashesPerMmH`, at most `maxSplashes`), each at a
/// place hashed from its slot within `splashRadiusM`. None in snow.
pub fn splashes(w: &WeatherData, rate: f64, snow: bool, seconds: f64) -> Vec<Splash> {
    if snow || rate <= 0.0 {
        return Vec::new();
    }
    let mm_h = rate * 1000.0 * 3600.0;
    let life = w.splash_life_s.max(0.01);
    let n = (mm_h * w.splashes_per_mm_h * life)
        .min(w.max_splashes)
        .max(0.0) as u32;
    let r = w.splash_radius_m;
    (0..n)
        .map(|i| {
            let t = seconds / life + hash(i, 7);
            let slot = t.floor() as i64;
            let k = (slot as u32).wrapping_mul(2_654_435_761);
            let (a, d) = (
                hash(i ^ k, 8) * std::f64::consts::TAU,
                hash(i ^ k, 9).sqrt() * r,
            );
            Splash {
                at: [a.cos() * d, a.sin() * d],
                age: t - t.floor(),
                key: (i, slot),
            }
        })
        .collect()
}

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

    // face-a-only: offsets round the eye, no up.
    #[test]
    fn splashes_follow_the_rain_stay_near_the_eye_and_none_in_snow() {
        // GROUND_WATER.md (owner, 2026-12-15: "add raindrop splashes and ripples").
        let w = WEATHER;
        let mm = 1.0 / 1000.0 / 3600.0;
        let light = splashes(&w, 2.0 * mm, false, 10.0).len();
        let heavy = splashes(&w, 8.0 * mm, false, 10.0).len();
        assert!(light > 0 && heavy > light, "{light} then {heavy}");
        assert!(heavy as f64 <= w.max_splashes);
        assert!(
            splashes(&w, 8.0 * mm, true, 10.0).is_empty(),
            "none in snow"
        );
        for s in splashes(&w, 8.0 * mm, false, 10.0) {
            assert!(s.at[0].hypot(s.at[1]) <= w.splash_radius_m + 1e-9);
            assert!((0.0..1.0).contains(&s.age));
        }
    }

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
