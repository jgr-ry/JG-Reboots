<script lang="ts">
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t } from '../../i18n/index.svelte';
  import { api } from '../../api';
  import { batch } from '../../stores/batch.svelte';
  import { toasts } from '../../stores/toasts.svelte';

  let text = $state<string | null>(null);
  const path = $derived(batch.current?.logPath ?? null);
  const batchState = $derived(batch.current?.state);

  // Re-read when the batch changes state (the file grows while it runs).
  $effect(() => {
    void batchState;
    const p = path;
    if (!p) {
      text = null;
      return;
    }
    api.readLog(p).then((s) => (text = s)).catch(() => (text = null));
  });

  async function copy() {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      toasts.success(t('log.copied'));
    } catch {
      /* clipboard blocked */
    }
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="content">
    <header class="head">
      <div>
        <h1>{t('log.title')}</h1>
        <p>{t('log.subtitle')}</p>
      </div>
      <div class="actions">
        {#if text}
          <button type="button" class="btn" onclick={copy}><Icon name="copy" size={15} />{t('log.copy')}</button>
        {/if}
        <button type="button" class="btn" onclick={() => void api.openLogsFolder()}><Icon name="folder" size={15} />{t('log.openFolder')}</button>
      </div>
    </header>
    {#if text}
      {#if path}<p class="path mono truncate" title={path}>{path}</p>{/if}
      <pre class="log mono">{text}</pre>
    {:else}
      <div class="empty">
        <Icon name="logs" size={30} />
        <p>{t('log.empty')}</p>
      </div>
    {/if}
  </div>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-content);
  }
  .content {
    flex: 1;
    min-height: 0;
    width: 100%;
    max-width: 980px;
    margin: 0 auto;
    padding: 4px 32px 28px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
  }
  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--fs-2xl);
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .head p {
    margin: 4px 0 0;
    color: var(--text-2);
  }
  .actions {
    display: flex;
    gap: 8px;
    flex: none;
  }
  .path {
    margin: 0;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .log {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 16px 18px;
    overflow: auto;
    border-radius: var(--r-lg);
    background: var(--bg-sunken);
    box-shadow: inset 0 0 0 var(--hair) var(--sep);
    font-size: 12px;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
  .empty {
    flex: 1;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 10px;
    color: var(--text-3);
  }
  .empty p {
    margin: 0;
  }
</style>
