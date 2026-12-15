// The Character pane (docs/CHARACTERS.md §9.4; owner, 2026-12-13): Settings → Character shows your
// character in a small preview and paints it face by face, from the title screen or in a world. No
// player, world or free camera behind it: the camera orbits the model (drag), zooms (wheel or the
// slider), moves its focus up and down the body (the slider or a middle drag) and jumps to the view
// buttons (shared/characters/pane.json). The paint's logic is the WASM `PaintPane`
// (`dwell_models::paint::Editor`); this draws its triangles with WebGL2 and casts the rays.
// Mouse: left drag paints with the brush (or fills, with the Fill tool), right click fills, the wheel
// zooms; on the pane's keys 1–7 pick a slot, [ ] size the brush, Ctrl+Z / Ctrl+Shift+Z undo and redo.
// A controller: A on the preview takes it (pane.json `pad`), B gives it back to the menu.

import { PANE, type PaneConfig, type PaneView } from './characterPaneConfig';

/** The WASM `PaintPane`'s methods the pane uses. */
export interface PaneEngine {
  positions(): Float32Array;
  faceColors(): Uint8Array;
  bounds(): Float32Array;
  brush(
    ox: number,
    oy: number,
    oz: number,
    dx: number,
    dy: number,
    dz: number,
    slot: number,
    radiusM: number,
  ): boolean;
  /** The face a ray hits first, or −1. */
  hit(ox: number, oy: number, oz: number, dx: number, dy: number, dz: number): number;
  fill(
    ox: number,
    oy: number,
    oz: number,
    dx: number,
    dy: number,
    dz: number,
    slot: number,
  ): boolean;
  endStroke(): void;
  setSlot(k: number, ramp: string): boolean;
  undo(): boolean;
  redo(): boolean;
  reset(): boolean;
  slots(): string;
  look(): string;
  free?(): void;
}

/** What the pane needs: the engine over a look, and the palette's ramps (`[[name, "#rrggbb"]]`). */
export interface PaneDeps {
  create(look: string): PaneEngine;
  ramps(): string;
}

/** The device's store key of your look (the pane's `look()` JSON). */
export const LOOK_KEY = 'dwell.look';
export const SLOTS = 7;

/** Keeps the look on this device (a store that refuses: it still applies for this session). */
export function saveLook(look: string, store: Pick<Storage, 'setItem'> | null): void {
  try {
    store?.setItem(LOOK_KEY, look);
  } catch {
    // Private mode or full: not kept.
  }
}

type V3 = [number, number, number];

/** The orbit camera: around `focusY` on the model's axis, `distance` away. */
export interface Orbit {
  yawDeg: number;
  pitchDeg: number;
  distance: number;
  focusY: number;
}

const RAD = Math.PI / 180;
const clamp = (v: number, lo: number, hi: number): number => Math.min(hi, Math.max(lo, v));
const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a: V3, b: V3): V3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
const dot = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const norm = (a: V3): V3 => {
  const l = Math.hypot(a[0], a[1], a[2]) || 1;
  return [a[0] / l, a[1] / l, a[2] / l];
};

/** The camera's eye: yaw 0 in front of the model (+z, the way it faces), yaw 90 at its left (+x). */
export function eyeOf(o: Orbit): V3 {
  const p = o.pitchDeg * RAD;
  const y = o.yawDeg * RAD;
  return [
    o.distance * Math.cos(p) * Math.sin(y),
    o.focusY + o.distance * Math.sin(p),
    o.distance * Math.cos(p) * Math.cos(y),
  ];
}

/** The camera's right, up and forward (unit vectors). */
export function basisOf(o: Orbit): { right: V3; up: V3; forward: V3 } {
  const forward = norm(sub([0, o.focusY, 0], eyeOf(o)));
  const right = norm(cross(forward, [0, 1, 0]));
  const up = cross(right, forward);
  return { right, up, forward };
}

/** Where `p` lands on the screen, in normalised device coordinates (x right, y up); null behind. */
export function project(
  o: Orbit,
  aspect: number,
  p: V3,
  fovDeg = PANE.camera.fovDeg,
): [number, number] | null {
  const { right, up, forward } = basisOf(o);
  const d = sub(p, eyeOf(o));
  const z = dot(d, forward);
  if (z <= 1e-6) return null;
  const t = Math.tan((fovDeg * RAD) / 2);
  return [dot(d, right) / (z * t * aspect), dot(d, up) / (z * t)];
}

