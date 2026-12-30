import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  capabilitiesForTrack,
  createDisconnectedSnapshot,
  MASCOT_LIMITS,
  MASCOT_SLOT_HEIGHTS,
  MAX_CUSTOM_AVATAR_BYTES,
} from '../constants';
import { deriveAssistantMood, deriveMascotExpression } from '../easter-eggs';
import { I18nStore } from '../i18n';
import { isValidAvatarDataUrl, processAvatarFile } from '../mascot-avatar';
import { LogsStore } from '../stores/logs.svelte';
import {
  clampFloatingOpacity,
  LEGACY_ASSISTANT_AVATAR_STORAGE_KEY,
  MASCOT_CONFIG_STORAGE_KEY,
  MascotStore,
  sanitizeMascotGreeting,
  sanitizeMascotName,
} from '../stores/mascot.svelte';
import { ThemeStore } from '../stores/theme.svelte';
import type { StudioSnapshotDto } from '../types';

function createConnectedSnapshot(overrides: Partial<StudioSnapshotDto> = {}): StudioSnapshotDto {
  const base = createDisconnectedSnapshot();
  return {
    ...base,
    connected: true,
    firmwareTrack: 'V2Full',
    capabilities: capabilitiesForTrack('V2Full'),
    masterVolume: 12,
    ...overrides,
  };
}

describe('MascotStore 持久化、旧头像兼容迁移与安全边界钳位', () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('默认配置准确且所有修改会持久化到 mm3a-studio:mascot-config 并可完整恢复', () => {
    const store = new MascotStore();
    expect(store.persona).toBe('mia');
    expect(store.size).toBe('balanced');
    expect(store.audioReactive).toBe(true);
    expect(store.interactiveBubble).toBe(true);
    expect(store.floatingCompanion).toBe(false);
    expect(store.floatingOpacity).toBe(MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY);
    expect(MASCOT_SLOT_HEIGHTS).toEqual({
      compact: 108,
      balanced: 132,
      showcase: 152,
      collapsed: 62,
    });

    store.setName('小星月');
    store.setPersona('luna');
    store.setSize('showcase');
    store.setAudioReactive(false);
    store.setInteractiveBubble(false);
    store.setFloatingCompanion(true);
    store.setFloatingOpacity(0.78);
    store.setCustomGreeting('深夜监听也要护耳');
    store.setFloatingPosition({ x: 24, y: 180 });

    const persistedRaw = window.localStorage.getItem(MASCOT_CONFIG_STORAGE_KEY);
    expect(persistedRaw).not.toBeNull();

    const restored = new MascotStore();
    restored.hydrateFromStorage();
    expect(restored.name).toBe('小星月');
    expect(restored.persona).toBe('luna');
    expect(restored.size).toBe('showcase');
    expect(restored.audioReactive).toBe(false);
    expect(restored.interactiveBubble).toBe(false);
    expect(restored.floatingCompanion).toBe(true);
    expect(restored.floatingOpacity).toBe(0.78);
    expect(restored.customGreeting).toBe('深夜监听也要护耳');
    expect(restored.floatingPosition).toEqual({ x: 24, y: 180 });

    restored.resetDefaults();
    expect(restored.name).toBe('');
    expect(restored.persona).toBe('mia');
    expect(restored.size).toBe('balanced');
    expect(restored.audioReactive).toBe(true);
    expect(restored.floatingCompanion).toBe(false);
    expect(restored.floatingPosition).toBeNull();
  });

  it('无缝兼容读取与同步旧 mm3a-studio:assistant-avatar 及 themeStore.pureMonitorMode', () => {
    const validPng = 'data:image/png;base64,iVBORw0KGgo=';
    window.localStorage.setItem(LEGACY_ASSISTANT_AVATAR_STORAGE_KEY, validPng);

    const themeStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    const mascotStore = new MascotStore({ themeStore });

    // 先不调用 themeStore.hydrateFromStorage，验证 mascotStore.hydrateFromStorage 也能无缝迁移旧键
    mascotStore.hydrateFromStorage();
    expect(mascotStore.customAvatar).toBe(validPng);
    expect(themeStore.customAssistantAvatar).toBe(validPng);

    // 同步 pureMonitorMode
    expect(mascotStore.pureMonitorMode).toBe(false);
    mascotStore.setPureMonitorMode(true);
    expect(themeStore.pureMonitorMode).toBe(true);
    expect(mascotStore.pureMonitorMode).toBe(true);

    // 清空头像同步清理旧键与 ThemeStore
    expect(mascotStore.setCustomAvatar(null)).toBe(true);
    expect(themeStore.customAssistantAvatar).toBeNull();
    expect(window.localStorage.getItem(LEGACY_ASSISTANT_AVATAR_STORAGE_KEY)).toBeNull();
  });

  it('严格执行名称、台词长度上限与不透明度范围钳位，损坏 JSON 回退安全默认值', () => {
    expect(sanitizeMascotName('一二三四五六七八九十一二三四五六七八九十')).toHaveLength(
      MASCOT_LIMITS.NAME_MAX_LEN,
    );
    expect(sanitizeMascotName('  星月\n米娅  ')).toBe('星月 米娅');

    const longGreeting = 'a'.repeat(100);
    expect(sanitizeMascotGreeting(longGreeting)).toHaveLength(
      MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN,
    );

    expect(clampFloatingOpacity(0.1)).toBe(MASCOT_LIMITS.FLOATING_OPACITY_MIN);
    expect(clampFloatingOpacity(2.5)).toBe(MASCOT_LIMITS.FLOATING_OPACITY_MAX);
    expect(clampFloatingOpacity(Number.NaN)).toBe(MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY);

    window.localStorage.setItem(
      MASCOT_CONFIG_STORAGE_KEY,
      JSON.stringify({
        name: '123456789012345678901234',
        persona: 'unknown_persona',
        size: 'giant',
        audioReactive: 'yes',
        floatingOpacity: -99,
        customGreeting: 'x'.repeat(80),
        floatingPosition: { x: Number.NaN, y: 10 },
      }),
    );

    const store = new MascotStore();
    store.hydrateFromStorage();
    expect(store.name).toHaveLength(MASCOT_LIMITS.NAME_MAX_LEN);
    expect(store.persona).toBe('mia');
    expect(store.size).toBe('balanced');
    expect(store.audioReactive).toBe(true);
    expect(store.floatingOpacity).toBe(MASCOT_LIMITS.FLOATING_OPACITY_MIN);
    expect(store.customGreeting).toHaveLength(MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN);
    expect(store.floatingPosition).toBeNull();

    // 损坏 JSON 不抛异常并回退默认值
    window.localStorage.setItem(MASCOT_CONFIG_STORAGE_KEY, '{broken-json');
    const broken = new MascotStore();
    broken.hydrateFromStorage();
    expect(broken.persona).toBe('mia');
    expect(broken.size).toBe('balanced');
  });

  it('点击抚摸互动状态在 1.8 秒后自动复原，destroy 清理计时器', () => {
    vi.useFakeTimers();
    const store = new MascotStore();
    expect(store.tapActive).toBe(false);

    store.triggerTapReaction();
    expect(store.tapActive).toBe(true);
    expect(store.tapCount).toBe(1);

    vi.advanceTimersByTime(MASCOT_LIMITS.TAP_REACTION_MS - 100);
    expect(store.tapActive).toBe(true);

    vi.advanceTimersByTime(150);
    expect(store.tapActive).toBe(false);

    store.triggerTapReaction();
    store.destroy();
    expect(store.tapActive).toBe(false);
  });
});

