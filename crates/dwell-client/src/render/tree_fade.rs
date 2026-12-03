//! The far trees' hand-over in time, not distance (BUGS.md #154, owner 2026-11-13: "it shouldn't
//! ever be partial transitions over distance, but over time"). Each tree about the eye is in one
//! state, its real leaves or its impostor, switched by its crown's distance with hysteresis
//! (`impostors.json` `far.tiers` `inM`/`outM`, `Far::near_after`) and only to its real leaves
//! once its chunk's mesh draws (BUGS.md #172); a switch cross-fades over
//! `fadeS` seconds, then the tree is fully the one or the other, so a still eye sees no half-faded
//! tree at any distance.
//!
//! The GPU reads the states from one map: a square of [`window`] metres about the eye (face-local
//! x and z, one byte a metre, the near tree's share 0–255), each texel the share of the tree that
//! owns its column by the chunk meshers' rule (`dwell_world::tree_tint::column_rank` over each
//! tree's box, `FarTree::columns`; BUGS.md #197: by the baked impostor's radius before, a real
//! crown wider than its baked variant's had leaves no tree owned). The near leaves look their
//! fragment's texel up (`cutout_fs`, `tree_near_share`) and the impostor its tree's foot
//! (`imp_vs`), so a tree's leaves and its impostor fade as one and keep complementary pixels.
//! Leaves no listed tree owns (a player's) are the real ones within `inM` of the eye.
//!
//! A tree's leaf cards (shared/look/leaves.json `cards`) switch the same way, in time (BUGS.md
//! #157: they dissolved over 24–40 m by distance, so a still eye saw a stipple on every tree in
//! that band): on once its crown is nearer than `fadeStartM`, off once farther than the middle of
//! `fadeStartM`–`fadeEndM` ([`cards_range`]), each switch fading over the tier's `fadeS`. Their
//! shares are the map's second plane (`tree_cards_share`).

use std::collections::HashMap;

use dwell_world::FaceFrame;
use dwell_worldgen::impostor::{Config, Far};

/// The frame group's binding.
pub const BINDING: u32 = 21;
/// How far (m) past `outM` a near tree's leaf may lie: the leaves are dropped whole past `outM` +
/// this (`card_dropped`), and the map reaches this far past `outM`. A tree whose box reaches
/// farther from its crown's centre switches sooner ([`switch_distance`]), so none of a near tree's
/// leaves lies past it.
pub const CROWN_M: f32 = 10.0;
/// The map recentres on the eye in steps of this many metres.
const SNAP_M: i32 = 8;
/// No tree owns the texel.
const NONE: u32 = u32::MAX;

/// A tree's cards' switch distances (m, the eye to its crown's centre): on nearer than the
/// first, off farther than the second (shared/look/leaves.json `cards`: `fadeStartM` and the
/// middle of `fadeStartM`–`fadeEndM`, so a card stays within about `fadeEndM` of the eye).
pub fn cards_range() -> [f32; 2] {
    let c = &dwell_look::leaves::LEAVES.cards;
    let (start, end) = (c.fade_start_m as f32, c.fade_end_m as f32);
    [start, (start + end) * 0.5]
}

/// How far (m) a tree's card can be from the eye: past it every card is dropped whole.
pub fn cards_reach() -> f32 {
    cards_range()[1] + CROWN_M
}

/// The map's side (texels, one a metre): every tier's `outM` + [`CROWN_M`] each way from the eye,
/// with a snap step's slack each side, rounded up to a multiple of 4 (a word holds 4 texels).
pub fn window() -> u32 {
    static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *N.get_or_init(|| window_for(Config::get()))
}

fn window_for(config: &Config) -> u32 {
    let out = config
        .far
        .iter()
        .filter(|(_, f)| f.impostor)
        .map(|(_, f)| f.out_m)
        .fold(0.0f32, f32::max);
    let side = (2.0 * (out + CROWN_M)).ceil() as u32 + 2 * SNAP_M as u32;
    side.div_ceil(4) * 4
}

/// How far (m) a near tree's leaf can be from the eye: past it every leaf is the impostors'.
pub fn leaves_reach(far: &Far) -> f32 {
    far.out_m + CROWN_M
}

/// One tree's state: near (its real leaves) or its impostor, switched at `since` (s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub near: bool,
    pub since: f64,
}

impl State {
    /// A tree first seen: settled (no fade) in the state its distance gives.
    pub fn settled(near: bool) -> Self {
        Self {
            near,
            since: f64::NEG_INFINITY,
        }
    }

    /// The near tree's share at `now` (0–1): rising from 0 to 1 over `fade_s` after a switch to
    /// near, falling after a switch to the impostor, and 0 or 1 once the fade is done.
    pub fn near_share(&self, now: f64, fade_s: f32) -> f32 {
        let t = if fade_s <= 0.0 {
            1.0
        } else {
            ((now - self.since) / f64::from(fade_s)).clamp(0.0, 1.0) as f32
        };
        if self.near { t } else { 1.0 - t }
    }

    /// Switches to `near` at `now`; a switch back mid-fade carries on from the share it has.
    pub fn switch(&mut self, near: bool, now: f64, fade_s: f32) {
        if near == self.near {
            return;
        }
        let share = self.near_share(now, fade_s);
        let t = if near { share } else { 1.0 - share };
        self.near = near;
        self.since = now - f64::from(t * fade_s);
    }
}

/// A tree the map places: its key (its anchor, face-local cells: x, rows, z), its foot (face-local
/// m), its crown's centre height over the foot, the columns it can own ([x0, z0, x1, z1]
/// inclusive, `FarTree::columns`), and whether its impostor is baked (an unbaked impostor draws
/// nothing, so its tree stays the real one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub key: [i32; 3],
    pub foot: [f32; 3],
    pub centre_y: f32,
    pub columns: [i32; 4],
    pub rows: [i32; 2],
    pub baked: bool,
}

