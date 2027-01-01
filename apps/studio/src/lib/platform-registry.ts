import type {
  DeviceCapabilities,
  NavSection,
  PlatformCapabilities,
  PlatformFormFactor,
} from './types';

export type { PlatformCapabilities, PlatformFormFactor };

export type KnownPlatformOs = 'macos' | 'windows' | 'linux' | 'android' | 'ios';

/**
 * 全 5 端平台能力契约（直接复用 `types.ts` 原生 13 字段 `PlatformCapabilities` 单一真值模型）。
 * 上层导航、设置卡片裁剪与外壳路由必须显式消费能力位，禁止散落 `os === ...` 或 `!isMobile` 补丁判断。
 */
export type ExtendedPlatformCapabilities = PlatformCapabilities;

export type PartialPlatformCapabilitiesInput = Partial<PlatformCapabilities>;

/** 全 5 端权威平台能力真值矩阵（macOS / Windows / Linux / Android / iOS）。 */
export const PLATFORM_CAPABILITY_MATRIX: Readonly<
  Record<KnownPlatformOs, ExtendedPlatformCapabilities>
> = {
  macos: {
    os: 'macos',
    formFactor: 'desktop',
    isMobile: false,
    supportsUsbHid: true,
    supportsBle: true,
    supportsTray: true,
    supportsDesktopMascot: true,
    supportsGlobalShortcuts: true,
    supportsDaemonCli: true,
    supportsNativeGlass: true,
    supportsAmbientParticles: true,
    supportsDebugWorkbench: true,
    supportsOfflineFirmwareBuild: true,
  },
  windows: {
    os: 'windows',
    formFactor: 'desktop',
    isMobile: false,
    supportsUsbHid: true,
    supportsBle: true,
    supportsTray: true,
    supportsDesktopMascot: true,
    supportsGlobalShortcuts: true,
    supportsDaemonCli: true,
    supportsNativeGlass: false,
    supportsAmbientParticles: true,
    supportsDebugWorkbench: true,
    supportsOfflineFirmwareBuild: true,
  },
  linux: {
    os: 'linux',
    formFactor: 'desktop',
    isMobile: false,
    supportsUsbHid: true,
    supportsBle: true,
    supportsTray: true,
    supportsDesktopMascot: true,
    supportsGlobalShortcuts: true,
    supportsDaemonCli: true,
    supportsNativeGlass: false,
    supportsAmbientParticles: true,
    supportsDebugWorkbench: true,
    supportsOfflineFirmwareBuild: true,
  },
  android: {
    os: 'android',
    formFactor: 'mobile',
    isMobile: true,
    // Android 原生 UsbManager HID JNI 驱动尚未接线，如实上报 false 避免能力虚报。
    supportsUsbHid: false,
    supportsBle: true,
    supportsTray: false,
    supportsDesktopMascot: false,
    supportsGlobalShortcuts: false,
    supportsDaemonCli: false,
    supportsNativeGlass: false,
    supportsAmbientParticles: false,
    supportsDebugWorkbench: false,
    supportsOfflineFirmwareBuild: false,
  },
  ios: {
    os: 'ios',
    formFactor: 'mobile',
    isMobile: true,
    supportsUsbHid: false,
    supportsBle: true,
    supportsTray: false,
    supportsDesktopMascot: false,
    supportsGlobalShortcuts: false,
    supportsDaemonCli: false,
    supportsNativeGlass: false,
    supportsAmbientParticles: false,
    supportsDebugWorkbench: false,
    supportsOfflineFirmwareBuild: false,
  },
} as const;

export const KNOWN_PLATFORM_OS_LIST: readonly KnownPlatformOs[] = [
  'macos',
  'windows',
  'linux',
  'android',
  'ios',
] as const;

