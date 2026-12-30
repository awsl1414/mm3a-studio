import type { ThemeBaseScheme } from '../../types';
import {
  type AmbientModePlugin,
  type AmbientParticle,
  type AmbientSpawnContext,
  pickItem,
  randRange,
} from '../types';

function fireflyPalette(scheme: ThemeBaseScheme): readonly [string, string][] {
  return scheme === 'light'
    ? [
        ['#0284c7', '#38bdf8'],
        ['#7c3aed', '#a78bfa'],
        ['#d97706', '#fbbf24'],
      ]
    : [
        ['#7dd3fc', '#38bdf8'],
        ['#c4b5fd', '#a78bfa'],
        ['#fde68a', '#f59e0b'],
      ];
}

function createFireflyParticle(ctx: AmbientSpawnContext, initial: boolean): AmbientParticle {
  const { rng, width, height, scheme, maxAlpha } = ctx;
  const isNote = rng() < 0.34;
  const layer: 0 | 1 | 2 = isNote ? (rng() < 0.5 ? 1 : 2) : rng() < 0.5 ? 0 : 1;
  const [primary, secondary] = pickItem(rng, fireflyPalette(scheme));
  const baseAlpha = (isNote ? randRange(rng, 0.4, 0.7) : randRange(rng, 0.34, 0.64)) * maxAlpha;

  return {
    kind: isNote ? 'music-note' : 'firefly-orb',
    layer,
    x: randRange(rng, 18, width - 18),
    y: initial ? randRange(rng, 16, height + 24) : randRange(rng, height + 10, height + 48),
    vx: randRange(rng, -5.5, 5.5),
    vy: isNote ? -randRange(rng, 16, 30) : -randRange(rng, 11, 25),
    size: isNote ? randRange(rng, 7.2, 10.8) : randRange(rng, 2.5, 5.4),
    baseAlpha,
    alpha: baseAlpha,
    rotation: randRange(rng, -0.2, 0.2),
    rotationSpeed: randRange(rng, -0.2, 0.2),
    swayAmp: randRange(rng, 10, 24),
    swayFreq: randRange(rng, 0.75, 1.6),
    phase: randRange(rng, 0, Math.PI * 2),
    flipPhase: 0,
    flipSpeed: 0,
    color: primary,
    secondaryColor: secondary,
    noteStyle: rng() < 0.55 ? 'eighth' : 'beamed',
  };
}

export const soundwaveFirefliesPlugin: AmbientModePlugin = {
  id: 'soundwave-fireflies',
  baseParticleCount: 34,
  vuReactive: true,
  createParticle: createFireflyParticle,
  respawnParticle(p, config, rng) {
    p.x = randRange(rng, 16, config.width - 16);
    p.y = randRange(rng, config.height + 10, config.height + 40);
  },
};
