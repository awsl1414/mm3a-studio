import type {
  AmbientEffectIntensity,
  AmbientVisualEffect,
  FestivalId,
  StudioThemeId,
  ThemeBaseScheme,
} from './types';

export type AmbientEffectMode = Exclude<AmbientVisualEffect, 'off'>;

export type BurstVariant = 'gift' | 'overdrive' | 'celebration' | 'festival';

export type AmbientParticleKind =
  | 'snow-bokeh'
  | 'snow-fluff'
  | 'snow-crystal'
  | 'sakura-petal'
  | 'sakura-dust'
  | 'aurora-star'
  | 'firefly-orb'
  | 'music-note'
  | 'festive-star'
  | 'lantern-glow'
  | 'sky-lantern'
  | 'gold-confetti'
  | 'champagne-ribbon'
  | 'crimson-gold-ribbon'
  | 'soft-heart'
  | 'playful-bubble'
  | 'paper-plane'
  | 'fresh-leaf'
  | 'bamboo-leaf'
  | 'galaxy-spark'
  | 'osmanthus-petal'
  | 'matrix-glyph'
  | 'ember-spark';

export type BurstParticleShape = 'star' | 'confetti' | 'spark' | 'ring';

export interface IntensityProfile {
  readonly densityScale: number;
  readonly maxAlpha: number;
  readonly speedScale: number;
}

/** 严控粒子密度与不透明度上限，确保任何档位下氛围层均通透克制、绝不遮挡正文阅读。 */
export const INTENSITY_PROFILES: Readonly<Record<AmbientEffectIntensity, IntensityProfile>> = {
  subtle: { densityScale: 0.55, maxAlpha: 0.42, speedScale: 0.86 },
  balanced: { densityScale: 1.0, maxAlpha: 0.68, speedScale: 1.0 },
  vivid: { densityScale: 1.42, maxAlpha: 0.84, speedScale: 1.12 },
};

export const BURST_PARTICLE_MIN = 28;
export const BURST_PARTICLE_MAX = 42;
export const BURST_MAX_LIFETIME_SEC = 1.6;
export const MAX_FRAME_DT_SEC = 0.05;

export interface AmbientEngineConfig {
  effect: AmbientVisualEffect;
  intensity: AmbientEffectIntensity;
  scheme: ThemeBaseScheme;
  themeId?: StudioThemeId;
  festival: FestivalId | null;
  width: number;
  height: number;
}

export interface PointerWindState {
  x: number;
  y: number;
  vx: number;
  vy: number;
  active: boolean;
}

export interface AmbientFrameInput {
  dtSec: number;
  vuLevel?: number;
  pointer?: PointerWindState | null;
}

export interface AmbientParticle {
  kind: AmbientParticleKind;
  /** 景深层级：0 = 远景柔焦，1 = 中景主层，2 = 近景精致前景 */
  layer: 0 | 1 | 2;
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  baseAlpha: number;
  alpha: number;
  rotation: number;
  rotationSpeed: number;
  swayAmp: number;
  swayFreq: number;
  phase: number;
  flipPhase: number;
  flipSpeed: number;
  color: string;
  secondaryColor: string;
  glyph?: string;
  noteStyle?: 'eighth' | 'beamed';
}

export interface AuroraRibbon {
  yRatio: number;
  amplitude: number;
  thickness: number;
  wavelength: number;
  speed: number;
  phase: number;
  alpha: number;
  stops: readonly [string, string, string];
}

export interface AuroraMeteor {
  x: number;
  y: number;
  vx: number;
  vy: number;
  length: number;
  age: number;
  maxAge: number;
  color: string;
}

export interface BurstParticle {
  shape: BurstParticleShape;
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  rotation: number;
  rotationSpeed: number;
  flipPhase: number;
  flipSpeed: number;
  age: number;
  maxAge: number;
  alpha: number;
  drag: number;
  gravity: number;
  color: string;
}

export interface AmbientEngineState {
  config: AmbientEngineConfig;
  elapsedSec: number;
  smoothedVu: number;
  particles: AmbientParticle[];
  ribbons: AuroraRibbon[];
  meteors: AuroraMeteor[];
  meteorCooldownSec: number;
  burstParticles: BurstParticle[];
}

export type RandomSource = () => number;

const MATRIX_GLYPHS = ['0', '1', '01', '10', '96k', '24b', 'dB', 'Hz'] as const;

const BURST_DEFAULT_COUNTS: Readonly<Record<BurstVariant, number>> = {
  gift: 36,
  overdrive: 42,
  celebration: 34,
  festival: 34,
};

function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

function randRange(rng: RandomSource, min: number, max: number): number {
  return min + (max - min) * rng();
}

function pick<T>(rng: RandomSource, list: readonly T[]): T {
  const idx = Math.min(list.length - 1, Math.floor(rng() * list.length));
  return list[idx];
}

function normalizeDimensions(width: number, height: number): { width: number; height: number } {
  return {
    width: Number.isFinite(width) && width > 0 ? width : 960,
    height: Number.isFinite(height) && height > 0 ? height : 640,
  };
}

function areaDensityFactor(width: number, height: number): number {
  const area = width * height;
  const baseline = 1100 * 720;
  return clamp(Math.sqrt(area / baseline), 0.45, 1.35);
}

function snowPalette(scheme: ThemeBaseScheme): readonly string[] {
  return scheme === 'light'
    ? ['#5c98cd', '#78add9', '#6b8fae', '#88b6dc']
    : ['#e8f5ff', '#cfe8ff', '#b8deff', '#ffffff'];
}

