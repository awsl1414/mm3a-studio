import { pickItem, randRange } from '../ambient/types';
import type { FestivalId, ThemeBaseScheme } from '../types';
import type {
  EasterEggShowPlugin,
  FireworkShell,
  PropTrajectory,
  TheaterLaserBeam,
  TheaterParticle,
  TheaterPropSpec,
  TheaterRipple,
  TheaterSpriteBlitter,
  TheaterSpriteKind,
  TheaterStageState,
  TheaterStepContext,
} from './types';

export const DEFAULT_FESTIVAL_DURATION_SEC = 7.5;
export const DEFAULT_FESTIVAL_OPENING_END_SEC = 1.2;
export const DEFAULT_FESTIVAL_CLIMAX_END_SEC = 5.8;

export function pushTheaterParticle(
  stage: TheaterStageState,
  partial: Pick<
    TheaterParticle,
    'kind' | 'x' | 'y' | 'vx' | 'vy' | 'size' | 'color' | 'secondaryColor' | 'maxAge'
  > &
    Partial<TheaterParticle>,
): void {
  if (stage.particles.length >= 220) return;
  const alpha = partial.alpha ?? 0.9;
  stage.particles.push({
    alpha,
    baseAlpha: partial.baseAlpha ?? alpha,
    rotation: 0,
    rotationSpeed: 0,
    flipPhase: 0,
    flipSpeed: 0,
    swayAmp: 0,
    swayFreq: 0,
    phase: 0,
    age: 0,
    gravity: 0,
    drag: 0,
    ...partial,
  });
}

export function isShowActiveAct(stage: TheaterStageState): boolean {
  return stage.act === 'opening' || stage.act === 'climax';
}

export function tickEmitTimer(
  stage: TheaterStageState,
  key: string,
  dt: number,
  nextDelay: () => number,
  onEmit: () => void,
): void {
  if (!isShowActiveAct(stage)) return;
  const next = (stage.emitTimers[key] ?? 0) - dt;
  stage.emitTimers[key] = next;
  if (next <= 0) {
    onEmit();
    stage.emitTimers[key] = nextDelay();
  }
}

export function pushTheaterRipple(
  stage: TheaterStageState,
  x: number,
  y: number,
  color: string,
  secondaryColor: string,
  style: TheaterRipple['style'],
  overrides?: Partial<
    Pick<TheaterRipple, 'radius' | 'maxRadius' | 'maxAge' | 'lineWidth' | 'rings'>
  >,
): void {
  stage.ripples.push({
    x,
    y,
    radius: overrides?.radius ?? 10,
    maxRadius: overrides?.maxRadius ?? 118,
    age: 0,
    maxAge: overrides?.maxAge ?? 1.1,
    color,
    secondaryColor,
    lineWidth: overrides?.lineWidth ?? 2.0,
    rings: overrides?.rings ?? 2,
    style,
  });
}

export function launchFireworkShell(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  opts: {
    x: number;
    targetY: number;
    vxRange?: readonly [number, number];
    vyRange: readonly [number, number];
    color: string;
    secondaryColor: string;
    style: FireworkShell['style'];
  },
): void {
  const vx = opts.vxRange
    ? randRange(ctx.rng, opts.vxRange[0], opts.vxRange[1])
    : randRange(ctx.rng, -24, 24);
  stage.shells.push({
    x: opts.x,
    y: ctx.height + 12,
    vx,
    vy: -randRange(ctx.rng, opts.vyRange[0], opts.vyRange[1]),
    targetY: opts.targetY,
    color: opts.color,
    secondaryColor: opts.secondaryColor,
    style: opts.style,
    trailAccumSec: 0,
  });
}

export interface RadialBurstConfig {
  count: number;
  ripple?: {
    colorIndex?: number;
    secondaryIndex?: number;
    style: TheaterRipple['style'];
    radius?: number;
    maxRadius?: number;
    maxAge?: number;
    lineWidth?: number;
    rings?: number;
  };
  beam?: {
    kind: TheaterLaserBeam['kind'];
    colorIndex?: number;
    secondaryIndex?: number;
    maxAge: number;
    constellation?: boolean;
  };
  kindAt: (i: number) => TheaterSpriteKind;
  speedRange: readonly [number, number];
  angleMode?: 'full' | 'fountain' | 'arc';
  vyBias?: number;
  vyScale?: number;
  sizeRange: (kind: TheaterSpriteKind, i: number) => readonly [number, number];
  alpha?: number;
  maxAgeRange: readonly [number, number];
  gravity?: (kind: TheaterSpriteKind, i: number) => number;
  drag?: number;
  rotSpeed?: readonly [number, number];
  flipSpeed?: readonly [number, number];
  swayAmp?: number;
  swayFreq?: number;
  colorAt?: (
    i: number,
    pal: readonly string[],
    scheme: ThemeBaseScheme,
    rng: TheaterStepContext['rng'],
  ) => string;
  secondaryAt?: (i: number, pal: readonly string[]) => string;
  glyphPool?: readonly string[];
  flicker?: boolean;
  cracklingAt?: (i: number) => boolean;
}

