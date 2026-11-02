<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import type { GlyphName } from '../../icons/glyphs';
  import AppIcon from '../AppIcon.svelte';
  import DiskCard from './DiskCard.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { api, type InventoryInfo, type DriverHint, type Health } from '../../api';
  import { catalog } from '../../stores/catalog.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, install } from '../../stores/actions';

  let info = $state<InventoryInfo | null>(null);
  let health = $state<Health | null>(null);
  let loading = $state(false);
  let failed = $state(false);
  let healthLoading = $state(false);
  let deep = $state(false);

  async function load(refresh: boolean) {
    loading = true;
    failed = false;
    void loadHealth(refresh);
    try {
      info = await api.getInventory(refresh);
    } catch (e) {
      failed = true;
      toasts.error(t('inventory.error'), errorText(e));
    } finally {
      loading = false;
    }
  }
  async function loadHealth(refresh: boolean) {
    healthLoading = true;
    try {
      health = await api.getHealth(refresh);
    } catch {
      // The basic inventory still shows; the health cards just stay out.
    } finally {
      healthLoading = false;
    }
  }
  async function fullCheck() {
    deep = true;
    try {
      health = await api.getHealthAdmin();
      toasts.success(t('inventory.fullDone'));
    } catch (e) {
      const msg = errorText(e);
      if (/declined/i.test(msg)) toasts.error(t('inventory.fullDeclined'));
      else toasts.error(t('inventory.fullError'), msg);
    } finally {
      deep = false;
    }
  }
  onMount(() => void load(false));

  const inv = $derived(info?.inventory);
  const u = $derived(health?.user);
  const adm = $derived(health?.admin);
  const detailed = $derived(!!adm);
  const gb = (b: number) => i18n.size(b);
  /** RAM is sold in binary gigabytes: 32 GB, not 34,4. */
  const ram = (b: number) => `${i18n.num(b / 2 ** 30, b % 2 ** 30 ? 1 : 0)} GB`;

  function openHint(h: DriverHint) {
    const app = h.appId ? catalog.app(h.appId) : undefined;
    if (app?.source.type === 'link') void api.openAppUrl(app.source.url);
    else if (app) void install([app.id]);
    else if (h.url) void api.openAppUrl(h.url);
  }

  // ── Summary ──
  const worstDisk = $derived.by(() => {
    const ds = health?.disks ?? [];
    if (ds.some((d) => d.verdict.level === 'bad')) return 'bad';
    if (ds.some((d) => d.verdict.level === 'warning')) return 'warning';
    if (ds.some((d) => d.verdict.level === 'good')) return 'good';
    return 'unknown';
  });

  // ── Platform ──
  type Fact = { label: string; value: string; state?: 'ok' | 'warn' | 'bad' | '' };
  const tpmText = $derived.by((): Fact => {
    const a = adm?.platform?.tpm;
    const p = u?.platform?.tpm;
    if (a) return { label: 'TPM', value: a.present ? `${a.specVersion ?? ''} ${a.ready ? t('inventory.ready') : t('inventory.notReady')}`.trim() : t('inventory.none'), state: a.present && a.ready ? 'ok' : 'warn' };
    if (p) return { label: 'TPM', value: p.present ? (p.version ?? t('inventory.yes')) : t('inventory.notFound'), state: p.present ? 'ok' : 'warn' };
    return { label: 'TPM', value: '—' };
  });
  const securityFacts = $derived.by((): Fact[] => {
    const p = u?.platform;
    if (!p) return [];
    const sb = adm?.platform?.secureBoot?.enabled ?? p.secureBootEnabled;
    const mi = p.deviceGuard?.servicesRunning?.includes(2);
    const blA = adm?.platform?.bitlocker?.find((v) => /^c:?$/i.test(v.mountPoint ?? ''));
    const blS = p.bitlockerShell?.find((v) => /^c:$/i.test(v.drive));
    // Shell values: 1 on, 2 off, 3 encrypting… only "1" is certain; everything else reads as unknown-ish.
    const bl = blA && blA.protectionStatus !== 'Unknown' ? blA.protectionStatus === 'On' : blS?.shellProtection === 1 ? true : blS?.shellProtection === 2 ? false : null;
    const facts: Fact[] = [
      tpmText,
      { label: 'Secure Boot', value: sb == null ? '—' : sb ? t('inventory.on') : t('inventory.off'), state: sb ? 'ok' : sb === false ? 'warn' : '' },
      { label: t('inventory.firmware'), value: p.firmwareType ?? '—', state: p.firmwareType === 'UEFI' ? 'ok' : p.firmwareType === 'BIOS' ? 'warn' : '' },
      { label: 'BitLocker (C:)', value: bl == null ? '—' : bl ? t('inventory.on') : t('inventory.off'), state: '' },
      { label: t('inventory.memoryIntegrity'), value: mi == null ? '—' : mi ? t('inventory.on') : t('inventory.off'), state: '' },
      { label: t('inventory.virtualization'), value: p.virtualization?.firmwareEnabled ? t('inventory.on') : t('inventory.off'), state: '' },
    ];
    return facts;
  });
  const activation = $derived.by((): Fact | null => {
    const a = u?.platform?.activation;
    if (!a) return null;
    const ok = a.licenseStatus === 1;
    return { label: t('inventory.activation'), value: ok ? `${t('inventory.activated')}${a.channel ? ` · ${a.channel}` : ''}` : t('inventory.notActivated'), state: ok ? 'ok' : 'bad' };
  });

  // ── Windows ──
  const uptime = (h: number | undefined) => {
    if (h == null) return '—';
    return h >= 48 ? t('inventory.days', { n: i18n.num(h / 24, 0) }) : t('inventory.hours', { n: i18n.num(h, 0) });
  };

  const cpuX = $derived(u?.cpuRamGpu?.cpus?.[0]);

  // ── RAM ──
  const ramInfo = $derived(u?.cpuRamGpu?.ram);
  const modules = $derived(ramInfo?.modules ?? []);
  const ddr = (n: number | undefined) => (n === 34 ? 'DDR5' : n === 26 ? 'DDR4' : n === 24 ? 'DDR3' : '');
  const xmpOff = $derived(modules.some((m) => m.xmpLikelyOff));
  const rated = $derived(Math.max(0, ...modules.map((m) => m.ratedFromPartNumberMTs ?? 0)));

  // ── Monitors ──
  const monitors = $derived(u?.monitors?.monitors ?? []);
  const slowMonitor = $derived(monitors.find((m) => m.refreshHz && m.maxRefreshHzAtThisResolution && m.maxRefreshHzAtThisResolution > m.refreshHz + 5));

  // ── Network ──
  const adapters = $derived((u?.network?.adapters ?? []).filter((a) => a.status === 'Up'));
  const wifi = (n: number | undefined) => n === 9;

  // ── Battery ──
  const battery = $derived(adm?.battery?.healthPct != null ? adm.battery : u?.battery);

  const gpuTemp = (name: string | undefined) => u?.temperatures?.nvidia?.find((g) => g.name && name && g.name.includes(name.replace(/^NVIDIA /, '')))?.temperatureC;