/** The ray through the screen point `ndc` (x right, y up in −1..1): origin and unit direction. */
export function rayAt(
  o: Orbit,
  aspect: number,
  ndc: [number, number],
  fovDeg = PANE.camera.fovDeg,
): { origin: V3; dir: V3 } {
  const { right, up, forward } = basisOf(o);
  const t = Math.tan((fovDeg * RAD) / 2);
  const dir = norm(
    ([0, 1, 2] as const).map(
      (k) => forward[k] + right[k] * ndc[0] * t * aspect + up[k] * ndc[1] * t,
    ) as V3,
  );
  return { origin: eyeOf(o), dir };
}

/**
 * A drag of (dx, dy) pixels (right and down positive) turns the model as if it were grabbed: drag
 * right and its front moves right, drag down and it tips its top toward you (BUGS.md #261: the old
 * painter's turns were inverted).
 */
export function orbitDrag(o: Orbit, dx: number, dy: number, cfg: PaneConfig = PANE): Orbit {
  const k = cfg.camera.dragDegPerPx;
  return {
    ...o,
    yawDeg: wrapDeg(o.yawDeg - dx * k),
    pitchDeg: clamp(o.pitchDeg + dy * k, cfg.camera.pitchDeg.min, cfg.camera.pitchDeg.max),
  };
}

function wrapDeg(d: number): number {
  return ((((d + 180) % 360) + 360) % 360) - 180;
}

/** Zoomed by `notches` (positive: nearer). */
export function zoom(o: Orbit, notches: number, cfg: PaneConfig = PANE): Orbit {
  const d = cfg.camera.distanceM;
  return { ...o, distance: clamp(o.distance / cfg.camera.wheelStep ** notches, d.min, d.max) };
}

/** The focus moved to `y` (clamped to the model's height). */
export function atHeight(o: Orbit, y: number, height: number): Orbit {
  return { ...o, focusY: clamp(y, 0, height) };
}

/** A view button's camera: its turn and tilt, the distance and focus kept. */
export function viewOf(o: Orbit, v: PaneView): Orbit {
  return { ...o, yawDeg: v.yawDeg, pitchDeg: v.pitchDeg };
}

/** The camera the pane opens with: the first view, the whole body, its middle in focus. */
export function startOrbit(height: number, cfg: PaneConfig = PANE): Orbit {
  const v = cfg.views[0];
  return {
    yawDeg: v?.yawDeg ?? 0,
    pitchDeg: v?.pitchDeg ?? 0,
    distance: cfg.camera.distanceM.start,
    focusY: height / 2,
  };
}

/** The brush radius after `notches` (negative: smaller), cm. */
export function brushAfter(cm: number, notches: number, cfg: PaneConfig = PANE): number {
  const b = cfg.brushCm;
  return Math.round(clamp(cm * b.step ** notches, b.min, b.max));
}

/** The slot a key picks (Digit1–Digit7 → 0–6), or null. */
export function slotOfKey(code: string): number | null {
  const m = /^Digit([1-7])$/.exec(code);
  return m ? Number(m[1]) - 1 : null;
}

/** The ramp after `ramp` in `ramps` (wrapping), for the controller's colour button. */
export function nextRamp(ramps: readonly string[], ramp: string, step = 1): string {
  const i = ramps.indexOf(ramp);
  const n = ramps.length;
  return ramps[((((i < 0 ? 0 : i) + step) % n) + n) % n] ?? ramp;
}

/** A column-major view-projection matrix for WebGL. */
export function viewProj(o: Orbit, aspect: number, fovDeg = PANE.camera.fovDeg): Float32Array {
  const { right: r, up: u, forward: f } = basisOf(o);
  const e = eyeOf(o);
  const near = 0.05;
  const far = 50;
  const t = 1 / Math.tan((fovDeg * RAD) / 2);
  // view rows: r, u, -f; translation −(row · eye)
  const view = [
    [r[0], r[1], r[2], -dot(r, e)],
    [u[0], u[1], u[2], -dot(u, e)],
    [-f[0], -f[1], -f[2], dot(f, e)],
    [0, 0, 0, 1],
  ];
  const proj = [
    [t / aspect, 0, 0, 0],
    [0, t, 0, 0],
    [0, 0, (far + near) / (near - far), (2 * far * near) / (near - far)],
    [0, 0, -1, 0],
  ];
  const m = new Float32Array(16);
  for (let row = 0; row < 4; row++)
    for (let col = 0; col < 4; col++) {
      let s = 0;
      for (let k = 0; k < 4; k++) s += (proj[row]?.[k] ?? 0) * (view[k]?.[col] ?? 0);
      m[col * 4 + row] = s;
    }
  return m;
}