function normalizePlatformOs(rawOs: string | undefined): {
  canonical: KnownPlatformOs | null;
  normalized: string;
} {
  const trimmed = (rawOs ?? '').trim().toLowerCase();
  if (trimmed === 'macos' || trimmed === 'darwin') {
    return { canonical: 'macos', normalized: 'macos' };
  }
  if (trimmed === 'windows' || trimmed === 'win32') {
    return { canonical: 'windows', normalized: 'windows' };
  }
  if (trimmed === 'linux') {
    return { canonical: 'linux', normalized: 'linux' };
  }
  if (trimmed === 'android') {
    return { canonical: 'android', normalized: 'android' };
  }
  if (trimmed === 'ios') {
    return { canonical: 'ios', normalized: 'ios' };
  }
  return { canonical: null, normalized: trimmed || 'macos' };
}

function isPlatformFormFactor(value: unknown): value is PlatformFormFactor {
  return value === 'desktop' || value === 'mobile';
}

/**
 * 将宿主下发的 6 字段或 13 字段平台能力对象解析为完整的 13 字段契约。
 * 保证 `isMobile === (formFactor === 'mobile')`，并在移动端未显式声明桌面能力时默认裁剪。
 */
export function resolveExtendedPlatformCapabilities(
  raw?: PartialPlatformCapabilitiesInput | null,
): ExtendedPlatformCapabilities {
  const { canonical, normalized } = normalizePlatformOs(raw?.os);
  const osBase: ExtendedPlatformCapabilities | null = canonical
    ? PLATFORM_CAPABILITY_MATRIX[canonical]
    : null;

  const formFactor: PlatformFormFactor = isPlatformFormFactor(raw?.formFactor)
    ? raw.formFactor
    : typeof raw?.isMobile === 'boolean'
      ? raw.isMobile
        ? 'mobile'
        : 'desktop'
      : (osBase?.formFactor ?? 'desktop');

  const isMobile = formFactor === 'mobile';

  // 若显式覆盖形态与默认 OS 形态不同（如预览切移动态），以对应形态安全基线补全未传字段
  const fallbackBase: ExtendedPlatformCapabilities =
    osBase && osBase.formFactor === formFactor
      ? osBase
      : isMobile
        ? PLATFORM_CAPABILITY_MATRIX.ios
        : (osBase ?? PLATFORM_CAPABILITY_MATRIX.macos);

  return {
    os: normalized,
    formFactor,
    isMobile,
    supportsUsbHid:
      typeof raw?.supportsUsbHid === 'boolean' ? raw.supportsUsbHid : fallbackBase.supportsUsbHid,
    supportsBle: typeof raw?.supportsBle === 'boolean' ? raw.supportsBle : fallbackBase.supportsBle,
    supportsTray:
      typeof raw?.supportsTray === 'boolean' ? raw.supportsTray : fallbackBase.supportsTray,
    supportsDesktopMascot:
      typeof raw?.supportsDesktopMascot === 'boolean'
        ? raw.supportsDesktopMascot
        : fallbackBase.supportsDesktopMascot,
    supportsGlobalShortcuts:
      typeof raw?.supportsGlobalShortcuts === 'boolean'
        ? raw.supportsGlobalShortcuts
        : fallbackBase.supportsGlobalShortcuts,
    supportsDaemonCli:
      typeof raw?.supportsDaemonCli === 'boolean'
        ? raw.supportsDaemonCli
        : fallbackBase.supportsDaemonCli,
    supportsNativeGlass:
      typeof raw?.supportsNativeGlass === 'boolean'
        ? raw.supportsNativeGlass
        : fallbackBase.supportsNativeGlass,
    supportsAmbientParticles:
      typeof raw?.supportsAmbientParticles === 'boolean'
        ? raw.supportsAmbientParticles
        : fallbackBase.supportsAmbientParticles,
    supportsDebugWorkbench:
      typeof raw?.supportsDebugWorkbench === 'boolean'
        ? raw.supportsDebugWorkbench
        : fallbackBase.supportsDebugWorkbench,
    supportsOfflineFirmwareBuild:
      typeof raw?.supportsOfflineFirmwareBuild === 'boolean'
        ? raw.supportsOfflineFirmwareBuild
        : fallbackBase.supportsOfflineFirmwareBuild,
  };
}

export interface CapabilityContext {
  platform: ExtendedPlatformCapabilities;
  device?: DeviceCapabilities;
  connected?: boolean;
  mascotDesktopSupported?: boolean;
  linuxUsbSupported?: boolean;
}

