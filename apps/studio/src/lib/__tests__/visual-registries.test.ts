import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import LiquidGlassSegment from '../../components/ui/LiquidGlassSegment.svelte';
import {
  computeHandoffEnvelope,
  HANDOFF_CROSSFADE_END,
  HANDOFF_SETTLE_EPSILON,
} from '../liquid-glass';
import {
  computeDockRubberBandTransform,
  computeJellyImpactImpulse,
  computeRheologyDropletScale,
  createDualClockScheduler,
  createElasticWrapAxisState,
  ELASTIC_WRAP_LEADING_SPRING,
  ELASTIC_WRAP_TRAILING_SPRING,
  isElasticWrapAxisSettled,
  SMOOTH_MOTION_SPRING,
  stepElasticWrapAxis,
} from '../spring-physics';
import { glassStore } from '../stores';
import { MOTION_STYLE_STORAGE_KEY, MotionStore, motionStore } from '../stores/motion.svelte';
import {
  type DropletCanvasHandle,
  LiquidSegmentController,
} from '../ui-engines/liquid-segment-controller.svelte';
import {
  createSurfaceMaterialRegistry,
  surfaceMaterialRegistry,
} from '../visual/material-registry';
import {
  BUILTIN_MOTION_STYLE_IDS,
  createMotionRegistry,
  DEFAULT_MOTION_STYLE_ID,
  motionRegistry,
} from '../visual/motion-registry';

describe('SurfaceMaterialRegistry × MotionRegistry 正交模块化注册表', () => {
  it('SurfaceMaterialRegistry 预注册 off / frosted / liquid 并支持动态扩展新材质插件', () => {
    const list = surfaceMaterialRegistry.list();
    expect(list.map((spec) => spec.id)).toEqual(['off', 'frosted', 'liquid']);

    const off = surfaceMaterialRegistry.resolve('off');
    expect(off.supportsRefraction).toBe(false);
    expect(off.supportsBlur).toBe(false);
    expect(off.supportsOpticalIntensity).toBe(false);
    expect(off.thumbClass).toBe('lg-seg-thumb-off');
    expect(off.cardThumbClass).toBe('lg-card-thumb-off');

    const frosted = surfaceMaterialRegistry.resolve('frosted');
    expect(frosted.supportsRefraction).toBe(false);
    expect(frosted.supportsBlur).toBe(true);
    expect(frosted.thumbClass).toBe('lg-seg-thumb-frosted');

    const liquid = surfaceMaterialRegistry.resolve('liquid');
    expect(liquid.supportsRefraction).toBe(true);
    expect(liquid.supportsBlur).toBe(true);
    expect(liquid.thumbClass).toBe('lg-seg-thumb-liquid');

    // 验证独立注册表实例支持注册自定义材质与未知 ID 安全回退
    const customRegistry = createSurfaceMaterialRegistry();
    customRegistry.register({
      id: 'anodized-titanium',
      supportsRefraction: false,
      supportsBlur: false,
      supportsOpticalIntensity: false,
      thumbClass: 'lg-seg-thumb-titanium',
      cardThumbClass: 'lg-card-thumb-titanium',
      loupeClass: 'lg-lab-loupe-titanium',
      labelKey: 'custom.titanium.label',
      descriptionKey: 'custom.titanium.desc',
      order: 3,
    });
    expect(customRegistry.has('anodized-titanium')).toBe(true);
    expect(customRegistry.get('anodized-titanium')?.thumbClass).toBe('lg-seg-thumb-titanium');
    expect(customRegistry.resolve('unknown-material').id).toBe('liquid');
  });

  it('MotionRegistry 按弱→强顺序预注册 minimal / smooth / elastic-wrap 且默认旗舰为 elastic-wrap', () => {
    const list = motionRegistry.list();
    expect(list.map((spec) => spec.id)).toEqual(['minimal', 'smooth', 'elastic-wrap']);
    expect(BUILTIN_MOTION_STYLE_IDS).toEqual(['minimal', 'smooth', 'elastic-wrap']);
    expect(DEFAULT_MOTION_STYLE_ID).toBe('elastic-wrap');

    const elastic = motionRegistry.resolve('elastic-wrap');
    expect(elastic.indicatorStrategy).toBe('elastic-wrap');
    expect(elastic.leadingEdgeSpring.stiffness).toBeGreaterThan(
      elastic.trailingEdgeSpring.stiffness,
    );
    expect(elastic.enableMagneticHover).toBe(true);
    expect(elastic.enableSwitchElongation).toBe(true);
    expect(elastic.pageTransitionMs).toBe(180);
    expect(elastic.pageTransitionOffsetPx).toBe(6);

    const smooth = motionRegistry.resolve('smooth');
    expect(smooth.indicatorStrategy).toBe('smooth-spring');
    expect(smooth.leadingEdgeSpring).toEqual(smooth.trailingEdgeSpring);
    expect(smooth.enableMagneticHover).toBe(true);
    expect(smooth.pageTransitionMs).toBe(160);

    const minimal = motionRegistry.resolve('minimal');
    expect(minimal.indicatorStrategy).toBe('instant');
    expect(minimal.enableMagneticHover).toBe(false);
    expect(minimal.enableSwitchElongation).toBe(false);
    expect(minimal.pageTransitionMs).toBe(0);

    // 验证可扩展注册自定义动效预设
    const customMotion = createMotionRegistry();
    customMotion.register({
      id: 'hyper-snappy',
      indicatorStrategy: 'elastic-wrap',
      leadingEdgeSpring: { stiffness: 580, damping: 32 },
      trailingEdgeSpring: { stiffness: 320, damping: 28 },
      enableMagneticHover: true,
      enableSwitchElongation: true,
      enablePressCompress: true,
      pageTransitionMs: 140,
      pageTransitionOffsetPx: 4,
      labelKey: 'custom.snappy.label',
      descriptionKey: 'custom.snappy.desc',
      order: 3,
    });
    expect(customMotion.get('hyper-snappy')?.leadingEdgeSpring.stiffness).toBe(580);
    expect(customMotion.resolve('missing-motion').id).toBe('elastic-wrap');
  });
});

