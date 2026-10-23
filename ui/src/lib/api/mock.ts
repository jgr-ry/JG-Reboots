// In-browser backend for `npm run dev`: the real catalog, fake installs. Lets the UI be
// built and reviewed without Windows. Nothing here ships in the Tauri build's behaviour.
import catalogJson from '../../../../catalog/catalog.json';
import type {
  Backend,
  Batch,
  BatchItem,
  Catalog,
  Detection,
  ErrorKind,
  Imported,
  Profile,
  Settings,
  SystemInfo,
} from './types';

const catalog = catalogJson as unknown as Catalog;
const INSTALLED = ['7zip', 'discord', 'vscode'];
/** Scripted results so every state can be seen. */
const SCRIPT: Record<string, { status: BatchItem['status']; error?: ErrorKind; code?: string; installerCode?: number }> = {
  battlenet: { status: 'failed', error: 'installerFailed', code: '0x8A150006', installerCode: 1 },
  docker: { status: 'rebootPending' },
  'ea-app': { status: 'failed', error: 'network', code: '0x8A150008' },
};

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function load<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(key);
    return v ? (JSON.parse(v) as T) : fallback;
  } catch {
    return fallback;
  }
}
function store(key: string, v: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(v));
  } catch {
    /* private mode */
  }
}

