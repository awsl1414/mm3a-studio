import { enUS } from './locales/en-US';
import { zhCN } from './locales/zh-CN';
import { DEFAULT_LOCALE, isStudioLocale, type Messages, type StudioLocale } from './types';

export const LOCALE_STORAGE_KEY = 'mm3a-studio:locale';

export type StudioWindowKind = 'main' | 'popover' | 'mascot';

const LOCALE_MESSAGES: Record<StudioLocale, Messages> = {
  'zh-CN': zhCN,
  'en-US': enUS,
};

function readStoredLocale(): StudioLocale | null {
  if (typeof window === 'undefined') return null;
  try {
    const raw = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    return isStudioLocale(raw) ? raw : null;
  } catch {
    return null;
  }
}

function writeStoredLocale(locale: StudioLocale): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  } catch {
    // 忽略受限环境 localStorage 异常，由宿主持久化兜底。
  }
}

export class I18nStore {
  locale = $state<StudioLocale>(DEFAULT_LOCALE);
  m = $derived<Messages>(LOCALE_MESSAGES[this.locale]);

  private windowKind: StudioWindowKind = 'main';
  private localeChangeHandler?: (next: StudioLocale) => void;

  setLocaleChangeHandler(handler: ((next: StudioLocale) => void) | undefined): void {
    this.localeChangeHandler = handler;
  }

  hasStoredLocale(): boolean {
    return readStoredLocale() !== null;
  }

  hydrateFromStorage(windowKind: StudioWindowKind = 'main'): void {
    this.windowKind = windowKind;
    const stored = readStoredLocale();
    if (stored) {
      this.locale = stored;
    }
    this.applyDocumentLocale(windowKind);
  }

  /** 仅同步本地内存、缓存与文档属性，不主动回写宿主（供宿主事件同步调用）。 */
  applyLocale(next: StudioLocale, windowKind?: StudioWindowKind): void {
    if (windowKind) {
      this.windowKind = windowKind;
    }
    this.locale = next;
    writeStoredLocale(next);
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
    return new Intl.NumberFormat(this.locale, options).format(value);
  }

  applyDocumentLocale(windowKind: StudioWindowKind = this.windowKind): void {
    this.windowKind = windowKind;
    if (typeof document === 'undefined') return;
    document.documentElement.lang = this.locale;
    const messages = LOCALE_MESSAGES[this.locale];
    document.title =
      windowKind === 'popover'
        ? messages.common.popoverWindowTitle
        : windowKind === 'mascot'
          ? messages.common.mascotWindowTitle
          : messages.common.mainWindowTitle;
  }
}

export const i18nStore = new I18nStore();
