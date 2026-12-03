//! The springs' panel on the client (owner, 2026-12-03: "When within 10m of a water source block
//! can you render an interactable overlay (up/down arrows, with a number representing water output)
//! that allows you to adjust water output"; creative only, springs and sinks, aim and Use): the
//! server's list (`Message::Springs`), the panels within `FLOW.spring_reach_m` of the eye, and the
//! arrow the crosshair is on. A panel stands over its spring along the face's up: the up arrow
//! over its number, the down arrow under it; Use on an arrow sends `SpringAdjust`.

use dwell_protocol::SpringEntry;
use dwell_world::FaceFrame;
use dwell_world::flow::FLOW;

/// The panel's heights over its spring (m, along the face's up): the up arrow, the number, the down
/// arrow.
pub const UP_ARROW_M: f64 = 2.1;
pub const NUMBER_M: f64 = 1.6;
pub const DOWN_ARROW_M: f64 = 1.1;
/// How near the crosshair's ray passes an arrow's centre (m) to be on it.
pub const ARROW_RADIUS_M: f64 = 0.3;

/// One panel the HUD draws: its spring's index, its points (world m) and what it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub index: usize,
    pub face_b: bool,
    pub up: [f64; 3],
    pub number: [f64; 3],
    pub down: [f64; 3],
    pub sink: bool,
    /// m³/s; a sink's NaN: draining everything.
    pub rate: f32,
    /// The arrow the crosshair is on: Some(true) up, Some(false) down.
    pub aimed: Option<bool>,
}

/// The springs the server listed and whether the world's mode lets the player turn them.
#[derive(Clone, Debug, Default)]
pub struct Springs {
    pub list: Vec<SpringEntry>,
    pub allowed: bool,
    /// The arrow the crosshair is on (its spring's index, up?), set each frame by [`Self::aim`].
    pub aimed: Option<(usize, bool)>,
}

fn add(a: [f64; 3], b: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

impl Springs {
    /// The panels within reach of `eye` (world m), nearest first: none where the mode doesn't allow.
    pub fn panels(&self, eye: [f64; 3]) -> Vec<Panel> {
        if !self.allowed {
            return Vec::new();
        }
        let mut out: Vec<(f64, Panel)> = self
            .list
            .iter()
            .enumerate()
            .filter_map(|(index, s)| {
                let f = FaceFrame::at_height(s.at[1]);
                let up = f.vector([0.0, 1.0, 0.0]);
                let number = add(s.at, up, NUMBER_M);
                let d = (0..3)
                    .map(|k| (number[k] - eye[k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                (d <= FLOW.spring_reach_m).then(|| {
                    let aimed = self.aimed.filter(|a| a.0 == index).map(|a| a.1);
                    (
                        d,
                        Panel {
                            index,
                            face_b: f.is_b(),
                            up: add(s.at, up, UP_ARROW_M),
                            number,
                            down: add(s.at, up, DOWN_ARROW_M),
                            sink: s.sink,
                            rate: s.rate,
                            aimed,
                        },
                    )
                })
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|(_, p)| p).collect()
    }

    /// The arrow the crosshair is on from `eye` along `dir` (unit, world): the nearest arrow of a
    /// panel within reach whose centre the ray passes within [`ARROW_RADIUS_M`] of.
    pub fn aim(&mut self, eye: Option<[f64; 3]>, dir: [f64; 3]) {
        self.aimed = eye.and_then(|e| {
            let mut best: Option<(f64, (usize, bool))> = None;
            for p in self.panels(e) {
                for (at, up) in [(p.up, true), (p.down, false)] {
                    let v = [at[0] - e[0], at[1] - e[1], at[2] - e[2]];
                    let t = v[0] * dir[0] + v[1] * dir[1] + v[2] * dir[2];
                    if t <= 0.0 {
                        continue;
                    }
                    let off = add(v, dir, -t);
                    let miss = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
                    if miss <= ARROW_RADIUS_M && best.is_none_or(|b| t < b.0) {
                        best = Some((t, (p.index, up)));
                    }
                }
            }
            best.map(|b| b.1)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spring(f: FaceFrame, local: [f64; 3]) -> SpringEntry {
        SpringEntry {
            sink: false,
            at: f.point(local),
            rate: 4.0,
        }
    }

    dwell_world::both_faces!(
        /// The panel shows within reach in a mode that allows it, and the crosshair on its up or
        /// down arrow aims that arrow; past reach or in a mode without `springs`, nothing.
        fn a_panel_shows_within_reach_and_its_arrows_are_aimed_at(f: FaceFrame) {
            let base = [10.5, 600.0, 4.5];
            let mut s = Springs {
                list: vec![spring(f, base)],
                allowed: true,
                aimed: None,
            };
            // standing 6 m off, level with the number
            let eye = f.point([base[0] - 6.0, base[1] + NUMBER_M, base[2]]);
            assert_eq!(s.panels(eye).len(), 1, "within reach");
            let look = |h: f64| {
                let to = f.point([base[0], base[1] + h, base[2]]);
                let v = [to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]];
                let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                [v[0] / n, v[1] / n, v[2] / n]
            };
            s.aim(Some(eye), look(UP_ARROW_M));
            assert_eq!(s.aimed, Some((0, true)), "on the up arrow");
            s.aim(Some(eye), look(DOWN_ARROW_M));
            assert_eq!(s.aimed, Some((0, false)), "on the down arrow");
            s.aim(Some(eye), look(NUMBER_M));
            assert_eq!(s.aimed, None, "on the number between them: neither");
            let far = f.point([
                base[0] - FLOW.spring_reach_m - 2.0,
                base[1] + NUMBER_M,
                base[2],
            ]);
            assert!(s.panels(far).is_empty(), "out of reach");
            s.allowed = false;
            assert!(s.panels(eye).is_empty(), "a mode without `springs`");
        }
    );
}
