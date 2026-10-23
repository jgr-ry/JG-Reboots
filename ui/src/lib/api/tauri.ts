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

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(commandName(cmd), args);
  } catch (e) {
    throw toEngineError(e);
  }
}

const JGR_FILTER = [{ name: 'JG Reboots', extensions: ['jgr'] }];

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

    getCatalog: () => call('getCatalog'),
    detectInstalled: () => call('detectInstalled'),
    wingetInfo: () => call('wingetInfo'),

    listProfiles: () => call('listProfiles'),
    saveProfile: (id, name, apps) => call('saveProfile', { id, name, apps }),
    deleteProfile: (id) => call('deleteProfile', { id }),
    async exportProfile(id, suggestedName) {
      const path = await dialogSave({ defaultPath: `${suggestedName}.jgr`, filters: JGR_FILTER });
      if (!path) return false;
      await call('exportProfile', { id, path });
      return true;
    },
    async importProfile() {
      const path = await dialogOpen({ multiple: false, directory: false, filters: JGR_FILTER });
      if (!path || Array.isArray(path)) return null;
      return call('importProfile', { path });
    },

    startBatch: (appIds) => call('startBatch', { appIds }),
    cancelBatch: () => call('cancelBatch'),
    currentBatch: () => call('currentBatch'),

    readLog: (path) => call('readLog', { path }),
    openLogsFolder: () => call('openLogsFolder'),
    openAppUrl: (url) => call('openAppUrl', { url }),

    getSettings: () => call('getSettings'),
    setSettings: (settings) => call('setSettings', { settings }),
    systemInfo: () => call('systemInfo'),
  };
}
