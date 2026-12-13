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
    use super::*;
    use crate::weather_field::WeatherCell;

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