</script>

{#snippet facts(list: Fact[])}
  <dl class="facts">
    {#each list as f (f.label)}
      <dt>{f.label}</dt>
      <dd class={f.state ?? ''}>{f.value}</dd>
    {/each}
  </dl>
{/snippet}

{#snippet cardHead(icon: GlyphName, title: string)}
  <div class="head"><span class="chip-icon"><Icon name={icon} size={18} /></span><h2>{title}</h2></div>
{/snippet}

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

        <section class="disk-section">
          <div class="section-head">
            <h2 class="group-title"><Icon name="heart" size={15} /> {t('inventory.diskHealth')}</h2>
            {#if health}
              <span class="tag {worstDisk === 'good' ? 'ok' : worstDisk === 'warning' ? 'warn' : worstDisk === 'bad' ? 'bad' : ''}">{t(`inventory.level.${worstDisk}`)}</span>
            {/if}
            <span class="spacer"></span>
            {#if !detailed}
              <button type="button" class="btn sm primary" disabled={deep || !health} onclick={fullCheck}>
                {#if deep}<span class="spinner"></span>{:else}<Icon name="shield" size={13} />{/if}{t('inventory.fullCheck')}
              </button>
            {:else}
              <span class="faint small"><Icon name="checkCircle" size={12} /> {t('inventory.fullShown')}</span>
            {/if}
          </div>
          {#if !detailed && health}<p class="faint hint">{t('inventory.fullCheckHint')}</p>{/if}
          {#if !health}
            <div class="card loading-card">
              {#if healthLoading}<span class="spinner"></span> {t('inventory.readingHealth')}{:else}<Icon name="warning" size={15} /> {t('inventory.healthError')}{/if}
            </div>
          {:else}
            <div class="disks">
              {#each health.disks as d (d.deviceId)}<DiskCard disk={d} />{/each}
            </div>
          {/if}
          {#if inv.volumes.length}
            <div class="card volumes">
              {#each inv.volumes as v, i (i)}
                {@const used = v.sizeBytes ? 1 - v.freeBytes / v.sizeBytes : 0}
                <div class="vol">
                  <span class="letter">{v.letter}</span>
                  <span class="meter"><span style:width="{used * 100}%" class:full={used > 0.9}></span></span>
                  <span class="faint">{t('inventory.free', { free: gb(v.freeBytes), size: gb(v.sizeBytes) })}</span>
                </div>
              {/each}
            </div>
          {/if}
        </section>

        {#if slowMonitor || xmpOff || (battery?.healthPct != null && battery.healthPct < 70) || activation?.state === 'bad'}
          <section class="card tips">
            <h2><Icon name="sparkle" size={15} /> {t('inventory.tips')}</h2>
            <ul>
              {#if slowMonitor}
                <li>
                  <span>{t('inventory.tipRefresh', { name: slowMonitor.name ?? t('inventory.monitor'), now: slowMonitor.refreshHz ?? 0, max: slowMonitor.maxRefreshHzAtThisResolution ?? 0 })}</span>
                  <button type="button" class="btn sm" onclick={() => void api.openSystemPage('display')}><Icon name="open" size={13} />{t('inventory.openDisplay')}</button>
                </li>
              {/if}
              {#if xmpOff}<li><span>{t('inventory.tipXmp', { rated, now: modules[0]?.configuredMTs ?? 0 })}</span></li>{/if}
              {#if battery?.healthPct != null && battery.healthPct < 70}<li><span>{t('inventory.tipBattery', { pct: i18n.num(battery.healthPct, 0) })}</span></li>{/if}
              {#if activation?.state === 'bad'}
                <li>
                  <span>{t('inventory.tipActivation')}</span>
                  <button type="button" class="btn sm" onclick={() => void api.openSystemPage('activation')}><Icon name="open" size={13} />{t('inventory.openActivation')}</button>
                </li>
              {/if}
            </ul>
          </section>
        {/if}

        <div class="grid">
          <section class="card">
            {@render cardHead('windows', t('inventory.windows'))}
            <p class="big">{u?.system?.caption ?? inv.os.name}</p>
            <p class="faint">
              {[u?.system?.displayVersion, u?.system?.build ? `${u.system.build}.${u.system.ubr ?? 0}` : inv.os.version, inv.os.arch].filter(Boolean).join(' · ')}
            </p>
            {@render facts([
              ...(activation ? [activation] : []),
              ...(inv.os.installDate ? [{ label: t('inventory.installedOn'), value: inv.os.installDate }] : []),
              { label: t('inventory.uptime'), value: uptime(u?.system?.uptimeHours) },
              ...(u?.system?.lastUpdateInstalled
                ? [{ label: t('inventory.lastUpdate'), value: t('inventory.daysAgo', { n: u.system.daysSinceLastUpdate ?? 0 }), state: (u.system.daysSinceLastUpdate ?? 0) > 45 ? ('warn' as const) : ('' as const) }]
                : []),
              { label: t('inventory.name'), value: inv.computer },
            ])}
          </section>

          <section class="card">
            {@render cardHead('shield', t('inventory.security'))}
            {#if securityFacts.length}
              {@render facts(securityFacts)}
              <button type="button" class="btn sm plain link" onclick={() => void api.openSystemPage('deviceSecurity')}><Icon name="open" size={13} />{t('inventory.openDeviceSecurity')}</button>
            {:else}
              <p class="faint">{healthLoading ? t('inventory.readingHealth') : '—'}</p>
            {/if}
          </section>

          <section class="card">
            {@render cardHead('cpu', t('inventory.cpu'))}
            <p class="big">{inv.cpu.name}</p>
            <p class="faint">{t('inventory.cores', { cores: inv.cpu.cores, threads: inv.cpu.threads })}</p>
            {#if cpuX}
              {@const c = cpuX}
              {@render facts([
                ...(c.baseClockMHz ? [{ label: t('inventory.clock'), value: `${i18n.num(c.baseClockMHz / 1000, 2)} GHz` }] : []),
                ...(c.l3CacheKB ? [{ label: t('inventory.cache'), value: `L2 ${i18n.num((c.l2CacheKB ?? 0) / 1024, 0)} MB · L3 ${i18n.num(c.l3CacheKB / 1024, 0)} MB` }] : []),
                ...(c.socket ? [{ label: t('inventory.socket'), value: c.socket }] : []),
                ...(c.loadPct != null ? [{ label: t('inventory.load'), value: `${c.loadPct} %` }] : []),
              ])}
            {/if}
          </section>

          <section class="card">
            {@render cardHead('layers', t('inventory.memory'))}
            <p class="big">{ram(inv.memoryBytes)}{#if modules[0]}{' '}<span class="faint">{ddr(modules[0].smbiosMemoryType)}</span>{/if}</p>
            <p class="faint">
              {#if ramInfo?.slotsTotal}{t('inventory.slots', { used: ramInfo.slotsUsed ?? modules.length, total: ramInfo.slotsTotal })}{:else}{t('inventory.modules', { count: inv.memoryModules.length })}{/if}
              {#if ramInfo?.maxCapacityBytes} · {t('inventory.maxRam', { size: ram(ramInfo.maxCapacityBytes) })}{/if}
            </p>
            {#if modules.length}
              <ul class="mini">
                {#each modules as m, i (i)}
                  <li>
                    <span class="truncate"><strong>{m.slot || `#${i + 1}`}</strong> · {ram(m.capacityBytes ?? 0)} · {m.manufacturer}{#if m.partNumber}{' '}<span class="faint">{m.partNumber}</span>{/if}</span>
                    <span class="tag" class:warn={m.xmpLikelyOff}>{m.configuredMTs || m.speedMTs} MT/s</span>
                  </li>
                {/each}
              </ul>
            {:else if inv.memoryModules[0]?.speedMhz}
              <p class="faint">{inv.memoryModules[0].speedMhz} MHz · {inv.memoryModules[0].maker}</p>
            {/if}
          </section>

          <section class="card">
            {@render cardHead('gauge', t('inventory.gpu'))}
            {#each inv.gpus as g, i (i)}
              {@const extra = u?.cpuRamGpu?.gpus?.find((x) => x.name === g.name)}
              {@const temp = gpuTemp(g.name)}
              <p class="big">{g.name}</p>
              {@render facts([
                ...(extra?.vramBytes ? [{ label: 'VRAM', value: ram(extra.vramBytes) }] : []),
                { label: t('inventory.driverLabel'), value: `${g.driverVersion} · ${g.driverDate}`, state: (extra?.driverAgeDays ?? 0) > 365 ? ('warn' as const) : ('' as const) },
                ...(temp != null ? [{ label: t('inventory.temperature'), value: `${temp} °C` }] : []),
              ])}
            {/each}
          </section>

          <section class="card">
            {@render cardHead('monitor', t('inventory.displays'))}
            {#if monitors.length}
              <ul class="mini">
                {#each monitors as m, i (i)}
                  <li>
                    <span class="truncate"><strong>{m.name || m.manufacturerCode || t('inventory.monitor')}</strong>{#if m.diagonalInchesApprox}{` · ${i18n.num(m.diagonalInchesApprox, 0)}″`}{/if}</span>
                    {#if m.width}<span class="tag" class:warn={m === slowMonitor}>{m.width}×{m.height} · {m.refreshHz} Hz</span>{/if}
                  </li>
                {/each}
              </ul>
              {#if slowMonitor}<p class="faint warn-text">{t('inventory.refreshHint', { max: slowMonitor.maxRefreshHzAtThisResolution ?? 0 })}</p>{/if}
            {:else}
              {@const g = u?.cpuRamGpu?.gpus?.find((x) => x.currentWidth)}
              <p class="faint">{g ? `${g.currentWidth}×${g.currentHeight} · ${g.currentRefreshHz} Hz` : '—'}</p>
            {/if}
          </section>

          <section class="card">
            {@render cardHead('wifi', t('inventory.network'))}
            {#if adapters.length}
              <ul class="mini">
                {#each adapters as a, i (i)}
                  <li class="col">
                    <span class="truncate"><strong>{wifi(a.ndisPhysicalMedium) ? 'Wi-Fi' : 'Ethernet'}</strong>{#if a.networkName}{` · ${a.networkName}`}{/if}</span>
                    <span class="faint truncate">{a.description}</span>
                    <span class="faint">{[a.linkSpeed, a.ipv4?.[0]?.split('/')[0]].filter(Boolean).join(' · ')}</span>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="faint">{healthLoading ? t('inventory.readingHealth') : t('inventory.noNetwork')}</p>
            {/if}
          </section>

          {#if battery?.present}
            <section class="card">
              {@render cardHead('battery', t('inventory.battery'))}
              <p class="big">{battery.healthPct != null ? t('inventory.batteryHealth', { pct: i18n.num(battery.healthPct, 0) }) : t('inventory.batteryCharge', { pct: battery.chargePct ?? 0 })}</p>
              {@render facts([
                { label: t('inventory.charge'), value: `${battery.chargePct ?? '—'} %` },
                ...(battery.designCapacityMWh ? [{ label: t('inventory.capacity'), value: `${i18n.num((battery.fullChargeCapacityMWh ?? 0) / 1000, 1)} / ${i18n.num(battery.designCapacityMWh / 1000, 1)} Wh` }] : []),
                ...(battery.cycleCount ? [{ label: t('inventory.cycles'), value: String(battery.cycleCount) }] : []),
              ])}
              {#if battery.healthPct == null && !detailed}<p class="faint">{t('inventory.batteryNeedsFull')}</p>{/if}
            </section>
          {/if}

          <section class="card" class:span2={!!battery?.present}>
            {@render cardHead('grid', t('inventory.board'))}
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
  .hints li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 0;
  }
  .hints li + li {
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
  .disk-section {
    display: grid;
    gap: 10px;
  }
  .section-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .section-head .group-title {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .group-title :global(svg) {
    color: var(--accent);
  }
  .spacer {
    flex: 1;
  }
  .small {
    font-size: var(--fs-sm);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .hint {
    margin: -4px 2px 0;
  }
  .disks {
    display: grid;
    gap: 10px;
  }
  .loading-card {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-2);
  }
  .volumes {
    padding-top: 6px;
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
  .facts {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 5px 14px;
    margin: 10px 0 0;
    font-size: var(--fs-sm);
  }
  .facts dt {
    color: var(--text-2);
  }
  .facts dd {
    margin: 0;
    text-align: right;
    font-weight: 550;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .facts dd.ok {
    color: var(--green-text, #1a7f37);
  }
  .facts dd.warn {
    color: var(--warning, #b7791f);
  }
  .facts dd.bad {
    color: var(--danger, #e5484d);
  }
  .mini {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    display: grid;
    gap: 6px;
    font-size: var(--fs-sm);
  }
  .mini li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  .mini li.col {
    display: grid;
    gap: 1px;
  }
  .mini li + li {
    padding-top: 6px;
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .warn-text {
    color: var(--warning, #b7791f);
  }
  .link {
    margin: 8px -8px 0 auto;
    display: flex;
  }
  .tips {
    background:
      radial-gradient(120% 160% at 0% 0%, color-mix(in srgb, #f08c00 16%, transparent), transparent 60%),
      var(--bg-group);
  }
  .tips h2 :global(svg) {
    color: #f08c00;
  }
  .tips ul {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .tips li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
</style>
