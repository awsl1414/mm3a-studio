import {
  type AmbientEffectMode,
  type AmbientEngineConfig,
  type AmbientModePlugin,
  type AmbientParticle,
  type AmbientParticleKind,
  type AmbientSpawnContext,
  type AuroraMeteor,
  type AuroraRibbon,
  ambientModeRegistry,
  clampNumber,
  INTENSITY_PROFILES,
  type IntensityProfile,
  type PointerWindState,
  pickItem,
  type RandomSource,
  randRange,
} from './ambient';
import {
  createEmptyTheaterStage,
  defaultEasterEggDirector,
  easterEggShowRegistry,
  type ShowAct,
  type ShowId,
  type TheaterSpriteBlitter,
  type TheaterSpriteKind,
  type TheaterStageState,
} from './easter-eggs/index';
import type {
  AmbientEffectIntensity,
  AmbientVisualEffect,
  FestivalId,
  ThemeBaseScheme,
} from './types';

export type {
  AmbientEffectMode,
  AmbientEngineConfig,
  AmbientParticle,
  AmbientParticleKind,
  AuroraMeteor,
  AuroraRibbon,
  IntensityProfile,
  PointerWindState,
  RandomSource,
};
export { INTENSITY_PROFILES };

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
  /** Layer B：一次性彩蛋剧场舞台态（与 Layer A 常驻氛围完全隔离）。 */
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
  const area = width * height;
  const baseline = 1100 * 720;
  return clampNumber(Math.sqrt(area / baseline), 0.45, 1.35);
}

/** 按全部 15 个经典节日返回专属星尘爆破配色（统一委托剧场插件单一真相源）。 */
export function festivalBurstPalette(
  festival: FestivalId,
  scheme: ThemeBaseScheme,
): readonly string[] {
  const plugin = easterEggShowRegistry.getFestival(festival);
  if (plugin) {
    return plugin.burstPalette(scheme);
  }
  return scheme === 'light'
    ? ['#dc2626', '#d97706', '#ec4899', '#0284c7']
    : ['#f87171', '#fcd34d', '#f9a8d4', '#7dd3fc'];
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
  const profile = INTENSITY_PROFILES[intensity];
  const areaScale = areaDensityFactor(width, height);
  return Math.max(8, Math.round(plugin.baseParticleCount * profile.densityScale * areaScale));
}

function populatePersistentLayer(
  config: AmbientEngineConfig,
  rng: RandomSource,
): { particles: AmbientParticle[]; ribbons: AuroraRibbon[] } {
  const { effect, intensity, scheme, festival, width, height } = config;
  if (effect === 'off') {
    return { particles: [], ribbons: [] };
  }
  const plugin = ambientModeRegistry.get(effect);
  if (!plugin) {
    return { particles: [], ribbons: [] };
  }
  const profile = INTENSITY_PROFILES[intensity];
  const count = targetParticleCount(effect, intensity, width, height);
  const spawnCtx: AmbientSpawnContext = {
    width,
    height,
    scheme,
    festival,
    maxAlpha: profile.maxAlpha,
    rng,
  };

  const particles: AmbientParticle[] = [];
  for (let i = 0; i < count; i++) {
    particles.push(plugin.createParticle(spawnCtx, true));
  }
  particles.sort((a, b) => a.layer - b.layer);

  const ribbons = plugin.createRibbons ? plugin.createRibbons(spawnCtx) : [];
  return { particles, ribbons };
}

/** 创建氛围与剧场双层引擎初始状态；`effect === 'off'` 时严格分配 0 个常驻粒子。 */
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

/** 更新 Layer A 常驻配置（完整保留正在播放的 Layer B 剧场与一次性礼花，零互相干扰）。 */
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
  const { particles, ribbons } = populatePersistentLayer(nextConfig, rng);
  state.config = nextConfig;
  state.particles = particles;
  state.ribbons = ribbons;
  state.meteors = [];
  state.meteorCooldownSec = randRange(rng, 2.2, 4.8);
  return state;
}

