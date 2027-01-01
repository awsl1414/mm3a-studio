import {
  type AmbientParticle,
  type AmbientParticleKind,
  type AuroraMeteor,
  type AuroraRibbon,
  ambientModeRegistry,
  clampNumber,
} from '../ambient';
import { defaultEasterEggDirector } from '../easter-eggs/index';
import {
  type AmbientSpriteAtlas,
  buildAmbientAtlasSignature,
  createAmbientSpriteAtlas,
} from './atlas';
import type { AmbientEngineState, BurstParticle } from './state';

const stateAtlasCache = new WeakMap<AmbientEngineState, AmbientSpriteAtlas | null>();

function resolveAtlasForFrame(
  ctx: CanvasRenderingContext2D,
  state: AmbientEngineState,
  dpr: number,
  providedAtlas?: AmbientSpriteAtlas | null,
): AmbientSpriteAtlas | null {
  if (typeof ctx.drawImage !== 'function') return null;
  const expectedSig = buildAmbientAtlasSignature(
    state.config,
    clampNumber(dpr, 1, 2),
    state.theater.showId,
  );
  if (providedAtlas && providedAtlas.signature === expectedSig) return providedAtlas;
  const cached = stateAtlasCache.get(state);
  if (cached && cached.signature === expectedSig) return cached;
  const created = createAmbientSpriteAtlas(state, dpr);
  stateAtlasCache.set(state, created);
  return created;
}

