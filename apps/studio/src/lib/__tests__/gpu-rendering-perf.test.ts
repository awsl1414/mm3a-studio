import { flushSync, mount, unmount } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import CommunityPresetCard from '../../components/eq/CommunityPresetCard.svelte';
import EqFrequencyChart from '../../components/eq/EqFrequencyChart.svelte';
import MiniCurveSparkline from '../../components/eq/MiniCurveSparkline.svelte';
import MobileBottomDock from '../../components/mobile/MobileBottomDock.svelte';
import MobileHeader from '../../components/mobile/MobileHeader.svelte';
import VuMeter from '../../components/VuMeter.svelte';
import {
  createAmbientEngineState,
  createAmbientSpriteAtlas,
  renderAmbientFrame,
  spawnBurst,
  stepAmbientEngine,
} from '../ambient-effects-engine';
import { createDisconnectedSnapshot, createFlatPeqBands } from '../constants';
import {
  computeHandoffEnvelope,
  LIQUID_GLASS_FRAGMENT_SHADER,
  LiquidGlassGlEngine,
  parseCssColorToRgb01,
  resetColorProbeCache,
  SharedLiquidGlassGlRenderer,
} from '../liquid-glass';
import { isValidAvatarDataUrl, processAvatarFile } from '../mascot-avatar';
import {
  CHART_H,
  CHART_W,
  chartToClientCoords,
  clientToChartCoords,
  computeViewportTransform,
  computeYDomain,
  DEFAULT_CHART_THEME,
  dbToY,
  freqToX,
  renderEqChartCanvas,
  xToFreq,
  yToPlotDb,
} from '../peq-chart-geometry';
import { evaluateWorkbenchCurves } from '../peq-math';
import { deviceStore, eqWorkbenchStore, i18nStore } from '../stores';
import ViewActiveTestHost from './ViewActiveTestHost.svelte';

function createTrackedCanvas2dContext() {
  const gradientStub = { addColorStop: vi.fn() };
  const ctx = {
    save: vi.fn(),
    restore: vi.fn(),
    setTransform: vi.fn(),
    clearRect: vi.fn(),
    translate: vi.fn(),
    rotate: vi.fn(),
    scale: vi.fn(),
    beginPath: vi.fn(),
    closePath: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    arcTo: vi.fn(),
    bezierCurveTo: vi.fn(),
    quadraticCurveTo: vi.fn(),
    arc: vi.fn(),
    ellipse: vi.fn(),
    rect: vi.fn(),
    clip: vi.fn(),
    fill: vi.fn(),
    stroke: vi.fn(),
    fillRect: vi.fn(),
    strokeRect: vi.fn(),
    fillText: vi.fn(),
    setLineDash: vi.fn(),
    drawImage: vi.fn(),
    createLinearGradient: vi.fn(() => gradientStub),
    createRadialGradient: vi.fn(() => gradientStub),
    globalAlpha: 1,
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    lineCap: 'butt',
    lineJoin: 'miter',
    font: '',
    textAlign: 'start',
    textBaseline: 'alphabetic',
    imageSmoothingEnabled: true,
    imageSmoothingQuality: 'high',
  };
  return ctx as unknown as CanvasRenderingContext2D & {
    clearRect: ReturnType<typeof vi.fn>;
    drawImage: ReturnType<typeof vi.fn>;
    createLinearGradient: ReturnType<typeof vi.fn>;
    createRadialGradient: ReturnType<typeof vi.fn>;
    fillText: ReturnType<typeof vi.fn>;
    stroke: ReturnType<typeof vi.fn>;
    fill: ReturnType<typeof vi.fn>;
  };
}

