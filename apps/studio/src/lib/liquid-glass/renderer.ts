import { LENS_OPTICS } from './optical-constants';
import { bindDropletUniforms, computeDropletScissorBox, type SharedTextureSlot } from './scissor';
import {
  compileShader,
  createLinearClampTexture,
  getLoseContextExt,
  LIQUID_GLASS_FRAGMENT_SHADER,
  LIQUID_GLASS_VERTEX_SHADER,
  setUnpackPremultiplyAlpha,
  uploadTextureInPlaceOrAllocate,
} from './shaders';
import {
  type GlUniformLocations,
  type LiquidGlassFrameParams,
  MAX_SHARED_TEXTURE_SLOTS,
  resolveSharedOverlayDpr,
} from './types';

export { computeDropletScissorBox };

const SHARED_GL_MIN_WIDTH = 512;
const SHARED_GL_MIN_HEIGHT = 256;
const SHARED_GL_BUCKET_PX = 128;
const SHARED_GL_MAX_DIM = 4096;

interface SharedRendererListener {
  onContextLost: () => void;
  onContextRestored: () => void;
}

/**
 * 全局单例直出合成 WebGL2 液态光学覆层渲染器：
 * 整页仅创建 1 个永久挂于 `document.body` 的 `position: fixed` WebGL2 `<canvas>`，
 * 着色器全生命周期仅编译 1 次，零 `drawImage` 离屏回读，原生高 DPI 清晰输出。
 */
export class SharedLiquidGlassGlRenderer {
  private readonly maxTextureSlots: number;
  private readonly createOverlayCanvas: () => HTMLCanvasElement | null;
  private overlayCanvas: HTMLCanvasElement | null = null;
  private gl: WebGL2RenderingContext | null = null;
  private program: WebGLProgram | null = null;
  private vao: WebGLVertexArrayObject | null = null;
  private uniforms: GlUniformLocations | null = null;
  private contextLost = false;
  private initialized = false;
  private pipelinePrewarmed = false;
  private seq = 0;
  private activeOverlayOwner: object | null = null;
  private overlayVisible = false;
  private lastOverlayDpr = 0;
  private lastOverlayTransform = '';
  private readonly textureSlots = new Map<object, SharedTextureSlot>();
  private readonly listeners = new Map<object, SharedRendererListener>();

  private readonly handleContextLost = (event: Event): void => {
    event.preventDefault();
    this.contextLost = true;
    this.initialized = false;
    this.pipelinePrewarmed = false;
    this.activeOverlayOwner = null;
    this.hideOverlayElement();
    this.gl = null;
    this.program = null;
    this.vao = null;
    this.uniforms = null;
    this.textureSlots.clear();
    for (const listener of this.listeners.values()) {
      listener.onContextLost();
    }
  };

  private readonly handleContextRestored = (): void => {
    this.contextLost = false;
    this.ensureReady();
    for (const listener of this.listeners.values()) {
      listener.onContextRestored();
    }
  };

  constructor(options?: {
    maxTextureSlots?: number;
    createOverlayCanvas?: () => HTMLCanvasElement | null;
  }) {
    this.maxTextureSlots = Math.max(2, options?.maxTextureSlots ?? MAX_SHARED_TEXTURE_SLOTS);
    this.createOverlayCanvas =
      options?.createOverlayCanvas ??
      (() => (typeof document !== 'undefined' ? document.createElement('canvas') : null));
  }

  getActiveContextCount(): number {
    return this.initialized && this.gl && !this.contextLost ? 1 : 0;
  }

  getTextureSlotCount(): number {
    return this.textureSlots.size;
  }

  getOverlayCanvas(): HTMLCanvasElement | null {
    return this.overlayCanvas;
  }

  isReady(): boolean {
    if (!this.initialized || !this.gl || !this.program || !this.uniforms || this.contextLost) {
      return false;
    }
    return !(typeof this.gl.isContextLost === 'function' && this.gl.isContextLost());
  }

  isPipelineWarm(): boolean {
    return this.isReady() && this.pipelinePrewarmed;
  }

  registerListener(owner: object, listener: SharedRendererListener): void {
    this.listeners.set(owner, listener);
  }

