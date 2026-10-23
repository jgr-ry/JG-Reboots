<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import { t } from '../../i18n/index.svelte';
  import { api, type Check } from '../../api';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText } from '../../stores/actions';
  import { catalog } from '../../stores/catalog.svelte';

  let checks = $state<Check[] | null>(null);
  let running = $state(false);
  let repairing = $state(false);

  async function run() {
    running = true;
    try {
      checks = await api.runDiagnostics();
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      running = false;
    }
  }
  onMount(run);

  async function repair() {
    repairing = true;
    try {
      await api.repairWingetSources();
      toasts.success(t('diag.repaired'));
      await run();
      void catalog.detect();
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      repairing = false;
    }
  }
  async function exportBundle() {
    const path = await api.pickSave(`JG Reboots diagnostico ${new Date().toISOString().slice(0, 10)}.zip`, 'zip', 'ZIP');
    if (!path) return;
    try {
      await api.exportDiagnostics(path);
      toasts.success(t('diag.exported'), undefined, path);
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }

  const ICON: Record<Check['level'], GlyphName> = { ok: 'checkCircle', warn: 'warning', fail: 'xCircle', info: 'info' };
  const problems = $derived((checks ?? []).filter((c) => c.level === 'warn' || c.level === 'fail'));
  const wingetBroken = $derived((checks ?? []).some((c) => (c.id === 'sources' || c.id === 'network') && c.level !== 'ok' && c.level !== 'info'));
  const wingetMissing = $derived((checks ?? []).some((c) => (c.id === 'winget' || c.id === 'wingetDownload') && c.level !== 'ok'));
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('diag.title')}</h1>
          <p>{t('diag.subtitle')}</p>
        </div>
        <div class="actions">
          <button type="button" class="btn" disabled={running} onclick={run}>
            {#if running}<span class="spinner"></span>{:else}<Icon name="restart" size={15} />{/if}{running ? t('diag.running') : t('diag.run')}
          </button>
        </div>
      </header>

      {#if checks}
        <div class="summary card" class:ok={!problems.length}>
          <Icon name={problems.length ? 'warning' : 'checkCircle'} size={22} />
          <strong>{problems.length ? t('diag.problems', { count: problems.length }) : t('diag.allGood')}</strong>
        </div>
        <div class="group">
          {#each checks as c (c.id)}
            <div class="row check {c.level}">
              <span class="ico"><Icon name={ICON[c.level]} size={18} /></span>
              <span class="label">
                {t(`diag.checks.${c.id}`)}
                {#if c.value}<small>{c.value}</small>{/if}
                {#if (c.level === 'warn' || c.level === 'fail') && t(`diag.fix.${c.id}`)}<small class="fix">{t(`diag.fix.${c.id}`)}</small>{/if}
              </span>
            </div>
          {/each}
        </div>
      {:else}
        <div class="empty-state"><span class="spinner"></span><p>{t('diag.running')}</p></div>
      {/if}

      <div class="tools">
        <button type="button" class="btn" class:primary={wingetBroken} disabled={repairing} onclick={repair}>
          {#if repairing}<span class="spinner"></span>{:else}<Icon name="wrench" size={15} />{/if}{t('diag.repair')}
        </button>
        <button type="button" class="btn" class:primary={wingetMissing} onclick={() => void api.openSystemPage('appInstaller')}><Icon name="open" size={15} />{t('diag.appInstaller')}</button>
        <button type="button" class="btn" onclick={exportBundle}><Icon name="export" size={15} />{t('diag.export')}</button>
        <button type="button" class="btn plain" onclick={() => void api.openFolder('data')}><Icon name="folder" size={15} />{t('diag.openData')}</button>
      </div>
      <p class="faint">{t('diag.bundleHint')}</p>
    </div>
  </div>
</div>

<style>
  .summary {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--orange, #f08c00);
  }
  .summary.ok {
    color: var(--green, #30a46c);
  }
  .summary strong {
    color: var(--text);
    font-size: var(--fs-md);
  }
  .check {
    align-items: flex-start;
    justify-content: flex-start;
    gap: 12px;
    padding-top: 10px;
    padding-bottom: 10px;
  }
  .ico {
    flex: none;
    margin-top: 1px;
  }
  .check.ok .ico {
    color: var(--green, #30a46c);
  }
  .check.warn .ico {
    color: var(--orange, #f08c00);
  }
  .check.fail .ico {
    color: var(--red, #e5484d);
  }
  .check.info .ico {
    color: var(--text-3);
  }
  .fix {
    color: var(--text) !important;
  }
  .tools {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
</style>
