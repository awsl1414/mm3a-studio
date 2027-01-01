import fs from 'node:fs';
import path from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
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

const STUDIO_SRC_ROOT = path.resolve(import.meta.dirname, '../..');

function readStudioSource(relPath: string): string {
  return fs.readFileSync(path.join(STUDIO_SRC_ROOT, relPath), 'utf8');
}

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

  it('P0-4: LiquidCardSelector 暗色滑移/降级态保持低亮度倒角高光且恒定 z-index: 2，落位无背景与层级突弹', () => {
    const src = readStudioSource('components/ui/LiquidCardSelector.svelte');

    // 不再在飞行期间将选中卡片背景临时切为 bg-studio-surface/90 导致落位瞬间变透明闪跳
    expect(src).not.toContain('bg-studio-surface/90');
    expect(src).not.toContain('z-index: 15');

    // 暗色模式（显式 data-scheme='dark' 与冷启动 prefers-color-scheme: dark）均覆盖滑移与降级态倒角高光
    expect(src).toMatch(
      /:global\(:root\[data-scheme='dark'\]\)\s*\.lg-card-thumb-liquid\.lg-card-thumb-flying[\s\S]*?z-index:\s*2;[\s\S]*?rgba\(255,\s*255,\s*255,\s*0\.26\)/,
    );
    expect(src).toMatch(
      /@media \(prefers-color-scheme: dark\)[\s\S]*?:global\(:root:not\(\[data-scheme\]\)\)\s*\.lg-card-thumb-liquid\.lg-card-thumb-flying[\s\S]*?rgba\(255,\s*255,\s*255,\s*0\.26\)/,
    );
    expect(src).toMatch(
      /:global\(:root\[data-scheme='dark'\]\)\s*\.lg-card-thumb-liquid\.lg-card-thumb-fallback-live[\s\S]*?z-index:\s*2;[\s\S]*?rgba\(255,\s*255,\s*255,\s*0\.3\)/,
    );
  });

  it('P1-1: 非底栏 LiquidGlassSegment（lens 模式）尾段光学与几何 1:1 收敛，且禁用 webgl2/活跃期文字颜色延迟过渡', () => {
    const segSrc = readStudioSource('components/ui/LiquidGlassSegment.svelte');
    expect(segSrc).toContain(".lg-seg-track[data-optical-engine='webgl2'] .lg-seg-btn");
    expect(segSrc).toContain(".lg-seg-track:global([data-gl-active='1']) .lg-seg-btn");
    expect(segSrc).toContain('transition-property: none');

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

  it('P1-3 & Android 安全区: liquid-glass.css 封顶 Android 模糊半径，MobileBottomDock 消费 --android-safe-bottom', () => {
    const glassCss = readStudioSource('lib/liquid-glass.css');
    expect(glassCss).toMatch(/:root\[data-os="android"\][\s\S]*?--lg-blur:\s*10px;/);
    expect(glassCss).toMatch(/:root\[data-os="android"\][\s\S]*?--lg-blur-floating:\s*10px;/);
    expect(glassCss).toMatch(
      /:root\[data-os="android"\]\s*\.mobile-peq-action-bar\.studio-surface-glass[\s\S]*?backdrop-filter:\s*none;/,
    );

    const dockSrc = readStudioSource('components/mobile/MobileBottomDock.svelte');
    expect(dockSrc).toMatch(
      /\.mobile-bottom-dock-anchor\s*\{[\s\S]*?max\(env\(safe-area-inset-bottom,\s*0px\),\s*var\(--android-safe-bottom,\s*0px\)\)/,
    );
    expect(dockSrc).toMatch(
      /:global\(:root\[data-os='android'\]\)\s*\.mobile-bottom-dock-anchor\s*\{[\s\S]*?max\(env\(safe-area-inset-bottom,\s*0px\),\s*var\(--android-safe-bottom,\s*0px\)\)/,
    );
  });
});
