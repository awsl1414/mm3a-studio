import type { ThemeBaseScheme } from '../../types';
import {
  type AmbientModePlugin,
  type AmbientParticle,
  type AmbientSpawnContext,
  pickItem,
  randRange,
} from '../types';

export function sakuraPalette(scheme: ThemeBaseScheme): readonly [string, string][] {
  return scheme === 'light'
    ? [
        ['#f472b6', '#fbcfe8'],
        ['#ec4899', '#f9a8d4'],
        ['#fb7185', '#fecdd3'],
      ]
    : [
        ['#fbcfe8', '#f472b6'],
        ['#fde2f3', '#ec4899'],
        ['#fecdd3', '#fb7185'],
      ];
}

export function createSakuraParticle(ctx: AmbientSpawnContext, initial: boolean): AmbientParticle {
  const { rng, width, height, scheme, maxAlpha } = ctx;
  const isDust = rng() < 0.28;
  const layer: 0 | 1 | 2 = isDust ? 0 : rng() < 0.55 ? 1 : 2;
  const [primary, secondary] = pickItem(rng, sakuraPalette(scheme));
  const baseAlpha =
    (isDust
      ? randRange(rng, 0.28, 0.5)
      : layer === 1
        ? randRange(rng, 0.52, 0.78)
        : randRange(rng, 0.68, 0.92)) * maxAlpha;

  return {
    kind: isDust ? 'sakura-dust' : 'sakura-petal',
    layer,
    x: initial ? randRange(rng, -30, width + 30) : randRange(rng, -width * 0.22, width * 0.95),
    y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -40, -10),
    vx: isDust ? randRange(rng, 10, 22) : randRange(rng, 18, 42),
    vy: isDust ? randRange(rng, 12, 24) : randRange(rng, 24, 52),
    size: isDust
      ? randRange(rng, 1.8, 3.6)
      : layer === 1
        ? randRange(rng, 5.5, 8.8)
        : randRange(rng, 8.5, 13.0),
    baseAlpha,
    alpha: baseAlpha,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -1.1, 1.1),
    swayAmp: randRange(rng, 14, 34),
    swayFreq: randRange(rng, 0.7, 1.5),
    phase: randRange(rng, 0, Math.PI * 2),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.2, 2.8),
    color: primary,
    secondaryColor: secondary,
  };
}

export const sakuraPetalsPlugin: AmbientModePlugin = {
  id: 'sakura-petals',
  baseParticleCount: 38,
  createParticle: createSakuraParticle,
  respawnParticle(p, config, rng) {
    if (rng() < 0.32) {
      p.x = randRange(rng, -24, -8);
      p.y = randRange(rng, -10, config.height * 0.65);
    } else {
      p.x = randRange(rng, -config.width * 0.15, config.width * 0.95);
      p.y = randRange(rng, -34, -8);
    }
  },
};
