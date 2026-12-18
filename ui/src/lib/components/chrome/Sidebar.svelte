<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import { t, l, type MessageKey } from '../../i18n/index.svelte';
  import { ui, type View } from '../../stores/ui.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { profiles } from '../../stores/profiles.svelte';
  import { batch, batchFraction } from '../../stores/batch.svelte';
  import { importProfile } from '../../stores/actions';

  const cats = $derived(catalog.data?.categories ?? []);
  const counts = $derived(
    Object.fromEntries(cats.map((c) => [c.id, catalog.apps.filter((a) => a.category === c.id).length])),
  );
  const fraction = $derived(batch.current ? batchFraction(batch.current) : 0);
  type NavItem = { view: View; icon: GlyphName; key: MessageKey };
  const MY_PC: NavItem[] = [
    { view: 'inventory', icon: 'cpu', key: 'sidebar.inventory' },
    { view: 'cleanup', icon: 'sparkle', key: 'sidebar.cleanup' },
    { view: 'optimize', icon: 'bolt', key: 'sidebar.optimize' },
    { view: 'tweaks', icon: 'sliders', key: 'sidebar.tweaks' },
    { view: 'personalize', icon: 'paint', key: 'sidebar.personalize' },
    { view: 'winmods', icon: 'windows', key: 'sidebar.winmods' },
  ];
  const AUTOMATE: NavItem[] = [
    { view: 'recipes', icon: 'layers', key: 'sidebar.recipes' },
    { view: 'scripts', icon: 'code', key: 'sidebar.scripts' },
  ];
  const TOOLS: NavItem[] = [
    { view: 'backups', icon: 'archive', key: 'sidebar.backups' },
    { view: 'cache', icon: 'download', key: 'sidebar.cache' },
    { view: 'history', icon: 'clock', key: 'sidebar.history' },
    { view: 'diagnostics', icon: 'test', key: 'sidebar.diagnostics' },
  ];
  const isActive = (v: View) => ui.view === v || (v === 'recipes' && ui.view === 'recipe');
  const ring = $derived(2 * Math.PI * 6.5);
</script>

