import {
  type AmbientEngineConfig,
  type AmbientModePlugin,
  type AmbientParticle,
  type AmbientSpawnContext,
  type AuroraMeteor,
  type AuroraRibbon,
  ambientModeRegistry,
  clampNumber,
  INTENSITY_PROFILES,
  type PointerWindState,
  pickItem,
  type RandomSource,
  randRange,
} from '../ambient';
import {
  createEmptyTheaterStage,
  defaultEasterEggDirector,
  easterEggShowRegistry,
  type ShowAct,
  type ShowId,
  type TheaterStageState,
} from '../easter-eggs/index';
import type {
  AmbientEffectIntensity,
  AmbientVisualEffect,
  FestivalId,
  ThemeBaseScheme,
} from '../types';

export type BurstVariant = 'gift' | 'overdrive' | 'celebration' | 'festival';
export type BurstParticleShape = 'star' | 'confetti' | 'spark' | 'ring';

export const BURST_PARTICLE_MIN = 28;
export const BURST_PARTICLE_MAX = 42;
export const BURST_MAX_LIFETIME_SEC = 1.6;
export const MAX_FRAME_DT_SEC = 0.05;

export interface AmbientFrameInput {
  dtSec: number;
  vuLevel?: number;
  pointer?: PointerWindState | null;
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
  theater: TheaterStageState;
}

export interface ActiveTheaterSnapshot {
  readonly showId: ShowId;
  readonly act: ShowAct;
  readonly elapsedSec: number;
  readonly durationSec: number;
  readonly progress: number;
}

const BURST_DEFAULT_COUNTS: Readonly<Record<BurstVariant, number>> = {
  gift: 36,
  overdrive: 42,
  celebration: 34,
  festival: 34,
};

function normalizeDimensions(width: number, height: number): { width: number; height: number } {
  return {
    width: Number.isFinite(width) && width > 0 ? width : 960,
    height: Number.isFinite(height) && height > 0 ? height : 640,
  };
}

function areaDensityFactor(width: number, height: number): number {
  return clampNumber(Math.sqrt((width * height) / (1100 * 720)), 0.45, 1.35);
}

export function festivalBurstPalette(
  festival: FestivalId,
  scheme: ThemeBaseScheme,
): readonly string[] {
  const plugin = easterEggShowRegistry.getFestival(festival);
  if (plugin) return plugin.burstPalette(scheme);
  return scheme === 'light'
    ? ['#dc2626', '#d97706', '#ec4899', '#0284c7']
    : ['#f87171', '#fcd34d', '#f9a8d4', '#7dd3fc'];
}

