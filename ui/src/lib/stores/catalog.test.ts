import { describe, expect, it } from 'vitest';
import catalogJson from '../../../../catalog/catalog.json';
import type { Catalog } from '../api/types';
import { fold, searchApps } from './catalog.svelte';
import { summarize, batchFraction } from './batch.svelte';

const catalog = catalogJson as unknown as Catalog;

describe('search', () => {
  it('ignores case and accents and matches every word', () => {
    expect(fold('Compresión')).toBe('compresion');
    expect(searchApps(catalog.apps, 'chrome').map((a) => a.id)).toEqual(['chrome']);
    expect(searchApps(catalog.apps, 'VIDEO juegos').length).toBe(0);
    expect(searchApps(catalog.apps, 'rar').some((a) => a.id === 'winrar')).toBe(true);
    expect(searchApps(catalog.apps, '   ').length).toBe(catalog.apps.length);
  });
});

describe('batch summary', () => {
  it('counts outcomes and progress', () => {
    const item = (status: string, progress: number | null = null) => ({ appId: status, name: status, status, phase: null, progress, error: null, code: null, installerCode: null, startedMs: null, finishedMs: null });
    const b = { id: 1, state: 'running', startedMs: 0, finishedMs: null, logPath: null, items: [item('installed'), item('failed'), item('running', 0.5), item('queued')] } as never;
    const s = summarize(b);
    expect(s).toMatchObject({ ok: 1, failed: 1, done: 2, total: 4 });
    expect(batchFraction(b)).toBeCloseTo((2 + 0.45) / 4);
  });
});
