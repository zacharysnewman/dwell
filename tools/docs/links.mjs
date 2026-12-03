// The docs' link check (docs/DOCS.md): every relative link in a tracked markdown file names a file
// or folder that exists, and its `#anchor`, if any, a heading in that file. External links
// (http, mailto) are not fetched. Run: `node tools/docs/links.mjs` (exit 1 with a list on failure).
import { posix } from 'node:path';
import { anchors, read, trackedFiles, trackedPaths } from './lib.mjs';

/** The links in a markdown file, outside code fences and code spans: `{ line, target }`. */
export function linksIn(md) {
  const out = [];
  let fence = false;
  md.split('\n').forEach((raw, i) => {
    if (/^\s*(```|~~~)/.test(raw)) fence = !fence;
    if (fence) return;
    const line = raw.replace(/`[^`]*`/g, '');
    for (const m of line.matchAll(/\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)/g)) {
      out.push({ line: i + 1, target: m[1] });
    }
    for (const m of line.matchAll(/^ {0,3}\[[^\]]+\]:\s+([#./A-Za-z]\S*)$/g)) out.push({ line: i + 1, target: m[1] });
  });
  return out;
}

/** The broken links over `files` (paths relative to the root), each `file:line: target (why)`. */
export function brokenLinks(files, readFile = read) {
  const paths = trackedPaths(files);
  const cache = new Map();
  const anchorsOf = (p) => {
    if (!cache.has(p)) cache.set(p, anchors(readFile(p)));
    return cache.get(p);
  };
  const bad = [];
  for (const file of files.filter((f) => f.endsWith('.md'))) {
    for (const { line, target } of linksIn(readFile(file))) {
      if (/^[a-z][a-z0-9+.-]*:/i.test(target)) continue; // http:, mailto:, …
      const [rawPath, anchor] = target.split('#');
      let path;
      try {
        path = rawPath ? posix.normalize(posix.join(posix.dirname(file), decodeURI(rawPath))) : file;
      } catch {
        bad.push(`${file}:${line}: ${target} (bad escape)`);
        continue;
      }
      const isDir = paths.has(`${path.replace(/\/$/, '')}/`);
      if (!paths.has(path) && !isDir) {
        bad.push(`${file}:${line}: ${target} (no such file)`);
        continue;
      }
      if (anchor && !isDir && path.endsWith('.md') && !anchorsOf(path).has(anchor.toLowerCase())) {
        bad.push(`${file}:${line}: ${target} (no heading #${anchor} in ${path})`);
      }
    }
  }
  return bad;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const bad = brokenLinks(trackedFiles());
  if (bad.length) {
    console.error(`${bad.length} broken doc link(s):\n${bad.join('\n')}`);
    process.exit(1);
  }
  console.log('docs links: ok');
}
