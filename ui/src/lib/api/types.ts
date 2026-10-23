// The contract between the UI and the engine (crates/jgrapp). Kept in step with docs/API.md.

export type Localized = Record<string, string> & { es: string; en: string };

export interface Category {
  id: string;
  icon: string;
  name: Localized;
}

export interface Pack {
  id: string;
  icon: string;
  name: Localized;
  description: Localized;
  apps: string[];
}

export type Source =
  | { type: 'winget'; id: string; scope?: 'user' | 'machine' }
  | { type: 'tauriUpdater'; manifest: string; pubkey: string; displayName: string; args: string[] }
  | { type: 'link'; url: string };

export interface App {
  id: string;
  name: string;
  publisher: string;
  category: string;
  homepage: string;
  description: Localized;
  source: Source;
  color: string;
  tags: string[];
  interactive?: boolean;
  note?: Localized;
}

export interface Catalog {
  format: 'jgr-catalog';
  version: number;
  updated: string;
  categories: Category[];
  packs: Pack[];
  apps: App[];
}

export interface WingetInfo {
  available: boolean;
  version: string | null;
}

export interface Detection {
  winget: WingetInfo;
  installed: string[];
}

export interface Profile {
  id: string;
  name: string;
  apps: string[];
  createdMs: number;
  updatedMs: number;
}

export interface ProfilesInfo {
  profiles: Profile[];
  warning: string | null;
}

export interface Imported {
  profile: Profile;
  unknown: string[];
}

export type Phase = 'preparing' | 'downloading' | 'verifying' | 'installing';
export type ItemStatus = 'queued' | 'running' | 'installed' | 'rebootPending' | 'alreadyInstalled' | 'failed' | 'cancelled';
export type ErrorKind =
  | 'wingetMissing'
  | 'notFound'
  | 'noApplicableInstaller'
  | 'network'
  | 'integrityCheck'
  | 'diskFull'
  | 'inUse'
  | 'blocked'
  | 'cancelled'
  | 'dependency'
  | 'rebootRequiredFirst'
  | 'installerFailed'
  | 'unknown';

export interface BatchItem {
  appId: string;
  name: string;
  status: ItemStatus;
  phase: Phase | null;
  progress: number | null;
  error: ErrorKind | null;
  code: string | null;
  installerCode: number | null;
  startedMs: number | null;
  finishedMs: number | null;
}

export interface Batch {
  id: number;
  state: 'running' | 'finished' | 'cancelled';
  items: BatchItem[];
  startedMs: number;
  finishedMs: number | null;
  logPath: string | null;
}

export type Theme = 'system' | 'light' | 'dark';
export type Language = 'system' | 'es' | 'en';
export type Accent = 'blue' | 'purple' | 'pink' | 'red' | 'orange' | 'yellow' | 'green' | 'graphite';

export interface Settings {
  theme: Theme;
  language: Language;
  accent: Accent;
  showInstalled: boolean;
  keepLogs: number;
  setupDone: boolean;
}

export interface SystemInfo {
  os: 'windows' | 'macos' | 'linux';
  version: string;
  mica: boolean;
  locale: string | null;
  logsDir: string;
}

/** Errors the engine returns (jgrcore::Error). */
export interface EngineError {
  kind: 'io' | 'catalog' | 'profile' | 'busy' | 'other';
  message?: string;
}

export interface WindowApi {
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  close(): Promise<void>;
  isMaximized(): Promise<boolean>;
  onResized(cb: () => void): Promise<() => void>;
}

export interface Backend {
  isMock: boolean;
  window: WindowApi;
  listen<T>(event: string, cb: (payload: T) => void): Promise<() => void>;

  getCatalog(): Promise<Catalog>;
  detectInstalled(): Promise<Detection>;
  wingetInfo(): Promise<WingetInfo>;

  listProfiles(): Promise<ProfilesInfo>;
  saveProfile(id: string | null, name: string, apps: string[]): Promise<Profile>;
  deleteProfile(id: string): Promise<void>;
  /** Asks where to save, then writes the .jgr. Returns false if the user cancelled. */
  exportProfile(id: string, suggestedName: string): Promise<boolean>;
  /** Asks for a .jgr and imports it. Null if the user cancelled. */
  importProfile(): Promise<Imported | null>;

  startBatch(appIds: string[]): Promise<Batch>;
  cancelBatch(): Promise<void>;
  currentBatch(): Promise<Batch | null>;

  readLog(path: string): Promise<string>;
  openLogsFolder(): Promise<void>;
  openAppUrl(url: string): Promise<void>;

  getSettings(): Promise<Settings>;
  setSettings(s: Settings): Promise<Settings>;
  systemInfo(): Promise<SystemInfo>;
}
