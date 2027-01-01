import { describe, expect, it, vi } from 'vitest';
import {
  cohesionSoftness,
  computeDropletScissorBox,
  computeHandoffEnvelope,
  computeSafeBleed,
  isPinnedLiquidSlot,
  LENS_OPTICS,
  LIQUID_GLASS_FRAGMENT_SHADER,
  LIQUID_GLASS_VERTEX_SHADER,
  LiquidGlassGlEngine,
  MAX_ACTIVE_GL_CONTEXTS,
  MAX_ACTIVE_GL_CONTEXTS_DESKTOP,
  MAX_ACTIVE_GL_CONTEXTS_MOBILE,
  MAX_SHARED_OVERLAY_DPR,
  parseCssColorToRgb01,
  parseCssColorToRgba01,
  resolveIntensityScale,
  resolveLensOpticalProfile,
  resolveMaxActiveGlContexts,
  resolveSharedOverlayDpr,
  SharedLiquidGlassGlRenderer,
  scheduleDoubleRafTask,
  shouldPreferCssDropletEngine,
} from '../liquid-glass';
import { resolveRenderedLensBox } from '../ui-engines/segment-physics-stepper';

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

function createSampleFrame(overrides?: Partial<Parameters<LiquidGlassGlEngine['renderFrame']>[0]>) {
  const profile = resolveLensOpticalProfile('control', false, false, 1, 'balanced', 'lens');
  return {
    canvasWidthCss: 360,
    canvasHeightCss: 100,
    dpr: 2,
    unit: 44 / 80,
    dropletCenterX: 180,
    dropletCenterY: 50,
    dropletHalfW: 54,
    dropletHalfH: 24,
    cornerRadius: 24,
    alpha: 1,
    pressClear: 1,
    frost: profile.frost,
    strength: profile.strength,
    intensity: 'balanced' as const,
    isDark: false,
    isVdsf: false,
    accentRgb: [0, 0.38, 0.82] as const,
    restingThumbRgb: [0.985, 0.988, 0.996] as const,
    surfaceRgb: [0.95, 0.95, 0.97] as const,
    bevel: profile.bevel,
    edgeBand: profile.edgeBand,
    bendCurve: profile.bendCurve,
    refract: profile.refract,
    magnify: profile.magnify,
    dispersion: profile.dispersion,
    rim: profile.rim,
    rimWidth: profile.rimWidth,
    fresnel: profile.fresnel,
    inner: profile.inner,
    topRefl: profile.topRefl,
    topBase: profile.topBase,
    caustic: profile.caustic,
    shadow: profile.shadow,
    shadowSoftness: profile.shadowSoftness,
    shadowOffset: profile.shadowOffset,
    ...overrides,
  };
}

