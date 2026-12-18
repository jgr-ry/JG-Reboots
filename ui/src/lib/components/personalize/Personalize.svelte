<script lang="ts">
  import { onMount } from 'svelte';
  import TitleBar from '../chrome/TitleBar.svelte';
  import Toggle from '../controls/Toggle.svelte';
  import Icon from '../../icons/Icon.svelte';
  import { t, type MessageKey } from '../../i18n/index.svelte';
  import { api, type CursorPack, type ThemePart, type ThemeStatus } from '../../api';
  import { toasts } from '../../stores/toasts.svelte';
  import { errorText } from '../../stores/actions';

  const PARTS: { id: ThemePart; icon: 'speaker' | 'pointer' | 'monitor' | 'folder' }[] = [
    { id: 'sounds', icon: 'speaker' },
    { id: 'cursors', icon: 'pointer' },
    { id: 'icons', icon: 'monitor' },
    { id: 'folderIcons', icon: 'folder' },
  ];
  /** Which sound each Windows event gets (same as the engine's map). */
  const EVENTS: { key: string; sound: string }[] = [
    { key: 'default', sound: 'pop' },
    { key: 'asterisk', sound: 'tink' },
    { key: 'exclamation', sound: 'funk' },
    { key: 'hand', sound: 'basso' },
    { key: 'notification', sound: 'glass' },
    { key: 'question', sound: 'purr' },
    { key: 'mail', sound: 'correo-nuevo' },
    { key: 'message', sound: 'mensaje' },
    { key: 'connect', sound: 'hero' },
    { key: 'disconnect', sound: 'bottle' },
    { key: 'recycle', sound: 'papelera' },
  ];
  const ALL_SOUNDS = [
    'aviso', 'basso', 'blow', 'bottle', 'conectar', 'correo-nuevo', 'desconectar', 'error', 'frog', 'funk', 'glass', 'hero',
    'informacion', 'mensaje', 'morse', 'notificacion', 'papelera', 'ping', 'pop', 'pregunta', 'purr', 'sosumi', 'submarine', 'tink',
  ];
  const soundName = (s: string) => s.split('-').map((w) => w[0].toUpperCase() + w.slice(1)).join(' ');
  const CURSOR_PREVIEWS = ['pointer', 'link', 'text', 'help', 'work', 'busy', 'move', 'unavailiable'];

  let status = $state<ThemeStatus | null>(null);
  let failed = $state(false);
  let busy = $state<ThemePart | 'all' | null>(null);
  let playing = $state<string | null>(null);
  let needExplorer = $state(false);
  let audio: HTMLAudioElement | null = null;

  onMount(() => {
    void load();
    return () => audio?.pause();
  });

  async function load() {
    failed = false;
    try {
      status = await api.themeStatus();
    } catch {
      failed = true;
    }
  }

  const allOn = $derived(!!status && PARTS.every((p) => status![p.id]));

  async function set(parts: ThemePart[], enable: boolean, which: ThemePart | 'all') {
    if (busy) return;
    busy = which;
    try {
      status = await api.applyTheme(parts, enable);
      if (parts.includes('folderIcons') || parts.includes('icons')) needExplorer = true;
      toasts.success(enable ? t('personalize.applied') : t('personalize.removed'));
    } catch (e) {
      const msg = errorText(e);
      if (msg.includes('UAC declined')) toasts.error(t('personalize.declined'));
      else toasts.error(t('common.error'), msg);
      await load();
    } finally {
      busy = null;
    }
  }

  function play(sound: string) {
    audio?.pause();
    if (playing === sound) {
      playing = null;
      return;
    }
    audio = new Audio(`/theme/sounds/${sound}.ogg`);
    playing = sound;
    audio.onended = () => (playing = null);
    audio.play().catch(() => (playing = null));
  }

  // ── The user's own cursor pack ──
  let packs = $state<CursorPack[] | null>(null);
  let packBusy = $state<string | null>(null);
  let appliedPack = $state<string | null>(null);
  const MACOS_SCHEME = 'macOS (JG Reboots)';
  const otherScheme = $derived(status?.cursorScheme && status.cursorScheme !== MACOS_SCHEME ? status.cursorScheme : null);

  async function pickPacks() {
    try {
      const dir = await api.pickFolder();
      if (!dir) return;
      packBusy = 'search';
      packs = await api.findCursorPacks(dir);
      if (!packs.length) toasts.error(t('personalize.mine.none'), t('personalize.mine.noneHint'));
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      packBusy = null;
    }
  }
  async function usePack(p: CursorPack) {
    if (packBusy || busy) return;
    packBusy = p.dir;
    try {
      status = await api.applyCursorPack(p.dir);
      appliedPack = p.name;
      toasts.success(t('personalize.mine.applied', { name: p.name }));
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    } finally {
      packBusy = null;
    }
  }
  async function undoPack() {
    await set(['cursors'], false, 'cursors');
    appliedPack = null;
  }

  async function restartExplorer() {
    try {
      await api.restartExplorer();
      needExplorer = false;
    } catch (e) {
      toasts.error(t('common.error'), errorText(e));
    }
  }
