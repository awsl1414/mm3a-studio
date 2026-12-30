import type { RandomSource } from '../ambient/types';
import type { FestivalId, ThemeBaseScheme } from '../types';

export type InteractiveShowId = 'overdrive' | 'badge-ripple';
export type ShowId = FestivalId | InteractiveShowId;
export type ShowCategory = 'festival' | 'interactive';
export type ShowAct = 'idle' | 'opening' | 'climax' | 'finale';

export type PropTrajectory =
  'rise-up' | 'glide-arc' | 'orbit-spin' | 'float-sway' | 'zigzag-dart' | 'fall-drift';

/** 兼容既有掉落物类型枚举（供测试、DevLab 与历史调用方读取）。 */
export type LegacyDropKind =
  | 'gift'
  | 'red-packet'
  | 'lantern'
  | 'zongzi'
  | 'mooncake'
  | 'candy'
  | 'pumpkin'
  | 'heart'
  | 'bubble'
  | 'firework-tag';

/** 全部 15 节日专属精绘互动道具标识（零通用图标复用）。 */
export type PropArtworkId =
  | 'fu-red-packet'
  | 'palace-lantern'
  | 'kongming-lantern'
  | 'mooncake-box'
  | 'origami-magpie'
  | 'star-wish-bottle'
  | 'emerald-zongzi'
  | 'fragrant-sachet'
  | 'ribbon-gift-box'
  | 'candy-cane'
  | 'jack-o-lantern'
  | 'spectral-candy'
  | 'champagne-popper'
  | 'golden-firework-emblem'
  | 'autumn-maple-charm'
  | 'wax-love-letter'
  | 'glass-heart-prism'
  | 'flat-calibration-cube'
  | 'vintage-vinyl-disc'
  | 'rainbow-soap-bubble'
  | 'origami-airplane'
  | 'pcb-audio-chip';

export interface TheaterPropSpec {
  readonly artworkId: PropArtworkId;
  readonly legacyKind: LegacyDropKind;
  readonly trajectory: PropTrajectory;
  readonly minDurationMs: number;
  readonly maxDurationMs: number;
  readonly sizePx: number;
  readonly wobbleSnapOnClick?: boolean;
}

/** 剧场层粒子精灵种类（全部预烘焙至离屏 Sprite Atlas，每帧零新建渐变/文字）。 */
export type TheaterSpriteKind =
  | 'firework-spark'
  | 'willow-ember'
  | 'ingot-glint'
  | 'kongming-mini'
  | 'candle-bokeh'
  | 'osmanthus-bloom'
  | 'magpie-feather'
  | 'bamboo-sweep'
  | 'snow-crystal-bright'
  | 'fairy-bulb'
  | 'bat-silhouette'
  | 'mist-puff'
  | 'spirit-flame'
  | 'champagne-bubble'
  | 'maple-leaf'
  | 'rose-petal'
  | 'heart-prism-shard'
  | 'sunbeam-ray'
  | 'vinyl-note'
  | 'rainbow-bubble'
  | 'tiny-plane'
  | 'matrix-token'
  | 'neon-spark'
  | 'confetti-ribbon'
  | 'four-star'
  | 'full-moon-disc';

export interface TheaterParticle {
  kind: TheaterSpriteKind;
  x: number;
  y: number;
  vx: number;
  vy: number;
  size: number;
  alpha: number;
  baseAlpha: number;
  rotation: number;
  rotationSpeed: number;
  flipPhase: number;
  flipSpeed: number;
  swayAmp: number;
  swayFreq: number;
  phase: number;
  age: number;
  maxAge: number;
  gravity: number;
  drag: number;
  color: string;
  secondaryColor: string;
  glyph?: string;
  flicker?: boolean;
  /** 国庆/春节二次裂变子火花标记（寿命终结时派生短距金色闪星）。 */
  cracklingSubBurst?: boolean;
}

export interface FireworkShell {
  x: number;
  y: number;
  vx: number;
  vy: number;
  targetY: number;
  color: string;
  secondaryColor: string;
  style: 'chrysanthemum-willow' | 'dual-crackling';
  trailAccumSec: number;
}

export interface TheaterRipple {
  x: number;
  y: number;
  radius: number;
  maxRadius: number;
  age: number;
  maxAge: number;
  color: string;
  secondaryColor: string;
  lineWidth: number;
  rings: number;
  style: 'moonlight' | 'jade-water' | 'heartbeat' | 'auspicious' | 'sonic' | 'telemetry';
}

export interface TheaterLaserBeam {
  kind: 'flat-0db' | 'scanline' | 'constellation' | 'melody-arc' | 'overdrive-sweep';
  x: number;
  y: number;
  age: number;
  maxAge: number;
  color: string;
  secondaryColor: string;
  points?: ReadonlyArray<readonly [number, number]>;
}

export interface TheaterStageState {
  showId: ShowId | null;
  category: ShowCategory | null;
  act: ShowAct;
  elapsedSec: number;
  durationSec: number;
  openingEndSec: number;
  climaxEndSec: number;
  intensityAlpha: number;
  particles: TheaterParticle[];
  shells: FireworkShell[];
  ripples: TheaterRipple[];
  beams: TheaterLaserBeam[];
  emitTimers: Record<string, number>;
}

export interface TheaterStepContext {
  readonly width: number;
  readonly height: number;
  readonly scheme: ThemeBaseScheme;
  readonly rng: RandomSource;
}

/** 离屏 Sprite Atlas 贴图适配器（供剧场背景绘制函数无循环依赖地复用预烘焙精灵）。 */
export interface TheaterSpriteBlitter {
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
  ): boolean;
}

/**
 * 一次性彩蛋剧场插件协议：
 * 新增第 16 个节日或新互动彩蛋仅需编写 1 个 `EasterEggShowPlugin` 并在 `show-registry.ts` 注册 1 行。
 */
export interface EasterEggShowPlugin {
  readonly id: ShowId;
  readonly category: ShowCategory;
  readonly durationSec: number;
  readonly openingEndSec: number;
  readonly climaxEndSec: number;
  readonly defaultTrajectory: PropTrajectory;
  readonly accentHex: string;
  readonly propPool: readonly TheaterPropSpec[];
  readonly burstPalette: (scheme: ThemeBaseScheme) => readonly string[];
  /** 用于在演出启动前一次性预烘焙该剧场的全部精灵纹理。 */
  readonly getAtlasSeedSprites: (scheme: ThemeBaseScheme) => ReadonlyArray<{
    kind: TheaterSpriteKind;
    color: string;
    secondaryColor: string;
    glyph?: string;
  }>;
  initStage(stage: TheaterStageState, ctx: TheaterStepContext): void;
  stepStage(stage: TheaterStageState, ctx: TheaterStepContext, dt: number): void;
  renderBackdrop?(
    ctx: CanvasRenderingContext2D,
    stage: TheaterStageState,
    blitter: TheaterSpriteBlitter | null,
    width: number,
    height: number,
    scheme: ThemeBaseScheme,
  ): void;
  spawnPropClickBurst(
    stage: TheaterStageState,
    x: number,
    y: number,
    scheme: ThemeBaseScheme,
    rng: RandomSource,
    width: number,
    height: number,
  ): void;
}

export function createEmptyTheaterStage(): TheaterStageState {
  return {
    showId: null,
    category: null,
    act: 'idle',
    elapsedSec: 0,
    durationSec: 0,
    openingEndSec: 0,
    climaxEndSec: 0,
    intensityAlpha: 0,
    particles: [],
    shells: [],
    ripples: [],
    beams: [],
    emitTimers: {},
  };
}
