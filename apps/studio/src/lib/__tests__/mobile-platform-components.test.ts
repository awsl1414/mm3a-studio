import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import EqFrequencyChart from '../../components/eq/EqFrequencyChart.svelte';
import MobileBandInspector, {
  formatMobileFreq,
  freqToLogSliderRatio,
  GAIN_ZERO_DETENT_DB,
  LOG_SLIDER_RESOLUTION,
  logSliderRatioToFreq,
  logSliderRatioToQ,
  qToLogSliderRatio,
  snapGainWithZeroDetent,
  stepFrequencyLogRelative,
  stepGainLinear,
  stepQLinear,
} from '../../components/eq/MobileBandInspector.svelte';
import MobilePeqWorkbench, {
  buildBandTemplate,
  MOBILE_PEQ_BAND_TEMPLATES,
} from '../../components/eq/MobilePeqWorkbench.svelte';
import MobileBottomDock from '../../components/mobile/MobileBottomDock.svelte';
import MobileHeader from '../../components/mobile/MobileHeader.svelte';
import MobileShell from '../../components/mobile/MobileShell.svelte';
import AppModal from '../../components/ui/AppModal.svelte';
import MobileBottomSheet from '../../components/ui/MobileBottomSheet.svelte';
import { createDisconnectedSnapshot } from '../constants';
import {
  DESKTOP_NAV_REGISTRY,
  KNOWN_PLATFORM_OS_LIST,
  MOBILE_TAB_REGISTRY,
  mapMobileTabToNavSection,
  mapNavSectionToMobileTab,
  PLATFORM_CAPABILITY_MATRIX,
  parsePreviewPlatformQuery,
  resolveDesktopNav,
  resolveExtendedPlatformCapabilities,
  resolveMobileTabs,
  resolveSettingsCards,
  SETTINGS_CARD_REGISTRY,
} from '../platform-registry';
import { deviceStore, eqWorkbenchStore, glassStore, i18nStore } from '../stores';
import type { WorkspacePeqBand } from '../types';

function makeRawSnippet(html: string) {
  return createRawSnippet(() => ({
    render: () => html,
  }));
}

function makeBand(overrides: Partial<WorkspacePeqBand> = {}): WorkspacePeqBand {
  return {
    id: 'band-test-1',
    index: 0,
    freq_hz: 125,
    q: 1.41,
    gain_db: 2.5,
    filter_type: 'Peaking',
    enabled: true,
    ...overrides,
  };
}

