<script lang="ts">
  import TitleBar from '../chrome/TitleBar.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import { t, i18n, NATIVE_NAMES } from '../../i18n/index.svelte';
  import { settings, ACCENTS, SWATCH } from '../../stores/settings.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { icons } from '../../stores/icons.svelte';
  import { updates } from '../../stores/updates.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText } from '../../stores/actions';
  import { api, type Language, type Theme } from '../../api';

  const v = $derived(settings.value);
  let makingPortable = $state(false);

  async function makePortable() {
    const dir = await api.pickFolder();
    if (!dir) return;
    makingPortable = true;
    try {
      const path = await api.makePortable(dir);
      toasts.success(t('settings.madePortable', { path }));
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      makingPortable = false;
    }
  }
  function reason(code: string) {
    switch (code) {
      case 'network':
      case 'server':
      case 'noRelease':
      case 'noBuild':
      case 'corrupt':
      case 'disk':
      case 'jobsRunning':
        return t(`updates.reason.${code}`);
      default:
        return t('updates.reason.other');
    }
  }
  const winget = $derived(catalog.detection?.winget);
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="scroll">
    <div class="content">
      <h1>{t('settings.title')}</h1>

      <section>
        <h2 class="group-title">{t('settings.appearance')}</h2>
        <div class="group">
        <div class="row">
          <span class="label">{t('settings.theme')}</span>
          <Segmented
            label={t('settings.theme')}
            value={v.theme}
            options={[
              { value: 'system' as Theme, label: t('settings.themeSystem') },
              { value: 'light' as Theme, label: t('settings.themeLight') },
              { value: 'dark' as Theme, label: t('settings.themeDark') },
            ]}
            onchange={(theme) => void settings.update({ theme })}
          />
        </div>
        <div class="row">
          <span class="label">{t('settings.accent')}</span>
          <div class="swatches" role="radiogroup" aria-label={t('settings.accent')}>
            {#each ACCENTS as a (a)}
              <button
                type="button"
                class="swatch"
                class:on={v.accent === a}
                role="radio"
                aria-checked={v.accent === a}
                aria-label={t(`accent.${a}`)}
                title={t(`accent.${a}`)}
                style:--c={SWATCH[a]}
                onclick={() => void settings.update({ accent: a })}
              ></button>
            {/each}
          </div>
        </div>
        </div>
      </section>

      <section>
        <h2 class="group-title">{t('settings.language')}</h2>
        <div class="group">
        <div class="row">
          <span class="label">{t('settings.language')}</span>
          <Segmented
            label={t('settings.language')}
            value={v.language}
            options={[
              { value: 'system' as Language, label: t('settings.languageSystem', { lang: NATIVE_NAMES[i18n.system] }) },
              { value: 'es' as Language, label: NATIVE_NAMES.es },
              { value: 'en' as Language, label: NATIVE_NAMES.en },
            ]}
            onchange={(language) => void settings.update({ language })}
          />
        </div>
        </div>
      </section>

      <section>
        <h2 class="group-title">{t('settings.catalog')}</h2>
        <div class="group">
        <div class="row">
          <span class="label">{t('settings.showInstalled')}<small>{t('settings.showInstalledHint')}</small></span>
          <Toggle label={t('settings.showInstalled')} checked={v.showInstalled} onchange={(showInstalled) => void settings.update({ showInstalled })} />
        </div>
        <div class="row">
          <span class="label">{t('settings.loadIcons')}<small>{t('settings.loadIconsHint')}</small></span>
          <Toggle label={t('settings.loadIcons')} checked={v.loadIcons} onchange={(loadIcons) => void settings.update({ loadIcons }).then(() => { if (loadIcons) void icons.start(); })} />
        </div>
        </div>
      </section>

      <section>
        <h2 class="group-title">{t('settings.install')}</h2>
        <div class="group">
        <div class="row">
          <span class="label">{t('settings.useCache')}<small>{t('settings.useCacheHint')}</small></span>
          <Toggle label={t('settings.useCache')} checked={v.useCache} onchange={(useCache) => void settings.update({ useCache })} />
        </div>
        <div class="row">
          <span class="label">{t('settings.reports')}<small>{t('settings.reportsHint')}</small></span>
          <Toggle label={t('settings.reports')} checked={v.reports} onchange={(reports) => void settings.update({ reports })} />
        </div>
        <div class="row">
          <span class="label">{t('settings.restorePoint')}<small>{t('settings.restorePointHint')}</small></span>
          <Toggle label={t('settings.restorePoint')} checked={v.restorePoint} onchange={(restorePoint) => void settings.update({ restorePoint })} />
        </div>
        </div>
      </section>

      <section>
        <h2 class="group-title">{t('updates.title')}</h2>
        <div class="group">
        <div class="row">
          <span class="label">
            {#if updates.progress}
              {updates.progress.kind === 'installing' ? t('updates.installingNow') : t('updates.installing', { percent: updates.percent == null ? '' : `${updates.percent} %` })}
            {:else if updates.error}
              {t('updates.error', { reason: reason(updates.error) })}
            {:else if updates.available}
              {t('updates.available', { version: updates.available.version })}
              {#if updates.available.notes}<small class="notes">{updates.available.notes}</small>{/if}
            {:else if updates.checked}
              {t('updates.upToDate')}
            {:else}
              {t('settings.version')} {settings.sys.version}
            {/if}
          </span>
          {#if updates.available && !updates.progress}
            <button type="button" class="btn sm primary" onclick={() => void updates.install()}>{t('updates.install')}</button>
          {:else if !updates.progress}
            <button type="button" class="btn sm" disabled={updates.checking || updates.info?.supported === false} onclick={() => void updates.check()}>
              {#if updates.checking}<span class="spinner"></span>{t('updates.checking')}{:else}{t('updates.check')}{/if}
            </button>
          {/if}
        </div>
        <div class="row">
          <span class="label">{t('updates.auto')}<small>{t('updates.autoHint')}</small></span>
          <Toggle label={t('updates.auto')} checked={v.checkUpdates} onchange={(checkUpdates) => void settings.update({ checkUpdates })} />
        </div>
        {#if updates.info?.automatic !== false}
          <div class="row">
            <span class="label">{t('updates.byItself')}<small>{t('updates.byItselfHint')}</small></span>
            <Toggle label={t('updates.byItself')} checked={v.checkUpdates && v.autoUpdate} disabled={!v.checkUpdates} onchange={(autoUpdate) => void settings.update({ autoUpdate })} />
          </div>
        {/if}
        </div>
      </section>

      <section>
        <h2 class="group-title">{t('settings.logs')}</h2>
        <div class="group">
        <div class="row">
          <span class="label">{t('settings.keepLogs')}<small class="mono">{settings.sys.logsDir}</small></span>
          <select class="field select" value={v.keepLogs} onchange={(e) => void settings.update({ keepLogs: Number((e.target as HTMLSelectElement).value) })}>
            {#each [10, 30, 100] as n (n)}<option value={n}>{n}</option>{/each}
          </select>
          <button type="button" class="btn sm" onclick={() => void api.openFolder('logs')}>{t('settings.openLogs')}</button>
        </div>
        </div>
      </section>

      <section>
        <h2 class="group-title">{t('settings.portable')}</h2>
        <div class="group">
        <div class="row">
          <span class="label">
            {settings.sys.portable ? t('settings.portableOn') : t('settings.portableOff')}
            <small class="mono">{t('settings.dataDir')}: {settings.sys.dataDir}</small>
          </span>
          {#if !settings.sys.portable}
            <button type="button" class="btn sm" disabled={makingPortable} onclick={makePortable}>{t('settings.makePortable')}</button>
          {/if}
          <button type="button" class="btn sm plain" onclick={() => void api.openFolder('data')}>{t('settings.openLogs')}</button>
        </div>
        </div>
      </section>

      <section>
        <h2 class="group-title">{t('settings.about')}</h2>
        <div class="group">
        <div class="row"><span class="label">{t('settings.version')}</span><span class="value tnum">{settings.sys.version}</span></div>
        <div class="row"><span class="label">{t('settings.catalogDate')}</span><span class="value tnum">{catalog.data?.updated ?? '—'} · {t('common.apps', { count: catalog.apps.length })}</span></div>
        <div class="row">
          <span class="label">{t('settings.winget')}</span>
          <span class="value tnum">{winget?.available ? winget.version : t('settings.notAvailable')}</span>
        </div>
        <p class="foot">{t('settings.madeBy')}</p>
        </div>
      </section>
    </div>
  </div>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-content);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
  }
  .content {
    max-width: 680px;
    margin: 0 auto;
    padding: 4px 32px 60px;
    display: grid;
    gap: 22px;
  }
  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--fs-2xl);
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .row {
    gap: 12px;
  }
  .value {
    margin-left: auto;
    color: var(--text-2);
  }
  .swatches {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }
  .swatch {
    width: 20px;
    height: 20px;
    border: 0;
    border-radius: 50%;
    background: var(--c);
    box-shadow: inset 0 0 0 0.5px rgba(0, 0, 0, 0.2);
  }
  .swatch.on {
    box-shadow:
      0 0 0 2px var(--bg-group),
      0 0 0 4px var(--c);
  }
  .select {
    width: auto;
    margin-left: auto;
  }
  .notes {
    white-space: pre-line;
  }
  .foot {
    margin: 0;
    padding: 10px 14px 12px;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
</style>