export function createMockBackend(): Backend {
  const listeners = new Map<string, Set<(p: unknown) => void>>();
  const emit = (event: string, payload: unknown) => listeners.get(event)?.forEach((cb) => cb(structuredClone(payload)));

  let settings: Settings = load('jgr.settings', {
    theme: 'system',
    language: 'system',
    accent: 'blue',
    showInstalled: true,
    keepLogs: 30,
    setupDone: true,
  } as Settings);
  const now = Date.now();
  let profiles: Profile[] = load('jgr.profiles', [
    { id: 'p1', name: 'PC de casa', apps: ['chrome', 'astra-zip', 'vlc', 'spotify', 'discord', 'steam'], createdMs: now - 864e5 * 9, updatedMs: now - 864e5 * 2 },
    { id: 'p2', name: 'Portátil trabajo', apps: ['firefox', 'git', 'vscode', 'nodejs', 'python', 'windows-terminal', 'powertoys'], createdMs: now - 864e5 * 30, updatedMs: now - 864e5 * 30 },
  ]);
  let batch: Batch | null = null;
  let cancelled = false;
  let nextBatch = 1;
  const logs = new Map<string, string>();

  async function runBatch(b: Batch) {
    const log: string[] = [`JG Reboots (demo) · ${new Date().toLocaleString()}`, ''];
    for (const it of b.items) {
      if (cancelled) break;
      it.status = 'running';
      it.phase = 'preparing';
      it.startedMs = Date.now();
      emit('batch://update', b);
      await sleep(450);
      const scripted = SCRIPT[it.appId];
      if (INSTALLED.includes(it.appId)) {
        Object.assign(it, { status: 'alreadyInstalled', phase: null, progress: null, code: '0x8A150061', finishedMs: Date.now() });
        log.push(`── ${it.name} · ALREADY INSTALLED`, '');
        emit('batch://update', b);
        continue;
      }
      it.phase = 'downloading';
      const steps = 12 + Math.floor(Math.random() * 10);
      for (let s = 1; s <= steps && !cancelled; s++) {
        it.progress = s / steps;
        emit('batch://update', b);
        await sleep(110);
      }
      if (cancelled) break;
      it.phase = 'installing';
      it.progress = null;
      emit('batch://update', b);
      await sleep(900 + Math.random() * 700);
      Object.assign(it, {
        status: scripted?.status ?? 'installed',
        error: scripted?.error ?? null,
        code: scripted?.code ?? null,
        installerCode: scripted?.installerCode ?? null,
        phase: null,
        progress: null,
        finishedMs: Date.now(),
      });
      log.push(`── ${it.name} · ${it.status.toUpperCase()}${it.code ? ` · ${it.code}` : ''}`, `$ winget install --id … --exact --silent`, '');
      emit('batch://update', b);
    }
    for (const it of b.items) {
      if (it.status === 'queued' || it.status === 'running') Object.assign(it, { status: 'cancelled', error: 'cancelled', phase: null, progress: null });
    }
    b.state = cancelled ? 'cancelled' : 'finished';
    b.finishedMs = Date.now();
    logs.set(b.logPath!, log.join('\n'));
    emit('batch://update', b);
  }

  return {
    isMock: true,
    window: {
      minimize: async () => {},
      toggleMaximize: async () => {},
      close: async () => {},
      isMaximized: async () => false,
      onResized: async () => () => {},
    },
    async listen(event, cb) {
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event)!.add(cb as (p: unknown) => void);
      return () => listeners.get(event)?.delete(cb as (p: unknown) => void);
    },

    getCatalog: async () => structuredClone(catalog),
    async detectInstalled(): Promise<Detection> {
      await sleep(700);
      return { winget: { available: true, version: '1.12.350' }, installed: [...INSTALLED] };
    },
    wingetInfo: async () => ({ available: true, version: '1.12.350' }),

    listProfiles: async () => ({ profiles: structuredClone(profiles), warning: null }),
    async saveProfile(id, name, apps) {
      const t = Date.now();
      const clean = apps.filter((a, i) => apps.indexOf(a) === i && catalog.apps.some((x) => x.id === a && x.source.type !== 'link'));
      if (!name.trim()) throw { kind: 'profile', message: 'the profile needs a name' };
      if (!clean.length) throw { kind: 'profile', message: 'a profile needs at least one app' };
      let p = profiles.find((x) => x.id === id);
      if (p) Object.assign(p, { name: name.trim(), apps: clean, updatedMs: t });
      else {
        p = { id: 'p' + t.toString(16), name: name.trim(), apps: clean, createdMs: t, updatedMs: t };
        profiles = [...profiles, p];
      }
      store('jgr.profiles', profiles);
      return structuredClone(p);
    },
    async deleteProfile(id) {
      profiles = profiles.filter((p) => p.id !== id);
      store('jgr.profiles', profiles);
    },
    async exportProfile() {
      await sleep(300);
      return true;
    },
    async importProfile(): Promise<Imported> {
      await sleep(300);
      const p = await this.saveProfile(null, 'Importado', ['chrome', 'vlc', 'steam']);
      return { profile: p, unknown: ['app-de-otra-version'] };
    },

    async startBatch(appIds) {
      if (batch?.state === 'running') throw { kind: 'busy' };
      const apps = appIds.map((id) => catalog.apps.find((a) => a.id === id)!).filter((a) => a && a.source.type !== 'link');
      const ordered = [...apps.filter((a) => !a.interactive), ...apps.filter((a) => a.interactive)];
      const id = nextBatch++;
      batch = {
        id,
        state: 'running',
        startedMs: Date.now(),
        finishedMs: null,
        logPath: `C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\logs\\demo_${id}.log`,
        items: ordered.map((a) => ({
          appId: a.id,
          name: a.name,
          status: 'queued',
          phase: null,
          progress: null,
          error: null,
          code: null,
          installerCode: null,
          startedMs: null,
          finishedMs: null,
        })),
      };
      cancelled = false;
      void runBatch(batch);
      return structuredClone(batch);
    },
    async cancelBatch() {
      cancelled = true;
    },
    currentBatch: async () => (batch ? structuredClone(batch) : null),

    readLog: async (path) => logs.get(path) ?? '(demo) Este registro aún no existe.',
    openLogsFolder: async () => {},
    async openAppUrl(url) {
      window.open(url, '_blank', 'noopener');
    },

    getSettings: async () => ({ ...settings }),
    async setSettings(s) {
      settings = { ...s };
      store('jgr.settings', settings);
      return { ...settings };
    },
    systemInfo: async (): Promise<SystemInfo> => ({
      os: 'windows',
      version: '0.1.0',
      mica: false,
      locale: navigator.language,
      logsDir: 'C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\logs',
    }),
  };
}
