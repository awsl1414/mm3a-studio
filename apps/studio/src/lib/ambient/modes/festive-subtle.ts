import {
  type AmbientModePlugin,
  type AmbientParticle,
  type AmbientSpawnContext,
  clampNumber,
  pickItem,
  randRange,
} from '../types';
import { sakuraPalette } from './sakura-petals';
import { createSnowParticle } from './snowfall';

const SUBTLE_MATRIX_GLYPHS = ['0', '1', '01', '96k', '24b', 'Hz'] as const;

/**
 * 节日微光常驻层（Layer A）：
 * 仅释放低对比、轻柔克制的节日色系微粒，绝不在常驻背景层放置巨型月亮、蝙蝠或连发烟花遮挡画面；
 * 完整节日大片视觉演出统一归口 Layer B 一次性剧场（`lib/easter-eggs/`）。
 */
function createRestrainedFestiveParticle(
  ctx: AmbientSpawnContext,
  initial: boolean,
): AmbientParticle {
  const { rng, width, height, scheme, festival } = ctx;
  const subtleAlpha = ctx.maxAlpha * 0.78;
  const subtleCtx: AmbientSpawnContext = { ...ctx, maxAlpha: subtleAlpha };

  switch (festival) {
    case 'christmas': {
      if (rng() < 0.72) {
        return createSnowParticle(subtleCtx, initial);
      }
      const color = scheme === 'light' ? '#d97706' : '#fde047';
      const baseAlpha = randRange(rng, 0.36, 0.68) * subtleAlpha;
      return {
        kind: 'festive-star',
        layer: rng() < 0.6 ? 0 : 1,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 16, height - 16) : randRange(rng, -24, height * 0.55),
        vx: randRange(rng, -4, 4),
        vy: randRange(rng, 5, 13),
        size: randRange(rng, 2.8, 5.2),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.35, 0.35),
        swayAmp: randRange(rng, 5, 12),
        swayFreq: randRange(rng, 0.9, 1.8),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#f59e0b',
      };
    }

    case 'spring-festival': {
      const isWarmMote = rng() < 0.48;
      const color = isWarmMote
        ? scheme === 'light'
          ? '#dc2626'
          : '#f87171'
        : scheme === 'light'
          ? '#d97706'
          : '#fbbf24';
      const baseAlpha = randRange(rng, 0.34, 0.68) * subtleAlpha;
      return {
        kind: isWarmMote ? 'lantern-glow' : 'gold-confetti',
        layer: isWarmMote ? 0 : 1,
        x: randRange(rng, 12, width - 12),
        y: initial
          ? randRange(rng, -20, height + 20)
          : isWarmMote
            ? randRange(rng, height + 12, height + 40)
            : randRange(rng, -32, -8),
        vx: randRange(rng, -8, 10),
        vy: isWarmMote ? -randRange(rng, 8, 18) : randRange(rng, 16, 34),
        size: isWarmMote ? randRange(rng, 4.5, 8.5) : randRange(rng, 3.2, 5.4),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -1.1, 1.1),
        swayAmp: randRange(rng, 8, 18),
        swayFreq: randRange(rng, 0.65, 1.3),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.2, 2.4),
        color,
        secondaryColor: '#fde047',
      };
    }

    case 'lantern-festival': {
      const isMiniLantern = rng() < 0.45;
      const color = isMiniLantern
        ? scheme === 'light'
          ? '#ea580c'
          : '#fb923c'
        : scheme === 'light'
          ? '#d97706'
          : '#fde047';
      const baseAlpha = randRange(rng, 0.36, 0.68) * subtleAlpha;
      return {
        kind: isMiniLantern ? 'sky-lantern' : 'lantern-glow',
        layer: isMiniLantern ? 1 : 0,
        x: randRange(rng, 18, width - 18),
        y: initial ? randRange(rng, 0, height + 24) : randRange(rng, height + 14, height + 48),
        vx: randRange(rng, -5, 6),
        vy: -randRange(rng, 11, 22),
        size: isMiniLantern ? randRange(rng, 4.6, 7.6) : randRange(rng, 2.8, 5.6),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.1, 0.1),
        rotationSpeed: randRange(rng, -0.12, 0.12),
        swayAmp: randRange(rng, 8, 18),
        swayFreq: randRange(rng, 0.6, 1.2),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#fef08a',
      };
    }

    case 'new-year': {
      const isRibbon = rng() < 0.56;
      const colors =
        scheme === 'light' ? ['#d97706', '#ca8a04', '#0284c7'] : ['#fde68a', '#fbbf24', '#7dd3fc'];
      const baseAlpha = randRange(rng, 0.38, 0.7) * subtleAlpha;
      return {
        kind: isRibbon ? 'champagne-ribbon' : 'festive-star',
        layer: isRibbon ? 1 : 0,
        x: randRange(rng, -10, width + 10),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -36, -10),
        vx: randRange(rng, -8, 12),
        vy: isRibbon ? randRange(rng, 18, 36) : randRange(rng, 10, 20),
        size: isRibbon ? randRange(rng, 4.2, 7.2) : randRange(rng, 2.4, 4.4),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -1.2, 1.2),
        swayAmp: randRange(rng, 10, 22),
        swayFreq: randRange(rng, 0.7, 1.4),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.4, 2.6),
        color: pickItem(rng, colors),
        secondaryColor: '#f59e0b',
      };
    }

    case 'valentines':
    case '520-day': {
      const isHeart = rng() < 0.52;
      const [primary, secondary] = pickItem(rng, sakuraPalette(scheme));
      const baseAlpha = randRange(rng, 0.34, 0.64) * subtleAlpha;
      return {
        kind: isHeart ? 'soft-heart' : 'sakura-dust',
        layer: isHeart ? 1 : 0,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 0, height + 24) : randRange(rng, height + 10, height + 40),
        vx: randRange(rng, -6, 6),
        vy: -randRange(rng, 12, 26),
        size: isHeart ? randRange(rng, 4.2, 7.2) : randRange(rng, 1.8, 3.4),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.25, 0.25),
        rotationSpeed: randRange(rng, -0.3, 0.3),
        swayAmp: randRange(rng, 10, 20),
        swayFreq: randRange(rng, 0.75, 1.35),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: primary,
        secondaryColor: secondary,
      };
    }

    case 'april-fools': {
      const isBubble = rng() < 0.6;
      const palette =
        scheme === 'light'
          ? ['#0ea5e9', '#ec4899', '#8b5cf6', '#10b981']
          : ['#7dd3fc', '#f9a8d4', '#c4b5fd', '#6ee7b7'];
      const color = pickItem(rng, palette);
      const baseAlpha = randRange(rng, 0.34, 0.64) * subtleAlpha;
      return {
        kind: isBubble ? 'playful-bubble' : 'music-note',
        layer: rng() < 0.5 ? 0 : 1,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 0, height + 20) : randRange(rng, height + 10, height + 40),
        vx: randRange(rng, -9, 9),
        vy: -randRange(rng, 14, 30),
        size: isBubble ? randRange(rng, 4.0, 7.8) : randRange(rng, 6.0, 8.6),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.24, 0.24),
        rotationSpeed: randRange(rng, -0.45, 0.45),
        swayAmp: randRange(rng, 10, 22),
        swayFreq: randRange(rng, 0.85, 1.6),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#ffffff',
        noteStyle: rng() < 0.5 ? 'eighth' : 'beamed',
      };
    }

    case 'labor-day': {
      const isLeaf = rng() < 0.62;
      const leafColors =
        scheme === 'light' ? ['#16a34a', '#059669', '#65a30d'] : ['#86efac', '#4ade80', '#bef264'];
      const baseAlpha = randRange(rng, 0.34, 0.66) * subtleAlpha;
      return {
        kind: isLeaf ? 'fresh-leaf' : 'festive-star',
        layer: isLeaf ? 1 : 0,
        x: initial ? randRange(rng, -20, width + 20) : randRange(rng, -width * 0.15, width * 0.9),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -34, -8),
        vx: isLeaf ? randRange(rng, 11, 24) : randRange(rng, -4, 6),
        vy: isLeaf ? randRange(rng, 14, 28) : randRange(rng, 7, 14),
        size: isLeaf ? randRange(rng, 4.8, 8.2) : randRange(rng, 2.2, 4.2),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -0.65, 0.65),
        swayAmp: randRange(rng, 10, 22),
        swayFreq: randRange(rng, 0.65, 1.25),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 0.9, 2.0),
        color: isLeaf ? pickItem(rng, leafColors) : scheme === 'light' ? '#d97706' : '#fde68a',
        secondaryColor: isLeaf ? '#bbf7d0' : '#f59e0b',
      };
    }

    case 'childrens-day': {
      const isPlane = rng() < 0.36;
      const candyPalette =
        scheme === 'light'
          ? ['#0284c7', '#ec4899', '#f59e0b', '#10b981']
          : ['#7dd3fc', '#f9a8d4', '#fde047', '#6ee7b7'];
      const color = pickItem(rng, candyPalette);
      const baseAlpha = randRange(rng, 0.36, 0.68) * subtleAlpha;
      return {
        kind: isPlane ? 'paper-plane' : 'playful-bubble',
        layer: isPlane ? 1 : 0,
        x: initial
          ? randRange(rng, 0, width)
          : isPlane
            ? randRange(rng, -36, -10)
            : randRange(rng, 16, width - 16),
        y: initial
          ? randRange(rng, 12, height - 12)
          : isPlane
            ? randRange(rng, height * 0.14, height * 0.8)
            : randRange(rng, height + 10, height + 40),
        vx: isPlane ? randRange(rng, 34, 62) : randRange(rng, -8, 8),
        vy: isPlane ? -randRange(rng, 5, 14) : -randRange(rng, 14, 28),
        size: isPlane ? randRange(rng, 6.8, 10.2) : randRange(rng, 4.2, 8.2),
        baseAlpha,
        alpha: baseAlpha,
        rotation: isPlane ? -0.18 : 0,
        rotationSpeed: isPlane ? 0 : randRange(rng, -0.25, 0.25),
        swayAmp: isPlane ? 8 : randRange(rng, 10, 20),
        swayFreq: randRange(rng, 0.75, 1.4),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#ffffff',
      };
    }

    case 'dragon-boat': {
      const isBamboo = rng() < 0.68;
      const jadeColors =
        scheme === 'light' ? ['#059669', '#15803d', '#0d9488'] : ['#34d399', '#6ee7b7', '#5eead4'];
      const baseAlpha = randRange(rng, 0.34, 0.68) * subtleAlpha;
      return {
        kind: isBamboo ? 'bamboo-leaf' : 'sakura-dust',
        layer: isBamboo ? 1 : 0,
        x: initial ? randRange(rng, -24, width + 24) : randRange(rng, -width * 0.2, width * 0.9),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -34, -8),
        vx: isBamboo ? randRange(rng, 18, 36) : randRange(rng, 8, 18),
        vy: isBamboo ? randRange(rng, 16, 32) : randRange(rng, 8, 18),
        size: isBamboo ? randRange(rng, 6.8, 11.2) : randRange(rng, 1.8, 3.2),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.35, 0.8),
        rotationSpeed: randRange(rng, -0.5, 0.5),
        swayAmp: randRange(rng, 10, 22),
        swayFreq: randRange(rng, 0.6, 1.2),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 0.8, 1.8),
        color: pickItem(rng, jadeColors),
        secondaryColor: '#a7f3d0',
      };
    }

    case 'qixi': {
      const palette =
        scheme === 'light'
          ? ['#6366f1', '#7c3aed', '#db2777', '#0284c7']
          : ['#a5b4fc', '#c4b5fd', '#f9a8d4', '#7dd3fc'];
      const baseAlpha = randRange(rng, 0.34, 0.72) * subtleAlpha;
      const t = rng();
      const riverX = initial ? t * width : randRange(rng, -30, width * 0.8);
      const riverCenterY = height * (0.72 - t * 0.46);
      const riverY = initial
        ? clampNumber(riverCenterY + randRange(rng, -height * 0.22, height * 0.22), 10, height - 10)
        : randRange(rng, height * 0.35, height + 20);
      return {
        kind: 'galaxy-spark',
        layer: rng() < 0.5 ? 0 : 1,
        x: riverX,
        y: riverY,
        vx: randRange(rng, 11, 24),
        vy: -randRange(rng, 6, 16),
        size: randRange(rng, 2.0, 4.8),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.35, 0.35),
        swayAmp: randRange(rng, 5, 13),
        swayFreq: randRange(rng, 0.9, 1.9),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: pickItem(rng, palette),
        secondaryColor: '#e0e7ff',
      };
    }

    case 'mid-autumn': {
      const isPetal = rng() < 0.72;
      const colors =
        scheme === 'light' ? ['#d97706', '#ca8a04', '#ea580c'] : ['#fde68a', '#fbbf24', '#fcd34d'];
      const baseAlpha = randRange(rng, 0.36, 0.68) * subtleAlpha;
      return {
        kind: isPetal ? 'osmanthus-petal' : 'festive-star',
        layer: isPetal ? 1 : 0,
        x: randRange(rng, -20, width + 20),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -34, -8),
        vx: randRange(rng, 8, 20),
        vy: randRange(rng, 14, 28),
        size: isPetal ? randRange(rng, 3.6, 5.8) : randRange(rng, 2.2, 4.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -0.7, 0.7),
        swayAmp: randRange(rng, 10, 20),
        swayFreq: randRange(rng, 0.65, 1.25),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 0.85, 2.0),
        color: pickItem(rng, colors),
        secondaryColor: '#fef3c7',
      };
    }

    case 'national-day': {
      const isRibbon = rng() < 0.6;
      const colors =
        scheme === 'light'
          ? ['#dc2626', '#d97706', '#ef4444', '#f59e0b']
          : ['#f87171', '#fde047', '#fb7185', '#fbbf24'];
      const baseAlpha = randRange(rng, 0.36, 0.68) * subtleAlpha;
      return {
        kind: isRibbon ? 'crimson-gold-ribbon' : 'festive-star',
        layer: isRibbon ? 1 : 0,
        x: randRange(rng, -12, width + 12),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -36, -10),
        vx: randRange(rng, -10, 14),
        vy: isRibbon ? randRange(rng, 18, 36) : randRange(rng, 8, 18),
        size: isRibbon ? randRange(rng, 4.4, 7.6) : randRange(rng, 2.6, 4.8),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -1.2, 1.2),
        swayAmp: randRange(rng, 10, 22),
        swayFreq: randRange(rng, 0.75, 1.45),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.3, 2.6),
        color: pickItem(rng, colors),
        secondaryColor: '#fde047',
      };
    }

    case '1024-day': {
      const colors =
        scheme === 'light' ? ['#0284c7', '#0891b2', '#2563eb'] : ['#38bdf8', '#22d3ee', '#67e8f9'];
      const baseAlpha = randRange(rng, 0.22, 0.44) * subtleAlpha;
      return {
        kind: 'matrix-glyph',
        layer: rng() < 0.6 ? 0 : 1,
        x: randRange(rng, 14, width - 14),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -30, -8),
        vx: 0,
        vy: randRange(rng, 18, 36),
        size: randRange(rng, 9.5, 12.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: 0,
        rotationSpeed: 0,
        swayAmp: 0,
        swayFreq: randRange(rng, 0.7, 1.5),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: pickItem(rng, colors),
        secondaryColor: '#0ea5e9',
        glyph: pickItem(rng, SUBTLE_MATRIX_GLYPHS),
      };
    }

    case 'halloween': {
      const colors =
        scheme === 'light'
          ? ['#7c3aed', '#ea580c', '#9333ea', '#d97706']
          : ['#c084fc', '#fb923c', '#a855f7', '#fbbf24'];
      const baseAlpha = randRange(rng, 0.34, 0.64) * subtleAlpha;
      return {
        kind: 'ember-spark',
        layer: rng() < 0.55 ? 0 : 1,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 0, height + 20) : randRange(rng, height + 10, height + 38),
        vx: randRange(rng, -8, 8),
        vy: -randRange(rng, 14, 30),
        size: randRange(rng, 2.4, 4.8),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.6, 0.6),
        swayAmp: randRange(rng, 9, 20),
        swayFreq: randRange(rng, 0.8, 1.6),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: pickItem(rng, colors),
        secondaryColor: '#f97316',
      };
    }

    case null: {
      if (rng() < 0.72) {
        return createSnowParticle(subtleCtx, initial);
      }
      const baseAlpha = randRange(rng, 0.3, 0.6) * subtleAlpha;
      return {
        kind: 'festive-star',
        layer: rng() < 0.65 ? 0 : 1,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 16, height - 16) : randRange(rng, -24, height * 0.5),
        vx: randRange(rng, -3.5, 3.5),
        vy: randRange(rng, 5, 13),
        size: randRange(rng, 2.6, 4.8),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.3, 0.3),
        swayAmp: randRange(rng, 5, 11),
        swayFreq: randRange(rng, 0.75, 1.6),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: scheme === 'light' ? '#d97706' : '#fde68a',
        secondaryColor: '#f59e0b',
      };
    }
  }
}

