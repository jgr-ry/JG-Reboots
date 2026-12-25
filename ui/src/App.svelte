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
  import InventoryView from './lib/components/inventory/InventoryView.svelte';
  import Tweaks from './lib/components/tweaks/Tweaks.svelte';
  import Personalize from './lib/components/personalize/Personalize.svelte';
  import WindowsMods from './lib/components/winmods/WindowsMods.svelte';
  import Cleanup from './lib/components/cleanup/Cleanup.svelte';
  import Optimize from './lib/components/optimize/Optimize.svelte';
  import Recipes from './lib/components/recipes/Recipes.svelte';
  import RecipeEditor from './lib/components/recipes/RecipeEditor.svelte';
  import Scripts from './lib/components/scripts/Scripts.svelte';
  import Backups from './lib/components/backups/Backups.svelte';
  import History from './lib/components/history/History.svelte';
  import Cache from './lib/components/cache/Cache.svelte';
  import Diagnostics from './lib/components/diagnostics/Diagnostics.svelte';
  import PickerSheet from './lib/components/sheets/PickerSheet.svelte';
  import WhatsNew from './lib/components/sheets/WhatsNew.svelte';
  import Setup from './lib/components/setup/Setup.svelte';
  import Icon from './lib/icons/Icon.svelte';
  import { t, type MessageKey } from './lib/i18n/index.svelte';
  import { icons } from './lib/stores/icons.svelte';
  import { updates } from './lib/stores/updates.svelte';
  import Toasts from './lib/components/Toasts.svelte';
  import { ui } from './lib/stores/ui.svelte';
  import { settings } from './lib/stores/settings.svelte';
  import { catalog } from './lib/stores/catalog.svelte';
  import { profiles } from './lib/stores/profiles.svelte';
  import { batch } from './lib/stores/batch.svelte';
  import { afterBatch, resumePending } from './lib/stores/actions';
  import { runDemo } from './lib/demo';

  let ready = $state(false);
  const hasWhatsNew = (v: string) => {
    const key = `whatsNew.v${v.replace(/[^0-9A-Za-z]/g, '_')}` as MessageKey;
    return t(key) !== key;
  };

  onMount(() => {
    const offs: (() => void)[] = [];
    (async () => {
      await settings.load();
      offs.push(await batch.start());
      await Promise.all([catalog.load(), profiles.load()]);
      if (settings.value.loadIcons) offs.push(await icons.start());
      offs.push(await updates.start());
      ready = true;
      if (batch.running) ui.view = 'install';
      // Opened by Windows after the restart a recipe asked for: carry on by itself.
      else if (settings.sys.resume && batch.pending) {
        if (batch.pending.steps.length) void resumePending();
        else void batch.discard();
      }
      // First run: the setup wizard. After an update: what's new (once per version).
      const v = settings.sys.version;
      if (!settings.value.setupDone) ui.setup = true;
      else if (!settings.value.seenVersion) void settings.update({ seenVersion: v });
      else if (settings.value.seenVersion !== v) {
        // Only versions with notes get the sheet; the rest are marked as seen quietly.
        if (hasWhatsNew(v)) ui.whatsNew = v;
        else void settings.update({ seenVersion: v });
      }
      if (api.isMock) {
        document.documentElement.dataset.wallpaper = 'true';
        await runDemo(location.hash);
        window.addEventListener('hashchange', () => location.reload());
      }
    })();
    return () => offs.forEach((f) => f());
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
  const showUpdate = $derived(
    !!updates.available && !updates.progress && updates.dismissed !== updates.available.version && ui.view !== 'settings' && ui.view !== 'install',
  );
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
    {:else if ui.view === 'inventory'}
      <InventoryView />
    {:else if ui.view === 'tweaks'}
      <Tweaks />
    {:else if ui.view === 'personalize'}
      <Personalize />
    {:else if ui.view === 'winmods'}
      <WindowsMods />
    {:else if ui.view === 'cleanup'}
      <Cleanup />
    {:else if ui.view === 'optimize'}
      <Optimize />
    {:else if ui.view === 'recipes'}
      <Recipes />
    {:else if ui.view === 'recipe'}
      {#key ui.recipeId}<RecipeEditor />{/key}
    {:else if ui.view === 'scripts'}
      <Scripts />
    {:else if ui.view === 'backups'}
      <Backups />
    {:else if ui.view === 'history'}
      <History />
    {:else if ui.view === 'cache'}
      <Cache />
    {:else if ui.view === 'diagnostics'}
      <Diagnostics />
    {/if}
    {#if showUpdate}
      <div class="update" transition:fade={{ duration: 200 }}>
        <Icon name="sparkle" size={16} />
        <span>{t(updates.available!.auto ? 'updates.bannerAuto' : 'updates.banner', { version: updates.available!.version })}</span>
        <button type="button" class="btn sm plain" onclick={() => (updates.dismissed = updates.available!.version)}>{t('updates.later')}</button>
        <button type="button" class="btn sm primary" onclick={() => { ui.view = 'settings'; void updates.install(); }}>{t('updates.installNow')}</button>
      </div>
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
{#if ui.picker}
  <PickerSheet />
{/if}
{#if ui.whatsNew && !ui.setup}
  <WhatsNew />
{/if}
{#if ui.setup}
  <Setup />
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
  .update {
    position: absolute;
    top: 10px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 40;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 6px 6px 14px;
    border-radius: 12px;
    background: var(--material-hud);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
    white-space: nowrap;
    font-size: var(--fs);
  }
  .update :global(svg) {
    color: var(--accent);
  }
  .boot {
    position: fixed;
    inset: 0;
    z-index: 2000;
    background: var(--bg-window);
  }
</style>
