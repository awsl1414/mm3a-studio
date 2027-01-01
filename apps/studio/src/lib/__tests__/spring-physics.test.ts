// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  applyRubberBand,
  computeCoupledDropletScale,
  computeDockRubberBandTransform,
  computeDropletBreakoutScale,
  computeFrameDtSec,
  computeJellyImpactImpulse,
  computeJellyTargetStrain,
  computeProximityLensBoost,
  computeRheologyDropletScale,
  computeStretchSquash,
  createDualClockScheduler,
  FROSTED_POSITION_SPRING,
  IDENTITY_TRACK_RUBBER_TRANSFORM,
  isAppleWebKitUserAgent,
  isJellySpringSettled,
  isSpringSettled,
  JELLY_STRAIN_MAX,
  JELLY_STRAIN_MIN,
  LIQUID_JELLY_SPRING,
  LIQUID_LIFT_SPRING,
  LIQUID_POSITION_SPRING,
  LIQUID_TRACK_RUBBER_SPRING,
  MAX_FRAME_DT_SEC,
  MIN_FRAME_DT_SEC,
  projectInertiaPosition,
  resolveNearestEnabledIndex,
  stepJellySpring1D,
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

  it('computeCoupledDropletScale 准确耦合按压膨起与速度表面张力拉伸守恒，并在非液态/降动效退化为 1:1', () => {
    // dock 变体按压静驻（targetLift = 0.86, v = 0）呈现圆润水滴膨起
    const dockPressed = computeCoupledDropletScale(0.86, 0, 'horizontal', 'liquid', 'dock');
    expect(dockPressed.scaleX).toBeCloseTo(1.1161, 3);
    expect(dockPressed.scaleY).toBeCloseTo(1.1677, 3);
    expect(dockPressed.opticalEnergy).toBeCloseTo(0.86, 3);

    // 水平高速拖拉时顺速度轴拉长、垂直轴轻收，且相对静驻膨起满足表面张力平方根守恒
    const dockHold = computeCoupledDropletScale(1, 0, 'horizontal', 'liquid', 'dock');
    const dockSwipe = computeCoupledDropletScale(1, 1100, 'horizontal', 'liquid', 'dock');
    expect(dockSwipe.scaleX).toBeGreaterThan(dockHold.scaleX);
    expect(dockSwipe.scaleY).toBeLessThan(dockHold.scaleY);
    expect(dockSwipe.scaleX).toBeLessThanOrEqual(1.26);
    expect(dockSwipe.scaleY).toBeGreaterThanOrEqual(0.96);
    const relStretchX = dockSwipe.scaleX / dockHold.scaleX;
    const relSquashY = dockSwipe.scaleY / dockHold.scaleY;
    expect(relStretchX * relSquashY * relSquashY).toBeCloseTo(1, 3);

    // 桌面 control 变体与纵向侧栏映射守住各自上限
    const controlHold = computeCoupledDropletScale(0.86, 0, 'horizontal', 'liquid', 'control');
    expect(controlHold.scaleX).toBeCloseTo(1.0705, 3);
    expect(controlHold.scaleY).toBeGreaterThan(1.15);

    const vertSwipe = computeCoupledDropletScale(1, -1800, 'vertical', 'liquid', 'control');
    expect(vertSwipe.scaleY).toBeLessThanOrEqual(1.2);
    expect(vertSwipe.scaleX).toBeLessThan(
      computeCoupledDropletScale(1, 0, 'vertical', 'liquid', 'control').scaleX,
    );

    // frosted / off / reducedMotion / 静息态严格退化
    expect(computeCoupledDropletScale(1, 1200, 'horizontal', 'frosted', 'dock')).toEqual({
      scaleX: 1,
      scaleY: 1,
      opticalEnergy: 0,
    });
    expect(computeCoupledDropletScale(1, 1200, 'horizontal', 'off', 'dock')).toEqual({
      scaleX: 1,
      scaleY: 1,
      opticalEnergy: 0,
    });
    expect(computeCoupledDropletScale(1, 1200, 'horizontal', 'liquid', 'dock', true)).toEqual({
      scaleX: 1,
      scaleY: 1,
      opticalEnergy: 0,
    });
    expect(computeCoupledDropletScale(0, 0, 'horizontal', 'liquid', 'dock')).toEqual({
      scaleX: 1,
      scaleY: 1,
      opticalEnergy: 0,
    });
  });

  it('computeDockRubberBandTransform 在正负越界时输出渐进阻尼位移、微拉长与对侧锚点，并由弹簧平稳回弹', () => {
    const pullLeft = computeDockRubberBandTransform(-80, 'horizontal', 'liquid');
    expect(pullLeft.translateX).toBeLessThan(0);
    expect(pullLeft.translateX).toBeGreaterThan(-6.8);
    expect(pullLeft.translateY).toBe(0);
    expect(pullLeft.scaleX).toBeGreaterThan(1);
    expect(pullLeft.scaleX).toBeLessThanOrEqual(1.028);
    expect(pullLeft.scaleY).toBeLessThan(1);
    expect(pullLeft.scaleX * pullLeft.scaleY * pullLeft.scaleY).toBeCloseTo(1, 3);
    expect(pullLeft.origin).toBe('100% 50%');

    const pullRight = computeDockRubberBandTransform(80, 'horizontal', 'liquid');
    expect(pullRight.translateX).toBeCloseTo(-pullLeft.translateX, 4);
    expect(pullRight.scaleX).toBeCloseTo(pullLeft.scaleX, 4);
    expect(pullRight.scaleY).toBeCloseTo(pullLeft.scaleY, 4);
    expect(pullRight.origin).toBe('0% 50%');

    // 极端大过拉严格钳位于约 ±6.72px 与 1.028 拉伸上限
    const extremeRight = computeDockRubberBandTransform(5000, 'horizontal', 'liquid');
    expect(extremeRight.translateX).toBeLessThan(6.8);
    expect(extremeRight.scaleX).toBeLessThanOrEqual(1.028);

    // 纵向轨道对称支持上下越界锚定对侧
    const pullUp = computeDockRubberBandTransform(-60, 'vertical', 'liquid');
    expect(pullUp.translateX).toBe(0);
    expect(pullUp.translateY).toBeLessThan(0);
    expect(pullUp.scaleY).toBeGreaterThan(1);
    expect(pullUp.scaleX).toBeLessThan(1);
    expect(pullUp.origin).toBe('50% 100%');

    const pullDown = computeDockRubberBandTransform(60, 'vertical', 'liquid');
    expect(pullDown.translateY).toBeCloseTo(-pullUp.translateY, 4);
    expect(pullDown.origin).toBe('50% 0%');

    // frosted / off / reducedMotion / 零越界恒等退化
    expect(computeDockRubberBandTransform(80, 'horizontal', 'frosted')).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(computeDockRubberBandTransform(80, 'horizontal', 'off')).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(computeDockRubberBandTransform(80, 'horizontal', 'liquid', true)).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(computeDockRubberBandTransform(0, 'horizontal', 'liquid')).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );

    // LIQUID_TRACK_RUBBER_SPRING 柔韧回弹并在 1s 内归零
    let rubber = { value: -60, velocity: 0 };
    for (let i = 0; i < 65; i += 1) {
      rubber = stepSpring1D(rubber, 0, 1 / 60, LIQUID_TRACK_RUBBER_SPRING);
    }
    expect(rubber).toEqual({ value: 0, velocity: 0 });
  });

  it('LIQUID_JELLY_SPRING 阻尼比满足欠阻尼果冻区间，60Hz/120Hz 子步一致，撞击反弹 1–1.5 周期并在 700ms 内收敛', () => {
    const zeta = LIQUID_JELLY_SPRING.damping / (2 * Math.sqrt(LIQUID_JELLY_SPRING.stiffness));
    expect(zeta).toBeGreaterThanOrEqual(0.4);
    expect(zeta).toBeLessThanOrEqual(0.48);

    // 60Hz 与 120Hz 子步积分高度一致
    let j60 = { value: 0.16, velocity: -3.2 };
    for (let i = 0; i < 18; i += 1) {
      j60 = stepJellySpring1D(j60, 0, 1 / 60, LIQUID_JELLY_SPRING);
    }
    let j120 = { value: 0.16, velocity: -3.2 };
    for (let i = 0; i < 36; i += 1) {
      j120 = stepJellySpring1D(j120, 0, 1 / 120, LIQUID_JELLY_SPRING);
    }
    expect(Math.abs(j60.value - j120.value)).toBeLessThan(0.002);
    expect(Math.abs(j60.velocity - j120.velocity)).toBeLessThan(0.05);

    // 模拟高速甩动后急停注入负向撞击脉冲：观察 1–1.5 周期反弹并在 < 700ms 收敛
    const impulse = computeJellyImpactImpulse(1350, 0, 1 / 60, 'liquid', false, true);
    expect(impulse).toBeLessThan(-2.5);
    expect(impulse).toBeGreaterThanOrEqual(-4.8);

    let state = { value: 0.18, velocity: impulse };
    let minVal = state.value;
    let positiveReboundAfterMin = false;
    let zeroCrossings = 0;
    let settledMs = -1;
    let prevVal = state.value;

    for (let frame = 1; frame <= 84; frame += 1) {
      state = stepJellySpring1D(state, 0, 1 / 120, LIQUID_JELLY_SPRING);
      if (state.value < minVal) {
        minVal = state.value;
      }
      if (minVal < -0.04 && state.value > 0.008) {
        positiveReboundAfterMin = true;
      }
      if (prevVal !== 0 && state.value !== 0 && Math.sign(prevVal) !== Math.sign(state.value)) {
        zeroCrossings += 1;
      }
      prevVal = state.value;
      if (settledMs < 0 && isJellySpringSettled(state.value, 0, state.velocity)) {
        settledMs = (frame / 120) * 1000;
      }
    }

    expect(minVal).toBeLessThan(-0.06);
    expect(minVal).toBeGreaterThanOrEqual(JELLY_STRAIN_MIN);
    expect(positiveReboundAfterMin).toBe(true);
    expect(zeroCrossings).toBeGreaterThanOrEqual(2);
    expect(zeroCrossings).toBeLessThanOrEqual(4);
    expect(settledMs).toBeGreaterThan(220);
    expect(settledMs).toBeLessThan(700);
    expect(state).toEqual({ value: 0, velocity: 0 });
  });

  it('computeRheologyDropletScale 准确复刻持握 1.44x 膨起、高速甩动 1.36x 拉长与急停果冻反弹，非液态严格退化', () => {
    // 1. dock 按压持握（lift = 1.0, v = 0, j = 0）：scaleY ≈ 1.44, scaleX ≈ 1.16
    const dockHold = computeRheologyDropletScale(1, 0, 0, 'horizontal', 'liquid', 'dock');
    expect(dockHold.scaleX).toBeCloseTo(1.16, 2);
    expect(dockHold.scaleY).toBeCloseTo(1.44, 2);
    expect(dockHold.opticalEnergy).toBe(1);
    expect(dockHold.jellyEnergy).toBe(0);

    // 2. dock 高速横甩（v = 1450 px/s, j = 0.22）：scaleX ≈ 1.36, scaleY ≈ 1.10–1.13
    const flingTarget = computeJellyTargetStrain(1450, 'horizontal', 'liquid', 'dock');
    expect(flingTarget).toBeCloseTo(0.22, 3);
    const dockFling = computeRheologyDropletScale(
      1,
      1450,
      flingTarget,
      'horizontal',
      'liquid',
      'dock',
    );
    expect(dockFling.scaleX).toBeGreaterThanOrEqual(1.34);
    expect(dockFling.scaleX).toBeLessThanOrEqual(1.38);
    expect(dockFling.scaleY).toBeGreaterThanOrEqual(1.08);
    expect(dockFling.scaleY).toBeLessThanOrEqual(1.16);
    expect(dockFling.jellyEnergy).toBeGreaterThan(0.9);

    // 3. dock 急停撞击反弹峰值（j = -0.09, lift = 1.05）：scaleY ≈ 1.48–1.50, scaleX ≈ 1.07–1.11
    const dockBounce = computeRheologyDropletScale(1.05, 0, -0.09, 'horizontal', 'liquid', 'dock');
    expect(dockBounce.scaleY).toBeGreaterThanOrEqual(1.46);
    expect(dockBounce.scaleY).toBeLessThanOrEqual(1.5);
    expect(dockBounce.scaleX).toBeGreaterThanOrEqual(1.06);
    expect(dockBounce.scaleX).toBeLessThanOrEqual(1.12);
    expect(dockBounce.jellyEnergy).toBeGreaterThan(0.5);

    // 4. 桌面 control 水平与纵向侧栏映射守住各自区间
    const ctrlHold = computeRheologyDropletScale(1, 0, 0, 'horizontal', 'liquid', 'control');
    expect(ctrlHold.scaleX).toBeCloseTo(1.11, 2);
    expect(ctrlHold.scaleY).toBeCloseTo(1.3, 2);

    const railHold = computeRheologyDropletScale(1, 0, 0, 'vertical', 'liquid', 'control');
    expect(railHold.scaleX).toBeCloseTo(1.08, 2);
    expect(railHold.scaleY).toBeCloseTo(1.22, 2);

    const railFling = computeRheologyDropletScale(1, 1450, 0.14, 'vertical', 'liquid', 'control');
    expect(railFling.scaleY).toBeGreaterThanOrEqual(1.32);
    expect(railFling.scaleX).toBeLessThan(railHold.scaleX);

    // 极端应变严格钳位不发散
    const extreme = computeRheologyDropletScale(
      2,
      5000,
      JELLY_STRAIN_MAX * 5,
      'horizontal',
      'liquid',
      'dock',
    );
    expect(extreme.scaleX).toBeLessThanOrEqual(1.38);
    expect(extreme.scaleY).toBeLessThanOrEqual(1.5);

    // frosted / off / reducedMotion 严格退化为 1:1 且 jellyEnergy === 0
    for (const [mode, reduced] of [
      ['frosted', false],
      ['off', false],
      ['liquid', true],
    ] as const) {
      expect(
        computeRheologyDropletScale(1, 1450, 0.22, 'horizontal', mode, 'dock', reduced),
      ).toEqual({
        scaleX: 1,
        scaleY: 1,
        opticalEnergy: 0,
        jellyEnergy: 0,
      });
      expect(computeJellyTargetStrain(1450, 'horizontal', mode, 'dock', reduced)).toBe(0);
      expect(computeJellyImpactImpulse(1450, 0, 1 / 60, mode, reduced, true)).toBe(0);
    }
  });
});
