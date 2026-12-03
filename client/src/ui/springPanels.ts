// The springs' panels (owner, 2026-12-03: "When within 10m of a water source block can you render
// an interactable overlay (up/down arrows, with a number representing water output)"; creative only):
// over each scene spring or sink within reach, an up arrow, its rate and a down arrow, placed on the
// screen from the client's projected points (`Client.springPanels`, dwell-client springs.rs); the
// arrow under the crosshair is lit, and Use on it turns the spring up or down (the client sends it).

/** One panel as the client gives it (`springPanels` JSON). */
export interface SpringPanel {
  index: number;
  sink: boolean;
  /** m³/s; null: a sink draining everything. */
  rate: number | null;
  aimed: 'up' | 'down' | null;
  /** On screen: [ndcX, ndcY, depth]. */
  up: [number, number, number];
  number: [number, number, number];
  down: [number, number, number];
}

/** The number a panel shows: a spring's pour, a sink's drain (m³/s), "all" for a sink unlimited. */
export function springLabel(p: Pick<SpringPanel, 'sink' | 'rate'>): string {
  if (p.rate === null) return 'drain: all';
  const r = p.rate >= 10 ? p.rate.toFixed(0) : p.rate >= 1 ? p.rate.toFixed(1) : p.rate.toFixed(3);
  return p.sink ? `drain ${r} m³/s` : `${r} m³/s`;
}

/** Screen pixels for an NDC point, or null behind the eye. */
export function onScreen(
  p: [number, number, number],
  w: number,
  h: number,
): [number, number] | null {
  const [x, y, depth] = p;
  if (!(depth > 0)) return null;
  return [((x + 1) / 2) * w, ((1 - y) / 2) * h];
}

export class SpringPanels {
  readonly element = document.createElement('div');
  private readonly panels = new Map<
    number,
    { root: HTMLDivElement; up: HTMLDivElement; label: HTMLDivElement; down: HTMLDivElement }
  >();

  constructor() {
    this.element.id = 'spring-panels';
    this.element.setAttribute('aria-hidden', 'true');
  }

  /** Each frame: the client's panels JSON ("[]" with none). */
  update(json: string): void {
    let list: SpringPanel[] = [];
    try {
      list = JSON.parse(json) as SpringPanel[];
    } catch {
      list = [];
    }
    const w = innerWidth;
    const h = innerHeight;
    const shown = new Set<number>();
    for (const p of list) {
      const up = onScreen(p.up, w, h);
      const mid = onScreen(p.number, w, h);
      const down = onScreen(p.down, w, h);
      if (!up || !mid || !down) continue;
      shown.add(p.index);
      const el = this.panel(p.index);
      el.up.style.transform = `translate(${up[0].toFixed(1)}px, ${up[1].toFixed(1)}px)`;
      el.label.style.transform = `translate(${mid[0].toFixed(1)}px, ${mid[1].toFixed(1)}px)`;
      el.down.style.transform = `translate(${down[0].toFixed(1)}px, ${down[1].toFixed(1)}px)`;
      el.label.textContent = springLabel(p);
      el.root.classList.toggle('sink', p.sink);
      el.up.classList.toggle('aimed', p.aimed === 'up');
      el.down.classList.toggle('aimed', p.aimed === 'down');
    }
    for (const [i, el] of this.panels) {
      if (!shown.has(i)) {
        el.root.remove();
        this.panels.delete(i);
      }
    }
  }

  private panel(index: number) {
    const have = this.panels.get(index);
    if (have) return have;
    const part = (cls: string, text: string): HTMLDivElement => {
      const d = document.createElement('div');
      d.className = cls;
      d.textContent = text;
      return d;
    };
    const root = document.createElement('div');
    root.className = 'spring-panel';
    const made = {
      root,
      up: part('spring-arrow', '▲'),
      label: part('spring-rate', ''),
      down: part('spring-arrow', '▼'),
    };
    root.append(made.up, made.label, made.down);
    this.element.append(root);
    this.panels.set(index, made);
    return made;
  }
}
