// In-browser backend for `npm run dev`: the real catalogs, a fake PC. Lets the UI be built
// and reviewed without Windows. Nothing here is used by the Tauri build.
import catalogJson from '../../../../catalog/catalog.json';
import tweaksJson from '../../../../catalog/tweaks.json';
import configsJson from '../../../../catalog/configs.json';
import bloatJson from '../../../../catalog/bloat.json';
import maintenanceJson from '../../../../catalog/maintenance.json';
import type {
  CleanupInfo,
  ThemeStatus,
  Program,
  ApplyResult,
  Backend,
  BackupManifest,
  Batch,
  BatchItem,
  CacheEntry,
  Catalog,
  Check,
  Detection,
  ErrorKind,
  HistoryEntry,
  ImportedFile,
  InventoryInfo,
  AppLocation,
  DiskHealth,
  Health,
  HealthAdmin,
  HealthUser,
  MaintenanceCatalog,
  PowerInfo,
  StartupItem,
  Pending,
  Profile,
  Recipe,
  Script,
  Settings,
  Step,
  SystemInfo,
  TweaksInfo,
} from './types';

const catalog = catalogJson as unknown as Catalog;
const tweakCat = tweaksJson as unknown as Omit<TweaksInfo, 'win11'> & { tweaks: Omit<TweaksInfo['tweaks'][number], 'on' | 'admin'>[] };
// Icons fetched by the live test (`JGR_ICON_DUMP`), only when present locally.
// Loaded lazily so it never ends up in the app's own bundle.
const iconFiles = import.meta.glob('./mock-icons.json', { import: 'default' }) as Record<string, () => Promise<Record<string, string>>>;
const mockIcons = async (): Promise<Record<string, string>> => (await Object.values(iconFiles)[0]?.()) ?? {};

const bloatCat = bloatJson as unknown as CleanupInfo['bloat'];
const maintenanceCat = maintenanceJson as unknown as MaintenanceCatalog;

/** The demo PC's power plans and startup apps. */
const power: PowerInfo = {
  plans: [
    { guid: '381b4222-f694-41f0-9685-ff5bb260df2e', name: 'Equilibrado', active: true },
    { guid: 'a1841308-3541-4fab-bc81-f71556f20b4a', name: 'Economizador', active: false },
  ],
  hibernation: true,
  laptop: false,
  hiberfileBytes: 34359738368,
};
const POWER_NAMES = { high: ['8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c', 'Alto rendimiento'], ultimate: ['5d3f1c2e-7a40-4b8e-9f21-0c6b2d9e8a17', 'Máximo rendimiento'] } as const;
let startup: StartupItem[] = [
  { location: 'userRun', name: 'Discord', command: '"C:\\Users\\Jose\\AppData\\Local\\Discord\\Update.exe" --processStart Discord.exe', enabled: true, description: 'Discord', publisher: 'Discord Inc.', path: '' },
  { location: 'userRun', name: 'Steam', command: '"C:\\Program Files (x86)\\Steam\\steam.exe" -silent', enabled: true, description: 'Steam', publisher: 'Valve Corporation', path: '' },
  { location: 'userRun', name: 'Spotify', command: '"C:\\Users\\Jose\\AppData\\Roaming\\Spotify\\Spotify.exe" /background', enabled: false, description: 'Spotify', publisher: 'Spotify Ltd', path: '' },
  { location: 'userRun', name: 'EpicGamesLauncher', command: '"C:\\Program Files (x86)\\Epic Games\\Launcher\\Portal\\Binaries\\Win64\\EpicGamesLauncher.exe" -silent', enabled: true, description: 'Epic Games Launcher', publisher: 'Epic Games, Inc.', path: '' },
  { location: 'machineRun', name: 'SecurityHealth', command: '%windir%\\system32\\SecurityHealthSystray.exe', enabled: true, description: 'Windows Security notification icon', publisher: 'Microsoft Corporation', path: '' },
  { location: 'machineRun', name: 'RtkAudUService', command: '"C:\\Windows\\System32\\DriverStore\\FileRepository\\realtekservice.inf_amd64\\RtkAudUService64.exe" -background', enabled: true, description: 'Realtek HD Audio Universal Service', publisher: 'Realtek Semiconductor', path: '' },
  { location: 'machineRun32', name: 'Adobe Acrobat Synchronizer', command: '"C:\\Program Files\\Adobe\\Acrobat DC\\Acrobat\\AdobeCollabSync.exe"', enabled: true, description: 'Adobe Acrobat Synchronizer', publisher: 'Adobe Inc.', path: '' },
  { location: 'userFolder', name: 'Send to OneNote.lnk', command: '"C:\\Program Files\\Microsoft Office\\root\\Office16\\ONENOTEM.EXE" /tsr', enabled: false, description: 'Send to OneNote Tool', publisher: 'Microsoft Corporation', path: '' },
];
const MEASURES: Record<string, number> = { 'temp-user': 1288490188, 'temp-windows': 214748364, 'windows-update-cache': 3221225472, thumbnails: 94371840, 'error-reports': 52428800, 'recycle-bin': 734003200, 'shader-cache': 1395864371 };
const HKLM = 'HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\';
const HKLM32 = 'HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\';
const HKCU = 'HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\';
/** A new laptop with the usual extras. `bloat`/`antivirus` are filled from bloat.json. */
const DEMO_PROGRAMS: Omit<Program, 'bloat' | 'antivirus' | 'hardware'>[] = [
  { id: HKLM + '{8C5E7F11-0A46-4B7A-9B2E-6E1C5A0F2D11}', name: 'McAfee LiveSafe', publisher: 'McAfee, LLC', version: '16.0 R148', size: 412_000_000, installDate: '20260930', machine: true, msi: false, silent: false },
  { id: HKLM32 + 'McAfee WebAdvisor', name: 'McAfee WebAdvisor', publisher: 'McAfee, LLC', version: '4.1.1.890', size: 38_000_000, installDate: '20260930', machine: true, msi: false, silent: false },
  { id: HKLM32 + 'WildTangent wildgames Master Uninstall', name: 'WildTangent Games', publisher: 'WildTangent', version: '1.1.1.83', size: 1_200_000, installDate: '20260930', machine: true, msi: false, silent: true },
  { id: HKLM + 'ExpressVPN', name: 'ExpressVPN', publisher: 'ExpressVPN', version: '12.84.0', size: 210_000_000, installDate: '20260930', machine: true, msi: false, silent: false },
  { id: HKLM32 + '{6C5D0D25-31AF-4B6F-8E0C-0B1F7C1A7A2D}', name: 'Booking.com', publisher: 'Booking.com', version: '1.0', size: 120_000, installDate: '20260930', machine: true, msi: true, silent: true },
  { id: HKLM32 + 'Dropbox 25 GB', name: 'Dropbox 25 GB', publisher: 'Dropbox, Inc.', version: '1.0', size: 900_000, installDate: '20260930', machine: true, msi: false, silent: true },
  { id: HKCU + 'OneDriveSetup.exe', name: 'Microsoft OneDrive', publisher: 'Microsoft Corporation', version: '25.164.0824.0003', size: 312_000_000, installDate: '', machine: false, msi: false, silent: false },
  { id: HKLM + 'Google Chrome', name: 'Google Chrome', publisher: 'Google LLC', version: '156.0.8078.48', size: 680_000_000, installDate: '20261101', machine: true, msi: false, silent: false },
  { id: HKLM + 'VLC media player', name: 'VLC media player', publisher: 'VideoLAN', version: '3.0.24', size: 170_000_000, installDate: '20261101', machine: true, msi: false, silent: true },
  { id: HKLM + '{B7E5E12F-4A9C-4A3B-8F55-7C3B6E0E1A44}', name: 'Realtek Audio Driver', publisher: 'Realtek Semiconductor Corp.', version: '6.0.9581.1', size: 64_000_000, installDate: '20260930', machine: true, msi: true, silent: true },
  { id: HKLM + 'Lenovo Vantage', name: 'Lenovo Vantage Service', publisher: 'Lenovo Group Ltd.', version: '4.2.43.0', size: 95_000_000, installDate: '20260930', machine: true, msi: false, silent: true },
];