export function spawnRadialBurst(
  stage: TheaterStageState,
  x: number,
  y: number,
  pal: readonly string[],
  scheme: ThemeBaseScheme,
  rng: TheaterStepContext['rng'],
  cfg: RadialBurstConfig,
): void {
  if (cfg.ripple) {
    pushTheaterRipple(
      stage,
      x,
      y,
      pal[cfg.ripple.colorIndex ?? 0],
      pal[cfg.ripple.secondaryIndex ?? 1],
      cfg.ripple.style,
      cfg.ripple,
    );
  }
  if (cfg.beam) {
    let points: Array<readonly [number, number]> | undefined;
    if (cfg.beam.constellation) {
      points = [[x, y]];
      for (let i = 0; i < 4; i++) {
        const ang = (Math.PI * 2 * i) / 4 + randRange(rng, -0.35, 0.35);
        const dist = randRange(rng, 48, 96);
        points.push([x + Math.cos(ang) * dist, y + Math.sin(ang) * dist]);
      }
    }
    stage.beams.push({
      kind: cfg.beam.kind,
      x,
      y,
      age: 0,
      maxAge: cfg.beam.maxAge,
      color: pal[cfg.beam.colorIndex ?? 0],
      secondaryColor: pal[cfg.beam.secondaryIndex ?? 1],
      ...(points ? { points } : {}),
    });
  }

  for (let i = 0; i < cfg.count; i++) {
    const kind = cfg.kindAt(i);
    const ang =
      cfg.angleMode === 'fountain'
        ? -Math.PI / 2 + randRange(rng, -0.58, 0.58)
        : cfg.angleMode === 'arc'
          ? -Math.PI * 0.85 + (Math.PI * 0.7 * i) / Math.max(1, cfg.count - 1)
          : (Math.PI * 2 * i) / cfg.count + randRange(rng, -0.06, 0.06);
    const speed = randRange(rng, cfg.speedRange[0], cfg.speedRange[1]);
    const [sMin, sMax] = cfg.sizeRange(kind, i);
    const rot = cfg.rotSpeed ? randRange(rng, cfg.rotSpeed[0], cfg.rotSpeed[1]) : 0;
    const flip = cfg.flipSpeed ? randRange(rng, cfg.flipSpeed[0], cfg.flipSpeed[1]) : 0;
    pushTheaterParticle(stage, {
      kind,
      x,
      y,
      vx: Math.cos(ang) * speed,
      vy: Math.sin(ang) * speed * (cfg.vyScale ?? 1) + (cfg.vyBias ?? 0),
      size: randRange(rng, sMin, sMax),
      alpha: cfg.alpha ?? 0.94,
      rotation: randRange(rng, 0, Math.PI * 2),
      rotationSpeed: rot,
      flipPhase: flip ? randRange(rng, 0, Math.PI * 2) : 0,
      flipSpeed: flip,
      swayAmp: cfg.swayAmp ?? 0,
      swayFreq: cfg.swayFreq ?? 0,
      phase: randRange(rng, 0, Math.PI * 2),
      maxAge: randRange(rng, cfg.maxAgeRange[0], cfg.maxAgeRange[1]),
      gravity: cfg.gravity ? cfg.gravity(kind, i) : 0,
      drag: cfg.drag ?? 1.7,
      color: cfg.colorAt ? cfg.colorAt(i, pal, scheme, rng) : pickItem(rng, pal),
      secondaryColor: cfg.secondaryAt ? cfg.secondaryAt(i, pal) : pal[1],
      ...(cfg.glyphPool ? { glyph: pickItem(rng, cfg.glyphPool) } : {}),
      flicker: cfg.flicker,
      cracklingSubBurst: cfg.cracklingAt?.(i),
    });
  }
}

export interface FestivalShowDescriptor {
  id: FestivalId;
  defaultTrajectory: PropTrajectory;
  accentHex: string;
  propPool: readonly TheaterPropSpec[];
  palettes: {
    readonly light: readonly string[];
    readonly dark: readonly string[];
  };
  atlasSeeds: (
    pal: readonly string[],
    scheme: ThemeBaseScheme,
  ) => ReadonlyArray<{
    kind: TheaterSpriteKind;
    color: string;
    secondaryColor: string;
    glyph?: string;
  }>;
  initStage: (stage: TheaterStageState, ctx: TheaterStepContext, pal: readonly string[]) => void;
  stepStage: (
    stage: TheaterStageState,
    ctx: TheaterStepContext,
    dt: number,
    pal: readonly string[],
  ) => void;
  renderBackdrop?: (
    ctx: CanvasRenderingContext2D,
    stage: TheaterStageState,
    blitter: TheaterSpriteBlitter | null,
    width: number,
    height: number,
    scheme: ThemeBaseScheme,
    pal: readonly string[],
  ) => void;
  burst: RadialBurstConfig;
}

export function createFestivalShow(desc: FestivalShowDescriptor): EasterEggShowPlugin {
  const burstPalette = (scheme: ThemeBaseScheme) =>
    scheme === 'light' ? desc.palettes.light : desc.palettes.dark;
  return {
    id: desc.id,
    category: 'festival',
    durationSec: DEFAULT_FESTIVAL_DURATION_SEC,
    openingEndSec: DEFAULT_FESTIVAL_OPENING_END_SEC,
    climaxEndSec: DEFAULT_FESTIVAL_CLIMAX_END_SEC,
    defaultTrajectory: desc.defaultTrajectory,
    accentHex: desc.accentHex,
    propPool: desc.propPool,
    burstPalette,
    getAtlasSeedSprites: (scheme) => desc.atlasSeeds(burstPalette(scheme), scheme),
    initStage: (stage, ctx) => desc.initStage(stage, ctx, burstPalette(ctx.scheme)),
    stepStage: (stage, ctx, dt) => desc.stepStage(stage, ctx, dt, burstPalette(ctx.scheme)),
    ...(desc.renderBackdrop
      ? {
          renderBackdrop: (ctx, stage, blitter, width, height, scheme) =>
            desc.renderBackdrop?.(ctx, stage, blitter, width, height, scheme, burstPalette(scheme)),
        }
      : {}),
    spawnPropClickBurst: (stage, x, y, scheme, rng) =>
      spawnRadialBurst(stage, x, y, burstPalette(scheme), scheme, rng, desc.burst),
  };
}
