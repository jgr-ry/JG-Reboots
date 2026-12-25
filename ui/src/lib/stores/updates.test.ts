import { describe, expect, it } from 'vitest';
import { holds } from './updates.svelte';

describe('restarting for an update', () => {
  const calm = { view: 'home' as const, modal: false, selected: 0, running: 0 };
  it('is fine only when nothing of the user would be lost', () => {
    expect(holds(calm)).toBe(false);
    expect(holds({ ...calm, modal: true })).toBe(true);
    expect(holds({ ...calm, selected: 3 })).toBe(true);
    expect(holds({ ...calm, running: 1 })).toBe(true);
    // A view nobody thought about counts as busy.
    expect(holds({ ...calm, view: 'otra' as never })).toBe(true);
  });
});
