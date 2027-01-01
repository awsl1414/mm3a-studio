import { describe, expect, it, vi } from 'vitest';
import {
  computeDropletScissorBox,
  computeSafeBleed,
  isPinnedLiquidSlot,
  LIQUID_GLASS_FRAGMENT_SHADER,
  LIQUID_GLASS_VERTEX_SHADER,
  LiquidGlassGlEngine,
  MAX_ACTIVE_GL_CONTEXTS,
  MAX_ACTIVE_GL_CONTEXTS_DESKTOP,
  MAX_ACTIVE_GL_CONTEXTS_MOBILE,
  MAX_SHARED_OVERLAY_DPR,
  parseCssColorToRgb01,
  resolveGlOpticalProfile,
  resolveIntensityScale,
  resolveMaxActiveGlContexts,
  resolveSharedOverlayDpr,
  SharedLiquidGlassGlRenderer,
  scheduleDoubleRafTask,
  shouldPreferCssDropletEngine,
} from '../liquid-glass-gl';

interface MockGlTracker {
  deletedTextures: number;
  deletedVaos: number;
  deletedPrograms: number;
  lostContextCalls: number;
  restoreContextCalls: number;
  drawArraysCalls: number;
  texImage2DCalls: number;
  getErrorSpy: ReturnType<typeof vi.fn>;
  gl: WebGL2RenderingContext;
}

function createMockWebGl2Context(options?: {
  canvas?: HTMLCanvasElement;
  simulateLostState?: boolean;
  supportRestoreContext?: boolean;
}): MockGlTracker {
  const getErrorSpy = vi.fn(() => 0);
  const tracker: MockGlTracker = {
    deletedTextures: 0,
    deletedVaos: 0,
    deletedPrograms: 0,
    lostContextCalls: 0,
    restoreContextCalls: 0,
    drawArraysCalls: 0,
    texImage2DCalls: 0,
    getErrorSpy,
    gl: null as unknown as WebGL2RenderingContext,
  };

  let nextId = 1;
  let lost = false;
  const mockGl = {
    VERTEX_SHADER: 0x8b31,
    FRAGMENT_SHADER: 0x8b30,
    COMPILE_STATUS: 0x8b81,
    LINK_STATUS: 0x8b82,
    TEXTURE_2D: 0x0de1,
    TEXTURE0: 0x84c0,
    TEXTURE1: 0x84c1,
    TEXTURE_MIN_FILTER: 0x2801,
    TEXTURE_MAG_FILTER: 0x2800,
    TEXTURE_WRAP_S: 0x2802,
    TEXTURE_WRAP_T: 0x2803,
    LINEAR: 0x2601,
    CLAMP_TO_EDGE: 0x812f,
    RGBA: 0x1908,
    UNSIGNED_BYTE: 0x1401,
    UNPACK_PREMULTIPLY_ALPHA_WEBGL: 0x9241,
    BLEND: 0x0be2,
    SCISSOR_TEST: 0x0c11,
    COLOR_BUFFER_BIT: 0x4000,
    TRIANGLES: 0x0004,
    NO_ERROR: 0,
    isContextLost: () => lost,
    createShader: () => ({ id: nextId++ }),
    shaderSource: vi.fn(),
    compileShader: vi.fn(),
    getShaderParameter: () => true,
    deleteShader: vi.fn(),
    createProgram: () => ({ id: nextId++ }),
    attachShader: vi.fn(),
    linkProgram: vi.fn(),
    getProgramParameter: () => true,
    deleteProgram: () => {
      tracker.deletedPrograms += 1;
    },
    createVertexArray: () => ({ id: nextId++ }),
    bindVertexArray: vi.fn(),
    deleteVertexArray: () => {
      tracker.deletedVaos += 1;
    },
    createTexture: () => ({ id: nextId++ }),
    bindTexture: vi.fn(),
    activeTexture: vi.fn(),
    texParameteri: vi.fn(),
    pixelStorei: vi.fn(),
    texImage2D: () => {
      tracker.texImage2DCalls += 1;
    },
    deleteTexture: () => {
      tracker.deletedTextures += 1;
    },
    getUniformLocation: (_prog: unknown, name: string) => ({ name }),
    viewport: vi.fn(),
    enable: vi.fn(),
    scissor: vi.fn(),
    disable: vi.fn(),
    clearColor: vi.fn(),
    clear: vi.fn(),
    useProgram: vi.fn(),
    uniform1i: vi.fn(),
    uniform1f: vi.fn(),
    uniform2f: vi.fn(),
    uniform3f: vi.fn(),
    uniform4f: vi.fn(),
    drawArrays: () => {
      tracker.drawArraysCalls += 1;
    },
    getError: getErrorSpy,
    getExtension: (name: string) =>
      name === 'WEBGL_lose_context'
        ? {
            loseContext: () => {
              tracker.lostContextCalls += 1;
              if (options?.simulateLostState) {
                lost = true;
                options.canvas?.dispatchEvent(new Event('webglcontextlost', { cancelable: true }));
              }
            },
            ...(options?.supportRestoreContext !== false
              ? {
                  restoreContext: () => {
                    tracker.restoreContextCalls += 1;
                    if (options?.simulateLostState) {
                      lost = false;
                    }
                  },
                }
              : {}),
          }
        : null,
  };

  tracker.gl = mockGl as unknown as WebGL2RenderingContext;
  return tracker;
}

