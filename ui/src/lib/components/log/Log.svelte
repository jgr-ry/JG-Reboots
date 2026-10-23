<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { api, type LogFile } from '../../api';
  import { batch } from '../../stores/batch.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { toasts } from '../../stores/toasts.svelte';

  let files = $state<LogFile[]>([]);
  let text = $state<string | null>(null);
  const path = $derived(ui.logPath ?? batch.current?.logPath ?? files[0]?.path ?? null);
  const batchState = $derived(batch.current?.state);

  onMount(async () => {
    files = await api.listLogs().catch(() => []);
  });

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
  /** "batch-1729500000000.log" → its date. */
  function when(f: LogFile) {
    const ms = Number(/(\d{12,})/.exec(f.name)?.[1]);
    return ms ? i18n.date(ms) : f.name;
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="content">
    <header class="page-head">
      <div>
        <h1>{t('log.title')}</h1>
        <p>{t('log.subtitle')}</p>
      </div>
      <div class="actions">
        {#if text}
          <button type="button" class="btn" onclick={copy}><Icon name="copy" size={15} />{t('log.copy')}</button>
        {/if}
        <button type="button" class="btn" onclick={() => void api.openFolder('logs')}><Icon name="folder" size={15} />{t('log.openFolder')}</button>
      </div>
    </header>
    <div class="split">
      {#if files.length}
        <ul class="files" role="list">
          {#each files as f (f.path)}
            <li>
              <button type="button" class:active={f.path === path} onclick={() => (ui.logPath = f.path)} title={f.name}>
                <Icon name="logs" size={14} />
                <span class="grow"><span class="truncate">{when(f)}</span><span class="faint">{i18n.size(f.size)}</span></span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="viewer">
        {#if text}
          {#if path}<p class="path mono truncate" title={path}>{path}</p>{/if}
          <pre class="log mono">{text}</pre>
        {:else}
          <div class="empty-state">
            <Icon name="logs" size={30} />
            <p>{t('log.empty')}</p>
          </div>
        {/if}
      </div>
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
  .content {
    flex: 1;
    min-height: 0;
    width: 100%;
    max-width: 1180px;
    margin: 0 auto;
    padding: 4px 32px 28px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .split {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 12px;
  }
  .files {
    list-style: none;
    margin: 0;
    padding: 0;
    width: 210px;
    flex: none;
    overflow-y: auto;
    display: grid;
    align-content: start;
    gap: 1px;
  }
  .files button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
    font-size: var(--fs-sm);
  }
  .files button :global(svg) {
    color: var(--text-3);
    flex: none;
  }
  .files button:hover {
    background: var(--fill);
  }
  .files button.active {
    background: var(--fill-3);
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: flex;
    justify-content: space-between;
    gap: 6px;
  }
  .viewer {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .path {
    margin: 0;
    font-size: var(--fs-xs, 11px);
    color: var(--text-3);
  }
  .log {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 14px 16px;
    overflow: auto;
    border-radius: var(--r-lg, 12px);
    background: var(--bg-group);
    box-shadow: 0 0 0 var(--hair) var(--sep);
    font-size: 12px;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
    user-select: text;
  }
</style>
