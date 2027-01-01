export type AppearanceMode = 'system' | 'light' | 'dark';
export type ResolvedScheme = 'light' | 'dark';
export type SiteLocale = 'zh-CN' | 'en-US';
export type VisitorPlatform = 'macos' | 'windows' | 'linux' | 'android' | 'ios';
export type VisitorArch = 'arm64' | 'x64';

interface NavigatorUAData {
  platform?: string;
  getHighEntropyValues?: (hints: string[]) => Promise<{ architecture?: string }>;
}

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

function getNavigatorUAData(): NavigatorUAData | undefined {
  if (typeof navigator === 'undefined') {
    return undefined;
  }
  return (navigator as Navigator & { userAgentData?: NavigatorUAData }).userAgentData;
}

export function detectVisitorPlatform(): VisitorPlatform {
  if (typeof navigator === 'undefined') {
    return 'macos';
  }
  const ua = navigator.userAgent.toLowerCase();
  const hint = getNavigatorUAData()?.platform?.toLowerCase() || '';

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

export function detectVisitorArchFromHints(
  platform: VisitorPlatform,
  userAgent: string,
  highEntropyArch?: string,
): VisitorArch {
  const archHint = highEntropyArch?.trim().toLowerCase() ?? '';
  if (archHint.includes('arm') || archHint.includes('aarch64')) {
    return 'arm64';
  }
  if (archHint.includes('x86') || archHint.includes('amd64') || archHint.includes('x64')) {
    return 'x64';
  }

  if (platform === 'macos' || platform === 'ios' || platform === 'android') {
    return 'arm64';
  }

  const ua = userAgent.toLowerCase();
  if (/(?:^|[^a-z0-9])(aarch64|arm64|armv8)(?:[^a-z0-9]|$)/.test(ua)) {
    return 'arm64';
  }
  return 'x64';
}

export function detectVisitorArch(platform?: VisitorPlatform): VisitorArch {
  const resolvedPlatform = platform ?? detectVisitorPlatform();
  const ua = typeof navigator === 'undefined' ? '' : navigator.userAgent;
  return detectVisitorArchFromHints(resolvedPlatform, ua);
}

const initialPlatform = detectVisitorPlatform();

class SiteState {
  appearance = $state<AppearanceMode>(readInitialAppearance());
  systemDark = $state<boolean>(readSystemDark());
  locale = $state<SiteLocale>(readInitialLocale());
  visitorPlatform = $state<VisitorPlatform>(initialPlatform);
  visitorArch = $state<VisitorArch>(detectVisitorArch(initialPlatform));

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
      void this.refineVisitorArch();
    }
  }

  private async refineVisitorArch() {
    const uaData = getNavigatorUAData();
    if (!uaData?.getHighEntropyValues) {
      return;
    }
    try {
      const values = await uaData.getHighEntropyValues(['architecture']);
      if (values?.architecture) {
        const ua = typeof navigator === 'undefined' ? '' : navigator.userAgent;
        this.visitorArch = detectVisitorArchFromHints(
          this.visitorPlatform,
          ua,
          values.architecture,
        );
      }
    } catch {
      // 浏览器拒绝或不支持高熵提示时保留同步探测结果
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
    const root = document.documentElement;
    root.lang = this.locale;
    const isComparePage = root.dataset.page === 'compare';
    if (isComparePage) {
      document.title =
        this.locale === 'zh-CN'
          ? '完整功能与固件升级对照表 — MM3A Studio (水月雨 MOONDROP MM3A)'
          : 'Full Feature & Firmware Comparison — MM3A Studio (MOONDROP MM3A)';
    } else {
      document.title =
        this.locale === 'zh-CN'
          ? 'MM3A Studio — 水月雨 MOONDROP MM3A 跨平台监听控制软件与 18 段 PEQ 调音工作台'
          : 'MM3A Studio — Cross-Platform Control & 18-Band PEQ Studio for MOONDROP MM3A';
    }
    const descEl = document.querySelector('meta[name="description"]');
    if (descEl) {
      if (isComparePage) {
        descEl.setAttribute(
          'content',
          this.locale === 'zh-CN'
            ? '水月雨 MOONDROP MM3A (MD-SP-007) 完整功能对照表：一眼看懂原厂 App、免刷机直接用、轻量防爆音版（v2-lite）、全能旗舰版（v2-full）与进阶调试版（v2-debug）在全 5 端支持、18 段 PEQ、防爆音切源、0.05 dB 声道平衡、社区无损试听、只读 AI 与纯蓝牙无线安全升级上的全部区别。'
            : 'Complete feature and firmware comparison for MOONDROP MM3A (MD-SP-007): compare the Official App, Zero-Flash Studio, v2-lite, v2-full, and Advanced Debug across all 5 platforms, 18-band PEQ, pop-free switching, 0.05 dB balance, lossless community auditioning, read-only AI, and safe wireless Bluetooth updates.',
        );
      } else {
        descEl.setAttribute(
          'content',
          this.locale === 'zh-CN'
            ? 'MM3A Studio 是面向水月雨 MOONDROP MM3A (MD-SP-007) 桌面监听音箱的开源免费跨平台控制软件，覆盖 macOS、Windows、Linux（含 ARM64 / Pacman / AUR 双通道）、Android、iOS 与命令行，提供稳定版与预览版双通道更新。免刷机开箱可用，并支持纯蓝牙无线安全升级解锁 18 段硬件 PEQ、一键 AutoEQ、0.05 dB 左右声道平衡与切源防爆音。'
            : 'MM3A Studio is a free, open-source cross-platform control studio for MOONDROP MM3A (MD-SP-007) desktop monitors across macOS, Windows, Linux (including ARM64, Pacman, and dual AUR packages), Android, iOS, and CLI, with isolated stable and preview channels. Works zero-flash out of the box, with safe wireless Bluetooth updates to unlock 18-band hardware PEQ, one-click AutoEQ, 0.05 dB L/R balance, and pop-free switching.',
        );
      }
    }
  }
}

export const siteState = new SiteState();
