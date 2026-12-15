// The Character pane's data (shared/characters/pane.json, docs/CHARACTERS.md §9.4): the preview
// camera's tunables, the view buttons, the brush's range and the controller's buttons. Validated
// here so a bad entry fails with a message, not a silent default.

import data from '../../../shared/characters/pane.json';
import { GAMEPAD } from '../input/gamepad.gen';

export interface PaneView {
  name: string;
  label: string;
  yawDeg: number;
  pitchDeg: number;
}

export interface PaneConfig {
  camera: {
    fovDeg: number;
    distanceM: { min: number; max: number; start: number };
    pitchDeg: { min: number; max: number };
    dragDegPerPx: number;
    wheelStep: number;
    padDegPerS: number;
    padZoomPerS: number;
    padHeightMps: number;
    deadzone: number;
  };
  views: PaneView[];
  brushCm: { min: number; max: number; start: number; step: number };
  /** The pane's controller actions → button indices (the standard mapping). */
  pad: Record<PadAction, number>;
}

export const PAD_ACTIONS = [
  'engage',
  'release',
  'brush',
  'fill',
  'slotNext',
  'slotPrev',
  'colourNext',
  'undo',
  'heightUp',
  'heightDown',
  'brushSmaller',
  'brushBigger',
] as const;
export type PadAction = (typeof PAD_ACTIONS)[number];

function num(v: unknown, at: string): number {
  if (typeof v !== 'number' || !Number.isFinite(v))
    throw new Error(`pane.json: ${at} must be a number`);
  return v;
}

function range(v: unknown, at: string): { min: number; max: number } {
  const o = (v ?? {}) as Record<string, unknown>;
  const min = num(o.min, `${at}.min`);
  const max = num(o.max, `${at}.max`);
  if (!(min < max)) throw new Error(`pane.json: ${at}: min must be under max`);
  return { min, max };
}

/** The pane's data, checked; throws with the entry at fault. */
export function parsePaneConfig(raw: unknown, buttons = GAMEPAD.buttons): PaneConfig {
  const o = (raw ?? {}) as Record<string, unknown>;
  const c = (o.camera ?? {}) as Record<string, unknown>;
  const dist = range(c.distanceM, 'camera.distanceM');
  const start = num((c.distanceM as Record<string, unknown>).start, 'camera.distanceM.start');
  if (start < dist.min || start > dist.max)
    throw new Error('pane.json: camera.distanceM.start must be within min..max');
  const pitch = range(c.pitchDeg, 'camera.pitchDeg');
  if (pitch.min < -89.9 || pitch.max > 89.9)
    throw new Error('pane.json: camera.pitchDeg must stay within ±89.9');
  const camera = {
    fovDeg: num(c.fovDeg, 'camera.fovDeg'),
    distanceM: { ...dist, start },
    pitchDeg: pitch,
    dragDegPerPx: num(c.dragDegPerPx, 'camera.dragDegPerPx'),
    wheelStep: num(c.wheelStep, 'camera.wheelStep'),
    padDegPerS: num(c.padDegPerS, 'camera.padDegPerS'),
    padZoomPerS: num(c.padZoomPerS, 'camera.padZoomPerS'),
    padHeightMps: num(c.padHeightMps, 'camera.padHeightMps'),
    deadzone: num(c.deadzone, 'camera.deadzone'),
  };
  if (!(camera.wheelStep > 1)) throw new Error('pane.json: camera.wheelStep must be over 1');
  if (!Array.isArray(o.views) || o.views.length === 0)
    throw new Error('pane.json: views must list at least one view');
  const names = new Set<string>();
  const views = o.views.map((v: unknown, k) => {
    const e = (v ?? {}) as Record<string, unknown>;
    const at = `views[${String(k)}]`;
    if (typeof e.name !== 'string' || !/^[a-z_]+$/.test(e.name))
      throw new Error(`pane.json: ${at}.name must be lower_snake_case`);
    if (names.has(e.name)) throw new Error(`pane.json: view ${e.name} twice`);
    names.add(e.name);
    if (typeof e.label !== 'string' || !e.label) throw new Error(`pane.json: ${at}: no label`);
    const pitchDeg = num(e.pitchDeg, `${at}.pitchDeg`);
    if (pitchDeg < pitch.min || pitchDeg > pitch.max)
      throw new Error(`pane.json: ${at}.pitchDeg is outside camera.pitchDeg`);
    return { name: e.name, label: e.label, yawDeg: num(e.yawDeg, `${at}.yawDeg`), pitchDeg };
  });
  const b = range(o.brushCm, 'brushCm');
  const bo = o.brushCm as Record<string, unknown>;
  const brushCm = {
    ...b,
    start: num(bo.start, 'brushCm.start'),
    step: num(bo.step, 'brushCm.step'),
  };
  if (brushCm.start < b.min || brushCm.start > b.max)
    throw new Error('pane.json: brushCm.start must be within min..max');
  if (!(brushCm.step > 1)) throw new Error('pane.json: brushCm.step must be over 1');
  const p = (o.pad ?? {}) as Record<string, unknown>;
  const pad = {} as Record<PadAction, number>;
  for (const a of PAD_ACTIONS) {
    const btn = buttons.find((x) => x.name === p[a]);
    if (!btn) throw new Error(`pane.json: pad.${a}: no button ${JSON.stringify(p[a])}`);
    pad[a] = btn.index;
  }
  return { camera, views, brushCm, pad };
}

export const PANE: PaneConfig = parsePaneConfig(data);
