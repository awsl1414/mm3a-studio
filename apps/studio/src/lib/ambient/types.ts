import type {
  AmbientEffectIntensity,
  AmbientVisualEffect,
  FestivalId,
  StudioThemeId,
  ThemeBaseScheme,
} from '../types';

export type AmbientEffectMode = Exclude<AmbientVisualEffect, 'off'>;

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

export interface IntensityProfile {
  readonly densityScale: number;
  readonly maxAlpha: number;
  readonly speedScale: number;
}

/** 严控常驻粒子密度与不透明度上限，确保任何档位下背景氛围层通透克制、零遮挡正文阅读。 */
export const INTENSITY_PROFILES: Readonly<Record<AmbientEffectIntensity, IntensityProfile>> = {
  subtle: { densityScale: 0.55, maxAlpha: 0.42, speedScale: 0.86 },
  balanced: { densityScale: 1.0, maxAlpha: 0.68, speedScale: 1.0 },
  vivid: { densityScale: 1.42, maxAlpha: 0.84, speedScale: 1.12 },
};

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

export type RandomSource = () => number;

export interface AmbientSpawnContext {
  readonly width: number;
  readonly height: number;
  readonly scheme: ThemeBaseScheme;
  readonly festival: FestivalId | null;
  readonly maxAlpha: number;
  readonly rng: RandomSource;
}

export interface AmbientLayerMutableState {
  readonly config: AmbientEngineConfig;
  particles: AmbientParticle[];
  ribbons: AuroraRibbon[];
  meteors: AuroraMeteor[];
  meteorCooldownSec: number;
}

/**
 * 常驻氛围背景插件协议：
 * 新增常驻模式只需实现 1 个插件模块并在 `registry.ts` 注册 1 行，
 * 严禁在常驻层引入大型遮挡图形或交互弹窗。
 */
export interface AmbientModePlugin {
  readonly id: AmbientEffectMode;
  readonly baseParticleCount: number;
  readonly vuReactive?: boolean;
  createParticle(ctx: AmbientSpawnContext, initial: boolean): AmbientParticle;
  createRibbons?(ctx: AmbientSpawnContext): AuroraRibbon[];
  stepExtras?(state: AmbientLayerMutableState, dt: number, rng: RandomSource): void;
  respawnParticle?(p: AmbientParticle, config: AmbientEngineConfig, rng: RandomSource): void;
}

export function clampNumber(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

export function randRange(rng: RandomSource, min: number, max: number): number {
  return min + (max - min) * rng();
}

export function pickItem<T>(rng: RandomSource, list: readonly T[]): T {
  const idx = Math.min(list.length - 1, Math.floor(rng() * list.length));
  return list[idx];
}
