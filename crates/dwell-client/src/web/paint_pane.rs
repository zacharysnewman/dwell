//! The Settings pane's Character painter (docs/CHARACTERS.md §9.4; owner, 2026-12-13): the player
//! model painted in its own space, no game, world or player behind it, so the title screen's menu
//! can use it too (through the build's `tools.js`). The page draws the triangles and casts the rays
//! (`client/src/ui/characterPane.ts`); the paint's logic is `dwell_models::paint::Editor`.

use wasm_bindgen::prelude::*;

use dwell_models::paint::Editor;

/// One open pane's paint.
#[wasm_bindgen]
pub struct PaintPane {
    editor: Editor,
}

#[wasm_bindgen]
impl PaintPane {
    /// A pane over `look` (the device's `dwell.look` JSON; "null" or one that doesn't fit: the
    /// model's own colours).
    #[wasm_bindgen(constructor)]
    pub fn new(look: &str) -> Result<PaintPane, JsValue> {
        let (data, model) = dwell_models::model(dwell_models::PLAYER)
            .ok_or_else(|| JsValue::from_str("no player model"))?;
        let paint = serde_json::from_str(look)
            .ok()
            .and_then(|v| crate::looks::from_json(&v));
        Ok(Self {
            editor: Editor::new(data, model, paint),
        })
    }

    /// The triangles, 9 floats each (metres, the soles at y 0, facing +z).
    pub fn positions(&self) -> Vec<f32> {
        self.editor
            .triangles()
            .iter()
            .flat_map(|t| t.iter().flatten().copied())
            .collect()
    }

    /// Each face's colour, 3 sRGB bytes each.
    #[wasm_bindgen(js_name = faceColors)]
    pub fn face_colors(&self) -> Vec<u8> {
        self.editor.face_colors().into_iter().flatten().collect()
    }

    /// The bounds: min x, y, z then max x, y, z.
    pub fn bounds(&self) -> Vec<f32> {
        let (lo, hi) = self.editor.bounds();
        lo.into_iter().chain(hi).collect()
    }

    /// The face a ray hits first, or -1.
    pub fn hit(&self, ox: f32, oy: f32, oz: f32, dx: f32, dy: f32, dz: f32) -> i32 {
        self.editor
            .hit([ox, oy, oz], [dx, dy, dz])
            .map_or(-1, |(i, _)| i as i32)
    }

    /// The brush along a ray (radius in m). Whether the paint changed.
    #[allow(clippy::too_many_arguments)]
    pub fn brush(
        &mut self,
        ox: f32,
        oy: f32,
        oz: f32,
        dx: f32,
        dy: f32,
        dz: f32,
        slot: u8,
        radius_m: f32,
    ) -> bool {
        self.editor
            .brush([ox, oy, oz], [dx, dy, dz], slot, radius_m)
    }

    /// The connected fill along a ray. Whether the paint changed.
    #[allow(clippy::too_many_arguments)]
    pub fn fill(&mut self, ox: f32, oy: f32, oz: f32, dx: f32, dy: f32, dz: f32, slot: u8) -> bool {
        self.editor.fill([ox, oy, oz], [dx, dy, dz], slot)
    }

    /// Ends a brush stroke (the next change is a new undo step).
    #[wasm_bindgen(js_name = endStroke)]
    pub fn end_stroke(&mut self) {
        self.editor.end_stroke();
    }

    /// Slot `k`'s colour (a ramp of `paintRamps`). Whether it changed.
    #[wasm_bindgen(js_name = setSlot)]
    pub fn set_slot(&mut self, k: usize, ramp: &str) -> bool {
        self.editor.set_slot(k, ramp)
    }

    pub fn undo(&mut self) -> bool {
        self.editor.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.editor.redo()
    }

    pub fn reset(&mut self) -> bool {
        self.editor.reset()
    }

    /// The slots as JSON (ramp names).
    pub fn slots(&self) -> String {
        serde_json::to_string(&self.editor.paint().slots).unwrap_or_default()
    }

    /// The look as the device keeps it (`dwell.look`'s JSON).
    pub fn look(&self) -> String {
        crate::looks::to_json(self.editor.paint()).to_string()
    }
}

/// The ramps a slot can take, as JSON `[[name, "#rrggbb"], ...]` (the art palette).
#[wasm_bindgen(js_name = paintRamps)]
pub fn paint_ramps() -> String {
    let list: Vec<(&str, String)> = dwell_models::PAINT_RAMPS
        .iter()
        .map(|n| {
            (
                *n,
                format!("#{:06x}", dwell_models::ramp_base(n).unwrap_or(0)),
            )
        })
        .collect();
    serde_json::to_string(&list).unwrap_or_default()
}
