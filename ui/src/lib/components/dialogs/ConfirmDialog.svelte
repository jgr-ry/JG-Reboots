<script lang="ts">
  import Dialog from './Dialog.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { t } from '../../i18n/index.svelte';

  const c = $derived(ui.confirm!);

  function close() {
    ui.confirm = null;
  }
  function confirm() {
    const run = c.run;
    ui.confirm = null;
    run();
  }
</script>

<Dialog label={c.title} width={340} onclose={close}>
  <div class="body">
    <img class="appicon" src="/icon.svg" alt="" width="52" height="52" />
    <h2>{c.title}</h2>
    {#if c.text}<p>{c.text}</p>{/if}
  </div>
  <div class="buttons">
    <button type="button" class="btn lg" onclick={close}>{t('common.cancel')}</button>
    <button type="button" class="btn lg primary" class:danger={c.danger} onclick={confirm} data-autofocus>{c.confirm}</button>
  </div>
</Dialog>

<style>
  .body {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 6px;
  }
  .appicon {
    margin-bottom: 6px;
    filter: drop-shadow(0 2px 4px rgba(40, 20, 120, 0.25));
  }
  h2 {
    margin: 0;
    font-size: var(--fs-md);
    font-weight: 700;
    line-height: 1.3;
  }
  p {
    margin: 0;
    color: var(--text-2);
    font-size: var(--fs-sm);
    line-height: 1.4;
  }
  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    margin-top: 18px;
  }
</style>
