<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { api, type Computer, type HistoryInfo } from '../../api';
  import { ui } from '../../stores/ui.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText } from '../../stores/actions';

  let info = $state<HistoryInfo | null>(null);
  let selected = $state<string | null>(null);

  async function load() {
    try {
      info = await api.listHistory();
      if (!selected || !info.computers.some((c) => c.id === selected)) selected = info.computers.find((c) => c.id === info!.current)?.id ?? info.computers[0]?.id ?? null;
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }
  onMount(load);

  const pc = $derived(info?.computers.find((c) => c.id === selected) ?? null);
  const entries = $derived([...(pc?.entries ?? [])].sort((a, b) => b.startedMs - a.startedMs));

  function forget(c: Computer) {
    ui.confirm = {
      title: t('history.forgetTitle', { name: c.name }),
      text: t('history.forgetText'),
      confirm: t('history.forget'),
      danger: true,
      run: async () => {
        try {
          await api.forgetComputer(c.id);
          selected = null;
          await load();
        } catch (e) {
          toasts.error(t('common.error'), errorText(e));
        }
      },
    };
  }
  function duration(a: number, b: number | null) {
    if (!b) return '';
    const s = Math.max(1, Math.round((b - a) / 1000));
    return s < 60 ? `${s} s` : `${Math.round(s / 60)} min`;
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content wide">
      <header class="page-head">
        <div>
          <h1>{t('history.title')}</h1>
          <p>{t('history.subtitle')}</p>
        </div>
      </header>

      {#if info && !info.computers.length}
        <div class="empty-state"><Icon name="clock" size={30} /><p>{t('history.empty')}</p></div>
      {:else if info}
        <div class="split">
          <ul class="list side" role="list">
            {#each info.computers as c (c.id)}
              <li>
                <button type="button" class="pick" class:active={c.id === selected} onclick={() => (selected = c.id)}>
                  <span class="chip-icon small"><Icon name="windows" size={15} /></span>
                  <span class="grow">
                    <strong class="truncate">{c.name}{#if c.id === info.current} <span class="tag accent">{t('history.thisPc')}</span>{/if}</strong>
                    <span class="faint truncate">{t('history.lastSeen', { date: i18n.date(c.lastSeenMs) })}</span>
                  </span>
                </button>
              </li>
            {/each}
          </ul>

          {#if pc}
            <section class="detail">
              <div class="pc-head">
                <div>
                  <h2>{pc.name}</h2>
                  <p class="faint">{pc.os}</p>
                </div>
                <button type="button" class="btn sm plain danger" onclick={() => forget(pc)}><Icon name="trash" size={13} />{t('history.forget')}</button>
              </div>
              <ol class="timeline" role="list">
                {#each entries as e (`${e.batchId}-${e.startedMs}`)}
                  <li class="card entry">
                    <div class="top">
                      <span class="dot" class:bad={e.failed > 0} class:warn={e.state === 'awaitingReboot' || e.cancelled > 0}></span>
                      <strong class="grow truncate">{e.title ?? t('history.untitled')}</strong>
                      <span class="faint">{i18n.date(e.startedMs)}{#if e.finishedMs} · {duration(e.startedMs, e.finishedMs)}{/if}</span>
                    </div>
                    <div class="counts">
                      {#if e.ok}<span class="tag ok">{e.ok} ✓</span>{/if}
                      {#if e.failed}<span class="tag bad">{e.failed} ✕</span>{/if}
                      {#if e.cancelled}<span class="tag">{e.cancelled} –</span>{/if}
                      <span class="names faint truncate">{e.items.map((i) => i.name).join(', ')}</span>
                    </div>
                    {#if e.reportPath || e.logPath}
                      <div class="links">
                        {#if e.reportPath}<button type="button" class="btn sm" onclick={() => void api.openDataFile(e.reportPath!)}><Icon name="doc" size={13} />{t('install.viewReport')}</button>{/if}
                        {#if e.logPath}<button type="button" class="btn sm plain" onclick={() => ui.showLog(e.logPath)}><Icon name="logs" size={13} />{t('install.viewLog')}</button>{/if}
                      </div>
                    {/if}
                  </li>
                {/each}
              </ol>
            </section>
          {/if}
        </div>
      {:else}
        <div class="empty-state"><span class="spinner"></span></div>
      {/if}
    </div>
  </div>
</div>

<style>
  .split {
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }
  .side > li {
    padding: 2px;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px;
    border: 0;
    border-radius: var(--r);
    background: transparent;
    color: var(--text);
    text-align: left;
    min-width: 0;
  }
  .pick:hover {
    background: var(--fill);
  }
  .pick.active {
    background: var(--accent-tint);
  }
  .chip-icon.small {
    width: 30px;
    height: 30px;
    border-radius: 8px;
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: grid;
  }
  .pc-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    margin-bottom: 10px;
  }
  .pc-head h2 {
    margin: 0;
    font-size: var(--fs-lg);
  }
  .pc-head p {
    margin: 2px 0 0;
  }
  .timeline {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .entry {
    display: grid;
    gap: 8px;
    padding: 12px 14px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .top .grow {
    display: block;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--green, #30a46c);
    flex: none;
  }
  .dot.warn {
    background: var(--orange, #f08c00);
  }
  .dot.bad {
    background: var(--red, #e5484d);
  }
  .counts {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .names {
    min-width: 0;
    flex: 1;
  }
  .links {
    display: flex;
    gap: 6px;
  }
</style>
