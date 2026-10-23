import { SvelteMap } from 'svelte/reactivity';
import { api } from '../api';
import { trimIcon } from '../util/trim';

/** App icons: data URLs from the engine's cache, filled in as they arrive. */
class IconsStore {
  map = new SvelteMap<string, string>();

  async start(): Promise<() => void> {
    const off = await api.listen<{ id: string; url: string }>('icons://update', ({ id, url }) => this.put(id, url));
    try {
      const got = await api.appIcons();
      for (const [k, v] of Object.entries(got)) this.put(k, v);
    } catch (e) {
      console.error('appIcons failed', e);
    }
    return off;
  }

  /** Shows the icon now and swaps in a cropped one if it had a wide empty margin. */
  private put(id: string, url: string) {
    this.map.set(id, url);
    void trimIcon(url).then((t) => {
      if (t !== url && this.map.get(id) === url) this.map.set(id, t);
    });
  }

  /** The icon to show: JoseGR's own apps ship theirs, the rest come from the cache. */
  get(id: string, icon?: string): string | undefined {
    if (icon?.startsWith('builtin:')) return `/app-icons/${icon.slice(8)}.png`;
    return this.map.get(id);
  }
}

export const icons = new IconsStore();