function sakuraPalette(scheme: ThemeBaseScheme): readonly [string, string][] {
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

/** 按全部 15 个经典节日返回专属星尘爆破配色，确保明暗双色系下均通透醒目。 */
export function festivalBurstPalette(
  festival: FestivalId,
  scheme: ThemeBaseScheme,
): readonly string[] {
  const light = scheme === 'light';
  switch (festival) {
    case 'new-year':
      return light
        ? ['#d97706', '#ca8a04', '#0284c7', '#f59e0b']
        : ['#fde68a', '#fbbf24', '#7dd3fc', '#fef3c7'];
    case 'spring-festival':
      return light
        ? ['#dc2626', '#d97706', '#ea580c', '#f59e0b']
        : ['#f87171', '#fde047', '#fb923c', '#fbbf24'];
    case 'lantern-festival':
      return light
        ? ['#ea580c', '#d97706', '#e11d48', '#f59e0b']
        : ['#fdba74', '#fde047', '#fb7185', '#fb923c'];
    case 'valentines':
    case '520-day':
      return light
        ? ['#db2777', '#e11d48', '#ec4899', '#a855f7']
        : ['#f9a8d4', '#fda4af', '#f472b6', '#e879f9'];
    case 'april-fools':
      return light
        ? ['#0ea5e9', '#ec4899', '#8b5cf6', '#10b981', '#f59e0b']
        : ['#7dd3fc', '#f9a8d4', '#c4b5fd', '#6ee7b7', '#fde047'];
    case 'labor-day':
      return light
        ? ['#16a34a', '#059669', '#d97706', '#0284c7']
        : ['#86efac', '#34d399', '#fde68a', '#7dd3fc'];
    case 'childrens-day':
      return light
        ? ['#0284c7', '#ec4899', '#f59e0b', '#10b981', '#8b5cf6']
        : ['#7dd3fc', '#f9a8d4', '#fde047', '#6ee7b7', '#c4b5fd'];
    case 'dragon-boat':
      return light
        ? ['#059669', '#15803d', '#0d9488', '#d97706']
        : ['#34d399', '#86efac', '#5eead4', '#fde68a'];
    case 'qixi':
      return light
        ? ['#6366f1', '#7c3aed', '#db2777', '#0284c7']
        : ['#a5b4fc', '#c4b5fd', '#f9a8d4', '#7dd3fc'];
    case 'mid-autumn':
      return light
        ? ['#d97706', '#ca8a04', '#b45309', '#f59e0b']
        : ['#fde68a', '#fbbf24', '#fef3c7', '#fcd34d'];
    case 'national-day':
      return light
        ? ['#dc2626', '#b91c1c', '#d97706', '#f59e0b']
        : ['#f87171', '#ef4444', '#fde047', '#fbbf24'];
    case '1024-day':
      return light
        ? ['#0284c7', '#0891b2', '#2563eb', '#0d9488']
        : ['#38bdf8', '#22d3ee', '#67e8f9', '#5eead4'];
    case 'halloween':
      return light
        ? ['#7c3aed', '#ea580c', '#9333ea', '#d97706']
        : ['#c084fc', '#fb923c', '#a855f7', '#fbbf24'];
    case 'christmas':
      return light
        ? ['#e11d48', '#d97706', '#059669', '#0284c7', '#f59e0b']
        : ['#fb7185', '#fde047', '#34d399', '#7dd3fc', '#f59e0b'];
  }
}

function burstPalette(
  variant: BurstVariant,
  scheme: ThemeBaseScheme,
  festival?: FestivalId | null,
): readonly string[] {
  if (festival) {
    return festivalBurstPalette(festival, scheme);
  }
  switch (variant) {
    case 'gift':
      return festivalBurstPalette('christmas', scheme);
    case 'overdrive':
      return scheme === 'light'
        ? ['#0284c7', '#7c3aed', '#db2777', '#d97706', '#2563eb']
        : ['#38bdf8', '#c084fc', '#f472b6', '#fbbf24', '#67e8f9'];
    case 'festival':
      return scheme === 'light'
        ? ['#dc2626', '#d97706', '#ec4899', '#0284c7', '#f59e0b']
        : ['#f87171', '#fcd34d', '#f9a8d4', '#7dd3fc', '#fbbf24'];
    case 'celebration':
      return scheme === 'light'
        ? ['#0ea5e9', '#ec4899', '#f59e0b', '#8b5cf6', '#10b981']
        : ['#7dd3fc', '#f9a8d4', '#fde68a', '#c4b5fd', '#6ee7b7'];
  }
}

function createSnowParticle(
  rng: RandomSource,
  width: number,
  height: number,
  scheme: ThemeBaseScheme,
  maxAlpha: number,
  initial: boolean,
): AmbientParticle {
  const roll = rng();
  const layer: 0 | 1 | 2 = roll < 0.42 ? 0 : roll < 0.78 ? 1 : 2;
  const kind: AmbientParticleKind =
    layer === 0 ? 'snow-bokeh' : layer === 1 ? 'snow-fluff' : 'snow-crystal';
  const colors = snowPalette(scheme);
  const color = pick(rng, colors);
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

function createSakuraParticle(
  rng: RandomSource,
  width: number,
  height: number,
  scheme: ThemeBaseScheme,
  maxAlpha: number,
  initial: boolean,
): AmbientParticle {
  const isDust = rng() < 0.28;
  const layer: 0 | 1 | 2 = isDust ? 0 : rng() < 0.55 ? 1 : 2;
  const [primary, secondary] = pick(rng, sakuraPalette(scheme));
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

function createAuroraRibbons(scheme: ThemeBaseScheme, maxAlpha: number): AuroraRibbon[] {
  const alphaBoost = scheme === 'light' ? 0.55 : 0.9;
  const base = maxAlpha * 0.34 * alphaBoost;
  if (scheme === 'light') {
    return [
      {
        yRatio: 0.17,
        amplitude: 28,
        thickness: 118,
        wavelength: 0.0042,
        speed: 0.32,
        phase: 0.4,
        alpha: base,
        stops: ['#0ea5e9', '#8b5cf6', '#f59e0b'],
      },
      {
        yRatio: 0.28,
        amplitude: 34,
        thickness: 96,
        wavelength: 0.0054,
        speed: -0.24,
        phase: 2.1,
        alpha: base * 0.82,
        stops: ['#38bdf8', '#c084fc', '#fb7185'],
      },
    ];
  }
  return [
    {
      yRatio: 0.16,
      amplitude: 30,
      thickness: 128,
      wavelength: 0.004,
      speed: 0.34,
      phase: 0.2,
      alpha: base,
      stops: ['#38bdf8', '#a78bfa', '#fbbf24'],
    },
    {
      yRatio: 0.27,
      amplitude: 36,
      thickness: 108,
      wavelength: 0.0052,
      speed: -0.26,
      phase: 1.9,
      alpha: base * 0.86,
      stops: ['#22d3ee', '#818cf8', '#f472b6'],
    },
    {
      yRatio: 0.11,
      amplitude: 22,
      thickness: 84,
      wavelength: 0.0066,
      speed: 0.2,
      phase: 3.7,
      alpha: base * 0.62,
      stops: ['#67e8f9', '#c4b5fd', '#fde68a'],
    },
  ];
}

function createAuroraStar(
  rng: RandomSource,
  width: number,
  height: number,
  scheme: ThemeBaseScheme,
  maxAlpha: number,
): AmbientParticle {
  const layer: 0 | 1 | 2 = rng() < 0.55 ? 0 : rng() < 0.88 ? 1 : 2;
  const palette =
    scheme === 'light'
      ? ['#0284c7', '#7c3aed', '#d97706']
      : ['#e0f2fe', '#c4b5fd', '#fde68a', '#ffffff'];
  const baseAlpha = randRange(rng, 0.32, 0.82) * maxAlpha;
  return {
    kind: 'aurora-star',
    layer,
    x: randRange(rng, 10, width - 10),
    y: randRange(rng, 8, height * 0.78),
    vx: randRange(rng, -2.5, 2.5),
    vy: randRange(rng, -1.8, 1.8),
    size: layer === 2 ? randRange(rng, 3.2, 5.2) : randRange(rng, 1.3, 2.8),
    baseAlpha,
    alpha: baseAlpha,
    rotation: randRange(rng, 0, Math.PI),
    rotationSpeed: randRange(rng, -0.25, 0.25),
    swayAmp: 0,
    swayFreq: randRange(rng, 0.9, 2.3),
    phase: randRange(rng, 0, Math.PI * 2),
    flipPhase: 0,
    flipSpeed: 0,
    color: pick(rng, palette),
    secondaryColor: scheme === 'light' ? '#38bdf8' : '#7dd3fc',
  };
}

function createFireflyParticle(
  rng: RandomSource,
  width: number,
  height: number,
  scheme: ThemeBaseScheme,
  maxAlpha: number,
  initial: boolean,
): AmbientParticle {
  const isNote = rng() < 0.36;
  const layer: 0 | 1 | 2 = isNote ? (rng() < 0.5 ? 1 : 2) : rng() < 0.5 ? 0 : 1;
  const [primary, secondary] = pick(rng, fireflyPalette(scheme));
  const baseAlpha = (isNote ? randRange(rng, 0.44, 0.74) : randRange(rng, 0.36, 0.68)) * maxAlpha;

  return {
    kind: isNote ? 'music-note' : 'firefly-orb',
    layer,
    x: randRange(rng, 18, width - 18),
    y: initial ? randRange(rng, 16, height + 24) : randRange(rng, height + 10, height + 48),
    vx: randRange(rng, -6, 6),
    vy: isNote ? -randRange(rng, 18, 34) : -randRange(rng, 12, 28),
    size: isNote ? randRange(rng, 7.5, 11.5) : randRange(rng, 2.6, 5.8),
    baseAlpha,
    alpha: baseAlpha,
    rotation: randRange(rng, -0.22, 0.22),
    rotationSpeed: randRange(rng, -0.22, 0.22),
    swayAmp: randRange(rng, 10, 26),
    swayFreq: randRange(rng, 0.75, 1.65),
    phase: randRange(rng, 0, Math.PI * 2),
    flipPhase: 0,
    flipSpeed: 0,
    color: primary,
    secondaryColor: secondary,
    noteStyle: rng() < 0.55 ? 'eighth' : 'beamed',
  };
}

function createFestiveParticle(
  rng: RandomSource,
  width: number,
  height: number,
  scheme: ThemeBaseScheme,
  festival: FestivalId | null,
  maxAlpha: number,
  initial: boolean,
): AmbientParticle {
  switch (festival) {
    case 'christmas': {
      if (rng() < 0.68) {
        return createSnowParticle(rng, width, height, scheme, maxAlpha, initial);
      }
      const color = scheme === 'light' ? '#d97706' : '#fde047';
      const baseAlpha = randRange(rng, 0.45, 0.85) * maxAlpha;
      return {
        kind: 'festive-star',
        layer: rng() < 0.5 ? 1 : 2,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 16, height - 16) : randRange(rng, -24, height * 0.6),
        vx: randRange(rng, -5, 5),
        vy: randRange(rng, 6, 16),
        size: randRange(rng, 3.6, 7.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.45, 0.45),
        swayAmp: randRange(rng, 6, 14),
        swayFreq: randRange(rng, 1.0, 2.2),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#f59e0b',
      };
    }

    case 'spring-festival': {
      const isLantern = rng() < 0.42;
      const color = isLantern
        ? scheme === 'light'
          ? '#dc2626'
          : '#f87171'
        : scheme === 'light'
          ? '#d97706'
          : '#fbbf24';
      const baseAlpha = randRange(rng, 0.42, 0.82) * maxAlpha;
      return {
        kind: isLantern ? 'lantern-glow' : 'gold-confetti',
        layer: isLantern ? 0 : rng() < 0.5 ? 1 : 2,
        x: randRange(rng, 12, width - 12),
        y: initial
          ? randRange(rng, -20, height + 20)
          : isLantern
            ? randRange(rng, height + 12, height + 44)
            : randRange(rng, -36, -8),
        vx: randRange(rng, -10, 12),
        vy: isLantern ? -randRange(rng, 10, 22) : randRange(rng, 22, 46),
        size: isLantern ? randRange(rng, 6.5, 13.5) : randRange(rng, 4.2, 7.4),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -1.5, 1.5),
        swayAmp: randRange(rng, 10, 24),
        swayFreq: randRange(rng, 0.7, 1.5),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.5, 3.2),
        color,
        secondaryColor: '#fde047',
      };
    }

    case 'lantern-festival': {
      const isSkyLantern = rng() < 0.52;
      const color = isSkyLantern
        ? scheme === 'light'
          ? '#ea580c'
          : '#fb923c'
        : scheme === 'light'
          ? '#d97706'
          : '#fde047';
      const baseAlpha = randRange(rng, 0.44, 0.84) * maxAlpha;
      return {
        kind: isSkyLantern ? 'sky-lantern' : 'lantern-glow',
        layer: isSkyLantern ? (rng() < 0.5 ? 1 : 2) : 0,
        x: randRange(rng, 18, width - 18),
        y: initial ? randRange(rng, 0, height + 24) : randRange(rng, height + 16, height + 54),
        vx: randRange(rng, -6, 8),
        vy: -randRange(rng, 14, 30),
        size: isSkyLantern ? randRange(rng, 6.5, 11.5) : randRange(rng, 3.5, 8.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.14, 0.14),
        rotationSpeed: randRange(rng, -0.18, 0.18),
        swayAmp: randRange(rng, 10, 22),
        swayFreq: randRange(rng, 0.65, 1.35),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#fef08a',
      };
    }

    case 'new-year': {
      const isRibbon = rng() < 0.65;
      const colors =
        scheme === 'light'
          ? ['#d97706', '#ca8a04', '#b45309', '#0284c7']
          : ['#fde68a', '#fbbf24', '#fef3c7', '#7dd3fc'];
      const baseAlpha = randRange(rng, 0.48, 0.84) * maxAlpha;
      return {
        kind: isRibbon ? 'champagne-ribbon' : 'festive-star',
        layer: isRibbon ? (rng() < 0.5 ? 1 : 2) : 0,
        x: randRange(rng, -10, width + 10),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -40, -10),
        vx: randRange(rng, -12, 16),
        vy: isRibbon ? randRange(rng, 26, 52) : randRange(rng, 12, 24),
        size: isRibbon ? randRange(rng, 5.5, 10.5) : randRange(rng, 3.0, 5.6),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -1.8, 1.8),
        swayAmp: randRange(rng, 14, 30),
        swayFreq: randRange(rng, 0.8, 1.7),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.8, 3.6),
        color: pick(rng, colors),
        secondaryColor: '#f59e0b',
      };
    }

    case 'valentines':
    case '520-day': {
      const isHeart = rng() < 0.62;
      const [primary, secondary] = pick(rng, sakuraPalette(scheme));
      const baseAlpha = randRange(rng, 0.42, 0.78) * maxAlpha;
      return {
        kind: isHeart ? 'soft-heart' : 'sakura-dust',
        layer: isHeart ? (rng() < 0.5 ? 1 : 2) : 0,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 0, height + 24) : randRange(rng, height + 10, height + 44),
        vx: randRange(rng, -8, 8),
        vy: -randRange(rng, 16, 36),
        size: isHeart ? randRange(rng, 5.5, 10.2) : randRange(rng, 2.0, 4.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.35, 0.35),
        rotationSpeed: randRange(rng, -0.4, 0.4),
        swayAmp: randRange(rng, 12, 26),
        swayFreq: randRange(rng, 0.8, 1.5),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: primary,
        secondaryColor: secondary,
      };
    }

    case 'april-fools': {
      const isBubble = rng() < 0.58;
      const palette =
        scheme === 'light'
          ? ['#0ea5e9', '#ec4899', '#8b5cf6', '#10b981', '#f59e0b']
          : ['#7dd3fc', '#f9a8d4', '#c4b5fd', '#6ee7b7', '#fde047'];
      const color = pick(rng, palette);
      const baseAlpha = randRange(rng, 0.42, 0.78) * maxAlpha;
      return {
        kind: isBubble ? 'playful-bubble' : 'music-note',
        layer: rng() < 0.5 ? 1 : 2,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 0, height + 20) : randRange(rng, height + 10, height + 44),
        vx: randRange(rng, -12, 12),
        vy: -randRange(rng, 20, 42),
        size: isBubble ? randRange(rng, 5.0, 11.0) : randRange(rng, 7.5, 11.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.3, 0.3),
        rotationSpeed: randRange(rng, -0.6, 0.6),
        swayAmp: randRange(rng, 14, 30),
        swayFreq: randRange(rng, 1.0, 2.0),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#ffffff',
        noteStyle: rng() < 0.5 ? 'eighth' : 'beamed',
      };
    }

    case 'labor-day': {
      const isLeaf = rng() < 0.68;
      const leafColors =
        scheme === 'light' ? ['#16a34a', '#059669', '#65a30d'] : ['#86efac', '#4ade80', '#bef264'];
      const baseAlpha = randRange(rng, 0.44, 0.8) * maxAlpha;
      return {
        kind: isLeaf ? 'fresh-leaf' : 'festive-star',
        layer: isLeaf ? (rng() < 0.5 ? 1 : 2) : 0,
        x: initial ? randRange(rng, -20, width + 20) : randRange(rng, -width * 0.15, width * 0.9),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -36, -8),
        vx: isLeaf ? randRange(rng, 14, 32) : randRange(rng, -4, 8),
        vy: isLeaf ? randRange(rng, 18, 38) : randRange(rng, 8, 16),
        size: isLeaf ? randRange(rng, 6.0, 10.5) : randRange(rng, 2.6, 5.2),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -0.85, 0.85),
        swayAmp: randRange(rng, 14, 28),
        swayFreq: randRange(rng, 0.7, 1.4),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.0, 2.4),
        color: isLeaf ? pick(rng, leafColors) : scheme === 'light' ? '#d97706' : '#fde68a',
        secondaryColor: isLeaf ? '#bbf7d0' : '#f59e0b',
      };
    }

    case 'childrens-day': {
      const isPlane = rng() < 0.42;
      const candyPalette =
        scheme === 'light'
          ? ['#0284c7', '#ec4899', '#f59e0b', '#10b981', '#8b5cf6']
          : ['#7dd3fc', '#f9a8d4', '#fde047', '#6ee7b7', '#c4b5fd'];
      const color = pick(rng, candyPalette);
      const baseAlpha = randRange(rng, 0.46, 0.82) * maxAlpha;
      return {
        kind: isPlane ? 'paper-plane' : 'playful-bubble',
        layer: isPlane ? 2 : rng() < 0.5 ? 0 : 1,
        x: initial
          ? randRange(rng, 0, width)
          : isPlane
            ? randRange(rng, -40, -10)
            : randRange(rng, 16, width - 16),
        y: initial
          ? randRange(rng, 12, height - 12)
          : isPlane
            ? randRange(rng, height * 0.12, height * 0.82)
            : randRange(rng, height + 10, height + 44),
        vx: isPlane ? randRange(rng, 44, 82) : randRange(rng, -10, 10),
        vy: isPlane ? -randRange(rng, 6, 18) : -randRange(rng, 18, 38),
        size: isPlane ? randRange(rng, 8.5, 13.0) : randRange(rng, 5.2, 11.2),
        baseAlpha,
        alpha: baseAlpha,
        rotation: isPlane ? -0.18 : 0,
        rotationSpeed: isPlane ? 0 : randRange(rng, -0.35, 0.35),
        swayAmp: isPlane ? 10 : randRange(rng, 12, 26),
        swayFreq: randRange(rng, 0.8, 1.6),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color,
        secondaryColor: '#ffffff',
      };
    }

    case 'dragon-boat': {
      const isBamboo = rng() < 0.72;
      const jadeColors =
        scheme === 'light' ? ['#059669', '#15803d', '#0d9488'] : ['#34d399', '#6ee7b7', '#5eead4'];
      const baseAlpha = randRange(rng, 0.44, 0.82) * maxAlpha;
      return {
        kind: isBamboo ? 'bamboo-leaf' : 'sakura-dust',
        layer: isBamboo ? (rng() < 0.5 ? 1 : 2) : 0,
        x: initial ? randRange(rng, -24, width + 24) : randRange(rng, -width * 0.2, width * 0.9),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -36, -8),
        vx: isBamboo ? randRange(rng, 22, 46) : randRange(rng, 10, 22),
        vy: isBamboo ? randRange(rng, 20, 40) : randRange(rng, 10, 22),
        size: isBamboo ? randRange(rng, 8.5, 14.5) : randRange(rng, 2.0, 3.8),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, -0.4, 0.9),
        rotationSpeed: randRange(rng, -0.65, 0.65),
        swayAmp: randRange(rng, 14, 30),
        swayFreq: randRange(rng, 0.65, 1.35),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 0.9, 2.2),
        color: pick(rng, jadeColors),
        secondaryColor: '#a7f3d0',
      };
    }

    case 'qixi': {
      const palette =
        scheme === 'light'
          ? ['#6366f1', '#7c3aed', '#db2777', '#0284c7']
          : ['#a5b4fc', '#c4b5fd', '#f9a8d4', '#7dd3fc'];
      const baseAlpha = randRange(rng, 0.44, 0.86) * maxAlpha;
      // 银河星桥斜向流光分布，微弱斜向右上方漂流。
      const t = rng();
      const riverX = initial ? t * width : randRange(rng, -30, width * 0.8);
      const riverCenterY = height * (0.72 - t * 0.46);
      const riverY = initial
        ? clamp(riverCenterY + randRange(rng, -height * 0.22, height * 0.22), 10, height - 10)
        : randRange(rng, height * 0.35, height + 20);
      return {
        kind: 'galaxy-spark',
        layer: rng() < 0.4 ? 0 : rng() < 0.8 ? 1 : 2,
        x: riverX,
        y: riverY,
        vx: randRange(rng, 14, 30),
        vy: -randRange(rng, 8, 20),
        size: randRange(rng, 2.2, 6.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.45, 0.45),
        swayAmp: randRange(rng, 6, 16),
        swayFreq: randRange(rng, 1.0, 2.3),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: pick(rng, palette),
        secondaryColor: '#e0e7ff',
      };
    }

    case 'mid-autumn': {
      const isPetal = rng() < 0.7;
      const colors =
        scheme === 'light' ? ['#d97706', '#ca8a04', '#ea580c'] : ['#fde68a', '#fbbf24', '#fcd34d'];
      const baseAlpha = randRange(rng, 0.46, 0.82) * maxAlpha;
      return {
        kind: isPetal ? 'osmanthus-petal' : 'festive-star',
        layer: isPetal ? (rng() < 0.5 ? 1 : 2) : 0,
        x: randRange(rng, -20, width + 20),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -36, -8),
        vx: randRange(rng, 10, 26),
        vy: randRange(rng, 18, 38),
        size: isPetal ? randRange(rng, 4.2, 7.2) : randRange(rng, 2.5, 4.8),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -0.9, 0.9),
        swayAmp: randRange(rng, 12, 26),
        swayFreq: randRange(rng, 0.7, 1.4),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.0, 2.4),
        color: pick(rng, colors),
        secondaryColor: '#fef3c7',
      };
    }

    case 'national-day': {
      const isRibbon = rng() < 0.68;
      const colors =
        scheme === 'light'
          ? ['#dc2626', '#d97706', '#ef4444', '#f59e0b']
          : ['#f87171', '#fde047', '#fb7185', '#fbbf24'];
      const baseAlpha = randRange(rng, 0.46, 0.84) * maxAlpha;
      return {
        kind: isRibbon ? 'crimson-gold-ribbon' : 'festive-star',
        layer: isRibbon ? (rng() < 0.5 ? 1 : 2) : 0,
        x: randRange(rng, -12, width + 12),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -40, -10),
        vx: randRange(rng, -12, 18),
        vy: isRibbon ? randRange(rng, 24, 50) : randRange(rng, 10, 22),
        size: isRibbon ? randRange(rng, 5.8, 10.8) : randRange(rng, 3.2, 6.0),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -1.7, 1.7),
        swayAmp: randRange(rng, 14, 30),
        swayFreq: randRange(rng, 0.85, 1.75),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 1.7, 3.4),
        color: pick(rng, colors),
        secondaryColor: '#fde047',
      };
    }

    case '1024-day': {
      const colors =
        scheme === 'light' ? ['#0284c7', '#0891b2', '#2563eb'] : ['#38bdf8', '#22d3ee', '#67e8f9'];
      const baseAlpha = randRange(rng, 0.28, 0.58) * maxAlpha;
      return {
        kind: 'matrix-glyph',
        layer: rng() < 0.55 ? 0 : 1,
        x: randRange(rng, 14, width - 14),
        y: initial ? randRange(rng, -20, height + 20) : randRange(rng, -32, -8),
        vx: 0,
        vy: randRange(rng, 22, 48),
        size: randRange(rng, 10, 13.5),
        baseAlpha,
        alpha: baseAlpha,
        rotation: 0,
        rotationSpeed: 0,
        swayAmp: 0,
        swayFreq: randRange(rng, 0.8, 1.8),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: pick(rng, colors),
        secondaryColor: '#0ea5e9',
        glyph: pick(rng, MATRIX_GLYPHS),
      };
    }

    case 'halloween': {
      const colors =
        scheme === 'light'
          ? ['#7c3aed', '#ea580c', '#9333ea', '#d97706']
          : ['#c084fc', '#fb923c', '#a855f7', '#fbbf24'];
      const baseAlpha = randRange(rng, 0.42, 0.8) * maxAlpha;
      return {
        kind: 'ember-spark',
        layer: rng() < 0.45 ? 0 : rng() < 0.8 ? 1 : 2,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 0, height + 20) : randRange(rng, height + 10, height + 40),
        vx: randRange(rng, -10, 10),
        vy: -randRange(rng, 18, 40),
        size: randRange(rng, 2.8, 6.2),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.8, 0.8),
        swayAmp: randRange(rng, 12, 26),
        swayFreq: randRange(rng, 0.9, 1.9),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: pick(rng, colors),
        secondaryColor: '#f97316',
      };
    }

    case null: {
      if (rng() < 0.72) {
        return createSnowParticle(rng, width, height, scheme, maxAlpha, initial);
      }
      const baseAlpha = randRange(rng, 0.36, 0.72) * maxAlpha;
      return {
        kind: 'festive-star',
        layer: rng() < 0.6 ? 0 : 1,
        x: randRange(rng, 16, width - 16),
        y: initial ? randRange(rng, 16, height - 16) : randRange(rng, -24, height * 0.5),
        vx: randRange(rng, -4, 4),
        vy: randRange(rng, 6, 15),
        size: randRange(rng, 3.0, 5.6),
        baseAlpha,
        alpha: baseAlpha,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -0.35, 0.35),
        swayAmp: randRange(rng, 6, 12),
        swayFreq: randRange(rng, 0.8, 1.8),
        phase: randRange(rng, 0, Math.PI * 2),
        flipPhase: 0,
        flipSpeed: 0,
        color: scheme === 'light' ? '#d97706' : '#fde68a',
        secondaryColor: '#f59e0b',
      };
    }
  }
}

