// What the page opens (ARCHITECTURE.md §2.1, Phase 5a): the main menu, or — from a link or a menu
// choice — straight into a game. The menu starts a game by navigating, so a reload continues the
// same world or server and Back returns to the menu.
import { LAUNCHER_PATH } from '../launcherPath';
import { parseInvite } from '../net/invite';
import { normalizeCode } from '../net/joinCode';
import { OVERRIDE_PARAMS } from './playAdvanced';

export type Launch =
  /** No world or server in the address: the main menu. */
  | { kind: 'menu' }
  /** An invite link (`?join=…&cert=…`). */
  | { kind: 'join' }
  /** A friend world's join code (`?code=KQ7XM4`, Phase 5c). */
  | { kind: 'code'; code: string }
  /** A world from the menu (`?play=<world id>`). */
  | { kind: 'play'; id: string }
  /**
   * A new world from the menu (`?new=1&name=…&seed=…&type=…&spawn=…`): created by the build that opens it,
   * which records its own generator and version (RELEASES.md §5: the launcher owns the menu).
   */
  | {
      kind: 'new';
      name: string;
      seed: string;
      type: string;
      spawn: string;
      mode: string;
      /** An offered world file's name (`&worldgen=`, ui/worldChoices.ts), or ''. */
      worldgen: string;
      /** A bigger world's size by name (`&size=2x`, BIG_MAP.md M2b), or '' (today's). */
      size: string;
      /** A Realistic world's Sky preset by name (`&sky=extreme`, REALISTIC_WORLD.md §8), or ''. */
      sky: string;
      /** The New world form's Rivers (`&rivers=dry`, SPRING_RIVERS.md §10), or '' (ready). */
      rivers: string;
    }
  /** A world regenerated from its seed by the build that opens it (`?regenerate=<world id>`). */
  | { kind: 'regenerate'; id: string }
  /** A local world by link (`?local=1`, `?world=`, `?seed=`): one per generator and seed. */
  | { kind: 'link' };

/** Parameters that choose what the page opens; every other one (debug flags) is kept. */
const ROUTE_PARAMS = [
  'join',
  'cert',
  'rtc',
  'ice',
  'code',
  'play',
  'local',
  'world',
  'seed',
  'spawn',
  'v',
  'new',
  'name',
  'type',
  'regenerate',
  // A test world's or an offered world file's worldgen (`?worldgen=`, the New world form's World).
  'worldgen',
  // A bigger world's size (`?size=2x`, BIG_MAP.md M2b: a link's world or the New world form's).
  'size',
  // A Realistic world's Sky preset (`&sky=extreme`, the New world form's Sky).
  'sky',
  // A new world's rivers start dry (`&rivers=dry`, the New world form's Rivers).
  'rivers',
  // A message for the menu (the launcher's): why it came up instead of a game.
  'say',
  // Play advanced's overrides (ui/playAdvanced.ts): one-off, so they never ride into the next route.
  ...OVERRIDE_PARAMS,
];
/**
 * What an invite link carries; `v` is the host's app version (RELEASES.md §5), which the launcher
 * reads to open a build on the host's compatibility line.
 */
const INVITE_PARAMS = ['join', 'cert', 'rtc', 'ice', 'v'];

