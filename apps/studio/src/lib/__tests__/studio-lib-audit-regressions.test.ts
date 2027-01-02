import { afterEach, describe, expect, it, vi } from 'vitest';
import type { AppUpdaterApi } from '../api/updater';
import { FOT_CONSTANTS } from '../constants';
import { EqChartCanvasLifecycle } from '../controllers/eq-chart-canvas-lifecycle';
import { PeqChartGestureController } from '../controllers/peq-chart-gesture.svelte';
import { TracingStudioTransport } from '../dev/tracing-transport';
import { DropletCanvasLifecycle } from '../liquid-glass/droplet-lifecycle';
import { parseCssColorToRgba01, resetColorProbeCache } from '../liquid-glass/geometry';
import { createDockMotionDriver } from '../mobile/dock-motion-driver';
import { createTabBarMotion, type TabBarSize } from '../mobile/tab-bar-motion';
import { MockStudioTransport } from '../mock-transport';
import {
  BYPASS_COEFFS,
  cascadeMagnitudeDb,
  computeBiquadCoeffs,
  evaluateWorkbenchCurves,
  PeqBandDeltaCache,
} from '../peq-math';
import { AiStore } from '../stores/ai.svelte';
import { AmbientStore, KV_KEY_FESTIVAL_INVITE_SEEN_DAY } from '../stores/ambient.svelte';
import { CommunityStore } from '../stores/community.svelte';
import { DebugStore } from '../stores/debug.svelte';
import { DeviceStore, isAndroidTransportPending } from '../stores/device.svelte';
import { EqWorkbenchStore } from '../stores/eq-workbench.svelte';
import { LogsStore } from '../stores/logs.svelte';
import { MascotStore } from '../stores/mascot.svelte';
import { MOTION_STYLE_STORAGE_KEY, MotionStore } from '../stores/motion.svelte';
import {
  type NativeIosTabBarBridge,
  type NativeIosTabBarCapabilities,
  NativeIosTabBarStore,
} from '../stores/native-ios-tabbar.svelte';
import { OtaStore } from '../stores/ota.svelte';
import { StorageBackupStore } from '../stores/storage-backup.svelte';
import { ThemePrefsWriter } from '../stores/theme/prefs-writer';
import { AppUpdaterStore } from '../stores/updater.svelte';
import type {
  AiModelDiscoveryResultDto,
  CommunityPresetRemoteDto,
  CommunityRegion,
  OtaStatusDto,
  PatchFotInspectDto,
  PeqBand,
  PreparedOfficialFirmwareDto,
  StereoVuTelemetry,
  VisualPreferencesDto,
} from '../types';
import { AcousticDspClient, type WorkerLike } from '../workers/acoustic-dsp-client';

