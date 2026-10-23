<script lang="ts">
  import TitleBar from '../chrome/TitleBar.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import { t, i18n, NATIVE_NAMES } from '../../i18n/index.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { api, type Accent, type Language, type Theme } from '../../api';

  const ACCENTS: Accent[] = ['blue', 'purple', 'pink', 'red', 'orange', 'yellow', 'green', 'graphite'];
  const SWATCH: Record<Accent, string> = {
    blue: '#007aff',
    purple: '#953d96',
    pink: '#e0408f',
    red: '#e0383e',
    orange: '#f7821b',
    yellow: '#f5b900',
    green: '#4fb135',
    graphite: '#8c8c8c',
  };
  const v = $derived(settings.value);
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
          <button type="button" class="btn sm" onclick={() => void api.openLogsFolder()}>{t('settings.openLogs')}</button>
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
  .foot {
    margin: 0;
    padding: 10px 14px 12px;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
</style>