function targetParticleCount(
  effect: AmbientVisualEffect,
  intensity: AmbientEffectIntensity,
  width: number,
  height: number,
): number {
  if (effect === 'off') return 0;
  const profile = INTENSITY_PROFILES[intensity];
  const areaScale = areaDensityFactor(width, height);
  const baseByEffect: Record<AmbientEffectMode, number> = {
    snowfall: 56,
    'sakura-petals': 38,
    'starlight-aurora': 44,
    'soundwave-fireflies': 34,
    'festive-seasonal': 46,
  };
  return Math.max(8, Math.round(baseByEffect[effect] * profile.densityScale * areaScale));
}

function populateAmbientParticles(
  config: AmbientEngineConfig,
  rng: RandomSource,
): { particles: AmbientParticle[]; ribbons: AuroraRibbon[] } {
  const { effect, intensity, scheme, festival, width, height } = config;
  if (effect === 'off') {
    return { particles: [], ribbons: [] };
  }
  const profile = INTENSITY_PROFILES[intensity];
  const count = targetParticleCount(effect, intensity, width, height);
  const particles: AmbientParticle[] = [];

  for (let i = 0; i < count; i++) {
    switch (effect) {
      case 'snowfall':
        particles.push(createSnowParticle(rng, width, height, scheme, profile.maxAlpha, true));
        break;
      case 'sakura-petals':
        particles.push(createSakuraParticle(rng, width, height, scheme, profile.maxAlpha, true));
        break;
      case 'starlight-aurora':
        particles.push(createAuroraStar(rng, width, height, scheme, profile.maxAlpha));
        break;
      case 'soundwave-fireflies':
        particles.push(createFireflyParticle(rng, width, height, scheme, profile.maxAlpha, true));
        break;
      case 'festive-seasonal':
        particles.push(
          createFestiveParticle(rng, width, height, scheme, festival, profile.maxAlpha, true),
        );
        break;
    }
  }

  particles.sort((a, b) => a.layer - b.layer);

  const ribbons =
    effect === 'starlight-aurora' ? createAuroraRibbons(scheme, profile.maxAlpha) : [];
  return { particles, ribbons };
}

