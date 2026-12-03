// Tests of the budgets generator (docs/BUDGETS.md): `node --test shared/budgets/gen.test.mjs`.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { benchBudget, jsonKey, render, rustConst, validate } from './gen.mjs';

const real = JSON.parse(readFileSync(new URL('./budgets.json', import.meta.url), 'utf8'));

test('rustConst reads numbers and Durations as ms', () => {
  const rs = 'pub const A: f64 = 8.0;\nconst B: usize = 8_192;\nconst C: Duration = Duration::from_micros(1000);\nconst D: Duration = Duration::from_millis(4);';
  assert.equal(rustConst(rs, 'A'), 8);
  assert.equal(rustConst(rs, 'B'), 8192);
  assert.equal(rustConst(rs, 'C'), 1);
  assert.equal(rustConst(rs, 'D'), 4);
  assert.equal(rustConst(rs, 'E'), undefined);
});

test('jsonKey and benchBudget find nested values', () => {
  assert.equal(jsonKey({ a: { b: 2 } }, 'a.b'), 2);
  const bench = { scenarios: [{ name: 's', steps: [{ budget: { m: 3 } }, { budget: { m: 5 } }] }] };
  assert.equal(benchBudget(bench, 's', 'm'), 5);
  assert.equal(benchBudget(bench, 'x', 'm'), undefined);
});

test('the real budgets agree with their sources', () => {
  assert.deepEqual(validate(real), []);
});

test('a fixture budget added by data alone validates and is drawn in the table', () => {
  const files = { 'x.json': '{"k": {"ms": 3}}', 'x.rs': 'const Q: f64 = 3.0;' };
  const read = (p) => files[p];
  const data = {
    targets: { any: 'Every device' },
    budgets: [
      { name: 'Fixture', group: 'frame', value: 3, unit: 'ms', target: 'any', what: 'a test budget', source: { json: 'x.json', key: 'k.ms' } },
      { name: 'Fixture tick', group: 'tick', value: 3, unit: 'ms', target: 'any', what: 'another', source: { rust: 'x.rs', const: 'Q' } },
    ],
  };
  assert.deepEqual(validate(data, read), []);
  assert.match(render(data), /\| Fixture \| 3 ms \| `any` \| a test budget \| `x\.json` `k\.ms` \| tests \|/);
});

test('a bad entry fails with a message', () => {
  const read = () => 'const Q: f64 = 2.0;';
  const data = {
    targets: { any: 'Every device' },
    budgets: [
      { name: 'Drift', group: 'frame', value: 3, unit: 'ms', target: 'any', what: 'drifted', source: { rust: 'x.rs', const: 'Q' } },
      { name: 'Odd', group: 'gpu', value: 1, unit: 'ms', target: 'mars', what: 'bad', source: { rust: 'x.rs', const: 'Q' }, extra: 1 },
    ],
  };
  const errors = validate(data, read).join('\n');
  assert.match(errors, /value 3 but its source says 2/);
  assert.match(errors, /group must be frame or tick/);
  assert.match(errors, /unknown target mars/);
  assert.match(errors, /unknown key extra/);
});