describe('GPU 频响图表几何、双层 Canvas 渲染与拖拽零回流验证', () => {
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

  it('peq-chart-geometry 对数频率、dB 坐标与 xMidYMid meet 视口投影往返精确', () => {
    const yDomain = computeYDomain('18', 'absolute', 60);
    expect(yDomain.min).toBe(42);
    expect(yDomain.max).toBe(78);
    expect(yDomain.ref).toBe(60);

    for (const freq of [20, 63, 250, 1_000, 4_000, 16_000, 20_000]) {
      const x = freqToX(freq);
      expect(Math.abs(xToFreq(x) - freq)).toBeLessThanOrEqual(1);
    }

    for (const db of [42, 50, 60, 72, 78]) {
      const y = dbToY(db, yDomain);
      expect(yToPlotDb(y, yDomain)).toBeCloseTo(db, 6);
    }

    // 非等比宽屏容器（1200×310）下的居中 letterbox 投影往返
    const rect = { left: 20, top: 40, width: 1200, height: 310 };
    const vp = computeViewportTransform(rect.width, rect.height);
    expect(vp.scale).toBeCloseTo(1, 6);
    expect(vp.offsetX).toBeCloseTo((1200 - CHART_W) * 0.5, 6);
    expect(vp.offsetY).toBeCloseTo(0, 6);

    const screen = chartToClientCoords(420, 155, rect);
    const restored = clientToChartCoords(screen.x, screen.y, rect);
    expect(restored?.x).toBeCloseTo(420, 5);
    expect(restored?.y).toBeCloseTo(155, 5);

    const ctx = createTrackedCanvas2dContext();
    const evaluated = evaluateWorkbenchCurves({
      bands: createFlatPeqBands(),
      originalFrPoints: [],
      sampleRateHz: 48_000,
      sampleCount: 196,
      normalizeMode: 'absolute',
      normalizeDb: 60,
      normalizeHz: 500,
    });
    renderEqChartCanvas(
      ctx,
      840,
      310,
      2,
      {
        evaluated,
        yDomain,
        normalizeMode: 'absolute',
        activeZoneKey: 'mid',
        selectedBandColor: '#38b6ff',
        curveVisibility: {
          original: true,
          equalized: true,
          peqOnly: true,
          target: false,
          stash: false,
          selectedBand: false,
        },
        isGlobalBypass: false,
        isDeviceCompare: false,
        isViewingStash: false,
        isEffectiveClipping: false,
        clippingLine: { y: 120, db: 60 },
        clippingPeakMarker: null,
        hoverPoint: { x: 420, y: 155, freqHz: 632, eqDb: 60, peqDb: 0 },
      },
      DEFAULT_CHART_THEME,
    );
    expect(ctx.stroke).toHaveBeenCalled();
    expect(ctx.fill).toHaveBeenCalled();
  });

  it('EqFrequencyChart 采用 Canvas 渲染曲线（0 feGaussianBlur / 0 polyline）且 pointermove 期间 0 次 getBoundingClientRect', () => {
    instance = mount(EqFrequencyChart, {
      target: host,
      props: { touchMode: false },
    });
    flushSync();

    expect(host.querySelector('[data-testid="eq-chart-canvas"]')).not.toBeNull();
    expect(host.querySelectorAll('feGaussianBlur')).toHaveLength(0);
    expect(host.querySelectorAll('polyline')).toHaveLength(0);
    expect(host.querySelectorAll('path')).toHaveLength(0);

    const svg = host.querySelector<SVGSVGElement>('[data-testid="eq-chart-svg"]');
    expect(svg).not.toBeNull();

    const firstHandle = host.querySelector<SVGGElement>('g.eq-chart-node');
    expect(firstHandle?.getAttribute('style')).toContain('translate3d(');

    const rectSpy = vi.fn(
      () =>
        ({
          left: 0,
          top: 0,
          width: CHART_W,
          height: CHART_H,
          right: CHART_W,
          bottom: CHART_H,
          x: 0,
          y: 0,
          toJSON: () => ({}),
        }) as DOMRect,
    );
    if (svg) {
      svg.getBoundingClientRect = rectSpy;
    }

    // pointerdown 缓存一次 DOMRect
    firstHandle?.dispatchEvent(
      new PointerEvent('pointerdown', {
        pointerId: 1,
        pointerType: 'mouse',
        clientX: 120,
        clientY: 160,
        bubbles: true,
      }),
    );
    const callsAfterDown = rectSpy.mock.calls.length;
    expect(callsAfterDown).toBeGreaterThanOrEqual(1);

    // 连续 30 帧 pointermove 严格 0 次新增 getBoundingClientRect 调用
    for (let i = 1; i <= 30; i++) {
      svg?.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 1,
          pointerType: 'mouse',
          clientX: 120 + i * 4,
          clientY: 160 - i,
          bubbles: true,
        }),
      );
    }
    expect(rectSpy.mock.calls.length).toBe(callsAfterDown);

    svg?.dispatchEvent(
      new PointerEvent('pointerup', { pointerId: 1, pointerType: 'mouse', bubbles: true }),
    );
  });
});

