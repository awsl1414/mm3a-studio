import { flushSync, mount, unmount } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import MobileBottomDock from '../../components/mobile/MobileBottomDock.svelte';
import {
  computeHandoffEnvelope,
  HANDOFF_CROSSFADE_END,
  resolveLensOpticalProfile,
} from '../liquid-glass';
import { MOBILE_DOCK_LENS_CAPS } from '../mobile/tab-bar-motion';
import type { MobileTabId } from '../platform-registry';
import {
  computeDockRubberBandTransform,
  computeJellyImpactImpulse,
  computeRheologyDropletScale,
  type createDualClockScheduler,
} from '../spring-physics';
import { glassStore, i18nStore } from '../stores';
import { motionStore } from '../stores/motion.svelte';
import {
  type DropletCanvasHandle,
  LiquidSegmentController,
} from '../ui-engines/liquid-segment-controller.svelte';
import { resolveRenderedLensBox } from '../ui-engines/segment-physics-stepper';

const DOCK_TABS: readonly MobileTabId[] = ['console', 'eq_community', 'device_hub', 'settings'];

function mockRect(x: number, y: number, w: number, h: number): DOMRect {
  return {
    x,
    y,
    left: x,
    top: y,
    right: x + w,
    bottom: y + h,
    width: w,
    height: h,
    toJSON: () => ({ x, y, w, h }),
  } as DOMRect;
}

function makeTouchPointerEvent(
  type: string,
  init: PointerEventInit & { pointerId: number; clientX: number; clientY: number },
): PointerEvent {
  return new PointerEvent(type, {
    pointerType: 'touch',
    isPrimary: true,
    button: 0,
    buttons: type === 'pointerup' || type === 'pointercancel' ? 0 : 1,
    bubbles: true,
    cancelable: true,
    ...init,
  });
}

function createAndroidDockControllerHarness(initialTab: MobileTabId = 'console') {
  const items = DOCK_TABS.map((id) => ({ id }));
  const stateBox = new SvelteMap<'value', MobileTabId>([['value', initialTab]]);
  const trackEl = document.createElement('div');
  const thumbEl = document.createElement('div');
  const buttonEls: HTMLButtonElement[] = [];

  trackEl.dataset.variant = 'dock';
  trackEl.dataset.glActive = '0';
  trackEl.dataset.glCovering = '0';
  trackEl.getBoundingClientRect = () => mockRect(16, 780, 380, 60);
  trackEl.appendChild(thumbEl);

  items.forEach((entry, idx) => {
    const btn = document.createElement('button');
    btn.dataset.segmentId = entry.id;
    const left = 20 + idx * 93;
    btn.getBoundingClientRect = () => mockRect(left, 784, 89, 52);
    trackEl.appendChild(btn);
    buttonEls.push(btn);
  });
  document.body.appendChild(trackEl);

  const prepareForInteraction = vi.fn(() => 'webgl2' as const);
  const renderFrame = vi.fn(() => 'webgl2' as const);
  const hideAndSettle = vi.fn();
  const invalidateScene = vi.fn();
  const droplet: DropletCanvasHandle = {
    prepareForInteraction,
    renderFrame,
    hideAndSettle,
    invalidateScene,
  };

  let stepCb: ((dt: number, source: 'raf' | 'fallback', elapsedMs: number) => boolean) | null =
    null;
  let running = false;
  let elapsedAccumMs = 0;

  const schedulerFactory: typeof createDualClockScheduler = (opts) => {
    stepCb = opts.onStep;
    return {
      start() {
        running = true;
        elapsedAccumMs = 0;
      },
      stop() {
        running = false;
        elapsedAccumMs = 0;
      },
      resetClockOrigin() {
        elapsedAccumMs = 0;
      },
      nudge() {},
      isRunning() {
        return running;
      },
    };
  };

  const onChange = vi.fn((next: MobileTabId) => {
    stateBox.set('value', next);
    ctrl.syncSelectionEffect();
  });

  const ctrl = new LiquidSegmentController<MobileTabId>({
    getItems: () => items,
    getValue: () => stateBox.get('value') ?? 'console',
    getOrientation: () => 'horizontal',
    getLayout: () => 'equal',
    getVariant: () => 'dock',
    getDraggable: () => true,
    getRefractContent: () => true,
    getDisabled: () => false,
    getTrackEl: () => trackEl,
    getThumbEl: () => thumbEl,
    getButtonEls: () => buttonEls,
    getDropletCanvas: () => droplet,
    getLensCaps: () => MOBILE_DOCK_LENS_CAPS,
    onChange,
    physics: {
      createDualClockScheduler: schedulerFactory,
      computeRheologyDropletScale,
      computeJellyImpactImpulse,
      computeDockRubberBandTransform,
    },
  });

  const unmountCtrl = ctrl.mount();
  ctrl.handleEngineChange('webgl2');

  return {
    ctrl,
    trackEl,
    thumbEl,
    buttonEls,
    onChange,
    droplet: { prepareForInteraction, renderFrame, hideAndSettle, invalidateScene },
    getValue: () => stateBox.get('value') ?? 'console',
    stepFrames: (count: number, dtSec = 1 / 60) => {
      for (let i = 0; i < count; i += 1) {
        if (!running || !stepCb) break;
        elapsedAccumMs += dtSec * 1000;
        const keep = stepCb(dtSec, 'raf', elapsedAccumMs);
        if (!keep) running = false;
      }
    },
    cleanup: () => {
      unmountCtrl();
      trackEl.remove();
    },
  };
}

