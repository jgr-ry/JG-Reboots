// App updates: the quiet check the engine does, and the button in Settings.
import { api, type UpdateAvailable, type UpdatesInfo } from '../api';
import { catalog } from './catalog.svelte';
import { ui, type View } from './ui.svelte';

/** The updater answers with a short code (`network`, `signature`…), wrapped by `call()` as `{ message }`. */
function reasonOf(e: unknown): string {
  return typeof e === 'string' ? e : ((e as { message?: string })?.message ?? 'other');
}

type Progress = { kind: 'downloading'; done: number; total: number | null } | { kind: 'installing' };

/** Views with nothing half done in them: the app can restart there and nobody loses anything. */
const CALM: View[] = ['home', 'catalog', 'install', 'log', 'settings', 'inventory', 'recipes', 'backups', 'history', 'cache', 'diagnostics'];

/** Whether restarting the app now would lose something of the user's. */
export function holds(s: { view: View; modal: boolean; selected: number; running: number }): boolean {
  return s.modal || s.selected > 0 || s.running > 0 || !CALM.includes(s.view);
}

class UpdatesStore {
  info = $state<UpdatesInfo | null>(null);
  available = $state<UpdateAvailable | null>(null);
  checking = $state(false);
  checked = $state(false);
  progress = $state<Progress | null>(null);
  error = $state<string | null>(null);
  /** The banner was closed for this version. */
  dismissed = $state<string | null>(null);

  async start() {
    this.info = await api.updateInfo().catch(() => null);
    const offs = await Promise.all([
      api.listen<UpdateAvailable>('app://update-available', (u) => (this.available = u)),
      api.listen<Progress>('app://update-progress', (p) => (this.progress = p)),
    ]);
    // The engine only installs by itself after minutes without anyone at the PC: every few seconds is plenty.
    let held: boolean | null = null;
    const tell = () => {
      const now = holds({ view: ui.view, modal: ui.modal, selected: catalog.selected.size, running: api.running() });
      if (now === held) return;
      held = now;
      api.updateHold(now).catch(() => (held = null));
    };
    tell();
    const timer = setInterval(tell, 10_000);
    return () => {
      clearInterval(timer);
      offs.forEach((f) => f());
    };
  }

  get percent() {
    const p = this.progress;
    return p?.kind === 'downloading' && p.total ? Math.min(100, Math.round((p.done / p.total) * 100)) : null;
  }

  async check() {
    this.checking = true;
    this.error = null;
    try {
      this.available = await api.updateCheck();
      this.checked = true;
    } catch (e) {
      this.error = reasonOf(e);
    } finally {
      this.checking = false;
    }
  }

  async install() {
    this.error = null;
    this.progress = { kind: 'downloading', done: 0, total: null };
    try {
      await api.updateInstall();
    } catch (e) {
      this.progress = null;
      this.error = reasonOf(e);
    }
  }
}

export const updates = new UpdatesStore();
