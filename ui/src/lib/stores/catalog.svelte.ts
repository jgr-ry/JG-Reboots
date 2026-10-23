import { SvelteSet } from 'svelte/reactivity';
import { api, type App, type Catalog, type Detection } from '../api';

/** Lowercase, without accents: "Compresión" and "compresion" match. */
export function fold(s: string): string {
  return s.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
}

/** Apps matching every word of `query` in name, publisher, description or category name. */
export function searchApps(apps: App[], query: string, extra: (a: App) => string = () => ''): App[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return apps;
  return apps.filter((a) => {
    const hay = fold([a.name, a.publisher, a.description.es, a.description.en, a.tags.join(' '), extra(a)].join(' '));
    return words.every((w) => hay.includes(w));
  });
}

class CatalogStore {
  data = $state<Catalog | null>(null);
  detection = $state<Detection | null>(null);
  detecting = $state(false);
  /** Apps with a verified installer in the offline cache. */
  cached = $state<string[]>([]);
  /** Selected app ids, in the order they were picked. */
  selected = new SvelteSet<string>();

  async load() {
    this.data = await api.getCatalog();
    void this.detect();
  }

  async detect() {
    this.detecting = true;
    try {
      const [d, c] = await Promise.all([api.detectInstalled(), api.cacheInfo().catch(() => null)]);
      this.detection = d;
      if (c) this.cached = c.entries.map((e) => e.appId);
    } catch (e) {
      console.error('detectInstalled failed', e);
    } finally {
      this.detecting = false;
    }
  }

  get apps(): App[] {
    return this.data?.apps ?? [];
  }

  app(id: string): App | undefined {
    return this.data?.apps.find((a) => a.id === id);
  }

  isInstalled(id: string): boolean {
    return !!this.detection?.installed.includes(id);
  }

  isCached(id: string): boolean {
    return this.cached.includes(id);
  }

  installable(a: App): boolean {
    return a.source.type !== 'link';
  }

  toggle(id: string) {
    if (this.selected.has(id)) this.selected.delete(id);
    else this.selected.add(id);
  }

  /** Adds the installable ones; returns how many were new. */
  add(ids: string[]): number {
    let n = 0;
    for (const id of ids) {
      const a = this.app(id);
      if (a && this.installable(a) && !this.selected.has(id)) {
        this.selected.add(id);
        n++;
      }
    }
    return n;
  }

  remove(ids: string[]) {
    for (const id of ids) this.selected.delete(id);
  }

  replace(ids: string[]) {
    this.selected.clear();
    this.add(ids);
  }

  clear() {
    this.selected.clear();
  }

  get selectedApps(): App[] {
    return [...this.selected].map((id) => this.app(id)).filter((a): a is App => !!a);
  }
}

export const catalog = new CatalogStore();
