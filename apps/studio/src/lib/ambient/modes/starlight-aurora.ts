import {
  type AmbientLayerMutableState,
  type AmbientModePlugin,
  type AmbientParticle,
  type AmbientSpawnContext,
  type AuroraRibbon,
  pickItem,
  type RandomSource,
  randRange,
} from '../types';

function createAuroraRibbons(ctx: AmbientSpawnContext): AuroraRibbon[] {
  const { scheme, maxAlpha } = ctx;
  const alphaBoost = scheme === 'light' ? 0.52 : 0.85;
  const base = maxAlpha * 0.32 * alphaBoost;
  if (scheme === 'light') {
    return [
      {
        yRatio: 0.17,
        amplitude: 26,
        thickness: 112,
        wavelength: 0.0042,
        speed: 0.3,
        phase: 0.4,
        alpha: base,
        stops: ['#0ea5e9', '#8b5cf6', '#f59e0b'],
      },
      {
        yRatio: 0.28,
        amplitude: 32,
        thickness: 92,
        wavelength: 0.0054,
        speed: -0.22,
        phase: 2.1,
        alpha: base * 0.82,
        stops: ['#38bdf8', '#c084fc', '#fb7185'],
      },
    ];
  }
  return [
    {
      yRatio: 0.16,
      amplitude: 28,
      thickness: 122,
      wavelength: 0.004,
      speed: 0.32,
      phase: 0.2,
      alpha: base,
      stops: ['#38bdf8', '#a78bfa', '#fbbf24'],
    },
    {
      yRatio: 0.27,
      amplitude: 34,
      thickness: 102,
      wavelength: 0.0052,
      speed: -0.24,
      phase: 1.9,
      alpha: base * 0.84,
      stops: ['#22d3ee', '#818cf8', '#f472b6'],
    },
    {
      yRatio: 0.11,
      amplitude: 20,
      thickness: 80,
      wavelength: 0.0066,
      speed: 0.18,
      phase: 3.7,
      alpha: base * 0.6,
      stops: ['#67e8f9', '#c4b5fd', '#fde68a'],
    },
  ];
}

function createAuroraStar(ctx: AmbientSpawnContext): AmbientParticle {
  const { rng, width, height, scheme, maxAlpha } = ctx;
  const layer: 0 | 1 | 2 = rng() < 0.55 ? 0 : rng() < 0.88 ? 1 : 2;
  const palette =
    scheme === 'light'
      ? ['#0284c7', '#7c3aed', '#d97706']
      : ['#e0f2fe', '#c4b5fd', '#fde68a', '#ffffff'];
  const baseAlpha = randRange(rng, 0.3, 0.78) * maxAlpha;
  return {
    kind: 'aurora-star',
    layer,
    x: randRange(rng, 10, width - 10),
    y: randRange(rng, 8, height * 0.78),
    vx: randRange(rng, -2.2, 2.2),
    vy: randRange(rng, -1.6, 1.6),
    size: layer === 2 ? randRange(rng, 3.0, 4.8) : randRange(rng, 1.2, 2.6),
    baseAlpha,
    alpha: baseAlpha,
    rotation: randRange(rng, 0, Math.PI),
    rotationSpeed: randRange(rng, -0.22, 0.22),
    swayAmp: 0,
    swayFreq: randRange(rng, 0.9, 2.2),
    phase: randRange(rng, 0, Math.PI * 2),
    flipPhase: 0,
    flipSpeed: 0,
    color: pickItem(rng, palette),
    secondaryColor: scheme === 'light' ? '#38bdf8' : '#7dd3fc',
  };
}

function spawnMeteor(state: AmbientLayerMutableState, rng: RandomSource): void {
  const { width, height, scheme } = state.config;
  const fromLeft = rng() < 0.72;
  const x = fromLeft
    ? randRange(rng, width * 0.05, width * 0.65)
    : randRange(rng, width * 0.35, width * 0.95);
  const y = randRange(rng, height * 0.03, height * 0.28);
  const speed = randRange(rng, 420, 620);
  const angle = fromLeft ? randRange(rng, 0.38, 0.58) : Math.PI - randRange(rng, 0.38, 0.58);
  state.meteors.push({
    x,
    y,
    vx: Math.cos(angle) * speed,
    vy: Math.sin(angle) * speed,
    length: randRange(rng, 68, 124),
    age: 0,
    maxAge: randRange(rng, 0.55, 0.95),
    color: scheme === 'light' ? '#0284c7' : '#e0f2fe',
  });
}

export const starlightAuroraPlugin: AmbientModePlugin = {
  id: 'starlight-aurora',
  baseParticleCount: 44,
  createParticle: (ctx) => createAuroraStar(ctx),
  createRibbons: createAuroraRibbons,
  stepExtras(state, dt, rng) {
    const { width, height } = state.config;
    state.meteorCooldownSec -= dt;
    if (state.meteorCooldownSec <= 0 && state.meteors.length < 2) {
      spawnMeteor(state, rng);
      state.meteorCooldownSec = randRange(rng, 3.6, 8.2);
    }
    for (let i = state.meteors.length - 1; i >= 0; i--) {
      const m = state.meteors[i];
      m.age += dt;
      m.x += m.vx * dt;
      m.y += m.vy * dt;
      if (m.age >= m.maxAge || m.x < -160 || m.x > width + 160 || m.y > height + 160) {
        state.meteors.splice(i, 1);
      }
    }
  },
};
