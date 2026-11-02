<script lang="ts">
  import { flip } from 'svelte/animate';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import StepIcon from '../StepIcon.svelte';
  import { api } from '../../api';
  import { t, i18n } from '../../i18n/index.svelte';
  import { batch, batchFraction, summarize } from '../../stores/batch.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { askCancelBatch, retryFailed, rebootNow } from '../../stores/actions';
  import type { BatchItem } from '../../api';
  import { locations, shortPath } from '../../stores/locations.svelte';

  const b = $derived(batch.current);
  const s = $derived(b ? summarize(b) : null);
  const fraction = $derived(b ? batchFraction(b) : 0);
  const active = $derived(batch.active);
  /** Installing apps, or other work (a cleanup, tweaks, scripts)? */
  const installing = $derived(!!b?.items.some((i) => i.kind === 'app'));
  const awaiting = $derived(b?.state === 'awaitingReboot');
  /** Apps that are on the PC now: once the run is over, find where they are. */
  const placed = (it: BatchItem) => it.kind === 'app' && (it.status === 'installed' || it.status === 'alreadyInstalled' || it.status === 'rebootPending');
  const placedIds = $derived(b && b.state !== 'running' ? b.items.filter(placed).map((i) => i.refId) : []);
  const placedKey = $derived(placedIds.join(','));
  let lookedUp = '';
  $effect(() => {
    // Once per finished run (fresh: the app may have just moved in).
    if (placedKey && placedKey !== lookedUp) {
      lookedUp = placedKey;
      void locations.load(placedKey.split(','), true);
    }
  });
  const remaining = $derived(b ? b.items.filter((i) => i.status === 'queued').length : 0);
  /** The steps left are saved (or there are none), so restarting now loses nothing. */
  const safeToRestart = $derived(!!b && (remaining === 0 || batch.pending?.fromBatch === b.id));
  const R = 46;
  const C = 2 * Math.PI * R;

  function phaseText(it: BatchItem) {
    if (!it.phase) return t('install.status.running');
    const p = t(`install.phase.${it.phase}`);
    return it.phase === 'downloading' && it.progress != null ? `${p} · ${i18n.num(it.progress * 100)}%` : p;
  }

  function statusText(it: BatchItem) {
    if (it.status === 'installed' && it.kind === 'maintenance' && it.note) {
      const freed = /^freed=(\d+)$/.exec(it.note);
      if (freed) return +freed[1] ? t('install.maintenance.freed', { size: i18n.size(+freed[1]) }) : t('install.maintenance.nothing');
      const r = /^result=(\w+)$/.exec(it.note)?.[1];
      if (r && ['ok', 'fixed', 'partial', 'reboot', 'nothing', 'pendingReboot', 'needsRepair', 'busy'].includes(r)) return t(`install.maintenance.${r as 'ok'}`);
    }
    if (it.status === 'installed') return t(`install.done.${it.kind}`);
    if (it.status === 'alreadyInstalled' && (it.kind === 'uninstall' || it.kind === 'removeAppx')) return t('install.status.alreadyGone');
    return t(`install.status.${it.status}`);
  }

  function seconds(it: BatchItem) {
    if (!it.startedMs || !it.finishedMs) return '';
    const s = Math.max(1, Math.round((it.finishedMs - it.startedMs) / 1000));
    return s >= 60 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${s} s`;
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  {#if b && s}
    <div class="scroll">
      <div class="content">
        <section class="hero" class:done={b.state !== 'running'}>
          <div class="ring">
            <svg viewBox="0 0 108 108" width="108" height="108" aria-hidden="true">
              <circle cx="54" cy="54" r={R} class="track" />
              <circle
                cx="54"
                cy="54"
                r={R}
                class="bar"
                class:failed={b.state !== 'running' && s.failed > 0}
                stroke-dasharray={C}
                stroke-dashoffset={C * (1 - fraction)}
              />
            </svg>
            <div class="ring-label">
              {#if b.state === 'running'}
                <strong class="tnum">{i18n.num(fraction * 100)}%</strong>
              {:else if awaiting}
                <Icon name="restart" size={34} stroke={2.2} />
              {:else if s.failed === 0 && b.state === 'finished'}
                <Icon name="check" size={34} stroke={2.4} />
              {:else}
                <strong class="tnum">{s.ok}/{s.total}</strong>
              {/if}
            </div>
          </div>
          <div class="hero-text">
            <h1>
              {#if b.state === 'running'}
                {batch.cancelling ? t('install.cancelling') : (installing ? t('install.running') : t('install.runningOther'))}
              {:else if b.state === 'cancelled'}
                {t('install.cancelled')}
              {:else if awaiting}
                {t('install.rebootTitle')}
              {:else}
                {(installing ? t('install.finished') : t('install.finishedOther'))}
              {/if}
            </h1>
            {#if b.state === 'running'}
              <p class="tnum">{[t('install.progress', { done: s.done, total: s.total }), active ? t('install.current', { name: active.name }) : ''].filter(Boolean).join(' · ')}</p>
              <p class="hint">{t('install.keepOpen')}</p>
            {:else}
              <div class="summary">
                <span class="sum ok"><Icon name="checkCircle" size={14} />{t('install.summaryOk', { count: s.ok })}</span>
                {#if s.failed}<span class="sum bad"><Icon name="xCircle" size={14} />{t('install.summaryFailed', { count: s.failed })}</span>{/if}
                {#if s.cancelled}<span class="sum"><Icon name="minus" size={14} />{t('install.summarySkipped', { count: s.cancelled })}</span>{/if}
              </div>
              {#if awaiting}<p class="hint">{remaining ? t('install.rebootText', { count: remaining }) : t('install.rebootLast')}</p>{/if}
              {#if s.failed === 0 && b.state === 'finished'}<p class="hint">{t('install.allGood')}</p>{/if}
              {#if placedIds.length}<p class="hint"><Icon name="folder" size={14} />{t('apps.whereHint')}</p>{/if}
              {#if s.reboot}<p class="hint warn"><Icon name="restart" size={14} />{t('install.rebootNote')}</p>{/if}
            {/if}
            <div class="actions">
              {#if b.state === 'running'}
                <button type="button" class="btn" disabled={batch.cancelling} onclick={askCancelBatch}>
                  <Icon name="stop" size={14} />{t('install.cancel')}
                </button>
              {:else if awaiting}
                <button type="button" class="btn primary" disabled={!safeToRestart} onclick={() => void rebootNow()}>
                  {#if safeToRestart}<Icon name="restart" size={15} />{:else}<span class="spinner"></span>{/if}{t('install.rebootNow')}
                </button>
                <button type="button" class="btn" onclick={() => (ui.view = 'home')}>{t('install.rebootLater')}</button>
              {:else}
                {#if s.failed}
                  <button type="button" class="btn primary" onclick={() => void retryFailed()}>
                    <Icon name="restart" size={15} />{t('install.retryFailed', { count: s.failed })}
                  </button>
                {/if}
                <button type="button" class="btn" class:primary={!s.failed} onclick={() => ui.showCatalog(null)}>
                  <Icon name="grid" size={15} />{t('install.newSelection')}
                </button>
              {/if}
              {#if b.reportPath && b.state !== 'running'}
                <button type="button" class="btn plain" onclick={() => void api.openDataFile(b.reportPath!)}>
                  <Icon name="doc" size={15} />{t('install.viewReport')}
                </button>
              {/if}
              <button type="button" class="btn plain" onclick={() => ui.showLog(b.logPath)}>
                <Icon name="logs" size={15} />{t('install.viewLog')}
              </button>
            </div>
          </div>
        </section>

        <ul class="items" role="list">
          {#each b.items as it, i (i)}
            <li class="item {it.status}" animate:flip={{ duration: 250 }}>
              <StepIcon step={it.step} size={34} />
              <div class="item-main">
                <div class="item-line">
                  <strong class="truncate">{it.name}</strong>
                  {#if it.status === 'running'}
                    <span class="state">{phaseText(it)}</span>
                  {:else}
                    <span class="state">{[statusText(it), seconds(it)].filter(Boolean).join(' · ')}</span>
                  {/if}
                </div>
                {#if it.status === 'running'}
                  <div class="progress" class:indeterminate={it.progress == null}>
                    <span style:width={it.progress != null ? `${it.progress * 100}%` : undefined}></span>
                  </div>
                {:else if b.state !== 'running' && placed(it)}
                  {@const loc = locations.get(it.refId)}
                  {#if loc}
                    <div class="where">
                      {#if loc.folder || loc.exe}
                        <button type="button" class="path" title={t('apps.revealTitle', { path: loc.folder ?? loc.exe ?? '' })} onclick={() => void locations.reveal(it.refId, it.name)}>
                          <Icon name="folder" size={13} /><span class="truncate">{shortPath(loc.folder ?? loc.exe ?? '', 3)}</span>
                        </button>
                      {:else}
                        <span class="path faint"><Icon name="windows" size={13} />{t('apps.inStart')}</span>
                      {/if}
                      <span class="acts">
                        <button type="button" class="btn sm" onclick={() => void locations.open(it.refId, it.name)}><Icon name="play" size={12} />{t('apps.open')}</button>
                        <button type="button" class="btn sm plain" title={t('apps.shortcut')} aria-label={t('apps.shortcut')} onclick={() => void locations.shortcut(it.refId, it.name)}><Icon name="link" size={13} /></button>
                      </span>
                    </div>
                  {:else if loc === undefined && locations.loading}
                    <span class="where faint"><span class="spinner sm"></span>{t('apps.finding')}</span>
                  {:else if loc === null}
                    <span class="where faint">{t('apps.notFound')}</span>
                  {/if}
                {:else if it.status === 'failed' && it.error}
                  <p class="err">
                    {t(`install.errors.${it.error}`)}
                    {#if it.installerCode != null}<span class="code">{t('install.installerCode', { code: it.installerCode })}</span>{/if}
                    {#if it.code}<span class="code mono">{t('install.code', { code: it.code })}</span>{/if}
                  </p>
                {/if}
              </div>
              <span class="badge" aria-hidden="true">
                {#if it.status === 'running'}
                  <span class="spinner"></span>
                {:else if it.status === 'installed' || it.status === 'alreadyInstalled'}
                  <Icon name="checkCircle" size={20} />
                {:else if it.status === 'rebootPending' || it.status === 'awaitingReboot'}
                  <Icon name="restart" size={20} />
                {:else if it.status === 'failed'}
                  <Icon name="xCircle" size={20} />
                {:else if it.status === 'cancelled'}
                  <Icon name="minus" size={20} />
                {:else}
                  <Icon name="clock" size={20} />
                {/if}
              </span>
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
    padding: 4px 32px 60px;
    display: grid;
    gap: 22px;
  }
  .hero {
    display: flex;
    gap: 28px;
    align-items: center;
    padding: 26px 28px;
    border-radius: var(--r-xl);
    background:
      radial-gradient(120% 160% at 0% 0%, var(--accent-tint), transparent 60%),
      var(--bg-grouped);
    box-shadow: var(--shadow-card);
  }
  .ring {
    position: relative;
    width: 108px;
    height: 108px;
    flex: none;
  }
  .ring svg {
    transform: rotate(-90deg);
  }
  .track {
    fill: none;
    stroke: var(--fill-2);
    stroke-width: 9;
  }
  .bar {
    fill: none;
    stroke: var(--accent);
    stroke-width: 9;
    stroke-linecap: round;
    transition:
      stroke-dashoffset 400ms var(--ease),
      stroke var(--dur-3);
  }
  .done .bar {
    stroke: var(--green);
  }
  .done .bar.failed {
    stroke: var(--orange);
  }
  .ring-label {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    font-family: var(--font-display);
    font-size: 22px;
    color: var(--text);
  }
  .done .ring-label :global(svg) {
    color: var(--green);
  }
  .hero-text {
    display: grid;
    gap: 6px;
    min-width: 0;
  }
  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--fs-2xl);
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .hero-text p {
    margin: 0;
    color: var(--text-2);
  }
  .hint {
    font-size: var(--fs-sm);
    color: var(--text-3) !important;
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .hint.warn {
    color: var(--warning-text) !important;
  }
  .summary {
    display: flex;
    gap: 14px;
    flex-wrap: wrap;
    font-weight: 600;
    font-size: var(--fs);
  }
  .sum {
    display: inline-flex;
    gap: 5px;
    align-items: center;
    color: var(--text-2);
  }
  .sum.ok {
    color: var(--success);
  }
  .sum.bad {
    color: var(--danger);
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 10px;
  }
  .items {
    list-style: none;
    margin: 0;
    padding: 6px;
    border-radius: var(--r-lg);
    background: var(--bg-group);
    box-shadow: var(--shadow-card);
    display: grid;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 12px;
    border-radius: var(--r);
  }
  .item + .item {
    box-shadow: inset 0 var(--hair) 0 var(--sep);
  }
  .item.running {
    background: var(--accent-tint);
    box-shadow: none;
  }
  .item.running + .item {
    box-shadow: none;
  }
  .item.queued {
    opacity: 0.62;
  }
  .item-main {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 6px;
  }
  .item-line {
    display: flex;
    align-items: baseline;
    gap: 10px;
    min-width: 0;
  }
  .item-line strong {
    font-weight: 600;
  }
  .state {
    margin-left: auto;
    color: var(--text-3);
    font-size: var(--fs-sm);
    white-space: nowrap;
  }
  .running .state {
    color: var(--accent-text);
  }
  .failed .state {
    color: var(--danger);
  }
  .progress {
    position: relative;
    height: 5px;
    border-radius: 99px;
    background: var(--fill-2);
    overflow: hidden;
  }
  .progress span {
    position: absolute;
    inset: 0 auto 0 0;
    border-radius: inherit;
    background: var(--accent);
    transition: width 200ms linear;
  }
  .progress.indeterminate span {
    width: 34%;
    animation: slide 1.2s var(--ease) infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(300%);
    }
  }
  .where {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    font-size: var(--fs-sm);
  }
  .where.faint {
    color: var(--text-3);
    gap: 6px;
  }
  .path {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex: 1;
    padding: 2px 0;
    border: 0;
    background: none;
    color: var(--text-2);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button.path:hover {
    color: var(--accent);
  }
  .path :global(svg) {
    flex: none;
    color: var(--accent);
  }
  .acts {
    display: flex;
    gap: 4px;
    flex: none;
  }
  .err {
    margin: 0;
    font-size: var(--fs-sm);
    color: var(--text-2);
    line-height: 1.45;
  }
  .code {
    margin-left: 6px;
    color: var(--text-3);
  }
  .badge {
    display: grid;
    place-items: center;
    width: 24px;
    flex: none;
    color: var(--text-3);
  }
  .installed .badge,
  .alreadyInstalled .badge {
    color: var(--green);
  }
  .rebootPending .badge,
  .awaitingReboot .badge {
    color: var(--orange);
  }
  .failed .badge {
    color: var(--danger);
  }
  .spinner {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2px solid var(--accent-tint-2);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
