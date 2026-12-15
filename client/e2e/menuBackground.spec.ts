// The main menu's background and Settings from the main menu (ui/menuBackground.ts, ui/menuPage.ts):
// the panorama of the chosen spot turns behind the menu (held still with reduced motion); the
// Settings button opens every pane, the world-only ones listed with a note; choosing another
// background in Settings shows it and keeps it after a reload.
import { expect, test, type Page } from '@playwright/test';
import { openMenuPage } from './menuNav';

const SHOTS = process.env.DWELL_MENU_SHOTS;

async function strip(page: Page): Promise<{ name: string; image: string; duration: string }> {
  const panorama = page.locator('.mm-panorama.loaded');
  await expect(panorama).toBeVisible({ timeout: 15_000 });
  return page.evaluate(() => {
    const p = document.querySelector<HTMLElement>('.mm-panorama');
    // The layer shown (0.50.44: two layers, the random choice fading between them).
    const s = document.querySelector<HTMLElement>('.mm-pano-layer.shown .mm-pano-strip');
    if (!p || !s) throw new Error('no panorama');
    return {
      name: p.dataset.background ?? '',
      image: s.style.backgroundImage,
      duration: getComputedStyle(s).animationName,
    };
  });
}

test('main menu: a turning panorama, and every setting from the Settings button', async ({
  page,
}) => {
  await page.goto('./');
  const shown = await strip(page);
  // Random by default (0.50.44): one of the views, its own image.
  expect(['beach-peaks', 'river-bank', 'lake-shore']).toContain(shown.name);
  expect(shown.image).toMatch(new RegExp(`${shown.name}.*\\.webp`));
  expect(shown.duration).toBe('mm-pano-turn');
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/desktop-${shown.name}.png` });

  await openMenuPage(page, 'home');
  // Settings and Versions are the home's block buttons, not links (owner, 2026-11-11), the same width,
  // side by side under the big actions and as wide as them.
  for (const id of ['#menu-settings', '#home-versions']) {
    await expect(page.locator(id)).toHaveClass(/\bmm-action\b/);
  }
  const box = async (id: string) => {
    const b = await page.locator(id).boundingBox();
    if (!b) throw new Error(`${id} has no box`);
    return b;
  };
  const [s, v, a] = await Promise.all(
    ['#menu-settings', '#home-versions', '#home-worlds'].map(box),
  );
  expect(Math.abs(s.y - v.y)).toBeLessThan(2);
  expect(Math.abs(s.width - v.width)).toBeLessThan(2);
  expect(Math.abs(s.x - a.x)).toBeLessThan(2);
  expect(Math.abs(v.x + v.width - (a.x + a.width))).toBeLessThan(2);
  await page.locator('#menu-settings').click();
  const menu = page.locator('#settings-menu');
  await expect(menu).toBeVisible();
  await expect(menu.locator('.gm-title')).toHaveText('Settings');
  await expect(menu.locator('.gm-tab')).toHaveText([
    'Character',
    'Graphics',
    'Sound',
    'Gameplay',
    'On screen',
    'Controller',
    'Controls',
    'Structures',
    'Debug',
    'Host',
  ]);
  for (const page_ of ['structures', 'debug', 'host']) {
    await expect(menu.locator(`.gm-tab[data-page="${page_}"]`)).toHaveClass(/gm-tab-off/);
  }
  await menu.locator('.gm-tab[data-page="host"]').click();
  await expect(menu.locator('.gm-page[data-page="host"]')).toContainText('Open one of your worlds');
  // The Character pane works here too, with no world (docs/CHARACTERS.md §9.4): the preview, its
  // seven colours, and a colour picked from the palette kept on this device.
  await menu.locator('#menu-character').click();
  await expect(menu.locator('#character-pane-canvas')).toBeVisible();
  await expect(menu.locator('.cpane-slot')).toHaveCount(7);
  await expect(menu.locator('.cpane-status')).toBeHidden();
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/desktop-character.png` });
  await menu.locator('.cpane-slot.on').click();
  await menu.locator('.cpane-swatch').nth(3).click();
  expect(await page.evaluate(() => localStorage.getItem('dwell.look'))).toMatch(/"slots"/);
  await menu.locator('.gm-tab[data-page="screen"]').click();
  const choices = menu.locator('.settings-choices[aria-label="Menu background"] button');
  await expect(choices).toHaveText(['Random', 'Beach and peaks', 'River valley', 'Lake shore']);
  await choices.filter({ hasText: 'Lake shore' }).click();
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  // Settings is the menu's page (menu M3): Esc goes Back to the home, to the link that opened it.
  await expect(page.locator('#main-menu')).toHaveAttribute('data-view', 'home');
  await expect(page.locator('#menu-settings')).toBeFocused();
  await expect.poll(async () => (await strip(page)).name).toBe('lake-shore');

  await page.reload();
  expect((await strip(page)).name).toBe('lake-shore');
});

test('main menu: the panorama holds still with reduced motion', async ({ browser }) => {
  const context = await browser.newContext({ reducedMotion: 'reduce' });
  const page = await context.newPage();
  await page.goto('./');
  expect((await strip(page)).duration).toBe('none');
  await context.close();
});

test('main menu backgrounds: screenshots of each', async ({ browser }) => {
  test.skip(!SHOTS, 'DWELL_MENU_SHOTS names a directory for the screenshots');
  test.setTimeout(90_000);
  for (const name of ['beach-peaks', 'river-bank', 'lake-shore']) {
    for (const [kind, options] of [
      ['desktop', { viewport: { width: 1440, height: 900 } }],
      [
        'phone',
        {
          viewport: { width: 390, height: 844 },
          deviceScaleFactor: 3,
          isMobile: true,
          hasTouch: true,
        },
      ],
    ] as const) {
      const context = await browser.newContext(options);
      await context.addInitScript((n) => {
        localStorage.setItem('dwell.menu', JSON.stringify({ background: n }));
      }, name);
      const page = await context.newPage();
      await page.goto('./');
      expect((await strip(page)).name).toBe(name);
      await page.waitForTimeout(1000);
      await page.screenshot({ path: `${SHOTS ?? ''}/${kind}-${name}.png` });
      await context.close();
    }
  }
});
