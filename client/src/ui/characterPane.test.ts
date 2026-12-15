// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest';
import data from '../../../shared/characters/pane.json';
import { GamepadInput } from '../input/gamepad';
import {
  CharacterPane,
  LOOK_KEY,
  SLOTS,
  atHeight,
  brushAfter,
  eyeOf,
  nextRamp,
  orbitDrag,
  project,
  rayAt,
  saveLook,
  slotOfKey,
  startOrbit,
  viewOf,
  zoom,
  type Orbit,
  type PaneEngine,
} from './characterPane';
import { PANE, parsePaneConfig } from './characterPaneConfig';

const front: Orbit = { yawDeg: 0, pitchDeg: 0, distance: 3, focusY: 1 };
/** A point on the model's front (it faces +z), at the focus height. */
const chest: [number, number, number] = [0, 1, 0.3];

describe('the pane camera', () => {
  it('turns the model as if grabbed: drag right moves its front right (BUGS.md #261)', () => {
    const before = project(front, 1, chest);
    const after = project(orbitDrag(front, 40, 0), 1, chest);
    expect(before && after).toBeTruthy();
    expect(after?.[0] ?? 0).toBeGreaterThan(before?.[0] ?? 0);
    // And left the other way.
    expect(project(orbitDrag(front, -40, 0), 1, chest)?.[0] ?? 0).toBeLessThan(before?.[0] ?? 0);
  });

  it('tips the model as if grabbed: drag down moves its front down', () => {
    const before = project(front, 1, chest);
    const after = project(orbitDrag(front, 0, 40), 1, chest);
    expect(after?.[1] ?? 0).toBeLessThan(before?.[1] ?? 0);
    // Tilt stops short of straight over or under.
    const o = orbitDrag(front, 0, 1e6);
    expect(o.pitchDeg).toBe(PANE.camera.pitchDeg.max);
  });

  it('casts the ray through the point it projects', () => {
    const o: Orbit = { yawDeg: 33, pitchDeg: -20, distance: 2.5, focusY: 0.9 };
    const p: [number, number, number] = [0.1, 1.2, 0.05];
    const ndc = project(o, 1.6, p);
    if (!ndc) throw new Error('behind');
    const { origin, dir } = rayAt(o, 1.6, ndc);
    const to = [0, 1, 2].map((k) => (p[k] ?? 0) - (origin[k] ?? 0));
    const len = Math.hypot(...to);
    for (let k = 0; k < 3; k++) expect((to[k] ?? 0) / len).toBeCloseTo(dir[k] ?? 0, 5);
  });

  it('puts each view where its name says (the model faces +z, its left is +x)', () => {
    const at = (name: string) => {
      const v = PANE.views.find((x) => x.name === name);
      if (!v) throw new Error(name);
      return eyeOf(viewOf(front, v));
    };
    expect(at('front')[2]).toBeGreaterThan(2);
    expect(at('back')[2]).toBeLessThan(-2);
    expect(at('left')[0]).toBeGreaterThan(2);
    expect(at('right')[0]).toBeLessThan(-2);
    expect(at('top')[1]).toBeGreaterThan(front.focusY + 2);
    expect(at('below')[1]).toBeLessThan(front.focusY - 2);
  });

  it('zooms and moves its focus within range', () => {
    const d = PANE.camera.distanceM;
    expect(zoom(front, 100).distance).toBe(d.min);
    expect(zoom(front, -100).distance).toBe(d.max);
    expect(zoom(front, 1).distance).toBeLessThan(front.distance);
    expect(atHeight(front, 9, 1.8).focusY).toBe(1.8);
    expect(atHeight(front, -1, 1.8).focusY).toBe(0);
    expect(startOrbit(1.8).focusY).toBeCloseTo(0.9);
  });

  it('sizes the brush, picks slots and steps colours', () => {
    expect(brushAfter(PANE.brushCm.start, 100)).toBe(PANE.brushCm.max);
    expect(brushAfter(PANE.brushCm.start, -100)).toBe(PANE.brushCm.min);
    expect(slotOfKey('Digit1')).toBe(0);
    expect(slotOfKey('Digit7')).toBe(SLOTS - 1);
    expect(slotOfKey('Digit8')).toBeNull();
    expect(nextRamp(['a', 'b', 'c'], 'c')).toBe('a');
    expect(nextRamp(['a', 'b', 'c'], 'a', -1)).toBe('c');
  });
});

