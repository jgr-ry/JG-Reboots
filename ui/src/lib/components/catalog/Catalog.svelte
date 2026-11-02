<script lang="ts">
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import AppCard from './AppCard.svelte';
  import { t, l } from '../../i18n/index.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { catalog, searchApps } from '../../stores/catalog.svelte';
  import { settings } from '../../stores/settings.svelte';
  import type { App } from '../../api';
  import { locations } from '../../stores/locations.svelte';

  /** Pseudo-category: the catalog apps already on this PC. */
  const MINE = 'installed';

  let searchEl: HTMLInputElement | undefined = $state();

  const cats = $derived(catalog.data?.categories ?? []);
  const catName = (a: App) => l(cats.find((c) => c.id === a.category)?.name);
  const searching = $derived(ui.search.trim().length > 0);

  /** Search covers every category; otherwise the chosen one (or all). */
  const mine = $derived(ui.category === MINE && !searching);
  const installedIds = $derived(catalog.detection?.installed ?? []);
  const base = $derived(
    mine ? catalog.apps.filter((a) => catalog.isInstalled(a.id)) : searching || !ui.category ? catalog.apps : catalog.apps.filter((a) => a.category === ui.category),
  );
  const matched = $derived(searchApps(base, ui.search, catName));
  const hidden = $derived(settings.value.showInstalled || mine ? [] : matched.filter((a) => catalog.isInstalled(a.id)));
  // Where the installed apps are, for their Open / Folder buttons.
  $effect(() => {
    if (installedIds.length) void locations.load(installedIds);
  });
  const visible = $derived(hidden.length ? matched.filter((a) => !catalog.isInstalled(a.id)) : matched);
  const selectable = $derived(visible.filter((a) => catalog.installable(a) && !catalog.isInstalled(a.id)));
  const allSelected = $derived(selectable.length > 0 && selectable.every((a) => catalog.selected.has(a.id)));

  /** Grouped by category when showing everything. */
  const groups = $derived(
    mine || (ui.category && !searching)
      ? [{ id: ui.category ?? '', apps: visible }]
      : cats.map((c) => ({ id: c.id, apps: visible.filter((a) => a.category === c.id) })).filter((g) => g.apps.length),
  );

  const current = $derived(cats.find((c) => c.id === ui.category));

  function toggleAll() {
    const ids = selectable.map((a) => a.id);
    if (allSelected) catalog.remove(ids);
    else catalog.add(ids);
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      searchEl?.focus();
    } else if (e.key === 'Escape' && document.activeElement === searchEl && ui.search) {
      ui.search = '';
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="page">
  <TitleBar>
    <div class="search">
      <Icon name="search" size={15} />
      <input
        bind:this={searchEl}
        bind:value={ui.search}
        type="search"
        placeholder={t('catalog.search')}
        aria-label={t('catalog.search')}
        spellcheck="false"
      />
      {#if ui.search}
        <button type="button" class="clear" aria-label={t('common.close')} onclick={() => (ui.search = '')}>
          <Icon name="xCircle" size={14} />
        </button>
      {/if}
    </div>
    <div class="spacer" data-tauri-drag-region></div>
  </TitleBar>

  <div class="scroll">
    <div class="content">
      <header class="head">
        <div class="head-title">
          {#if searching}
            <h1>{t('catalog.searchResults', { count: visible.length })}</h1>
          {:else if mine}
            <span class="chip"><Icon name="checkCircle" size={20} /></span>
            <h1>{t('apps.mine')}</h1>
          {:else if current}
            <span class="chip"><Icon name={current.icon as GlyphName} size={20} /></span>
            <h1>{l(current.name)}</h1>
          {:else}
            <span class="chip"><Icon name="grid" size={20} /></span>
            <h1>{t('sidebar.all')}</h1>
          {/if}
        </div>
        {#if selectable.length}
          <button type="button" class="btn sm" onclick={toggleAll}>
            {allSelected ? t('catalog.selectNone') : t('catalog.selectAll')}
          </button>
        {/if}
      </header>

      {#if mine}
        <p class="hint">{installedIds.length ? t('apps.mineHint') : t('apps.mineNone')}</p>
      {/if}
      {#if hidden.length}
        <p class="hint">{t('catalog.hiddenInstalled', { count: hidden.length })}</p>
      {/if}

      {#if searching && !visible.length}
        <div class="empty">
          <Icon name="search" size={28} />
          <p>{t('catalog.noResults', { query: ui.search.trim() })}</p>
        </div>
      {/if}

      {#each groups as g (g.id)}
        <section>
          {#if groups.length > 1 || (searching && groups.length)}
            {@const c = cats.find((x) => x.id === g.id)}
            <button type="button" class="group-title" onclick={() => ui.showCatalog(g.id)}>
              {l(c?.name)}
              <Icon name="chevronRight" size={12} stroke={2} />
            </button>
          {/if}
          <div class="grid">
            {#each g.apps as a (a.id)}
              <AppCard app={a} />
            {/each}
          </div>
        </section>
      {/each}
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
  .search {
    display: flex;
    align-items: center;
    gap: 7px;
    width: min(360px, 50%);
    height: 30px;
    padding: 0 8px 0 10px;
    border-radius: var(--r);
    background: var(--fill);
    color: var(--text-3);
    box-shadow: inset 0 0 0 var(--hair) var(--sep);
  }
  .search:focus-within {
    background: var(--field);
    box-shadow: 0 0 0 3px var(--focus);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--fs);
  }
  .search input::-webkit-search-cancel-button {
    display: none;
  }
  .clear {
    display: grid;
    border: 0;
    background: none;
    color: var(--text-3);
    padding: 2px;
  }
  .spacer {
    flex: 1;
    align-self: stretch;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
  }
  .content {
    max-width: 1180px;
    margin: 0 auto;
    padding: 22px 28px 130px;
    display: grid;
    gap: 22px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .head-title {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--fs-2xl);
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .chip {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 11px;
    background: var(--accent-tint);
    color: var(--accent);
  }
  .hint {
    margin: -12px 0 0;
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .group-title {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 0 0 10px 2px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    font-family: var(--font-display);
    font-size: var(--fs-lg);
    font-weight: 650;
  }
  .group-title :global(svg) {
    color: var(--text-3);
  }
  .group-title:hover :global(svg) {
    color: var(--accent);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: 12px;
  }
  .empty {
    display: grid;
    justify-items: center;
    gap: 10px;
    padding: 60px 0;
    color: var(--text-3);
  }
  .empty p {
    margin: 0;
  }
</style>
