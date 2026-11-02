// Where installed apps are, and the actions on them (open, show folder, desktop shortcut).
import { SvelteMap } from 'svelte/reactivity';
import { api, type AppLocation } from '../api';
import { t } from '../i18n/index.svelte';
import { toasts } from './toasts.svelte';
import { errorText } from './actions';

class LocationStore {
  /** id → where it is (or null: looked for and not found). */
  byId = new SvelteMap<string, AppLocation | null>();
  loading = $state(false);
  #pending = new Set<string>();

  get(id: string): AppLocation | null | undefined {
    return this.byId.get(id);
  }

  /** Looks for the apps not looked for yet (or all of them with `again`). */
  async load(ids: string[], again = false) {
    const want = ids.filter((id) => (again || !this.byId.has(id)) && !this.#pending.has(id));
    if (!want.length) return;
    want.forEach((id) => this.#pending.add(id));
    this.loading = true;
    try {
      const found = await api.locateApps(want);
      for (const id of want) {
        const l = found.find((x) => x.id === id);
        this.byId.set(id, l && (l.folder || l.exe || l.appId) ? l : null);
      }
    } catch {
      // Without a location the buttons just don't show.
    } finally {
      want.forEach((id) => this.#pending.delete(id));
      this.loading = this.#pending.size > 0;
    }
  }

  async open(id: string, name: string) {
    try {
      await api.openApp(id);
      toasts.success(t('apps.opening', { name }));
    } catch (e) {
      toasts.error(t('apps.openError', { name }), errorText(e));
    }
  }

  async reveal(id: string, name: string) {
    try {
      await api.revealApp(id);
    } catch (e) {
      toasts.error(t('apps.revealError', { name }), errorText(e));
    }
  }

  async shortcut(id: string, name: string) {
    try {
      await api.appDesktopShortcut(id);
      toasts.success(t('apps.shortcutDone', { name }));
    } catch (e) {
      toasts.error(t('apps.shortcutError', { name }), errorText(e));
    }
  }
}

export const locations = new LocationStore();

/** A long path made readable: `C:\…\VideoLAN\VLC`. */
export function shortPath(p: string, keep = 2): string {
  const parts = p.split('\\').filter(Boolean);
  if (parts.length <= keep + 1) return p;
  return `${parts[0]}\\…\\${parts.slice(-keep).join('\\')}`;
}
