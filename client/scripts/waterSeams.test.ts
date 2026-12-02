import { describe, expect, it } from 'vitest';
import { type Report, rasterize, reportsIn, summary } from './waterSeams.ts';

const report = (spots: Report['spots']): Report => ({
  side: 10,
  sideApart: spots.filter((s) => s.kind === 'side').length,
  stacked: 4,
  stackedApart: spots.filter((s) => s.kind === 'stacked').length,
  holes: spots.filter((s) => s.kind === 'hole').length,
  worstM: Math.max(0, ...spots.map((s) => s.gap)),
  apartInTime: 0,
  spots,
});

describe('the water seam check', () => {
  it('finds the reports in a file and sums them up', () => {
    const r = report([{ kind: 'side', at: [3, 4], y: 1, gap: 0.5, chunks: [], apartMs: 0 }]);
    const found = reportsIn({ scene: 'x', atS: 12, heightfield: r, meshed: report([]) });
    expect(found.map(([k]) => k)).toEqual(['heightfield', 'meshed']);
    expect(summary('heightfield', r)).toContain('side 10 apart 1');
  });

  it('draws one panel a report with each spot in its colour', () => {
    const a = report([{ kind: 'side', at: [10, 10], y: 1, gap: 1, chunks: [], apartMs: 0 }]);
    const b = report([{ kind: 'hole', at: [10, 10], y: 1, gap: 0, chunks: [], apartMs: 0 }]);
    const { width, height, rgb } = rasterize([a, b], 2, [0, 0, 20, 20]);
    expect([width, height]).toEqual([2 * 40 + 8, 40]);
    const at = (x: number, y: number): number[] => [
      ...rgb.slice((y * width + x) * 3, (y * width + x) * 3 + 3),
    ];
    expect(at(21, 21)).toEqual([230, 40, 40]);
    expect(at(48 + 21, 21)).toEqual([240, 210, 40]);
  });
});
