import { describe, expect, it } from 'vitest';
import { waterDebugLines } from './waterDebug';

describe('debug water readout', () => {
  it('shows the rain here per hour and per second, the last minute and the view', () => {
    const lines = waterDebugLines([36, 0, 60, 12.5, 4, 8.5, 1234, 5.12, 52.1]);
    expect(lines[0]).toBe('Rain here: 36.0 mm/h · 0.0100 L/s per m²');
    expect(lines[1]).toBe(
      'Loaded ground, last 60 s: fell 12.50 m³ · soaked 4.00 m³ · ran off 8.50 m³',
    );
    expect(lines[2]).toBe('View: 1234 boxes · 52.1 m³ water · 5.12 m³ owed');
  });

  it('says snow when it snows, and nothing without a view', () => {
    expect(waterDebugLines([10, 1, 0, 0, 0, 0, 0, 0, 0])[0]).toMatch(/^Snow here/);
    expect(waterDebugLines([])).toEqual([]);
  });
});
