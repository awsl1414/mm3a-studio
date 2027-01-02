import { untrack } from 'svelte';
import { enUS, zhCN } from '../i18n';
import { MOBILE_TAB_REGISTRY, type MobileTabId } from '../platform-registry';
import { normalizeCommandError } from '../transport';
import {
  createTauriNativeIosTabBarBridge,
  IOS_NATIVE_TAB_LOCKED_ATTEMPT_EVENT,
  IOS_NATIVE_TAB_SELECTED_EVENT,
  isMobileTabId,
  type NativeIosTabBarAppearanceRequest,
  type NativeIosTabBarBridge,
  type NativeIosTabBarCapabilities,
  type NativeIosTabBarConfigureRequest,
  type NativeIosTabBarUnlistenFn,
  type NativeIosTabItem,
  type NativeIosUserInterfaceStyle,
} from '../transport-ios-tabbar';
import { isValidHexColor, type StudioLocale } from '../types';

export {
  IOS_NATIVE_TAB_LOCKED_ATTEMPT_EVENT,
  IOS_NATIVE_TAB_SELECTED_EVENT,
  isMobileTabId,
  type NativeIosTabBarAppearanceRequest,
  type NativeIosTabBarBridge,
  type NativeIosTabBarCapabilities,
  type NativeIosTabBarConfigureRequest,
  type NativeIosTabItem,
  type NativeIosUserInterfaceStyle,
};

export const IOS_NATIVE_TAB_SF_SYMBOLS: Readonly<Record<MobileTabId, string>> = {
  console: 'dot.radiowaves.left.and.right',
  eq_community: 'slider.horizontal.3',
  device_hub: 'cpu',
  settings: 'gearshape',
};

export const DEFAULT_NATIVE_IOS_TABBAR_HEIGHT_PT = 62;
export const DEFAULT_NATIVE_IOS_TABBAR_CLEARANCE_OFFSET_PX = 30;
export const NATIVE_IOS_TABBAR_SYNC_DEBOUNCE_MS = 32;

export interface NativeIosTabBarSyncState {
  items: readonly NativeIosTabItem[];
  activeTab: MobileTabId;
  userInterfaceStyle: NativeIosUserInterfaceStyle;
  tintHex: string | null;
  locked: boolean;
}

export interface NativeIosTabBarCallbacks {
  onTabSelected?: (tabId: MobileTabId) => void;
  onLockedAttempt?: (attemptedTabId?: MobileTabId) => void;
}

export const DEFAULT_UNAVAILABLE_IOS_TABBAR_CAPABILITIES: Readonly<NativeIosTabBarCapabilities> = {
  available: false,
  active: false,
  osMajorVersion: 0,
  heightPt: 0,
  backend: 'none',
};

export function normalizeOptionalHexColor(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  return isValidHexColor(trimmed) ? trimmed.toLowerCase() : null;
}

export function buildNativeIosTabItems(
  locale: StudioLocale,
  customLabels?: Partial<Record<MobileTabId, string>>,
): NativeIosTabItem[] {
  const defaultLabels = (locale === 'en-US' ? enUS : zhCN).common.mobileTabs;
  return MOBILE_TAB_REGISTRY.map((entry) => ({
    id: entry.id,
    title: customLabels?.[entry.id]?.trim() || defaultLabels[entry.id],
    sfSymbol: IOS_NATIVE_TAB_SF_SYMBOLS[entry.id],
  }));
}

function tabsSignature(items: readonly NativeIosTabItem[]): string {
  return items.map((item) => `${item.id}:${item.title}:${item.sfSymbol}`).join('|');
}

function appearanceSignature(style: NativeIosUserInterfaceStyle, tintHex: string | null): string {
  return `${style}|${tintHex ?? ''}`;
}

export class NativeIosTabBarStore {
  capabilities = $state<NativeIosTabBarCapabilities>({
    ...DEFAULT_UNAVAILABLE_IOS_TABBAR_CAPABILITIES,
  });
  probed = $state(false);
  modalSuppressionCount = $state(0);
  lastError = $state<string | null>(null);

  private readonly bridge: NativeIosTabBarBridge;
  private readonly debounceMs: number;
  private callbacks: NativeIosTabBarCallbacks = {};
  private unlisteners: NativeIosTabBarUnlistenFn[] = [];
  private generation = 0;
  private configured = false;
  private syncTimer: ReturnType<typeof setTimeout> | null = null;
  private pendingState: NativeIosTabBarSyncState | null = null;
  private inFlightFlush: Promise<void> | null = null;
  private lastTabsSig: string | null = null;
  private lastActiveTab: MobileTabId | null = null;
  private lastAppearanceSig: string | null = null;
  private lastLocked: boolean | null = null;
  private lastHidden: boolean | null = null;
  private suppressionDepth = 0;

  constructor(options?: { bridge?: NativeIosTabBarBridge; debounceMs?: number }) {
    this.bridge = options?.bridge ?? createTauriNativeIosTabBarBridge();
    this.debounceMs = options?.debounceMs ?? NATIVE_IOS_TABBAR_SYNC_DEBOUNCE_MS;
  }