{#snippet navList(items: NavItem[])}
  <ul class="nav" role="list">
    {#each items as it (it.view)}
      <li>
        <button type="button" class="item" class:active={isActive(it.view)} onclick={() => (ui.view = it.view)}>
          <span class="ico"><Icon name={it.icon} size={16} /></span>
          <span class="truncate">{t(it.key)}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

<nav class="sidebar" aria-label={t('sidebar.label')}>
  <div class="top" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <img src="/icon.svg" alt="" width="22" height="22" />
      <span>JG Reboots</span>
    </div>
  </div>

  <div class="scroll">
    <ul class="nav" role="list">
      <li>
        <button type="button" class="item" class:active={ui.view === 'home'} onclick={() => (ui.view = 'home')}>
          <span class="ico"><Icon name="home" size={16} /></span>
          <span class="truncate">{t('sidebar.home')}</span>
        </button>
      </li>
      {#if batch.current}
        <li>
          <button type="button" class="item" class:active={ui.view === 'install'} onclick={() => (ui.view = 'install')}>
            <span class="ico">
              {#if batch.running}
                <svg width="16" height="16" viewBox="0 0 16 16" class="ring" aria-hidden="true">
                  <circle cx="8" cy="8" r="6.5" class="track" />
                  <circle cx="8" cy="8" r="6.5" class="bar" stroke-dasharray={ring} stroke-dashoffset={ring * (1 - fraction)} />
                </svg>
              {:else}
                <Icon name="download" size={16} />
              {/if}
            </span>
            <span class="truncate">{t('sidebar.install')}</span>
            {#if batch.running}<span class="count tnum">{Math.round(fraction * 100)}%</span>{/if}
          </button>
        </li>
      {/if}
    </ul>

    <h2 class="section">{t('sidebar.catalog')}</h2>
    <ul class="nav" role="list">
      <li>
        <button
          type="button"
          class="item"
          class:active={ui.view === 'catalog' && ui.category === null}
          onclick={() => ui.showCatalog(null)}
        >
          <span class="ico"><Icon name="grid" size={16} /></span>
          <span class="truncate">{t('sidebar.all')}</span>
          <span class="count tnum">{catalog.apps.length}</span>
        </button>
      </li>
      {#if catalog.detection?.installed.length}
        <li>
          <button type="button" class="item" class:active={ui.view === 'catalog' && ui.category === 'installed'} onclick={() => ui.showCatalog('installed')}>
            <span class="ico"><Icon name="checkCircle" size={16} /></span>
            <span class="truncate">{t('apps.mine')}</span>
            <span class="count tnum">{catalog.detection.installed.length}</span>
          </button>
        </li>
      {/if}
      {#each cats as c (c.id)}
        <li>
          <button
            type="button"
            class="item"
            class:active={ui.view === 'catalog' && ui.category === c.id}
            onclick={() => ui.showCatalog(c.id)}
          >
            <span class="ico"><Icon name={c.icon as GlyphName} size={16} /></span>
            <span class="truncate">{l(c.name)}</span>
            <span class="count tnum">{counts[c.id]}</span>
          </button>
        </li>
      {/each}
    </ul>

    <h2 class="section">{t('sidebar.myPc')}</h2>
    {@render navList(MY_PC)}

    <h2 class="section">{t('sidebar.automate')}</h2>
    {@render navList(AUTOMATE)}

    <h2 class="section">{t('sidebar.profiles')}</h2>
    <ul class="nav" role="list">
      {#each profiles.list as p (p.id)}
        <li>
          <button
            type="button"
            class="item"
            class:active={ui.view === 'profile' && ui.profileId === p.id}
            onclick={() => ui.showProfile(p.id)}
            title={p.name}
          >
            <span class="ico"><Icon name="bookmark" size={16} /></span>
            <span class="truncate">{p.name}</span>
            <span class="count tnum">{p.apps.length}</span>
          </button>
        </li>
      {:else}
        <li class="empty">{t('sidebar.noProfiles')}</li>
      {/each}
      <li>
        <button type="button" class="item subtle" onclick={() => void importProfile()}>
          <span class="ico"><Icon name="upload" size={16} /></span>
          <span class="truncate">{t('sidebar.importProfile')}</span>
        </button>
      </li>
    </ul>

    <h2 class="section">{t('sidebar.tools')}</h2>
    {@render navList(TOOLS)}
  </div>

  <div class="bottom">
    <button type="button" class="item" class:active={ui.view === 'log'} onclick={() => (ui.view = 'log')}>
      <span class="ico"><Icon name="logs" size={16} /></span>
      <span class="truncate">{t('sidebar.log')}</span>
    </button>
    <button type="button" class="item" class:active={ui.view === 'settings'} onclick={() => (ui.view = 'settings')}>
      <span class="ico"><Icon name="gear" size={16} /></span>
      <span class="truncate">{t('sidebar.settings')}</span>
    </button>
  </div>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    width: var(--sidebar-w);
    height: 100%;
    background: var(--bg-sidebar);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: inset calc(-1 * var(--hair)) 0 0 var(--sep-strong);
    min-width: 0;
    flex: none;
  }
  :global([data-wallpaper='true']) .sidebar {
    background: color-mix(in srgb, var(--bg-sidebar) 55%, transparent);
  }
  .top {
    height: var(--toolbar-h);
    flex: none;
    display: flex;
    align-items: center;
    padding: 0 16px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    font-family: var(--font-display);
    font-weight: 650;
    font-size: var(--fs-md);
    letter-spacing: -0.015em;
    color: var(--text);
  }
  .brand img {
    filter: drop-shadow(0 1px 1.5px rgba(40, 20, 120, 0.3));
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0 10px 10px;
  }
  .section {
    margin: 16px 8px 4px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--text-3);
  }
  .nav {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 1px;
  }
  .nav li {
    min-width: 0;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 28px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text);
    font-size: var(--fs);
    text-align: left;
    min-width: 0;
  }
  .item:hover {
    background: var(--fill);
  }
  .item.active {
    background: var(--fill-3);
  }
  .item:focus-visible {
    box-shadow: inset 0 0 0 2px var(--focus);
  }
  .item.subtle {
    color: var(--text-2);
  }
  .item.subtle .ico {
    color: var(--text-3);
  }
  .ico {
    display: grid;
    place-items: center;
    width: 18px;
    color: var(--accent);
    flex: none;
  }
  .count {
    margin-left: auto;
    color: var(--text-3);
    font-size: var(--fs-sm);
    flex: none;
  }
  .ring .track {
    fill: none;
    stroke: var(--fill-3);
    stroke-width: 2;
  }
  .ring .bar {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linecap: round;
    transform: rotate(-90deg);
    transform-origin: center;
    transition: stroke-dashoffset var(--dur-3) var(--ease);
  }
  .empty {
    padding: 4px 10px;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .bottom {
    padding: 8px 10px 10px;
    box-shadow: inset 0 var(--hair) 0 var(--sep);
    display: grid;
    gap: 1px;
  }
</style>
