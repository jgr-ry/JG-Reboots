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
  | { type: 'winget'; id: string; scope?: 'user' | 'machine'; installerType?: string }
  | { type: 'link'; url: string }
  | { type: 'githubRelease'; repo: string; asset: string; args: string[]; displayName: string };

export interface App {
  id: string;
  icon?: string;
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
export type ItemStatus = 'queued' | 'running' | 'installed' | 'rebootPending' | 'alreadyInstalled' | 'failed' | 'cancelled' | 'awaitingReboot';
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

export type Step =
  | { type: 'app'; id: string }
  | { type: 'download'; id: string }
  | { type: 'tweak'; id: string; enable: boolean }
  | { type: 'removeAppx'; name: string }
  | { type: 'removeProvisioned'; names: string[] }
  | { type: 'uninstall'; id: string; name: string }
  | { type: 'maintenance'; id: string }
  | { type: 'script'; id: string }
  | { type: 'restore'; path: string }
  | { type: 'reboot' };
export type StepKind = Step['type'];

export interface BatchItem {
  step: Step;
  kind: StepKind;
  refId: string;
  name: string;
  status: ItemStatus;
  phase: Phase | null;
  progress: number | null;
  error: ErrorKind | null;
  code: string | null;
  installerCode: number | null;
  startedMs: number | null;
  finishedMs: number | null;
  note: string | null;
}

export interface Batch {
  id: number;
  title: string | null;
  state: 'running' | 'finished' | 'cancelled' | 'awaitingReboot';
  items: BatchItem[];
  startedMs: number;
  finishedMs: number | null;
  logPath: string | null;
  reportPath: string | null;
  resumedFrom: number | null;
}

export interface Pending {
  fromBatch: number;
  title: string | null;
  steps: Step[];
  savedMs: number;
  restarts: number;
}

// ── Tweaks ──
export type RegValue = number | string;
export interface TweakValue {
  hive: 'HKCU' | 'HKLM';
  key: string;
  name: string;
  on: RegValue;
  default?: RegValue | null;
}
export interface Tweak {
  id: string;
  group: string;
  name: Localized;
  description: Localized;
  restart: 'none' | 'explorer' | 'signOut' | 'reboot';
  minBuild?: number;
  maxBuild?: number;
  recommended?: boolean;
  values: TweakValue[];
  /** Telemetry scheduled tasks this tweak turns off. */
  tasks?: string[];
  on: boolean;
  admin: boolean;
}
export interface AppxApp {
  name: string;
  label: Localized;
  storeId?: string | null;
  optIn?: boolean;
  category: AppxCategory;
  recommended: boolean;
  note?: Localized | null;
  installed: boolean;
}
export type AppxCategory = 'promo' | 'microsoft' | 'xbox' | 'communication' | 'ai' | 'media';
export interface TweaksInfo {
  groups: Category[];
  tweaks: Tweak[];
  appx: AppxApp[];
  win11: boolean;
}
export interface TweakResult {
  id: string;
  ok: boolean;
  message: string;
}
export interface ApplyResult {
  results: TweakResult[];
  restart: 'none' | 'explorer' | 'signout' | 'reboot';
  declined: boolean;
}

// ── Inventory ──
export interface Inventory {
  computer: string;
  os: { name: string; version: string; build: string; arch: string; installDate: string };
  cpu: { name: string; cores: number; threads: number; vendor: string };
  gpus: { name: string; vendor: string; driverVersion: string; driverDate: string }[];
  memoryBytes: number;
  memoryModules: { capacityBytes: number; speedMhz: number; maker: string }[];
  disks: { model: string; sizeBytes: number; media: string; health: string }[];
  volumes: { letter: string; sizeBytes: number; freeBytes: number }[];
  board: { maker: string; product: string; bios: string };
  system: { maker: string; model: string };
  problemDevices: { name: string; class: string; code: number }[];
}
export interface DriverHint {
  kind: 'gpu' | 'chipset' | 'laptop' | 'missing';
  vendor: string;
  target: string;
  appId: string | null;
  url: string | null;
}
export interface InventoryInfo {
  inventory: Inventory;
  hints: DriverHint[];
}

// ── Scripts and recipes ──
export interface Script {
  id: string;
  name: string;
  shell: 'powerShell' | 'cmd';
  body: string;
  admin: boolean;
  timeoutSecs: number;
  createdMs: number;
  updatedMs: number;
}
export interface Recipe {
  id: string;
  name: string;
  description: string;
  steps: Step[];
  createdMs: number;
  updatedMs: number;
}
export type ImportedFile = ({ kind: 'profile' } & Imported) | { kind: 'recipe'; recipe: Recipe; dropped: number };

// ── Backups ──
export interface BackupApp {
  app: string;
  name: string;
  files: number;
  size: number;
  closeFirst: boolean;
}
export interface BackupManifest {
  format: string;
  version: number;
  createdMs: number;
  computer: string;
  appVersion: string;
  own: string[];
  installedApps: string[];
  tweaksOn: string[];
  apps: { app: string; closeFirst: boolean; entries: unknown[] }[];
}
export interface RestoreResult {
  files: { restored: string[]; keptAside: string[]; failed: string[] };
  profiles: number;
  recipes: number;
  scripts: number;
}

// ── History, cache, diagnostics ──
export interface HistoryEntry {
  batchId: number;
  title: string | null;
  startedMs: number;
  finishedMs: number | null;
  state: Batch['state'];
  ok: number;
  failed: number;
  cancelled: number;
  items: { kind: StepKind; refId: string; name: string; status: ItemStatus; error: ErrorKind | null }[];
  logPath: string | null;
  reportPath: string | null;
}
export interface Computer {
  id: string;
  name: string;
  os: string;
  firstSeenMs: number;
  lastSeenMs: number;
  entries: HistoryEntry[];
}
export interface HistoryInfo {
  computers: Computer[];
  current: string;
}
export interface CacheEntry {
  appId: string;
  version: string;
  file: string;
  sha256: string;
  size: number;
  installerType: string;
  switches: string[];
  downloadedMs: number;
}
export interface CacheInfo {
  dir: string;
  entries: CacheEntry[];
  total: number;
}
export interface Check {
  id: 'winget' | 'wingetDownload' | 'sources' | 'network' | 'disk' | 'pendingReboot' | 'admin' | 'webview2' | 'windows';
  level: 'ok' | 'warn' | 'fail' | 'info';
  value: string;
}
export interface LogFile {
  path: string;
  name: string;
  size: number;
}
export interface UpdatesInfo {
  current: string;
  supported: boolean;
  /** This copy can install its updates by itself (not a portable one). */
  automatic: boolean;
}
export interface UpdateAvailable {
  version: string;
  notes: string | null;
  date: string | null;
  /** It is being downloaded and will install itself when nobody is using the PC. */
  auto?: boolean;
}

// Cleanup: desktop programs and antivirus
export interface Program {
  id: string;
  name: string;
  publisher: string;
  version: string;
  size: number;
  installDate: string;
  machine: boolean;
  msi: boolean;
  silent: boolean;
  bloat: string | null;
  antivirus: string | null;
  hardware: boolean;
}
export type BloatCategory = 'antivirus' | 'trial' | 'oem' | 'games' | 'promo' | 'microsoft';
export interface BloatEntry {
  id: string;
  label: Localized;
  namePattern: string;
  publisherPattern?: string | null;
  category: BloatCategory;
  recommended: boolean;
  method?: string | null;
  note?: Localized | null;
}
export interface AntivirusVendor {
  vendor: string;
  namePatterns: string[];
  removalTool?: string | null;
  removalToolUrl?: string | null;
  note?: Localized | null;
}
export interface AntivirusProduct {
  name: string;
  enabled: boolean;
  upToDate: boolean;
  defender: boolean;
  vendor: string | null;
  programs: string[];
}
export interface DefenderStatus {
  mode: string;
  realTime: boolean;
  tamperProtected: boolean;
}
export interface CleanupInfo {
  programs: Program[];
  security: { products: AntivirusProduct[]; defender: DefenderStatus | null };
  bloat: { format: string; version: number; protect: string[]; antivirus: AntivirusVendor[]; programs: BloatEntry[] };
}

export interface MaintenanceAction {
  id: string;
  group: string;
  name: Localized;
  description: Localized;
  admin: boolean;
  script: string;
  measure?: string;
  reboot: boolean;
  recommended: boolean;
  minutes: string | null;
  timeoutSecs: number;
  note?: Localized;
  /** Can go in a recipe (not what deletes for good or cuts the network). */
  recipe: boolean;
}
export interface MaintenanceCatalog {
  format: string;
  version: number;
  groups: { id: string; icon: string; name: Localized }[];
  actions: MaintenanceAction[];
}
export interface PowerPlan {
  guid: string;
  name: string;
  active: boolean;
}
export interface PowerInfo {
  plans: PowerPlan[];
  hibernation: boolean;
  laptop: boolean;
  hiberfileBytes: number;
}
export type StartupLocation = 'userRun' | 'machineRun' | 'machineRun32' | 'userFolder' | 'commonFolder';
export interface StartupItem {
  location: StartupLocation;
  name: string;
  command: string;
  enabled: boolean;
  description: string;
  publisher: string;
  path: string;
}

/** Where an installed catalog app is. */
export interface AppLocation {
  id: string;
  folder: string | null;
  exe: string | null;
  /** Start menu id: opens the app like the Start menu does. */
  appId: string | null;
  shortcut: string | null;
}

export type HealthLevel = 'good' | 'warning' | 'bad' | 'unknown';
export interface DiskHealth {
  deviceId: string;
  model: string;
  serial: string;
  firmware: string;
  sizeBytes: number | null;
  /** 3 HDD, 4 SSD, 0 unknown. */
  mediaType: number | null;
  /** 17 NVMe, 11 SATA, 7 USB… */
  busType: number | null;
  spindleSpeed: number | null;
  healthStatus: number | null;
  operationalStatus: number[];
  lifeRemainingPct: number | null;
  lifeSource: string;
  temperatureC: number | null;
  powerOnHours: number | null;
  tbWritten: number | null;
  nvme: {
    criticalWarning: number | null;
    availableSparePct: number | null;
    availableSpareThresholdPct: number | null;
    percentageUsed: number | null;
    tbRead: number | null;
    tbWritten: number | null;
    powerCycles: number | null;
    powerOnHours: number | null;
    unsafeShutdowns: number | null;
    mediaErrors: number | null;
  } | null;
  counters: { wearPct: number | null; readErrorsUncorrected: number | null; writeErrorsUncorrected: number | null; startStopCycleCount: number | null } | null;
  ata: { reallocatedSectors: number | null; pendingSectors: number | null; offlineUncorrectable: number | null; powerCyclesRaw: number | null; lifeAttrId: string; belowThreshold: string[] } | null;
  ataPredictFailure: boolean | null;
  detailed: boolean;
  verdict: { level: HealthLevel; reasons: string[]; partial: boolean; temperatureLimitC: number };
}
/** What the health scripts read; every section may be null when its queries failed. */
export interface HealthUser {
  system?: {
    caption?: string;
    editionId?: string;
    displayVersion?: string;
    build?: number;
    ubr?: number;
    isWindows11?: boolean;
    uptimeHours?: number;
    lastBoot?: string;
    fastStartupEnabled?: boolean | null;
    lastUpdateInstalled?: string | null;
    daysSinceLastUpdate?: number | null;
    pcSystemType?: number;
  } | null;
  platform?: {
    firmwareType?: 'UEFI' | 'BIOS' | null;
    secureBootEnabled?: boolean | null;
    tpm?: { present?: boolean; version?: string | null } | null;
    virtualization?: { firmwareEnabled?: boolean; hypervisorPresent?: boolean } | null;
    deviceGuard?: { vbsStatus?: number; servicesRunning?: number[] } | null;
    bitlockerShell?: { drive: string; shellProtection: number | null }[];
    activation?: { licenseStatus?: number; name?: string | null; description?: string | null; channel?: string | null } | null;
  } | null;
  cpuRamGpu?: {
    cpus?: { name?: string; socket?: string; cores?: number; threads?: number; baseClockMHz?: number; l2CacheKB?: number; l3CacheKB?: number; loadPct?: number }[];
    ram?: {
      totalVisibleBytes?: number;
      freeBytes?: number;
      slotsTotal?: number | null;
      slotsUsed?: number;
      maxCapacityBytes?: number | null;
      modules?: {
        slot?: string;
        capacityBytes?: number;
        manufacturer?: string;
        partNumber?: string;
        speedMTs?: number;
        configuredMTs?: number;
        ratedFromPartNumberMTs?: number | null;
        xmpLikelyOff?: boolean | null;
        smbiosMemoryType?: number;
      }[];
    };
    gpus?: { name?: string; vramBytes?: number | null; driverAgeDays?: number | null; currentWidth?: number; currentHeight?: number; currentRefreshHz?: number }[];
  } | null;
  monitors?: {
    monitors?: {
      name?: string | null;
      manufacturerCode?: string | null;
      diagonalInchesApprox?: number | null;
      year?: number | null;
      width?: number | null;
      height?: number | null;
      refreshHz?: number | null;
      maxRefreshHzAtThisResolution?: number | null;
      primary?: boolean | null;
      videoOutputTechnology?: number | null;
    }[];
  } | null;
  network?: {
    adapters?: {
      name?: string;
      description?: string;
      status?: string;
      ndisPhysicalMedium?: number;
      linkSpeed?: string;
      ipv4?: string[];
      gateway?: string;
      dns?: string[];
      networkName?: string | null;
      ipv4Connectivity?: string | null;
    }[];
  } | null;
  battery?: {
    present?: boolean;
    chargePct?: number;
    designCapacityMWh?: number | null;
    fullChargeCapacityMWh?: number | null;
    healthPct?: number | null;
    cycleCount?: number | null;
  } | null;
  temperatures?: { nvidia?: { name?: string; temperatureC?: number | null; utilizationPct?: number | null; fanPct?: number | null; powerW?: number | null }[] } | null;
}
export interface HealthAdmin {
  battery?: HealthUser['battery'];
  platform?: {
    tpm?: { present?: boolean; ready?: boolean; specVersion?: string | null; manufacturer?: string | null } | null;
    secureBoot?: { supported?: boolean; enabled?: boolean } | null;
    bitlocker?: { mountPoint?: string; protectionStatus?: string; volumeStatus?: string; encryptionPercentage?: number }[];
  } | null;
}
export interface Health {
  disks: DiskHealth[];
  user: HealthUser;
  admin: HealthAdmin | null;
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
  loadIcons: boolean;
  useCache: boolean;
  reports: boolean;
  restorePoint: boolean;
  checkUpdates: boolean;
  autoUpdate: boolean;
  seenVersion: string;
}

export interface SystemInfo {
  os: 'windows' | 'macos' | 'linux';
  version: string;
  mica: boolean;
  locale: string | null;
  logsDir: string;
  dataDir: string;
  portable: boolean;
  resume: boolean;
  build: number;
  win11: boolean;
  computer: string;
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
  /** Native file dialogs. Null when cancelled. */
  pickSave(defaultName: string, ext: string, label: string): Promise<string | null>;
  pickOpen(ext: string, label: string): Promise<string | null>;
  pickFolder(): Promise<string | null>;