/** 创建氛围物理引擎初始状态；`effect === 'off'` 时严格分配 0 个常驻粒子。 */
export function createAmbientEngineState(
  rawConfig: AmbientEngineConfig,
  rng: RandomSource = Math.random,
): AmbientEngineState {
  const dims = normalizeDimensions(rawConfig.width, rawConfig.height);
  const config: AmbientEngineConfig = {
    ...rawConfig,
    width: dims.width,
    height: dims.height,
  };
  const { particles, ribbons } = populateAmbientParticles(config, rng);
  return {
    config,
    elapsedSec: 0,
    smoothedVu: 0,
    particles,
    ribbons,
    meteors: [],
    meteorCooldownSec: randRange(rng, 2.4, 5.2),
    burstParticles: [],
  };
}

/** 更新特效配置（保留尚未衰减完毕的一次性礼花爆破粒子，避免切模式截断烟花）。 */
export function reconfigureAmbientEngine(
  state: AmbientEngineState,
  nextRawConfig: AmbientEngineConfig,
  rng: RandomSource = Math.random,
): AmbientEngineState {
  const dims = normalizeDimensions(nextRawConfig.width, nextRawConfig.height);
  const nextConfig: AmbientEngineConfig = {
    ...nextRawConfig,
    width: dims.width,
    height: dims.height,
  };
  const { particles, ribbons } = populateAmbientParticles(nextConfig, rng);
  state.config = nextConfig;
  state.particles = particles;
  state.ribbons = ribbons;
  state.meteors = [];
  state.meteorCooldownSec = randRange(rng, 2.2, 4.8);
  return state;
}

