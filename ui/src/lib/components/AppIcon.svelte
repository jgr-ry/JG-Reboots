<script lang="ts">
  import type { App } from '../api';
  import { monogram, onColor } from '../util/color';
  import { icons } from '../stores/icons.svelte';

  let { app, size = 44 }: { app: App; size?: number } = $props();
  const fg = $derived(onColor(app.color));
  const src = $derived(icons.get(app.id, app.icon));
  let broken = $state(false);
  // JoseGR's own icons already are full app tiles.
  const full = $derived(!!app.icon?.startsWith('builtin:'));
</script>

{#if src && !broken}
  <span class="icon img" class:full style:--s="{size}px" aria-hidden="true">
    <img {src} alt="" width={size} height={size} draggable="false" onerror={() => (broken = true)} />
  </span>
{:else}
  <span class="icon mono-tile" style:--c={app.color} style:--fg={fg} style:--s="{size}px" aria-hidden="true">
    <span class="mono">{monogram(app.name)}</span>
  </span>
{/if}

<style>
  .icon {
    position: relative;
    display: grid;
    place-items: center;
    width: var(--s);
    height: var(--s);
    flex: none;
    border-radius: calc(var(--s) * 0.24);
    overflow: hidden;
  }
  .img {
    background: #fff;
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.1),
      inset 0 0 0 0.5px rgba(0, 0, 0, 0.08);
  }
  :global([data-theme='dark']) .img {
    background: #f4f4f6;
  }
  .img img {
    width: 78%;
    height: 78%;
    object-fit: contain;
    -webkit-user-drag: none;
  }
  .img.full,
  :global([data-theme='dark']) .img.full {
    background: none;
    box-shadow: none;
  }
  .img.full img {
    width: 100%;
    height: 100%;
  }
  .mono-tile {
    background:
      linear-gradient(160deg, rgba(255, 255, 255, 0.28), rgba(255, 255, 255, 0) 55%),
      linear-gradient(135deg, color-mix(in srgb, var(--c) 82%, white), var(--c) 55%, color-mix(in srgb, var(--c) 80%, black));
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.12),
      0 4px 10px color-mix(in srgb, var(--c) 28%, transparent),
      inset 0 0 0 0.5px rgba(255, 255, 255, 0.25);
    color: var(--fg);
  }
  .mono {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: calc(var(--s) * 0.36);
    letter-spacing: -0.02em;
    line-height: 1;
  }
</style>
