import { describe, expect, it } from 'vitest';
import es from './es';
import en from './en';
import { leafKeys, lookup, placeholders, translate } from './translate';

describe('language packs', () => {
  it('en has exactly the keys of es', () => {
    const a = leafKeys(es);
    const b = leafKeys(en);
    expect(b.filter((k) => !a.includes(k))).toEqual([]);
    expect(a.filter((k) => !b.includes(k))).toEqual([]);
  });
  it('en uses the same placeholders as es', () => {
    const bad = leafKeys(es).filter((k) => placeholders(lookup(es, k)!).join() !== placeholders(lookup(en, k)!).join());
    expect(bad).toEqual([]);
  });
  it('plurals pick by count', () => {
    expect(translate(es, es, 'common.apps', { count: 1 })).toBe('1 app');
    expect(translate(es, es, 'common.apps', { count: 3 })).toBe('3 apps');
    expect(translate(en, es, 'selection.count', { count: 2 })).toBe('2 apps selected');
  });
  it('every engine error kind and status has a text', async () => {
    const kinds = ['wingetMissing', 'notFound', 'noApplicableInstaller', 'network', 'integrityCheck', 'diskFull', 'inUse', 'blocked', 'cancelled', 'dependency', 'rebootRequiredFirst', 'installerFailed', 'unknown'];
    for (const k of kinds) expect(lookup(es, `install.errors.${k}`), k).toBeTypeOf('string');
    for (const s of ['queued', 'running', 'installed', 'rebootPending', 'alreadyInstalled', 'failed', 'cancelled', 'awaitingReboot']) {
      expect(lookup(es, `install.status.${s}`), s).toBeTypeOf('string');
    }
  });
});