export type NavIconKey =
  'radio' | 'sliders' | 'lightbulb' | 'cpu' | 'keyboard' | 'settings' | 'terminal';

export type MobileTabId = 'console' | 'eq_community' | 'device_hub' | 'settings';

export type MobileDeviceHubSubpage = 'light_sleep' | 'firmware';

export interface DesktopNavEntryDescriptor {
  readonly id: NavSection;
  readonly iconKey: NavIconKey;
  readonly order: number;
  readonly mobileTab: MobileTabId | null;
  readonly requires: (ctx: CapabilityContext) => boolean;
}

export interface MobileTabDescriptor {
  readonly id: MobileTabId;
  readonly iconKey: 'radio' | 'sliders' | 'cpu' | 'settings';
  readonly order: number;
  readonly sections: readonly NavSection[];
  readonly defaultSection: NavSection;
  readonly requires: (ctx: CapabilityContext) => boolean;
}

/** 桌面端声明式导航注册表（按能力位自动隐藏移动端不支持的联动与调试入口）。 */
export const DESKTOP_NAV_REGISTRY: readonly DesktopNavEntryDescriptor[] = [
  {
    id: 'console',
    iconKey: 'radio',
    order: 1,
    mobileTab: 'console',
    requires: () => true,
  },
  {
    id: 'eq_community',
    iconKey: 'sliders',
    order: 2,
    mobileTab: 'eq_community',
    requires: () => true,
  },
  {
    id: 'light_sleep',
    iconKey: 'lightbulb',
    order: 3,
    mobileTab: 'device_hub',
    requires: () => true,
  },
  {
    id: 'firmware',
    iconKey: 'cpu',
    order: 4,
    mobileTab: 'device_hub',
    requires: () => true,
  },
  {
    id: 'automation',
    iconKey: 'keyboard',
    order: 5,
    mobileTab: null,
    requires: (ctx) => ctx.platform.supportsGlobalShortcuts,
  },
  {
    id: 'settings',
    iconKey: 'settings',
    order: 6,
    mobileTab: 'settings',
    requires: () => true,
  },
  {
    id: 'debug',
    iconKey: 'terminal',
    order: 7,
    mobileTab: null,
    requires: (ctx) => ctx.platform.supportsDebugWorkbench,
  },
] as const;

/** 移动端严格 4 个一级 Tab 声明式注册表（`device_hub` 聚合灯光休眠与固件升级子页）。 */
export const MOBILE_TAB_REGISTRY: readonly MobileTabDescriptor[] = [
  {
    id: 'console',
    iconKey: 'radio',
    order: 1,
    sections: ['console'],
    defaultSection: 'console',
    requires: () => true,
  },
  {
    id: 'eq_community',
    iconKey: 'sliders',
    order: 2,
    sections: ['eq_community'],
    defaultSection: 'eq_community',
    requires: () => true,
  },
  {
    id: 'device_hub',
    iconKey: 'cpu',
    order: 3,
    sections: ['light_sleep', 'firmware'],
    defaultSection: 'light_sleep',
    requires: () => true,
  },
  {
    id: 'settings',
    iconKey: 'settings',
    order: 4,
    sections: ['settings'],
    defaultSection: 'settings',
    requires: () => true,
  },
] as const;

export type SettingsCardId =
  | 'themes'
  | 'glass_surface'
  | 'ambient_effects'
  | 'linux_usb_auth'
  | 'notifications'
  | 'language'
  | 'community_region'
  | 'window_and_tray'
  | 'desktop_mascot'
  | 'ai_hub'
  | 'storage_backup'
  | 'app_update';

export interface SettingsCardDescriptor {
  readonly id: SettingsCardId;
  readonly order: number;
  readonly requires: (ctx: CapabilityContext) => boolean;
}

/**
 * 设置页声明式卡片注册表。
 * 移动端自动裁剪 `ambient_effects`、`linux_usb_auth`、`window_and_tray`、`desktop_mascot` 四张纯桌面卡片。
 */