function burstPalette(
  variant: BurstVariant,
  scheme: ThemeBaseScheme,
  festival?: FestivalId | null,
): readonly string[] {
  if (festival) return festivalBurstPalette(festival, scheme);
  switch (variant) {
    case 'gift':
      return festivalBurstPalette('christmas', scheme);
    case 'overdrive':
      return (
        easterEggShowRegistry.get('overdrive')?.burstPalette(scheme) ?? [
          '#38bdf8',
          '#c084fc',
          '#f472b6',
          '#fde047',
        ]
      );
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

function targetParticleCount(
  effect: AmbientVisualEffect,
  intensity: AmbientEffectIntensity,
  width: number,
  height: number,
): number {
  if (effect === 'off') return 0;
  const plugin = ambientModeRegistry.get(effect);
  if (!plugin) return 0;
  return Math.max(
    8,
    Math.round(
      plugin.baseParticleCount *
        INTENSITY_PROFILES[intensity].densityScale *
        areaDensityFactor(width, height),
    ),
  );
}

function populatePersistentLayer(
  config: AmbientEngineConfig,
  rng: RandomSource,
): { particles: AmbientParticle[]; ribbons: AuroraRibbon[] } {
  const { effect, intensity, scheme, festival, width, height } = config;
  if (effect === 'off') return { particles: [], ribbons: [] };
  const plugin = ambientModeRegistry.get(effect);
  if (!plugin) return { particles: [], ribbons: [] };
  const spawnCtx: AmbientSpawnContext = {
    width,
    height,
    scheme,
    festival,
    maxAlpha: INTENSITY_PROFILES[intensity].maxAlpha,
    rng,
  };
  const particles: AmbientParticle[] = [];
  const count = targetParticleCount(effect, intensity, width, height);
  for (let i = 0; i < count; i++) particles.push(plugin.createParticle(spawnCtx, true));
  particles.sort((a, b) => a.layer - b.layer);
  return { particles, ribbons: plugin.createRibbons ? plugin.createRibbons(spawnCtx) : [] };
}

export function createAmbientEngineState(
  rawConfig: AmbientEngineConfig,
  rng: RandomSource = Math.random,
): AmbientEngineState {
  const config: AmbientEngineConfig = {
    ...rawConfig,
    ...normalizeDimensions(rawConfig.width, rawConfig.height),
  };
  const { particles, ribbons } = populatePersistentLayer(config, rng);
  return {
    config,
    elapsedSec: 0,
    smoothedVu: 0,
    particles,
    ribbons,
    meteors: [],
    meteorCooldownSec: randRange(rng, 2.4, 5.2),
    burstParticles: [],
    theater: createEmptyTheaterStage(),
  };
}

export function reconfigureAmbientEngine(
  state: AmbientEngineState,
  nextRawConfig: AmbientEngineConfig,
  rng: RandomSource = Math.random,
): AmbientEngineState {
  const nextConfig: AmbientEngineConfig = {
    ...nextRawConfig,
    ...normalizeDimensions(nextRawConfig.width, nextRawConfig.height),
  };
  const { particles, ribbons } = populatePersistentLayer(nextConfig, rng);
  state.config = nextConfig;
  state.particles = particles;
  state.ribbons = ribbons;
  state.meteors = [];
  state.meteorCooldownSec = randRange(rng, 2.2, 4.8);
  return state;
}

export function resizeAmbientEngine(
  state: AmbientEngineState,
  width: number,
  height: number,
  rng: RandomSource = Math.random,
): void {
  const dims = normalizeDimensions(width, height);
  const scaleX = dims.width / (state.config.width || dims.width);
  const scaleY = dims.height / (state.config.height || dims.height);
  state.config = { ...state.config, ...dims };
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
  const plugin: AmbientModePlugin | null =
    state.config.effect !== 'off' ? ambientModeRegistry.get(state.config.effect) : null;
  const spawnCtx: AmbientSpawnContext = {
    ...dims,
    scheme: state.config.scheme,
    festival: state.config.festival,
    maxAlpha: INTENSITY_PROFILES[state.config.intensity].maxAlpha,
    rng,
  };
  while (state.particles.length > desired) state.particles.pop();
  while (state.particles.length < desired && plugin) {
    state.particles.push(plugin.createParticle(spawnCtx, true));
  }
  state.particles.sort((a, b) => a.layer - b.layer);
}

export function launchTheaterShow(
  state: AmbientEngineState,
  showId: ShowId,
  rng: RandomSource = Math.random,
): boolean {
  return (
    defaultEasterEggDirector.startShow(state.theater, showId, {
      width: state.config.width,
      height: state.config.height,
      scheme: state.config.scheme,
      rng,
    }) !== null
  );
}

export function stopTheaterShow(state: AmbientEngineState): void {
  defaultEasterEggDirector.stopShow(state.theater);
}

export function triggerTheaterPropBurst(
  state: AmbientEngineState,
  showId: ShowId,
  x: number,
  y: number,
  rng: RandomSource = Math.random,
): boolean {
  return defaultEasterEggDirector.triggerPropClickBurst(state.theater, showId, x, y, {
    width: state.config.width,
    height: state.config.height,
    scheme: state.config.scheme,
    rng,
  });
}

export function isTheaterActive(state: AmbientEngineState): boolean {
  return defaultEasterEggDirector.isActive(state.theater);
}

export function getActiveTheaterSnapshot(state: AmbientEngineState): ActiveTheaterSnapshot | null {
  if (!state.theater.showId || state.theater.act === 'idle' || state.theater.durationSec <= 0) {
    return null;
  }
  return {
    showId: state.theater.showId,
    act: state.theater.act,
    elapsedSec: state.theater.elapsedSec,
    durationSec: state.theater.durationSec,
    progress: clampNumber(state.theater.elapsedSec / state.theater.durationSec, 0, 1),
  };
}

export function hasActiveRenderWork(state: AmbientEngineState): boolean {
  return (
    state.config.effect !== 'off' ||
    state.burstParticles.length > 0 ||
    defaultEasterEggDirector.isActive(state.theater)
  );
}

export function spawnBurst(
  state: AmbientEngineState,
  x: number,
  y: number,
  scheme: ThemeBaseScheme = state.config.scheme,
  variant: BurstVariant = 'celebration',
  options?: { count?: number; festival?: FestivalId | null; rng?: RandomSource },
): BurstParticle[] {
  const rng = options?.rng ?? Math.random;
  const count = Math.round(
    clampNumber(
      options?.count ?? BURST_DEFAULT_COUNTS[variant],
      BURST_PARTICLE_MIN,
      BURST_PARTICLE_MAX,
    ),
  );
  const colors = burstPalette(variant, scheme, options?.festival ?? null);
  const shapes: readonly BurstParticleShape[] = ['star', 'confetti', 'spark', 'ring'];
  const spawned: BurstParticle[] = [];

  for (let i = 0; i < count; i++) {
    const baseAngle = (Math.PI * 2 * i) / count + randRange(rng, -0.14, 0.14);
    const speed = randRange(rng, 110, 320);
    const shape = pickItem(rng, shapes);
    const particle: BurstParticle = {
      shape,
      x,
      y,
      vx: Math.cos(baseAngle) * speed,
      vy: Math.sin(baseAngle) * speed - randRange(rng, 55, 130),
      size: shape === 'ring' ? randRange(rng, 4.5, 7.5) : randRange(rng, 3.2, 6.8),
      rotation: randRange(rng, 0, Math.PI * 2),
      rotationSpeed: randRange(rng, -5.5, 5.5),
      flipPhase: randRange(rng, 0, Math.PI * 2),
      flipSpeed: randRange(rng, 4.0, 9.0),
      age: 0,
      maxAge: randRange(rng, 1.05, BURST_MAX_LIFETIME_SEC - 0.02),
      alpha: 0.95,
      drag: randRange(rng, 2.2, 3.4),
      gravity: shape === 'spark' ? 250 : 340,
      color: pickItem(rng, colors),
    };
    spawned.push(particle);
    state.burstParticles.push(particle);
  }
  return spawned;
}

export function stepAmbientEngine(
  state: AmbientEngineState,
  input: AmbientFrameInput,
  rng: RandomSource = Math.random,
): void {
  const dt = clampNumber(input.dtSec, 0, MAX_FRAME_DT_SEC);
  if (dt <= 0) return;

  state.elapsedSec += dt;
  const { config } = state;
  const { width, height } = config;
  const profile = INTENSITY_PROFILES[config.intensity];
  const targetVu = clampNumber(input.vuLevel ?? 0, 0, 1);
  const vuBlend = targetVu > state.smoothedVu ? 1 - Math.exp(-dt * 12) : 1 - Math.exp(-dt * 4.5);
  state.smoothedVu += (targetVu - state.smoothedVu) * vuBlend;
  const pointer = input.pointer?.active ? input.pointer : null;

  if (config.effect !== 'off') {
    const plugin = ambientModeRegistry.get(config.effect);
    for (const ribbon of state.ribbons) ribbon.phase += ribbon.speed * profile.speedScale * dt;
    plugin?.stepExtras?.(state, dt, rng);
    const vuBoost = plugin?.vuReactive ? state.smoothedVu : 0;

    for (const p of state.particles) {
      p.phase += p.swayFreq * dt;
      p.rotation += p.rotationSpeed * dt;
      if (p.flipSpeed !== 0) p.flipPhase += p.flipSpeed * dt;

      if (p.kind === 'aurora-star') {
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        p.alpha = clampNumber(
          p.baseAlpha * (0.42 + 0.58 * (0.5 + 0.5 * Math.sin(p.phase * 1.4))),
          0,
          profile.maxAlpha,
        );
        if (p.x < 4) p.x = width - 4;
        if (p.x > width - 4) p.x = 4;
        if (p.y < 4) p.y = height * 0.76;
        if (p.y > height * 0.8) p.y = 6;
        continue;
      }

      const depthFactor = p.layer === 0 ? 0.65 : p.layer === 1 ? 1.0 : 1.28;
      let windFx = 0;
      let windFy = 0;
      if (pointer) {
        const dx = p.x - pointer.x;
        const dy = p.y - pointer.y;
        const distSq = dx * dx + dy * dy;
        if (distSq > 1 && distSq < 150 * 150) {
          const dist = Math.sqrt(distSq);
          const falloff = (1 - dist / 150) * depthFactor;
          windFx = clampNumber(pointer.vx * 0.22 + (dx / dist) * 28, -90, 90) * falloff;
          windFy = clampNumber(pointer.vy * 0.14 + (dy / dist) * 16, -55, 55) * falloff;
        }
      }

      const speedMul = profile.speedScale * (1 + vuBoost * 0.55);
      p.x += (p.vx + Math.cos(p.phase) * p.swayAmp + windFx) * speedMul * dt;
      p.y += (p.vy + windFy) * speedMul * dt;

      if (p.kind === 'firefly-orb' || p.kind === 'music-note') {
        p.alpha = clampNumber(
          p.baseAlpha * (0.68 + 0.32 * Math.sin(p.phase * 1.5)) * (0.78 + vuBoost * 0.52),
          0,
          profile.maxAlpha,
        );
      } else if (
        p.kind === 'festive-star' ||
        p.kind === 'ember-spark' ||
        p.kind === 'galaxy-spark'
      ) {
        p.alpha = clampNumber(
          p.baseAlpha * (0.55 + 0.45 * Math.sin(p.phase * 1.8)),
          0,
          profile.maxAlpha,
        );
      } else {
        p.alpha = clampNumber(p.baseAlpha, 0, profile.maxAlpha);
      }

      if (
        (p.vy >= 0 && p.y > height + 36) ||
        (p.vy < 0 && p.y < -42) ||
        p.x < -56 ||
        p.x > width + 56
      ) {
        if (plugin?.respawnParticle) {
          plugin.respawnParticle(p, config, rng);
        } else {
          p.x = randRange(rng, -16, width + 16);
          p.y = randRange(rng, -36, -8);
        }
      }
    }
  }

  if (defaultEasterEggDirector.isActive(state.theater)) {
    defaultEasterEggDirector.step(state.theater, { width, height, scheme: config.scheme, rng }, dt);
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
    bp.alpha = clampNumber((1 - progress) * (1 - progress * 0.35), 0, 0.96);
  }
}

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
  const dpr = clampNumber(rawDpr, 1, maxDpr);
  const backingW = Math.round(safeW * dpr);
  const backingH = Math.round(safeH * dpr);
  if (canvas.width !== backingW) canvas.width = backingW;
  if (canvas.height !== backingH) canvas.height = backingH;
  return dpr;
}
