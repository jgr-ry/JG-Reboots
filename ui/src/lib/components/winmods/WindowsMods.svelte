<script lang="ts">
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t, l, type MessageKey } from '../../i18n/index.svelte';
  import { api, type WindowsMod } from '../../api';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText } from '../../stores/actions';
  import modsJson from '../../../../../catalog/windows-mods.json';

  const mods = (modsJson as unknown as { items: WindowsMod[] }).items;
  let open = $state<string | null>(null);

  async function visit(url: string) {
    try {
      await api.openAppUrl(url);
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }
  const levelTag = (m: WindowsMod) => (m.level === 'easy' ? 'ok' : m.level === 'medium' ? 'accent' : 'warn');
  const defenderTag = (m: WindowsMod) => (m.defender === 'kept' ? 'ok' : m.defender === 'optional' ? 'warn' : 'bad');
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('winmods.title')}</h1>
          <p>{t('winmods.subtitle')}</p>
        </div>
      </header>

      <div class="banner warn">
        <Icon name="shield" size={18} />
        <span class="grow">{t('winmods.warning')}</span>
      </div>

      {#each mods as m (m.id)}
        <article class="card mod">
          <header>
            <div class="title">
              <h2>{m.name}</h2>
              <span class="tags">
                <span class="tag {levelTag(m)}">{t(`winmods.level.${m.level}` as MessageKey)}</span>
                <span class="tag">{t(`winmods.kind.${m.kind}` as MessageKey)}</span>
                <span class="tag {defenderTag(m)}"><Icon name="shield" size={11} />{t(`winmods.defender.${m.defender}` as MessageKey)}</span>
              </span>
            </div>
            <div class="links">
              <button type="button" class="btn sm" onclick={() => visit(m.github)}><Icon name="code" size={14} />GitHub</button>
              {#if m.site !== m.github}
                <button type="button" class="btn sm primary" onclick={() => visit(m.site)}><Icon name="open" size={14} />{t('winmods.site')}</button>
              {/if}
            </div>
          </header>
          <p class="summary">{l(m.summary)}</p>
          <dl>
            <dt>{t('winmods.windows')}</dt>
            <dd>{l(m.windows)}</dd>
            <dt>{t('winmods.reversible')}</dt>
            <dd>{l(m.reversible)}</dd>
          </dl>
          <button type="button" class="more" aria-expanded={open === m.id} onclick={() => (open = open === m.id ? null : m.id)}>
            <Icon name={open === m.id ? 'chevronDown' : 'chevronRight'} size={12} />
            {t('winmods.risks')}
          </button>
          {#if open === m.id}
            <p class="risk"><Icon name="warning" size={14} /> <span>{l(m.risk)}</span></p>
          {/if}
        </article>
      {/each}

      <p class="caption">{t('winmods.footer')}</p>
    </div>
  </div>
</div>

<style>
  .mod {
    display: grid;
    gap: 10px;
  }
  .mod header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }
  .title {
    display: grid;
    gap: 6px;
  }
  .title h2 {
    margin: 0;
    font-size: var(--fs-lg);
  }
  .tags,
  .links {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .links {
    flex: none;
  }
  .summary {
    margin: 0;
    line-height: 1.5;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 14px;
    margin: 0;
    font-size: var(--fs-sm);
  }
  dt {
    color: var(--text-2);
  }
  dd {
    margin: 0;
  }
  .more {
    justify-self: start;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: 0;
    background: none;
    padding: 0;
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--accent);
    cursor: pointer;
  }
  .risk {
    display: flex;
    gap: 8px;
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--r-md);
    background: color-mix(in srgb, var(--orange) 12%, transparent);
    font-size: var(--fs-sm);
    line-height: 1.5;
  }
  .risk :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--orange);
  }
</style>
