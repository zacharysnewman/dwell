// Tests of the docs checks (docs/DOCS.md): `node --test tools/docs/docs.test.mjs`.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { anchors, slug, trackedPaths } from './lib.mjs';
import { brokenLinks, linksIn } from './links.mjs';
import { checkMap, requiredPaths } from './projectmap.mjs';
import { matches, verdict } from './archcheck.mjs';
import { summary } from './datafiles.mjs';

test('slug follows GitHub: punctuation dropped, spaces to hyphens, case folded', () => {
  assert.equal(slug('6.6 Level of Detail: the Whole-World View **[built]**'), '66-level-of-detail-the-whole-world-view-built');
  assert.equal(slug('`dwell-sim` — the core'), 'dwell-sim--the-core');
  assert.equal(slug('Tick (the server and prediction)'), 'tick-the-server-and-prediction');
});

test('anchors number repeated headings and skip code fences', () => {
  const a = anchors('# A\n## Notes\n```\n# not a heading\n```\n## Notes\n<a id="x"></a>');
  assert.deepEqual([...a].sort(), ['a', 'notes', 'notes-1', 'x']);
});

test('linksIn ignores code spans and fences', () => {
  const md = 'see [a](a.md) and `[b](b.md)`\n```\n[c](c.md)\n```\n[d]: d.md';
  assert.deepEqual(linksIn(md).map((l) => l.target), ['a.md', 'd.md']);
});

test('brokenLinks finds a missing file and a missing heading, accepts good ones', () => {
  const files = { 'docs/A.md': '# Top\n[ok](B.md#part) [dir](adr/) [ext](https://x.y) [self](#top)\n[bad](C.md) [gone](B.md#nope)', 'docs/B.md': '## Part', 'docs/adr/1.md': '' };
  const bad = brokenLinks(Object.keys(files), (p) => files[p]);
  assert.equal(bad.length, 2);
  assert.match(bad[0], /C\.md \(no such file\)/);
  assert.match(bad[1], /no heading #nope/);
});

test('the project map: required paths come from the coverage rules', () => {
  const paths = trackedPaths(['crates/a/src/lib.rs', 'client/src/main.ts', 'client/src/x.test.ts', 'docs/A.md', 'docs/img.png', 'README.md']);
  const req = [...requiredPaths(paths)].sort();
  assert.deepEqual(req, ['README.md', 'client/', 'client/src/', 'client/src/main.ts', 'crates/', 'crates/a/', 'docs/', 'docs/A.md']);
});

test('the project map: a missing line, a stale path, a bad order and a bad doc fail', () => {
  const paths = trackedPaths(['README.md', 'docs/A.md']);
  const line = (o) => JSON.stringify(o);
  const good = [line({ path: 'README.md', what: 'the front page' }), line({ path: 'docs/', what: 'the docs folder' }), line({ path: 'docs/A.md', what: 'doc A here', docs: ['README.md'] })].join('\n');
  assert.deepEqual(checkMap(good, paths), []);
  const bad = [line({ path: 'docs/', what: 'the docs folder' }), line({ path: 'README.md', what: 'the front page', docs: ['nope.md'] }), line({ path: 'gone/', what: 'not there any more' })].join('\n');
  const problems = checkMap(bad, paths).join('\n');
  assert.match(problems, /README\.md out of order/);
  assert.match(problems, /doc nope\.md does not exist/);
  assert.match(problems, /gone\/ does not exist/);
  assert.match(problems, /docs\/A\.md has no line/);
});

test('the architecture check: patterns, docs and the marker', () => {
  assert.ok(matches('crates/*/Cargo.toml', 'crates/dwell-sim/Cargo.toml'));
  assert.ok(!matches('crates/*/Cargo.toml', 'crates/dwell-sim/src/Cargo.toml'));
  assert.ok(matches('platforms/', 'platforms/electron/main.js'));
  assert.ok(!matches('Cargo.toml', 'crates/x/Cargo.toml'));
  const rules = { marker: 'Architecture: unchanged', paths: [{ match: 'crates/dwell-net/src/', why: 'net' }], docs: ['docs/ARCHITECTURE.md', 'docs/adr/'] };
  assert.equal(verdict(['docs/X.md'], [], rules).ok, true);
  assert.equal(verdict(['crates/dwell-net/src/rtc.rs'], ['Fix a typo'], rules).ok, false);
  assert.equal(verdict(['crates/dwell-net/src/rtc.rs', 'docs/adr/0081-x.md'], [], rules).ok, true);
  assert.equal(verdict(['crates/dwell-net/src/rtc.rs'], ['Fix\n\narchitecture: unchanged — a log line'], rules).ok, true);
});

test('the real arch-paths.json names only paths that exist', async () => {
  const { RULES } = await import('./archcheck.mjs');
  const { existsSync } = await import('node:fs');
  const { join } = await import('node:path');
  const { ROOT } = await import('./lib.mjs');
  for (const p of [...RULES.paths.map((r) => r.match), ...RULES.docs]) {
    if (p.includes('*')) continue;
    assert.ok(existsSync(join(ROOT, p)), `${p} does not exist`);
  }
});

test('the data files page summarises a $comment by its first sentence', () => {
  assert.equal(summary('Water as a grid (ADR 0060). More here.'), 'Water as a grid (ADR 0060)');
  assert.equal(summary(undefined), '');
  assert.equal(summary('x'.repeat(200), 10).length, 10);
});

test("every crate has a README whose Connections match its Cargo.toml", async () => {
  const { readdirSync, existsSync, readFileSync } = await import('node:fs');
  const { join } = await import('node:path');
  const { ROOT } = await import('./lib.mjs');
  const crates = readdirSync(join(ROOT, 'crates')).filter((c) => existsSync(join(ROOT, 'crates', c, 'Cargo.toml')));
  const deps = Object.fromEntries(
    crates.map((c) => {
      const toml = readFileSync(join(ROOT, 'crates', c, 'Cargo.toml'), 'utf8');
      const sec = /^\[dependencies\]([\s\S]*?)(?=^\[|$(?![\s\S]))/m.exec(toml)?.[1] ?? '';
      return [c, [...new Set([...sec.matchAll(/^(dwell-[a-z]+)/gm)].map((m) => m[1]))].sort()];
    }),
  );
  for (const c of crates) {
    const readme = join(ROOT, 'crates', c, 'README.md');
    assert.ok(existsSync(readme), `crates/${c}/README.md is missing`);
    const text = readFileSync(readme, 'utf8');
    const listed = (label) => [...(new RegExp(`^- ${label}: (.*)$`, 'm').exec(text)?.[1] ?? '').matchAll(/\[`(dwell-[a-z]+)`\]/g)].map((m) => m[1]).sort();
    assert.deepEqual(listed('Depends on'), deps[c], `crates/${c}/README.md "Depends on"`);
    const users = crates.filter((u) => deps[u].includes(c)).sort();
    assert.deepEqual(listed('Used by'), users, `crates/${c}/README.md "Used by"`);
  }
});