/** Flat normals: each triangle's, on its three vertices. */
export function flatNormals(pos: Float32Array): Float32Array {
  const n = new Float32Array(pos.length);
  for (let i = 0; i + 8 < pos.length; i += 9) {
    const p = (k: number): V3 => [
      pos[i + k * 3] ?? 0,
      pos[i + k * 3 + 1] ?? 0,
      pos[i + k * 3 + 2] ?? 0,
    ];
    const c = norm(cross(sub(p(1), p(0)), sub(p(2), p(0))));
    for (let k = 0; k < 3; k++) n.set(c, i + k * 3);
  }
  return n;
}

/** Each face's colour on its three vertices (0..1). */
export function vertexColors(faces: Uint8Array): Float32Array {
  const out = new Float32Array((faces.length / 3) * 9);
  for (let f = 0; f * 3 + 2 < faces.length; f++)
    for (let k = 0; k < 3; k++)
      for (let c = 0; c < 3; c++) out[f * 9 + k * 3 + c] = (faces[f * 3 + c] ?? 0) / 255;
  return out;
}

const VERT = `#version 300 es
in vec3 aPos; in vec3 aNormal; in vec3 aColor;
uniform mat4 uViewProj;
out vec3 vColor; out vec3 vNormal;
void main() { vColor = aColor; vNormal = aNormal; gl_Position = uViewProj * vec4(aPos, 1.0); }`;
const FRAG = `#version 300 es
precision mediump float;
in vec3 vColor; in vec3 vNormal;
uniform vec3 uLight;
out vec4 outColor;
void main() {
  // sRGB colours lit in linear, a key light over the camera's shoulder and a soft fill.
  vec3 c = pow(vColor, vec3(2.2));
  vec3 n = normalize(vNormal);
  float key = abs(dot(n, uLight));
  vec3 lit = c * (0.45 + 0.75 * key);
  outColor = vec4(pow(lit, vec3(1.0 / 2.2)), 1.0);
}`;