/// One tree as the hand-over has it ([`TreeFades::report`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeRow {
    pub key: [i32; 3],
    pub foot: [f32; 3],
    pub crown_m: f32,
    pub switch_m: f32,
    /// 1 its real leaves, 0 its impostor, between: a switch's fade; NaN: no state yet.
    pub share: f32,
    pub baked: bool,
    pub owned_texels: u32,
    pub other_texels: u32,
    pub unowned_texels: u32,
    /// Of `other_texels`, those whose owner is near (share over 0): this tree's leaves there show
    /// with that tree, whatever this one is.
    pub other_near_texels: u32,
}

/// The distance (m) a tree switches by, the eye at `e` (face-local): to the nearest point of its
/// trunk taken as a vertical line from its foot to its box's top (owner, 2026-12-03: "it would be
/// the closest point of the tree trunk, so you could simplify as a vertical line only, depending
/// on your own vertical height for closest point sampling ... That way regardless of tree size it
/// becomes high detail when you get close to any part of it"): the horizontal distance to the
/// trunk, with the height past the line's ends. Every tree switches at the tier's `inM`/`outM` by
/// it; a crown spreads at most [`CROWN_M`] from its trunk (`a_crown_spreads_within_the_leaves_reach`),
/// so a near tree's every leaf lies within [`leaves_reach`]. (Before: its crown's centre, a big
/// tree up to 16 m sooner by its box's far edge, BUGS.md #197.)
pub fn switch_distance(t: &Tree, e: [f64; 3]) -> f32 {
    let foot = t.foot.map(f64::from);
    let top = (f64::from(t.rows[1] + 1) * dwell_world::CELL_H).max(foot[1]);
    let dy = e[1] - e[1].clamp(foot[1], top);
    let (dx, dz) = (e[0] - foot[0], e[2] - foot[2]);
    (dx * dx + dy * dy + dz * dz).sqrt() as f32
}

/// The chunk whose mesh holds a tree's real foot: the ground cell under its trunk (face-local, a
/// quarter metre under the foot, into the world through `face`). The renderer draws the tree's
/// real leaves only once that chunk's mesh draws (BUGS.md #172); the ground there always has faces.
pub fn ground_chunk(face: FaceFrame, t: &Tree) -> dwell_world::ChunkCoord {
    let [x, y, z] = t.foot.map(f64::from);
    dwell_world::chunk_of_pos(face.point([x, y - 0.25, z]))
}

/// The states of the eye's face's trees within the map, the map's ownership and its texels.
pub struct TreeFades {
    n: u32,
    face: Option<FaceFrame>,
    /// The map's corner (face-local x and z, m).
    pub origin: [i32; 2],
    trees: Vec<Tree>,
    states: HashMap<[i32; 3], State>,
    /// Each tree's cards' state (`near` = drawn).
    cards: HashMap<[i32; 3], State>,
    owner: Vec<u32>,
    /// One byte a texel, row z then x: the near tree's share; then a second plane as large, its
    /// cards' share.
    pub texels: Vec<u8>,
    rebuild: bool,
}

impl Default for TreeFades {
    fn default() -> Self {
        Self::new(window())
    }
}

impl TreeFades {
    pub fn new(n: u32) -> Self {
        let cells = (n * n) as usize;
        Self {
            n,
            face: None,
            origin: [i32::MIN, i32::MIN],
            trees: Vec::new(),
            states: HashMap::new(),
            cards: HashMap::new(),
            owner: vec![NONE; cells],
            texels: vec![0; 2 * cells],
            rebuild: true,
        }
    }

    /// The trees changed (a tile came or went, a layer was baked): the next update re-reads them.
    pub fn touch(&mut self) {
        self.rebuild = true;
    }

    /// A tree's state, by key.
    pub fn state(&self, key: [i32; 3]) -> Option<State> {
        self.states.get(&key).copied()
    }

    /// The near tree's share at face-local `x`, `z` from the map (0 outside it).
    pub fn share_at(&self, x: f64, z: f64) -> f32 {
        self.plane_at(0, x, z)
    }

    /// The tree's cards' share at face-local `x`, `z` from the map (0 outside it).
    pub fn cards_at(&self, x: f64, z: f64) -> f32 {
        self.plane_at(1, x, z)
    }

    fn plane_at(&self, plane: usize, x: f64, z: f64) -> f32 {
        let i = (x.floor() as i64) - i64::from(self.origin[0]);
        let k = (z.floor() as i64) - i64::from(self.origin[1]);
        let n = i64::from(self.n);
        if !(0..n).contains(&i) || !(0..n).contains(&k) {
            return 0.0;
        }
        f32::from(self.texels[plane * (n * n) as usize + (k * n + i) as usize]) / 255.0
    }

    /// The frame uniform's `far_trees` (shaders.rs `tree_near_share`): the eye's face-local x and
    /// z from the map's corner, the leaves' reach, 1 on.
    pub fn uniform(&self, far: &Far, face: FaceFrame, eye: [f64; 3]) -> [f32; 4] {
        let e = face.point(eye);
        [
            (e[0] - f64::from(self.origin[0])) as f32,
            (e[2] - f64::from(self.origin[1])) as f32,
            leaves_reach(far),
            1.0,
        ]
    }

