<script lang="ts">
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import Icon from '../../icons/Icon.svelte';
  import AppIcon from '../AppIcon.svelte';
  import { t, i18n, NATIVE_NAMES, type MessageKey } from '../../i18n/index.svelte';
  import type { Language, Theme } from '../../api';
  import { settings, ACCENTS, SWATCH } from '../../stores/settings.svelte';
  import { catalog } from '../../stores/catalog.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { api } from '../../api';

  const TOTAL = 4;
  let step = $state(0);
  const v = $derived(settings.value);
  const winget = $derived(catalog.detection?.winget);
  const sample = $derived(catalog.apps.filter((a) => ['chrome', 'discord', 'steam', 'vscode', 'vlc', 'astra-zip', 'spotify', 'obs'].includes(a.id)));

  async function finish() {
    await settings.update({ setupDone: true, seenVersion: settings.sys.version });
    ui.setup = false;
  }
  const THEMES: { value: Theme; key: MessageKey; icon: 'sun' | 'drop' | 'gear' }[] = [
    { value: 'system', key: 'settings.themeSystem', icon: 'gear' },
    { value: 'light', key: 'settings.themeLight', icon: 'sun' },
    { value: 'dark', key: 'settings.themeDark', icon: 'drop' },
  ];
  const LANGS: Language[] = ['system', 'es', 'en'];
</script>

