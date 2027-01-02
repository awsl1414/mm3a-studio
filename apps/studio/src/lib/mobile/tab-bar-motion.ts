/**
 * 移动端悬浮液态底栏物理引擎（`tab-bar-motion.ts`，SSOT）。
 *
 * 移植自 `bilalgursen/liquid-glass` 的 `glass-tab-bar-motion.ts`（MIT License，
 * `Copyright (c) 2026 Bilal Abdullah Gürşen`），原始运动定律源自 moerat's Liquid Glass：
 *
 *   MIT License
 *   Copyright (c) 2026 Bilal Abdullah Gürşen
 *   Copyright (c) 2026 Glass HQ
 *   Copyright (c) 2026 unzoid
 *   Copyright (c) 2026 ktiays (UiUi)
 *   Copyright (c) 2025-2026 ktiays (IPR)
 *   Copyright (c) 2024-Present ktiays (Respring)
 *
 *   Permission is hereby granted, free of charge, to any person obtaining a copy of this software
 *   and associated documentation files (the "Software"), to deal in the Software without
 *   restriction, including without limitation the rights to use, copy, modify, merge, publish,
 *   distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
 *   Software is furnished to do so, subject to the following conditions:
 *
 *   The above copyright notice and this permission notice shall be included in all copies or
 *   substantial portions of the Software.
 *
 *   THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
 *   BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
 *   NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
 *   DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 *   OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
 *
 * 所有解析阻尼弹簧统一复用 `spring-physics.ts` 的 `stepAnalyticalSpring`，严禁重复实现物理积分器。
 */

import type { ExternalLensStretch, LensMotionCaps } from '../liquid-glass';
import {
  type AnalyticalSpring,
  IDENTITY_TRACK_RUBBER_TRANSFORM,
  stepAnalyticalSpring,
  type TrackRubberTransform,
} from '../spring-physics';
import type { GlassSurfaceMode } from '../types';

/** 周期（秒）与阻尼比（1 = 临界阻尼无回弹）。 */
export interface TabBarSpringPeriod {
  readonly response: number;
  readonly damping: number;
}

export const TAB_BAR = {
  /** 落位、跟手拖拽与切换宽度弹簧。 */
  settle: { response: 0.4, damping: 0.85 } as TabBarSpringPeriod,
  follow: { response: 0.2, damping: 0.85 } as TabBarSpringPeriod,
  size: { response: 0.25, damping: 1 } as TabBarSpringPeriod,
  /** 浮起时透镜相对静息胶囊的克制扩展（px）与内容微放大系数（严控高度确保贴合底栏内界）。 */
  lift: 8,
  magnify: 0.12,
  /** 透镜浮起与清透淡出弹簧。 */
  rise: { response: 0.25, damping: 1 } as TabBarSpringPeriod,
  fade: { response: 0.4, damping: 1 } as TabBarSpringPeriod,
  /** 最短悬浮保持时长（秒），确保轻点也能呈现柔润液态浮升。 */
  hang: 0.22,
  /** 松手后透镜保持浮起直至距离目标中心小于此阈值（px）。 */
  near: 8,
  /** 越界过拉时整条底栏最大橡胶位移上限（px）。 */
  pull: 26,
} as const;

export interface TabSlot {
  /** Tab 中心相对底栏左缘的水平坐标（px）。 */
  readonly x: number;
  /** Tab 静息胶囊宽度（px）。 */
  readonly w: number;
  /** 是否禁用。 */
  readonly off?: boolean;
}

export interface TabBarSize {
  readonly w: number;
  readonly h: number;
  readonly slots: readonly TabSlot[];
}

export interface TabBarFrame {
  /** 整条底栏胶囊的橡胶位移、缩放与锚点。 */
  readonly bar: {
    readonly x: number;
    readonly y: number;
    readonly sx: number;
    readonly sy: number;
    readonly origin: string;
  };
  /** 透镜相对底栏坐标系的中心、宽度、浮起增量与速度流变缩放。 */
  readonly lens: {
    readonly x: number;
    readonly w: number;
    readonly grow: number;
    readonly sx: number;
    readonly sy: number;
    readonly drift: number;
  };
  /** 玻璃清透浮起进度 [0, 1]。 */
  readonly up: number;
  /** 透镜尺寸浮起进度 [0, 1]。 */
  readonly size: number;
  /** 是否仍处于非静息运动帧。 */
  readonly moving: boolean;
}