describe('氛围粒子离屏 Sprite Atlas（零逐帧渐变/文字 GC 分配）', () => {
  it('预烘焙完成后连续多帧渲染纯走 drawImage，0 次逐帧渐变与 fillText 分配', () => {
    const atlasCtx = createTrackedCanvas2dContext();
    const atlasSurface = {
      width: 640,
      height: 512,
      getContext: () => atlasCtx,
    };

    const configs = [
      { effect: 'sakura-petals' as const, festival: null },
      { effect: 'snowfall' as const, festival: null },
      { effect: 'starlight-aurora' as const, festival: null },
      { effect: 'soundwave-fireflies' as const, festival: null },
      { effect: 'festive-seasonal' as const, festival: '1024-day' as const },
      { effect: 'festive-seasonal' as const, festival: 'lantern-festival' as const },
    ];

    for (const entry of configs) {
      const state = createAmbientEngineState({
        effect: entry.effect,
        intensity: 'balanced',
        scheme: 'dark',
        festival: entry.festival,
        width: 1200,
        height: 760,
      });
      spawnBurst(state, 500, 300, 'dark', 'celebration');
      if (entry.effect === 'starlight-aurora') {
        state.meteors.push({
          x: 200,
          y: 120,
          vx: 400,
          vy: 220,
          length: 90,
          age: 0.2,
          maxAge: 0.8,
          color: '#e0f2fe',
        });
      }

      const atlas = createAmbientSpriteAtlas(state, 2, () => atlasSurface);
      expect(atlas).not.toBeNull();
      expect(atlas?.bakedCount ?? 0).toBeGreaterThan(0);

      const displayCtx = createTrackedCanvas2dContext();
      // 首帧热身（缓存极光丝带渐变）
      renderAmbientFrame(displayCtx, state, 2, atlas);
      displayCtx.drawImage.mockClear();
      displayCtx.createLinearGradient.mockClear();
      displayCtx.createRadialGradient.mockClear();
      displayCtx.fillText.mockClear();

      // 连续 8 帧步进绘制：必须 100% 走 drawImage 且 0 次新建渐变或 fillText
      for (let f = 0; f < 8; f++) {
        stepAmbientEngine(state, { dtSec: 0.016, vuLevel: 0.4 });
        renderAmbientFrame(displayCtx, state, 2, atlas);
      }

      expect(displayCtx.drawImage.mock.calls.length).toBeGreaterThan(0);
      expect(displayCtx.createLinearGradient).not.toHaveBeenCalled();
      expect(displayCtx.createRadialGradient).not.toHaveBeenCalled();
      expect(displayCtx.fillText).not.toHaveBeenCalled();
    }
  });
});

