// The launcher (RELEASES.md §5): `https://dropkickarcade.com/dwell/`, the one page that is not
// versioned. A plain visit shows the main menu (src/ui/menuPage.ts), so the menu is the same
// whichever build plays; an address with a route (a world, a game, a build) is sent to the build
// it needs, keeping the query. Everything else is an error page that offers the latest version.
import '../../src/style.css';
import './style.css';
import { buildInfo } from '../../src/buildInfo';
import { WorldIndex } from '../../src/local/worldIndex';
import { withRoute } from '../../src/ui/launch';
import { LAUNCH_AT_KEY } from '../../src/ui/loadingStages';
import { changesView } from '../../src/ui/changesView';
import { showMenu, type PingServer } from '../../src/ui/menuPage';
import type { PaneDeps } from '../../src/ui/characterPane';
import { isBuildOf, parseManifest, type BuildEntry, type Manifest } from './manifest';
import {
  canRegenerate,
  choose,
  forwardedSearch,
  isPlainVisit,
  latestBuild,
  listBuilds,
  parseWorldIndex,
  RELEASES_URL,
  VERSIONS_PARAM,
  type Channel,
} from './select';

// The player's dev-builds choice, kept by the version page below.
const CHANNEL_KEY = 'dwell.channel';
const WORLDS_KEY = 'dwell.worlds';

const status = document.getElementById('launcher-status');
const actions = document.getElementById('launcher-actions');

/** Local storage, or null where it is blocked. */
function storage(): Storage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

/** The channel the player chose on the version page; stable unless they chose dev. */
function channel(): Channel {
  return storage()?.getItem(CHANNEL_KEY) === 'dev' ? 'dev' : 'stable';
}

/** The app version that last played a local world (the menu's index, `dwell.worlds`). */
function worldVersion(id: string): string | null {
  try {
    const raw: unknown = JSON.parse(storage()?.getItem(WORLDS_KEY) ?? '[]');
    if (!Array.isArray(raw)) return null;
    for (const entry of raw as unknown[]) {
      if (typeof entry !== 'object' || entry === null) continue;
      const record = entry as { id?: unknown; appVersion?: unknown };
      if (record.id === id) return typeof record.appVersion === 'string' ? record.appVersion : null;
    }
  } catch {
    // damaged index: no version known, the build explains
  }
  return null;
}

function show(message: string, buttons: { label: string; run: () => void }[] = []): void {
  if (status) status.textContent = message;
  if (!actions) return;
  actions.replaceChildren();
  for (const b of buttons) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = b.label;
    button.addEventListener('click', b.run);
    actions.append(button);
  }
}

function buildUrl(version: string): URL {
  return new URL(`v/${encodeURIComponent(version)}/`, new URL('./', location.href));
}

async function manifestOf(): Promise<Manifest | null> {
  try {
    const response = await fetch(new URL('versions.json', new URL('./', location.href)), {
      cache: 'no-cache',
    });
    return response.ok ? parseManifest(await response.json()) : null;
  } catch {
    return null;
  }
}

/**
 * Whether a version's directory is there: its `build.json` loads and names that version (a host
 * may answer a missing path with a page of its own, so a good status is not enough).
 */
async function published(version: string): Promise<boolean> {
  try {
    const response = await fetch(new URL('build.json', buildUrl(version)), { cache: 'no-cache' });
    if (!response.ok) return false;
    return isBuildOf(await response.json(), version);
  } catch {
    return false;
  }
}

function openLatest(manifest: Manifest): void {
  const latest = latestBuild(manifest, channel());
  if (latest) location.replace(buildUrl(latest.version));
}

/**
 * The version page (RELEASES.md §5, Phase 6b): every published build, to open one for this visit.
 * Nothing is remembered, so Back to the menu still lands on the latest.
 */