describe('自定义头像安全校验与非法输入拒绝', () => {
  it('拒绝非法 data URL 前缀、非图片 MIME 与超过 1.5 MB 的文件', async () => {
    expect(isValidAvatarDataUrl('javascript:alert(1)')).toBe(false);
    expect(isValidAvatarDataUrl('data:text/html;base64,PHNjcmlwdD4=')).toBe(false);
    expect(isValidAvatarDataUrl('data:image/png;base64,iVBORw0KGgo=')).toBe(true);

    const store = new MascotStore();
    expect(store.setCustomAvatar('javascript:alert(1)')).toBe(false);
    expect(store.avatarErrorCode).toBe('invalid_data_url');
    expect(store.customAvatar).toBeNull();

    const textFile = new File(['hello'], 'notes.txt', { type: 'text/plain' });
    const badType = await processAvatarFile(textFile);
    expect(badType).toEqual({ ok: false, errorCode: 'invalid_file_type' });

    const oversizedBytes = new Uint8Array(MAX_CUSTOM_AVATAR_BYTES + 16);
    const bigFile = new File([oversizedBytes], 'huge.png', { type: 'image/png' });
    const tooLarge = await processAvatarFile(bigFile);
    expect(tooLarge).toEqual({ ok: false, errorCode: 'file_too_large' });

    const validSvg = new File(['<svg xmlns="http://www.w3.org/2000/svg"></svg>'], 'mascot.svg', {
      type: 'image/svg+xml',
    });
    const okRes = await processAvatarFile(validSvg);
    expect(okRes.ok).toBe(true);
    if (okRes.ok) {
      expect(isValidAvatarDataUrl(okRes.dataUrl)).toBe(true);
      expect(store.setCustomAvatar(okRes.dataUrl)).toBe(true);
      expect(store.customAvatar).toBe(okRes.dataUrl);
    }
  });
});

