import { describe, expect, it } from 'vitest';
import { monogram, onColor } from './color';

describe('monograms', () => {
  it('uses initials', () => {
    expect(monogram('Google Chrome')).toBe('GC');
    expect(monogram('7-Zip')).toBe('7Z');
    expect(monogram('VLC')).toBe('VL');
    expect(monogram('Notepad++')).toBe('N+');
    expect(monogram('PowerToys')).toBe('PT');
    expect(monogram('Discord')).toBe('DI');
  });
  it('picks readable text', () => {
    expect(onColor('#ffffff')).not.toBe('#fff');
    expect(onColor('#1b2838')).toBe('#fff');
    expect(onColor('#f5c400')).not.toBe('#fff');
  });
});
