// The project map's check (docs/DOCS.md): PROJECT_MAP.jsonl at the root has one JSON object per line,
// `{"path": …, "what": …, "docs"?: […]}`, sorted by path, a folder's path ending in `/`. Every path
// the coverage rules below name must have a line, and every line must name a path that exists, so the
// map cannot go stale. Search it with grep: `grep -i water PROJECT_MAP.jsonl`.
// Run: `node tools/docs/projectmap.mjs` (exit 1 with the problems); `--missing` prints stub lines
// for the uncovered paths, to fill in.
import { posix } from 'node:path';
import { anchors, read, trackedFiles, trackedPaths } from './lib.mjs';

export const MAP = 'PROJECT_MAP.jsonl';

/** Which tracked paths must have a line: a parent folder and whether its files, folders or both count. */
export const COVERAGE = [
  { under: '', files: true, dirs: true },
  { under: '.claude/skills/', dirs: true },
  { under: '.github/workflows/', files: true },
  { under: 'client/', files: true, dirs: true },
  { under: 'client/src/', dirs: true, files: true, skipTests: true },
  { under: 'crates/', dirs: true },
  { under: 'docs/', files: true, dirs: true, only: /\.md$|\/$/ },
  { under: 'platforms/', dirs: true },
  { under: 'services/', dirs: true },
  { under: 'shared/', dirs: true },
  { under: 'tools/', files: true, dirs: true },
];

/** The paths the coverage rules require, from the set of tracked paths. */
export function requiredPaths(paths) {
  const out = new Set();
  for (const p of paths) {
    const isDir = p.endsWith('/');
    const parent = posix.dirname(p.replace(/\/$/, ''));
    const under = parent === '.' ? '' : `${parent}/`;
    for (const r of COVERAGE) {
      if (r.under !== under) continue;
      if (isDir ? !r.dirs : !r.files) continue;
      if (r.only && !r.only.test(p)) continue;
      if (r.skipTests && /\.(test|gen)\.[a-z]+$|\.d\.ts$/.test(p)) continue;
      out.add(p);
    }
  }
  return out;
}

/** Problems with the map's text against the tracked paths; empty when it is good. */
export function checkMap(text, paths, readFile = read) {
  const problems = [];
  const seen = new Set();
  let prev = '';
  text
    .split('\n')
    .filter((l) => l.trim())
    .forEach((line, i) => {
      const at = `${MAP}:${i + 1}`;
      let e;
      try {
        e = JSON.parse(line);
      } catch {
        problems.push(`${at}: not JSON`);
        return;
      }
      const keys = Object.keys(e).filter((k) => !['path', 'what', 'docs'].includes(k));
      if (keys.length) problems.push(`${at}: unknown key(s) ${keys.join(', ')}`);
      if (typeof e.path !== 'string' || !e.path) return problems.push(`${at}: no path`);
      if (typeof e.what !== 'string' || e.what.length < 8 || e.what.length > 240)
        problems.push(`${at}: ${e.path}: "what" must be 8–240 characters`);
      if (!paths.has(e.path)) problems.push(`${at}: ${e.path} does not exist (a folder ends in /)`);
      if (seen.has(e.path)) problems.push(`${at}: ${e.path} listed twice`);
      if (e.path < prev) problems.push(`${at}: ${e.path} out of order (sort by path)`);
      for (const d of e.docs ?? []) {
        const [file, anchor] = d.split('#');
        if (!paths.has(file)) problems.push(`${at}: ${e.path}: doc ${d} does not exist`);
        else if (anchor && !anchors(readFile(file)).has(anchor))
          problems.push(`${at}: ${e.path}: no heading #${anchor} in ${file}`);
      }
      seen.add(e.path);
      prev = e.path;
    });
  for (const p of [...requiredPaths(paths)].sort()) {
    if (!seen.has(p)) problems.push(`${MAP}: ${p} has no line`);
  }
  return problems;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const paths = trackedPaths(trackedFiles());
  let text = '';
  try {
    text = read(MAP);
  } catch {
    /* no map yet */
  }
  if (process.argv.includes('--missing')) {
    const have = new Set(text.split('\n').filter(Boolean).map((l) => JSON.parse(l).path));
    for (const p of [...requiredPaths(paths)].sort()) if (!have.has(p)) console.log(p);
    process.exit(0);
  }
  const problems = checkMap(text, paths);
  if (problems.length) {
    console.error(`project map: ${problems.length} problem(s)\n${problems.join('\n')}`);
    process.exit(1);
  }
  console.log('project map: ok');
}