function drawAuroraRibbons(
  ctx: CanvasRenderingContext2D,
  ribbons: readonly AuroraRibbon[],
  width: number,
  height: number,
  atlas?: AmbientSpriteAtlas | null,
): void {
  const segments = 24;
  for (let rIdx = 0; rIdx < ribbons.length; rIdx++) {
    const ribbon = ribbons[rIdx];
    const baseY = height * ribbon.yRatio;
    const grad = atlas
      ? atlas.getOrCreateRibbonGradient(ctx, rIdx, ribbon, width, baseY)
      : (() => {
          const g = ctx.createLinearGradient(
            0,
            baseY - ribbon.thickness,
            width,
            baseY + ribbon.thickness,
          );
          g.addColorStop(0, ribbon.stops[0]);
          g.addColorStop(0.5, ribbon.stops[1]);
          g.addColorStop(1, ribbon.stops[2]);
          return g;
        })();

    ctx.save();
    ctx.globalAlpha = ribbon.alpha;
    ctx.fillStyle = grad;
    ctx.beginPath();
    for (let i = 0; i <= segments; i++) {
      const x = (width * i) / segments;
      const wave =
        Math.sin(x * ribbon.wavelength + ribbon.phase) * ribbon.amplitude +
        Math.cos(x * ribbon.wavelength * 0.55 - ribbon.phase * 0.7) * (ribbon.amplitude * 0.45);
      const y = baseY + wave - ribbon.thickness * 0.5;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    for (let i = segments; i >= 0; i--) {
      const x = (width * i) / segments;
      const wave =
        Math.sin(x * ribbon.wavelength + ribbon.phase) * ribbon.amplitude +
        Math.cos(x * ribbon.wavelength * 0.55 - ribbon.phase * 0.7) * (ribbon.amplitude * 0.45);
      ctx.lineTo(x, baseY + wave + ribbon.thickness * 0.5);
    }
    ctx.closePath();
    ctx.fill();
    ctx.restore();
  }
}

function drawMeteors(
  ctx: CanvasRenderingContext2D,
  meteors: readonly AuroraMeteor[],
  atlas?: AmbientSpriteAtlas | null,
): void {
  const canBlit = Boolean(atlas && typeof ctx.drawImage === 'function');
  for (const m of meteors) {
    const speed = Math.hypot(m.vx, m.vy) || 1;
    const nx = m.vx / speed;
    const ny = m.vy / speed;
    const alpha = Math.sin(clampNumber(m.age / m.maxAge, 0, 1) * Math.PI) * 0.82;

    if (canBlit && atlas) {
      const cell = atlas.getMeteorSprite(m.color);
      if (cell) {
        ctx.save();
        ctx.translate(m.x, m.y);
        ctx.rotate(Math.atan2(ny, nx));
        ctx.globalAlpha = alpha;
        ctx.drawImage(
          atlas.surface as CanvasImageSource,
          cell.sx,
          cell.sy,
          cell.sw,
          cell.sh,
          -m.length,
          -6,
          m.length + 8,
          12,
        );
        ctx.restore();
        continue;
      }
    }

    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.strokeStyle = m.color;
    ctx.lineWidth = 1.8;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(m.x, m.y);
    ctx.lineTo(m.x - nx * m.length, m.y - ny * m.length);
    ctx.stroke();
    ctx.restore();
  }
}

function particleUsesVerticalFlip(kind: AmbientParticleKind): boolean {
  return (
    kind === 'sakura-petal' ||
    kind === 'fresh-leaf' ||
    kind === 'bamboo-leaf' ||
    kind === 'osmanthus-petal' ||
    kind === 'gold-confetti' ||
    kind === 'champagne-ribbon' ||
    kind === 'crimson-gold-ribbon'
  );
}

function resolveParticleFlipScale(p: AmbientParticle): number {
  const absCos = Math.abs(Math.cos(p.flipPhase));
  switch (p.kind) {
    case 'sakura-petal':
      return 0.28 + 0.72 * absCos;
    case 'fresh-leaf':
    case 'bamboo-leaf':
      return 0.35 + 0.65 * absCos;
    case 'osmanthus-petal':
      return 0.45 + 0.55 * absCos;
    default:
      return 0.25 + 0.75 * absCos;
  }
}

function drawAmbientParticle(
  ctx: CanvasRenderingContext2D,
  p: AmbientParticle,
  vuBoost: number,
  atlas?: AmbientSpriteAtlas | null,
): void {
  const cell = atlas?.getParticleSprite(p);
  if (atlas && cell) {
    const effectiveSize = p.kind === 'firefly-orb' ? p.size * (1 + vuBoost * 0.45) : p.size;
    const drawExtent = cell.logicalSize * (effectiveSize / cell.canonicalSize);
    const half = drawExtent * 0.5;
    ctx.save();
    ctx.translate(p.x, p.y);
    if (p.rotation !== 0) ctx.rotate(p.rotation);
    if (particleUsesVerticalFlip(p.kind)) ctx.scale(1, resolveParticleFlipScale(p));
    ctx.globalAlpha = p.alpha;
    ctx.drawImage(
      atlas.surface as CanvasImageSource,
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
    return;
  }
  ctx.save();
  ctx.translate(p.x, p.y);
  ctx.rotate(p.rotation);
  ctx.globalAlpha = p.alpha;
  ctx.fillStyle = p.color;
  ctx.beginPath();
  ctx.arc(0, 0, Math.max(1.5, p.size * 0.55), 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawBurstParticles(
  ctx: CanvasRenderingContext2D,
  burstParticles: readonly BurstParticle[],
  atlas?: AmbientSpriteAtlas | null,
): void {
  for (const bp of burstParticles) {
    const cell = atlas?.getBurstSprite(bp.shape, bp.color);
    if (atlas && cell) {
      const drawExtent = cell.logicalSize * (bp.size / cell.canonicalSize);
      const half = drawExtent * 0.5;
      ctx.save();
      ctx.translate(bp.x, bp.y);
      ctx.rotate(bp.rotation);
      if (bp.shape === 'confetti') ctx.scale(1, 0.25 + 0.75 * Math.abs(Math.cos(bp.flipPhase)));
      ctx.globalAlpha = bp.alpha;
      ctx.drawImage(
        atlas.surface as CanvasImageSource,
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
      continue;
    }
    ctx.save();
    ctx.translate(bp.x, bp.y);
    ctx.rotate(bp.rotation);
    ctx.globalAlpha = bp.alpha;
    ctx.fillStyle = bp.color;
    ctx.beginPath();
    ctx.arc(0, 0, Math.max(1.5, bp.size * 0.48), 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
}

export function renderAmbientFrame(
  ctx: CanvasRenderingContext2D,
  state: AmbientEngineState,
  dpr = 1,
  providedAtlas?: AmbientSpriteAtlas | null,
): void {
  const { width, height, effect, scheme } = state.config;
  const atlas = resolveAtlasForFrame(ctx, state, dpr, providedAtlas);
  ctx.save();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);

  if (effect !== 'off') {
    if (state.ribbons.length > 0) drawAuroraRibbons(ctx, state.ribbons, width, height, atlas);
    if (state.meteors.length > 0) drawMeteors(ctx, state.meteors, atlas);
    const plugin = ambientModeRegistry.get(effect);
    const vuBoost = plugin?.vuReactive ? state.smoothedVu : 0;
    for (const p of state.particles) drawAmbientParticle(ctx, p, vuBoost, atlas);
  }

  if (defaultEasterEggDirector.isActive(state.theater)) {
    defaultEasterEggDirector.render(ctx, state.theater, atlas, width, height, scheme);
  }

  if (state.burstParticles.length > 0) drawBurstParticles(ctx, state.burstParticles, atlas);
  ctx.restore();
}
