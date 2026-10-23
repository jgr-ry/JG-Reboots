<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Segmented from '../controls/Segmented.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { api, type Script } from '../../api';
  import { data } from '../../stores/data.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, leaveIfSaved, runSteps } from '../../stores/actions';

  const blank = (): Script => ({ id: '', name: '', shell: 'powerShell', body: '', admin: false, timeoutSecs: 0, createdMs: 0, updatedMs: 0 });
  let draft = $state<Script>(blank());
  let saving = $state(false);

  onMount(async () => {
    await data.loadScripts();
    if (data.scripts.length && !draft.id) draft = { ...data.scripts[0] };
  });

  const dirty = $derived.by(() => {
    const s = data.scripts.find((x) => x.id === draft.id);
    return !s ? !!(draft.name || draft.body) : JSON.stringify(s) !== JSON.stringify(draft);
  });

  function pick(s: Script) {
    if (s.id === draft.id) return;
    leaveIfSaved(dirty, () => (draft = { ...s }));
  }

  async function save(): Promise<Script | null> {
    saving = true;
    try {
      const s = await api.saveScript($state.snapshot(draft) as Script);
      await data.loadScripts();
      draft = { ...s };
      toasts.success(t('scripts.saved'));
      return s;
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
      return null;
    } finally {
      saving = false;
    }
  }

  async function run() {
    const s = dirty || !draft.id ? await save() : draft;
    if (s) await runSteps([{ type: 'script', id: s.id }], s.name);
  }

  function remove() {
    const s = draft;
    ui.confirm = {
      title: t('scripts.deleteTitle', { name: s.name }),
      text: t('scripts.deleteText'),
      confirm: t('common.delete'),
      danger: true,
      run: async () => {
        try {
          await api.deleteScript(s.id);
          await data.loadScripts();
          draft = data.scripts[0] ? { ...data.scripts[0] } : blank();
          toasts.success(t('scripts.deleted'));
        } catch (e) {
          toasts.error(t('common.error'), errorText(e));
        }
      },
    };
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content wide">
      <header class="page-head">
        <div>
          <h1>{t('scripts.title')}</h1>
          <p>{t('scripts.subtitle')}</p>
        </div>
        <div class="actions">
          <button type="button" class="btn primary" onclick={() => leaveIfSaved(dirty, () => (draft = blank()))}><Icon name="plus" size={15} />{t('scripts.new')}</button>
        </div>
      </header>

      <div class="split">
        <ul class="list side" role="list">
          {#each data.scripts as s (s.id)}
            <li>
              <button type="button" class="pick" class:active={draft.id === s.id} onclick={() => pick(s)}>
                <span class="chip-icon small"><Icon name="code" size={15} /></span>
                <span class="grow">
                  <strong class="truncate">{s.name}</strong>
                  <span class="faint">{s.shell === 'powerShell' ? 'PowerShell' : 'CMD'}{s.admin ? ` · ${t('common.admin')}` : ''} · {i18n.date(s.updatedMs)}</span>
                </span>
              </button>
            </li>
          {:else}
            <li class="faint">{t('scripts.empty')}</li>
          {/each}
        </ul>

        <section class="card editor">
          <label class="lbl" for="sname">{t('scripts.name')}</label>
          <input id="sname" class="field" bind:value={draft.name} maxlength="80" autocomplete="off" />
          <div class="opts">
            <div>
              <span class="lbl">{t('scripts.shell')}</span>
              <Segmented label={t('scripts.shell')} bind:value={draft.shell} options={[{ value: 'powerShell', label: 'PowerShell' }, { value: 'cmd', label: 'CMD' }]} />
            </div>
            <label class="inline">
              <Toggle label={t('scripts.admin')} bind:checked={draft.admin} />
              {t('scripts.admin')}
            </label>
            <label class="inline">
              {t('scripts.timeout')}
              <input class="field num" type="number" min="0" max="86400" bind:value={draft.timeoutSecs} />
            </label>
          </div>
          <label class="lbl" for="sbody">{t('scripts.body')}</label>
          <textarea id="sbody" class="textarea" bind:value={draft.body} spellcheck="false" placeholder={draft.shell === 'powerShell' ? 'Write-Host "Hola"' : 'echo Hola'}></textarea>
          <p class="faint warn"><Icon name="warning" size={13} /> {t('scripts.warning')}</p>
          <div class="buttons">
            {#if draft.id}<button type="button" class="btn plain danger" onclick={remove}><Icon name="trash" size={14} />{t('common.delete')}</button>{/if}
            <span class="spacer"></span>
            <button type="button" class="btn" disabled={saving || !dirty} onclick={() => void save()}>{t('common.save')}</button>
            <button type="button" class="btn primary" disabled={saving || batch.running || !draft.name.trim() || !draft.body.trim()} onclick={run}><Icon name="play" size={15} />{t('common.run')}</button>
          </div>
        </section>
      </div>
    </div>
  </div>
</div>

<style>
  .split {
    display: grid;
    grid-template-columns: 280px minmax(0, 1fr);
    gap: 14px;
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
  .editor {
    display: grid;
    gap: 8px;
  }
  .lbl {
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--text-2);
  }
  .opts {
    display: flex;
    gap: 18px;
    align-items: flex-end;
    flex-wrap: wrap;
    margin: 4px 0;
  }
  .opts > div {
    display: grid;
    gap: 6px;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--fs);
  }
  .num {
    width: 90px;
  }
  .warn {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }
  .buttons {
    display: flex;
    gap: 8px;
    margin-top: 6px;
  }
  .spacer {
    flex: 1;
  }
</style>