describe('MobileBottomDock Android 真机触摸按住、擦洗切换与尾段交接回归', () => {
  let prevOs: string | undefined;

  beforeEach(() => {
    prevOs = document.documentElement.dataset.os;
    document.documentElement.dataset.os = 'android';
    glassStore.setMode('liquid');
    motionStore.setReducedMotionOverride(false);
    motionStore.setStyle('elastic-wrap');
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    if (prevOs === undefined) delete document.documentElement.dataset.os;
    else document.documentElement.dataset.os = prevOs;
    vi.restoreAllMocks();
  });

  it('真实挂载 MobileBottomDock：触摸防护 touch-action: none、拦截长按右键菜单且初始未覆盖底栏文字', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const onChange = vi.fn();
    const onLockedAttempt = vi.fn();

    try {
      const inst = mount(MobileBottomDock, {
        target: host,
        props: {
          activeTab: 'console',
          onChange,
          onLockedAttempt,
        },
      });
      flushSync();

      const capsule = host.querySelector<HTMLElement>('.mobile-bottom-dock-capsule');
      const dockTrack = host.querySelector<HTMLElement>('[data-variant="dock"]');
      expect(capsule).not.toBeNull();
      expect(dockTrack).not.toBeNull();

      // 初始状态未覆盖底栏文字，且具有正确的 dock 变体标识与 4 个真实导航按钮
      expect(dockTrack?.getAttribute('data-gl-covering')).toBe('0');
      expect(dockTrack?.getAttribute('data-variant')).toBe('dock');
      expect(host.querySelectorAll('button[data-segment-id]').length).toBeGreaterThanOrEqual(4);

      // 真实事件派发：在底栏胶囊及按钮上触发长按 contextmenu 必须被阻止默认菜单弹出
      const capsuleCtx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      capsule?.dispatchEvent(capsuleCtx);
      expect(capsuleCtx.defaultPrevented).toBe(true);

      const eqBtn = host.querySelector<HTMLButtonElement>('button[data-segment-id="eq_community"]');
      expect(eqBtn).not.toBeNull();
      const btnCtx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      eqBtn?.dispatchEvent(btnCtx);
      expect(btnCtx.defaultPrevented).toBe(true);

      // 正常点击可切换目标 Tab
      eqBtn?.click();
      flushSync();
      expect(onChange).toHaveBeenCalledWith('eq_community');

      void unmount(inst);
    } finally {
      host.remove();
    }
  });

  it('Android 触摸按住激活项并伴随 ±10px 纵向拇指抖动：立即浮起透镜、绝不触发滚动取消、松手精准提交目标 Tab', async () => {
    const h = createAndroidDockControllerHarness('console');
    await Promise.resolve();

    expect(h.ctrl.effectiveOpticalEngine).toBe('webgl2');
    expect(h.ctrl.measuredReady).toBe(true);

    // 1. 触摸按下当前激活项 console（centerX ≈ 64, centerY = 810）
    const down = makeTouchPointerEvent('pointerdown', { pointerId: 11, clientX: 64, clientY: 810 });
    Object.defineProperty(down, 'target', { value: h.buttonEls[0] });
    h.ctrl.handleTrackPointerDown(down);

    expect(h.ctrl.isPressed).toBe(true);
    expect(h.droplet.prepareForInteraction).toHaveBeenCalled();

    // 2. 原地按住 300ms（18 帧）：透镜完整抬升并持续保持 WebGL2 浮起态
    h.stepFrames(18);
    expect(h.ctrl.isPressed).toBe(true);
    expect(h.ctrl.glDropletAlpha).toBeGreaterThan(0.95);
    expect(h.trackEl.dataset.glCovering).toBe('1');

    // 3. 拇指自然上下抖动 ±10px（旧逻辑 CROSS_SCROLL_CANCEL_PX=8 会直接打死拖拽！）
    window.dispatchEvent(
      makeTouchPointerEvent('pointermove', { pointerId: 11, clientX: 65, clientY: 820 }),
    );
    window.dispatchEvent(
      makeTouchPointerEvent('pointermove', { pointerId: 11, clientX: 66, clientY: 800 }),
    );
    expect(h.ctrl.isPressed).toBe(true);
    expect(h.ctrl.isDragging).toBe(false);

    // 4. 继续带 ±10px 纵向抖动向右滑动至 device_hub（idx=2, centerX ≈ 250）
    window.dispatchEvent(
      makeTouchPointerEvent('pointermove', { pointerId: 11, clientX: 250, clientY: 798 }),
    );
    expect(h.ctrl.isDragging).toBe(true);
    expect(h.ctrl.previewId).toBe('device_hub');
    h.stepFrames(6);
    expect(h.ctrl.glDropletAlpha).toBeGreaterThan(0.95);

    // 5. 松手提交 device_hub，且后续合成 click 不得重复触发
    window.dispatchEvent(
      makeTouchPointerEvent('pointerup', { pointerId: 11, clientX: 250, clientY: 798 }),
    );
    h.ctrl.handleButtonClick('console');
    expect(h.onChange).toHaveBeenCalledTimes(1);
    expect(h.onChange).toHaveBeenCalledWith('device_hub');
    expect(h.getValue()).toBe('device_hub');

    // 6. 落位尾段 data-gl-covering 提前释放恢复目标 DOM 强调色，彻底静息后归零
    let sawHandoffTail = false;
    for (let i = 0; i < 80; i += 1) {
      h.stepFrames(1);
      if (h.ctrl.glDropletAlpha > 0.05 && h.ctrl.glDropletAlpha < 0.95) {
        expect(h.trackEl.dataset.glCovering).toBe('0');
        expect(h.ctrl.thumbDomOpacity).toBe(1);
        sawHandoffTail = true;
      }
    }
    expect(sawHandoffTail).toBe(true);
    expect(h.ctrl.glDropletAlpha).toBe(0);
    expect(h.trackEl.dataset.glCovering).toBe('0');

    h.cleanup();
  });

  it('Android 触摸按住非激活项立即抬升并飞往按压槽，继续擦洗至第三项松手单次提交（抗误触与多指干扰）', async () => {
    const h = createAndroidDockControllerHarness('console');
    await Promise.resolve();

    // 1. 当前在 console，手指直接按在非激活项 eq_community (idx=1, centerX ≈ 157)
    const down = makeTouchPointerEvent('pointerdown', {
      pointerId: 21,
      clientX: 157,
      clientY: 810,
    });
    Object.defineProperty(down, 'target', { value: h.buttonEls[1] });
    h.ctrl.handleTrackPointerDown(down);

    expect(h.ctrl.isPressed).toBe(true);
    expect(h.ctrl.previewId).toBe('eq_community');
    expect(h.ctrl.phys.targetX).toBeCloseTo(97, 1);

    // 2. 拇指轻微滚出底栏顶沿触发 pointerleave，同时边缘误触第二指 pointercancel -> 绝不打断主手势
    h.ctrl.handleTrackPointerLeave();
    h.ctrl.handleTrackPointerCancel(
      makeTouchPointerEvent('pointercancel', { pointerId: 99, clientX: 5, clientY: 810 }),
    );
    expect(h.ctrl.isPressed).toBe(true);

    h.stepFrames(8);
    expect(h.ctrl.glDropletAlpha).toBeGreaterThan(0.95);

    // 3. 从 eq_community 水平滑动到第三项 settings (idx=3, centerX ≈ 343)
    window.dispatchEvent(
      makeTouchPointerEvent('pointermove', { pointerId: 21, clientX: 343, clientY: 804 }),
    );
    expect(h.ctrl.isDragging).toBe(true);
    expect(h.ctrl.previewId).toBe('settings');

    // 4. 松手 + 浏览器派发残留 click：仅提交 settings 一次，零双触发
    window.dispatchEvent(
      makeTouchPointerEvent('pointerup', { pointerId: 21, clientX: 343, clientY: 804 }),
    );
    h.ctrl.handleButtonClick('eq_community');
    expect(h.onChange).toHaveBeenCalledTimes(1);
    expect(h.onChange).toHaveBeenCalledWith('settings');
    expect(h.getValue()).toBe('settings');

    h.stepFrames(90);
    expect(h.ctrl.isAnimating).toBe(false);
    expect(h.ctrl.glDropletAlpha).toBe(0);

    h.cleanup();
  });

  it('Android 轻点与无拖拽长按非激活项均平滑切换且不双触发，pointercancel 可干净回弹', async () => {
    const h = createAndroidDockControllerHarness('console');
    await Promise.resolve();

    // 1. 轻点非激活项 eq_community：pointerdown -> pointerup -> click 仅触发 1 次切换
    const tapDown = makeTouchPointerEvent('pointerdown', {
      pointerId: 31,
      clientX: 157,
      clientY: 810,
    });
    Object.defineProperty(tapDown, 'target', { value: h.buttonEls[1] });
    h.ctrl.handleTrackPointerDown(tapDown);
    h.stepFrames(3);
    window.dispatchEvent(
      makeTouchPointerEvent('pointerup', { pointerId: 31, clientX: 157, clientY: 810 }),
    );
    h.ctrl.handleButtonClick('eq_community');
    expect(h.onChange).toHaveBeenCalledTimes(1);
    expect(h.onChange).toHaveBeenLastCalledWith('eq_community');
    expect(h.ctrl.isAnimating).toBe(true);
    h.stepFrames(90);

    // 2. 长按非激活项 device_hub 600ms 后直接松手（无合成 click）：同样可靠提交切换
    const holdDown = makeTouchPointerEvent('pointerdown', {
      pointerId: 32,
      clientX: 250,
      clientY: 810,
    });
    Object.defineProperty(holdDown, 'target', { value: h.buttonEls[2] });
    h.ctrl.handleTrackPointerDown(holdDown);
    h.stepFrames(36);
    expect(h.ctrl.isPressed).toBe(true);
    expect(h.ctrl.previewId).toBe('device_hub');
    window.dispatchEvent(
      makeTouchPointerEvent('pointerup', { pointerId: 32, clientX: 250, clientY: 810 }),
    );
    expect(h.onChange).toHaveBeenCalledTimes(2);
    expect(h.onChange).toHaveBeenLastCalledWith('device_hub');
    h.stepFrames(90);

    // 3. 按住非激活项 settings 后触发 pointercancel：不提交且平滑回弹回 device_hub
    const cancelDown = makeTouchPointerEvent('pointerdown', {
      pointerId: 33,
      clientX: 343,
      clientY: 810,
    });
    Object.defineProperty(cancelDown, 'target', { value: h.buttonEls[3] });
    h.ctrl.handleTrackPointerDown(cancelDown);
    h.stepFrames(6);
    window.dispatchEvent(
      makeTouchPointerEvent('pointercancel', { pointerId: 33, clientX: 343, clientY: 810 }),
    );
    expect(h.onChange).toHaveBeenCalledTimes(2);
    expect(h.getValue()).toBe('device_hub');
    h.stepFrames(90);
    expect(h.ctrl.glDropletAlpha).toBe(0);

    h.cleanup();
  });

  it('MobileBottomDock 真实组件：非激活项按住越界过拉触发橡胶拉伸、拦截 contextmenu，松手回弹归零', () => {
    vi.useFakeTimers();
    const host = document.createElement('div');
    document.body.appendChild(host);
    const rectSpy = vi
      .spyOn(HTMLElement.prototype, 'getBoundingClientRect')
      .mockImplementation(function (this: HTMLElement) {
        if (this.dataset.liquidSegmentSlot === 'mobile-bottom-dock') {
          return mockRect(0, 0, 348, 52);
        }
        const segId = this.dataset.segmentId as MobileTabId | undefined;
        const idx = segId ? DOCK_TABS.indexOf(segId) : -1;
        if (idx >= 0) return mockRect(idx * 88, 0, 84, 52);
        return mockRect(0, 0, 0, 0);
      });

    let instance: Record<string, unknown> | null = null;
    try {
      const onChange = vi.fn();
      instance = mount(MobileBottomDock, {
        target: host,
        props: { activeTab: 'console', onChange, locked: false },
      });
      flushSync();

      const nav = host.querySelector<HTMLElement>('[data-testid="mobile-bottom-nav"]');
      const buttons = Array.from(
        nav?.querySelectorAll<HTMLButtonElement>('button[data-mobile-tab]') ?? [],
      );
      expect(nav).not.toBeNull();
      expect(buttons).toHaveLength(4);

      // contextmenu 被严格阻止，杜绝 Android 长按弹出原生菜单
      const ctxEvt = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      nav?.dispatchEvent(ctxEvt);
      expect(ctxEvt.defaultPrevented).toBe(true);

      // 按住非激活项 eq_community 并向右拖越过右边界（带 +10px 纵向抖动）
      buttons[1]?.dispatchEvent(
        makeTouchPointerEvent('pointerdown', { pointerId: 41, clientX: 130, clientY: 26 }),
      );
      vi.advanceTimersByTime(16);
      window.dispatchEvent(
        makeTouchPointerEvent('pointermove', { pointerId: 41, clientX: 430, clientY: 36 }),
      );
      vi.advanceTimersByTime(90);
      flushSync();

      expect(nav?.dataset.deformed).toBe('1');
      expect(nav?.style.transformOrigin).toBe('0% 50%');
      expect(buttons[3]?.dataset.preview).toBe('1');

      // 松手提交 settings 并完全收敛回零形变
      window.dispatchEvent(
        makeTouchPointerEvent('pointerup', { pointerId: 41, clientX: 430, clientY: 36 }),
      );
      vi.advanceTimersByTime(2200);
      flushSync();
      expect(onChange).toHaveBeenCalledTimes(1);
      expect(onChange).toHaveBeenCalledWith('settings');
      expect(nav?.dataset.deformed).toBe('0');
      expect(nav?.style.transform).toBe('');
    } finally {
      if (instance) void unmount(instance);
      rectSpy.mockRestore();
      host.remove();
      vi.useRealTimers();
    }
  });

  it('tabLens 尾段光学交接不变量：进入交叉淡出前边框/投影/色散/缩放全部归零，实现零跳变落位', () => {
    expect(HANDOFF_CROSSFADE_END).toBeGreaterThanOrEqual(0.24);

    // pressClear = 0.18（交叉窗口中段）：亮边、色散、阴影全部归零
    const tailLight = resolveLensOpticalProfile('dock', false, false, 0.18, 'balanced', 'tab');
    const tailDark = resolveLensOpticalProfile('dock', true, false, 0.18, 'balanced', 'tab');
    for (const p of [tailLight, tailDark]) {
      expect(p.rim).toBe(0);
      expect(p.dispersion).toBe(0);
      expect(p.shadow).toBe(0);
      expect(p.inner).toBe(0);
    }

    // pressClear = 1.0（按住/拖选态）：完整保留上游 Apple 光学折射与色散
    const openProfile = resolveLensOpticalProfile('dock', false, false, 1.0, 'balanced', 'tab');
    expect(openProfile.rim).toBeGreaterThan(0.4);
    expect(openProfile.dispersion).toBeGreaterThan(0.08);
    expect(openProfile.shadow).toBeGreaterThan(0.04);

    // 尾段交叉窗口内（liftRatio = 0.18）：透镜矩形与静息按钮胶囊 1:1 几何重合，零双胶囊错位
    const tailBox = resolveRenderedLensBox({
      x: 4,
      y: 4,
      w: 86,
      h: 52,
      scaleX: 1.09,
      scaleY: 1.15,
      liftRatio: 0.18,
      jellyEnergy: 0,
      trackW: 368,
      trackH: 60,
      caps: MOBILE_DOCK_LENS_CAPS,
      externalStretch: { sx: 1.06, sy: 0.96, tx: 4, ty: 0 },
    });
    expect(tailBox.centerX).toBeCloseTo(47, 3);
    expect(tailBox.centerY).toBeCloseTo(30, 3);
    expect(tailBox.halfW).toBeCloseTo(43, 3);
    expect(tailBox.halfH).toBeCloseTo(26, 3);
    expect(tailBox.scaleX).toBe(1);
    expect(tailBox.scaleY).toBe(1);

    const tailEnv = computeHandoffEnvelope(0.18, 0, true);
    expect(tailEnv.thumbOpacity).toBe(1);
    expect(tailEnv.gpuAlpha).toBeGreaterThan(0.4);
    expect(tailEnv.gpuAlpha).toBeLessThan(0.95);
  });
});
