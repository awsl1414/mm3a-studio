import { describe, expect, it } from 'vitest';
import {
  applyRubberBand,
  computeDropletBreakoutScale,
  computeFrameDtSec,
  computeProximityLensBoost,
  computeStretchSquash,
  createDualClockScheduler,
  FROSTED_POSITION_SPRING,
  isAppleWebKitUserAgent,
  isSpringSettled,
  LIQUID_LIFT_SPRING,
  LIQUID_POSITION_SPRING,
  MAX_FRAME_DT_SEC,
  MIN_FRAME_DT_SEC,
  projectInertiaPosition,
  resolveNearestEnabledIndex,
  stepSpring1D,
} from '../spring-physics';

describe('spring-physics 60/120Hz 帧率无关物理弹簧、体积守恒拉伸与惯性预测', () => {
  it('60Hz 与 120Hz 子步积分轨迹高度一致（帧率无关）', () => {
    const target = 240;
    let s60 = { value: 0, velocity: 0 };
    for (let i = 0; i < 18; i += 1) {
      s60 = stepSpring1D(s60, target, 1 / 60, LIQUID_POSITION_SPRING);
    }

    let s120 = { value: 0, velocity: 0 };
    for (let i = 0; i < 36; i += 1) {
      s120 = stepSpring1D(s120, target, 1 / 120, LIQUID_POSITION_SPRING);
    }

    expect(Math.abs(s60.value - s120.value)).toBeLessThan(0.15);
    expect(Math.abs(s60.velocity - s120.velocity)).toBeLessThan(1.5);
  });

  it('液态弹簧呈现 3%–7% 标志性弹性回弹并在 1s 内彻底收敛停止 RAF', () => {
    const target = 100;
    let state = { value: 0, velocity: 0 };
    let maxObserved = 0;
    let settledFrame = -1;

    for (let frame = 1; frame <= 72; frame += 1) {
      state = stepSpring1D(state, target, 1 / 60, LIQUID_POSITION_SPRING);
      if (state.value > maxObserved) maxObserved = state.value;
      if (settledFrame < 0 && isSpringSettled(state.value, target, state.velocity)) {
        settledFrame = frame;
      }
    }

    // 过冲应在 3%–7% 区间，既灵动又不晃眼
    const overshootRatio = (maxObserved - target) / target;
    expect(overshootRatio).toBeGreaterThanOrEqual(0.03);
    expect(overshootRatio).toBeLessThanOrEqual(0.07);
    expect(settledFrame).toBeGreaterThan(0);
    expect(settledFrame).toBeLessThanOrEqual(60);
    expect(state).toEqual({ value: target, velocity: 0 });
  });

  it('磨砂模式弹簧平滑无过冲收敛', () => {
    const target = 100;
    let state = { value: 0, velocity: 0 };
    let maxObserved = 0;
    for (let frame = 1; frame <= 60; frame += 1) {
      state = stepSpring1D(state, target, 1 / 60, FROSTED_POSITION_SPRING);
      if (state.value > maxObserved) maxObserved = state.value;
    }
    expect(maxObserved - target).toBeLessThan(0.5);
    expect(state.value).toBeCloseTo(target, 2);
  });

  it('computeStretchSquash 在液态模式下保持体积守恒且在磨砂/关闭模式保持 1:1 刚体', () => {
    const horiz = computeStretchSquash(1200, 'horizontal', 'liquid');
    expect(horiz.scaleX).toBeGreaterThan(1.05);
    expect(horiz.scaleY).toBeLessThan(1);
    expect(horiz.scaleX * horiz.scaleY * horiz.scaleY).toBeCloseTo(1, 5);
    expect(horiz.energy).toBeGreaterThan(0.5);

    const vert = computeStretchSquash(-1600, 'vertical', 'liquid');
    expect(vert.scaleY).toBeCloseTo(1.14, 4);
    expect(vert.scaleX).toBeLessThan(1);
    expect(vert.energy).toBe(1);

    expect(computeStretchSquash(1200, 'horizontal', 'frosted')).toEqual({
      scaleX: 1,
      scaleY: 1,
      energy: 0,
    });
    expect(computeStretchSquash(1200, 'horizontal', 'off')).toEqual({
      scaleX: 1,
      scaleY: 1,
      energy: 0,
    });
  });

  it('applyRubberBand 提供奇对称渐进阻尼且永不超线性发散', () => {
    const d1 = applyRubberBand(30);
    const d2 = applyRubberBand(120);
    const neg = applyRubberBand(-30);
    expect(d1).toBeGreaterThan(0);
    expect(d1).toBeLessThan(30);
    expect(d2).toBeGreaterThan(d1);
    expect(d2).toBeLessThan(30);
    expect(neg).toBeCloseTo(-d1, 6);
  });

  it('80ms 惯性落点预测与禁用项跳过准确工作', () => {
    const projected = projectInertiaPosition(50, 900);
    expect(projected).toBeCloseTo(122, 4);

    const items = [
      { center: 30, disabled: false },
      { center: 90, disabled: true },
      { center: 150, disabled: false },
    ];
    // 即使落点接近 idx=1，因 idx=1 禁用也必须跳过并落入 idx=2
    expect(resolveNearestEnabledIndex(100, items, 0)).toBe(2);
    expect(resolveNearestEnabledIndex(40, items, 2)).toBe(0);
  });

  it('computeFrameDtSec 钳位时钟倒挂（dt <= 0）与大步长，防止 WebKit 首帧被吞', () => {
    expect(computeFrameDtSec(100, 95)).toBeCloseTo(MIN_FRAME_DT_SEC, 6);
    expect(computeFrameDtSec(100, 100)).toBeCloseTo(MIN_FRAME_DT_SEC, 6);
    expect(computeFrameDtSec(100, 116.67)).toBeCloseTo(0.01667, 4);
    expect(computeFrameDtSec(100, 500)).toBeCloseTo(MAX_FRAME_DT_SEC, 6);
    expect(computeFrameDtSec(0, 100)).toBeCloseTo(1 / 60, 6);
  });

  it('双时钟心跳调度器在 WKWebView 暂停 rAF 时由兜底定时器驱动弹簧完整收敛并清零定时句柄', () => {
    let fakeNow = 1000;
    let nextRafId = 1;
    let nextTimerId = 1;
    const activeRafs = new Map<number, FrameRequestCallback>();
    const activeTimers = new Map<number, () => void>();
    const sources: Array<'raf' | 'fallback'> = [];

    let state = { value: 0, velocity: 0 };
    const target = 180;

    const scheduler = createDualClockScheduler({
      fallbackDelayMs: 32,
      now: () => fakeNow,
      requestFrame: (cb) => {
        const id = nextRafId++;
        activeRafs.set(id, cb);
        return id;
      },
      cancelFrame: (id) => {
        activeRafs.delete(id);
      },
      setTimer: (cb) => {
        const id = nextTimerId++;
        activeTimers.set(id, cb);
        return id as unknown as ReturnType<typeof setTimeout>;
      },
      clearTimer: (id) => {
        activeTimers.delete(id as unknown as number);
      },
      onStep(dt, source) {
        sources.push(source);
        state = stepSpring1D(state, target, dt, LIQUID_POSITION_SPRING);
        return !isSpringSettled(state.value, target, state.velocity);
      },
    });

    scheduler.start();
    expect(scheduler.isRunning()).toBe(true);
    expect(activeRafs.size).toBe(1);
    expect(activeTimers.size).toBe(1);

    // 模拟 macOS WKWebView 遮挡/后台态：rAF 永不回调，仅 32ms 兜底心跳推进。
    let guard = 0;
    while (scheduler.isRunning() && guard < 80) {
      const timerEntry = activeTimers.entries().next().value;
      expect(timerEntry).toBeDefined();
      fakeNow += 32;
      if (timerEntry) {
        timerEntry[1]();
      }
      guard += 1;
    }

    expect(scheduler.isRunning()).toBe(false);
    expect(state.value).toBeCloseTo(target, 2);
    expect(state.velocity).toBe(0);
    expect(sources.length).toBeGreaterThan(5);
    expect(sources.every((s) => s === 'fallback')).toBe(true);
    // 停稳后 rAF 与兜底定时器必须全部注销（静息 0% CPU）
    expect(activeRafs.size).toBe(0);
    expect(activeTimers.size).toBe(0);
  });

  it('双时钟心跳调度器在前台 rAF 正常触发时立即取消同帧兜底定时器，且 stop() 彻底清理双句柄', () => {
    let fakeNow = 500;
    let nextRafId = 1;
    let nextTimerId = 1;
    const activeRafs = new Map<number, FrameRequestCallback>();
    const activeTimers = new Map<number, () => void>();
    const clearedTimers: number[] = [];
    const sources: Array<'raf' | 'fallback'> = [];

    const scheduler = createDualClockScheduler({
      fallbackDelayMs: 32,
      now: () => fakeNow,
      requestFrame: (cb) => {
        const id = nextRafId++;
        activeRafs.set(id, cb);
        return id;
      },
      cancelFrame: (id) => {
        activeRafs.delete(id);
      },
      setTimer: (cb) => {
        const id = nextTimerId++;
        activeTimers.set(id, cb);
        return id as unknown as ReturnType<typeof setTimeout>;
      },
      clearTimer: (id) => {
        const num = id as unknown as number;
        if (activeTimers.delete(num)) {
          clearedTimers.push(num);
        }
      },
      onStep(_dt, source) {
        sources.push(source);
        return true;
      },
    });

    scheduler.start();
    const firstRaf = activeRafs.values().next().value;
    fakeNow += 16;
    firstRaf?.(fakeNow);

    expect(sources).toEqual(['raf']);
    expect(clearedTimers).toEqual([1]);
    expect(activeRafs.size).toBe(1);
    expect(activeTimers.size).toBe(1);

    scheduler.stop();
    expect(scheduler.isRunning()).toBe(false);
    expect(activeRafs.size).toBe(0);
    expect(activeTimers.size).toBe(0);
  });

  it('isAppleWebKitUserAgent 精准区分 WKWebView/Safari 与 Chromium/Edge/Firefox', () => {
    // macOS WKWebView (Tauri 2) & Safari
    expect(
      isAppleWebKitUserAgent(
        'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)',
      ),
    ).toBe(true);
    expect(
      isAppleWebKitUserAgent(
        'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15',
      ),
    ).toBe(true);
    // Chrome / HeadlessChrome / Edge / Firefox / HappyDOM
    expect(
      isAppleWebKitUserAgent(
        'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/131.0.0.0 Safari/537.36',
      ),
    ).toBe(false);
    expect(
      isAppleWebKitUserAgent(
        'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0',
      ),
    ).toBe(false);
    expect(
      isAppleWebKitUserAgent(
        'Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0',
      ),
    ).toBe(false);
    expect(isAppleWebKitUserAgent('HappyDOM')).toBe(false);
    expect(isAppleWebKitUserAgent('')).toBe(false);
  });

  it('computeProximityLensBoost 在液滴中心掠过选项时平滑放大并提亮，远端与静息态归 1', () => {
    const center = computeProximityLensBoost(100, 100, 80, 1);
    expect(center.scale).toBeCloseTo(1.085, 3);
    expect(center.brightness).toBeCloseTo(1.12, 3);
    expect(center.weight).toBe(1);

    const edge = computeProximityLensBoost(125, 100, 80, 1);
    expect(edge.scale).toBeGreaterThan(1);
    expect(edge.scale).toBeLessThan(center.scale);

    const far = computeProximityLensBoost(260, 100, 80, 1);
    expect(far).toEqual({ scale: 1, brightness: 1, weight: 0 });

    const idle = computeProximityLensBoost(100, 100, 80, 0);
    expect(idle).toEqual({ scale: 1, brightness: 1, weight: 0 });
  });

  it('computeDropletBreakoutScale 对齐 Apple 突破外框膨起比例并在磨砂/关闭模式保持 1:1', () => {
    const horizPeak = computeDropletBreakoutScale(1, 'horizontal', 'liquid', 900);
    expect(horizPeak.scaleY).toBeGreaterThanOrEqual(1.22);
    expect(horizPeak.scaleY).toBeLessThanOrEqual(1.3);
    expect(horizPeak.scaleX).toBeGreaterThanOrEqual(1.06);
    expect(horizPeak.scaleX).toBeLessThanOrEqual(1.12);

    const vertPeak = computeDropletBreakoutScale(1, 'vertical', 'liquid', 900);
    expect(vertPeak.scaleX).toBeGreaterThanOrEqual(1.05);
    expect(vertPeak.scaleX).toBeLessThanOrEqual(1.08);
    expect(vertPeak.scaleY).toBeGreaterThanOrEqual(1.12);
    expect(vertPeak.scaleY).toBeLessThanOrEqual(1.18);

    expect(computeDropletBreakoutScale(1, 'horizontal', 'frosted', 900)).toEqual({
      scaleX: 1,
      scaleY: 1,
    });
    expect(computeDropletBreakoutScale(1, 'vertical', 'off', 900)).toEqual({
      scaleX: 1,
      scaleY: 1,
    });

    // 验证 LIQUID_LIFT_SPRING 呈现柔和回落并快速归零
    let lift = { value: 100, velocity: 0 };
    for (let i = 0; i < 60; i += 1) {
      lift = stepSpring1D(lift, 0, 1 / 60, LIQUID_LIFT_SPRING);
    }
    expect(lift).toEqual({ value: 0, velocity: 0 });
  });
});
