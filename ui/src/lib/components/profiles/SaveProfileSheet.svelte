<script lang="ts">
  import Sheet from '../sheets/Sheet.svelte';
  import Icon from '../../icons/Icon.svelte';
  import AppIcon from '../AppIcon.svelte';
  import { t } from '../../i18n/index.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { saveProfile } from '../../stores/actions';

  const s = $derived(ui.saveProfile!);
  let name = $state(ui.saveProfile?.name ?? '');
  let busy = $state(false);
  const apps = $derived(s.apps.map((id) => catalog.app(id)).filter((a) => !!a));

  function close() {
    ui.saveProfile = null;
  }

  async function submit(e: Event) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    const p = await saveProfile(s.id, name, s.apps);
    busy = false;
    if (p) {
      close();
      ui.showProfile(p.id);
    }
  }
</script>

<Sheet title={s.id ? t('profiles.editTitle') : t('profiles.saveTitle')} subtitle={t('common.apps', { count: apps.length })} width={460} onclose={close}>
  {#snippet icon()}
    <span class="chip"><Icon name="bookmark" size={20} /></span>
  {/snippet}
  <form id="save-profile" onsubmit={submit}>
    <label class="lbl" for="profile-name">{t('profiles.name')}</label>
    <input id="profile-name" class="field" bind:value={name} maxlength="60" placeholder={t('profiles.namePlaceholder')} data-autofocus autocomplete="off" />
    <div class="apps">
      {#each apps.slice(0, 14) as a (a.id)}
        <span class="app" title={a.name}><AppIcon app={a} size={26} /></span>
      {/each}
      {#if apps.length > 14}<span class="more">+{apps.length - 14}</span>{/if}
    </div>
  </form>
  {#snippet footer()}
    <span class="grow"></span>
    <button type="button" class="btn lg" onclick={close}>{t('common.cancel')}</button>
    <button type="submit" form="save-profile" class="btn lg primary" disabled={!name.trim() || busy}>{t('common.save')}</button>
  {/snippet}
</Sheet>

<style>
  .chip {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 11px;
    background: linear-gradient(135deg, #8b6bff, #2f7cf6);
    color: #fff;
  }
  form {
    display: grid;
    gap: 8px;
  }
  .lbl {
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--text-2);
  }
  .field {
    width: 100%;
  }
  .apps {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 10px;
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .more {
    color: var(--text-3);
    font-size: var(--fs-sm);
    margin-left: 2px;
  }
</style>
