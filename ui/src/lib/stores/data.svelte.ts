// Lists several views share (scripts, recipes, tweaks), loaded on demand.
import { api, type Recipe, type Script, type TweaksInfo } from '../api';

class DataStore {
  scripts = $state<Script[]>([]);
  recipes = $state<Recipe[]>([]);
  tweaks = $state<TweaksInfo | null>(null);

  async loadScripts() {
    this.scripts = await api.listScripts().catch(() => this.scripts);
  }
  async loadRecipes() {
    this.recipes = await api.listRecipes().catch(() => this.recipes);
  }
  async loadTweaks() {
    this.tweaks = await api.getTweaks().catch(() => this.tweaks);
  }
}

export const data = new DataStore();