function el<K extends keyof HTMLElementTagNameMap>(
  doc: Document,
  tag: K,
  cls?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const e = doc.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** The pane: built once, its engine loaded the first time it is shown. */
export class CharacterPane {
  readonly element: HTMLElement;
  slot = 0;
  brushCm: number;
  tool: 'brush' | 'fill' = 'brush';
  orbit: Orbit;
  /** A controller drives the preview (A on it took it; B gives it back). */
  padEngaged = false;
  private engine: PaneEngine | null = null;
  private loading: Promise<void> | null = null;
  private ramps: [string, string][] = [];
  private height = 1.8;
  private readonly canvas: HTMLCanvasElement;
  private gl: WebGL2RenderingContext | null = null;
  private program: WebGLProgram | null = null;
  private buffers: { pos: WebGLBuffer; normal: WebGLBuffer; color: WebGLBuffer } | null = null;
  private count = 0;
  private readonly status: HTMLElement;
  private readonly bar: HTMLElement;
  private readonly palette: HTMLElement;
  private readonly sizeLabel: HTMLElement;
  private readonly zoomInput: HTMLInputElement;
  private readonly heightInput: HTMLInputElement;
  private readonly ring: HTMLElement;
  private readonly toolButtons = new Map<'brush' | 'fill', HTMLButtonElement>();
  /** A press on the preview: `paints` when it began on the model with the brush, else it turns. */
  private drag: { button: number; x: number; y: number; moved: boolean; paints: boolean } | null =
    null;
  private painting = false;
  private pointer: [number, number] | null = null;
  private padWas: boolean[] = [];
  private lastPadMs = 0;
  private frameQueued = false;

  constructor(
    private readonly doc: Document,
    private readonly load: () => Promise<PaneDeps>,
    /** The look changed (its JSON): kept on this device by the caller and, in a world, worn. */
    private readonly apply: (look: string) => void,
    private readonly store: Pick<Storage, 'getItem'> | null,
    private readonly cfg: PaneConfig = PANE,
  ) {
    this.brushCm = cfg.brushCm.start;
    this.orbit = startOrbit(this.height, cfg);
    const root = el(doc, 'div', 'character-pane');
    root.id = 'character-pane';
    this.element = root;
    const stage = el(doc, 'div', 'cpane-stage');
    this.canvas = el(doc, 'canvas', 'cpane-canvas');
    this.canvas.id = 'character-pane-canvas';
    this.canvas.tabIndex = 0;
    this.canvas.setAttribute(
      'aria-label',
      'Your character: drag to turn, A on a controller to paint',
    );
    this.ring = el(doc, 'div', 'cpane-ring');
    this.ring.hidden = true;
    this.status = el(doc, 'p', 'cpane-status', 'Loading your character…');
    stage.append(this.canvas, this.ring, this.status);

    const views = el(doc, 'div', 'cpane-views');
    for (const v of cfg.views) {
      const b = el(doc, 'button', 'quiet-button cpane-view', v.label);
      b.type = 'button';
      b.dataset.view = v.name;
      b.addEventListener('click', () => {
        this.orbit = viewOf(this.orbit, v);
        this.draw();
      });
      views.append(b);
    }

    const sliders = el(doc, 'div', 'cpane-sliders');
    this.zoomInput = el(doc, 'input', 'cpane-zoom');
    this.zoomInput.type = 'range';
    this.zoomInput.id = 'character-pane-zoom';
    this.zoomInput.min = '0';
    this.zoomInput.max = '100';
    this.zoomInput.addEventListener('input', () => {
      const d = cfg.camera.distanceM;
      // Right is nearer; even steps of the log of the distance.
      const t = Number(this.zoomInput.value) / 100;
      this.orbit = { ...this.orbit, distance: d.max * (d.min / d.max) ** t };
      this.draw();
    });
    this.heightInput = el(doc, 'input', 'cpane-height');
    this.heightInput.type = 'range';
    this.heightInput.id = 'character-pane-height';
    this.heightInput.min = '0';
    this.heightInput.max = '100';
    this.heightInput.addEventListener('input', () => {
      this.orbit = atHeight(
        this.orbit,
        (Number(this.heightInput.value) / 100) * this.height,
        this.height,
      );
      this.draw();
    });
    const label = (text: string, input: HTMLInputElement): HTMLElement => {
      const l = el(doc, 'label', 'cpane-slider');
      l.append(el(doc, 'span', '', text), input);
      return l;
    };
    sliders.append(label('Zoom', this.zoomInput), label('Height', this.heightInput));

    const tools = el(doc, 'div', 'cpane-tools');
    for (const [t, name] of [
      ['brush', 'Brush'],
      ['fill', 'Fill'],
    ] as const) {
      const b = el(doc, 'button', 'quiet-button cpane-tool', name);
      b.type = 'button';
      b.dataset.tool = t;
      b.addEventListener('click', () => {
        this.tool = t;
        this.refresh();
      });
      this.toolButtons.set(t, b);
      tools.append(b);
    }
    this.sizeLabel = el(doc, 'span', 'cpane-size');
    const smaller = el(doc, 'button', 'quiet-button', '−');
    smaller.type = 'button';
    smaller.title = 'Smaller brush ([)';
    smaller.addEventListener('click', () => {
      this.sizeBrush(-1);
    });
    const bigger = el(doc, 'button', 'quiet-button', '+');
    bigger.type = 'button';
    bigger.title = 'Bigger brush (])';
    bigger.addEventListener('click', () => {
      this.sizeBrush(1);
    });
    const action = (
      text: string,
      op: 'undo' | 'redo' | 'reset',
      title: string,
    ): HTMLButtonElement => {
      const b = el(doc, 'button', 'quiet-button', text);
      b.type = 'button';
      b.title = title;
      b.dataset.op = op;
      b.addEventListener('click', () => {
        this.act(op);
      });
      return b;
    };
    tools.append(
      smaller,
      this.sizeLabel,
      bigger,
      action('Undo', 'undo', 'Undo (Ctrl+Z)'),
      action('Redo', 'redo', 'Redo (Ctrl+Shift+Z)'),
      action('Reset', 'reset', "Back to the model's colours"),
    );

    this.bar = el(doc, 'div', 'cpane-slots');
    this.palette = el(doc, 'div', 'cpane-palette');
    this.palette.hidden = true;
    const hint = el(
      doc,
      'p',
      'cpane-hint',
      'Drag beside the model (or right-drag) to turn it · left drag on it paints · right click fills · ' +
        'wheel zooms · 1–7 colour · [ ] brush. ' +
        'Pick the chosen colour again to change it. Controller: A on the picture to paint, B to stop.',
    );
    root.append(stage, views, sliders, this.bar, this.palette, tools, hint);
    this.listen();
    this.refresh();
  }

  /** Shown (the Character tab): loads the engine once, then draws. */
  show(): Promise<void> {
    this.loading ??= this.load()
      .then((deps) => {
        let look = 'null';
        try {
          look = this.store?.getItem(LOOK_KEY) ?? 'null';
        } catch {
          // A store that refuses: the model's colours.
        }
        this.engine = deps.create(look);
        this.ramps = JSON.parse(deps.ramps()) as [string, string][];
        const b = this.engine.bounds();
        this.height = (b[4] ?? 1.8) - (b[1] ?? 0);
        this.orbit = startOrbit(this.height, this.cfg);
        this.status.hidden = true;
        this.initGl();
        this.upload(true);
        this.refresh();
      })
      .catch((e: unknown) => {
        this.status.hidden = false;
        this.status.textContent = `Your character couldn't be loaded (${String(e)}).`;
      });
    this.draw();
    return this.loading;
  }

  /** Left (another page, the menu closed): ends a stroke and gives a controller back. */
  hide(): void {
    this.endStroke();
    this.padEngaged = false;
    this.drag = null;
    this.ring.hidden = true;
    this.palette.hidden = true;
    this.refresh();
  }

  get ready(): boolean {
    return this.engine !== null;
  }

  /** The look as painted now (JSON), or "null" before it is loaded. */
  look(): string {
    return this.engine?.look() ?? 'null';
  }

  /** A view button's camera by name. Whether there is one. */
  view(name: string): boolean {
    const v = this.cfg.views.find((x) => x.name === name);
    if (!v) return false;
    this.orbit = viewOf(this.orbit, v);
    this.refresh();
    this.draw();
    return true;
  }

  /** As a drag of (dx, dy) pixels on the preview. */
  dragBy(dx: number, dy: number): void {
    this.orbit = orbitDrag(this.orbit, dx, dy, this.cfg);
    this.refresh();
    this.draw();
  }

  /** Ends a brush stroke (kept and worn). */
  finishStroke(): void {
    this.endStroke();
  }

  private slotList(): string[] {
    if (!this.engine) return [];
    try {
      const v: unknown = JSON.parse(this.engine.slots());
      return Array.isArray(v) ? v.map(String) : [];
    } catch {
      return [];
    }
  }

  private colour(ramp: string): string {
    return this.ramps.find(([n]) => n === ramp)?.[1] ?? '#888';
  }

  private refresh(): void {
    const slots = this.slotList();
    this.bar.replaceChildren(
      ...slots.map((ramp, k) => {
        const b = el(
          this.doc,
          'button',
          'cpane-slot' + (k === this.slot ? ' on' : ''),
          String(k + 1),
        );
        b.type = 'button';
        b.style.background = this.colour(ramp);
        b.title = ramp.replace(/_/g, ' ');
        b.dataset.slot = String(k);
        b.addEventListener('click', () => {
          if (this.slot === k) this.togglePalette();
          else {
            this.slot = k;
            this.palette.hidden = true;
            this.refresh();
          }
        });
        return b;
      }),
    );
    for (const [t, b] of this.toolButtons) b.setAttribute('aria-pressed', String(t === this.tool));
    this.sizeLabel.textContent = `brush ${String(this.brushCm)} cm`;
    const d = this.cfg.camera.distanceM;
    this.zoomInput.value = String(
      Math.round((100 * Math.log(this.orbit.distance / d.max)) / Math.log(d.min / d.max)),
    );
    this.heightInput.value = String(Math.round((100 * this.orbit.focusY) / this.height));
    this.canvas.classList.toggle('pad-engaged', this.padEngaged);
  }

  private togglePalette(): void {
    if (!this.palette.hidden) {
      this.palette.hidden = true;
      return;
    }
    const current = this.slotList()[this.slot];
    this.palette.replaceChildren(
      ...this.ramps.map(([name, hex]) => {
        const b = el(this.doc, 'button', 'cpane-swatch' + (name === current ? ' on' : ''));
        b.type = 'button';
        b.style.background = hex;
        b.title = name.replace(/_/g, ' ');
        b.dataset.ramp = name;
        b.addEventListener('click', () => {
          this.setRamp(name);
          this.palette.hidden = true;
        });
        return b;
      }),
    );
    this.palette.hidden = false;
  }

  private setRamp(ramp: string): void {
    if (this.engine?.setSlot(this.slot, ramp)) this.changed();
    this.refresh();
  }

  private sizeBrush(notches: number): void {
    this.brushCm = brushAfter(this.brushCm, notches, this.cfg);
    this.refresh();
  }

  /** The paint changed and is final (a stroke ended, a fill, a colour, undo): kept and worn. */
  private changed(): void {
    this.upload(false);
    if (this.engine) this.apply(this.engine.look());
  }

  act(op: 'undo' | 'redo' | 'reset'): void {
    if (!this.engine) return;
    this.endStroke();
    if (this.engine[op]()) this.changed();
    this.refresh();
  }

  private ndc(clientX: number, clientY: number): [number, number] {
    const r = this.canvas.getBoundingClientRect();
    return [
      ((clientX - r.left) / (r.width || 1)) * 2 - 1,
      1 - ((clientY - r.top) / (r.height || 1)) * 2,
    ];
  }

  private aspect(): number {
    const r = this.canvas.getBoundingClientRect();
    return r.height > 0 ? r.width / r.height : 1;
  }

  /** Whether the ray through a screen point hits the model. */
  hits(ndc: [number, number]): boolean {
    if (!this.engine) return false;
    const { origin: o, dir: d } = rayAt(this.orbit, this.aspect(), ndc, this.cfg.camera.fovDeg);
    return this.engine.hit(o[0], o[1], o[2], d[0], d[1], d[2]) >= 0;
  }

  /** The brush or the fill at a screen point. Whether the paint changed. */
  paintAt(ndc: [number, number], op: 'brush' | 'fill'): boolean {
    if (!this.engine) return false;
    const { origin: o, dir: d } = rayAt(this.orbit, this.aspect(), ndc, this.cfg.camera.fovDeg);
    if (op === 'fill') {
      this.endStroke();
      const ok = this.engine.fill(o[0], o[1], o[2], d[0], d[1], d[2], this.slot);
      if (ok) this.changed();
      return ok;
    }
    const ok = this.engine.brush(o[0], o[1], o[2], d[0], d[1], d[2], this.slot, this.brushCm / 100);
    if (ok) {
      this.painting = true;
      this.upload(false);
    }
    return ok;
  }

  private endStroke(): void {
    if (!this.engine) return;
    this.engine.endStroke();
    if (this.painting) {
      this.painting = false;
      this.changed();
    }
  }

  private listen(): void {
    const c = this.canvas;
    c.addEventListener('contextmenu', (e) => {
      e.preventDefault();
    });
    c.addEventListener('pointerdown', (e) => {
      c.focus();
      c.setPointerCapture(e.pointerId);
      // A left press on the model paints with the brush; anywhere else a drag turns the model.
      const at = this.ndc(e.clientX, e.clientY);
      const paints = e.button === 0 && this.tool === 'brush' && this.hits(at);
      this.drag = { button: e.button, x: e.clientX, y: e.clientY, moved: false, paints };
      if (paints) this.paintAt(at, 'brush');
      e.preventDefault();
    });
    c.addEventListener('pointermove', (e) => {
      this.pointer = [e.clientX, e.clientY];
      this.placeRing();
      const d = this.drag;
      if (!d) return;
      const dx = e.clientX - d.x;
      const dy = e.clientY - d.y;
      if (Math.abs(dx) + Math.abs(dy) > 2) d.moved = true;
      if (d.paints) {
        this.paintAt(this.ndc(e.clientX, e.clientY), 'brush');
      } else if (d.button === 1) {
        // A middle drag moves the focus up and down the body.
        const r = c.getBoundingClientRect();
        const perPx =
          (2 * this.orbit.distance * Math.tan((this.cfg.camera.fovDeg * RAD) / 2)) /
          (r.height || 1);
        this.orbit = atHeight(this.orbit, this.orbit.focusY + dy * perPx, this.height);
      } else {
        this.orbit = orbitDrag(this.orbit, dx, dy, this.cfg);
      }
      d.x = e.clientX;
      d.y = e.clientY;
      this.draw();
    });
    const up = (e: PointerEvent): void => {
      const d = this.drag;
      this.drag = null;
      if (!d) return;
      if (c.hasPointerCapture(e.pointerId)) c.releasePointerCapture(e.pointerId);
      // A click (no drag) with the right button, or the left with the Fill tool, fills.
      if (!d.moved && (d.button === 2 || (d.button === 0 && this.tool === 'fill')))
        this.paintAt(this.ndc(e.clientX, e.clientY), 'fill');
      this.endStroke();
      this.refresh();
    };
    c.addEventListener('pointerup', up);
    c.addEventListener('pointercancel', up);
    c.addEventListener('pointerleave', () => {
      this.pointer = null;
      this.ring.hidden = true;
    });
    c.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        e.stopPropagation();
        this.orbit = zoom(this.orbit, -e.deltaY / 100, this.cfg);
        this.refresh();
        this.draw();
      },
      { passive: false },
    );
    // The pane's own keys, only while it has the focus (Esc still closes the menu).
    this.element.addEventListener('keydown', (e) => {
      if (e.target instanceof HTMLInputElement) return;
      const s = slotOfKey(e.code);
      let used = true;
      if (s !== null) {
        this.slot = s;
        this.palette.hidden = true;
      } else if (e.code === 'BracketLeft' || e.code === 'BracketRight') {
        this.sizeBrush(e.code === 'BracketRight' ? 1 : -1);
      } else if (e.code === 'KeyZ' && (e.ctrlKey || e.metaKey)) {
        this.act(e.shiftKey ? 'redo' : 'undo');
      } else used = false;
      if (used) {
        e.preventDefault();
        e.stopPropagation();
        this.refresh();
      }
    });
  }

  private placeRing(): void {
    if (!this.pointer || this.tool !== 'brush' || !this.engine) {
      this.ring.hidden = true;
      return;
    }
    const r = this.canvas.getBoundingClientRect();
    const px =
      (this.brushCm / 100 / (this.orbit.distance * Math.tan((this.cfg.camera.fovDeg * RAD) / 2))) *
      (r.height / 2);
    this.ring.hidden = false;
    this.ring.style.width = this.ring.style.height = `${String(2 * px)}px`;
    this.ring.style.left = `${String(this.pointer[0] - r.left - px)}px`;
    this.ring.style.top = `${String(this.pointer[1] - r.top - px)}px`;
  }

  /**
   * A controller's frame while the Character page shows (`buttons` 0..1 values, `axes`). Returns
   * whether the pane has the controller (the menu then ignores it): A on the focused preview takes
   * it, B gives it back. Sticks: the left turns and tilts, the right's up/down zooms; the d-pad's
   * up/down moves the focus, left/right sizes the brush; RT paints at the centre, LT fills; the
   * bumpers pick a slot, Y steps its colour, X undoes.
   */
  pad(buttons: readonly number[], axes: readonly number[], nowMs: number): boolean {
    const p = this.cfg.pad;
    const down = buttons.map((v) => v >= 0.5);
    const was = this.padWas;
    this.padWas = down;
    const edge = (i: number): boolean => (down[i] ?? false) && !(was[i] ?? false);
    const dt = this.lastPadMs ? Math.min(0.1, (nowMs - this.lastPadMs) / 1000) : 0;
    this.lastPadMs = nowMs;
    if (!this.padEngaged) {
      if (this.doc.activeElement === this.canvas && edge(p.engage) && this.engine) {
        this.padEngaged = true;
        this.refresh();
        return true;
      }
      return false;
    }
    if (edge(p.release) || this.doc.activeElement !== this.canvas) {
      this.endStroke();
      this.padEngaged = false;
      this.refresh();
      // The B that let go isn't also the menu's Back.
      return true;
    }
    const cam = this.cfg.camera;
    const ax = (i: number): number => {
      const v = axes[i] ?? 0;
      return Math.abs(v) < cam.deadzone ? 0 : v;
    };
    let moved = false;
    const [lx, ly, , ry] = [ax(0), ax(1), ax(2), ax(3)];
    if (lx || ly) {
      // As a drag: the stick right turns the front right, down tips the top toward you.
      const px = (cam.padDegPerS * dt) / cam.dragDegPerPx;
      this.orbit = orbitDrag(this.orbit, lx * px, ly * px, this.cfg);
      moved = true;
    }
    if (ry) {
      this.orbit = zoom(
        this.orbit,
        (-ry * cam.padZoomPerS * dt) / Math.log(cam.wheelStep),
        this.cfg,
      );
      moved = true;
    }
    const dy = (down[p.heightUp] ? 1 : 0) - (down[p.heightDown] ? 1 : 0);
    if (dy) {
      this.orbit = atHeight(
        this.orbit,
        this.orbit.focusY + dy * cam.padHeightMps * dt,
        this.height,
      );
      moved = true;
    }
    if (edge(p.brushSmaller)) this.sizeBrush(-1);
    if (edge(p.brushBigger)) this.sizeBrush(1);
    if (edge(p.slotNext) || edge(p.slotPrev)) {
      this.slot = (this.slot + (edge(p.slotNext) ? 1 : SLOTS - 1)) % SLOTS;
      this.refresh();
    }
    if (edge(p.colourNext)) {
      this.setRamp(
        nextRamp(
          this.ramps.map(([n]) => n),
          this.slotList()[this.slot] ?? '',
        ),
      );
    }
    if (edge(p.undo)) this.act('undo');
    if (edge(p.fill)) this.paintAt([0, 0], 'fill');
    if (down[p.brush]) this.paintAt([0, 0], 'brush');
    else if (was[p.brush]) this.endStroke();
    if (moved) {
      this.refresh();
      this.draw();
    }
    return true;
  }

  private initGl(): void {
    if (this.gl) return;
    const gl = this.canvas.getContext('webgl2', { antialias: true });
    if (!gl) {
      this.status.hidden = false;
      this.status.textContent = 'This browser cannot draw the preview (no WebGL2).';
      return;
    }
    const shader = (type: number, src: string): WebGLShader => {
      const s = gl.createShader(type);
      if (!s) throw new Error('no shader');
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS))
        throw new Error(gl.getShaderInfoLog(s) ?? 'shader');
      return s;
    };
    const prog = gl.createProgram();
    gl.attachShader(prog, shader(gl.VERTEX_SHADER, VERT));
    gl.attachShader(prog, shader(gl.FRAGMENT_SHADER, FRAG));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS))
      throw new Error(gl.getProgramInfoLog(prog) ?? 'link');
    this.gl = gl;
    this.program = prog;
    this.buffers = { pos: gl.createBuffer(), normal: gl.createBuffer(), color: gl.createBuffer() };
  }

  /** The mesh to the GPU (`all`: positions and normals too, once). */
  private upload(all: boolean): void {
    const gl = this.gl;
    const b = this.buffers;
    if (!gl || !b || !this.engine) return;
    if (all) {
      const pos = this.engine.positions();
      this.count = pos.length / 3;
      gl.bindBuffer(gl.ARRAY_BUFFER, b.pos);
      gl.bufferData(gl.ARRAY_BUFFER, pos, gl.STATIC_DRAW);
      gl.bindBuffer(gl.ARRAY_BUFFER, b.normal);
      gl.bufferData(gl.ARRAY_BUFFER, flatNormals(pos), gl.STATIC_DRAW);
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, b.color);
    gl.bufferData(gl.ARRAY_BUFFER, vertexColors(this.engine.faceColors()), gl.DYNAMIC_DRAW);
    this.draw();
  }

  /** Draws on the next animation frame (once however many asks). */
  draw(): void {
    if (this.frameQueued) return;
    this.frameQueued = true;
    const raf = this.doc.defaultView?.requestAnimationFrame.bind(this.doc.defaultView);
    if (!raf) {
      this.frameQueued = false;
      return;
    }
    raf(() => {
      this.frameQueued = false;
      this.render();
    });
  }

  private render(): void {
    const gl = this.gl;
    const b = this.buffers;
    if (!gl || !b || !this.program) return;
    const dpr = this.doc.defaultView?.devicePixelRatio ?? 1;
    const r = this.canvas.getBoundingClientRect();
    const w = Math.max(1, Math.round(r.width * dpr));
    const h = Math.max(1, Math.round(r.height * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    gl.useProgram(this.program);
    const attr = (name: string, buf: WebGLBuffer): void => {
      const loc = gl.getAttribLocation(this.program as WebGLProgram, name);
      if (loc < 0) return;
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 3, gl.FLOAT, false, 0, 0);
    };
    attr('aPos', b.pos);
    attr('aNormal', b.normal);
    attr('aColor', b.color);
    gl.uniformMatrix4fv(
      gl.getUniformLocation(this.program, 'uViewProj'),
      false,
      viewProj(this.orbit, w / h, this.cfg.camera.fovDeg),
    );
    const { right, up, forward } = basisOf(this.orbit);
    const light = norm(
      ([0, 1, 2] as const).map((k) => -forward[k] + 0.5 * up[k] + 0.3 * right[k]) as V3,
    );
    gl.uniform3fv(gl.getUniformLocation(this.program, 'uLight'), light);
    gl.drawArrays(gl.TRIANGLES, 0, this.count);
    this.placeRing();
  }
}