/** 窗口尺寸变化时平滑重投影现有粒子与极光尺寸，避免画面闪跳。 */
export function resizeAmbientEngine(
  state: AmbientEngineState,
  width: number,
  height: number,
  rng: RandomSource = Math.random,
): void {
  const dims = normalizeDimensions(width, height);
  const prevW = state.config.width || dims.width;
  const prevH = state.config.height || dims.height;
  const scaleX = dims.width / prevW;
  const scaleY = dims.height / prevH;

  state.config = {
    ...state.config,
    width: dims.width,
    height: dims.height,
  };
  for (const p of state.particles) {
    p.x *= scaleX;
    p.y *= scaleY;
  }

  const desired = targetParticleCount(
    state.config.effect,
    state.config.intensity,
    dims.width,
    dims.height,
  );
  const profile = INTENSITY_PROFILES[state.config.intensity];
  while (state.particles.length > desired) {
    state.particles.pop();
  }
  while (state.particles.length < desired && state.config.effect !== 'off') {
    switch (state.config.effect) {
      case 'snowfall':
        state.particles.push(
          createSnowParticle(
            rng,
            dims.width,
            dims.height,
            state.config.scheme,
            profile.maxAlpha,
            true,
          ),
        );
        break;
      case 'sakura-petals':
        state.particles.push(
          createSakuraParticle(
            rng,
            dims.width,
            dims.height,
            state.config.scheme,
            profile.maxAlpha,
            true,
          ),
        );
        break;
      case 'starlight-aurora':
        state.particles.push(
          createAuroraStar(rng, dims.width, dims.height, state.config.scheme, profile.maxAlpha),
        );
        break;
      case 'soundwave-fireflies':
        state.particles.push(
          createFireflyParticle(
            rng,
            dims.width,
            dims.height,
            state.config.scheme,
            profile.maxAlpha,
            true,
          ),
        );
        break;
      case 'festive-seasonal':
        state.particles.push(
          createFestiveParticle(
            rng,
            dims.width,
            dims.height,
            state.config.scheme,
            state.config.festival,
            profile.maxAlpha,
            true,
          ),
        );
        break;
    }
  }
  state.particles.sort((a, b) => a.layer - b.layer);
}

/** 判定当前引擎是否需要挂载动画循环（全关且无活跃烟花时严格返回 `false` 达成 0 RAF / 0% CPU）。 */
export function hasActiveRenderWork(state: AmbientEngineState): boolean {
  return state.config.effect !== 'off' || state.burstParticles.length > 0;
}

export function resolveBurstCount(variant: BurstVariant, requested?: number): number {
  const raw = requested ?? BURST_DEFAULT_COUNTS[variant];
  return Math.round(clamp(raw, BURST_PARTICLE_MIN, BURST_PARTICLE_MAX));
}

/**
 * 在指定视口坐标绽放一次性璀璨星尘彩屑（28–42 颗，含重力与空气阻尼，1.6 秒内自动淡出归零）。
 */
