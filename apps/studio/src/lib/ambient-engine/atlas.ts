import {
  type AmbientEngineConfig,
  type AmbientParticle,
  type AuroraRibbon,
  clampNumber,
} from '../ambient';
import {
  easterEggShowRegistry,
  type ShowId,
  type TheaterSpriteBlitter,
  type TheaterSpriteKind,
} from '../easter-eggs/index';
import {
  drawBurstToAtlasCell,
  drawParticleToAtlasCell,
  drawTheaterSpriteToAtlasCell,
} from './atlas-draw';
import type { AmbientEngineState, BurstParticleShape } from './state';

const ATLAS_CELL_LOGICAL_SIZE = 64;
const ATLAS_COLS = 16;
const ATLAS_ROWS = 12;
const ATLAS_MAX_CELLS = ATLAS_COLS * ATLAS_ROWS;
const ATLAS_CANONICAL_SIZE = 12;

export interface SpriteAtlasCell {
  readonly sx: number;
  readonly sy: number;
  readonly sw: number;
  readonly sh: number;
  readonly logicalSize: number;
  readonly canonicalSize: number;
}

export interface SpriteAtlasSurface {
  width: number;
  height: number;
  getContext: (
    contextId: '2d',
  ) => CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null;
}

export type SpriteAtlasSurfaceFactory = (
  width: number,
  height: number,
) => SpriteAtlasSurface | null;

function defaultSpriteSurfaceFactory(width: number, height: number): SpriteAtlasSurface | null {
  if (typeof OffscreenCanvas !== 'undefined') {
    try {
      const offscreen = new OffscreenCanvas(width, height);
      if (offscreen.getContext('2d')) return offscreen as unknown as SpriteAtlasSurface;
    } catch {
      // 回退至标准 HTMLCanvasElement
    }
  }
  if (typeof document !== 'undefined') {
    try {
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      if (canvas.getContext('2d')) return canvas;
    } catch {
      return null;
    }
  }
  return null;
}

/** 双层共享离屏纹理图集管理器：主循环 100% 走 `ctx.drawImage`，零逐帧渐变与文字光栅化。 */
export class AmbientSpriteAtlas implements TheaterSpriteBlitter {
  readonly dpr: number;
  readonly surface: SpriteAtlasSurface;
  readonly signature: string;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly cells = new Map<string, SpriteAtlasCell>();
  private readonly ribbonGradients = new Map<string, CanvasGradient>();
  private ribbonGradientOwnerCtx: CanvasRenderingContext2D | null = null;
  private nextSlot = 0;

  constructor(
    dpr: number,
    signature: string,
    surface: SpriteAtlasSurface,
    ctx: CanvasRenderingContext2D,
  ) {
    this.dpr = dpr;
    this.signature = signature;
    this.surface = surface;
    this.ctx = ctx;
  }

  get bakedCount(): number {
    return this.cells.size;
  }

  private allocateCell(
    key: string,
    drawFn: (ctx: CanvasRenderingContext2D) => void,
  ): SpriteAtlasCell | null {
    const existing = this.cells.get(key);
    if (existing) return existing;
    if (this.nextSlot >= ATLAS_MAX_CELLS) return null;

    const slot = this.nextSlot;
    this.nextSlot += 1;
    const col = slot % ATLAS_COLS;
    const row = Math.floor(slot / ATLAS_COLS);
    const cellPx = Math.round(ATLAS_CELL_LOGICAL_SIZE * this.dpr);
    const sx = col * cellPx;
    const sy = row * cellPx;

    this.ctx.save();
    this.ctx.setTransform(this.dpr, 0, 0, this.dpr, sx, sy);
    this.ctx.clearRect(0, 0, ATLAS_CELL_LOGICAL_SIZE, ATLAS_CELL_LOGICAL_SIZE);
    this.ctx.translate(ATLAS_CELL_LOGICAL_SIZE * 0.5, ATLAS_CELL_LOGICAL_SIZE * 0.5);
    drawFn(this.ctx);
    this.ctx.restore();

    const cell: SpriteAtlasCell = {
      sx,
      sy,
      sw: cellPx,
      sh: cellPx,
      logicalSize: ATLAS_CELL_LOGICAL_SIZE,
      canonicalSize: ATLAS_CANONICAL_SIZE,
    };
    this.cells.set(key, cell);
    return cell;
  }

  getParticleSprite(p: AmbientParticle): SpriteAtlasCell | null {
    const key = `${p.kind}|${p.color}|${p.secondaryColor}|${p.glyph ?? ''}|${p.noteStyle ?? ''}`;
    return this.allocateCell(key, (ctx) => drawParticleToAtlasCell(ctx, p, ATLAS_CANONICAL_SIZE));
  }

  getTheaterSprite(
    kind: TheaterSpriteKind,
    color: string,
    secondaryColor: string,
    glyph?: string,
  ): SpriteAtlasCell | null {
    const key = `theater|${kind}|${color}|${secondaryColor}|${glyph ?? ''}`;
    return this.allocateCell(key, (ctx) =>
      drawTheaterSpriteToAtlasCell(ctx, kind, color, secondaryColor, ATLAS_CANONICAL_SIZE, glyph),
    );
  }

