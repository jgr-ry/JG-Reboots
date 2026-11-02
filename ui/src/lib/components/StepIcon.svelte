<script lang="ts">
  import type { Step } from '../api';
  import AppIcon from './AppIcon.svelte';
  import Icon from '../icons/Icon.svelte';
  import type { GlyphName } from '../icons/glyphs';
  import { catalog } from '../stores/catalog.svelte';

  let { step, size = 34 }: { step: Step; size?: number } = $props();

  const LOOK: Record<string, { icon: GlyphName; color: string }> = {
    app: { icon: 'grid', color: '#2f7cf6' },
    download: { icon: 'download', color: '#2f7cf6' },
    tweak: { icon: 'sliders', color: '#7c5cff' },
    removeAppx: { icon: 'trash', color: '#e5484d' },
    removeProvisioned: { icon: 'user', color: '#e5484d' },
    uninstall: { icon: 'boxArrow', color: '#d9480f' },
    maintenance: { icon: 'wrench', color: '#0f9d58' },
    script: { icon: 'code', color: '#3a3f4b' },
    restore: { icon: 'archive', color: '#0ea5a4' },
    reboot: { icon: 'restart', color: '#f08c00' },
  };
  const app = $derived(step.type === 'app' || step.type === 'download' ? catalog.app(step.id) : undefined);
  const look = $derived(LOOK[step.type]);
</script>

{#if app}
  <span class="wrap" style:--s="{size}px">
    <AppIcon {app} {size} />
    {#if step.type === 'download'}<span class="badge"><Icon name="download" size={Math.round(size * 0.34)} stroke={2.2} /></span>{/if}
  </span>
{:else if look}
  <span class="tile" style:--c={look.color} style:--s="{size}px" aria-hidden="true">
    <Icon name={look.icon} size={Math.round(size * 0.52)} stroke={1.7} />
  </span>
{/if}

<style>
  .wrap {
    position: relative;
    display: inline-grid;
    flex: none;
  }
  .badge {
    position: absolute;
    right: -4px;
    bottom: -4px;
    display: grid;
    place-items: center;
    width: calc(var(--s) * 0.5);
    height: calc(var(--s) * 0.5);
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: 0 0 0 2px var(--bg-group);
  }
  .tile {
    display: grid;
    place-items: center;
    width: var(--s);
    height: var(--s);
    border-radius: calc(var(--s) * 0.24);
    flex: none;
    color: #fff;
    background: linear-gradient(135deg, color-mix(in srgb, var(--c) 78%, white), var(--c) 60%, color-mix(in srgb, var(--c) 82%, black));
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.12),
      0 4px 10px color-mix(in srgb, var(--c) 26%, transparent);
  }
</style>