<div class="setup" transition:fade={{ duration: 220 }} role="dialog" aria-modal="true" aria-label={t('setup.welcome')}>
  <div class="panel">
    <div class="dots" aria-label={t('setup.step', { n: step + 1, total: TOTAL })}>
      {#each Array(TOTAL) as _, i (i)}<span class:on={i === step} class:done={i < step}></span>{/each}
    </div>

    {#key step}
      <div class="body" in:fly={{ x: 30, duration: 280, easing: cubicOut }}>
        {#if step === 0}
          <img class="logo" src="/icon.svg" alt="" width="84" height="84" />
          <h1>{t('setup.welcome')}</h1>
          <p>{t('setup.welcomeText')}</p>
          <h2>{t('setup.language')}</h2>
          <div class="choices">
            {#each LANGS as lang (lang)}
              <button type="button" class="choice" class:on={v.language === lang} onclick={() => void settings.update({ language: lang })}>
                <Icon name="globe" size={18} />
                {lang === 'system' ? t('settings.languageSystem', { lang: NATIVE_NAMES[i18n.system] }) : NATIVE_NAMES[lang]}
              </button>
            {/each}
          </div>
        {:else if step === 1}
          <h1>{t('setup.look')}</h1>
          <p>{t('setup.lookText')}</p>
          <div class="choices">
            {#each THEMES as th (th.value)}
              <button type="button" class="choice theme" class:on={v.theme === th.value} onclick={() => void settings.update({ theme: th.value })}>
                <span class="preview {th.value}"><span></span><span></span></span>
                {t(th.key)}
              </button>
            {/each}
          </div>
          <div class="swatches" role="radiogroup" aria-label={t('settings.accent')}>
            {#each ACCENTS as a (a)}
              <button type="button" class="swatch" class:on={v.accent === a} role="radio" aria-checked={v.accent === a} aria-label={t(`accent.${a}`)} title={t(`accent.${a}`)} style:--c={SWATCH[a]} onclick={() => void settings.update({ accent: a })}></button>
            {/each}
          </div>
        {:else if step === 2}
          <h1>{t('setup.check')}</h1>
          <p>{t('setup.checkText')}</p>
          <div class="status card" class:ok={winget?.available} class:bad={winget && !winget.available}>
            {#if !winget}
              <span class="spinner"></span><span>{t('home.checking')}</span>
            {:else if winget.available}
              <Icon name="checkCircle" size={22} /><span>{t('home.wingetReady', { version: winget.version ?? '' })}</span>
            {:else}
              <Icon name="warning" size={22} />
              <span class="grow"><strong>{t('home.wingetMissing')}</strong><small>{t('home.wingetMissingHint')}</small></span>
              <button type="button" class="btn sm" onclick={() => void api.openSystemPage('appInstaller')}>{t('diag.appInstaller')}</button>
            {/if}
          </div>
          {#if catalog.detection}
            <p class="faint">{t('home.installedCount', { count: catalog.detection.installed.length })}</p>
          {/if}
        {:else}
          <div class="icons">
            {#each sample as a, i (a.id)}
              <span style:animation-delay="{i * 60}ms"><AppIcon app={a} size={46} /></span>
            {/each}
          </div>
          <h1>{t('setup.ready')}</h1>
          <p>{t('setup.readyText')}</p>
        {/if}
      </div>
    {/key}

    <footer>
      {#if step > 0}
        <button type="button" class="btn lg plain" onclick={() => step--}>{t('common.back')}</button>
      {:else}
        <button type="button" class="btn lg plain" onclick={finish}>{t('common.skip')}</button>
      {/if}
      <span class="grow"></span>
      {#if step < TOTAL - 1}
        <button type="button" class="btn lg primary" onclick={() => step++}>{t('common.continue')}</button>
      {:else}
        <button type="button" class="btn lg primary" onclick={finish}>{t('setup.start')}</button>
      {/if}
    </footer>
  </div>
</div>

<style>
  .setup {
    position: fixed;
    inset: 0;
    z-index: 900;
    display: grid;
    place-items: center;
    background:
      radial-gradient(80% 60% at 20% 10%, color-mix(in srgb, var(--accent) 22%, transparent), transparent 70%),
      radial-gradient(70% 60% at 90% 90%, color-mix(in srgb, #8b6bff 18%, transparent), transparent 70%),
      var(--bg-window);
  }
  .panel {
    width: min(560px, calc(100vw - 40px));
    min-height: 470px;
    display: flex;
    flex-direction: column;
    padding: 26px 30px 22px;
    border-radius: 18px;
    background: var(--material-thick);
    -webkit-backdrop-filter: var(--blur);
    backdrop-filter: var(--blur);
    box-shadow: var(--shadow-sheet);
  }
  .dots {
    display: flex;
    gap: 6px;
    justify-content: center;
  }
  .dots span {
    width: 7px;
    height: 7px;
    border-radius: 99px;
    background: var(--fill-3);
    transition: width var(--dur-3) var(--ease), background var(--dur-3);
  }
  .dots span.on {
    width: 22px;
    background: var(--accent);
  }
  .dots span.done {
    background: color-mix(in srgb, var(--accent) 50%, transparent);
  }
  .body {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 10px;
    padding: 22px 0 10px;
  }
  .logo {
    filter: drop-shadow(0 6px 14px rgba(40, 20, 120, 0.3));
  }
  h1 {
    margin: 4px 0 0;
    font-family: var(--font-display);
    font-size: 24px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  h2 {
    margin: 14px 0 0;
    font-size: var(--fs);
    font-weight: 600;
    color: var(--text-2);
  }
  p {
    margin: 0;
    max-width: 420px;
    color: var(--text-2);
    line-height: 1.45;
  }
  .choices {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: center;
    margin-top: 8px;
  }
  .choice {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    min-width: 120px;
    padding: 14px 12px 12px;
    border: 0;
    border-radius: 12px;
    background: var(--fill);
    color: var(--text);
    font-size: var(--fs);
    box-shadow: inset 0 0 0 1px var(--sep);
    transition: box-shadow var(--dur-2), background var(--dur-2);
  }
  .choice :global(svg) {
    color: var(--accent);
  }
  .choice:hover {
    background: var(--fill-2);
  }
  .choice.on {
    background: var(--accent-tint);
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .preview {
    display: grid;
    grid-template-columns: 22px 1fr;
    gap: 4px;
    width: 86px;
    height: 54px;
    padding: 5px;
    border-radius: 8px;
    box-shadow: 0 0 0 1px var(--sep);
  }
  .preview span {
    border-radius: 4px;
  }
  .preview.light {
    background: #f4f4f6;
  }
  .preview.light span {
    background: #fff;
  }
  .preview.dark {
    background: #1d1d20;
  }
  .preview.dark span {
    background: #2c2c30;
  }
  .preview.system {
    background: linear-gradient(135deg, #f4f4f6 50%, #1d1d20 50%);
  }
  .preview.system span {
    background: color-mix(in srgb, #888 40%, transparent);
  }
  .preview span:first-child {
    background: var(--accent) !important;
    opacity: 0.85;
  }
  .swatches {
    display: flex;
    gap: 10px;
    margin-top: 14px;
  }
  .swatch {
    width: 22px;
    height: 22px;
    border: 0;
    border-radius: 50%;
    background: var(--c);
    box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.12);
  }
  .swatch.on {
    box-shadow:
      0 0 0 2px var(--bg-window),
      0 0 0 4px var(--c);
  }
  .status {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    margin-top: 10px;
    text-align: left;
  }
  .status.ok :global(svg) {
    color: var(--green, #30a46c);
  }
  .status.bad :global(svg) {
    color: var(--red, #e5484d);
  }
  .status .grow {
    display: grid;
    gap: 2px;
  }
  .status small {
    color: var(--text-2);
  }
  .grow {
    flex: 1;
  }
  .icons {
    display: grid;
    grid-template-columns: repeat(4, auto);
    gap: 12px;
    margin: 6px 0 8px;
  }
  .icons span {
    animation: pop 420ms var(--ease) both;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.6) translateY(8px);
    }
  }
  footer {
    display: flex;
    gap: 8px;
  }
</style>