/** 窗口尺寸变化时平滑重投影现有粒子并调整目标密度，避免画面闪跳。 */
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
  const plugin: AmbientModePlugin | null =
    state.config.effect !== 'off' ? ambientModeRegistry.get(state.config.effect) : null;
  const profile = INTENSITY_PROFILES[state.config.intensity];
  const spawnCtx: AmbientSpawnContext = {
    width: dims.width,
    height: dims.height,
    scheme: state.config.scheme,
    festival: state.config.festival,
    maxAlpha: profile.maxAlpha,
    rng,
  };

  while (state.particles.length > desired) {
    state.particles.pop();
  }
  while (state.particles.length < desired && plugin) {
    state.particles.push(plugin.createParticle(spawnCtx, true));
  }
  state.particles.sort((a, b) => a.layer - b.layer);
}

/** 在 Layer B 启动一场有限时长的彩蛋剧场演出，绝不修改 Layer A `config.effect`。 */
export function launchTheaterShow(
  state: AmbientEngineState,
  showId: ShowId,
  rng: RandomSource = Math.random,
): boolean {
  const plugin = defaultEasterEggDirector.startShow(state.theater, showId, {
    width: state.config.width,
    height: state.config.height,
    scheme: state.config.scheme,
    rng,
  });
  return plugin !== null;
}

/** 立即停止当前 Layer B 彩蛋剧场并清空剧场粒子，绝不影响 Layer A 常驻氛围。 */
export function stopTheaterShow(state: AmbientEngineState): void {
  defaultEasterEggDirector.stopShow(state.theater);
}

/** 在点击坐标触发指定剧场的专属道具点击庆祝爆破。 */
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

/** 判定双层引擎是否仍有渲染任务（全关且无活跃剧场/礼花时严格返回 `false`，达成 0 RAF / 0% CPU）。 */
export function hasActiveRenderWork(state: AmbientEngineState): boolean {
  return (
    state.config.effect !== 'off' ||
    state.burstParticles.length > 0 ||
    defaultEasterEggDirector.isActive(state.theater)
  );
}

export function resolveBurstCount(variant: BurstVariant, requested?: number): number {
  const raw = requested ?? BURST_DEFAULT_COUNTS[variant];
  return Math.round(clampNumber(raw, BURST_PARTICLE_MIN, BURST_PARTICLE_MAX));
}

/** 在指定视口坐标绽放一次性璀璨星尘彩屑（28–42 颗，含重力阻尼，1.6 秒内自动归零）。 */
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
    const shape = pickItem(rng, shapes);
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
      color: pickItem(rng, colors),
    };
    spawned.push(particle);
    state.burstParticles.push(particle);
  }

  return spawned;
}

