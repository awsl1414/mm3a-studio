import { beforeEach, describe, expect, it } from 'vitest';
import {
  advanceKonamiProgress,
  BADGE_TAP_TRIGGER_COUNT,
  KONAMI_SEQUENCE,
  resolveTemporalGreetingId,
} from '../easter-eggs';
import { I18nStore } from '../i18n';
import { LogsStore } from '../stores/logs.svelte';
import { ThemeStore } from '../stores/theme.svelte';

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
    expect(store.theme).toBe('starlight-monitor');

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
});