describe('the pane data', () => {
  it('reads the shipped file', () => {
    expect(PANE.views.map((v) => v.name)).toEqual([
      'front',
      'back',
      'left',
      'right',
      'top',
      'below',
    ]);
    expect(PANE.pad.engage).toBe(0);
  });

  it('fails a bad entry with a message', () => {
    const bad = (f: (d: typeof data) => void): (() => unknown) => {
      const d = structuredClone(data);
      f(d);
      return () => parsePaneConfig(d);
    };
    expect(bad((d) => (d.pad.brush = 'nope'))).toThrow(/pad.brush/);
    const first = (d: typeof data) => {
      const v = d.views[0];
      if (!v) throw new Error('no view');
      return v;
    };
    expect(bad((d) => d.views.push({ ...first(d) }))).toThrow(/twice/);
    expect(bad((d) => (first(d).pitchDeg = 95))).toThrow(/pitchDeg/);
    expect(bad((d) => (d.camera.distanceM.start = 99))).toThrow(/distanceM.start/);
  });

  it('adds a view by data alone', () => {
    const d = structuredClone(data);
    d.views.push({ name: 'three_quarter', label: 'Three quarter', yawDeg: 45, pitchDeg: 20 });
    const cfg = parsePaneConfig(d);
    const pane = new CharacterPane(document, deps(fakeEngine()), () => undefined, null, cfg);
    const b = pane.element.querySelector<HTMLButtonElement>('[data-view="three_quarter"]');
    expect(b?.textContent).toBe('Three quarter');
    b?.click();
    expect(pane.orbit.yawDeg).toBe(45);
    expect(pane.orbit.pitchDeg).toBe(20);
  });
});

/** A fake engine: the ray-cast always hits; records calls. */
function fakeEngine(): PaneEngine & { calls: string[]; slotRamps: string[] } {
  const slotRamps = [
    'skin_fair',
    'hair_brown',
    'heartwood',
    'wool_green',
    'flint',
    'leather',
    'wool_red',
  ];
  const calls: string[] = [];
  return {
    calls,
    slotRamps,
    positions: () => new Float32Array(9),
    faceColors: () => new Uint8Array(3),
    bounds: () => Float32Array.from([-0.3, 0, -0.2, 0.3, 1.8, 0.2]),
    hit: () => 0,
    brush: (...a) => (calls.push(`brush ${String(a[6])} ${String(a[7])}`), true),
    fill: (...a) => (calls.push(`fill ${String(a[6])}`), true),
    endStroke: () => calls.push('end'),
    setSlot: (k, r) => (calls.push(`slot ${String(k)} ${r}`), (slotRamps[k] = r), true),
    undo: () => (calls.push('undo'), true),
    redo: () => (calls.push('redo'), true),
    reset: () => (calls.push('reset'), true),
    slots: () => JSON.stringify(slotRamps),
    look: () => `{"n":${String(calls.length)}}`,
  };
}

function deps(e: PaneEngine) {
  return () =>
    Promise.resolve({
      create: () => e,
      ramps: () =>
        JSON.stringify([
          ['skin_fair', '#eebb99'],
          ['brass', '#c8a040'],
          ['wool_red', '#aa3333'],
        ]),
    });
}

async function openPane() {
  const e = fakeEngine();
  const applied: string[] = [];
  const pane = new CharacterPane(document, deps(e), (l) => applied.push(l), null);
  document.body.append(pane.element);
  await pane.show();
  return { e, pane, applied };
}