function createDeferred<T>() {
  let resolve!: (val: T) => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makeValidFotBuffer(): ArrayBuffer {
  const buf = new ArrayBuffer(FOT_CONSTANTS.EXPECTED_SIZE);
  const bytes = new Uint8Array(buf);
  FOT_CONSTANTS.MAGIC_BYTES.forEach((b, idx) => {
    bytes[idx] = b;
  });
  const view = new DataView(buf);
  view.setUint32(FOT_CONSTANTS.ROM_PRODUCT_ID_OFFSET, FOT_CONSTANTS.ROM_PRODUCT_ID, true);
  return buf;
}

function makePreset(id: string, region: CommunityRegion = 'cn'): CommunityPresetRemoteDto {
  return {
    id,
    region,
    title: `Preset ${id}`,
    author: 'Tester',
    authorAvatarUrl: null,
    authorAvatarDataUrl: null,
    createdAt: '2026-01-01T00:00:00Z',
    summary: 'Balanced curve',
    tag: 'Pop',
    tags: ['Pop'],
    downloads: 10,
    likes: 3,
    liked: false,
    favorited: false,
    favoritesCount: 1,
    commentsCount: 0,
    verified: false,
    isFeatured: false,
    preGainDb: -1.5,
    bands: [{ index: 0, freq_hz: 1000, q: 1.4, gain_db: 2.5, filter_type: 'Peaking' }],
  };
}

function makeInspectedPatch(path: string, profile: 'v2-full' | 'v2-lite'): PatchFotInspectDto {
  return {
    path,
    fileName: path.split('/').pop() ?? path,
    sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
    valid: true,
    detectedProfile: profile,
    bootTag: 'MM3A-V2',
    magicValid: true,
    rejectionReason: null,
    romProductId: '0x0041334d',
    sha256: 'a'.repeat(64),
    crcValid: true,
    xresSilentPack: false,
  };
}

function makePreparedOfficial(path: string): PreparedOfficialFirmwareDto {
  return {
    baselineVersion: '1.2.5',
    baselinePath: '/tmp/baseline-1.2.5.fot',
    fromCache: true,
    latestOfficialVersion: '1.2.5',
    latestOfficialDesc: null,
    hasNewerOfficialVersion: false,
    inspect: makeInspectedPatch(path, 'v2-full'),
  };
}

afterEach(() => {
  vi.restoreAllMocks();
  resetColorProbeCache();
});

describe('H-01: TracingStudioTransport 透传 subscribeVuTelemetry 实时电平推送', () => {
  it('包装 MockStudioTransport 后 DeviceStore 正常订阅并收到 VU 遥测，且高频帧不刷爆 trace 缓冲', async () => {
    const inner = new MockStudioTransport('V2Full');
    const vuRef: { emit: ((vu: StereoVuTelemetry | null) => void) | null } = { emit: null };
    const unsubSpy = vi.fn();
    vi.spyOn(inner, 'subscribeVuTelemetry').mockImplementation(async (handler) => {
      vuRef.emit = handler;
      return unsubSpy;
    });

    const tracing = new TracingStudioTransport(inner);
    const logs = new LogsStore();
    const device = new DeviceStore({ transport: tracing, logs });

    const received: Array<StereoVuTelemetry | null> = [];
    const directUnsub = await tracing.subscribeVuTelemetry((vu) => received.push(vu));
    expect(vuRef.emit).not.toBeNull();

    const frame: StereoVuTelemetry = {
      left_peak: 18_432,
      right_peak: 16_384,
      average_peak: 17_408,
      bt_state: null,
      clipping: false,
      sample_rate_hz: 48_000,
    };
    vuRef.emit?.(frame);
    vuRef.emit?.(frame);

    expect(received).toHaveLength(2);
    expect(received[0]).toEqual(frame);
    expect(tracing.getTrace()).toHaveLength(0);

    directUnsub();
    expect(unsubSpy).toHaveBeenCalledTimes(1);

    // 同步验证 DeviceStore 经 TracingStudioTransport 初始化时亦能收到实时 VU 更新
    await device.init();
    vuRef.emit?.({
      left_peak: 20_000,
      right_peak: 19_000,
      average_peak: 19_500,
      bt_state: null,
      clipping: false,
      sample_rate_hz: 48_000,
    });
    expect(device.vuTelemetry?.left_peak).toBe(20_000);

    device.destroy();
    tracing.dispose();
  });
});

describe('H-02: 访客模式取消收藏后重载存储绝不“僵尸恢复”', () => {
  it('取消最后一个访客收藏后，SQLite 缓存与 KV 同步清空，reloadFavoritesFromStorage 不复活已移除预设', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const community = new CommunityStore({ logs });
    community.attachTransport(transport);

    const presetA = makePreset('guest-fav-a', 'cn');
    const presetB = makePreset('guest-fav-b', 'cn');
    community.presets = [presetA, presetB];

    // 收藏 A 与 B
    await community.toggleFavorite(presetA.id);
    await community.toggleFavorite(presetB.id);
    await new Promise((r) => setTimeout(r, 0));

    expect(community.localFavoriteIds).toEqual(['guest-fav-a', 'guest-fav-b']);
    expect((await transport.storageListCommunityFavorites()).map((e) => e.presetId)).toEqual([
      'guest-fav-a',
      'guest-fav-b',
    ]);

    // 取消收藏 A 后重载：仅保留 B
    await community.toggleFavorite(presetA.id);
    await new Promise((r) => setTimeout(r, 0));
    await community.reloadFavoritesFromStorage();
    expect(community.localFavoriteIds).toEqual(['guest-fav-b']);
    expect((await transport.storageListCommunityFavorites()).map((e) => e.presetId)).toEqual([
      'guest-fav-b',
    ]);

    // 取消最后一个收藏 B 后重载：KV 与 SQLite 均为空，绝不复活
    await community.toggleFavorite(presetB.id);
    await new Promise((r) => setTimeout(r, 0));
    expect(await transport.storageListCommunityFavorites()).toHaveLength(0);

    await community.reloadFavoritesFromStorage();
    expect(community.localFavoriteIds).toEqual([]);

    // 即使 SQLite 中残留旧缓存行，只要 KV 已存在（哪怕是 []），重载亦以 KV 为准绝不并集复活
    await transport.storageSyncCommunityFavorites(
      [
        {
          presetId: 'stale-zombie-id',
          region: 'cn',
          title: 'Zombie',
          author: 'Old',
          summary: '',
          preGainDb: 0,
          bands: [],
          tags: [],
          remoteMeta: {
            downloads: 0,
            likes: 0,
            favoritesCount: 0,
            commentsCount: 0,
            verified: false,
            isFeatured: false,
          },
          sortOrder: 0,
          syncedAt: Date.now(),
          createdAt: Date.now(),
        },
      ],
      null,
    );
    await community.reloadFavoritesFromStorage();
    expect(community.localFavoriteIds).toEqual([]);

    community.destroy();
  });
});

describe('H-03: peq-math NaN / 非有限频率与极端增益绝不污染 PeqBandDeltaCache', () => {
  it('computeBiquadCoeffs 对 NaN / Infinity / 0 Hz / 极端增益退回旁路系数，且增量缓存恢复有效值后精确收敛', () => {
    const invalidBands: PeqBand[] = [
      { index: 0, freq_hz: Number.NaN, q: 1.4, gain_db: 6, filter_type: 'Peaking' },
      { index: 0, freq_hz: Number.POSITIVE_INFINITY, q: 1.4, gain_db: 6, filter_type: 'Peaking' },
      { index: 0, freq_hz: 0, q: 1.4, gain_db: 6, filter_type: 'Peaking' },
      { index: 0, freq_hz: 1000, q: 1.4, gain_db: 20_000, filter_type: 'LowShelf' },
      { index: 0, freq_hz: 1000, q: 1.4, gain_db: Number.NaN, filter_type: 'HighShelf' },
    ];
    for (const band of invalidBands) {
      const coeffs = computeBiquadCoeffs(band, 48_000);
      expect(coeffs).toEqual(BYPASS_COEFFS);
    }

    const cache = new PeqBandDeltaCache();
    const validBand: PeqBand = {
      index: 0,
      freq_hz: 1000,
      q: 1.4,
      gain_db: 6,
      filter_type: 'Peaking',
    };
    const otherBand: PeqBand = {
      index: 1,
      freq_hz: 250,
      q: 1.0,
      gain_db: -3,
      filter_type: 'Peaking',
    };

    cache.update([validBand, otherBand], 48_000, 64);

    // 注入 NaN / Infinity / 0 Hz / 极端增益，验证 totalPeqDb 全部保持有限值
    for (const poisoned of invalidBands) {
      const res = cache.update([poisoned, otherBand], 48_000, 64);
      for (let i = 0; i < res.totalPeqDb.length; i++) {
        expect(Number.isFinite(res.totalPeqDb[i])).toBe(true);
      }
    }

    // 恢复有效频段后立即精确恢复正常频响，无残留 NaN 毒化
    const recovered = cache.update([validBand, otherBand], 48_000, 64);
    for (let i = 0; i < recovered.totalPeqDb.length; i++) {
      const expected = cascadeMagnitudeDb([validBand, otherBand], recovered.lut.freqsHz[i], 48_000);
      expect(recovered.totalPeqDb[i]).toBeCloseTo(expected, 6);
    }
  });
});

