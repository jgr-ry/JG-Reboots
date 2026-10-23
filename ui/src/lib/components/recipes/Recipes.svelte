<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Icon from '../../icons/Icon.svelte';
  import StepIcon from '../StepIcon.svelte';
  import { t, i18n } from '../../i18n/index.svelte';
  import { data } from '../../stores/data.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { batch } from '../../stores/batch.svelte';
  import { importProfile, runRecipe } from '../../stores/actions';

  onMount(() => {
    void data.loadRecipes();
    void data.loadScripts();
    if (!data.tweaks) void data.loadTweaks();
  });
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('recipes.title')}</h1>
          <p>{t('recipes.subtitle')}</p>
        </div>
        <div class="actions">
          <button type="button" class="btn" onclick={() => void importProfile()}><Icon name="upload" size={15} />{t('sidebar.importProfile')}</button>
          <button type="button" class="btn primary" onclick={() => ui.showRecipe(null)}><Icon name="plus" size={15} />{t('recipes.new')}</button>
        </div>
      </header>

      {#each data.recipes as r (r.id)}
        <article class="card recipe">
          <button type="button" class="open" onclick={() => ui.showRecipe(r.id)}>
            <span class="chip-icon big"><Icon name="layers" size={20} /></span>
            <span class="grow">
              <strong>{r.name}</strong>
              {#if r.description}<span class="muted">{r.description}</span>{/if}
              <span class="faint">{t('common.steps', { count: r.steps.length })} · {t('profiles.updatedAgo', { date: i18n.date(r.updatedMs) })}</span>
            </span>
          </button>
          <div class="strip">
            {#each r.steps.slice(0, 14) as s, i (i)}<StepIcon step={s} size={26} />{/each}
            {#if r.steps.length > 14}<span class="faint">+{r.steps.length - 14}</span>{/if}
          </div>
          <div class="buttons">
            <button type="button" class="btn sm" onclick={() => ui.showRecipe(r.id)}><Icon name="pencil" size={13} />{t('common.edit')}</button>
            <button type="button" class="btn sm primary" disabled={batch.running} onclick={() => void runRecipe(r.id)}><Icon name="play" size={14} />{t('common.run')}</button>
          </div>
        </article>
      {:else}
        <div class="empty-state">
          <Icon name="layers" size={30} />
          <p>{t('recipes.empty')}</p>
          <button type="button" class="btn primary" onclick={() => ui.showRecipe(null)}>{t('recipes.new')}</button>
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .recipe {
    display: grid;
    gap: 12px;
  }
  .open {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    border: 0;
    background: none;
    padding: 0;
    color: var(--text);
    text-align: left;
  }
  .chip-icon.big {
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: linear-gradient(135deg, #8b6bff, #2f7cf6);
    color: #fff;
  }
  .grow {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .grow strong {
    font-size: var(--fs-md);
    font-weight: 650;
  }
  .strip {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    align-items: center;
  }
  .buttons {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
  }
</style>
