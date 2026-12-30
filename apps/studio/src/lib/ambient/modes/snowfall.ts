import type { ThemeBaseScheme } from '../../types';
import {
  type AmbientModePlugin,
  type AmbientParticle,
  type AmbientParticleKind,
  type AmbientSpawnContext,
  pickItem,
  randRange,
} from '../types';

export function snowPalette(scheme: ThemeBaseScheme): readonly string[] {
  return scheme === 'light'
    ? ['#5c98cd', '#78add9', '#6b8fae', '#88b6dc']
    : ['#e8f5ff', '#cfe8ff', '#b8deff', '#ffffff'];
}

export function createSnowParticle(ctx: AmbientSpawnContext, initial: boolean): AmbientParticle {
  const { rng, width, height, scheme, maxAlpha } = ctx;
  const roll = rng();
  const layer: 0 | 1 | 2 = roll < 0.42 ? 0 : roll < 0.78 ? 1 : 2;
  const kind: AmbientParticleKind =
    layer === 0 ? 'snow-bokeh' : layer === 1 ? 'snow-fluff' : 'snow-crystal';
  const color = pickItem(rng, snowPalette(scheme));
  const secondary = scheme === 'light' ? '#93c5fd' : '#7dd3fc';

  const size =
    layer === 0
      ? randRange(rng, 2.2, 4.4)
      : layer === 1
        ? randRange(rng, 3.2, 5.8)
        : randRange(rng, 5.4, 9.6);
  const vy =
    layer === 0
      ? randRange(rng, 14, 26)
      : layer === 1
        ? randRange(rng, 26, 44)
        : randRange(rng, 40, 68);
  const baseAlpha =
    (layer === 0
      ? randRange(rng, 0.24, 0.44)
      : layer === 1
        ? randRange(rng, 0.42, 0.68)
        : randRange(rng, 0.56, 0.86)) * maxAlpha;

  return {
    kind,
    layer,
    x: randRange(rng, -20, width + 20),
    y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -42, -8),
    vx: randRange(rng, -7, 10),
    vy,
    size,
    baseAlpha,
    alpha: baseAlpha,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: layer === 2 ? randRange(rng, -0.65, 0.65) : randRange(rng, -0.2, 0.2),
    swayAmp: layer === 0 ? randRange(rng, 8, 16) : randRange(rng, 14, 30),
    swayFreq: randRange(rng, 0.55, 1.35),
    phase: randRange(rng, 0, Math.PI * 2),
    flipPhase: 0,
    flipSpeed: 0,
    color,
    secondaryColor: secondary,
  };
}

export const snowfallPlugin: AmbientModePlugin = {
  id: 'snowfall',
  baseParticleCount: 56,
  createParticle: createSnowParticle,
  respawnParticle(p, config, rng) {
    p.x = randRange(rng, -16, config.width + 16);
    p.y = randRange(rng, -36, -8);
  },
};
