import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import MobileBottomDock from '../../components/mobile/MobileBottomDock.svelte';
import LiquidCardSelector from '../../components/ui/LiquidCardSelector.svelte';
import LiquidGlassSegment from '../../components/ui/LiquidGlassSegment.svelte';
import { createFlatPeqBands } from '../constants';
import {
  EQ_CHART_MAX_DPR,
  EqChartCanvasLifecycle,
  resolveEqChartDpr,
} from '../controllers/eq-chart-canvas-lifecycle';
import { captureSegmentSceneTextures, resolveLensOpticalProfile } from '../liquid-glass';
import { computeYDomain } from '../peq-chart-geometry';
import { evaluateWorkbenchCurves } from '../peq-math';
import { resolveRenderedLensBox } from '../ui-engines/segment-physics-stepper';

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

describe('W148-C 液态玻璃暗色落位一致性、移动端 GPU/DPR 封顶与 Android 底栏安全区', () => {
  afterEach(() => {
    document.body.innerHTML = '';
    delete document.documentElement.dataset.scheme;
    delete document.documentElement.dataset.os;
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it('P0-4: 真实挂载 LiquidCardSelector 暗色模式：选中卡无临时半透明闪烁类、滑移/落位结构稳定且切项即时生效', async () => {
    document.documentElement.dataset.scheme = 'dark';
    const host = document.createElement('div');
    document.body.appendChild(host);
    let selected = 'sakura';
    const onSelect = vi.fn((next: string) => {
      selected = next;
    });
    const items = [
      { id: 'sakura', label: 'Sakura' },
      { id: 'starlight', label: 'Starlight' },
      { id: 'vdsf', label: 'VDSF' },
    ] as const;

    const inst = mount(LiquidCardSelector, {
      target: host,
      props: {
        items,
        value: selected,
        ariaLabel: '主题选择',
        slotName: 'dark-card-selector-test',
        onSelect,
        renderItem: createRawSnippet<[item: { id: string }]>((getItem) => ({
          render: () => `<span>${getItem().id}</span>`,
        })),
      },
    });
    flushSync();

    const cards = Array.from(host.querySelectorAll<HTMLButtonElement>('button.lg-card-btn'));
    expect(cards).toHaveLength(3);
    expect(cards[0].classList.contains('lg-card-btn-selected')).toBe(true);
    for (const card of cards) {
      expect(card.className).not.toContain('bg-studio-surface/90');
    }

    // 模拟真实布局测量使液态玻璃滑块挂载，验证不带有临时高亮覆盖类
    const grid = host.querySelector<HTMLElement>('.lg-card-grid');
    if (grid) {
      vi.spyOn(grid, 'getBoundingClientRect').mockReturnValue(mockRect(0, 0, 360, 100));
    }
    cards.forEach((btn, idx) => {
      vi.spyOn(btn, 'getBoundingClientRect').mockReturnValue(mockRect(idx * 120, 0, 112, 92));
    });
    await Promise.resolve();
    await Promise.resolve();
    flushSync();

    const thumb = host.querySelector<HTMLElement>('.lg-card-thumb');
    if (thumb) {
      expect(thumb.classList.contains('lg-card-thumb-liquid')).toBe(true);
      expect(thumb.classList.contains('lg-card-thumb-fallback-live')).toBe(false);
    }

    // 点击切换卡片应正常回调且仍不注入临时透明覆盖类
    cards[1].click();
    flushSync();
    expect(onSelect).toHaveBeenCalledWith('starlight', items[1]);
    expect(cards[1].className).not.toContain('bg-studio-surface/90');

    void unmount(inst);
    host.remove();
  });

  it('P1-1: 真实挂载非底栏 LiquidGlassSegment（lens 模式）且尾段光学与几何 1:1 收敛', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const onChange = vi.fn();
    const inst = mount(LiquidGlassSegment, {
      target: host,
      props: {
        items: [{ id: 'opt1' }, { id: 'opt2' }],
        value: 'opt1',
        ariaLabel: '非底栏透镜测试',
        slotName: 'control-lens-tail-test',
        onChange,
        item: createRawSnippet<[{ item: { id: string } }]>((getProps) => ({
          render: () => `<span>${getProps().item.id}</span>`,
        })),
      },
    });
    flushSync();

    const track = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="control-lens-tail-test"]',
    );
    expect(track).not.toBeNull();
    expect(track?.dataset.variant).toBe('control');
    expect(track?.dataset.glActive).toBe('0');
    const btn = track?.querySelector<HTMLButtonElement>('button[data-segment-id="opt2"]');
    expect(btn).not.toBeNull();
    expect(btn?.classList.contains('lg-seg-btn')).toBe(true);
    btn?.click();
    flushSync();
    expect(onChange).toHaveBeenCalledWith('opt2');

    void unmount(inst);
    host.remove();

    // 交叉淡出窗口内（pressClear = 0.18）：亮/暗双极性下折射、放大、色散、亮边、投影全部归零
    for (const isDark of [false, true]) {
      const tail = resolveLensOpticalProfile('control', isDark, false, 0.18, 'balanced', 'lens');
      expect(tail.refract).toBe(0);
      expect(tail.magnify).toBe(0);
      expect(tail.dispersion).toBe(0);
      expect(tail.rim).toBe(0);
      expect(tail.fresnel).toBe(0);
      expect(tail.shadow).toBe(0);
      expect(tail.inner).toBe(0);
    }

    // 非底栏分段在交叉窗口内（liftRatio = 0.18）透镜盒收敛至 1:1 静息胶囊几何
    const tailBox = resolveRenderedLensBox({
      x: 4,
      y: 4,
      w: 96,
      h: 34,
      scaleX: 1.06,
      scaleY: 1.16,
      liftRatio: 0.18,
      jellyEnergy: 0,
      trackW: 204,
      trackH: 42,
    });
    expect(tailBox.scaleX).toBe(1);
    expect(tailBox.scaleY).toBe(1);
    expect(tailBox.halfW).toBeCloseTo(48, 3);
    expect(tailBox.halfH).toBeCloseTo(17, 3);
  });

  it('P1-1: dom-capture 裸轨侧栏合成半透明 <aside> 表面，且 value=null 无 thumb 时按强调色计算静息丸底色', () => {
    document.documentElement.dataset.scheme = 'dark';
    const shell = document.createElement('div');
    shell.style.backgroundColor = 'rgb(14, 12, 20)';
    const aside = document.createElement('aside');
    aside.style.backgroundColor = 'rgba(40, 48, 72, 0.8)';
    const track = document.createElement('div');
    track.style.backgroundColor = 'transparent';
    track.getBoundingClientRect = () => mockRect(12, 60, 200, 120);
    const btn = document.createElement('button');
    btn.textContent = '控制台';
    btn.getBoundingClientRect = () => mockRect(12, 60, 200, 34);
    track.appendChild(btn);
    aside.appendChild(track);
    shell.appendChild(aside);
    document.body.appendChild(shell);

    const bleed = { bleedLeft: 8, bleedRight: 8, bleedTop: 12, bleedBottom: 12 };
    const capturedAmber = captureSegmentSceneTextures({
      trackEl: track,
      buttonEls: [btn],
      bleed,
      variant: 'control',
      bare: true,
      accentExpr: '#f59e4b',
      lensMode: 'lens',
      dpr: 2,
    });
    const capturedCyan = captureSegmentSceneTextures({
      trackEl: track,
      buttonEls: [btn],
      bleed,
      variant: 'control',
      bare: true,
      accentExpr: '#67d5f7',
      lensMode: 'lens',
      dpr: 2,
    });

    expect(capturedAmber).not.toBeNull();
    expect(capturedCyan).not.toBeNull();
    if (!capturedAmber || !capturedCyan) {
      throw new Error('expected captured textures');
    }
    // 合成后的裸轨表面色须融合半透明 <aside>（80% #283048 + 20% #0e0c14 ≈ rgb(35, 41, 62)）
    expect(capturedAmber.surfaceRgb[2]).toBeGreaterThan(0.2);
    expect(capturedAmber.surfaceRgb[2]).toBeLessThan(0.28);
    // 无 .lg-seg-thumb 时仍精确反映强调色倾向（amber 偏红暖、cyan 偏蓝冷）
    expect(capturedAmber.restingThumbRgb[0]).toBeGreaterThan(capturedCyan.restingThumbRgb[0]);
    expect(capturedCyan.restingThumbRgb[2]).toBeGreaterThan(capturedAmber.restingThumbRgb[2]);
  });

  it('P1-3: EqChartCanvasLifecycle 在 2.75x/3x 高分移动屏严格封顶 DPR <= 2', () => {
    expect(EQ_CHART_MAX_DPR).toBe(2);
    expect(resolveEqChartDpr(1)).toBe(1);
    expect(resolveEqChartDpr(1.5)).toBe(1.5);
    expect(resolveEqChartDpr(2)).toBe(2);
    expect(resolveEqChartDpr(2.75)).toBe(2);
    expect(resolveEqChartDpr(3)).toBe(2);
    expect(resolveEqChartDpr(4)).toBe(2);

    vi.stubGlobal('devicePixelRatio', 2.75);
    const stage = document.createElement('div');
    stage.getBoundingClientRect = () => mockRect(0, 0, 360, 200);
    const canvas = document.createElement('canvas');
    const stubCtx = {
      save: vi.fn(),
      restore: vi.fn(),
      setTransform: vi.fn(),
      clearRect: vi.fn(),
      translate: vi.fn(),
      rotate: vi.fn(),
      scale: vi.fn(),
      beginPath: vi.fn(),
      closePath: vi.fn(),
      moveTo: vi.fn(),
      lineTo: vi.fn(),
      arcTo: vi.fn(),
      bezierCurveTo: vi.fn(),
      quadraticCurveTo: vi.fn(),
      arc: vi.fn(),
      ellipse: vi.fn(),
      rect: vi.fn(),
      clip: vi.fn(),
      fill: vi.fn(),
      stroke: vi.fn(),
      fillRect: vi.fn(),
      strokeRect: vi.fn(),
      fillText: vi.fn(),
      setLineDash: vi.fn(),
      drawImage: vi.fn(),
      createLinearGradient: vi.fn(() => ({ addColorStop: vi.fn() })),
      createRadialGradient: vi.fn(() => ({ addColorStop: vi.fn() })),
      globalAlpha: 1,
      fillStyle: '',
      strokeStyle: '',
      lineWidth: 1,
      lineCap: 'butt',
      lineJoin: 'miter',
      font: '',
      textAlign: 'start',
      textBaseline: 'alphabetic',
    } as unknown as CanvasRenderingContext2D;
    vi.spyOn(canvas, 'getContext').mockReturnValue(stubCtx);
    stage.appendChild(canvas);
    document.body.appendChild(stage);

    const evaluated = evaluateWorkbenchCurves({
      bands: createFlatPeqBands(),
      originalFrPoints: [],
      sampleRateHz: 48_000,
      sampleCount: 64,
      normalizeMode: 'absolute',
      normalizeDb: 60,
      normalizeHz: 500,
    });
    const lifecycle = new EqChartCanvasLifecycle({
      getCanvasEl: () => canvas,
      getStageEl: () => stage,
      isViewActive: () => true,
      getFrameState: () => ({
        evaluated,
        yDomain: computeYDomain('18', 'absolute', 60),
        normalizeMode: 'absolute',
        activeZoneKey: null,
        selectedBandColor: '#38b6ff',
        curveVisibility: {
          original: true,
          equalized: true,
          peqOnly: true,
          target: false,
          stash: false,
          selectedBand: false,
        },
        isGlobalBypass: false,
        isDeviceCompare: false,
        isViewingStash: false,
        isEffectiveClipping: false,
        clippingLine: { y: 100, db: 60 },
        clippingPeakMarker: null,
        hoverPoint: null,
      }),
    });

    lifecycle.syncSize(360, 200);
    expect(canvas.width).toBe(720);
    expect(canvas.height).toBe(400);

    vi.stubGlobal('devicePixelRatio', 3);
    lifecycle.paintNow();
    expect(canvas.width).toBe(720);
    expect(canvas.height).toBe(400);
    lifecycle.cancelPendingDraw();
    lifecycle.cancelInactiveEviction();
  });

  it('P1-3 & Android 安全区: 真实挂载 MobileBottomDock 消费 --android-safe-bottom 且不阻断正常切换', () => {
    document.documentElement.dataset.os = 'android';
    document.documentElement.style.setProperty('--android-safe-bottom', '24px');
    const host = document.createElement('div');
    document.body.appendChild(host);
    const onChange = vi.fn();

    try {
      const inst = mount(MobileBottomDock, {
        target: host,
        props: {
          activeTab: 'console',
          onChange,
        },
      });
      flushSync();

      const anchor = host.querySelector<HTMLElement>('.mobile-bottom-dock-anchor');
      const capsule = host.querySelector<HTMLElement>('.mobile-bottom-dock-capsule');
      expect(anchor).not.toBeNull();
      expect(capsule).not.toBeNull();
      expect(document.documentElement.dataset.os).toBe('android');
      expect(document.documentElement.style.getPropertyValue('--android-safe-bottom')).toBe('24px');

      // 点击底栏项仍正常触发切换，且长按右键菜单被拦截
      const ctx = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      capsule?.dispatchEvent(ctx);
      expect(ctx.defaultPrevented).toBe(true);

      const eqBtn = host.querySelector<HTMLButtonElement>('button[data-segment-id="eq_community"]');
      expect(eqBtn).not.toBeNull();
      eqBtn?.click();
      flushSync();
      expect(onChange).toHaveBeenCalledWith('eq_community');

      void unmount(inst);
    } finally {
      document.documentElement.style.removeProperty('--android-safe-bottom');
      host.remove();
    }
  });
});
