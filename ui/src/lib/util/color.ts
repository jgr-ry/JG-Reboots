// Small color helpers for app monograms.

export function hexToRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  const n = m ? parseInt(m[1], 16) : 0x888888;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** WCAG relative luminance, 0 (black) to 1 (white). */
export function luminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map((c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Dark text on light tiles, white on the rest. */
export function onColor(hex: string): string {
  return luminance(hex) > 0.45 ? 'rgba(0,0,0,0.78)' : '#fff';
}

/** "Google Chrome" → "GC", "VLC" → "VL", "7-Zip" → "7Z", "Notepad++" → "N+". */
export function monogram(name: string): string {
  const words = name.replace(/[^\p{L}\p{N}+ ]/gu, ' ').split(/\s+/).filter(Boolean);
  if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
  const w = words[0] ?? '?';
  return (w[0] + (w.slice(1).match(/[\p{Lu}\p{N}+]/u)?.[0] ?? w[1] ?? '')).toUpperCase();
}