function showVersions(manifest: Manifest): void {
  const root = document.getElementById('launcher');
  if (!root) return;
  const worlds = parseWorldIndex(storage()?.getItem(WORLDS_KEY) ?? null);
  const showDev = channel() === 'dev';
  const rows = listBuilds(manifest, showDev, worlds);
  if (status) status.textContent = 'Choose a version to play. Worlds stay with their version line.';
  actions?.replaceChildren();

  const toggle = document.createElement('input');
  toggle.type = 'checkbox';
  toggle.id = 'use-dev-builds';
  toggle.checked = showDev;
  toggle.addEventListener('change', () => {
    try {
      storage()?.setItem(CHANNEL_KEY, toggle.checked ? 'dev' : 'stable');
    } catch {
      // storage blocked: the choice isn't kept
    }
    showVersions(manifest);
  });
  const label = document.createElement('label');
  label.id = 'dev-toggle';
  label.append(
    toggle,
    ' Show dev builds (unfinished; a world made in one stays in that exact build)',
  );

  const list = document.createElement('ul');
  list.id = 'version-list';
  for (const row of rows) {
    const item = document.createElement('li');
    item.className = 'version-row';
    item.dataset.version = row.version;
    const head = document.createElement('div');
    head.className = 'version-head';
    const name = document.createElement('strong');
    name.textContent = `Dwell ${row.version}`;
    const meta = document.createElement('span');
    meta.className = 'version-meta';
    meta.textContent = [
      row.recommended ? 'recommended' : row.channel,
      row.date.slice(0, 10),
      `line ${row.line}`,
    ].join(' · ');
    const open = document.createElement('button');
    open.type = 'button';
    open.className = 'version-open';
    open.textContent = 'Play';
    open.disabled = !row.openable;
    open.addEventListener('click', () => {
      void openBuild(manifest, row.version);
    });
    head.append(name, meta, open);
    const note = document.createElement('div'); // not <p>: keeps Safari's Reader off
    note.className = 'version-worlds';
    note.textContent = row.openable
      ? [
          row.worlds.length
            ? `Can open: ${row.worlds.join(', ')}`
            : 'Opens none of your worlds yet.',
          // An older line's worlds open after a warning (owner, 2026-11-06).
          ...(row.olderWorlds.length
            ? [`With a warning (older version): ${row.olderWorlds.join(', ')}`]
            : []),
        ].join(' · ')
      : 'Needs a newer launcher: reload the page.';
    const changes = changesView(row.changes);
    item.append(head, ...(changes ? [changes] : []), note);
    list.append(item);
  }
  // Older patches are retired from the site (RELEASES.md §4); each line's newest opens its worlds.
  const retired = document.createElement('div');
  retired.id = 'version-retired';
  const releases = document.createElement('a');
  releases.href = RELEASES_URL;
  releases.target = '_blank';
  releases.rel = 'noopener';
  releases.textContent = 'GitHub Releases';
  retired.append(
    'Older patches are retired from this list: the newest build of each line opens all of its worlds. Every release stays on ',
    releases,
    '.',
  );
  root.querySelector('#dev-toggle')?.remove();
  root.querySelector('#version-list')?.remove();
  root.querySelector('#version-retired')?.remove();
  root.append(label, list, retired);
}

/** Opens a build from the version page, checking first that it is there. */
async function openBuild(manifest: Manifest, version: string): Promise<void> {
  if (await published(version)) {
    // The launcher's menu, pinned to that build for this visit.
    location.assign(
      `${new URL('./', location.href).pathname}?version=${encodeURIComponent(version)}`,
    );
    return;
  }
  show(`Dwell ${version} couldn't be loaded. It may have been removed.`, [
    {
      label: 'Back to the list',
      run: () => {
        showVersions(manifest);
      },
    },
  ]);
}

/**
 * The main menu, the launcher's (a plain visit): every choice comes back here as a route. `pinned`:
 * a build chosen on the version page (`?version=`, this visit only), which the choices keep.
 */
