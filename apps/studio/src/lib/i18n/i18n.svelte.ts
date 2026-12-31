import { readBootHint, writeBootHint } from '../boot-hint';
import { enUS } from './locales/en-US';
import { zhCN } from './locales/zh-CN';
import { DEFAULT_LOCALE, type Messages, type StudioLocale } from './types';

export type StudioWindowKind = 'main' | 'popover' | 'mascot';

const LOCALE_MESSAGES: Record<StudioLocale, Messages> = {
  'zh-CN': zhCN,
  'en-US': enUS,
};

export function getMessagesForLocale(locale: StudioLocale): Messages {
  return LOCALE_MESSAGES[locale];
}

export class I18nStore {
  locale = $state<StudioLocale>(DEFAULT_LOCALE);
  m = $derived<Messages>(LOCALE_MESSAGES[this.locale]);

  private windowKind: StudioWindowKind = 'main';
  private lastWrittenBootLocale: StudioLocale | null = null;
  private localeChangeHandler?: (next: StudioLocale) => void;
  private readonly defaultNumberFormatters = new Map<StudioLocale, Intl.NumberFormat>();

  setLocaleChangeHandler(handler: ((next: StudioLocale) => void) | undefined): void {
    this.localeChangeHandler = handler;
  }

  hasStoredLocale(): boolean {
    return readBootHint() !== null;
  }

  hydrateFromStorage(windowKind: StudioWindowKind = 'main'): void {
    this.windowKind = windowKind;
    const hint = readBootHint();
    if (hint) {
      this.locale = hint.locale;
      this.lastWrittenBootLocale = hint.locale;
    }
    this.applyDocumentLocale(windowKind);
  }

  /** 仅同步本地内存、冷启防闪烁提示与文档属性，不主动回写宿主（供宿主事件同步调用）。 */
  applyLocale(next: StudioLocale, windowKind?: StudioWindowKind): void {
    if (windowKind) {
      this.windowKind = windowKind;
    }
    if (this.locale !== next) {
      this.locale = next;
    }
    if (this.lastWrittenBootLocale !== next) {
      this.lastWrittenBootLocale = next;
      writeBootHint({ locale: next });
    }
    this.applyDocumentLocale(this.windowKind);
  }

  /** 用户显式切换语言：立即更新本地状态并通知上层持久化至桌面宿主与双窗广播。 */
  setLocale(next: StudioLocale): void {
    this.applyLocale(next);
    this.localeChangeHandler?.(next);
  }

  toggleLocale(): void {
    const next: StudioLocale = this.locale === 'zh-CN' ? 'en-US' : 'zh-CN';
    this.setLocale(next);
  }

  nextLocale(): StudioLocale {
    return this.locale === 'zh-CN' ? 'en-US' : 'zh-CN';
  }

  formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
    return this.formatNumberForLocale(this.locale, value, options);
  }

  formatNumberForLocale(
    locale: StudioLocale,
    value: number,
    options?: Intl.NumberFormatOptions,
  ): string {
    if (!options) {
      let formatter = this.defaultNumberFormatters.get(locale);
      if (!formatter) {
        formatter = new Intl.NumberFormat(locale);
        this.defaultNumberFormatters.set(locale, formatter);
      }
      return formatter.format(value);
    }
    return new Intl.NumberFormat(locale, options).format(value);
  }

  applyDocumentLocale(windowKind: StudioWindowKind = this.windowKind): void {
    this.windowKind = windowKind;
    if (typeof document === 'undefined') return;
    if (document.documentElement.lang !== this.locale) {
      document.documentElement.lang = this.locale;
    }
    const messages = LOCALE_MESSAGES[this.locale];
    const nextTitle =
      windowKind === 'popover'
        ? messages.common.popoverWindowTitle
        : windowKind === 'mascot'
          ? messages.common.mascotWindowTitle
          : messages.common.mainWindowTitle;
    if (document.title !== nextTitle) {
      document.title = nextTitle;
    }
  }
}

export const i18nStore = new I18nStore();
