import { api, type Accent, type Settings, type SystemInfo } from '../api';
import { i18n, resolveLocale } from '../i18n/index.svelte';

export const DEFAULT_SETTINGS: Settings = {
  theme: 'system',
  language: 'system',
  accent: 'blue',
  showInstalled: true,
  keepLogs: 30,
  setupDone: false,
  loadIcons: true,
  useCache: true,
  reports: true,
  restorePoint: true,
  checkUpdates: true,
  autoUpdate: true,
  seenVersion: '',
};

export const ACCENTS: Accent[] = ['blue', 'purple', 'pink', 'red', 'orange', 'yellow', 'green', 'graphite'];
export const SWATCH: Record<Accent, string> = {
  blue: '#007aff',
  purple: '#953d96',
  pink: '#e0408f',
  red: '#e0383e',
  orange: '#f7821b',
  yellow: '#f5b900',
  green: '#4fb135',
  graphite: '#8c8c8c',
};

const media = typeof window !== 'undefined' ? window.matchMedia('(prefers-color-scheme: dark)') : null;

class SettingsStore {
  value = $state<Settings>({ ...DEFAULT_SETTINGS });
  sys = $state<SystemInfo>({ os: 'windows', version: '1.0.0', mica: false, locale: null, logsDir: '', dataDir: '', portable: false, resume: false, build: 0, win11: true, computer: '' });
  systemDark = $state(media?.matches ?? false);
  /** Theme forced by a demo URL (screenshots); not persisted. */
  forcedTheme = $state<'light' | 'dark' | null>(null);

  get dark() {
    if (this.forcedTheme) return this.forcedTheme === 'dark';
    return this.value.theme === 'dark' || (this.value.theme === 'system' && this.systemDark);
  }

  async load() {
    media?.addEventListener('change', (e) => {
      this.systemDark = e.matches;
      this.apply();
    });
    const [s, sys] = await Promise.all([
      api.getSettings().catch(() => ({ ...DEFAULT_SETTINGS })),
      api.systemInfo().catch(() => this.sys),
    ]);
    if (sys.locale) i18n.system = resolveLocale(sys.locale);
    this.value = { ...DEFAULT_SETTINGS, ...s };
    this.sys = sys;
    this.apply();
  }

  /** Applies theme, accent, language and mica to the document. */
  apply() {
    const root = document.documentElement;
    root.dataset.theme = this.dark ? 'dark' : 'light';
    root.dataset.accent = this.value.accent;
    root.dataset.mica = String(this.sys.mica);
    i18n.setLanguage(this.value.language);
  }

  async update(patch: Partial<Settings>) {
    this.value = { ...this.value, ...patch };
    this.apply();
    try {
      this.value = { ...DEFAULT_SETTINGS, ...(await api.setSettings($state.snapshot(this.value) as Settings)) };
      this.apply();
    } catch (e) {
      console.error('setSettings failed', e);
    }
  }
}

export const settings = new SettingsStore();