export const SETTINGS_CARD_REGISTRY: readonly SettingsCardDescriptor[] = [
  { id: 'themes', order: 1, requires: () => true },
  { id: 'glass_surface', order: 2, requires: () => true },
  {
    id: 'ambient_effects',
    order: 3,
    requires: (ctx) => ctx.platform.supportsAmbientParticles,
  },
  {
    id: 'linux_usb_auth',
    order: 4,
    requires: (ctx) =>
      ctx.platform.os === 'linux' && !ctx.platform.isMobile && ctx.linuxUsbSupported !== false,
  },
  { id: 'notifications', order: 5, requires: () => true },
  { id: 'language', order: 6, requires: () => true },
  { id: 'community_region', order: 7, requires: () => true },
  {
    id: 'window_and_tray',
    order: 8,
    requires: (ctx) => ctx.platform.supportsTray,
  },
  {
    id: 'desktop_mascot',
    order: 9,
    requires: (ctx) => ctx.platform.supportsDesktopMascot && ctx.mascotDesktopSupported !== false,
  },
  { id: 'ai_hub', order: 10, requires: () => true },
  { id: 'storage_backup', order: 11, requires: () => true },
  { id: 'app_update', order: 12, requires: () => true },
] as const;

export function resolveDesktopNav(ctx: CapabilityContext): DesktopNavEntryDescriptor[] {
  return DESKTOP_NAV_REGISTRY.filter((entry) => entry.requires(ctx)).sort(
    (a, b) => a.order - b.order,
  );
}

export function resolveMobileTabs(ctx: CapabilityContext): MobileTabDescriptor[] {
  return MOBILE_TAB_REGISTRY.filter((tab) => tab.requires(ctx)).sort((a, b) => a.order - b.order);
}

export function resolveSettingsCards(ctx: CapabilityContext): SettingsCardDescriptor[] {
  return SETTINGS_CARD_REGISTRY.filter((card) => card.requires(ctx)).sort(
    (a, b) => a.order - b.order,
  );
}

export function mapNavSectionToMobileTab(section: NavSection): MobileTabId {
  switch (section) {
    case 'eq_community':
      return 'eq_community';
    case 'light_sleep':
    case 'firmware':
      return 'device_hub';
    case 'settings':
      return 'settings';
    default:
      return 'console';
  }
}

export function mapMobileTabToNavSection(
  tab: MobileTabId,
  deviceHubSubpage: MobileDeviceHubSubpage = 'light_sleep',
): NavSection {
  switch (tab) {
    case 'eq_community':
      return 'eq_community';
    case 'device_hub':
      return deviceHubSubpage;
    case 'settings':
      return 'settings';
    default:
      return 'console';
  }
}

export type PreviewPlatformPreset = 'ios_mobile' | 'android_mobile' | 'tablet';

/**
 * 解析非生产/预览环境 URL 查询参数（`?mm3a_platform=ios_mobile|android_mobile|tablet`），
 * 用于自动化移动视口几何验收与人工跨形态联调；原生生产构建严禁调用。
 */
export function parsePreviewPlatformQuery(search?: string): ExtendedPlatformCapabilities | null {
  const raw =
    search !== undefined ? search : typeof window !== 'undefined' ? window.location.search : '';
  if (!raw) return null;
  const params = new URLSearchParams(raw);
  const token = (params.get('mm3a_platform') ?? params.get('platform') ?? '').trim().toLowerCase();
  if (!token) return null;

  if (token === 'ios_mobile' || token === 'ios-mobile' || token === 'ios') {
    return { ...PLATFORM_CAPABILITY_MATRIX.ios };
  }
  if (token === 'android_mobile' || token === 'android-mobile' || token === 'android') {
    return { ...PLATFORM_CAPABILITY_MATRIX.android };
  }
  if (token === 'tablet') {
    return { ...PLATFORM_CAPABILITY_MATRIX.ios };
  }
  if (token === 'macos' || token === 'windows' || token === 'linux') {
    return { ...PLATFORM_CAPABILITY_MATRIX[token] };
  }
  return null;
}