  get available(): boolean {
    return this.capabilities.available;
  }

  get active(): boolean {
    return this.capabilities.available && this.capabilities.active;
  }

  get hiddenByModal(): boolean {
    return this.modalSuppressionCount > 0;
  }

  get heightPt(): number {
    return this.capabilities.heightPt > 0
      ? this.capabilities.heightPt
      : DEFAULT_NATIVE_IOS_TABBAR_HEIGHT_PT;
  }

  setCallbacks(callbacks: NativeIosTabBarCallbacks): void {
    this.callbacks = { ...this.callbacks, ...callbacks };
  }

  applyDocumentAttributes(): void {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    if (this.active) {
      root.dataset.nativeIosTabbar = '1';
      root.style.setProperty(
        '--native-ios-tabbar-clearance',
        `${Math.round(this.heightPt + DEFAULT_NATIVE_IOS_TABBAR_CLEARANCE_OFFSET_PX)}px`,
      );
    } else {
      root.dataset.nativeIosTabbar = '0';
      root.style.removeProperty('--native-ios-tabbar-clearance');
    }
  }

  private clearSyncTimer(): void {
    if (this.syncTimer !== null) {
      clearTimeout(this.syncTimer);
      this.syncTimer = null;
    }
  }

  private clearListeners(): void {
    for (const unlisten of this.unlisteners) {
      try {
        unlisten();
      } catch {
        // 忽略释放阶段重复解绑
      }
    }
    this.unlisteners = [];
  }

  /**
   * 探测原生 iOS 液态玻璃底栏能力。
   * 在非 Tauri / 非 iOS 环境下直接返回不可用且零 IPC 噪音；
   * 在真实 iOS 宿主下严格先订阅事件监听，再探测原生能力，避免错过首包交互事件。
   */
  async init(
    callbacks?: NativeIosTabBarCallbacks,
    options?: { platformOs?: string },
  ): Promise<NativeIosTabBarCapabilities> {
    if (callbacks) {
      this.setCallbacks(callbacks);
    }
    const gen = ++this.generation;
    this.clearSyncTimer();
    this.clearListeners();
    this.configured = false;
    this.lastError = null;
    this.lastTabsSig = null;
    this.lastActiveTab = null;
    this.lastAppearanceSig = null;
    this.lastLocked = null;
    this.lastHidden = null;

    if (!this.bridge.isNativeIosRuntime(options?.platformOs)) {
      this.capabilities = { ...DEFAULT_UNAVAILABLE_IOS_TABBAR_CAPABILITIES };
      this.probed = true;
      this.applyDocumentAttributes();
      return this.capabilities;
    }

    try {
      const [unlistenSelect, unlistenLocked] = await Promise.all([
        this.bridge.listenTabSelected((tabId) => {
          this.lastActiveTab = tabId;
          this.callbacks.onTabSelected?.(tabId);
        }),
        this.bridge.listenLockedAttempt((attemptedTabId) => {
          this.callbacks.onLockedAttempt?.(attemptedTabId);
        }),
      ]);

      if (gen !== this.generation) {
        unlistenSelect();
        unlistenLocked();
        return this.capabilities;
      }
      this.unlisteners = [unlistenSelect, unlistenLocked];

      const caps = await this.bridge.getCapabilities();
      if (gen !== this.generation) {
        return this.capabilities;
      }
      this.capabilities = caps;
      this.probed = true;
      this.applyDocumentAttributes();
      return caps;
    } catch (err) {
      if (gen !== this.generation) {
        return this.capabilities;
      }
      const normalized = normalizeCommandError(err);
      this.lastError = normalized.message;
      this.capabilities = { ...DEFAULT_UNAVAILABLE_IOS_TABBAR_CAPABILITIES };
      this.probed = true;
      this.applyDocumentAttributes();
      return this.capabilities;
    }
  }

  /**
   * 将前端导航、文案、主题明暗与 OTA 锁定态同步到原生 `UITabBarController`。
   * 首次可用时立即执行 `configure`，后续高频变更按短防抖合并并仅下发发生变化的切片。
   */
  async syncState(
    next: NativeIosTabBarSyncState,
    options?: { immediate?: boolean },
  ): Promise<void> {
    if (!this.capabilities.available) return;

    this.pendingState = {
      ...next,
      items: next.items.map((item) => ({ ...item })),
      tintHex: normalizeOptionalHexColor(next.tintHex),
    };

    if (options?.immediate || !this.configured) {
      this.clearSyncTimer();
      await this.flushPendingSync();
      return;
    }

    this.clearSyncTimer();
    this.syncTimer = setTimeout(() => {
      this.syncTimer = null;
      void this.flushPendingSync();
    }, this.debounceMs);
  }

  private flushPendingSync(): Promise<void> {
    if (this.inFlightFlush) return this.inFlightFlush;
    const run = this.drainPendingSync().finally(() => {
      if (this.inFlightFlush === run) this.inFlightFlush = null;
      if (this.pendingState && this.capabilities.available) {
        void this.flushPendingSync();
      }
    });
    this.inFlightFlush = run;
    return run;
  }

