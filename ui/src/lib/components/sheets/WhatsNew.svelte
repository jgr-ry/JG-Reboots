<script lang="ts">
  import Sheet from './Sheet.svelte';
  import { t, type MessageKey } from '../../i18n/index.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { settings } from '../../stores/settings.svelte';

  const version = ui.whatsNew!;
  const key = `whatsNew.v${version.replace(/[^0-9A-Za-z]/g, '_')}` as MessageKey;
  const lines = $derived(t(key) === key ? [] : t(key).split('\n'));

  function close() {
    ui.whatsNew = null;
    void settings.update({ seenVersion: version });
  }
</script>

<Sheet title={t('whatsNew.title', { version })} width={500} onclose={close}>
  {#snippet icon()}<img src="/icon.svg" alt="" width="42" height="42" />{/snippet}
  <ul>
    {#each lines as line, i (i)}<li style:animation-delay="{i * 50}ms">{line}</li>{/each}
  </ul>
  {#snippet footer()}
    <span class="grow"></span>
    <button type="button" class="btn lg primary" onclick={close}>{t('whatsNew.ok')}</button>
  {/snippet}
</Sheet>

<style>
  ul {
    margin: 0;
    padding: 4px 0 0 18px;
    display: grid;
    gap: 9px;
    line-height: 1.45;
  }
  li {
    animation: in 360ms var(--ease) both;
  }
  li::marker {
    color: var(--accent);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .grow {
    flex: 1;
  }
</style>