/** 双层纯物理帧步进函数（Layer A 委托常驻插件注册表，Layer B 委托彩蛋剧场导演）。 */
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

  // Layer A：常驻氛围层步进
  if (config.effect !== 'off') {
    const plugin = ambientModeRegistry.get(config.effect);
    for (const ribbon of state.ribbons) {
      ribbon.phase += ribbon.speed * profile.speedScale * dt;
    }
    plugin?.stepExtras?.(state, dt, rng);

    const vuBoost = plugin?.vuReactive ? state.smoothedVu : 0;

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
        p.alpha = clampNumber(p.baseAlpha * twinkle, 0, profile.maxAlpha);
        if (p.x < 4) p.x = width - 4;
        if (p.x > width - 4) p.x = 4;
        if (p.y < 4) p.y = height * 0.76;
        if (p.y > height * 0.8) p.y = 6;
        continue;
      }

      const depthFactor = p.layer === 0 ? 0.65 : p.layer === 1 ? 1.0 : 1.28;
      const swayVx = Math.cos(p.phase) * p.swayAmp;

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
          windFx = clampNumber(pointer.vx * 0.22 + (dx / dist) * 28, -90, 90) * falloff;
          windFy = clampNumber(pointer.vy * 0.14 + (dy / dist) * 16, -55, 55) * falloff;
        }
      }

      const speedMul = profile.speedScale * (1 + vuBoost * 0.55);
      p.x += (p.vx + swayVx + windFx) * speedMul * dt;
      p.y += (p.vy + windFy) * speedMul * dt;

      if (p.kind === 'firefly-orb' || p.kind === 'music-note') {
        const pulse = 0.68 + 0.32 * Math.sin(p.phase * 1.5);
        const vuGlow = 0.78 + vuBoost * 0.52;
        p.alpha = clampNumber(p.baseAlpha * pulse * vuGlow, 0, profile.maxAlpha);
      } else if (
        p.kind === 'festive-star' ||
        p.kind === 'ember-spark' ||
        p.kind === 'galaxy-spark'
      ) {
        const shimmer = 0.55 + 0.45 * Math.sin(p.phase * 1.8);
        p.alpha = clampNumber(p.baseAlpha * shimmer, 0, profile.maxAlpha);
      } else {
        p.alpha = clampNumber(p.baseAlpha, 0, profile.maxAlpha);
      }

      const outBottom = p.vy >= 0 && p.y > height + 36;
      const outTop = p.vy < 0 && p.y < -42;
      const outHorizontal = p.x < -56 || p.x > width + 56;
      if (outBottom || outTop || outHorizontal) {
        if (plugin?.respawnParticle) {
          plugin.respawnParticle(p, config, rng);
        } else {
          p.x = randRange(rng, -16, width + 16);
          p.y = randRange(rng, -36, -8);
        }
      }
    }
  }

  // Layer B：一次性彩蛋剧场三幕步进
  if (defaultEasterEggDirector.isActive(state.theater)) {
    defaultEasterEggDirector.step(state.theater, { width, height, scheme: config.scheme, rng }, dt);
  }

  // 一次性礼花爆破衰减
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

/** 同步 2× Retina Canvas 物理像素尺寸，限制最高 DPR 为 2 保持高刷流畅。 */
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

/* -------------------------------------------------------------------------- */
/* 预烘焙几何绘制原语（仅在离屏 Atlas 烘焙阶段执行，主循环零渐变/零 fillText）   */
/* -------------------------------------------------------------------------- */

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

function drawSnowCrystal(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
): void {
  ctx.strokeStyle = color;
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
  ctx.fillStyle = secondaryColor;
  ctx.beginPath();
  ctx.arc(0, 0, Math.max(0.9, r * 0.14), 0, Math.PI * 2);
  ctx.fill();
}