const pressed = (...idx: number[]): number[] => {
  const b = new Array<number>(16).fill(0);
  for (const i of idx) b[i] = 1;
  return b;
};

describe('the pane', () => {
  afterEach(() => {
    document.body.replaceChildren();
    vi.unstubAllGlobals();
  });

  it('shows the slots; the chosen slot again opens the palette, a swatch recolours it', async () => {
    const { e, pane, applied } = await openPane();
    const slots = pane.element.querySelectorAll<HTMLButtonElement>('.cpane-slot');
    expect(slots).toHaveLength(SLOTS);
    slots[2]?.click();
    expect(pane.slot).toBe(2);
    pane.element.querySelector<HTMLButtonElement>('.cpane-slot.on')?.click();
    const swatch = pane.element.querySelector<HTMLButtonElement>('[data-ramp="brass"]');
    expect(swatch).toBeTruthy();
    swatch?.click();
    expect(e.calls).toContain('slot 2 brass');
    expect(applied).toHaveLength(1);
    expect(pane.element.querySelector<HTMLElement>('.cpane-palette')?.hidden).toBe(true);
  });

  it('keeps the look once a stroke ends, not on every dab', async () => {
    const { e, pane, applied } = await openPane();
    expect(pane.paintAt([0, 0], 'brush')).toBe(true);
    expect(pane.paintAt([0.1, 0], 'brush')).toBe(true);
    expect(applied).toHaveLength(0);
    pane.finishStroke();
    expect(applied).toHaveLength(1);
    expect(pane.paintAt([0, 0], 'fill')).toBe(true);
    expect(applied).toHaveLength(2);
    expect(e.calls.filter((c) => c.startsWith('brush'))).toHaveLength(2);
    pane.element.querySelector<HTMLButtonElement>('[data-op="undo"]')?.click();
    expect(e.calls.at(-1)).toBe('undo');
    expect(applied).toHaveLength(3);
  });

  it('takes a controller only on A over the focused preview, and B gives it back', async () => {
    const { e, pane } = await openPane();
    const canvas = pane.element.querySelector<HTMLCanvasElement>('canvas');
    // A elsewhere: the menu's.
    expect(pane.pad(pressed(), [0, 0, 0, 0], 0)).toBe(false);
    expect(pane.pad(pressed(PANE.pad.engage), [0, 0, 0, 0], 16)).toBe(false);
    canvas?.focus();
    expect(pane.pad(pressed(), [0, 0, 0, 0], 32)).toBe(false);
    expect(pane.pad(pressed(PANE.pad.engage), [0, 0, 0, 0], 48)).toBe(true);
    expect(pane.padEngaged).toBe(true);
    // The left stick turns it as a drag does: right turns the front right.
    const yaw = pane.orbit.yawDeg;
    expect(pane.pad(pressed(), [1, 0, 0, 0], 64)).toBe(true);
    expect(pane.pad(pressed(), [1, 0, 0, 0], 80)).toBe(true);
    expect(pane.orbit.yawDeg).toBeLessThan(yaw);
    // RT paints at the centre while held; letting go ends the stroke.
    pane.pad(pressed(PANE.pad.brush), [0, 0, 0, 0], 96);
    pane.pad(pressed(), [0, 0, 0, 0], 112);
    expect(e.calls.slice(-2)).toEqual([`brush 0 ${String(PANE.brushCm.start / 100)}`, 'end']);
    // The bumper picks the next slot.
    pane.pad(pressed(PANE.pad.slotNext), [0, 0, 0, 0], 128);
    expect(pane.slot).toBe(1);
    // B lets go (and is still the pane's this frame, not the menu's Back).
    expect(pane.pad(pressed(PANE.pad.release), [0, 0, 0, 0], 144)).toBe(true);
    expect(pane.padEngaged).toBe(false);
    expect(pane.pad(pressed(PANE.pad.release), [0, 0, 0, 0], 160)).toBe(false);
  });

  it('lets go of everything when it is left (BUGS.md #261: nothing stays locked open)', async () => {
    const { e, pane, applied } = await openPane();
    pane.element.querySelector<HTMLCanvasElement>('canvas')?.focus();
    pane.pad(pressed(PANE.pad.engage), [0, 0, 0, 0], 0);
    pane.paintAt([0, 0], 'brush');
    pane.element.querySelector<HTMLButtonElement>('.cpane-slot.on')?.click();
    pane.hide();
    expect(pane.padEngaged).toBe(false);
    expect(e.calls.at(-1)).toBe('end');
    expect(applied).toHaveLength(1);
    expect(pane.element.querySelector<HTMLElement>('.cpane-palette')?.hidden).toBe(true);
  });

  it('never takes the pointer lock', async () => {
    const lock = vi.fn();
    HTMLElement.prototype.requestPointerLock = lock;
    // happy-dom has no pointer capture (a browser's: the drag stays the pane's off its edge).
    HTMLElement.prototype.setPointerCapture = vi.fn();
    HTMLElement.prototype.hasPointerCapture = () => false;
    const { pane } = await openPane();
    const canvas = pane.element.querySelector<HTMLCanvasElement>('canvas');
    canvas?.dispatchEvent(new PointerEvent('pointerdown', { button: 0, clientX: 5, clientY: 5 }));
    canvas?.dispatchEvent(new PointerEvent('pointerup', { button: 0, clientX: 5, clientY: 5 }));
    pane.hide();
    expect(lock).not.toHaveBeenCalled();
  });

  it('reads the device look and keeps it under its key', async () => {
    const e = fakeEngine();
    let seen = '';
    const pane = new CharacterPane(
      document,
      () => Promise.resolve({ create: (l) => ((seen = l), e), ramps: () => '[]' }),
      () => undefined,
      { getItem: (k) => (k === LOOK_KEY ? '{"slots":[]}' : null) },
    );
    await pane.show();
    expect(seen).toBe('{"slots":[]}');
    const kept = new Map<string, string>();
    saveLook('{"x":1}', { setItem: (k, v) => kept.set(k, v) });
    expect(kept.get(LOOK_KEY)).toBe('{"x":1}');
    saveLook('{}', {
      setItem: () => {
        throw new Error('full');
      },
    });
  });

  it("says so when it can't load", async () => {
    const pane = new CharacterPane(
      document,
      () => Promise.reject(new Error('none')),
      () => undefined,
      null,
    );
    await pane.show();
    expect(pane.ready).toBe(false);
    expect(pane.element.querySelector('.cpane-status')?.textContent).toMatch(/couldn't be loaded/);
  });
});

describe('a menu part that takes the controller', () => {
  it('has it while it says so; the menu then starts from what is held', () => {
    const back = vi.fn();
    const input = new GamepadInput(
      {
        client: null,
        menuOpen: () => true,
        openMenu: () => undefined,
        closeMenu: () => undefined,
        back,
      },
      document,
    );
    let buttons = pressed();
    vi.stubGlobal('navigator', {
      getGamepads: () => [
        {
          buttons: buttons.map((v) => ({ pressed: v > 0, value: v })),
          axes: [0, 0, 0, 0],
          mapping: 'standard',
          connected: true,
        },
      ],
    });
    let taken = true;
    input.takeover = () => taken;
    input.poll(0);
    // B pressed while taken: not the menu's Back, nor once given back with B still held.
    buttons = pressed(1);
    input.poll(16);
    taken = false;
    input.poll(32);
    expect(back).not.toHaveBeenCalled();
    buttons = pressed();
    input.poll(48);
    buttons = pressed(1);
    input.poll(64);
    expect(back).toHaveBeenCalledTimes(1);
  });
});
