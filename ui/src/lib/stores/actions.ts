// User actions that touch several stores. Components call these; they never call `api` for
// anything that changes state.
import { api, type EngineError, type Profile, type Step } from '../api';
import { t } from '../i18n/index.svelte';
import { batch, summarize } from './batch.svelte';
import { catalog } from './catalog.svelte';
import { profiles } from './profiles.svelte';
import { toasts } from './toasts.svelte';
import { ui } from './ui.svelte';
import { data } from './data.svelte';

export function errorText(e: unknown): string {
  const err = e as EngineError;
  if (err?.kind === 'busy') return t('selection.busy');
  return err?.message ?? String(e);
}

async function start(fn: () => Promise<void>) {
  try {
    await fn();
    ui.view = 'install';
  } catch (e) {
    toasts.error(t('common.error'), errorText(e));
  }
}

/** Installs `ids` and shows the progress view. */
export async function install(ids: string[], title?: string | null) {
  if (!ids.length) return;
  await start(() => batch.run(ids, title));
}

/** Downloads the installers into the package cache, to install offline later. */
export async function download(ids: string[], title?: string | null) {
  const steps: Step[] = ids.filter((id) => catalog.app(id)?.source.type !== 'link').map((id) => ({ type: 'download', id }));
  if (!steps.length) return;
  await start(() => batch.runSteps(steps, title));
}

export async function runSteps(steps: Step[], title?: string | null) {
  if (!steps.length) return;
  await start(() => batch.runSteps(steps, title));
}

export async function runRecipe(id: string) {
  await start(() => batch.runRecipe(id));
}

export async function resumePending() {
  await start(() => batch.resume());
}

export async function rebootNow() {
  try {
    await api.rebootNow();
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
  const failed = b.items.filter((i) => i.status === 'failed');
  if (failed.every((i) => i.kind === 'app')) await install(failed.map((i) => i.refId), b.title);
  else await runSteps(failed.map((i) => i.step), b.title);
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
    const path = await api.pickSave(`${p.name}.jgr`, 'jgr', 'JG Reboots');
    if (!path) return;
    await api.exportProfile(p.id, path);
    toasts.success(t('profiles.exported'));
  } catch (e) {
    toasts.error(t('common.error'), errorText(e));
  }
}

/** Imports a .jgr: a profile or a recipe. */
export async function importProfile() {
  try {
    const path = await api.pickOpen('jgr', 'JG Reboots');
    if (!path) return;
    const r = await api.importFile(path);
    if (r.kind === 'recipe') {
      await data.loadRecipes();
      toasts.success(t('profiles.importedRecipe', { name: r.recipe.name }), undefined, r.dropped ? t('profiles.importDropped', { count: r.dropped }) : undefined);
      ui.showRecipe(r.recipe.id);
      return;
    }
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

/** A recipe that installs the profile's apps, to add tweaks, scripts and restarts to. */
export async function profileToRecipe(p: Profile) {
  try {
    const r = await api.saveRecipe({ id: '', name: p.name, description: '', steps: p.apps.map((id) => ({ type: 'app', id })), createdMs: 0, updatedMs: 0 });
    await data.loadRecipes();
    ui.showRecipe(r.id);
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
  const ok = b.items.filter((i) => i.kind === 'app' && (i.status === 'installed' || i.status === 'rebootPending' || i.status === 'alreadyInstalled'));
  catalog.remove(ok.map((i) => i.refId));
  if (b.items.some((i) => i.kind === 'tweak' || i.kind === 'removeAppx')) void data.loadTweaks();
  void catalog.detect();
  return summarize(b);
}

/** Runs `go` now, or after asking when there are unsaved changes. */
export function leaveIfSaved(dirty: boolean, go: () => void) {
  if (!dirty) return go();
  ui.confirm = { title: t('common.unsavedTitle'), text: t('common.unsavedText'), confirm: t('common.discard'), danger: true, run: go };
}
