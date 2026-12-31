export type AppearanceMode = 'system' | 'light' | 'dark';
export type ResolvedScheme = 'light' | 'dark';
export type SiteLocale = 'zh-CN' | 'en-US';
export type VisitorPlatform = 'macos' | 'windows' | 'linux' | 'android' | 'ios';

const APPEARANCE_KEY = 'mm3a-site-appearance';
const LOCALE_KEY = 'mm3a-site-locale';

function readInitialAppearance(): AppearanceMode {
  if (typeof window === 'undefined') {
    return 'system';
  }
  const attr = document.documentElement.dataset.appearance;
  if (attr === 'light' || attr === 'dark' || attr === 'system') {
    return attr;
  }
  try {
    const saved = window.localStorage.getItem(APPEARANCE_KEY);
    if (saved === 'light' || saved === 'dark' || saved === 'system') {
      return saved;
    }
  } catch {
    // 存储受限时回退默认跟随系统
  }
  return 'system';
}

function readInitialLocale(): SiteLocale {
  if (typeof window === 'undefined') {
    return 'zh-CN';
  }
  if (document.documentElement.lang === 'en-US') {
    return 'en-US';
  }
  try {
    const saved = window.localStorage.getItem(LOCALE_KEY);
    if (saved === 'en-US' || saved === 'zh-CN') {
      return saved;
    }
  } catch {
    // 存储受限时回退浏览器语言
  }
  if (navigator.language && !navigator.language.toLowerCase().startsWith('zh')) {
    return 'en-US';
  }
  return 'zh-CN';
}

function readSystemDark(): boolean {
  if (typeof window === 'undefined' || !window.matchMedia) {
    return false;
  }
  return window.matchMedia('(prefers-color-scheme: dark)').matches;
}

export function detectVisitorPlatform(): VisitorPlatform {
  if (typeof navigator === 'undefined') {
    return 'macos';
  }
  const ua = navigator.userAgent.toLowerCase();
  const uaDataPlatform = (
    navigator as Navigator & { userAgentData?: { platform?: string } }
  ).userAgentData?.platform?.toLowerCase();
  const hint = uaDataPlatform || '';

  if (ua.includes('android') || hint.includes('android')) {
    return 'android';
  }
  if (
    ua.includes('iphone') ||
    ua.includes('ipad') ||
    ua.includes('ipod') ||
    hint.includes('ios') ||
    ((hint.includes('mac') || ua.includes('macintosh')) && navigator.maxTouchPoints > 1)
  ) {
    return 'ios';
  }
  if (hint.includes('win') || ua.includes('windows')) {
    return 'windows';
  }
  if (hint.includes('linux') || ua.includes('linux') || ua.includes('x11')) {
    return 'linux';
  }
  return 'macos';
}

class SiteState {
  appearance = $state<AppearanceMode>(readInitialAppearance());
  systemDark = $state<boolean>(readSystemDark());
  locale = $state<SiteLocale>(readInitialLocale());
  visitorPlatform = $state<VisitorPlatform>(detectVisitorPlatform());

  resolvedScheme = $derived<ResolvedScheme>(
    this.appearance === 'system' ? (this.systemDark ? 'dark' : 'light') : this.appearance,
  );

  constructor() {
    if (typeof window !== 'undefined' && window.matchMedia) {
      const mql = window.matchMedia('(prefers-color-scheme: dark)');
      const onChange = (event: MediaQueryListEvent) => {
        this.systemDark = event.matches;
        this.syncDocumentAppearance();
      };
      mql.addEventListener('change', onChange);
      this.syncDocumentAppearance();
      this.syncDocumentLocale();
    }
  }

  setAppearance(mode: AppearanceMode) {
    this.appearance = mode;
    this.syncDocumentAppearance();
    try {
      window.localStorage.setItem(APPEARANCE_KEY, mode);
    } catch {
      // 忽略受限存储
    }
  }

  setLocale(next: SiteLocale) {
    this.locale = next;
    this.syncDocumentLocale();
    try {
      window.localStorage.setItem(LOCALE_KEY, next);
    } catch {
      // 忽略受限存储
    }
  }

  toggleLocale() {
    this.setLocale(this.locale === 'zh-CN' ? 'en-US' : 'zh-CN');
  }

  private syncDocumentAppearance() {
    if (typeof document === 'undefined') {
      return;
    }
    const root = document.documentElement;
    root.dataset.appearance = this.appearance;
    root.dataset.scheme = this.resolvedScheme;
  }

  private syncDocumentLocale() {
    if (typeof document === 'undefined') {
      return;
    }
    document.documentElement.lang = this.locale;
    document.title =
      this.locale === 'zh-CN'
        ? 'MM3A Studio — 为 MOONDROP MM3A 打造的跨平台声学监听工作台'
        : 'MM3A Studio — Cross-Platform Acoustic Studio for MOONDROP MM3A';
  }
}

export const siteState = new SiteState();
