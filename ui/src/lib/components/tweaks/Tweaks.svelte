<script lang="ts">
  import { onMount } from 'svelte';
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import { t, l } from '../../i18n/index.svelte';
  import { api, type Tweak } from '../../api';
  import { data } from '../../stores/data.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText } from '../../stores/actions';

  /** Staged changes: tweak id → wanted state. */
  const staged = new SvelteMap<string, boolean>();
  const removing = new SvelteSet<string>();
  let busy = $state(false);
  let needExplorer = $state(false);

  onMount(() => {
    void data.loadTweaks();
  });

  const info = $derived(data.tweaks);
  const build = $derived(settings.sys.build);
  const installedAppx = $derived(info?.appx.filter((a) => a.installed) ?? []);
  const changes = $derived(staged.size + removing.size);

  function stateOf(tw: Tweak) {
    return staged.has(tw.id) ? staged.get(tw.id)! : tw.on;
  }
  function supported(tw: Tweak) {
    return !build || ((!tw.minBuild || build >= tw.minBuild) && (!tw.maxBuild || build <= tw.maxBuild));
  }
  function toggle(tw: Tweak, v: boolean) {
    if (v === tw.on) staged.delete(tw.id);
    else staged.set(tw.id, v);
  }

  async function apply() {
    if (!changes || busy) return;
    busy = true;
    const list = [...staged].map(([id, enable]) => ({ id, enable }));
    try {
      const r = await api.applyTweaks(list, [...removing]);
      const failed = r.results.filter((x) => !x.ok);
      if (r.declined) toasts.error(t('tweaks.declined'));
      else if (failed.length) toasts.error(t('tweaks.someFailed', { count: failed.length }), failed.map((f) => f.message).join('\n'));
      else toasts.success(t('tweaks.applied'), undefined, r.restart === 'reboot' ? t('tweaks.afterReboot') : r.restart === 'signout' ? t('tweaks.afterSignOut') : undefined);
      needExplorer = r.restart === 'explorer' || needExplorer;
      staged.clear();
      removing.clear();
      await data.loadTweaks();
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      busy = false;
    }
  }

  async function restartExplorer() {
    try {
      await api.restartExplorer();
      needExplorer = false;
      toasts.success(t('tweaks.explorerRestarted'));
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('tweaks.title')}</h1>
          <p>{t('tweaks.subtitle')}</p>
        </div>
        <div class="actions">
          <button type="button" class="btn" onclick={() => void api.openSystemPage('restore')}><Icon name="restart" size={15} />{t('tweaks.restorePoints')}</button>
        </div>
      </header>

      {#if needExplorer}
        <div class="banner">
          <Icon name="info" size={18} />
          <span class="grow">{t('tweaks.restart.explorer')}</span>
          <button type="button" class="btn sm primary" onclick={restartExplorer}>{t('tweaks.restartExplorer')}</button>
        </div>
      {/if}

      {#if !info}
        <div class="empty-state"><span class="spinner"></span><p>{t('tweaks.loading')}</p></div>
      {:else}
        {#each info.groups as g (g.id)}
          {@const items = info.tweaks.filter((x) => x.group === g.id && !(x.maxBuild && build && build > x.maxBuild))}
          {#if items.length}
            <section>
              <h2 class="group-title"><Icon name={g.icon as GlyphName} size={15} /> {l(g.name)}</h2>
              <div class="group">
                {#each items as tw (tw.id)}
                  {@const on = stateOf(tw)}
                  <div class="row" class:changed={staged.has(tw.id)} class:off={!supported(tw)}>
                    <span class="label">
                      {l(tw.name)}
                      <small>{l(tw.description)}</small>
                      <span class="meta">
                        {#if tw.admin}<span class="tag warn" title={t('tweaks.adminHint')}><Icon name="shield" size={11} />{t('tweaks.admin')}</span>{/if}
                        {#if tw.restart !== 'none'}<span class="tag">{t(`tweaks.restart.${tw.restart}`)}</span>{/if}
                        {#if !supported(tw)}<span class="tag bad">{t('tweaks.needsBuild')}</span>{/if}
                      </span>
                    </span>
                    <Toggle label={l(tw.name)} checked={on} disabled={!supported(tw) || busy} onchange={(v) => toggle(tw, v)} />
                  </div>
                {/each}
              </div>
            </section>
          {/if}
        {/each}

        <section>
          <h2 class="group-title"><Icon name="trash" size={15} /> {t('tweaks.appx')}</h2>
          <p class="faint hint">{t('tweaks.appxHint')}</p>
          <div class="group">
            {#each installedAppx as a (a.name)}
              <div class="row">
                <Checkbox checked={removing.has(a.name)} disabled={busy} onchange={(v) => (v ? removing.add(a.name) : removing.delete(a.name))}>
                  <span class="appx">
                    {l(a.label)}
                    {#if a.optIn}<span class="tag warn">{t('tweaks.appxOptIn')}</span>{/if}
                    {#if !a.storeId}<span class="tag">{t('tweaks.appxNoStore')}</span>{/if}
                  </span>
                </Checkbox>
              </div>
            {:else}
              <div class="row"><span class="label faint">{t('tweaks.appxNone')}</span></div>
            {/each}
          </div>
        </section>
      {/if}
    </div>
  </div>
  {#if changes}
    <div class="bar-bottom" transition:fly={{ y: 24, duration: 240, easing: cubicOut }}>
      <span class="count">{t('tweaks.apply', { count: changes })}</span>
      <button type="button" class="btn plain sm" disabled={busy} onclick={() => (staged.clear(), removing.clear())}>{t('tweaks.discard')}</button>
      <button type="button" class="btn primary" disabled={busy} onclick={apply}>
        {#if busy}<span class="spinner"></span>{:else}<Icon name="check" size={15} />{/if}
        {t('tweaks.apply', { count: changes })}
      </button>
    </div>
  {/if}
</div>

<style>
  .group-title {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .group-title :global(svg) {
    color: var(--accent);
  }
  .row {
    align-items: flex-start;
    padding-top: 10px;
    padding-bottom: 10px;
  }
  .row :global(.toggle) {
    margin-top: 2px;
  }
  .row.changed {
    background: var(--accent-tint);
  }
  .row.off {
    opacity: 0.6;
  }
  .meta {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
    margin-top: 6px;
  }
  .meta:empty {
    display: none;
  }
  .hint {
    margin: -2px 2px 8px;
  }
  .appx {
    display: inline-flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }
  .count {
    font-weight: 600;
    display: none;
  }
</style>
