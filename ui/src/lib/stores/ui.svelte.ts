export type View = 'home' | 'catalog' | 'profile' | 'install' | 'log' | 'settings';

class UiStore {
  view = $state<View>('home');
  /** Catalog filter: a category id, or null for every app. */
  category = $state<string | null>(null);
  search = $state('');
  /** The profile shown in the profile view. */
  profileId = $state<string | null>(null);
  /** Open sheet or dialog. */
  saveProfile = $state<{ id: string | null; name: string; apps: string[] } | null>(null);
  confirm = $state<{ title: string; text: string; confirm: string; danger?: boolean; run: () => void } | null>(null);

  get modal() {
    return !!(this.saveProfile || this.confirm);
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
}

export const ui = new UiStore();
