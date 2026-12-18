// Debug water's readout (docs/WATER_DEBUG.md; owner, 2026-12-18: "we need a debug view for it too,
// so we can see how much water is falling per second in rain"): a small panel while the Water
// setting's Debug water is on, from the game's numbers (`Client.waterDebugReadout`): the rain at the
// player, what fell on the loaded ground over the last minute and where it went, and the view's
// boxes. The boxes themselves are drawn by the renderer (render/water_debug.rs).

/** The readout's lines from the game's numbers, or none without a view. */
export function waterDebugLines(r: ArrayLike<number>): string[] {
  if (r.length < 9) return [];
  const at = (k: number): number => r[k] ?? 0;
  const [mmH, snow, windowS, fallen, soaked, stood, boxes, owed, water] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8,
  ].map(at) as [number, number, number, number, number, number, number, number, number];
  const fmt = (v: number, d = 1) => v.toFixed(d);
  const perS = mmH / 3600; // mm a second = L a second on a 1 m column
  const lines = [
    `${snow ? 'Snow' : 'Rain'} here: ${fmt(mmH)} mm/h · ${fmt(perS, 4)} L/s per m²`,
    `Loaded ground, last ${fmt(windowS, 0)} s: fell ${fmt(fallen, 2)} m³ · soaked ${fmt(soaked, 2)} m³ · ran off ${fmt(stood, 2)} m³`,
    `View: ${fmt(boxes, 0)} boxes · ${fmt(water, 1)} m³ water · ${fmt(owed, 2)} m³ owed`,
  ];
  return lines;
}

/** The panel, refreshed twice a second while `on()`; hidden otherwise. */
export function startWaterDebugReadout(
  doc: Document,
  read: () => ArrayLike<number>,
  on: () => boolean,
): () => void {
  const el = doc.createElement('div');
  el.id = 'water-debug';
  el.className = 'water-debug';
  doc.body.appendChild(el);
  const tick = () => {
    const lines = on() ? waterDebugLines(read()) : [];
    el.hidden = lines.length === 0;
    el.textContent = lines.join('\n');
  };
  tick();
  const id = setInterval(tick, 500);
  return () => {
    clearInterval(id);
    el.remove();
  };
}