export interface TabBarMotion {
  readonly selected: number;
  readonly held: boolean;
  readonly over: number;
  layout: (next: TabBarSize) => void;
  rest: (index: number) => void;
  press: (point: { x: number; y: number }) => boolean;
  move: (point: { x: number; y: number }) => void;
  release: (choose: boolean) => number;
  select: (index: number) => void;
  step: (dt: number) => TabBarFrame;
}

function clamp(v: number, low = 0, high = 1): number {
  return Math.max(low, Math.min(high, v));
}

/** 根据底栏尺寸推导按压微膨比例与橡胶过拉阻力参数：长条更克制、高条更有份量。 */
function weigh(w: number, h: number) {
  const long = Math.max(w, h);
  const small = long < 120;
  const t = small ? 0 : clamp((Math.min(w, h) - 44) / 116);
  const s = small ? 0 : clamp((long - 44) / 116);
  return {
    scale: long > 0 ? 1 + (10 - 7 * t) / long : 1,
    threshold: small ? 1800 : 4200 + 12000 * t,
    hold: { response: 0.262 + 0.052 * s, damping: 0.625 },
    release: { response: 0.4 - 0.04 * s, damping: 0.375 + 0.225 * s },
  };
}

function makeSpring(x = 0): AnalyticalSpring {
  return { x, v: 0 };
}

/** `unit` 为弹簧 1 单位对应的屏幕像素；误差低于 0.01px 且近静止时精准归位。 */
function stepPeriod(
  s: AnalyticalSpring,
  target: number,
  period: TabBarSpringPeriod,
  dt: number,
  unit = 1,
): boolean {
  const moving = stepAnalyticalSpring(
    s,
    target,
    { omega: (2 * Math.PI) / period.response, zeta: period.damping },
    dt,
  );
  if (!moving || Math.abs(s.x - target) * unit >= 0.01 || Math.abs(s.v) * unit >= 0.2) {
    return moving;
  }
  s.x = target;
  s.v = 0;
  return false;
}

/** 超出 `[low, high]` 后通过双曲正切柔和收敛，防止高速甩动时形变突兀截断。 */
function softClamp(x: number, low: number, high: number): number {
  const edge = clamp(x, low, high);
  const tail = (high - low) / 3;
  return tail > 0 ? edge + tail * Math.tanh((0.55 * (x - edge)) / tail) : edge;
}

/** 速度驱动的液滴流变变形器：加速时水平拉长且纵向微收束，减速时柔润聚拢。 */
function createFlex() {
  const width = makeSpring(1);
  const height = makeSpring(1);
  const drift = makeSpring(0);
  let at: number | null = null;
  let speed = 0;
  let change = 0;
  let sampled = false;
  let since = 0;
  let to: { w: number; h: number; x: number; by: TabBarSpringPeriod } = {
    w: 1,
    h: 1,
    x: 0,
    by: { response: 0.444, damping: 0.56 },
  };

  const reset = () => {
    at = null;
    sampled = false;
    speed = 0;
    change = 0;
    since = 0;
    width.x = 1;
    height.x = 1;
    drift.x = 0;
    width.v = 0;
    height.v = 0;
    drift.v = 0;
    to = { w: 1, h: 1, x: 0, by: { response: 0.444, damping: 0.56 } };
  };

  return {
    width,
    height,
    drift,
    reset,
    step(dt: number, x: number, w: number, h: number): boolean {
      since += dt;
      const drawn = x + drift.x * width.x;
      if (at === null || since > 0.05 + 1e-9) {
        sampled = false;
        at = drawn;
        speed = 0;
        change = 0;
        since = 0;
      } else if (since >= 0.4 / 120) {
        const next = at + 0.3 * (drawn - at);
        const weight = sampled ? 0.3 : 1;
        const now = speed + weight * ((next - at) / since - speed);
        change += weight * ((Math.abs(now) - Math.abs(speed)) / since - change);
        speed = now;
        at = next;
        sampled = true;
        since = 0;
      }

      const a = stepPeriod(width, to.w, to.by, dt, Math.max(1, w));
      const b = stepPeriod(height, to.h, to.by, dt, Math.max(1, h));
      const c = stepPeriod(drift, to.x, to.by, dt);

      const t = clamp((Math.min(w, h) - 37) / 33);
      const room = 10 + 90 * t;
      const low = 0.9 - 0.15 * t;
      const high = 1.1 + 0.05 * t;
      const push = Math.abs(change) < 0.001 ? 0 : change / (2000 + 500 * t);
      const safeW = Math.max(1, w);
      const safeH = Math.max(1, h);
      const widest = Math.min(high, 1 + room / safeW);
      const thinnest = Math.max(low, 1 - room / safeH);
      const sx = softClamp(1 + push * (widest - 1), Math.max(low, 1 - room / safeW), widest);
      const sy = softClamp(1 + push * (thinnest - 1), thinnest, Math.min(high, 1 + room / safeH));
      to = {
        w: sx,
        h: sy,
        x: (((1 - sx) * safeW) / 2) * (speed < -0.001 ? -1 : 1),
        by: { response: 0.444 + 0.056 * t, damping: 0.56 + 0.34 * t },
      };
      return a || b || c || Math.abs(sx - width.x) > 1e-4 || Math.abs(sy - height.x) > 1e-4;
    },
  };
}

