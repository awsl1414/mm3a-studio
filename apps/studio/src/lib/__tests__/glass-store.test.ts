import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BOOT_HINT_STORAGE_KEY, readBootHint } from '../boot-hint';
import { BUILTIN_THEME_PALETTES } from '../constants';
import { I18nStore } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import {
  DEFAULT_GLASS_INTENSITY,
  DEFAULT_GLASS_MODE,
  DEFAULT_POPOVER_CORNER_RADIUS_PX,
  GlassStore,
} from '../stores/glass.svelte';
import { LogsStore } from '../stores/logs.svelte';
import { ThemeStore } from '../stores/theme.svelte';
import type { StudioTransport } from '../transport';
import type {
  ActionNotice,
  LiquidGlassApplyRequest,
  LiquidGlassCapabilitiesDto,
  ThemeBaseScheme,
} from '../types';

function withTransportOverrides(
  base: MockStudioTransport,
  overrides: Partial<StudioTransport>,
): StudioTransport {
  const wrapped = Object.create(base) as StudioTransport;
  return Object.assign(wrapped, overrides);
}

describe('GlassStore 正交液态玻璃状态、持久化与原生降级边界', () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute('data-glass');
    document.documentElement.removeAttribute('data-glass-intensity');
    document.documentElement.removeAttribute('data-native-glass');
    document.documentElement.removeAttribute('data-theme');
    document.documentElement.classList.remove('dark');
    document.documentElement.style.colorScheme = '';
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('默认初始化为 liquid + balanced 并正确同步 DOM dataset', () => {
    const store = new GlassStore({ logs: new LogsStore() });
    store.hydrateFromStorage();

    expect(store.mode).toBe(DEFAULT_GLASS_MODE);
    expect(store.intensity).toBe(DEFAULT_GLASS_INTENSITY);
    expect(document.documentElement.dataset.glass).toBe('liquid');
    expect(document.documentElement.dataset.glassIntensity).toBe('balanced');
    expect(document.documentElement.dataset.nativeGlass).toBe('0');
  });

  it('切换模式与强度会写入 boot-hint 并通知宿主 L1 持久化，支持重新水合与损坏回退', () => {
    const notices: ActionNotice[] = [];
    const prefChanges: Array<[string, string]> = [];
    const store = new GlassStore({
      logs: new LogsStore(),
      onNotice: (notice) => notices.push(notice),
      onPreferencesChanged: (mode, intensity) => prefChanges.push([mode, intensity]),
    });

    store.setMode('frosted');
    store.setMode('frosted'); // 幂等重复设置不产生冗余通知
    store.setIntensity('vivid');

    expect(notices).toEqual([
      { kind: 'glass_mode_changed', mode: 'frosted' },
      { kind: 'glass_intensity_changed', intensity: 'vivid' },
    ]);
    expect(prefChanges).toEqual([
      ['frosted', 'balanced'],
      ['frosted', 'vivid'],
    ]);
    expect(document.documentElement.dataset.glass).toBe('frosted');
    expect(document.documentElement.dataset.glassIntensity).toBe('vivid');

    const hint = readBootHint();
    expect(hint?.glassMode).toBe('frosted');
    expect(hint?.glassIntensity).toBe('vivid');

    const rehydrated = new GlassStore({ logs: new LogsStore() });
    rehydrated.hydrateFromStorage();
    expect(rehydrated.mode).toBe('frosted');
    expect(rehydrated.intensity).toBe('vivid');

    // 非 JSON 纯字符串或损坏内容均安全回退默认值
    window.localStorage.setItem(BOOT_HINT_STORAGE_KEY, 'off');
    rehydrated.hydrateFromStorage();
    expect(rehydrated.mode).toBe('liquid');
    expect(rehydrated.intensity).toBe('balanced');

    window.localStorage.setItem(BOOT_HINT_STORAGE_KEY, '{broken-json');
    rehydrated.hydrateFromStorage();
    expect(rehydrated.mode).toBe('liquid');
    expect(rehydrated.intensity).toBe('balanced');
  });

  it('跨窗口通过宿主偏好广播 applyFromPreferences 实时同步双窗材质且不触发写 RPC 环路', async () => {
    const base = new MockStudioTransport('V2Full');
    const getCapsSpy = vi.fn(
      async (): Promise<LiquidGlassCapabilitiesDto> => ({
        nativeSupported: true,
        active: false,
        backend: 'macos-ns-glass-effect',
        platform: 'macos',
      }),
    );
    const applySpy = vi.fn(
      async (req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> => ({
        nativeSupported: true,
        active: req.enabled && req.mode !== 'off',
        backend: 'macos-ns-glass-effect',
        platform: 'macos',
      }),
    );
    const macosTransport = withTransportOverrides(base, {
      getLiquidGlassCapabilities: getCapsSpy,
      applyWindowLiquidGlass: applySpy,
    });

    const store = new GlassStore({ logs: new LogsStore() });
    store.hydrateFromStorage();
    await store.attachTransport(macosTransport);
    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(applySpy).toHaveBeenCalledWith(
      expect.objectContaining({
        colorScheme: 'light',
      }),
    );

    store.applyFromPreferences('off', 'subtle');
    await Promise.resolve();

    expect(store.mode).toBe('off');
    expect(store.intensity).toBe('subtle');
    expect(document.documentElement.dataset.glass).toBe('off');
    expect(document.documentElement.dataset.glassIntensity).toBe('subtle');
    // 跨窗仅刷新只读能力，不得重复下发 applyWindowLiquidGlass 引发循环
    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(getCapsSpy).toHaveBeenCalledTimes(2);

    store.destroy();
  });

  it('在 macOS 原生能力可用时自动同步模式、强度与主题明暗到 applyWindowLiquidGlass', async () => {
    vi.useFakeTimers();
    let currentScheme: ThemeBaseScheme = 'dark';
    let currentTint = '#0b0e17';
    const logs = new LogsStore();
    const store = new GlassStore({
      logs,
      getThemeContext: () => ({ colorScheme: currentScheme, tintHex: currentTint }),
    });
    const base = new MockStudioTransport('V2Full');
    const appliedCalls: LiquidGlassApplyRequest[] = [];

    const macosTransport = withTransportOverrides(base, {
      getLiquidGlassCapabilities: vi.fn(
        async (): Promise<LiquidGlassCapabilitiesDto> => ({
          nativeSupported: true,
          active: true,
          backend: 'macos-ns-glass-effect',
          platform: 'macos',
        }),
      ),
      applyWindowLiquidGlass: vi.fn(
        async (req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> => {
          appliedCalls.push(req);
          return {
            nativeSupported: true,
            active: req.enabled && req.mode !== 'off',
            backend: 'macos-ns-glass-effect',
            platform: 'macos',
          };
        },
      ),
    });

    await store.attachTransport(macosTransport);
    expect(store.capabilities.nativeSupported).toBe(true);
    expect(store.capabilities.active).toBe(true);
    expect(document.documentElement.dataset.nativeGlass).toBe('1');
    expect(appliedCalls).toHaveLength(1);
    expect(DEFAULT_POPOVER_CORNER_RADIUS_PX).toBe(26);
    expect(appliedCalls[0]).toEqual({
      enabled: true,
      mode: 'liquid',
      intensity: 'balanced',
      colorScheme: 'dark',
      tintHex: '#0b0e17',
      cornerRadius: DEFAULT_POPOVER_CORNER_RADIUS_PX,
      followSystem: false,
    });

    // 连续切换强度应防抖合并，仅发送最终档位
    store.setIntensity('subtle');
    store.setIntensity('vivid');
    expect(appliedCalls).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(60);
    expect(appliedCalls).toHaveLength(2);
    expect(appliedCalls[1]).toMatchObject({
      mode: 'liquid',
      intensity: 'vivid',
      colorScheme: 'dark',
    });

    // 主题明暗切换后自动防抖同步 light + 新背景着色
    const sakuraBg = BUILTIN_THEME_PALETTES['sakura-sky'].light.bg;
    currentScheme = 'light';
    currentTint = sakuraBg;
    store.notifyThemeChanged();
    await vi.advanceTimersByTimeAsync(60);
    expect(appliedCalls).toHaveLength(3);
    expect(appliedCalls[2]).toMatchObject({
      mode: 'liquid',
      intensity: 'vivid',
      colorScheme: 'light',
      tintHex: sakuraBg,
    });

    // 重复通知相同主题状态应被签名去重，不发冗余 IPC
    store.notifyThemeChanged();
    await vi.advanceTimersByTimeAsync(60);
    expect(appliedCalls).toHaveLength(3);

    // 切换至 off 立即同步并复位 data-native-glass
    store.setMode('off');
    await Promise.resolve();
    await Promise.resolve();
    expect(appliedCalls).toHaveLength(4);
    expect(appliedCalls[3]).toMatchObject({ enabled: false, mode: 'off' });
    expect(document.documentElement.dataset.nativeGlass).toBe('0');

    store.destroy();
  });

  it('原生探测失败时优雅回退至 web-liquid-glass 并记录告警日志而不阻断界面', async () => {
    const logs = new LogsStore();
    const store = new GlassStore({ logs });
    const base = new MockStudioTransport('V2Full');

    const failingTransport = withTransportOverrides(base, {
      getLiquidGlassCapabilities: vi.fn(async () => {
        throw new Error('bridge unavailable');
      }),
    });

    await store.attachTransport(failingTransport);

    expect(store.capabilities.nativeSupported).toBe(false);
    expect(store.capabilities.active).toBe(false);
    expect(store.capabilities.backend).toBe('web-liquid-glass');
    expect(store.nativeSyncError).toBe('bridge unavailable');
    expect(document.documentElement.dataset.nativeGlass).toBe('0');
    expect(logs.entries.some((entry) => entry.source === 'GLASS' && entry.level === 'WARN')).toBe(
      true,
    );

    store.destroy();
  });

  it('ThemeStore 跟随系统明暗热切换与手动切主题自动联动原生窗口玻璃同步', async () => {
    vi.useFakeTimers();
    let mockDark = false;
    const listeners = new Set<() => void>();
    const originalMatchMedia = window.matchMedia;

    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: (query: string) => ({
        matches:
          query === '(prefers-color-scheme: dark)'
            ? mockDark
            : query === '(prefers-color-scheme: light)'
              ? !mockDark
              : false,
        media: query,
        addEventListener: (_type: string, cb: () => void) => listeners.add(cb),
        removeEventListener: (_type: string, cb: () => void) => listeners.delete(cb),
      }),
    });

    const logs = new LogsStore();
    let glass: GlassStore | null = null;
    const theme = new ThemeStore({
      logs,
      i18n: new I18nStore(),
      onThemeApplied: (immediate) => glass?.notifyThemeChanged(immediate),
    });
    glass = new GlassStore({
      logs,
      getThemeContext: () => {
        const palette = theme.getActivePalette();
        return {
          colorScheme: palette.scheme,
          tintHex: palette.tokens.bg,
          followSystem: theme.appearanceMode === 'system',
        };
      },
    });

    const appliedCalls: LiquidGlassApplyRequest[] = [];
    const base = new MockStudioTransport('V2Full');
    const macosTransport = withTransportOverrides(base, {
      getLiquidGlassCapabilities: vi.fn(
        async (): Promise<LiquidGlassCapabilitiesDto> => ({
          nativeSupported: true,
          active: true,
          backend: 'macos-ns-glass-effect',
          platform: 'macos',
        }),
      ),
      applyWindowLiquidGlass: vi.fn(
        async (req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> => {
          appliedCalls.push(req);
          return {
            nativeSupported: true,
            active: req.enabled && req.mode !== 'off',
            backend: 'macos-ns-glass-effect',
            platform: 'macos',
          };
        },
      ),
    });

    try {
      const sakuraLightBg = BUILTIN_THEME_PALETTES['sakura-sky'].light.bg;
      const sakuraDarkBg = BUILTIN_THEME_PALETTES['sakura-sky'].dark.bg;
      const starlightDarkBg = BUILTIN_THEME_PALETTES['starlight-monitor'].dark.bg;

      theme.hydrateFromStorage('main');
      await glass.attachTransport(macosTransport);
      expect(appliedCalls).toHaveLength(1);
      expect(appliedCalls[0]).toMatchObject({
        colorScheme: 'light',
        tintHex: sakuraLightBg,
        followSystem: true,
      });

      // OS 切换至暗色：保持 sakura-sky 主题家族不变，极性自动切为 dark 并联动同步原生玻璃（保持 followSystem: true）
      mockDark = true;
      for (const cb of listeners) cb();
      await vi.advanceTimersByTimeAsync(60);
      expect(theme.theme).toBe('sakura-sky');
      expect(theme.resolvedScheme).toBe('dark');
      expect(appliedCalls).toHaveLength(2);
      expect(appliedCalls[1]).toMatchObject({
        colorScheme: 'dark',
        tintHex: sakuraDarkBg,
        followSystem: true,
      });

      // 切换主题家族至 starlight-monitor：appearanceMode 仍保持 system（followSystem: true）
      theme.selectTheme('starlight-monitor');
      await vi.advanceTimersByTimeAsync(60);
      expect(theme.appearanceMode).toBe('system');
      expect(appliedCalls).toHaveLength(3);
      expect(appliedCalls[2]).toMatchObject({
        colorScheme: 'dark',
        tintHex: starlightDarkBg,
        followSystem: true,
      });

      // 手动锁定浅色：followSystem 转为 false 并同步原生玻璃 Aqua，保持 starlight-monitor 不变
      theme.setAppearanceMode('light');
      await vi.advanceTimersByTimeAsync(60);
      expect(theme.theme).toBe('starlight-monitor');
      expect(appliedCalls).toHaveLength(4);
      expect(appliedCalls[3]).toMatchObject({
        colorScheme: 'light',
        tintHex: BUILTIN_THEME_PALETTES['starlight-monitor'].light.bg,
        followSystem: false,
      });

      // 从手动浅色切回跟随系统（OS 为浅色）：即便 colorScheme 未变，followSystem 变化也必须触发一次原生解钉同步
      mockDark = false;
      theme.setAppearanceMode('system');
      await vi.advanceTimersByTimeAsync(60);
      expect(appliedCalls).toHaveLength(5);
      expect(appliedCalls[4]).toMatchObject({
        colorScheme: 'light',
        followSystem: true,
      });
    } finally {
      glass.destroy();
      theme.destroy();
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: originalMatchMedia,
      });
    }
  });

  it('macOS Tauri 冷启动水合默认保持 data-native-glass="1" 并跳过冗余首帧重施，不支持时平滑降级', async () => {
    const originalTauriInternals = window.__TAURI_INTERNALS__;
    const originalUaDesc = Object.getOwnPropertyDescriptor(window.navigator, 'userAgent');
    window.__TAURI_INTERNALS__ = {};
    Object.defineProperty(window.navigator, 'userAgent', {
      configurable: true,
      get: () => 'Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15',
    });

    try {
      const store = new GlassStore({
        logs: new LogsStore(),
        getThemeContext: () => ({
          colorScheme: 'light',
          tintHex: BUILTIN_THEME_PALETTES['sakura-sky'].light.bg,
          followSystem: true,
        }),
      });
      // 水合阶段立即保持 data-native-glass="1"，避免 0 -> 1 突透闪烁
      store.hydrateFromStorage();
      expect(document.documentElement.dataset.nativeGlass).toBe('1');

      const base = new MockStudioTransport('V2Full');
      const applySpy = vi.fn(
        async (req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> => ({
          nativeSupported: true,
          active: req.enabled && req.mode !== 'off',
          backend: 'macos-ns-glass-effect',
          platform: 'macos',
        }),
      );
      const macosTransport = withTransportOverrides(base, {
        getLiquidGlassCapabilities: vi.fn(
          async (): Promise<LiquidGlassCapabilitiesDto> => ({
            nativeSupported: true,
            active: true,
            backend: 'macos-ns-glass-effect',
            platform: 'macos',
          }),
        ),
        applyWindowLiquidGlass: applySpy,
      });

      // 与宿主冷启动默认配置（liquid + balanced + followSystem）一致时跳过冗余二次 apply
      await store.attachTransport(macosTransport);
      expect(document.documentElement.dataset.nativeGlass).toBe('1');
      expect(applySpy).not.toHaveBeenCalled();

      // 若探测结果报告不支持原生玻璃，立即优雅降级为 "0"
      const fallbackTransport = withTransportOverrides(base, {
        getLiquidGlassCapabilities: vi.fn(
          async (): Promise<LiquidGlassCapabilitiesDto> => ({
            nativeSupported: false,
            active: false,
            backend: 'web-liquid-glass',
            platform: 'macos',
          }),
        ),
      });
      await store.attachTransport(fallbackTransport);
      expect(document.documentElement.dataset.nativeGlass).toBe('0');
      store.destroy();
    } finally {
      if (originalTauriInternals === undefined) {
        delete window.__TAURI_INTERNALS__;
      } else {
        window.__TAURI_INTERNALS__ = originalTauriInternals;
      }
      if (originalUaDesc) {
        Object.defineProperty(window.navigator, 'userAgent', originalUaDesc);
      }
    }
  });

  it('副窗（popover）冷启与响应远端广播时仅执行只读能力刷新，严禁反向调用 applyWindowLiquidGlass', async () => {
    const base = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const getCapsSpy = vi.fn(
      async (): Promise<LiquidGlassCapabilitiesDto> => ({
        nativeSupported: true,
        active: true,
        backend: 'macos-ns-glass-effect',
        platform: 'macos',
      }),
    );
    const applySpy = vi.fn(
      async (req: LiquidGlassApplyRequest): Promise<LiquidGlassCapabilitiesDto> => ({
        nativeSupported: true,
        active: req.enabled && req.mode !== 'off',
        backend: 'macos-ns-glass-effect',
        platform: 'macos',
      }),
    );
    const macosTransport = withTransportOverrides(base, {
      getLiquidGlassCapabilities: getCapsSpy,
      applyWindowLiquidGlass: applySpy,
    });

    const popoverGlass = new GlassStore({
      logs: new LogsStore(),
      getThemeContext: () => ({ colorScheme: 'dark', tintHex: '#10141f', followSystem: false }),
    });
    popoverGlass.hydrateFromStorage();
    await popoverGlass.attachTransport(macosTransport, { isPrimaryWindow: false });
    expect(applySpy).not.toHaveBeenCalled();

    popoverGlass.applyFromPreferences('frosted', 'vivid');
    popoverGlass.notifyThemeChanged(true, 'remote');
    await Promise.resolve();
    await Promise.resolve();

    expect(popoverGlass.mode).toBe('frosted');
    expect(popoverGlass.intensity).toBe('vivid');
    expect(document.documentElement.dataset.glass).toBe('frosted');
    expect(document.documentElement.dataset.glassIntensity).toBe('vivid');
    expect(getCapsSpy).toHaveBeenCalledTimes(3);
    expect(applySpy).not.toHaveBeenCalled();

    popoverGlass.destroy();
  });
});
