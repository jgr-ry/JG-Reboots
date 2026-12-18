<script lang="ts">
  import { onMount } from 'svelte';
  import { fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { SvelteSet } from 'svelte/reactivity';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import Checkbox from '../controls/Checkbox.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import { t, l, i18n } from '../../i18n/index.svelte';
  import { api, type MaintenanceAction, type PowerInfo, type StartupItem, type Step } from '../../api';
  import { data } from '../../stores/data.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, runSteps } from '../../stores/actions';

  type Tab = 'maintenance' | 'startup' | 'power';
  let tab = $state<Tab>(ui.optimizeTab ?? 'maintenance');
  $effect(() => {
    ui.optimizeTab = tab;
  });

  // ── Maintenance ──
  const sel = new SvelteSet<string>();
  let sizes = $state<Record<string, number> | null>(null);
  let measuring = $state(false);
  let busy = $state(false);
  const cat = $derived(data.maintenance);
  /** Actions that delete for good or need a restart: asked about separately. */
  const CAREFUL = new Set(['recycle-bin', 'component-resetbase', 'windows-old', 'repair-network']);

  async function measure() {
    measuring = true;
    try {
      sizes = await api.measureMaintenance();
    } catch {
      sizes = {};
    } finally {
      measuring = false;
    }
  }
  const recommended = $derived((cat?.actions ?? []).filter((a) => a.recommended));
  const freeable = $derived(recommended.reduce((n, a) => n + (sizes?.[a.id] ?? 0), 0));
  const selectedActions = $derived((cat?.actions ?? []).filter((a) => sel.has(a.id)));
  const selectedFree = $derived(selectedActions.reduce((n, a) => n + (sizes?.[a.id] ?? 0), 0));

  /** Only one DNS choice at a time: picking one unticks the others. */
  const DNS = ['dns-cloudflare', 'dns-google', 'dns-auto'];
  function toggle(id: string, v: boolean) {
    if (v) {
      if (DNS.includes(id)) for (const d of DNS) sel.delete(d);
      sel.add(id);
    } else sel.delete(id);
  }
  function selectRecommended() {
    for (const a of recommended) sel.add(a.id);
  }

  function askRun() {
    if (!selectedActions.length || busy || batch.running) return;
    const careful = selectedActions.filter((a) => CAREFUL.has(a.id) || a.note);
    const parts = [t('optimize.confirmText')];
    if (selectedActions.some((a) => a.admin)) parts.push(t('optimize.confirmAdmin'));
    if (careful.length) parts.push(t('optimize.confirmCareful', { names: careful.map((a) => l(a.name)).join(', ') }));
    ui.confirm = {
      title: t('optimize.confirmTitle', { count: selectedActions.length }),
      text: parts.join(' '),
      confirm: t('optimize.run', { count: selectedActions.length }),
      danger: selectedActions.some((a) => CAREFUL.has(a.id)),
      run: () => void run(),
    };
  }

  async function run() {
    busy = true;
    try {
      // The restore point and the driver copy before anything changes, then the quick
      // cleanups, the long repairs after, and anything that needs a restart last.
      const FIRST = ['create-restore-point', 'backup-drivers'];
      const order = (a: MaintenanceAction) =>
        FIRST.includes(a.id) ? -1 : a.reboot ? 3 : a.group === 'clean' ? 0 : a.group === 'repair' ? 1 : 2;
      const steps: Step[] = [...selectedActions].sort((a, b) => order(a) - order(b)).map((a) => ({ type: 'maintenance', id: a.id }));
      sel.clear();
      await runSteps(steps, t('optimize.batchTitle'));
      sizes = null;
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      busy = false;
    }
  }

  // ── Startup ──
  let startup = $state<StartupItem[] | null>(null);
  let startupFailed = $state(false);
  let startupBusy = $state<string | null>(null);
  /** Bumped to rebuild the switches when a change didn't happen (refused, failed). */
  let rev = $state(0);
  async function loadStartup() {
    startupFailed = false;
    try {
      startup = await api.listStartup();
    } catch (e) {
      startupFailed = true;
      toasts.error(t('common.error'), errorText(e));
    }
  }
  const key = (s: StartupItem) => `${s.location}|${s.name}`;
  const machineWide = (s: StartupItem) => s.location === 'machineRun' || s.location === 'machineRun32' || s.location === 'commonFolder';
  const display = (s: StartupItem) => s.description || s.name.replace(/\.lnk$/i, '');
  const enabledCount = $derived((startup ?? []).filter((s) => s.enabled).length);
  async function setStartup(s: StartupItem, enable: boolean) {
    startupBusy = key(s);
    try {
      await api.setStartup(s.location, s.name, enable);
      s.enabled = enable;
    } catch (e) {
      toasts.error(t('optimize.startupError'), errorText(e));
      rev++;
    } finally {
      startupBusy = null;
    }
  }

  // ── Power ──
  let power = $state<PowerInfo | null>(null);
  let powerFailed = $state(false);
  let powerBusy = $state(false);
  async function loadPower() {
    powerFailed = false;
    try {
      power = await api.getPower();
    } catch (e) {
      powerFailed = true;
      toasts.error(t('common.error'), errorText(e));
    }
  }
  async function powerDo(f: () => Promise<void>, ok: string) {
    powerBusy = true;
    try {
      await f();
      toasts.success(ok);
      await loadPower();
    } catch (e) {
      toasts.error(t('optimize.powerError'), errorText(e));
      rev++;
    } finally {
      powerBusy = false;
    }
  }
  const HIGH = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c';
  const ULTIMATE = 'e9a42b02-d5df-448d-aa00-03f14749eb61';
  const KNOWN: Record<string, GlyphName> = {
    '381b4222-f694-41f0-9685-ff5bb260df2e': 'gauge',
    'a1841308-3541-4fab-bc81-f71556f20b4a': 'battery',
    [HIGH]: 'bolt',
  };
  const planIcon = (guid: string): GlyphName => KNOWN[guid] ?? 'sliders';
  const hasPlanLike = (rx: RegExp, guid: string) => !!power?.plans.some((p) => p.guid === guid || rx.test(p.name));
  const hasHigh = $derived(hasPlanLike(/high performance|alto rendimiento/i, HIGH));
  const hasUltimate = $derived(hasPlanLike(/ultimate|m[aá]ximo rendimiento/i, ULTIMATE));

  function askHibernation(enable: boolean) {
    if (enable) {
      void powerDo(() => api.setHibernation(true), t('optimize.hibernationOn'));
      return;
    }
    ui.confirm = {
      title: t('optimize.hibernationOffTitle'),
      text: power?.laptop ? `${t('optimize.hibernationOffText')} ${t('optimize.hibernationLaptop')}` : t('optimize.hibernationOffText'),
      confirm: t('optimize.hibernationOff'),
      run: () => void powerDo(() => api.setHibernation(false), t('optimize.hibernationDone')),
    };
    // Until it's confirmed the switch shows what is true now.
    rev++;
  }

  onMount(() => {
    void data.loadMaintenance();
    void measure();
    void loadStartup();
    void loadPower();
  });

  const tabs = $derived([
    { value: 'maintenance' as Tab, label: t('optimize.tabs.maintenance') },
    { value: 'startup' as Tab, label: startup ? `${t('optimize.tabs.startup')} · ${enabledCount}` : t('optimize.tabs.startup') },
    { value: 'power' as Tab, label: t('optimize.tabs.power') },
  ]);
</script>

{#snippet actionRow(a: MaintenanceAction)}
  {@const size = sizes?.[a.id]}
  <div class="row item" class:on={sel.has(a.id)}>
    <Checkbox checked={sel.has(a.id)} disabled={busy} onchange={(v) => toggle(a.id, v)}>
      <span class="txt">
        <strong>{l(a.name)}</strong>
        <small>{l(a.description)}</small>
        {#if a.note}<small class="note"><Icon name="warning" size={11} /> {l(a.note)}</small>{/if}
      </span>
    </Checkbox>
    <span class="tags">
      {#if size != null && a.group === 'clean' && (size > 0 || !a.admin)}<span class="tag" class:accent={size > 2 ** 28}>{size ? i18n.size(size) : t('optimize.empty')}</span>{/if}
      {#if a.minutes && a.minutes !== '<1'}<span class="tag"><Icon name="clock" size={11} />{t('optimize.minutes', { m: a.minutes })}</span>{/if}
      {#if a.reboot}<span class="tag warn"><Icon name="restart" size={11} />{t('optimize.reboot')}</span>{/if}
      {#if a.admin}<span class="tag" title={t('tweaks.admin')}><Icon name="shield" size={11} /></span>{/if}
    </span>
  </div>
{/snippet}

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('optimize.title')}</h1>
          <p>{t('optimize.subtitle')}</p>
        </div>
      </header>

      <Segmented label={t('optimize.title')} bind:value={tab} options={tabs} stretch />

      {#if tab === 'maintenance'}
        <section class="card hero">
          <span class="chip-icon big"><Icon name="sparkle" size={22} /></span>
          <div class="grow">
            <h2>{t('optimize.quick')}</h2>
            {#if measuring && !sizes}
              <p class="faint">{t('optimize.measuring')}</p>
            {:else if freeable > 0}
              <p>{t('optimize.quickFree', { size: i18n.size(freeable) })}</p>
            {:else}
              <p>{t('optimize.quickText')}</p>
            {/if}
            <p class="faint">{t('optimize.quickWhat', { count: recommended.length })}</p>
          </div>
          <div class="hero-actions">
            <button type="button" class="btn primary" disabled={busy || !cat} onclick={selectRecommended}><Icon name="check" size={15} />{t('cleanup.select')}</button>
            <button type="button" class="btn plain sm" disabled={measuring} onclick={measure}>
              {#if measuring}<span class="spinner"></span>{:else}<Icon name="restart" size={13} />{/if}{t('optimize.measure')}
            </button>
          </div>
        </section>

        {#if !cat}
          <div class="empty-state"><span class="spinner"></span></div>
        {:else}
          {#each cat.groups as g (g.id)}
            {@const items = cat.actions.filter((a) => a.group === g.id)}
            {#if items.length}
              <section>
                <h2 class="group-title"><Icon name={g.icon as GlyphName} size={15} /> {l(g.name)}</h2>
                <div class="group">
                  {#each items as a (a.id)}{@render actionRow(a)}{/each}
                </div>
              </section>
            {/if}
          {/each}
          <p class="faint hint">{t('optimize.maintenanceHint')}</p>
        {/if}
      {:else if tab === 'startup'}
        <p class="faint hint">{t('optimize.startupHint')}</p>
        {#if !startup}
          <div class="empty-state">
            {#if startupFailed}<Icon name="warning" size={28} /><p>{t('common.error')}</p>{:else}<span class="spinner"></span><p>{t('common.loading')}</p>{/if}
          </div>
        {:else if !startup.length}
          <div class="empty-state small"><Icon name="checkCircle" size={26} /><p>{t('optimize.startupNone')}</p></div>
        {:else}
          <section>
            <h2 class="group-title"><Icon name="play" size={15} /> {t('optimize.startupCount', { on: enabledCount, total: startup.length })}</h2>
            <div class="group">
              {#each startup as s (`${key(s)}|${rev}`)}
                <div class="row item">
                  <span class="mono" aria-hidden="true">{display(s).slice(0, 1).toUpperCase()}</span>
                  <span class="txt grow">
                    <strong class="truncate">{display(s)}</strong>
                    <small class="truncate" title={s.command}>{[s.publisher, t(`optimize.where.${s.location}`)].filter(Boolean).join(' · ')}</small>
                  </span>
                  <span class="tags">
                    {#if machineWide(s)}<span class="tag" title={t('optimize.everyone')}><Icon name="shield" size={11} /></span>{/if}
                    {#if !s.enabled}<span class="tag">{t('optimize.off')}</span>{/if}
                  </span>
                  <Toggle label={display(s)} checked={s.enabled} disabled={startupBusy === key(s)} onchange={(v) => void setStartup(s, v)} />
                </div>
              {/each}
            </div>
          </section>
          <div class="links">
            <button type="button" class="btn plain sm" onclick={loadStartup}><Icon name="restart" size={13} />{t('common.refresh')}</button>
          </div>
        {/if}
      {:else}
        {#if !power}
          <div class="empty-state">
            {#if powerFailed}<Icon name="warning" size={28} /><p>{t('common.error')}</p>{:else}<span class="spinner"></span><p>{t('common.loading')}</p>{/if}
          </div>
        {:else}
          <section>
            <h2 class="group-title"><Icon name="bolt" size={15} /> {t('optimize.plans')}</h2>
            <p class="faint hint">{t('optimize.plansHint')}</p>
            <div class="plans">
              {#each power.plans as p (p.guid)}
                <button type="button" class="plan" class:active={p.active} disabled={powerBusy || p.active} onclick={() => void powerDo(() => api.setPowerPlan(p.guid), t('optimize.planSet', { name: p.name }))}>
                  <Icon name={planIcon(p.guid)} size={18} />
                  <span class="truncate">{p.name}</span>
                  {#if p.active}<span class="tag ok">{t('optimize.active')}</span>{/if}
                </button>
              {/each}
            </div>
            <div class="group add">
              {#if !hasHigh}
                <div class="row">
                  <span class="label">{t('optimize.addHigh')}<small>{t('optimize.addHighText')}</small></span>
                  <button type="button" class="btn sm" disabled={powerBusy} onclick={() => void powerDo(() => api.addPowerPlan('high'), t('optimize.planAdded'))}><Icon name="plus" size={13} />{t('optimize.add')}</button>
                </div>
              {/if}
              {#if !hasUltimate}
                <div class="row">
                  <span class="label">{t('optimize.addUltimate')}<small>{power.laptop ? t('optimize.addUltimateLaptop') : t('optimize.addUltimateText')}</small></span>
                  <button type="button" class="btn sm" disabled={powerBusy} onclick={() => void powerDo(() => api.addPowerPlan('ultimate'), t('optimize.planAdded'))}><Icon name="plus" size={13} />{t('optimize.add')}</button>
                </div>
              {/if}
            </div>
          </section>
          <section>
            <h2 class="group-title"><Icon name="clock" size={15} /> {t('optimize.hibernation')}</h2>
            <div class="group">
              <div class="row">
                <span class="label">
                  {t('optimize.hibernationLabel')}
                  <small>{power.hibernation ? t('optimize.hibernationUses', { size: i18n.size(power.hiberfileBytes * 0.4) }) : t('optimize.hibernationIsOff')}</small>
                </span>
                {#key rev}<Toggle label={t('optimize.hibernationLabel')} checked={power.hibernation} disabled={powerBusy} onchange={(v) => askHibernation(v)} />{/key}
              </div>
            </div>
          </section>
        {/if}
      {/if}
    </div>
  </div>
  {#if tab === 'maintenance' && sel.size}
    <div class="bar-bottom" transition:fly={{ y: 24, duration: 240, easing: cubicOut }}>
      <button type="button" class="btn plain sm" disabled={busy} onclick={() => sel.clear()}>{t('cleanup.clear')}</button>
      {#if selectedFree > 0}<span class="faint">{t('optimize.willFree', { size: i18n.size(selectedFree) })}</span>{/if}
      <button type="button" class="btn primary" disabled={busy || batch.running} title={batch.running ? t('selection.busy') : undefined} onclick={askRun}>
        {#if busy}<span class="spinner"></span>{:else}<Icon name="wrench" size={15} />{/if}
        {t('optimize.run', { count: sel.size })}
      </button>
    </div>
  {/if}
</div>

<style>
  .hero {
    display: flex;
    align-items: center;
    gap: 16px;
    background:
      radial-gradient(120% 160% at 0% 0%, color-mix(in srgb, #0f9d58 20%, transparent), transparent 60%),
      var(--bg-group);
  }
  .hero h2 {
    margin: 0 0 4px;
    font-size: var(--fs-md);
  }
  .hero p {
    margin: 0;
  }
  .hero-actions {
    display: grid;
    gap: 6px;
    justify-items: end;
  }
  .chip-icon.big {
    width: 46px;
    height: 46px;
    border-radius: 13px;
    background: linear-gradient(135deg, #12b886, #2f7cf6);
    color: #fff;
    flex: none;
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .hint {
    margin: -4px 2px 0;
  }
  .group-title {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .group-title :global(svg) {
    color: var(--accent);
  }
  .item {
    gap: 10px;
  }
  .item :global(.cb) {
    flex: 1;
    min-width: 0;
  }
  .item.on {
    background: var(--accent-tint);
  }
  .txt {
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  .txt small {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .txt small.note {
    color: var(--warning, #b7791f);
    display: flex;
    gap: 4px;
    align-items: baseline;
  }
  .tags {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
    flex: none;
    align-items: center;
  }
  .tags .tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .mono {
    width: 30px;
    height: 30px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    flex: none;
    font-weight: 650;
    background: var(--fill-2);
    color: var(--text-2);
  }
  .links {
    display: flex;
    justify-content: flex-end;
  }
  .plans {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 8px;
    margin: 6px 0 10px;
  }
  .plan {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px;
    border-radius: 12px;
    border: var(--hair) solid var(--sep);
    background: var(--bg-group);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .plan span.truncate {
    flex: 1;
    min-width: 0;
  }
  .plan:hover:not(:disabled) {
    background: var(--fill-1, var(--fill-2));
  }
  .plan.active {
    border-color: var(--accent);
    background: var(--accent-tint);
    cursor: default;
  }
  .plan :global(svg) {
    color: var(--accent);
  }
  .plan:disabled:not(.active) {
    opacity: 0.6;
  }
  .empty-state.small {
    padding: 24px 0;
  }
  .bar-bottom .faint {
    margin-left: auto;
    margin-right: 8px;
  }
</style>
