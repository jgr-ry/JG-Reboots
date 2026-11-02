<script lang="ts">
  import Icon from '../../icons/Icon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import type { DiskHealth } from '../../api';

  let { disk: d }: { disk: DiskHealth } = $props();

  const R = 26;
  const C = 2 * Math.PI * R;
  const life = $derived(d.lifeRemainingPct);
  const level = $derived(d.verdict.level);
  const kind = $derived(d.busType === 17 ? 'NVMe' : d.mediaType === 3 ? 'HDD' : d.mediaType === 4 ? 'SSD' : d.busType === 7 ? 'USB' : '');
  const bus = $derived(d.busType === 17 ? '' : d.busType === 11 ? 'SATA' : d.busType === 7 ? 'USB' : d.busType === 8 ? 'RAID' : '');

  function hours(h: number) {
    const years = h / 24 / 365;
    const tail = years >= 1 ? t('inventory.disk.years', { n: i18n.num(years, 1) }) : t('inventory.disk.daysOn', { n: i18n.num(h / 24, 0) });
    return `${i18n.num(h, 0)} h · ${tail}`;
  }
  type Stat = { label: string; value: string; warn?: boolean };
  const stats = $derived.by((): Stat[] => {
    const s: Stat[] = [];
    if (d.temperatureC != null) s.push({ label: t('inventory.disk.temperature'), value: `${i18n.num(d.temperatureC, 0)} °C`, warn: d.temperatureC >= d.verdict.temperatureLimitC });
    if (d.powerOnHours != null) s.push({ label: t('inventory.disk.powerOn'), value: hours(d.powerOnHours) });
    if (d.tbWritten != null) s.push({ label: t('inventory.disk.written'), value: `${i18n.num(d.tbWritten, d.tbWritten < 10 ? 2 : 1)} TB` });
    if (d.nvme?.tbRead != null) s.push({ label: t('inventory.disk.read'), value: `${i18n.num(d.nvme.tbRead, d.nvme.tbRead < 10 ? 2 : 1)} TB` });
    const cycles = d.nvme?.powerCycles ?? d.ata?.powerCyclesRaw ?? d.counters?.startStopCycleCount;
    if (cycles != null) s.push({ label: t('inventory.disk.cycles'), value: i18n.num(cycles, 0) });
    if (d.nvme?.unsafeShutdowns != null) s.push({ label: t('inventory.disk.unsafe'), value: i18n.num(d.nvme.unsafeShutdowns, 0) });
    if (d.nvme?.availableSparePct != null) s.push({ label: t('inventory.disk.spare'), value: `${d.nvme.availableSparePct} %`, warn: d.nvme.availableSparePct <= (d.nvme.availableSpareThresholdPct ?? 0) });
    if (d.nvme?.mediaErrors != null) s.push({ label: t('inventory.disk.mediaErrors'), value: i18n.num(d.nvme.mediaErrors, 0), warn: d.nvme.mediaErrors > 0 });
    if (d.ata?.reallocatedSectors != null) s.push({ label: t('inventory.disk.reallocated'), value: i18n.num(d.ata.reallocatedSectors, 0), warn: d.ata.reallocatedSectors > 0 && d.mediaType === 3 });
    if (d.ata?.pendingSectors != null) s.push({ label: t('inventory.disk.pending'), value: i18n.num(d.ata.pendingSectors, 0), warn: d.ata.pendingSectors > 0 && d.mediaType === 3 });
    const unc = (d.counters?.readErrorsUncorrected ?? 0) + (d.counters?.writeErrorsUncorrected ?? 0);
    if (d.counters) s.push({ label: t('inventory.disk.uncorrected'), value: i18n.num(unc, 0), warn: unc > 0 });
    return s;
  });
  const known = new Set([
    'health_unhealthy',
    'health_warning',
    'predictive_failure',
    'operational_error',
    'degraded',
    'no_contact',
    'smart_predict_failure',
    'smart_attr_below_threshold',
    'reallocated_sectors',
    'pending_sectors',
    'uncorrectable_sectors',
    'nvme_critical_warning',
    'nvme_temperature_warning',
    'nvme_spare_below_threshold',
    'nvme_spare_at_threshold',
    'nvme_media_errors',
    'uncorrected_errors',
    'high_latency',
    'life_exhausted',
    'life_low',
    'temperature_high',
  ]);
  const reasons = $derived(d.verdict.reasons.filter((r) => known.has(r)));
  const verdictText = $derived(level === 'good' && d.verdict.partial ? t('inventory.level.goodPartial') : t(`inventory.level.${level}`));
  const summary = $derived(
    level === 'bad'
      ? t('inventory.disk.summaryBad')
      : level === 'warning'
        ? t('inventory.disk.summaryWarning')
        : level === 'unknown'
          ? t('inventory.disk.summaryUnknown')
          : life != null
            ? t('inventory.disk.summaryLife', { pct: i18n.num(life, 0) })
            : t('inventory.disk.summaryGood'),
  );
