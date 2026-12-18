// node --test shared/look/waterdebug.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { validateWaterDebug, waterDebugRust } from './waterdebug.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const data = () => JSON.parse(readFileSync(join(here, 'waterdebug.json'), 'utf8'));
const checkedIn = (p) => readFileSync(join(here, '../..', p), 'utf8');

test('the checked-in tunables validate and generate the checked-in Rust', () => {
  assert.equal(waterDebugRust(validateWaterDebug(data())), checkedIn('crates/dwell-look/src/waterdebug.gen.rs'));
});

test('tunables changed by data alone reach the output', () => {
  const d = data();
  d.fineM = 30;
  d.depthRamp.push({ depthM: 9, color: '#000000' });
  d.rain.mPerMmH = 2;
  const rs = waterDebugRust(validateWaterDebug(d));
  assert.match(rs, /fine_m: 30\.0,/);
  assert.match(rs, /\(9\.0, \[0\.0, 0\.0, 0\.0\]\),\n    \]/);
  assert.match(rs, /m_per_mm_h: 2\.0,/);
});

test('bad entries fail with their path named', () => {
  const cases = [
    [(d) => (d.alpha = 2), /alpha must be a number in \[0\.05, 1\]/],
    [(d) => (d.heldColor = 'teal'), /heldColor must be a colour/],
    [(d) => delete d.arrow.stillMs, /missing entry arrow\.stillMs/],
    [(d) => (d.rain.wind = 1), /unknown entry rain\.wind/],
    [(d) => (d.depthRamp[1].depthM = 0), /depthRamp\[1\]\.depthM must be deeper/],
    [(d) => (d.midM = 1), /fineM, midM and coarseM must rise/],
    [(d) => (d.maxEntries = 100.5), /maxEntries must be a whole number/],
  ];
  for (const [edit, message] of cases) {
    const d = data();
    edit(d);
    assert.throws(() => validateWaterDebug(d), message);
  }
});