export const festiveSubtlePlugin: AmbientModePlugin = {
  id: 'festive-seasonal',
  baseParticleCount: 38,
  createParticle: createRestrainedFestiveParticle,
  respawnParticle(p, config, rng) {
    const { width, height } = config;
    if (p.kind === 'paper-plane') {
      p.x = randRange(rng, -40, -10);
      p.y = randRange(rng, height * 0.14, height * 0.82);
      return;
    }
    if (p.kind === 'galaxy-spark') {
      p.x = randRange(rng, -24, width * 0.65);
      p.y = randRange(rng, height * 0.32, height + 20);
      return;
    }
    const rising =
      p.kind === 'lantern-glow' ||
      p.kind === 'sky-lantern' ||
      p.kind === 'soft-heart' ||
      p.kind === 'playful-bubble' ||
      p.kind === 'ember-spark';
    if (rising) {
      p.x = randRange(rng, 16, width - 16);
      p.y = randRange(rng, height + 10, height + 40);
      return;
    }
    if (
      p.kind === 'sakura-dust' ||
      p.kind === 'osmanthus-petal' ||
      p.kind === 'fresh-leaf' ||
      p.kind === 'bamboo-leaf'
    ) {
      if (rng() < 0.32) {
        p.x = randRange(rng, -24, -8);
        p.y = randRange(rng, -10, height * 0.65);
      } else {
        p.x = randRange(rng, -width * 0.15, width * 0.95);
        p.y = randRange(rng, -34, -8);
      }
      return;
    }
    p.x = randRange(rng, -16, width + 16);
    p.y = randRange(rng, -36, -8);
  },
};