/** 创建上游同源悬浮底栏物理状态机（按压浮起、拖拽流变、越界整栏橡胶拉伸与松手回弹）。 */
export function createTabBarMotion(size: TabBarSize, selected: number): TabBarMotion {
  let at = size;
  let index = Math.max(0, Math.min(selected, Math.max(0, size.slots.length - 1)));
  const centre = (i: number) => at.slots[i]?.x ?? at.w / 2;

  const x = makeSpring(centre(index));
  const w = makeSpring(at.slots[index]?.w ?? at.h);
  let goal = x.x;
  let wide = w.x;
  let how: TabBarSpringPeriod = TAB_BAR.settle;

  const lift = makeSpring(0);
  const clear = makeSpring(0);
  let raised = false;
  let raisedFor = 0;
  let lowering = false;
  let arriving = false;
  const flex = createFlex();
  let bending = false;

  let weight = weigh(at.w, at.h);
  const grow = makeSpring(1);
  const pullX = makeSpring(0);
  const pullY = makeSpring(0);
  const strain = makeSpring(0);
  let to = { grow: 1, x: 0, y: 0, strain: 0 };
  let lastPullOrigin = '50% 50%';

  let hold: {
    index: number;
    from: { x: number; y: number };
    over: number;
    dragged: boolean;
  } | null = null;

  const tabAt = (px: number) => {
    const inside = (s?: TabSlot) => s !== undefined && px >= s.x - s.w / 2 && px < s.x + s.w / 2;
    return inside(at.slots[index]) ? index : at.slots.findIndex(inside);
  };

  const nearest = (px: number) =>
    at.slots.reduce(
      (best, s, i) => (Math.abs(s.x - px) < Math.abs(centre(best) - px) ? i : best),
      0,
    );

  const travel = (i: number, target: number, by: TabBarSpringPeriod) => {
    goal = target;
    wide = at.slots[i]?.w ?? wide;
    how = by;
  };

  const pullTo = (p: { x: number; y: number }) => {
    if (!hold) return;
    const { from } = hold;
    // 在底栏内部仅计入 1/4 行程提供微阻力感；一旦拖出底栏左右/上下边界，100% 转化为橡胶过拉拉伸
    const along = (now: number, start: number, length: number) => {
      const way = now - start;
      const inside = clamp(now, 0, length) - clamp(start, 0, length);
      const excess = Math.abs(way) - 0.75 * Math.abs(inside);
      const rawOvershoot = now < 0 ? -now : now > length ? now - length : 0;
      const ratio = (excess + rawOvershoot * 1.8) / weight.threshold;
      return Math.sign(way) * Math.min(TAB_BAR.pull / Math.max(1, length), Math.max(0, ratio));
    };
    const dx = along(p.x, from.x, Math.max(1, at.w));
    const dy = along(p.y, from.y, Math.max(1, at.h));
    if (p.x < 0) lastPullOrigin = '100% 50%';
    else if (p.x > at.w) lastPullOrigin = '0% 50%';
    else if (Math.abs(dx) < 1e-4) lastPullOrigin = '50% 50%';
    to = {
      grow: weight.scale,
      x: dx * at.w,
      y: dy * at.h * 0.45,
      strain: Math.abs(dx) - Math.abs(dy) * 0.5,
    };
  };

  return {
    get selected() {
      return index;
    },
    get held() {
      return hold !== null;
    },
    get over() {
      return hold ? hold.over : index;
    },
    layout(next: TabBarSize) {
      at = next;
      weight = weigh(at.w, at.h);
      if (index >= at.slots.length && at.slots.length > 0) {
        index = at.slots.length - 1;
      }
      if (!hold) travel(index, centre(index), TAB_BAR.settle);
    },
    rest(i: number) {
      index = Math.max(0, Math.min(i, Math.max(0, at.slots.length - 1)));
      hold = null;
      raised = false;
      lowering = false;
      arriving = false;
      bending = false;
      raisedFor = 0;
      to = { grow: 1, x: 0, y: 0, strain: 0 };
      lastPullOrigin = '50% 50%';
      travel(index, centre(index), TAB_BAR.settle);
      x.x = goal;
      w.x = wide;
      x.v = 0;
      w.v = 0;
      lift.x = 0;
      lift.v = 0;
      clear.x = 0;
      clear.v = 0;
      grow.x = 1;
      grow.v = 0;
      pullX.x = 0;
      pullX.v = 0;
      pullY.x = 0;
      pullY.v = 0;
      strain.x = 0;
      strain.v = 0;
      flex.reset();
    },
    press(p: { x: number; y: number }) {
      let i = tabAt(p.x);
      if (i < 0 && p.x >= 0 && p.x <= at.w && at.slots.length > 0) {
        i = nearest(p.x);
      }
      if (i < 0 || at.slots[i]?.off) return false;
      arriving = false;
      lowering = false;
      hold = { index: i, from: p, over: i, dragged: false };
      pullTo(p);
      travel(i, centre(i), TAB_BAR.settle);
      raised = true;
      raisedFor = 0;
      return true;
    },
    move(p: { x: number; y: number }) {
      if (!hold) return;
      const way = p.x - hold.from.x;
      const next = tabAt(p.x);
      hold.over = next >= 0 ? next : nearest(p.x);
      pullTo(p);
      if (way === 0 && !hold.dragged) return;
      hold.dragged = true;
      const half = (at.slots[hold.over]?.w ?? wide) / 2;
      travel(
        hold.over,
        clamp(centre(hold.index) + way, half, Math.max(half, at.w - half)),
        TAB_BAR.follow,
      );
    },
    release(choose: boolean) {
      if (!hold) return index;
      const { over } = hold;
      hold = null;
      to = { grow: 1, x: 0, y: 0, strain: 0 };
      if (choose && at.slots[over] && !at.slots[over].off) index = over;
      travel(index, centre(index), TAB_BAR.settle);
      arriving = Math.abs(x.x - goal) >= TAB_BAR.near;
      lowering = !arriving;
      return index;
    },
    select(i: number) {
      if (hold || i === index || i < 0 || i >= at.slots.length) return;
      index = i;
      travel(i, centre(i), TAB_BAR.settle);
    },
    step(dt: number): TabBarFrame {
      const a = stepPeriod(x, goal, how, dt);
      const b = stepPeriod(w, wide, TAB_BAR.size, dt);
      if (arriving && Math.abs(x.x - goal) < TAB_BAR.near) {
        arriving = false;
        lowering = true;
      }
      raisedFor += dt;
      if (lowering && raisedFor >= TAB_BAR.hang) {
        raised = false;
        lowering = false;
      }
      const c = stepPeriod(lift, raised ? 1 : 0, TAB_BAR.rise, dt, TAB_BAR.lift);
      const d = stepPeriod(clear, raised ? 1 : 0, raised ? TAB_BAR.rise : TAB_BAR.fade, dt, 2);
      const by = hold ? weight.hold : weight.release;
      const e = stepPeriod(grow, to.grow, by, dt, Math.max(1, at.w));
      const f = stepPeriod(pullX, to.x, by, dt);
      const g = stepPeriod(pullY, to.y, by, dt);
      const h = stepPeriod(strain, to.strain, by, dt, Math.max(1, at.w));
      const sx = Math.max(0.01, grow.x + strain.x);
      const sy = Math.max(0.01, grow.x - strain.x);

      if (raised || c || d || bending) {
        bending = flex.step(
          dt,
          at.w / 2 + pullX.x * sx + (x.x - at.w / 2) * sx,
          wide + (raised ? TAB_BAR.lift : 0),
          Math.max(16, at.h - 8) + (raised ? TAB_BAR.lift : 0),
        );
      } else {
        flex.reset();
      }

      // 仅在弹簧或过渡仍未收敛时维持 moving；手指静止按住且所有弹簧收敛后停止空转，待 move/release 再次唤醒。
      const moving = a || b || c || d || e || f || g || h || bending || arriving || lowering;
      if (!moving && hold === null) lastPullOrigin = '50% 50%';

      return {
        bar: {
          x: pullX.x * sx,
          y: pullY.x * sy,
          sx,
          sy,
          origin: Math.abs(pullX.x) > 0.05 ? lastPullOrigin : '50% 50%',
        },
        lens: {
          x: x.x + flex.drift.x * flex.width.x,
          w: (w.x + TAB_BAR.lift * lift.x) * flex.width.x,
          grow: TAB_BAR.lift * lift.x,
          sx: flex.width.x,
          sy: flex.height.x,
          drift: flex.drift.x * flex.width.x,
        },
        up: clamp(clear.x),
        size: clamp(lift.x),
        moving,
      };
    },
  };
}