const INSTALLED = ['7zip', 'discord', 'vscode'];
/** Scripted results so every state can be seen. */
const SCRIPT: Record<string, { status: BatchItem['status']; error?: ErrorKind; code?: string; installerCode?: number }> = {
  battlenet: { status: 'failed', error: 'installerFailed', code: '0x8A150006', installerCode: 1 },
  docker: { status: 'rebootPending' },
  'ea-app': { status: 'failed', error: 'network', code: '0x8A150008' },
};

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const now = Date.now();
const day = 864e5;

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

const INVENTORY: InventoryInfo = {
  inventory: {
    computer: 'JOSE-PC',
    os: { name: 'Microsoft Windows 11 Pro', version: '10.0.26100', build: '26100', arch: '64 bits', installDate: '2026-10-22' },
    cpu: { name: 'AMD Ryzen 7 7800X3D 8-Core Processor', cores: 8, threads: 16, vendor: 'amd' },
    gpus: [{ name: 'NVIDIA GeForce RTX 4070 SUPER', vendor: 'nvidia', driverVersion: '32.0.15.6094', driverDate: '2026-09-01' }],
    memoryBytes: 34359738368,
    memoryModules: [
      { capacityBytes: 17179869184, speedMhz: 6000, maker: 'Kingston' },
      { capacityBytes: 17179869184, speedMhz: 6000, maker: 'Kingston' },
    ],
    disks: [
      { model: 'Samsung SSD 990 PRO 2TB', sizeBytes: 2000398934016, media: 'SSD', health: 'Healthy' },
      { model: 'WDC WD40EZAZ', sizeBytes: 4000787030016, media: 'HDD', health: 'Healthy' },
    ],
    volumes: [
      { letter: 'C:', sizeBytes: 1999000000000, freeBytes: 1712000000000 },
      { letter: 'D:', sizeBytes: 4000000000000, freeBytes: 2950000000000 },
    ],
    board: { maker: 'ASUSTeK COMPUTER INC.', product: 'ROG STRIX B650E-F GAMING WIFI', bios: '1813' },
    system: { maker: 'ASUS', model: 'System Product Name' },
    problemDevices: [{ name: 'Controlador Ethernet', class: 'Net', code: 28 }],
  },
  hints: [
    { kind: 'gpu', vendor: 'nvidia', target: 'NVIDIA GeForce RTX 4070 SUPER', appId: 'nvidia-app', url: null },
    { kind: 'chipset', vendor: 'amd', target: 'AMD Ryzen 7 7800X3D 8-Core Processor', appId: null, url: 'https://www.amd.com/en/support/download/drivers.html' },
    { kind: 'missing', vendor: '', target: 'Controlador Ethernet', appId: null, url: null },
  ],
};


