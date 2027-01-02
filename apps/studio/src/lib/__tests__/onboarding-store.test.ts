import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MockStudioTransport } from '../mock-transport';
import { resolveChecklistItems } from '../onboarding/checklist';
import {
  hasOnboardingUrlForceFlag,
  normalizeOnboardingState,
  resolveActiveGuideForView,
  shouldAutoOpenWelcome,
} from '../onboarding/registry';
import { OnboardingStore } from '../onboarding/store.svelte';
import {
  ONBOARDING_KV_KEY,
  ONBOARDING_KV_NAMESPACE,
  type OnboardingEvalContext,
  type OnboardingViewId,
} from '../onboarding/types';
import { LogsStore } from '../stores/logs.svelte';

function makeEvalCtx(overrides: Partial<OnboardingEvalContext> = {}): OnboardingEvalContext {
  return {
    hydrated: true,
    isMobile: false,
    isAndroid: false,
    isNativeIosTabBar: false,
    connected: false,
    connectionPhase: 'disconnected',
    firmwareTrack: 'Stock125',
    linuxUsbDenied: false,
    isOtaLocked: false,
    hasFirmwareUpdateBanner: false,
    hasFirmwareUpdateAvailable: false,
    firmwareActiveStep: 1,
    ...overrides,
  };
}

