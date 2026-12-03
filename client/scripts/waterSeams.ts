// The water seam check's runner and map (docs/DEV_TOOLS.md "Water seams"; owner, 2026-12-01:
// "Can you create tooling to help you validate and resolve the issues?").
//
//   npm run water-seams -- [--scene dam_playground_64] [--at 12] [--out DIR]   native: one moment
//   npm run water-seams -- --page [--heightfield] [--at 4,8,12] [--scene …]   the page: the dam
//                                  break played in Chrome on the GPU, a report at each second
//   npm run water-seams -- --report page.json [--out DIR]                      a saved report
//
// The native check runs a scene to a moment and builds every chunk's water both ways from it
// (crates/dwell-sim/tests/water_seams.rs): what it finds is the rules'. A page's report
// (`__dwell.waterSeams('report')`) compares what the page drew, each chunk from its own moment:
// what it finds beyond the native one is the timing's. Each prints its counts and draws a map
// (PNG, one panel a surface): side slots red, stacked slots magenta, holes yellow, chunk lines grey.

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export interface Spot {
  kind: 'side' | 'stacked' | 'hole';
  at: [number, number];
  y: number;
  gap: number;
  chunks: number[][];
  apartMs: number;
}

export interface Report {
  side: number;
  sideApart: number;
  stacked: number;
  stackedApart: number;
  holes: number;
  worstM: number;
  apartInTime: number;
  spots: Spot[];
}

/** The reports in a file: every top-level value with spots, by its key. */
export function reportsIn(json: unknown): [string, Report][] {
  if (typeof json !== 'object' || json === null) throw new Error('a report is a JSON object');
  return Object.entries(json as Record<string, unknown>).filter(
    (e): e is [string, Report] =>
      typeof e[1] === 'object' && e[1] !== null && Array.isArray((e[1] as Report).spots),
  );
}

/** One line of counts. */
export function summary(name: string, r: Report): string {
  return (
    `${name}: side ${String(r.side)} apart ${String(r.sideApart)}, stacked ${String(r.stacked)} ` +
    `apart ${String(r.stackedApart)}, holes ${String(r.holes)}, worst ${r.worstM.toFixed(2)} m, ` +
    `apart in time ${String(r.apartInTime)}`
  );
}

const COLOURS: Record<Spot['kind'], [number, number, number]> = {
  side: [230, 40, 40],
  stacked: [220, 40, 220],
  hole: [240, 210, 40],
};

/** The map: one panel a report side by side, `scale` pixels a cell, over the spots' extent (or
 * `bounds`, [x0, z0, x1, z1] cells); rgb24, rows of x. */
export function rasterize(
  reports: Report[],
  scale = 4,
  bounds?: [number, number, number, number],
): { width: number; height: number; rgb: Uint8Array } {
  const all = reports.flatMap((r) => r.spots);
  const [x0, z0, x1, z1] =
    bounds ??
    ([
      Math.min(...all.map((s) => s.at[0])) - 8,
      Math.min(...all.map((s) => s.at[1])) - 8,
      Math.max(...all.map((s) => s.at[0])) + 8,
      Math.max(...all.map((s) => s.at[1])) + 8,
    ].map((v, i) => (all.length === 0 ? [0, 0, 32, 32][i] : v)) as [
      number,
      number,
      number,
      number,
    ]);
  const pw = (x1 - x0) * scale;
  const ph = (z1 - z0) * scale;
  const gutter = 8;
  const width = Math.max(1, reports.length * pw + (reports.length - 1) * gutter);
  const height = Math.max(1, ph);
  const rgb = new Uint8Array(width * height * 3).fill(24);
  const put = (x: number, y: number, c: [number, number, number]): void => {
    if (x < 0 || y < 0 || x >= width || y >= height) return;
    rgb.set(c, (y * width + x) * 3);
  };
  reports.forEach((r, k) => {
    const left = k * (pw + gutter);
    for (let y = 0; y < ph; y++) {
      for (let x = 0; x < pw; x++) {
        const cx = x0 + Math.floor(x / scale);
        const cz = z0 + Math.floor(y / scale);
        const line = (cx % 32 === 0 && x % scale === 0) || (cz % 32 === 0 && y % scale === 0);
        put(left + x, y, line ? [70, 70, 70] : [36, 44, 60]);
      }
    }
    for (const s of r.spots) {
      const px = left + (s.at[0] - x0) * scale;
      const py = (s.at[1] - z0) * scale;
      for (let dy = -1; dy <= scale; dy++) {
        for (let dx = -1; dx <= scale; dx++) {
          if (px + dx >= left && px + dx < left + pw) put(px + dx, py + dy, COLOURS[s.kind]);
        }
      }
    }
  });
  return { width, height, rgb };
}

function drawMap(reports: [string, Report][], png: string): void {
  const { width, height, rgb } = rasterize(reports.map(([, r]) => r));
  const raw = `${png}.rgb`;
  writeFileSync(raw, rgb);
  execFileSync('ffmpeg', [
    '-loglevel',
    'error',
    '-y',
    '-f',
    'rawvideo',
    '-pix_fmt',
    'rgb24',
    '-s',
    `${String(width)}x${String(height)}`,
    '-i',
    raw,
    png,
  ]);
  console.log(`map (${reports.map(([n]) => n).join(' | ')}): ${png}`);
}

/** The page run: the warm preview (`npm run bench:warm`, :4174) opened on a fresh flat world, the
 * scene built and settled, the camera over the dam, recording started, the scene's first event
 * run, and a report saved at each of `at` seconds after it. */