export function spawnBurst(
  state: AmbientEngineState,
  x: number,
  y: number,
  scheme: ThemeBaseScheme = state.config.scheme,
  variant: BurstVariant = 'celebration',
  options?: { count?: number; festival?: FestivalId | null; rng?: RandomSource },
): BurstParticle[] {
  const rng = options?.rng ?? Math.random;
  const count = resolveBurstCount(variant, options?.count);
  const colors = burstPalette(variant, scheme, options?.festival ?? null);
  const shapes: readonly BurstParticleShape[] = ['star', 'confetti', 'spark', 'ring'];
  const spawned: BurstParticle[] = [];

  for (let i = 0; i < count; i++) {
    const baseAngle = (Math.PI * 2 * i) / count + randRange(rng, -0.14, 0.14);
    const speed = randRange(rng, 110, 320);
    const vx = Math.cos(baseAngle) * speed;
    const vy = Math.sin(baseAngle) * speed - randRange(rng, 55, 130);
    const shape = pick(rng, shapes);
    const maxAge = randRange(rng, 1.05, BURST_MAX_LIFETIME_SEC - 0.02);

    const particle: BurstParticle = {
      shape,
      x,
      y,
      vx,
      vy,
      size: shape === 'ring' ? randRange(rng, 4.5, 7.5) : randRange(rng, 3.2, 6.8),
      rotation: randRange(rng, 0, Math.PI * 2),
      rotationSpeed: randRange(rng, -5.5, 5.5),
      flipPhase: randRange(rng, 0, Math.PI * 2),
      flipSpeed: randRange(rng, 4.0, 9.0),
      age: 0,
      maxAge,
      alpha: 0.95,
      drag: randRange(rng, 2.2, 3.4),
      gravity: shape === 'spark' ? 250 : 340,
      color: pick(rng, colors),
    };
    spawned.push(particle);
    state.burstParticles.push(particle);
  }

  return spawned;
}

function spawnMeteor(state: AmbientEngineState, rng: RandomSource): void {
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
    length: randRange(rng, 68, 128),
    age: 0,
    maxAge: randRange(rng, 0.55, 0.95),
    color: scheme === 'light' ? '#0284c7' : '#e0f2fe',
  });
}

function respawnParticleAtEdge(
  p: AmbientParticle,
  config: AmbientEngineConfig,
  rng: RandomSource,
): void {
  const { width, height } = config;
  if (p.kind === 'paper-plane') {
    p.x = randRange(rng, -42, -12);
    p.y = randRange(rng, height * 0.14, height * 0.84);
    return;
  }

  if (p.kind === 'galaxy-spark') {
    p.x = randRange(rng, -24, width * 0.65);
    p.y = randRange(rng, height * 0.32, height + 20);
    return;
  }

  const rising =
    p.kind === 'firefly-orb' ||
    p.kind === 'music-note' ||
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
    p.kind === 'sakura-petal' ||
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
}

/**
 * 纯物理帧步进函数（100% 脱离 DOM，可在 Node/Vitest 下精确验证轨迹、风场、VU 响应与烟花衰减）。
 */
export function stepAmbientEngine(
  state: AmbientEngineState,
  input: AmbientFrameInput,
  rng: RandomSource = Math.random,
): void {
  const dt = clamp(input.dtSec, 0, MAX_FRAME_DT_SEC);
  if (dt <= 0) return;

  state.elapsedSec += dt;
  const { config } = state;
  const { width, height } = config;
  const profile = INTENSITY_PROFILES[config.intensity];

  const targetVu = clamp(input.vuLevel ?? 0, 0, 1);
  const vuBlend = targetVu > state.smoothedVu ? 1 - Math.exp(-dt * 12) : 1 - Math.exp(-dt * 4.5);
  state.smoothedVu += (targetVu - state.smoothedVu) * vuBlend;

  const pointer = input.pointer?.active ? input.pointer : null;

  if (config.effect !== 'off') {
    for (const ribbon of state.ribbons) {
      ribbon.phase += ribbon.speed * profile.speedScale * dt;
    }

    if (config.effect === 'starlight-aurora') {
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
    }

    const vuBoost = config.effect === 'soundwave-fireflies' ? state.smoothedVu : 0;

    for (const p of state.particles) {
      p.phase += p.swayFreq * dt;
      p.rotation += p.rotationSpeed * dt;
      if (p.flipSpeed !== 0) {
        p.flipPhase += p.flipSpeed * dt;
      }

      if (p.kind === 'aurora-star') {
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        const twinkle = 0.42 + 0.58 * (0.5 + 0.5 * Math.sin(p.phase * 1.4));
        p.alpha = clamp(p.baseAlpha * twinkle, 0, profile.maxAlpha);
        if (p.x < 4) p.x = width - 4;
        if (p.x > width - 4) p.x = 4;
        if (p.y < 4) p.y = height * 0.76;
        if (p.y > height * 0.8) p.y = 6;
        continue;
      }

      const depthFactor = p.layer === 0 ? 0.65 : p.layer === 1 ? 1.0 : 1.28;
      const swayVx = Math.cos(p.phase) * p.swayAmp;

      // 鼠标轻柔拂风力场：指针掠过附近 150 px 时施加柔和顺风与侧向扰动。
      let windFx = 0;
      let windFy = 0;
      if (pointer) {
        const dx = p.x - pointer.x;
        const dy = p.y - pointer.y;
        const distSq = dx * dx + dy * dy;
        const radius = 150;
        if (distSq > 1 && distSq < radius * radius) {
          const dist = Math.sqrt(distSq);
          const falloff = (1 - dist / radius) * depthFactor;
          windFx = clamp(pointer.vx * 0.22 + (dx / dist) * 28, -90, 90) * falloff;
          windFy = clamp(pointer.vy * 0.14 + (dy / dist) * 16, -55, 55) * falloff;
        }
      }

      const speedMul = profile.speedScale * (1 + vuBoost * 0.55);
      p.x += (p.vx + swayVx + windFx) * speedMul * dt;
      p.y += (p.vy + windFy) * speedMul * dt;

      if (p.kind === 'firefly-orb' || p.kind === 'music-note') {
        const pulse = 0.68 + 0.32 * Math.sin(p.phase * 1.5);
        const vuGlow = 0.78 + vuBoost * 0.52;
        p.alpha = clamp(p.baseAlpha * pulse * vuGlow, 0, profile.maxAlpha);
      } else if (
        p.kind === 'festive-star' ||
        p.kind === 'ember-spark' ||
        p.kind === 'galaxy-spark'
      ) {
        const shimmer = 0.55 + 0.45 * Math.sin(p.phase * 1.8);
        p.alpha = clamp(p.baseAlpha * shimmer, 0, profile.maxAlpha);
      } else {
        p.alpha = clamp(p.baseAlpha, 0, profile.maxAlpha);
      }

      const outBottom = p.vy >= 0 && p.y > height + 36;
      const outTop = p.vy < 0 && p.y < -42;
      const outHorizontal = p.x < -56 || p.x > width + 56;
      if (outBottom || outTop || outHorizontal) {
        respawnParticleAtEdge(p, config, rng);
      }
    }
  }

  for (let i = state.burstParticles.length - 1; i >= 0; i--) {
    const bp = state.burstParticles[i];
    bp.age += dt;
    if (bp.age >= bp.maxAge) {
      state.burstParticles.splice(i, 1);
      continue;
    }
    const damping = Math.exp(-bp.drag * dt);
    bp.vx *= damping;
    bp.vy = bp.vy * damping + bp.gravity * dt;
    bp.x += bp.vx * dt;
    bp.y += bp.vy * dt;
    bp.rotation += bp.rotationSpeed * dt;
    bp.flipPhase += bp.flipSpeed * dt;

    const progress = bp.age / bp.maxAge;
    bp.alpha = clamp((1 - progress) * (1 - progress * 0.35), 0, 0.96);
  }
}

/** 同步 2× Retina Canvas 物理像素尺寸，防止高分屏模糊并限制最高 DPR 为 2 保持流畅。 */
export function syncCanvasRetinaSize(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
  maxDpr = 2,
): number {
  const safeW = Math.max(1, Math.round(width));
  const safeH = Math.max(1, Math.round(height));
  const rawDpr =
    typeof window !== 'undefined' && Number.isFinite(window.devicePixelRatio)
      ? window.devicePixelRatio
      : 1;
  const dpr = clamp(rawDpr, 1, maxDpr);
  const backingW = Math.round(safeW * dpr);
  const backingH = Math.round(safeH * dpr);
  if (canvas.width !== backingW) canvas.width = backingW;
  if (canvas.height !== backingH) canvas.height = backingH;
  return dpr;
}

