<script lang="ts">
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import AppIcon from '../AppIcon.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t } from '../../i18n/index.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { askSaveSelection, installSelection, download } from '../../stores/actions';

  const apps = $derived(catalog.selectedApps);
</script>

{#if apps.length}
  <div class="bar" role="region" aria-label={t('selection.count', { count: apps.length })} transition:fly={{ y: 24, duration: 260, easing: cubicOut }}>
    <div class="stack" aria-hidden="true">
      {#each apps.slice(-5) as a (a.id)}
        <span class="it"><AppIcon app={a} size={28} /></span>
      {/each}
    </div>
    <span class="count">{t('selection.count', { count: apps.length })}</span>
    <div class="actions">
      <button type="button" class="btn plain sm" onclick={() => catalog.clear()}>{t('selection.clear')}</button>
      <button type="button" class="btn sm" onclick={askSaveSelection}>
        <Icon name="bookmark" size={14} />
        {t('selection.saveProfile')}
      </button>
      <button
        type="button"
        class="btn sm"
        disabled={batch.running}
        title={t('selection.download')}
        aria-label={t('selection.download')}
        onclick={() => void download(apps.map((a) => a.id))}
      >
        <Icon name="arrowDownCircle" size={15} />
      </button>
      <button
        type="button"
        class="btn primary"
        disabled={batch.running}
        title={batch.running ? t('selection.busy') : undefined}
        onclick={() => void installSelection()}
      >
        <Icon name="download" size={15} />
        {t('selection.install')}
      </button>
    </div>
  </div>
{/if}

<style>
  .bar {
    position: absolute;
    left: 50%;
    bottom: 22px;
    transform: translateX(-50%);
    z-index: 30;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 10px 10px 14px;
    border-radius: 18px;
    background: var(--material-hud);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
    white-space: nowrap;
    max-width: calc(100% - 40px);
  }
  .stack {
    display: flex;
    padding-left: 6px;
  }
  .it {
    margin-left: -8px;
    border-radius: 8px;
    box-shadow: 0 0 0 2px var(--material-thick);
  }
  .count {
    font-weight: 600;
    font-size: var(--fs);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: 6px;
  }
</style>
