import type { Step } from '../api';

export type View =
  | 'home'
  | 'catalog'
  | 'profile'
  | 'install'
  | 'log'
  | 'settings'
  | 'inventory'
  | 'tweaks'
  | 'personalize'
  | 'winmods'
  | 'cleanup'
  | 'optimize'
  | 'recipes'
  | 'recipe'
  | 'scripts'
  | 'backups'
  | 'history'
  | 'cache'
  | 'diagnostics';

/** A step picker opened from the recipe editor. */
export type Picker = { kind: 'apps' | 'tweak' | 'appx' | 'script' | 'uninstall' | 'maintenance'; onpick: (steps: Step[]) => void };

class UiStore {
  view = $state<View>('home');
  /** Catalog filter: a category id, or null for every app. */
  category = $state<string | null>(null);
  search = $state('');
  /** The profile shown in the profile view. */
  profileId = $state<string | null>(null);
  /** The recipe open in the editor ("" = a new one). */
  recipeId = $state<string | null>(null);
  /** The log file open in the log view (null = the current batch's). */
  logPath = $state<string | null>(null);
  /** Open sheet or dialog. */
  saveProfile = $state<{ id: string | null; name: string; apps: string[] } | null>(null);
  confirm = $state<{ title: string; text: string; confirm: string; danger?: boolean; run: () => void } | null>(null);
  picker = $state<Picker | null>(null);
  setup = $state(false);
  /** The tab last open in Optimize. */
  optimizeTab = $state<'maintenance' | 'startup' | 'power' | null>(null);
  whatsNew = $state<string | null>(null);

  get modal() {
    return !!(this.saveProfile || this.confirm || this.picker || this.setup || this.whatsNew);
  }

  showCatalog(category: string | null = null) {
    this.category = category;
    this.search = '';
    this.view = 'catalog';
  }

  showProfile(id: string) {
    this.profileId = id;
    this.view = 'profile';
  }

  showLog(path: string | null) {
    this.logPath = path;
    this.view = 'log';
  }

  showRecipe(id: string | null) {
    this.recipeId = id ?? '';
    this.view = 'recipe';
  }
}

export const ui = new UiStore();