  getCatalog(): Promise<Catalog>;
  detectInstalled(): Promise<Detection>;
  wingetInfo(): Promise<WingetInfo>;
  systemInfo(): Promise<SystemInfo>;
  /** Cached icons now; the rest arrive as `icons://update` events. */
  appIcons(): Promise<Record<string, string>>;

  listProfiles(): Promise<ProfilesInfo>;
  saveProfile(id: string | null, name: string, apps: string[]): Promise<Profile>;
  deleteProfile(id: string): Promise<void>;
  exportProfile(id: string, path: string): Promise<void>;
  importFile(path: string): Promise<ImportedFile>;

  startBatch(appIds: string[], title?: string | null): Promise<Batch>;
  startSteps(steps: Step[], title?: string | null): Promise<Batch>;
  startRecipe(id: string): Promise<Batch>;
  cancelBatch(): Promise<void>;
  currentBatch(): Promise<Batch | null>;
  pendingInfo(): Promise<Pending | null>;
  resumePending(): Promise<Batch>;
  discardPending(): Promise<void>;
  rebootNow(): Promise<void>;

  getTweaks(): Promise<TweaksInfo>;
  applyTweaks(changes: { id: string; enable: boolean }[], removeAppx: string[]): Promise<ApplyResult>;
  restartExplorer(): Promise<void>;

