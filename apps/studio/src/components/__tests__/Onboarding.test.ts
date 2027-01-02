import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { createDisconnectedSnapshot } from '../../lib/constants';
import { parsePreviewPlatformQuery } from '../../lib/platform-registry';
import { deviceStore, i18nStore, onboardingStore, otaStore, themeStore } from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import { createIdleOtaProgress } from '../../lib/stores/ota.svelte';
import GlossaryModal from '../GlossaryModal.svelte';
import LightSleepView from '../LightSleepView.svelte';
import ContextualGuideSlot from '../onboarding/ContextualGuideSlot.svelte';
import OnboardingChecklistModal from '../onboarding/OnboardingChecklistModal.svelte';
import SidebarHelpBar from '../onboarding/SidebarHelpBar.svelte';
import TrayFirstUseHint from '../onboarding/TrayFirstUseHint.svelte';
import WelcomeSheet from '../onboarding/WelcomeSheet.svelte';
import OnboardingEntryCard from '../settings/OnboardingEntryCard.svelte';

describe('渐进式新手引导组件挂载黑盒交互验证', () => {
  let host: HTMLDivElement;
  let mountedInstances: Array<Record<string, unknown>> = [];

  function trackMount(inst: Record<string, unknown>): void {
    mountedInstances.push(inst);
    flushSync();
  }

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    mountedInstances = [];
    onboardingStore.reset();
    onboardingStore.hydrated = true;
    glossaryStore.reset();
    i18nStore.setLocale('zh-CN');
    deviceStore.hydrated = true;
    deviceStore.setPreviewPlatformOverride(null);
    otaStore.syncOtaStatus(createIdleOtaProgress());
    const baseSnap = createDisconnectedSnapshot();
    deviceStore.snapshot = {
      ...baseSnap,
      connected: false,
      connectionPhase: 'disconnected',
      firmwareTrack: 'Stock125',
      firmwareUpdate: {
        ...baseSnap.firmwareUpdate,
        updateAvailable: false,
        bundledReleaseTag: 'v2-r2',
      },
    };
  });

  afterEach(() => {
    for (const inst of mountedInstances.splice(0)) {
      void unmount(inst);
    }
    onboardingStore.reset();
    glossaryStore.reset();
    deviceStore.setPreviewPlatformOverride(null);
    deviceStore.snapshot = createDisconnectedSnapshot();
    otaStore.syncOtaStatus(createIdleOtaProgress());
    host.remove();
  });

  it('WelcomeSheet 支持 3 步切页、桌面与移动自适应内容、一键跳过持久化与离线诚实引导', async () => {
    deviceStore.isPreviewMode = false;
    trackMount(mount(WelcomeSheet, { target: host }));

    onboardingStore.openWelcome(0);
    flushSync();

    expect(document.querySelector('[data-testid="onboarding-welcome-modal"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="welcome-step-1"]')).not.toBeNull();

    // 下一步 -> Step 2（原厂 vs v2 对照）
    document.querySelector<HTMLButtonElement>('[data-testid="welcome-next-btn"]')?.click();
    flushSync();
    expect(document.querySelector('[data-testid="welcome-step-2"]')).not.toBeNull();

    // 下一步 -> Step 3（桌面端 4 张要点卡 + 离线次级 CTA「先逛调音台与社区」）
    document.querySelector<HTMLButtonElement>('[data-testid="welcome-next-btn"]')?.click();
    flushSync();
    expect(document.querySelector('[data-testid="welcome-step-3"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="welcome-desktop-cards"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="welcome-mobile-cards"]')).toBeNull();

    const exploreBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="welcome-explore-offline-btn"]',
    );
    expect(exploreBtn).not.toBeNull();
    exploreBtn?.click();
    flushSync();

    expect(onboardingStore.welcomeOpen).toBe(false);
    expect(onboardingStore.welcomeCompleted).toBe(true);
    expect(deviceStore.activeSection).toBe('eq_community');

    // 切至移动端视口并重开至 Step 3：展示移动端 3 卡，不出现托盘/桌宠桌面卡
    deviceStore.setPreviewPlatformOverride(parsePreviewPlatformQuery('?mm3a_platform=ios_mobile'));
    onboardingStore.openWelcome(2);
    flushSync();
    expect(document.querySelector('[data-testid="welcome-mobile-cards"]')).not.toBeNull();
    expect(document.querySelector('[data-testid="welcome-desktop-cards"]')).toBeNull();

    // 点击「先不看」永久关闭
    document.querySelector<HTMLButtonElement>('[data-testid="welcome-skip-btn"]')?.click();
    flushSync();
    expect(onboardingStore.welcomeOpen).toBe(false);
    expect(onboardingStore.welcomeDismissed).toBe(true);
  });

  it('ContextualGuideSlot 在连接中、同轨更新横幅与 OTA 锁定期间严格让位且支持永久关闭', () => {
    deviceStore.isPreviewMode = false;
    trackMount(mount(ContextualGuideSlot, { target: host, props: { view: 'console' } }));

    // 离线 disconnected -> 显示桌面快连卡
    expect(
      host.querySelector('[data-testid="onboarding-guide-console-disconnected-desktop"]'),
    ).not.toBeNull();

    // 切入 connecting 态 -> 立即隐藏离线卡
    deviceStore.snapshot = { ...deviceStore.snapshot, connectionPhase: 'connecting' };
    flushSync();
    expect(
      host.querySelector('[data-testid="onboarding-guide-console-disconnected-desktop"]'),
    ).toBeNull();

    // 在线原厂 1.2.5 -> 显示 console-stock-overview
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      connected: true,
      connectionPhase: 'connected',
      firmwareTrack: 'Stock125',
    };
    flushSync();
    expect(
      host.querySelector('[data-testid="onboarding-guide-console-stock-overview"]'),
    ).not.toBeNull();

    // 切到 V2Full -> 显示 console-everyday-tips
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      firmwareTrack: 'V2Full',
    };
    flushSync();
    expect(
      host.querySelector('[data-testid="onboarding-guide-console-everyday-tips"]'),
    ).not.toBeNull();

    // 同轨更新横幅激活 -> 主控台引导卡主动让位（顶部至多 1 条横幅）
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      firmwareUpdate: {
        ...deviceStore.snapshot.firmwareUpdate,
        updateAvailable: true,
        bundledReleaseTag: 'v2-r2',
      },
    };
    flushSync();
    expect(host.querySelector('[data-testid="onboarding-guide-console-everyday-tips"]')).toBeNull();

    // 恢复无更新提醒后点击关闭 -> 永久隐藏并记录在 dismissedGuides
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      firmwareUpdate: {
        ...deviceStore.snapshot.firmwareUpdate,
        updateAvailable: false,
      },
    };
    flushSync();
    host
      .querySelector<HTMLButtonElement>('[data-testid="guide-dismiss-console-everyday-tips"]')
      ?.click();
    flushSync();
    expect(host.querySelector('[data-testid="onboarding-guide-console-everyday-tips"]')).toBeNull();
    expect(onboardingStore.dismissedGuideSet.has('console-everyday-tips')).toBe(true);
  });

  it('ContextualGuideSlot 在 OTA 活动期自动抑制所有行内提示', () => {
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      connected: true,
      connectionPhase: 'connected',
      firmwareTrack: 'V2Full',
    };
    trackMount(mount(ContextualGuideSlot, { target: host, props: { view: 'eq_community' } }));
    expect(host.querySelector('[data-testid="onboarding-guide-eq-workbench-tips"]')).not.toBeNull();

    otaStore.syncOtaStatus({
      ...otaStore.otaProgress,
      phase: 'streaming',
    });
    flushSync();
    expect(host.querySelector('[data-testid="onboarding-guide-eq-workbench-tips"]')).toBeNull();
  });

  it('TrayFirstUseHint 文案严格对齐默认不置顶行为并支持一键关闭', () => {
    trackMount(mount(TrayFirstUseHint, { target: host }));

    const hint = host.querySelector('[data-testid="tray-first-use-hint"]');
    expect(hint?.textContent).toContain('默认不置顶（点击窗外自动收起）');

    i18nStore.setLocale('en-US');
    flushSync();
    expect(hint?.textContent).toContain('Unpinned by default (auto-hides on blur)');

    host.querySelector<HTMLButtonElement>('[data-testid="tray-first-use-hint-dismiss"]')?.click();
    flushSync();
    expect(host.querySelector('[data-testid="tray-first-use-hint"]')).toBeNull();
    expect(onboardingStore.trayHintDismissed).toBe(true);
  });

  it('OnboardingEntryCard、OnboardingChecklistModal、GlossaryModal 与 SidebarHelpBar 双向协同完整', async () => {
    void onboardingStore.dismissGuide('eq-workbench-tips');
    trackMount(mount(SidebarHelpBar, { target: host }));
    trackMount(mount(OnboardingEntryCard, { target: host }));
    trackMount(mount(OnboardingChecklistModal, { target: host }));
    trackMount(mount(WelcomeSheet, { target: host }));
    trackMount(mount(GlossaryModal, { target: host }));

    // 侧栏等高双段微条同时保留既有词典 testId 与新引导入口
    expect(host.querySelector('[data-testid="sidebar-glossary-shortcut"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="sidebar-onboarding-shortcut"]')).not.toBeNull();

    // 设置页「恢复已隐藏的页面提示」初始可用，点击后清零并进入禁用态
    const restoreBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="settings-restore-guides-btn"]',
    );
    expect(restoreBtn?.disabled).toBe(false);
    restoreBtn?.click();
    flushSync();
    expect(onboardingStore.dismissedGuideCount).toBe(0);
    expect(restoreBtn?.disabled).toBe(true);

    // 打开功能清单 -> 手动勾选一项 -> 双向跳转到词典 -> 再从词典底栏跳回清单
    host.querySelector<HTMLButtonElement>('[data-testid="settings-open-checklist-btn"]')?.click();
    flushSync();
    expect(document.querySelector('[data-testid="onboarding-checklist-modal"]')).not.toBeNull();

    document
      .querySelector<HTMLButtonElement>('[data-testid="checklist-toggle-personalize_appearance"]')
      ?.click();
    flushSync();
    expect(onboardingStore.completedChecklistSet.has('personalize_appearance')).toBe(true);

    document
      .querySelector<HTMLButtonElement>('[data-testid="checklist-open-glossary-btn"]')
      ?.click();
    flushSync();
    expect(onboardingStore.checklistOpen).toBe(false);
    expect(glossaryStore.open).toBe(true);

    document
      .querySelector<HTMLButtonElement>('[data-testid="glossary-open-onboarding-link"]')
      ?.click();
    flushSync();
    expect(glossaryStore.open).toBe(false);
    expect(onboardingStore.checklistOpen).toBe(true);

    // 从清单重开欢迎页
    document
      .querySelector<HTMLButtonElement>('[data-testid="checklist-reopen-welcome-btn"]')
      ?.click();
    flushSync();
    expect(onboardingStore.checklistOpen).toBe(false);
    expect(onboardingStore.welcomeOpen).toBe(true);

    // 纯净模式下隐藏侧栏未完成青点
    themeStore.pureMonitorMode = true;
    flushSync();
    expect(host.querySelector('[data-testid="sidebar-onboarding-dot"]')).toBeNull();
    themeStore.pureMonitorMode = false;
  });

  it('LightSleepView 在蓝牙特性或待机提示可见时自动隐藏 light-sleep-grouping-guide，杜绝双横幅叠放', () => {
    const baseSnap = createDisconnectedSnapshot();
    // 1. 蓝牙在线且无风险组合开关 -> 仅显示设备偏好导览，无蓝牙提示堆栈
    deviceStore.snapshot = {
      ...baseSnap,
      connected: true,
      connectionPhase: 'connected',
      transportMode: 'ble_gaia',
      firmwareTrack: 'V2Full',
      inputSource: 'Bluetooth',
      btGameMode: false,
      multipointEnabled: false,
    };
    trackMount(mount(LightSleepView, { target: host }));

    expect(
      host.querySelector('[data-testid="onboarding-guide-light-sleep-grouping-guide"]'),
    ).not.toBeNull();
    expect(host.querySelector('[data-testid="bt-advisory-stack"]')).toBeNull();

    // 2. 切入 USB 蓝牙待机态 -> 蓝牙待机提示显示，顶部导览卡立即让位
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'usb_hid',
      canControlOffTimer: true,
      inputSource: 'Usb',
    };
    flushSync();
    expect(host.querySelector('[data-testid="bt-advisory-stack"]')).not.toBeNull();
    expect(
      host.querySelector('[data-testid="onboarding-guide-light-sleep-grouping-guide"]'),
    ).toBeNull();

    // 3. 切回蓝牙并开启低延迟游戏模式 -> 蓝牙特性提示显示，顶部导览卡保持隐藏
    deviceStore.snapshot = {
      ...deviceStore.snapshot,
      transportMode: 'ble_gaia',
      canControlOffTimer: false,
      inputSource: 'Bluetooth',
      btGameMode: true,
    };
    flushSync();
    expect(host.querySelector('[data-testid="bt-advisory-stack"]')).not.toBeNull();
    expect(
      host.querySelector('[data-testid="onboarding-guide-light-sleep-grouping-guide"]'),
    ).toBeNull();
  });
});
