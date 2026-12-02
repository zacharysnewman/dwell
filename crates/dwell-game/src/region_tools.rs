//! The region tools (ARCHITECTURE.md §6.5; structure sandbox S3): a two-corner box selection, fill,
//! hollow, replace and clear with the hotbar's block, copy, paste with a ghost box (rotated and
//! mirrored on paste), and undo/redo as a client-side stack of region diffs replayed as region
//! edits. Each edit is a `RegionEdit` the server validates; like single edits, it is predicted
//! (`edit_prediction.rs`): the client shows it at once and reconciles with the server's acks.
//!
//! A diff keeps the box's states read from the client's world just before the edit is sent: undo
//! pastes them back (and keeps what it replaced, for redo). Edits only go to a server that
//! announced `welcome_flags::REGION_EDITS`.
//!
//! A brush stroke (BRUSHES.md, `brush_tool.rs`) is one undo step of several pastes whose untouched
//! cells are `KEEP`; its edits wait in a queue and go out as the server's cell rate allows
//! ([`RegionTools::pump`]). With a server that takes `KEEP` cells (`welcome_flags::BRUSHES`),
//! undo keeps unbreakable cells as `KEEP` too, since no paste may put one down.

use std::collections::VecDeque;

use dwell_blocks::StateId;
use dwell_protocol::{Message, RegionEdit, RegionEditOp, region_edit};
use dwell_world::FaceFrame;
use dwell_world::VoxelWorld;
use dwell_world::edit::unbreakable;
use dwell_world::region::{KEEP, PasteTransform, box_distance_sq, box_in_world_of, read_box};

/// Undo steps kept (each holds its boxes' states twice; a brush stroke's boxes are trimmed to
/// the cells it changes).
pub const UNDO_DEPTH: usize = 64;

/// The most cells a structure loaded from the library may have (a memory guard, 8 MB of states):
/// the library's own limit is data (`shared/structures/library.json`: `tileSize` × `maxTiles`,
/// enforced where it is saved and read, `client/src/local/structureLibrary.ts`); a test checks
/// that limit fits under this one.
pub const MAX_CLIPBOARD_CELLS: usize = 1 << 22;

/// What a key asks of the tools (bindings: [`tool_for_key`], the controls table in
/// `client/src/ui/controls.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolAction {
    /// The aimed-at block is the selection's first corner (and, until the second is set, its
    /// only cell).
    CornerA,
    CornerB,
    Deselect,
    /// The selection set to the hotbar's block.
    Fill,
    /// The selection's shell set to the hotbar's block, air inside.
    Hollow,
    /// The aimed-at block's state, within the selection, turned into the hotbar's block.
    Replace,
    /// The selection set to air.
    Clear,
    Copy,
    /// Paste mode on or off (the ghost box follows the crosshair).
    PasteMode,
    Rotate,
    Mirror,
    /// Pastes at the ghost box (right click in paste mode).
    Paste,
    Undo,
    Redo,
}

/// The tool a key press asks for: `code` is `KeyboardEvent.code`; `command` is Ctrl or ⌘ held.
pub fn tool_for_key(code: &str, command: bool, shift: bool) -> Option<ToolAction> {
    use ToolAction as T;
    if command {
        return match code {
            "KeyC" => Some(T::Copy),
            "KeyV" => Some(T::PasteMode),
            "KeyZ" if shift => Some(T::Redo),
            "KeyZ" => Some(T::Undo),
            "KeyY" => Some(T::Redo),
            _ => None,
        };
    }
    match code {
        "KeyB" => Some(T::CornerA),
        "KeyN" => Some(T::CornerB),
        "KeyX" => Some(T::Deselect),
        "KeyG" => Some(T::Fill),
        "KeyH" => Some(T::Hollow),
        "KeyT" => Some(T::Replace),
        "Delete" | "Backspace" => Some(T::Clear),
        "KeyR" => Some(T::Rotate),
        "KeyM" => Some(T::Mirror),
        _ => None,
    }
}

/// How far in front of the eye a corner goes where the crosshair aims at no block (m). Owner,
/// 2026-11-15: "If there's no block under your cross hair it should pick the block 0.5m in front of
/// you (crosshair)." On desktop and touch alike.
pub const AHEAD_M: f64 = 0.5;

/// A paste box's least corner (face-local cells) for a box of `size` aimed at cell `at` from the
/// eye at `eye` (face-local m): centred on `at` and standing on it, as before, where that clears
/// the player's body about the eye; else its near side on `at` along the horizontal axis the eye
/// looks most along, centred across, pushed on along that axis until it clears the body (owner,
/// 2026-11-15: a paste never overlaps your position).
pub fn paste_min(at: [i32; 3], size: [i32; 3], eye: [f64; 3]) -> [i32; 3] {
    let d = [
        f64::from(at[0]) + 0.5 - eye[0],
        f64::from(at[2]) + 0.5 - eye[2],
    ];
    let (axis, other) = if d[0].abs() >= d[1].abs() {
        (0, 2)
    } else {
        (2, 0)
    };
    let ahead = if axis == 0 { d[0] } else { d[1] };
    let sign = if ahead < 0.0 { -1 } else { 1 };
    let mut min = [0; 3];
    min[1] = at[1];
    min[other] = at[other] - size[other] / 2;
    min[axis] = if sign > 0 {
        at[axis]
    } else {
        at[axis] - size[axis] + 1
    };
    // The body: a column about the eye, from the feet to just over the head.
    let (r, below, above) = (0.45, 1.75, 0.25);
    let overlaps = |m: [i32; 3]| {
        let h = dwell_world::CELL_H;
        let x = (f64::from(m[0]), f64::from(m[0] + size[0]));
        let z = (f64::from(m[2]), f64::from(m[2] + size[2]));
        let y = (f64::from(m[1]) * h, f64::from(m[1] + size[1]) * h);
        x.0 < eye[0] + r
            && x.1 > eye[0] - r
            && z.0 < eye[2] + r
            && z.1 > eye[2] - r
            && y.0 < eye[1] + above
            && y.1 > eye[1] - below
    };
    // Centred on the cell, as before, wherever that clears the body.
    let centred = [at[0] - size[0] / 2, at[1], at[2] - size[2] / 2];
    if !overlaps(centred) {
        return centred;
    }
    for _ in 0..256 {
        if !overlaps(min) {
            break;
        }
        min[axis] += sign;
    }
    min
}

/// The cell [`AHEAD_M`] along the crosshair's ray from `eye` (`dir` a unit world direction, as the
/// face's view gives it: the ray is the world's, so it holds on either face).
pub fn ahead_cell(eye: [f64; 3], dir: [f64; 3]) -> [i32; 3] {
    dwell_world::cell_of_pos(std::array::from_fn(|i| eye[i] + dir[i] * AHEAD_M))
}

/// What the tools read from the client: a box of states, or `None` where its chunks are not loaded.
pub trait BoxSource {
    fn read_box(&mut self, min: [i32; 3], size: [i32; 3]) -> Option<Vec<StateId>>;
}

impl BoxSource for VoxelWorld {
    fn read_box(&mut self, min: [i32; 3], size: [i32; 3]) -> Option<Vec<StateId>> {
        read_box(self, min, size)
    }
}

/// The moment's view of the player for a tool action.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolContext {
    /// The aimed-at block.
    pub target: Option<[i32; 3]>,
    /// The cell [`AHEAD_M`] in front of the eye along the crosshair ([`ahead_cell`]): a corner's
    /// cell where no block is aimed at (owner, 2026-11-15).
    pub ahead: Option<[i32; 3]>,
    /// Its state.
    pub target_state: StateId,
    /// The cell a block would be placed in (next to the target, through the aimed-at face).
    pub placement: Option<[i32; 3]>,
    /// The hotbar's block.
    pub material: StateId,
    pub eye: Option<[f64; 3]>,
    pub now_ms: f64,
}