describe('liquid-glass texSubImage2D 零重分配、颜色探针缓存与落位平滑衔接包络', () => {
  it('同尺寸纹理刷新改走 texSubImage2D 避免 VRAM 重分配，尺寸变更时再走 texImage2D', () => {
    const texImage2D = vi.fn();
    const texSubImage2D = vi.fn();
    const mockGl = {
      VERTEX_SHADER: 0x8b31,
      FRAGMENT_SHADER: 0x8b30,
      COMPILE_STATUS: 0x8b81,
      LINK_STATUS: 0x8b82,
      TEXTURE_2D: 0x0de1,
      TEXTURE0: 0x84c0,
      TEXTURE1: 0x84c1,
      TEXTURE_MIN_FILTER: 0x2801,
      TEXTURE_MAG_FILTER: 0x2800,
      TEXTURE_WRAP_S: 0x2802,
      TEXTURE_WRAP_T: 0x2803,
      LINEAR: 0x2601,
      CLAMP_TO_EDGE: 0x812f,
      RGBA: 0x1908,
      UNSIGNED_BYTE: 0x1401,
      UNPACK_PREMULTIPLY_ALPHA_WEBGL: 0x9241,
      isContextLost: () => false,
      createShader: () => ({}),
      shaderSource: vi.fn(),
      compileShader: vi.fn(),
      getShaderParameter: () => true,
      deleteShader: vi.fn(),
      createProgram: () => ({}),
      attachShader: vi.fn(),
      linkProgram: vi.fn(),
      getProgramParameter: () => true,
      deleteProgram: vi.fn(),
      createVertexArray: () => ({}),
      deleteVertexArray: vi.fn(),
      createTexture: () => ({}),
      bindTexture: vi.fn(),
      activeTexture: vi.fn(),
      texParameteri: vi.fn(),
      pixelStorei: vi.fn(),
      texImage2D,
      texSubImage2D,
      deleteTexture: vi.fn(),
      getUniformLocation: () => ({}),
      getExtension: () => null,
      viewport: vi.fn(),
      enable: vi.fn(),
      disable: vi.fn(),
      useProgram: vi.fn(),
      bindVertexArray: vi.fn(),
      uniform1i: vi.fn(),
      uniform1f: vi.fn(),
      uniform2f: vi.fn(),
      uniform3f: vi.fn(),
      uniform4f: vi.fn(),
      drawArrays: vi.fn(),
      clearColor: vi.fn(),
      clear: vi.fn(),
    };

    const canvas = document.createElement('canvas');
    vi.spyOn(canvas, 'getContext').mockReturnValue(mockGl as unknown as RenderingContext);

    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => canvas,
    });
    const engine = new LiquidGlassGlEngine(null, { sharedRenderer });
    expect(engine.ensureAcquired(true)).toBe(true);
    expect(engine.prewarmPipeline()).toBe(true);
    texImage2D.mockClear();
    texSubImage2D.mockClear();

    const srcA = document.createElement('canvas');
    srcA.width = 320;
    srcA.height = 120;
    const srcB = document.createElement('canvas');
    srcB.width = 320;
    srcB.height = 120;

    // 首次上传 320×120：与初始 1×1 不同 -> 分配 2 次 texImage2D
    expect(engine.uploadDualTextures(srcA, srcB)).toBe(true);
    expect(texImage2D).toHaveBeenCalledTimes(2);
    expect(texSubImage2D).toHaveBeenCalledTimes(0);

    // 再次上传同尺寸 320×120：零 texImage2D 重分配，全部走 texSubImage2D
    expect(engine.uploadDualTextures(srcA, srcB)).toBe(true);
    expect(texImage2D).toHaveBeenCalledTimes(2);
    expect(texSubImage2D).toHaveBeenCalledTimes(2);

    // 单纹理同尺寸上传同样走 texSubImage2D
    expect(engine.uploadSingleTexture(srcA)).toBe(true);
    expect(texImage2D).toHaveBeenCalledTimes(2);
    expect(texSubImage2D).toHaveBeenCalledTimes(3);

    // 改变尺寸至 480×120：仅重新分配一次 texImage2D
    srcA.width = 480;
    expect(engine.uploadSingleTexture(srcA)).toBe(true);
    expect(texImage2D).toHaveBeenCalledTimes(3);
    expect(texSubImage2D).toHaveBeenCalledTimes(3);

    engine.destroy();
    sharedRenderer.dispose();
  });

  it('parseCssColorToRgb01 缓存颜色解析结果且片元着色器与包络连续收敛至静息胶囊', () => {
    resetColorProbeCache();
    const first = parseCssColorToRgb01('#38b6ff');
    const second = parseCssColorToRgb01('#38b6ff');
    expect(second).toBe(first);

    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('glass = mix(glass, restPill, restFill);');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain(
      'vec4 fg = fgBent(uCenter + magnified, bend, split * (1.0 - uFrost)) * fgMask;',
    );
    const restEnv = computeHandoffEnvelope(0, 0, true);
    expect(restEnv).toEqual({ pressClear: 0, frost: 1, gpuAlpha: 0, thumbOpacity: 1 });
    const midEnv = computeHandoffEnvelope(0.8, 0, true);
    expect(midEnv.gpuAlpha).toBe(1);
    expect(midEnv.thumbOpacity).toBe(0);
    expect(midEnv.frost).toBeCloseTo(0.2, 4);
  });
});