</script>

<article class="card disk {level}">
  <div class="ring" aria-hidden="true">
    <svg viewBox="0 0 64 64" width="64" height="64">
      <circle cx="32" cy="32" r={R} class="track" />
      {#if life != null}
        <circle cx="32" cy="32" r={R} class="bar" stroke-dasharray={C} stroke-dashoffset={C * (1 - Math.max(0, Math.min(100, life)) / 100)} />
      {:else}
        <circle cx="32" cy="32" r={R} class="bar full" />
      {/if}
    </svg>
    <span class="center">
      {#if life != null}<strong>{i18n.num(life, 0)}<small>%</small></strong>{:else}<Icon name={level === 'good' ? 'check' : level === 'unknown' ? 'info' : 'warning'} size={20} />{/if}
    </span>
  </div>
  <div class="body">
    <div class="title">
      <strong class="truncate">{d.model}</strong>
      <span class="tag {level === 'good' ? 'ok' : level === 'warning' ? 'warn' : level === 'bad' ? 'bad' : ''}">{verdictText}</span>
    </div>
    <p class="faint">{[d.sizeBytes ? i18n.size(d.sizeBytes) : '', kind, bus, d.firmware ? `FW ${d.firmware}` : ''].filter(Boolean).join(' · ')}</p>
    <p class="summary">{summary}{#if life != null && d.lifeSource.startsWith('ata_attr')}{' '}<span class="faint">{t('inventory.disk.estimated')}</span>{/if}</p>
    {#if reasons.length}
      <ul class="reasons">
        {#each reasons as r (r)}<li><Icon name="warning" size={12} /> {t(`inventory.reason.${r as 'life_low'}`)}</li>{/each}
      </ul>
    {/if}
    {#if stats.length}
      <dl class="stats">
        {#each stats as s (s.label)}
          <div><dt>{s.label}</dt><dd class:warn={s.warn}>{s.value}</dd></div>
        {/each}
      </dl>
    {:else if !d.detailed}
      <p class="faint more">{t('inventory.disk.needsFull')}</p>
    {/if}
  </div>
</article>

<style>
  .disk {
    display: flex;
    gap: 16px;
    align-items: flex-start;
  }
  .ring {
    position: relative;
    flex: none;
    width: 64px;
    height: 64px;
    --c: var(--green, #30a46c);
  }
  .warning .ring {
    --c: #f08c00;
  }
  .bad .ring {
    --c: var(--red, #e5484d);
  }
  .unknown .ring {
    --c: var(--text-3);
  }
  svg {
    transform: rotate(-90deg);
  }
  circle {
    fill: none;
    stroke-width: 6;
  }
  .track {
    stroke: var(--fill-2);
  }
  .bar {
    stroke: var(--c);
    stroke-linecap: round;
    transition: stroke-dashoffset 0.6s ease;
  }
  .bar.full {
    opacity: 0.35;
  }
  .center {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--c);
  }
  .center strong {
    font-size: 17px;
    font-weight: 700;
    color: var(--text-1, inherit);
  }
  .center small {
    font-size: 10px;
    font-weight: 600;
    margin-left: 1px;
  }
  .body {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 3px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .title strong {
    font-size: var(--fs-md);
  }
  .title .tag {
    flex: none;
  }
  p {
    margin: 0;
  }
  .summary {
    margin-top: 4px;
  }
  .reasons {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
    display: grid;
    gap: 3px;
    color: var(--warning, #b7791f);
    font-size: var(--fs-sm);
  }
  .bad .reasons {
    color: var(--danger, #e5484d);
  }
  .reasons li {
    display: flex;
    gap: 6px;
    align-items: baseline;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 8px 16px;
    margin: 10px 0 0;
  }
  .stats div {
    display: grid;
    gap: 1px;
  }
  .stats dt {
    color: var(--text-2);
    font-size: var(--fs-sm);
  }
  .stats dd {
    margin: 0;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .stats dd.warn {
    color: var(--warning, #b7791f);
  }
  .more {
    margin-top: 6px;
  }
</style>