describe('platform-registry：5 端能力真值表与声明式裁剪注册表', () => {
  it('覆盖全 5 端 13 字段真值表并严格区分桌面与移动端能力边界', () => {
    expect(KNOWN_PLATFORM_OS_LIST).toEqual(['macos', 'windows', 'linux', 'android', 'ios']);

    // macOS：唯一原生玻璃支持端
    expect(PLATFORM_CAPABILITY_MATRIX.macos).toEqual({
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
    });

    // Windows & Linux：桌面全能力但非原生 macOS 玻璃
    for (const os of ['windows', 'linux'] as const) {
      const caps = PLATFORM_CAPABILITY_MATRIX[os];
      expect(caps.formFactor).toBe('desktop');
      expect(caps.isMobile).toBe(false);
      expect(caps.supportsNativeGlass).toBe(false);
      expect(caps.supportsUsbHid).toBe(true);
      expect(caps.supportsTray).toBe(true);
      expect(caps.supportsDesktopMascot).toBe(true);
      expect(caps.supportsGlobalShortcuts).toBe(true);
      expect(caps.supportsDaemonCli).toBe(true);
      expect(caps.supportsAmbientParticles).toBe(true);
      expect(caps.supportsDebugWorkbench).toBe(true);
      expect(caps.supportsOfflineFirmwareBuild).toBe(true);
    }

    // Android（当前原生 USB OTG 未接线）与 iOS（纯 BLE）100% 剔除未实现与桌面专属能力
    expect(PLATFORM_CAPABILITY_MATRIX.android.supportsUsbHid).toBe(false);
    expect(PLATFORM_CAPABILITY_MATRIX.ios.supportsUsbHid).toBe(false);
    for (const os of ['android', 'ios'] as const) {
      const caps = PLATFORM_CAPABILITY_MATRIX[os];
      expect(caps.formFactor).toBe('mobile');
      expect(caps.isMobile).toBe(true);
      expect(caps.supportsBle).toBe(true);
      expect(caps.supportsTray).toBe(false);
      expect(caps.supportsDesktopMascot).toBe(false);
      expect(caps.supportsGlobalShortcuts).toBe(false);
      expect(caps.supportsDaemonCli).toBe(false);
      expect(caps.supportsNativeGlass).toBe(false);
      expect(caps.supportsAmbientParticles).toBe(false);
      expect(caps.supportsDebugWorkbench).toBe(false);
      expect(caps.supportsOfflineFirmwareBuild).toBe(false);
    }
  });

  it('resolveExtendedPlatformCapabilities 支持 6 字段旧结构升级、别名归一化与形态不变量', () => {
    const fromDarwin = resolveExtendedPlatformCapabilities({ os: 'darwin' });
    expect(fromDarwin).toEqual(PLATFORM_CAPABILITY_MATRIX.macos);

    const fromWin32 = resolveExtendedPlatformCapabilities({ os: 'WIN32' });
    expect(fromWin32).toEqual(PLATFORM_CAPABILITY_MATRIX.windows);

    const fromLegacyIos = resolveExtendedPlatformCapabilities({
      os: 'ios',
      isMobile: true,
      supportsTray: false,
      supportsUsbHid: false,
      supportsBle: true,
      supportsGlobalShortcuts: false,
    });
    expect(fromLegacyIos).toEqual(PLATFORM_CAPABILITY_MATRIX.ios);

    const fromLegacyAndroid = resolveExtendedPlatformCapabilities({
      os: 'android',
      isMobile: true,
      supportsTray: false,
      supportsUsbHid: false,
      supportsBle: true,
      supportsGlobalShortcuts: false,
    });
    expect(fromLegacyAndroid).toEqual(PLATFORM_CAPABILITY_MATRIX.android);

    // 显式以移动形态预览时，默认不泄漏任何桌面能力
    const mobilePreview = resolveExtendedPlatformCapabilities({
      os: 'macos',
      formFactor: 'mobile',
    });
    expect(mobilePreview.isMobile).toBe(true);
    expect(mobilePreview.supportsTray).toBe(false);
    expect(mobilePreview.supportsDesktopMascot).toBe(false);
    expect(mobilePreview.supportsAmbientParticles).toBe(false);
    expect(mobilePreview.supportsDebugWorkbench).toBe(false);
    expect(mobilePreview.supportsOfflineFirmwareBuild).toBe(false);
  });

  it('导航注册表与设置卡片注册表在移动端 100% 裁剪纯桌面入口', () => {
    expect(DESKTOP_NAV_REGISTRY).toHaveLength(7);
    expect(MOBILE_TAB_REGISTRY.map((t) => t.id)).toEqual([
      'console',
      'eq_community',
      'device_hub',
      'settings',
    ]);
    expect(SETTINGS_CARD_REGISTRY).toHaveLength(12);

    // 桌面 macOS：包含全部 7 项导航，设置页剔除 linux_usb_auth
    const macNav = resolveDesktopNav({ platform: PLATFORM_CAPABILITY_MATRIX.macos });
    expect(macNav.map((n) => n.id)).toEqual([
      'console',
      'eq_community',
      'light_sleep',
      'firmware',
      'automation',
      'settings',
      'debug',
    ]);
    const macCards = resolveSettingsCards({ platform: PLATFORM_CAPABILITY_MATRIX.macos }).map(
      (c) => c.id,
    );
    expect(macCards).toContain('ambient_effects');
    expect(macCards).toContain('window_and_tray');
    expect(macCards).toContain('desktop_mascot');
    expect(macCards).not.toContain('linux_usb_auth');

    // 桌面 Linux：包含 linux_usb_auth
    const linuxCards = resolveSettingsCards({
      platform: PLATFORM_CAPABILITY_MATRIX.linux,
      linuxUsbSupported: true,
    }).map((c) => c.id);
    expect(linuxCards).toContain('linux_usb_auth');

    // 移动端 Android / iOS：严格 4 个一级 Tab，裁剪 4 张桌面设置卡与自动化/调试导航
    for (const os of ['android', 'ios'] as const) {
      const platform = PLATFORM_CAPABILITY_MATRIX[os];
      const mobileTabs = resolveMobileTabs({ platform });
      expect(mobileTabs.map((t) => t.id)).toEqual([
        'console',
        'eq_community',
        'device_hub',
        'settings',
      ]);

      const filteredNav = resolveDesktopNav({ platform }).map((n) => n.id);
      expect(filteredNav).not.toContain('automation');
      expect(filteredNav).not.toContain('debug');

      const mobileCards = resolveSettingsCards({ platform }).map((c) => c.id);
      expect(mobileCards).not.toContain('ambient_effects');
      expect(mobileCards).not.toContain('linux_usb_auth');
      expect(mobileCards).not.toContain('window_and_tray');
      expect(mobileCards).not.toContain('desktop_mascot');
      expect(mobileCards).toEqual([
        'themes',
        'glass_surface',
        'notifications',
        'language',
        'community_region',
        'ai_hub',
        'storage_backup',
        'app_update',
      ]);
    }

    // Section <-> MobileTab 双向映射
    expect(mapNavSectionToMobileTab('light_sleep')).toBe('device_hub');
    expect(mapNavSectionToMobileTab('firmware')).toBe('device_hub');
    expect(mapNavSectionToMobileTab('debug')).toBe('console');
    expect(mapMobileTabToNavSection('device_hub', 'firmware')).toBe('firmware');
    expect(mapMobileTabToNavSection('device_hub')).toBe('light_sleep');
    expect(mapMobileTabToNavSection('eq_community')).toBe('eq_community');
  });
});