  private hideOverlayElement(): void {
    this.overlayVisible = false;
    if (this.overlayCanvas) {
      this.overlayCanvas.style.visibility = 'hidden';
      this.overlayCanvas.style.opacity = '0';
    }
  }

  hideOverlayForOwner(owner: object): void {
    if (this.activeOverlayOwner !== owner) return;
    this.activeOverlayOwner = null;
    this.hideOverlayElement();
  }

  unregisterOwner(owner: object): void {
    this.hideOverlayForOwner(owner);
    this.listeners.delete(owner);
    this.releaseOwnerTextures(owner);
  }

  releaseOwnerTextures(owner: object): boolean {
    this.hideOverlayForOwner(owner);
    const slot = this.textureSlots.get(owner);
    if (!slot) return false;
    this.textureSlots.delete(owner);
    if (this.gl && !this.contextLost) {
      const lost = typeof this.gl.isContextLost === 'function' && this.gl.isContextLost();
      if (!lost) {
        try {
          this.gl.deleteTexture(slot.texBack);
          this.gl.deleteTexture(slot.texFront);
        } catch {
          // 忽略上下文已失效时的纹理释放异常
        }
      }
    }
    return true;
  }

  releaseInactivePanelTextures(predicate?: (owner: object) => boolean): number {
    const victims: object[] = [];
    for (const slot of this.textureSlots.values()) {
      if (slot.active) continue;
      if (predicate ? predicate(slot.owner) : !slot.pinned) {
        victims.push(slot.owner);
      }
    }
    let released = 0;
    for (const owner of victims) {
      if (this.releaseOwnerTextures(owner)) released += 1;
    }
    return released;
  }

  hasAnyActiveOwner(excludeOwner?: object): boolean {
    for (const slot of this.textureSlots.values()) {
      if (slot.active && slot.owner !== excludeOwner) return true;
    }
    return false;
  }

  markActive(owner: object, active: boolean): void {
    const slot = this.textureSlots.get(owner);
    if (slot) {
      slot.active = active;
      slot.lastUsedSeq = ++this.seq;
    }
    if (!active) this.hideOverlayForOwner(owner);
  }

  setPinned(owner: object, pinned: boolean): void {
    const slot = this.textureSlots.get(owner);
    if (slot) slot.pinned = pinned;
  }

  hasUploadedTextures(owner: object): boolean {
    return Boolean(this.textureSlots.get(owner)?.hasTextures);
  }

  private configureOverlayCanvas(canvas: HTMLCanvasElement): void {
    canvas.setAttribute('aria-hidden', 'true');
    canvas.dataset.liquidDropletOverlay = '1';
    canvas.dataset.liquidDropletCanvas = '1';
    canvas.dataset.opticalEngine = 'webgl2';
    canvas.dataset.glReady = '0';
    canvas.dataset.glActive = '0';
    canvas.dataset.glErrors = '0';
    canvas.style.position = 'fixed';
    canvas.style.left = '0px';
    canvas.style.top = '0px';
    canvas.style.pointerEvents = 'none';
    canvas.style.zIndex = '9999';
    canvas.style.contain = 'strict';
    canvas.style.willChange = 'transform, opacity';
    canvas.style.visibility = 'hidden';
    canvas.style.opacity = '0';
    canvas.style.transform = 'translate3d(0px, 0px, 0)';
    this.lastOverlayTransform = 'translate3d(0px, 0px, 0)';
    this.overlayVisible = false;
    if (typeof document !== 'undefined' && document.body && !canvas.parentElement) {
      document.body.appendChild(canvas);
    }
  }

