<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import Icon from '../../icons/Icon.svelte';
  import AppIcon from '../AppIcon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { api, type BackupApp, type BackupManifest } from '../../api';
  import { catalog } from '../../stores/catalog.svelte';
  import { data } from '../../stores/data.svelte';
  import { profiles } from '../../stores/profiles.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, install } from '../../stores/actions';

  let apps = $state<BackupApp[] | null>(null);
  const chosen = new SvelteSet<string>();
  let creating = $state(false);

  let opened = $state<{ path: string; manifest: BackupManifest } | null>(null);
  const restoreApps = new SvelteSet<string>();
  let restoreOwn = $state(true);
  let restoring = $state(false);
  let applying = $state(false);

  onMount(async () => {
    try {
      apps = await api.backupInfo();
      for (const a of apps) if (a.files) chosen.add(a.app);
    } catch (e) {
      apps = [];
      toasts.error(t('common.error'), errorText(e));
    }
  });

  const total = $derived((apps ?? []).filter((a) => chosen.has(a.app)).reduce((n, a) => n + a.size, 0));
  const nameOf = (id: string) => catalog.app(id)?.name ?? apps?.find((a) => a.app === id)?.name ?? id;

  async function create() {
    const stamp = new Date().toISOString().slice(0, 10);
    const path = await api.pickSave(`JG Reboots ${stamp}.jgrbackup`, 'jgrbackup', t('backups.label'));
    if (!path) return;
    creating = true;
    try {
      await api.createBackup(path, [...chosen]);
      toasts.success(t('backups.saved'), undefined, path);
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      creating = false;
    }
  }

  async function openBackup() {
    const path = await api.pickOpen('jgrbackup', t('backups.label'));
    if (!path) return;
    try {
      const manifest = await api.readBackup(path);
      opened = { path, manifest };
      restoreApps.clear();
      for (const a of manifest.apps) restoreApps.add(a.app);
      restoreOwn = manifest.own.length > 0;
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }

  async function restore() {
    if (!opened) return;
    restoring = true;
    try {
      const r = await api.restoreBackup(opened.path, [...restoreApps], restoreOwn);
      const kept = r.files.keptAside.length;
      toasts.success(
        t('backups.restored', { count: r.files.restored.length }),
        undefined,
        [kept ? t('backups.keptAside', { count: kept }) : '', restoreOwn ? t('backups.ownRestored', { profiles: r.profiles, recipes: r.recipes, scripts: r.scripts }) : '']
          .filter(Boolean)
          .join('\n') || undefined,
      );
      if (r.files.failed.length) toasts.error(t('common.error'), r.files.failed.join('\n'));
      if (restoreOwn) await Promise.all([profiles.load(), data.loadRecipes(), data.loadScripts()]);
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      restoring = false;
    }
  }

  const missingApps = $derived(
    (opened?.manifest.installedApps ?? []).filter((id) => catalog.app(id) && !catalog.isInstalled(id) && catalog.app(id)!.source.type !== 'link'),
  );
  const tweaksToApply = $derived(
    (opened?.manifest.tweaksOn ?? []).filter((id) => data.tweaks?.tweaks.some((tw) => tw.id === id && !tw.on)),
  );

  async function applyOldTweaks() {
    applying = true;
    try {
      const r = await api.applyTweaks(tweaksToApply.map((id) => ({ id, enable: true })), []);
      if (r.declined) toasts.error(t('tweaks.declined'));
      else toasts.success(t('tweaks.applied'));
      await data.loadTweaks();
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      applying = false;
    }
  }

  onMount(() => {
    if (!data.tweaks) void data.loadTweaks();
  });
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('backups.title')}</h1>
          <p>{t('backups.subtitle')}</p>
        </div>
      </header>

      <section class="card">
        <div class="head">
          <span class="chip-icon"><Icon name="archive" size={18} /></span>
          <div class="grow"><h2>{t('backups.create')}</h2><p class="faint">{t('backups.createHint')}</p></div>
        </div>
        {#if !apps}
          <div class="empty-state small"><span class="spinner"></span></div>
        {:else}
          <ul class="apps" role="list">
            {#each apps as a (a.app)}
              {@const app = catalog.app(a.app)}
              <li class:dim={!a.files}>
                <Checkbox checked={chosen.has(a.app)} disabled={!a.files} onchange={(v) => (v ? chosen.add(a.app) : chosen.delete(a.app))}>
                  <span class="app">
                    {#if app}<AppIcon {app} size={26} />{/if}
                    <span class="txt">
                      <strong class="truncate">{nameOf(a.app)}</strong>
                      <span class="faint">{a.files ? `${t('common.files', { count: a.files })} · ${i18n.size(a.size)}` : t('backups.noFiles')}</span>
                    </span>
                  </span>
                </Checkbox>
              </li>
            {/each}
          </ul>
          <p class="faint note"><Icon name="lock" size={12} /> {t('backups.credentials')}</p>
          <div class="buttons">
            <span class="faint">{i18n.size(total)}</span>
            <button type="button" class="btn primary" disabled={creating} onclick={create}>
              {#if creating}<span class="spinner"></span>{:else}<Icon name="download" size={15} />{/if}{t('backups.save')}
            </button>
          </div>
        {/if}
      </section>

      <section class="card">
        <div class="head">
          <span class="chip-icon"><Icon name="restart" size={18} /></span>
          <div class="grow"><h2>{t('backups.restore')}</h2><p class="faint">{opened ? t('backups.from', { computer: opened.manifest.computer, date: i18n.date(opened.manifest.createdMs) }) : t('backups.restoreHint')}</p></div>
          <button type="button" class="btn" onclick={openBackup}><Icon name="folder" size={15} />{t('backups.open')}</button>
        </div>

        {#if opened}
          {@const m = opened.manifest}
          {#if m.apps.length}
            <h3 class="sub">{t('backups.appsSettings')}</h3>
            <ul class="apps" role="list">
              {#each m.apps as a (a.app)}
                {@const app = catalog.app(a.app)}
                <li>
                  <Checkbox checked={restoreApps.has(a.app)} onchange={(v) => (v ? restoreApps.add(a.app) : restoreApps.delete(a.app))}>
                    <span class="app">
                      {#if app}<AppIcon {app} size={26} />{/if}
                      <span class="txt"><strong class="truncate">{nameOf(a.app)}</strong><span class="faint">{t('common.files', { count: a.entries.length })}</span></span>
                    </span>
                  </Checkbox>
                  {#if a.closeFirst}<span class="tag warn">{t('backups.closeFirst')}</span>{/if}
                </li>
              {/each}
            </ul>
          {/if}
          {#if m.own.length}
            <div class="own">
              <Checkbox bind:checked={restoreOwn}>{t('backups.own')}</Checkbox>
            </div>
          {/if}
          <div class="buttons">
            {#if missingApps.length}
              <button type="button" class="btn" onclick={() => void install(missingApps, t('backups.title'))}><Icon name="download" size={14} />{t('backups.installApps', { count: missingApps.length })}</button>
            {/if}
            {#if tweaksToApply.length}
              <button type="button" class="btn" disabled={applying} onclick={applyOldTweaks}><Icon name="sliders" size={14} />{t('backups.applyTweaks', { count: tweaksToApply.length })}</button>
            {/if}
            <span class="grow"></span>
            <button type="button" class="btn primary" disabled={restoring || (!restoreApps.size && !restoreOwn)} onclick={restore}>
              {#if restoring}<span class="spinner"></span>{:else}<Icon name="check" size={15} />{/if}{t('backups.doRestore')}
            </button>
          </div>
        {/if}
      </section>
    </div>
  </div>
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .head h2 {
    margin: 0;
  }
  .head p {
    margin: 2px 0 0;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .apps {
    list-style: none;
    margin: 12px 0 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px 14px;
  }
  .apps li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 4px;
    min-width: 0;
  }
  .apps li :global(.cb) {
    flex: 1;
    min-width: 0;
  }
  .apps li.dim {
    opacity: 0.55;
  }
  .app {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .txt {
    display: grid;
    min-width: 0;
  }
  .note {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 12px 0 0;
  }
  .sub {
    margin: 14px 0 0;
    font-size: var(--fs-sm);
    color: var(--text-2);
  }
  .own {
    margin-top: 12px;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 8px;
    justify-content: flex-end;
    margin-top: 14px;
    flex-wrap: wrap;
  }
  .empty-state.small {
    padding: 20px 0;
  }
</style>
