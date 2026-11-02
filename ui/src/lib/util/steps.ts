// How a step reads in the UI.
import type { Step } from '../api';
import { catalog } from '../stores/catalog.svelte';
import { data } from '../stores/data.svelte';
import { t, l } from '../i18n/index.svelte';

export function stepTitle(s: Step): string {
  switch (s.type) {
    case 'app':
    case 'download':
      return catalog.app(s.id)?.name ?? s.id;
    case 'tweak': {
      const tw = data.tweaks?.tweaks.find((x) => x.id === s.id);
      return tw ? l(tw.name) : s.id;
    }
    case 'removeAppx': {
      const a = data.tweaks?.appx.find((x) => x.name === s.name);
      return a ? l(a.label) : s.name;
    }
    case 'removeProvisioned':
      return `${t('steps.removeProvisioned')} (${s.names.length})`;
    case 'uninstall':
      return s.name;
    case 'maintenance': {
      const a = data.maintenance?.actions.find((x) => x.id === s.id);
      return a ? l(a.name) : s.id;
    }
    case 'script':
      return data.scripts.find((x) => x.id === s.id)?.name ?? s.id;
    case 'restore':
      return s.path.split(/[\\/]/).pop() ?? s.path;
    case 'reboot':
      return t('steps.reboot');
  }
}

export function stepKindLabel(s: Step): string {
  if (s.type === 'reboot') return t('steps.rebootHint');
  if (s.type === 'uninstall' && s.id.startsWith('bloat:')) return `${t('steps.uninstall')} · ${t('recipes.uninstallHint')}`;
  if (s.type === 'restore') return `${t('steps.restore')} · ${s.path}`;
  return t(`steps.${s.type}`);
}

export function stepKey(s: Step, i: number): string {
  return `${i}:${JSON.stringify(s)}`;
}