describe('liquid-glass MIT 移植 WebGL2 光学透镜引擎：中心澄澈、边缘折射、无缝落位与资源池', () => {
  it('GLSL ES 3.00 着色器严格保障中心高原零色散/零速度拖影、边缘薄倒角折光、静息融合与 tabLens 扩展', () => {
    expect(LIQUID_GLASS_VERTEX_SHADER).toContain('#version 300 es');
    expect(LIQUID_GLASS_VERTEX_SHADER).toContain('gl_VertexID');

    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('#version 300 es');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('roundRect(');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('vec3 bent(vec2 p, vec2 bend, float split)');
    // 中心高原区零色散短路（dot(bend, bend) < 1e-6 -> 单点澄澈采样）且绝不含旧式速度拖影 velShear
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('if (dot(bend, bend) < 1e-6 || split < 1e-4)');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).not.toContain('velShear');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).not.toContain('iorR');
    // 边缘薄倒角与相位锁定前景层 uFront + 静息融合 uFrost
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain(
      '1.0 - smoothstep(0.0, bevel * uEdgeBand, -dist)',
    );
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('glass = mix(glass, restPill, restFill);');
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain(
      'vec4 fg = fgBent(uCenter + magnified, bend, split * (1.0 - uFrost)) * fgMask;',
    );
    // 预留阶段 2 移动端底栏 tabLens 分支
    expect(LIQUID_GLASS_FRAGMENT_SHADER).toContain('vec3 tabLens(vec2 p)');
  });

  it('光学档位在静止(pc=0)完全归零、在全开(pc=1)维持克制边缘色散，且随强度三档单调递增', () => {
    expect(resolveIntensityScale('subtle')).toBeCloseTo(0.68, 2);
    expect(resolveIntensityScale('balanced')).toBeCloseTo(1.0, 2);
    expect(resolveIntensityScale('vivid')).toBeCloseTo(1.24, 2);

    // 静息态 (pressClear = 0)：折射微弱归底、放大/色散/边缘高光/投影全部归零、frost = 1.0
    const atRest = resolveLensOpticalProfile('control', false, false, 0, 'balanced');
    expect(atRest.frost).toBe(1);
    expect(atRest.strength).toBe(0);
    expect(atRest.magnify).toBe(0);
    expect(atRest.dispersion).toBe(0);
    expect(atRest.rim).toBe(0);
    expect(atRest.shadow).toBe(0);

    // 飞行态 (pressClear = 1)：保持克制的上游 Apple 边缘色散（0.08–0.18）与澄澈微放大（~0.12）
    const subtleOpen = resolveLensOpticalProfile('control', false, false, 1, 'subtle');
    const balancedOpen = resolveLensOpticalProfile('control', false, false, 1, 'balanced');
    const vividOpen = resolveLensOpticalProfile('control', false, false, 1, 'vivid');
    expect(balancedOpen.frost).toBe(0);
    expect(balancedOpen.magnify).toBeCloseTo(LENS_OPTICS.magnifyOpen, 3);
    expect(balancedOpen.dispersion).toBeCloseTo(LENS_OPTICS.dispersionOpen, 3);
    expect(subtleOpen.dispersion).toBeLessThan(balancedOpen.dispersion);
    expect(balancedOpen.dispersion).toBeLessThan(vividOpen.dispersion);
    expect(vividOpen.dispersion).toBeLessThan(0.2);

    const vdsfOpen = resolveLensOpticalProfile('control', true, true, 1, 'balanced');
    expect(vdsfOpen.dispersion).toBeGreaterThan(balancedOpen.dispersion);
    expect(vdsfOpen.dispersion).toBeLessThan(0.2);

    expect(cohesionSoftness(40)).toBe(6);
    expect(cohesionSoftness(1)).toBe(2);
  });

  it('落位衔接包络与透镜矩形在归位时与静息胶囊几何和视觉完全重合（零跳变）', () => {
    // 1. 全开飞行态：GPU 全不透明、CSS 静息丸隐藏防重影、frost = 0
    const mid = computeHandoffEnvelope(1.0, 0, true);
    expect(mid).toEqual({ pressClear: 1, frost: 0, gpuAlpha: 1, thumbOpacity: 0 });

    // 2. 落位尾段交叉窗口（pressClear = 0.08）：frost 已 >= 0.92，静息丸就位、GPU 平滑淡出
    const tail = computeHandoffEnvelope(0.08, 0, true);
    expect(tail.frost).toBeCloseTo(0.92, 3);
    expect(tail.thumbOpacity).toBe(1);
    expect(tail.gpuAlpha).toBeGreaterThan(0);
    expect(tail.gpuAlpha).toBeLessThan(1);

    // 3. 归零静止态：GPU 退场（0% GPU）、frost = 1、thumbOpacity = 1
    const settled = computeHandoffEnvelope(0, 0, true);
    expect(settled).toEqual({ pressClear: 0, frost: 1, gpuAlpha: 0, thumbOpacity: 1 });

    // 4. 几何严格收敛：静止时 lensRect === thumbRect；支持外部拉伸与轨道钳位（阶段 2 MobileBottomDock）
    const restBox = resolveRenderedLensBox({
      x: 120,
      y: 4,
      w: 100,
      h: 44,
      scaleX: 1,
      scaleY: 1,
      liftRatio: 0,
      jellyEnergy: 0,
      trackW: 320,
      trackH: 52,
    });
    expect(restBox.centerX).toBe(170);
    expect(restBox.centerY).toBe(26);
    expect(restBox.halfW).toBe(50);
    expect(restBox.halfH).toBe(22);
    expect(restBox.envelope.gpuAlpha).toBe(0);

    const clampedBox = resolveRenderedLensBox({
      x: 0,
      y: 0,
      w: 100,
      h: 52,
      scaleX: 1.2,
      scaleY: 1.3,
      liftRatio: 1,
      jellyEnergy: 0,
      trackW: 300,
      trackH: 52,
      caps: { clampToTrackBounds: true },
    });
    expect(clampedBox.halfH).toBeLessThanOrEqual(26);
    expect(clampedBox.centerX - clampedBox.halfW).toBeGreaterThanOrEqual(0);
  });

  it('resolveMaxActiveGlContexts 与原生高 DPI 清晰度（支持 Retina 2x 与移动端 3x）', () => {
    expect(MAX_ACTIVE_GL_CONTEXTS_DESKTOP).toBe(8);
    expect(MAX_ACTIVE_GL_CONTEXTS_MOBILE).toBe(3);
    expect(resolveMaxActiveGlContexts({ os: 'macos', formFactor: 'desktop' })).toBe(8);
    expect(resolveMaxActiveGlContexts({ os: 'ios', formFactor: 'mobile' })).toBe(3);
    expect(resolveMaxActiveGlContexts({ os: 'android', formFactor: 'mobile' })).toBe(3);
    expect(MAX_ACTIVE_GL_CONTEXTS).toBe(8);

    expect(MAX_SHARED_OVERLAY_DPR).toBe(3);
    expect(resolveSharedOverlayDpr(2)).toBe(2);
    expect(resolveSharedOverlayDpr(2.625)).toBe(2.625);
    expect(resolveSharedOverlayDpr(3)).toBe(3);
    expect(resolveSharedOverlayDpr(4)).toBe(3);
    expect(resolveSharedOverlayDpr(0.5)).toBe(1);

    expect(shouldPreferCssDropletEngine({ os: 'android' })).toBe(true);
    expect(shouldPreferCssDropletEngine({ os: 'android', variant: 'control' })).toBe(true);
    expect(shouldPreferCssDropletEngine({ os: 'android', variant: 'dock', lensMode: 'tab' })).toBe(
      false,
    );
    expect(shouldPreferCssDropletEngine({ os: 'ios' })).toBe(false);
    expect(shouldPreferCssDropletEngine({ os: 'macos' })).toBe(false);
  });

  it('computeSafeBleed 在窄屏与贴边滚动容器严格钳位水平溢血，防止横向滚动条', () => {
    const mobileDockBleed = computeSafeBleed(
      { left: 12, right: 348, top: 760, bottom: 820, width: 336, height: 60 },
      360,
      'dock',
      'horizontal',
    );
    expect(mobileDockBleed).toEqual({
      bleedLeft: 12,
      bleedRight: 12,
      bleedTop: 28,
      bleedBottom: 28,
    });

    const navRect = { left: 0, right: 255, top: 64, bottom: 508, width: 255, height: 444 };
    const trackRect = { left: 12, right: 243, top: 76, bottom: 496, width: 231, height: 420 };
    const clamped = computeSafeBleed(trackRect, 1220, 'control', 'vertical', navRect);
    expect(clamped).toEqual({ bleedLeft: 12, bleedRight: 12, bleedTop: 12, bleedBottom: 12 });
  });

  it('无 WebGL2 自动退化，可用 WebGL2 正常绘制、支持丢失恢复且热路径零 gl.getError()', () => {
    const fallbackRenderer = new SharedLiquidGlassGlRenderer({
      createOverlayCanvas: () => createCanvasWithMockGl(null),
    });
    const fallbackEngine = new LiquidGlassGlEngine(null, { sharedRenderer: fallbackRenderer });
    expect(fallbackEngine.ensureAcquired(true)).toBe(false);
    expect(fallbackEngine.engine).toBe('css-fallback');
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
    expect(engine.prewarmPipeline(460, 280)).toBe(true);
    expect(glCanvas.width).toBeGreaterThanOrEqual(460);

    const dummySource = document.createElement('canvas');
    dummySource.width = 360;
    dummySource.height = 100;
    expect(engine.uploadDualTextures(dummySource, dummySource)).toBe(true);
    expect(engine.renderFrame(createSampleFrame())).toBe(true);
    expect(tracker.drawArraysCalls).toBe(2);
    expect(tracker.getErrorSpy).not.toHaveBeenCalled();

    const lostEvt = new Event('webglcontextlost', { cancelable: true });
    glCanvas.dispatchEvent(lostEvt);
    expect(lostEvt.defaultPrevented).toBe(true);
    expect(engine.engine).toBe('css-fallback');

    glCanvas.dispatchEvent(new Event('webglcontextrestored'));
    expect(restoredSpy).toHaveBeenCalledTimes(1);
    expect(engine.engine).toBe('webgl2');

    engine.destroy();
    sharedRenderer.dispose();
    expect(sharedRenderer.getActiveContextCount()).toBe(0);
  });

  it('pinned 纹理槽位在超额 LRU 驱逐时保持存活，跨控件共享唯一 WebGL2 上下文与紧凑 scissor', () => {
    const overlayCanvas = document.createElement('canvas');
    const tracker = createMockWebGl2Context({ canvas: overlayCanvas });
    const compileSpy = vi.spyOn(tracker.gl, 'compileShader');
    const scissorSpy = vi.spyOn(tracker.gl, 'scissor');
    vi.spyOn(overlayCanvas, 'getContext').mockImplementation((contextId: string) =>
      contextId === 'webgl2' ? (tracker.gl as unknown as RenderingContext) : null,
    );

    const sharedRenderer = new SharedLiquidGlassGlRenderer({
      maxTextureSlots: 2,
      createOverlayCanvas: () => overlayCanvas,
    });
    const pinnedEngine = new LiquidGlassGlEngine(null, { sharedRenderer, pinned: true });
    const dummy = document.createElement('canvas');
    dummy.width = 200;
    dummy.height = 80;
    expect(pinnedEngine.uploadDualTextures(dummy, dummy)).toBe(true);
    pinnedEngine.setActive(false);

    for (let i = 0; i < 4; i += 1) {
      const transient = new LiquidGlassGlEngine(null, { sharedRenderer, pinned: false });
      expect(transient.uploadSingleTexture(dummy)).toBe(true);
      expect(transient.renderFrame(createSampleFrame({ overlayLeftCss: 20 + i * 10 }))).toBe(true);
      expect(sharedRenderer.getTextureSlotCount()).toBeLessThanOrEqual(2);
      expect(pinnedEngine.hasTextures).toBe(true);
      transient.destroy();
    }

    expect(sharedRenderer.getActiveContextCount()).toBe(1);
    expect(compileSpy).toHaveBeenCalledTimes(2);
    expect(scissorSpy).toHaveBeenCalledTimes(4);
    expect(isPinnedLiquidSlot({ slotName: 'main-nav-listen', variant: 'control' })).toBe(true);
    expect(isPinnedLiquidSlot({ slotName: 'main-nav-debug', variant: 'control' })).toBe(false);
    expect(isPinnedLiquidSlot({ slotName: 'mobile-bottom-dock', variant: 'dock' })).toBe(true);

    pinnedEngine.destroy();
    sharedRenderer.dispose();
  });

  it('computeDropletScissorBox 按透镜包络与滚动容器 clipRect 精确裁切，且颜色解析与预乘上传合规', () => {
    const box = computeDropletScissorBox(
      createSampleFrame({
        canvasWidthCss: 400,
        canvasHeightCss: 100,
        dropletCenterX: 100,
        dropletCenterY: 50,
        dropletHalfW: 30,
        dropletHalfH: 15,
        overlayLeftCss: 100,
        overlayTopCss: 200,
        clipRect: { left: 150, top: 200, right: 240, bottom: 300 },
      }),
      2,
      0,
      56,
      800,
      256,
    );
    expect(box.x).toBe(100);
    expect(box.w).toBe(180);
    expect(box.h).toBeGreaterThan(0);

    const parsedHex = parseCssColorToRgb01('#0062d1');
    expect(parsedHex[1]).toBeCloseTo(0x62 / 255, 3);
    const parsedRgba = parseCssColorToRgba01('rgba(255, 255, 255, 0.14)');
    expect(parsedRgba[3]).toBeCloseTo(0.14, 3);

    const tracker = createMockWebGl2Context();
    const pixelStoreSpy = vi.spyOn(tracker.gl, 'pixelStorei');
    const canvas = createCanvasWithMockGl(tracker);
    const renderer = new SharedLiquidGlassGlRenderer({ createOverlayCanvas: () => canvas });
    const engine = new LiquidGlassGlEngine(null, { sharedRenderer: renderer });
    const validCanvas = document.createElement('canvas');
    validCanvas.width = 240;
    validCanvas.height = 100;
    expect(engine.uploadSingleTexture(validCanvas)).toBe(true);
    expect(pixelStoreSpy).toHaveBeenCalledWith(tracker.gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);

    engine.setActive(false);
    expect(renderer.releaseInactivePanelTextures()).toBe(1);
    expect(renderer.getTextureSlotCount()).toBe(0);
    engine.destroy();
    renderer.dispose();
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
        if (id >= 1 && id <= queue.length) queue[id - 1] = null;
      }),
    );

    try {
      const firstCb = vi.fn();
      const cancelFirst = scheduleDoubleRafTask(firstCb);
      queue[0]?.(16);
      expect(firstCb).not.toHaveBeenCalled();
      cancelFirst();
      queue[1]?.(32);
      expect(firstCb).not.toHaveBeenCalled();

      const coalescedCb = vi.fn();
      scheduleDoubleRafTask(coalescedCb);
      queue[queue.length - 1]?.(48);
      expect(coalescedCb).not.toHaveBeenCalled();
      queue[queue.length - 1]?.(64);
      expect(coalescedCb).toHaveBeenCalledTimes(1);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