  ensureReady(): boolean {
    if (this.isReady()) return true;
    if (this.contextLost) return false;

    if (!this.overlayCanvas) {
      const created = this.createOverlayCanvas();
      if (!created) return false;
      created.width = SHARED_GL_MIN_WIDTH;
      created.height = SHARED_GL_MIN_HEIGHT;
      const initDpr = resolveSharedOverlayDpr();
      created.style.width = `${(SHARED_GL_MIN_WIDTH / initDpr).toFixed(2)}px`;
      created.style.height = `${(SHARED_GL_MIN_HEIGHT / initDpr).toFixed(2)}px`;
      this.lastOverlayDpr = initDpr;
      this.configureOverlayCanvas(created);
      created.addEventListener('webglcontextlost', this.handleContextLost, false);
      created.addEventListener('webglcontextrestored', this.handleContextRestored, false);
      this.overlayCanvas = created;
    }

    let gl: WebGL2RenderingContext | null = null;
    try {
      gl = this.overlayCanvas.getContext('webgl2', {
        alpha: true,
        antialias: false,
        depth: false,
        stencil: false,
        premultipliedAlpha: true,
        preserveDrawingBuffer: false,
        powerPreference: 'high-performance',
      });
    } catch {
      gl = null;
    }

    if (!gl || (typeof gl.isContextLost === 'function' && gl.isContextLost())) return false;

    const vs = compileShader(gl, gl.VERTEX_SHADER, LIQUID_GLASS_VERTEX_SHADER);
    if (!vs) return false;
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, LIQUID_GLASS_FRAGMENT_SHADER);
    if (!fs) {
      gl.deleteShader(vs);
      return false;
    }

