import es from './es';
import en from './en';
import { translate, type MessageKey, type Params } from './translate';
import * as F from '../util/format';
import type { Language, Localized } from '../api/types';

export type { MessageKey, Params };
export type Locale = 'es' | 'en';

export const packs = { es, en } as const;
export const LOCALES = Object.keys(packs) as Locale[];

export const NATIVE_NAMES: Record<Locale, string> = { es: 'Español', en: 'English' };

export function isLocale(v: string): v is Locale {
  return (LOCALES as string[]).includes(v);
}

/** Maps a BCP-47 tag to one of our locales: es-*, ca, gl, eu → es; anything else → en. */
export function resolveLocale(tag: string | undefined | null): Locale {
  const base = (tag ?? '').toLowerCase().split(/[-_]/)[0];
  if (['es', 'ca', 'gl', 'eu', 'an', 'ast', 'oc'].includes(base)) return 'es';
  return 'en';
}

function browserLocale(): Locale {
  const langs = typeof navigator !== 'undefined' ? (navigator.languages ?? [navigator.language]) : [];
  return resolveLocale(langs[0]);
}

class I18n {
  locale = $state<Locale>('es');
  /** The system language, resolved to one of ours. */
  system = $state<Locale>(browserLocale());

  setLanguage(lang: Language) {
    this.locale = lang === 'system' ? this.system : isLocale(lang) ? lang : this.system;
    if (typeof document !== 'undefined') document.documentElement.lang = this.locale;
  }

  t = (key: MessageKey, params?: Params): string =>
    translate(packs[this.locale], packs.es, key, params, (n) => F.formatNumber(n, this.locale));

  /** Catalog text in the current language (Spanish if missing). */
  l = (text: Localized | undefined | null): string => (text ? (text[this.locale] ?? text.es) : '');

  num = (n: number, d = 0) => F.formatNumber(n, this.locale, d);
  size = (b: number | null | undefined) => F.formatSize(b, this.locale);
  date = (ms: number | null | undefined) =>
    F.formatDate(ms == null ? ms : Math.floor(ms / 1000), this.locale, { today: this.t('common.today'), yesterday: this.t('common.yesterday') });
}

export const i18n = new I18n();
export const t = i18n.t;
export const l = i18n.l;
