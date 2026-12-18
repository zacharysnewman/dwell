//! Debug water's mesh (docs/WATER_DEBUG.md): the server's `WaterDebug` view turned into see-through
//! triangles for the ghost pipeline (position, colour): per box its four sides and top from its
//! floor to its water's real surface, coloured by depth (held water its own hue, sleeping water
//! darker), an arrow on its top along its flow; a soil tile on its ground; a bar over each chunk
//! owing water; a bar over each weather cell by its rain. Built face-locally and crossed into the
//! world by the view's face (`FaceFrame::point`), relative to `origin` (world m).

use dwell_look::water_debug::{WATER_DEBUG, WaterDebugTunables};
use dwell_protocol::{WATER_DEBUG_ASLEEP, WATER_DEBUG_HELD, WaterDebug};
use dwell_world::FaceFrame;

/// Triangles: positions (relative to the origin) and colours, three floats a vertex, and indices.
#[derive(Default)]
pub struct DebugMesh {
    pub positions: Vec<f32>,
    pub colours: Vec<f32>,
    pub indices: Vec<u32>,
}

struct Build<'a> {
    f: FaceFrame,
    origin: [f64; 3],
    m: &'a mut DebugMesh,
}

impl Build<'_> {
    /// A quad of four face-local corners in one colour, both sides drawn.
    fn quad(&mut self, corners: [[f64; 3]; 4], colour: [f32; 3]) {
        let base = (self.m.positions.len() / 3) as u32;
        for c in corners {
            let w = self.f.point(c);
            self.m
                .positions
                .extend([0, 1, 2].map(|i| (w[i] - self.origin[i]) as f32));
            self.m.colours.extend(colour);
        }
        // both windings: the ghost pipeline culls back faces, and face B's mirror flips them
        self.m.indices.extend([
            base,
            base + 1,
            base + 2,
            base,
            base + 2,
            base + 3,
            base,
            base + 2,
            base + 1,
            base,
            base + 3,
            base + 2,
        ]);
    }

    /// A box from (x0, y0, z0) to (x1, y1, z1), face-local: its top and four sides.
    fn cuboid(&mut self, lo: [f64; 3], hi: [f64; 3], colour: [f32; 3], side_shade: f32) {
        let [x0, y0, z0] = lo;
        let [x1, y1, z1] = hi;
        self.quad(
            [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
            colour,
        );
        let s = colour.map(|c| c * side_shade);
        self.quad([[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]], s);
        self.quad([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], s);
        self.quad([[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]], s);
        self.quad([[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]], s);
    }

    /// An arrow flat at height `y` from centre `c` along unit direction `d`, `len` long, `w` wide.
    fn arrow(&mut self, c: [f64; 2], y: f64, d: [f64; 2], len: f64, w: f64, colour: [f32; 3]) {
        let n = [-d[1], d[0]];
        let at = |a: f64, b: f64| [c[0] + d[0] * a + n[0] * b, y, c[1] + d[1] * a + n[1] * b];
        let (tail, neck) = (-len / 2.0, len / 2.0 - len * 0.35);
        let shaft = w * 0.18;
        self.quad(
            [
                at(tail, -shaft),
                at(neck, -shaft),
                at(neck, shaft),
                at(tail, shaft),
            ],
            colour,
        );
        // the head: a triangle as a quad with two corners at the tip
        self.quad(
            [
                at(neck, -w / 2.0),
                at(len / 2.0, 0.0),
                at(len / 2.0, 0.0),
                at(neck, w / 2.0),
            ],
            colour,
        );
    }
}

/// The colour of a box by its depth and state.
fn box_colour(t: &WaterDebugTunables, depth: f32, flags: u8) -> [f32; 3] {
    let c = if flags & WATER_DEBUG_HELD != 0 {
        t.held_color
    } else {
        t.depth_color(depth)
    };
    if flags & WATER_DEBUG_ASLEEP != 0 {
        c.map(|v| v * t.asleep_shade)
    } else {
        c
    }
}

