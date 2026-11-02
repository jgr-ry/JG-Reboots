<script lang="ts">
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import AppIcon from '../AppIcon.svelte';
  import { t, l, i18n, type MessageKey } from '../../i18n/index.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { profiles } from '../../stores/profiles.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { importProfile, resumePending } from '../../stores/actions';
  import type { View } from '../../stores/ui.svelte';
  import type { Pack } from '../../api';

  const data = $derived(catalog.data);
  const det = $derived(catalog.detection);
  const installedCount = $derived(det?.installed.length ?? 0);

  function packApps(p: Pack) {
    return p.apps.map((id) => catalog.app(id)).filter((a) => !!a);
  }

  const MORE: { view: View; icon: GlyphName; title: MessageKey; text: MessageKey; color: string }[] = [
    { view: 'cleanup', icon: 'sparkle', title: 'sidebar.cleanup', text: 'home.moreCleanup', color: '#e5484d' },
    { view: 'optimize', icon: 'bolt', title: 'sidebar.optimize', text: 'home.moreOptimize', color: '#12b886' },
    { view: 'tweaks', icon: 'sliders', title: 'sidebar.tweaks', text: 'home.moreTweaks', color: '#7c5cff' },
    { view: 'recipes', icon: 'layers', title: 'sidebar.recipes', text: 'home.moreRecipes', color: '#2f7cf6' },
    { view: 'backups', icon: 'archive', title: 'sidebar.backups', text: 'home.moreBackups', color: '#0ea5a4' },
    { view: 'inventory', icon: 'cpu', title: 'sidebar.inventory', text: 'home.moreInventory', color: '#f08c00' },
  ];

  function addPack(p: Pack) {
    catalog.add(p.apps);
    toasts.success(t('home.packAdded'), undefined, l(p.name));
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="scroll">
    <div class="content">
      <section class="hero">
        <div class="hero-text">
          <h1>{t('home.title')}</h1>
          <p>{t('home.subtitle')}</p>
          <div class="actions">
            <button type="button" class="btn primary lg" onclick={() => ui.showCatalog(null)}>
              <Icon name="grid" size={16} />
              {t('home.browse')}
            </button>
            <button type="button" class="btn lg" onclick={() => void importProfile()}>
              <Icon name="upload" size={16} />
              {t('home.import')}
            </button>
          </div>
        </div>
        <div class="status">
          {#if !det}
            <div class="pill"><span class="spinner" aria-hidden="true"></span>{t('home.checking')}</div>
          {:else if det.winget.available}
            <div class="pill ok"><Icon name="checkCircle" size={15} />{t('home.wingetReady', { version: det.winget.version ?? '' })}</div>
          {:else}
            <div class="pill bad" title={t('home.wingetMissingHint')}><Icon name="warning" size={15} />{t('home.wingetMissing')}</div>
          {/if}
          {#if data}
            <div class="facts">
              <span>{t('home.catalogCount', { apps: data.apps.length, categories: data.categories.length })}</span>
              {#if det}<span>· {t('home.installedCount', { count: installedCount })}</span>{/if}
            </div>
          {/if}
        </div>
      </section>

      {#if det && !det.winget.available}
        <div class="notice">
          <Icon name="info" size={18} />
          <span>{t('home.wingetMissingHint')}</span>
        </div>
      {/if}

      {#if batch.pending && batch.pending.steps.length && !batch.running && !(batch.current?.state === 'awaitingReboot' && batch.current.id === batch.pending.fromBatch)}
        {@const p = batch.pending}
        <div class="banner resume">
          <Icon name="restart" size={20} />
          <span class="grow">
            <strong>{t('install.resumeTitle')}</strong>
            <span>{t('install.resumeText', { count: p.steps.length, title: p.title ?? t('install.resumeUntitled') })}</span>
          </span>
          <button type="button" class="btn sm plain" onclick={() => void batch.discard()}>{t('install.discard')}</button>
          <button type="button" class="btn sm primary" onclick={() => void resumePending()}>{t('install.resume')}</button>
        </div>
      {/if}

      {#if data}
        <section>
          <header class="sec">
            <h2>{t('home.packs')}</h2>
            <p>{t('home.packsHint')}</p>
          </header>
          <div class="packs">
            {#each data.packs as p (p.id)}
              {@const apps = packApps(p)}
              <article class="pack">
                <div class="pack-head">
                  <span class="chip"><Icon name={p.icon as GlyphName} size={18} /></span>
                  <div class="pack-title">
                    <h3>{l(p.name)}</h3>
                    <span class="sub">{t('common.apps', { count: apps.length })}</span>
                  </div>
                </div>
                <p class="desc">{l(p.description)}</p>
                <div class="stack">
                  {#each apps.slice(0, 6) as a (a.id)}
                    <span class="stack-item" title={a.name}><AppIcon app={a} size={30} /></span>
                  {/each}
                </div>
                <button type="button" class="btn sm add" onclick={() => addPack(p)}>
                  <Icon name="plus" size={14} />
                  {t('home.addPack')}
                </button>
              </article>
            {/each}
          </div>
        </section>

        <section>
          <header class="sec">
            <h2>{t('home.yourProfiles')}</h2>
          </header>
          {#if profiles.list.length}
            <div class="profiles">
              {#each profiles.list as p (p.id)}
                <button type="button" class="profile" onclick={() => ui.showProfile(p.id)}>
                  <span class="chip small"><Icon name="bookmark" size={15} /></span>
                  <span class="profile-text">
                    <strong class="truncate">{p.name}</strong>
                    <span class="sub">{t('common.apps', { count: p.apps.length })} · {t('profiles.updatedAgo', { date: i18n.date(p.updatedMs) })}</span>
                  </span>
                  <Icon name="chevronRight" size={14} />
                </button>
              {/each}
            </div>
          {:else}
            <div class="empty-card">
              <span class="chip"><Icon name="bookmark" size={18} /></span>
              <div>
                <strong>{t('home.noProfilesTitle')}</strong>
                <p>{t('home.noProfilesText')}</p>
              </div>
            </div>
          {/if}
        </section>

        <section>
          <header class="sec">
            <h2>{t('home.more')}</h2>
          </header>
          <div class="more">
            {#each MORE as m (m.view)}
              <button type="button" class="more-card" onclick={() => (ui.view = m.view)}>
                <span class="chip" style:background={m.color}><Icon name={m.icon} size={18} /></span>
                <strong>{t(m.title)}</strong>
                <span class="sub">{t(m.text)}</span>
              </button>
            {/each}
          </div>
        </section>

        <section>
          <header class="sec">
            <h2>{t('home.categories')}</h2>
          </header>
          <div class="cats">
            {#each data.categories as c (c.id)}
              {@const n = catalog.apps.filter((a) => a.category === c.id).length}
              <button type="button" class="cat" onclick={() => ui.showCatalog(c.id)}>
                <span class="chip"><Icon name={c.icon as GlyphName} size={18} /></span>
                <span class="cat-text">
                  <strong>{l(c.name)}</strong>
                  <span class="sub">{t('common.apps', { count: n })}</span>
                </span>
              </button>
            {/each}
          </div>
        </section>
      {/if}
    </div>
  </div>
</div>

<style>
  .banner.resume {
    align-items: center;
  }
  .banner.resume .grow {
    display: grid;
    gap: 2px;
  }
  .banner.resume .grow span {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .more {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 12px;
  }
  .more-card {
    display: grid;
    justify-items: start;
    gap: 6px;
    padding: 16px;
    border: 0;
    border-radius: var(--r-lg);
    background: var(--bg-grouped);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: left;
    transition: transform var(--dur-2) var(--ease), box-shadow var(--dur-2);
  }
  .more-card:hover {
    transform: translateY(-2px);
  }
  .more-card .chip {
    color: #fff;
    margin-bottom: 4px;
  }
  .more-card strong {
    font-weight: 650;
  }
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg-content);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
  }
  .content {
    max-width: 980px;
    margin: 0 auto;
    padding: 4px 32px 120px;
    display: grid;
    gap: 34px;
  }
  .hero {
    position: relative;
    display: grid;
    gap: 22px;
    padding: 34px 34px 28px;
    border-radius: var(--r-xl);
    overflow: hidden;
    background:
      radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, #8b6bff 26%, transparent), transparent 60%),
      radial-gradient(90% 120% at 100% 100%, color-mix(in srgb, #2f7cf6 22%, transparent), transparent 60%),
      var(--bg-grouped);
    box-shadow: var(--shadow-card);
  }
  h1 {
    margin: 0 0 8px;
    font-family: var(--font-display);
    font-size: 30px;
    font-weight: 700;
    letter-spacing: -0.025em;
    line-height: 1.15;
  }
  .hero p {
    margin: 0;
    max-width: 560px;
    color: var(--text-2);
    font-size: var(--fs-lg);
    line-height: 1.5;
  }
  .actions {
    display: flex;
    gap: 10px;
    margin-top: 20px;
    flex-wrap: wrap;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 28px;
    padding: 0 12px;
    border-radius: 99px;
    background: var(--material-thick);
    box-shadow: var(--shadow-sm);
    font-size: var(--fs-sm);
    font-weight: 550;
    color: var(--text-2);
  }
  .pill.ok {
    color: var(--success);
  }
  .pill.bad {
    color: var(--danger);
  }
  .facts {
    color: var(--text-2);
    font-size: var(--fs-sm);
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .spinner {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid var(--fill-3);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .notice {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 12px 16px;
    border-radius: var(--r-lg);
    background: color-mix(in srgb, var(--orange) 14%, transparent);
    color: var(--warning-text);
    font-size: var(--fs);
    margin-top: -18px;
  }
  .sec {
    margin-bottom: 12px;
  }
  .sec h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--fs-xl);
    font-weight: 650;
    letter-spacing: -0.015em;
  }
  .sec p {
    margin: 4px 0 0;
    color: var(--text-2);
    font-size: var(--fs);
  }
  .chip {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--accent-tint);
    color: var(--accent);
    flex: none;
  }
  .chip.small {
    width: 30px;
    height: 30px;
    border-radius: 8px;
  }
  .packs {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 12px;
  }
  .pack {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    border-radius: var(--r-lg);
    background: var(--bg-group);
    box-shadow: var(--shadow-card);
  }
  .pack-head {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .pack-title h3 {
    margin: 0;
    font-size: var(--fs-md);
    font-weight: 650;
  }
  .sub {
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .desc {
    margin: 0;
    color: var(--text-2);
    font-size: var(--fs);
    line-height: 1.45;
    flex: 1;
  }
  .stack {
    display: flex;
    padding-left: 6px;
  }
  .stack-item {
    margin-left: -6px;
    border-radius: 9px;
    box-shadow: 0 0 0 2px var(--bg-group);
  }
  .add {
    align-self: flex-start;
  }
  .profiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 10px;
  }
  .profile,
  .cat {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 0;
    border-radius: var(--r-lg);
    background: var(--bg-group);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: left;
    min-width: 0;
    transition:
      transform var(--dur-2) var(--ease),
      box-shadow var(--dur-2) var(--ease);
  }
  .profile:hover,
  .cat:hover {
    transform: translateY(-1px);
    box-shadow: var(--shadow-pop);
  }
  .profile :global(svg:last-child) {
    color: var(--text-3);
    margin-left: auto;
  }
  .profile-text,
  .cat-text {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .profile-text strong,
  .cat-text strong {
    font-weight: 600;
  }
  .empty-card {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    padding: 18px;
    border-radius: var(--r-lg);
    border: 1px dashed var(--sep-strong);
  }
  .empty-card p {
    margin: 4px 0 0;
    color: var(--text-2);
    line-height: 1.45;
  }
  .cats {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 10px;
  }
</style>