describe('移动端 PEQ 对数映射、零点磁吸与频段模板数学精度', () => {
  it('频率对数映射往返精度达标且 20–200 Hz 精确占据 1/3 行程', () => {
    expect(freqToLogSliderRatio(20)).toBeCloseTo(0, 6);
    expect(freqToLogSliderRatio(200)).toBeCloseTo(1 / 3, 5);
    expect(freqToLogSliderRatio(2_000)).toBeCloseTo(2 / 3, 5);
    expect(freqToLogSliderRatio(20_000)).toBeCloseTo(1, 6);

    const checkpoints = [20, 32, 62, 125, 200, 500, 1_000, 2_500, 6_000, 12_000, 20_000];
    for (const freq of checkpoints) {
      const ratio = freqToLogSliderRatio(freq);
      const restored = logSliderRatioToFreq(ratio);
      expect(Math.abs(restored - freq)).toBeLessThanOrEqual(1);
    }

    expect(formatMobileFreq(125)).toBe('125 Hz');
    expect(formatMobileFreq(1_250)).toBe('1.25 kHz');
    expect(formatMobileFreq(12_000)).toBe('12 kHz');
  });

  it('Q 值对数映射往返精度达标且 Q = 1.0 精确位于 0.5 中点', () => {
    expect(qToLogSliderRatio(0.1)).toBeCloseTo(0, 6);
    expect(qToLogSliderRatio(1.0)).toBeCloseTo(0.5, 6);
    expect(qToLogSliderRatio(10.0)).toBeCloseTo(1, 6);

    const checkpoints = [0.1, 0.25, 0.5, 0.71, 1.0, 1.41, 2.5, 5.0, 10.0];
    for (const q of checkpoints) {
      const ratio = qToLogSliderRatio(q);
      const restored = logSliderRatioToQ(ratio);
      expect(Math.abs(restored - q)).toBeLessThanOrEqual(0.01);
    }
  });

  it('增益 ±0.2 dB 零点磁吸与步进器钳位准确', () => {
    expect(GAIN_ZERO_DETENT_DB).toBe(0.2);
    expect(snapGainWithZeroDetent(0.2)).toBe(0);
    expect(snapGainWithZeroDetent(-0.2)).toBe(0);
    expect(snapGainWithZeroDetent(0.12)).toBe(0);
    expect(snapGainWithZeroDetent(-0.08)).toBe(0);
    expect(snapGainWithZeroDetent(0.3)).toBe(0.3);
    expect(snapGainWithZeroDetent(-0.3)).toBe(-0.3);
    expect(snapGainWithZeroDetent(20)).toBe(12);
    expect(snapGainWithZeroDetent(-30)).toBe(-18);

    expect(stepGainLinear(1.0, 0.1)).toBe(1.1);
    expect(stepGainLinear(-18.0, -0.1)).toBe(-18.0);
    expect(stepFrequencyLogRelative(20, 1, 0.02)).toBe(21);
    expect(stepFrequencyLogRelative(1_000, 1, 0.02)).toBe(1_020);
    expect(stepQLinear(1.4, 0.05)).toBe(1.45);
    expect(stepQLinear(0.1, -0.05)).toBe(0.1);
  });

  it('3/5/8/10/12/16/18 全部频段模板均严格升序且合法', () => {
    expect([...MOBILE_PEQ_BAND_TEMPLATES]).toEqual([3, 5, 8, 10, 12, 16, 18]);
    for (const count of MOBILE_PEQ_BAND_TEMPLATES) {
      const bands = buildBandTemplate(count);
      expect(bands).toHaveLength(count);
      for (let i = 0; i < bands.length; i += 1) {
        expect(bands[i].index).toBe(i);
        expect(bands[i].freq_hz).toBeGreaterThanOrEqual(20);
        expect(bands[i].freq_hz).toBeLessThanOrEqual(20_000);
        if (i > 0) {
          expect(bands[i].freq_hz).toBeGreaterThan(bands[i - 1].freq_hz);
        }
      }
    }
  });
});

