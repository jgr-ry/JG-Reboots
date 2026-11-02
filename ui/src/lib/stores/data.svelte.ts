// Lists several views share (scripts, recipes, tweaks), loaded on demand.
import { api, type CleanupInfo, type MaintenanceCatalog, type Recipe, type Script, type TweaksInfo } from '../api';

class DataStore {
  scripts = $state<Script[]>([]);
  recipes = $state<Recipe[]>([]);
  tweaks = $state<TweaksInfo | null>(null);
  bloat = $state<CleanupInfo['bloat'] | null>(null);
  maintenance = $state<MaintenanceCatalog | null>(null);

  async loadScripts() {
    this.scripts = await api.listScripts().catch(() => this.scripts);
  }
  async loadRecipes() {
    this.recipes = await api.listRecipes().catch(() => this.recipes);
  }
  async loadBloat() {
    if (!this.bloat) this.bloat = await api.getBloat().catch(() => null);
  }
  async loadMaintenance() {
    if (!this.maintenance) this.maintenance = await api.getMaintenance().catch(() => null);
  }
  async loadTweaks() {
    this.tweaks = await api.getTweaks().catch(() => this.tweaks);
  }
}

export const data = new DataStore();