function drawSakuraPetalShape(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
): void {
  const grad = ctx.createLinearGradient(0, -r, 0, r);
  grad.addColorStop(0, secondaryColor);
  grad.addColorStop(1, color);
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

function drawMusicNoteShape(
  ctx: CanvasRenderingContext2D,
  s: number,
  color: string,
  noteStyle?: 'eighth' | 'beamed',
): void {
  ctx.fillStyle = color;
  ctx.strokeStyle = color;
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  if (noteStyle === 'beamed') {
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

function drawSoftHeartShape(
  ctx: CanvasRenderingContext2D,
  size: number,
  color: string,
  secondaryColor: string,
): void {
  const s = size * 0.55;
  const grad = ctx.createLinearGradient(0, -s, 0, s);
  grad.addColorStop(0, secondaryColor);
  grad.addColorStop(1, color);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.moveTo(0, s * 0.95);
  ctx.bezierCurveTo(-s * 1.35, s * 0.15, -s * 1.15, -s * 1.05, 0, -s * 0.32);
  ctx.bezierCurveTo(s * 1.15, -s * 1.05, s * 1.35, s * 0.15, 0, s * 0.95);
  ctx.closePath();
  ctx.fill();
}

function drawSkyLanternShape(
  ctx: CanvasRenderingContext2D,
  s: number,
  color: string,
  secondaryColor: string,
): void {
  const glow = ctx.createRadialGradient(0, s * 0.1, 0, 0, 0, s * 1.9);
  glow.addColorStop(0, secondaryColor);
  glow.addColorStop(0.55, color);
  glow.addColorStop(1, 'rgba(255,255,255,0)');
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(0, 0, s * 1.9, 0, Math.PI * 2);
  ctx.fill();

  const body = ctx.createLinearGradient(0, -s * 0.72, 0, s * 0.65);
  body.addColorStop(0, color);
  body.addColorStop(1, secondaryColor);
  ctx.fillStyle = body;
  ctx.beginPath();
  ctx.moveTo(-s * 0.42, -s * 0.64);
  ctx.quadraticCurveTo(0, -s * 0.92, s * 0.42, -s * 0.64);
  ctx.lineTo(s * 0.32, s * 0.52);
  ctx.lineTo(-s * 0.32, s * 0.52);
  ctx.closePath();
  ctx.fill();
}

function drawPaperPlaneShape(
  ctx: CanvasRenderingContext2D,
  s: number,
  color: string,
  secondaryColor: string,
): void {
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(s, 0);
  ctx.lineTo(-s * 0.85, -s * 0.55);
  ctx.lineTo(-s * 0.45, 0.04 * s);
  ctx.closePath();
  ctx.fill();
  ctx.fillStyle = secondaryColor;
  ctx.globalAlpha = 0.78;
  ctx.beginPath();
  ctx.moveTo(s, 0);
  ctx.lineTo(-s * 0.45, 0.04 * s);
  ctx.lineTo(-s * 0.62, s * 0.52);
  ctx.closePath();
  ctx.fill();
}

function drawLeafShape(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
  slender: boolean,
): void {
  const widthFactor = slender ? 0.24 : 0.44;
  const grad = ctx.createLinearGradient(-r, 0, r, 0);
  grad.addColorStop(0, color);
  grad.addColorStop(1, secondaryColor);
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.moveTo(-r, 0);
  ctx.quadraticCurveTo(0, -r * widthFactor * 2, r, 0);
  ctx.quadraticCurveTo(0, r * widthFactor * 2, -r, 0);
  ctx.closePath();
  ctx.fill();
  ctx.strokeStyle = secondaryColor;
  ctx.lineWidth = Math.max(0.7, r * 0.08);
  ctx.beginPath();
  ctx.moveTo(-r * 0.85, 0);
  ctx.lineTo(r * 0.8, 0);
  ctx.stroke();
}

function drawOsmanthusShape(
  ctx: CanvasRenderingContext2D,
  r: number,
  color: string,
  secondaryColor: string,
): void {
  ctx.fillStyle = color;
  for (let i = 0; i < 4; i++) {
    ctx.save();
    ctx.rotate((Math.PI / 2) * i);
    ctx.beginPath();
    ctx.ellipse(0, -r * 0.44, r * 0.26, r * 0.44, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
  ctx.fillStyle = secondaryColor;
  ctx.beginPath();
  ctx.arc(0, 0, r * 0.18, 0, Math.PI * 2);
  ctx.fill();
}

function drawTheaterSpriteToAtlasCell(
  ctx: CanvasRenderingContext2D,
  kind: TheaterSpriteKind,
  color: string,
  secondaryColor: string,
  canonicalSize: number,
  glyph?: string,
): void {
  const r = canonicalSize;
  switch (kind) {
    case 'firework-spark':
    case 'willow-ember':
    case 'candle-bokeh':
    case 'fairy-bulb':
    case 'neon-spark': {
      const halo = kind === 'fairy-bulb' || kind === 'candle-bokeh' ? r * 2.1 : r * 1.65;
      const grad = ctx.createRadialGradient(0, 0, 0, 0, 0, halo);
      grad.addColorStop(0, '#ffffff');
      grad.addColorStop(0.28, color);
      grad.addColorStop(0.65, secondaryColor);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = grad;
      ctx.beginPath();
      ctx.arc(0, 0, halo, 0, Math.PI * 2);
      ctx.fill();
      break;
    }

    case 'full-moon-disc': {
      const halo = r * 2.3;
      const glow = ctx.createRadialGradient(0, 0, r * 0.7, 0, 0, halo);
      glow.addColorStop(0, color);
      glow.addColorStop(0.55, secondaryColor);
      glow.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = glow;
      ctx.beginPath();
      ctx.arc(0, 0, halo, 0, Math.PI * 2);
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
      drawLeafShape(ctx, r, color, secondaryColor, true);
      break;

    case 'bamboo-sweep':
      drawLeafShape(ctx, r, color, secondaryColor, true);
      break;

    case 'snow-crystal-bright':
      drawSnowCrystal(ctx, r, color, secondaryColor);
      break;

    case 'bat-silhouette': {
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
    }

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

/* -------------------------------------------------------------------------- */
/* 统一离屏 Sprite Atlas（同时承载 Layer A 常驻精灵 + Layer B 剧场精灵 + 礼花）  */
/* -------------------------------------------------------------------------- */

const ATLAS_CELL_LOGICAL_SIZE = 64;
const ATLAS_COLS = 16;
const ATLAS_ROWS = 12;
const ATLAS_MAX_CELLS = ATLAS_COLS * ATLAS_ROWS;
const ATLAS_CANONICAL_SIZE = 12;

export interface SpriteAtlasCell {
  readonly sx: number;
  readonly sy: number;
  readonly sw: number;
  readonly sh: number;
  readonly logicalSize: number;
  readonly canonicalSize: number;
}

export interface SpriteAtlasSurface {
  width: number;
  height: number;
  getContext: (
    contextId: '2d',
  ) => CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D | null;
}

export type SpriteAtlasSurfaceFactory = (
  width: number,
  height: number,
) => SpriteAtlasSurface | null;

function defaultSpriteSurfaceFactory(width: number, height: number): SpriteAtlasSurface | null {
  if (typeof OffscreenCanvas !== 'undefined') {
    try {
      const offscreen = new OffscreenCanvas(width, height);
      if (offscreen.getContext('2d')) {
        return offscreen as unknown as SpriteAtlasSurface;
      }
    } catch {
      // 回退至标准 HTMLCanvasElement
    }
  }
  if (typeof document !== 'undefined') {
    try {
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      if (canvas.getContext('2d')) {
        return canvas;
      }
    } catch {
      return null;
    }
  }
  return null;
}

function particleSpriteKey(p: AmbientParticle): string {
  return `${p.kind}|${p.color}|${p.secondaryColor}|${p.glyph ?? ''}|${p.noteStyle ?? ''}`;
}

function theaterSpriteKey(
  kind: TheaterSpriteKind,
  color: string,
  secondaryColor: string,
  glyph?: string,
): string {
  return `theater|${kind}|${color}|${secondaryColor}|${glyph ?? ''}`;
}

function burstSpriteKey(shape: BurstParticleShape, color: string): string {
  return `burst|${shape}|${color}`;
}

function drawParticleToAtlasCell(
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

function drawBurstToAtlasCell(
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

/**
 * 双层共享离屏纹理图集管理器：
 * 一次性预烘焙 Layer A 粒子、Layer B 15 节日专属精灵（满月/光束/灯串/花瓣/蝙蝠/数字雨）与礼花，
 * 渲染主循环 100% 走 `ctx.drawImage`，零逐帧渐变分配与零文字光栅化 GC。
 */
export class AmbientSpriteAtlas implements TheaterSpriteBlitter {
  readonly dpr: number;
  readonly surface: SpriteAtlasSurface;
  readonly signature: string;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly cells = new Map<string, SpriteAtlasCell>();
  private readonly ribbonGradients = new Map<string, CanvasGradient>();
  private ribbonGradientOwnerCtx: CanvasRenderingContext2D | null = null;
  private nextSlot = 0;

  constructor(
    dpr: number,
    signature: string,
    surface: SpriteAtlasSurface,
    ctx: CanvasRenderingContext2D,
  ) {
    this.dpr = dpr;
    this.signature = signature;
    this.surface = surface;
    this.ctx = ctx;
  }

  get bakedCount(): number {
    return this.cells.size;
  }

  private allocateCell(
    key: string,
    drawFn: (ctx: CanvasRenderingContext2D) => void,
  ): SpriteAtlasCell | null {
    const existing = this.cells.get(key);
    if (existing) return existing;
    if (this.nextSlot >= ATLAS_MAX_CELLS) return null;

    const slot = this.nextSlot;
    this.nextSlot += 1;
    const col = slot % ATLAS_COLS;
    const row = Math.floor(slot / ATLAS_COLS);
    const cellPx = Math.round(ATLAS_CELL_LOGICAL_SIZE * this.dpr);
    const sx = col * cellPx;
    const sy = row * cellPx;

    const ctx = this.ctx;
    ctx.save();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, sx, sy);
    ctx.clearRect(0, 0, ATLAS_CELL_LOGICAL_SIZE, ATLAS_CELL_LOGICAL_SIZE);
    ctx.translate(ATLAS_CELL_LOGICAL_SIZE * 0.5, ATLAS_CELL_LOGICAL_SIZE * 0.5);
    drawFn(ctx);
    ctx.restore();

    const cell: SpriteAtlasCell = {
      sx,
      sy,
      sw: cellPx,
      sh: cellPx,
      logicalSize: ATLAS_CELL_LOGICAL_SIZE,
      canonicalSize: ATLAS_CANONICAL_SIZE,
    };
    this.cells.set(key, cell);
    return cell;
  }

  getParticleSprite(p: AmbientParticle): SpriteAtlasCell | null {
    return this.allocateCell(particleSpriteKey(p), (ctx) =>
      drawParticleToAtlasCell(ctx, p, ATLAS_CANONICAL_SIZE),
    );
  }

  getTheaterSprite(
    kind: TheaterSpriteKind,
    color: string,
    secondaryColor: string,
    glyph?: string,
  ): SpriteAtlasCell | null {
    return this.allocateCell(theaterSpriteKey(kind, color, secondaryColor, glyph), (ctx) =>
      drawTheaterSpriteToAtlasCell(ctx, kind, color, secondaryColor, ATLAS_CANONICAL_SIZE, glyph),
    );
  }

  blitTheaterSprite(
    ctx: CanvasRenderingContext2D,
    kind: TheaterSpriteKind,
    x: number,
    y: number,
    size: number,
    alpha: number,
    color: string,
    secondaryColor: string,
    options?: { rotation?: number; scaleY?: number; glyph?: string },
  ): boolean {
    if (typeof ctx.drawImage !== 'function') return false;
    const cell = this.getTheaterSprite(kind, color, secondaryColor, options?.glyph);
    if (!cell) return false;
    const drawExtent = cell.logicalSize * (size / cell.canonicalSize);
    const half = drawExtent * 0.5;
    ctx.save();
    ctx.translate(x, y);
    if (options?.rotation) ctx.rotate(options.rotation);
    if (options?.scaleY !== undefined) ctx.scale(1, options.scaleY);
    ctx.globalAlpha = clampNumber(alpha, 0, 1);
    ctx.drawImage(
      this.surface as CanvasImageSource,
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
    return true;
  }

  getBurstSprite(shape: BurstParticleShape, color: string): SpriteAtlasCell | null {
    return this.allocateCell(burstSpriteKey(shape, color), (ctx) =>
      drawBurstToAtlasCell(ctx, shape, color, ATLAS_CANONICAL_SIZE),
    );
  }

  getMeteorSprite(color: string): SpriteAtlasCell | null {
    return this.allocateCell(`meteor|${color}`, (ctx) => {
      const halfSpan = ATLAS_CELL_LOGICAL_SIZE * 0.44;
      const headX = halfSpan - 3;
      const tailX = -halfSpan;
      const grad = ctx.createLinearGradient(headX, 0, tailX, 0);
      grad.addColorStop(0, color);
      grad.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.strokeStyle = grad;
      ctx.lineWidth = 2.0;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(headX, 0);
      ctx.lineTo(tailX, 0);
      ctx.stroke();
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.arc(headX, 0, 2.2, 0, Math.PI * 2);
      ctx.fill();
    });
  }

  prebakeForState(state: AmbientEngineState): void {
    for (const p of state.particles) {
      this.getParticleSprite(p);
    }
    if (state.config.effect === 'starlight-aurora') {
      const meteorColor = state.config.scheme === 'light' ? '#0284c7' : '#e0f2fe';
      this.getMeteorSprite(meteorColor);
    }
    for (const bp of state.burstParticles) {
      this.getBurstSprite(bp.shape, bp.color);
    }
    if (state.theater.showId) {
      const plugin = easterEggShowRegistry.get(state.theater.showId);
      if (plugin) {
        for (const seed of plugin.getAtlasSeedSprites(state.config.scheme)) {
          this.getTheaterSprite(seed.kind, seed.color, seed.secondaryColor, seed.glyph);
        }
      }
      for (const tp of state.theater.particles) {
        this.getTheaterSprite(tp.kind, tp.color, tp.secondaryColor, tp.glyph);
      }
    }
  }

  getOrCreateRibbonGradient(
    ctx: CanvasRenderingContext2D,
    ribbonIndex: number,
    ribbon: AuroraRibbon,
    width: number,
    baseY: number,
  ): CanvasGradient {
    if (this.ribbonGradientOwnerCtx !== ctx) {
      this.ribbonGradients.clear();
      this.ribbonGradientOwnerCtx = ctx;
    }
    const key = `${ribbonIndex}|${Math.round(width)}|${Math.round(baseY)}|${ribbon.thickness}|${ribbon.stops.join(',')}`;
    const cached = this.ribbonGradients.get(key);
    if (cached) return cached;
    const grad = ctx.createLinearGradient(
      0,
      baseY - ribbon.thickness,
      width,
      baseY + ribbon.thickness,
    );
    grad.addColorStop(0, ribbon.stops[0]);
    grad.addColorStop(0.5, ribbon.stops[1]);
    grad.addColorStop(1, ribbon.stops[2]);
    if (this.ribbonGradients.size >= 16) {
      this.ribbonGradients.clear();
    }
    this.ribbonGradients.set(key, grad);
    return grad;
  }
}

export function buildAmbientAtlasSignature(
  config: AmbientEngineConfig,
  dpr: number,
  showId: ShowId | null = null,
): string {
  return `${config.effect}|${config.scheme}|${config.festival ?? 'none'}|${showId ?? 'none'}|${dpr.toFixed(2)}`;
}

export function createAmbientSpriteAtlas(
  state: AmbientEngineState,
  dpr = 1,
  surfaceFactory: SpriteAtlasSurfaceFactory = defaultSpriteSurfaceFactory,
): AmbientSpriteAtlas | null {
  const safeDpr = clampNumber(dpr, 1, 2);
  const cellPx = Math.round(ATLAS_CELL_LOGICAL_SIZE * safeDpr);
  const surface = surfaceFactory(ATLAS_COLS * cellPx, ATLAS_ROWS * cellPx);
  if (!surface) return null;
  const ctx = surface.getContext('2d') as CanvasRenderingContext2D | null;
  if (!ctx) return null;

  const atlas = new AmbientSpriteAtlas(
    safeDpr,
    buildAmbientAtlasSignature(state.config, safeDpr, state.theater.showId),
    surface,
    ctx,
  );
  atlas.prebakeForState(state);
  return atlas;
}

const stateAtlasCache = new WeakMap<AmbientEngineState, AmbientSpriteAtlas | null>();

function resolveAtlasForFrame(
  ctx: CanvasRenderingContext2D,
  state: AmbientEngineState,
  dpr: number,
  providedAtlas?: AmbientSpriteAtlas | null,
): AmbientSpriteAtlas | null {
  if (typeof ctx.drawImage !== 'function') {
    return null;
  }
  const expectedSig = buildAmbientAtlasSignature(
    state.config,
    clampNumber(dpr, 1, 2),
    state.theater.showId,
  );
  if (providedAtlas && providedAtlas.signature === expectedSig) {
    return providedAtlas;
  }
  const cached = stateAtlasCache.get(state);
  if (cached && cached.signature === expectedSig) {
    return cached;
  }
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
    const progress = m.age / m.maxAge;
    const alpha = Math.sin(clampNumber(progress, 0, 1) * Math.PI) * 0.82;

    if (canBlit && atlas) {
      const cell = atlas.getMeteorSprite(m.color);
      if (cell) {
        const angle = Math.atan2(ny, nx);
        const drawW = m.length + 8;
        const drawH = 12;
        ctx.save();
        ctx.translate(m.x, m.y);
        ctx.rotate(angle);
        ctx.globalAlpha = alpha;
        ctx.drawImage(
          atlas.surface as CanvasImageSource,
          cell.sx,
          cell.sy,
          cell.sw,
          cell.sh,
          -m.length,
          -drawH * 0.5,
          drawW,
          drawH,
        );
        ctx.restore();
        continue;
      }
    }

    const tailX = m.x - nx * m.length;
    const tailY = m.y - ny * m.length;
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.strokeStyle = m.color;
    ctx.lineWidth = 1.8;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(m.x, m.y);
    ctx.lineTo(tailX, tailY);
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
  if (atlas) {
    const cell = atlas.getParticleSprite(p);
    if (cell) {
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
  }

  // 无离屏贴图能力时的轻量几何回退（零逐帧新建渐变与文字）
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
    if (atlas) {
      const cell = atlas.getBurstSprite(bp.shape, bp.color);
      if (cell) {
        const drawExtent = cell.logicalSize * (bp.size / cell.canonicalSize);
        const half = drawExtent * 0.5;
        ctx.save();
        ctx.translate(bp.x, bp.y);
        ctx.rotate(bp.rotation);
        if (bp.shape === 'confetti') {
          ctx.scale(1, 0.25 + 0.75 * Math.abs(Math.cos(bp.flipPhase)));
        }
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

/** 渲染单帧：按序合成 Layer A 常驻背景层 + Layer B 彩蛋剧场层 + 一次性星尘礼花（纯 Atlas 贴图零逐帧渐变）。 */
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

  // Layer A：常驻氛围背景层
  if (effect !== 'off') {
    if (state.ribbons.length > 0) {
      drawAuroraRibbons(ctx, state.ribbons, width, height, atlas);
    }
    if (state.meteors.length > 0) {
      drawMeteors(ctx, state.meteors, atlas);
    }
    const plugin = ambientModeRegistry.get(effect);
    const vuBoost = plugin?.vuReactive ? state.smoothedVu : 0;
    for (const p of state.particles) {
      drawAmbientParticle(ctx, p, vuBoost, atlas);
    }
  }

  // Layer B：一次性节日/互动彩蛋剧场层
  if (defaultEasterEggDirector.isActive(state.theater)) {
    defaultEasterEggDirector.render(ctx, state.theater, atlas, width, height, scheme);
  }

  // 一次性星尘礼花爆破
  if (state.burstParticles.length > 0) {
    drawBurstParticles(ctx, state.burstParticles, atlas);
  }

  ctx.restore();
}
