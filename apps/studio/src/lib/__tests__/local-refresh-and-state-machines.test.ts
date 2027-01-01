import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDisconnectedSnapshot } from '../constants';
import { createMockSnapshot } from '../defaults';
import { I18nStore } from '../i18n/i18n.svelte';
import { MockStudioTransport } from '../mock-transport';
import { CommunityStore } from '../stores/community.svelte';
import { DeviceStore } from '../stores/device.svelte';
import { EqWorkbenchStore } from '../stores/eq-workbench.svelte';
import { GlassStore } from '../stores/glass.svelte';
import { LogsStore } from '../stores/logs.svelte';
import { MascotStore } from '../stores/mascot.svelte';
import { OtaStore } from '../stores/ota.svelte';
import { ThemeStore } from '../stores/theme.svelte';
import { ToastStore } from '../stores/toast.svelte';
import type { StudioTransport } from '../transport';
import type {
  CommandError,
  LiquidGlassCapabilitiesDto,
  MascotDesktopStateDto,
  OtaStatusDto,
  StereoVuTelemetry,
  StudioSnapshotDto,
  VisualPreferencesDto,
} from '../types';

function makeVu(left: number, right: number): StereoVuTelemetry {
  return {
    left_peak: left,
    right_peak: right,
    average_peak: Math.round((left + right) / 2),
    sample_rate_hz: 96_000,
    clipping: false,
    bt_state: null,
    bt_codec: null,
    bt_latency_ms: null,
    bt_game_mode: null,
    bt_link_count: null,
  };
}

