import { type SharedLiquidGlassGlRenderer, sharedLiquidGlassRenderer } from './renderer';
import type { LiquidGlassFrameParams, OpticalEngineKind } from './types';

/**
 * 单控件 WebGL2 光学渲染内核：统一委托全局单例直出覆层 `sharedLiquidGlassRenderer`。
 */
export class LiquidGlassGlEngine {
  private readonly sharedRenderer: SharedLiquidGlassGlRenderer;
  private readonly ownerToken = {};
  private readonly onContextRestored?: () => void;
  private readonly onEngineStateChange?: (engine: OpticalEngineKind, ready: boolean) => void;
  private pinned: boolean;
  private destroyed = false;
  private contextLost = false;
  private texturesUploaded = false;
  private _engine: OpticalEngineKind = 'css-fallback';
  private _ready = false;
  private _glErrors = 0;

  constructor(
    _canvas?: HTMLCanvasElement | null,
    options?: {
      sharedRenderer?: SharedLiquidGlassGlRenderer;
      pinned?: boolean;
      onContextRestored?: () => void;
      onEngineStateChange?: (engine: OpticalEngineKind, ready: boolean) => void;
    },
  ) {
    this.sharedRenderer = options?.sharedRenderer ?? sharedLiquidGlassRenderer;
    this.pinned = options?.pinned ?? false;
    this.onContextRestored = options?.onContextRestored;
    this.onEngineStateChange = options?.onEngineStateChange;

    this.sharedRenderer.registerListener(this.ownerToken, {
      onContextLost: () => {
        if (this.destroyed) return;
        this.texturesUploaded = false;
        this.contextLost = true;
        this._engine = 'css-fallback';
        this._ready = false;
        this.onEngineStateChange?.('css-fallback', false);
      },
      onContextRestored: () => {
        if (this.destroyed) return;
        this.contextLost = false;
        this.texturesUploaded = false;
        this.ensureAcquired(false);
        this.onContextRestored?.();
      },
    });
    if (this.sharedRenderer.isReady()) {
      this._engine = 'webgl2';
      this._ready = true;
    }
  }

  get engine(): OpticalEngineKind {
    return this._engine;
  }

  get ready(): boolean {
    return this._ready;
  }

  get glErrors(): number {
    return this._glErrors;
  }

  get hasTextures(): boolean {
    return this.texturesUploaded && this.sharedRenderer.hasUploadedTextures(this.ownerToken);
  }

  isSharedPipelineWarm(): boolean {
    return this.sharedRenderer.isPipelineWarm();
  }

  isReadyAndAcquired(): boolean {
    if (this.destroyed || this.contextLost) return false;
    if (!this.sharedRenderer.isReady()) return false;
    if (!this._ready || this._engine !== 'webgl2') {
      this._engine = 'webgl2';
      this._ready = true;
    }
    return true;
  }

  hasOtherActiveSlots(): boolean {
    return this.sharedRenderer.hasAnyActiveOwner(this.ownerToken);
  }

  setPinned(pinned: boolean): void {
    this.pinned = pinned;
    this.sharedRenderer.setPinned(this.ownerToken, pinned);
  }

  ensureAcquired(active = false): boolean {
    if (this.destroyed || this.contextLost) return false;
    const ok = this.sharedRenderer.ensureReady();
    if (ok) {
      this.sharedRenderer.markActive(this.ownerToken, active);
      this.sharedRenderer.setPinned(this.ownerToken, this.pinned);
    }
    const nextEngine: OpticalEngineKind = ok ? 'webgl2' : 'css-fallback';
    const changed = this._engine !== nextEngine || this._ready !== ok;
    this._engine = nextEngine;
    this._ready = ok;
    if (changed) {
      this.onEngineStateChange?.(nextEngine, ok);
    }
    return ok;
  }

  setActive(active: boolean): void {
    this.sharedRenderer.markActive(this.ownerToken, active);
  }

  releaseTextures(): boolean {
    if (this.destroyed) return false;
    this.texturesUploaded = false;
    return this.sharedRenderer.releaseOwnerTextures(this.ownerToken);
  }

  releaseBackingStore(): boolean {
    if (this.destroyed) return false;
    this.setActive(false);
    return this.releaseTextures();
  }

  prewarmPipeline(targetWidthPx?: number, targetHeightPx?: number): boolean {
    if (this.destroyed || this.contextLost) return false;
    const ok = this.sharedRenderer.prewarmPipeline(this.ownerToken, targetWidthPx, targetHeightPx);
    if (ok) {
      const changed = this._engine !== 'webgl2' || !this._ready;
      this._engine = 'webgl2';
      this._ready = true;
      if (changed) this.onEngineStateChange?.('webgl2', true);
    }
    return ok;
  }

  uploadDualTextures(inactiveSource: TexImageSource, activeSource: TexImageSource): boolean {
    if (!this.ensureAcquired(true)) return false;
    const ok = this.sharedRenderer.uploadDualTextures(
      this.ownerToken,
      inactiveSource,
      activeSource,
      this.pinned,
    );
    if (ok) {
      this.texturesUploaded = true;
    } else {
      this._glErrors += 1;
    }
    return ok;
  }

  uploadSingleTexture(source: TexImageSource): boolean {
    if (!this.ensureAcquired(true)) return false;
    const ok = this.sharedRenderer.uploadSingleTexture(this.ownerToken, source, this.pinned);
    if (ok) {
      this.texturesUploaded = true;
    } else {
      this._glErrors += 1;
    }
    return ok;
  }

  renderFrame(params: LiquidGlassFrameParams): boolean {
    if (this.destroyed || this.contextLost) return false;
    if (!this.ensureAcquired(params.alpha > 0.001)) return false;
    const ok = this.sharedRenderer.renderDirectOverlay(this.ownerToken, params, this.pinned);
    if (!ok) this._glErrors += 1;
    return ok;
  }

  destroy(): void {
    if (this.destroyed) return;
    this.destroyed = true;
    this.sharedRenderer.unregisterOwner(this.ownerToken);
    this.texturesUploaded = false;
    this._ready = false;
  }
}
