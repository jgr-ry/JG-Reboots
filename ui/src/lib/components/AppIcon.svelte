<script lang="ts">
  import type { App } from '../api';
  import { monogram, onColor } from '../util/color';

  let { app, size = 44 }: { app: App; size?: number } = $props();
  const fg = $derived(onColor(app.color));
</script>

<span
  class="icon"
  style:--c={app.color}
  style:--fg={fg}
  style:--s="{size}px"
  aria-hidden="true"
>
  {#if app.id === 'astra-zip' || app.id === 'astra'}
    <span class="star">✦</span>
  {/if}
  <span class="mono">{monogram(app.name)}</span>
</span>

<style>
  .icon {
    position: relative;
    display: grid;
    place-items: center;
    width: var(--s);
    height: var(--s);
    flex: none;
    border-radius: calc(var(--s) * 0.27);
    background:
      linear-gradient(160deg, rgba(255, 255, 255, 0.28), rgba(255, 255, 255, 0) 55%),
      linear-gradient(135deg, color-mix(in srgb, var(--c) 82%, white), var(--c) 55%, color-mix(in srgb, var(--c) 80%, black));
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.12),
      0 4px 10px color-mix(in srgb, var(--c) 28%, transparent),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.25);
    color: var(--fg);
    overflow: hidden;
  }
  .mono {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: calc(var(--s) * 0.36);
    letter-spacing: -0.02em;
    line-height: 1;
  }
  .star {
    position: absolute;
    top: calc(var(--s) * 0.08);
    right: calc(var(--s) * 0.12);
    font-size: calc(var(--s) * 0.22);
    opacity: 0.9;
  }
</style>