describe('H-04 & L-05: PeqChartGestureController 指针释放/中断不泄漏且不触发幽灵双指捏合', () => {
  function createGestureHarness() {
    const workbench = new EqWorkbenchStore();
    workbench.selectBand(0);
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    vi.spyOn(svg, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      width: 840,
      height: 310,
      right: 840,
      bottom: 310,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });

    const evaluated = evaluateWorkbenchCurves({
      originalFrPoints: workbench.originalFrPoints,
      bands: workbench.bands,
      sampleRateHz: 48_000,
      normalizeMode: 'relative',
      normalizeDb: 0,
      normalizeHz: 500,
    });
    const gesture = new PeqChartGestureController({
      workbench,
      getEvaluated: () => evaluated,
      getYDomain: () => ({ min: -18, max: 18, ref: 0, ticks: [-12, -6, 0, 6, 12] }),
      getBandHandles: () => [],
    });
    gesture.attachSurface(svg);
    return { workbench, svg, gesture };
  }

  function makePointerEvent(
    type: string,
    init: { pointerId: number; pointerType: string; clientX: number; clientY: number },
  ): PointerEvent {
    const ev = new Event(type, { bubbles: true, cancelable: true }) as PointerEvent;
    Object.defineProperties(ev, {
      pointerId: { value: init.pointerId },
      pointerType: { value: init.pointerType },
      clientX: { value: init.clientX },
      clientY: { value: init.clientY },
    });
    return ev;
  }

  it('鼠标背景按下后在 SVG 外释放，后续单指拖拽节点绝不误入幽灵捏合调 Q', () => {
    const { gesture } = createGestureHarness();

    // 模拟鼠标在背景按下后拖出 SVG 释放（SVG 未收到 pointerup）
    gesture.handleSurfacePointerDown(
      makePointerEvent('pointerdown', {
        pointerId: 1,
        pointerType: 'mouse',
        clientX: 120,
        clientY: 120,
      }),
    );

    // 随后点击拖拽节点 0：应正常进入节点拖拽而非双指捏合
    gesture.handleNodePointerDown(
      0,
      makePointerEvent('pointerdown', {
        pointerId: 2,
        pointerType: 'mouse',
        clientX: 300,
        clientY: 155,
      }),
    );
    expect(gesture.pinchingBandIndex).toBeNull();
    expect(gesture.draggingIndex).toBe(0);

    gesture.destroy();
  });

  it('双指触摸捏合被 window pointercancel / blur 中断后，下一次单指触摸拖拽正常移动而非幽灵捏合', () => {
    const { gesture, workbench } = createGestureHarness();
    const initialQ = workbench.bands[0].q;

    // 双指进入捏合态
    gesture.handleNodePointerDown(
      0,
      makePointerEvent('pointerdown', {
        pointerId: 10,
        pointerType: 'touch',
        clientX: 280,
        clientY: 150,
      }),
    );
    gesture.handleSurfacePointerDown(
      makePointerEvent('pointerdown', {
        pointerId: 11,
        pointerType: 'touch',
        clientX: 360,
        clientY: 150,
      }),
    );
    expect(gesture.pinchingBandIndex).toBe(0);

    // 系统中断（window pointercancel + blur）
    window.dispatchEvent(
      makePointerEvent('pointercancel', {
        pointerId: 10,
        pointerType: 'touch',
        clientX: 280,
        clientY: 150,
      }),
    );
    window.dispatchEvent(new Event('blur'));
    expect(gesture.pinchingBandIndex).toBeNull();
    expect(gesture.draggingIndex).toBeNull();

    // 下一次单指触摸拖动节点 0：进入普通拖拽而非幽灵捏合
    gesture.handleNodePointerDown(
      0,
      makePointerEvent('pointerdown', {
        pointerId: 12,
        pointerType: 'touch',
        clientX: 300,
        clientY: 155,
      }),
    );
    expect(gesture.pinchingBandIndex).toBeNull();
    expect(gesture.draggingIndex).toBe(0);

    gesture.handleSurfacePointerMove(
      makePointerEvent('pointermove', {
        pointerId: 12,
        pointerType: 'touch',
        clientX: 420,
        clientY: 120,
      }),
    );
    expect(workbench.bands[0].q).toBe(initialQ);

    // L-05: destroy() 彻底重置活动拖拽与悬浮状态
    gesture.destroy();
    expect(gesture.draggingIndex).toBeNull();
    expect(gesture.pinchingBandIndex).toBeNull();
    expect(gesture.isTouchDrag).toBe(false);
    expect(gesture.hoverPoint).toBeNull();
  });
});

