import { flushSync, mount, unmount } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import StudioSwitch from '../../components/StudioSwitch.svelte';
import {
  computeDockRubberBandTransform,
  computeJellyImpactImpulse,
  computeRheologyDropletScale,
  type createDualClockScheduler,
  LIQUID_JELLY_SPRING,
} from '../spring-physics';
import { glassStore } from '../stores';
import { motionStore } from '../stores/motion.svelte';
import { LiquidCardController } from '../ui-engines/liquid-card-controller.svelte';
import {
  type DropletCanvasHandle,
  LiquidSegmentController,
} from '../ui-engines/liquid-segment-controller.svelte';

type OptionId = 'opt_a' | 'opt_b' | 'opt_c';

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

function createSegmentHarness(options?: {
  initialValue?: OptionId;
  acceptCommit?: (next: OptionId) => boolean;
  initialViewActive?: boolean;
}) {
  const items: ReadonlyArray<{ id: OptionId }> = [
    { id: 'opt_a' },
    { id: 'opt_b' },
    { id: 'opt_c' },
  ];
  const stateBox = new SvelteMap<'value' | 'viewActive', OptionId | boolean | null>([
    ['value', options?.initialValue ?? 'opt_a'],
    ['viewActive', options?.initialViewActive ?? true],
  ]);

  const trackEl = document.createElement('div');
  const thumbEl = document.createElement('div');
  const buttonEls: HTMLButtonElement[] = [];

  const trackRectSpy = vi.fn(() => mockRect(20, 40, 300, 44));
  trackEl.getBoundingClientRect = trackRectSpy;
  trackEl.appendChild(thumbEl);

  items.forEach((entry, idx) => {
    const btn = document.createElement('button');
    btn.dataset.segmentId = entry.id;
    btn.getBoundingClientRect = () => mockRect(20 + idx * 100, 40, 100, 44);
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

  const schedulerFactory: typeof createDualClockScheduler = (opts) => {
    stepCb = opts.onStep;
    return {
      start() {
        running = true;
      },
      stop() {
        running = false;
      },
      resetClockOrigin() {},
      nudge() {},
      isRunning() {
        return running;
      },
    };
  };

  const onChange = vi.fn((next: OptionId) => {
    const allow = options?.acceptCommit ? options.acceptCommit(next) : true;
    if (allow) {
      stateBox.set('value', next);
      ctrl.syncSelectionEffect();
    }
  });

  const ctrl = new LiquidSegmentController<OptionId>({
    getItems: () => items,
    getValue: () => (stateBox.get('value') as OptionId | null) ?? null,
    getOrientation: () => 'horizontal',
    getLayout: () => 'equal',
    getVariant: () => 'control',
    getDraggable: () => true,
    getRefractContent: () => true,
    getDisabled: () => false,
    getTrackEl: () => trackEl,
    getThumbEl: () => thumbEl,
    getButtonEls: () => buttonEls,
    getDropletCanvas: () => droplet,
    getViewActive: () => Boolean(stateBox.get('viewActive')),
    onChange,
    physics: {
      createDualClockScheduler: schedulerFactory,
      computeRheologyDropletScale,
      computeJellyImpactImpulse,
      computeDockRubberBandTransform,
    },
  });

  const unmountCtrl = ctrl.mount();

  return {
    ctrl,
    trackEl,
    thumbEl,
    buttonEls,
    trackRectSpy,
    onChange,
    droplet: { prepareForInteraction, renderFrame, hideAndSettle, invalidateScene },
    getValue: () => (stateBox.get('value') as OptionId | null) ?? null,
    setValueExternally: (next: OptionId | null) => {
      stateBox.set('value', next);
      ctrl.syncSelectionEffect();
    },
    setViewActive: (active: boolean) => {
      stateBox.set('viewActive', active);
      ctrl.syncSelectionEffect();
    },
    stepFrames: (count: number, dtSec = 1 / 60) => {
      for (let i = 0; i < count; i += 1) {
        if (!running || !stepCb) break;
        const keep = stepCb(dtSec, 'raf', (i + 1) * dtSec * 1000);
        if (!keep) running = false;
      }
    },
    cleanup: () => {
      unmountCtrl();
      trackEl.remove();
    },
  };
}

describe('分段与卡片控件状态机完备性与零重排/零分配不变量', () => {
  beforeEach(() => {
    glassStore.setMode('liquid');
    motionStore.setReducedMotionOverride(false);
    motionStore.setStyle('elastic-wrap');
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('父组件守卫拒绝拖拽提交时，下一微任务自动平滑回弹至当前权威选中项，绝不错位卡死', async () => {
    const h = createSegmentHarness({
      initialValue: 'opt_a',
      acceptCommit: () => false,
    });
    await Promise.resolve();

    expect(h.ctrl.measuredReady).toBe(true);
    expect(h.ctrl.thumbX).toBe(0);

    // 按住 opt_a 并向右拖至 opt_c 中心
    const downEvt = new PointerEvent('pointerdown', {
      button: 0,
      pointerId: 11,
      clientX: 70,
      clientY: 62,
      bubbles: true,
    });
    Object.defineProperty(downEvt, 'target', { value: h.buttonEls[0] });
    h.ctrl.handleTrackPointerDown(downEvt);

    h.ctrl.handleTrackPointerMove(
      new PointerEvent('pointermove', {
        pointerId: 11,
        clientX: 270,
        clientY: 62,
        bubbles: true,
      }),
    );
    expect(h.ctrl.isDragging).toBe(true);
    expect(h.ctrl.previewId).toBe('opt_c');
    h.stepFrames(8);

    // 松手提交：onChange 收到 opt_c 但父级拒绝，value 仍为 opt_a
    h.ctrl.finishDrag(false);
    expect(h.onChange).toHaveBeenCalledWith('opt_c');
    expect(h.getValue()).toBe('opt_a');

    // 下一微任务自动触发回弹校验
    await Promise.resolve();
    h.stepFrames(120);

    expect(h.ctrl.isAnimating).toBe(false);
    expect(h.ctrl.thumbX).toBeCloseTo(0, 1);
    expect(h.thumbEl.style.transform).toContain('translate3d(0.00px, 0.00px, 0)');

    h.cleanup();
  });

  it('window blur 与 document.hidden 立即重置分段控件、卡片选择器与 StudioSwitch 的按压/拖拽挂起态', async () => {
    // 1. LiquidSegmentController
    const seg = createSegmentHarness({ initialValue: 'opt_a' });
    await Promise.resolve();

    const downEvt = new PointerEvent('pointerdown', {
      button: 0,
      pointerId: 21,
      clientX: 70,
      clientY: 62,
      bubbles: true,
    });
    Object.defineProperty(downEvt, 'target', { value: seg.buttonEls[0] });
    seg.ctrl.handleTrackPointerDown(downEvt);
    seg.ctrl.handleTrackPointerMove(
      new PointerEvent('pointermove', {
        pointerId: 21,
        clientX: 165,
        clientY: 62,
        bubbles: true,
      }),
    );
    expect(seg.ctrl.isPressed).toBe(true);
    expect(seg.ctrl.isDragging).toBe(true);

    window.dispatchEvent(new Event('blur'));
    expect(seg.ctrl.isPressed).toBe(false);
    expect(seg.ctrl.isDragging).toBe(false);
    expect(seg.ctrl.previewId).toBeNull();
    expect(seg.ctrl.hoverVisible).toBe(false);

    // 再次按下后触发 document.hidden = true
    seg.ctrl.handleTrackPointerDown(downEvt);
    expect(seg.ctrl.isPressed).toBe(true);
    const hiddenGetter = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
    document.dispatchEvent(new Event('visibilitychange'));
    expect(seg.ctrl.isPressed).toBe(false);
    hiddenGetter.mockRestore();
    seg.cleanup();

    // 2. LiquidCardController
    const gridEl = document.createElement('div');
    const cardThumbEl = document.createElement('div');
    const cardBtnA = document.createElement('button');
    const cardBtnB = document.createElement('button');
    gridEl.getBoundingClientRect = () => mockRect(0, 0, 240, 100);
    const cardRectSpy = vi.fn(() => mockRect(0, 0, 110, 80));
    cardBtnA.getBoundingClientRect = cardRectSpy;
    cardBtnB.getBoundingClientRect = () => mockRect(130, 0, 110, 80);
    gridEl.append(cardThumbEl, cardBtnA, cardBtnB);
    document.body.appendChild(gridEl);

    const cardCtrl = new LiquidCardController({
      getItems: () => [{ id: 'a' }, { id: 'b' }],
      getValue: () => 'a',
      getDisabled: () => false,
      getGridEl: () => gridEl,
      getThumbEl: () => cardThumbEl,
      getCardEls: () => [cardBtnA, cardBtnB],
      jellySpring: LIQUID_JELLY_SPRING,
    });
    const unmountCard = cardCtrl.mount();
    await Promise.resolve();

    // 悬停 pointerenter 缓存矩形，后续 pointermove 零 getBoundingClientRect
    cardRectSpy.mockClear();
    const enterEvt = new PointerEvent('pointerenter', { clientX: 20, clientY: 20 });
    Object.defineProperty(enterEvt, 'currentTarget', { value: cardBtnA });
    cardCtrl.handleCardPointerEnter(enterEvt);
    expect(cardRectSpy).toHaveBeenCalledTimes(1);

    for (let i = 0; i < 10; i += 1) {
      const moveEvt = new PointerEvent('pointermove', { clientX: 20 + i * 5, clientY: 30 });
      Object.defineProperty(moveEvt, 'currentTarget', { value: cardBtnA });
      cardCtrl.handleCardPointerMove(moveEvt);
    }
    expect(cardRectSpy).toHaveBeenCalledTimes(1);

    cardCtrl.handleCardPressStart(false);
    expect(cardCtrl.isPressed).toBe(true);
    window.dispatchEvent(new Event('blur'));
    expect(cardCtrl.isPressed).toBe(false);
    unmountCard();
    gridEl.remove();

    // 3. StudioSwitch
    const switchHost = document.createElement('div');
    document.body.appendChild(switchHost);
    const onChange = vi.fn();
    const swInstance = mount(StudioSwitch, {
      target: switchHost,
      props: { checked: false, label: 'Test Switch', onChange },
    });
    flushSync();

    const rootBtn = switchHost.querySelector<HTMLButtonElement>('.studio-switch-root');
    const knobEl = switchHost.querySelector<HTMLElement>('.studio-switch-knob');
    expect(rootBtn).not.toBeNull();
    expect(knobEl).not.toBeNull();
    expect(knobEl?.getAttribute('data-state')).toBe('unchecked');

    rootBtn?.dispatchEvent(new PointerEvent('pointerdown', { button: 0, bubbles: true }));
    flushSync();
    expect(rootBtn?.dataset.elongate).toBe('1');

    window.dispatchEvent(new Event('blur'));
    flushSync();
    expect(rootBtn?.dataset.elongate).toBe('0');

    // 点击真实切换开关回调
    rootBtn?.click();
    flushSync();
    expect(onChange).toHaveBeenCalledWith(true);

    void unmount(swInstance);

    // 禁用态开关拦截点击且不触发按压延展
    const disabledChange = vi.fn();
    const disabledInst = mount(StudioSwitch, {
      target: switchHost,
      props: { checked: false, disabled: true, label: 'Disabled Switch', onChange: disabledChange },
    });
    flushSync();
    const disabledBtn = switchHost.querySelector<HTMLButtonElement>('.studio-switch-root');
    disabledBtn?.dispatchEvent(new PointerEvent('pointerdown', { button: 0, bubbles: true }));
    disabledBtn?.click();
    flushSync();
    expect(disabledChange).not.toHaveBeenCalled();

    void unmount(disabledInst);
    switchHost.remove();
  });

  it('拖拽期间若外部真值改变，松手回到原项时不覆盖外部真值且平滑对齐新真值，取消拖拽同样对齐新真值', async () => {
    const h = createSegmentHarness({ initialValue: 'opt_a' });
    await Promise.resolve();

    const downEvt = new PointerEvent('pointerdown', {
      button: 0,
      pointerId: 33,
      clientX: 70,
      clientY: 62,
      bubbles: true,
    });
    Object.defineProperty(downEvt, 'target', { value: h.buttonEls[0] });
    h.ctrl.handleTrackPointerDown(downEvt);
    // 先拖离 opt_a 启动拖拽
    h.ctrl.handleTrackPointerMove(
      new PointerEvent('pointermove', {
        pointerId: 33,
        clientX: 140,
        clientY: 62,
        bubbles: true,
      }),
    );
    expect(h.ctrl.isDragging).toBe(true);

    // 拖拽期间外部把真值改为 opt_c
    h.setValueExternally('opt_c');

    // 用户把胶囊拉回原起始项 opt_a 附近再松手：不得用旧 opt_a 覆写外部 opt_c
    h.ctrl.handleTrackPointerMove(
      new PointerEvent('pointermove', {
        pointerId: 33,
        clientX: 72,
        clientY: 62,
        bubbles: true,
      }),
    );
    h.stepFrames(8);
    h.ctrl.finishDrag(false);

    expect(h.onChange).not.toHaveBeenCalled();
    expect(h.getValue()).toBe('opt_c');
    h.stepFrames(120);
    expect(h.ctrl.thumbX).toBeCloseTo(200, 1);

    // 再次从 opt_c 开始拖拽，外部改为 opt_b，然后触发取消拖拽 -> 对齐 opt_b
    const downEvt2 = new PointerEvent('pointerdown', {
      button: 0,
      pointerId: 34,
      clientX: 270,
      clientY: 62,
      bubbles: true,
    });
    Object.defineProperty(downEvt2, 'target', { value: h.buttonEls[2] });
    h.ctrl.handleTrackPointerDown(downEvt2);
    h.ctrl.handleTrackPointerMove(
      new PointerEvent('pointermove', {
        pointerId: 34,
        clientX: 180,
        clientY: 62,
        bubbles: true,
      }),
    );
    h.setValueExternally('opt_b');
    h.ctrl.finishDrag(true);
    h.stepFrames(120);
    expect(h.ctrl.thumbX).toBeCloseTo(100, 1);

    h.cleanup();
  });

  it('WebGL2 飞行期 renderedItems 零数组重分配、拖拽 pointermove 零布局读取、隐藏保活视图零同步测量', async () => {
    const h = createSegmentHarness({ initialValue: 'opt_a' });
    await Promise.resolve();
    h.ctrl.handleEngineChange('webgl2');
    expect(h.ctrl.effectiveOpticalEngine).toBe('webgl2');

    const initialItemsRef = h.ctrl.renderedItems;
    const baseW = h.ctrl.thumbBaseW;
    const baseH = h.ctrl.thumbBaseH;

    // 触发跨两项飞行：opt_a -> opt_c
    h.setValueExternally('opt_c');
    const postSwitchRef = h.ctrl.renderedItems;
    expect(postSwitchRef).not.toBe(initialItemsRef);

    // 连续 30 帧弹簧步进期间：renderedItems 引用恒定（0 数组分配），稳定布局尺寸不变，transform 持续推进
    const transforms = new Set<string>();
    for (let f = 0; f < 30; f += 1) {
      h.stepFrames(1);
      expect(h.ctrl.renderedItems).toBe(postSwitchRef);
      expect(h.ctrl.thumbBaseW).toBe(baseW);
      expect(h.ctrl.thumbBaseH).toBe(baseH);
      transforms.add(h.thumbEl.style.transform);
    }
    expect(transforms.size).toBeGreaterThan(5);

    // 停稳至 opt_c 后开始拖拽：pointermove 期间 0 次新增 trackEl.getBoundingClientRect()
    h.stepFrames(100);
    const downEvt = new PointerEvent('pointerdown', {
      button: 0,
      pointerId: 51,
      clientX: 270,
      clientY: 62,
      bubbles: true,
    });
    Object.defineProperty(downEvt, 'target', { value: h.buttonEls[2] });
    h.ctrl.handleTrackPointerDown(downEvt);
    const rectCallsAfterDown = h.trackRectSpy.mock.calls.length;

    for (let i = 1; i <= 15; i += 1) {
      h.ctrl.handleTrackPointerMove(
        new PointerEvent('pointermove', {
          pointerId: 51,
          clientX: 270 - i * 8,
          clientY: 62,
          bubbles: true,
        }),
      );
    }
    expect(h.trackRectSpy.mock.calls.length).toBe(rectCallsAfterDown);
    h.ctrl.finishDrag(true);
    h.stepFrames(100);

    // 隐藏保活视图时，外部切换选项绝不触发测量或启动动画；切回可见后一次性对齐
    h.setViewActive(false);
    h.trackRectSpy.mockClear();
    h.setValueExternally('opt_a');
    await Promise.resolve();
    expect(h.trackRectSpy).not.toHaveBeenCalled();
    expect(h.ctrl.isAnimating).toBe(false);

    h.setViewActive(true);
    await Promise.resolve();
    expect(h.trackRectSpy).toHaveBeenCalledTimes(1);
    expect(h.ctrl.thumbX).toBe(0);

    h.cleanup();
  });
});
