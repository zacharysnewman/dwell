// The architecture-change check (docs/DOCS.md, CLAUDE.md "keep ARCHITECTURE.md up to date"): a change
// to a path the data (`arch-paths.json`) lists as architecture also changes ARCHITECTURE.md, an ADR or
// a sub-spec, or carries the marker line ("Architecture: unchanged") in its PR body or a commit
// message, saying it was considered. Run on a PR: `node tools/docs/archcheck.mjs <base> <head>`
// (the PR body in $PR_BODY).
import { execFileSync } from 'node:child_process';
import { read } from './lib.mjs';

export const RULES = JSON.parse(read('tools/docs/arch-paths.json'));

/** Whether `path` matches a pattern: `dir/` a folder's prefix, `*` one segment, else exact. */
export function matches(pattern, path) {
  const re = new RegExp(
    `^${pattern.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '[^/]+')}${pattern.endsWith('/') ? '' : '$'}`,
  );
  return re.test(path);
}

/** The verdict for a change: `{ ok, hits, reason }`; `hits` are the architecture paths it touched. */
export function verdict(changed, messages, rules = RULES) {
  const hits = changed
    .map((p) => ({ path: p, rule: rules.paths.find((r) => matches(r.match, p)) }))
    .filter((h) => h.rule);
  if (!hits.length) return { ok: true, hits, reason: 'no architecture paths changed' };
  if (changed.some((p) => rules.docs.some((d) => matches(d, p))))
    return { ok: true, hits, reason: 'the architecture docs changed too' };
  const marker = rules.marker.toLowerCase();
  if (messages.some((m) => m.toLowerCase().split('\n').some((l) => l.trim().startsWith(marker))))
    return { ok: true, hits, reason: `"${rules.marker}" given` };
  return { ok: false, hits, reason: 'architecture paths changed without the docs or the marker' };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const [base, head = 'HEAD'] = process.argv.slice(2);
  if (!base) {
    console.error('usage: archcheck.mjs <base> [head]');
    process.exit(2);
  }
  const git = (...a) => execFileSync('git', a, { encoding: 'utf8' });
  const changed = git('diff', '--name-only', `${base}...${head}`).split('\n').filter(Boolean);
  const messages = [git('log', '--format=%B%x00', `${base}..${head}`), process.env.PR_BODY ?? ''];
  const v = verdict(changed, messages.flatMap((m) => m.split('\0')));
  for (const h of v.hits) console.log(`architecture path: ${h.path} (${h.rule.why})`);
  if (!v.ok) {
    console.error(
      `\n${v.reason}.\nUpdate docs/ARCHITECTURE.md (or an ADR or sub-spec: ${RULES.docs.join(', ')}),\n` +
        `or, if the architecture did not change, add a line "${RULES.marker} — <why>" to the PR body or a commit message.`,
    );
    process.exit(1);
  }
  console.log(`architecture check: ok (${v.reason})`);
}