function drawFourPointStar(ctx: CanvasRenderingContext2D, r: number): void {
  const inner = r * 0.28;
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const angle = (Math.PI / 4) * i;
    const rad = i % 2 === 0 ? r : inner;
    const px = Math.cos(angle) * rad;
    const py = Math.sin(angle) * rad;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
}

function drawSnowCrystal(ctx: CanvasRenderingContext2D, p: AmbientParticle): void {
  const r = p.size;
  ctx.strokeStyle = p.color;
  ctx.lineWidth = Math.max(0.85, r * 0.13);
  ctx.lineCap = 'round';

  for (let arm = 0; arm < 6; arm++) {
    ctx.save();
    ctx.rotate((Math.PI / 3) * arm);
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(0, -r);

    const b1 = r * 0.48;
    const bl1 = r * 0.28;
    ctx.moveTo(0, -b1);
    ctx.lineTo(-bl1, -b1 - bl1 * 0.72);
    ctx.moveTo(0, -b1);
    ctx.lineTo(bl1, -b1 - bl1 * 0.72);

    const b2 = r * 0.74;
    const bl2 = r * 0.19;
    ctx.moveTo(0, -b2);
    ctx.lineTo(-bl2, -b2 - bl2 * 0.72);
    ctx.moveTo(0, -b2);
    ctx.lineTo(bl2, -b2 - bl2 * 0.72);
    ctx.stroke();
    ctx.restore();
  }

  ctx.fillStyle = p.secondaryColor;
  ctx.beginPath();
  ctx.arc(0, 0, Math.max(0.9, r * 0.14), 0, Math.PI * 2);
  ctx.fill();
}

function drawSakuraPetal(ctx: CanvasRenderingContext2D, p: AmbientParticle): void {
  const r = p.size;
  const flipScale = 0.28 + 0.72 * Math.abs(Math.cos(p.flipPhase));
  ctx.scale(1, flipScale);

  const grad = ctx.createLinearGradient(0, -r, 0, r);
  grad.addColorStop(0, p.secondaryColor);
  grad.addColorStop(1, p.color);
  ctx.fillStyle = grad;

  ctx.beginPath();
  ctx.moveTo(0, r * 0.92);
  ctx.bezierCurveTo(-r * 0.88, r * 0.32, -r * 0.82, -r * 0.72, -r * 0.24, -r * 0.92);
  ctx.lineTo(0, -r * 0.62);
  ctx.lineTo(r * 0.24, -r * 0.92);
  ctx.bezierCurveTo(r * 0.82, -r * 0.72, r * 0.88, r * 0.32, 0, r * 0.92);
  ctx.closePath();
  ctx.fill();
}

function drawMusicNote(ctx: CanvasRenderingContext2D, p: AmbientParticle): void {
  const s = p.size;
  ctx.fillStyle = p.color;
  ctx.strokeStyle = p.color;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';

  if (p.noteStyle === 'beamed') {
    ctx.lineWidth = Math.max(1.2, s * 0.15);
    ctx.beginPath();
    ctx.ellipse(-s * 0.38, s * 0.34, s * 0.25, s * 0.18, -0.35, 0, Math.PI * 2);
    ctx.ellipse(s * 0.32, s * 0.2, s * 0.25, s * 0.18, -0.35, 0, Math.PI * 2);
    ctx.fill();

    ctx.beginPath();
    ctx.moveTo(-s * 0.16, s * 0.28);
    ctx.lineTo(-s * 0.16, -s * 0.56);
    ctx.lineTo(s * 0.54, -s * 0.72);
    ctx.lineTo(s * 0.54, s * 0.14);
    ctx.stroke();

    ctx.lineWidth = Math.max(1.8, s * 0.2);
    ctx.beginPath();
    ctx.moveTo(-s * 0.16, -s * 0.56);
    ctx.lineTo(s * 0.54, -s * 0.72);
    ctx.stroke();
    return;
  }

  ctx.lineWidth = Math.max(1.2, s * 0.15);
  ctx.beginPath();
  ctx.ellipse(-s * 0.12, s * 0.34, s * 0.27, s * 0.19, -0.35, 0, Math.PI * 2);
  ctx.fill();

  ctx.beginPath();
  ctx.moveTo(s * 0.1, s * 0.26);
  ctx.lineTo(s * 0.1, -s * 0.64);
  ctx.quadraticCurveTo(s * 0.56, -s * 0.44, s * 0.44, -s * 0.04);
  ctx.stroke();
}

function drawSoftHeart(ctx: CanvasRenderingContext2D, p: AmbientParticle): void {
  const s = p.size * 0.55;
  const grad = ctx.createLinearGradient(0, -s, 0, s);
  grad.addColorStop(0, p.secondaryColor);
  grad.addColorStop(1, p.color);
  ctx.fillStyle = grad;

  ctx.beginPath();
  ctx.moveTo(0, s * 0.95);
  ctx.bezierCurveTo(-s * 1.35, s * 0.15, -s * 1.15, -s * 1.05, 0, -s * 0.32);
  ctx.bezierCurveTo(s * 1.15, -s * 1.05, s * 1.35, s * 0.15, 0, s * 0.95);
  ctx.closePath();
  ctx.fill();
}

function drawSkyLantern(ctx: CanvasRenderingContext2D, p: AmbientParticle): void {
  const s = p.size;
  const glow = ctx.createRadialGradient(0, s * 0.1, 0, 0, 0, s * 1.9);
  glow.addColorStop(0, p.secondaryColor);
  glow.addColorStop(0.55, p.color);
  glow.addColorStop(1, 'rgba(255,255,255,0)');
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(0, 0, s * 1.9, 0, Math.PI * 2);
  ctx.fill();

  const body = ctx.createLinearGradient(0, -s * 0.72, 0, s * 0.65);
  body.addColorStop(0, p.color);
  body.addColorStop(1, p.secondaryColor);
  ctx.fillStyle = body;
  ctx.beginPath();
  ctx.moveTo(-s * 0.42, -s * 0.64);
  ctx.quadraticCurveTo(0, -s * 0.92, s * 0.42, -s * 0.64);
  ctx.lineTo(s * 0.32, s * 0.52);
  ctx.lineTo(-s * 0.32, s * 0.52);
  ctx.closePath();
  ctx.fill();
}

function drawPaperPlane(ctx: CanvasRenderingContext2D, p: AmbientParticle): void {
  const s = p.size;
  ctx.fillStyle = p.color;
  ctx.beginPath();
  ctx.moveTo(s, 0);
  ctx.lineTo(-s * 0.85, -s * 0.55);
  ctx.lineTo(-s * 0.45, 0.04 * s);
  ctx.closePath();
  ctx.fill();

  ctx.fillStyle = p.secondaryColor;
  ctx.globalAlpha = p.alpha * 0.72;
  ctx.beginPath();
  ctx.moveTo(s, 0);
  ctx.lineTo(-s * 0.45, 0.04 * s);
  ctx.lineTo(-s * 0.62, s * 0.52);
  ctx.closePath();
  ctx.fill();
}

function drawLeaf(ctx: CanvasRenderingContext2D, p: AmbientParticle, slender: boolean): void {
  const r = p.size;
  const flipScale = 0.35 + 0.65 * Math.abs(Math.cos(p.flipPhase));
  ctx.scale(1, flipScale);

  const widthFactor = slender ? 0.24 : 0.44;
  const grad = ctx.createLinearGradient(-r, 0, r, 0);
  grad.addColorStop(0, p.color);
  grad.addColorStop(1, p.secondaryColor);
  ctx.fillStyle = grad;

  ctx.beginPath();
  ctx.moveTo(-r, 0);
  ctx.quadraticCurveTo(0, -r * widthFactor * 2, r, 0);
  ctx.quadraticCurveTo(0, r * widthFactor * 2, -r, 0);
  ctx.closePath();
  ctx.fill();

  ctx.strokeStyle = p.secondaryColor;
  ctx.lineWidth = Math.max(0.7, r * 0.08);
  ctx.beginPath();
  ctx.moveTo(-r * 0.85, 0);
  ctx.lineTo(r * 0.8, 0);
  ctx.stroke();
}