    const program = gl.createProgram();
    if (!program) {
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      return false;
    }

    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);

    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      gl.deleteProgram(program);
      return false;
    }

    const loc = (name: string) => gl.getUniformLocation(program, name);
    this.gl = gl;
    this.program = program;
    this.vao = typeof gl.createVertexArray === 'function' ? gl.createVertexArray() : null;
    this.uniforms = {
      uBack: loc('uBack'),
      uFront: loc('uFront'),
      uCanvasSize: loc('uCanvasSize'),
      uCenter: loc('uCenter'),
      uHalf: loc('uHalf'),
      uUnit: loc('uUnit'),
      uDevicePx: loc('uDevicePx'),
      uCssPx: loc('uCssPx'),
      uRadius: loc('uRadius'),
      uBevel: loc('uBevel'),
      uBand: loc('uBand'),
      uFieldRadius: loc('uFieldRadius'),
      uEdgeBand: loc('uEdgeBand'),
      uBendCurve: loc('uBendCurve'),
      uRefract: loc('uRefract'),
      uMag: loc('uMag'),
      uDisp: loc('uDisp'),
      uFrost: loc('uFrost'),
      uStrength: loc('uStrength'),
      uRim: loc('uRim'),
      uRimWidth: loc('uRimWidth'),
      uFresnel: loc('uFresnel'),
      uInner: loc('uInner'),
      uTopRefl: loc('uTopRefl'),
      uTopBase: loc('uTopBase'),
      uCaustic: loc('uCaustic'),
      uShadow: loc('uShadow'),
      uShadowSoft: loc('uShadowSoft'),
      uShadowOffset: loc('uShadowOffset'),
      uLightDir: loc('uLightDir'),
      uLightMix: loc('uLightMix'),
      uSurface: loc('uSurface'),
      uColor: loc('uColor'),
      uRestBorder: loc('uRestBorder'),
      uGlow: loc('uGlow'),
      uTab: loc('uTab'),
      uTabPx: loc('uTabPx'),
      uIsDark: loc('uIsDark'),
      uIsVdsf: loc('uIsVdsf'),
      uAccentRgb: loc('uAccentRgb'),
      uAlpha: loc('uAlpha'),
    };
    this.initialized = true;
    this.pipelinePrewarmed = false;
    return true;
  }

  private evictOldestTextureSlot(): void {
    let victim: SharedTextureSlot | null = null;
    for (const pass of [0, 1, 2]) {
      for (const slot of this.textureSlots.values()) {
        if (pass === 0 && (slot.pinned || slot.active)) continue;
        if (pass === 1 && slot.active) continue;
        if (!victim || slot.lastUsedSeq < victim.lastUsedSeq) victim = slot;
      }
      if (victim) break;
    }
    if (!victim) return;
    this.textureSlots.delete(victim.owner);
    if (this.gl && !this.contextLost) {
      try {
        this.gl.deleteTexture(victim.texBack);
        this.gl.deleteTexture(victim.texFront);
      } catch {
        // 忽略上下文失效异常
      }
    }
  }

  private ensureTextureSlot(
    owner: object,
    options?: { active?: boolean; pinned?: boolean },
  ): SharedTextureSlot | null {
    if (!this.ensureReady() || !this.gl) return null;
    const existing = this.textureSlots.get(owner);
    if (existing) {
      existing.lastUsedSeq = ++this.seq;
      if (options?.active !== undefined) existing.active = options.active;
      if (options?.pinned !== undefined) existing.pinned = options.pinned;
      return existing;
    }

    if (this.textureSlots.size >= this.maxTextureSlots) {
      this.evictOldestTextureSlot();
    }

    const texBack = createLinearClampTexture(this.gl);
    const texFront = createLinearClampTexture(this.gl);
    if (!texBack || !texFront) {
      if (texBack) this.gl.deleteTexture(texBack);
      if (texFront) this.gl.deleteTexture(texFront);
      return null;
    }

    const slot: SharedTextureSlot = {
      owner,
      texBack,
      texFront,
      texBackWidth: 1,
      texBackHeight: 1,
      texFrontWidth: 1,
      texFrontHeight: 1,
      hasTextures: false,
      active: options?.active ?? false,
      pinned: options?.pinned ?? false,
      lastUsedSeq: ++this.seq,
    };
    this.textureSlots.set(owner, slot);
    return slot;
  }

  prewarmPipeline(owner: object, targetWidthPx?: number, targetHeightPx?: number): boolean {
    if (this.isPipelineWarm()) {
      this.ensureTextureSlot(owner, { active: false });
      return true;
    }
    const slot = this.ensureTextureSlot(owner, { active: false });
    if (!slot || !this.gl || !this.program || !this.uniforms || !this.overlayCanvas) return false;

    const gl = this.gl;
    try {
      const bucket = (raw: number | undefined, minVal: number) =>
        Math.min(
          SHARED_GL_MAX_DIM,
          Math.max(
            minVal,
            typeof raw === 'number' && Number.isFinite(raw)
              ? Math.ceil(raw / SHARED_GL_BUCKET_PX) * SHARED_GL_BUCKET_PX
              : minVal,
          ),
        );
      const desiredW = bucket(targetWidthPx, SHARED_GL_MIN_WIDTH);
      const desiredH = bucket(targetHeightPx, SHARED_GL_MIN_HEIGHT);
      if (this.overlayCanvas.width < desiredW || this.overlayCanvas.height < desiredH) {
        const nextW = Math.max(this.overlayCanvas.width, desiredW);
        const nextH = Math.max(this.overlayCanvas.height, desiredH);
        this.overlayCanvas.width = nextW;
        this.overlayCanvas.height = nextH;
        const safeDpr = Math.max(1, this.lastOverlayDpr || 1);
        this.overlayCanvas.style.width = `${(nextW / safeDpr).toFixed(2)}px`;
        this.overlayCanvas.style.height = `${(nextH / safeDpr).toFixed(2)}px`;
      }

      if (typeof gl.disable === 'function' && typeof gl.SCISSOR_TEST === 'number') {
        gl.disable(gl.SCISSOR_TEST);
      }
      gl.viewport(0, 0, 1, 1);
      gl.disable(gl.BLEND);
      gl.useProgram(this.program);
      if (this.vao) gl.bindVertexArray(this.vao);
      bindDropletUniforms(
        gl,
        this.uniforms,
        slot,
        {
          canvasWidthCss: 1,
          canvasHeightCss: 1,
          dpr: 1,
          unit: 0.5,
          dropletCenterX: 0.5,
          dropletCenterY: 0.5,
          dropletHalfW: 4,
          dropletHalfH: 4,
          cornerRadius: 4,
          alpha: 0.01,
          pressClear: 0.5,
          frost: 0.5,
          strength: 0.5,
          intensity: 'balanced',
          isDark: false,
          isVdsf: false,
          accentRgb: [0, 0.45, 0.86],
          restingThumbRgb: [1, 1, 1],
          surfaceRgb: [0.95, 0.95, 0.97],
          bevel: LENS_OPTICS.bevelOpen,
          edgeBand: LENS_OPTICS.edgeBand,
          bendCurve: LENS_OPTICS.bendCurve,
          refract: 12,
          magnify: 0.06,
          dispersion: 0.06,
          rim: 0.28,
          rimWidth: 1,
          fresnel: 0.02,
          inner: 0.05,
          topRefl: 0.15,
          topBase: 0.01,
          caustic: 0.04,
          shadow: 0.06,
          shadowSoftness: LENS_OPTICS.shadowSoftness,
          shadowOffset: LENS_OPTICS.shadowOffset,
        },
        1,
      );
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      this.pipelinePrewarmed = true;
      slot.active = false;
      return true;
    } catch {
      return false;
    }
  }

  uploadDualTextures(
    owner: object,
    backSource: TexImageSource,
    frontSource: TexImageSource,
    pinned: boolean,
  ): boolean {
    const slot = this.ensureTextureSlot(owner, { active: true, pinned });
    if (!slot || !this.gl) return false;
    try {
      // 启用预乘 Alpha 上传，确保 uFront 透明底抗锯齿文字与背景按 Porter-Duff Source-Over 零黑边合成
      setUnpackPremultiplyAlpha(this.gl, true);
      const nextBack = uploadTextureInPlaceOrAllocate(
        this.gl,
        this.gl.TEXTURE0,
        slot.texBack,
        backSource,
        slot.texBackWidth,
        slot.texBackHeight,
      );
      slot.texBackWidth = nextBack.width;
      slot.texBackHeight = nextBack.height;

      const nextFront = uploadTextureInPlaceOrAllocate(
        this.gl,
        this.gl.TEXTURE1,
        slot.texFront,
        frontSource,
        slot.texFrontWidth,
        slot.texFrontHeight,
      );
      slot.texFrontWidth = nextFront.width;
      slot.texFrontHeight = nextFront.height;

      slot.hasTextures = true;
      return true;
    } catch {
      return false;
    }
  }

  uploadSingleTexture(owner: object, source: TexImageSource, pinned: boolean): boolean {
    const slot = this.ensureTextureSlot(owner, { active: true, pinned });
    if (!slot || !this.gl) return false;
    try {
      setUnpackPremultiplyAlpha(this.gl, true);
      const nextBack = uploadTextureInPlaceOrAllocate(
        this.gl,
        this.gl.TEXTURE0,
        slot.texBack,
        source,
        slot.texBackWidth,
        slot.texBackHeight,
      );
      slot.texBackWidth = nextBack.width;
      slot.texBackHeight = nextBack.height;
      slot.hasTextures = true;
      return true;
    } catch {
      return false;
    }
  }

  renderDirectOverlay(owner: object, params: LiquidGlassFrameParams, pinned: boolean): boolean {
    if (params.alpha <= 0.001) {
      this.hideOverlayForOwner(owner);
      return true;
    }

    const slot = this.ensureTextureSlot(owner, { active: true, pinned });
    if (!slot || !this.gl || !this.program || !this.uniforms || !this.overlayCanvas) return false;

    const gl = this.gl;
    const overlayCanvas = this.overlayCanvas;
    const rawDpr = resolveSharedOverlayDpr(params.dpr);
    const maxCssDim = Math.max(1, params.canvasWidthCss, params.canvasHeightCss);
    const safeDpr = Math.min(rawDpr, SHARED_GL_MAX_DIM / maxCssDim);
    const pixelW = Math.max(
      1,
      Math.min(SHARED_GL_MAX_DIM, Math.round(params.canvasWidthCss * safeDpr)),
    );
    const pixelH = Math.max(
      1,
      Math.min(SHARED_GL_MAX_DIM, Math.round(params.canvasHeightCss * safeDpr)),
    );
    const neededW = Math.min(
      SHARED_GL_MAX_DIM,
      Math.max(
        overlayCanvas.width || SHARED_GL_MIN_WIDTH,
        Math.ceil(pixelW / SHARED_GL_BUCKET_PX) * SHARED_GL_BUCKET_PX,
      ),
    );
    const neededH = Math.min(
      SHARED_GL_MAX_DIM,
      Math.max(
        overlayCanvas.height || SHARED_GL_MIN_HEIGHT,
        Math.ceil(pixelH / SHARED_GL_BUCKET_PX) * SHARED_GL_BUCKET_PX,
      ),
    );

    if (
      overlayCanvas.width !== neededW ||
      overlayCanvas.height !== neededH ||
      Math.abs(this.lastOverlayDpr - safeDpr) > 0.0001
    ) {
      if (overlayCanvas.width !== neededW) overlayCanvas.width = neededW;
      if (overlayCanvas.height !== neededH) overlayCanvas.height = neededH;
      overlayCanvas.style.width = `${(neededW / safeDpr).toFixed(2)}px`;
      overlayCanvas.style.height = `${(neededH / safeDpr).toFixed(2)}px`;
      this.lastOverlayDpr = safeDpr;
    }

    const nextTransform = `translate3d(${(params.overlayLeftCss ?? 0).toFixed(2)}px, ${(params.overlayTopCss ?? 0).toFixed(2)}px, 0)`;
    if (nextTransform !== this.lastOverlayTransform) {
      this.lastOverlayTransform = nextTransform;
      overlayCanvas.style.transform = nextTransform;
    }

    this.activeOverlayOwner = owner;
    if (!this.overlayVisible) {
      this.overlayVisible = true;
      overlayCanvas.style.visibility = 'visible';
      overlayCanvas.style.opacity = '1';
    }

    const canScissor =
      typeof gl.scissor === 'function' &&
      typeof gl.enable === 'function' &&
      typeof gl.disable === 'function' &&
      typeof gl.SCISSOR_TEST === 'number';
    const glBottomY = Math.max(0, overlayCanvas.height - pixelH);
    if (canScissor) gl.disable(gl.SCISSOR_TEST);
    gl.disable(gl.BLEND);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    const scissor = computeDropletScissorBox(
      params,
      safeDpr,
      0,
      glBottomY,
      overlayCanvas.width,
      overlayCanvas.height,
    );
    if (scissor.w <= 0 || scissor.h <= 0) {
      this.hideOverlayElement();
      return true;
    }

    gl.viewport(0, glBottomY, pixelW, pixelH);
    if (canScissor) {
      gl.enable(gl.SCISSOR_TEST);
      gl.scissor(scissor.x, scissor.y, scissor.w, scissor.h);
    }

    gl.useProgram(this.program);
    if (this.vao) gl.bindVertexArray(this.vao);
    bindDropletUniforms(gl, this.uniforms, slot, params, safeDpr);
    // 严禁在热路径调用 gl.getError()，避免在 ANGLE Metal / WKWebView 触发同步管线屏障
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    this.pipelinePrewarmed = true;
    return true;
  }

  dispose(): void {
    this.activeOverlayOwner = null;
    this.hideOverlayElement();
    if (this.gl && !this.contextLost) {
      for (const slot of this.textureSlots.values()) {
        try {
          this.gl.deleteTexture(slot.texBack);
          this.gl.deleteTexture(slot.texFront);
        } catch {
          // 忽略上下文失效异常
        }
      }
      try {
        if (this.vao) this.gl.deleteVertexArray(this.vao);
        if (this.program) this.gl.deleteProgram(this.program);
        getLoseContextExt(this.gl)?.loseContext?.();
      } catch {
        // 忽略二次释放异常
      }
    }
    this.textureSlots.clear();
    this.listeners.clear();
    if (this.overlayCanvas) {
      this.overlayCanvas.removeEventListener('webglcontextlost', this.handleContextLost, false);
      this.overlayCanvas.removeEventListener(
        'webglcontextrestored',
        this.handleContextRestored,
        false,
      );
      this.overlayCanvas.remove();
      this.overlayCanvas = null;
    }
    this.gl = null;
    this.program = null;
    this.vao = null;
    this.uniforms = null;
    this.initialized = false;
    this.pipelinePrewarmed = false;
    this.contextLost = false;
    this.lastOverlayDpr = 0;
    this.lastOverlayTransform = '';
  }
}

export const sharedLiquidGlassRenderer = new SharedLiquidGlassGlRenderer();