/** 移动端悬浮底栏透镜边界约束 SSOT：克制浮升、严格轨道内界钳位、静息胶囊 1:1 衔接、启用上游 `tabLens`。 */
export const MOBILE_DOCK_LENS_CAPS: Readonly<LensMotionCaps> = {
  lensMode: 'tab',
  clampToTrackBounds: true,
  maxLiftScaleX: 1.09,
  maxLiftScaleY: 1.15,
  restSync: true,
};

export const IDENTITY_EXTERNAL_LENS_STRETCH: Readonly<ExternalLensStretch> = {
  sx: 1,
  sy: 1,
  tx: 0,
  ty: 0,
  overlayShiftX: 0,
  overlayShiftY: 0,
};

/**
 * 将 `TabBarFrame` 映射为 `LiquidGlassSegment.externalStretch`：
 * 仅在液态玻璃非精简模式下输出速度驱动水平拉长与微纵向收束，并同步整栏橡胶拉伸的视口偏移（零 DOM 回读）。
 */
export function resolveTabBarExternalStretch(
  frame: TabBarFrame | null,
  mode: GlassSurfaceMode,
  instantOrRestrained: boolean,
  deform?: TrackRubberTransform,
  barWidthPx = 0,
): ExternalLensStretch {
  if (!frame?.moving || mode !== 'liquid' || instantOrRestrained) {
    return IDENTITY_EXTERNAL_LENS_STRETCH;
  }
  const sx = Math.round(clamp(frame.lens.sx, 0.9, 1.16) * 10000) / 10000;
  const sy = Math.round(clamp(frame.lens.sy, 0.88, 1.06) * 10000) / 10000;
  const tx = Math.round(clamp(frame.lens.drift, -12, 12) * 100) / 100;

  let overlayShiftX = 0;
  let overlayShiftY = 0;
  if (deform) {
    const anchorX =
      deform.origin === '0% 50%' ? 0 : deform.origin === '100% 50%' ? barWidthPx : barWidthPx * 0.5;
    const scaleDeltaX = barWidthPx > 0 ? (frame.lens.x - anchorX) * (deform.scaleX - 1) : 0;
    overlayShiftX = Math.round((deform.translateX + scaleDeltaX) * 100) / 100;
    overlayShiftY = Math.round(deform.translateY * 100) / 100;
  }

  if (
    Math.abs(sx - 1) < 0.0005 &&
    Math.abs(sy - 1) < 0.0005 &&
    Math.abs(tx) < 0.05 &&
    Math.abs(overlayShiftX) < 0.05 &&
    Math.abs(overlayShiftY) < 0.05
  ) {
    return IDENTITY_EXTERNAL_LENS_STRETCH;
  }
  return { sx, sy, tx, ty: 0, overlayShiftX, overlayShiftY };
}

