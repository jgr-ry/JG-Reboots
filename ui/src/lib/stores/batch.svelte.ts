import { api, type Batch, type BatchItem, type Pending, type Step } from '../api';

export interface Summary {
  ok: number;
  failed: number;
  cancelled: number;
  reboot: boolean;
  total: number;
  done: number;
}

export function summarize(b: Batch): Summary {
  const ok = b.items.filter((i) => i.status === 'installed' || i.status === 'rebootPending' || i.status === 'alreadyInstalled').length;
  // The restart step itself isn't counted.
  const failed = b.items.filter((i) => i.status === 'failed').length;
  const cancelled = b.items.filter((i) => i.status === 'cancelled').length;
  const items = b.items.filter((i) => i.kind !== 'reboot');
  const done = items.filter((i) => i.status !== 'queued' && i.status !== 'running').length;
  return { ok, failed, cancelled, done, total: items.length, reboot: b.items.some((i) => i.status === 'rebootPending') };
}

/** 0..1 across the batch: finished apps plus most of the current one. */
export function batchFraction(b: Batch): number {
  if (!b.items.length) return 1;
  const s = summarize(b);
  const cur = b.items.find((i) => i.status === 'running');
  return Math.min(1, (s.done + (cur?.progress ?? 0) * 0.9) / b.items.length);
}

class BatchStore {
  current = $state<Batch | null>(null);
  cancelling = $state(false);
  /** Steps saved before a restart, waiting to carry on. */
  pending = $state<Pending | null>(null);

  get running(): boolean {
    return this.current?.state === 'running';
  }

  get active(): BatchItem | undefined {
    return this.current?.items.find((i) => i.status === 'running');
  }

  async start(): Promise<() => void> {
    const off = await api.listen<Batch>('batch://update', (b) => {
      // Ignore late events from an older batch.
      if (!this.current || b.id >= this.current.id) this.current = b;
      if (b.state !== 'running') this.cancelling = false;
      if (b.state === 'awaitingReboot') void api.pendingInfo().then((p) => (this.pending = p)).catch(() => {});
    });
    this.current = await api.currentBatch().catch(() => null);
    this.pending = await api.pendingInfo().catch(() => null);
    return off;
  }

  async run(appIds: string[], title?: string | null) {
    this.cancelling = false;
    this.current = await api.startBatch(appIds, title);
  }

  async runSteps(steps: Step[], title?: string | null) {
    this.cancelling = false;
    this.current = await api.startSteps(steps, title);
  }

  async runRecipe(id: string) {
    this.cancelling = false;
    this.current = await api.startRecipe(id);
  }

  async resume() {
    this.cancelling = false;
    this.pending = null;
    try {
      this.current = await api.resumePending();
    } catch (e) {
      // It couldn't start (another batch is running): the steps are still there for later.
      this.pending = await api.pendingInfo().catch(() => null);
      throw e;
    }
  }

  async discard() {
    this.pending = null;
    await api.discardPending();
  }

  async cancel() {
    this.cancelling = true;
    await api.cancelBatch();
  }
}

export const batch = new BatchStore();
