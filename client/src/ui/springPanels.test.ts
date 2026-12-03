import { describe, expect, it } from 'vitest';
import { onScreen, springLabel } from './springPanels';

describe('the springs panel', () => {
  it('labels a spring by its pour and a sink by its drain', () => {
    expect(springLabel({ sink: false, rate: 4 })).toBe('4.0 m³/s');
    expect(springLabel({ sink: false, rate: 64 })).toBe('64 m³/s');
    expect(springLabel({ sink: false, rate: 0.0625 })).toBe('0.063 m³/s');
    expect(springLabel({ sink: true, rate: 2 })).toBe('drain 2.0 m³/s');
    expect(springLabel({ sink: true, rate: null })).toBe('drain: all');
  });
  it('places a point on the screen, none behind the eye', () => {
    expect(onScreen([0, 0, 5], 800, 600)).toEqual([400, 300]);
    expect(onScreen([1, 1, 5], 800, 600)).toEqual([800, 0]);
    expect(onScreen([0, 0, -1], 800, 600)).toBeNull();
  });
});
