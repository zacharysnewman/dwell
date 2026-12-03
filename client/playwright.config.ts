// End-to-end tests (Phase 1 exit criteria): a real native server and the built client in Chromium.
// Prerequisites: `npm run build:wasm && npm run build` here, `cargo build --release -p dwell-server`
// (or DWELL_SERVER_BIN pointing at a dwell-server), and `npm ci` in services/master (the local
// master for friend worlds). WebGPU: headless Chromium's software adapter loses its device when a
// canvas presents, so the browser runs headed (under Xvfb on CI: `xvfb-run npx playwright test`).
import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  // The launcher's tests have their own config and site (playwright.site.config.ts).
  testIgnore: 'launcher.spec.ts',
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  // On CI's software renderer the page can draw nothing for seconds after a join (BUGS.md #49), so a
  // test can fail by timing alone; retried twice there, it fails only when it fails every time
  // (Playwright reports a pass on retry as flaky).
  retries: process.env.CI ? 2 : 0,
  // Tests that fail only under CI's software renderer, by timing (docs/RISKS.md §3, "Known CI failures";
  // owner, 2026-11-23: "skip or not run tests that are flaky in CI only, but still run locally as
  // needed"): their titles end in `@gpu`; CI leaves them out, a local run (on the GPU) has them.
  grepInvert: process.env.CI ? /@gpu/ : undefined,
  reporter: [['list']],
  globalSetup: './e2e/global-setup.ts',
  webServer: {
    command: 'npx vite preview --port 4173 --strictPort',
    url: 'http://localhost:4173/dwell/',
    reuseExistingServer: !process.env.CI,
  },
  use: {
    baseURL: 'http://localhost:4173/dwell/',
    // No clouds: on the software adapter their per-pixel noise slows every frame (to about one a
    // second with two players), and the suite's timings assume the frame rate it had without them.
    // The clouds have their own checks (render tests, the bench's screenshots).
    // No loading screen on joining (ARCHITECTURE.md §6.3): the suite waits for the terrain itself
    // (`terrainReady`), and on the software adapter the near ring takes far longer to mesh than a
    // test needs; `join.spec.ts` turns it back on for its own check.
    storageState: {
      cookies: [],
      origins: [
        {
          origin: 'http://localhost:4173',
          localStorage: [
            { name: 'dwell.clouds', value: '"off"' },
            { name: 'dwell.loading', value: '"off"' },
            // No music (docs/AUDIO.md §6a): no streaming, decoding or audio noise in the suite.
            { name: 'dwell.music', value: '"off"' },
          ],
        },
      ],
    },
    // Headed: see above. The software adapter (SwiftShader's Vulkan) draws WebGPU without a GPU.
    headless: false,
    launchOptions: {
      // Local sandboxes may provide a preinstalled Chromium; CI uses `playwright install`.
      ...(process.env.DWELL_CHROMIUM ? { executablePath: process.env.DWELL_CHROMIUM } : {}),
      // Two players run side by side: keep background pages' timers and frames running.
      args: [
        '--enable-unsafe-swiftshader',
        '--enable-unsafe-webgpu',
        '--enable-features=Vulkan',
        '--use-vulkan=swiftshader',
        '--use-webgpu-adapter=swiftshader',
        '--disable-background-timer-throttling',
        '--disable-renderer-backgrounding',
        '--disable-backgrounding-occluded-windows',
        // Friend worlds (Phase 5c): two contexts on one machine connect by their real host
        // addresses, not mDNS names that the runner may not resolve.
        '--disable-features=WebRtcHideLocalIpsWithMdns',
        // The suite only talks to local servers: never through a proxy from the environment (one
        // can't carry WebTransport to a LAN address, Phase 5d).
        '--no-proxy-server',
      ],
    },
  },
});