describe('onboarding 注册表、自动弹出守卫与清单纯函数', () => {
  it('shouldAutoOpenWelcome 严格门控原生冷启、显式查询、OTA 锁与副窗', () => {
    expect(
      shouldAutoOpenWelcome({
        windowKind: 'main',
        hydrated: true,
        welcomeCompleted: false,
        welcomeDismissed: false,
        isOtaLocked: false,
        isNativeTauri: true,
        urlForceShow: false,
      }),
    ).toBe(true);

    // Web 预览默认不自动弹出（零干扰几何与 E2E 门禁）
    expect(
      shouldAutoOpenWelcome({
        windowKind: 'main',
        hydrated: true,
        welcomeCompleted: false,
        welcomeDismissed: false,
        isOtaLocked: false,
        isNativeTauri: false,
        urlForceShow: false,
      }),
    ).toBe(false);

    // 显式 ?mm3a_onboarding=1 可在 Web 预览强制复现首次冷启
    expect(
      shouldAutoOpenWelcome({
        windowKind: 'main',
        hydrated: true,
        welcomeCompleted: false,
        welcomeDismissed: false,
        isOtaLocked: false,
        isNativeTauri: false,
        urlForceShow: true,
      }),
    ).toBe(true);

    // 已完成 / 已关闭 / OTA 锁定 / 未水合 / 非主窗均不弹出
    expect(
      shouldAutoOpenWelcome({
        windowKind: 'popover',
        hydrated: true,
        welcomeCompleted: false,
        welcomeDismissed: false,
        isOtaLocked: false,
        isNativeTauri: true,
        urlForceShow: true,
      }),
    ).toBe(false);
    expect(
      shouldAutoOpenWelcome({
        windowKind: 'main',
        hydrated: true,
        welcomeCompleted: false,
        welcomeDismissed: false,
        isOtaLocked: true,
        isNativeTauri: true,
        urlForceShow: true,
      }),
    ).toBe(false);
    expect(
      shouldAutoOpenWelcome({
        windowKind: 'main',
        hydrated: true,
        welcomeCompleted: false,
        welcomeDismissed: true,
        isOtaLocked: false,
        isNativeTauri: true,
        urlForceShow: true,
      }),
    ).toBe(false);

    expect(hasOnboardingUrlForceFlag('?mm3a_onboarding=1')).toBe(true);
    expect(hasOnboardingUrlForceFlag('?mm3a_onboarding=true')).toBe(true);
    expect(hasOnboardingUrlForceFlag('?mm3a_onboarding=0')).toBe(false);
    expect(hasOnboardingUrlForceFlag('')).toBe(false);
  });

  it('resolveActiveGuideForView 严格执行单卡互斥、连接中抑制、更新横幅让位与 OTA 全局抑制', () => {
    // 桌面真实 disconnected 且非 Linux 权限受阻 -> 离线 3 步快连卡
    expect(resolveActiveGuideForView('console', makeEvalCtx(), [])?.id).toBe(
      'console-disconnected-desktop',
    );

    // 冷启 connecting / scanning 期间绝不渲染离线卡
    expect(
      resolveActiveGuideForView('console', makeEvalCtx({ connectionPhase: 'connecting' }), []),
    ).toBeNull();
    expect(
      resolveActiveGuideForView('console', makeEvalCtx({ connectionPhase: 'scanning' }), []),
    ).toBeNull();

    // Linux USB 权限受阻与移动端离线均主动让位
    expect(
      resolveActiveGuideForView('console', makeEvalCtx({ linuxUsbDenied: true }), []),
    ).toBeNull();
    expect(resolveActiveGuideForView('console', makeEvalCtx({ isMobile: true }), [])).toBeNull();

    // 原厂 1.2.5 在线 -> console-stock-overview；忽略后不泄漏 console-everyday-tips
    const stockCtx = makeEvalCtx({
      connected: true,
      connectionPhase: 'connected',
      firmwareTrack: 'Stock125',
    });
    expect(resolveActiveGuideForView('console', stockCtx, [])?.id).toBe('console-stock-overview');
    expect(resolveActiveGuideForView('console', stockCtx, ['console-stock-overview'])).toBeNull();

    // v2 在线 -> console-everyday-tips
    const v2Ctx = makeEvalCtx({
      connected: true,
      connectionPhase: 'connected',
      firmwareTrack: 'V2Full',
    });
    expect(resolveActiveGuideForView('console', v2Ctx, [])?.id).toBe('console-everyday-tips');

    // 主控台同轨更新横幅可见时，原厂与 v2 提示卡均让位（顶部至多 1 条横幅）
    expect(
      resolveActiveGuideForView('console', { ...stockCtx, hasFirmwareUpdateBanner: true }, []),
    ).toBeNull();
    expect(
      resolveActiveGuideForView('console', { ...v2Ctx, hasFirmwareUpdateBanner: true }, []),
    ).toBeNull();

    // 固件页已移除冗余三步说明横幅，任意步骤均返回 null
    expect(
      resolveActiveGuideForView('firmware', makeEvalCtx({ firmwareActiveStep: 1 }), []),
    ).toBeNull();
    expect(
      resolveActiveGuideForView('firmware', makeEvalCtx({ firmwareActiveStep: 2 }), []),
    ).toBeNull();
    expect(
      resolveActiveGuideForView(
        'firmware',
        makeEvalCtx({ firmwareActiveStep: 1, hasFirmwareUpdateAvailable: true }),
        [],
      ),
    ).toBeNull();

    // 设备偏好页在蓝牙组合特性或待机提示可见时主动让位，无提示时才显示 light-sleep-grouping-guide
    expect(
      resolveActiveGuideForView('light_sleep', makeEvalCtx({ hasBluetoothAdvisory: false }), [])
        ?.id,
    ).toBe('light-sleep-grouping-guide');
    expect(
      resolveActiveGuideForView('light_sleep', makeEvalCtx({ hasBluetoothAdvisory: true }), []),
    ).toBeNull();

    // 自动化页在 Wayland 警告横幅可见时主动让位，保持单视图至多 1 条提示
    expect(
      resolveActiveGuideForView('automation', makeEvalCtx({ hasViewBanner: false }), [])?.id,
    ).toBe('automation-example-guide');
    expect(
      resolveActiveGuideForView('automation', makeEvalCtx({ hasViewBanner: true }), []),
    ).toBeNull();

    // 移动端底栏手势微提示在原生 iOS TabBar 激活时隐藏
    expect(
      resolveActiveGuideForView(
        'mobile_dock',
        makeEvalCtx({ isMobile: true, isNativeIosTabBar: false }),
        [],
      )?.id,
    ).toBe('mobile-dock-scrub-hint');
    expect(
      resolveActiveGuideForView(
        'mobile_dock',
        makeEvalCtx({ isMobile: true, isNativeIosTabBar: true }),
        [],
      ),
    ).toBeNull();

    // OTA 锁定期间，全部视图一律返回 null
    const allViews: OnboardingViewId[] = [
      'console',
      'eq_community',
      'light_sleep',
      'firmware',
      'automation',
      'mobile_dock',
      'tray',
    ];
    for (const view of allViews) {
      expect(
        resolveActiveGuideForView(
          view,
          makeEvalCtx({
            isMobile: view === 'mobile_dock',
            connected: true,
            connectionPhase: 'connected',
            isOtaLocked: true,
          }),
          [],
        ),
      ).toBeNull();
    }
  });

  it('normalizeOnboardingState 过滤非法与重复 ID 并在脏数据下安全兜底', () => {
    expect(normalizeOnboardingState(null)).toEqual({
      schemaVersion: 1,
      welcomeCompleted: false,
      welcomeDismissed: false,
      dismissedGuides: [],
      completedChecklistIds: [],
      mobileDockScrubLearned: false,
      trayHintDismissed: false,
    });

    const normalized = normalizeOnboardingState({
      welcomeCompleted: 1,
      dismissedGuides: ['console-everyday-tips', 'console-everyday-tips', 'unknown-hack-id', 123],
      completedChecklistIds: ['connect_speaker', 'invalid_item'],
      trayHintDismissed: true,
      mobileDockScrubLearned: true,
    });

    expect(normalized.welcomeCompleted).toBe(true);
    expect(normalized.dismissedGuides).toEqual([
      'console-everyday-tips',
      'mobile-dock-scrub-hint',
      'tray-first-use-hint',
    ]);
    expect(normalized.completedChecklistIds).toEqual(['connect_speaker']);
    expect(normalized.trayHintDismissed).toBe(true);
    expect(normalized.mobileDockScrubLearned).toBe(true);
  });

  it('resolveChecklistItems 按桌面/移动裁剪条目并融合自动感知与手动勾选', () => {
    const desktopItems = resolveChecklistItems(
      {
        supportsTray: true,
        isOnline: true,
        firmwareTrack: 'V2Full',
        hasEqActivity: false,
        visitedSections: new Set(['light_sleep']),
        hasCustomizedAppearance: false,
        hasUsedDesktopExtras: false,
      },
      ['personalize_appearance'],
    );
    expect(desktopItems).toHaveLength(6);
    expect(desktopItems.find((i) => i.id === 'connect_speaker')?.completed).toBe(true);
    expect(desktopItems.find((i) => i.id === 'learn_firmware_tracks')?.completed).toBe(true);
    expect(desktopItems.find((i) => i.id === 'customize_device_prefs')?.completed).toBe(true);
    expect(desktopItems.find((i) => i.id === 'personalize_appearance')?.completed).toBe(true);
    expect(desktopItems.find((i) => i.id === 'try_eq_or_community')?.completed).toBe(false);

    const mobileItems = resolveChecklistItems(
      {
        supportsTray: false,
        isOnline: false,
        firmwareTrack: 'Stock125',
        hasEqActivity: true,
        visitedSections: new Set(),
        hasCustomizedAppearance: false,
        hasUsedDesktopExtras: false,
      },
      [],
    );
    expect(mobileItems).toHaveLength(5);
    expect(mobileItems.some((i) => i.id === 'explore_desktop_extras')).toBe(false);
    expect(mobileItems.find((i) => i.id === 'try_eq_or_community')?.autoCompleted).toBe(true);
  });
});

