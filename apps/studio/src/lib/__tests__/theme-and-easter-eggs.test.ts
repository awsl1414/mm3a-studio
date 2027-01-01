import { beforeEach, describe, expect, it, vi } from 'vitest';
import { readBootHint, writeBootHint } from '../boot-hint';
import { BUILTIN_THEME_PALETTES, deriveComplementaryPalette } from '../constants';
import {
  ALL_SECRET_KEYWORDS,
  advanceExtendedSecretKeywordBuffer,
  advanceKonamiProgress,
  BADGE_TAP_TRIGGER_COUNT,
  KONAMI_SEQUENCE,
  resolveTemporalGreetingId,
  SECRET_KEYWORD_METADATA,
} from '../easter-eggs';
import { I18nStore } from '../i18n';
import { resolveGlThemeContext } from '../liquid-glass-gl';
import { MockStudioTransport } from '../mock-transport';
import { LogsStore } from '../stores/logs.svelte';
import { ThemeStore } from '../stores/theme.svelte';
import type { StudioTransport } from '../transport';
import type { StudioThemeId, ThemeBaseScheme, VisualPreferencesDto } from '../types';

describe('ThemeStore 与 Konami / 主题彩蛋边界', () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute('data-theme');
    document.documentElement.removeAttribute('data-scheme');
    document.documentElement.className = '';
    document.documentElement.style.colorScheme = '';
    document.documentElement.lang = 'zh-CN';
  });

  it('Konami 状态机正确处理 ↑↑↑ 重叠回退边界并完成触发', () => {
    const keysWithTripleUp = [
      'ArrowUp',
      'ArrowUp',
      'ArrowUp',
      'ArrowDown',
      'ArrowDown',
      'ArrowLeft',
      'ArrowRight',
      'ArrowLeft',
      'ArrowRight',
      'b',
      'a',
    ];
    let progress = 0;
    for (const key of keysWithTripleUp) {
      progress = advanceKonamiProgress(progress, key);
    }
    expect(progress).toBe(KONAMI_SEQUENCE.length);
  });

  it('焦点位于输入框时忽略 Konami 监听，非输入框下完整键入解锁 vdsf-overdrive', () => {
    const logs = new LogsStore();
    const store = new ThemeStore({ logs, i18n: new I18nStore() });

    const input = document.createElement('input');
    for (const key of KONAMI_SEQUENCE) {
      store.handleGlobalKeydown({ key, target: input } as unknown as KeyboardEvent);
    }
    expect(store.overdriveUnlocked).toBe(false);
    expect(store.theme).toBe('sakura-sky');
    expect(store.activeThemeId).toBe('sakura-sky');
    expect(store.appearanceMode).toBe('system');

    const seq = ['ArrowUp', ...KONAMI_SEQUENCE];
    for (const key of seq) {
      store.handleGlobalKeydown({ key, target: document.body } as unknown as KeyboardEvent);
    }
    expect(store.overdriveUnlocked).toBe(true);
    expect(store.theme).toBe('vdsf-overdrive');
    expect(store.appearanceMode).toBe('system');
    expect(document.documentElement.dataset.theme).toBe('vdsf-overdrive');
    expect(document.documentElement.dataset.scheme).toBe(store.resolvedScheme);
  });

  it('外观极性（light/dark/system）与 3 主题家族 100% 正交：切主题绝不关闭跟随系统，全 6 组合正确同步 DOM 与 WebGL2', () => {
    const i18n = new I18nStore();
    const store = new ThemeStore({ logs: new LogsStore(), i18n });

    // 默认跟随系统 + sakura-sky；切换主题家族绝不关闭 appearanceMode === 'system'
    expect(store.appearanceMode).toBe('system');
    store.setTheme('starlight-monitor');
    expect(store.theme).toBe('starlight-monitor');
    expect(store.activeThemeId).toBe('starlight-monitor');
    expect(store.appearanceMode).toBe('system');

    store.selectTheme('vdsf-overdrive');
    expect(store.theme).toBe('vdsf-overdrive');
    expect(store.appearanceMode).toBe('system');

    // 遍历全部 3 主题家族 × 2 极性（6 套独立色卡）校验 DOM 双属性与 WebGL2 极性上下文
    const themes: readonly StudioThemeId[] = ['sakura-sky', 'starlight-monitor', 'vdsf-overdrive'];
    const schemes: readonly ThemeBaseScheme[] = ['light', 'dark'];
    for (const themeId of themes) {
      store.selectTheme(themeId);
      for (const scheme of schemes) {
        store.setAppearanceMode(scheme);
        expect(store.theme).toBe(themeId);
        expect(store.activeThemeId).toBe(themeId);
        expect(store.appearanceMode).toBe(scheme);
        expect(store.resolvedScheme).toBe(scheme);
        expect(document.documentElement.dataset.theme).toBe(themeId);
        expect(document.documentElement.dataset.scheme).toBe(scheme);
        expect(document.documentElement.classList.contains('dark')).toBe(scheme === 'dark');
        expect(document.documentElement.style.colorScheme).toBe(scheme);
        expect(store.getActivePalette()).toEqual({
          scheme,
          tokens: BUILTIN_THEME_PALETTES[themeId][scheme],
        });
        const glCtx = resolveGlThemeContext(null);
        expect(glCtx.isDark).toBe(scheme === 'dark');
        expect(glCtx.isVdsf).toBe(themeId === 'vdsf-overdrive');
      }
    }

    store.setLocale('en-US');
    expect(store.locale).toBe('en-US');
    expect(i18n.locale).toBe('en-US');
    expect(document.documentElement.lang).toBe('en-US');
    expect(store.toPreferencesDto().locale).toBe('en-US');
  });

  it('徽章连点彩蛋与时间问候仅存储索引/ID 而非预渲染译文', () => {
    const store = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    expect(store.secretQuoteIndex).toBeNull();
    for (let i = 0; i < BADGE_TAP_TRIGGER_COUNT; i++) {
      store.tapBrandBadge();
    }
    expect(store.secretQuoteIndex).toBe(0);
    expect(resolveTemporalGreetingId(new Date(2026, 3, 1, 10, 0))).toBe('april-fools');
    expect(resolveTemporalGreetingId(new Date(2026, 0, 10, 2, 0))).toBe('late-night');
  });

  it('声学助教自定义头像严格拒绝非法非 data:image/ 前缀并返回结构化错误码', () => {
    const store = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    expect(store.setCustomAssistantAvatar('javascript:alert(1)')).toBe(false);
    expect(store.avatarErrorCode).toBe('invalid_data_url');
    expect(store.customAssistantAvatar).toBeNull();

    const validPng = 'data:image/png;base64,iVBORw0KGgo=';
    expect(store.setCustomAssistantAvatar(validPng)).toBe(true);
    expect(store.avatarErrorCode).toBeNull();
    expect(store.customAssistantAvatar).toBe(validPng);
  });

  it('快速连点主题/语言时 prefsWriteSeq 丢弃过期回写响应，防止主题闪回', async () => {
    const i18n = new I18nStore();
    const store = new ThemeStore({ logs: new LogsStore(), i18n });
    const base = new MockStudioTransport('V2Full');
    const pendingResolvers: Array<() => void> = [];

    const racingTransport = Object.create(base) as MockStudioTransport;
    racingTransport.subscribePreferences = (h) => base.subscribePreferences(h);
    racingTransport.setVisualPreferences = (prefs: VisualPreferencesDto) =>
      new Promise<VisualPreferencesDto>((resolve) => {
        pendingResolvers.push(() => resolve({ ...prefs }));
      });

    await store.attachTransport(racingTransport);

    // 连续触发两次主题切换与一次语言切换
    store.setTheme('sakura-sky');
    store.setLocale('en-US');
    store.setTheme('starlight-monitor');
    expect(pendingResolvers).toHaveLength(3);

    // 最后一次写先返回，旧的第一次（sakura-sky + zh-CN）晚返回
    pendingResolvers[2]?.();
    await Promise.resolve();
    pendingResolvers[0]?.();
    pendingResolvers[1]?.();
    await Promise.resolve();
    await Promise.resolve();

    expect(store.theme).toBe('starlight-monitor');
    expect(store.locale).toBe('en-US');
    store.destroy();
  });

  it('双变体自定义主题支持增删改查、实时预览、互补派生、双版与旧版 JSON 导入导出及防 CSS 注入', () => {
    const notices: unknown[] = [];
    const store = new ThemeStore({
      logs: new LogsStore(),
      i18n: new I18nStore(),
      onNotice: (n) => notices.push(n),
    });

    // 切换内置主题/语言/纯净模式不产生冗余 Toast
    store.selectTheme('sakura-sky');
    store.setLocale('en-US');
    store.togglePureMonitorMode();
    expect(notices).toHaveLength(0);

    const darkTokens = {
      bg: '#10141f',
      surface: '#161c2c',
      panel: '#1d2538',
      elevated: '#263049',
      border: '#344162',
      ink: '#f1f5ff',
      muted: '#94a3c4',
      accentCyan: '#22d3ee',
      accentRose: '#fb7185',
      accentAmber: '#f59e0b',
    };
    const lightTokens = deriveComplementaryPalette(darkTokens, 'light');

    // 实时预览与取消清理
    store.previewCustomTheme('dark', darkTokens);
    expect(document.documentElement.dataset.scheme).toBe('dark');
    expect(document.documentElement.style.getPropertyValue('--color-studio-bg')).toBe('#10141f');
    store.clearCustomThemePreview();
    expect(document.documentElement.style.getPropertyValue('--color-studio-bg')).toBe('');

    // 新建双变体自定义主题并保持 appearanceMode === 'system' 不被强关
    expect(store.appearanceMode).toBe('system');
    const created = store.createCustomTheme({
      name: 'Midnight Studio',
      variants: { light: lightTokens, dark: darkTokens },
    });
    expect(created.ok).toBe(true);
    if (!created.ok) return;
    expect(store.activeThemeId).toBe(created.theme.id);
    expect(store.appearanceMode).toBe('system');

    // 切换浅色/深色外观时同一自定义主题自动渲染对应变体色卡
    store.setAppearanceMode('dark');
    expect(document.documentElement.dataset.scheme).toBe('dark');
    expect(document.documentElement.style.getPropertyValue('--color-accent-cyan')).toBe('#22d3ee');
    store.setAppearanceMode('light');
    expect(document.documentElement.dataset.scheme).toBe('light');
    expect(document.documentElement.style.getPropertyValue('--color-studio-bg')).toBe(
      lightTokens.bg,
    );

    // 编辑自定义主题深色变体
    store.setAppearanceMode('dark');
    const updated = store.updateCustomTheme({
      ...created.theme,
      name: 'Midnight Studio v2',
      variants: {
        light: lightTokens,
        dark: { ...darkTokens, accentAmber: '#fbbf24' },
      },
    });
    expect(updated.ok).toBe(true);
    expect(document.documentElement.style.getPropertyValue('--color-accent-amber')).toBe('#fbbf24');

    // 导出 v2 双变体 JSON 与导入往返
    const exported = store.exportCustomThemeJson(created.theme.id);
    expect(exported).not.toBeNull();
    expect(exported).toContain('"schemaVersion": "2.0.0"');
    const imported = store.importCustomThemeJson(exported ?? '');
    expect(imported.ok).toBe(true);
    if (imported.ok) {
      expect(imported.theme.id).not.toBe(created.theme.id);
      expect(imported.theme.variants.light).toEqual(lightTokens);
      expect(imported.theme.variants.dark.accentAmber).toBe('#fbbf24');
    }

    // 导入旧版单色卡 JSON 时自动派生缺失的互补极性变体
    const legacyImported = store.importCustomThemeJson(
      JSON.stringify({
        name: 'Legacy Dark',
        baseScheme: 'dark',
        tokens: darkTokens,
      }),
    );
    expect(legacyImported.ok).toBe(true);
    if (legacyImported.ok) {
      expect(legacyImported.theme.variants.dark).toEqual(darkTokens);
      expect(legacyImported.theme.variants.light.panel).toBe('#ffffff');
    }

    // CSS 注入与非法字段必须被拒绝
    const injected = store.importCustomThemeJson(
      JSON.stringify({
        name: 'Evil',
        variants: {
          light: lightTokens,
          dark: { ...darkTokens, bg: 'red; background:url(javascript:alert(1))' },
        },
      }),
    );
    expect(injected.ok).toBe(false);
    if (!injected.ok) {
      expect(injected.errorCode).toBe('invalid_token');
    }

    // 删除当前激活的自定义主题自动回退至当前内置主题家族并清理 inline CSS 变量
    const activeIdBeforeDelete = store.activeThemeId;
    expect(store.deleteCustomTheme(activeIdBeforeDelete)).toBe(true);
    expect(store.activeThemeId).toBe(store.theme);
    expect(document.documentElement.style.getPropertyValue('--color-studio-bg')).toBe('');

    // 快捷浮窗默认置顶且不失焦自动隐藏，支持切换同步 DTO
    expect(store.popoverPinned).toBe(true);
    expect(store.popoverAutoHideOnBlur).toBe(false);
    store.setPopoverPinned(false);
    store.setPopoverAutoHideOnBlur(true);
    expect(store.toPreferencesDto().popoverPinned).toBe(false);
    expect(store.toPreferencesDto().popoverAutoHideOnBlur).toBe(true);
  });

  it('深夜伴听与节日问候走系统原生通知通道并按自然日去重，无页面常驻横幅态', async () => {
    const i18n = new I18nStore();
    const quotes: number[] = [];
    const store = new ThemeStore({
      logs: new LogsStore(),
      i18n,
      onSecretQuote: (idx) => quotes.push(idx),
    });
    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    await store.attachTransport(transport);

    // 徽章连点 5 次回调 toastStore 推送 5.5s 声学便签
    for (let i = 0; i < BADGE_TAP_TRIGGER_COUNT; i++) {
      store.tapBrandBadge();
    }
    expect(quotes).toEqual([0]);

    // 凌晨 02:30 首次触发深夜伴听系统通知
    const lateNightDay1 = new Date(2026, 11, 30, 2, 30);
    const first = await store.maybeDispatchTemporalGreeting(transport, i18n.m, lateNightDay1);
    expect(first?.sent).toBe(true);
    expect(transport.getSentNotifications()).toHaveLength(1);
    expect(transport.getSentNotifications()[0]?.category).toBe('careGreetings');
    expect(transport.getSentNotifications()[0]?.dedupeKey).toBe('2026-12-30:late-night');
    expect(store.notifications.lastGreetingNoticeKey).toBe('2026-12-30:late-night');

    // 同日二次触发（模拟刷新/重开主窗）必须被自然日去重拦截，绝不重复推送
    const second = await store.maybeDispatchTemporalGreeting(transport, i18n.m, lateNightDay1);
    expect(second?.sent).toBe(false);
    expect(second?.skipReason).toBe('alreadyShownToday');
    expect(transport.getSentNotifications()).toHaveLength(1);

    // 跨自然日后重新触发一次
    const lateNightDay2 = new Date(2026, 11, 31, 1, 15);
    const third = await store.maybeDispatchTemporalGreeting(transport, i18n.m, lateNightDay2);
    expect(third?.sent).toBe(true);
    expect(transport.getSentNotifications()).toHaveLength(2);
    expect(transport.getSentNotifications()[1]?.dedupeKey).toBe('2026-12-31:late-night');

    // 关闭 careGreetings 分类开关后不再发送问候通知
    store.setNotificationCategory('careGreetings', false);
    const aprilFools = new Date(2026, 3, 1, 10, 0);
    const suppressed = await store.maybeDispatchTemporalGreeting(transport, i18n.m, aprilFools);
    expect(suppressed?.sent).toBe(false);
    expect(suppressed?.skipReason).toBe('categoryDisabled');
    expect(transport.getSentNotifications()).toHaveLength(2);

    store.destroy();
  });

  it('首次启动默认 appearanceMode=system，系统切换仅变极性不改主题家族，且切主题不关跟随系统', () => {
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

    try {
      const store = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
      // 首次启动无存储偏好时默认 appearanceMode = 'system' + sakura-sky，浅色 OS 渲染 sakura-sky/light
      store.hydrateFromStorage('main');
      expect(store.appearanceMode).toBe('system');
      expect(store.theme).toBe('sakura-sky');
      expect(store.resolvedScheme).toBe('light');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.scheme).toBe('light');

      // 模拟 OS 切换至暗色：主题家族仍为 sakura-sky，仅 data-scheme 切为 dark
      mockDark = true;
      for (const cb of listeners) cb();
      expect(store.appearanceMode).toBe('system');
      expect(store.theme).toBe('sakura-sky');
      expect(store.resolvedScheme).toBe('dark');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.scheme).toBe('dark');

      // 点击 starlight-monitor 主题卡：仅切主题家族，appearanceMode 保持 'system' 不被关闭！
      store.selectTheme('starlight-monitor');
      expect(store.appearanceMode).toBe('system');
      expect(store.theme).toBe('starlight-monitor');
      expect(store.resolvedScheme).toBe('dark');
      expect(readBootHint()?.appearanceMode).toBe('system');
      expect(readBootHint()?.theme).toBe('starlight-monitor');

      // 手动锁定浅色外观：仅切 appearanceMode，保持 starlight-monitor 不变
      store.setAppearanceMode('light');
      expect(store.appearanceMode).toBe('light');
      expect(store.theme).toBe('starlight-monitor');
      expect(store.resolvedScheme).toBe('light');
      expect(document.documentElement.dataset.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.scheme).toBe('light');
      expect(readBootHint()?.appearanceMode).toBe('light');

      // 切回跟随系统后按当前暗色 OS 恢复 dark 极性（仍保持 starlight-monitor）
      store.setAppearanceMode('system');
      expect(store.appearanceMode).toBe('system');
      expect(store.theme).toBe('starlight-monitor');
      expect(store.resolvedScheme).toBe('dark');
      expect(readBootHint()?.appearanceMode).toBe('system');

      // 自定义主题正确设置并清理 --color-studio-disabled 与 --color-studio-on-accent 派生令牌
      const darkTokens = BUILTIN_THEME_PALETTES['starlight-monitor'].dark;
      store.previewCustomTheme('dark', darkTokens);
      expect(document.documentElement.style.getPropertyValue('--color-studio-disabled')).toContain(
        darkTokens.muted,
      );
      expect(document.documentElement.style.getPropertyValue('--color-studio-on-accent')).toBe(
        '#0b0c10',
      );
      store.clearCustomThemePreview();
      expect(document.documentElement.style.getPropertyValue('--color-studio-disabled')).toBe('');

      store.destroy();

      // boot-hint 缓存恢复：appearanceMode = 'system' 时保留已保存主题家族并按当前 OS 暗色解析极性
      window.localStorage.clear();
      writeBootHint({ theme: 'sakura-sky', appearanceMode: 'system' });
      const defaultFollowStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
      defaultFollowStore.hydrateFromStorage('main');
      expect(defaultFollowStore.appearanceMode).toBe('system');
      expect(defaultFollowStore.theme).toBe('sakura-sky');
      expect(defaultFollowStore.resolvedScheme).toBe('dark');
      defaultFollowStore.destroy();

      // 无系统偏好信号时（matchMedia 均不匹配），兜底极性为 light，主题家族为 sakura-sky
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: (query: string) => ({
          matches: false,
          media: query,
          addEventListener: () => undefined,
          removeEventListener: () => undefined,
        }),
      });
      window.localStorage.clear();
      const fallbackLightStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
      fallbackLightStore.hydrateFromStorage('main');
      expect(fallbackLightStore.appearanceMode).toBe('system');
      expect(fallbackLightStore.systemScheme).toBe('light');
      expect(fallbackLightStore.resolvedScheme).toBe('light');
      expect(fallbackLightStore.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.scheme).toBe('light');
      fallbackLightStore.destroy();

      // 显式锁定深色 + starlight-monitor 恢复
      writeBootHint({ theme: 'starlight-monitor', appearanceMode: 'dark' });
      const manualStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
      manualStore.hydrateFromStorage('main');
      expect(manualStore.appearanceMode).toBe('dark');
      expect(manualStore.theme).toBe('starlight-monitor');
      expect(manualStore.resolvedScheme).toBe('dark');
      manualStore.destroy();
    } finally {
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: originalMatchMedia,
      });
    }
  });

  it('macOS 窗口被手动钉死暗色导致 matchMedia 撒谎时，切回跟随系统仍通过宿主真实外观恢复浅色且保持主题家族不变', async () => {
    const originalMatchMedia = window.matchMedia;
    // 模拟被 NSWindow.setAppearance(DarkAqua) 污染的 WKWebView：matchMedia 永远谎报 dark
    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: (query: string) => ({
        matches: query === '(prefers-color-scheme: dark)',
        media: query,
        addEventListener: () => undefined,
        removeEventListener: () => undefined,
      }),
    });

    let osScheme: ThemeBaseScheme = 'light';
    const themeHandlers = new Set<(scheme: ThemeBaseScheme) => void>();
    const emitHostTheme = (scheme: ThemeBaseScheme) => {
      for (const cb of themeHandlers) cb(scheme);
    };
    const base = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const tauriLikeTransport: StudioTransport = Object.assign(
      Object.create(base) as StudioTransport,
      {
        getSystemColorScheme: async () => osScheme,
        subscribeSystemThemeChanged: async (handler: (scheme: ThemeBaseScheme) => void) => {
          themeHandlers.add(handler);
          return () => {
            themeHandlers.delete(handler);
          };
        },
      },
    );

    const store = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    try {
      store.hydrateFromStorage('main');
      // 挂载宿主传输后立即向 Rust 查询真实 OS 外观，纠正被污染的 matchMedia
      await store.attachTransport(tauriLikeTransport);
      expect(store.appearanceMode).toBe('system');
      expect(store.systemScheme).toBe('light');
      expect(store.resolvedScheme).toBe('light');
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.scheme).toBe('light');

      // 宿主返回快照（theme = 'starlight-monitor', appearanceMode = 'system'）：保持主题家族为 starlight-monitor、极性为真实 OS light
      const snap = await tauriLikeTransport.getStudioSnapshot();
      expect(snap.preferences.theme).toBe('sakura-sky');
      expect(snap.preferences.appearanceMode).toBe('system');
      store.applyPreferences({
        ...snap.preferences,
        theme: 'starlight-monitor',
        activeThemeId: null,
        appearanceMode: 'system',
      });
      expect(store.appearanceMode).toBe('system');
      expect(store.systemScheme).toBe('light');
      expect(store.resolvedScheme).toBe('light');
      expect(store.theme).toBe('starlight-monitor');

      // 手动锁定深色外观
      store.setAppearanceMode('dark');
      expect(store.appearanceMode).toBe('dark');
      expect(store.resolvedScheme).toBe('dark');
      expect(store.theme).toBe('starlight-monitor');

      // 手动锁定期间，窗口级 tauri://theme-changed 不得污染手动外观
      emitHostTheme('light');
      expect(store.appearanceMode).toBe('dark');
      expect(store.resolvedScheme).toBe('dark');

      // 重新开启「跟随系统」：即便 matchMedia 仍谎报 dark，也必须通过宿主真实外观立即切回 light，且保持 starlight-monitor
      store.setAppearanceMode('system');
      await Promise.resolve();
      await Promise.resolve();
      expect(store.appearanceMode).toBe('system');
      expect(store.systemScheme).toBe('light');
      expect(store.resolvedScheme).toBe('light');
      expect(store.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.scheme).toBe('light');

      // 系统设置实时从明亮切到暗色 -> tauri://theme-changed 毫秒级同步切到 dark（主题家族仍保持 starlight-monitor）
      osScheme = 'dark';
      emitHostTheme('dark');
      expect(store.appearanceMode).toBe('system');
      expect(store.systemScheme).toBe('dark');
      expect(store.resolvedScheme).toBe('dark');
      expect(store.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.scheme).toBe('dark');

      // 系统设置再切回明亮 -> 同步切回 light
      osScheme = 'light';
      emitHostTheme('light');
      expect(store.systemScheme).toBe('light');
      expect(store.resolvedScheme).toBe('light');
      expect(store.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.scheme).toBe('light');
    } finally {
      store.destroy();
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: originalMatchMedia,
      });
    }
  });

  it('VisualPreferencesDto 新增的氛围特效 3 字段支持本地水合、DTO 导出与 Konami/秘密口令回调', () => {
    const unlockedCalls: number[] = [];
    const secretKeywords: string[] = [];
    const store = new ThemeStore({
      logs: new LogsStore(),
      i18n: new I18nStore(),
      onKonamiUnlocked: () => unlockedCalls.push(1),
      onSecretKeyword: (kw) => secretKeywords.push(kw),
    });

    expect(store.ambientEffect).toBe('off');
    expect(store.ambientEffectIntensity).toBe('balanced');
    expect(store.festiveEasterEggsEnabled).toBe(true);

    store.setAmbientEffect('sakura-petals');
    store.setAmbientEffectIntensity('subtle');
    store.setFestiveEasterEggsEnabled(false);

    const dto = store.toPreferencesDto();
    expect(dto.ambientEffect).toBe('sakura-petals');
    expect(dto.ambientEffectIntensity).toBe('subtle');
    expect(dto.festiveEasterEggsEnabled).toBe(false);

    // 经宿主 VisualPreferencesDto 权威恢复全部 3 项氛围偏好
    const restored = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    restored.applyPreferences(dto);
    expect(restored.ambientEffect).toBe('sakura-petals');
    expect(restored.ambientEffectIntensity).toBe('subtle');
    expect(restored.festiveEasterEggsEnabled).toBe(false);

    // 全局键盘监听同步触发秘密口令与 Konami 解锁回调
    for (const ch of 'sakura') {
      store.handleGlobalKeydown({ key: ch, target: document.body } as unknown as KeyboardEvent);
    }
    for (const key of KONAMI_SEQUENCE) {
      store.handleGlobalKeydown({ key, target: document.body } as unknown as KeyboardEvent);
    }
    expect(secretKeywords).toEqual(['sakura']);
    expect(unlockedCalls).toEqual([1]);

    store.destroy();
    restored.destroy();
  });

  it('扩展秘密口令状态机精准分类 3 个常驻氛围口令与 7 个一次性剧场口令', () => {
    expect(ALL_SECRET_KEYWORDS).toHaveLength(10);
    const persistent = ALL_SECRET_KEYWORDS.filter(
      (kw) => SECRET_KEYWORD_METADATA[kw].category === 'persistent',
    );
    const theater = ALL_SECRET_KEYWORDS.filter(
      (kw) => SECRET_KEYWORD_METADATA[kw].category === 'theater',
    );
    expect(persistent).toEqual(['snow', 'sakura', 'aurora']);
    expect(theater).toEqual(['xmas', 'gift', 'firework', 'lantern', 'moon', '1024', 'bubble']);

    for (const kw of ALL_SECRET_KEYWORDS) {
      let buf = '';
      let matched: string | null = null;
      for (const ch of kw) {
        const res = advanceExtendedSecretKeywordBuffer(buf, ch);
        buf = res.nextBuffer;
        if (res.matched) matched = res.matched;
      }
      expect(matched).toBe(kw);
      expect(buf).toBe('');
    }
  });

  it('移动端禁调桌面 getSystemColorScheme 桩值，跟随 WebView prefers-color-scheme 实时切换亮暗色', async () => {
    const originalMatchMedia = window.matchMedia;
    let isDark = true;
    const listeners = new Set<() => void>();
    Object.defineProperty(window, 'matchMedia', {
      configurable: true,
      writable: true,
      value: (query: string) => ({
        matches: query === '(prefers-color-scheme: dark)' ? isDark : !isDark,
        media: query,
        addEventListener: (_evt: string, cb: () => void) => {
          listeners.add(cb);
        },
        removeEventListener: (_evt: string, cb: () => void) => {
          listeners.delete(cb);
        },
      }),
    });

    let hostQueryCount = 0;
    const base = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const mobileTransport: StudioTransport = Object.assign(Object.create(base) as StudioTransport, {
      getSystemColorScheme: async () => {
        hostQueryCount += 1;
        return 'light' as ThemeBaseScheme;
      },
    });

    const store = new ThemeStore({
      logs: new LogsStore(),
      i18n: new I18nStore(),
      useHostSystemColorScheme: () => false,
    });
    try {
      store.hydrateFromStorage('main');
      await store.attachTransport(mobileTransport);
      // 移动端绝不被 Rust 非 macOS 桩返回的 'light' 覆盖，保持系统暗色极性且主题家族仍为 sakura-sky。
      expect(hostQueryCount).toBe(0);
      expect(store.appearanceMode).toBe('system');
      expect(store.systemScheme).toBe('dark');
      expect(store.resolvedScheme).toBe('dark');
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.scheme).toBe('dark');

      // 系统切回浅色后，matchMedia change 实时切换 data-scheme 至 light（主题家族保持不变）。
      isDark = false;
      for (const cb of listeners) cb();
      expect(store.systemScheme).toBe('light');
      expect(store.resolvedScheme).toBe('light');
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.scheme).toBe('light');
    } finally {
      store.destroy();
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: originalMatchMedia,
      });
    }
  });

  it('双窗并发修改 theme 与 popoverPinned 时丢弃过期 deferredBroadcast 且双方完整收敛', async () => {
    const mainLogs = new LogsStore();
    const popoverLogs = new LogsStore();
    const main = new ThemeStore({ logs: mainLogs, i18n: new I18nStore() });
    const popover = new ThemeStore({ logs: popoverLogs, i18n: new I18nStore() });
    const base = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const listeners = new Set<(prefs: VisualPreferencesDto) => void>();
    let hostPrefs: VisualPreferencesDto = {
      ...main.toPreferencesDto(),
      theme: 'sakura-sky',
      popoverPinned: true,
      preferencesRevision: 0,
    };
    const history = new Map<number, VisualPreferencesDto>([[0, { ...hostPrefs }]]);
    const emit = (prefs: VisualPreferencesDto) => {
      for (const cb of listeners) cb({ ...prefs });
    };
    const mergeWrite = (incoming: VisualPreferencesDto): VisualPreferencesDto => {
      const basePrefs = history.get(incoming.preferencesRevision ?? 0) ?? hostPrefs;
      const merged: VisualPreferencesDto = {
        ...hostPrefs,
        theme: incoming.theme !== basePrefs.theme ? incoming.theme : hostPrefs.theme,
        activeThemeId:
          incoming.activeThemeId !== basePrefs.activeThemeId
            ? incoming.activeThemeId
            : hostPrefs.activeThemeId,
        popoverPinned:
          incoming.popoverPinned !== basePrefs.popoverPinned
            ? incoming.popoverPinned
            : hostPrefs.popoverPinned,
        preferencesRevision: (hostPrefs.preferencesRevision ?? 0) + 1,
      };
      hostPrefs = merged;
      history.set(merged.preferencesRevision ?? 0, { ...merged });
      return { ...merged };
    };

    const pendingPopoverResolvers: Array<() => void> = [];
    const makeWindowTransport = (isPopover: boolean): StudioTransport =>
      Object.assign(Object.create(base) as StudioTransport, {
        subscribePreferences: async (cb: (prefs: VisualPreferencesDto) => void) => {
          listeners.add(cb);
          return () => listeners.delete(cb);
        },
        setVisualPreferences: async (prefs: VisualPreferencesDto) => {
          if (!isPopover) {
            const committed = mergeWrite(prefs);
            emit(committed);
            return committed;
          }
          return new Promise<VisualPreferencesDto>((resolve) => {
            pendingPopoverResolvers.push(() => {
              const committed = mergeWrite(prefs);
              emit(committed);
              resolve(committed);
            });
          });
        },
      });

    await main.attachTransport(makeWindowTransport(false));
    await popover.attachTransport(makeWindowTransport(true));
    main.applyPreferences(hostPrefs, { source: 'snapshot' });
    popover.applyPreferences(hostPrefs, { source: 'snapshot' });

    // popover 发起 popoverPinned=false（挂起在途中），期间 main 完成 theme=starlight-monitor (rev=1) 并广播
    popover.setPopoverPinned(false);
    main.setTheme('starlight-monitor');
    await Promise.resolve();
    await Promise.resolve();

    // popover 的在途写晚归 (rev=2)：必须丢弃较旧的 deferredBroadcast(rev=1)，两窗最终完全收敛
    pendingPopoverResolvers[0]?.();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();

    expect(hostPrefs.theme).toBe('starlight-monitor');
    expect(hostPrefs.popoverPinned).toBe(false);
    expect(hostPrefs.preferencesRevision).toBe(2);
    expect(main.theme).toBe('starlight-monitor');
    expect(main.popoverPinned).toBe(false);
    expect(popover.theme).toBe('starlight-monitor');
    expect(popover.popoverPinned).toBe(false);
    expect(popover.preferencesRevision).toBe(2);

    main.destroy();
    popover.destroy();
  });

  it('W113B 7 处 setter 首帧写盘失败前均捕获基线并完整回滚', async () => {
    const failingTransport = new MockStudioTransport('V2Full');
    vi.spyOn(failingTransport, 'setVisualPreferences').mockRejectedValue(
      new Error('disk full'),
    );

    const store = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    await store.attachTransport(failingTransport);

    // 尚未收到宿主权威广播（lastAuthoritativePrefs 为 null），直接调用各 setter 并等待回滚
    store.setAutoReconnectOnWake(false);
    await new Promise((r) => setTimeout(r, 0));
    expect(store.autoReconnectOnWake).toBe(true);

    store.setAmbientEffect('starlight-aurora');
    await new Promise((r) => setTimeout(r, 0));
    expect(store.ambientEffect).toBe('off');

    const initialIntensity = store.ambientEffectIntensity;
    store.setAmbientEffectIntensity(initialIntensity === 'vivid' ? 'subtle' : 'vivid');
    await new Promise((r) => setTimeout(r, 0));
    expect(store.ambientEffectIntensity).toBe(initialIntensity);

    store.setFestiveEasterEggsEnabled(false);
    await new Promise((r) => setTimeout(r, 0));
    expect(store.festiveEasterEggsEnabled).toBe(true);

    store.setNotificationsEnabled(false);
    await new Promise((r) => setTimeout(r, 0));
    expect(store.notifications.enabled).toBe(true);

    store.setNotificationCategory('otaEvents', false);
    await new Promise((r) => setTimeout(r, 0));
    expect(store.notifications.categories.otaEvents).toBe(true);

    store.destroy();
  });
});
