<script lang="ts">
  import type { App } from '../../api';
  import AppIcon from '../AppIcon.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t, l } from '../../i18n/index.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { api } from '../../api';
  import { locations } from '../../stores/locations.svelte';

  let { app }: { app: App } = $props();

  const link = $derived(app.source.type === 'link');
  const selected = $derived(catalog.selected.has(app.id));
  const installed = $derived(catalog.isInstalled(app.id));
  const loc = $derived(installed ? locations.get(app.id) : undefined);

  function activate() {
    if (link && app.source.type === 'link') void api.openAppUrl(app.source.url);
    else catalog.toggle(app.id);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === ' ' || e.key === 'Enter') {
      e.preventDefault();
      activate();
    }
  }
</script>

<div
  class="card"
  class:selected
  class:link
  role="button"
  aria-pressed={link ? undefined : selected}
  tabindex="0"
  onclick={activate}
  {onkeydown}
>
  <div class="head">
    <AppIcon {app} size={44} />
    <div class="title">
      <h3 class="truncate">{app.name}</h3>
      <span class="pub truncate">{app.publisher}</span>
    </div>
    {#if link}
      <span class="open" title={t('catalog.openSite')}><Icon name="open" size={16} /></span>
    {:else}
      <span class="check" aria-hidden="true">
        <svg viewBox="0 0 12 12" width="12" height="12"><path d="M2.5 6.3 5 8.6l4.6-5.2" /></svg>
      </span>
    {/if}
  </div>
  <p class="desc">{l(app.description)}</p>
  <div class="tags">
    {#if installed}
      <span class="tag ok"><Icon name="check" size={11} stroke={2.2} />{t('catalog.installed')}</span>
    {/if}
    {#if catalog.isCached(app.id)}
      <span class="tag" title={t('cache.title')}><Icon name="arrowDownCircle" size={11} />{t('catalog.cached')}</span>
    {/if}
    {#if app.tags.includes('jgr')}
      <span class="tag accent">✦ {t('catalog.jgr')}</span>
    {/if}
    {#if link}
      <span class="tag" title={t('catalog.webHint')}><Icon name="globe" size={11} />{t('catalog.web')}</span>
    {/if}
    {#if app.interactive}
      <span class="tag warn" title={t('catalog.interactiveHint')}><Icon name="info" size={11} />{t('catalog.interactive')}</span>
    {/if}
    {#if app.note}
      <span class="note">{l(app.note)}</span>
    {/if}
  </div>
  {#if loc}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="installed-acts" onclick={(e) => e.stopPropagation()}>
      <button type="button" class="btn sm" onclick={() => void locations.open(app.id, app.name)}><Icon name="play" size={12} />{t('apps.open')}</button>
      {#if loc.folder || loc.exe}
        <button type="button" class="btn sm plain" title={t('apps.revealTitle', { path: loc.folder ?? loc.exe ?? '' })} onclick={() => void locations.reveal(app.id, app.name)}><Icon name="folder" size={13} />{t('apps.folder')}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .installed-acts {
    display: flex;
    gap: 6px;
    margin-top: auto;
    padding-top: 2px;
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border-radius: var(--r-lg);
    background: var(--bg-group);
    box-shadow: var(--shadow-card);
    cursor: default;
    outline: none;
    transition:
      transform var(--dur-2) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      background var(--dur-2);
    min-width: 0;
  }
  .card:hover {
    transform: translateY(-1px);
    box-shadow: var(--shadow-pop);
  }
  .card:focus-visible {
    box-shadow:
      0 0 0 3px var(--focus),
      var(--shadow-card);
  }
  .card.selected {
    background: color-mix(in srgb, var(--accent) 7%, var(--bg-group));
    box-shadow:
      0 0 0 2px var(--accent),
      var(--shadow-card);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .title {
    display: grid;
    min-width: 0;
    flex: 1;
  }
  h3 {
    margin: 0;
    font-size: var(--fs-md);
    font-weight: 650;
    letter-spacing: -0.01em;
  }
  .pub {
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .check {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1.5px var(--sep-strong);
    flex: none;
    align-self: flex-start;
    transition:
      background var(--dur-2) var(--ease),
      box-shadow var(--dur-2) var(--ease),
      transform var(--dur-2) var(--ease);
  }
  .check path {
    fill: none;
    stroke: var(--on-accent);
    stroke-width: 1.9;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 12;
    stroke-dashoffset: 12;
    transition: stroke-dashoffset var(--dur-3) var(--ease);
  }
  .selected .check {
    background: var(--accent);
    box-shadow: none;
    transform: scale(1.04);
  }
  .selected .check path {
    stroke-dashoffset: 0;
  }
  .open {
    color: var(--text-3);
    align-self: flex-start;
  }
  .link:hover .open {
    color: var(--accent);
  }
  .desc {
    margin: 0;
    color: var(--text-2);
    font-size: var(--fs);
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    min-height: 2.9em;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    align-items: center;
    min-height: 18px;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 18px;
    padding: 0 7px;
    border-radius: 5px;
    background: var(--fill-2);
    color: var(--text-2);
    font-size: 10.5px;
    font-weight: 600;
  }
  .tag.ok {
    background: color-mix(in srgb, var(--green) 16%, transparent);
    color: var(--success);
  }
  .tag.accent {
    background: var(--accent-tint);
    color: var(--accent-text);
  }
  .tag.warn {
    background: color-mix(in srgb, var(--orange) 16%, transparent);
    color: var(--warning-text);
  }
  .note {
    color: var(--text-3);
    font-size: var(--fs-sm);
    line-height: 1.35;
  }
</style>