    /// This frame's states and map at `now` (s) for the eye at `eye` (world) on `face`; `trees`
    /// (face-local) read only when [`TreeFades::touch`]ed or the map moved; `drawn` whether a
    /// tree's real mesh draws now (a tree stays its impostor until it does). Returns whether the
    /// texels changed (the GPU's copy needs writing).
    pub fn update<'a>(
        &mut self,
        now: f64,
        face: FaceFrame,
        eye: [f64; 3],
        far: &Far,
        trees: impl FnOnce() -> Box<dyn Iterator<Item = Tree> + 'a>,
        drawn: impl Fn(&Tree) -> bool,
    ) -> bool {
        let e = face.point(eye);
        let half = f64::from(self.n / 2);
        let snap = |c: f64| ((c - half) / f64::from(SNAP_M)).floor() as i32 * SNAP_M;
        let origin = [snap(e[0]), snap(e[2])];
        if origin != self.origin || self.face != Some(face) || self.rebuild {
            if self.face != Some(face) {
                self.states.clear();
                self.cards.clear();
            }
            self.origin = origin;
            self.face = Some(face);
            self.rebuild = false;
            let (o, n) = (origin, self.n as i32);
            self.trees = trees()
                .filter(|t| {
                    let (x, z) = (
                        t.foot[0].floor() as i32 - o[0],
                        t.foot[2].floor() as i32 - o[1],
                    );
                    (0..n).contains(&x) && (0..n).contains(&z)
                })
                .collect();
            self.raster();
            let keep: std::collections::HashSet<[i32; 3]> =
                self.trees.iter().map(|t| t.key).collect();
            self.states.retain(|k, _| keep.contains(k));
            self.cards.retain(|k, _| keep.contains(k));
        }
        // Each tree's state: first seen, settled where its distance puts it; then switched with
        // hysteresis, a timed fade each switch.
        let mut shares = Vec::with_capacity(self.trees.len());
        let mut card_shares = Vec::with_capacity(self.trees.len());
        let [cards_in, cards_out] = cards_range();
        for t in &self.trees {
            let c = [t.foot[0], t.foot[1] + t.centre_y, t.foot[2]];
            let d = ((f64::from(c[0]) - e[0]).powi(2)
                + (f64::from(c[1]) - e[1]).powi(2)
                + (f64::from(c[2]) - e[2]).powi(2))
            .sqrt() as f32;
            // Near only where its real mesh draws (BUGS.md #172: the impostor faded out over a
            // chunk not streamed yet, or the LOD's ground, which holds no trees while impostors
            // draw); asked only of the trees its distance would make near.
            let sd = switch_distance(t, e);
            let s = self.states.entry(t.key).or_insert_with(|| {
                State::settled(!t.baked || (sd <= (far.in_m + far.out_m) * 0.5 && drawn(t)))
            });
            let want = !t.baked || (far.near_after(s.near, sd) && drawn(t));
            s.switch(want, now, far.fade_s);
            shares.push((s.near_share(now, far.fade_s) * 255.0).round() as u8);
            // Its cards: on nearer than `cards_in`, off farther than `cards_out`, faded in time.
            let c = self
                .cards
                .entry(t.key)
                .or_insert_with(|| State::settled(d <= (cards_in + cards_out) * 0.5));
            let want = if c.near { d <= cards_out } else { d < cards_in };
            c.switch(want, now, far.fade_s);
            card_shares.push((c.near_share(now, far.fade_s) * 255.0).round() as u8);
        }
        let n = self.n as usize;
        let mut changed = false;
        for k in 0..n {
            for i in 0..n {
                let at = k * n + i;
                let (v, c) = match self.owner[at] {
                    NONE => {
                        let dx = f64::from(self.origin[0]) + i as f64 + 0.5 - e[0];
                        let dz = f64::from(self.origin[1]) + k as f64 + 0.5 - e[2];
                        let d = (dx * dx + dz * dz).sqrt();
                        (
                            if d < f64::from(far.in_m) { 255 } else { 0 },
                            if d < f64::from(cards_in) { 255 } else { 0 },
                        )
                    }
                    o => (shares[o as usize], card_shares[o as usize]),
                };
                for (at, v) in [(at, v), (n * n + at, c)] {
                    if self.texels[at] != v {
                        self.texels[at] = v;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// Each tree within `radius` m (crown, face-local) of the eye at `eye` (world) on `face`, at
    /// `now` (s), as this hand-over has it (owner, 2026-12-03: "create tooling to test when a given
    /// tree or its billboard or both are present at a given distance"; BUGS.md #255): its key and
    /// foot, its crown's distance and its switch distance, its near share (1 real leaves, 0 its
    /// impostor, between a fade), and of the map texels its box covers how many it owns (its leaves
    /// there follow its share), how many another tree owns and how many none (leaves there are
    /// real within `inM` whatever this tree is). Nearest first.
    pub fn report(
        &self,
        now: f64,
        face: FaceFrame,
        eye: [f64; 3],
        far: &Far,
        radius: f64,
    ) -> Vec<TreeRow> {
        let e = face.point(eye);
        let n = self.n as i32;
        let mut rows: Vec<TreeRow> = self
            .trees
            .iter()
            .enumerate()
            .filter_map(|(ti, t)| {
                let c = [t.foot[0], t.foot[1] + t.centre_y, t.foot[2]].map(f64::from);
                let crown = (0..3).map(|k| (c[k] - e[k]).powi(2)).sum::<f64>().sqrt();
                if crown > radius {
                    return None;
                }
                let share = self
                    .states
                    .get(&t.key)
                    .map_or(f32::NAN, |s| s.near_share(now, far.fade_s));
                let (mut own, mut other, mut none, mut other_near) = (0u32, 0u32, 0u32, 0u32);
                let [x0, z0, x1, z1] = t.columns;
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let (i, k) = (x - self.origin[0], z - self.origin[1]);
                        if !(0..n).contains(&i) || !(0..n).contains(&k) {
                            continue;
                        }
                        match self.owner[(k * n + i) as usize] {
                            NONE => none += 1,
                            o if o as usize == ti => own += 1,
                            o => {
                                other += 1;
                                // that tree near: its share over 0 shows the leaves here, this
                                // tree's among them
                                let near = self
                                    .trees
                                    .get(o as usize)
                                    .and_then(|ot| self.states.get(&ot.key));
                                if near.is_some_and(|st| st.near_share(now, far.fade_s) > 0.0) {
                                    other_near += 1;
                                }
                            }
                        }
                    }
                }
                Some(TreeRow {
                    key: t.key,
                    foot: t.foot,
                    crown_m: crown as f32,
                    switch_m: switch_distance(t, e),
                    share,
                    baked: t.baked,
                    owned_texels: own,
                    other_texels: other,
                    unowned_texels: none,
                    other_near_texels: other_near,
                })
            })
            .collect();
        rows.sort_by(|a, b| a.crown_m.total_cmp(&b.crown_m));
        rows
    }

    /// Each texel's tree: of the trees whose columns hold it, the least by the meshers' rank
    /// (`tree_tint::column_rank`), so a leaf hands over with the tree its chunk owned it to.
    fn raster(&mut self) {
        let n = self.n as i32;
        self.owner.fill(NONE);
        let mut best: Vec<Option<(i64, [i32; 3])>> = vec![None; self.owner.len()];
        for (ti, t) in self.trees.iter().enumerate() {
            let [x0, z0, x1, z1] = t.columns;
            let (o0, o1) = (self.origin[0], self.origin[1]);
            for z in (z0.max(o1))..=(z1.min(o1 + n - 1)) {
                for x in (x0.max(o0))..=(x1.min(o0 + n - 1)) {
                    let at = ((z - o1) * n + (x - o0)) as usize;
                    let rank = dwell_world::tree_tint::column_rank(t.key, x, z);
                    if best[at].is_none_or(|b| rank < b) {
                        best[at] = Some(rank);
                        self.owner[at] = ti as u32;
                    }
                }
            }
        }
    }
}

pub fn layout_entry() -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: BINDING,
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// The map on the GPU: two planes of [`window`]² bytes as words.
pub struct TreeFadeGpu {
    pub buffer: wgpu::Buffer,
}

impl TreeFadeGpu {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tree fades"),
                size: Self::bytes(),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    pub fn group_entry(&self) -> wgpu::BindGroupEntry<'_> {
        wgpu::BindGroupEntry {
            binding: BINDING,
            resource: self.buffer.as_entire_binding(),
        }
    }

    /// Writes the whole map (`texels` [`window`]² bytes).
    pub fn write(&self, queue: &wgpu::Queue, texels: &[u8]) {
        if texels.len() as u64 == Self::bytes() {
            queue.write_buffer(&self.buffer, 0, texels);
        }
    }

    /// GPU bytes held: the near shares' plane and the cards'.
    pub fn bytes() -> u64 {
        2 * u64::from(window()).pow(2)
    }
}

/// The shader's half (joined to the scene shaders): `tree_near_at`, a map texel's near share, and
/// `tree_near_share`, a leaf fragment's.
pub fn wgsl() -> String {
    format!(
        "@group(0) @binding({BINDING}) var<storage, read> tree_fades: array<u32>;
const TREE_FADE_N: i32 = {n};
// How far (m) a tree's leaf card reaches from the eye (`cards_reach`): past it, dropped whole.
const TREE_CARDS_REACH: f32 = {cards:?};

// The map's `plane` (0 the near trees' shares, 1 their cards') at `p` m (face-local x, z) from
// the map's corner (render/tree_fade.rs); 0 outside it.
fn tree_plane_at(plane: u32, p: vec2f) -> f32 {{
    let t = vec2i(floor(p));
    if (t.x < 0 || t.y < 0 || t.x >= TREE_FADE_N || t.y >= TREE_FADE_N) {{
        return 0.0;
    }}
    let i = plane * u32(TREE_FADE_N * TREE_FADE_N) + u32(t.y * TREE_FADE_N + t.x);
    return f32((tree_fades[i / 4u] >> ((i % 4u) * 8u)) & 0xffu) / 255.0;
}}

// The near tree's share (0–1) at `p` m (face-local x, z) from the map's corner.
fn tree_near_at(p: vec2f) -> f32 {{
    return tree_plane_at(0u, p);
}}

// A leaf card's share (`TreeFades` cards): its tree's cards' state, switched in time (BUGS.md
// #157). A card on the other face is drawn.
fn tree_cards_share(rel: vec3f) -> f32 {{
    let face = frame.eye.y;
    if (face_at(frame.eye.x + rel.y) != face) {{
        return 1.0;
    }}
    return tree_plane_at(1u, frame.far_trees.xy + face_vector(face, rel).xz);
}}

// A tree leaf vertex's fade tree (`plant`: its `plants` stream; BUGS.md #197): the column in the
// map of the anchor its fade start packs (`dwell_mesh::pack_tree_owner`, from its chunk's origin
// `origin` relative to the eye), or x −1e6 for none (a leaf meshed without the trees' claims).
fn tree_owner_at(plant: vec4f, origin: vec3f) -> vec2f {{
    if (plant.w >= 0.0 || plant.z < 0.0) {{
        return vec2f(-1e6, 0.0);
    }}
    let k = u32(plant.z);
    let rel = vec2f(f32(i32(k / 256u) - 128), f32(i32(k % 256u) - 128)) + 0.5;
    return frame.far_trees.xy + origin.xz + rel;
}}

// A leaf fragment's share by its fade tree's state at `owner` (the map's texel of its anchor,
// the one its impostor reads), 1 when no impostors draw or on the other face (`tree_near_share`).
fn tree_owner_share(owner: vec2f, rel: vec3f) -> f32 {{
    if (frame.far_trees.w < 0.5) {{
        return 1.0;
    }}
    let face = frame.eye.y;
    if (face_at(frame.eye.x + rel.y) != face) {{
        return 1.0;
    }}
    return tree_near_at(owner);
}}

// The near trees' share of a leaf fragment `rel` from the eye (`TreeFades`): its tree's state, 1
// when no impostors draw. A leaf on the other face (no impostors there) is the real tree's.
fn tree_near_share(rel: vec3f) -> f32 {{
    if (frame.far_trees.w < 0.5) {{
        return 1.0;
    }}
    let face = frame.eye.y;
    if (face_at(frame.eye.x + rel.y) != face) {{
        return 1.0;
    }}
    return tree_near_at(frame.far_trees.xy + face_vector(face, rel).xz);
}}
",
        n = window(),
        cards = cards_reach(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn far() -> Far {
        Config::get().far("on").expect("the on tier")
    }

    /// A small tree's rows from its anchor's (`Tree::rows`): 6 m tall.
    fn rows_of(row: i32) -> [i32; 2] {
        [row, row + 12]
    }

    /// The columns a tree anchored at `key` owns `r` m round it (`Tree::columns`).
    fn square(key: [i32; 3], r: f32) -> [i32; 4] {
        let r = r.floor() as i32;
        [key[0] - r, key[2] - r, key[0] + r, key[2] + r]
    }

    /// A row of trees along +x from the eye's column, 2 m apart.
    fn row(ground: f32) -> Vec<Tree> {
        (0..60)
            .map(|k| {
                let x = 4.0 + 2.0 * k as f32;
                Tree {
                    key: [x as i32, 0, 0],
                    foot: [x + 0.5, ground, 0.5],
                    centre_y: 6.0,
                    columns: square([x as i32, 0, 0], 1.2),
                    rows: rows_of(0),
                    baked: true,
                }
            })
            .collect()
    }

    fn eye_at(face: FaceFrame, local: [f64; 3]) -> [f64; 3] {
        face.point(local)
    }

    fn step(f: &mut TreeFades, now: f64, face: FaceFrame, eye: [f64; 3], trees: &[Tree]) -> bool {
        step_drawn(f, now, face, eye, trees, |_| true)
    }

    fn step_drawn(
        f: &mut TreeFades,
        now: f64,
        face: FaceFrame,
        eye: [f64; 3],
        trees: &[Tree],
        drawn: impl Fn(&Tree) -> bool,
    ) -> bool {
        let far = far();
        let list = trees.to_vec();
        f.update(
            now,
            face,
            eye,
            &far,
            move || Box::new(list.into_iter()),
            drawn,
        )
    }

    dwell_world::both_faces! {
        /// BUGS.md #255 (owner, 2026-12-03: "create tooling to test when a given tree or its
        /// billboard or both are present at a given distance"): the report says per tree its
        /// share and whose columns its box covers. A small tree near the eye (its real self) and
        /// a big one farther out (its billboard) whose box reaches over the small one's columns:
        /// the big one's report counts those columns as owned by a near tree (`other_near`),
        /// where its real leaves show with the small one's while its billboard draws.
        fn the_report_counts_a_billboard_trees_columns_owned_by_a_near_tree(face: FaceFrame) {
            let far = far();
            let small = Tree {
                key: [10, 0, 0],
                foot: [10.5, 10.0, 0.5],
                centre_y: 3.0,
                columns: square([10, 0, 0], 1.0), rows: rows_of(0),
                baked: true,
            };
            let x = far.out_m as i32 + 6;
            let big = Tree {
                key: [x, 0, 0],
                foot: [x as f32 + 0.5, 10.0, 0.5],
                centre_y: 3.0,
                // reaching back over the small tree's columns
                columns: [8, -3, x + 3, 3], rows: rows_of(0),
                baked: true,
            };
            let mut f = TreeFades::new(window());
            let eye = eye_at(face, [0.5, 13.0, 0.5]);
            step(&mut f, 0.0, face, eye, &[small, big]);
            let rows = f.report(10.0, face, eye, &far, 1000.0);
            let s = rows.iter().find(|r| r.key == small.key).expect("the small tree");
            let b = rows.iter().find(|r| r.key == big.key).expect("the big tree");
            assert_eq!(s.share, 1.0, "the small tree near");
            assert_eq!(b.share, 0.0, "the big tree its billboard");
            assert!(b.other_near_texels > 0, "its box over a near tree's columns: {b:?}");
            assert_eq!(s.other_near_texels, 0, "{s:?}");
            assert!(rows[0].crown_m <= rows[1].crown_m, "nearest first");
        }
    }

    dwell_world::both_faces! {
        /// A tree's mesh is asked of the chunk holding the ground cell under its trunk.
        fn a_trees_ground_chunk_holds_the_cell_under_its_foot(face: FaceFrame) {
            for (foot_y, row) in [(10.0f32, 19), (16.0, 31), (15.5, 30)] {
                let t = Tree {
                    key: [3, row + 1, -40],
                    foot: [3.5, foot_y, -39.5],
                    centre_y: 5.0,
                    columns: square([3, row + 1, -40], 2.0), rows: rows_of(row + 1),
                    baked: true,
                };
                let under = face.cell([3, row, -40]);
                assert_eq!(
                    ground_chunk(face, &t),
                    dwell_world::chunk_of(under[0], under[1], under[2]),
                    "foot at {foot_y} m"
                );
            }
        }
    }

    dwell_world::both_faces! {
        /// Trees vanished as the camera came close (owner, 2026-11-14: "Trees were disappearing
        /// when getting close"; BUGS.md #172): a tree switched to its real leaves
        /// by distance alone, so where its chunk's mesh wasn't drawn (not streamed yet, a theater
        /// camera far from the body, the LOD drawing there) its impostor faded out over nothing.
        /// A tree stays its impostor until its mesh is drawn, then fades to it in time.
        fn a_near_tree_stays_its_impostor_until_its_mesh_is_drawn(face: FaceFrame) {
            let far = far();
            let tree = Tree {
                key: [0, 0, 0],
                foot: [0.5, 10.0, 0.5],
                centre_y: 5.0,
                columns: square([0, 0, 0], 2.0), rows: rows_of(0),
                baked: true,
            };
            let trees = [tree];
            let mut f = TreeFades::new(window());
            let eye = eye_at(face, [0.5 - f64::from(far.in_m) * 0.5, 15.0, 0.5]);
            // First seen near with no mesh, and for a while: the impostor, whole.
            let mut now = 0.0;
            while now < 1.0 {
                step_drawn(&mut f, now, face, eye, &trees, |_| false);
                assert_eq!(f.share_at(0.5, 0.5), 0.0, "at {now} s: no mesh, the impostor");
                now += 0.05;
            }
            // Its mesh arrives: one fade to the real tree, done in fadeS.
            let at = now;
            let mut last = 0.0;
            while now < at + f64::from(far.fade_s) + 0.05 {
                step_drawn(&mut f, now, face, eye, &trees, |_| true);
                let s = f.share_at(0.5, 0.5);
                assert!(s >= last, "fading in: {s} after {last}");
                last = s;
                now += 0.02;
            }
            assert_eq!(f.share_at(0.5, 0.5), 1.0, "the real tree once its mesh draws");
            // Its mesh goes (the chunk unloaded, the LOD draws there again): back to the impostor.
            let at = now;
            while now < at + f64::from(far.fade_s) + 0.05 {
                step_drawn(&mut f, now, face, eye, &trees, |_| false);
                now += 0.02;
            }
            assert_eq!(f.share_at(0.5, 0.5), 0.0, "the impostor again");
        }
    }

    dwell_world::both_faces! {
        /// BUGS.md #154: a still eye at any distance sees every tree fully near or fully its
        /// impostor once the fade time is past, the old fade band included (48–64 m, where both
        /// drew half each before).
        fn a_still_eye_sees_no_half_faded_tree_at_any_distance(face: FaceFrame) {
            let trees = row(10.0);
            let far = far();
            for eye_x in [0.0, 6.0, 13.0, 21.0] {
                let mut f = TreeFades::new(window());
                let eye = eye_at(face, [eye_x, 16.0, 0.5]);
                for k in 0..30 {
                    step(&mut f, f64::from(k) * 0.05, face, eye, &trees);
                }
                let mut near = 0;
                for t in &trees {
                    let s = f.share_at(f64::from(t.foot[0]), f64::from(t.foot[2]));
                    assert!(s == 0.0 || s == 1.0, "a tree at {:?} drawn at {s}", t.foot);
                    let d = ((f64::from(t.foot[0]) - eye_x).powi(2)
                        + (f64::from(t.foot[1] + t.centre_y) - 16.0).powi(2))
                    .sqrt() as f32;
                    if d < far.in_m {
                        assert_eq!(s, 1.0, "a tree {d} m off is the real one");
                    }
                    if d > far.out_m {
                        assert_eq!(s, 0.0, "a tree {d} m off is its impostor");
                    }
                    near += usize::from(s == 1.0);
                }
                assert!(near > 0 && near < trees.len(), "the row spans the switch");
            }
        }
    }

    dwell_world::both_faces! {
        /// The canopy stays whole from above (BUGS.md #162): a tree straight below the eye, at
        /// any height, is drawn once the fade time is past, as its real leaves (its chunk's
        /// cutout drawn whole) or as its impostor (within the far trees' reach).
        fn a_tree_straight_below_is_always_drawn(face: FaceFrame) {
            let far = far();
            let tree = Tree {
                key: [0, 0, 0],
                foot: [0.5, 10.0, 0.5],
                centre_y: 6.0,
                columns: square([0, 0, 0], 1.2), rows: rows_of(0),
                baked: true,
            };
            let trees = vec![tree];
            for h in [17.0, 20.0, 25.0, 30.0, 35.0, 40.0, 50.0, 60.0, 80.0, 120.0, 200.0] {
                let mut f = TreeFades::new(window());
                let eye = eye_at(face, [0.5, 10.0 + h, 0.5]);
                for k in 0..30 {
                    step(&mut f, f64::from(k) * 0.05, face, eye, &trees);
                }
                let s = f.share_at(0.5, 0.5);
                let d = (h - 6.0) as f32; // the eye to the crown's centre
                if s == 1.0 {
                    let leaf = (d - CROWN_M).max(0.0);
                    assert_eq!(
                        crate::render::impostors::cutout_draw(Some(far), leaf),
                        crate::render::impostors::CutoutDraw::All,
                        "{h} m up: the real tree's leaves are drawn"
                    );
                } else {
                    assert_eq!(s, 0.0, "{h} m up: whole, not half faded");
                    assert!(
                        d <= crate::render::impostors::reach(&far),
                        "{h} m up: its impostor is drawn"
                    );
                }
            }
        }
    }

    dwell_world::both_faces! {
        /// Crossing the switch distance starts one fade, done in `fadeS`; then nothing moves.
        fn crossing_the_switch_fades_once_over_time(face: FaceFrame) {
            let far = far();
            let tree = Tree {
                key: [0, 0, 0],
                foot: [0.5, 10.0, 0.5],
                centre_y: 5.0,
                columns: square([0, 0, 0], 2.0), rows: rows_of(0),
                baked: true,
            };
            let trees = [tree];
            let mut f = TreeFades::new(window());
            let at = |d: f64| eye_at(face, [0.5 - d, 15.0, 0.5]);
            step(&mut f, 0.0, face, at(f64::from(far.in_m) - 5.0), &trees);
            assert_eq!(f.share_at(0.5, 0.5), 1.0, "near: the real tree");
            // Back past outM: one switch, fading over fadeS, the share falling with time alone.
            let mut now = 1.0;
            let mut last = 1.0;
            let out = at(f64::from(far.out_m) + 1.0);
            step(&mut f, now, face, out, &trees);
            let since = f.state([0, 0, 0]).unwrap().since;
            assert_eq!(since, now, "switched once, now");
            while now < 1.0 + f64::from(far.fade_s) {
                now += 0.02;
                step(&mut f, now, face, out, &trees);
                let s = f.share_at(0.5, 0.5);
                assert!(s <= last, "fading out: {s} after {last}");
                last = s;
            }
            assert_eq!(f.share_at(0.5, 0.5), 0.0, "the impostor alone after fadeS");
            assert_eq!(f.state([0, 0, 0]).unwrap().since, since, "no second switch");
        }
    }

    // face-a-only: switch_distance is face-local arithmetic, the same on either face.
    #[test]
    fn a_tree_switches_by_the_nearest_point_of_its_trunk_whatever_its_size() {
        // Owner, 2026-12-03: "it would be the closest point of the tree trunk, so you could
        // simplify as a vertical line only, depending on your own vertical height for closest
        // point sampling ... regardless of tree size it becomes high detail when you get close to
        // any part of it". A small tree and a giant (a box 8 m round its trunk, 30 m tall), each
        // 50 m off (inside `inM`) at the eye's height: both near by the same rule. Red before: the
        // giant switched by its box's far edge, 58 m, past `outM`, a billboard. Above a trunk's top
        // the height past it counts; level with it, only the horizontal distance.
        let far = far();
        let small = Tree {
            key: [50, 20, 0],
            foot: [50.5, 10.0, 0.5],
            centre_y: 3.0,
            columns: square([50, 20, 0], 2.0),
            rows: [20, 32],
            baked: true,
        };
        let giant = Tree {
            key: [50, 20, 0],
            foot: [50.5, 10.0, 0.5],
            centre_y: 15.0,
            columns: square([50, 20, 0], 8.0),
            rows: [20, 79],
            baked: true,
        };
        let eye = [0.5, 12.0, 0.5];
        for t in [small, giant] {
            let d = switch_distance(&t, eye);
            assert!((d - 50.0).abs() < 1e-3, "{d}");
            assert!(d < far.in_m, "near at 50 m from its trunk");
        }
        // 20 m over the small tree's top (16.5 m): sqrt(50² + 20²)
        let high = switch_distance(&small, [0.5, 36.5, 0.5]);
        assert!(
            (high - (50.0f32 * 50.0 + 20.0 * 20.0).sqrt()).abs() < 1e-3,
            "{high}"
        );
        // level with the giant's trunk at that height: still 50 m
        assert!((switch_distance(&giant, [0.5, 36.5, 0.5]) - 50.0).abs() < 1e-3);
    }

    // face-a-only: the trees' data, face-local.
    #[test]
    fn a_crown_spreads_within_the_leaves_reach() {
        // The switch is by the trunk now (owner, 2026-12-03), so a near tree's leaves lie as far
        // past the switch as its crown spreads from its trunk; the leaves' reach allows CROWN_M
        // (owner: widen the reach so no leaf is cut). Every far tree, fully grown, over a broad
        // stretch of seed 0's world spreads within it (8 m at most, 2026-12-03): a species that
        // grew wider would fail here, and the reach would have to grow with it.
        let t = dwell_worldgen::BifacialTerrain::for_generator(dwell_world::GENERATOR_TERRAIN, 0)
            .expect("terrain");
        let mut n = 0;
        for k in 0..12 {
            let (x, z) = (k * 211 - 3000, k * 173 - 2500);
            for tr in t
                .local(dwell_world::Face::A)
                .far_trees((x, z), (x + 255, z + 255))
            {
                let g = tr.grown_by(1e6);
                let a = g.anchor;
                let spread = [
                    a[0] - g.columns[0],
                    a[2] - g.columns[1],
                    g.columns[2] - a[0],
                    g.columns[3] - a[2],
                ]
                .into_iter()
                .max()
                .unwrap_or(0);
                assert!(
                    spread as f32 <= CROWN_M,
                    "a crown {spread} m from its trunk: {a:?}"
                );
                n += 1;
            }
        }
        assert!(n > 100, "{n} trees");
    }

    dwell_world::both_faces! {
        /// Standing at the boundary (between inM and outM) and wobbling there switches nothing.
        fn the_gap_between_in_and_out_keeps_a_tree_from_flickering(face: FaceFrame) {
            let far = far();
            // its trunk from 10 m up to 16.5 m, the eye at 15 m: the distance is the horizontal one
            let tree = Tree {
                key: [0, 0, 0],
                foot: [0.5, 10.0, 0.5],
                centre_y: 5.0,
                columns: square([0, 0, 0], 2.0), rows: rows_of(20),
                baked: true,
            };
            let trees = [tree];
            let mut f = TreeFades::new(window());
            let at = |d: f64| eye_at(face, [0.5 - d, 15.0, 0.5]);
            step(&mut f, 0.0, face, at(f64::from(far.out_m) + 0.5), &trees);
            step(&mut f, 0.01, face, at(f64::from(far.in_m) - 0.5), &trees);
            let since = f.state([0, 0, 0]).unwrap().since;
            let gap = f64::from(far.out_m - far.in_m);
            for k in 0..200 {
                let wobble = f64::from(far.in_m) + 0.2 + (gap - 0.4) * ((k % 7) as f64 / 6.0);
                step(&mut f, 0.02 + f64::from(k) * 0.016, face, at(wobble), &trees);
            }
            let s = f.state([0, 0, 0]).unwrap();
            assert!(s.near && s.since == since, "no switch inside the gap: {s:?}");
            assert_eq!(f.share_at(0.5, 0.5), 1.0);
        }
    }

    dwell_world::both_faces! {
        /// A tree's leaves away from its foot read its own state (its crown's texels), and an
        /// unbaked impostor keeps its tree the real one.
        fn a_crown_reads_its_trees_state_and_an_unbaked_tree_stays_real(face: FaceFrame) {
            let far = far();
            let d = f64::from(far.out_m) + 4.0;
            let trees = [
                Tree { key: [0, 0, 0], foot: [0.5, 10.0, 0.5], centre_y: 4.0, columns: square([0, 0, 0], 3.0), rows: rows_of(0), baked: true },
                Tree { key: [0, 0, 8], foot: [0.5, 10.0, 8.5], centre_y: 4.0, columns: square([0, 0, 8], 3.0), rows: rows_of(0), baked: false },
            ];
            let mut f = TreeFades::new(window());
            step(&mut f, 0.0, face, eye_at(face, [0.5 - d, 14.0, 4.5]), &trees);
            assert_eq!(f.share_at(-1.5, 1.5), 0.0, "the far tree's crown edge: its impostor");
            assert_eq!(f.share_at(1.5, 8.0), 1.0, "the unbaked one's: the real leaves");
        }
    }

    dwell_world::both_faces! {
        /// BUGS.md #157: the leaf cards dissolved over 24–40 m by distance, so a still eye saw
        /// every tree in that band stippled. Each tree's cards are now on or off by its crown's
        /// distance, switched in time: once the fade time is past, every share is 0 or 1.
        fn a_still_eye_sees_every_trees_cards_whole_or_gone(face: FaceFrame) {
            let trees = row(10.0);
            let [cards_in, cards_out] = cards_range();
            for eye_x in [0.0, 5.0, 11.0] {
                let mut f = TreeFades::new(window());
                let eye = eye_at(face, [eye_x, 16.0, 0.5]);
                for k in 0..30 {
                    step(&mut f, f64::from(k) * 0.05, face, eye, &trees);
                }
                let (mut on, mut off) = (0, 0);
                for t in &trees {
                    let s = f.cards_at(f64::from(t.foot[0]), f64::from(t.foot[2]));
                    assert!(s == 0.0 || s == 1.0, "a tree's cards at {:?} drawn at {s}", t.foot);
                    let d = ((f64::from(t.foot[0]) - eye_x).powi(2)
                        + (f64::from(t.foot[1] + t.centre_y) - 16.0).powi(2))
                    .sqrt() as f32;
                    if d < cards_in {
                        assert_eq!(s, 1.0, "a tree {d} m off has its cards");
                    }
                    if d > cards_out {
                        assert_eq!(s, 0.0, "a tree {d} m off has none");
                    }
                    on += usize::from(s == 1.0);
                    off += usize::from(s == 0.0);
                }
                assert!(on > 0 && off > 0, "the row spans the cards' switch");
            }
        }
    }

    dwell_world::both_faces! {
        /// Crossing the cards' switch starts one fade over `fadeS`; then they stay put.
        fn a_trees_cards_fade_once_in_time_when_it_crosses_their_switch(face: FaceFrame) {
            let far = far();
            let [cards_in, cards_out] = cards_range();
            let tree = Tree {
                key: [0, 0, 0],
                foot: [0.5, 10.0, 0.5],
                centre_y: 5.0,
                columns: square([0, 0, 0], 2.0), rows: rows_of(0),
                baked: true,
            };
            let trees = [tree];
            let mut f = TreeFades::new(window());
            let at = |d: f64| eye_at(face, [0.5 - d, 15.0, 0.5]);
            step(&mut f, 0.0, face, at(f64::from(cards_in) - 3.0), &trees);
            assert_eq!(f.cards_at(0.5, 0.5), 1.0);
            let out = at(f64::from(cards_out) + 1.0);
            let mut now = 1.0;
            step(&mut f, now, face, out, &trees);
            let mid = f.cards_at(0.5, 0.5);
            assert!(mid > 0.5, "just switched: {mid}");
            while now < 1.0 + f64::from(far.fade_s) + 0.05 {
                now += 0.02;
                step(&mut f, now, face, out, &trees);
            }
            assert_eq!(f.cards_at(0.5, 0.5), 0.0, "gone after fadeS");
            assert_eq!(f.share_at(0.5, 0.5), 1.0, "the tree itself still the real one");
        }
    }

    #[test]
    fn the_cards_switch_is_the_leaves_data_and_inside_the_map() {
        // face-a-only: sizes only.
        let c = &dwell_look::leaves::LEAVES.cards;
        let [a, b] = cards_range();
        assert_eq!(a, c.fade_start_m as f32);
        assert!(a < b && b <= c.fade_end_m as f32);
        assert!(window() as f32 / 2.0 - SNAP_M as f32 >= cards_reach());
        assert!(wgsl().contains("fn tree_cards_share("));
    }

    #[test]
    fn a_reversal_mid_fade_carries_on_from_its_share() {
        // face-a-only: time only.
        let mut s = State::settled(true);
        s.switch(false, 10.0, 0.4);
        let mid = s.near_share(10.1, 0.4);
        assert!((mid - 0.75).abs() < 1e-4, "{mid}");
        s.switch(true, 10.1, 0.4);
        assert!((s.near_share(10.1, 0.4) - mid).abs() < 1e-4, "no jump");
        assert_eq!(s.near_share(10.3, 0.4), 1.0);
    }

    #[test]
    fn the_window_covers_the_leaves_reach_about_the_eye() {
        // face-a-only: sizes only.
        let far = far();
        let n = window();
        assert_eq!(n % 4, 0);
        assert!(n as f32 / 2.0 - SNAP_M as f32 >= leaves_reach(&far), "{n}");
        assert!(wgsl().contains(&format!("TREE_FADE_N: i32 = {n};")));
    }
}
