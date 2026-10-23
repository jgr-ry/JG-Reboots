<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import AppIcon from '../AppIcon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { api, type InventoryInfo, type DriverHint } from '../../api';
  import { catalog } from '../../stores/catalog.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, install } from '../../stores/actions';

  let info = $state<InventoryInfo | null>(null);
  let loading = $state(false);
  let failed = $state(false);

  async function load(refresh: boolean) {
    loading = true;
    failed = false;
    try {
      info = await api.getInventory(refresh);
    } catch (e) {
      failed = true;
      toasts.error(t('inventory.error'), errorText(e));
    } finally {
      loading = false;
    }
  }
  onMount(() => void load(false));

  const inv = $derived(info?.inventory);
  const gb = (b: number) => i18n.size(b);
  /** RAM is sold in binary gigabytes: 32 GB, not 34,4. */
  const ram = (b: number) => `${i18n.num(b / 2 ** 30, b % 2 ** 30 ? 1 : 0)} GB`;

  function openHint(h: DriverHint) {
    const app = h.appId ? catalog.app(h.appId) : undefined;
    if (app?.source.type === 'link') void api.openAppUrl(app.source.url);
    else if (app) void install([app.id]);
    else if (h.url) void api.openAppUrl(h.url);
  }
  function healthClass(h: string) {
    return h === 'Healthy' ? 'ok' : h === 'Warning' ? 'warn' : h === 'Unhealthy' ? 'bad' : '';
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('inventory.title')}</h1>
          <p>{t('inventory.subtitle')}</p>
        </div>
        <div class="actions">
          <button type="button" class="btn" disabled={loading} onclick={() => load(true)}>
            {#if loading}<span class="spinner"></span>{:else}<Icon name="restart" size={15} />{/if}{t('common.refresh')}
          </button>
        </div>
      </header>

      {#if !inv}
        <div class="empty-state">
          {#if failed}<Icon name="warning" size={28} /><p>{t('inventory.error')}</p>{:else}<span class="spinner"></span><p>{t('inventory.reading')}</p>{/if}
        </div>
      {:else}
        <section class="card drivers">
          <h2><Icon name="wrench" size={15} /> {t('inventory.drivers')}</h2>
          {#if !info?.hints.length}
            <p class="muted">{t('inventory.driversOk')}</p>
          {/if}
          <ul class="hints">
            {#each info?.hints ?? [] as h, i (i)}
              {@const app = h.appId ? catalog.app(h.appId) : undefined}
              <li>
                {#if app}<AppIcon {app} size={34} />{:else}<span class="chip-icon" class:bad={h.kind === 'missing'}><Icon name={h.kind === 'missing' ? 'warning' : 'cpu'} size={18} /></span>{/if}
                <div class="grow">
                  <strong>{h.kind === 'gpu' ? t('inventory.hintGpu') : h.kind === 'chipset' ? t('inventory.hintChipset') : t('inventory.hintMissing')}</strong>
                  <span class="faint truncate">{h.target}</span>
                  {#if h.kind === 'missing'}<span class="faint">{t('inventory.hintMissingText')}</span>{/if}
                </div>
                {#if h.kind === 'missing'}
                  <button type="button" class="btn sm" onclick={() => void api.openSystemPage('windowsUpdate')}>{t('inventory.windowsUpdate')}</button>
                  <button type="button" class="btn sm plain" onclick={() => void api.openSystemPage('deviceManager')}>{t('inventory.deviceManager')}</button>
                {:else}
                  <button type="button" class="btn sm primary" onclick={() => openHint(h)}><Icon name="open" size={13} />{t('inventory.getIt')}</button>
                {/if}
              </li>
            {/each}
          </ul>
        </section>

        <div class="grid">
          <section class="card">
            <div class="head"><span class="chip-icon"><Icon name="windows" size={18} /></span><h2>{t('inventory.windows')}</h2></div>
            <p class="big">{inv.os.name}</p>
            <p class="faint">{inv.os.version} · {inv.os.arch}{#if inv.os.installDate} · {t('inventory.installed', { date: inv.os.installDate })}{/if}</p>
            <p class="faint">{inv.computer}</p>
          </section>
          <section class="card">
            <div class="head"><span class="chip-icon"><Icon name="cpu" size={18} /></span><h2>{t('inventory.cpu')}</h2></div>
            <p class="big">{inv.cpu.name}</p>
            <p class="faint">{t('inventory.cores', { cores: inv.cpu.cores, threads: inv.cpu.threads })}</p>
          </section>
          <section class="card">
            <div class="head"><span class="chip-icon"><Icon name="gauge" size={18} /></span><h2>{t('inventory.gpu')}</h2></div>
            {#each inv.gpus as g (g.name)}
              <p class="big">{g.name}</p>
              <p class="faint">{t('inventory.driver', { version: g.driverVersion, date: g.driverDate })}</p>
            {/each}
          </section>
          <section class="card">
            <div class="head"><span class="chip-icon"><Icon name="layers" size={18} /></span><h2>{t('inventory.memory')}</h2></div>
            <p class="big">{ram(inv.memoryBytes)}</p>
            <p class="faint">
              {t('inventory.modules', { count: inv.memoryModules.length })}{#if inv.memoryModules[0]?.speedMhz} · {inv.memoryModules[0].speedMhz} MHz{/if}{#if inv.memoryModules[0]?.maker} · {inv.memoryModules[0].maker}{/if}
            </p>
          </section>
          <section class="card span2">
            <div class="head"><span class="chip-icon"><Icon name="archive" size={18} /></span><h2>{t('inventory.disks')}</h2></div>
            <ul class="disks">
              {#each inv.disks as d (d.model + d.sizeBytes)}
                <li>
                  <span class="grow"><strong class="truncate">{d.model}</strong><span class="faint">{gb(d.sizeBytes)}{#if d.media} · {d.media}{/if}</span></span>
                  {#if d.health}<span class="tag {healthClass(d.health)}">{t(`inventory.health.${d.health as 'Healthy' | 'Warning' | 'Unhealthy'}`)}</span>{/if}
                </li>
              {/each}
            </ul>
            {#each inv.volumes as v (v.letter)}
              {@const used = v.sizeBytes ? 1 - v.freeBytes / v.sizeBytes : 0}
              <div class="vol">
                <span class="letter">{v.letter}</span>
                <span class="meter"><span style:width="{used * 100}%" class:full={used > 0.9}></span></span>
                <span class="faint">{t('inventory.free', { free: gb(v.freeBytes), size: gb(v.sizeBytes) })}</span>
              </div>
            {/each}
          </section>
          <section class="card span2">
            <div class="head"><span class="chip-icon"><Icon name="grid" size={18} /></span><h2>{t('inventory.board')}</h2></div>
            <p class="big">{inv.board.maker} {inv.board.product}</p>
            <p class="faint">BIOS {inv.board.bios} · {t('inventory.model')}: {inv.system.maker} {inv.system.model}</p>
          </section>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  .span2 {
    grid-column: span 2;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 10px;
  }
  .head h2 {
    margin: 0;
  }
  .card h2 {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .big {
    margin: 0 0 2px;
    font-weight: 600;
    font-size: var(--fs-md);
  }
  p.faint {
    margin: 2px 0 0;
  }
  .drivers {
    background:
      radial-gradient(120% 160% at 0% 0%, var(--accent-tint), transparent 60%),
      var(--bg-group);
  }
  .hints {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .hints li,
  .disks li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 0;
  }
  .hints li + li,
  .disks li + li {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .chip-icon.bad {
    background: color-mix(in srgb, var(--red) 14%, transparent);
    color: var(--danger);
  }
  .disks {
    list-style: none;
    margin: 0 0 8px;
    padding: 0;
  }
  .vol {
    display: grid;
    grid-template-columns: 34px 1fr auto;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
  }
  .letter {
    font-weight: 650;
  }
  .meter {
    position: relative;
    height: 7px;
    border-radius: 99px;
    background: var(--fill-2);
    overflow: hidden;
  }
  .meter span {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: inherit;
    background: var(--accent);
  }
  .meter span.full {
    background: var(--red);
  }
</style>