</script>

<div class="page">
  <TitleBar bordered={false} />
  <div class="page-scroll">
    <div class="page-content">
      <header class="page-head">
        <div>
          <h1>{t('personalize.title')}</h1>
          <p>{t('personalize.subtitle')}</p>
        </div>
      </header>

      <section class="hero card">
        <div class="shelf">
          <img src="/theme/icon-pc.png" alt="" width="64" height="64" />
          <img src="/theme/icon-folder.png" alt="" width="64" height="64" />
          <img src="/theme/icon-bin_empty.png" alt="" width="64" height="64" />
          <img src="/theme/icon-bin_full.png" alt="" width="64" height="64" />
        </div>
        <div class="cursors">
          {#each CURSOR_PREVIEWS as c (c)}
            <img src={`/theme/cursor-${c}.png`} alt="" height="30" />
          {/each}
        </div>
        <div class="hero-foot">
          <div>
            <strong>{t('personalize.themeName')}</strong>
            <span class="faint">{t('personalize.themeHint')}</span>
          </div>
          {#if status}
            {#if allOn}
              <button type="button" class="btn" disabled={!!busy} onclick={() => set(PARTS.map((p) => p.id), false, 'all')}>
                {#if busy === 'all'}<span class="spinner"></span>{:else}<Icon name="restart" size={15} />{/if}
                {t('personalize.removeAll')}
              </button>
            {:else}
              <button
                type="button"
                class="btn primary"
                disabled={!!busy}
                onclick={() =>
                  set(
                    PARTS.filter((p) => !status![p.id]).map((p) => p.id),
                    true,
                    'all',
                  )}
              >
                {#if busy === 'all'}<span class="spinner"></span>{:else}<Icon name="sparkle" size={15} />{/if}
                {t('personalize.applyAll')}
              </button>
            {/if}
          {/if}
        </div>
      </section>

      {#if needExplorer}
        <div class="banner">
          <Icon name="info" size={18} />
          <span class="grow">{t('personalize.explorerHint')}</span>
          <button type="button" class="btn sm primary" onclick={restartExplorer}>{t('tweaks.restartExplorer')}</button>
        </div>
      {/if}

      <section>
        <h2 class="group-title"><Icon name="paint" size={15} /> {t('personalize.parts')}</h2>
        {#if failed}
          <div class="group"><div class="row"><span class="label faint">{t('personalize.unavailable')}</span></div></div>
        {:else if !status}
          <div class="empty-state"><span class="spinner"></span></div>
        {:else}
          <div class="group">
            {#each PARTS as p (p.id)}
              <div class="row">
                <span class="chip-icon"><Icon name={p.icon} size={16} /></span>
                <span class="label">
                  {t(`personalize.part.${p.id}` as MessageKey)}
                  <small>{t(`personalize.partHint.${p.id}` as MessageKey)}</small>
                  {#if p.id === 'folderIcons'}<span class="meta"><span class="tag warn"><Icon name="shield" size={11} />{t('tweaks.admin')}</span></span>{/if}
                </span>
                {#if busy === p.id}<span class="spinner"></span>{/if}
                <Toggle label={t(`personalize.part.${p.id}` as MessageKey)} checked={status[p.id]} disabled={!!busy} onchange={(v) => set([p.id], v, p.id)} />
              </div>
            {/each}
          </div>
        {/if}
      </section>

      <section>
        <h2 class="group-title"><Icon name="pointer" size={15} /> {t('personalize.mine.title')}</h2>
        <div class="group">
          <div class="row">
            <span class="label">
              {t('personalize.mine.lead')}
              <small>{t('personalize.mine.hint')}</small>
              {#if otherScheme}<span class="meta"><span class="tag accent">{t('personalize.mine.current', { name: otherScheme })}</span></span>{/if}
            </span>
            {#if appliedPack && otherScheme}
              <button type="button" class="btn sm" disabled={!!busy || !!packBusy} onclick={undoPack}><Icon name="restart" size={14} />{t('personalize.mine.undo')}</button>
            {/if}
            <button type="button" class="btn sm" disabled={!!packBusy} onclick={pickPacks}>
              {#if packBusy === 'search'}<span class="spinner"></span>{:else}<Icon name="folder" size={14} />{/if}
              {t('personalize.mine.pick')}
            </button>
          </div>
          {#each packs ?? [] as p (p.dir)}
            <div class="row compact">
              <span class="chip-icon"><Icon name="pointer" size={15} /></span>
              <span class="label">
                {p.name}
                <small>{t('personalize.mine.count', { count: p.files.filter(Boolean).length })}</small>
              </span>
              {#if otherScheme === p.name}
                <span class="tag ok"><Icon name="check" size={11} />{t('personalize.mine.inUse')}</span>
              {:else}
                <button type="button" class="btn sm primary" disabled={!!packBusy || !!busy} onclick={() => usePack(p)}>
                  {#if packBusy === p.dir}<span class="spinner"></span>{/if}
                  {t('personalize.mine.use')}
                </button>
              {/if}
            </div>
          {/each}
        </div>
      </section>

      <section>
        <h2 class="group-title"><Icon name="play" size={15} /> {t('personalize.events')}</h2>
        <div class="group">
          {#each EVENTS as e (e.key)}
            <div class="row compact">
              <span class="label">{t(`personalize.event.${e.key}` as MessageKey)}</span>
              <span class="faint">{soundName(e.sound)}</span>
              <button type="button" class="btn sm plain play" class:on={playing === e.sound} aria-label={t('personalize.play', { name: soundName(e.sound) })} onclick={() => play(e.sound)}>
                <Icon name={playing === e.sound ? 'stop' : 'play'} size={13} />
              </button>
            </div>
          {/each}
        </div>
      </section>

      <section>
        <h2 class="group-title"><Icon name="list" size={15} /> {t('personalize.allSounds', { count: ALL_SOUNDS.length })}</h2>
        <div class="sounds">
          {#each ALL_SOUNDS as s (s)}
            <button type="button" class="sound" class:on={playing === s} onclick={() => play(s)}>
              <Icon name={playing === s ? 'stop' : 'play'} size={12} />
              {soundName(s)}
            </button>
          {/each}
        </div>
      </section>

      <p class="caption credits">
        {t('personalize.credits')}
        <button type="button" class="link" onclick={() => void api.openAppUrl('https://github.com/ful1e5/apple_cursor')}>apple_cursor (ful1e5, GPL-3.0)</button>
      </p>
    </div>
  </div>
</div>

<style>
  .hero {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 22px;
    background:
      radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, var(--accent) 18%, transparent), transparent 60%),
      var(--bg-group);
  }
  .shelf {
    display: flex;
    gap: 22px;
    align-items: flex-end;
  }
  .shelf img {
    filter: drop-shadow(0 6px 10px rgb(0 0 0 / 0.18));
  }
  .cursors {
    display: flex;
    gap: 18px;
    align-items: center;
    flex-wrap: wrap;
  }
  .cursors img {
    width: auto;
  }
  .hero-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .hero-foot div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .group-title {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .group-title :global(svg) {
    color: var(--accent);
  }
  .row {
    gap: 12px;
  }
  .row.compact {
    padding-top: 6px;
    padding-bottom: 6px;
  }
  .meta {
    display: flex;
    gap: 5px;
    margin-top: 6px;
  }
  .play.on,
  .sound.on {
    color: var(--accent);
  }
  .sounds {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sound {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 11px;
    border-radius: 999px;
    box-shadow: 0 0 0 var(--hair) var(--sep-strong);
    border: 0;
    background: var(--bg-group);
    font: inherit;
    font-size: 12.5px;
    color: inherit;
    cursor: pointer;
  }
  .sound:hover {
    background: var(--accent-tint);
  }
  .credits {
    margin: 0 2px;
  }
  .link {
    border: 0;
    background: none;
    padding: 0;
    font: inherit;
    color: var(--accent);
    cursor: pointer;
  }
</style>