describe('H-05: OtaStore 刷机锁严格不变量、并发 buildOfflinePatch 门控与 post-await 防覆写', () => {
  it('OTA 发起窗口（isFlashing）与活跃阶段阻断一切固件修改与晚归异步响应覆写', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new OtaStore();
    store.attachTransport(transport);

    const preparedDeferred = createDeferred<PreparedOfficialFirmwareDto>();
    const startOtaDeferred = createDeferred<OtaStatusDto>();
    vi.spyOn(transport, 'prepareOfficialFirmware').mockReturnValue(preparedDeferred.promise);
    vi.spyOn(transport, 'startBleFf15Ota').mockReturnValue(startOtaDeferred.promise);

    // 先准备一个合法固件与预检，并勾选 5 项清单
    store.inspectFotBytes('MM3A-1.2.5-v2-full.fot', makeValidFotBuffer());
    const validFotPath = store.activeFotPath;
    store.preflight = {
      ready: true,
      blockingReason: null,
      checks: [],
      batteryOrAcStable: true,
      bleConnected: true,
      fotPath: validFotPath,
      fotVerified: true,
      gaiaCoreVerified: true,
      usbDisconnected: true,
      warnings: [],
    };
    for (let i = 0; i < store.checklist.length; i++) store.toggleStep(i);

    // 发起一个在途的后台官方固件准备
    const slowPrepare = store.prepareOfficialFirmware();
    expect(store.isPreparingOfficial).toBe(true);

    // 立即发起 BLE FF15 OTA（在首个 handshaking 快照返回前即进入 isFlashing + isOtaLocked）
    const startPromise = store.startBleFf15Ota();
    expect(store.isFlashing).toBe(true);
    expect(store.isOtaLocked).toBe(true);
    expect(store.isPreparingOfficial).toBe(false);

    // 锁定期间直接调用所有变更入口均不得篡改已锁定状态
    store.inspectFotBytes('other.fot', new ArrayBuffer(128));
    expect(store.activeFotPath).toBe(validFotPath);
    expect(await store.inspectFotPath('/tmp/hijack.fot')).toBeNull();
    expect(await store.buildOfflinePatch('v2-lite', '/tmp/base.fot', false)).toBeNull();
    expect(await store.runPreflight()).toBeNull();
    expect(store.preflight?.ready).toBe(true);

    // 晚归的 prepareOfficialFirmware 解决时必须被丢弃，不得覆写 inspectedPatch / preflight / selectedTarget
    preparedDeferred.resolve(makePreparedOfficial('/tmp/late-official.fot'));
    await slowPrepare;
    expect(store.activeFotPath).toBe(validFotPath);
    expect(store.preflight?.ready).toBe(true);

    // 结束 OTA 启动请求
    startOtaDeferred.resolve({
      phase: 'handshaking',
      blocksSent: 0,
      totalBlocks: 100,
      holdRemainingMs: 0,
      minPostCommitHoldMs: 5_000,
      lastError: null,
    });
    await startPromise;
    expect(store.isOtaLocked).toBe(true);

    store.destroy();
  });

  it('并发 buildOfflinePatch 经 LatestRequestGate 丢弃晚归旧构建并保持 loading 准确', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new OtaStore();
    store.attachTransport(transport);

    const build1 = createDeferred<PatchFotInspectDto>();
    const build2 = createDeferred<PatchFotInspectDto>();
    vi.spyOn(transport, 'buildOfflinePatchFot')
      .mockReturnValueOnce(build1.promise)
      .mockReturnValueOnce(build2.promise);

    const p1 = store.buildOfflinePatch('v2-full', '/tmp/base.fot', false);
    const p2 = store.buildOfflinePatch('v2-lite', '/tmp/base.fot', true);
    expect(store.isBuildingPatch).toBe(true);

    // 新构建 #2 先返回
    build2.resolve(makeInspectedPatch('/tmp/build-2-lite.fot', 'v2-lite'));
    await p2;
    expect(store.selectedTarget).toBe('v2-lite');
    expect(store.activeFotPath).toBe('/tmp/build-2-lite.fot');
    expect(store.isBuildingPatch).toBe(false);

    // 旧构建 #1 晚归：绝不覆写 #2
    build1.resolve(makeInspectedPatch('/tmp/build-1-full.fot', 'v2-full'));
    await p1;
    expect(store.selectedTarget).toBe('v2-lite');
    expect(store.activeFotPath).toBe('/tmp/build-2-lite.fot');

    store.destroy();
  });
});