function createCanvasWithMockGl(tracker: MockGlTracker | null): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  vi.spyOn(canvas, 'getContext').mockImplementation((contextId: string) => {
    if (contextId === 'webgl2') {
      return (tracker?.gl ?? null) as unknown as RenderingContext;
    }
    return null;
  });
  return canvas;
}

describe('liquid-glass-gl WebGL2 着色器契约、LRU 上下文池、安全溢血与无 WebGL2 降级', () => {
  it('GLSL ES 3.00 顶点与片元着色器完整满足 Snell 折射、5 通道 Cauchy 色散、Schlick 菲涅耳与预乘 Alpha 契约', () => {
    expect(LIQUID_GLASS_VERTEX_SHADER).toContain('#version 300 es');
    expect(LIQUID_GLASS_VERTEX_SHADER).toContain('gl_VertexID');

    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('#version 300 es');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('sdRoundedBox(');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('refract(');
    // 5 通道 Cauchy 折射率（红/橙黄/绿/青/蓝紫）
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('iorR');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('iorY');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('iorG');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('iorC');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('iorB');
    // Schlick Fresnel、双纹理零重传采样与预乘 Alpha 输出
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('sampleDualScene(');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('fresnel');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('vec4(finalRgb * finalA, finalA)');
  });

  it('resolveMaxActiveGlContexts 按桌面 8 槽 / 移动 WebView 3 槽返回并发上限', () => {
    expect(MAX_ACTIVE_GL_CONTEXTS_DESKTOP).toBe(8);
    expect(MAX_ACTIVE_GL_CONTEXTS_MOBILE).toBe(3);
    expect(
      resolveMaxActiveGlContexts({
        os: 'macos',
        formFactor: 'desktop',
        userAgent: 'Mozilla/5.0 (Macintosh)',
      }),
    ).toBe(8);
    expect(resolveMaxActiveGlContexts({ os: 'ios', formFactor: 'mobile' })).toBe(3);
    expect(resolveMaxActiveGlContexts({ os: 'android', formFactor: 'mobile' })).toBe(3);
    expect(
      resolveMaxActiveGlContexts({
        userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)',
      }),
    ).toBe(3);
    expect(MAX_ACTIVE_GL_CONTEXTS).toBe(8);
  });

  it('computeSafeBleed 在 360px 窄屏与贴边容器严格钳位水平溢血，同时保障垂直膨起空间', () => {
    // 360px 窄屏上左右各留 12px 边距的悬浮底栏：水平溢血必须被钳位到 12px（零 scrollWidth 溢出）
    const mobileDockBleed = computeSafeBleed(
      { left: 12, right: 348, top: 760, bottom: 820, width: 336, height: 60 },
      360,
      'dock',
      'horizontal',
    );
    expect(mobileDockBleed.bleedLeft).toBe(12);
    expect(mobileDockBleed.bleedRight).toBe(12);
    expect(mobileDockBleed.bleedTop).toBe(28);
    expect(mobileDockBleed.bleedBottom).toBe(28);

    // 贴紧左缘的桌面侧栏：左侧溢血必须归 0，右侧正常 16px，垂直 20px
    const edgeRailBleed = computeSafeBleed(
      { left: 0, right: 208, top: 72, bottom: 480, width: 208, height: 408 },
      1280,
      'control',
      'vertical',
    );
    expect(edgeRailBleed.bleedLeft).toBe(0);
    expect(edgeRailBleed.bleedRight).toBe(16);
    expect(edgeRailBleed.bleedTop).toBe(20);
    expect(edgeRailBleed.bleedBottom).toBe(20);

    // 居中宽屏 dock 获得完整 ±24px 水平与 ±28px 垂直溢血
    const centeredBleed = computeSafeBleed(
      { left: 100, right: 480, top: 700, bottom: 760, width: 380, height: 60 },
      600,
      'dock',
      'horizontal',
    );
    expect(centeredBleed).toEqual({
      bleedLeft: 24,
      bleedRight: 24,
      bleedTop: 28,
      bleedBottom: 28,
    });
  });

  it('无 WebGL2 环境（happy-dom）零抛错自动退化为 css-fallback，且可用 WebGL2 正常渲染 3 顶点三角形', () => {
    const fallbackCanvas = createCanvasWithMockGl(null);
    const fallbackRenderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => fallbackCanvas,
    });
    const fallbackEngine = new LiquidGlassGlEngine(null, { sharedRenderer: fallbackRenderer });
    expect(fallbackEngine.ensureAcquired(true)).toBe(false);
    expect(fallbackEngine.engine).toBe('css-fallback');
    expect(fallbackEngine.ready).toBe(false);
    expect(fallbackEngine.glErrors).toBe(0);
    fallbackEngine.destroy();
    fallbackRenderer.dispose();

    const tracker = createMockWebGl2Context();
    const glCanvas = createCanvasWithMockGl(tracker);
    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => glCanvas,
    });
    const restoredSpy = vi.fn();
    const engine = new LiquidGlassGlEngine(null, {
      sharedRenderer,
      onContextRestored: restoredSpy,
    });

    expect(engine.ensureAcquired(true)).toBe(true);
    expect(engine.engine).toBe('webgl2');
    expect(engine.ready).toBe(true);

    const dummySource = document.createElement('canvas');
    expect(engine.uploadDualTextures(dummySource, dummySource)).toBe(true);
    expect(tracker.texImage2DCalls).toBeGreaterThanOrEqual(4);

    const rendered = engine.renderFrame({
      canvasWidthCss: 360,
      canvasHeightCss: 116,
      dpr: 3,
      dropletCenterX: 180,
      dropletCenterY: 58,
      dropletHalfW: 54,
      dropletHalfH: 38,
      cornerRadius: 38,
      highlightRect: [120, 28, 120, 60],
      highlightMix: 1,
      alpha: 1,
      lift: 1,
      motionEnergy: 0.9,
      velocityNormX: 0.65,
      velocityNormY: 0,
      intensity: 'balanced',
      isDark: false,
      isVdsf: false,
      accentRgb: [0, 0.38, 0.82],
      bevelRatio: 0.42,
      glassThickness: 26,
      domeMagnify: 0.14,
      dispersionGain: 1.15,
    });
    expect(rendered).toBe(true);
    expect(tracker.drawArraysCalls).toBe(1);
    expect(engine.glErrors).toBe(0);

    const lostEvt = new Event('webglcontextlost', { cancelable: true });
    glCanvas.dispatchEvent(lostEvt);
    expect(lostEvt.defaultPrevented).toBe(true);
    expect(engine.engine).toBe('css-fallback');
    expect(engine.ready).toBe(false);

    glCanvas.dispatchEvent(new Event('webglcontextrestored'));
    expect(restoredSpy).toHaveBeenCalledTimes(1);
    expect(engine.engine).toBe('webgl2');
    expect(engine.ready).toBe(true);

    engine.destroy();
    sharedRenderer.dispose();
    expect(sharedRenderer.getActiveContextCount()).toBe(0);
  });

  it('强度倍率、光学档位与 CSS 颜色解析符合亮色/暗色/VDSF 矩阵', () => {
    expect(resolveIntensityScale('subtle')).toBeCloseTo(0.68, 2);
    expect(resolveIntensityScale('balanced')).toBeCloseTo(1.0, 2);
    expect(resolveIntensityScale('vivid')).toBeCloseTo(1.28, 2);

    const dockRest = resolveGlOpticalProfile('dock', false, false, 0);
    const dockFast = resolveGlOpticalProfile('dock', false, false, 1);
    expect(dockRest.bevelRatio).toBe(0.42);
    expect(dockRest.glassThickness).toBe(26);
    expect(dockFast.dispersionGain).toBeGreaterThan(dockRest.dispersionGain);

    const vdsfProfile = resolveGlOpticalProfile('dock', true, true, 1);
    expect(vdsfProfile.dispersionGain).toBeCloseTo(1.5, 2);

    const parsedHex = parseCssColorToRgb01('#0062d1');
    expect(parsedHex[0]).toBeCloseTo(0, 3);
    expect(parsedHex[1]).toBeCloseTo(0x62 / 255, 3);
    expect(parsedHex[2]).toBeCloseTo(0xd1 / 255, 3);

    const parsedRgb = parseCssColorToRgb01('rgb(56, 182, 255)');
    expect(parsedRgb[0]).toBeCloseTo(56 / 255, 3);
    expect(parsedRgb[1]).toBeCloseTo(182 / 255, 3);
    expect(parsedRgb[2]).toBeCloseTo(1, 3);
  });

  it('pinned 纹理槽位在超额 LRU 驱逐时仍保持存活', () => {
    const tracker = createMockWebGl2Context();
    const canvas = createCanvasWithMockGl(tracker);
    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      maxTextureSlots: 2,
      createOverlayCanvas: () => canvas,
    });
    const pinnedEngine = new LiquidGlassGlEngine(null, { sharedRenderer, pinned: true });
    const dummy = document.createElement('canvas');
    dummy.width = 64;
    dummy.height = 32;
    expect(pinnedEngine.uploadSingleTexture(dummy)).toBe(true);
    pinnedEngine.setActive(false);

    for (let i = 0; i < 4; i += 1) {
      const transient = new LiquidGlassGlEngine(null, { sharedRenderer, pinned: false });
      expect(transient.uploadSingleTexture(dummy)).toBe(true);
      transient.setActive(false);
      expect(sharedRenderer.getTextureSlotCount()).toBeLessThanOrEqual(2);
      expect(pinnedEngine.hasTextures).toBe(true);
      transient.destroy();
    }

    pinnedEngine.destroy();
    sharedRenderer.dispose();
  });

  it('renderFrame 热路径与 prewarmPipeline 严禁调用 gl.getError() 同步屏障', () => {
    const tracker = createMockWebGl2Context();
    const canvas = createCanvasWithMockGl(tracker);
    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => canvas,
    });
    const engine = new LiquidGlassGlEngine(null, { sharedRenderer, pinned: true });

    expect(engine.ensureAcquired(false)).toBe(true);
    expect(engine.prewarmPipeline()).toBe(true);

    const dummySource = document.createElement('canvas');
    expect(engine.uploadSingleTexture(dummySource)).toBe(true);
    expect(tracker.texImage2DCalls).toBe(3);

    for (let frame = 0; frame < 5; frame += 1) {
      expect(
        engine.renderFrame({
          canvasWidthCss: 255,
          canvasHeightCss: 420,
          dpr: 2,
          dropletCenterX: 127,
          dropletCenterY: 60 + frame * 12,
          dropletHalfW: 115,
          dropletHalfH: 26,
          cornerRadius: 10,
          alpha: 1,
          lift: 1,
          motionEnergy: 0.85,
          velocityNormX: 0,
          velocityNormY: 0.5,
          intensity: 'balanced',
          isDark: false,
          isVdsf: false,
          accentRgb: [0, 0.45, 0.86],
          bevelRatio: 0.36,
          glassThickness: 19,
          domeMagnify: 0.1,
          dispersionGain: 0.85,
        }),
      ).toBe(true);
    }

    expect(tracker.drawArraysCalls).toBe(6);
    expect(tracker.getErrorSpy).not.toHaveBeenCalled();
    expect(engine.glErrors).toBe(0);

    engine.destroy();
    sharedRenderer.dispose();
  });

  it('computeSafeBleed 传入滚动祖先容器时严格按容器内边距钳位水平与纵向溢血，防止横向滚动条', () => {
    // 模拟桌面侧栏 <nav class="p-3">（宽 255px，左右内边距 12px），视口宽 1220px
    const navRect = { left: 0, right: 255, top: 64, bottom: 508, width: 255, height: 444 };
    const trackRect = { left: 12, right: 243, top: 76, bottom: 496, width: 231, height: 420 };

    const clamped = computeSafeBleed(trackRect, 1220, 'control', 'vertical', navRect);
    expect(clamped.bleedLeft).toBe(12);
    expect(clamped.bleedRight).toBe(12);
    expect(clamped.bleedTop).toBe(12);
    expect(clamped.bleedBottom).toBe(12);
    expect(trackRect.width + clamped.bleedLeft + clamped.bleedRight).toBeLessThanOrEqual(
      navRect.width,
    );

    // 传入真实 HTMLElement 容器（含 clientWidth）同样精确钳位
    const navEl = document.createElement('nav');
    vi.spyOn(navEl, 'getBoundingClientRect').mockReturnValue({
      ...navRect,
      x: navRect.left,
      y: navRect.top,
      toJSON: () => navRect,
    } as DOMRect);
    Object.defineProperty(navEl, 'clientWidth', { value: 255, configurable: true });
    Object.defineProperty(navEl, 'clientHeight', { value: 444, configurable: true });
    const clampedEl = computeSafeBleed(trackRect, 1220, 'control', 'vertical', navEl);
    expect(clampedEl).toEqual({
      bleedLeft: 12,
      bleedRight: 12,
      bleedTop: 12,
      bleedBottom: 12,
    });
  });

  it('isPinnedLiquidSlot 正确识别分组侧栏主导航（main-nav-listen / main-nav-system）与移动端 dock，且不浪费 debug 单项配额', () => {
    expect(isPinnedLiquidSlot({ slotName: 'main-nav-listen', variant: 'control' })).toBe(true);
    expect(isPinnedLiquidSlot({ slotName: 'main-nav-system', variant: 'control' })).toBe(true);
    expect(isPinnedLiquidSlot({ slotName: 'main-nav-rail', variant: 'control' })).toBe(true);
    expect(isPinnedLiquidSlot({ slotName: 'main-nav-debug', variant: 'control' })).toBe(false);
    expect(isPinnedLiquidSlot({ slotName: 'eq-chart-y-range', variant: 'control' })).toBe(false);
    expect(isPinnedLiquidSlot({ slotName: 'mobile-bottom-dock', variant: 'dock' })).toBe(true);
    expect(isPinnedLiquidSlot({ slotName: 'eq-chart-y-range', pinned: true })).toBe(true);
    expect(isPinnedLiquidSlot({ slotName: 'main-nav-listen', pinned: false })).toBe(false);
  });

  it('prewarmPipeline 支持按 128px 分桶预分配共享覆层背缓冲', () => {
    const tracker = createMockWebGl2Context();
    const canvas = createCanvasWithMockGl(tracker);
    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => canvas,
    });
    const engine = new LiquidGlassGlEngine(null, { sharedRenderer, pinned: true });

    expect(engine.ensureAcquired(false)).toBe(true);
    expect(engine.prewarmPipeline(460, 280)).toBe(true);
    expect(canvas.width).toBeGreaterThanOrEqual(460);
    expect(canvas.height).toBeGreaterThanOrEqual(280);
    expect(tracker.drawArraysCalls).toBe(1);
    expect(tracker.getErrorSpy).not.toHaveBeenCalled();

    engine.destroy();
    sharedRenderer.dispose();
  });

  it('SharedLiquidGlassGlRenderer 跨多个控件仅创建 1 个直出固定 WebGL2 覆层画布，零 2D drawImage 且启用紧凑 gl.scissor', () => {
    const overlayCanvas = document.createElement('canvas');
    const tracker = createMockWebGl2Context({
      canvas: overlayCanvas,
      simulateLostState: true,
      supportRestoreContext: true,
    });
    const compileSpy = vi.spyOn(tracker.gl, 'compileShader');
    const scissorSpy = vi.spyOn(tracker.gl, 'scissor');
    const glGetContextSpy = vi
      .spyOn(overlayCanvas, 'getContext')
      .mockImplementation((contextId: string) =>
        contextId === 'webgl2' ? (tracker.gl as unknown as RenderingContext) : null,
      );

    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      maxTextureSlots: 3,
      createOverlayCanvas: () => overlayCanvas,
    });

    const engines: LiquidGlassGlEngine[] = [];

    for (let i = 0; i < 5; i += 1) {
      const engine = new LiquidGlassGlEngine(null, {
        sharedRenderer,
        pinned: i === 0,
      });
      expect(engine.ensureAcquired(true)).toBe(true);
      expect(engine.isReadyAndAcquired()).toBe(true);
      const dummySrc = document.createElement('canvas');
      expect(engine.uploadDualTextures(dummySrc, dummySrc)).toBe(true);
      expect(
        engine.renderFrame({
          canvasWidthCss: 360,
          canvasHeightCss: 80,
          dpr: 2,
          dropletCenterX: 90,
          dropletCenterY: 40,
          dropletHalfW: 36,
          dropletHalfH: 16,
          cornerRadius: 16,
          alpha: 1,
          lift: 0.9,
          motionEnergy: 0.8,
          velocityNormX: 0.4,
          velocityNormY: 0,
          intensity: 'balanced',
          isDark: false,
          isVdsf: false,
          accentRgb: [0, 0.45, 0.86],
          bevelRatio: 0.36,
          glassThickness: 19,
          domeMagnify: 0.1,
          dispersionGain: 0.85,
          overlayLeftCss: 24 + i * 10,
          overlayTopCss: 120,
        }),
      ).toBe(true);
      engines.push(engine);
    }

    // 5 个独立控件共享 1 个直出 WebGL2 覆层画布：着色器严格只编译 2 次（1 VS + 1 FS），0 次 2D 上下文获取
    expect(sharedRenderer.getActiveContextCount()).toBe(1);
    expect(glGetContextSpy).toHaveBeenCalledTimes(1);
    expect(glGetContextSpy).toHaveBeenCalledWith('webgl2', expect.any(Object));
    expect(compileSpy).toHaveBeenCalledTimes(2);
    expect(sharedRenderer.getTextureSlotCount()).toBeLessThanOrEqual(3);
    expect(tracker.lostContextCalls).toBe(0);
    expect(tracker.drawArraysCalls).toBe(5);
    expect(overlayCanvas.style.position).toBe('fixed');
    expect(overlayCanvas.style.visibility).toBe('visible');
    expect(overlayCanvas.style.transform).toBe('translate3d(64.00px, 120.00px, 0)');

    // 紧凑液滴 scissor 宽度显著小于整段画布宽度（720px），大幅削减透明像素片元着色
    expect(scissorSpy).toHaveBeenCalledTimes(5);
    const lastScissor = scissorSpy.mock.calls[scissorSpy.mock.calls.length - 1];
    expect(lastScissor[2]).toBeLessThan(360 * 2);

    // 非当前覆层持有者退场不得误隐正在活跃的覆层，仅当前持有者退场才隐藏覆层
    engines[0].setActive(false);
    expect(overlayCanvas.style.visibility).toBe('visible');
    engines[4].setActive(false);
    expect(overlayCanvas.style.visibility).toBe('hidden');

    for (const engine of engines) {
      engine.destroy();
    }
    expect(sharedRenderer.getTextureSlotCount()).toBe(0);
    sharedRenderer.dispose();
    expect(sharedRenderer.getActiveContextCount()).toBe(0);
    expect(overlayCanvas.parentElement).toBeNull();
  });

  it('computeDropletScissorBox 正确按液滴包络与滚动容器 clipRect 交集裁切像素区域', () => {
    const box = computeDropletScissorBox(
      {
        canvasWidthCss: 400,
        canvasHeightCss: 100,
        dpr: 2,
        dropletCenterX: 100,
        dropletCenterY: 50,
        dropletHalfW: 30,
        dropletHalfH: 15,
        cornerRadius: 12,
        alpha: 1,
        lift: 0.8,
        motionEnergy: 0.6,
        velocityNormX: 0,
        velocityNormY: 0,
        intensity: 'balanced',
        isDark: false,
        isVdsf: false,
        accentRgb: [0, 0.45, 0.86],
        bevelRatio: 0.36,
        glassThickness: 19,
        domeMagnify: 0.1,
        dispersionGain: 0.8,
        overlayLeftCss: 100,
        overlayTopCss: 200,
        clipRect: { left: 150, top: 200, right: 240, bottom: 300 },
      },
      2,
      0,
      56,
      800,
      256,
    );
    // leftCss = max(100-30-30=40, 150-100=50) = 50 -> x = 100
    // rightCss = min(100+30+30=160, 240-100=140) = 140 -> w = 180
    expect(box.x).toBe(100);
    expect(box.w).toBe(180);
    expect(box.h).toBeGreaterThan(0);
    expect(box.y).toBeGreaterThanOrEqual(56);
  });

  it('DPR 上限与平台路由：SharedOverlay 严格钳位 <= 1.5，Android 分段控件走 CSS 弹簧液滴', () => {
    expect(MAX_SHARED_OVERLAY_DPR).toBe(1.5);
    expect(resolveSharedOverlayDpr(3)).toBe(1.5);
    expect(resolveSharedOverlayDpr(2)).toBe(1.5);
    expect(resolveSharedOverlayDpr(1.25)).toBe(1.25);
    expect(resolveSharedOverlayDpr(0.5)).toBe(1);

    expect(shouldPreferCssDropletEngine({ os: 'android' })).toBe(true);
    expect(shouldPreferCssDropletEngine({ os: 'ios' })).toBe(false);
    expect(shouldPreferCssDropletEngine({ os: 'macos' })).toBe(false);
    expect(shouldPreferCssDropletEngine({ os: 'windows' })).toBe(false);
    expect(shouldPreferCssDropletEngine({ os: 'linux' })).toBe(false);

    const prevOs = document.documentElement.dataset.os;
    try {
      document.documentElement.dataset.os = 'android';
      expect(shouldPreferCssDropletEngine()).toBe(true);
      document.documentElement.dataset.os = 'macos';
      expect(shouldPreferCssDropletEngine()).toBe(false);
    } finally {
      if (prevOs === undefined) {
        delete document.documentElement.dataset.os;
      } else {
        document.documentElement.dataset.os = prevOs;
      }
    }

    // 验证 SharedLiquidGlassGlRenderer 在 dpr=3 输入下也按 1.5x 钳位背缓冲像素与 viewport
    const overlayCanvas = document.createElement('canvas');
    const tracker = createMockWebGl2Context({ canvas: overlayCanvas });
    const viewportSpy = vi.spyOn(tracker.gl, 'viewport');
    vi.spyOn(overlayCanvas, 'getContext').mockImplementation((contextId: string) =>
      contextId === 'webgl2' ? (tracker.gl as unknown as RenderingContext) : null,
    );
    const renderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => overlayCanvas,
    });
    const engine = new LiquidGlassGlEngine(null, { sharedRenderer: renderer, pinned: false });
    const dummySrc = document.createElement('canvas');
    dummySrc.width = 400;
    dummySrc.height = 100;
    expect(engine.uploadDualTextures(dummySrc, dummySrc)).toBe(true);
    expect(
      engine.renderFrame({
        canvasWidthCss: 400,
        canvasHeightCss: 100,
        dpr: 3,
        dropletCenterX: 200,
        dropletCenterY: 50,
        dropletHalfW: 60,
        dropletHalfH: 24,
        cornerRadius: 24,
        alpha: 1,
        lift: 1,
        motionEnergy: 0.8,
        velocityNormX: 0.2,
        velocityNormY: 0,
        intensity: 'balanced',
        isDark: false,
        isVdsf: false,
        accentRgb: [0, 0.45, 0.86],
        bevelRatio: 0.4,
        glassThickness: 24,
        domeMagnify: 0.12,
        dispersionGain: 0.9,
      }),
    ).toBe(true);
    // 400 * 1.5 = 600, 100 * 1.5 = 150（若未钳位则为 1200 × 300）
    const lastViewport = viewportSpy.mock.calls[viewportSpy.mock.calls.length - 1];
    expect(lastViewport[2]).toBe(600);
    expect(lastViewport[3]).toBe(150);

    // 非活跃面板纹理释放：归还 GPU 纹理同时保持单例 WebGL2 上下文存活且 0 丢失
    engine.setActive(false);
    expect(renderer.getTextureSlotCount()).toBe(1);
    expect(renderer.releaseInactivePanelTextures()).toBe(1);
    expect(renderer.getTextureSlotCount()).toBe(0);
    expect(renderer.getActiveContextCount()).toBe(1);
    expect(tracker.lostContextCalls).toBe(0);
    expect(engine.hasTextures).toBe(false);

    engine.destroy();
    renderer.dispose();
  });

  it('严格校验 GLES 3.0 / WebGL2 枚举与 0×0 源守卫：全生命周期零非法 getParameter 枚举与零非法上传', () => {
    const validPixelStoreEnums = new Set([0x9241]); // UNPACK_PREMULTIPLY_ALPHA_WEBGL
    const validTexParamEnums = new Set([0x2801, 0x2800, 0x2802, 0x2803]);
    const validCapEnums = new Set([0x0be2, 0x0c11]); // BLEND, SCISSOR_TEST
    const getParameterSpy = vi.fn((pname: number) => {
      throw new Error(`Unexpected getParameter enum: 0x${pname.toString(16)}`);
    });

    const tracker = createMockWebGl2Context();
    const glRecord = tracker.gl as unknown as Record<string, unknown>;
    glRecord.getParameter = getParameterSpy;

    const pixelStoreSpy = vi.spyOn(tracker.gl, 'pixelStorei').mockImplementation((pname) => {
      expect(validPixelStoreEnums.has(pname)).toBe(true);
    });
    const texParamSpy = vi.spyOn(tracker.gl, 'texParameteri').mockImplementation((_t, pname) => {
      expect(validTexParamEnums.has(pname)).toBe(true);
    });
    const enableSpy = vi.spyOn(tracker.gl, 'enable').mockImplementation((cap) => {
      expect(validCapEnums.has(cap)).toBe(true);
    });
    const disableSpy = vi.spyOn(tracker.gl, 'disable').mockImplementation((cap) => {
      expect(validCapEnums.has(cap)).toBe(true);
    });

    const canvas = createCanvasWithMockGl(tracker);
    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => canvas,
    });
    const engine = new LiquidGlassGlEngine(null, { sharedRenderer, pinned: true });
    expect(engine.ensureAcquired(true)).toBe(true);
    expect(engine.prewarmPipeline()).toBe(true);

    const emptyCanvas = document.createElement('canvas');
    emptyCanvas.width = 0;
    emptyCanvas.height = 0;
    const beforeEmptyCalls = tracker.texImage2DCalls;
    expect(engine.uploadSingleTexture(emptyCanvas)).toBe(true);
    expect(tracker.texImage2DCalls).toBe(beforeEmptyCalls);

    const validCanvas = document.createElement('canvas');
    validCanvas.width = 240;
    validCanvas.height = 120;
    expect(engine.uploadSingleTexture(validCanvas)).toBe(true);
    expect(tracker.texImage2DCalls).toBe(beforeEmptyCalls + 1);
    expect(
      engine.renderFrame({
        canvasWidthCss: 240,
        canvasHeightCss: 120,
        dpr: 2,
        dropletCenterX: 120,
        dropletCenterY: 60,
        dropletHalfW: 48,
        dropletHalfH: 22,
        cornerRadius: 20,
        alpha: 1,
        lift: 0.9,
        motionEnergy: 0.7,
        velocityNormX: 0.2,
        velocityNormY: 0,
        intensity: 'balanced',
        isDark: false,
        isVdsf: false,
        accentRgb: [0, 0.45, 0.86],
        bevelRatio: 0.38,
        glassThickness: 22,
        domeMagnify: 0.12,
        dispersionGain: 0.9,
      }),
    ).toBe(true);

    expect(engine.releaseBackingStore()).toBe(true);
    expect(engine.hasTextures).toBe(false);
    expect(tracker.lostContextCalls).toBe(0);
    expect(sharedRenderer.getActiveContextCount()).toBe(1);

    expect(getParameterSpy).not.toHaveBeenCalled();
    expect(pixelStoreSpy).toHaveBeenCalledWith(tracker.gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    expect(texParamSpy).toHaveBeenCalled();
    expect(enableSpy).toHaveBeenCalledWith(tracker.gl.SCISSOR_TEST);
    expect(disableSpy).toHaveBeenCalled();
    expect(tracker.getErrorSpy).not.toHaveBeenCalled();

    engine.destroy();
    sharedRenderer.dispose();
  });

  it('scheduleDoubleRafTask 严格延迟 2 个 requestAnimationFrame 帧执行且支持取消合并', () => {
    const queue: Array<FrameRequestCallback | null> = [];
    vi.stubGlobal(
      'requestAnimationFrame',
      vi.fn((cb: FrameRequestCallback) => {
        queue.push(cb);
        return queue.length;
      }),
    );
    vi.stubGlobal(
      'cancelAnimationFrame',
      vi.fn((id: number) => {
        if (id >= 1 && id <= queue.length) {
          queue[id - 1] = null;
        }
      }),
    );

    try {
      const firstCb = vi.fn();
      const cancelFirst = scheduleDoubleRafTask(firstCb);
      expect(firstCb).not.toHaveBeenCalled();

      // 第 1 帧到来：尚未执行，应排入第 2 帧
      const frame1 = queue[0];
      expect(frame1).not.toBeNull();
      frame1?.(16);
      expect(firstCb).not.toHaveBeenCalled();

      // 第 2 帧到来前取消：模拟连续明暗/主题切换合并
      cancelFirst();
      const frame2 = queue[1];
      frame2?.(32);
      expect(firstCb).not.toHaveBeenCalled();

      // 重新调度并完整经过 2 帧：仅在第 2 帧执行一次
      const coalescedCb = vi.fn();
      scheduleDoubleRafTask(coalescedCb);
      const qLenBefore = queue.length;
      queue[qLenBefore - 1]?.(48);
      expect(coalescedCb).not.toHaveBeenCalled();
      queue[queue.length - 1]?.(64);
      expect(coalescedCb).toHaveBeenCalledTimes(1);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
