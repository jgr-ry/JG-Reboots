<script lang="ts">
  import { onMount } from 'svelte';
  import { fade } from 'svelte/transition';
  import { api } from './lib/api';
  import Sidebar from './lib/components/chrome/Sidebar.svelte';
  import Home from './lib/components/home/Home.svelte';
  import Catalog from './lib/components/catalog/Catalog.svelte';
  import SelectionBar from './lib/components/catalog/SelectionBar.svelte';
  import Install from './lib/components/install/Install.svelte';
  import ProfileView from './lib/components/profiles/ProfileView.svelte';
  import SaveProfileSheet from './lib/components/profiles/SaveProfileSheet.svelte';
  import Log from './lib/components/log/Log.svelte';
  import Settings from './lib/components/settings/Settings.svelte';
  import ConfirmDialog from './lib/components/dialogs/ConfirmDialog.svelte';
  import Toasts from './lib/components/Toasts.svelte';
  import { ui } from './lib/stores/ui.svelte';
  import { settings } from './lib/stores/settings.svelte';
  import { catalog } from './lib/stores/catalog.svelte';
  import { profiles } from './lib/stores/profiles.svelte';
  import { batch } from './lib/stores/batch.svelte';
  import { afterBatch } from './lib/stores/actions';
  import { runDemo } from './lib/demo';

  let ready = $state(false);

  onMount(() => {
    let off: (() => void) | undefined;
    (async () => {
      await settings.load();
      off = await batch.start();
      await Promise.all([catalog.load(), profiles.load()]);
      ready = true;
      if (batch.running) ui.view = 'install';
      if (api.isMock) {
        document.documentElement.dataset.wallpaper = 'true';
        await runDemo(location.hash);
        window.addEventListener('hashchange', () => location.reload());
      }
    })();
    return () => off?.();
  });

  // When a batch ends: refresh what's installed and drop what went fine from the selection.
  let handled = -1;
  $effect(() => {
    const b = batch.current;
    if (b && b.state !== 'running' && handled !== b.id) {
      handled = b.id;
      if (ready) afterBatch();
    }
  });

  function onkeydown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (!mod || ui.modal) return;
    if (e.key === ',') {
      e.preventDefault();
      ui.view = 'settings';
    }
  }

  const showBar = $derived(ui.view === 'home' || ui.view === 'catalog' || ui.view === 'profile');
</script>

<svelte:window {onkeydown} />
<svelte:document
  oncontextmenu={(e) => {
    const el = e.target as HTMLElement;
    if (!el.closest('input, textarea, pre')) e.preventDefault();
  }}
/>

<div class="window" class:ready>
  <Sidebar />
  <main class="main">
    {#if ui.view === 'home'}
      <Home />
    {:else if ui.view === 'catalog'}
      <Catalog />
    {:else if ui.view === 'install'}
      <Install />
    {:else if ui.view === 'profile'}
      <ProfileView />
    {:else if ui.view === 'log'}
      <Log />
    {:else if ui.view === 'settings'}
      <Settings />
    {/if}
    {#if showBar}
      <SelectionBar />
    {/if}
  </main>
</div>

{#if ui.saveProfile}
  <SaveProfileSheet />
{/if}
{#if ui.confirm}
  <ConfirmDialog />
{/if}
<Toasts />

{#if !ready}
  <div class="boot" out:fade={{ duration: 200 }}></div>
{/if}

<style>
  .window {
    display: flex;
    height: 100%;
    overflow: hidden;
  }
  :global([data-wallpaper='true']) .window {
    position: absolute;
    inset: 0;
  }
  .main {
    flex: 1;
    min-width: 0;
    height: 100%;
    position: relative;
  }
  .boot {
    position: fixed;
    inset: 0;
    z-index: 2000;
    background: var(--bg-window);
  }
</style>