/**
 * 将 `TabBarFrame.bar` 映射为底栏外框的 GPU 橡胶形变（兼容 `TrackRubberTransform` 契约），
 * 位移与拉伸严格约束在移动端左右安全边距（16px）以内，杜绝过拉贴边裁切。
 */
export function resolveTabBarDockTransform(
  frame: TabBarFrame | null,
  mode: GlassSurfaceMode,
  instantMotion: boolean,
  locked = false,
): TrackRubberTransform {
  if (!frame || locked || instantMotion || mode !== 'liquid') {
    return { ...IDENTITY_TRACK_RUBBER_TRANSFORM };
  }
  const tx = Math.round(clamp(frame.bar.x * 0.36, -6, 6) * 100) / 100;
  const ty = Math.round(clamp(frame.bar.y * 0.36, -3, 3) * 100) / 100;
  const sx = Math.round(clamp(1 + (frame.bar.sx - 1) * 0.34, 0.985, 1.022) * 10000) / 10000;
  const sy = Math.round(clamp(1 + (frame.bar.sy - 1) * 0.34, 0.982, 1.015) * 10000) / 10000;
  if (
    Math.abs(tx) < 0.05 &&
    Math.abs(ty) < 0.05 &&
    Math.abs(sx - 1) < 0.0005 &&
    Math.abs(sy - 1) < 0.0005
  ) {
    return { ...IDENTITY_TRACK_RUBBER_TRANSFORM };
  }
  return {
    translateX: tx,
    translateY: ty,
    scaleX: sx,
    scaleY: sy,
    origin: frame.bar.origin,
  };
}