describe('移动端外壳与抽屉组件渲染与交互', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: true,
      firmwareTrack: 'V2Full',
      firmwareVersion: '2.0.0-full',
      transportMode: 'ble_gatt',
    };
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
  });

  it('MobileHeader 渲染品牌标、标题、状态点与轨道胶囊点击回调', () => {
    const onStatusClick = vi.fn();
    instance = mount(MobileHeader, {
      target: host,
      props: {
        title: '调音与社区',
        connected: true,
        trackLabel: 'v2-full',
        trackTone: 'custom',
        onStatusClick,
      },
    });

    const header = host.querySelector('[data-testid="mobile-header"]');
    const dot = host.querySelector<HTMLElement>('[data-testid="mobile-header-status-dot"]');
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="mobile-header-status-pill"]');

    expect(header).not.toBeNull();
    expect(header?.textContent).toContain('调音与社区');
    expect(dot?.dataset.state).toBe('online');
    expect(pill?.dataset.tone).toBe('custom');
    expect(pill?.textContent).toContain('v2-full');

    pill?.click();
    expect(onStatusClick).toHaveBeenCalledTimes(1);
  });

  it('MobileBottomDock 严格渲染 4 个 Tab 并在 OTA locked 状态下阻止切换', () => {
    const onChange = vi.fn();
    const onLockedAttempt = vi.fn();
    instance = mount(MobileBottomDock, {
      target: host,
      props: {
        activeTab: 'console',
        onChange,
        locked: false,
        onLockedAttempt,
      },
    });
    flushSync();

    const nav = host.querySelector<HTMLElement>('[data-testid="mobile-bottom-nav"]');
    const tabButtons = nav?.querySelectorAll<HTMLButtonElement>('button[data-mobile-tab]') ?? [];
    expect(tabButtons).toHaveLength(4);
    expect(Array.from(tabButtons).map((b) => b.dataset.mobileTab)).toEqual([
      'console',
      'eq_community',
      'device_hub',
      'settings',
    ]);

    tabButtons[1]?.click();
    expect(onChange).toHaveBeenCalledWith('eq_community');

    void unmount(instance);
    instance = mount(MobileBottomDock, {
      target: host,
      props: {
        activeTab: 'device_hub',
        onChange,
        locked: true,
        onLockedAttempt,
      },
    });
    flushSync();

    const lockedNav = host.querySelector<HTMLElement>('[data-testid="mobile-bottom-nav"]');
    expect(lockedNav?.dataset.locked).toBe('1');
    expect(
      lockedNav?.querySelector('[data-testid="mobile-bottom-nav-lock-banner"]'),
    ).not.toBeNull();
    const lockedButtons =
      lockedNav?.querySelectorAll<HTMLButtonElement>('button[data-mobile-tab]') ?? [];
    expect(lockedButtons[0]?.disabled).toBe(true);
    lockedButtons[0]?.click();
    expect(onChange).toHaveBeenCalledTimes(1);
  });

  it('MobileShell 渲染主滚动容器、Snippet 主内容、吸底子栏与 4-Tab Dock', () => {
    const onTabChange = vi.fn();
    instance = mount(MobileShell, {
      target: host,
      props: {
        activeTab: 'console',
        onTabChange,
        title: '主控台',
        connected: true,
        trackLabel: 'v2-full',
        children: makeRawSnippet('<div data-testid="shell-body">Main Content</div>'),
        subbar: makeRawSnippet('<div data-testid="shell-subbar">Sticky Subbar</div>'),
      },
    });
    flushSync();

    expect(
      host.querySelector('[data-testid="mobile-shell"]')?.getAttribute('data-has-subbar'),
    ).toBe('1');
    expect(host.querySelector('[data-testid="shell-body"]')?.textContent).toBe('Main Content');
    expect(host.querySelector('[data-testid="shell-subbar"]')?.textContent).toBe('Sticky Subbar');
    expect(
      host.querySelectorAll('[data-testid="mobile-bottom-nav"] button[data-mobile-tab]'),
    ).toHaveLength(4);
    expect(host.querySelector('[data-testid="mobile-scroll-edge-bottom"]')).not.toBeNull();
  });

  it('MobileBottomDock 采用纯圆药丸、支持拖拽掠过高亮与越界外框橡胶变形及还原', () => {
    vi.useFakeTimers();
    const tabOrder = ['console', 'eq_community', 'device_hub', 'settings'];
    const rectSpy = vi
      .spyOn(HTMLElement.prototype, 'getBoundingClientRect')
      .mockImplementation(function (this: HTMLElement) {
        if (this.dataset.liquidSegmentSlot === 'mobile-bottom-dock') {
          return {
            left: 0,
            top: 0,
            width: 348,
            height: 52,
            right: 348,
            bottom: 52,
            x: 0,
            y: 0,
            toJSON: () => ({}),
          } as DOMRect;
        }
        const segId = this.dataset.segmentId;
        const idx = segId ? tabOrder.indexOf(segId) : -1;
        if (idx >= 0) {
          const left = idx * 88;
          return {
            left,
            top: 0,
            width: 84,
            height: 52,
            right: left + 84,
            bottom: 52,
            x: left,
            y: 0,
            toJSON: () => ({}),
          } as DOMRect;
        }
        return {
          left: 0,
          top: 0,
          width: 0,
          height: 0,
          right: 0,
          bottom: 0,
          x: 0,
          y: 0,
          toJSON: () => ({}),
        } as DOMRect;
      });

    try {
      glassStore.applyFromPreferences('liquid', 'balanced');
      const onChange = vi.fn();
      instance = mount(MobileBottomDock, {
        target: host,
        props: {
          activeTab: 'console',
          onChange,
          locked: false,
        },
      });
      flushSync();

      const nav = host.querySelector<HTMLElement>('[data-testid="mobile-bottom-nav"]');
      const track = nav?.querySelector<HTMLElement>(
        '[data-liquid-segment-slot="mobile-bottom-dock"]',
      );
      const tabButtons = Array.from(
        nav?.querySelectorAll<HTMLButtonElement>('button[data-mobile-tab]') ?? [],
      );

      expect(nav).not.toBeNull();
      expect(track).not.toBeNull();
      expect(nav?.classList.contains('rounded-full')).toBe(true);
      expect(track?.dataset.variant).toBe('dock');
      expect(tabButtons).toHaveLength(4);
      for (const btn of tabButtons) {
        expect(btn.classList.contains('rounded-full')).toBe(true);
      }

      // 按住第一枚 Tab 并向右拖至第三枚 Tab，验证 preview 实时亮蓝高亮
      track?.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 1,
          button: 0,
          clientX: 42,
          clientY: 26,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(16);
      track?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 1,
          button: 0,
          clientX: 218,
          clientY: 26,
          bubbles: true,
        }),
      );
      flushSync();

      const thirdTab = tabButtons[2];
      const thirdInner = thirdTab?.querySelector<HTMLElement>('[data-highlighted]');
      expect(thirdTab?.dataset.preview).toBe('1');
      expect(thirdInner?.dataset.highlighted).toBe('1');
      expect(thirdInner?.classList.contains('text-accent-cyan')).toBe(true);

      // 继续向左拖过边界，验证外框胶囊触发橡胶形变与右侧锚点
      vi.advanceTimersByTime(16);
      track?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 1,
          button: 0,
          clientX: -90,
          clientY: 26,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(80);
      flushSync();

      expect(nav?.dataset.deformed).toBe('1');
      expect(nav?.style.transform).toContain('translate3d(');
      expect(nav?.style.transform).toContain('scaleX(');
      expect(nav?.style.transformOrigin).toBe('100% 50%');

      // 松手后等待弹簧收敛，验证外框变形完全归零还原
      track?.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 1,
          button: 0,
          clientX: -90,
          clientY: 26,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(2200);
      flushSync();

      expect(nav?.dataset.deformed).toBe('0');
      expect(nav?.style.transform).toBe('');

      // 再次过拉并触发 pointercancel，验证手势中断后不残留选中或形变
      track?.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 2,
          button: 0,
          clientX: 42,
          clientY: 26,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(16);
      track?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 2,
          button: 0,
          clientX: 440,
          clientY: 26,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(80);
      flushSync();
      expect(nav?.dataset.deformed).toBe('1');
      expect(nav?.style.transformOrigin).toBe('0% 50%');

      track?.dispatchEvent(
        new PointerEvent('pointercancel', {
          pointerId: 2,
          button: 0,
          clientX: 440,
          clientY: 26,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(2200);
      flushSync();
      expect(nav?.dataset.deformed).toBe('0');
      expect(nav?.style.transform).toBe('');
      expect(onChange).not.toHaveBeenCalled();
    } finally {
      rectSpy.mockRestore();
      vi.useRealTimers();
    }
  });

  it('MobileBottomSheet 支持向上橡胶阻尼、速度阈值关闭、未达阈值回弹与 closeDisabled 保护', () => {
    vi.useFakeTimers();
    try {
      const onOpenChange = vi.fn();
      instance = mount(MobileBottomSheet, {
        target: host,
        props: {
          open: true,
          onOpenChange,
          title: '连接状态',
          closeDisabled: false,
          children: makeRawSnippet('<p>Sheet Body</p>'),
        },
      });
      flushSync();

      const sheet = document.body.querySelector<HTMLElement>('[data-testid="mobile-bottom-sheet"]');
      const dragRegion = document.body.querySelector<HTMLElement>(
        '[data-testid="mobile-bottom-sheet-drag-region"]',
      );
      expect(sheet).not.toBeNull();
      expect(dragRegion).not.toBeNull();

      // 1. 向上拖动施加橡胶阻尼且不触发关闭
      dragRegion?.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 10,
          button: 0,
          clientY: 300,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(20);
      dragRegion?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 10,
          button: 0,
          clientY: 200,
          bubbles: true,
        }),
      );
      flushSync();

      const upwardOffset = Number(sheet?.dataset.dragOffset ?? '0');
      expect(upwardOffset).toBeLessThan(0);
      expect(upwardOffset).toBeGreaterThan(-10);
      expect(onOpenChange).not.toHaveBeenCalled();

      // 松手后启动弹簧回弹并归零
      dragRegion?.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 10,
          button: 0,
          clientY: 200,
          bubbles: true,
        }),
      );
      flushSync();
      expect(sheet?.dataset.rebounding).toBe('1');

      vi.advanceTimersByTime(1200);
      flushSync();
      expect(sheet?.dataset.rebounding).toBe('0');
      expect(Number(sheet?.dataset.dragOffset ?? '0')).toBe(0);

      // 2. 向下缓慢短距离拖动（< 88px 且速度低）不关闭，触发弹簧回弹并收敛至 0
      dragRegion?.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 11,
          button: 0,
          clientY: 200,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(300);
      dragRegion?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 11,
          button: 0,
          clientY: 245,
          bubbles: true,
        }),
      );
      flushSync();
      expect(Number(sheet?.dataset.dragOffset ?? '0')).toBe(45);

      dragRegion?.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 11,
          button: 0,
          clientY: 245,
          bubbles: true,
        }),
      );
      flushSync();
      expect(onOpenChange).not.toHaveBeenCalled();
      expect(sheet?.dataset.rebounding).toBe('1');

      vi.advanceTimersByTime(1200);
      flushSync();
      expect(sheet?.dataset.rebounding).toBe('0');
      expect(Number(sheet?.dataset.dragOffset ?? '0')).toBe(0);

      // 3. 向下快速轻扫达到速度阈值（>= 32px 且 vy >= 520 px/s）触发关闭
      dragRegion?.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 12,
          button: 0,
          clientY: 200,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(40);
      dragRegion?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 12,
          button: 0,
          clientY: 242,
          bubbles: true,
        }),
      );
      flushSync();
      dragRegion?.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 12,
          button: 0,
          clientY: 242,
          bubbles: true,
        }),
      );
      flushSync();
      expect(onOpenChange).toHaveBeenCalledWith(false);

      // 4. closeDisabled=true 时严格拦截下拉手势与关闭
      void unmount(instance);
      onOpenChange.mockClear();
      instance = mount(MobileBottomSheet, {
        target: host,
        props: {
          open: true,
          onOpenChange,
          title: '固件升级中',
          closeDisabled: true,
          children: makeRawSnippet('<p>Locked</p>'),
        },
      });
      flushSync();

      const lockedSheet = document.body.querySelector<HTMLElement>(
        '[data-testid="mobile-bottom-sheet"]',
      );
      const lockedDragRegion = document.body.querySelector<HTMLElement>(
        '[data-testid="mobile-bottom-sheet-drag-region"]',
      );
      lockedDragRegion?.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 13,
          button: 0,
          clientY: 200,
          bubbles: true,
        }),
      );
      vi.advanceTimersByTime(30);
      lockedDragRegion?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 13,
          button: 0,
          clientY: 360,
          bubbles: true,
        }),
      );
      lockedDragRegion?.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 13,
          button: 0,
          clientY: 360,
          bubbles: true,
        }),
      );
      flushSync();

      expect(lockedSheet?.dataset.dragging).toBe('0');
      expect(Number(lockedSheet?.dataset.dragOffset ?? '0')).toBe(0);
      expect(onOpenChange).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it('MobileBottomSheet 渲染内容并在 closeDisabled 锁定时拒绝关闭', () => {
    const onOpenChange = vi.fn();
    instance = mount(MobileBottomSheet, {
      target: host,
      props: {
        open: true,
        onOpenChange,
        title: '设备状态详情',
        closeDisabled: false,
        children: makeRawSnippet('<p data-testid="sheet-inner">BLE Ready</p>'),
      },
    });
    flushSync();

    const closeBtn = document.body.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-bottom-sheet-close"]',
    );
    expect(document.body.querySelector('[data-testid="sheet-inner"]')?.textContent).toBe(
      'BLE Ready',
    );
    expect(closeBtn).not.toBeNull();
    closeBtn?.click();
    flushSync();
    expect(onOpenChange).toHaveBeenCalledWith(false);

    void unmount(instance);
    onOpenChange.mockClear();

    instance = mount(MobileBottomSheet, {
      target: host,
      props: {
        open: true,
        onOpenChange,
        title: '固件升级进行中',
        closeDisabled: true,
        children: makeRawSnippet('<p>Hold connection</p>'),
      },
    });
    flushSync();

    const lockedClose = document.body.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-bottom-sheet-close"]',
    );
    expect(lockedClose?.disabled).toBe(true);
    lockedClose?.click();
    flushSync();
    expect(onOpenChange).not.toHaveBeenCalled();
  });
});

