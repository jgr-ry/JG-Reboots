import { api, type Profile } from '../api';
import { toasts } from './toasts.svelte';

class ProfilesStore {
  list = $state<Profile[]>([]);

  async load() {
    try {
      const r = await api.listProfiles();
      this.list = r.profiles;
      if (r.warning) toasts.error(r.warning);
    } catch (e) {
      console.error('listProfiles failed', e);
    }
  }

  get(id: string | null): Profile | undefined {
    return this.list.find((p) => p.id === id);
  }

  async save(id: string | null, name: string, apps: string[]): Promise<Profile> {
    const p = await api.saveProfile(id, name, apps);
    const i = this.list.findIndex((x) => x.id === p.id);
    this.list = i >= 0 ? this.list.map((x) => (x.id === p.id ? p : x)) : [...this.list, p];
    return p;
  }

  async remove(id: string) {
    await api.deleteProfile(id);
    this.list = this.list.filter((p) => p.id !== id);
  }
}

export const profiles = new ProfilesStore();
