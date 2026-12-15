// Where the Character pane (ui/characterPane.ts) gets its engine: the build's WASM `PaintPane` (in a
// world, or the main menu served by this build). The launcher's menu has no WASM of its own: it
// loads the same through the latest build's `tools.js` (src/tools.ts), so it never imports this.

import { loadWasm, PaintPane, paintRamps } from '../engine/wasm';
import type { PaneDeps } from './characterPane';

/** The pane's engine from this build's WASM module. */
export async function wasmPaneDeps(): Promise<PaneDeps> {
  await loadWasm();
  return { create: (look) => new PaintPane(look), ramps: () => paintRamps() };
}
