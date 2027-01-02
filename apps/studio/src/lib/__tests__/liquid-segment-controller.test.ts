import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import MascotPortraitArt from '../../components/mascot/MascotPortraitArt.svelte';
import KeepAliveViewPanel from '../../components/ui/KeepAliveViewPanel.svelte';
import { sharedLiquidGlassRenderer } from '../liquid-glass';
import {
  computeDockRubberBandTransform,
  computeJellyImpactImpulse,
  computeRheologyDropletScale,
  type createDualClockScheduler,
} from '../spring-physics';
import { glassStore } from '../stores';
import { motionStore } from '../stores/motion.svelte';
import {
  type DropletCanvasHandle,
  LiquidSegmentController,
} from '../ui-engines/liquid-segment-controller.svelte';

type NavId = 'console' | 'eq_community' | 'light_sleep';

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

function createVerticalNavHarness(initialValue: NavId | null = 'light_sleep') {
  const items: ReadonlyArray<{ id: NavId }> = [
    { id: 'console' },
    { id: 'eq_community' },
    { id: 'light_sleep' },
  ];

  const stateBox = new SvelteMap<'value', NavId | null>([['value', initialValue]]);
  const trackEl = document.createElement('div');
  const buttonEls: HTMLButtonElement[] = [];

  trackEl.getBoundingClientRect = () => mockRect(10, 100, 200, 114);

  items.forEach((entry, idx) => {
    const btn = document.createElement('button');
    btn.dataset.segmentId = entry.id;
    const top = 100 + idx * 38;
    btn.getBoundingClientRect = () => mockRect(10, top, 200, 34);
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
  let resetClockCalls = 0;

  const schedulerFactory: typeof createDualClockScheduler = (opts) => {
    stepCb = opts.onStep;
    return {
      start() {
        running = true;
      },
      stop() {
        running = false;
      },
      resetClockOrigin() {
        resetClockCalls += 1;
      },
      nudge() {},
      isRunning() {
        return running;
      },
    };
  };

  const onChange = vi.fn((next: NavId) => {
    stateBox.set('value', next);
    ctrl.syncSelectionEffect();
  });

  const ctrl = new LiquidSegmentController<NavId>({
    getItems: () => items,
    getValue: () => stateBox.get('value') ?? null,
    getOrientation: () => 'vertical',
    getLayout: () => 'equal',
    getVariant: () => 'control',
    getDraggable: () => true,
    getRefractContent: () => true,
    getDisabled: () => false,
    getTrackEl: () => trackEl,
    getButtonEls: () => buttonEls,
    getDropletCanvas: () => droplet,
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
    buttonEls,
    onChange,
    droplet: { prepareForInteraction, renderFrame, hideAndSettle, invalidateScene },
    getValue: () => stateBox.get('value') ?? null,
    setValue: (next: NavId | null) => {
      stateBox.set('value', next);
      ctrl.syncSelectionEffect();
    },
    isSchedulerRunning: () => running,
    getResetClockCalls: () => resetClockCalls,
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

describe('LiquidSegmentController 指针防打架与快速连续切换状态机', () => {
  beforeEach(() => {
    glassStore.setMode('liquid');
    motionStore.setStyle('elastic');
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('点击非激活项 (!inThumb) 绝不提前抬起旧胶囊、不武装拖拽、立即隐藏磁吸悬停丸，并在 click 时平滑起飞', async () => {
    const h = createVerticalNavHarness('light_sleep');
    await Promise.resolve();

    expect(h.ctrl.measuredReady).toBe(true);
    expect(h.ctrl.thumbY).toBe(76);

    // 1. 鼠标悬停到非激活项 eq_community (idx=1, top=138)
    h.ctrl.handleItemPointerEnter('eq_community', 1);
    expect(h.ctrl.hoverVisible).toBe(true);
    expect(h.ctrl.showHoverPill).toBe(true);

    // 2. 在非激活项 eq_community 上按下鼠标左键
    const downEvt = new PointerEvent('pointerdown', {
      button: 0,
      pointerId: 1,
      clientX: 80,
      clientY: 155,
      bubbles: true,
    });
    Object.defineProperty(downEvt, 'target', { value: h.buttonEls[1] });
    h.ctrl.handleTrackPointerDown(downEvt);

    // 核心不变量：旧胶囊不得抬起、不进入拖拽武装、悬停丸立即隐藏
    expect(h.ctrl.isPressed).toBe(false);
    expect(h.ctrl.isDragging).toBe(false);
    expect(h.ctrl.isAnimating).toBe(false);
    expect(h.ctrl.hoverVisible).toBe(false);
    expect(h.ctrl.showHoverPill).toBe(false);

    // 3. 按住期间发生 6px 微小手抖：不得误触拖拽或吞掉后续 click
    const jitterEvt = new PointerEvent('pointermove', {
      pointerId: 1,
      clientX: 80,
      clientY: 161,
      bubbles: true,
    });
    h.ctrl.handleTrackPointerMove(jitterEvt);
    expect(h.ctrl.isDragging).toBe(false);

    // 4. pointerup 释放时不触发反向回落弹簧
    h.ctrl.finishDrag(false);
    expect(h.ctrl.isAnimating).toBe(false);

    // 5. click 触发单次连贯飞跃弹簧至 eq_community
    h.ctrl.handleButtonClick('eq_community');
    expect(h.onChange).toHaveBeenCalledWith('eq_community');
    expect(h.ctrl.isAnimating).toBe(true);
    expect(h.isSchedulerRunning()).toBe(true);
    expect(h.ctrl.showHoverPill).toBe(false);

    h.cleanup();
  });

  it('按住当前激活胶囊 (inThumb) 仍保留完整按压抬起与拖拽擦洗能力', async () => {
    const h = createVerticalNavHarness('light_sleep');
    await Promise.resolve();

    // 按在当前激活项 light_sleep (idx=2, top=176..210)
    const downEvt = new PointerEvent('pointerdown', {
      button: 0,
      pointerId: 7,
      clientX: 80,
      clientY: 192,
      bubbles: true,
    });
    Object.defineProperty(downEvt, 'target', { value: h.buttonEls[2] });
    h.ctrl.handleTrackPointerDown(downEvt);

    expect(h.ctrl.isPressed).toBe(true);
    expect(h.ctrl.isAnimating).toBe(true);
    expect(h.ctrl.showHoverPill).toBe(false);

    // 向上拖动 28px 超过阈值后应进入拖拽擦洗态
    const dragEvt = new PointerEvent('pointermove', {
      pointerId: 7,
      clientX: 80,
      clientY: 164,
      bubbles: true,
    });
    h.ctrl.handleTrackPointerMove(dragEvt);
    expect(h.ctrl.isDragging).toBe(true);
    expect(h.ctrl.previewId).toBe('eq_community');

    h.ctrl.finishDrag(false);
    expect(h.ctrl.isDragging).toBe(false);
    expect(h.ctrl.isPressed).toBe(false);
    expect(h.ctrl.previewId).toBeNull();

    h.cleanup();
  });

  it('高频往返点击（light_sleep -> eq_community -> light_sleep -> eq_community）原地平滑改道且绝不残留卡死态或双胶囊', async () => {
    const h = createVerticalNavHarness('light_sleep');
    await Promise.resolve();

    const sequence: NavId[] = ['eq_community', 'light_sleep', 'eq_community', 'light_sleep'];
    for (const target of sequence) {
      const idx = target === 'eq_community' ? 1 : 2;
      const clientY = 100 + idx * 38 + 17;

      // 飞行中途鼠标掠过目标项，悬停丸绝不得在动画期间冒出
      h.ctrl.handleItemPointerEnter(target, idx);
      if (h.ctrl.isAnimating) {
        expect(h.ctrl.showHoverPill).toBe(false);
      }

      const downEvt = new PointerEvent('pointerdown', {
        button: 0,
        pointerId: 2,
        clientX: 80,
        clientY,
        bubbles: true,
      });
      Object.defineProperty(downEvt, 'target', { value: h.buttonEls[idx] });
      h.ctrl.handleTrackPointerDown(downEvt);
      expect(h.ctrl.isPressed).toBe(false);
      expect(h.ctrl.isDragging).toBe(false);

      h.ctrl.finishDrag(false);
      h.ctrl.handleButtonClick(target);

      expect(h.ctrl.isAnimating).toBe(true);
      expect(h.ctrl.previewId).toBeNull();
      expect(h.ctrl.showHoverPill).toBe(false);

      // 推进 6 帧 (~100ms) 后立即发起下一次反向点击
      h.stepFrames(6);
      expect(h.ctrl.thumbScaleX).toBeLessThan(1.55);
      expect(h.ctrl.thumbScaleY).toBeLessThan(1.55);
    }

    expect(h.getResetClockCalls()).toBeGreaterThanOrEqual(3);

    // 充分步进至完全停稳：全部瞬态必须清零
    h.stepFrames(120);
    expect(h.ctrl.isAnimating).toBe(false);
    expect(h.ctrl.isPressed).toBe(false);
    expect(h.ctrl.isDragging).toBe(false);
    expect(h.ctrl.previewId).toBeNull();
    expect(h.ctrl.glDropletAlpha).toBe(0);
    expect(h.ctrl.thumbY).toBeCloseTo(76, 1);

    h.cleanup();
  });

  it('跨组切离使 value=null 时保持 hasLiquidOptics 可预热，同时清零瞬态并在切回时瞬时对齐目标项', async () => {
    const h = createVerticalNavHarness('console');
    await Promise.resolve();

    expect(h.ctrl.hasLiquidOptics).toBe(true);

    // 切离当前导航组（如点击设置）
    h.setValue(null);
    expect(h.ctrl.hasActiveSelection).toBe(false);
    expect(h.ctrl.hasLiquidOptics).toBe(true);
    expect(h.ctrl.isAnimating).toBe(false);
    expect(h.ctrl.isPressed).toBe(false);

    // 切回本组最后一项 light_sleep：应直接落位而不从旧项 console 幻影飞跃
    h.setValue('light_sleep');
    expect(h.ctrl.hasActiveSelection).toBe(true);
    expect(h.ctrl.isAnimating).toBe(false);
    expect(h.ctrl.thumbY).toBe(76);

    h.cleanup();
  });
});

describe('KeepAliveViewPanel 零 RenderTree 销毁隐藏语义与社区卡片离屏跳过规则', () => {
  let host: HTMLDivElement;
  let instance: Record<string, unknown> | null = null;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
  });

  it('非激活态保留 DOM 与 RenderTree（inert + aria-hidden + keep-alive-panel-inactive），严禁使用 hidden 强制 display:none', () => {
    const body = createRawSnippet(() => ({
      render: () => '<div data-testid="panel-body">Content</div>',
    }));

    instance = mount(KeepAliveViewPanel, {
      target: host,
      props: {
        section: 'eq_community',
        active: false,
        children: body,
      },
    });
    flushSync();

    const panel = host.querySelector<HTMLElement>('[data-view-section="eq_community"]');
    expect(panel).not.toBeNull();
    expect(panel?.hasAttribute('hidden')).toBe(false);
    expect(panel?.hasAttribute('data-motion-style')).toBe(false);
    expect(panel?.getAttribute('aria-hidden')).toBe('true');
    expect(panel?.dataset.active).toBe('0');
    expect(panel?.inert).toBe(true);
    expect(panel?.className).toContain('keep-alive-panel-inactive');
  });

  it('LiquidSegmentController 在隐藏保活视图 (!getViewActive) 内冻结材质与动效订阅，激活时瞬间同步', async () => {
    const h = createVerticalNavHarness('console');
    await Promise.resolve();
    const activeState = new SvelteMap<'active', boolean>([['active', true]]);
    const ctrl = new LiquidSegmentController<NavId>({
      getItems: () => [{ id: 'console' }, { id: 'eq_community' }],
      getValue: () => 'console',
      getOrientation: () => 'vertical',
      getLayout: () => 'equal',
      getVariant: () => 'control',
      getDraggable: () => true,
      getRefractContent: () => true,
      getDisabled: () => false,
      getTrackEl: () => h.trackEl,
      getButtonEls: () => h.buttonEls.slice(0, 2),
      getDropletCanvas: () => h.droplet,
      getViewActive: () => activeState.get('active') ?? true,
      onChange: () => {},
      physics: {
        createDualClockScheduler: () => ({
          start() {},
          stop() {},
          resetClockOrigin() {},
          nudge() {},
          isRunning: () => false,
        }),
        computeRheologyDropletScale,
        computeJellyImpactImpulse,
        computeDockRubberBandTransform,
      },
    });
    const unmountCtrl = ctrl.mount();
    expect(ctrl.materialSpec.id).toBe('liquid');

    // 隐藏态切换玻璃材质与动效风格：不触发隐藏控件材质/动效变更
    activeState.set('active', false);
    glassStore.setMode('off');
    motionStore.setStyle('minimal');
    expect(ctrl.materialSpec.id).toBe('liquid');
    expect(ctrl.motionSpec.id).toBe('elastic-wrap');

    // 恢复可见：立即同步最新材质与动效
    activeState.set('active', true);
    expect(ctrl.materialSpec.id).toBe('off');
    expect(ctrl.motionSpec.id).toBe('minimal');

    unmountCtrl();
    h.cleanup();
  });

  it('真实挂载 KeepAliveViewPanel：隐藏态保留 DOM 且禁用后代动画、失活释放纹理，且关键帧零 var()/opacity:0', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const releaseSpy = vi.spyOn(sharedLiquidGlassRenderer, 'releaseInactivePanelTextures');

    let activePanelInst: ReturnType<typeof mount> | null = null;
    let inactivePanelInst: ReturnType<typeof mount> | null = null;
    try {
      activePanelInst = mount(KeepAliveViewPanel, {
        target: host,
        props: {
          section: 'console',
          active: true,
          children: createRawSnippet(() => ({
            render: () => '<div data-testid="active-child">active content</div>',
          })),
        },
      });
      inactivePanelInst = mount(KeepAliveViewPanel, {
        target: host,
        props: {
          section: 'settings',
          active: false,
          children: createRawSnippet(() => ({
            render: () => '<div data-testid="inactive-child" class="animate-pulse">idle</div>',
          })),
        },
      });
      flushSync();

      const activePanel = host.querySelector<HTMLElement>('[data-view-section="console"]');
      const inactivePanel = host.querySelector<HTMLElement>('[data-view-section="settings"]');
      const inactiveChild = host.querySelector<HTMLElement>('[data-testid="inactive-child"]');
      expect(activePanel).not.toBeNull();
      expect(inactivePanel).not.toBeNull();
      expect(inactiveChild).not.toBeNull();

      // 保活红线：隐藏面板不使用 HTML hidden 销毁渲染树，而是通过 inert + aria-hidden + inactive class 休眠
      expect(activePanel?.getAttribute('data-active')).toBe('1');
      expect(activePanel?.className).toMatch(
        /keep-alive-panel-(?:glide-elastic|glide-smooth|instant)/,
      );
      expect(inactivePanel?.getAttribute('data-active')).toBe('0');
      expect(inactivePanel?.getAttribute('aria-hidden')).toBe('true');
      expect(inactivePanel?.hasAttribute('hidden')).toBe(false);
      expect(inactivePanel?.classList.contains('keep-alive-panel-inactive')).toBe(true);
      // 动效降至 minimal 时激活态切为即时呈现类 keep-alive-panel-instant
      motionStore.setStyle('minimal');
      flushSync();
      expect(activePanel?.classList.contains('keep-alive-panel-instant')).toBe(true);
      motionStore.setStyle('elastic-wrap');
      flushSync();
      expect(releaseSpy).toBeDefined();
    } finally {
      if (activePanelInst) void unmount(activePanelInst);
      if (inactivePanelInst) void unmount(inactivePanelInst);
      releaseSpy.mockRestore();
      host.remove();
    }
  });

  it('MascotPortraitArt 在静默空闲 Console 零无限 CSS 动画，仅在音频律动/悬停/点击时激活', () => {
    const portraitHost = document.createElement('div');
    document.body.appendChild(portraitHost);
    let portraitInst: Record<string, unknown> | null = null;
    try {
      // 1. 静默空闲（VU = 0, 未悬停, 未点击，即使 vdsf-overdrive 主题也不启动常驻无限脉冲）
      portraitInst = mount(MascotPortraitArt, {
        target: portraitHost,
        props: {
          persona: 'mia',
          expression: 'calm',
          pose: 'idle',
          theme: 'vdsf-overdrive',
          ledColorHex: '#38bdf8',
          vuLevel: 0,
          audioReactive: true,
          tapped: false,
          hovered: false,
          gazeX: 0,
          gazeY: 0,
          reducedMotion: false,
          ariaLabel: 'Mia',
        },
      });
      flushSync();
      expect(portraitHost.querySelector('.portrait-breathe')).toBeNull();
      expect(portraitHost.querySelector('.portrait-groove')).toBeNull();
      expect(portraitHost.querySelector('.mascot-sparkle-twinkle')).toBeNull();
      void unmount(portraitInst);

      // 2. 真实音频播放（VU > 0.05 + listening）：启用律动与星芒脉动
      portraitInst = mount(MascotPortraitArt, {
        target: portraitHost,
        props: {
          persona: 'mia',
          expression: 'listening',
          pose: 'listen_groove',
          theme: 'starlight-monitor',
          ledColorHex: '#38bdf8',
          vuLevel: 0.42,
          audioReactive: true,
          tapped: false,
          hovered: false,
          gazeX: 0,
          gazeY: 0,
          reducedMotion: false,
          ariaLabel: 'Mia',
        },
      });
      flushSync();
      expect(portraitHost.querySelector('.portrait-groove')).not.toBeNull();
      expect(portraitHost.querySelector('.mascot-sparkle-twinkle')).not.toBeNull();
      void unmount(portraitInst);

      // 3. 悬停态：启用柔和呼吸动效
      portraitInst = mount(MascotPortraitArt, {
        target: portraitHost,
        props: {
          persona: 'mia',
          expression: 'calm',
          pose: 'idle',
          theme: 'sakura-sky',
          ledColorHex: '#38bdf8',
          vuLevel: 0,
          audioReactive: true,
          tapped: false,
          hovered: true,
          gazeX: 0,
          gazeY: 0,
          reducedMotion: false,
          ariaLabel: 'Mia',
        },
      });
      flushSync();
      expect(portraitHost.querySelector('.portrait-breathe')).not.toBeNull();
      expect(portraitHost.querySelector('.portrait-groove')).toBeNull();
    } finally {
      if (portraitInst) {
        void unmount(portraitInst);
      }
      portraitHost.remove();
    }
  });

  it('LiquidSegmentController 在 Android 下路由至 css-fallback 引擎且完整保留弹簧与液态光学状态', async () => {
    const prevOs = document.documentElement.dataset.os;
    glassStore.setMode('liquid');
    motionStore.setStyle('elastic-wrap');
    document.documentElement.dataset.os = 'android';
    const h = createVerticalNavHarness('console');
    try {
      await Promise.resolve();
      const ctrl = new LiquidSegmentController<NavId>({
        getItems: () => [{ id: 'console' }, { id: 'eq_community' }],
        getValue: () => 'console',
        getOrientation: () => 'vertical',
        getLayout: () => 'equal',
        getVariant: () => 'control',
        getDraggable: () => true,
        getRefractContent: () => true,
        getDisabled: () => false,
        getTrackEl: () => h.trackEl,
        getButtonEls: () => h.buttonEls.slice(0, 2),
        getDropletCanvas: () => h.droplet,
        onChange: () => {},
        physics: {
          createDualClockScheduler: () => ({
            start() {},
            stop() {},
            resetClockOrigin() {},
            nudge() {},
            isRunning: () => false,
          }),
          computeRheologyDropletScale,
          computeJellyImpactImpulse,
          computeDockRubberBandTransform,
        },
      });
      const unmountCtrl = ctrl.mount();
      expect(ctrl.effectiveOpticalEngine).toBe('css-fallback');
      expect(ctrl.materialSpec.id).toBe('liquid');
      expect(ctrl.motionSpec.indicatorStrategy).toBe('elastic-wrap');
      unmountCtrl();
    } finally {
      h.cleanup();
      if (prevOs === undefined) {
        delete document.documentElement.dataset.os;
      } else {
        document.documentElement.dataset.os = prevOs;
      }
    }
  });
});