describe('局部刷新隔离、幂等 DOM/存储守卫与全栈状态机并发收敛', () => {
  beforeEach(() => {
    document.documentElement.removeAttribute('data-theme');
    document.documentElement.removeAttribute('data-scheme');
    document.documentElement.removeAttribute('data-glass');
    document.documentElement.removeAttribute('data-glass-intensity');
    document.documentElement.removeAttribute('data-native-glass');
    document.documentElement.lang = '';
    document.title = '';
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('DeviceStore 严格单调去重、独立 VU 通道隔离与按切片差分派发', async () => {
    const transport = new MockStudioTransport('V2Full');
    const onPreferencesSynced = vi.fn();
    const onOtaStatusSynced = vi.fn();
    const onSnapshotSynced = vi.fn();

    const store = new DeviceStore({
      transport,
      logs: new LogsStore(),
      onPreferencesSynced,
      onOtaStatusSynced,
      onSnapshotSynced,
    });
    await store.init();

    const initialSnapRef = store.snapshot;
    const initialPlatformRef = store.extendedPlatform;
    onPreferencesSynced.mockClear();
    onOtaStatusSynced.mockClear();
    onSnapshotSynced.mockClear();

    // 1. 已水合后相等 revision 直接丢弃，杜绝 IPC 返回与事件广播双重应用
    const sameRev = structuredClone(store.snapshot);
    expect(store.applySnapshot(sameRev)).toBe(false);
    expect(onPreferencesSynced).not.toHaveBeenCalled();
    expect(onOtaStatusSynced).not.toHaveBeenCalled();
    expect(onSnapshotSynced).not.toHaveBeenCalled();

    // 2. 纯 VU 递增快照仅更新 vuTelemetry，不替换 snapshot、不触发下游回调、保持 extendedPlatform 引用稳定
    const vuTickSnap: StudioSnapshotDto = {
      ...structuredClone(store.snapshot),
      revision: store.snapshot.revision + 1,
      vu: makeVu(1234, 2345),
    };
    expect(store.applySnapshot(vuTickSnap)).toBe(true);
    expect(store.snapshot).toBe(initialSnapRef);
    expect(store.extendedPlatform).toBe(initialPlatformRef);
    expect(store.vuTelemetry?.left_peak).toBe(1234);
    expect(onPreferencesSynced).not.toHaveBeenCalled();
    expect(onOtaStatusSynced).not.toHaveBeenCalled();
    expect(onSnapshotSynced).not.toHaveBeenCalled();

    // 3. 独立 studio://vu-telemetry 通道推送同样隔离主快照
    transport.pushVuTelemetry(makeVu(3456, 4567));
    expect(store.snapshot).toBe(initialSnapRef);
    expect(store.vuTelemetry?.right_peak).toBe(4567);

    // 4. 仅 OTA 变化时只触发 onOtaStatusSynced，不触发偏好或 EQ 回调
    const otaOnlySnap: StudioSnapshotDto = {
      ...structuredClone(store.snapshot),
      revision: vuTickSnap.revision + 1,
      ota: {
        ...store.snapshot.ota,
        phase: 'streaming',
        blocksSent: 42,
      },
    };
    expect(store.applySnapshot(otaOnlySnap)).toBe(true);
    expect(onOtaStatusSynced).toHaveBeenCalledTimes(1);
    expect(onPreferencesSynced).not.toHaveBeenCalled();
    expect(onSnapshotSynced).not.toHaveBeenCalled();
    expect(store.extendedPlatform).toBe(initialPlatformRef);

    store.destroy();
  });

  it('ThemeStore / GlassStore / I18nStore / OtaStore 重复相同态零冗余 DOM/Storage 写入', () => {
    const i18n = new I18nStore();
    const theme = new ThemeStore({ logs: new LogsStore(), i18n });
    const glass = new GlassStore({ logs: new LogsStore() });
    const ota = new OtaStore();

    const removePropSpy = vi.spyOn(document.documentElement.style, 'removeProperty');
    const setItemSpy = vi.spyOn(Storage.prototype, 'setItem');

    const basePrefs = theme.toPreferencesDto();
    theme.applyPreferences(basePrefs);
    glass.applyFromPreferences('liquid', 'balanced');
    i18n.applyLocale('zh-CN');

    removePropSpy.mockClear();
    setItemSpy.mockClear();

    // 重复应用完全相同的偏好 / 玻璃 / 语言：0 次 removeProperty、0 次 localStorage 写入
    theme.applyPreferences(basePrefs);
    glass.applyFromPreferences('liquid', 'balanced');
    i18n.applyLocale('zh-CN');
    expect(removePropSpy).not.toHaveBeenCalled();
    expect(setItemSpy).not.toHaveBeenCalled();

    // 内置主题间切换绝不调用 14 次 removeProperty
    theme.selectTheme('starlight-monitor');
    expect(removePropSpy).not.toHaveBeenCalled();

    // 预览自定义主题后再退出，仅在退出自定义主题时清理 inline CSS 变量
    theme.previewCustomTheme('dark', {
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
    });
    expect(removePropSpy).not.toHaveBeenCalled();
    theme.clearCustomThemePreview();
    expect(removePropSpy).toHaveBeenCalled();

    // OtaStore 重复相同状态保持引用不变
    const idle: OtaStatusDto = { ...ota.otaProgress };
    const prevRef = ota.otaProgress;
    ota.syncOtaStatus(idle);
    expect(ota.otaProgress).toBe(prevRef);

    theme.destroy();
    glass.destroy();
    ota.destroy();
  });

  it('EqWorkbenchStore.syncFromDevice 判等短路并在数值变化时按槽位复用既有 band.id', () => {
    const wb = new EqWorkbenchStore({ logs: new LogsStore() });
    const snap = createMockSnapshot('V2Full');
    wb.syncFromDevice(snap.peqBands, snap.preGainDb);
    const firstBandsRef = wb.bands;
    const originalIds = wb.bands.map((b) => b.id);

    // 数值未变时直接短路，不替换 bands 引用也不生成新 ID
    wb.syncFromDevice(snap.peqBands, snap.preGainDb);
    expect(wb.bands).toBe(firstBandsRef);
    expect(wb.bands.map((b) => b.id)).toEqual(originalIds);

    // 数值变化时按索引复用既有 band.id，避免销毁重建 SVG 与推子条 DOM
    const updatedBands = snap.peqBands.map((b, i) =>
      i === 0 ? { ...b, gain_db: b.gain_db + 2.5 } : b,
    );
    wb.syncFromDevice(updatedBands, -2.5);
    expect(wb.bands.map((b) => b.id)).toEqual(originalIds);
    expect(wb.bands[0].gain_db).toBeCloseTo(snap.peqBands[0].gain_db + 2.5, 1);
  });

  it('DeviceStore 硬件开关单飞 latest-wins 队列：快速双击开关依次翻面且支持乐观回滚', async () => {
    const base = new MockStudioTransport('V2Full');
    const sentMono: boolean[] = [];
    const resolvers: Array<() => void> = [];

    const slowTransport = Object.create(base) as StudioTransport;
    slowTransport.setSwitchWithPersistence = (req) => {
      if (req.action.switchId === 'mono_downmix') {
        sentMono.push(req.action.enabled);
      }
      return new Promise<StudioSnapshotDto>((resolve) => {
        resolvers.push(() => {
          void base.setSwitchWithPersistence(req).then(resolve);
        });
      });
    };

    const store = new DeviceStore({ transport: slowTransport, logs: new LogsStore() });
    await store.init();
    expect(store.snapshot.monoDownmix).toBe(false);

    // 快速连点两次：第一次切 true，第二次基于乐观目标派生 false 并排队单飞执行
    const p1 = store.toggleMonoDownmix();
    const p2 = store.toggleMonoDownmix();
    expect(sentMono).toEqual([true]);

    resolvers.shift()?.();
    await vi.waitFor(() => {
      expect(sentMono).toEqual([true, false]);
    });

    resolvers.shift()?.();
    await Promise.all([p1, p2]);
    expect(store.snapshot.monoDownmix).toBe(false);
    store.destroy();
  });

  it('DeviceStore.setInputSource 瞬时 ble_timeout/switch_handoff_pending 保留 queued 并按 120 ms 尾防抖排空，真实断连则丢弃队列', async () => {
    vi.useFakeTimers();
    try {
      const base = new MockStudioTransport('V2Full');
      const attempted: string[] = [];
      let rejectFirst!: (err: unknown) => void;
      let rejectHandoff!: (err: unknown) => void;
      let rejectDisconnect!: (err: unknown) => void;

      const flakyTransport = Object.create(base) as StudioTransport;
      flakyTransport.setInputSource = (src) => {
        attempted.push(src);
        if (attempted.length === 1) {
          return new Promise<StudioSnapshotDto>((_, reject) => {
            rejectFirst = reject;
          });
        }
        if (attempted.length === 3) {
          return new Promise<StudioSnapshotDto>((_, reject) => {
            rejectHandoff = reject;
          });
        }
        if (attempted.length === 5) {
          return new Promise<StudioSnapshotDto>((_, reject) => {
            rejectDisconnect = reject;
          });
        }
        return base.setInputSource(src);
      };

      const toast = new ToastStore();
      const store = new DeviceStore({ transport: flakyTransport, logs: new LogsStore(), toast });
      await store.init();

      // 1. 首跳 Aux 发出后在途改选 Optical；Aux 命中瞬时 ble_timeout 且仍在线时等待 120 ms 尾防抖后继续排空 Optical。
      const p1 = store.setInputSource('Aux');
      await vi.advanceTimersByTimeAsync(200);
      const p2 = store.setInputSource('Optical');
      rejectFirst({
        code: 'TRANSPORT_IO',
        message: 'Transient BLE timeout',
        recoverable: true,
        details: { reason: 'ble_timeout' },
      });
      for (let i = 0; i < 6; i++) await Promise.resolve();
      expect(attempted).toEqual(['Aux']);
      await vi.advanceTimersByTimeAsync(120);
      await Promise.all([p1, p2]);

      expect(attempted).toEqual(['Aux', 'Optical']);
      expect(store.snapshot.inputSource).toBe('Optical');

      // 2. 在途遇到 switch_handoff_pending：抑制红错 Toast，不清空 queued，尾防抖 120 ms 后继续排空 Coax。
      store.clearError();
      toast.clear();
      const pHandoff1 = store.setInputSource('Aux');
      await vi.advanceTimersByTimeAsync(200);
      const pHandoff2 = store.setInputSource('Coax');
      rejectHandoff({
        code: 'TRANSPORT_IO',
        message: 'Intentional switch handoff in progress',
        recoverable: true,
        details: { reason: 'switch_handoff_pending' },
      });
      for (let i = 0; i < 6; i++) await Promise.resolve();
      expect(store.lastError).toBeNull();
      expect(toast.items).toHaveLength(0);
      expect(attempted).toEqual(['Aux', 'Optical', 'Aux']);
      await vi.advanceTimersByTimeAsync(120);
      await Promise.all([pHandoff1, pHandoff2]);

      expect(attempted).toEqual(['Aux', 'Optical', 'Aux', 'Coax']);
      expect(store.snapshot.inputSource).toBe('Coax');

      // 3. 在途遇到真实断连（非可恢复原因的 TRANSPORT_IO）：立即丢弃后续排队 Usb，严禁盲发。
      const p3 = store.setInputSource('Aux');
      await vi.advanceTimersByTimeAsync(200);
      const p4 = store.setInputSource('Usb');
      rejectDisconnect({
        code: 'TRANSPORT_IO',
        message: 'BLE peripheral disconnected',
        recoverable: true,
        details: { reason: 'transport_io' },
      });
      await Promise.all([p3, p4]);

      expect(attempted).toEqual(['Aux', 'Optical', 'Aux', 'Coax', 'Aux']);
      expect(store.pendingInputSource).toBeNull();
      expect(store.inputSwitchBusy).toBe(false);
      store.destroy();
    } finally {
      vi.useRealTimers();
    }
  });

  it('DeviceStore 断连与切轨清理全部乐观态并通知 EqWorkbenchStore 清理跨设备预览与 A/B 态', async () => {
    const transport = new MockStudioTransport('V2Full');
    const wb = new EqWorkbenchStore({ logs: new LogsStore() });
    const store = new DeviceStore({
      transport,
      logs: new LogsStore(),
      onDeviceContextReset: () => wb.clearDeviceTransientState(),
    });
    await store.init();

    store.pendingVolume = 10;
    store.pendingBalanceDb = 1.5;
    store.pendingLedBrightness = 120;
    store.pendingInputSource = 'Optical';
    wb.syncFromDevice(store.snapshot.peqBands, store.snapshot.preGainDb);
    wb.saveCurrentToStash('S1');
    wb.loadExternalPreset(store.snapshot.peqBands, -1.0, 'Community Preset');
    wb.toggleAbCompare();
    expect(wb.previewSourceLabel).toBe('Community Preset');
    expect(wb.abActiveStashId).not.toBeNull();

    const disconnected = createDisconnectedSnapshot();
    disconnected.revision = store.snapshot.revision + 1;
    store.applySnapshot(disconnected);

    expect(store.pendingVolume).toBeNull();
    expect(store.pendingBalanceDb).toBeNull();
    expect(store.pendingLedBrightness).toBeNull();
    expect(store.pendingInputSource).toBeNull();
    expect(wb.previewSourceLabel).toBeNull();
    expect(wb.abActiveStashId).toBeNull();
    store.destroy();
  });

  it('ThemeStore 宿主写盘失败回滚乐观偏好、reloadFromStorage 门控乱序、并保留写盘期间跨窗广播', async () => {
    const base = new MockStudioTransport('V2Full');
    const errors: CommandError[] = [];
    const prefListeners: Array<(p: VisualPreferencesDto) => void> = [];
    let resolveWrite!: (p: VisualPreferencesDto) => void;
    let shouldFail = true;

    const customTransport = Object.create(base) as StudioTransport;
    customTransport.subscribePreferences = async (handler) => {
      prefListeners.push(handler);
      return () => {
        const idx = prefListeners.indexOf(handler);
        if (idx >= 0) prefListeners.splice(idx, 1);
      };
    };
    customTransport.setVisualPreferences = () => {
      if (shouldFail) {
        return Promise.reject({
          code: 'INTERNAL_ERROR',
          message: 'disk full',
          recoverable: true,
        });
      }
      return new Promise<VisualPreferencesDto>((resolve) => {
        resolveWrite = resolve;
      });
    };

    const store = new ThemeStore({
      logs: new LogsStore(),
      i18n: new I18nStore(),
      onError: (err) => errors.push(err),
    });
    await store.attachTransport(customTransport);
    const baseline = store.toPreferencesDto();
    store.applyPreferences(baseline);

    // 1. 宿主写入失败 -> 回滚 theme 并记录错误
    store.selectTheme('starlight-monitor');
    await Promise.resolve();
    await Promise.resolve();
    expect(store.theme).toBe(baseline.theme);
    expect(errors).toHaveLength(1);
    expect(store.lastError?.message).toBe('disk full');

    // 2. 写盘在途期间收到另一窗口更高 preferencesRevision 的跨窗广播 -> 写盘完成后对齐跨窗变更
    shouldFail = false;
    store.selectTheme('starlight-monitor');
    const peerBroadcast: VisualPreferencesDto = {
      ...store.toPreferencesDto(),
      locale: 'en-US',
      preferencesRevision: 2,
    };
    for (const listener of prefListeners) {
      listener(peerBroadcast);
    }
    resolveWrite({ ...store.toPreferencesDto(), preferencesRevision: 1 });
    await Promise.resolve();
    await Promise.resolve();
    expect(store.locale).toBe('en-US');

    store.destroy();
  });

  it('GlassStore.syncNativeWindowGlass 单调 applySeq 丢弃晚到的旧原生玻璃响应', async () => {
    const base = new MockStudioTransport('V2Full');
    const resolvers: Array<(caps: LiquidGlassCapabilitiesDto) => void> = [];
    const customTransport = Object.create(base) as StudioTransport;
    customTransport.getLiquidGlassCapabilities = async () => ({
      nativeSupported: true,
      active: true,
      backend: 'macos-ns-glass-effect',
      platform: 'macos',
    });
    customTransport.applyWindowLiquidGlass = () =>
      new Promise<LiquidGlassCapabilitiesDto>((resolve) => {
        resolvers.push(resolve);
      });

    const store = new GlassStore({ logs: new LogsStore() });
    const attachPromise = store.attachTransport(customTransport);
    await vi.waitFor(() => {
      expect(resolvers).toHaveLength(1);
    });
    // 放行 attachTransport 初始同步
    resolvers.shift()?.({
      nativeSupported: true,
      active: true,
      backend: 'macos-ns-glass-effect',
      platform: 'macos',
    });
    await attachPromise;

    // 连续切换 frosted -> off
    store.setMode('frosted');
    store.setMode('off');
    expect(resolvers).toHaveLength(2);

    // 新的 off 响应先到
    resolvers[1]?.({
      nativeSupported: true,
      active: false,
      backend: 'macos-ns-glass-effect',
      platform: 'macos',
    });
    await vi.waitFor(() => {
      expect(store.capabilities.active).toBe(false);
    });

    // 旧的 frosted 响应晚到，不得把 capabilities.active 覆写回 true
    resolvers[0]?.({
      nativeSupported: true,
      active: true,
      backend: 'macos-ns-glass-effect',
      platform: 'macos',
    });
    await Promise.resolve();
    await Promise.resolve();
    expect(store.capabilities.active).toBe(false);
    store.destroy();
  });

  it('EqWorkbenchStore 异步目录强制刷新、目标曲线防乱序与存储写失败显式记录', async () => {
    const base = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    let catalogCall = 0;
    const catalogResolvers: Array<(name: string) => void> = [];
    const curveResolvers: Array<(gain: number) => void> = [];

    const customTransport = Object.create(base) as StudioTransport;
    customTransport.fetchOfficialFrCatalog = () => {
      catalogCall += 1;
      return new Promise((resolve) => {
        catalogResolvers.push((name) =>
          resolve({
            mm3aOriginalPoints: [
              { freqHz: 20, splDb: 80 },
              { freqHz: 20_000, splDb: 80 },
            ],
            referenceCurves: [
              { uuid: 'a', name, file: '/a.txt', tags: [], sourceType: 'target' },
              { uuid: 'b', name: 'Curve B', file: '/b.txt', tags: [], sourceType: 'target' },
            ],
          }),
        );
      });
    };
    customTransport.fetchReferenceCurvePoints = () =>
      new Promise((resolve) => {
        curveResolvers.push((gain) =>
          resolve([
            { freqHz: 20, splDb: gain },
            { freqHz: 20_000, splDb: gain },
          ]),
        );
      });
    customTransport.storageUpsertPeqProfile = () =>
      Promise.reject({ code: 'INTERNAL_ERROR', message: 'sqlite readonly', recoverable: true });

    const wb = new EqWorkbenchStore({ getTransport: () => customTransport, logs });

    // force: true 必须触发新请求而不是复用在途旧请求，且旧请求晚到不得覆盖新结果
    const p1 = wb.loadOfficialFrCatalog();
    const p2 = wb.loadOfficialFrCatalog({ force: true });
    expect(catalogCall).toBe(2);
    catalogResolvers[1]?.('Fresh Curve');
    await p2;
    catalogResolvers[0]?.('Stale Curve');
    await p1;
    expect(wb.officialTargets[0]?.name).toBe('Fresh Curve');

    // 快速切两个官方曲线：先点的旧曲线晚到被丢弃
    const c1 = wb.selectTargetCurve('official-a');
    const c2 = wb.selectTargetCurve('official-b');
    curveResolvers[1]?.(85);
    await c2;
    curveResolvers[0]?.(60);
    await c1;
    expect(wb.officialTargets.find((t) => t.id === 'official-a')?.points).toEqual([]);
    expect(wb.officialTargets.find((t) => t.id === 'official-b')?.points).toHaveLength(2);

    // 存储写入失败不得静默吞错
    wb.saveCurrentToStash('Fail Stash');
    await Promise.resolve();
    await Promise.resolve();
    expect(wb.lastStorageError?.message).toBe('sqlite readonly');
    expect(logs.entries.some((e) => e.source === 'EQ_STORAGE')).toBe(true);
    wb.destroy();
  });

  it('CommunityStore 单预设防连点锁阻止双击收藏导致的计数漂移', async () => {
    const base = new MockStudioTransport('V2Full');
    await base.loginCommunity({
      region: 'cn',
      authMode: 'password',
      account: 'tester@moondrop.test',
      secret: 'secret-password',
    });
    const page = await base.listCommunityPresets();
    const targetId = page.items[0].id;

    let rpcCount = 0;
    let releaseFav!: () => void;
    const customTransport = Object.create(base) as StudioTransport;
    customTransport.toggleCommunityFavorite = (id) => {
      rpcCount += 1;
      return new Promise((resolve) => {
        releaseFav = () => {
          void base.toggleCommunityFavorite(id).then(resolve);
        };
      });
    };

    const community = new CommunityStore({ logs: new LogsStore() });
    community.attachTransport(customTransport);
    await community.loadState();
    const initialCount = community.session.favoritesCount ?? 0;

    const first = community.toggleFavorite(targetId);
    const second = community.toggleFavorite(targetId);
    expect(rpcCount).toBe(1);
    expect(await second).toBe(false);

    releaseFav();
    expect(await first).toBe(true);
    expect(community.session.favoritesCount).toBe(initialCount + 1);
    community.destroy();
  });

  it('MascotStore 单调 transitionSeq 防止过期 summon 覆盖 recall，并显式记录存储错误', async () => {
    const base = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    let resolveSummon!: (s: MascotDesktopStateDto) => void;
    let resolveRecall!: (s: MascotDesktopStateDto) => void;

    const customTransport = Object.create(base) as StudioTransport;
    customTransport.summonDesktopMascot = () =>
      new Promise<MascotDesktopStateDto>((resolve) => {
        resolveSummon = resolve;
      });
    customTransport.recallDesktopMascot = () =>
      new Promise<MascotDesktopStateDto>((resolve) => {
        resolveRecall = resolve;
      });
    customTransport.storageSetKvEntry = () =>
      Promise.reject({ code: 'INTERNAL_ERROR', message: 'mascot kv locked', recoverable: true });

    const mascot = new MascotStore({ logs });
    await mascot.attachTransport(customTransport);

    const pSummon = mascot.summonToDesktop();
    const pRecall = mascot.recallFromDesktop();

    resolveRecall({
      supported: true,
      active: false,
      ready: false,
      dockedToPopover: false,
      dockEdge: null,
      dockPopoverEnabled: true,
      isWayland: false,
      logicalX: null,
      logicalY: null,
    });
    await pRecall;
    expect(mascot.desktopState.active).toBe(false);

    // 过期 summon 晚返回不得覆盖已召回状态
    resolveSummon({
      supported: true,
      active: true,
      ready: true,
      dockedToPopover: false,
      dockEdge: null,
      dockPopoverEnabled: true,
      isWayland: false,
      logicalX: 120,
      logicalY: 120,
    });
    await pSummon;
    expect(mascot.desktopState.active).toBe(false);

    // 持久化错误被显式捕获记录
    await Promise.resolve();
    expect(mascot.lastError?.message).toBe('mascot kv locked');
    expect(logs.entries.some((e) => e.source === 'MASCOT')).toBe(true);
    mascot.destroy();
  });

  it('DeviceStore.setVolumeControlMode / setVolumeUnmuteOnUp 写盘失败时回滚并记录错误', async () => {
    const base = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const failingKvTransport = Object.create(base) as StudioTransport;
    failingKvTransport.storageSetKvEntry = () =>
      Promise.reject({ code: 'INTERNAL_ERROR', message: 'kv write denied', recoverable: true });

    const store = new DeviceStore({ transport: failingKvTransport, logs });
    await store.init();
    expect(store.volumeControlMode).toBe('absolute');
    expect(store.volumeUnmuteOnUp).toBe(true);

    store.setVolumeControlMode('relative');
    store.setVolumeUnmuteOnUp(false);
    await Promise.resolve();
    await Promise.resolve();

    expect(store.volumeControlMode).toBe('absolute');
    expect(store.volumeUnmuteOnUp).toBe(true);
    expect(store.lastError?.message).toBe('kv write denied');
    expect(logs.entries.some((e) => e.source === 'STORAGE')).toBe(true);
    store.destroy();
  });
});