  private async drainPendingSync(): Promise<void> {
    while (this.pendingState && this.capabilities.available) {
      const state = this.pendingState;
      this.pendingState = null;

      const gen = this.generation;
      const nextTabsSig = tabsSignature(state.items);
      const nextAppearanceSig = appearanceSignature(state.userInterfaceStyle, state.tintHex);
      const shouldHide = this.suppressionDepth > 0;

      try {
        if (!this.configured) {
          const updated = await this.bridge.configure({
            items: [...state.items],
            activeTab: state.activeTab,
            userInterfaceStyle: state.userInterfaceStyle,
            tintHex: state.tintHex,
            locked: state.locked,
            hidden: shouldHide,
          });
          if (gen !== this.generation) return;
          this.capabilities = updated;
          this.configured = updated.available && updated.active;
          this.lastTabsSig = nextTabsSig;
          this.lastActiveTab = state.activeTab;
          this.lastAppearanceSig = nextAppearanceSig;
          this.lastLocked = state.locked;
          this.lastHidden = shouldHide;
          this.lastError = null;
          this.applyDocumentAttributes();

          // configure 异步在途期间若弹窗抑制深度发生变化，立即补发 setHidden 对齐最终状态
          const currentShouldHide = this.suppressionDepth > 0;
          if (this.configured && currentShouldHide !== this.lastHidden) {
            await this.bridge.setHidden(currentShouldHide, true);
            if (gen !== this.generation) return;
            this.lastHidden = currentShouldHide;
          }
          continue;
        }

        if (nextTabsSig !== this.lastTabsSig) {
          await this.bridge.updateTabs(state.items);
          if (gen !== this.generation) return;
          this.lastTabsSig = nextTabsSig;
        }

        if (state.activeTab !== this.lastActiveTab) {
          await this.bridge.setActiveTab(state.activeTab);
          if (gen !== this.generation) return;
          this.lastActiveTab = state.activeTab;
        }

        if (nextAppearanceSig !== this.lastAppearanceSig) {
          await this.bridge.setAppearance({
            userInterfaceStyle: state.userInterfaceStyle,
            tintHex: state.tintHex,
          });
          if (gen !== this.generation) return;
          this.lastAppearanceSig = nextAppearanceSig;
        }

        if (state.locked !== this.lastLocked) {
          await this.bridge.setLocked(state.locked);
          if (gen !== this.generation) return;
          this.lastLocked = state.locked;
        }

        const latestShouldHide = this.suppressionDepth > 0;
        if (latestShouldHide !== this.lastHidden) {
          await this.bridge.setHidden(latestShouldHide, true);
          if (gen !== this.generation) return;
          this.lastHidden = latestShouldHide;
        }

        this.lastError = null;
      } catch (err) {
        if (gen !== this.generation) return;
        const normalized = normalizeCommandError(err);
        this.lastError = normalized.message;
        if (!this.configured) {
          this.capabilities = { ...this.capabilities, active: false };
          this.applyDocumentAttributes();
        }
        return;
      }
    }
  }

  /** 引用计数入栈：任意弹窗或底部 Sheet 打开时调用，计数 0 -> 1 时自动收起原生底栏。 */
  pushModalSuppression(): void {
    // 读写私有非响应式计数器并用 untrack 读取激活态，防止在调用方 $effect 内形成自依赖循环
    const prev = this.suppressionDepth;
    this.suppressionDepth = prev + 1;
    this.modalSuppressionCount = this.suppressionDepth;
    if (prev === 0 && untrack(() => this.active)) {
      this.lastHidden = true;
      void this.dispatchHidden(true, true);
    }
  }

  /** 引用计数出栈：弹窗或底部 Sheet 关闭/卸载时调用，计数归零时恢复原生底栏。 */
  popModalSuppression(): void {
    if (this.suppressionDepth === 0) return;
    const next = this.suppressionDepth - 1;
    this.suppressionDepth = next;
    this.modalSuppressionCount = next;
    if (next === 0 && untrack(() => this.active)) {
      this.lastHidden = false;
      void this.dispatchHidden(false, true);
    }
  }

  private async dispatchHidden(hidden: boolean, animated: boolean): Promise<void> {
    const gen = this.generation;
    try {
      await this.bridge.setHidden(hidden, animated);
      if (gen !== this.generation) return;
      this.lastError = null;
    } catch (err) {
      if (gen !== this.generation) return;
      this.lastError = normalizeCommandError(err).message;
    }
  }

  destroy(): void {
    this.generation += 1;
    this.clearSyncTimer();
    this.clearListeners();
    this.pendingState = null;
    this.configured = false;
    this.suppressionDepth = 0;
    this.modalSuppressionCount = 0;
    this.lastTabsSig = null;
    this.lastActiveTab = null;
    this.lastAppearanceSig = null;
    this.lastLocked = null;
    this.lastHidden = null;
    this.lastError = null;
    this.probed = false;
    this.capabilities = { ...DEFAULT_UNAVAILABLE_IOS_TABBAR_CAPABILITIES };
    this.applyDocumentAttributes();
  }
}

export const nativeIosTabBarStore = new NativeIosTabBarStore();