  /** Which parts of the macOS theme are on. */
  themeStatus(): Promise<ThemeStatus>;
  /** Turns parts of the macOS theme on or off; the folder icon asks for administrator. */
  applyTheme(parts: ThemePart[], enable: boolean): Promise<ThemeStatus>;
  /** Cursor packs inside a folder the user picked. */
  findCursorPacks(dir: string): Promise<CursorPack[]>;
  /** Copies and applies one of the user's cursor packs; turning cursors off undoes it. */
  applyCursorPack(dir: string): Promise<ThemeStatus>;

  getInventory(refresh: boolean): Promise<InventoryInfo>;
  /** Disk wear, battery, TPM, RAM slots, monitors… as the user. */
  getHealth(refresh: boolean): Promise<Health>;
  /** The full check as administrator (one UAC prompt). */
  getHealthAdmin(): Promise<Health>;
  /** Where these installed apps are (folder, program, Start menu entry). */
  locateApps(ids: string[]): Promise<AppLocation[]>;
  openApp(id: string): Promise<void>;
  revealApp(id: string): Promise<void>;
  /** Puts a shortcut on the desktop; returns its path. */
  appDesktopShortcut(id: string): Promise<string>;
  openSystemPage(page: 'deviceManager' | 'windowsUpdate' | 'appInstaller' | 'restore' | 'storage' | 'security' | 'apps' | 'display' | 'activation' | 'power' | 'updates' | 'deviceSecurity' | `store:${string}`): Promise<void>;
  /** Installed desktop programs (junk flagged) and antivirus. Takes a few seconds. */
  cleanupInfo(): Promise<CleanupInfo>;
  getBloat(): Promise<CleanupInfo['bloat']>;
  getMaintenance(): Promise<MaintenanceCatalog>;
  /** Bytes each cleaning action would free (as far as the user can see). */
  measureMaintenance(): Promise<Record<string, number>>;
  getPower(): Promise<PowerInfo>;
  setPowerPlan(guid: string): Promise<void>;
  addPowerPlan(kind: 'high' | 'ultimate'): Promise<void>;
  setHibernation(enable: boolean): Promise<void>;
  listStartup(): Promise<StartupItem[]>;
  setStartup(location: StartupLocation, name: string, enable: boolean): Promise<void>;