describe('deriveMascotExpression 10 种实时状态表情派生与优先级验证', () => {
  const daytime = new Date(2026, 5, 10, 14, 0);
  const lateNight = new Date(2026, 5, 10, 2, 30);

  it('完整覆盖全部 10 种表情并保持离线待机不误报原厂存储保护', () => {
    const offlineSnap = createDisconnectedSnapshot();
    expect(
      deriveMascotExpression({
        baseMood: 'calm',
        snapshot: offlineSnap,
        activeSection: 'console',
        vuLevel: 0.9,
        now: daytime,
      }),
    ).toBe('calm');

    const onlineSnap = createConnectedSnapshot();
    // 1. calm
    expect(
      deriveMascotExpression({
        baseMood: deriveAssistantMood({
          theme: 'starlight-monitor',
          activeSection: 'console',
          snapshot: onlineSnap,
          now: daytime,
        }),
        snapshot: onlineSnap,
        activeSection: 'console',
        vuLevel: 0,
        now: daytime,
      }),
    ).toBe('calm');

    // 2. listening（VU 活跃且开启 audioReactive）
    expect(
      deriveMascotExpression({
        baseMood: 'calm',
        snapshot: onlineSnap,
        activeSection: 'console',
        vuLevel: 0.45,
        audioReactive: true,
        now: daytime,
      }),
    ).toBe('listening');

    // 关闭 audioReactive 时不进入 listening
    expect(
      deriveMascotExpression({
        baseMood: 'calm',
        snapshot: onlineSnap,
        activeSection: 'console',
        vuLevel: 0.85,
        audioReactive: false,
        now: daytime,
      }),
    ).toBe('calm');

    // 3. muted
    expect(
      deriveMascotExpression({
        baseMood: 'calm',
        snapshot: createConnectedSnapshot({ muted: true }),
        activeSection: 'console',
        vuLevel: 0.6,
        now: daytime,
      }),
    ).toBe('muted');

    // 4. tuning
    expect(
      deriveMascotExpression({
        baseMood: 'tuning',
        snapshot: onlineSnap,
        activeSection: 'eq_community',
        vuLevel: 0.5,
        now: daytime,
      }),
    ).toBe('tuning');

    // 5. monitoring
    const monSnap = createConnectedSnapshot({ monoDownmix: true });
    expect(
      deriveMascotExpression({
        baseMood: deriveAssistantMood({
          theme: 'starlight-monitor',
          activeSection: 'console',
          snapshot: monSnap,
          now: daytime,
        }),
        snapshot: monSnap,
        activeSection: 'console',
        vuLevel: 0,
        now: daytime,
      }),
    ).toBe('monitoring');

    // 6. guarding_flash（原厂 1.2.5 在线）
    const stockSnap = createConnectedSnapshot({
      firmwareTrack: 'Stock125',
      capabilities: capabilitiesForTrack('Stock125'),
    });
    expect(
      deriveMascotExpression({
        baseMood: 'guarding_flash',
        snapshot: stockSnap,
        activeSection: 'console',
        now: daytime,
      }),
    ).toBe('guarding_flash');

    // 7. ota_escort（固件页或 OTA 活跃阶段）
    expect(
      deriveMascotExpression({
        baseMood: 'ota_escort',
        snapshot: onlineSnap,
        activeSection: 'firmware',
        now: daytime,
      }),
    ).toBe('ota_escort');
    expect(
      deriveMascotExpression({
        baseMood: 'calm',
        snapshot: onlineSnap,
        activeSection: 'console',
        otaPhase: 'streaming',
        now: daytime,
      }),
    ).toBe('ota_escort');

    // 8. night_owl（00:00–05:00）
    expect(
      deriveMascotExpression({
        baseMood: 'night_owl',
        snapshot: onlineSnap,
        activeSection: 'console',
        vuLevel: 0,
        now: lateNight,
      }),
    ).toBe('night_owl');

    // 9. secret_overdrive
    expect(
      deriveMascotExpression({
        baseMood: 'secret_overdrive',
        snapshot: onlineSnap,
        activeSection: 'console',
        theme: 'vdsf-overdrive',
        now: daytime,
      }),
    ).toBe('secret_overdrive');

    // 10. happy_tap（点击抚摸瞬态最高优先级）
    expect(
      deriveMascotExpression({
        baseMood: 'secret_overdrive',
        snapshot: onlineSnap,
        activeSection: 'firmware',
        theme: 'vdsf-overdrive',
        tapped: true,
        now: daytime,
      }),
    ).toBe('happy_tap');
  });

  it('desktopRoaming / desktopDockPopover 持久化且 pureMonitorMode 立即复位桌面活跃状态', () => {
    const themeStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    const store = new MascotStore({ themeStore });
    expect(store.desktopRoaming).toBe(true);
    expect(store.desktopDockPopover).toBe(true);

    store.setDesktopRoaming(false);
    store.syncDesktopStateFromHost({
      supported: true,
      active: true,
      ready: true,
      dockedToPopover: true,
      dockEdge: 'left_peek',
      dockPopoverEnabled: true,
      isWayland: false,
      logicalX: 900,
      logicalY: 120,
    });
    expect(store.desktopActive).toBe(true);
    expect(store.desktopDockedPopover).toBe(true);
    expect(store.desktopDockEdge).toBe('left_peek');

    // 开启纯净监听模式时立即复位桌面桌宠激活与停靠状态
    store.setPureMonitorMode(true);
    expect(store.desktopActive).toBe(false);
    expect(store.desktopDockedPopover).toBe(false);
    expect(store.desktopDockEdge).toBeNull();

    const restored = new MascotStore();
    restored.hydrateFromStorage();
    expect(restored.desktopRoaming).toBe(false);
  });
});
