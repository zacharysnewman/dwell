//! A player's paint (the Character painter, docs/CHARACTERS.md §9.4; owner, 2026-11-26): seven colour
//! slots, each a palette ramp ([`crate::PAINT_RAMPS`]), and a slot per face of the player model's
//! painted level ([`PAINT_LEVEL`], the 60 % mesh every view draws). Changing a slot recolours every face
//! painted with it. Other levels take each face's slot from the painted level's nearest face.

use crate::glb::{Model, View};
use crate::{ModelData, PAINT_RAMPS, ramp_base};

/// The colour slots a paint has.
pub const PAINT_SLOTS: usize = 7;
/// The detail level faces are painted on (the 60 % mesh: other players, your shadow, the helm's view).
pub const PAINT_LEVEL: usize = crate::DETAIL_DEFAULT;

/// A player's paint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paint {
    /// Each slot's ramp (a name of [`PAINT_RAMPS`]).
    pub slots: [String; PAINT_SLOTS],
    /// Each face's slot (0..PAINT_SLOTS) at [`PAINT_LEVEL`], in index order.
    pub faces: Vec<u8>,
}

/// Each triangle's centre at a level.
pub fn centres(m: &View<'_>) -> Vec<[f32; 3]> {
    m.indices
        .chunks_exact(3)
        .map(|t| {
            let p: [[f32; 3]; 3] = std::array::from_fn(|k| m.positions[t[k] as usize]);
            std::array::from_fn(|a| (p[0][a] + p[1][a] + p[2][a]) / 3.0)
        })
        .collect()
}

/// The faces at the painted level.
pub fn face_count(model: &Model) -> usize {
    model.level(PAINT_LEVEL).indices.len() / 3
}

fn rgb(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| ((c >> s) & 0xff) as f32 / 255.0)
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum()
}

/// The paint ramp nearest an sRGB colour (0..1).
pub fn nearest_ramp(c: [f32; 3]) -> &'static str {
    PAINT_RAMPS
        .iter()
        .copied()
        .min_by(|a, b| {
            let d = |n: &str| dist2(rgb(ramp_base(n).unwrap_or(0)), c);
            d(a).total_cmp(&d(b))
        })
        .unwrap_or("stone")
}

/// The paint a player starts from: the model as it is drawn. Its skin, hair, hat, shirt and
/// trousers parts take the first five slots (each the ramp nearest its commonest colour); the
/// last two take the two commonest colours of every other face (the bands' pattern, the boots, the
/// faces of no part), each such face then the slot nearest its own colour.
pub fn default_paint(data: &ModelData, model: &Model) -> Paint {
    const PARTS: [&str; 5] = ["skin", "hair", "hat", "shirt", "trousers"];
    const FALLBACK: [&str; PAINT_SLOTS] = [
        "skin_fair",
        "hair_brown",
        "heartwood",
        "wool_green",
        "flint",
        "leather",
        "wool_red",
    ];
    let m = model.level(PAINT_LEVEL);
    let parts = data.parts.map(|p| (p, p.level(PAINT_LEVEL)));
    let colour = |v: usize| m.colors[v].map(crate::linear_to_srgb);
    let face_part = |t: &[u32]| -> Option<usize> {
        let (p, levels) = parts.as_ref()?;
        let n = *levels.get(t[0] as usize)?;
        PARTS
            .iter()
            .position(|name| n > 0 && p.number(name) == Some(n))
    };
    let tris: Vec<&[u32]> = m.indices.chunks_exact(3).collect();
    // The commonest ramp (each face's colour snapped) among `faces`, the `skip`-th most.
    let commonest =
        |faces: &mut dyn Iterator<Item = &&[u32]>, taken: &[String]| -> Option<&'static str> {
            let mut counts: Vec<(&'static str, usize)> = Vec::new();
            for t in faces {
                let r = nearest_ramp(colour(t[0] as usize));
                match counts.iter_mut().find(|(x, _)| *x == r) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((r, 1)),
                }
            }
            counts.sort_by(|a, b| b.1.cmp(&a.1));
            counts
                .iter()
                .map(|(r, _)| *r)
                .find(|r| !taken.iter().any(|t| t == r))
        };
    let mut slots: [String; PAINT_SLOTS] = std::array::from_fn(|k| FALLBACK[k].to_string());
    for (k, slot) in slots.iter_mut().enumerate().take(PARTS.len()) {
        if let Some(r) = commonest(&mut tris.iter().filter(|t| face_part(t) == Some(k)), &[]) {
            *slot = r.to_string();
        }
    }
    // The last two: the leftover faces' commonest colours that no slot has yet.
    for k in PARTS.len()..PAINT_SLOTS {
        let taken = slots[..k].to_vec();
        if let Some(r) = commonest(&mut tris.iter().filter(|t| face_part(t).is_none()), &taken) {
            slots[k] = r.to_string();
        }
    }
    let slot_rgb: Vec<[f32; 3]> = slots
        .iter()
        .map(|s| rgb(ramp_base(s).unwrap_or(0)))
        .collect();
    let faces = tris
        .iter()
        .map(|t| {
            face_part(t).unwrap_or_else(|| {
                let c = colour(t[0] as usize);
                (0..PAINT_SLOTS)
                    .min_by(|&a, &b| dist2(slot_rgb[a], c).total_cmp(&dist2(slot_rgb[b], c)))
                    .unwrap_or(0)
            }) as u8
        })
        .collect();
    Paint { slots, faces }
}