/// A box the renderer outlines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolBox {
    pub min: [i32; 3],
    pub size: [i32; 3],
    pub kind: ToolBoxKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolBoxKind {
    Selection,
    /// Where a paste would go.
    Ghost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Clipboard {
    size: [i32; 3],
    cells: Vec<StateId>,
    /// Cells that keep what is in the world where they land (a structure's `null` cells); empty
    /// for a copy, which sets every cell.
    keep: Vec<bool>,
    /// A saved structure from the library (`load_clipboard`), not a copy: its paste is a structure
    /// placement (`RegionEditOp::Structure` to a server that takes it).
    structure: bool,
    /// A moving body's cells (`copy_body`, or a structure saved from one): its paste is a moving
    /// body again (`Message::BodyPaste`; owner, 2026-11-23: "A moving body again").
    body: bool,
}

/// One edit of an undo step: the box and its states before `edit` (what undo pastes back; `KEEP`
/// where it leaves a cell alone).
#[derive(Clone, Debug, PartialEq)]
struct Diff {
    min: [i32; 3],
    size: [u8; 3],
    before: Vec<StateId>,
    edit: RegionEdit,
}

#[derive(Clone, Debug)]
pub struct RegionTools {
    /// The server takes region edits (`welcome_flags::REGION_EDITS`).
    pub enabled: bool,
    /// The server takes `KEEP` paste cells and brushes (`welcome_flags::BRUSHES`).
    pub keep: bool,
    /// How far from the eye an edit's nearest cell may be (m): `region_edit::REACH`, or the world
    /// type's brush reach (`dwell_world::region::region_reach`, without its slack).
    pub reach: f32,
    /// The world's mode places saved structures (`modes::Ability::Structures`, creative only for
    /// now): [`load_clipboard`](Self::load_clipboard) refuses without it.
    pub structures: bool,
    /// The server takes structure placements as such (the `structures.place` capability,
    /// ARCHITECTURE.md §8.3): a library structure pastes as `RegionEditOp::Structure`, which the
    /// server refuses outside a mode with `structures`. Without it (an older server), plain
    /// `Paste`s, validated as any paste (STRUCTURES.md §9).
    pub structure_ops: bool,
    /// The server pastes bodies as bodies (the `bodies.paste` capability): a body's paste goes
    /// as `Message::BodyPaste`; without it, it is refused with a note.
    pub body_ops: bool,
    /// The world's disc and build volume (its size, `Game::set_world`): a box outside them is not
    /// sent (BUGS.md #109).
    pub bounds: dwell_world::WorldBounds,
    /// The region tools are in hand (the touch region bar is open, `Client::set_region_bar`): the
    /// cell a corner would take is outlined even before the first corner is set.
    pub armed: bool,
    a: Option<[i32; 3]>,
    b: Option<[i32; 3]>,
    clipboard: Option<Clipboard>,
    paste: Option<PasteTransform>,
    ghost: Option<[i32; 3]>,
    /// The eye the ghost is placed from (`paste_min`).
    ghost_eye: Option<[f64; 3]>,
    /// Steps of one or more edits (a brush stroke has several).
    undo: Vec<Vec<Diff>>,
    redo: Vec<Vec<Diff>>,
    /// Edits waiting for the rate, and how many the last batch had.
    /// With the id edit prediction gave each (`tag`), once it has.
    queue: VecDeque<(RegionEdit, Option<u32>)>,
    queued: usize,
    /// Cells the server's rate allows now (its token bucket, mirrored).
    credit: f64,
    credit_ms: f64,
    /// When the last batch was sent ([`SEND_EVERY_TICKS`]).
    sent_ms: f64,
    note: String,
}

/// Edits sent at most in one batch, and server ticks between batches: the server queues at most
/// `region_edit::MAX_QUEUED` region edits between its ticks and refuses the rest (BUGS.md #252,
/// owner, 2026-12-02: a 43 × 65 × 6 Replace's top tiles were refused, leaving the dam's top), so a
/// batch is half that, a batch every two ticks, whatever the frame rate or the frames' timing.
pub const SEND_BATCH: usize = region_edit::MAX_QUEUED / 2;
/// See [`SEND_BATCH`].
pub const SEND_EVERY_TICKS: f64 = 2.0;

impl Default for RegionTools {
    fn default() -> Self {
        Self::new()
    }
}

fn dims(size: [u8; 3]) -> [i32; 3] {
    size.map(i32::from)
}

fn fits(size: [i32; 3]) -> Option<[u8; 3]> {
    size.iter()
        .all(|&s| s >= 1 && s as usize <= region_edit::MAX_SIDE)
        .then(|| size.map(|s| s as u8))
}

fn size_text(s: [i32; 3]) -> String {
    format!("{}×{}×{}", s[0], s[1], s[2])
}

/// A clipboard's keep mask moved as `PasteTransform::apply` moves its cells.
fn transform_mask(p: PasteTransform, size: [i32; 3], keep: &[bool]) -> Vec<bool> {
    let out_size = p.size(size);
    let mut out = vec![false; keep.len()];
    let mut i = 0;
    for y in 0..size[1] {
        for z in 0..size[2] {
            for x in 0..size[0] {
                let [nx, ny, nz] = p.cell(size, [x, y, z]);
                out[(nx + out_size[0] * (nz + out_size[2] * ny)) as usize] = keep[i];
                i += 1;
            }
        }
    }
    out
}

impl RegionTools {
    pub fn new() -> Self {
        Self {
            enabled: false,
            keep: false,
            reach: region_edit::REACH,
            structures: false,
            structure_ops: false,
            body_ops: false,
            bounds: dwell_world::WorldBounds::DEFAULT,
            armed: false,
            a: None,
            b: None,
            clipboard: None,
            paste: None,
            ghost: None,
            ghost_eye: None,
            undo: Vec::new(),
            redo: Vec::new(),
            queue: VecDeque::new(),
            queued: 0,
            credit: region_edit::BURST_CELLS as f64,
            credit_ms: f64::NEG_INFINITY,
            sent_ms: f64::NEG_INFINITY,
            note: String::new(),
        }
    }

    /// The selected box: its min corner and size (possibly larger than an edit may be).
    pub fn selection(&self) -> Option<([i32; 3], [i32; 3])> {
        let a = self.a?;
        let b = self.b.unwrap_or(a);
        let min = std::array::from_fn(|i| a[i].min(b[i]));
        let size = std::array::from_fn(|i| (a[i] - b[i]).abs() + 1);
        Some((min, size))
    }

    pub fn pasting(&self) -> bool {
        self.paste.is_some()
    }

    /// Whether the cell in front of the crosshair ([`ahead_cell`]) is outlined where no block is
    /// aimed at: while a corner could be set (the tools armed, or a selection begun), not while
    /// pasting.
    pub fn shows_ahead(&self) -> bool {
        !self.pasting() && (self.armed || self.a.is_some())
    }

    pub fn undo_depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Where a paste goes for the clipboard turned as it is: on the placement cell, its near side
    /// there, reaching away from the eye, and never over the player (owner, 2026-11-15: "We need to
    /// increase the range when pasting so it doesn't overlap with your position"; [`paste_min`]).
    fn paste_box(&self, at: [i32; 3], eye: Option<[f64; 3]>) -> Option<([i32; 3], [i32; 3])> {
        let c = self.clipboard.as_ref()?;
        let size = self.paste?.size(c.size);
        // Face-local: on the placement cell, up from it; in the world through the face frame.
        let f = FaceFrame::at_row(at[1]);
        let local_at = f.cell(at);
        let local = match eye {
            Some(e) => paste_min(local_at, size, f.point(e)),
            None => [
                local_at[0] - size[0] / 2,
                local_at[1],
                local_at[2] - size[2] / 2,
            ],
        };
        Some((f.box_min(local, size), size))
    }

    /// Follows the crosshair (each frame): the ghost box's cell (the placement, or where no block
    /// is aimed at the cell ahead), and the eye it is seen from.
    pub fn aim(&mut self, placement: Option<[i32; 3]>, eye: Option<[f64; 3]>) {
        self.ghost = placement;
        self.ghost_eye = eye;
    }

    /// The boxes to outline: the selection, and in paste mode the ghost.
    pub fn boxes(&self) -> Vec<ToolBox> {
        let mut out = Vec::new();
        if let Some((min, size)) = self.selection() {
            out.push(ToolBox {
                min,
                size,
                kind: ToolBoxKind::Selection,
            });
        }
        if let Some((min, size)) = self.ghost.and_then(|g| self.paste_box(g, self.ghost_eye)) {
            out.push(ToolBox {
                min,
                size,
                kind: ToolBoxKind::Ghost,
            });
        }
        out
    }

    /// One line for the HUD: the selection or paste box and the last tool's message; empty when
    /// no tool is in use.
    pub fn status(&self) -> String {
        let mut parts = Vec::new();
        if let (Some(p), Some(c)) = (self.paste, &self.clipboard) {
            let turned = p.quarter_turns % 4 * 90;
            let mirrored = if p.mirror_x { ", mirrored" } else { "" };
            parts.push(format!(
                "Paste {} ({turned}°{mirrored}) · R rotate · M mirror · right click paste",
                size_text(p.size(c.size))
            ));
        } else if let Some((_, size)) = self.selection() {
            let n: i64 = size.iter().map(|&s| i64::from(s)).product();
            let over = if size
                .iter()
                .any(|&s| s as usize > region_edit::MAX_SELECTION_SIDE)
            {
                format!(" — at most {} a side", region_edit::MAX_SELECTION_SIDE)
            } else {
                String::new()
            };
            parts.push(format!("Selection {} ({n} blocks){over}", size_text(size)));
        }
        if let Some((sent, all)) = self.progress() {
            parts.push(format!("Sending {sent} of {all} edits"));
        } else if !self.note.is_empty() {
            parts.push(self.note.clone());
        }
        parts.join(" · ")
    }

    /// The last tool's message.
    pub fn note(&self) -> &str {
        &self.note
    }

    pub fn set_note(&mut self, note: impl Into<String>) {
        self.note = note.into();
    }

    /// Runs a tool: the request to send, if it makes one. Every action leaves a status note.
    pub fn act(
        &mut self,
        action: ToolAction,
        ctx: &ToolContext,
        world: &mut impl BoxSource,
    ) -> Option<Message> {
        use ToolAction as T;
        self.note.clear();
        match action {
            T::CornerA | T::CornerB => {
                // Nothing aimed at: the cell just in front of the crosshair (AHEAD_M).
                let Some(t) = ctx.target.or(ctx.ahead) else {
                    self.note = "Aim at a block".into();
                    return None;
                };
                if action == T::CornerA {
                    self.a = Some(t);
                    self.b = None;
                } else if self.a.is_none() {
                    self.a = Some(t);
                } else {
                    self.b = Some(t);
                }
                None
            }
            T::Deselect => {
                self.a = None;
                self.b = None;
                self.paste = None;
                None
            }
            T::Fill | T::Hollow | T::Clear | T::Replace => {
                let (min, size) = self.selection().or_else(|| {
                    self.note = "Select a box first (B, N)".into();
                    None
                })?;
                let op = match action {
                    T::Hollow => RegionEditOp::Hollow,
                    T::Replace => RegionEditOp::Replace,
                    _ => RegionEditOp::Fill,
                };
                let material = if action == T::Clear { 0 } else { ctx.material };
                if action == T::Replace && ctx.target.is_none() {
                    self.note = "Aim at the block to replace".into();
                    return None;
                }
                if fits(size).is_none() {
                    // Over one edit's side: one undo step of tiles (owner, 2026-12-01).
                    self.big_box(op, min, size, material, ctx.target_state, ctx, world);
                    return None;
                }
                let size = self.fit(size)?;
                let edit = RegionEdit {
                    op,
                    min,
                    size,
                    material,
                    from: ctx.target_state,
                    cells: Vec::new(),
                };
                self.submit(edit, ctx, world)
            }
            T::Copy => {
                let (min, size) = self.selection().or_else(|| {
                    self.note = "Select a box first (B, N)".into();
                    None
                })?;
                // Up to a selection's side (owner, 2026-12-01: "Yes, 256 like the rest"), within the
                // clipboard's cells; a paste over one edit's side goes as tiles (`paste_tiles`).
                if size
                    .iter()
                    .any(|&s| s < 1 || s as usize > region_edit::MAX_SELECTION_SIDE)
                {
                    self.note = format!(
                        "Too big: at most {} a side",
                        region_edit::MAX_SELECTION_SIDE
                    );
                    return None;
                }
                if size.iter().map(|&n| n as usize).product::<usize>() > MAX_CLIPBOARD_CELLS {
                    self.note = format!("Too big: at most {MAX_CLIPBOARD_CELLS} blocks");
                    return None;
                }
                let Some(cells) = world.read_box(min, size) else {
                    self.note = "Not loaded yet".into();
                    return None;
                };
                // Kept face-local (BIFACIAL_WORLD.md §11): it pastes upright on either face.
                self.clipboard = Some(Clipboard {
                    size,
                    cells: FaceFrame::of_box(min, size).box_cells(size, &cells),
                    keep: Vec::new(),
                    structure: false,
                    body: false,
                });
                self.note = format!("Copied {}", size_text(size));
                None
            }
            T::PasteMode => {
                if self.paste.take().is_none() {
                    if self.clipboard.is_none() {
                        self.note = "Copy a box first (Ctrl+C)".into();
                    } else {
                        self.paste = Some(PasteTransform::default());
                    }
                }
                None
            }
            T::Rotate | T::Mirror => {
                if let Some(p) = &mut self.paste {
                    if action == T::Rotate {
                        p.quarter_turns = (p.quarter_turns + 1) % 4;
                    } else {
                        p.mirror_x = !p.mirror_x;
                    }
                }
                None
            }
            T::Paste => {
                let (Some(p), Some(c)) = (self.paste, self.clipboard.clone()) else {
                    return None;
                };
                let Some((min, _)) = ctx
                    .placement
                    .or(ctx.ahead)
                    .and_then(|at| self.paste_box(at, ctx.eye))
                else {
                    self.note = "Aim where to paste".into();
                    return None;
                };
                let (size, local) = p.apply(c.size, &c.cells);
                if c.body {
                    return self.body_paste(p, &c, min, size, local);
                }
                if fits(size).is_none() {
                    // A clipboard over one edit's side (a library structure, a big copy): one undo
                    // step of tiles.
                    self.paste_tiles(p, &c, min, size, local, ctx, world);
                    return None;
                }
                let size = self.fit(size)?;
                // The clipboard is face-local: into the world through the paste's face frame.
                let f = FaceFrame::of_box(min, dims(size));
                let mut cells = f.box_cells(dims(size), &local);
                if c.keep.iter().any(|&k| k) {
                    // Kept cells take what the world holds there now: a paste sets every cell.
                    let Some(now) = world.read_box(min, dims(size)) else {
                        self.note = "Not loaded yet".into();
                        return None;
                    };
                    let kept = f.box_flags(dims(size), &transform_mask(p, c.size, &c.keep));
                    for (i, kept) in kept.into_iter().enumerate() {
                        if kept {
                            cells[i] = now[i];
                        }
                    }
                }
                let edit = RegionEdit {
                    op: self.paste_op(&c),
                    min,
                    size,
                    material: 0,
                    from: 0,
                    cells,
                };
                self.submit(edit, ctx, world)
            }
            T::Undo => self.replay(true, ctx, world),
            T::Redo => self.replay(false, ctx, world),
        }
    }

    /// Puts a moving body's cells on the clipboard (the Copy tool aimed at one, owner 2026-11-23:
    /// "Aim at it with the copy tool"): `cells` face-local, in layer order, its own grid's box of
    /// `size` (air where it has no cell), unturned: it pastes as it was built.
    pub fn copy_body(&mut self, size: [i32; 3], cells: Vec<StateId>) {
        self.note = format!("Copied the body ({})", size_text(size));
        self.clipboard = Some(Clipboard {
            size,
            cells,
            keep: Vec::new(),
            structure: false,
            body: true,
        });
    }

    /// The clipboard: its size, face-local cells (layer order) and whether it is a body's (saving
    /// it from the Structures page).
    pub fn clipboard(&self) -> Option<([i32; 3], &[StateId], bool)> {
        self.clipboard
            .as_ref()
            .map(|c| (c.size, c.cells.as_slice(), c.body))
    }

    /// A body clipboard's paste (turned to `size`, its face-local states `local`) at `min`: one
    /// `BodyPaste`, which the server makes a moving body (no undo: it is a body, not blocks).
    fn body_paste(
        &mut self,
        p: PasteTransform,
        c: &Clipboard,
        min: [i32; 3],
        size: [i32; 3],
        local: Vec<StateId>,
    ) -> Option<Message> {
        if !self.body_ops {
            self.note = "This server doesn't paste bodies (an older build)".into();
            return None;
        }
        let Some(size) = fits(size) else {
            self.note = format!("A body pastes at most {} a side", region_edit::MAX_SIDE);
            return None;
        };
        if !box_in_world_of(&self.bounds, min, dims(size)) {
            self.note = "Outside the build volume".into();
            return None;
        }
        let f = FaceFrame::of_box(min, dims(size));
        let mut cells = f.box_cells(dims(size), &local);
        if c.keep.iter().any(|&k| k) {
            let kept = f.box_flags(dims(size), &transform_mask(p, c.size, &c.keep));
            for (i, kept) in kept.into_iter().enumerate() {
                if kept {
                    cells[i] = region_edit::KEEP as StateId;
                }
            }
        }
        self.note = "Pasted the body".into();
        Some(Message::BodyPaste(RegionEdit {
            op: RegionEditOp::Paste,
            min,
            size,
            material: 0,
            from: 0,
            cells,
        }))
    }

    /// The op a paste of `c` goes as: a library structure's is a structure placement where the
    /// server takes one (`structure_ops`), anything else a plain `Paste`.
    fn paste_op(&self, c: &Clipboard) -> RegionEditOp {
        if c.structure && self.structure_ops {
            RegionEditOp::Structure
        } else {
            RegionEditOp::Paste
        }
    }

    /// Puts a structure (STRUCTURES.md §4) on the clipboard and turns paste mode on, as a copy
    /// and Ctrl+V would: `cells` in layer order, `keep` (empty, or one per cell) where it keeps
    /// what is there. Like a copy, it pastes with its bottom centre on the aimed-at cell.
    ///
    /// A structure may be larger than one edit (the library's tiles, STRUCTURES.md §9): its paste
    /// goes as one undo step of edits of at most `region_edit::MAX_SIDE` a side, sent as the rate
    /// allows. Only where the world's mode places structures (`structures`).
    pub fn load_clipboard(
        &mut self,
        size: [i32; 3],
        cells: Vec<StateId>,
        keep: Vec<bool>,
        label: &str,
        body: bool,
    ) -> Result<(), String> {
        if !self.structures {
            return Err("Saved structures are placed in creative worlds only".into());
        }
        if size.iter().any(|&s| s < 1) {
            return Err("The cells don't fill the box".into());
        }
        let volume = size.iter().map(|&n| n as usize).product::<usize>();
        if volume > MAX_CLIPBOARD_CELLS {
            return Err(format!("Too big: at most {MAX_CLIPBOARD_CELLS} blocks"));
        }
        if cells.len() != volume || !(keep.is_empty() || keep.len() == volume) {
            return Err("The cells don't fill the box".into());
        }
        if body && size.iter().any(|&s| s as usize > region_edit::MAX_SIDE) {
            return Err(format!(
                "A body pastes at most {} a side",
                region_edit::MAX_SIDE
            ));
        }
        self.clipboard = Some(Clipboard {
            size,
            cells,
            keep,
            structure: true,
            body,
        });
        self.paste = Some(PasteTransform::default());
        self.note = format!("{label}: aim and right click to paste");
        Ok(())
    }

    /// Fills, clears, hollows or replaces a selection larger than one edit (owner, 2026-12-01:
    /// "Can you increase the max world select replace size?"), up to `MAX_SELECTION_SIDE` a side:
    /// tiles of at most `MAX_SIDE` a side from its lowest corner, each an edit the server validates
    /// as any other (so any server on the line takes them), as one undo step sent as the rate
    /// allows. A hollow's tiles are pastes of their part of the shell. False (with a note) if a
    /// tile can't go: nothing is sent then.
    #[allow(clippy::too_many_arguments)]
    fn big_box(
        &mut self,
        op: RegionEditOp,
        min: [i32; 3],
        size: [i32; 3],
        material: StateId,
        from: StateId,
        ctx: &ToolContext,
        world: &mut impl BoxSource,
    ) -> bool {
        if size
            .iter()
            .any(|&s| s < 1 || s as usize > region_edit::MAX_SELECTION_SIDE)
        {
            self.note = format!(
                "Too big: at most {} a side",
                region_edit::MAX_SELECTION_SIDE
            );
            return false;
        }
        if self.busy() {
            return false;
        }
        if !self.enabled {
            self.note = "This server doesn't take region edits (an older build)".into();
            return false;
        }
        let Some(eye) = ctx.eye else {
            return false;
        };
        if !box_in_world_of(&self.bounds, min, size) {
            self.note = "Outside the build volume".into();
            return false;
        }
        let side = region_edit::MAX_SIDE as i32;
        let max: [i32; 3] = std::array::from_fn(|i| min[i] + size[i] - 1);
        let mut edits = Vec::new();
        let mut step = Vec::new();
        for ty in (0..size[1]).step_by(side as usize) {
            for tz in (0..size[2]).step_by(side as usize) {
                for tx in (0..size[0]).step_by(side as usize) {
                    let at = [tx, ty, tz];
                    let tsize: [i32; 3] = std::array::from_fn(|i| side.min(size[i] - at[i]));
                    let tmin: [i32; 3] = std::array::from_fn(|i| min[i] + at[i]);
                    let (op, cells) = if op == RegionEditOp::Hollow {
                        // The tile's part of the box's shell: the material on it, air inside.
                        let mut cells = Vec::with_capacity(tsize.iter().product::<i32>() as usize);
                        for y in 0..tsize[1] {
                            for z in 0..tsize[2] {
                                for x in 0..tsize[0] {
                                    let c = [tmin[0] + x, tmin[1] + y, tmin[2] + z];
                                    let shell = (0..3).any(|i| c[i] == min[i] || c[i] == max[i]);
                                    cells.push(if shell { material } else { 0 });
                                }
                            }
                        }
                        (RegionEditOp::Paste, cells)
                    } else {
                        (op, Vec::new())
                    };
                    let edit = RegionEdit {
                        op,
                        min: tmin,
                        size: tsize.map(|s| s as u8),
                        material,
                        from,
                        cells,
                    };
                    if !self.in_reach(&edit, eye) {
                        return false;
                    }
                    let Some(before) = world.read_box(tmin, tsize) else {
                        self.note = "Not loaded yet".into();
                        return false;
                    };
                    step.push(Diff {
                        min: edit.min,
                        size: edit.size,
                        before: self.masked(before, None),
                        edit: edit.clone(),
                    });
                    edits.push(edit);
                }
            }
        }
        self.redo.clear();
        self.push_undo(step);
        self.enqueue(edits);
        true
    }

    /// Pastes a clipboard larger than one edit (turned to `size`, its face-local states `local`) at
    /// `min`: tiles of at most `MAX_SIDE` a side from the box's lowest corner, each a `Paste` the
    /// server validates as any other (the world's rules: its mode, reach, the build volume), queued
    /// as one undo step. False (with a note) if a tile can't go: nothing is sent then.
    #[allow(clippy::too_many_arguments)]
    fn paste_tiles(
        &mut self,
        p: PasteTransform,
        c: &Clipboard,
        min: [i32; 3],
        size: [i32; 3],
        local: Vec<StateId>,
        ctx: &ToolContext,
        world: &mut impl BoxSource,
    ) -> bool {
        if self.busy() {
            return false;
        }
        if !self.enabled {
            self.note = "This server doesn't take region edits (an older build)".into();
            return false;
        }
        let Some(eye) = ctx.eye else {
            return false;
        };
        if !box_in_world_of(&self.bounds, min, size) {
            self.note = "Outside the build volume".into();
            return false;
        }
        // Into the world through the paste's face frame, as a single edit's paste is.
        let f = FaceFrame::of_box(min, size);
        let cells = f.box_cells(size, &local);
        let kept = if c.keep.iter().any(|&k| k) {
            f.box_flags(size, &transform_mask(p, c.size, &c.keep))
        } else {
            Vec::new()
        };
        let side = region_edit::MAX_SIDE as i32;
        let mut edits = Vec::new();
        let mut step = Vec::new();
        for ty in (0..size[1]).step_by(side as usize) {
            for tz in (0..size[2]).step_by(side as usize) {
                for tx in (0..size[0]).step_by(side as usize) {
                    let at = [tx, ty, tz];
                    let tsize: [i32; 3] = std::array::from_fn(|i| side.min(size[i] - at[i]));
                    let tmin: [i32; 3] = std::array::from_fn(|i| min[i] + at[i]);
                    let Some(before) = world.read_box(tmin, tsize) else {
                        self.note = "Not loaded yet".into();
                        return false;
                    };
                    let mut tile = Vec::with_capacity(before.len());
                    let mut all_kept = true;
                    for y in 0..tsize[1] {
                        for z in 0..tsize[2] {
                            for x in 0..tsize[0] {
                                let i = ((at[0] + x)
                                    + size[0] * ((at[2] + z) + size[2] * (at[1] + y)))
                                    as usize;
                                let j = tile.len();
                                if kept.get(i).copied().unwrap_or(false) {
                                    // Kept cells take what the world holds there now.
                                    tile.push(before[j]);
                                } else {
                                    all_kept = false;
                                    tile.push(cells[i]);
                                }
                            }
                        }
                    }
                    if all_kept {
                        continue;
                    }
                    let edit = RegionEdit {
                        op: self.paste_op(c),
                        min: tmin,
                        size: tsize.map(|s| s as u8),
                        material: 0,
                        from: 0,
                        cells: tile,
                    };
                    if !self.in_reach(&edit, eye) {
                        return false;
                    }
                    step.push(Diff {
                        min: edit.min,
                        size: edit.size,
                        before: self.masked(before, None),
                        edit: edit.clone(),
                    });
                    edits.push(edit);
                }
            }
        }
        if edits.is_empty() {
            self.note = "Nothing to change".into();
            return false;
        }
        self.redo.clear();
        self.push_undo(step);
        self.enqueue(edits);
        true
    }

    fn fit(&mut self, size: [i32; 3]) -> Option<[u8; 3]> {
        let f = fits(size);
        if f.is_none() {
            self.note = format!("Too big: at most {} a side", region_edit::MAX_SIDE);
        }
        f
    }
    /// The server's cell bucket: refilled at CELLS_PER_SECOND up to BURST_CELLS.
    fn refill(&mut self, now_ms: f64) {
        if self.credit_ms.is_finite() {
            let refill =
                (now_ms - self.credit_ms).max(0.0) / 1000.0 * region_edit::CELLS_PER_SECOND as f64;
            self.credit = (self.credit + refill).min(region_edit::BURST_CELLS as f64);
        }
        self.credit_ms = now_ms;
    }

    fn in_reach(&mut self, edit: &RegionEdit, eye: [f64; 3]) -> bool {
        let reach = f64::from(self.reach);
        let ok = box_distance_sq(edit.min, dims(edit.size), eye) <= reach * reach;
        if !ok {
            self.note = "Too far away".into();
        }
        ok
    }

    /// A box's states as undo keeps them: with a server that takes `KEEP` cells, unbreakable
    /// cells (which no edit changes, and no paste may put down) and the cells `like` keeps are
    /// `KEEP`.
    fn masked(&self, mut states: Vec<StateId>, like: Option<&[StateId]>) -> Vec<StateId> {
        if self.keep {
            for (i, m) in states.iter_mut().enumerate() {
                if unbreakable(*m) || like.is_some_and(|l| l.get(i) == Some(&KEEP)) {
                    *m = KEEP;
                }
            }
        }
        states
    }

    /// Checks what the server will (support, the build volume, reach, rate), reads the box's states for undo, and
    /// returns the request.
    fn sendable(
        &mut self,
        edit: &RegionEdit,
        ctx: &ToolContext,
        world: &mut impl BoxSource,
        like: Option<&[StateId]>,
    ) -> Option<Vec<StateId>> {
        if !self.enabled {
            self.note = "This server doesn't take region edits (an older build)".into();
            return None;
        }
        // The server refuses a box not wholly inside the build volume (ADR 0025).
        if !box_in_world_of(&self.bounds, edit.min, dims(edit.size)) {
            self.note = "Outside the build volume".into();
            return None;
        }
        let eye = ctx.eye?;
        if !self.in_reach(edit, eye) {
            return None;
        }
        self.refill(ctx.now_ms);
        let cost = edit.volume() as f64;
        if self.credit < cost {
            self.note = "Too fast: wait a moment".into();
            return None;
        }
        let Some(before) = world.read_box(edit.min, dims(edit.size)) else {
            self.note = "Not loaded yet".into();
            return None;
        };
        self.credit -= cost;
        Some(self.masked(before, like))
    }

    fn submit(
        &mut self,
        edit: RegionEdit,
        ctx: &ToolContext,
        world: &mut impl BoxSource,
    ) -> Option<Message> {
        if self.busy() {
            return None;
        }
        let before = self.sendable(&edit, ctx, world, None)?;
        self.redo.clear();
        self.push_undo(vec![Diff {
            min: edit.min,
            size: edit.size,
            before,
            edit: edit.clone(),
        }]);
        Some(Message::RegionEdit(edit))
    }

    fn push_undo(&mut self, step: Vec<Diff>) {
        self.undo.push(step);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
    }

    /// Edits still waiting for the server's rate (a brush stroke, or the undo of one): no other
    /// edit starts until they are sent.
    pub fn busy(&mut self) -> bool {
        let busy = !self.queue.is_empty();
        if busy {
            self.note = "Still sending the last stroke".into();
        }
        busy
    }

    /// One brush stroke (BRUSHES.md) — `edits` are its `KEEP` pastes (`brush::paste_edits`) — as
    /// one undo step; its edits are sent by [`pump`](Self::pump) as the rate allows. False (with a
    /// note) if the server can't take it, a box is out of reach or not loaded.
    pub fn stroke(
        &mut self,
        edits: Vec<RegionEdit>,
        ctx: &ToolContext,
        world: &mut impl BoxSource,
    ) -> bool {
        self.note.clear();
        if !self.enabled || !self.keep {
            self.note = "This server doesn't take brushes (an older build or another world)".into();
            return false;
        }
        if edits.is_empty() {
            self.note = "Nothing to change".into();
            return false;
        }
        if self.busy() {
            return false;
        }
        let Some(eye) = ctx.eye else {
            return false;
        };
        let mut step = Vec::with_capacity(edits.len());
        for edit in &edits {
            if !self.in_reach(edit, eye) {
                return false;
            }
            let Some(before) = world.read_box(edit.min, dims(edit.size)) else {
                self.note = "Not loaded yet".into();
                return false;
            };
            step.push(Diff {
                min: edit.min,
                size: edit.size,
                before: self.masked(before, Some(&edit.cells)),
                edit: edit.clone(),
            });
        }
        self.redo.clear();
        self.push_undo(step);
        self.enqueue(edits);
        true
    }

    fn enqueue(&mut self, edits: Vec<RegionEdit>) {
        self.queued = edits.len();
        self.queue.extend(edits.into_iter().map(|e| (e, None)));
    }

    /// The queued edits the server's rate allows now (each frame).
    pub fn pump(&mut self, now_ms: f64) -> Vec<Message> {
        self.pump_tagged(now_ms)
            .into_iter()
            .map(|(m, _)| m)
            .collect()
    }

    /// [`pump`](Self::pump), with each edit's prediction id (`tag`), if it has one.
    pub fn pump_tagged(&mut self, now_ms: f64) -> Vec<(Message, Option<u32>)> {
        let mut out = Vec::new();
        if self.queue.is_empty() {
            return out;
        }
        self.refill(now_ms);
        let tick_ms = 1000.0 / f64::from(dwell_protocol::SIM_HZ);
        if now_ms - self.sent_ms < SEND_EVERY_TICKS * tick_ms {
            return out;
        }
        while let Some((e, _)) = self.queue.front() {
            if out.len() >= SEND_BATCH {
                break;
            }
            let cost = e.volume() as f64;
            if self.credit < cost {
                break;
            }
            self.credit -= cost;
            let (e, id) = self.queue.pop_front().expect("front");
            out.push((Message::RegionEdit(e), id));
        }
        if !out.is_empty() {
            self.sent_ms = now_ms;
        }
        out
    }

    /// Queued edits without a prediction id yet, by their place in the queue (edit prediction
    /// shows a stroke's edits at once, before they are sent).
    pub fn untagged(&self) -> Vec<(usize, RegionEdit)> {
        self.queue
            .iter()
            .enumerate()
            .filter(|(_, (_, id))| id.is_none())
            .map(|(i, (e, _))| (i, e.clone()))
            .collect()
    }

    /// Gives the queued edit at `i` its prediction id.
    pub fn tag(&mut self, i: usize, id: u32) {
        if let Some(q) = self.queue.get_mut(i) {
            q.1 = Some(id);
        }
    }

    /// Queued edits sent of all (a stroke's progress), while any wait.
    pub fn progress(&self) -> Option<(usize, usize)> {
        (!self.queue.is_empty()).then(|| (self.queued - self.queue.len(), self.queued))
    }

    /// Undo pastes a step's earlier states back; redo sends its edits again. Either way the boxes'
    /// current states are kept, so the step can go back the other way. A step of several edits
    /// (a brush stroke) is queued for [`pump`](Self::pump).
    fn replay(
        &mut self,
        undo: bool,
        ctx: &ToolContext,
        world: &mut impl BoxSource,
    ) -> Option<Message> {
        if self.busy() {
            return None;
        }
        let from = if undo { &self.undo } else { &self.redo };
        let Some(step) = from.last().cloned() else {
            self.note = if undo {
                "Nothing to undo"
            } else {
                "Nothing to redo"
            }
            .into();
            return None;
        };
        let edit_of = |d: &Diff| {
            if undo {
                RegionEdit {
                    op: RegionEditOp::Paste,
                    min: d.min,
                    size: d.size,
                    material: 0,
                    from: 0,
                    cells: d.before.clone(),
                }
            } else {
                d.edit.clone()
            }
        };
        let mut message = None;
        let mut turned = Vec::with_capacity(step.len());
        if let [d] = step.as_slice() {
            let edit = edit_of(d);
            let current = self.sendable(&edit, ctx, world, Some(&d.before))?;
            turned.push(Diff {
                before: current,
                ..d.clone()
            });
            message = Some(Message::RegionEdit(edit));
        } else {
            let eye = ctx.eye?;
            let mut edits = Vec::with_capacity(step.len());
            for d in &step {
                let edit = edit_of(d);
                if !self.in_reach(&edit, eye) {
                    return None;
                }
                let Some(current) = world.read_box(d.min, dims(d.size)) else {
                    self.note = "Not loaded yet".into();
                    return None;
                };
                turned.push(Diff {
                    before: self.masked(current, Some(&d.before)),
                    ..d.clone()
                });
                edits.push(edit);
            }
            self.enqueue(edits);
        }
        if undo {
            self.undo.pop();
            self.redo.push(turned);
            self.note = "Undone".into();
        } else {
            self.redo.pop();
            self.push_undo(turned);
            self.note = "Redone".into();
        }
        message
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dwell_blocks::{parse_state, require};

    /// Whether a box at `min` of `size` (face-local cells) overlaps the body about `eye`.
    fn on_body(min: [i32; 3], size: [i32; 3], eye: [f64; 3]) -> bool {
        let h = dwell_world::CELL_H;
        f64::from(min[0]) < eye[0] + 0.3
            && f64::from(min[0] + size[0]) > eye[0] - 0.3
            && f64::from(min[2]) < eye[2] + 0.3
            && f64::from(min[2] + size[2]) > eye[2] - 0.3
            && f64::from(min[1]) * h < eye[1]
            && f64::from(min[1] + size[1]) * h > eye[1] - 1.6
    }

    #[test]
    fn a_big_paste_aimed_close_never_stands_on_you() {
        // face-a-only: face-local arithmetic; `paste_box` crosses it through the face frame. The
        // owner, 2026-11-15: "We need to increase the range when pasting so it doesn't overlap
        // with your position" (red before: the box stood centred on the aimed cell, over you).
        let eye = [0.5, 10.0 * dwell_world::CELL_H + 1.6, 0.5];
        let size = [10, 12, 10];
        for at in [
            [3, 10, 0],
            [-3, 10, 0],
            [0, 10, 3],
            [0, 10, -3],
            [2, 10, 1],
            [1, 10, 1],
        ] {
            let min = paste_min(at, size, eye);
            assert!(!on_body(min, size, eye), "{at:?}: {min:?}");
        }
    }

    #[test]
    fn a_paste_with_room_stays_centred_on_the_aimed_cell() {
        // face-a-only: face-local arithmetic. Clear of the body: centred on the cell, as before.
        let eye = [0.5, 10.0 * dwell_world::CELL_H + 1.6, 0.5];
        assert_eq!(paste_min([5, 10, 0], [2, 2, 3], eye), [4, 10, -1]);
        // Too big to centre there: its near side on the cell, reaching away (+x), clear of you.
        assert_eq!(paste_min([3, 10, 0], [6, 2, 3], eye), [3, 10, -1]);
    }
    use dwell_world::edit::EditCapsule;
    use dwell_world::region::{RegionCheck, check_region_edit};
    use dwell_world::{M, empty_generator};

    /// The client's world and the server's in one: requests are validated and applied at once.
    fn world() -> VoxelWorld {
        VoxelWorld::new(empty_generator(), None)
    }

    fn apply(w: &mut VoxelWorld, m: Option<Message>) {
        let Some(Message::RegionEdit(r)) = m else {
            panic!("no region edit: {m:?}")
        };
        let out = check_region_edit(w, &r, [0.5, 1.6, 0.5], &[] as &[EditCapsule], 64.0);
        assert_eq!(out.check, RegionCheck::Ok);
        for (c, s) in out.changes {
            w.set_voxel(c[0], c[1], c[2], s);
        }
    }

    fn step(t: &mut RegionTools, w: &mut VoxelWorld, a: ToolAction, c: &ToolContext) {
        let m = t.act(a, c, w);
        apply(w, m);
    }

    fn ctx(target: Option<[i32; 3]>, material: StateId) -> ToolContext {
        ToolContext {
            target,
            ahead: None,
            target_state: 0,
            placement: target.map(|t| [t[0], t[1] + 1, t[2]]),
            material,
            // Flying over the pastes here, clear of them (one over you is pushed clear:
            // `paste_min`).
            eye: Some([0.5, 7.6, 0.5]),
            now_ms: 0.0,
        }
    }

    /// A creative world's tools: brushes, structures and the brush reach.
    fn tools() -> RegionTools {
        RegionTools {
            enabled: true,
            keep: true,
            structures: true,
            reach: dwell_world::brush::REACH.max(region_edit::REACH),
            ..RegionTools::new()
        }
    }

    fn snapshot(w: &mut VoxelWorld) -> Vec<StateId> {
        read_box(w, [-4, -4, -4], [16, 12, 16]).expect("reads")
    }

    #[test]
    fn keys_pick_tools_and_command_keys_never_select_corners() {
        assert_eq!(
            tool_for_key("KeyB", false, false),
            Some(ToolAction::CornerA)
        );
        assert_eq!(tool_for_key("KeyC", true, false), Some(ToolAction::Copy));
        assert_eq!(tool_for_key("KeyZ", true, true), Some(ToolAction::Redo));
        assert_eq!(tool_for_key("KeyZ", true, false), Some(ToolAction::Undo));
        assert_eq!(tool_for_key("KeyB", true, false), None);
        // Movement keys stay movement keys.
        for k in ["KeyW", "KeyA", "KeyS", "KeyD", "KeyC", "Space"] {
            assert_eq!(tool_for_key(k, false, false), None, "{k}");
        }
    }

    #[test]
    fn a_loaded_structure_pastes_turned_and_keeps_its_kept_cells() {
        let (stone, sand) = (require("dwell:stone"), require("dwell:sand"));
        let mut w = world();
        w.set_voxel(1, 1, 0, sand); // under a kept cell: stays
        w.set_voxel(0, 1, 0, sand); // under a set cell: replaced
        let mut t = tools();
        // 2 × 1 × 1: stone at x = 0, kept at x = 1.
        assert!(
            t.load_clipboard(
                [2, 1, 1],
                vec![stone, M.air],
                vec![false, true],
                "post",
                false
            )
            .is_ok()
        );
        assert!(t.pasting());
        assert_eq!(
            t.status(),
            "Paste 2×1×1 (0°) · R rotate · M mirror · right click paste · post: aim and right click to paste"
        );
        // Aimed at (1, 0, 0): the box stands on (1, 1, 0) with its bottom centre there.
        step(&mut t, &mut w, ToolAction::Paste, &ctx(Some([1, 0, 0]), 0));
        assert_eq!((w.get_voxel(0, 1, 0), w.get_voxel(1, 1, 0)), (stone, sand));
        // The box is now 1 × 1 × 2 on (5, 1, 4)..(5, 1, 5); the kept cell turned with it.
        w.set_voxel(5, 1, 4, sand);
        w.set_voxel(5, 1, 5, sand);
        t.act(ToolAction::Rotate, &ctx(None, 0), &mut w);
        step(&mut t, &mut w, ToolAction::Paste, &ctx(Some([5, 0, 5]), 0));
        assert_eq!((w.get_voxel(5, 1, 4), w.get_voxel(5, 1, 5)), (stone, sand));
        assert!(
            t.load_clipboard([1 << 11, 1 << 11, 2], vec![], vec![], "huge", false)
                .is_err()
        );
        assert!(
            t.load_clipboard([2, 1, 1], vec![stone], vec![], "short", false)
                .is_err()
        );
        assert!(
            t.load_clipboard([2, 1, 1], vec![stone; 2], vec![true], "mask", false)
                .is_err()
        );
    }

    /// ARCHITECTURE.md §8.3, STRUCTURES.md §9: a library structure's paste is a structure
    /// placement (`Structure`) to a server that announced `structures.place`, a plain `Paste` to
    /// an older one; a copy's paste is always a `Paste`. Tiles of a larger structure likewise.
    #[test]
    fn a_library_structure_pastes_as_a_structure_placement_only_where_the_server_takes_one() {
        // face-a-only: the op is chosen before anything face-dependent (the both-faces tile test
        // covers the placement itself).
        let stone = require("dwell:stone");
        let op_of = |m: Option<Message>| match m {
            Some(Message::RegionEdit(e)) => Some(e.op),
            _ => None,
        };
        for (structure_ops, want) in [
            (true, RegionEditOp::Structure),
            (false, RegionEditOp::Paste),
        ] {
            let mut w = world();
            let mut t = RegionTools {
                structure_ops,
                ..tools()
            };
            t.load_clipboard([1, 1, 1], vec![stone], vec![], "one", false)
                .unwrap();
            let m = t.act(ToolAction::Paste, &ctx(Some([2, 0, 2]), 0), &mut w);
            assert_eq!(op_of(m), Some(want), "structure_ops {structure_ops}");
            // Wider than one edit: every tile goes as the same op.
            let mut t = RegionTools {
                structure_ops,
                ..tools()
            };
            t.load_clipboard([40, 1, 1], vec![stone; 40], vec![], "wide", false)
                .unwrap();
            assert!(
                t.act(ToolAction::Paste, &ctx(Some([2, 0, 2]), 0), &mut w)
                    .is_none()
            );
            let sent: Vec<_> = t.pump(1e9).into_iter().map(|m| op_of(Some(m))).collect();
            assert!(sent.len() >= 2, "tiles: {}", sent.len());
            assert!(sent.iter().all(|o| *o == Some(want)), "{sent:?}");
        }
        // A copy (Ctrl+C) pastes as a plain Paste whatever the server takes.
        let mut w = world();
        w.set_voxel(0, 1, 0, stone);
        let mut t = RegionTools {
            structure_ops: true,
            ..tools()
        };
        t.act(ToolAction::CornerA, &ctx(Some([0, 1, 0]), 0), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([0, 1, 0]), 0), &mut w);
        t.act(ToolAction::Copy, &ctx(None, 0), &mut w);
        t.act(ToolAction::PasteMode, &ctx(None, 0), &mut w);
        let m = t.act(ToolAction::Paste, &ctx(Some([3, 0, 3]), 0), &mut w);
        assert_eq!(op_of(m), Some(RegionEditOp::Paste));
    }

    dwell_world::both_faces!(
        /// Owner, 2026-11-15: "If there's no block under your cross hair it should pick the block
        /// 0.5m in front of you (crosshair)." — on desktop and touch alike: with no block aimed
        /// at, a corner is the cell `AHEAD_M` along the crosshair, the same face-local cell on
        /// either face; an aimed-at block still wins, and with neither the corner is refused.
        fn a_corner_with_no_block_aimed_at_is_the_cell_just_ahead(f: dwell_world::FaceFrame) {
            // Face-local: the eye inside row 40 (20.1 m), looking along +x, then down.
            let eye = f.point([10.3, 20.1, 4.7]);
            let level = ahead_cell(eye, f.vector([1.0, 0.0, 0.0]));
            assert_eq!(level, f.cell([10, 40, 4]), "{:?}", f.face);
            let down = ahead_cell(eye, f.vector([0.0, -1.0, 0.0]));
            assert_eq!(down, f.cell([10, 39, 4]), "toward the ground: {:?}", f.face);

            let mut t = tools();
            let mut w = world();
            let air = |ahead| ToolContext {
                ahead,
                ..ctx(None, 0)
            };
            t.act(ToolAction::CornerA, &air(Some(level)), &mut w);
            assert_eq!(t.selection(), Some((level, [1, 1, 1])));
            t.act(ToolAction::CornerB, &air(Some(down)), &mut w);
            let lo = std::array::from_fn(|i| level[i].min(down[i]));
            assert_eq!(t.selection(), Some((lo, [1, 2, 1])));
            // A block aimed at is the corner, not the cell ahead.
            let aimed = ToolContext {
                ahead: Some(level),
                ..ctx(Some(f.cell([0, 2, 0])), 0)
            };
            t.act(ToolAction::CornerA, &aimed, &mut w);
            assert_eq!(t.selection(), Some((f.cell([0, 2, 0]), [1, 1, 1])));
            // Neither (not playing): no corner.
            t.act(ToolAction::Deselect, &ctx(None, 0), &mut w);
            t.act(ToolAction::CornerA, &air(None), &mut w);
            assert_eq!(t.selection(), None);
            assert!(t.status().contains("Aim at a block"));
        }
    );

    /// The cell ahead is outlined while a corner could be set: the tools armed (the touch bar
    /// open) or a selection begun, and not while pasting.
    #[test]
    fn the_cell_ahead_shows_while_a_corner_could_be_set() {
        let mut t = tools();
        let mut w = world();
        assert!(!t.shows_ahead());
        t.armed = true;
        assert!(t.shows_ahead());
        t.armed = false;
        t.act(ToolAction::CornerA, &ctx(Some([0, 1, 0]), 0), &mut w);
        assert!(t.shows_ahead(), "a selection begun");
        w.set_voxel(0, 1, 0, require("dwell:stone"));
        t.act(ToolAction::Copy, &ctx(None, 0), &mut w);
        t.act(ToolAction::PasteMode, &ctx(None, 0), &mut w);
        t.armed = true;
        assert!(!t.shows_ahead(), "pasting");
    }

    #[test]
    fn two_corners_select_a_box_in_any_order() {
        let mut t = tools();
        let mut w = world();
        t.act(ToolAction::CornerA, &ctx(Some([5, 0, -2]), 0), &mut w);
        assert_eq!(t.selection(), Some(([5, 0, -2], [1, 1, 1])));
        t.act(ToolAction::CornerB, &ctx(Some([2, 3, 1]), 0), &mut w);
        assert_eq!(t.selection(), Some(([2, 0, -2], [4, 4, 4])));
        assert_eq!(t.status(), "Selection 4×4×4 (64 blocks)");
        assert_eq!(t.boxes().len(), 1);
        t.act(ToolAction::Deselect, &ctx(None, 0), &mut w);
        assert_eq!(t.selection(), None);
    }

    #[test]
    fn fill_then_undo_and_redo_round_trip() {
        let (stone, sand) = (require("dwell:stone"), require("dwell:sand"));
        let mut w = world();
        w.set_voxel(2, 0, 2, sand); // something to restore
        let original = snapshot(&mut w);
        let mut t = tools();
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), stone), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([3, 2, 3]), stone), &mut w);
        let fill = t.act(ToolAction::Fill, &ctx(None, stone), &mut w);
        apply(&mut w, fill);
        assert_eq!(w.get_voxel(2, 0, 2), stone);
        let filled = snapshot(&mut w);
        let hollow = t.act(ToolAction::Hollow, &ctx(None, sand), &mut w);
        apply(&mut w, hollow);
        assert_eq!((w.get_voxel(1, 1, 1), w.get_voxel(0, 0, 0)), (M.air, sand));
        assert_eq!(t.undo_depth(), (2, 0));

        step(&mut t, &mut w, ToolAction::Undo, &ctx(None, 0));
        assert_eq!(snapshot(&mut w), filled);
        step(&mut t, &mut w, ToolAction::Undo, &ctx(None, 0));
        assert_eq!(snapshot(&mut w), original);
        assert_eq!(t.undo_depth(), (0, 2));
        assert_eq!(t.act(ToolAction::Undo, &ctx(None, 0), &mut w), None);

        step(&mut t, &mut w, ToolAction::Redo, &ctx(None, 0));
        assert_eq!(snapshot(&mut w), filled);
        // A new edit forgets what could be redone.
        let clear = t.act(ToolAction::Clear, &ctx(None, 0), &mut w);
        apply(&mut w, clear);
        assert_eq!(w.get_voxel(1, 1, 1), M.air);
        assert_eq!(t.undo_depth(), (2, 0));
        step(&mut t, &mut w, ToolAction::Undo, &ctx(None, 0));
        assert_eq!(snapshot(&mut w), filled);
    }

    /// Sends what the tools queued, applying each edit, until the queue is empty.
    fn drain(t: &mut RegionTools, w: &mut VoxelWorld) -> usize {
        let mut sent = 0;
        let mut now = 0.0;
        while t.progress().is_some() {
            now += 10_000.0;
            for m in t.pump(now) {
                apply(w, Some(m));
                sent += 1;
            }
        }
        sent
    }

    #[test]
    fn a_selection_over_one_edits_side_goes_as_tiles_in_one_undo_step() {
        // face-a-only: the tools' tiling; each tile is an edit the server checks as any other.
        // Owner, 2026-12-01: "Can you increase the max world select replace size? I'm trying to
        // build a simple dam with it and it keeps telling me: Too big: at most 32 a side". Red
        // before: "Too big" and nothing sent.
        let (stone, sand, dirt) = (
            require("dwell:stone"),
            require("dwell:sand"),
            require("dwell:dirt"),
        );
        let mut w = world();
        let all = |w: &mut VoxelWorld| read_box(w, [0, 0, 0], [40, 70, 6]).expect("reads");
        let original = all(&mut w);
        let mut t = tools();
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), stone), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([39, 69, 5]), stone), &mut w);
        assert!(!t.status().contains("at most"), "{}", t.status());
        assert_eq!(t.act(ToolAction::Fill, &ctx(None, stone), &mut w), None);
        assert!(!t.note.contains("Too big"), "{}", t.note);
        assert_eq!(drain(&mut t, &mut w), 2 * 3, "40 × 70 × 6 in tiles of 32");
        assert!(all(&mut w).iter().all(|&s| s == stone), "filled");
        assert_eq!(t.undo_depth(), (1, 0), "one undo step");
        // Replace: the stone becomes dirt.
        let mut c = ctx(Some([3, 3, 0]), dirt);
        c.target_state = stone;
        t.act(ToolAction::Replace, &c, &mut w);
        drain(&mut t, &mut w);
        assert!(all(&mut w).iter().all(|&s| s == dirt), "replaced");
        // Hollow: a sand shell, air inside, across the tiles' seams.
        t.act(ToolAction::Hollow, &ctx(None, sand), &mut w);
        drain(&mut t, &mut w);
        assert_eq!(w.get_voxel(0, 40, 3), sand, "shell");
        assert_eq!(w.get_voxel(39, 69, 5), sand, "far corner");
        assert_eq!(w.get_voxel(32, 33, 2), M.air, "inside, by a seam");
        // Undone step by step: as it was.
        for _ in 0..3 {
            t.act(ToolAction::Undo, &ctx(None, 0), &mut w);
            drain(&mut t, &mut w);
        }
        assert_eq!(all(&mut w), original, "undone");
        // Past the selection's limit: refused, nothing sent.
        t.act(ToolAction::CornerB, &ctx(Some([300, 1, 1]), stone), &mut w);
        assert!(t.status().contains("at most 256"), "{}", t.status());
        assert_eq!(t.act(ToolAction::Fill, &ctx(None, stone), &mut w), None);
        assert!(t.note.contains("at most 256"), "{}", t.note);
        assert!(t.progress().is_none());
    }

    #[test]
    fn a_big_replaces_tiles_go_no_faster_than_the_server_queues_them() {
        // face-a-only: the tools' sending; the server's queue is face-blind.
        // BUGS.md #252 (owner, 2026-12-02): "It didn't remove the top level of the 2nd largest
        // dam" — a 43 × 65 × 6 Replace is 6 tiles, all sent in one frame, and the server queues at
        // most `MAX_QUEUED` (4) region edits between ticks, refusing the rest: the top 2. Pumped
        // each frame at 120 Hz into a 60 Hz server's queue, none is refused and the box clears.
        // Red before: 2 refused, the top layer left.
        let (stone, air) = (require("dwell:stone"), M.air);
        let mut w = world();
        let size = [43, 65, 6];
        for y in 0..size[1] {
            for z in 0..size[2] {
                for x in 0..size[0] {
                    w.set_voxel(x, y, z, stone);
                }
            }
        }
        let mut t = tools();
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), stone), &mut w);
        t.act(
            ToolAction::CornerB,
            &ctx(Some([size[0] - 1, size[1] - 1, size[2] - 1]), stone),
            &mut w,
        );
        let mut c = ctx(Some([3, 3, 0]), air);
        c.target_state = stone;
        t.act(ToolAction::Replace, &c, &mut w);
        let (mut queued, mut refused) = (Vec::new(), 0);
        let (frame_ms, tick_ms) = (1000.0 / 120.0, 1000.0 / 60.0);
        let mut next_tick = tick_ms;
        let mut now = 0.0;
        while t.progress().is_some() || !queued.is_empty() {
            now += frame_ms;
            for m in t.pump(now) {
                if queued.len() < region_edit::MAX_QUEUED {
                    queued.push(m);
                } else {
                    refused += 1;
                }
            }
            if now >= next_tick {
                next_tick += tick_ms;
                for m in queued.drain(..) {
                    apply(&mut w, Some(m));
                }
            }
            assert!(now < 60_000.0, "sent within a minute");
        }
        assert_eq!(refused, 0, "none refused");
        let left = read_box(&mut w, [0, 0, 0], size)
            .expect("reads")
            .iter()
            .filter(|&&s| s == stone)
            .count();
        assert_eq!(left, 0, "the whole box replaced, its top too");
    }

    #[test]
    fn a_copy_over_one_edits_side_pastes_as_tiles() {
        // face-a-only: the tools' clipboard and tiling.
        // Owner, 2026-12-01, asked whether Copy follows the 256 selection: "Yes, 256 like the rest".
        // Red before: "Too big: at most 32 a side".
        let (stone, sand) = (require("dwell:stone"), require("dwell:sand"));
        let mut w = world();
        for x in 0..40 {
            w.set_voxel(x, 0, 0, if x % 2 == 0 { stone } else { sand });
        }
        let mut t = tools();
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), stone), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([39, 0, 0]), stone), &mut w);
        t.act(ToolAction::Copy, &ctx(None, 0), &mut w);
        assert_eq!(t.note, "Copied 40×1×1");
        t.act(ToolAction::PasteMode, &ctx(None, 0), &mut w);
        // Pasted on the row at z = 6 (its bottom centre on the aimed-at cell's top).
        let mut c = ctx(Some([0, 0, 6]), 0);
        c.placement = Some([0, 1, 6]);
        assert_eq!(t.act(ToolAction::Paste, &c, &mut w), None);
        assert_eq!(drain(&mut t, &mut w), 2, "two tiles");
        let row: Vec<StateId> = (-20..20).map(|x| w.get_voxel(x, 1, 6)).collect();
        assert_eq!(row.iter().filter(|&&s| s == stone).count(), 20, "{row:?}");
        assert_eq!(row.iter().filter(|&&s| s == sand).count(), 20, "{row:?}");
    }

    #[test]
    fn adventures_region_reach_is_16_m_and_creatives_the_brushes() {
        // face-a-only: distances.
        // Owner, 2026-12-01, asked adventure's region reach (box tools, drag-building, blueprint
        // placements): "16 m"; creative's (the brush reach) "256m in creative seems reasonable".
        // Red before: 64 m in adventure.
        use dwell_world::region::region_reach;
        assert_eq!(region_reach(false), 16.0 + dwell_world::edit::REACH_SLACK);
        assert_eq!(region_reach(true), 256.0 + dwell_world::edit::REACH_SLACK);
        let stone = require("dwell:stone");
        let mut w = world();
        let mut t = RegionTools {
            enabled: true,
            ..RegionTools::new() // no brushes: adventure's reach
        };
        assert_eq!(t.reach, 16.0);
        // A cell 20 m off the eye: too far; 12 m: within.
        t.act(ToolAction::CornerA, &ctx(Some([20, 7, 0]), stone), &mut w);
        assert_eq!(t.act(ToolAction::Fill, &ctx(None, stone), &mut w), None);
        assert!(t.note.contains("Too far"), "{}", t.note);
        t.act(ToolAction::CornerA, &ctx(Some([12, 7, 0]), stone), &mut w);
        assert!(t.act(ToolAction::Fill, &ctx(None, stone), &mut w).is_some());
    }

    #[test]
    fn undo_of_a_box_over_an_unbreakable_block_round_trips() {
        // The sandbox's floor is unbreakable: a fill over it leaves it, and its undo must not
        // paste it back (the server rejects a paste that puts down an unbreakable block).
        let (stone, floor) = (require("dwell:stone"), require("dwell:sandbox_floor"));
        let mut w = world();
        for x in 0..3 {
            w.set_voxel(x, 0, 0, floor);
        }
        let original = snapshot(&mut w);
        let mut t = tools();
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), stone), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([2, 1, 0]), stone), &mut w);
        step(&mut t, &mut w, ToolAction::Fill, &ctx(None, stone));
        assert_eq!((w.get_voxel(1, 0, 0), w.get_voxel(1, 1, 0)), (floor, stone));
        step(&mut t, &mut w, ToolAction::Undo, &ctx(None, 0));
        assert_eq!(snapshot(&mut w), original);
        step(&mut t, &mut w, ToolAction::Redo, &ctx(None, 0));
        assert_eq!(w.get_voxel(1, 1, 0), stone);
    }

    #[test]
    fn replace_turns_the_aimed_at_state_into_the_hotbar_block() {
        let (stone, sand, dirt) = (
            require("dwell:stone"),
            require("dwell:sand"),
            require("dwell:dirt"),
        );
        let mut w = world();
        for x in 0..3 {
            w.set_voxel(x, 0, 0, if x == 1 { sand } else { stone });
        }
        let mut t = tools();
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), 0), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([2, 0, 0]), 0), &mut w);
        let aim = ToolContext {
            target_state: stone,
            ..ctx(Some([0, 0, 0]), dirt)
        };
        step(&mut t, &mut w, ToolAction::Replace, &aim);
        assert_eq!(
            [
                w.get_voxel(0, 0, 0),
                w.get_voxel(1, 0, 0),
                w.get_voxel(2, 0, 0)
            ],
            [dirt, sand, dirt]
        );
    }

    #[test]
    fn copy_then_paste_turned_and_mirrored_with_its_ghost_box() {
        let stone = require("dwell:stone");
        let east = parse_state("dwell:ladder[facing=east]").expect("ladder");
        let mut w = world();
        // An L: three stones along +X, a ladder facing east on top of the first.
        for x in 0..3 {
            w.set_voxel(x, 0, 0, stone);
        }
        w.set_voxel(0, 1, 0, east);
        let mut t = tools();
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), 0), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([2, 1, 0]), 0), &mut w);
        t.act(ToolAction::Copy, &ctx(None, 0), &mut w);
        assert_eq!(t.act(ToolAction::PasteMode, &ctx(None, 0), &mut w), None);
        assert!(t.pasting());
        t.act(ToolAction::Rotate, &ctx(None, 0), &mut w);
        // The ghost stands on the cell above the aimed-at block (10, 0, 10), centred.
        t.aim(Some([10, 1, 10]), None);
        let ghost = t.boxes()[1];
        assert_eq!(ghost.kind, ToolBoxKind::Ghost);
        assert_eq!((ghost.min, ghost.size), ([10, 1, 9], [1, 2, 3]));
        step(
            &mut t,
            &mut w,
            ToolAction::Paste,
            &ctx(Some([10, 0, 10]), 0),
        );
        // Turned clockwise: +X became +Z, and the ladder faces south.
        for z in 9..12 {
            assert_eq!(w.get_voxel(10, 1, z), stone, "z {z}");
        }
        assert_eq!(
            dwell_blocks::info(w.get_voxel(10, 2, 9)).name,
            "dwell:ladder[facing=south,flooded=false]"
        );
        // Mirrored and unturned elsewhere: the L runs towards −X and the ladder faces west.
        t.act(ToolAction::Rotate, &ctx(None, 0), &mut w);
        t.act(ToolAction::Rotate, &ctx(None, 0), &mut w);
        t.act(ToolAction::Rotate, &ctx(None, 0), &mut w);
        t.act(ToolAction::Mirror, &ctx(None, 0), &mut w);
        step(&mut t, &mut w, ToolAction::Paste, &ctx(Some([20, 0, 0]), 0));
        assert_eq!(
            dwell_blocks::info(w.get_voxel(21, 2, 0)).name,
            "dwell:ladder[facing=west,flooded=false]"
        );
        assert_eq!(w.get_voxel(19, 1, 0), stone);
        t.act(ToolAction::PasteMode, &ctx(None, 0), &mut w);
        assert!(!t.pasting());
    }

    #[test]
    fn refuses_what_the_server_would() {
        let stone = require("dwell:stone");
        let mut w = world();
        let mut t = RegionTools::new(); // an older server: no region edits
        t.act(ToolAction::CornerA, &ctx(Some([0, 0, 0]), 0), &mut w);
        assert_eq!(t.act(ToolAction::Fill, &ctx(None, stone), &mut w), None);
        assert!(
            t.status().contains("doesn't take region edits"),
            "{}",
            t.status()
        );
        t.enabled = true;
        // Too big (past a selection's side; over one edit's goes as tiles).
        t.act(ToolAction::CornerB, &ctx(Some([256, 0, 0]), 0), &mut w);
        assert_eq!(t.act(ToolAction::Fill, &ctx(None, stone), &mut w), None);
        assert!(t.status().contains("at most 256"), "{}", t.status());
        // Too far.
        t.act(ToolAction::CornerA, &ctx(Some([100, 0, 0]), 0), &mut w);
        assert_eq!(t.act(ToolAction::Fill, &ctx(None, stone), &mut w), None);
        assert!(t.status().contains("Too far"), "{}", t.status());
        // Too fast: the burst of full boxes, then a wait.
        t.act(ToolAction::CornerA, &ctx(Some([-16, 0, -16]), 0), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([15, 31, 15]), 0), &mut w);
        let burst = region_edit::BURST_CELLS / region_edit::MAX_SIDE.pow(3);
        for _ in 0..burst {
            assert!(t.act(ToolAction::Clear, &ctx(None, 0), &mut w).is_some());
        }
        assert_eq!(t.act(ToolAction::Clear, &ctx(None, 0), &mut w), None);
        assert!(t.status().contains("Too fast"));
        let later = ToolContext {
            now_ms: 500.0,
            ..ctx(None, 0)
        };
        assert!(t.act(ToolAction::Clear, &later, &mut w).is_some());
        // Outside the build sphere (ADR 0025): over its top, eye beside it.
        let top = dwell_world::BUILD_VOLUME.y_range().1 as i32;
        let near_top = ToolContext {
            // Over the structure's top, clear of it (a paste over you is pushed clear).
            eye: Some([0.5, f64::from(top) + 40.0, 0.5]),
            now_ms: 10_000.0,
            ..ctx(None, stone)
        };
        t.act(ToolAction::CornerA, &ctx(Some([0, top - 3, 0]), 0), &mut w);
        t.act(ToolAction::CornerB, &ctx(Some([1, top, 1]), 0), &mut w);
        assert_eq!(t.act(ToolAction::Fill, &near_top, &mut w), None);
        assert!(t.status().contains("build volume"), "{}", t.status());
        // Not loaded: a streamed world without the chunks.
        let mut streamed = VoxelWorld::streamed();
        assert_eq!(t.act(ToolAction::Copy, &ctx(None, 0), &mut streamed), None);
        assert!(t.status().contains("Not loaded"));
    }

    /// Copy an L with a ladder on `from`'s face, turn it, and paste it on `to`'s ground: the
    /// world near the paste, face-local.
    fn copy_paste_local(from: dwell_world::FaceFrame, to: dwell_world::FaceFrame) -> Vec<StateId> {
        let stone = require("dwell:stone");
        let east = parse_state("dwell:ladder[facing=east]").expect("ladder");
        let mut w = world();
        let put = |w: &mut VoxelWorld, f: dwell_world::FaceFrame, c: [i32; 3], m: StateId| {
            let [x, y, z] = f.cell(c);
            w.set_voxel(x, y, z, f.state(m));
        };
        for x in 0..3 {
            put(&mut w, from, [x, 0, 0], stone);
        }
        put(&mut w, from, [0, 1, 0], east);
        put(&mut w, from, [2, 2, 0], stone);
        let at = |f: dwell_world::FaceFrame, target: [i32; 3]| ToolContext {
            target: Some(f.cell(target)),
            ahead: None,
            target_state: 0,
            placement: Some(f.cell([target[0], target[1] + 1, target[2]])),
            material: 0,
            eye: Some([0.5, 1.6, 0.5]),
            now_ms: 0.0,
        };
        let mut t = tools();
        t.act(ToolAction::CornerA, &at(from, [0, 0, 0]), &mut w);
        t.act(ToolAction::CornerB, &at(from, [2, 2, 0]), &mut w);
        t.act(ToolAction::Copy, &ctx(None, 0), &mut w);
        t.act(ToolAction::PasteMode, &ctx(None, 0), &mut w);
        t.act(ToolAction::Rotate, &ctx(None, 0), &mut w);
        // The ghost stands on the aimed-at ground, toward the face's up.
        t.aim(Some(to.cell([10, 1, 10])), None);
        let ghost = t.boxes()[1];
        let (lo, hi) = (
            to.cell(ghost.min),
            to.cell(std::array::from_fn(|i| ghost.min[i] + ghost.size[i] - 1)),
        );
        assert_eq!(
            lo[1].min(hi[1]),
            1,
            "the ghost stands on the ground: {:?}",
            to.face
        );
        step(&mut t, &mut w, ToolAction::Paste, &at(to, [10, 0, 10]));
        let mut out = Vec::new();
        for y in 0..5 {
            for z in 7..14 {
                for x in 8..13 {
                    let [wx, wy, wz] = to.cell([x, y, z]);
                    out.push(to.state(w.get_voxel(wx, wy, wz)));
                }
            }
        }
        out
    }

    dwell_world::both_faces!(
        /// Face parity (BIFACIAL_WORLD.md §11): a copy keeps its cells face-local and a paste
        /// stands on the aimed-at ground toward the face's up, so a structure copied on either
        /// face pastes upright on either. Regression: on face B the paste box ran from the
        /// placement cell into the ground (+y), and a copy from face A pasted upside down.
        fn a_copy_pastes_upright_on_either_face(f: dwell_world::FaceFrame) {
            let a = dwell_world::FaceFrame::A;
            let expected = copy_paste_local(a, a);
            assert_eq!(
                copy_paste_local(f, f),
                expected,
                "{:?} → {:?}",
                f.face,
                f.face
            );
            assert_eq!(copy_paste_local(a, f), expected, "A → {:?}", f.face);
            assert_eq!(copy_paste_local(f, a), expected, "{:?} → A", f.face);
        }
    );

    /// Pastes a 40 × 3 × 2 library structure (wider than one edit) on face `f`, aimed at local
    /// (0, 0, 0), turned `turns` quarter turns; the states of the face-local box it lands in.
    fn library_paste_local(f: dwell_world::FaceFrame, turns: u8) -> Vec<StateId> {
        let (stone, sand, dirt) = (
            require("dwell:stone"),
            require("dwell:sand"),
            require("dwell:dirt"),
        );
        let size = [40, 3, 2];
        let mut cells = vec![stone; 240];
        let mut keep = vec![false; 240];
        let i = |x: i32, y: i32, z: i32| (x + 40 * (z + 2 * y)) as usize;
        cells[i(37, 2, 1)] = sand;
        keep[i(0, 0, 0)] = true;
        let mut w = world();
        // Under every cell the paste could keep: dirt, which a kept cell leaves.
        for z in -21..22 {
            for x in -21..22 {
                let [wx, wy, wz] = f.cell([x, 1, z]);
                w.set_voxel(wx, wy, wz, f.state(dirt));
            }
        }
        let mut t = tools();
        t.load_clipboard(size, cells, keep, "wall", false)
            .expect("loads");
        for _ in 0..turns {
            t.act(ToolAction::Rotate, &ctx(None, 0), &mut w);
        }
        let at = ToolContext {
            target: Some(f.cell([0, 0, 0])),
            ahead: None,
            target_state: 0,
            placement: Some(f.cell([0, 1, 0])),
            material: 0,
            // Flying over it, clear of the box (a paste over you is pushed clear).
            eye: Some(f.point([0.5, 60.0, 0.5])),
            now_ms: 0.0,
        };
        // Over one edit's side: nothing at once; its tiles queue as one undo step.
        assert_eq!(t.act(ToolAction::Paste, &at, &mut w), None, "{}", t.note());
        let sent = t.pump(1.0e9);
        assert_eq!(sent.len(), 2, "two tiles across");
        for m in sent {
            if let Message::RegionEdit(r) = &m {
                assert!(
                    r.size
                        .iter()
                        .all(|&s| usize::from(s) <= region_edit::MAX_SIDE)
                );
            }
            apply(&mut w, Some(m));
        }
        assert_eq!(t.undo_depth(), (1, 0));
        let mut out = Vec::new();
        for y in 1..4 {
            for z in -21..22 {
                for x in -21..22 {
                    let [wx, wy, wz] = f.cell([x, y, z]);
                    out.push(f.state(w.get_voxel(wx, wy, wz)));
                }
            }
        }
        out
    }

    dwell_world::both_faces!(
        /// A library structure larger than one edit (STRUCTURES.md §9) pastes as tiles of at most
        /// `MAX_SIDE`, upright on either face and turned with R: its blocks land, its kept cells
        /// keep what was there.
        fn a_library_structure_pastes_as_tiles_turned_on_either_face(f: dwell_world::FaceFrame) {
            let (stone, sand, dirt) = (
                require("dwell:stone"),
                require("dwell:sand"),
                require("dwell:dirt"),
            );
            let at = |out: &[StateId], [x, y, z]: [i32; 3]| {
                out[((x + 21) + 43 * ((z + 21) + 43 * (y - 1))) as usize]
            };
            // Unturned: the box stands on (0, 1, 0) with its bottom centre there: x −20..19, z −1..0.
            let out = library_paste_local(f, 0);
            assert_eq!(at(&out, [-20, 1, -1]), dirt, "kept cell");
            assert_eq!(at(&out, [-19, 1, -1]), stone);
            assert_eq!(at(&out, [17, 3, 0]), sand);
            assert_eq!(at(&out, [19, 2, 0]), stone, "the second tile");
            assert_eq!(at(&out, [20, 2, 0]), M.air, "outside the box");
            assert_eq!(
                out,
                library_paste_local(dwell_world::FaceFrame::A, 0),
                "face parity"
            );
            // One quarter turn: 2 × 3 × 40 at x −1..0, z −20..19; (37, 2, 1) → (0, 2, 37).
            let out = library_paste_local(f, 1);
            assert_eq!(at(&out, [-1, 3, 17]), sand);
            assert_eq!(at(&out, [0, 1, -20]), dirt, "kept cell turned");
            assert_eq!(at(&out, [17, 3, 0]), M.air);
            assert_eq!(
                out,
                library_paste_local(dwell_world::FaceFrame::A, 1),
                "face parity"
            );
        }
    );

    #[test]
    fn a_structure_loads_only_where_the_mode_places_structures() {
        let stone = require("dwell:stone");
        let mut t = RegionTools {
            structures: false,
            ..tools()
        };
        let e = t
            .load_clipboard([1, 1, 1], vec![stone], vec![], "post", false)
            .expect_err("adventure");
        assert!(e.contains("creative"), "{e}");
        assert!(!t.pasting());
    }

    #[test]
    fn the_librarys_data_limit_fits_the_clipboard() {
        // shared/structures/library.json: `tileSize` and `maxTiles` (the save and load limit).
        let text = include_str!("../../../shared/structures/library.json");
        let num = |key: &str| -> Vec<usize> {
            let at = text.find(&format!("\"{key}\"")).expect(key) + key.len() + 3;
            let rest = &text[at..];
            let end = rest.find(['\n', ',']).map_or(rest.len(), |e| {
                if rest.trim_start().starts_with('[') {
                    rest.find(']').expect("]") + 1
                } else {
                    e
                }
            });
            rest[..end]
                .trim_matches(|c: char| c == '[' || c == ']' || c.is_whitespace())
                .split(',')
                .map(|n| n.trim().parse().expect("a number"))
                .collect()
        };
        let tile = num("tileSize")[0];
        assert!(tile <= region_edit::MAX_SIDE, "a tile is one edit");
        let most: usize = num("maxTiles").iter().map(|&n| n * tile).product();
        assert!(most <= MAX_CLIPBOARD_CELLS, "{most} cells");
    }
}