  blitTheaterSprite(
    ctx: CanvasRenderingContext2D,
    kind: TheaterSpriteKind,
    x: number,
    y: number,
    size: number,
    alpha: number,
    color: string,
    secondaryColor: string,
    options?: { rotation?: number; scaleY?: number; glyph?: string },
  ): boolean {
    if (typeof ctx.drawImage !== 'function') return false;
    const cell = this.getTheaterSprite(kind, color, secondaryColor, options?.glyph);
    if (!cell) return false;
    const drawExtent = cell.logicalSize * (size / cell.canonicalSize);
    const half = drawExtent * 0.5;
    ctx.save();
    ctx.translate(x, y);
    if (options?.rotation) ctx.rotate(options.rotation);
    if (options?.scaleY !== undefined) ctx.scale(1, options.scaleY);
    ctx.globalAlpha = clampNumber(alpha, 0, 1);
    ctx.drawImage(
      this.surface as CanvasImageSource,
      cell.sx,
      cell.sy,
      cell.sw,
      cell.sh,
      -half,
      -half,
      drawExtent,
      drawExtent,
    );
    ctx.restore();
    return true;
  }

  getBurstSprite(shape: BurstParticleShape, color: string): SpriteAtlasCell | null {
    return this.allocateCell(`burst|${shape}|${color}`, (ctx) =>
      drawBurstToAtlasCell(ctx, shape, color, ATLAS_CANONICAL_SIZE),
    );
  }

  getMeteorSprite(color: string): SpriteAtlasCell | null {
    return this.allocateCell(`meteor|${color}`, (ctx) => {
      const halfSpan = ATLAS_CELL_LOGICAL_SIZE * 0.44;
      const headX = halfSpan - 3;
      const grad = ctx.createLinearGradient(headX, 0, -halfSpan, 0);
      grad.addColorStop(0, color);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.strokeStyle = grad;
      ctx.lineWidth = 2.0;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(headX, 0);
      ctx.lineTo(-halfSpan, 0);
      ctx.stroke();
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(headX, 0, 2.2, 0, Math.PI * 2);
      ctx.fill();
    });
  }

  prebakeForState(state: AmbientEngineState): void {
    for (const p of state.particles) this.getParticleSprite(p);
    if (state.config.effect === 'starlight-aurora') {
      this.getMeteorSprite(state.config.scheme === 'light' ? '#0284c7' : '#e0f2fe');
    }
    for (const bp of state.burstParticles) this.getBurstSprite(bp.shape, bp.color);
    if (state.theater.showId) {
      const plugin = easterEggShowRegistry.get(state.theater.showId);
      if (plugin) {
        for (const seed of plugin.getAtlasSeedSprites(state.config.scheme)) {
          this.getTheaterSprite(seed.kind, seed.color, seed.secondaryColor, seed.glyph);
        }
      }
      for (const tp of state.theater.particles) {
        this.getTheaterSprite(tp.kind, tp.color, tp.secondaryColor, tp.glyph);
      }
    }
  }

  getOrCreateRibbonGradient(
    ctx: CanvasRenderingContext2D,
    ribbonIndex: number,
    ribbon: AuroraRibbon,
    width: number,
    baseY: number,
  ): CanvasGradient {
    if (this.ribbonGradientOwnerCtx !== ctx) {
      this.ribbonGradients.clear();
      this.ribbonGradientOwnerCtx = ctx;
    }
    const key = `${ribbonIndex}|${Math.round(width)}|${Math.round(baseY)}|${ribbon.thickness}|${ribbon.stops.join(',')}`;
    const cached = this.ribbonGradients.get(key);
    if (cached) return cached;
    const grad = ctx.createLinearGradient(
      0,
      baseY - ribbon.thickness,
      width,
      baseY + ribbon.thickness,
    );
    grad.addColorStop(0, ribbon.stops[0]);
    grad.addColorStop(0.5, ribbon.stops[1]);
    grad.addColorStop(1, ribbon.stops[2]);
    if (this.ribbonGradients.size >= 16) this.ribbonGradients.clear();
    this.ribbonGradients.set(key, grad);
    return grad;
  }
}

export function buildAmbientAtlasSignature(
  config: AmbientEngineConfig,
  dpr: number,
  showId: ShowId | null = null,
): string {
  return `${config.effect}|${config.scheme}|${config.festival ?? 'none'}|${showId ?? 'none'}|${dpr.toFixed(2)}`;
}

export function createAmbientSpriteAtlas(
  state: AmbientEngineState,
  dpr = 1,
  surfaceFactory: SpriteAtlasSurfaceFactory = defaultSpriteSurfaceFactory,
): AmbientSpriteAtlas | null {
  const safeDpr = clampNumber(dpr, 1, 2);
  const cellPx = Math.round(ATLAS_CELL_LOGICAL_SIZE * safeDpr);
  const surface = surfaceFactory(ATLAS_COLS * cellPx, ATLAS_ROWS * cellPx);
  if (!surface) return null;
  const ctx = surface.getContext('2d') as CanvasRenderingContext2D | null;
  if (!ctx) return null;

  const atlas = new AmbientSpriteAtlas(
    safeDpr,
    buildAmbientAtlasSignature(state.config, safeDpr, state.theater.showId),
    surface,
    ctx,
  );
  atlas.prebakeForState(state);
  return atlas;
}