impl Paint {
    /// Whether it fits the model: a slot per painted face, each slot a paint ramp.
    pub fn fits(&self, model: &Model) -> bool {
        self.faces.len() == face_count(model)
            && self.faces.iter().all(|&s| usize::from(s) < PAINT_SLOTS)
            && self.slots.iter().all(|s| PAINT_RAMPS.contains(&s.as_str()))
    }

    /// Each face's slot at `level`: the painted level's own, else its nearest face's.
    pub fn level_faces(&self, model: &Model, level: usize) -> Vec<u8> {
        if level == PAINT_LEVEL {
            return self.faces.clone();
        }
        let from = centres(&model.level(PAINT_LEVEL));
        centres(&model.level(level))
            .iter()
            .map(|c| {
                (0..from.len())
                    .min_by(|&a, &b| dist2(from[a], *c).total_cmp(&dist2(from[b], *c)))
                    .and_then(|i| self.faces.get(i).copied())
                    .unwrap_or(0)
            })
            .collect()
    }

    /// Each slot's colour (sRGB bytes).
    pub fn slot_bytes(&self) -> [[u8; 3]; PAINT_SLOTS] {
        std::array::from_fn(|k| {
            let c = ramp_base(&self.slots[k]).unwrap_or(0);
            [(c >> 16) as u8, (c >> 8) as u8, c as u8]
        })
    }
}

/// Painting a [`Paint`] on the player model in its own space (the Settings pane's painter,
/// docs/CHARACTERS.md §9.4): life size in metres, the soles at y 0, facing +z, at rest. Picks faces
/// along a ray, paints with a brush or a connected fill, and keeps undo and redo. No world, no
/// camera: the pane casts its own rays.
pub struct Editor {
    paint: Paint,
    original: Paint,
    tris: Vec<[[f32; 3]; 3]>,
    /// Faces joined to each face by an edge.
    joined: Vec<Vec<u32>>,
    undo: Vec<Paint>,
    redo: Vec<Paint>,
    /// A stroke is open (its first change pushed the undo step).
    stroke: bool,
}

impl Editor {
    /// An editor over `paint` (None or one that doesn't fit: the model's own colours).
    pub fn new(data: &ModelData, model: &Model, paint: Option<Paint>) -> Self {
        let original = default_paint(data, model);
        let paint = paint
            .filter(|p| p.fits(model))
            .unwrap_or_else(|| original.clone());
        let m = model.level(PAINT_LEVEL);
        let turn = crate::math::axis_angle([0.0, 1.0, 0.0], data.yaw);
        let local = crate::math::trs([0.0; 3], turn, [data.scale; 3]);
        let placed: Vec<[f32; 3]> = m
            .positions
            .iter()
            .map(|&p| crate::math::point(&local, p))
            .collect();
        let floor = placed.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let tris: Vec<[[f32; 3]; 3]> = m
            .indices
            .chunks_exact(3)
            .map(|t| {
                std::array::from_fn(|k| {
                    let p = placed[t[k] as usize];
                    [p[0], p[1] - floor, p[2]]
                })
            })
            .collect();
        let joined = joined_faces(&tris);
        Self {
            paint,
            original,
            tris,
            joined,
            undo: Vec::new(),
            redo: Vec::new(),
            stroke: false,
        }
    }

    pub fn paint(&self) -> &Paint {
        &self.paint
    }

    /// The painted level's triangles (model space, metres).
    pub fn triangles(&self) -> &[[[f32; 3]; 3]] {
        &self.tris
    }

    /// Each face's colour (sRGB bytes) from its slot.
    pub fn face_colors(&self) -> Vec<[u8; 3]> {
        let slots = self.paint.slot_bytes();
        self.paint
            .faces
            .iter()
            .map(|&s| slots[usize::from(s).min(PAINT_SLOTS - 1)])
            .collect()
    }

