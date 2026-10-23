// User actions that touch several stores. Components call these; they never call `api` for
// anything that changes state.
import { api, type EngineError, type Profile } from '../api';
import { t } from '../i18n/index.svelte';
import { batch, summarize } from './batch.svelte';
import { catalog } from './catalog.svelte';
import { profiles } from './profiles.svelte';
import { toasts } from './toasts.svelte';
import { ui } from './ui.svelte';

export function errorText(e: unknown): string {
  const err = e as EngineError;
  if (err?.kind === 'busy') return t('selection.busy');
  return err?.message ?? String(e);
}

/** Installs `ids` and shows the progress view. */
export async function install(ids: string[]) {
  if (!ids.length) return;
  try {
    await batch.run(ids);
    ui.view = 'install';
  } catch (e) {
    toasts.error(t('common.error'), errorText(e));
  }
}

export async function installSelection() {
  await install([...catalog.selected]);
}

/** Retries what failed in the last batch. */
export async function retryFailed() {
  const b = batch.current;
  if (!b) return;
  await install(b.items.filter((i) => i.status === 'failed').map((i) => i.appId));
}

export function askSaveSelection() {
  ui.saveProfile = { id: null, name: '', apps: [...catalog.selected] };
}

export async function saveProfile(id: string | null, name: string, apps: string[]): Promise<Profile | null> {
  try {
    const p = await profiles.save(id, name, apps);
    toasts.success(id ? t('profiles.updated') : t('profiles.saved', { name: p.name }));
    return p;
  } catch (e) {
    toasts.error(t('common.error'), errorText(e));
    return null;
  }
}

export function loadProfile(p: Profile) {
  catalog.replace(p.apps);
  toasts.success(t('profiles.loaded'));
  ui.showCatalog(null);
}

export async function exportProfile(p: Profile) {
  try {
    if (await api.exportProfile(p.id, p.name)) toasts.success(t('profiles.exported'));
  } catch (e) {
    toasts.error(t('common.error'), errorText(e));
  }
}

export async function importProfile() {
  try {
    const r = await api.importProfile();
    if (!r) return;
    await profiles.load();
    toasts.success(
      t('profiles.imported', { name: r.profile.name }),
      undefined,
      r.unknown.length ? t('profiles.importUnknown', { count: r.unknown.length }) : undefined,
    );
    ui.showProfile(r.profile.id);
  } catch (e) {
    toasts.error(t('common.error'), errorText(e));
  }
}

export function askDeleteProfile(p: Profile) {
  ui.confirm = {
    title: t('profiles.deleteTitle', { name: p.name }),
    text: t('profiles.deleteText'),
    confirm: t('common.delete'),
    danger: true,
    run: async () => {
      try {
        await profiles.remove(p.id);
        toasts.success(t('profiles.deleted'));
        if (ui.view === 'profile' && ui.profileId === p.id) ui.view = 'home';
      } catch (e) {
        toasts.error(t('common.error'), errorText(e));
      }
    },
  };
}

export function askCancelBatch() {
  ui.confirm = {
    title: t('install.cancelTitle'),
    text: t('install.cancelText'),
    confirm: t('install.cancelConfirm'),
    danger: true,
    run: () => void batch.cancel(),
  };
}

/** After a batch: refresh what's installed and drop what installed fine from the selection. */
export function afterBatch() {
  const b = batch.current;
  if (!b || b.state === 'running') return;
  const ok = b.items.filter((i) => i.status === 'installed' || i.status === 'rebootPending' || i.status === 'alreadyInstalled');
  catalog.remove(ok.map((i) => i.appId));
  void catalog.detect();
  return summarize(b);
}
