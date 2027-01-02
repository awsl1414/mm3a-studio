import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { MOBILE_TAB_REGISTRY, type MobileTabId } from './platform-registry';
import { inferInitialPlatformOs, isTauriRuntime } from './transport';

export const IOS_NATIVE_TAB_SELECTED_EVENT = 'studio://ios-native-tab-selected';
export const IOS_NATIVE_TAB_LOCKED_ATTEMPT_EVENT = 'studio://ios-native-tab-locked-attempt';

const VALID_MOBILE_TAB_IDS = new Set<string>(MOBILE_TAB_REGISTRY.map((tab) => tab.id));

export type NativeIosUserInterfaceStyle = 'unspecified' | 'light' | 'dark';

export interface NativeIosTabBarCapabilities {
  available: boolean;
  active: boolean;
  osMajorVersion: number;
  heightPt: number;
  backend: string;
}

export interface NativeIosTabItem {
  id: MobileTabId;
  title: string;
  sfSymbol: string;
}

export interface NativeIosTabBarConfigureRequest {
  items: NativeIosTabItem[];
  activeTab: MobileTabId;
  userInterfaceStyle: NativeIosUserInterfaceStyle;
  tintHex: string | null;
  locked: boolean;
  hidden: boolean;
}

export interface NativeIosTabBarAppearanceRequest {
  userInterfaceStyle: NativeIosUserInterfaceStyle;
  tintHex: string | null;
}

export interface NativeIosTabBarBridge {
  isNativeIosRuntime(platformOs?: string): boolean;
  getCapabilities(): Promise<NativeIosTabBarCapabilities>;
  configure(req: NativeIosTabBarConfigureRequest): Promise<NativeIosTabBarCapabilities>;
  setActiveTab(tabId: MobileTabId): Promise<void>;
  updateTabs(items: readonly NativeIosTabItem[]): Promise<void>;
  setAppearance(req: NativeIosTabBarAppearanceRequest): Promise<void>;
  setLocked(locked: boolean): Promise<void>;
  setHidden(hidden: boolean, animated: boolean): Promise<void>;
  listenTabSelected(handler: (tabId: MobileTabId) => void): Promise<UnlistenFn>;
  listenLockedAttempt(handler: (attemptedTabId?: MobileTabId) => void): Promise<UnlistenFn>;
}

export type NativeIosTabBarUnlistenFn = UnlistenFn;

export function isMobileTabId(value: unknown): value is MobileTabId {
  return typeof value === 'string' && VALID_MOBILE_TAB_IDS.has(value);
}

function detectIosFromNavigator(): boolean {
  if (typeof navigator === 'undefined') return false;
  const nav = navigator as {
    userAgent?: string;
    userAgentData?: { platform?: string };
    maxTouchPoints?: number;
  };
  const hint = (nav.userAgentData?.platform ?? '').trim().toLowerCase();
  if (hint === 'ios' || hint === 'iphone' || hint === 'ipad') return true;
  const ua = nav.userAgent ?? '';
  if (/\b(?:iPhone|iPad|iPod)\b/i.test(ua)) return true;
  return /\bMacintosh\b/i.test(ua) && (nav.maxTouchPoints ?? 0) > 1;
}

/**
 * 原生 iOS 液态玻璃底栏（`UITabBarController`）的唯一 Tauri IPC 网关，
 * 确保 `@tauri-apps/api/*` 严格收口在 `lib/transport*.ts` 白名单边界内。
 */
export function createTauriNativeIosTabBarBridge(): NativeIosTabBarBridge {
  return {
    isNativeIosRuntime(platformOs?: string): boolean {
      if (!isTauriRuntime()) return false;
      if (platformOs !== undefined) {
        return platformOs.trim().toLowerCase() === 'ios';
      }
      const inferred = inferInitialPlatformOs();
      if (inferred !== 'unknown') return false;
      return detectIosFromNavigator();
    },
    getCapabilities(): Promise<NativeIosTabBarCapabilities> {
      return invoke<NativeIosTabBarCapabilities>('get_ios_native_tabbar_capabilities');
    },
    configure(req: NativeIosTabBarConfigureRequest): Promise<NativeIosTabBarCapabilities> {
      return invoke<NativeIosTabBarCapabilities>('configure_ios_native_tabbar', { req });
    },
    setActiveTab(tabId: MobileTabId): Promise<void> {
      return invoke<void>('set_ios_native_tabbar_active_tab', { tabId });
    },
    updateTabs(items: readonly NativeIosTabItem[]): Promise<void> {
      return invoke<void>('update_ios_native_tabbar_tabs', { items });
    },
    setAppearance(req: NativeIosTabBarAppearanceRequest): Promise<void> {
      return invoke<void>('set_ios_native_tabbar_appearance', { req });
    },
    setLocked(locked: boolean): Promise<void> {
      return invoke<void>('set_ios_native_tabbar_locked', { locked });
    },
    setHidden(hidden: boolean, animated: boolean): Promise<void> {
      return invoke<void>('set_ios_native_tabbar_hidden', { hidden, animated });
    },
    listenTabSelected(handler: (tabId: MobileTabId) => void): Promise<UnlistenFn> {
      return listen<{ tabId?: unknown }>(IOS_NATIVE_TAB_SELECTED_EVENT, (event) => {
        if (isMobileTabId(event.payload?.tabId)) {
          handler(event.payload.tabId);
        }
      });
    },
    listenLockedAttempt(handler: (attemptedTabId?: MobileTabId) => void): Promise<UnlistenFn> {
      return listen<{ attemptedTabId?: unknown }>(IOS_NATIVE_TAB_LOCKED_ATTEMPT_EVENT, (event) => {
        const attempted = isMobileTabId(event.payload?.attemptedTabId)
          ? event.payload.attemptedTabId
          : undefined;
        handler(attempted);
      });
    },
  };
}
