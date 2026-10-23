<script lang="ts">
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import AppIcon from '../AppIcon.svelte';
  import { t, l, i18n } from '../../i18n/index.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { profiles } from '../../stores/profiles.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { askDeleteProfile, download, exportProfile, install, loadProfile, profileToRecipe, saveProfile } from '../../stores/actions';

  const p = $derived(profiles.get(ui.profileId));
  const apps = $derived(p ? p.apps.map((id) => catalog.app(id)).filter((a) => !!a) : []);
  const installed = $derived(apps.filter((a) => catalog.isInstalled(a.id)).length);
  const catName = (id: string) => l(catalog.data?.categories.find((c) => c.id === id)?.name);

  async function removeApp(id: string) {
    if (!p || p.apps.length <= 1) return;
    await saveProfile(p.id, p.name, p.apps.filter((a) => a !== id));
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  {#if p}
    <div class="scroll">
      <div class="content">
        <header class="head">
          <span class="chip"><Icon name="bookmark" size={22} /></span>
          <div class="title">
            <h1 class="truncate">{p.name}</h1>
            <p>
              {t('common.apps', { count: apps.length })}
              {#if installed}· {t('profiles.alreadyInstalled', { count: installed })}{/if}
              · {t('profiles.updatedAgo', { date: i18n.date(p.updatedMs) })}
            </p>
          </div>
        </header>

        <div class="actions">
          <button type="button" class="btn primary" disabled={batch.running} title={batch.running ? t('selection.busy') : undefined} onclick={() => void install(p.apps)}>
            <Icon name="download" size={15} />{t('profiles.install')}
          </button>
          <button type="button" class="btn" onclick={() => loadProfile(p)}>
            <Icon name="layers" size={15} />{t('profiles.load')}
          </button>
          {#if catalog.selected.size}
            <button type="button" class="btn" onclick={() => void saveProfile(p.id, p.name, [...catalog.selected])}>
              <Icon name="convert" size={15} />{t('profiles.updateFromSelection')}
            </button>
          {/if}
          <span class="grow"></span>
          <button type="button" class="tb" title={t('profiles.download')} aria-label={t('profiles.download')} disabled={batch.running} onclick={() => void download(p.apps, p.name)}>
            <Icon name="arrowDownCircle" size={16} />
          </button>
          <button type="button" class="tb" title={t('profiles.toRecipe')} aria-label={t('profiles.toRecipe')} onclick={() => void profileToRecipe(p)}>
            <Icon name="layers" size={16} />
          </button>
          <button type="button" class="tb" title={t('profiles.rename')} aria-label={t('profiles.rename')} onclick={() => (ui.saveProfile = { id: p.id, name: p.name, apps: [...p.apps] })}>
            <Icon name="pencil" size={16} />
          </button>
          <button type="button" class="tb" title={t('profiles.export')} aria-label={t('profiles.export')} onclick={() => void exportProfile(p)}>
            <Icon name="export" size={16} />
          </button>
          <button type="button" class="tb danger" title={t('common.delete')} aria-label={t('common.delete')} onclick={() => askDeleteProfile(p)}>
            <Icon name="trash" size={16} />
          </button>
        </div>

        <ul class="list" role="list">
          {#each apps as a (a.id)}
            <li>
              <AppIcon app={a} size={34} />
              <div class="name">
                <strong class="truncate">{a.name}</strong>
                <span class="sub">{catName(a.category)} · {a.publisher}</span>
              </div>
              {#if catalog.isInstalled(a.id)}
                <span class="tag ok"><Icon name="check" size={11} stroke={2.2} />{t('catalog.installed')}</span>
              {/if}
              {#if apps.length > 1}
                <button type="button" class="remove" aria-label="{t('common.delete')} {a.name}" title={t('common.delete')} onclick={() => void removeApp(a.id)}>
                  <Icon name="close" size={13} />
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    </div>
  {/if}
</div>

<style>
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
    max-width: 820px;
    margin: 0 auto;
    padding: 4px 32px 120px;
    display: grid;
    gap: 18px;
  }
  .head {
    display: flex;
    gap: 16px;
    align-items: center;
  }
  .chip {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 14px;
    background: linear-gradient(135deg, #8b6bff, #2f7cf6);
    color: #fff;
    box-shadow: 0 6px 18px rgba(80, 60, 220, 0.3);
    flex: none;
  }
  .title {
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--fs-2xl);
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .title p {
    margin: 4px 0 0;
    color: var(--text-2);
  }
  .actions {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }
  .grow {
    flex: 1;
  }
  .tb.danger:hover {
    color: var(--danger);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 6px;
    border-radius: var(--r-lg);
    background: var(--bg-group);
    box-shadow: var(--shadow-card);
    display: grid;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 9px 10px;
  }
  .list li + li {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .name {
    display: grid;
    min-width: 0;
    flex: 1;
  }
  .name strong {
    font-weight: 600;
  }
  .sub {
    color: var(--text-3);
    font-size: var(--fs-sm);
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    height: 18px;
    padding: 0 7px;
    border-radius: 5px;
    font-size: 10.5px;
    font-weight: 600;
  }
  .tag.ok {
    background: color-mix(in srgb, var(--green) 16%, transparent);
    color: var(--success);
  }
  .remove {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-3);
    opacity: 0;
    transition: opacity var(--dur-1);
  }
  li:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  .remove:hover {
    background: var(--fill-2);
    color: var(--danger);
  }
</style>
