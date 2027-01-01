// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { UPSTREAM_SPRINGS } from '../liquid-glass';
import {
  applyRubberBand,
  computeDockRubberBandTransform,
  computeFrameDtSec,
  computeJellyImpactImpulse,
  computeJellyTargetStrain,
  computeProximityLensBoost,
  computeRheologyDropletScale,
  createDualClockScheduler,
  FROSTED_POSITION_SPRING,
  IDENTITY_TRACK_RUBBER_TRANSFORM,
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
  stepAnalyticalSpring,
  stepJellySpring1D,
  stepSpring1D,
} from '../spring-physics';

describe('spring-physics 60/120Hz 帧率无关物理弹簧、克制透镜形变与上游解析弹簧', () => {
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

    const overshootRatio = (maxObserved - target) / target;
    expect(overshootRatio).toBeGreaterThanOrEqual(0.03);
    expect(overshootRatio).toBeLessThanOrEqual(0.07);
    expect(settledFrame).toBeGreaterThan(0);
    expect(settledFrame).toBeLessThanOrEqual(60);
    expect(state).toEqual({ value: target, velocity: 0 });
  });

  it('上游解析阻尼弹簧 stepAnalyticalSpring（UPSTREAM_SPRINGS）精确收敛且支持欠阻尼与临界阻尼', () => {
    const sSlide = { x: 0, v: 0 };
    let maxX = 0;
    let moving = true;
    for (let i = 0; i < 120 && moving; i += 1) {
      moving = stepAnalyticalSpring(sSlide, 100, UPSTREAM_SPRINGS.slide, 1 / 60);
      if (sSlide.x > maxX) maxX = sSlide.x;
    }
    expect(moving).toBe(false);
    expect(sSlide).toEqual({ x: 100, v: 0 });
    expect(maxX).toBeGreaterThan(100);

    const sDrag = { x: 0, v: 0 };
    let dragMoving = true;
    for (let i = 0; i < 60 && dragMoving; i += 1) {
      dragMoving = stepAnalyticalSpring(sDrag, 100, UPSTREAM_SPRINGS.drag, 1 / 60);
    }
    expect(dragMoving).toBe(false);
    expect(sDrag).toEqual({ x: 100, v: 0 });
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
    let guard = 0;
    while (scheduler.isRunning() && guard < 80) {
      const timerEntry = activeTimers.entries().next().value;
      fakeNow += 32;
      timerEntry?.[1]();
      guard += 1;
    }

    expect(scheduler.isRunning()).toBe(false);
    expect(state.value).toBeCloseTo(target, 2);
    expect(sources.every((s) => s === 'fallback')).toBe(true);
    expect(activeRafs.size).toBe(0);
    expect(activeTimers.size).toBe(0);
  });

  it('computeProximityLensBoost 在无 WebGL2 降级态下平滑放大并提亮，远端与静息态归 1', () => {
    const center = computeProximityLensBoost(100, 100, 80, 1, 0.085, 0.12);
    expect(center.scale).toBeCloseTo(1.085, 3);
    expect(center.brightness).toBeCloseTo(1.12, 3);
    expect(computeProximityLensBoost(260, 100, 80, 1)).toEqual({
      scale: 1,
      brightness: 1,
      weight: 0,
    });
    expect(computeProximityLensBoost(100, 100, 80, 0)).toEqual({
      scale: 1,
      brightness: 1,
      weight: 0,
    });
  });

  it('computeDockRubberBandTransform 在正负越界时输出渐进阻尼位移、微拉长与对侧锚点，并由弹簧平稳回弹', () => {
    const pullLeft = computeDockRubberBandTransform(-80, 'horizontal', 'liquid');
    expect(pullLeft.translateX).toBeLessThan(0);
    expect(pullLeft.scaleX).toBeGreaterThan(1);
    expect(pullLeft.scaleX).toBeLessThanOrEqual(1.028);
    expect(pullLeft.scaleX * pullLeft.scaleY * pullLeft.scaleY).toBeCloseTo(1, 3);
    expect(pullLeft.origin).toBe('100% 50%');

    expect(computeDockRubberBandTransform(80, 'horizontal', 'frosted')).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(computeDockRubberBandTransform(80, 'horizontal', 'off')).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );

    let rubber = { value: -60, velocity: 0 };
    for (let i = 0; i < 65; i += 1) {
      rubber = stepSpring1D(rubber, 0, 1 / 60, LIQUID_TRACK_RUBBER_SPRING);
    }
    expect(rubber).toEqual({ value: 0, velocity: 0 });
  });

  it('LIQUID_LIFT_SPRING 与 LIQUID_JELLY_SPRING 在 700ms 内平顺收敛', () => {
    let lift = { value: 100, velocity: 0 };
    for (let i = 0; i < 60; i += 1) {
      lift = stepSpring1D(lift, 0, 1 / 60, LIQUID_LIFT_SPRING);
    }
    expect(lift).toEqual({ value: 0, velocity: 0 });

    const impulse = computeJellyImpactImpulse(1350, 0, 1 / 60, 'liquid', false, true);
    expect(impulse).toBeLessThan(-2.0);
    let state = { value: 0.16, velocity: impulse };
    let minVal = state.value;
    let settledMs = -1;
    for (let frame = 1; frame <= 84; frame += 1) {
      state = stepJellySpring1D(state, 0, 1 / 120, LIQUID_JELLY_SPRING);
      if (state.value < minVal) minVal = state.value;
      if (settledMs < 0 && isJellySpringSettled(state.value, 0, state.velocity)) {
        settledMs = (frame / 120) * 1000;
      }
    }
    expect(minVal).toBeGreaterThanOrEqual(JELLY_STRAIN_MIN);
    expect(settledMs).toBeGreaterThan(200);
    expect(settledMs).toBeLessThan(700);
    expect(state).toEqual({ value: 0, velocity: 0 });
  });

  it('computeRheologyDropletScale 保持桌面克制浮起（control <= 1.22x）、移动底栏抬升（dock ~1.34x）与自定义 caps', () => {
    // 1. 桌面水平 control：克制轻盈浮起（1.06x W / 1.16x H），彻底杜绝旧版巨型溢出白砖
    const ctrlHold = computeRheologyDropletScale(1, 0, 0, 'horizontal', 'liquid', 'control');
    expect(ctrlHold.scaleX).toBeCloseTo(1.06, 2);
    expect(ctrlHold.scaleY).toBeCloseTo(1.16, 2);
    expect(ctrlHold.scaleY).toBeLessThanOrEqual(1.22);

    // 2. 桌面纵向侧栏 control：1.06x W / 1.09x H
    const railHold = computeRheologyDropletScale(1, 0, 0, 'vertical', 'liquid', 'control');
    expect(railHold.scaleX).toBeCloseTo(1.06, 2);
    expect(railHold.scaleY).toBeCloseTo(1.09, 2);

    // 3. 移动底栏 dock：对齐 iOS 26 悬浮底栏透镜抬升（1.14x W / 1.34x H）
    const dockHold = computeRheologyDropletScale(1, 0, 0, 'horizontal', 'liquid', 'dock');
    expect(dockHold.scaleX).toBeCloseTo(1.14, 2);
    expect(dockHold.scaleY).toBeCloseTo(1.34, 2);

    // 4. smooth 动效风格克制浮起且零果冻过冲
    const smoothHold = computeRheologyDropletScale(
      1,
      900,
      0.12,
      'horizontal',
      'liquid',
      'control',
      false,
      undefined,
      true,
    );
    expect(smoothHold.scaleY).toBeLessThan(ctrlHold.scaleY);
    expect(smoothHold.jellyEnergy).toBe(0);

    // 5. 自定义 caps 上限严格生效（供阶段 2 MobileBottomDock 使用）
    const capped = computeRheologyDropletScale(
      1,
      1450,
      JELLY_STRAIN_MAX,
      'horizontal',
      'liquid',
      'dock',
      false,
      {
        maxLiftScaleX: 1.15,
        maxLiftScaleY: 1.25,
      },
    );
    expect(capped.scaleX).toBeLessThanOrEqual(1.15);
    expect(capped.scaleY).toBeLessThanOrEqual(1.25);

    // 6. frosted / off / reducedMotion 严格退化为 1:1 刚体
    for (const [mode, reduced] of [
      ['frosted', false],
      ['off', false],
      ['liquid', true],
    ] as const) {
      expect(
        computeRheologyDropletScale(1, 1450, 0.2, 'horizontal', mode, 'dock', reduced),
      ).toEqual({
        scaleX: 1,
        scaleY: 1,
        opticalEnergy: 0,
        jellyEnergy: 0,
      });
      expect(computeJellyTargetStrain(1450, 'horizontal', mode, 'dock', reduced)).toBe(0);
    }
  });
});
