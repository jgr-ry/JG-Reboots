import { describe, expect, it } from 'vitest';
import { alphaBox, cropSquare } from './trim';

describe('icon trimming', () => {
  it('finds the visible box', () => {
    // 4x4 with one opaque pixel at (2,1)
    const a = new Array(16).fill(0);
    a[1 * 4 + 2] = 255;
    expect(alphaBox((i) => a[i], 4, 4)).toEqual({ x0: 2, y0: 1, x1: 2, y1: 1 });
    expect(alphaBox(() => 0, 4, 4)).toBeNull();
  });

  it('crops a padded tile but leaves a full icon alone', () => {
    // Windows Terminal's 300px tile: logo in (101,114)-(198,188)
    const cut = cropSquare({ x0: 101, y0: 114, x1: 198, y1: 188 }, 300, 300)!;
    expect(cut.size).toBe(Math.round(98 * 1.1));
    expect(cut.x).toBeLessThan(101);
    expect(cut.x + cut.size).toBeGreaterThan(198);
    expect(cropSquare({ x0: 4, y0: 22, x1: 146, y1: 128 }, 150, 150)).toBeNull();
  });
});