  listScripts(): Promise<Script[]>;
  saveScript(script: Script): Promise<Script>;
  deleteScript(id: string): Promise<void>;
  listRecipes(): Promise<Recipe[]>;
  saveRecipe(recipe: Recipe): Promise<Recipe>;
  deleteRecipe(id: string): Promise<void>;
  exportRecipe(id: string, path: string): Promise<void>;

  backupInfo(): Promise<BackupApp[]>;
  createBackup(path: string, apps: string[]): Promise<BackupManifest>;
  readBackup(path: string): Promise<BackupManifest>;
  restoreBackup(path: string, apps: string[], own: boolean): Promise<RestoreResult>;

  listHistory(): Promise<HistoryInfo>;
  forgetComputer(id: string): Promise<void>;
  openDataFile(path: string): Promise<void>;

  cacheInfo(): Promise<CacheInfo>;
  cacheRemove(id: string): Promise<void>;
  cacheClear(): Promise<void>;

  runDiagnostics(): Promise<Check[]>;
  repairWingetSources(): Promise<void>;
  exportDiagnostics(path: string): Promise<void>;
  portableInfo(): Promise<{ portable: boolean; exe: string; dataDir: string }>;
  makePortable(dir: string): Promise<string>;

  readLog(path: string): Promise<string>;
  listLogs(): Promise<LogFile[]>;
  openFolder(which: 'logs' | 'reports' | 'cache' | 'data'): Promise<void>;
  openAppUrl(url: string): Promise<void>;

  getSettings(): Promise<Settings>;
  setSettings(s: Settings): Promise<Settings>;

  updateInfo(): Promise<UpdatesInfo>;
  updateCheck(): Promise<UpdateAvailable | null>;
  updateInstall(): Promise<void>;
  /** Whether restarting the app now would lose something. */
  updateHold(hold: boolean): Promise<void>;
  /** How many commands are still running. */
  running(): number;
}

export type ThemePart = 'sounds' | 'cursors' | 'icons' | 'folderIcons';
export type ThemeStatus = Record<ThemePart, boolean> & {
  /** The cursor scheme in use (null for Windows' own). */
  cursorScheme?: string | null;
};
/** A cursor pack the user already has (a folder with its install.inf). */
export interface CursorPack {
  name: string;
  dir: string;
  files: string[];
}

export interface WindowsMod {
  id: string;
  name: string;
  kind: 'playbook' | 'isoBuilder' | 'tool';
  level: 'easy' | 'medium' | 'advanced';
  defender: 'kept' | 'optional' | 'offByDefault';
  site: string;
  github: string;
  windows: Localized;
  summary: Localized;
  risk: Localized;
  reversible: Localized;
}