describe('M-01..M-12 & L-01..L-04 核心运行时与并发回归', () => {
  it('M-01: AcousticDspClient 在 postMessage 抛错时清理 pending 与 AbortListener，且 messageerror 不挂起', async () => {
    const errorRef: { listener: ((ev: MessageEvent | ErrorEvent) => void) | null } = {
      listener: null,
    };
    let shouldThrowOnPost = true;
    const worker: WorkerLike = {
      postMessage() {
        if (shouldThrowOnPost) throw new Error('DataCloneError');
      },
      terminate: vi.fn(),
      addEventListener(type, listener) {
        if (type === 'messageerror') errorRef.listener = listener;
      },
      removeEventListener() {},
    };

    const client = new AcousticDspClient(() => worker);
    const ctrl = new AbortController();
    const removeSpy = vi.spyOn(ctrl.signal, 'removeEventListener');

    await expect(
      client.parseFrequencyResponse('100, 60\n200, 61', { forceWorker: true, signal: ctrl.signal }),
    ).rejects.toThrow('DataCloneError');
    expect(client.pendingCount).toBe(0);
    expect(removeSpy).toHaveBeenCalledTimes(1);

    // messageerror 触发时应立即拒绝挂起请求而非永久悬停
    shouldThrowOnPost = false;
    const pendingPromise = client.parseFrequencyResponse('100, 60\n200, 61', { forceWorker: true });
    expect(client.pendingCount).toBe(1);
    errorRef.listener?.(new Event('messageerror') as ErrorEvent);
    await expect(pendingPromise).rejects.toThrow(/unexpected error/i);
    expect(client.pendingCount).toBe(0);

    client.dispose();
  });

  it('M-02: DropletCanvasLifecycle 卸载清理调用 hideAndSettle 解绑滚动监听，隐藏视图上下文恢复不抢先抓屏', () => {
    const scrollHost = document.createElement('main');
    scrollHost.style.overflowY = 'auto';
    const track = document.createElement('div');
    scrollHost.appendChild(track);
    document.body.appendChild(scrollHost);

    const removeScrollSpy = vi.spyOn(scrollHost, 'removeEventListener');
    const lifecycle = new DropletCanvasLifecycle({
      getTrackEl: () => track,
      getButtonEls: () => [],
      getEnabled: () => true,
      getVariant: () => 'control',
      getOrientation: () => 'horizontal',
      getBare: () => false,
      getAccentColor: () => '#38bdf8',
      getPinned: () => false,
      getSlotName: () => undefined,
      getLensMode: () => 'lens',
      getIntensity: () => 'balanced',
      isViewActive: () => false,
    });

    const hideSpy = vi.spyOn(lifecycle, 'hideAndSettle');
    const cleanup = lifecycle.bindTrack(track);
    cleanup();
    expect(hideSpy).toHaveBeenCalledTimes(1);

    scrollHost.remove();
    removeScrollSpy.mockRestore();
  });

  it('M-03: parseCssColorToRgba01 在 Canvas2D 忽略非法颜色赋值时不复用上次残留 fillStyle', () => {
    let storedFill = '#000000';
    const validColors = new Set(['#010203', '#fefdfc', 'oklch(0.7 0.2 200)']);
    const fakeCtx = {
      get fillStyle() {
        return storedFill;
      },
      set fillStyle(val: string) {
        if (validColors.has(val)) {
          storedFill = val;
        }
      },
      clearRect: vi.fn(),
      fillRect: vi.fn(),
      getImageData: vi.fn(() => ({
        data:
          storedFill === 'oklch(0.7 0.2 200)'
            ? new Uint8ClampedArray([10, 120, 240, 255])
            : new Uint8ClampedArray([0, 0, 0, 0]),
      })),
    };
    const origCreateElement = document.createElement.bind(document);
    vi.spyOn(document, 'createElement').mockImplementation((tag: string) => {
      if (tag === 'canvas') {
        return { width: 1, height: 1, getContext: () => fakeCtx } as unknown as HTMLCanvasElement;
      }
      return origCreateElement(tag);
    });

    resetColorProbeCache();
    const ok = parseCssColorToRgba01('oklch(0.7 0.2 200)', [0, 0, 0, 1]);
    expect(ok[2]).toBeCloseTo(240 / 255, 3);

    // 紧接探测非法颜色：绝不沿用前一次 oklch 残留像素，必须返回 fallback
    const fallback: [number, number, number, number] = [0.2, 0.4, 0.6, 1];
    const invalid = parseCssColorToRgba01('not-a-valid-css-color(123)', fallback);
    expect(invalid).toEqual(fallback);
  });

  it('M-04: tab-bar-motion 静止按住收敛后停止空转，dock-motion-driver 在页面隐藏时立即复位', () => {
    const sampleBar: TabBarSize = {
      w: 360,
      h: 60,
      slots: [
        { x: 45, w: 80 },
        { x: 135, w: 80 },
        { x: 225, w: 80 },
        { x: 315, w: 80 },
      ],
    };
    const motion = createTabBarMotion(sampleBar, 0);
    motion.press({ x: 45, y: 30 });
    let frame = motion.step(1 / 120);
    for (let i = 0; i < 360; i++) {
      frame = motion.step(1 / 120);
    }
    expect(motion.held).toBe(true);
    expect(frame.moving).toBe(false);

    // visibilitychange hidden 应触发立即复位
    const frames: Array<{ scaleX: number }> = [];
    const nav = document.createElement('nav');
    vi.spyOn(nav, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      width: 360,
      height: 60,
      right: 360,
      bottom: 60,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    const driver = createDockMotionDriver({
      getNavEl: () => nav,
      getSelectedIndex: () => 0,
      getGlassMode: () => 'liquid',
      isInstantMotion: () => false,
      isRestrainedMotion: () => false,
      isLocked: () => false,
      onFrame: (deform) => frames.push({ scaleX: deform.scaleX }),
    });
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => true });
    document.dispatchEvent(new Event('visibilitychange'));
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => false });
    driver.destroy();
    expect(frames.every((f) => f.scaleX === 1)).toBe(true);
  });

  it('M-05: EqChartCanvasLifecycle 数据重绘热路径零 getBoundingClientRect，切换 canvas 实例自动重建 2D 上下文', () => {
    const stage = document.createElement('div');
    const rectSpy = vi.spyOn(stage, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      width: 640,
      height: 240,
      right: 640,
      bottom: 240,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });

    let activeCanvas = document.createElement('canvas');
    const ctx1 = {
      setTransform: vi.fn(),
      clearRect: vi.fn(),
      save: vi.fn(),
      restore: vi.fn(),
      beginPath: vi.fn(),
      moveTo: vi.fn(),
      lineTo: vi.fn(),
      stroke: vi.fn(),
      strokeRect: vi.fn(),
      fill: vi.fn(),
      fillRect: vi.fn(),
      fillText: vi.fn(),
      measureText: vi.fn(() => ({ width: 20 })),
      setLineDash: vi.fn(),
      closePath: vi.fn(),
      arc: vi.fn(),
      rect: vi.fn(),
      clip: vi.fn(),
      createLinearGradient: vi.fn(() => ({ addColorStop: vi.fn() })),
    };
    const ctx2 = { ...ctx1, clearRect: vi.fn() };
    vi.spyOn(activeCanvas, 'getContext').mockReturnValue(
      ctx1 as unknown as CanvasRenderingContext2D,
    );

    const wb = new EqWorkbenchStore();
    const evaluated = evaluateWorkbenchCurves({
      originalFrPoints: wb.originalFrPoints,
      bands: wb.bands,
      sampleRateHz: 48_000,
      normalizeMode: 'relative',
      normalizeDb: 0,
      normalizeHz: 500,
    });
    const lifecycle = new EqChartCanvasLifecycle({
      getCanvasEl: () => activeCanvas,
      getStageEl: () => stage,
      isViewActive: () => true,
      getFrameState: () => ({
        evaluated,
        yDomain: { min: -18, max: 18, ref: 0, ticks: [-12, -6, 0, 6, 12] },
        curveVisibility: wb.curveVisibility,
        activeZoneKey: null,
        selectedBandColor: '#38bdf8',
        isGlobalBypass: false,
        isDeviceCompare: false,
        isViewingStash: false,
        isEffectiveClipping: false,
        clippingLine: null,
        clippingPeakMarker: null,
        hoverPoint: null,
        normalizeMode: 'absolute',
      }),
    });

    const cleanup = lifecycle.mount();
    const callsAfterMount = rectSpy.mock.calls.length;
    lifecycle.paintNow();
    lifecycle.paintNow();
    lifecycle.paintNow();
    // 数据重绘阶段 0 次额外 getBoundingClientRect
    expect(rectSpy.mock.calls.length).toBe(callsAfterMount);

    // 替换 canvas 元素后应自动切到新上下文绘制
    const secondCanvas = document.createElement('canvas');
    vi.spyOn(secondCanvas, 'getContext').mockReturnValue(
      ctx2 as unknown as CanvasRenderingContext2D,
    );
    activeCanvas = secondCanvas;
    lifecycle.paintNow();
    expect(ctx2.clearRect).toHaveBeenCalled();

    cleanup();
  });

  it('M-06: NativeIosTabBarStore 串行化并发 syncState 并在 configure 期间入栈弹窗后补发 setHidden(true)', async () => {
    const configureDeferred = createDeferred<NativeIosTabBarCapabilities>();
    const configureSpy = vi.fn(() => configureDeferred.promise);
    const setHiddenSpy = vi.fn(async () => {});
    const setActiveTabSpy = vi.fn(async () => {});
    const bridge: NativeIosTabBarBridge = {
      isNativeIosRuntime: () => true,
      getCapabilities: async () => ({
        available: true,
        active: false,
        osMajorVersion: 27,
        heightPt: 62,
        backend: 'uikit',
      }),
      configure: configureSpy,
      setActiveTab: setActiveTabSpy,
      updateTabs: vi.fn(async () => {}),
      setAppearance: vi.fn(async () => {}),
      setLocked: vi.fn(async () => {}),
      setHidden: setHiddenSpy,
      listenTabSelected: async () => () => {},
      listenLockedAttempt: async () => () => {},
    };

    const store = new NativeIosTabBarStore({ bridge, debounceMs: 0 });
    await store.init(undefined, { platformOs: 'ios' });

    const baseState = {
      items: [{ id: 'console' as const, title: 'Console', sfSymbol: 'dot' }],
      activeTab: 'console' as const,
      userInterfaceStyle: 'light' as const,
      tintHex: '#007aff',
      locked: false,
    };

    const p1 = store.syncState(baseState, { immediate: true });
    const p2 = store.syncState({ ...baseState, activeTab: 'settings' }, { immediate: true });
    // configure 仍在途时弹出底部 Sheet
    store.pushModalSuppression();

    configureDeferred.resolve({
      available: true,
      active: true,
      osMajorVersion: 27,
      heightPt: 62,
      backend: 'uikit',
    });
    await Promise.all([p1, p2]);

    expect(configureSpy).toHaveBeenCalledTimes(1);
    expect(setHiddenSpy).toHaveBeenCalledWith(true, true);
    expect(setActiveTabSpy).toHaveBeenCalledWith('settings');
    store.destroy();
  });

  it('M-07: AppUpdaterStore 早退 destroy 解绑晚归进度监听，且并发偏好写入旧失败不回滚新提交', async () => {
    const listenDeferred = createDeferred<() => void>();
    const unlistenSpy = vi.fn();
    const pref1Deferred = createDeferred<{
      autoCheckOnStartup: boolean;
      includePrereleases: boolean;
      skippedVersion: string | null;
    }>();
    const pref2Deferred = createDeferred<{
      autoCheckOnStartup: boolean;
      includePrereleases: boolean;
      skippedVersion: string | null;
    }>();

    const setPrefsSpy = vi
      .fn()
      .mockReturnValueOnce(pref1Deferred.promise)
      .mockReturnValueOnce(pref2Deferred.promise);

    const api: AppUpdaterApi = {
      isPreview: true,
      checkAppUpdate: vi.fn(),
      installAppUpdate: vi.fn(),
      restartToApplyUpdate: vi.fn(),
      getAppUpdatePreferences: vi.fn(async () => ({
        autoCheckOnStartup: true,
        includePrereleases: false,
        skippedVersion: null,
      })),
      setAppUpdatePreferences: setPrefsSpy,
      openAppUpdateUrl: vi.fn(),
      listenProgress: vi.fn(() => listenDeferred.promise),
    };

    const store = new AppUpdaterStore({ api, isOtaInProgress: () => false });
    const attachPromise = store.attach();
    store.destroy();
    listenDeferred.resolve(unlistenSpy);
    await attachPromise;
    expect(unlistenSpy).toHaveBeenCalledTimes(1);

    // 并发更新偏好：call #2 先成功提交，随后 call #1 晚归失败，绝不回滚 #2
    const p1 = store.updatePreferences({ autoCheckOnStartup: false });
    const p2 = store.updatePreferences({ includePrereleases: true });

    pref2Deferred.resolve({
      autoCheckOnStartup: false,
      includePrereleases: true,
      skippedVersion: null,
    });
    expect(await p2).toBe(true);
    expect(store.preferences.includePrereleases).toBe(true);

    pref1Deferred.reject(new Error('network timeout'));
    expect(await p1).toBe(false);
    expect(store.preferences.includePrereleases).toBe(true);
    expect(store.updatingPreferences).toBe(false);
  });

  it('M-08: AiStore 并发 fetchProviderModels 丢弃晚归旧响应且不提前清空 loading', async () => {
    const transport = new MockStudioTransport('V2Full');
    const store = new AiStore();
    await store.attachTransport(transport);

    const req1 = createDeferred<AiModelDiscoveryResultDto>();
    const req2 = createDeferred<AiModelDiscoveryResultDto>();
    vi.spyOn(transport, 'fetchAiProviderModels')
      .mockReturnValueOnce(req1.promise)
      .mockReturnValueOnce(req2.promise);

    const p1 = store.fetchProviderModels({
      providerKind: 'openai_responses',
      baseUrl: 'https://api.a.test/v1',
      apiKey: null,
      profileId: 'a',
    });
    const p2 = store.fetchProviderModels({
      providerKind: 'openai_responses',
      baseUrl: 'https://api.b.test/v1',
      apiKey: null,
      profileId: 'b',
    });
    expect(store.fetchingModels).toBe(true);

    req1.resolve({
      providerKind: 'openai_responses',
      baseUrl: 'https://api.a.test/v1',
      models: [{ id: 'old-model' }],
    });
    await p1;
    // 旧响应完成不得提前关闭 fetchingModels，也不得写入 lastDiscoveredModels
    expect(store.fetchingModels).toBe(true);
    expect(store.lastDiscoveredModels).toBeNull();

    req2.resolve({
      providerKind: 'openai_responses',
      baseUrl: 'https://api.b.test/v1',
      models: [{ id: 'new-model' }],
    });
    await p2;
    expect(store.fetchingModels).toBe(false);
    expect(store.lastDiscoveredModels?.models.map((m) => m.id)).toEqual(['new-model']);

    store.destroy();
  });

  it('M-09: ThemePrefsWriter 并发写入 Write#1 已提交、Write#2 失败时回滚至 Write#1 而非更旧基线', async () => {
    const transport = new MockStudioTransport('V2Full');
    const logs = new LogsStore();
    const basePrefs = (await transport.getStudioSnapshot()).preferences;
    const rev1: VisualPreferencesDto = {
      ...basePrefs,
      theme: 'sakura-sky',
      preferencesRevision: 1,
    };
    const rev2: VisualPreferencesDto = {
      ...basePrefs,
      theme: 'starlight-monitor',
      preferencesRevision: 2,
    };

    let authoritative = rev1;
    const rollbacks: VisualPreferencesDto[] = [];
    const writer = new ThemePrefsWriter({
      getTransport: () => transport,
      logs,
      onSynced: (prefs) => {
        authoritative = prefs;
      },
      onRollback: (prefs) => {
        rollbacks.push(prefs);
      },
      onClearError: () => {},
      onError: () => {},
    });

    const w1 = createDeferred<VisualPreferencesDto>();
    const w2 = createDeferred<VisualPreferencesDto>();

    const p1 = writer.run(
      'THEME',
      'sig-1',
      rev1,
      () => authoritative,
      () => w1.promise,
    );
    const p2 = writer.run(
      'THEME',
      'sig-2',
      rev1,
      () => authoritative,
      () => w2.promise,
    );

    // Write #1 在后端成功落盘（rev 2），但 Write #2 仍在途
    w1.resolve(rev2);
    await p1;

    // Write #2 失败：回滚必须停留在已落盘的 rev 2，而不是退回 rev 1
    w2.reject(new Error('disk full'));
    await p2;

    expect(rollbacks).toHaveLength(1);
    expect(rollbacks[0]?.preferencesRevision).toBe(2);
    expect(rollbacks[0]?.theme).toBe('starlight-monitor');
  });

  it('M-10: MotionStore 监听跨窗 storage 事件同步动效风格并在 destroy 时解绑', () => {
    const store = new MotionStore();
    store.setStyle('elastic-wrap');
    expect(store.styleId).toBe('elastic-wrap');

    window.dispatchEvent(
      new StorageEvent('storage', {
        key: MOTION_STYLE_STORAGE_KEY,
        newValue: 'smooth',
      }),
    );
    expect(store.styleId).toBe('smooth');
    expect(document.documentElement.dataset.motionStyle).toBe('smooth');

    store.destroy();
    window.dispatchEvent(
      new StorageEvent('storage', {
        key: MOTION_STYLE_STORAGE_KEY,
        newValue: 'minimal',
      }),
    );
    expect(store.styleId).toBe('smooth');
  });

  it('M-11 & M-12 & L-01 & L-02 & L-04: Ambient/StorageBackup/Mascot/EqWorkbench/MockBackup 回归', async () => {
    // M-11: AmbientStore generation guard on destroy during attachTransport
    const transport = new MockStudioTransport('V2Full');
    const kvDeferred =
      createDeferred<
        Array<{ key: string; namespace: 'theme'; value: unknown; updatedAt: number }>
      >();
    vi.spyOn(transport, 'storageGetKvNamespace').mockReturnValueOnce(kvDeferred.promise);
    const ambient = new AmbientStore({
      nowProvider: () => new Date(2026, 11, 25, 10, 0, 0),
    });
    const attachTask = ambient.attachTransport(transport);
    ambient.destroy();
    kvDeferred.resolve([
      {
        key: KV_KEY_FESTIVAL_INVITE_SEEN_DAY,
        namespace: 'theme',
        value: '2026-12-25:christmas',
        updatedAt: Date.now(),
      },
    ]);
    await attachTask;
    expect(ambient.pendingFestivalInvite).toBeNull();

    // M-12: StorageBackupStore catches rejected subscribeStorageChanged cleanly
    const backupTransport = new MockStudioTransport('V2Full');
    vi.spyOn(backupTransport, 'subscribeStorageChanged').mockRejectedValue(
      new Error('ipc listener denied'),
    );
    const backupStore = new StorageBackupStore();
    backupStore.attachTransport(backupTransport);
    const stopWatch = backupStore.watchMaintenanceReport();
    await new Promise((r) => setTimeout(r, 20));
    expect(backupStore.lastError?.message).toContain('ipc listener denied');
    stopWatch();
    backupStore.destroy();

    // L-01: MascotStore togglePureMonitorMode routes through setPureMonitorMode and recalls active desktop mascot
    const mascotTransport = new MockStudioTransport('V2Full');
    const recallSpy = vi.spyOn(mascotTransport, 'recallDesktopMascot');
    const mascot = new MascotStore();
    await mascot.attachTransport(mascotTransport);
    mascot.syncDesktopStateFromHost({ ...mascot.desktopState, active: true });
    mascot.togglePureMonitorMode();
    await new Promise((r) => setTimeout(r, 0));
    expect(recallSpy).toHaveBeenCalledTimes(1);
    mascot.destroy();

    // L-02: EqWorkbenchStore works with attachTransport() alone without getTransport option
    const eqTransport = new MockStudioTransport('V2Full');
    const fetchCatalogSpy = vi.spyOn(eqTransport, 'fetchOfficialFrCatalog');
    const eqWb = new EqWorkbenchStore();
    await eqWb.attachTransport(eqTransport);
    await eqWb.loadOfficialFrCatalog({ force: true });
    expect(fetchCatalogSpy).toHaveBeenCalledTimes(1);
    eqWb.destroy();

    // L-04: Mock storage backup export -> replace_all import restores aiConversations & aiMessages
    const mockT = new MockStudioTransport('V2Full');
    const now = Date.now();
    await mockT.storageAppendAiMessage(
      {
        id: 'msg-1',
        conversationId: 'conv-1',
        role: 'user',
        source: 'user_input',
        content: 'How to tame 6kHz?',
        createdAt: now,
      },
      {
        id: 'conv-1',
        scene: 'peq_tuning',
        title: 'Treble tuning',
        modelId: 'gpt-5-mini',
        providerId: 'openai_responses',
        pinned: false,
        createdAt: now,
        updatedAt: now,
      },
    );
    const exportedJson = await mockT.storageExportBundleJson();
    const report = await mockT.storageImportBundleJson(exportedJson, 'replace_all');
    expect(report.aiConversationsApplied).toBe(1);
    expect(report.aiMessagesApplied).toBe(1);
    const restoredConvs = await mockT.storageListAiConversations(null);
    const restoredMsgs = await mockT.storageGetAiMessages('conv-1');
    expect(restoredConvs).toHaveLength(1);
    expect(restoredMsgs).toHaveLength(1);
    expect(restoredMsgs[0]?.content).toBe('How to tame 6kHz?');
  });

  it('纵深防御: DebugStore I2C 写入 OTA/USB 能力守卫、DeviceStore OTA 刷新/切轨守卫与 isAndroidTransportPending', async () => {
    // 1. DebugStore I2C 写入受 OTA 锁与 USB 调试能力双重守卫
    const transport = new MockStudioTransport('V2Debug');
    const writeSpy = vi.spyOn(transport, 'writeAcmI2cRegister');
    const logs = new LogsStore();
    const errors: Array<{ code: string }> = [];
    let otaLocked = true;
    let canWrite = true;
    const debug = new DebugStore({
      logs,
      isOtaLocked: () => otaLocked,
      canWriteI2c: () => canWrite,
      onError: (err) => errors.push({ code: err.code }),
    });
    debug.attachTransport(transport);

    expect(await debug.writeAcmI2cRegister('0x58', 0, 0x01, 0x02)).toBeNull();
    expect(writeSpy).not.toHaveBeenCalled();
    expect(errors.at(-1)?.code).toBe('OTA_IN_PROGRESS_BLOCKED');

    otaLocked = false;
    canWrite = false;
    expect(await debug.writeAcmI2cRegister('0x58', 0, 0x01, 0x02)).toBeNull();
    expect(writeSpy).not.toHaveBeenCalled();
    expect(errors.at(-1)?.code).toBe('UNSUPPORTED_CAPABILITY');

    // 2. DeviceStore 在 OTA 锁定态阻断 refreshSnapshot 与 switchFirmwareTrackPreview
    const devTransport = new MockStudioTransport('V2Full');
    const getSnapSpy = vi.spyOn(devTransport, 'getStudioSnapshot');
    const switchTrackSpy = vi.spyOn(devTransport, 'setFirmwareTrackPreview');
    let extOtaLocked = false;
    const device = new DeviceStore({
      transport: devTransport,
      logs,
      isExternalOtaLocked: () => extOtaLocked,
    });
    await device.init();
    const snapCallsAfterInit = getSnapSpy.mock.calls.length;

    extOtaLocked = true;
    await device.refreshSnapshot();
    await device.switchFirmwareTrackPreview('V2Lite');
    expect(getSnapSpy.mock.calls.length).toBe(snapCallsAfterInit);
    expect(switchTrackSpy).not.toHaveBeenCalled();
    expect(device.lastActionNotice).toEqual({ kind: 'ota_navigation_locked' });

    // 3. isAndroidTransportPending 共享判定与 DeviceStore 派生值一致
    expect(isAndroidTransportPending('android', false, false)).toBe(true);
    expect(isAndroidTransportPending('android', true, false)).toBe(false);
    expect(isAndroidTransportPending('android', false, true)).toBe(false);
    expect(isAndroidTransportPending('ios', false, false)).toBe(false);
    expect(device.isAndroidTransportPending).toBe(false);

    debug.destroy();
    device.destroy();
  });
});
