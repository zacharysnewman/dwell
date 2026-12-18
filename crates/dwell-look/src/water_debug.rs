//! Debug water's tunables (docs/WATER_DEBUG.md): how the water and the rain are drawn straight from
//! the simulation's state, as data (`shared/look/waterdebug.json`). The server reads the distances and
//! the send rate; the client the colours and scales.

#[path = "waterdebug.gen.rs"]
mod generated;
pub use generated::WATER_DEBUG;

/// The arrow on a box's top along its flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugArrow {
    pub color: [f32; 3],
    /// The speed (m/s) drawn at `max_length`.
    pub full_speed_ms: f32,
    /// Its longest and shortest, as a share of the box's side.
    pub max_length: f32,
    pub min_length: f32,
    /// No arrow under this speed (m/s).
    pub still_ms: f32,
}

/// The bar over a near chunk owing water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugOwed {
    pub color: [f32; 3],
    pub m_per_m3: f32,
    pub width_m: f32,
}

/// The tile on a column's ground by its soil's water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugSoil {
    pub dry: [f32; 3],
    pub full: [f32; 3],
    pub lift_m: f32,
}

/// The rain's bars over the weather cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebugRain {
    pub color: [f32; 3],
    pub snow_color: [f32; 3],
    pub m_per_mm_h: f32,
    pub width_m: f32,
    pub above_m: f32,
    pub radius_cells: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterDebugTunables {
    pub send_every_s: f32,
    pub fine_m: f32,
    pub mid_m: f32,
    pub coarse_m: f32,
    pub far_m: f32,
    pub max_entries: u32,
    pub min_depth_m: f32,
    pub min_box_m: f32,
    pub alpha: f32,
    /// (depth m, sRGB 0–1), rising.
    pub depth_ramp: &'static [(f32, [f32; 3])],
    pub held_color: [f32; 3],
    pub asleep_shade: f32,
    pub arrow: DebugArrow,
    pub owed: DebugOwed,
    pub soil: DebugSoil,
    pub rain: DebugRain,
}

impl WaterDebugTunables {
    /// A box's colour by its depth (m): the ramp's stops blended between, clamped at its ends.
    pub fn depth_color(&self, depth: f32) -> [f32; 3] {
        let r = self.depth_ramp;
        if depth <= r[0].0 {
            return r[0].1;
        }
        for w in r.windows(2) {
            let ((d0, c0), (d1, c1)) = (w[0], w[1]);
            if depth <= d1 {
                let t = (depth - d0) / (d1 - d0);
                return [0, 1, 2].map(|i| c0[i] + (c1[i] - c0[i]) * t);
            }
        }
        r[r.len() - 1].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_depth_colour_runs_along_the_ramp() {
        let w = WATER_DEBUG;
        let r = w.depth_ramp;
        assert_eq!(w.depth_color(-1.0), r[0].1);
        assert_eq!(w.depth_color(1e6), r[r.len() - 1].1);
        assert_eq!(w.depth_color(r[1].0), r[1].1);
        let mid = w.depth_color((r[0].0 + r[1].0) / 2.0);
        for i in 0..3 {
            let lo = r[0].1[i].min(r[1].1[i]);
            let hi = r[0].1[i].max(r[1].1[i]);
            assert!(mid[i] >= lo - 1e-6 && mid[i] <= hi + 1e-6);
        }
    }
}
