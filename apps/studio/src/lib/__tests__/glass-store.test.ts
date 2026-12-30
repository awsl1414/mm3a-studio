import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { I18nStore } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import {
  DEFAULT_GLASS_INTENSITY,
  DEFAULT_GLASS_MODE,
  DEFAULT_POPOVER_CORNER_RADIUS_PX,
  GLASS_SURFACE_STORAGE_KEY,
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

  it('切换模式与强度会持久化到 mm3a-studio:glass-surface 并支持重新水合与损坏回退', () => {
    const notices: ActionNotice[] = [];
    const store = new GlassStore({
      logs: new LogsStore(),
      onNotice: (notice) => notices.push(notice),
    });

    store.setMode('frosted');
    store.setMode('frosted'); // 幂等重复设置不产生冗余通知
    store.setIntensity('vivid');

    expect(notices).toEqual([
      { kind: 'glass_mode_changed', mode: 'frosted' },
      { kind: 'glass_intensity_changed', intensity: 'vivid' },
    ]);
    expect(document.documentElement.dataset.glass).toBe('frosted');
    expect(document.documentElement.dataset.glassIntensity).toBe('vivid');

    const raw = window.localStorage.getItem(GLASS_SURFACE_STORAGE_KEY);
    expect(raw).not.toBeNull();
    expect(JSON.parse(raw ?? '{}')).toEqual({ mode: 'frosted', intensity: 'vivid' });

    const rehydrated = new GlassStore({ logs: new LogsStore() });
    rehydrated.hydrateFromStorage();
    expect(rehydrated.mode).toBe('frosted');
    expect(rehydrated.intensity).toBe('vivid');

    // 兼容旧版纯字符串写入
    window.localStorage.setItem(GLASS_SURFACE_STORAGE_KEY, 'off');
    rehydrated.hydrateFromStorage();
    expect(rehydrated.mode).toBe('off');
    expect(rehydrated.intensity).toBe('balanced');

    // 非法 JSON 损坏时安全回退默认值
    window.localStorage.setItem(GLASS_SURFACE_STORAGE_KEY, '{broken-json');
    rehydrated.hydrateFromStorage();
    expect(rehydrated.mode).toBe('liquid');
    expect(rehydrated.intensity).toBe('balanced');
  });

  it('跨窗口 storage 事件实时同步双窗口材质模式与强度且不触发写 RPC 环路', async () => {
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
    store.attachStorageListener();
    await store.attachTransport(macosTransport);
    expect(applySpy).toHaveBeenCalledTimes(1);

    window.dispatchEvent(
      new StorageEvent('storage', {
        key: GLASS_SURFACE_STORAGE_KEY,
        newValue: JSON.stringify({ mode: 'off', intensity: 'subtle' }),
      }),
    );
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
    expect(appliedCalls[0]).toEqual({
      enabled: true,
      mode: 'liquid',
      intensity: 'balanced',
      colorScheme: 'dark',
      tintHex: '#0b0e17',
      cornerRadius: DEFAULT_POPOVER_CORNER_RADIUS_PX,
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
    currentScheme = 'light';
    currentTint = '#f5f7fd';
    store.notifyThemeChanged();
    await vi.advanceTimersByTimeAsync(60);
    expect(appliedCalls).toHaveLength(3);
    expect(appliedCalls[2]).toMatchObject({
      mode: 'liquid',
      intensity: 'vivid',
      colorScheme: 'light',
      tintHex: '#f5f7fd',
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
      onThemeApplied: () => glass?.notifyThemeChanged(),
    });
    glass = new GlassStore({
      logs,
      getThemeContext: () => {
        const palette = theme.getActivePalette();
        return {
          colorScheme: palette.baseScheme,
          tintHex: palette.tokens.bg,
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
      theme.hydrateFromStorage('main');
      await glass.attachTransport(macosTransport);
      expect(appliedCalls).toHaveLength(1);
      expect(appliedCalls[0]).toMatchObject({ colorScheme: 'light', tintHex: '#f5f7fd' });

      // OS 切换至暗色：ThemeStore 自动切 starlight-monitor 并联动同步原生玻璃 DarkAqua
      mockDark = true;
      for (const cb of listeners) cb();
      await vi.advanceTimersByTimeAsync(60);
      expect(theme.theme).toBe('starlight-monitor');
      expect(appliedCalls).toHaveLength(2);
      expect(appliedCalls[1]).toMatchObject({ colorScheme: 'dark', tintHex: '#090c13' });

      // 手动切回樱羽晴空：同步原生玻璃 Aqua
      theme.selectTheme('sakura-sky');
      await vi.advanceTimersByTimeAsync(60);
      expect(appliedCalls).toHaveLength(3);
      expect(appliedCalls[2]).toMatchObject({ colorScheme: 'light', tintHex: '#f5f7fd' });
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
});