async function pageRun(
  scene: string,
  at: number[],
  heightfield: boolean,
  out: string,
): Promise<string[]> {
  execFileSync('npm', ['run', 'bench:warm'], {
    cwd: join(import.meta.dirname, '..'),
    stdio: 'inherit',
  });
  const { chromium } = await import('playwright');
  const browser = await chromium.launch({
    headless: false,
    channel: 'chrome',
    args: [
      '--enable-unsafe-webgpu',
      '--disable-renderer-backgrounding',
      '--disable-backgrounding-occluded-windows',
      '--disable-background-timer-throttling',
      '--no-proxy-server',
      '--mute-audio',
    ],
  });
  const files: string[] = [];
  try {
    const page = await (
      await browser.newContext({ viewport: { width: 540, height: 960 } })
    ).newPage();
    await page.addInitScript(() => {
      localStorage.setItem('dwell.music', '"off"');
      localStorage.setItem('dwell.clouds', '"off"');
    });
    const url = `http://localhost:4174/dwell/?world=flat&fresh=1&seed=0&at=360,578,290${heightfield ? '&heightfield=1' : ''}`;
    await page.goto(url);
    await page.waitForFunction(
      () => (globalThis as { __dwell?: { scene?: unknown } }).__dwell?.scene,
      null,
      { timeout: 120_000 },
    );
    const text = readFileSync(
      join(import.meta.dirname, '..', '..', 'shared', 'theater', 'scenes', `${scene}.json`),
      'utf8',
    );
    type Dwell = {
      scene(op: string, t?: string): Promise<string>;
      waterSeams(op: string): string;
      theater(op: string, a: unknown): unknown;
    };
    await page.waitForTimeout(5000);
    await page.evaluate(async (t) => {
      await (globalThis as unknown as { __dwell: Dwell }).__dwell.scene('build', t);
    }, text);
    for (let i = 0; i < 90; i++) {
      const st = JSON.parse(
        await page.evaluate(() =>
          (globalThis as unknown as { __dwell: Dwell }).__dwell.scene('status'),
        ),
      ) as { awake: number };
      if (st.awake === 0) break;
      await page.waitForTimeout(1000);
    }
    await page.evaluate(() => {
      const d = (globalThis as unknown as { __dwell: Dwell }).__dwell;
      d.theater('hud', { shown: false });
      d.theater('play', {
        path: {
          formatVersion: 1,
          keyframes: [
            { t: 0, position: [345, 556, 300], target: [312, 540, 268], fov: 60, timeOfDay: 0.5 },
            { t: 1000 },
          ],
          segments: [{ move: 'cut' }],
        },
      });
      d.waterSeams('start');
    });
    await page.waitForTimeout(10_000);
    await page.evaluate(async () => {
      await (globalThis as unknown as { __dwell: Dwell }).__dwell.scene('event', '0');
    });
    const t0 = Date.now();
    for (const s of at) {
      await page.waitForTimeout(Math.max(0, t0 + s * 1000 - Date.now()));
      const json = await page.evaluate(() =>
        (globalThis as unknown as { __dwell: Dwell }).__dwell.waterSeams('report'),
      );
      const file = join(out, `page-${heightfield ? 'heightfield' : 'meshed'}-${String(s)}s.json`);
      writeFileSync(file, json);
      await page.screenshot({ path: file.replace(/\.json$/, '-shot.png') });
      files.push(file);
    }
  } finally {
    await browser.close();
    execFileSync('npm', ['run', 'bench:warm', '--', '--stop'], {
      cwd: join(import.meta.dirname, '..'),
      stdio: 'ignore',
    });
  }
  return files;
}

async function main(argv: string[]): Promise<void> {
  const arg = (name: string): string | undefined => {
    const i = argv.indexOf(`--${name}`);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const out = arg('out') ?? join(tmpdir(), 'dwell-water-seams');
  mkdirSync(out, { recursive: true });
  if (argv.includes('--page')) {
    const at = (arg('at') ?? '4,8,12').split(',').map(Number);
    const files = await pageRun(
      arg('scene') ?? 'dam_playground_64',
      at,
      argv.includes('--heightfield'),
      out,
    );
    for (const file of files) {
      console.log(file);
      const json = JSON.parse(readFileSync(file, 'utf8')) as { falls?: unknown };
      const reports = reportsIn(json);
      for (const [name, r] of reports) console.log(summary(name, r));
      if (json.falls !== undefined) console.log(`falls: ${JSON.stringify(json.falls)}`);
      drawMap(reports, file.replace(/\.json$/, '') + '.png');
    }
    return;
  }
  let file = arg('report');
  if (!file) {
    const scene = arg('scene') ?? 'dam_playground_64';
    const at = arg('at') ?? '12';
    file = join(out, `${scene}-${at}s.json`);
    execFileSync(
      'cargo',
      [
        'test',
        '--release',
        '-p',
        'dwell-sim',
        '--test',
        'water_seams',
        '--',
        '--ignored',
        '--nocapture',
      ],
      {
        cwd: join(import.meta.dirname, '..', '..'),
        stdio: ['ignore', 'inherit', 'inherit'],
        env: { ...process.env, DWELL_SCENE: scene, DWELL_AT_S: at, DWELL_OUT: file },
      },
    );
  }
  const reports = reportsIn(JSON.parse(readFileSync(file, 'utf8')) as unknown);
  for (const [name, r] of reports) console.log(summary(name, r));
  drawMap(reports, file.replace(/\.json$/, '') + '.png');
}

if (import.meta.url === `file://${process.argv[1]}`) await main(process.argv.slice(2));