describe('MotionStore 持久化与效果优先（Effect-First）策略', () => {
  beforeEach(() => {
    window.localStorage.clear();
    delete document.documentElement.dataset.motionStyle;
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('默认启用 elastic-wrap，即使 OS 上报 prefers-reduced-motion: reduce 也不静默降级', () => {
    const originalMatchMedia = window.matchMedia;
    vi.spyOn(window, 'matchMedia').mockImplementation(
      (query: string) =>
        ({
          matches: query.includes('prefers-reduced-motion'),
          media: query,
          onchange: null,
          addListener: () => undefined,
          removeListener: () => undefined,
          addEventListener: () => undefined,
          removeEventListener: () => undefined,
          dispatchEvent: () => false,
        }) as unknown as MediaQueryList,
    );

    const store = new MotionStore(createMotionRegistry());
    expect(store.styleId).toBe('elastic-wrap');
    expect(store.reducedMotion).toBe(false);
    expect(store.effectiveStyleId).toBe('elastic-wrap');
    expect(store.effectiveSpec.indicatorStrategy).toBe('elastic-wrap');
    expect(document.documentElement.dataset.motionStyle).toBe('elastic-wrap');

    store.setStyle('smooth');
    expect(store.styleId).toBe('smooth');
    expect(window.localStorage.getItem(MOTION_STYLE_STORAGE_KEY)).toBe('smooth');
    expect(document.documentElement.dataset.motionStyle).toBe('smooth');

    const restored = new MotionStore(createMotionRegistry());
    expect(restored.styleId).toBe('smooth');
    expect(restored.effectiveSpec.id).toBe('smooth');

    // 写入损坏值后应安全退回默认 elastic-wrap
    window.localStorage.setItem(MOTION_STYLE_STORAGE_KEY, 'corrupted-style');
    restored.hydrateFromStorage();
    expect(restored.styleId).toBe('elastic-wrap');
    expect(restored.effectiveStyleId).toBe('elastic-wrap');

    store.destroy();
    restored.destroy();
    window.matchMedia = originalMatchMedia;
  });

  it('用户显式选择 minimal 或外部显式覆盖 reducedMotion 时精确切换并保留偏好', () => {
    const store = new MotionStore(createMotionRegistry());
    store.setStyle('minimal');
    expect(store.effectiveStyleId).toBe('minimal');
    expect(store.effectiveSpec.indicatorStrategy).toBe('instant');
    expect(store.effectiveSpec.enableMagneticHover).toBe(false);
    expect(document.documentElement.dataset.motionStyle).toBe('minimal');

    store.setStyle('elastic-wrap');
    store.setReducedMotionOverride(true);
    expect(store.styleId).toBe('elastic-wrap');
    expect(store.effectiveStyleId).toBe('minimal');
    expect(store.effectiveSpec.indicatorStrategy).toBe('instant');
    expect(document.documentElement.dataset.motionStyle).toBe('minimal');

    store.setReducedMotionOverride(false);
    expect(store.effectiveStyleId).toBe('elastic-wrap');
    expect(store.effectiveSpec.indicatorStrategy).toBe('elastic-wrap');
    store.destroy();
  });
});

describe('stepElasticWrapAxis 双边缘非对称弹性包裹求解器', () => {
  const wrapCfg = {
    leading: ELASTIC_WRAP_LEADING_SPRING,
    trailing: ELASTIC_WRAP_TRAILING_SPRING,
  };

  it('正向切换时前缘先行探入目标，中段明显拉长包裹并精确收敛至目标边界', () => {
    let state = createElasticWrapAxisState(0, 100);
    const targetStart = 120;
    const targetEnd = 220;

    let maxSpan = 100;
    let minSpanObserved = Number.POSITIVE_INFINITY;
    let settledFrame = -1;

    for (let frame = 1; frame <= 90; frame += 1) {
      state = stepElasticWrapAxis(state, targetStart, targetEnd, 1 / 60, wrapCfg);
      const span = state.end.value - state.start.value;
      if (span > maxSpan) maxSpan = span;
      if (span < minSpanObserved) minSpanObserved = span;
      if (settledFrame < 0 && isElasticWrapAxisSettled(state, targetStart, targetEnd)) {
        settledFrame = frame;
      }
    }

    // 前缘（460/30）显著快于后缘（250/27），中段胶囊宽度应动态延展超过 15%
    expect(maxSpan).toBeGreaterThan(115);
    expect(minSpanObserved).toBeGreaterThan(0);
    expect(settledFrame).toBeGreaterThan(0);
    expect(settledFrame).toBeLessThanOrEqual(75);
    expect(state.start.value).toBeCloseTo(targetStart, 2);
    expect(state.end.value).toBeCloseTo(targetEnd, 2);
    expect(state.start.velocity).toBe(0);
    expect(state.end.velocity).toBe(0);
  });

  it('反向切换呈现镜像对称拉伸包裹并精确收敛', () => {
    let state = createElasticWrapAxisState(200, 300);
    const targetStart = 20;
    const targetEnd = 120;

    let maxSpan = 100;
    for (let frame = 1; frame <= 90; frame += 1) {
      state = stepElasticWrapAxis(state, targetStart, targetEnd, 1 / 60, wrapCfg);
      const span = state.end.value - state.start.value;
      expect(span).toBeGreaterThan(0);
      if (span > maxSpan) maxSpan = span;
    }

    expect(maxSpan).toBeGreaterThan(120);
    expect(state.start.value).toBeCloseTo(targetStart, 2);
    expect(state.end.value).toBeCloseTo(targetEnd, 2);
  });

  it('100% 半途可打断重定向，极端反向初速下仍严格维持正跨度且精准收敛', () => {
    let state = createElasticWrapAxisState(0, 80);

    // 先向右飞跃 8 帧，正处于弹性拉伸峰值
    for (let i = 0; i < 8; i += 1) {
      state = stepElasticWrapAxis(state, 240, 320, 1 / 60, wrapCfg);
    }
    const midSpan = state.end.value - state.start.value;
    expect(midSpan).toBeGreaterThan(95);

    // 半途紧急改道回左侧更窄目标 [40, 96]
    const retargetStart = 40;
    const retargetEnd = 96;
    for (let i = 0; i < 95; i += 1) {
      state = stepElasticWrapAxis(state, retargetStart, retargetEnd, 1 / 60, wrapCfg);
      expect(state.end.value - state.start.value).toBeGreaterThanOrEqual(4);
    }
    expect(state.start.value).toBeCloseTo(retargetStart, 2);
    expect(state.end.value).toBeCloseTo(retargetEnd, 2);

    // 极端对撞初速测试：绝不出现负宽翻转
    const extreme = stepElasticWrapAxis(
      {
        start: { value: 100, velocity: 9000 },
        end: { value: 105, velocity: -9000 },
      },
      100,
      108,
      1 / 60,
      { ...wrapCfg, minSpan: 6 },
    );
    expect(extreme.end.value - extreme.start.value).toBeGreaterThanOrEqual(6);
  });

  it('柔和流畅对称弹簧保持等宽无拉伸、无过冲滑移', () => {
    let state = createElasticWrapAxisState(0, 90);
    const smoothCfg = {
      leading: SMOOTH_MOTION_SPRING,
      trailing: SMOOTH_MOTION_SPRING,
    };

    for (let frame = 1; frame <= 70; frame += 1) {
      state = stepElasticWrapAxis(state, 180, 270, 1 / 60, smoothCfg);
      const span = state.end.value - state.start.value;
      expect(span).toBeCloseTo(90, 1);
      expect(state.end.value).toBeLessThanOrEqual(270.6);
    }
    expect(state.start.value).toBeCloseTo(180, 2);
    expect(state.end.value).toBeCloseTo(270, 2);
  });
});

describe('光学交接包络与液态玻璃材质正交切换行为不变量', () => {
  it('computeHandoffEnvelope 在静息/交叉淡出/全浮起三段严格连续收敛且零双胶囊重影', () => {
    // 静息段（<= epsilon）：GPU 彻底归零退场，底层静息胶囊 100% 接管
    const settled = computeHandoffEnvelope(0, 0);
    expect(settled).toEqual({ pressClear: 0, frost: 1, gpuAlpha: 0, thumbOpacity: 1 });
    const atEps = computeHandoffEnvelope(HANDOFF_SETTLE_EPSILON, 0);
    expect(atEps.gpuAlpha).toBe(0);
    expect(atEps.thumbOpacity).toBe(1);

    // 交叉淡出段（epsilon < lift < HANDOFF_CROSSFADE_END）：底层胶囊已就位，GPU 平滑淡出
    const midTail = computeHandoffEnvelope((HANDOFF_SETTLE_EPSILON + HANDOFF_CROSSFADE_END) / 2, 0);
    expect(midTail.gpuAlpha).toBeGreaterThan(0);
    expect(midTail.gpuAlpha).toBeLessThan(1);
    expect(midTail.thumbOpacity).toBe(1);
    expect(midTail.frost).toBeCloseTo(1 - midTail.pressClear, 5);

    // 全浮起飞行段（>= HANDOFF_CROSSFADE_END）：GPU 100% 主导，底层胶囊彻底隐藏防重影
    const active = computeHandoffEnvelope(0.85, 0.2);
    expect(active.gpuAlpha).toBe(1);
    expect(active.thumbOpacity).toBe(0);
    expect(active.pressClear).toBeCloseTo(0.85, 5);
  });

  it('真实挂载 LiquidGlassSegment 在 liquid/frosted/off 材质切换时正确切换胶囊类且静息态绝不挂载 fallback-live', async () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const onChange = vi.fn();
    let inst: ReturnType<typeof mount> | null = null;
    try {
      glassStore.setMode('liquid');
      inst = mount(LiquidGlassSegment, {
        target: host,
        props: {
          items: [{ id: 'a' }, { id: 'b' }, { id: 'c' }],
          value: 'a',
          ariaLabel: '材质切换测试',
          slotName: 'visual-registry-material-test',
          onChange,
          item: createRawSnippet<[{ item: { id: string } }]>((getProps) => ({
            render: () => `<span>${getProps().item.id}</span>`,
          })),
        },
      });
      flushSync();

      const track = host.querySelector<HTMLElement>(
        '[data-liquid-segment-slot="visual-registry-material-test"]',
      );
      const btns = Array.from(
        track?.querySelectorAll<HTMLButtonElement>('button[data-segment-id]') ?? [],
      );
      if (track) {
        vi.spyOn(track, 'getBoundingClientRect').mockReturnValue({
          x: 0,
          y: 0,
          left: 0,
          top: 0,
          right: 240,
          bottom: 40,
          width: 240,
          height: 40,
          toJSON: () => ({}),
        } as DOMRect);
      }
      btns.forEach((btn, idx) => {
        vi.spyOn(btn, 'getBoundingClientRect').mockReturnValue({
          x: idx * 80,
          y: 4,
          left: idx * 80,
          top: 4,
          right: (idx + 1) * 80,
          bottom: 36,
          width: 80,
          height: 32,
          toJSON: () => ({}),
        } as DOMRect);
      });
      await Promise.resolve();
      await Promise.resolve();
      flushSync();

      const thumb = host.querySelector<HTMLElement>('.lg-seg-thumb');
      if (thumb) {
        expect(thumb.classList.contains('lg-seg-thumb-liquid')).toBe(true);
        expect(thumb.classList.contains('lg-seg-thumb-fallback-live')).toBe(false);

        glassStore.setMode('frosted');
        flushSync();
        expect(thumb.classList.contains('lg-seg-thumb-frosted')).toBe(true);
        expect(thumb.classList.contains('lg-seg-thumb-fallback-live')).toBe(false);

        glassStore.setMode('off');
        flushSync();
        expect(thumb.classList.contains('lg-seg-thumb-off')).toBe(true);
      }

      // 关闭材质（off）后点击交互与动效仍完整可用（正交设计红线）
      btns[1].click();
      flushSync();
      expect(onChange).toHaveBeenCalledWith('b');
    } finally {
      if (inst) void unmount(inst);
      glassStore.setMode('liquid');
      host.remove();
    }
  });
});

describe('LiquidSegmentController 触屏滚动防误拖保护与轻点水滴飞跃动效', () => {
  type TabId = 'a' | 'b' | 'c';

  function createHarness(options: {
    orientation?: 'horizontal' | 'vertical';
    variant?: 'control' | 'dock';
    initialValue?: TabId;
  }) {
    const orientation = options.orientation ?? 'horizontal';
    const variant = options.variant ?? 'control';
    let currentValue: TabId = options.initialValue ?? 'a';
    const items: Array<{ id: TabId }> = [{ id: 'a' }, { id: 'b' }, { id: 'c' }];

    const trackEl = document.createElement('div');
    trackEl.getBoundingClientRect = () =>
      ({
        left: 0,
        top: 0,
        width: orientation === 'horizontal' ? 300 : 120,
        height: orientation === 'horizontal' ? 56 : 180,
        right: orientation === 'horizontal' ? 300 : 120,
        bottom: orientation === 'horizontal' ? 56 : 180,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      }) as DOMRect;

    const buttonEls = items.map((_, idx) => {
      const btn = document.createElement('button');
      btn.getBoundingClientRect = () =>
        ({
          left: orientation === 'horizontal' ? idx * 100 : 0,
          top: orientation === 'horizontal' ? 0 : idx * 60,
          width: orientation === 'horizontal' ? 100 : 120,
          height: orientation === 'horizontal' ? 56 : 60,
          right: orientation === 'horizontal' ? (idx + 1) * 100 : 120,
          bottom: orientation === 'horizontal' ? 56 : (idx + 1) * 60,
          x: orientation === 'horizontal' ? idx * 100 : 0,
          y: orientation === 'horizontal' ? 0 : idx * 60,
          toJSON: () => ({}),
        }) as DOMRect;
      return btn;
    });

    const renderedFrames: Array<{ alpha: number; lift: number; scaleX: number; scaleY: number }> =
      [];
    const dropletCanvas: DropletCanvasHandle = {
      prepareForInteraction: vi.fn(() => 'webgl2' as const),
      renderFrame: vi.fn((frame) => {
        renderedFrames.push({
          alpha: frame.alpha,
          lift: frame.lift,
          scaleX: frame.scaleX,
          scaleY: frame.scaleY,
        });
        return 'webgl2' as const;
      }),
      hideAndSettle: vi.fn(),
      invalidateScene: vi.fn(),
    };

    const onChange = vi.fn((next: TabId) => {
      currentValue = next;
    });

    let rafQueue: Array<FrameRequestCallback> = [];
    let nowMs = 1_000;
    const stepClock = (ms: number) => {
      nowMs += ms;
      const callbacks = rafQueue;
      rafQueue = [];
      for (const cb of callbacks) cb(nowMs);
    };

    const ctrl = new LiquidSegmentController<TabId>({
      getItems: () => items,
      getValue: () => currentValue,
      getOrientation: () => orientation,
      getLayout: () => 'equal',
      getVariant: () => variant,
      getDraggable: () => true,
      getRefractContent: () => true,
      getDisabled: () => false,
      getTrackEl: () => trackEl,
      getButtonEls: () => buttonEls,
      getDropletCanvas: () => dropletCanvas,
      onChange,
      physics: {
        createDualClockScheduler: (opts) =>
          createDualClockScheduler({
            ...opts,
            now: () => nowMs,
            requestFrame: (cb) => {
              rafQueue.push(cb);
              return rafQueue.length;
            },
            cancelFrame: () => undefined,
            setTimer: () => 0 as unknown as ReturnType<typeof setTimeout>,
            clearTimer: () => undefined,
          }),
        computeRheologyDropletScale,
        computeJellyImpactImpulse,
        computeDockRubberBandTransform,
      },
    });

    // 同步完成首次几何测量并归位到首项
    ctrl.handleTrackPointerDown({
      button: 0,
      pointerId: 99,
      clientX: 20,
      clientY: 20,
    } as PointerEvent);
    ctrl.finishDrag(false);
    for (let i = 0; i < 40; i += 1) stepClock(16);
    renderedFrames.length = 0;
    onChange.mockClear();

    return {
      ctrl,
      onChange,
      dropletCanvas,
      renderedFrames,
      stepClock,
      setValue: (next: TabId) => {
        currentValue = next;
        const idx = items.findIndex((entry) => entry.id === next);
        if (idx >= 0) {
          ctrl.animateToIndex(idx);
        }
      },
    };
  }

  beforeEach(() => {
    glassStore.setMode('liquid');
    motionStore.setReducedMotionOverride(false);
    motionStore.setStyle('elastic-wrap');
  });

  afterEach(() => {
    glassStore.setMode('liquid');
    motionStore.setReducedMotionOverride(false);
    motionStore.setStyle('elastic-wrap');
  });

  it('水平轨道在纵向滚动占主导（dy=40, dx=7）时立即解除武装，绝不误拖或误触切换', () => {
    const { ctrl, onChange } = createHarness({ orientation: 'horizontal' });

    ctrl.handleTrackPointerDown({
      button: 0,
      pointerId: 1,
      clientX: 50,
      clientY: 28,
    } as PointerEvent);
    ctrl.handleTrackPointerMove({
      pointerId: 1,
      clientX: 57,
      clientY: 68,
    } as PointerEvent);

    expect(ctrl.isDragging).toBe(false);
    expect(ctrl.isPressed).toBe(false);

    // 滚动后若后续继续横移，因已解除武装仍绝不启动拖拽，且残余 click 被安全吞掉
    ctrl.handleTrackPointerMove({
      pointerId: 1,
      clientX: 260,
      clientY: 70,
    } as PointerEvent);
    expect(ctrl.isDragging).toBe(false);

    ctrl.handleButtonClick('c');
    expect(onChange).not.toHaveBeenCalled();

    // 下一次真实点击恢复正常响应
    ctrl.handleTrackPointerDown({
      button: 0,
      pointerId: 2,
      clientX: 250,
      clientY: 28,
    } as PointerEvent);
    ctrl.finishDrag(false);
    ctrl.handleButtonClick('c');
    expect(onChange).toHaveBeenCalledWith('c');
  });

  it('水平与垂直轨道均强制主轴方向意图（primaryDelta > crossDelta * 1.35）方进入拖拽', () => {
    const horiz = createHarness({ orientation: 'horizontal' });
    horiz.ctrl.handleTrackPointerDown({
      button: 0,
      pointerId: 1,
      clientX: 50,
      clientY: 28,
    } as PointerEvent);
    // dx=5, dy=4 -> 5 <= 4 * 1.35 (5.4)，不提前误入拖拽
    horiz.ctrl.handleTrackPointerMove({
      pointerId: 1,
      clientX: 55,
      clientY: 32,
    } as PointerEvent);
    expect(horiz.ctrl.isDragging).toBe(false);
    // dx=14, dy=4 -> 14 > 5.4，明确横向拖拽立即启动
    horiz.ctrl.handleTrackPointerMove({
      pointerId: 1,
      clientX: 64,
      clientY: 32,
    } as PointerEvent);
    expect(horiz.ctrl.isDragging).toBe(true);
    horiz.ctrl.finishDrag(true);

    // 垂直轨道对称校验：横向扫动（dx=32, dy=6）解除武装，明确纵向拖拽（dy=14, dx=3）启动拖拽
    const vert = createHarness({ orientation: 'vertical' });
    vert.ctrl.handleTrackPointerDown({
      button: 0,
      pointerId: 3,
      clientX: 60,
      clientY: 30,
    } as PointerEvent);
    vert.ctrl.handleTrackPointerMove({
      pointerId: 3,
      clientX: 92,
      clientY: 36,
    } as PointerEvent);
    expect(vert.ctrl.isDragging).toBe(false);

    vert.ctrl.handleTrackPointerDown({
      button: 0,
      pointerId: 4,
      clientX: 60,
      clientY: 30,
    } as PointerEvent);
    vert.ctrl.handleTrackPointerMove({
      pointerId: 4,
      clientX: 63,
      clientY: 44,
    } as PointerEvent);
    expect(vert.ctrl.isDragging).toBe(true);
    vert.ctrl.finishDrag(true);
  });

  it('dock 变体轻点切页触发饱满液态水滴膨起飞跃、支持中途无缝重定向并平稳落位归零', () => {
    const { ctrl, renderedFrames, stepClock, setValue } = createHarness({
      orientation: 'horizontal',
      variant: 'dock',
      initialValue: 'a',
    });

    // 轻点切换至最右侧 Tab 'c'
    setValue('c');
    let peakScaleY = 1;
    let peakAlpha = 0;

    for (let i = 0; i < 6; i += 1) {
      stepClock(16);
      peakScaleY = Math.max(peakScaleY, ctrl.thumbScaleY);
      const lastFrame = renderedFrames[renderedFrames.length - 1];
      if (lastFrame) peakAlpha = Math.max(peakAlpha, lastFrame.alpha);
    }

    expect(ctrl.isAnimating).toBe(true);
    expect(peakScaleY).toBeGreaterThan(1.16);
    expect(peakAlpha).toBeGreaterThan(0.7);

    // 飞行中途快速连续点击折返至 'b'，保持 100% 可打断不跳变
    const midFlightX = ctrl.thumbX;
    setValue('b');
    stepClock(16);
    expect(Math.abs(ctrl.thumbX - midFlightX)).toBeLessThan(65);

    // 推进至完全落位停稳：缩放回到 1:1、WebGL 覆盖层退火归零
    for (let i = 0; i < 90; i += 1) {
      stepClock(16);
    }
    expect(ctrl.isAnimating).toBe(false);
    expect(ctrl.thumbX).toBeCloseTo(100, 1);
    expect(ctrl.thumbScaleX).toBe(1);
    expect(ctrl.thumbScaleY).toBe(1);
    expect(ctrl.glDropletAlpha).toBe(0);
  });
});
