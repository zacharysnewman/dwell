// node --test shared/weather/gen.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { validateWeather, weatherRust } from './gen.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const data = () => JSON.parse(readFileSync(join(here, 'weather.json'), 'utf8'));

test('the checked-in weather data validates and generates the checked-in Rust', () => {
  assert.equal(
    weatherRust(validateWeather(data())),
    readFileSync(join(here, '../../crates/dwell-look/src/weather.gen.rs'), 'utf8'),
  );
});

test('bad entries fail with their name', () => {
  for (const [change, message] of [
    [(d) => (d.rainFrom = 1), /rainFrom must be under 1/],
    [(d) => (d.rainMaxMmH = -1), /rainMaxMmH must be a number/],
    [(d) => delete d.stepS, /stepS must be a number/],
    [(d) => (d.hail = 1), /unknown entry hail/],
  ]) {
    const d = data();
    change(d);
    assert.throws(() => validateWeather(d), message);
  }
});