const NVME_DISK: DiskHealth = {
  deviceId: '0',
  model: 'Samsung SSD 990 PRO 2TB',
  serial: '***********0412',
  firmware: '4B2QJXD7',
  sizeBytes: 2000398934016,
  mediaType: 4,
  busType: 17,
  spindleSpeed: 0,
  healthStatus: 0,
  operationalStatus: [2],
  lifeRemainingPct: 97,
  lifeSource: 'nvme_log',
  temperatureC: 41,
  powerOnHours: 1874,
  tbWritten: 18.42,
  nvme: { criticalWarning: 0, availableSparePct: 100, availableSpareThresholdPct: 10, percentageUsed: 3, tbRead: 26.9, tbWritten: 18.42, powerCycles: 412, powerOnHours: 1874, unsafeShutdowns: 9, mediaErrors: 0 },
  counters: null,
  ata: null,
  ataPredictFailure: null,
  detailed: false,
  verdict: { level: 'good', reasons: [], partial: false, temperatureLimitC: 70 },
};
const HDD_USER: DiskHealth = {
  deviceId: '1',
  model: 'WDC WD40EZAZ-00SF3B0',
  serial: '********7K2X',
  firmware: '80.00A80',
  sizeBytes: 4000787030016,
  mediaType: 3,
  busType: 11,
  spindleSpeed: 5400,
  healthStatus: 0,
  operationalStatus: [2],
  lifeRemainingPct: null,
  lifeSource: '',
  temperatureC: null,
  powerOnHours: null,
  tbWritten: null,
  nvme: null,
  counters: null,
  ata: null,
  ataPredictFailure: null,
  detailed: false,
  verdict: { level: 'good', reasons: [], partial: true, temperatureLimitC: 50 },
};
const HDD_ADMIN: DiskHealth = {
  ...HDD_USER,
  temperatureC: 38,
  powerOnHours: 21940,
  counters: { wearPct: 0, readErrorsUncorrected: 0, writeErrorsUncorrected: 0, startStopCycleCount: 3120 },
  ata: { reallocatedSectors: 8, pendingSectors: 0, offlineUncorrectable: 0, powerCyclesRaw: 3120, lifeAttrId: '', belowThreshold: [] },
  ataPredictFailure: false,
  detailed: true,
  verdict: { level: 'warning', reasons: ['reallocated_sectors'], partial: false, temperatureLimitC: 50 },
};
const HEALTH_USER: HealthUser = {
  system: { caption: 'Microsoft Windows 11 Pro', editionId: 'Professional', displayVersion: '25H2', build: 26200, ubr: 6899, isWindows11: true, uptimeHours: 52.4, fastStartupEnabled: false, lastUpdateInstalled: '2026-10-28T19:02:11', daysSinceLastUpdate: 5, pcSystemType: 1 },
  platform: {
    firmwareType: 'UEFI',
    secureBootEnabled: true,
    tpm: { present: true, version: '2.0' },
    virtualization: { firmwareEnabled: true, hypervisorPresent: true },
    deviceGuard: { vbsStatus: 2, servicesRunning: [2] },
    bitlockerShell: [{ drive: 'C:', shellProtection: 2 }],
    activation: { licenseStatus: 1, name: 'Windows(R), Professional edition', description: 'Windows(R) Operating System, RETAIL channel', channel: 'Retail' },
  },
  cpuRamGpu: {
    cpus: [{ name: 'AMD Ryzen 7 7800X3D 8-Core Processor', socket: 'AM5', cores: 8, threads: 16, baseClockMHz: 4201, l2CacheKB: 8192, l3CacheKB: 98304, loadPct: 6 }],
    ram: {
      totalVisibleBytes: 33454870528,
      freeBytes: 21474836480,
      slotsTotal: 4,
      slotsUsed: 2,
      maxCapacityBytes: 206158430208,
      modules: [
        { slot: 'DIMM_A2', capacityBytes: 17179869184, manufacturer: 'Kingston', partNumber: 'KF560C36-16', speedMTs: 4800, configuredMTs: 4800, ratedFromPartNumberMTs: 6000, xmpLikelyOff: true, smbiosMemoryType: 34 },
        { slot: 'DIMM_B2', capacityBytes: 17179869184, manufacturer: 'Kingston', partNumber: 'KF560C36-16', speedMTs: 4800, configuredMTs: 4800, ratedFromPartNumberMTs: 6000, xmpLikelyOff: true, smbiosMemoryType: 34 },
      ],
    },
    gpus: [{ name: 'NVIDIA GeForce RTX 4070 SUPER', vramBytes: 12884901888, driverAgeDays: 62, currentWidth: 2560, currentHeight: 1440, currentRefreshHz: 60 }],
  },
  monitors: {
    monitors: [{ name: 'LG ULTRAGEAR', manufacturerCode: 'GSM', diagonalInchesApprox: 27, year: 2024, width: 2560, height: 1440, refreshHz: 60, maxRefreshHzAtThisResolution: 165, primary: true, videoOutputTechnology: 10 }],
  },
  network: {
    adapters: [
      { name: 'Wi-Fi', description: 'Intel(R) Wi-Fi 6E AX211 160MHz', status: 'Up', ndisPhysicalMedium: 9, linkSpeed: '1.2 Gbps', ipv4: ['192.168.1.42/24'], gateway: '192.168.1.1', dns: ['192.168.1.1'], networkName: 'MOVISTAR_PLUS_5G', ipv4Connectivity: 'Internet' },
      { name: 'Ethernet', description: 'Realtek PCIe 2.5GbE Family Controller', status: 'Disconnected', ndisPhysicalMedium: 14, linkSpeed: '0 bps', ipv4: [], gateway: '', dns: [], networkName: null, ipv4Connectivity: null },
    ],
  },
  battery: { present: false },
  temperatures: { nvidia: [{ name: 'NVIDIA GeForce RTX 4070 SUPER', temperatureC: 38, utilizationPct: 3, fanPct: 0, powerW: 14.6 }] },
};
const HEALTH_ADMIN: HealthAdmin = {
  battery: { present: false },
  platform: {
    tpm: { present: true, ready: true, specVersion: '2.0', manufacturer: 'AMD' },
    secureBoot: { supported: true, enabled: true },
    bitlocker: [{ mountPoint: 'C:', protectionStatus: 'On', volumeStatus: 'FullyEncrypted', encryptionPercentage: 100 }],
  },
};
let healthAdmin = false;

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
    loadIcons: true,
    useCache: true,
    reports: true,
    restorePoint: true,
    checkUpdates: true,
    autoUpdate: true,
    seenVersion: '1.0.0',
  } as Settings);
  let profiles: Profile[] = load('jgr.profiles', [
    { id: 'p1', name: 'PC de casa', apps: ['chrome', 'astra-zip', 'vlc', 'spotify', 'discord', 'steam'], createdMs: now - day * 9, updatedMs: now - day * 2 },
    { id: 'p2', name: 'Portátil trabajo', apps: ['firefox', 'git', 'vscode', 'nodejs', 'python', 'windows-terminal', 'powertoys'], createdMs: now - day * 30, updatedMs: now - day * 30 },
  ]);
  let scripts: Script[] = load('jgr.scripts', [
    {
      id: 's1',
      name: 'Plan de energía de alto rendimiento',
      shell: 'powerShell',
      body: 'powercfg /setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c\nWrite-Host "Plan activado"',
      admin: false,
      timeoutSecs: 0,
      createdMs: now - day * 3,
      updatedMs: now - day * 3,
    },
    { id: 's2', name: 'Limpiar temporales', shell: 'cmd', body: 'del /q /f /s "%TEMP%\\*"', admin: false, timeoutSecs: 120, createdMs: now - day, updatedMs: now - day },
  ]);
  let recipes: Recipe[] = load('jgr.recipes', [
    {
      id: 'r1',
      name: 'Formateo completo',
      description: 'Apps de siempre, Windows a mi gusto, reinicio y mis ajustes de vuelta.',
      steps: [
        { type: 'app', id: 'chrome' },
        { type: 'app', id: 'astra-zip' },
        { type: 'app', id: 'vscode' },
        { type: 'tweak', id: 'show-extensions', enable: true },
        { type: 'tweak', id: 'dark-mode', enable: true },
        { type: 'removeAppx', name: 'Microsoft.BingNews' },
        { type: 'script', id: 's1' },
        { type: 'reboot' },
        { type: 'restore', path: 'D:\\Copias\\JOSE-PC.jgrbackup' },
      ],
      createdMs: now - day * 5,
      updatedMs: now - day,
    },
  ] as Recipe[]);
  let tweakOn = new Set<string>(load('jgr.tweaks', ['show-extensions']));
  const themeOn: ThemeStatus = load('jgr.theme', { sounds: false, cursors: false, icons: false, folderIcons: false });
  const classify = (p: Omit<Program, 'bloat' | 'antivirus' | 'hardware'>): Program => {
    const hardware = bloatCat.protect.some((r) => new RegExp(r, 'i').test(p.name));
    return {
      ...p,
      hardware,
      bloat: hardware ? null : (bloatCat.programs.find((b) => new RegExp(b.namePattern, 'i').test(p.name) && (!b.publisherPattern || new RegExp(b.publisherPattern, 'i').test(p.publisher)))?.id ?? null),
      antivirus: bloatCat.antivirus.find((a) => a.namePatterns.some((r) => new RegExp(r, 'i').test(p.name)))?.vendor ?? null,
    };
  };
  let programs: Program[] = DEMO_PROGRAMS.map(classify);
  let appxInstalled = new Set<string>([
    'Microsoft.BingNews', 'Microsoft.BingWeather', 'Microsoft.BingSearch', 'Microsoft.Getstarted', 'Microsoft.WindowsFeedbackHub', 'Clipchamp.Clipchamp',
    'Microsoft.MicrosoftOfficeHub', 'Microsoft.Todos', 'Microsoft.PowerAutomateDesktop', 'MicrosoftCorporationII.QuickAssist', 'Microsoft.WindowsAlarms',
    'Microsoft.OutlookForWindows', 'MSTeams', 'Microsoft.YourPhone', 'Microsoft.Copilot', 'Microsoft.ZuneMusic', 'Microsoft.GamingApp', 'Microsoft.XboxGamingOverlay',
    'Microsoft.MicrosoftSolitaireCollection', 'SpotifyAB.SpotifyMusic', 'king.com.CandyCrushSaga', 'BytedancePte.Ltd.TikTok', 'Disney.37853FC22B2CE',
    'MicrosoftWindows.Client.WebExperience', 'Microsoft.StartExperiencesApp',
  ]);
  let cache: CacheEntry[] = [
    { appId: 'vlc', version: '3.0.24', file: 'vlc-3.0.24-win64.exe', sha256: 'ab12…', size: 44_100_000, installerType: 'nullsoft', switches: ['/S'], downloadedMs: now - day * 2 },
    { appId: 'chrome', version: '156.0.8078.48', file: 'googlechromestandaloneenterprise64.msi', sha256: 'cd34…', size: 129_800_000, installerType: 'wix', switches: [], downloadedMs: now - day * 2 },
    { appId: 'astra-zip', version: '0.2.0', file: 'astra-zip-0.2.0-setup.exe', sha256: 'ef56…', size: 7_597_432, installerType: 'exe', switches: [], downloadedMs: now - day },
  ];
  const histEntry = (id: number, title: string | null, daysAgo: number, items: HistoryEntry['items']): HistoryEntry => ({
    batchId: id,
    title,
    startedMs: now - day * daysAgo,
    finishedMs: now - day * daysAgo + 8 * 60e3,
    state: 'finished',
    ok: items.filter((i) => i.status !== 'failed').length,
    failed: items.filter((i) => i.status === 'failed').length,
    cancelled: 0,
    items,
    logPath: `C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\logs\\demo_${id}.log`,
    reportPath: `C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\reports\\demo_${id}.html`,
  });
  const history = {
    current: 'abc-1',
    computers: [
      {
        id: 'abc-1',
        name: 'JOSE-PC',
        os: 'Windows 11 Pro',
        firstSeenMs: now - day * 40,
        lastSeenMs: now - day,
        entries: [
          histEntry(3, 'Formateo completo', 1, [
            { kind: 'app', refId: 'chrome', name: 'Google Chrome', status: 'installed', error: null },
            { kind: 'app', refId: 'vscode', name: 'Visual Studio Code', status: 'alreadyInstalled', error: null },
            { kind: 'tweak', refId: 'dark-mode', name: 'Modo oscuro', status: 'installed', error: null },
            { kind: 'app', refId: 'battlenet', name: 'Battle.net', status: 'failed', error: 'installerFailed' },
          ]),
          histEntry(2, null, 12, [
            { kind: 'app', refId: 'steam', name: 'Steam', status: 'installed', error: null },
            { kind: 'app', refId: 'discord', name: 'Discord', status: 'installed', error: null },
          ]),
        ],
      },
      {
        id: 'def-2',
        name: 'PORTATIL-ANA',
        os: 'Windows 10 Home',
        firstSeenMs: now - day * 20,
        lastSeenMs: now - day * 20,
        entries: [histEntry(1, 'PC de casa', 20, [{ kind: 'app', refId: 'vlc', name: 'VLC', status: 'installed', error: null }])],
      },
    ],
  };
  let batch: Batch | null = null;
  let cancelled = false;
  let nextBatch = 1;
  const logs = new Map<string, string>();
  let pending: Pending | null = null;

  const nameOf = (s: Step): string => {
    switch (s.type) {
      case 'app':
      case 'download':
        return catalog.apps.find((a) => a.id === s.id)?.name ?? s.id;
      case 'tweak':
        return tweakCat.tweaks.find((t) => t.id === s.id)?.name.es ?? s.id;
      case 'removeAppx':
        return tweakCat.appx.find((a) => a.name === s.name)?.label.es ?? s.name;
      case 'removeProvisioned':
        return `Apps de Windows para cuentas nuevas (${s.names.length})`;
      case 'uninstall':
        return s.name;
      case 'maintenance':
        return maintenanceCat.actions.find((a) => a.id === s.id)?.name.es ?? s.id;
      case 'script':
        return scripts.find((x) => x.id === s.id)?.name ?? s.id;
      case 'restore':
        return s.path.split('\\').pop() ?? s.path;
      case 'reboot':
        return 'Reinicio';
    }
  };
  const refOf = (s: Step) => ('id' in s ? s.id : 'name' in s ? s.name : 'path' in s ? s.path : 'names' in s ? s.names.join(',') : '');

  async function runBatch(b: Batch) {
    const log: string[] = [`JG Reboots (demo) · ${new Date().toLocaleString()}`, ''];
    for (const it of b.items) {
      if (cancelled) break;
      if (it.kind === 'reboot') {
        it.status = 'awaitingReboot';
        pending = { fromBatch: b.id, title: b.title, steps: b.items.filter((x) => x.status === 'queued').map((x) => x.step), savedMs: Date.now(), restarts: 1 };
        b.state = 'awaitingReboot';
        b.finishedMs = Date.now();
        logs.set(b.logPath!, log.join('\n'));
        emit('batch://update', b);
        return;
      }
      it.status = 'running';
      it.phase = 'preparing';
      it.startedMs = Date.now();
      emit('batch://update', b);
      await sleep(400);
      const scripted = SCRIPT[it.refId];
      if (it.kind === 'app' && INSTALLED.includes(it.refId)) {
        Object.assign(it, { status: 'alreadyInstalled', phase: null, progress: null, code: '0x8A150061', finishedMs: Date.now() });
        emit('batch://update', b);
        continue;
      }
      if (it.kind === 'app' || it.kind === 'download') {
        it.phase = 'downloading';
        const steps = 12 + Math.floor(Math.random() * 10);
        for (let s = 1; s <= steps && !cancelled; s++) {
          it.progress = s / steps;
          emit('batch://update', b);
          await sleep(100);
        }
        if (cancelled) break;
      }
      it.phase = 'installing';
      it.progress = null;
      emit('batch://update', b);
      await sleep(it.kind === 'app' ? 900 + Math.random() * 600 : 600);
      if (it.step.type === 'removeAppx') appxInstalled.delete(it.step.name);
      if (it.step.type === 'uninstall') {
        const st = it.step;
        programs = programs.filter((p) => (st.id.startsWith('bloat:') ? p.bloat !== st.id.slice(6) : p.id !== st.id));
      }
      if (it.kind === 'tweak' && it.step.type === 'tweak') {
        if (it.step.enable) tweakOn.add(it.refId);
        else tweakOn.delete(it.refId);
        store('jgr.tweaks', [...tweakOn]);
      }
      Object.assign(it, {
        status: scripted?.status ?? 'installed',
        error: scripted?.error ?? null,
        code: scripted?.code ?? null,
        installerCode: scripted?.installerCode ?? null,
        phase: null,
        progress: null,
        finishedMs: Date.now(),
        note:
          it.kind === 'tweak'
            ? 'HideFileExt = 0'
            : it.kind === 'script'
              ? 'Plan activado'
              : it.kind === 'maintenance'
                ? MEASURES[it.refId] != null
                  ? `freed=${MEASURES[it.refId]}`
                  : 'result=ok'
                : null,
      });
      log.push(`── ${it.name} · ${it.status.toUpperCase()}${it.code ? ` · ${it.code}` : ''}`, '');
      emit('batch://update', b);
    }
    for (const it of b.items) {
      if (it.status === 'queued' || it.status === 'running') Object.assign(it, { status: 'cancelled', error: 'cancelled', phase: null, progress: null });
    }
    b.state = cancelled ? 'cancelled' : 'finished';
    b.finishedMs = Date.now();
    b.reportPath = settings.reports ? `C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\reports\\demo_${b.id}.html` : null;
    logs.set(b.logPath!, log.join('\n'));
    emit('batch://update', b);
  }

  function launch(steps: Step[], title: string | null, order: boolean): Batch {
    if (batch?.state === 'running') throw { kind: 'busy' };
    let list = steps.filter((s) => s.type !== 'app' || catalog.apps.some((a) => a.id === s.id && a.source.type !== 'link'));
    if (order) {
      const loud = (s: Step) => s.type === 'app' && !!catalog.apps.find((a) => a.id === s.id)?.interactive;
      list = [...list.filter((s) => !loud(s)), ...list.filter(loud)];
    }
    const id = nextBatch++;
    batch = {
      id,
      title,
      state: 'running',
      startedMs: Date.now(),
      finishedMs: null,
      logPath: `C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\logs\\demo_${id}.log`,
      reportPath: null,
      resumedFrom: null,
      items: list.map((s) => ({
        step: s,
        kind: s.type,
        refId: refOf(s),
        name: nameOf(s),
        status: 'queued',
        phase: null,
        progress: null,
        error: null,
        code: null,
        installerCode: null,
        startedMs: null,
        finishedMs: null,
        note: null,
      })),
    };
    cancelled = false;
    void runBatch(batch);
    return structuredClone(batch);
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
    pickSave: async (name) => `D:\\Copias\\${name}`,
    pickOpen: async (ext) => (ext === 'jgrbackup' ? 'D:\\Copias\\JOSE-PC.jgrbackup' : 'D:\\Perfil.jgr'),
    pickFolder: async () => 'E:\\',

    getCatalog: async () => structuredClone(catalog),
    async detectInstalled(): Promise<Detection> {
      await sleep(600);
      return { winget: { available: true, version: '1.12.350' }, installed: [...INSTALLED] };
    },
    wingetInfo: async () => ({ available: true, version: '1.12.350' }),
    systemInfo: async (): Promise<SystemInfo> => ({
      os: 'windows',
      version: '1.0.0',
      mica: false,
      locale: navigator.language,
      logsDir: 'C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\logs',
      dataDir: 'C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots',
      portable: false,
      resume: false,
      build: 26100,
      win11: true,
      computer: 'JOSE-PC',
    }),
    appIcons: async () => (settings.loadIcons ? await mockIcons() : {}),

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
    exportProfile: async () => sleep(200),
    async importFile(): Promise<ImportedFile> {
      await sleep(300);
      const p = await this.saveProfile(null, 'Importado', ['chrome', 'vlc', 'steam']);
      return { kind: 'profile', profile: p, unknown: ['app-de-otra-version'] };
    },

    startBatch: async (ids, title = null) => launch(ids.map((id) => ({ type: 'app', id }) as Step), title, true),
    startSteps: async (steps, title = null) => launch(steps, title, false),
    async startRecipe(id) {
      const r = recipes.find((x) => x.id === id);
      if (!r) throw { kind: 'other', message: 'no such recipe' };
      return launch(r.steps, r.name, false);
    },
    async cancelBatch() {
      cancelled = true;
    },
    currentBatch: async () => (batch ? structuredClone(batch) : null),
    pendingInfo: async () => structuredClone(pending),
    async resumePending() {
      const p = pending!;
      pending = null;
      const b = launch(p.steps, p.title, false);
      batch!.resumedFrom = p.fromBatch;
      return { ...b, resumedFrom: p.fromBatch };
    },
    async discardPending() {
      pending = null;
    },
    async rebootNow() {
      await sleep(300);
      location.hash = '#resume=1';
    },

    async getTweaks(): Promise<TweaksInfo> {
      await sleep(500);
      return {
        groups: tweakCat.groups,
        tweaks: tweakCat.tweaks.map((t) => ({ ...t, on: tweakOn.has(t.id), admin: !!t.tasks?.length || (t.values ?? []).some((v) => v.hive === 'HKLM' || v.key.toLowerCase().startsWith('software\\policies')) })),
        appx: tweakCat.appx.map((a) => ({ ...a, installed: appxInstalled.has(a.name) })),
        win11: true,
      };
    },
    async applyTweaks(changes, removeAppx): Promise<ApplyResult> {
      await sleep(900);
      for (const c of changes) {
        if (c.enable) tweakOn.add(c.id);
        else tweakOn.delete(c.id);
      }
      for (const n of removeAppx) appxInstalled.delete(n);
      store('jgr.tweaks', [...tweakOn]);
      return { results: [...changes.map((c) => ({ id: c.id, ok: true, message: '' })), ...removeAppx.map((n) => ({ id: n, ok: true, message: '' }))], restart: 'explorer', declined: false };
    },
    restartExplorer: async () => sleep(500),
    async themeStatus() {
      await sleep(300);
      return { ...themeOn };
    },
    async applyTheme(parts, enable) {
      await sleep(parts.includes('folderIcons') ? 1200 : 600);
      for (const p of parts) themeOn[p] = enable;
      if (parts.includes('cursors')) themeOn.cursorScheme = enable ? 'macOS (JG Reboots)' : null;
      store('jgr.theme', themeOn);
      return { ...themeOn };
    },
    async findCursorPacks(dir) {
      await sleep(400);
      const names = ['MacOS Tahoe Tail Cursor (With Shadow)', 'MacOS Tahoe Tailless Cursor (With Shadow)', 'MacOS Tahoe Tailless Cursor (Without Shadow)'];
      return names.map((name) => ({ name, dir: `${dir}\\${name}`, files: Array(17).fill('x.cur') }));
    },
    async applyCursorPack(dir) {
      await sleep(700);
      themeOn.cursors = false;
      themeOn.cursorScheme = dir.split('\\').pop() ?? dir;
      store('jgr.theme', themeOn);
      return { ...themeOn };
    },

    async getInventory(refresh) {
      await sleep(refresh ? 1500 : 700);
      return structuredClone(INVENTORY);
    },
    async locateApps(ids) {
      await sleep(500);
      return ids
        .map((id) => catalog.apps.find((a) => a.id === id))
        .filter((a) => !!a)
        .map((a): AppLocation => {
          const user = /discord|spotify|vscode|zen|github-desktop/.test(a.id);
          const folder = user ? `C:\\Users\\Jose\\AppData\\Local\\Programs\\${a.name}` : `C:\\Program Files\\${a.publisher.split(/[ ,]/)[0]}\\${a.name}`;
          return { id: a.id, folder, exe: `${folder}\\${a.id.replace(/-/g, '')}.exe`, appId: a.id, shortcut: null };
        });
    },
    openApp: async () => sleep(200),
    revealApp: async () => sleep(150),
    async appDesktopShortcut(id) {
      await sleep(300);
      return `C:\\Users\\Jose\\Desktop\\${catalog.apps.find((a) => a.id === id)?.name ?? id}.lnk`;
    },
    async getHealth(refresh) {
      await sleep(refresh ? 2200 : 1200);
      const h: Health = { disks: [NVME_DISK, healthAdmin ? HDD_ADMIN : HDD_USER], user: HEALTH_USER, admin: healthAdmin ? HEALTH_ADMIN : null };
      return structuredClone(h);
    },
    async getHealthAdmin() {
      await sleep(2500);
      healthAdmin = true;
      return structuredClone({ disks: [{ ...NVME_DISK, detailed: true }, HDD_ADMIN], user: HEALTH_USER, admin: HEALTH_ADMIN });
    },
    openSystemPage: async () => {},
    getBloat: async () => structuredClone(bloatCat),
    getMaintenance: async () => structuredClone(maintenanceCat),
    async measureMaintenance() {
      await sleep(1200);
      return { ...MEASURES };
    },
    async getPower() {
      await sleep(500);
      return structuredClone(power);
    },
    async setPowerPlan(guid) {
      await sleep(300);
      for (const p of power.plans) p.active = p.guid === guid;
    },
    async addPowerPlan(kind) {
      await sleep(700);
      const [guid, name] = POWER_NAMES[kind];
      if (!power.plans.some((p) => p.guid === guid)) power.plans.push({ guid, name, active: false });
      for (const p of power.plans) p.active = p.guid === guid;
    },
    async setHibernation(enable) {
      await sleep(600);
      power.hibernation = enable;
    },
    async listStartup() {
      await sleep(700);
      return structuredClone(startup);
    },
    async setStartup(location, name, enable) {
      await sleep(250);
      startup = startup.map((s) => (s.location === location && s.name === name ? { ...s, enabled: enable } : s));
    },
    async cleanupInfo(): Promise<CleanupInfo> {
      await sleep(1400);
      const av = programs.filter((p) => p.antivirus);
      return {
        programs: structuredClone(programs),
        security: {
          products: [
            { name: 'Windows Defender', enabled: !av.length, upToDate: true, defender: true, vendor: null, programs: [] },
            ...av.map((p) => ({ name: p.name, enabled: true, upToDate: false, defender: false, vendor: p.antivirus, programs: [p.id] })),
          ],
          defender: { mode: av.length ? 'Passive' : 'Normal', realTime: !av.length, tamperProtected: true },
        },
        bloat: structuredClone(bloatCat),
      };
    },

    listScripts: async () => structuredClone(scripts),
    async saveScript(s) {
      const t = Date.now();
      if (!s.name.trim() || !s.body.trim()) throw { kind: 'other', message: 'the script needs a name and a body' };
      const i = scripts.findIndex((x) => x.id === s.id && s.id);
      const saved = { ...s, id: i >= 0 ? s.id : 's' + t.toString(16), updatedMs: t, createdMs: i >= 0 ? scripts[i].createdMs : t };
      scripts = i >= 0 ? scripts.map((x, j) => (j === i ? saved : x)) : [...scripts, saved];
      store('jgr.scripts', scripts);
      return saved;
    },
    async deleteScript(id) {
      scripts = scripts.filter((s) => s.id !== id);
      store('jgr.scripts', scripts);
    },
    listRecipes: async () => structuredClone(recipes),
    async saveRecipe(r) {
      const t = Date.now();
      if (!r.name.trim()) throw { kind: 'other', message: 'the recipe needs a name' };
      if (!r.steps.length) throw { kind: 'other', message: 'the recipe has no steps' };
      const i = recipes.findIndex((x) => x.id === r.id && r.id);
      const saved = { ...r, id: i >= 0 ? r.id : 'r' + t.toString(16), updatedMs: t, createdMs: i >= 0 ? recipes[i].createdMs : t };
      recipes = i >= 0 ? recipes.map((x, j) => (j === i ? saved : x)) : [...recipes, saved];
      store('jgr.recipes', recipes);
      return saved;
    },
    async deleteRecipe(id) {
      recipes = recipes.filter((r) => r.id !== id);
      store('jgr.recipes', recipes);
    },
    exportRecipe: async () => sleep(200),

    async backupInfo() {
      await sleep(400);
      const sizes: Record<string, [number, number]> = { vscode: [9, 48_210], 'windows-terminal': [1, 6_200], git: [1, 412], obs: [7, 31_900], powershell: [1, 1_250], notepadpp: [5, 88_400], '7zip': [1, 0] };
      return (configsJson as { apps: { app: string; closeFirst: boolean }[] }).apps.map((a) => ({
        app: a.app,
        name: catalog.apps.find((x) => x.id === a.app)?.name ?? a.app,
        files: sizes[a.app]?.[0] ?? 0,
        size: sizes[a.app]?.[1] ?? 0,
        closeFirst: a.closeFirst,
      }));
    },
    async createBackup(_path, apps): Promise<BackupManifest> {
      await sleep(1200);
      return { format: 'jgr-backup', version: 1, createdMs: Date.now(), computer: 'JOSE-PC', appVersion: '1.0.0', own: ['profiles.json', 'recipes.json', 'scripts.json', 'settings.json'], installedApps: INSTALLED, tweaksOn: [...tweakOn], apps: apps.map((a) => ({ app: a, closeFirst: true, entries: [] })) };
    },
    async readBackup(): Promise<BackupManifest> {
      await sleep(400);
      return {
        format: 'jgr-backup',
        version: 1,
        createdMs: now - day * 3,
        computer: 'JOSE-PC',
        appVersion: '1.0.0',
        own: ['profiles.json', 'recipes.json', 'scripts.json', 'settings.json'],
        installedApps: ['chrome', 'astra-zip', 'vlc', 'vscode', 'git', 'nodejs', 'discord', 'steam', 'obs', 'powertoys', 'notepadpp'],
        tweaksOn: ['show-extensions', 'dark-mode', 'taskbar-left', 'no-ad-id', 'no-suggestions'],
        apps: ['vscode', 'windows-terminal', 'git', 'obs', 'notepadpp', '7zip'].map((a) => ({ app: a, closeFirst: a !== 'git', entries: [] })),
      };
    },
    async restoreBackup(_p, apps, own) {
      await sleep(1000);
      return { files: { restored: apps.map((a) => a + '/settings'), keptAside: ['%USERPROFILE%\\.gitconfig'], failed: [] }, profiles: own ? 1 : 0, recipes: own ? 1 : 0, scripts: own ? 2 : 0 };
    },

    listHistory: async () => structuredClone(history),
    async forgetComputer(id) {
      history.computers = history.computers.filter((c) => c.id !== id);
    },
    openDataFile: async () => {},

    cacheInfo: async () => ({ dir: 'C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\cache', entries: structuredClone(cache), total: cache.reduce((s, e) => s + e.size, 0) }),
    async cacheRemove(id) {
      cache = cache.filter((e) => e.appId !== id);
    },
    async cacheClear() {
      cache = [];
    },

    async runDiagnostics(): Promise<Check[]> {
      await sleep(1400);
      return [
        { id: 'winget', level: 'ok', value: '1.12.350' },
        { id: 'wingetDownload', level: 'ok', value: '1.12.350' },
        { id: 'sources', level: 'ok', value: '' },
        { id: 'network', level: 'ok', value: '' },
        { id: 'disk', level: 'ok', value: '1712.0 GB' },
        { id: 'pendingReboot', level: 'warn', value: '' },
        { id: 'admin', level: 'ok', value: '' },
        { id: 'webview2', level: 'ok', value: '142.0.3595.53' },
        { id: 'windows', level: 'info', value: 'Microsoft Windows 11 Pro 10.0.26100' },
      ];
    },
    repairWingetSources: async () => sleep(1000),
    exportDiagnostics: async () => sleep(800),
    portableInfo: async () => ({ portable: false, exe: 'C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots\\jg-reboots.exe', dataDir: 'C:\\Users\\JoseGR\\AppData\\Local\\JG Reboots' }),
    makePortable: async (dir) => `${dir}jg-reboots.exe`,

    readLog: async (path) => logs.get(path) ?? '(demo) Este registro aún no existe.',
    listLogs: async () => [...logs.keys()].map((p) => ({ path: p, name: p.split('\\').pop()!, size: logs.get(p)!.length })),
    openFolder: async () => {},
    async openAppUrl(url) {
      window.open(url, '_blank', 'noopener');
    },

    getSettings: async () => ({ ...settings }),
    async setSettings(s) {
      settings = { ...s };
      store('jgr.settings', settings);
      return { ...settings };
    },

    updateInfo: async () => ({ current: '1.0.0', supported: true, automatic: true }),
    updateCheck: async () => {
      throw 'noRelease';
    },
    updateInstall: async () => {},
    updateHold: async () => {},
    running: () => 0,
  };
}