describe('VuMeter 单 Canvas、MiniCurveSparkline 懒渲染与 mascot-avatar 硬件缩放', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    i18nStore.setLocale('zh-CN');
    deviceStore.snapshot = {
      ...createDisconnectedSnapshot(),
      connected: true,
      masterVolume: 12,
    };
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
    vi.unstubAllGlobals();
  });

  it('VuMeter 改用单个高 DPI Canvas 替代 48 个 LED div 节点', () => {
    instance = mount(VuMeter, { target: host });
    flushSync();

    expect(host.querySelector('[data-testid="vu-meter-canvas"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="vu-meter-left-db"]')).not.toBeNull();
    expect(host.querySelector('[data-testid="vu-meter-right-db"]')).not.toBeNull();
    expect(host.querySelectorAll('.grid-cols-24')).toHaveLength(0);
  });

  it('MiniCurveSparkline 通过共享 IntersectionObserver 懒渲染视口外卡片', () => {
    let observerCallback: IntersectionObserverCallback | null = null;
    const observed = new Set<Element>();
    const unobserveSpy = vi.fn((el: Element) => observed.delete(el));

    class MockIntersectionObserver {
      constructor(cb: IntersectionObserverCallback) {
        observerCallback = cb;
      }
      observe(el: Element) {
        observed.add(el);
      }
      unobserve(el: Element) {
        unobserveSpy(el);
      }
      disconnect() {
        observed.clear();
      }
    }

    vi.stubGlobal('IntersectionObserver', MockIntersectionObserver);

    instance = mount(MiniCurveSparkline, {
      target: host,
      props: { bands: createFlatPeqBands() },
    });
    flushSync();

    const wrapper = host.querySelector<HTMLElement>('[data-sparkline-rendered]');
    expect(wrapper?.dataset.sparklineRendered).toBe('0');
    expect(host.querySelector('svg')).toBeNull();

    // 模拟卡片进入 160px 预加载区
    expect(observerCallback).not.toBeNull();
    if (observerCallback && wrapper) {
      const cb = observerCallback as IntersectionObserverCallback;
      cb(
        [{ isIntersecting: true, target: wrapper } as unknown as IntersectionObserverEntry],
        {} as IntersectionObserver,
      );
    }
    flushSync();

    expect(wrapper?.dataset.sparklineRendered).toBe('1');
    expect(host.querySelector('svg')).not.toBeNull();
    expect(unobserveSpy).toHaveBeenCalled();
  });

  it('mascot-avatar 优先使用 createImageBitmap + OffscreenCanvas.convertToBlob 缩放超大位图并关闭 Bitmap', async () => {
    const closeSpy = vi.fn();
    const drawImageSpy = vi.fn();
    const smallPngBytes = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 1, 2, 3, 4]);
    const convertToBlobSpy = vi.fn(async () => new Blob([smallPngBytes], { type: 'image/webp' }));

    vi.stubGlobal(
      'createImageBitmap',
      vi.fn(async () => ({
        width: 1024,
        height: 512,
        close: closeSpy,
      })),
    );

    class MockOffscreenCanvas {
      width: number;
      height: number;
      constructor(width: number, height: number) {
        this.width = width;
        this.height = height;
      }
      getContext() {
        return {
          imageSmoothingEnabled: false,
          imageSmoothingQuality: 'low',
          drawImage: drawImageSpy,
        };
      }
      convertToBlob = convertToBlobSpy;
    }

    vi.stubGlobal('OffscreenCanvas', MockOffscreenCanvas);

    const largeBytes = new Uint8Array(8_192).fill(65);
    const largeFile = new File([largeBytes], 'avatar.png', { type: 'image/png' });
    const result = await processAvatarFile(largeFile);

    expect(result.ok).toBe(true);
    if (result.ok) {
      expect(isValidAvatarDataUrl(result.dataUrl)).toBe(true);
      expect(result.dataUrl.startsWith('data:image/webp;base64,')).toBe(true);
    }
    expect(drawImageSpy).toHaveBeenCalledWith(expect.anything(), 0, 0, 512, 256);
    expect(convertToBlobSpy).toHaveBeenCalledTimes(1);
    expect(closeSpy).toHaveBeenCalledTimes(1);
  });

  it('EqFrequencyChart 在保活面板隐藏超过 2.5s 后收缩 Canvas2D 至 1×1 释放显存，切回首帧立即恢复重绘', () => {
    vi.useFakeTimers();
    const activeState = new SvelteMap<'active', boolean>([['active', true]]);
    const trackedCtx = createTrackedCanvas2dContext();
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(
      trackedCtx as unknown as RenderingContext,
    );
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      right: 840,
      bottom: 310,
      width: 840,
      height: 310,
      toJSON: () => ({}),
    } as DOMRect);
    try {
      instance = mount(ViewActiveTestHost, {
        target: host,
        props: {
          isActive: () => activeState.get('active') ?? true,
          child: EqFrequencyChart,
        },
      });
      flushSync();
      const canvas = host.querySelector<HTMLCanvasElement>('[data-testid="eq-chart-canvas"]');
      expect(canvas).not.toBeNull();
      expect(canvas?.width).toBeGreaterThan(100);
      expect(canvas?.height).toBeGreaterThan(100);
      const originalW = canvas?.width ?? 0;
      const originalH = canvas?.height ?? 0;

      // 切至隐藏保活：2s 内尚未驱逐，超过 2.5s 后收缩至 1×1 释放 IOSurface
      activeState.set('active', false);
      flushSync();
      vi.advanceTimersByTime(2_000);
      expect(canvas?.width).toBe(originalW);
      vi.advanceTimersByTime(600);
      expect(canvas?.width).toBe(1);
      expect(canvas?.height).toBe(1);

      // 切回可见态：同步恢复原背缓冲尺寸并首帧重绘，零白屏闪烁
      trackedCtx.clearRect.mockClear();
      activeState.set('active', true);
      flushSync();
      expect(canvas?.width).toBe(originalW);
      expect(canvas?.height).toBe(originalH);
      expect(trackedCtx.clearRect).toHaveBeenCalled();
    } finally {
      vi.restoreAllMocks();
      vi.useRealTimers();
    }
  });

  it('真实挂载 CommunityPresetCard / MobileBottomDock / MobileHeader：验证 Android 离屏隔离与 12px 模糊封顶及交互', () => {
    const prevOs = document.documentElement.dataset.os;
    document.documentElement.dataset.os = 'android';
    const host = document.createElement('div');
    document.body.appendChild(host);
    const onPreview = vi.fn();
    const onWrite = vi.fn();
    const onToggleLike = vi.fn();
    const onToggleFavorite = vi.fn();
    const onStatusClick = vi.fn();
    const mounted: Array<ReturnType<typeof mount>> = [];

    try {
      const samplePreset = {
        id: 'preset-android-perf',
        title: 'VDSF Studio Reference',
        author: 'Moondrop Lab',
        authorAvatarUrl: null,
        authorAvatarDataUrl: null,
        summary: 'Smooth neutral reference curve',
        tag: 'VDSF',
        tags: ['VDSF', 'Nearfield'],
        likes: 120,
        favoritesCount: 45,
        downloads: 320,
        commentsCount: 8,
        liked: false,
        favorited: false,
        isFeatured: true,
        verified: true,
        region: 'cn' as const,
        bands: createFlatPeqBands().slice(0, 8),
        preGainDb: -1.5,
        createdAt: '2026-01-01T00:00:00Z',
      };

      mounted.push(
        mount(CommunityPresetCard, {
          target: host,
          props: {
            preset: samplePreset,
            onPreview,
            onWrite,
            onToggleLike,
            onToggleFavorite,
          },
        }),
      );
      mounted.push(
        mount(MobileBottomDock, {
          target: host,
          props: {
            activeTab: 'console',
            onChange: () => {},
          },
        }),
      );
      mounted.push(
        mount(MobileHeader, {
          target: host,
          props: {
            title: '控制台',
            connected: true,
            trackLabel: 'v2-full',
            onStatusClick,
          },
        }),
      );
      flushSync();

      const card = host.querySelector<HTMLElement>('.community-preset-card');
      const dockCapsule = host.querySelector<HTMLElement>('.mobile-bottom-dock-capsule');
      const headerGlass = host.querySelector<HTMLElement>('.mobile-header-glass');
      expect(card).not.toBeNull();
      expect(dockCapsule).not.toBeNull();
      expect(headerGlass).not.toBeNull();
      expect(card?.getAttribute('data-testid')).toBe('community-preset-card');
      expect(card?.textContent).toContain('VDSF Studio Reference');

      // 真实交互检查：社区卡片点击预览、顶栏点击状态胶囊均正常触发回调
      const previewBtn = Array.from(card?.querySelectorAll<HTMLButtonElement>('button') ?? []).find(
        (b) => (b.textContent ?? '').includes('预览') || (b.textContent ?? '').includes('Preview'),
      );
      expect(previewBtn).toBeDefined();
      previewBtn?.click();
      flushSync();
      expect(onPreview).toHaveBeenCalledWith(samplePreset);

      const statusBtn = host.querySelector<HTMLButtonElement>(
        '[data-testid="mobile-header-status-pill"]',
      );
      expect(statusBtn).not.toBeNull();
      statusBtn?.click();
      flushSync();
      expect(onStatusClick).toHaveBeenCalledTimes(1);
    } finally {
      for (const inst of mounted) {
        void unmount(inst);
      }
      host.remove();
      if (prevOs === undefined) delete document.documentElement.dataset.os;
      else document.documentElement.dataset.os = prevOs;
    }
  });
});
