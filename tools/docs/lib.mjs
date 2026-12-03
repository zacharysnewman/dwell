// Shared helpers for the docs checks (docs/DOCS.md): the repo's tracked files and GitHub's heading
// anchors. Pure apart from reading files under the repo root.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');

/** Every path git tracks (or would track: untracked but not ignored), relative to the root. */
export function trackedFiles(root = ROOT) {
  const out = execFileSync('git', ['ls-files', '-co', '--exclude-standard', '-z'], {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  });
  return out.split('\0').filter(Boolean);
}

/** Every directory that holds a tracked file (with a trailing `/`), plus the files themselves. */
export function trackedPaths(files) {
  const paths = new Set(files);
  for (const f of files) {
    let d = dirname(f);
    while (d !== '.' && !paths.has(`${d}/`)) {
      paths.add(`${d}/`);
      d = dirname(d);
    }
  }
  return paths;
}

export const read = (p, root = ROOT) => readFileSync(join(root, p), 'utf8');

/** GitHub's anchor for a heading's text: lower case, punctuation dropped, spaces to hyphens. */
export function slug(text) {
  return text
    .replace(/<[^>]+>/g, '')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/`/g, '')
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\p{M}\s_-]/gu, '')
    .replace(/\s/g, '-');
}

/** The anchors a markdown file offers: its headings (numbered as GitHub numbers repeats), and ids. */
export function anchors(md) {
  const seen = new Map();
  const out = new Set();
  let fence = false;
  for (const line of md.split('\n')) {
    if (/^\s*(```|~~~)/.test(line)) fence = !fence;
    if (fence) continue;
    const h = /^#{1,6}\s+(.*?)\s*#*\s*$/.exec(line);
    if (h) {
      const base = slug(h[1]);
      const n = seen.get(base) ?? 0;
      seen.set(base, n + 1);
      out.add(n === 0 ? base : `${base}-${n}`);
    }
    for (const m of line.matchAll(/<a\s+(?:id|name)="([^"]+)"/g)) out.add(m[1]);
  }
  return out;
}