export function launchOf(search: string): Launch {
  const params = new URLSearchParams(search);
  if (params.get('local') === '1') return { kind: 'link' };
  if (params.has('join')) return { kind: 'join' };
  const code = params.get('code');
  if (code !== null) {
    const normalized = normalizeCode(code);
    return normalized ? { kind: 'code', code: normalized } : { kind: 'menu' };
  }
  if (params.get('new') === '1') {
    return {
      kind: 'new',
      name: params.get('name') ?? '',
      seed: params.get('seed') ?? '',
      type: params.get('type') ?? '',
      spawn: params.get('spawn') ?? '',
      mode: params.get('mode') ?? '',
      worldgen: params.get('worldgen') ?? '',
      size: params.get('size') ?? '',
      sky: params.get('sky') ?? '',
      rivers: params.get('rivers') ?? '',
    };
  }
  const regenerate = params.get('regenerate');
  if (regenerate) return { kind: 'regenerate', id: regenerate };
  const play = params.get('play');
  if (play) return { kind: 'play', id: play };
  // A world link; the dev spawn, test-world and size links (`?spawn=portal`, `?worldgen=`,
  // `?size=2x`) alone open one too (seed 0).
  if (
    params.has('world') ||
    params.has('seed') ||
    params.has('spawn') ||
    params.has('worldgen') ||
    params.has('size')
  )
    return { kind: 'link' };
  return { kind: 'menu' };
}

/**
 * The query string that opens `route` (e.g. `{ play: id }`, or `{}` for the menu), keeping the
 * current page's other parameters such as `?debug=1`. Empty when nothing is left.
 */
export function withRoute(search: string, route: Record<string, string>): string {
  const params = new URLSearchParams(search);
  for (const key of ROUTE_PARAMS) params.delete(key);
  for (const [key, value] of Object.entries(route)) params.set(key, value);
  const query = params.toString();
  return query ? `?${query}` : '';
}

/**
 * Where a route opens: the launcher at `/dwell/` (RELEASES.md §5), which opens the build the route
 * needs — from any version's page, `{}` goes back to the main menu of the latest. Other parameters
 * of the current page (`?debug=1`) are kept.
 */
export function launcherHref(search: string, route: Record<string, string>): string {
  return `${LAUNCHER_PATH}${withRoute(search, route)}`;
}

/**
 * The invite parameters in something a player pasted — a whole invite link, or just its query —
 * or null if it holds no valid invite.
 */
export function pastedInvite(text: string): Record<string, string> | null {
  let query = text.trim();
  const q = query.indexOf('?');
  if (q >= 0) query = query.slice(q + 1);
  query = query.replace(/#.*$/, '');
  if (!parseInvite(`?${query}`)) return null;
  const params = new URLSearchParams(query);
  const route: Record<string, string> = {};
  for (const key of INVITE_PARAMS) {
    const value = params.get(key);
    if (value !== null) route[key] = value;
  }
  return route;
}

/**
 * A join code in something a player typed or pasted — the code itself ("kq7-xm4") or a link
 * carrying `?code=` — or null.
 */
export function pastedCode(text: string): string | null {
  const trimmed = text.trim();
  const direct = normalizeCode(trimmed);
  if (direct) return direct;
  const q = trimmed.indexOf('?');
  if (q < 0) return null;
  const code = new URLSearchParams(trimmed.slice(q + 1).replace(/#.*$/, '')).get('code');
  return code === null ? null : normalizeCode(code);
}

/**
 * The link that joins a friend world by its code: this page with `?code=`, and the host's app
 * version as `v`, which the launcher reads to open a build on the host's line (RELEASES.md §5).
 * Links go to the launcher (`/dwell/`), never to a version's path, so they keep working.
 */
export function codeLink(pageUrl: string, code: string, version?: string): string {
  const url = new URL(pageUrl);
  url.pathname = LAUNCHER_PATH;
  url.search = withRoute(url.search, version ? { code, v: version } : { code });
  url.hash = '';
  return url.href;
}

/**
 * Whether something typed in the Join box is a server address ("192.168.1.50", "host:4433",
 * "[::1]:4433"), to be looked up through the master (Phase 5d). Join codes and invite links are
 * checked first.
 */
export function looksLikeAddress(text: string): boolean {
  const t = text.trim();
  if (/^\[[0-9a-f:.]+\](:\d{1,5})?$/i.test(t)) return true;
  const m = /^([a-z0-9.-]+)(:\d{1,5})?$/i.exec(t);
  return m !== null && (t.includes('.') || t.includes(':') || m[1]?.toLowerCase() === 'localhost');
}