    /// The model's bounds: (min, max) corners.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in self.tris.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// The face a ray from `origin` along `dir` hits first, and the point it hits.
    pub fn hit(&self, origin: [f32; 3], dir: [f32; 3]) -> Option<(usize, [f32; 3])> {
        let mut best: Option<(usize, f32)> = None;
        for (i, t) in self.tris.iter().enumerate() {
            let rel = t.map(|v| std::array::from_fn(|k| v[k] - origin[k]));
            if let Some(s) = ray_triangle(dir, &rel)
                && best.is_none_or(|(_, b)| s < b)
            {
                best = Some((i, s));
            }
        }
        best.map(|(i, s)| (i, std::array::from_fn(|k| origin[k] + dir[k] * s)))
    }

    fn begin_change(&mut self) {
        if !self.stroke {
            self.undo.push(self.paint.clone());
            self.redo.clear();
            self.stroke = true;
        }
    }

    /// Ends a stroke (the button released): the next change is a new undo step.
    pub fn end_stroke(&mut self) {
        self.stroke = false;
    }

    /// Paints with `slot` every face whose centre is within `radius_m` of where the ray hits.
    /// Whether any face changed.
    pub fn brush(&mut self, origin: [f32; 3], dir: [f32; 3], slot: u8, radius_m: f32) -> bool {
        if usize::from(slot) >= PAINT_SLOTS {
            return false;
        }
        let Some((_, at)) = self.hit(origin, dir) else {
            return false;
        };
        let near: Vec<usize> = self
            .tris
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                let c: [f32; 3] = std::array::from_fn(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
                dist2(c, at) <= radius_m * radius_m && self.paint.faces[*i] != slot
            })
            .map(|(i, _)| i)
            .collect();
        if near.is_empty() {
            return false;
        }
        self.begin_change();
        for i in near {
            self.paint.faces[i] = slot;
        }
        true
    }

    /// Fills with `slot` the hit face and every face joined to it by an edge in its slot (one
    /// undo step). Whether any face changed.
    pub fn fill(&mut self, origin: [f32; 3], dir: [f32; 3], slot: u8) -> bool {
        if usize::from(slot) >= PAINT_SLOTS {
            return false;
        }
        let Some((start, _)) = self.hit(origin, dir) else {
            return false;
        };
        let from = self.paint.faces[start];
        if from == slot {
            return false;
        }
        self.end_stroke();
        self.begin_change();
        let mut todo = vec![start];
        while let Some(i) = todo.pop() {
            if self.paint.faces[i] != from {
                continue;
            }
            self.paint.faces[i] = slot;
            todo.extend(
                self.joined[i]
                    .iter()
                    .map(|&j| j as usize)
                    .filter(|&j| self.paint.faces[j] == from),
            );
        }
        self.end_stroke();
        true
    }

    /// Slot `k`'s colour (a paint ramp): every face painted with it changes (one undo step).
    pub fn set_slot(&mut self, k: usize, ramp: &str) -> bool {
        if k >= PAINT_SLOTS || !PAINT_RAMPS.contains(&ramp) || self.paint.slots[k] == ramp {
            return false;
        }
        self.end_stroke();
        self.begin_change();
        self.paint.slots[k] = ramp.to_string();
        self.end_stroke();
        true
    }

    pub fn undo(&mut self) -> bool {
        self.end_stroke();
        let Some(p) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.paint, p));
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_stroke();
        let Some(p) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.paint, p));
        true
    }

    /// Back to the model's own colours (an undo step).
    pub fn reset(&mut self) -> bool {
        if self.paint == self.original {
            return false;
        }
        self.end_stroke();
        self.begin_change();
        self.paint = self.original.clone();
        self.end_stroke();
        true
    }
}

/// Faces joined by an edge (vertices matched by position, to a 1/64 of the model's unit).
fn joined_faces(tris: &[[[f32; 3]; 3]]) -> Vec<Vec<u32>> {
    let key = |p: [f32; 3]| p.map(|v| (v * 1024.0).round() as i64);
    let mut by_edge: std::collections::HashMap<([i64; 3], [i64; 3]), Vec<u32>> =
        std::collections::HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (key(t[e]), key(t[(e + 1) % 3]));
            by_edge
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(i as u32);
        }
    }
    let mut joined = vec![Vec::new(); tris.len()];
    for faces in by_edge.values() {
        for &a in faces {
            for &b in faces {
                if a != b && !joined[a as usize].contains(&b) {
                    joined[a as usize].push(b);
                }
            }
        }
    }
    joined
}