describe('MobileBandInspector 与 MobilePeqWorkbench 触控交互', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    eqWorkbenchStore.resetFlat();
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
  });

  it('MobileBandInspector 完整支持 6 滤波器切换、对数滑块、44px 步进器与直输校验', () => {
    const onUpdate = vi.fn();
    const onToggleEnabled = vi.fn();
    const onReset = vi.fn();
    const onRemove = vi.fn();

    instance = mount(MobileBandInspector, {
      target: host,
      props: {
        band: makeBand({ freq_hz: 200, gain_db: 1.5, q: 1.0, filter_type: 'Peaking' }),
        bandIndex: 2,
        totalBands: 8,
        onUpdate,
        onToggleEnabled,
        onReset,
        onRemove,
      },
    });

    // 6 枚滤波器胶囊单行渲染
    const filterButtons = host.querySelectorAll<HTMLButtonElement>(
      '[data-testid="inspector-filter-types"] button',
    );
    expect(filterButtons).toHaveLength(6);
    expect(Array.from(filterButtons).map((b) => b.textContent?.trim())).toEqual([
      'PK',
      'LS',
      'HS',
      'LP',
      'HP',
      'OFF',
    ]);

    // 切换滤波器至 LowShelf
    filterButtons[1]?.click();
    expect(onUpdate).toHaveBeenCalledWith({ filter_type: 'LowShelf' }, true);

    // 步进器：Gain +0.1 / Freq +2% / Q +0.05
    onUpdate.mockClear();
    host.querySelector<HTMLButtonElement>('[data-testid="inspector-gain-inc"]')?.click();
    expect(onUpdate).toHaveBeenCalledWith({ gain_db: 1.6 }, true);

    onUpdate.mockClear();
    host.querySelector<HTMLButtonElement>('[data-testid="inspector-freq-inc"]')?.click();
    expect(onUpdate).toHaveBeenCalledWith({ freq_hz: 204 }, true);

    onUpdate.mockClear();
    host.querySelector<HTMLButtonElement>('[data-testid="inspector-q-inc"]')?.click();
    expect(onUpdate).toHaveBeenCalledWith({ q: 1.05 }, true);

    // Gain 滑块在 ±0.2 dB 内吸附至 0 dB
    onUpdate.mockClear();
    const gainRange = host.querySelector<HTMLInputElement>(
      '[data-testid="inspector-gain-slider"] input[type="range"]',
    );
    expect(gainRange).not.toBeNull();
    if (gainRange) {
      gainRange.value = '0.15';
      gainRange.dispatchEvent(new Event('input', { bubbles: true }));
    }
    expect(onUpdate).toHaveBeenCalledWith({ gain_db: 0 }, false);

    // Log10 Freq 滑块：1/3 位置精确对应 200 Hz
    onUpdate.mockClear();
    const freqRange = host.querySelector<HTMLInputElement>(
      '[data-testid="inspector-freq-slider"] input[type="range"]',
    );
    expect(freqRange).not.toBeNull();
    if (freqRange) {
      freqRange.value = String(Math.round(LOG_SLIDER_RESOLUTION / 3));
      freqRange.dispatchEvent(new Event('input', { bubbles: true }));
    }
    expect(onUpdate).toHaveBeenCalledWith({ freq_hz: 200 }, false);

    // 点击频率值胶囊直接输入合法 Hz
    onUpdate.mockClear();
    host.querySelector<HTMLButtonElement>('[data-testid="inspector-freq-value"]')?.click();
    flushSync();
    const freqInput = host.querySelector<HTMLInputElement>('[data-testid="inspector-freq-input"]');
    expect(freqInput).not.toBeNull();
    if (freqInput) {
      freqInput.value = '1250';
      freqInput.dispatchEvent(new Event('input', { bubbles: true }));
      freqInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
      flushSync();
    }
    expect(onUpdate).toHaveBeenCalledWith({ freq_hz: 1250 }, true);

    // 归零与删除回调
    host.querySelector<HTMLButtonElement>('[data-testid="inspector-reset-band"]')?.click();
    expect(onReset).toHaveBeenCalledTimes(1);
    host.querySelector<HTMLButtonElement>('[data-testid="inspector-delete-band"]')?.click();
    expect(onRemove).toHaveBeenCalledTimes(1);

    // 仅剩 1 段时禁删
    void unmount(instance);
    instance = mount(MobileBandInspector, {
      target: host,
      props: {
        band: makeBand(),
        bandIndex: 0,
        totalBands: 1,
        onUpdate,
        onToggleEnabled,
        onReset,
        onRemove,
      },
    });
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="inspector-delete-band"]')?.disabled,
    ).toBe(true);
  });

  it('MobilePeqWorkbench 支持 18 段胶囊轨、分段切换官方社区与防削波余量抽屉', () => {
    const eighteenBands = buildBandTemplate(18);
    eighteenBands[0] = { ...eighteenBands[0], gain_db: 4.5 };

    const onSelectBand = vi.fn();
    const onApplyTemplate = vi.fn();
    const onPreGainChange = vi.fn();
    const onToggleAb = vi.fn();
    const onWriteToDevice = vi.fn();

    instance = mount(MobilePeqWorkbench, {
      target: host,
      props: {
        bands: eighteenBands,
        preGainDb: 0,
        selectedBandIndex: 0,
        maxBands: 18,
        hardwareBandLimit: 18,
        canEditPeq: true,
        dirty: true,
        onSelectBand,
        onApplyBandCountTemplate: onApplyTemplate,
        onPreGainChange,
        onToggleAb,
        onWriteToDevice,
        chart: makeRawSnippet('<div data-testid="mock-fr-chart">FR Canvas</div>'),
        community: makeRawSnippet('<div data-testid="mock-community">Community Feed</div>'),
      },
    });

    // 18 枚频段胶囊与吸顶图表、聚焦单段卡同屏就绪，且社区列表不竖向堆叠
    expect(host.querySelector('[data-testid="mobile-peq-chart-sticky"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="mock-fr-chart"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="mock-community"]')).toBeNull();
    const pills = host.querySelectorAll<HTMLButtonElement>(
      '[data-testid="mobile-peq-band-pills"] button[data-band-pill]',
    );
    expect(pills).toHaveLength(18);

    // 点击第 10 段胶囊触发选中
    pills[9]?.click();
    expect(onSelectBand).toHaveBeenCalledWith(9);

    // 4.5 dB 提升 + 0 dB 前置余量应触发削波预警并支持一键对齐建议值（<= 0.0 dB）
    const headroomBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-peq-headroom-btn"]',
    );
    expect(headroomBtn?.dataset.clipping).toBe('1');
    headroomBtn?.click();
    flushSync();

    const applySuggestedBtn = document.body.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-peq-apply-suggested-pregain"]',
    );
    expect(applySuggestedBtn).not.toBeNull();
    applySuggestedBtn?.click();
    expect(onPreGainChange).toHaveBeenCalledTimes(1);
    const suggestedDb = onPreGainChange.mock.calls[0]?.[0] as number;
    expect(suggestedDb).toBeLessThanOrEqual(0);
    expect(suggestedDb).toBeLessThan(-3);

    // A/B 对比与写入按钮
    host.querySelector<HTMLButtonElement>('[data-testid="mobile-peq-ab-btn"]')?.click();
    expect(onToggleAb).toHaveBeenCalledTimes(1);
    host.querySelector<HTMLButtonElement>('[data-testid="mobile-peq-write-btn"]')?.click();
    expect(onWriteToDevice).toHaveBeenCalledTimes(1);

    // 切换至官方社区视图：仅展示社区面板，隐藏调音台吸顶画布
    const communityTabBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-peq-mode-segment"] button[data-segment-id="community"]',
    );
    communityTabBtn?.click();
    flushSync();
    expect(host.querySelector('[data-testid="mock-community"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="mobile-peq-chart-sticky"]')).toBeNull();
  });

  it('parsePreviewPlatformQuery 正确解析 ios_mobile / android_mobile / tablet 与非法参数', () => {
    expect(parsePreviewPlatformQuery('?mm3a_platform=ios_mobile')).toEqual(
      PLATFORM_CAPABILITY_MATRIX.ios,
    );
    expect(parsePreviewPlatformQuery('?mm3a_platform=android_mobile')).toEqual(
      PLATFORM_CAPABILITY_MATRIX.android,
    );
    expect(parsePreviewPlatformQuery('?mm3a_platform=tablet')?.formFactor).toBe('mobile');
    expect(parsePreviewPlatformQuery('?mm3a_platform=unknown')).toBeNull();
    expect(parsePreviewPlatformQuery('')).toBeNull();
  });

  it('EqFrequencyChart 触控模式提供 r=22 命中圆、+44px 触控 HUD 与双指捏合调 Q 单次入 Undo 栈', () => {
    eqWorkbenchStore.resetFlat();
    eqWorkbenchStore.selectBand(0);
    const initialQ = eqWorkbenchStore.bands[0]?.q ?? 1.0;

    instance = mount(EqFrequencyChart, {
      target: host,
      props: {
        touchMode: true,
      },
    });
    flushSync();

    const hitCircles = host.querySelectorAll<SVGCircleElement>('circle[data-touch-hit-target]');
    expect(hitCircles.length).toBe(eqWorkbenchStore.bands.length);
    expect(hitCircles[0]?.getAttribute('r')).toBe('22');

    const svg = host.querySelector<SVGSVGElement>('[data-testid="eq-chart-svg"]');
    expect(svg).not.toBeNull();
    if (svg) {
      svg.getBoundingClientRect = () =>
        ({
          left: 0,
          top: 0,
          width: 420,
          height: 210,
          right: 420,
          bottom: 210,
          x: 0,
          y: 0,
          toJSON: () => ({}),
        }) as DOMRect;
    }

    // 触控按下节点 0 应显示防指腹遮挡悬浮 HUD
    const band0Circle = host.querySelector<SVGCircleElement>('circle[data-touch-hit-target="0"]');
    const firstNode = band0Circle?.parentElement;
    expect(firstNode).not.toBeNull();
    firstNode?.dispatchEvent(
      new PointerEvent('pointerdown', {
        pointerId: 1,
        pointerType: 'touch',
        clientX: 40,
        clientY: 110,
        bubbles: true,
      }),
    );
    flushSync();
    expect(host.querySelector('[data-testid="eq-touch-drag-hud"]')).not.toBeNull();

    const activeIdx = eqWorkbenchStore.selectedBandIndex;
    const baseQ = eqWorkbenchStore.bands[activeIdx]?.q ?? initialQ;

    // 第二指按下进入双指捏合调 Q，捏合变窄增大 Q 值，松手单次进入 Undo 栈
    svg?.dispatchEvent(
      new PointerEvent('pointerdown', {
        pointerId: 2,
        pointerType: 'touch',
        clientX: 240,
        clientY: 110,
        bubbles: true,
      }),
    );
    flushSync();
    expect(
      host.querySelector('[data-testid="eq-touch-drag-hud"]')?.getAttribute('data-pinching'),
    ).toBe('1');

    svg?.dispatchEvent(
      new PointerEvent('pointermove', {
        pointerId: 2,
        pointerType: 'touch',
        clientX: 140,
        clientY: 110,
        bubbles: true,
      }),
    );
    flushSync();

    const pinchedQ = eqWorkbenchStore.bands[activeIdx]?.q ?? baseQ;
    expect(pinchedQ).toBeGreaterThan(baseQ);

    svg?.dispatchEvent(
      new PointerEvent('pointerup', { pointerId: 2, pointerType: 'touch', bubbles: true }),
    );
    svg?.dispatchEvent(
      new PointerEvent('pointerup', { pointerId: 1, pointerType: 'touch', bubbles: true }),
    );
    flushSync();

    expect(host.querySelector('[data-testid="eq-touch-drag-hud"]')).toBeNull();
    expect(eqWorkbenchStore.canUndo).toBe(true);
    eqWorkbenchStore.undo();
    expect(eqWorkbenchStore.bands[activeIdx]?.q).toBeCloseTo(baseQ, 2);
  });

  it('AppModal 在移动端形态下自动切换为贴底 MobileBottomSheet 并保留 closeDisabled 锁', () => {
    const prevSnapshot = deviceStore.snapshot;
    deviceStore.snapshot = {
      ...prevSnapshot,
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    };

    const onOpenChange = vi.fn();
    try {
      instance = mount(AppModal, {
        target: host,
        props: {
          open: true,
          onOpenChange,
          title: '危险操作确认',
          closeDisabled: true,
          children: makeRawSnippet('<p>Locked content</p>'),
        },
      });
      flushSync();

      const sheet = document.body.querySelector('[data-ui-primitive="mobile-bottom-sheet"]');
      expect(sheet).not.toBeNull();
      expect(sheet?.getAttribute('data-close-disabled')).toBe('1');
    } finally {
      deviceStore.snapshot = prevSnapshot;
    }
  });

  it('MobilePeqWorkbench 在 Stock125 下锁定超限段数与临时写入，并在 V2Full 无损保留用户参数', () => {
    const prevSnapshot = deviceStore.snapshot;
    const prevModes = { ...deviceStore.switchPersistenceModes };
    try {
      // Stock125：8 段上限 + 仅持久化写入
      deviceStore.snapshot = {
        ...createDisconnectedSnapshot(),
        connected: true,
        firmwareTrack: 'Stock125',
        transportMode: 'ble_gatt',
        capabilities: { ...prevSnapshot.capabilities, track: 'Stock125', max_peq_bands: 8 },
      };
      deviceStore.setSwitchPersistenceMode('peq_profile', 'temporary');
      instance = mount(MobilePeqWorkbench, { target: host, props: { hardwareBandLimit: 8 } });
      host.querySelector<HTMLButtonElement>('[data-testid="mobile-peq-template-trigger"]')?.click();
      flushSync();
      for (const count of [10, 12, 16, 18]) {
        const btn = document.body.querySelector<HTMLButtonElement>(
          `[data-template-count="${count}"]`,
        );
        expect(btn?.disabled).toBe(true);
      }
      expect(
        document.body.querySelector<HTMLButtonElement>('[data-template-count="8"]')?.disabled,
      ).toBe(false);
      host.querySelector<HTMLButtonElement>('[data-testid="mobile-peq-headroom-btn"]')?.click();
      flushSync();
      const buttons = [
        ...document.body.querySelectorAll<HTMLButtonElement>(
          '[data-testid="mobile-peq-headroom-sheet"] button',
        ),
      ];
      const tempBtn = buttons.find((b) => b.textContent?.includes('临时'));
      const persistBtn = buttons.find((b) => b.textContent?.includes('持久'));
      expect(tempBtn?.getAttribute('aria-pressed')).toBe('true');
      expect(persistBtn?.getAttribute('aria-pressed')).toBe('false');
      persistBtn?.click();
      flushSync();
      expect(deviceStore.getSwitchPersistenceMode('peq_profile')).toBe('persistent');
      void unmount(instance);
      instance = null;

      // V2Full：编辑第 1 段增益与 preGainDb 后切换段数模板无损保留
      deviceStore.snapshot = {
        ...createDisconnectedSnapshot(),
        connected: true,
        firmwareTrack: 'V2Full',
        transportMode: 'ble_gatt',
        capabilities: { ...prevSnapshot.capabilities, track: 'V2Full', max_peq_bands: 18 },
      };
      eqWorkbenchStore.syncFromDevice(buildBandTemplate(8), -3.5, true);
      eqWorkbenchStore.updateBand(0, { gain_db: 4.5, freq_hz: 88 }, true);
      instance = mount(MobilePeqWorkbench, { target: host, props: { hardwareBandLimit: 18 } });
      host.querySelector<HTMLButtonElement>('[data-testid="mobile-peq-template-trigger"]')?.click();
      flushSync();
      document.body.querySelector<HTMLButtonElement>('[data-template-count="12"]')?.click();
      flushSync();
      expect(eqWorkbenchStore.bands).toHaveLength(12);
      expect(eqWorkbenchStore.bands[0]?.gain_db).toBe(4.5);
      expect(eqWorkbenchStore.bands[0]?.freq_hz).toBe(88);
      expect(eqWorkbenchStore.preGainDb).toBe(-3.5);
    } finally {
      deviceStore.snapshot = prevSnapshot;
      deviceStore.switchPersistenceModes = prevModes;
    }
  });
});
