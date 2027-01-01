import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  getCachedPersonaPetSprites,
  loadPersonaPetSprites,
  MIA_PET_SPRITES,
  PERSONA_PORTRAIT_SPRITES,
  resolvePersonaPortraitSprite,
} from '../../components/mascot/persona-sprites';
import {
  capabilitiesForTrack,
  createDisconnectedSnapshot,
  MASCOT_LIMITS,
  MASCOT_SLOT_HEIGHTS,
  MAX_CUSTOM_AVATAR_BYTES,
} from '../constants';
import { MascotPetController } from '../controllers/mascot-pet-controller.svelte';
import { deriveAssistantMood, deriveMascotExpression } from '../easter-eggs';
import { enUS, I18nStore, zhCN } from '../i18n';
import { isValidAvatarDataUrl, processAvatarFile } from '../mascot-avatar';
import { MockStudioTransport } from '../mock-transport';
import { LogsStore } from '../stores/logs.svelte';
import {
  clampFloatingOpacity,
  MASCOT_CONFIG_KV_KEY,
  MASCOT_STORY_KV_KEY,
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

describe('MascotStore 持久化、共享头像键同步与安全边界钳位', () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('默认配置准确且所有修改经宿主 L2 SQLite KV 持久化并可跨实例完整恢复', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new MascotStore();
    await store.attachTransport(transport);
    expect(store.persona).toBe('mia');
    expect(store.size).toBe('balanced');
    expect(store.audioReactive).toBe(true);
    expect(store.interactiveBubble).toBe(true);
    expect(store.desktopPetOpen).toBe(false);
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
    store.setFloatingOpacity(0.78);
    store.setCustomGreeting('深夜监听也要护耳');
    await Promise.resolve();

    const entries = await transport.storageGetKvNamespace('mascot');
    expect(entries.some((e) => e.key === MASCOT_CONFIG_KV_KEY)).toBe(true);

    const restored = new MascotStore();
    await restored.attachTransport(transport);
    expect(restored.name).toBe('小星月');
    expect(restored.persona).toBe('luna');
    expect(restored.size).toBe('showcase');
    expect(restored.audioReactive).toBe(false);
    expect(restored.interactiveBubble).toBe(false);
    expect(restored.floatingOpacity).toBe(0.78);
    expect(restored.customGreeting).toBe('深夜监听也要护耳');

    restored.resetDefaults();
    expect(restored.name).toBe('');
    expect(restored.persona).toBe('mia');
    expect(restored.size).toBe('balanced');
    expect(restored.audioReactive).toBe(true);
    expect(restored.floatingOpacity).toBe(MASCOT_LIMITS.DEFAULT_FLOATING_OPACITY);
    store.destroy();
    restored.destroy();
  });

  it('通过宿主 L3 独立二进制资产目录同步头像及 themeStore.pureMonitorMode', async () => {
    const validPng = 'data:image/png;base64,iVBORw0KGgo=';
    const transport = new MockStudioTransport('V2Full');
    await transport.storagePutAssetBlob('assistant-avatar', 'assistant_avatar', validPng);

    const themeStore = new ThemeStore({ logs: new LogsStore(), i18n: new I18nStore() });
    const mascotStore = new MascotStore({ themeStore });

    await themeStore.attachTransport(transport);
    await mascotStore.attachTransport(transport);
    expect(mascotStore.customAvatar).toBe(validPng);
    expect(themeStore.customAssistantAvatar).toBe(validPng);

    // 同步 pureMonitorMode
    expect(mascotStore.pureMonitorMode).toBe(false);
    mascotStore.setPureMonitorMode(true);
    expect(themeStore.pureMonitorMode).toBe(true);
    expect(mascotStore.pureMonitorMode).toBe(true);

    // 清空头像同步清理 L3 资产目录与 ThemeStore
    expect(mascotStore.setCustomAvatar(null)).toBe(true);
    await Promise.resolve();
    expect(themeStore.customAssistantAvatar).toBeNull();
    expect(await transport.storageGetAssetBlobDataUrl('assistant_avatar')).toBeNull();
    mascotStore.destroy();
    themeStore.destroy();
  });

  it('严格执行名称、台词长度上限与不透明度范围钳位，损坏 KV 数据回退安全默认值', async () => {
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

    const transport = new MockStudioTransport('V2Full');
    await transport.storageSetKvEntry(MASCOT_CONFIG_KV_KEY, 'mascot', {
      name: '123456789012345678901234',
      persona: 'unknown_persona',
      size: 'giant',
      audioReactive: 'yes',
      floatingOpacity: -99,
      customGreeting: 'x'.repeat(80),
    });

    const store = new MascotStore();
    await store.attachTransport(transport);
    expect(store.name).toHaveLength(MASCOT_LIMITS.NAME_MAX_LEN);
    expect(store.persona).toBe('mia');
    expect(store.size).toBe('balanced');
    expect(store.audioReactive).toBe(true);
    expect(store.floatingOpacity).toBe(MASCOT_LIMITS.FLOATING_OPACITY_MIN);
    expect(store.customGreeting).toHaveLength(MASCOT_LIMITS.CUSTOM_GREETING_MAX_LEN);
    store.destroy();

    // 非对象损坏载荷不抛异常并回退默认值
    await transport.storageSetKvEntry(MASCOT_CONFIG_KV_KEY, 'mascot', '{broken-json');
    const broken = new MascotStore();
    await broken.attachTransport(transport);
    expect(broken.persona).toBe('mia');
    expect(broken.size).toBe('balanced');
    broken.destroy();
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

    // 7. ota_escort（仅在 OTA 活跃阶段进入；空闲浏览固件页绝不误报护航中）
    expect(
      deriveAssistantMood({
        theme: 'starlight-monitor',
        activeSection: 'firmware',
        snapshot: onlineSnap,
        now: daytime,
      }),
    ).toBe('calm');
    expect(
      deriveMascotExpression({
        baseMood: 'calm',
        snapshot: onlineSnap,
        activeSection: 'firmware',
        otaPhase: 'idle',
        now: daytime,
      }),
    ).toBe('calm');
    expect(
      deriveAssistantMood({
        theme: 'starlight-monitor',
        activeSection: 'firmware',
        snapshot: createConnectedSnapshot({
          ota: { ...onlineSnap.ota, phase: 'streaming' },
        }),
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
  });

  it('三位内置旗舰角色均完整覆盖半身立绘与 11 姿态透明 WebP 精灵表，且非默认角色支持按需懒加载与缓存', async () => {
    const personas = ['mia', 'haru', 'luna'] as const;
    const poses = [
      'idle',
      'walk',
      'listen_groove',
      'dock_top',
      'dock_side',
      'drag_dangle',
      'happy_tap',
      'mute_shush',
      'guard_focus',
      'sit_sleep',
      'wave_bye',
    ] as const;

    // 默认角色 mia 同步可用；三位角色立绘即刻可用
    expect(getCachedPersonaPetSprites('mia')?.sprites).toBe(MIA_PET_SPRITES);

    for (const persona of personas) {
      const portrait = PERSONA_PORTRAIT_SPRITES[persona];
      expect(portrait.idle, `${persona} portrait idle`).toBeTruthy();
      expect(portrait.happy, `${persona} portrait happy`).toBeTruthy();
      expect(portrait.idle).not.toBe(portrait.happy);
      expect(resolvePersonaPortraitSprite(persona, 'idle', 'calm', false)).toBe(portrait.idle);
      expect(resolvePersonaPortraitSprite(persona, 'idle', 'calm', true)).toBe(portrait.happy);
      expect(resolvePersonaPortraitSprite(persona, 'happy_tap', 'happy_tap', false)).toBe(
        portrait.happy,
      );

      const pack = await loadPersonaPetSprites(persona);
      expect(getCachedPersonaPetSprites(persona)).toBe(pack);
      for (const pose of poses) {
        expect(pack.sprites[pose], `${persona} 姿态 ${pose} 必须映射到有效 WebP 资源`).toBeTruthy();
      }
      expect(pack.sprites.walk).toBe(pack.sprites.idle);
      expect(pack.sprites.wave_bye).toBe(pack.sprites.happy_tap);
      expect(pack.entrance).toHaveLength(2);
      expect(new Set([...pack.entrance, ...pack.deferred]).size).toBe(
        new Set(Object.values(pack.sprites)).size,
      );
    }
  });

  it('MascotStore 同步离位/归位剧情理由、近槽磁吸状态与归位着陆欢迎气泡生命周期', async () => {
    vi.useFakeTimers();
    const transport = new MockStudioTransport('V2Full');
    const store = new MascotStore();
    await store.attachTransport(transport);

    await store.releaseToDesktop('user_summon');
    expect(store.desktopPetOpen).toBe(true);
    expect(store.departureReason).toBe('user_summon');
    await store.recallToSidebar('user_recall');
    expect(store.desktopPetOpen).toBe(false);
    expect(store.returnReason).toBe('user_recall');

    await store.summonToDesktop(null, { reason: 'music_groove' });
    expect(store.desktopActive).toBe(true);
    expect(store.departureReason).toBe('music_groove');
    const kvEntries = await transport.storageGetKvNamespace('mascot');
    const storyEntry = kvEntries.find((e) => e.key === MASCOT_STORY_KV_KEY);
    expect(JSON.stringify(storyEntry?.value ?? null)).toContain('music_groove');

    // 另一窗口实例化后可通过宿主 L2 存储即时同步离位理由
    const peer = new MascotStore();
    await peer.attachTransport(transport);
    expect(peer.departureReason).toBe('music_groove');
    peer.destroy();
    store.destroy();

    // 拖拽进入主窗侧栏 110 px 感应圈
    store.handleNearHomeSlotEvent({ near: true, distancePx: 64 });
    expect(store.nearHomeSlot).toBe(true);

    // 触发拖拽回家归位过渡
    store.handleTransitionPhaseEvent({ phase: 'returning', reason: 'drag_home' });
    expect(store.nearHomeSlot).toBe(false);
    expect(store.transitionPhase).toBe('returning');
    expect(store.returnReason).toBe('drag_home');

    store.handleTransitionPhaseEvent({ phase: 'docked_home', reason: 'drag_home' });
    expect(store.transitionPhase).toBe('docked_home');
    expect(store.landedNoticeReason).toBe('drag_home');

    // 超过着陆展示时长后自动淡出回家气泡与阶段复位
    vi.advanceTimersByTime(3_400);
    expect(store.landedNoticeReason).toBeNull();
    expect(store.transitionPhase).toBe('idle');

    // 校验 mascot 命名空间全部趣味互动与槽位文案零感叹号、英文无汉字
    const cjk = /[\u4e00-\u9fff]/;
    for (const line of [
      ...zhCN.mascot.interactions.doubleTapLines,
      ...zhCN.mascot.interactions.cocoaLines,
      ...zhCN.mascot.interactions.earListenLines,
      zhCN.mascot.interactions.dragNearHomeBubble,
      zhCN.mascot.slot.noteTitle('米娅'),
      zhCN.mascot.slot.nearHomeSlotHint,
    ]) {
      expect(line).not.toMatch(/[!！]/);
    }
    for (const line of [
      ...enUS.mascot.interactions.doubleTapLines,
      ...enUS.mascot.interactions.cocoaLines,
      ...enUS.mascot.interactions.earListenLines,
      enUS.mascot.interactions.dragNearHomeBubble,
      enUS.mascot.slot.noteTitle('Mia'),
      enUS.mascot.slot.nearHomeSlotHint,
    ]) {
      expect(line).not.toMatch(/[!！]/);
      expect(line).not.toMatch(cjk);
    }

    store.destroy();
    peer.destroy();
  });

  it('MascotPetController.syncHostWindowPosition 实时追踪宿主坐标并忽略无效值', () => {
    const controller = new MascotPetController();
    controller.syncHostWindowPosition(876, 50);
    expect(controller.currentWindowPosLogical).toEqual({ x: 876, y: 50 });

    controller.syncHostWindowPosition(120, 560);
    expect(controller.currentWindowPosLogical).toEqual({ x: 120, y: 560 });

    // 缺省或非有限值不污染现有坐标
    controller.syncHostWindowPosition(null, 300);
    expect(controller.currentWindowPosLogical).toEqual({ x: 120, y: 560 });
    controller.syncHostWindowPosition(Number.NaN, 300);
    expect(controller.currentWindowPosLogical).toEqual({ x: 120, y: 560 });
  });

  it('三窗共享事件总线执行一次召回与 returning 广播时 mascot.story 仅写入一次（零写盘风暴）', async () => {
    const transport = new MockStudioTransport('V2Full', { enableBroadcastChannel: false });
    const phaseListeners = new Set<
      (event: { phase: 'returning'; reason: 'user_recall' }) => void
    >();
    const storySetSpy = vi.spyOn(transport, 'storageSetKvEntry');
    vi.spyOn(transport, 'subscribeMascotTransitionPhase').mockImplementation(async (cb) => {
      phaseListeners.add(cb as (event: { phase: 'returning'; reason: 'user_recall' }) => void);
      return () => {
        phaseListeners.delete(cb as (event: { phase: 'returning'; reason: 'user_recall' }) => void);
      };
    });

    const main = new MascotStore();
    const popover = new MascotStore();
    const pet = new MascotStore();
    await Promise.all([
      main.attachTransport(transport),
      popover.attachTransport(transport),
      pet.attachTransport(transport),
    ]);
    storySetSpy.mockClear();

    await main.recallFromDesktop({ reason: 'user_recall' });
    for (const cb of phaseListeners) {
      cb({ phase: 'returning', reason: 'user_recall' });
    }
    await Promise.resolve();
    await Promise.resolve();

    const storyWrites = storySetSpy.mock.calls.filter(([key]) => key === MASCOT_STORY_KV_KEY);
    expect(storyWrites.length).toBeLessThanOrEqual(1);
    expect(main.returnReason).toBe('user_recall');
    expect(popover.returnReason).toBe('user_recall');
    expect(pet.returnReason).toBe('user_recall');

    main.destroy();
    popover.destroy();
    pet.destroy();
  });
});
