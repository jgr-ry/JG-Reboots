// Real backend: Tauri `invoke` / `listen`.
import { invoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open as dialogOpen, save as dialogSave } from '@tauri-apps/plugin-dialog';
import type { Backend, EngineError } from './types';

/** Commands are named in camelCase here and registered in snake_case in Rust. Arguments stay camelCase. */
export function commandName(cmd: string): string {
  return cmd.replace(/[A-Z]/g, (c) => '_' + c.toLowerCase());
}

export function toEngineError(e: unknown): EngineError {
  if (e && typeof e === 'object' && 'kind' in e) return e as EngineError;
  return { kind: 'other', message: String(e) };
}

/** Commands still running (a repair, a measurement…): the app must not restart under them. */
let running = 0;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  running++;
  try {
    return await invoke<T>(commandName(cmd), args);
  } catch (e) {
    throw toEngineError(e);
  } finally {
    running--;
  }
}

export function createTauriBackend(): Backend {
  const win = getCurrentWindow();
  return {
    isMock: false,
    window: {
      minimize: () => win.minimize(),
      toggleMaximize: () => win.toggleMaximize(),
      close: () => win.close(),
      isMaximized: () => win.isMaximized(),
      onResized: (cb) => win.onResized(cb),
    },
    listen: (event, cb) => tauriListen(event, (e) => cb(e.payload as never)),
    async pickSave(defaultName, ext, label) {
      return (await dialogSave({ defaultPath: defaultName, filters: [{ name: label, extensions: [ext] }] })) ?? null;
    },
    async pickOpen(ext, label) {
      const p = await dialogOpen({ multiple: false, directory: false, filters: [{ name: label, extensions: [ext] }] });
      return typeof p === 'string' ? p : null;
    },
    async pickFolder() {
      const p = await dialogOpen({ multiple: false, directory: true });
      return typeof p === 'string' ? p : null;
    },

    getCatalog: () => call('getCatalog'),
    detectInstalled: () => call('detectInstalled'),
    wingetInfo: () => call('wingetInfo'),
    systemInfo: () => call('systemInfo'),
    appIcons: () => call('appIcons'),

    listProfiles: () => call('listProfiles'),
    saveProfile: (id, name, apps) => call('saveProfile', { id, name, apps }),
    deleteProfile: (id) => call('deleteProfile', { id }),
    exportProfile: (id, path) => call('exportProfile', { id, path }),
    importFile: (path) => call('importFile', { path }),

    startBatch: (appIds, title = null) => call('startBatch', { appIds, title }),
    startSteps: (steps, title = null) => call('startSteps', { steps, title }),
    startRecipe: (id) => call('startRecipe', { id }),
    cancelBatch: () => call('cancelBatch'),
    currentBatch: () => call('currentBatch'),
    pendingInfo: () => call('pendingInfo'),
    resumePending: () => call('resumePending'),
    discardPending: () => call('discardPending'),
    rebootNow: () => call('rebootNow'),

    getTweaks: () => call('getTweaks'),
    applyTweaks: (changes, removeAppx) => call('applyTweaks', { changes, removeAppx }),
    restartExplorer: () => call('restartExplorer'),
    themeStatus: () => call('themeStatus'),
    applyTheme: (parts, enable) => call('applyTheme', { parts, enable }),
    findCursorPacks: (dir) => call('findCursorPacks', { dir }),
    applyCursorPack: (dir) => call('applyCursorPack', { dir }),

    getInventory: (refresh) => call('getInventory', { refresh }),
    getHealth: (refresh) => call('getHealth', { refresh }),
    getHealthAdmin: () => call('getHealthAdmin'),
    locateApps: (ids) => call('locateApps', { ids }),
    openApp: (id) => call('openApp', { id }),
    revealApp: (id) => call('revealApp', { id }),
    appDesktopShortcut: (id) => call('appDesktopShortcut', { id }),
    openSystemPage: (page) => call('openSystemPage', { page }),
    cleanupInfo: () => call('cleanupInfo'),
    getBloat: () => call('getBloat'),
    getMaintenance: () => call('getMaintenance'),
    measureMaintenance: () => call('measureMaintenance'),
    getPower: () => call('getPower'),
    setPowerPlan: (guid) => call('setPowerPlan', { guid }),
    addPowerPlan: (kind) => call('addPowerPlan', { kind }),
    setHibernation: (enable) => call('setHibernation', { enable }),
    listStartup: () => call('listStartup'),
    setStartup: (location, name, enable) => call('setStartup', { location, name, enable }),

    listScripts: () => call('listScripts'),
    saveScript: (script) => call('saveScript', { script }),
    deleteScript: (id) => call('deleteScript', { id }),
    listRecipes: () => call('listRecipes'),
    saveRecipe: (recipe) => call('saveRecipe', { recipe }),
    deleteRecipe: (id) => call('deleteRecipe', { id }),
    exportRecipe: (id, path) => call('exportRecipe', { id, path }),

    backupInfo: () => call('backupInfo'),
    createBackup: (path, apps) => call('createBackup', { path, apps }),
    readBackup: (path) => call('readBackup', { path }),
    restoreBackup: (path, apps, own) => call('restoreBackup', { path, apps, own }),

    listHistory: () => call('listHistory'),
    forgetComputer: (id) => call('forgetComputer', { id }),
    openDataFile: (path) => call('openDataFile', { path }),

    cacheInfo: () => call('cacheInfo'),
    cacheRemove: (id) => call('cacheRemove', { id }),
    cacheClear: () => call('cacheClear'),

    runDiagnostics: () => call('runDiagnostics'),
    repairWingetSources: () => call('repairWingetSources'),
    exportDiagnostics: (path) => call('exportDiagnostics', { path }),
    portableInfo: () => call('portableInfo'),
    makePortable: (dir) => call('makePortable', { dir }),

    readLog: (path) => call('readLog', { path }),
    listLogs: () => call('listLogs'),
    openFolder: (which) => call('openFolder', { which }),
    openAppUrl: (url) => call('openAppUrl', { url }),

    getSettings: () => call('getSettings'),
    setSettings: (settings) => call('setSettings', { settings }),

    updateInfo: () => call('updateInfo'),
    updateCheck: () => call('updateCheck'),
    updateInstall: () => call('updateInstall'),
    updateHold: (hold) => call('updateHold', { hold }),
    running: () => running,
  };
}