/// The distance along `d` from the origin to triangle `t` (Möller–Trumbore), either side.
fn ray_triangle(d: [f32; 3], t: &[[f32; 3]; 3]) -> Option<f32> {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub([0.0; 3], t[0]);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = dot(e2, q) * inv;
    (dist > 0.0).then_some(dist)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_paint_draws_the_player_as_the_model_does() {
        // face-a-only: model space, no face frame. Owner, 2026-11-26: paint "starts from the model's
        // current colours".
        let (data, model) = crate::model(crate::PLAYER).unwrap();
        let p = default_paint(data, model);
        assert!(p.fits(model), "{:?}", p.slots);
        assert_eq!(p.faces.len(), face_count(model));
        assert_eq!(p.slots[0], "skin_fair");
        assert_eq!(p.slots[1], "hair_brown");
        // Every slot is used, and each painted face's slot colour is near its modelled colour.
        let m = model.level(PAINT_LEVEL);
        let bytes = p.slot_bytes();
        let mut used = [0usize; PAINT_SLOTS];
        let mut far = 0;
        for (t, &s) in m.indices.chunks_exact(3).zip(&p.faces) {
            used[usize::from(s)] += 1;
            let c = m.colors[t[0] as usize].map(crate::linear_to_srgb);
            let d = dist2(bytes[usize::from(s)].map(|v| f32::from(v) / 255.0), c).sqrt();
            far += usize::from(d > 0.35);
        }
        assert!(used.iter().all(|&n| n > 0), "{used:?} {:?}", p.slots);
        assert!(
            far * 20 < p.faces.len(),
            "{far} of {} faces far from their colour",
            p.faces.len()
        );
    }

    #[test]
    fn paint_carries_to_every_level() {
        // face-a-only: model space.
        let (data, model) = crate::model(crate::PLAYER).unwrap();
        let mut p = default_paint(data, model);
        p.faces.iter_mut().for_each(|f| *f = 3);
        for level in 0..crate::DETAIL_LEVELS.len() {
            let faces = p.level_faces(model, level);
            assert_eq!(faces.len(), model.level(level).indices.len() / 3);
            assert!(faces.iter().all(|&f| f == 3));
        }
    }

    #[test]
    fn the_editor_paints_the_model_where_it_is_aimed() {
        // face-a-only: model space, no face frame (the Settings pane's painter, owner 2026-12-13).
        let (data, model) = crate::model(crate::PLAYER).unwrap();
        let mut e = Editor::new(data, model, None);
        let before = e.paint().clone();
        // Life size, the soles at 0, about 1.8 m tall, facing +z.
        let (lo, hi) = e.bounds();
        assert!(
            lo[1].abs() < 1e-4 && (1.4..2.4).contains(&hi[1]),
            "{lo:?} {hi:?}"
        );
        // Aimed from 3 m in front at the chest.
        let chest = hi[1] * 0.6;
        let (origin, dir) = ([0.0, chest, 3.0], [0.0, 0.0, -1.0]);
        let (face, at) = e.hit(origin, dir).expect("the chest is hit");
        assert!(at[2] > 0.0 && at[2] < 0.6, "the front is hit first: {at:?}");
        let slot = (before.faces[face] + 1) % PAINT_SLOTS as u8;
        assert!(e.brush(origin, dir, slot, 0.05));
        e.end_stroke();
        let painted: Vec<usize> = (0..before.faces.len())
            .filter(|&i| e.paint().faces[i] != before.faces[i])
            .collect();
        assert!(
            painted.contains(&face) && painted.len() < 80,
            "{}",
            painted.len()
        );
        // A miss paints nothing.
        assert!(!e.brush(origin, [0.0, 0.0, 1.0], slot, 0.05));
        // A fill over the patch: those faces (and same-slot neighbours) change, in one step.
        let other = (slot + 1) % PAINT_SLOTS as u8;
        assert!(e.fill(origin, dir, other));
        assert!(painted.iter().all(|&i| e.paint().faces[i] == other));
        assert_eq!(
            e.face_colors()[face],
            e.paint().slot_bytes()[usize::from(other)]
        );
        // Undo steps back through the fill and the stroke, redo forward, reset to the model's.
        assert!(e.undo() && e.undo());
        assert_eq!(e.paint(), &before);
        assert!(!e.undo());
        assert!(e.redo());
        assert_ne!(e.paint(), &before);
        assert!(e.reset());
        assert_eq!(e.paint(), &before);
        assert!(e.set_slot(0, "skin_deep") && e.paint().slots[0] == "skin_deep");
        assert!(!e.set_slot(0, "no_such_ramp"));
        // A paint that doesn't fit the model opens as the model's colours.
        let short = Paint {
            slots: before.slots.clone(),
            faces: vec![0; 3],
        };
        assert_eq!(Editor::new(data, model, Some(short)).paint(), &before);
    }
}
