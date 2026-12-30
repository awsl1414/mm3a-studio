import { beforeEach, describe, expect, it } from 'vitest';
import { readBootHint, writeBootHint } from '../boot-hint';
import {
  advanceKonamiProgress,
  BADGE_TAP_TRIGGER_COUNT,
  KONAMI_SEQUENCE,
  resolveTemporalGreetingId,
} from '../easter-eggs';
import { I18nStore } from '../i18n';
import { MockStudioTransport } from '../mock-transport';
import { LogsStore } from '../stores/logs.svelte';
import { ThemeStore } from '../stores/theme.svelte';
import type { StudioTransport } from '../transport';
import type { ThemeBaseScheme, VisualPreferencesDto } from '../types';

describe('ThemeStore 与 Konami / 主题彩蛋边界', () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute('data-theme');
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
    expect(store.followSystem).toBe(true);

    const seq = ['ArrowUp', ...KONAMI_SEQUENCE];
    for (const key of seq) {
      store.handleGlobalKeydown({ key, target: document.body } as unknown as KeyboardEvent);
    }
    expect(store.overdriveUnlocked).toBe(true);
    expect(store.theme).toBe('vdsf-overdrive');
    expect(document.documentElement.dataset.theme).toBe('vdsf-overdrive');
    expect(document.documentElement.style.colorScheme).toBe('dark');
  });

  it('切换 sakura-sky 与语言时正确同步 DOM 属性、DTO 与本地缓存', () => {
    const i18n = new I18nStore();
    const store = new ThemeStore({ logs: new LogsStore(), i18n });
    store.setTheme('sakura-sky');
    expect(document.documentElement.dataset.theme).toBe('sakura-sky');
    expect(document.documentElement.classList.contains('dark')).toBe(false);
    expect(document.documentElement.style.colorScheme).toBe('light');

    store.setLocale('en-US');
    expect(store.locale).toBe('en-US');
    expect(i18n.locale).toBe('en-US');
    expect(document.documentElement.lang).toBe('en-US');
    expect(store.toPreferencesDto().locale).toBe('en-US');

    store.setTheme('starlight-monitor');
    expect(document.documentElement.dataset.theme).toBe('starlight-monitor');
    expect(document.documentElement.classList.contains('dark')).toBe(true);
    expect(document.documentElement.style.colorScheme).toBe('dark');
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

  it('可扩展自定义主题支持增删改查、实时预览、JSON 导入导出、防 CSS 注入与删除自动回退', () => {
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

    const sampleTokens = {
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

    // 实时预览与取消清理
    store.previewCustomTheme('dark', sampleTokens);
    expect(document.documentElement.style.getPropertyValue('--color-studio-bg')).toBe('#10141f');
    store.clearCustomThemePreview();
    expect(document.documentElement.style.getPropertyValue('--color-studio-bg')).toBe('');

    // 新建自定义主题并实时激活
    const created = store.createCustomTheme({
      name: 'Midnight Studio',
      baseScheme: 'dark',
      tokens: sampleTokens,
    });
    expect(created.ok).toBe(true);
    if (!created.ok) return;
    expect(store.activeThemeId).toBe(created.theme.id);
    expect(document.documentElement.dataset.theme).toBe('starlight-monitor');
    expect(document.documentElement.style.getPropertyValue('--color-accent-cyan')).toBe('#22d3ee');

    // 编辑自定义主题
    const updated = store.updateCustomTheme({
      ...created.theme,
      name: 'Midnight Studio v2',
      tokens: { ...sampleTokens, accentAmber: '#fbbf24' },
    });
    expect(updated.ok).toBe(true);
    expect(document.documentElement.style.getPropertyValue('--color-accent-amber')).toBe('#fbbf24');

    // 导出与导入 JSON
    const exported = store.exportCustomThemeJson(created.theme.id);
    expect(exported).not.toBeNull();
    const imported = store.importCustomThemeJson(exported ?? '');
    expect(imported.ok).toBe(true);
    if (imported.ok) {
      expect(imported.theme.id).not.toBe(created.theme.id);
    }

    // CSS 注入与非法字段必须被拒绝
    const injected = store.importCustomThemeJson(
      JSON.stringify({
        name: 'Evil',
        baseScheme: 'dark',
        tokens: { ...sampleTokens, bg: 'red; background:url(javascript:alert(1))' },
      }),
    );
    expect(injected.ok).toBe(false);
    if (!injected.ok) {
      expect(injected.errorCode).toBe('invalid_token');
    }

    // 删除当前激活的自定义主题自动回退至基底内置主题并清理 inline CSS 变量
    const activeIdBeforeDelete = store.activeThemeId;
    expect(store.deleteCustomTheme(activeIdBeforeDelete)).toBe(true);
    expect(store.activeThemeId).toBe('starlight-monitor');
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

  it('首次启动默认跟随系统明暗主题，支持实时监听系统切换与显式手动锁定', () => {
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
      // 首次启动无存储偏好时默认 followSystem = true，浅色 OS 自动启用 sakura-sky
      store.hydrateFromStorage('main');
      expect(store.followSystem).toBe(true);
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');

      // 模拟 OS 切换至暗色，立即自动跟随切换至 starlight-monitor
      mockDark = true;
      for (const cb of listeners) cb();
      expect(store.followSystem).toBe(true);
      expect(store.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.theme).toBe('starlight-monitor');

      // 手动点击 sakura-sky 主题卡后自动退出跟随系统并锁定
      store.selectTheme('sakura-sky');
      expect(store.followSystem).toBe(false);
      expect(store.theme).toBe('sakura-sky');
      expect(readBootHint()?.followSystem).toBe(false);

      // 一键切回跟随系统后立即按当前暗色 OS 恢复 starlight-monitor
      store.setFollowSystem(true);
      expect(store.followSystem).toBe(true);
      expect(store.theme).toBe('starlight-monitor');
      expect(readBootHint()?.followSystem).toBe(true);

      // 自定义主题正确设置并清理 --color-studio-disabled 派生令牌
      store.previewCustomTheme('dark', {
        bg: '#090c13',
        surface: '#101520',
        panel: '#161d2c',
        elevated: '#202a3e',
        border: '#2e3a54',
        ink: '#edf2fb',
        muted: '#b3bed6',
        accentCyan: '#54bbf0',
        accentRose: '#ee74a0',
        accentAmber: '#f0a83a',
      });
      expect(document.documentElement.style.getPropertyValue('--color-studio-disabled')).toContain(
        '#b3bed6',
      );
      store.clearCustomThemePreview();
      expect(document.documentElement.style.getPropertyValue('--color-studio-disabled')).toBe('');

      store.destroy();

      // 未显式关闭 followSystem 时默认跟随系统明暗
      window.localStorage.clear();
      writeBootHint({ theme: 'sakura-sky', followSystem: true });
      const defaultFollowStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
      defaultFollowStore.hydrateFromStorage('main');
      expect(defaultFollowStore.followSystem).toBe(true);
      expect(defaultFollowStore.theme).toBe('starlight-monitor');
      defaultFollowStore.destroy();

      // 无系统偏好信号时（matchMedia 均不匹配），兜底统一为亮色 sakura-sky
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
      expect(fallbackLightStore.followSystem).toBe(true);
      expect(fallbackLightStore.systemScheme).toBe('light');
      expect(fallbackLightStore.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
      fallbackLightStore.destroy();

      // 显式关闭 followSystem 后按已保存的手动主题恢复
      writeBootHint({ theme: 'starlight-monitor', followSystem: false });
      const manualStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
      manualStore.hydrateFromStorage('main');
      expect(manualStore.followSystem).toBe(false);
      expect(manualStore.theme).toBe('starlight-monitor');
      manualStore.destroy();
    } finally {
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: originalMatchMedia,
      });
    }
  });

  it('macOS 窗口被手动钉死暗色导致 matchMedia 撒谎时，开启跟随系统仍能通过宿主真实外观立即切回浅色且不被默认偏好覆盖', async () => {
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
      expect(store.followSystem).toBe(true);
      expect(store.systemScheme).toBe('light');
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');

      // 宿主返回默认快照（theme = 'sakura-sky', followSystem = true）以及携带暗色 theme 的 followSystem 快照时，均按真实 OS 浅色保持 sakura-sky
      const snap = await tauriLikeTransport.getStudioSnapshot();
      expect(snap.preferences.theme).toBe('sakura-sky');
      expect(snap.preferences.followSystem).toBe(true);
      store.applyPreferences({
        ...snap.preferences,
        theme: 'starlight-monitor',
        activeThemeId: null,
        followSystem: true,
      });
      expect(store.followSystem).toBe(true);
      expect(store.systemScheme).toBe('light');
      expect(store.theme).toBe('sakura-sky');

      // 手动锁定暗色（starlight-monitor）
      store.selectTheme('starlight-monitor');
      expect(store.followSystem).toBe(false);
      expect(store.theme).toBe('starlight-monitor');

      // 手动锁定期间，窗口级 tauri://theme-changed 不得污染手动选择
      emitHostTheme('light');
      expect(store.followSystem).toBe(false);
      expect(store.theme).toBe('starlight-monitor');

      // 重新开启「跟随系统主题」：即便 matchMedia 仍谎报 dark，也必须通过宿主真实外观立即切回 sakura-sky
      store.setFollowSystem(true);
      await Promise.resolve();
      await Promise.resolve();
      expect(store.followSystem).toBe(true);
      expect(store.systemScheme).toBe('light');
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');

      // 系统设置实时从明亮切到暗色 -> tauri://theme-changed 毫秒级同步切到 starlight-monitor
      osScheme = 'dark';
      emitHostTheme('dark');
      expect(store.followSystem).toBe(true);
      expect(store.systemScheme).toBe('dark');
      expect(store.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.theme).toBe('starlight-monitor');

      // 系统设置再切回明亮 -> 同步切回 sakura-sky
      osScheme = 'light';
      emitHostTheme('light');
      expect(store.systemScheme).toBe('light');
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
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
      // 移动端绝不被 Rust 非 macOS 桩返回的 'light' 覆盖，保持系统暗色星月监听。
      expect(hostQueryCount).toBe(0);
      expect(store.followSystem).toBe(true);
      expect(store.systemScheme).toBe('dark');
      expect(store.theme).toBe('starlight-monitor');
      expect(document.documentElement.dataset.theme).toBe('starlight-monitor');

      // 系统切回浅色后，matchMedia change 实时切换至樱羽晴空。
      isDark = false;
      for (const cb of listeners) cb();
      expect(store.systemScheme).toBe('light');
      expect(store.theme).toBe('sakura-sky');
      expect(document.documentElement.dataset.theme).toBe('sakura-sky');
    } finally {
      store.destroy();
      Object.defineProperty(window, 'matchMedia', {
        configurable: true,
        writable: true,
        value: originalMatchMedia,
      });
    }
  });
});