function drawOsmanthusPetal(ctx: CanvasRenderingContext2D, p: AmbientParticle): void {
  const r = p.size;
  const flipScale = 0.45 + 0.55 * Math.abs(Math.cos(p.flipPhase));
  ctx.scale(1, flipScale);
  ctx.fillStyle = p.color;
  for (let i = 0; i < 4; i++) {
    ctx.save();
    ctx.rotate((Math.PI / 2) * i);
    ctx.beginPath();
    ctx.ellipse(0, -r * 0.44, r * 0.26, r * 0.44, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
  ctx.fillStyle = p.secondaryColor;
  ctx.beginPath();
  ctx.arc(0, 0, r * 0.18, 0, Math.PI * 2);
  ctx.fill();
}

function drawAuroraRibbons(
  ctx: CanvasRenderingContext2D,
  ribbons: readonly AuroraRibbon[],
  width: number,
  height: number,
): void {
  const segments = 24;
  for (const ribbon of ribbons) {
    const baseY = height * ribbon.yRatio;
    const grad = ctx.createLinearGradient(
      0,
      baseY - ribbon.thickness,
      width,
      baseY + ribbon.thickness,
    );
    grad.addColorStop(0, ribbon.stops[0]);
    grad.addColorStop(0.5, ribbon.stops[1]);
    grad.addColorStop(1, ribbon.stops[2]);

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
      const y = baseY + wave + ribbon.thickness * 0.5;
      ctx.lineTo(x, y);
    }

    ctx.closePath();
    ctx.fill();
    ctx.restore();
  }
}

function drawMeteors(ctx: CanvasRenderingContext2D, meteors: readonly AuroraMeteor[]): void {
  for (const m of meteors) {
    const speed = Math.hypot(m.vx, m.vy) || 1;
    const nx = m.vx / speed;
    const ny = m.vy / speed;
    const tailX = m.x - nx * m.length;
    const tailY = m.y - ny * m.length;
    const progress = m.age / m.maxAge;
    const alpha = Math.sin(clamp(progress, 0, 1) * Math.PI) * 0.82;

    const grad = ctx.createLinearGradient(m.x, m.y, tailX, tailY);
    grad.addColorStop(0, m.color);
    grad.addColorStop(1, 'rgba(255,255,255,0)');

    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.strokeStyle = grad;
    ctx.lineWidth = 1.8;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(m.x, m.y);
    ctx.lineTo(tailX, tailY);
    ctx.stroke();

    ctx.fillStyle = m.color;
    ctx.beginPath();
    ctx.arc(m.x, m.y, 1.9, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
}

function drawAmbientParticle(
  ctx: CanvasRenderingContext2D,
  p: AmbientParticle,
  vuBoost: number,
): void {
  ctx.save();
  ctx.translate(p.x, p.y);
  ctx.rotate(p.rotation);
  ctx.globalAlpha = p.alpha;

  switch (p.kind) {
    case 'snow-bokeh':
    case 'snow-fluff':
    case 'sakura-dust':
    case 'lantern-glow':
    case 'firefly-orb':
    case 'ember-spark': {
      const radius = p.kind === 'firefly-orb' ? p.size * (1 + vuBoost * 0.45) : p.size;
      const halo =
        p.kind === 'snow-bokeh' || p.kind === 'lantern-glow' || p.kind === 'firefly-orb'
          ? radius * 2.2
          : radius * 1.45;
      const grad = ctx.createRadialGradient(0, 0, 0, 0, 0, halo);
      grad.addColorStop(0, p.color);
      grad.addColorStop(0.5, p.secondaryColor);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(0, 0, halo, 0, Math.PI * 2);
      ctx.fill();
      break;
    }

    case 'sky-lantern':
      drawSkyLantern(ctx, p);
      break;

    case 'snow-crystal':
      drawSnowCrystal(ctx, p);
      break;

    case 'sakura-petal':
      drawSakuraPetal(ctx, p);
      break;

    case 'aurora-star':
    case 'festive-star':
    case 'galaxy-spark':
      ctx.fillStyle = p.color;
      drawFourPointStar(ctx, p.size);
      ctx.fill();
      break;

    case 'music-note':
      drawMusicNote(ctx, p);
      break;

    case 'gold-confetti':
    case 'champagne-ribbon':
    case 'crimson-gold-ribbon': {
      const scaleY = 0.25 + 0.75 * Math.abs(Math.cos(p.flipPhase));
      ctx.scale(1, scaleY);
      ctx.fillStyle = p.color;
      const isRibbon = p.kind === 'champagne-ribbon' || p.kind === 'crimson-gold-ribbon';
      const w = isRibbon ? p.size * 1.55 : p.size;
      const h = isRibbon ? p.size * 0.46 : p.size * 0.62;
      ctx.fillRect(-w * 0.5, -h * 0.5, w, h);
      break;
    }

    case 'soft-heart':
      drawSoftHeart(ctx, p);
      break;

    case 'playful-bubble':
      ctx.strokeStyle = p.color;
      ctx.lineWidth = 1.25;
      ctx.beginPath();
      ctx.arc(0, 0, p.size, 0, Math.PI * 2);
      ctx.stroke();
      ctx.fillStyle = p.secondaryColor;
      ctx.globalAlpha = p.alpha * 0.55;
      ctx.beginPath();
      ctx.arc(-p.size * 0.32, -p.size * 0.32, p.size * 0.22, 0, Math.PI * 2);
      ctx.fill();
      break;

    case 'paper-plane':
      drawPaperPlane(ctx, p);
      break;

    case 'fresh-leaf':
      drawLeaf(ctx, p, false);
      break;

    case 'bamboo-leaf':
      drawLeaf(ctx, p, true);
      break;

    case 'osmanthus-petal':
      drawOsmanthusPetal(ctx, p);
      break;

    case 'matrix-glyph':
      ctx.fillStyle = p.color;
      ctx.font = `600 ${Math.round(p.size)}px ui-monospace, SFMono-Regular, Menlo, monospace`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(p.glyph ?? '01', 0, 0);
      break;
  }

  ctx.restore();
}

function drawBurstParticles(
  ctx: CanvasRenderingContext2D,
  burstParticles: readonly BurstParticle[],
): void {
  for (const bp of burstParticles) {
    ctx.save();
    ctx.translate(bp.x, bp.y);
    ctx.rotate(bp.rotation);
    ctx.globalAlpha = bp.alpha;

    switch (bp.shape) {
      case 'star':
        ctx.fillStyle = bp.color;
        drawFourPointStar(ctx, bp.size);
        ctx.fill();
        break;
      case 'confetti': {
        const flip = 0.25 + 0.75 * Math.abs(Math.cos(bp.flipPhase));
        ctx.scale(1, flip);
        ctx.fillStyle = bp.color;
        ctx.fillRect(-bp.size * 0.65, -bp.size * 0.34, bp.size * 1.3, bp.size * 0.68);
        break;
      }
      case 'spark':
        ctx.fillStyle = bp.color;
        ctx.beginPath();
        ctx.arc(0, 0, bp.size * 0.45, 0, Math.PI * 2);
        ctx.fill();
        break;
      case 'ring':
        ctx.strokeStyle = bp.color;
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        ctx.arc(0, 0, bp.size * 0.62, 0, Math.PI * 2);
        ctx.stroke();
        break;
    }

    ctx.restore();
  }
}

/** 将当前氛围物理帧绘制到 2× Retina Canvas 2D 上下文。 */
export function renderAmbientFrame(
  ctx: CanvasRenderingContext2D,
  state: AmbientEngineState,
  dpr = 1,
): void {
  const { width, height, effect } = state.config;
  ctx.save();
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);

  if (effect !== 'off') {
    if (state.ribbons.length > 0) {
      drawAuroraRibbons(ctx, state.ribbons, width, height);
    }
    if (state.meteors.length > 0) {
      drawMeteors(ctx, state.meteors);
    }
    const vuBoost = effect === 'soundwave-fireflies' ? state.smoothedVu : 0;
    for (const p of state.particles) {
      drawAmbientParticle(ctx, p, vuBoost);
    }
  }

  if (state.burstParticles.length > 0) {
    drawBurstParticles(ctx, state.burstParticles);
  }

  ctx.restore();
}