function menu(manifest: Manifest, pinned?: BuildEntry): void {
  const latest = pinned ?? latestBuild(manifest, channel());
  document.getElementById('launcher')?.remove();
  const base = new URL('./', location.href);
  const index = new WorldIndex(storage());
  showMenu({
    go: (route) => {
      location.assign(`${base.pathname}${withRoute(location.search, route)}`);
    },
    ...(new URLSearchParams(location.search).get('say')
      ? { message: new URLSearchParams(location.search).get('say') ?? '' }
      : {}),
    version: latest?.version ?? '?',
    channel: latest?.channel ?? 'stable',
    protocol: latest?.protocolVersion ?? 0,
    detail: `Launcher ${buildInfo.sha.slice(0, 7)}, ${buildInfo.time.slice(0, 10)}.`,
    versionsHref: `${base.pathname}?versions`,
    noticesHref: latest ? new URL('THIRD_PARTY_NOTICES.txt', buildUrl(latest.version)).href : '#',
    // The latest build's networking pings servers (its tools.js); none before it had one.
    ...(latest
      ? {
          ping: async () =>
            (
              (await import(
                /* @vite-ignore */ new URL('tools.js', buildUrl(latest.version)).href
              )) as { ping: PingServer }
            ).ping,
        }
      : {}),
    // The Character pane's engine from the same build's tools.js (older builds have none).
    ...(latest
      ? {
          paneDeps: async () => {
            const tools = (await import(
              /* @vite-ignore */ new URL('tools.js', buildUrl(latest.version)).href
            )) as { paneDeps?: () => Promise<PaneDeps> };
            if (!tools.paneDeps) throw new Error(`Dwell ${latest.version} has no Character pane`);
            return tools.paneDeps();
          },
        }
      : {}),
    canRegenerate: (world) => canRegenerate(manifest, index.get(world.id)?.appVersion ?? null),
  });
}

async function run(): Promise<void> {
  const manifest = await manifestOf();
  if (!manifest) {
    show("Dwell couldn't load its list of versions. Check your connection and try again.", [
      {
        label: 'Try again',
        run: () => {
          location.reload();
        },
      },
    ]);
    return;
  }
  if (new URLSearchParams(location.search).has(VERSIONS_PARAM)) {
    showVersions(manifest);
    return;
  }
  // A build chosen on the version page, and nothing else asked: its menu.
  const params = new URLSearchParams(location.search);
  const pinned = params.get('version');
  if (pinned) {
    params.delete('version');
    const entry = manifest.versions.find((e) => e.version === pinned);
    if (entry && isPlainVisit(`?${params.toString()}`)) {
      menu(manifest, entry);
      return;
    }
  }
  const choice = choose(manifest, { search: location.search, worldVersion, channel: channel() });
  const latest = latestBuild(manifest, channel());
  const offerLatest = latest
    ? [
        {
          label: `Open Dwell ${latest.version}`,
          run: () => {
            openLatest(manifest);
          },
        },
      ]
    : [];
  if (choice.kind === 'error') {
    show(choice.message, offerLatest);
    return;
  }
  if (choice.why === 'latest' && isPlainVisit(location.search)) {
    menu(manifest);
    return;
  }
  if (!(await published(choice.version))) {
    show(`Dwell ${choice.version} couldn't be loaded. It may have been removed.`, [
      {
        label: 'Try again',
        run: () => {
          location.reload();
        },
      },
      ...offerLatest,
    ]);
    return;
  }
  const target = buildUrl(choice.version);
  // When this launcher opened, for the game page's 'page' stage (§6.3): its time is the start's too.
  try {
    sessionStorage.setItem(LAUNCH_AT_KEY, String(performance.timeOrigin));
  } catch {
    // no session storage: the page stage begins on the game page
  }
  location.replace(`${target.href}${forwardedSearch(location.search)}${location.hash}`);
}

void run();
