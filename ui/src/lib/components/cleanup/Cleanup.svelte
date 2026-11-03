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
  import { api, type AppxApp, type AppxCategory, type CleanupInfo, type Program, type Step, type Tweak } from '../../api';
  import { data } from '../../stores/data.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, runSteps } from '../../stores/actions';

  type Tab = 'apps' | 'programs' | 'antivirus' | 'windows';
  let tab = $state<Tab>('apps');
  let info = $state<CleanupInfo | null>(null);
  let loading = $state(false);
  let failed = $state(false);
  let busy = $state(false);
  let query = $state('');
  let showAll = $state(false);
  let newAccounts = $state(false);
  /** `appx:<name>`, `prog:<id>`, `tweak:<id>` */
  const sel = new SvelteSet<string>();

  async function load() {
    loading = true;
    failed = false;
    try {
      const [c] = await Promise.all([api.cleanupInfo(), data.loadTweaks()]);
      info = c;
      // Drop what is no longer there.
      for (const k of [...sel]) if (!exists(k)) sel.delete(k);
    } catch (e) {
      failed = true;
      toasts.error(t('common.error'), errorText(e));
    } finally {
      loading = false;
    }
  }
  onMount(load);

  const build = $derived(settings.sys.build);
  const supported = (tw: Tweak) => !build || ((!tw.minBuild || build >= tw.minBuild) && (!tw.maxBuild || build <= tw.maxBuild));
  const appx = $derived((data.tweaks?.appx ?? []).filter((a) => a.installed));
  const cleanupTweaks = $derived((data.tweaks?.tweaks ?? []).filter((tw) => (tw.group === 'ai' || tw.group === 'ads' || tw.recommended) && supported(tw)));
  const programs = $derived(info?.programs ?? []);
  const junk = $derived(programs.filter((p) => p.bloat));
  const others = $derived(programs.filter((p) => !p.bloat));
  const bloatOf = (p: Program) => info?.bloat.programs.find((b) => b.id === p.bloat);

  function exists(k: string) {
    const [kind, id] = [k.slice(0, k.indexOf(':')), k.slice(k.indexOf(':') + 1)];
    if (kind === 'appx') return appx.some((a) => a.name === id);
    if (kind === 'prog') return programs.some((p) => p.id === id);
    return cleanupTweaks.some((tw) => tw.id === id && !tw.on);
  }

  const recommended = $derived([
    ...appx.filter((a) => a.recommended).map((a) => `appx:${a.name}`),
    ...junk.filter((p) => bloatOf(p)?.recommended).map((p) => `prog:${p.id}`),
    ...cleanupTweaks.filter((tw) => !tw.on && tw.recommended).map((tw) => `tweak:${tw.id}`),
  ]);
  const count = (prefix: string, keys: Iterable<string>) => [...keys].filter((k) => k.startsWith(prefix)).length;

  function toggle(k: string, v: boolean) {
    if (v) sel.add(k);
    else sel.delete(k);
  }
  function selectRecommended() {
    for (const k of recommended) sel.add(k);
  }

  // ── Grouping ──
  const CATS: { id: AppxCategory; icon: GlyphName }[] = [
    { id: 'promo', icon: 'star' },
    { id: 'microsoft', icon: 'windows' },
    { id: 'ai', icon: 'sparkle' },
    { id: 'communication', icon: 'comment' },
    { id: 'media', icon: 'play' },
    { id: 'xbox', icon: 'gamepad' },
  ];
  const appsIn = (c: AppxCategory) => appx.filter((a) => (a.category ?? 'microsoft') === c);
  const q = $derived(query.trim().toLowerCase());
  const shownOthers = $derived(q ? others.filter((p) => p.name.toLowerCase().includes(q) || p.publisher.toLowerCase().includes(q)) : others);

  // ── Antivirus ──
  const products = $derived(info?.security.products ?? []);
  const thirdParty = $derived(products.filter((p) => !p.defender));
  const defender = $derived(info?.security.defender ?? null);
  const vendorOf = (v: string | null) => info?.bloat.antivirus.find((a) => a.vendor === v);
  function defenderState() {
    if (!defender) return t('cleanup.defenderUnknown');
    if (/passive/i.test(defender.mode)) return t('cleanup.defenderPassive');
    return defender.realTime ? t('cleanup.defenderOn') : t('cleanup.defenderOff');
  }

  // ── Run ──
  const selCount = $derived(sel.size);
  const selPrograms = $derived(programs.filter((p) => sel.has(`prog:${p.id}`)));
  const asking = $derived(selPrograms.filter((p) => !p.silent).length);

  function askRun() {
    if (!selCount || busy || batch.running) return;
    const parts = [t('cleanup.confirmText')];
    if (settings.value.restorePoint && (selPrograms.length || newAccounts || count('tweak:', sel))) parts.push(t('cleanup.confirmRestorePoint'));
    if (asking) parts.push(t('cleanup.confirmAsks', { count: asking }));
    ui.confirm = { title: t('cleanup.confirmTitle', { count: selCount }), text: parts.join(' '), confirm: t('cleanup.confirm'), danger: true, run: () => void run() };
  }

  async function run() {
    busy = true;
    try {
      // Settings first, together: one administrator prompt for all of them.
      const tweaks = [...sel].filter((k) => k.startsWith('tweak:')).map((k) => ({ id: k.slice(6), enable: true }));
      let needExplorer = false;
      if (tweaks.length) {
        const r = await api.applyTweaks(tweaks, []);
        if (r.declined) toasts.error(t('tweaks.declined'));
        // Ad and taskbar tweaks only show once Explorer restarts; do it so the clean-up is visible.
        needExplorer = r.restart === 'explorer';
        void data.loadTweaks();
      }
      const names = appx.filter((a) => sel.has(`appx:${a.name}`)).map((a) => a.name);
      const steps: Step[] = names.map((name) => ({ type: 'removeAppx', name }));
      if (newAccounts && names.length) steps.push({ type: 'removeProvisioned', names });
      // Silent uninstallers first; the ones that open a wizard last, so you can watch them.
      const progs = [...selPrograms.filter((p) => p.silent), ...selPrograms.filter((p) => !p.silent)];
      for (const p of progs) steps.push({ type: 'uninstall', id: p.id, name: p.name });
      sel.clear();
      if (steps.length) await runSteps(steps, t('cleanup.batchTitle'));
      else if (tweaks.length) toasts.success(t('tweaks.applied'));
      if (needExplorer) {
        try {
          await api.restartExplorer();
        } catch {
          // If it can't restart Explorer, the changes still apply after the next sign-in.
        }
      }
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      busy = false;
    }
  }

  /** Ads and AI first, then the recommended ones from other groups. */
  const windowsGroups = $derived(
    (data.tweaks?.groups ?? [])
      .filter((g) => cleanupTweaks.some((tw) => tw.group === g.id))
      .sort((a, b) => Number(!['ads', 'ai'].includes(a.id)) - Number(!['ads', 'ai'].includes(b.id))),
  );

  const tabs = $derived([
    { value: 'apps' as Tab, label: `${t('cleanup.tabs.apps')} · ${appx.length}` },
    { value: 'programs' as Tab, label: `${t('cleanup.tabs.programs')} · ${junk.length}` },
    { value: 'antivirus' as Tab, label: t('cleanup.tabs.antivirus') },
    { value: 'windows' as Tab, label: `${t('cleanup.tabs.windows')} · ${cleanupTweaks.filter((x) => !x.on).length}` },
  ]);
