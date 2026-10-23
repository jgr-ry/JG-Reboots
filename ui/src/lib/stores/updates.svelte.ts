// App updates: the quiet check the engine does, and the button in Settings.
import { api, type UpdateAvailable, type UpdatesInfo } from '../api';

type Progress = { kind: 'downloading'; done: number; total: number | null } | { kind: 'installing' };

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
    return () => offs.forEach((f) => f());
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
      this.error = typeof e === 'string' ? e : ((e as { message?: string })?.message ?? 'other');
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
      this.error = typeof e === 'string' ? e : 'other';
    }
  }
}

export const updates = new UpdatesStore();