/// Debug water's triangles for view `v`, relative to `origin` (world m).
pub fn debug_mesh(v: &WaterDebug, origin: [f64; 3]) -> DebugMesh {
    let t = WATER_DEBUG;
    let mut m = DebugMesh::default();
    let mut b = Build {
        f: if v.face_b { FaceFrame::B } else { FaceFrame::A },
        origin,
        m: &mut m,
    };
    let (ox, oz) = (f64::from(v.x0), f64::from(v.z0));
    for x in &v.boxes {
        let size = f64::from(x.size);
        let (x0, z0) = (ox + f64::from(x.dx), oz + f64::from(x.dz));
        let floor = f64::from(x.floor);
        if x.soil > 0 {
            let fill = f32::from(x.soil - 1) / 254.0;
            let c = [0, 1, 2].map(|i| t.soil.dry[i] + (t.soil.full[i] - t.soil.dry[i]) * fill);
            let y = floor + f64::from(t.soil.lift_m);
            b.quad(
                [
                    [x0, y, z0],
                    [x0 + size, y, z0],
                    [x0 + size, y, z0 + size],
                    [x0, y, z0 + size],
                ],
                c,
            );
        }
        if x.depth <= t.min_depth_m {
            continue;
        }
        let top = floor + f64::from(x.depth.max(t.min_box_m));
        let colour = box_colour(&t, x.depth, x.flags);
        // a hair in from the box's edges, so neighbours' sides don't fight
        let e = (size * 0.02).min(0.05);
        b.cuboid(
            [x0 + e, floor, z0 + e],
            [x0 + size - e, top, z0 + size - e],
            colour,
            0.75,
        );
        let speed = f64::from(x.flow[0].hypot(x.flow[1]));
        if speed > f64::from(t.arrow.still_ms) {
            let d = [f64::from(x.flow[0]) / speed, f64::from(x.flow[1]) / speed];
            let share = (speed / f64::from(t.arrow.full_speed_ms))
                .clamp(f64::from(t.arrow.min_length), f64::from(t.arrow.max_length));
            b.arrow(
                [x0 + size / 2.0, z0 + size / 2.0],
                top + 0.01,
                d,
                share * size,
                size * 0.45,
                t.arrow.color,
            );
        }
    }
    for o in &v.owed {
        let size = f64::from(o.size);
        let (cx, cz) = (
            ox + f64::from(o.dx) + size / 2.0,
            oz + f64::from(o.dz) + size / 2.0,
        );
        let h = f64::from(o.owed.abs() * t.owed.m_per_m3).max(0.05);
        let w = f64::from(t.owed.width_m) / 2.0;
        let y = f64::from(o.level);
        b.cuboid(
            [cx - w, y, cz - w],
            [cx + w, y + h, cz + w],
            t.owed.color,
            0.8,
        );
    }
    for r in &v.rain {
        if r.mm_h <= 0.0 {
            continue;
        }
        let cell = f64::from(r.cell);
        let (cx, cz) = (
            (f64::from(r.cx) + 0.5) * cell,
            (f64::from(r.cz) + 0.5) * cell,
        );
        let w = f64::from(t.rain.width_m) / 2.0;
        let y = f64::from(r.ground + t.rain.above_m);
        let h = f64::from(r.mm_h * t.rain.m_per_mm_h);
        let c = if r.snow {
            t.rain.snow_color
        } else {
            t.rain.color
        };
        b.cuboid([cx - w, y, cz - w], [cx + w, y + h, cz + w], c, 0.8);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use dwell_protocol::WaterDebugBox;

    dwell_world::both_faces!(
        fn a_box_stands_from_its_floor_to_its_waters_surface(f: FaceFrame) {
            // docs/WATER_DEBUG.md: "a see-through box from the column's floor to its water's real
            // surface (its height the depth)"
            let v = WaterDebug {
                face_b: f.is_b(),
                x0: 10,
                z0: -4,
                boxes: vec![WaterDebugBox {
                    dx: 2,
                    dz: 3,
                    size: 1,
                    flags: 0,
                    floor: 600.0,
                    depth: 0.5,
                    flow: [0.0; 2],
                    soil: 0,
                }],
                ..Default::default()
            };
            let origin = [0.0; 3];
            let m = debug_mesh(&v, origin);
            assert_eq!(
                m.indices.len(),
                5 * 12,
                "a top and four sides, no arrow when still"
            );
            // the top's four corners lie at the surface, crossed into the world by the face
            let top_y = f.point([0.0, 600.5, 0.0])[1] as f32;
            let floor_y = f.point([0.0, 600.0, 0.0])[1] as f32;
            for k in 0..4 {
                assert!((m.positions[3 * k + 1] - top_y).abs() < 1e-3);
            }
            let ys: Vec<f32> = m.positions.chunks(3).map(|p| p[1]).collect();
            let (lo, hi) = (top_y.min(floor_y), top_y.max(floor_y));
            assert!(ys.iter().all(|&y| y >= lo - 1e-3 && y <= hi + 1e-3));
            assert!(
                ys.iter().any(|&y| (y - floor_y).abs() < 1e-3),
                "the sides reach the floor"
            );
            // within its column: x 12..13, z -1..0
            for p in m.positions.chunks(3) {
                assert!(
                    p[0] >= 12.0 && p[0] <= 13.0 && p[2] >= -1.0 && p[2] <= 0.0,
                    "{p:?}"
                );
            }
        }
    );

    #[test]
    fn a_flowing_box_carries_an_arrow_along_its_flow_and_a_sleeping_one_is_darker() {
        // face-a-only: the arrow's direction is in the face's x, z, which the faces share
        let mut b = WaterDebugBox {
            size: 4,
            floor: 0.0,
            depth: 0.25,
            flow: [0.5, 0.0],
            ..Default::default()
        };
        let v = WaterDebug {
            boxes: vec![b],
            ..Default::default()
        };
        let m = debug_mesh(&v, [0.0; 3]);
        assert_eq!(m.indices.len(), 7 * 12, "the box and a two-quad arrow");
        let arrow: Vec<&[f32]> = m.positions.chunks(3).skip(20).collect();
        let xs: Vec<f32> = arrow.iter().map(|p| p[0]).collect();
        let zs: Vec<f32> = arrow.iter().map(|p| p[2]).collect();
        let span = |v: &[f32]| {
            v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(span(&xs) > span(&zs), "the arrow runs along x");
        let awake = [m.colours[0], m.colours[1], m.colours[2]];
        b.flags = WATER_DEBUG_ASLEEP;
        let m = debug_mesh(
            &WaterDebug {
                boxes: vec![b],
                ..Default::default()
            },
            [0.0; 3],
        );
        assert!(m.colours[2] < awake[2], "asleep is darker");
    }
}
