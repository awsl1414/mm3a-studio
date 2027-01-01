import { describe, expect, it } from 'vitest';
import {
  createTabBarMotion,
  IDENTITY_EXTERNAL_LENS_STRETCH,
  MOBILE_DOCK_LENS_CAPS,
  resolveTabBarDockTransform,
  resolveTabBarExternalStretch,
  type TabBarSize,
} from '../mobile/tab-bar-motion';
import { computeRheologyDropletScale, IDENTITY_TRACK_RUBBER_TRANSFORM } from '../spring-physics';
import { resolveRenderedLensBox } from '../ui-engines/segment-physics-stepper';

const SAMPLE_BAR: TabBarSize = {
  w: 368,
  h: 60,
  slots: [
    { x: 48, w: 86 },
    { x: 138, w: 86 },
    { x: 228, w: 86 },
    { x: 318, w: 86 },
  ],
};

function stepSeconds(
  motion: ReturnType<typeof createTabBarMotion>,
  totalSec: number,
  dt = 1 / 120,
) {
  let frame = motion.step(dt);
  let elapsed = dt;
  while (elapsed < totalSec) {
    frame = motion.step(dt);
    elapsed += dt;
  }
  return frame;
}

describe('tab-bar-motion: 上游 MIT GlassTabBar 物理引擎、边界钳位与手势收敛', () => {
  it('按压起飞与高速水平拖拽呈现真实速度驱动水平拉长 + 纵向微收束（squash/stretch）', () => {
    const motion = createTabBarMotion(SAMPLE_BAR, 0);
    expect(motion.press({ x: 48, y: 30 })).toBe(true);
    expect(motion.held).toBe(true);

    // 模拟手指在 120ms 内由 Tab 0 快速滑至 Tab 3，观测速度驱动形变峰值
    let maxStretchX = 1;
    let minSquashY = 1;
    for (let i = 1; i <= 14; i += 1) {
      const px = 48 + ((318 - 48) * i) / 14;
      motion.move({ x: px, y: 30 });
      const f = motion.step(1 / 120);
      maxStretchX = Math.max(maxStretchX, f.lens.sx);
      minSquashY = Math.min(minSquashY, f.lens.sy);
    }

    expect(motion.over).toBe(3);
    expect(maxStretchX).toBeGreaterThan(1.015);
    expect(minSquashY).toBeLessThan(0.99);

    // 松手并等待弹簧收敛：完全归零至 Tab 3 静息态
    expect(motion.release(true)).toBe(3);
    const settled = stepSeconds(motion, 2.0);
    expect(settled.moving).toBe(false);
    expect(settled.up).toBe(0);
    expect(settled.size).toBe(0);
    expect(settled.lens.x).toBeCloseTo(318, 1);
    expect(settled.lens.sx).toBeCloseTo(1, 3);
    expect(settled.lens.sy).toBeCloseTo(1, 3);
  });

  it('越界左/右过拉触发整栏 Apple 橡胶拉伸与对侧锚点，松手后平稳回弹归零', () => {
    const motion = createTabBarMotion(SAMPLE_BAR, 0);
    motion.press({ x: 48, y: 30 });

    // 向左越界过拉 -> 锚定右端 100% 50%，向左位移且水平微拉长
    motion.move({ x: -110, y: 30 });
    const leftPull = stepSeconds(motion, 0.14);
    const leftDeform = resolveTabBarDockTransform(leftPull, 'liquid', false, false);
    expect(leftDeform.translateX).toBeLessThan(-1);
    expect(leftDeform.scaleX).toBeGreaterThan(1.005);
    expect(leftDeform.origin).toBe('100% 50%');

    // 向右越界过拉 -> 锚定左端 0% 50%，向右位移
    motion.move({ x: SAMPLE_BAR.w + 130, y: 30 });
    const rightPull = stepSeconds(motion, 0.22);
    const rightDeform = resolveTabBarDockTransform(rightPull, 'liquid', false, false);
    expect(rightDeform.translateX).toBeGreaterThan(1);
    expect(rightDeform.scaleX).toBeGreaterThan(1.005);
    expect(rightDeform.origin).toBe('0% 50%');

    // 松手取消（pointercancel）：返回原 Tab 0 且整栏变形严格归零
    expect(motion.release(false)).toBe(0);
    expect(motion.selected).toBe(0);
    const settled = stepSeconds(motion, 2.2);
    expect(settled.moving).toBe(false);
    expect(resolveTabBarDockTransform(settled, 'liquid', false, false)).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(resolveTabBarExternalStretch(settled, 'liquid', false)).toEqual(
      IDENTITY_EXTERNAL_LENS_STRETCH,
    );
  });

  it('MOBILE_DOCK_LENS_CAPS 严格钳位透镜在 60px 底栏轨道边界内，绝不溢出至系统手势条', () => {
    const trackW = 368;
    const trackH = 60;
    const btnW = 86;
    const btnH = 52;

    const rheology = computeRheologyDropletScale(
      1.0,
      900,
      0.16,
      'horizontal',
      'liquid',
      'dock',
      false,
      MOBILE_DOCK_LENS_CAPS,
    );

    // 1. 靠最左槽位 + 高速外部拉伸：仍严格受限于 [0, trackW] x [0, trackH]
    const leftEdgeBox = resolveRenderedLensBox({
      x: 4,
      y: 4,
      w: btnW,
      h: btnH,
      scaleX: rheology.scaleX,
      scaleY: rheology.scaleY,
      liftRatio: 1,
      jellyEnergy: rheology.jellyEnergy,
      trackW,
      trackH,
      caps: MOBILE_DOCK_LENS_CAPS,
      externalStretch: { sx: 1.12, sy: 0.94, tx: -6, ty: 0 },
    });
    expect(leftEdgeBox.centerY - leftEdgeBox.halfH).toBeGreaterThanOrEqual(0);
    expect(leftEdgeBox.centerY + leftEdgeBox.halfH).toBeLessThanOrEqual(trackH);
    expect(leftEdgeBox.centerX - leftEdgeBox.halfW).toBeGreaterThanOrEqual(0);
    expect(leftEdgeBox.centerX + leftEdgeBox.halfW).toBeLessThanOrEqual(trackW);
    expect(leftEdgeBox.scaleY).toBeLessThanOrEqual(trackH / btnH + 0.001);

    // 2. 静息态（liftRatio = 0）：透镜几何与静息按钮胶囊 1:1 完全重合且零 GPU 占用
    const restBox = resolveRenderedLensBox({
      x: 94,
      y: 4,
      w: btnW,
      h: btnH,
      scaleX: 1,
      scaleY: 1,
      liftRatio: 0,
      jellyEnergy: 0,
      trackW,
      trackH,
      caps: MOBILE_DOCK_LENS_CAPS,
      externalStretch: IDENTITY_EXTERNAL_LENS_STRETCH,
    });
    expect(restBox.centerX).toBe(94 + btnW * 0.5);
    expect(restBox.centerY).toBe(4 + btnH * 0.5);
    expect(restBox.halfW).toBe(btnW * 0.5);
    expect(restBox.halfH).toBe(btnH * 0.5);
    expect(restBox.envelope).toEqual({
      pressClear: 0,
      frost: 1,
      gpuAlpha: 0,
      thumbOpacity: 1,
    });
  });

  it('正交材质与动效约束：frosted / off / instant / locked 均严格归位刚体不形变', () => {
    const motion = createTabBarMotion(SAMPLE_BAR, 0);
    motion.press({ x: 48, y: 30 });
    motion.move({ x: -80, y: 30 });
    const activeFrame = stepSeconds(motion, 0.12);

    expect(resolveTabBarDockTransform(activeFrame, 'frosted', false, false)).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(resolveTabBarDockTransform(activeFrame, 'off', false, false)).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(resolveTabBarDockTransform(activeFrame, 'liquid', true, false)).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(resolveTabBarDockTransform(activeFrame, 'liquid', false, true)).toEqual(
      IDENTITY_TRACK_RUBBER_TRANSFORM,
    );
    expect(resolveTabBarExternalStretch(activeFrame, 'frosted', false)).toEqual(
      IDENTITY_EXTERNAL_LENS_STRETCH,
    );
    expect(resolveTabBarExternalStretch(activeFrame, 'off', false)).toEqual(
      IDENTITY_EXTERNAL_LENS_STRETCH,
    );
    expect(resolveTabBarExternalStretch(activeFrame, 'liquid', true)).toEqual(
      IDENTITY_EXTERNAL_LENS_STRETCH,
    );
  });
});
