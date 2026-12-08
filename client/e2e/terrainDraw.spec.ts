// Terrain and the whole-world view (ARCHITECTURE.md §6.6) in local mode: the chunks and the LOD
// sections are drawn, and the F3 memory report counts what holds them.
import { expect, test, type Page } from '@playwright/test';

interface Stats {
  calls: number;
  triangles: number;
}

async function frame(page: Page): Promise<{ stats: Stats; lodDrawn: number; chunks: number }> {
  return page.evaluate(`(() => {
    const d = globalThis.__dwell;
    const lod = d?.state()?.lod;
    return {
      stats: d?.renderStats(),
      lodDrawn: lod ? lod.drawn.reduce((a, b) => a + b, 0) : 0,
      chunks: lod?.chunkSections ?? 0,
    };
  })()`);
}

test('terrain and LOD drawn, and the memory they hold reported', async ({ page }) => {
  test.setTimeout(240_000);
  await page.goto('./?local=1&world=terrain');
  // The streamed chunks and LOD sections beyond them. On CI's software renderer this took 1.2 min
  // at 0.26.x; the cliffs (the default terrain since 0.35.0) made generation ~4x slower (245
  // chunks natively: 121 -> 476 ms), so it is given 3 min.
  // What the page held at each check, printed if it never gets there (CI-only since 0.71.32,
  // WORK_QUEUE: no screenshots or traces come back from CI).
  let last = '';
  try {
    await expect
      .poll(
        async () => {
          const f = await frame(page);
          last = await page.evaluate<string>(`JSON.stringify((() => {
          const d = globalThis.__dwell; const st = d?.state?.();
          return {
            stages: (globalThis.__dwellStages?.() ?? []).filter((x) => x.endedMs == null).map((x) => x.id),
            ready: st?.terrainReady, loading: st?.loading, terrain: st?.terrain,
            lod: st?.lod && { drawn: st.lod.drawn, generating: st.lod.generating, meshing: st.lod.meshing,
              waiting: st.lod.waitingInView, wanted: st.lod.wanted, built: st.lod.built },
            render: d?.renderStats?.(),
          };
        })())`);
          return f.chunks > 0 && f.lodDrawn > 20;
        },
        { timeout: 180_000 },
      )
      .toBe(true);
  } catch (e) {
    throw new Error(`never drawn; the page last held ${last}`, { cause: e });
  }
  const { stats } = await frame(page);
  expect(stats.triangles).toBeGreaterThan(0);
  // A draw per chunk and section (no batching, ADR 0028).
  expect(stats.calls).toBeGreaterThan(20);
  // The memory report (F3): the local world's server core, the client's, the workers', the GPU.
  const memory = await page.evaluate<{
    coreBytes: number;
    serverBytes: number | null;
    worldgenBytes: number[];
    meshBytes: number;
    screenBytes: number;
  } | null>('globalThis.__dwell?.memory()');
  expect(memory?.coreBytes).toBeGreaterThan(0);
  expect(memory?.serverBytes).toBeGreaterThan(0);
  expect(memory?.worldgenBytes.length).toBeGreaterThan(0);
  expect(memory?.worldgenBytes.every((b) => b > 0)).toBe(true);
  expect(memory?.meshBytes).toBeGreaterThan(0);
  expect(memory?.screenBytes).toBeGreaterThan(0);
});