</script>

{#snippet appRow(a: AppxApp)}
  <div class="row item" class:on={sel.has(`appx:${a.name}`)}>
    <Checkbox checked={sel.has(`appx:${a.name}`)} disabled={busy} onchange={(v) => toggle(`appx:${a.name}`, v)}>
      <span class="txt">
        <strong>{l(a.label)}</strong>
        {#if a.note}<small>{l(a.note)}</small>{/if}
      </span>
    </Checkbox>
    {#if a.recommended}<span class="tag accent">{t('cleanup.recommendedTag')}</span>{/if}
  </div>
{/snippet}

{#snippet programRow(p: Program)}
  {@const b = bloatOf(p)}
  <div class="row item" class:on={sel.has(`prog:${p.id}`)}>
    <Checkbox checked={sel.has(`prog:${p.id}`)} disabled={busy} onchange={(v) => toggle(`prog:${p.id}`, v)}>
      <span class="txt">
        <strong class="truncate">{p.name}</strong>
        <small class="truncate">{[p.publisher, p.version, p.size ? i18n.size(p.size) : ''].filter(Boolean).join(' · ')}</small>
        {#if b?.note}<small>{l(b.note)}</small>{/if}
      </span>
    </Checkbox>
    <span class="tags">
      {#if p.antivirus}<span class="tag bad">{t('cleanup.junk.antivirus')}</span>{:else if b}<span class="tag warn">{t(`cleanup.junk.${b.category}`)}</span>{/if}
      {#if p.hardware}<span class="tag" title={t('cleanup.hardwareHint')}>{t('cleanup.hardware')}</span>{/if}
      {#if !p.silent}<span class="tag" title={t('cleanup.programsHint')}>{t('cleanup.asks')}</span>{/if}
    </span>
  </div>
{/snippet}

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('cleanup.title')}</h1>
          <p>{t('cleanup.subtitle')}</p>
        </div>
        <div class="actions">
          <button type="button" class="btn" disabled={loading} onclick={load}>
            {#if loading}<span class="spinner"></span>{:else}<Icon name="restart" size={15} />{/if}{t('common.refresh')}
          </button>
        </div>
      </header>

      {#if !info}
        <div class="empty-state">
          {#if failed}<Icon name="warning" size={28} /><p>{t('common.error')}</p>{:else}<span class="spinner"></span><p>{t('cleanup.loading')}</p>{/if}
        </div>
      {:else}
        <section class="card hero">
          <span class="chip-icon big"><Icon name="sparkle" size={22} /></span>
          <div class="grow">
            <h2>{t('cleanup.recommended')}</h2>
            {#if recommended.length}
              <p>{t('cleanup.recommendedText')}</p>
              <p class="faint">{t('cleanup.summary', { apps: count('appx:', recommended), programs: count('prog:', recommended), tweaks: count('tweak:', recommended) })}</p>
            {:else}
              <p>{t('cleanup.recommendedNone')}</p>
            {/if}
          </div>
          {#if recommended.length}
            <button type="button" class="btn primary" disabled={busy} onclick={selectRecommended}><Icon name="check" size={15} />{t('cleanup.select')}</button>
          {/if}
        </section>

        <Segmented label={t('cleanup.title')} bind:value={tab} options={tabs} stretch />

        {#if tab === 'apps'}
          <p class="faint hint">{t('cleanup.appsHint')}</p>
          {#if !appx.length}
            <div class="empty-state small"><Icon name="checkCircle" size={26} /><p>{t('cleanup.appsNone')}</p></div>
          {/if}
          {#each CATS as c (c.id)}
            {@const items = appsIn(c.id)}
            {#if items.length}
              <section>
                <h2 class="group-title"><Icon name={c.icon} size={15} /> {t(`cleanup.categories.${c.id}`)}</h2>
                <div class="group">
                  {#each items as a (a.name)}{@render appRow(a)}{/each}
                </div>
              </section>
            {/if}
          {/each}
          {#if appx.length}
            <div class="group">
              <div class="row">
                <span class="label">{t('cleanup.newAccounts')}<small>{t('cleanup.newAccountsHint')}</small></span>
                <Toggle label={t('cleanup.newAccounts')} bind:checked={newAccounts} disabled={busy} />
              </div>
            </div>
          {/if}
        {:else if tab === 'programs'}
          <p class="faint hint">{t('cleanup.programsHint')}</p>
          <section>
            <h2 class="group-title"><Icon name="warning" size={15} /> {junk.length ? t('cleanup.found', { count: junk.length }) : t('cleanup.noJunk')}</h2>
            {#if junk.length}
              <div class="group">
                {#each junk as p (p.id)}{@render programRow(p)}{/each}
              </div>
            {/if}
          </section>
          <section>
            <div class="others-head">
              <button type="button" class="btn plain sm" aria-expanded={showAll} onclick={() => (showAll = !showAll)}>
                <Icon name={showAll ? 'chevronDown' : 'chevronRight'} size={13} />{t('cleanup.others')} · {others.length}
              </button>
              <button type="button" class="btn plain sm" onclick={() => void api.openSystemPage('apps')}><Icon name="open" size={13} />{t('cleanup.openApps')}</button>
            </div>
            {#if showAll}
              <div class="search">
                <Icon name="search" size={14} />
                <input class="field" bind:value={query} placeholder={t('cleanup.search')} autocomplete="off" />
              </div>
              <div class="group">
                {#each shownOthers as p (p.id)}{@render programRow(p)}{:else}<div class="row"><span class="label faint">{t('cleanup.noResults', { query })}</span></div>{/each}
              </div>
            {/if}
          </section>
        {:else if tab === 'antivirus'}
          <p class="faint hint">{t('cleanup.avHint')}</p>
          <section class="card av defender">
            <div class="av-head">
              <span class="chip-icon"><Icon name="shield" size={18} /></span>
              <div class="grow">
                <strong>{t('cleanup.defenderTitle')}</strong>
                <span class="faint">{defenderState()}</span>
              </div>
              <button type="button" class="btn sm" onclick={() => void api.openSystemPage('security')}><Icon name="open" size={13} />{t('cleanup.openSecurity')}</button>
            </div>
            <p>{t('cleanup.defenderText')}</p>
            {#if defender?.tamperProtected}<p class="faint lock"><Icon name="lock" size={12} /> {t('cleanup.defenderTamper')}</p>{/if}
          </section>
          {#each thirdParty as av (av.name)}
            {@const v = vendorOf(av.vendor)}
            {@const keys = av.programs.map((id) => `prog:${id}`)}
            {@const picked = keys.length > 0 && keys.every((k) => sel.has(k))}
            <section class="card av">
              <div class="av-head">
                <span class="chip-icon bad"><Icon name="shield" size={18} /></span>
                <div class="grow">
                  <strong>{av.name}</strong>
                  <span class="tags">
                    <span class="tag" class:ok={av.enabled}>{av.enabled ? t('cleanup.avOn') : t('cleanup.avOff')}</span>
                    {#if !av.upToDate}<span class="tag warn">{t('cleanup.avOutdated')}</span>{/if}
                  </span>
                </div>
                {#if keys.length}
                  <button type="button" class="btn sm" class:primary={!picked} disabled={busy} onclick={() => keys.forEach((k) => toggle(k, !picked))}>
                    <Icon name={picked ? 'check' : 'trash'} size={13} />{picked ? t('cleanup.avSelected') : t('cleanup.avUninstall')}
                  </button>
                {/if}
              </div>
              {#if keys.length}
                <p class="faint">{t('cleanup.avWillRemove', { names: programs.filter((p) => av.programs.includes(p.id)).map((p) => p.name).join(', ') })}</p>
              {/if}
              {#if v?.note}<p>{l(v.note)}</p>{/if}
              {#if !keys.length}<p class="faint">{t('cleanup.avNotFound')}</p>{/if}
              {#if v?.removalToolUrl}
                <div class="tool">
                  <span class="faint">{t('cleanup.avToolHint')}</span>
                  <button type="button" class="btn sm plain" onclick={() => void api.openAppUrl(v.removalToolUrl!)}><Icon name="open" size={13} />{t('cleanup.avTool', { name: v.removalTool ?? v.vendor })}</button>
                </div>
              {/if}
            </section>
          {:else}
            <div class="empty-state small"><Icon name="checkCircle" size={26} /><p>{t('cleanup.avNone')}</p></div>
          {/each}
        {:else}
          <p class="faint hint">{t('cleanup.windowsHint')}</p>
          {#each windowsGroups as g (g.id)}
            <section>
              <h2 class="group-title"><Icon name={g.icon as GlyphName} size={15} /> {l(g.name)}</h2>
              <div class="group">
                {#each cleanupTweaks.filter((tw) => tw.group === g.id) as tw (tw.id)}
                  <div class="row item" class:on={sel.has(`tweak:${tw.id}`)}>
                    <Checkbox checked={tw.on || sel.has(`tweak:${tw.id}`)} disabled={busy || tw.on} onchange={(v) => toggle(`tweak:${tw.id}`, v)}>
                      <span class="txt"><strong>{l(tw.name)}</strong><small>{l(tw.description)}</small></span>
                    </Checkbox>
                    <span class="tags">
                      {#if tw.on}<span class="tag ok">{t('cleanup.applied')}</span>{:else if tw.recommended}<span class="tag accent">{t('cleanup.recommendedTag')}</span>{/if}
                      {#if tw.admin && !tw.on}<span class="tag warn"><Icon name="shield" size={11} />{t('tweaks.admin')}</span>{/if}
                    </span>
                  </div>
                {/each}
              </div>
            </section>
          {:else}
            <div class="empty-state small"><Icon name="checkCircle" size={26} /><p>{t('cleanup.windowsNone')}</p></div>
          {/each}
        {/if}
      {/if}
    </div>
  </div>
  {#if selCount}
    <div class="bar-bottom" transition:fly={{ y: 24, duration: 240, easing: cubicOut }}>
      <button type="button" class="btn plain sm" disabled={busy} onclick={() => sel.clear()}>{t('cleanup.clear')}</button>
      <button type="button" class="btn primary" disabled={busy || batch.running} title={batch.running ? t('selection.busy') : undefined} onclick={askRun}>
        {#if busy}<span class="spinner"></span>{:else}<Icon name="sparkle" size={15} />{/if}
        {t('cleanup.run', { count: selCount })}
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
      radial-gradient(120% 160% at 0% 0%, color-mix(in srgb, #8b6bff 20%, transparent), transparent 60%),
      var(--bg-group);
  }
  .hero h2 {
    margin: 0 0 4px;
    font-size: var(--fs-md);
  }
  .hero p {
    margin: 0;
  }
  .chip-icon.big {
    width: 46px;
    height: 46px;
    border-radius: 13px;
    background: linear-gradient(135deg, #8b6bff, #2f7cf6);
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
  .tags {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
    flex: none;
  }
  .others-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin: 0 -8px 6px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
    color: var(--text-3);
  }
  .search .field {
    flex: 1;
  }
  .av {
    display: grid;
    gap: 8px;
  }
  .av p {
    margin: 0;
  }
  .lock {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .av-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .av-head .tags {
    margin-top: 3px;
  }
  .defender {
    background:
      radial-gradient(120% 160% at 0% 0%, color-mix(in srgb, var(--green, #30a46c) 12%, transparent), transparent 60%),
      var(--bg-group);
  }
  .chip-icon.bad {
    background: color-mix(in srgb, var(--red, #e5484d) 14%, transparent);
    color: var(--danger, #e5484d);
  }
  .tool {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .empty-state.small {
    padding: 24px 0;
  }
</style>
