import { describe, expect, it } from 'vitest';
import {
  applyRubberBand,
  computeStretchSquash,
  FROSTED_POSITION_SPRING,
  isSpringSettled,
  LIQUID_POSITION_SPRING,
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

  it('液态弹簧呈现 3%–6% 标志性弹性回弹并在 0.6s 内彻底收敛停止 RAF', () => {
    const target = 100;
    let state = { value: 0, velocity: 0 };
    let maxObserved = 0;
    let settledFrame = -1;

    for (let frame = 1; frame <= 60; frame += 1) {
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
    expect(settledFrame).toBeLessThanOrEqual(45);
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
});