describe('OnboardingStore L2 KV 持久化、跨窗实时同步与失败回滚', () => {
  let transport: MockStudioTransport;
  let logs: LogsStore;

  beforeEach(() => {
    transport = new MockStudioTransport();
    logs = new LogsStore();
  });

  afterEach(() => {
    transport.dispose();
  });

  it('将引导状态持久化到 console/onboarding.state.v1 并经 storage-changed 跨窗同步', async () => {
    const mainStore = new OnboardingStore({
      logs,
      isNativeTauri: () => false,
      getUrlForceShow: () => false,
    });
    const popoverStore = new OnboardingStore({
      logs,
      isNativeTauri: () => false,
      getUrlForceShow: () => false,
    });

    await mainStore.attachTransport(transport, 'main');
    await popoverStore.attachTransport(transport, 'popover');

    expect(mainStore.hydrated).toBe(true);
    expect(mainStore.welcomeOpen).toBe(false);

    await mainStore.dismissGuide('console-everyday-tips');
    await mainStore.flushWrites();

    // 校验真实写入了 L2 KV
    const kv = await transport.storageGetKvNamespace(ONBOARDING_KV_NAMESPACE);
    const entry = kv.find((e) => e.key === ONBOARDING_KV_KEY);
    expect(entry).toBeDefined();
    const persisted = (entry?.value ?? {}) as { dismissedGuides?: string[] };
    expect(persisted.dismissedGuides).toContain('console-everyday-tips');

    // 等待异步跨窗 reloadFromStorage 收敛
    await vi.waitFor(() => {
      expect(popoverStore.dismissedGuideSet.has('console-everyday-tips')).toBe(true);
    });

    // 托盘窗口隐藏首用提示 -> 主窗口同步感知
    await popoverStore.markTrayHintDismissed();
    await popoverStore.flushWrites();
    await vi.waitFor(() => {
      expect(mainStore.trayHintDismissed).toBe(true);
      expect(mainStore.dismissedGuideSet.has('tray-first-use-hint')).toBe(true);
    });

    // 主窗口一键恢复全部已隐藏提示 -> 托盘窗口同步恢复
    await mainStore.restoreAllGuides();
    await mainStore.flushWrites();
    await vi.waitFor(() => {
      expect(popoverStore.dismissedGuides).toEqual([]);
      expect(popoverStore.trayHintDismissed).toBe(false);
    });

    mainStore.destroy();
    popoverStore.destroy();
  });

  it('KV 写入失败时准确回滚乐观状态并写入诊断日志（零吞错）', async () => {
    const store = new OnboardingStore({
      logs,
      isNativeTauri: () => false,
      getUrlForceShow: () => false,
    });
    await store.attachTransport(transport, 'main');

    vi.spyOn(transport, 'storageSetKvEntry').mockRejectedValueOnce(new Error('sqlite locked'));

    const ok = await store.dismissGuide('eq-workbench-tips');
    expect(ok).toBe(false);
    expect(store.dismissedGuideSet.has('eq-workbench-tips')).toBe(false);
    expect(store.lastError?.message).toContain('sqlite locked');
    expect(logs.entries.some((e) => e.source === 'ONBOARDING' && e.level === 'WARN')).toBe(true);

    store.destroy();
  });

  it('原生冷启自动打开 WelcomeSheet，但进入 OTA 锁定时立即自动收起', async () => {
    let otaLocked = false;
    const store = new OnboardingStore({
      logs,
      isNativeTauri: () => true,
      isOtaLocked: () => otaLocked,
      getUrlForceShow: () => false,
    });
    await store.attachTransport(transport, 'main');
    expect(store.welcomeOpen).toBe(true);

    otaLocked = true;
    store.syncOtaLocked(true);
    expect(store.welcomeOpen).toBe(false);

    // OTA 锁定期间禁止手动打开 WelcomeSheet
    store.openWelcome(0);
    expect(store.welcomeOpen).toBe(false);

    store.destroy();
  });
});
