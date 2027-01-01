import type { AmbientParticle } from '../ambient';
import type { TheaterSpriteKind } from '../easter-eggs/index';
import {
  drawFourPointStar,
  drawLeafShape,
  drawMusicNoteShape,
  drawOsmanthusShape,
  drawPaperPlaneShape,
  drawSakuraPetalShape,
  drawSkyLanternShape,
  drawSnowCrystal,
  drawSoftHeartShape,
} from './shapes';
import type { BurstParticleShape } from './state';

function drawRadialGlow(
  ctx: CanvasRenderingContext2D,
  radius: number,
  stops: ReadonlyArray<readonly [number, string]>,
): void {
  const grad = ctx.createRadialGradient(0, 0, 0, 0, 0, radius);
  for (const [offset, color] of stops) grad.addColorStop(offset, color);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.arc(0, 0, radius, 0, Math.PI * 2);
  ctx.fill();
}

export function drawTheaterSpriteToAtlasCell(
  ctx: CanvasRenderingContext2D,
  kind: TheaterSpriteKind,
  color: string,
  secondaryColor: string,
  r: number,
  glyph?: string,
): void {
  switch (kind) {
    case 'firework-spark':
    case 'willow-ember':
    case 'candle-bokeh':
    case 'fairy-bulb':
    case 'neon-spark':
      drawRadialGlow(ctx, kind === 'fairy-bulb' || kind === 'candle-bokeh' ? r * 2.1 : r * 1.65, [
        [0, '#ffffff'],
        [0.28, color],
        [0.65, secondaryColor],
        [1, 'rgba(255,255,255,0)'],
      ]);
      break;

    case 'full-moon-disc': {
      const glow = ctx.createRadialGradient(0, 0, r * 0.7, 0, 0, r * 2.3);
      glow.addColorStop(0, color);
      glow.addColorStop(0.55, secondaryColor);
      glow.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = glow;
      ctx.beginPath();
      ctx.arc(0, 0, r * 2.3, 0, Math.PI * 2);
      ctx.fill();

      const disc = ctx.createRadialGradient(-r * 0.35, -r * 0.35, r * 0.1, 0, 0, r * 1.15);
      disc.addColorStop(0, '#fffbeb');
      disc.addColorStop(0.6, color);
      disc.addColorStop(1, secondaryColor);
      ctx.fillStyle = disc;
      ctx.beginPath();
      ctx.arc(0, 0, r * 1.12, 0, Math.PI * 2);
      ctx.fill();
      break;
    }

    case 'mist-puff': {
      const halo = r * 2.35;
      const grad = ctx.createRadialGradient(0, 0, 0, 0, 0, halo);
      grad.addColorStop(0, color);
      grad.addColorStop(0.5, secondaryColor);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.ellipse(0, 0, halo, halo * 0.56, 0, 0, Math.PI * 2);
      ctx.fill();
      break;
    }

    case 'sunbeam-ray': {
      const grad = ctx.createLinearGradient(0, -r * 2.2, 0, r * 2.2);
      grad.addColorStop(0, color);
      grad.addColorStop(0.5, secondaryColor);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.moveTo(-r * 0.55, -r * 2.2);
      ctx.lineTo(r * 0.55, -r * 2.2);
      ctx.lineTo(r * 1.45, r * 2.2);
      ctx.lineTo(-r * 1.45, r * 2.2);
      ctx.closePath();
      ctx.fill();
      break;
    }

    case 'ingot-glint': {
      const grad = ctx.createLinearGradient(-r, -r * 0.4, r, r * 0.6);
      grad.addColorStop(0, '#fef9c3');
      grad.addColorStop(0.5, color);
      grad.addColorStop(1, secondaryColor);
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.moveTo(-r * 0.95, 0);
      ctx.quadraticCurveTo(0, r * 0.72, r * 0.95, 0);
      ctx.lineTo(r * 0.58, r * 0.68);
      ctx.lineTo(-r * 0.58, r * 0.68);
      ctx.closePath();
      ctx.fill();
      ctx.beginPath();
      ctx.ellipse(0, -r * 0.08, r * 0.44, r * 0.28, 0, Math.PI, Math.PI * 2);
      ctx.fill();
      break;
    }

    case 'kongming-mini':
      drawSkyLanternShape(ctx, r, color, secondaryColor);
      break;
    case 'osmanthus-bloom':
      drawOsmanthusShape(ctx, r, color, secondaryColor);
      break;
    case 'magpie-feather':
    case 'bamboo-sweep':
      drawLeafShape(ctx, r, color, secondaryColor, true);
      break;
    case 'snow-crystal-bright':
      drawSnowCrystal(ctx, r, color, secondaryColor);
      break;
    case 'bat-silhouette':
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.moveTo(0, -r * 0.25);
      ctx.quadraticCurveTo(-r * 0.55, -r * 0.95, -r * 1.25, -r * 0.15);
      ctx.quadraticCurveTo(-r * 0.7, r * 0.15, -r * 0.3, r * 0.45);
      ctx.lineTo(0, r * 0.18);
      ctx.lineTo(r * 0.3, r * 0.45);
      ctx.quadraticCurveTo(r * 0.7, r * 0.15, r * 1.25, -r * 0.15);
      ctx.quadraticCurveTo(r * 0.55, -r * 0.95, 0, -r * 0.25);
      ctx.closePath();
      ctx.fill();
      break;

    case 'spirit-flame': {
      const grad = ctx.createRadialGradient(0, r * 0.15, 0, 0, 0, r * 1.4);
      grad.addColorStop(0, '#fef08a');
      grad.addColorStop(0.45, color);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.moveTo(0, -r * 1.25);
      ctx.bezierCurveTo(r * 0.9, -r * 0.2, r * 0.7, r * 0.9, 0, r * 0.95);
      ctx.bezierCurveTo(-r * 0.7, r * 0.9, -r * 0.9, -r * 0.2, 0, -r * 1.25);
      ctx.closePath();
      ctx.fill();
      break;
    }

    case 'champagne-bubble': {
      const grad = ctx.createRadialGradient(-r * 0.3, -r * 0.3, 0, 0, 0, r);
      grad.addColorStop(0, '#ffffff');
      grad.addColorStop(0.5, color);
      grad.addColorStop(1, secondaryColor);
      ctx.fillStyle = grad;
      ctx.globalAlpha = 0.78;
      ctx.beginPath();
      ctx.arc(0, 0, r * 0.92, 0, Math.PI * 2);
      ctx.fill();
      break;
    }

    case 'maple-leaf': {
      const grad = ctx.createLinearGradient(0, -r, 0, r);
      grad.addColorStop(0, secondaryColor);
      grad.addColorStop(1, color);
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.moveTo(0, -r);
      ctx.lineTo(r * 0.24, -r * 0.32);
      ctx.lineTo(r * 0.85, -r * 0.48);
      ctx.lineTo(r * 0.48, r * 0.08);
      ctx.lineTo(r * 0.92, r * 0.3);
      ctx.lineTo(r * 0.24, r * 0.52);
      ctx.lineTo(0, r * 0.95);
      ctx.lineTo(-r * 0.24, r * 0.52);
      ctx.lineTo(-r * 0.92, r * 0.3);
      ctx.lineTo(-r * 0.48, r * 0.08);
      ctx.lineTo(-r * 0.85, -r * 0.48);
      ctx.lineTo(-r * 0.24, -r * 0.32);
      ctx.closePath();
      ctx.fill();
      break;
    }

    case 'rose-petal': {
      const grad = ctx.createLinearGradient(-r, -r, r, r);
      grad.addColorStop(0, secondaryColor);
      grad.addColorStop(1, color);
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.moveTo(0, r * 0.95);
      ctx.bezierCurveTo(-r * 0.95, r * 0.35, -r * 0.8, -r * 0.85, 0, -r * 0.92);
      ctx.bezierCurveTo(r * 0.8, -r * 0.85, r * 0.95, r * 0.35, 0, r * 0.95);
      ctx.closePath();
      ctx.fill();
      break;
    }

    case 'heart-prism-shard':
      drawSoftHeartShape(ctx, r * 1.1, color, secondaryColor);
      break;
    case 'vinyl-note':
      drawMusicNoteShape(ctx, r, color, 'eighth');
      break;
    case 'rainbow-bubble': {
      const grad = ctx.createRadialGradient(-r * 0.35, -r * 0.35, 0, 0, 0, r);
      grad.addColorStop(0, 'rgba(255,255,255,0.85)');
      grad.addColorStop(0.55, color);
      grad.addColorStop(0.85, secondaryColor);
      grad.addColorStop(1, 'rgba(255,255,255,0.2)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(0, 0, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = '#ffffff';
      ctx.lineWidth = 1.2;
      ctx.beginPath();
      ctx.arc(0, 0, r * 0.96, 0, Math.PI * 2);
      ctx.stroke();
      break;
    }
    case 'tiny-plane':
      drawPaperPlaneShape(ctx, r, color, secondaryColor);
      break;
    case 'matrix-token':
      ctx.fillStyle = color;
      ctx.font = `600 ${Math.round(r)}px ui-monospace, SFMono-Regular, Menlo, monospace`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(glyph ?? '01', 0, 0);
      break;
    case 'confetti-ribbon':
      ctx.fillStyle = color;
      ctx.fillRect(-r * 0.8, -r * 0.32, r * 1.6, r * 0.64);
      break;
    case 'four-star':
      ctx.fillStyle = color;
      drawFourPointStar(ctx, r);
      ctx.fill();
      break;
  }
}

export function drawParticleToAtlasCell(
  ctx: CanvasRenderingContext2D,
  p: AmbientParticle,
  canonicalSize: number,
): void {
  switch (p.kind) {
    case 'snow-bokeh':
    case 'snow-fluff':
    case 'sakura-dust':
    case 'lantern-glow':
    case 'firefly-orb':
    case 'ember-spark': {
      const halo =
        p.kind === 'snow-bokeh' || p.kind === 'lantern-glow' || p.kind === 'firefly-orb'
          ? canonicalSize * 2.2
          : canonicalSize * 1.45;
      drawRadialGlow(ctx, halo, [
        [0, p.color],
        [0.5, p.secondaryColor],
        [1, 'rgba(255,255,255,0)'],
      ]);
      break;
    }
    case 'sky-lantern':
      drawSkyLanternShape(ctx, canonicalSize, p.color, p.secondaryColor);
      break;
    case 'snow-crystal':
      drawSnowCrystal(ctx, canonicalSize, p.color, p.secondaryColor);
      break;
    case 'sakura-petal':
      drawSakuraPetalShape(ctx, canonicalSize, p.color, p.secondaryColor);
      break;
    case 'aurora-star':
    case 'festive-star':
    case 'galaxy-spark':
      ctx.fillStyle = p.color;
      drawFourPointStar(ctx, canonicalSize);
      ctx.fill();
      break;
    case 'music-note':
      drawMusicNoteShape(ctx, canonicalSize, p.color, p.noteStyle);
      break;
    case 'gold-confetti':
    case 'champagne-ribbon':
    case 'crimson-gold-ribbon': {
      ctx.fillStyle = p.color;
      const isRibbon = p.kind === 'champagne-ribbon' || p.kind === 'crimson-gold-ribbon';
      const w = isRibbon ? canonicalSize * 1.55 : canonicalSize;
      const h = isRibbon ? canonicalSize * 0.46 : canonicalSize * 0.62;
      ctx.fillRect(-w * 0.5, -h * 0.5, w, h);
      break;
    }
    case 'soft-heart':
      drawSoftHeartShape(ctx, canonicalSize, p.color, p.secondaryColor);
      break;
    case 'playful-bubble':
      ctx.strokeStyle = p.color;
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.arc(0, 0, canonicalSize, 0, Math.PI * 2);
      ctx.stroke();
      ctx.fillStyle = p.secondaryColor;
      ctx.globalAlpha = 0.55;
      ctx.beginPath();
      ctx.arc(-canonicalSize * 0.32, -canonicalSize * 0.32, canonicalSize * 0.22, 0, Math.PI * 2);
      ctx.fill();
      break;
    case 'paper-plane':
      drawPaperPlaneShape(ctx, canonicalSize, p.color, p.secondaryColor);
      break;
    case 'fresh-leaf':
      drawLeafShape(ctx, canonicalSize, p.color, p.secondaryColor, false);
      break;
    case 'bamboo-leaf':
      drawLeafShape(ctx, canonicalSize, p.color, p.secondaryColor, true);
      break;
    case 'osmanthus-petal':
      drawOsmanthusShape(ctx, canonicalSize, p.color, p.secondaryColor);
      break;
    case 'matrix-glyph':
      ctx.fillStyle = p.color;
      ctx.font = `600 ${Math.round(canonicalSize)}px ui-monospace, SFMono-Regular, Menlo, monospace`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(p.glyph ?? '01', 0, 0);
      break;
  }
}

export function drawBurstToAtlasCell(
  ctx: CanvasRenderingContext2D,
  shape: BurstParticleShape,
  color: string,
  canonicalSize: number,
): void {
  switch (shape) {
    case 'star':
      ctx.fillStyle = color;
      drawFourPointStar(ctx, canonicalSize);
      ctx.fill();
      break;
    case 'confetti':
      ctx.fillStyle = color;
      ctx.fillRect(
        -canonicalSize * 0.65,
        -canonicalSize * 0.34,
        canonicalSize * 1.3,
        canonicalSize * 0.68,
      );
      break;
    case 'spark':
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(0, 0, canonicalSize * 0.45, 0, Math.PI * 2);
      ctx.fill();
      break;
    case 'ring':
      ctx.strokeStyle = color;
      ctx.lineWidth = 2.0;
      ctx.beginPath();
      ctx.arc(0, 0, canonicalSize * 0.62, 0, Math.PI * 2);
      ctx.stroke();
      break;
  }
}
