<script lang="ts">
  import { SvelteMap } from 'svelte/reactivity';
  import Sheet from './Sheet.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Icon from '../../icons/Icon.svelte';
  import AppIcon from '../AppIcon.svelte';
  import StepIcon from '../StepIcon.svelte';
  import { t, l } from '../../i18n/index.svelte';
  import type { Step } from '../../api';
  import { ui } from '../../stores/ui.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { data } from '../../stores/data.svelte';

  const p = ui.picker!;
  let query = $state('');
  /** Picked id → extra value (tweaks: enable). Keeps the order things were picked in. */
  const picked = new SvelteMap<string, boolean>();

  const NOT_IN_RECIPES = new Set(['recycle-bin', 'component-resetbase', 'windows-old', 'repair-network']);
  type Row = { id: string; title: string; sub: string; app?: (typeof catalog.apps)[number] };
  const q = $derived(query.trim().toLowerCase());
  const rows = $derived.by((): Row[] => {
    let all: Row[] = [];
    if (p.kind === 'apps')
      all = catalog.apps
        .filter((a) => a.source.type !== 'link')
        .map((a) => ({ id: a.id, title: a.name, sub: l(catalog.data?.categories.find((c) => c.id === a.category)?.name), app: a }));
    else if (p.kind === 'tweak') all = (data.tweaks?.tweaks ?? []).map((tw) => ({ id: tw.id, title: l(tw.name), sub: l(tw.description) }));
    else if (p.kind === 'appx') all = (data.tweaks?.appx ?? []).map((a) => ({ id: a.name, title: l(a.label), sub: a.name }));
    // Only clear-cut junk: a recipe runs on PCs you can't see (no Office or VPN someone paid for).
    else if (p.kind === 'uninstall') all = (data.bloat?.programs ?? []).filter((b) => b.recommended).map((b) => ({ id: b.id, title: l(b.label), sub: t(`cleanup.junk.${b.category}`) }));
    // Nothing that deletes for good or cuts the network: same reason.
    else if (p.kind === 'maintenance')
      all = (data.maintenance?.actions ?? []).filter((a) => !NOT_IN_RECIPES.has(a.id)).map((a) => ({ id: a.id, title: l(a.name), sub: l(a.description) }));
    else all = data.scripts.map((s) => ({ id: s.id, title: s.name, sub: s.shell === 'powerShell' ? 'PowerShell' : 'CMD' }));
    return q ? all.filter((r) => r.title.toLowerCase().includes(q) || r.sub.toLowerCase().includes(q)) : all;
  });

  const TITLES = { apps: 'recipes.pickApps', tweak: 'recipes.pickTweak', appx: 'recipes.pickAppx', script: 'recipes.pickScript', uninstall: 'recipes.pickUninstall', maintenance: 'recipes.pickMaintenance' } as const;
  if (p.kind === 'uninstall') void data.loadBloat();
  if (p.kind === 'maintenance') void data.loadMaintenance();

  function close() {
    ui.picker = null;
  }
  function toggle(id: string, v: boolean) {
    if (v) picked.set(id, picked.get(id) ?? true);
    else picked.delete(id);
  }
  function submit() {
    const steps: Step[] = [...picked].map(([id, enable]): Step => {
      switch (p.kind) {
        case 'apps':
          return { type: 'app', id };
        case 'tweak':
          return { type: 'tweak', id, enable };
        case 'appx':
          return { type: 'removeAppx', name: id };
        case 'script':
          return { type: 'script', id };
        case 'maintenance':
          return { type: 'maintenance', id };
        case 'uninstall': {
          const b = data.bloat?.programs.find((x) => x.id === id);
          return { type: 'uninstall', id: `bloat:${id}`, name: b ? l(b.label) : id };
        }
      }
    });
    if (steps.length) p.onpick(steps);
    close();
  }
  const sample = $derived<Step>(
    p.kind === 'uninstall' ? { type: 'uninstall', id: '', name: '' } : p.kind === 'maintenance' ? { type: 'maintenance', id: '' } : p.kind === 'tweak' ? { type: 'tweak', id: '', enable: true } : p.kind === 'appx' ? { type: 'removeAppx', name: '' } : p.kind === 'script' ? { type: 'script', id: '' } : { type: 'app', id: '' },
  );
</script>

<Sheet title={t(TITLES[p.kind])} width={540} onclose={close}>
  {#snippet icon()}<StepIcon step={sample} size={40} />{/snippet}
  {#if p.kind === 'apps' || rows.length > 8 || query}
    <div class="search">
      <Icon name="search" size={14} />
      <input class="field" bind:value={query} placeholder={p.kind === 'apps' ? t('catalog.search') : t('common.search')} data-autofocus autocomplete="off" />
    </div>
  {/if}
  <ul class="rows" role="list">
    {#each rows as r (r.id)}
      <li class:on={picked.has(r.id)}>
        <Checkbox checked={picked.has(r.id)} onchange={(v) => toggle(r.id, v)}>
          <span class="row-in">
            {#if r.app}<AppIcon app={r.app} size={28} />{/if}
            <span class="txt">
              <strong class="truncate">{r.title}</strong>
              <span class="faint truncate">{r.sub}</span>
            </span>
          </span>
        </Checkbox>
        {#if p.kind === 'tweak' && picked.has(r.id)}
          <span class="en">
            <span class="faint">{picked.get(r.id) ? t('steps.tweakOn') : t('steps.tweakOff')}</span>
            <Toggle label={r.title} checked={picked.get(r.id)!} onchange={(v) => picked.set(r.id, v)} />
          </span>
        {/if}
      </li>
    {:else}
      <li class="none faint">{p.kind === 'script' && !query ? t('recipes.noScripts') : t('catalog.noResults', { query })}</li>
    {/each}
  </ul>
  {#snippet footer()}
    <span class="grow"></span>
    <button type="button" class="btn lg" onclick={close}>{t('common.cancel')}</button>
    <button type="button" class="btn lg primary" disabled={!picked.size} onclick={submit}>{t('recipes.add_n', { count: picked.size })}</button>
  {/snippet}
</Sheet>

<style>
  .search {
    position: sticky;
    top: -8px;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 8px;
    padding: 4px 0;
    color: var(--text-3);
    background: var(--material-thick);
  }
  .search .field {
    flex: 1;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 1px;
  }
  .rows li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border-radius: 8px;
  }
  .rows li.on {
    background: var(--accent-tint);
  }
  .rows li :global(.cb) {
    flex: 1;
    min-width: 0;
  }
  .row-in {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .txt {
    display: grid;
    min-width: 0;
  }
  .en {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .none {
    padding: 20px 8px;
    justify-content: center;
  }
  .grow {
    flex: 1;
  }
</style>
