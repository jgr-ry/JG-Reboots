<script lang="ts">
  import { onMount } from 'svelte';
  import { flip } from 'svelte/animate';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import StepIcon from '../StepIcon.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import { t } from '../../i18n/index.svelte';
  import { api, type Recipe, type Step } from '../../api';
  import { data } from '../../stores/data.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText, leaveIfSaved, runRecipe } from '../../stores/actions';
  import { stepTitle, stepKindLabel } from '../../util/steps';

  const blank = (): Recipe => ({ id: '', name: '', description: '', steps: [], createdMs: 0, updatedMs: 0 });
  let draft = $state<Recipe>(blank());
  let saved = $state('');
  let busy = $state(false);
  let menu = $state(false);
  /** Stable keys for the step list, so moving a step animates it. */
  let keys = $state<number[]>([]);
  let nextKey = 0;

  function open(r: Recipe) {
    draft = structuredClone($state.snapshot(r)) as Recipe;
    keys = draft.steps.map(() => nextKey++);
    saved = JSON.stringify(draft);
  }

  let loaded = $state(false);
  onMount(async () => {
    // Names of scripts and tweaks fill in when they arrive; the recipe opens right away.
    void data.loadScripts();
    if (!data.tweaks) void data.loadTweaks();
    await data.loadRecipes();
    const r = data.recipes.find((x) => x.id === ui.recipeId);
    open(r ?? blank());
    loaded = true;
  });

  const dirty = $derived(JSON.stringify(draft) !== saved);
  const valid = $derived(!!draft.name.trim() && draft.steps.length > 0);

  function add(steps: Step[]) {
    draft.steps.push(...steps);
    keys.push(...steps.map(() => nextKey++));
    menu = false;
  }
  function move(i: number, by: -1 | 1) {
    const j = i + by;
    if (j < 0 || j >= draft.steps.length) return;
    [draft.steps[i], draft.steps[j]] = [draft.steps[j], draft.steps[i]];
    [keys[i], keys[j]] = [keys[j], keys[i]];
  }
  function remove(i: number) {
    draft.steps.splice(i, 1);
    keys.splice(i, 1);
  }

  async function addRestore() {
    menu = false;
    const path = await api.pickOpen('jgrbackup', t('backups.label'));
    if (path) add([{ type: 'restore', path }]);
  }

  function pick(kind: 'apps' | 'tweak' | 'appx' | 'script' | 'uninstall' | 'maintenance') {
    menu = false;
    ui.picker = { kind, onpick: add };
  }

  async function save(): Promise<Recipe | null> {
    busy = true;
    try {
      const r = await api.saveRecipe($state.snapshot(draft) as Recipe);
      await data.loadRecipes();
      open(r);
      ui.recipeId = r.id;
      toasts.success(t('recipes.saved'));
      return r;
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
      return null;
    } finally {
      busy = false;
    }
  }

  async function run() {
    const r = dirty || !draft.id ? await save() : draft;
    if (r) await runRecipe(r.id);
  }

  async function exportIt() {
    const r = dirty || !draft.id ? await save() : draft;
    if (!r) return;
    try {
      const path = await api.pickSave(`${r.name}.jgr`, 'jgr', 'JG Reboots');
      if (!path) return;
      await api.exportRecipe(r.id, path);
      toasts.success(t('profiles.exported'));
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }

  function remove_recipe() {
    const r = draft;
    ui.confirm = {
      title: t('recipes.deleteTitle', { name: r.name }),
      text: t('recipes.deleteText'),
      confirm: t('common.delete'),
      danger: true,
      run: async () => {
        try {
          await api.deleteRecipe(r.id);
          await data.loadRecipes();
          toasts.success(t('recipes.deleted'));
          ui.view = 'recipes';
        } catch (e) {
          toasts.error(t('common.error'), errorText(e));
        }
      },
    };
  }

  function onwindowclick(e: MouseEvent) {
    if (menu && !(e.target as HTMLElement).closest('.add-wrap')) menu = false;
  }
</script>

<svelte:window onclick={onwindowclick} />

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <button type="button" class="btn plain sm back" onclick={() => leaveIfSaved(dirty && loaded, () => (ui.view = 'recipes'))}><Icon name="back" size={14} />{t('recipes.title')}</button>

      <section class="card head">
        <span class="chip-icon big"><Icon name="layers" size={22} /></span>
        <div class="fields">
          <input class="field title" bind:value={draft.name} maxlength="60" placeholder={t('recipes.namePlaceholder')} aria-label={t('recipes.name')} autocomplete="off" />
          <input class="field" bind:value={draft.description} maxlength="200" placeholder={t('recipes.description')} aria-label={t('recipes.description')} autocomplete="off" />
        </div>
      </section>

      <div class="steps-head">
        <h2 class="section-title">{t('recipes.steps')} <span class="faint">{draft.steps.length || ''}</span></h2>
        <div class="add-wrap">
          <button type="button" class="btn sm" aria-expanded={menu} onclick={() => (menu = !menu)}><Icon name="plus" size={14} />{t('recipes.add')}</button>
          {#if menu}
            <div class="menu" role="menu">
              <button type="button" role="menuitem" onclick={() => pick('apps')}><StepIcon step={{ type: 'app', id: '' }} size={22} />{t('recipes.addApps')}</button>
              <button type="button" role="menuitem" onclick={() => pick('tweak')}><StepIcon step={{ type: 'tweak', id: '', enable: true }} size={22} />{t('recipes.addTweak')}</button>
              <button type="button" role="menuitem" onclick={() => pick('appx')}><StepIcon step={{ type: 'removeAppx', name: '' }} size={22} />{t('recipes.addAppx')}</button>
              <button type="button" role="menuitem" onclick={() => pick('uninstall')}><StepIcon step={{ type: 'uninstall', id: '', name: '' }} size={22} />{t('recipes.addUninstall')}</button>
              <button type="button" role="menuitem" onclick={() => pick('maintenance')}><StepIcon step={{ type: 'maintenance', id: '' }} size={22} />{t('recipes.addMaintenance')}</button>
              <button type="button" role="menuitem" onclick={() => pick('script')}><StepIcon step={{ type: 'script', id: '' }} size={22} />{t('recipes.addScript')}</button>
              <button type="button" role="menuitem" onclick={addRestore}><StepIcon step={{ type: 'restore', path: '' }} size={22} />{t('recipes.addRestore')}</button>
              <button type="button" role="menuitem" onclick={() => add([{ type: 'reboot' }])}><StepIcon step={{ type: 'reboot' }} size={22} />{t('recipes.addReboot')}</button>
            </div>
          {/if}
        </div>
      </div>

      {#if draft.steps.length}
        <ol class="list steps">
          {#each draft.steps as s, i (keys[i])}
            <li animate:flip={{ duration: 200 }} class:reboot={s.type === 'reboot'}>
              <span class="n tnum">{i + 1}</span>
              <StepIcon step={s} size={32} />
              <span class="grow">
                <strong class="truncate">{stepTitle(s)}</strong>
                <span class="faint truncate">{stepKindLabel(s)}</span>
              </span>
              {#if s.type === 'tweak'}
                <span class="en faint">{s.enable ? t('steps.tweakOn') : t('steps.tweakOff')}</span>
                <Toggle label={stepTitle(s)} size="sm" checked={s.enable} onchange={(v) => (s.enable = v)} />
              {/if}
              <span class="tools">
                <button type="button" class="icon-btn" title={t('recipes.up')} aria-label={t('recipes.up')} disabled={i === 0} onclick={() => move(i, -1)}><Icon name="up" size={14} /></button>
                <button type="button" class="icon-btn" title={t('recipes.down')} aria-label={t('recipes.down')} disabled={i === draft.steps.length - 1} onclick={() => move(i, 1)}><Icon name="down" size={14} /></button>
                <button type="button" class="icon-btn" title={t('recipes.remove')} aria-label={t('recipes.remove')} onclick={() => remove(i)}><Icon name="close" size={14} /></button>
              </span>
            </li>
          {/each}
        </ol>
      {:else}
        <div class="empty-state small">
          <Icon name="layers" size={26} />
          <p>{t('recipes.noSteps')}</p>
        </div>
      {/if}
    </div>
  </div>
  <div class="bar-bottom">
    {#if draft.id}<button type="button" class="btn plain danger sm" onclick={remove_recipe}><Icon name="trash" size={14} />{t('common.delete')}</button>{/if}
    {#if draft.id}<button type="button" class="btn plain sm" onclick={exportIt}><Icon name="export" size={14} />{t('profiles.export')}</button>{/if}
    <span class="grow">{#if dirty && draft.id}<span class="faint">{t('recipes.unsaved')}</span>{/if}</span>
    <button type="button" class="btn" disabled={!loaded || busy || !dirty || !valid} onclick={() => void save()}>{t('common.save')}</button>
    <button type="button" class="btn primary" disabled={!loaded || busy || batch.running || !valid} onclick={run}><Icon name="play" size={15} />{t('common.run')}</button>
  </div>
</div>

<style>
  .back {
    justify-self: start;
    margin: -6px 0 -4px -8px;
  }
  .head {
    display: flex;
    gap: 14px;
    align-items: flex-start;
  }
  .chip-icon.big {
    width: 48px;
    height: 48px;
    border-radius: 13px;
    background: linear-gradient(135deg, #8b6bff, #2f7cf6);
    color: #fff;
    flex: none;
  }
  .fields {
    flex: 1;
    display: grid;
    gap: 8px;
  }
  .field.title {
    font-size: var(--fs-lg);
    font-weight: 650;
    height: 36px;
  }
  .steps-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .add-wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 50;
    display: grid;
    min-width: 240px;
    padding: 5px;
    border-radius: 10px;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font-size: var(--fs);
    text-align: left;
  }
  .menu button:hover,
  .menu button:focus-visible {
    background: var(--accent);
    color: #fff;
  }
  .steps > li {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .steps > li.reboot {
    background: color-mix(in srgb, var(--orange, #f08c00) 8%, transparent);
  }
  .n {
    width: 18px;
    text-align: right;
    color: var(--text-3);
    font-size: var(--fs-sm);
    flex: none;
  }
  .grow {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 1px;
  }
  .en {
    font-size: var(--fs-sm);
  }
  .tools {
    display: flex;
    gap: 2px;
    flex: none;
  }
  .icon-btn {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-2);
  }
  .icon-btn:hover:not(:disabled) {
    background: var(--fill-2);
    color: var(--text);
  }
  .icon-btn:disabled {
    opacity: 0.3;
  }
  .empty-state.small {
    padding: 30px 0;
  }
  .bar-bottom .grow {
    display: block;
  }
</style>
