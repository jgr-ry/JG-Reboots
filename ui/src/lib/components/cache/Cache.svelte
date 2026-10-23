<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Icon from '../../icons/Icon.svelte';
  import AppIcon from '../AppIcon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { api, type CacheInfo } from '../../api';
  import { catalog } from '../../stores/catalog.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, install } from '../../stores/actions';

  let info = $state<CacheInfo | null>(null);

  async function load() {
    info = await api.cacheInfo().catch((e) => {
      toasts.error(t('common.error'), errorText(e));
      return info;
    });
    void catalog.detect();
  }
  onMount(load);

  async function remove(id: string) {
    try {
      await api.cacheRemove(id);
      await load();
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }
  function clear() {
    ui.confirm = {
      title: t('cache.clearTitle'),
      text: t('cache.clearText'),
      confirm: t('cache.clear'),
      danger: true,
      run: async () => {
        try {
          await api.cacheClear();
          await load();
        } catch (e) {
          toasts.error(t('common.error'), errorText(e));
        }
      },
    };
  }
  const notInstalled = $derived((info?.entries ?? []).map((e) => e.appId).filter((id) => !catalog.isInstalled(id)));
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('cache.title')}</h1>
          <p>{t('cache.subtitle')}</p>
        </div>
        <div class="actions">
          <button type="button" class="btn" onclick={() => void api.openFolder('cache')}><Icon name="folder" size={15} />{t('cache.openFolder')}</button>
        </div>
      </header>

      <div class="group">
        <div class="row">
          <span class="label">{t('cache.use')}<small>{t('settings.useCacheHint')}</small></span>
          <Toggle label={t('cache.use')} checked={settings.value.useCache} onchange={(v) => settings.update({ useCache: v })} />
        </div>
      </div>

      {#if info && info.entries.length}
        <div class="sum">
          <span class="muted">{t('cache.total', { count: info.entries.length, size: i18n.size(info.total) })}</span>
          <span class="grow"></span>
          {#if notInstalled.length}
            <button type="button" class="btn sm primary" onclick={() => void install(notInstalled, t('cache.title'))}><Icon name="download" size={13} />{t('selection.install')} ({notInstalled.length})</button>
          {/if}
          <button type="button" class="btn sm plain danger" onclick={clear}><Icon name="trash" size={13} />{t('cache.clear')}</button>
        </div>
        <ul class="list" role="list">
          {#each info.entries as e (e.appId)}
            {@const app = catalog.app(e.appId)}
            <li>
              {#if app}<AppIcon {app} size={32} />{/if}
              <span class="grow">
                <strong class="truncate">{app?.name ?? e.appId}</strong>
                <span class="faint truncate">{e.version} · {e.installerType.toUpperCase()} · {i18n.size(e.size)} · {i18n.date(e.downloadedMs)}</span>
                <span class="faint mono truncate sha" title={e.sha256}>SHA-256 {e.sha256.slice(0, 16)}…</span>
              </span>
              {#if catalog.isInstalled(e.appId)}<span class="tag ok">{t('catalog.installed')}</span>{/if}
              <button type="button" class="btn sm plain" onclick={() => remove(e.appId)}>{t('cache.remove')}</button>
            </li>
          {/each}
        </ul>
      {:else if info}
        <div class="empty-state">
          <Icon name="download" size={30} />
          <p>{t('cache.empty')}</p>
          <button type="button" class="btn primary" onclick={() => ui.showCatalog(null)}>{t('cache.browse')}</button>
        </div>
      {:else}
        <div class="empty-state"><span class="spinner"></span></div>
      {/if}
    </div>
  </div>
</div>

<style>
  .sum {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .list > li {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .list .grow {
    display: grid;
  }
  .sha {
    font-size: 11px;
  }
</style>
