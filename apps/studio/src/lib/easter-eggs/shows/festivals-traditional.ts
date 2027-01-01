import { clampNumber, pickItem, randRange } from '../../ambient/types';
import {
  createFestivalShow,
  launchFireworkShell,
  pushTheaterParticle,
  pushTheaterRipple,
  tickEmitTimer,
} from '../festival-factory';
import type { TheaterStageState, TheaterStepContext } from '../types';

function launchSpringShell(stage: TheaterStageState, ctx: TheaterStepContext): void {
  const colors =
    ctx.scheme === 'light'
      ? [
          ['#dc2626', '#f59e0b'],
          ['#d97706', '#ea580c'],
          ['#e11d48', '#fbbf24'],
        ]
      : [
          ['#f87171', '#fde047'],
          ['#fbbf24', '#fb923c'],
          ['#fb7185', '#fef08a'],
        ];
  const [color, secondaryColor] = pickItem(ctx.rng, colors);
  launchFireworkShell(stage, ctx, {
    x: randRange(ctx.rng, ctx.width * 0.16, ctx.width * 0.84),
    targetY: randRange(ctx.rng, ctx.height * 0.16, ctx.height * 0.38),
    vyRange: [440, 560],
    color,
    secondaryColor,
    style: 'chrysanthemum-willow',
  });
}

function spawnKongming(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  pushTheaterParticle(stage, {
    kind: 'kongming-mini',
    x: randRange(rng, width * 0.08, width * 0.92),
    y: initial ? randRange(rng, height * 0.42, height + 24) : height + randRange(rng, 12, 46),
    vx: randRange(rng, -10, 12),
    vy: -randRange(rng, 42, 74),
    size: randRange(rng, 10, 17),
    alpha: 0.88,
    rotation: randRange(rng, -0.08, 0.08),
    rotationSpeed: randRange(rng, -0.06, 0.06),
    swayAmp: randRange(rng, 16, 32),
    swayFreq: randRange(rng, 0.8, 1.4),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 7.5, 11.0),
    gravity: -4,
    drag: 0.1,
    color: scheme === 'light' ? '#ea580c' : '#fb923c',
    secondaryColor: scheme === 'light' ? '#fde047' : '#fef08a',
    flicker: true,
  });
}

function spawnOsmanthus(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#d97706', '#ca8a04', '#ea580c'] : ['#fde68a', '#fbbf24', '#fcd34d'];
  pushTheaterParticle(stage, {
    kind: 'osmanthus-bloom',
    x: initial ? randRange(rng, 0, width) : randRange(rng, width * 0.25, width + 32),
    y: initial ? randRange(rng, 0, height) : randRange(rng, -20, height * 0.45),
    vx: -randRange(rng, 32, 68),
    vy: randRange(rng, 22, 46),
    size: randRange(rng, 5.2, 8.8),
    alpha: 0.85,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -1.6, 1.6),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.4, 2.8),
    swayAmp: randRange(rng, 14, 28),
    swayFreq: randRange(rng, 0.9, 1.6),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 5.5, 9.0),
    gravity: 2,
    drag: 0.1,
    color: pickItem(rng, colors),
    secondaryColor: '#fef3c7',
  });
}

function spawnStarbridge(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
  pal: readonly string[],
): void {
  const { width, height, rng } = ctx;
  const t = initial ? rng() : randRange(rng, 0, 0.25);
  pushTheaterParticle(stage, {
    kind: rng() < 0.26 ? 'magpie-feather' : 'four-star',
    x: t * width,
    y: height * (0.34 - Math.sin(t * Math.PI) * 0.22) + randRange(rng, -36, 36),
    vx: randRange(rng, 32, 68),
    vy: randRange(rng, -12, 12),
    size: randRange(rng, 3.0, 6.8),
    alpha: 0.85,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -0.8, 0.8),
    swayAmp: 8,
    swayFreq: 1.4,
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 3.8, 6.5),
    drag: 0.08,
    color: pickItem(rng, pal),
    secondaryColor: '#e0e7ff',
    flicker: true,
  });
}

function spawnBamboo(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#059669', '#15803d', '#0d9488'] : ['#34d399', '#6ee7b7', '#5eead4'];
  pushTheaterParticle(stage, {
    kind: 'bamboo-sweep',
    x: initial ? randRange(rng, -20, width) : randRange(rng, -40, width * 0.65),
    y: initial ? randRange(rng, -20, height) : randRange(rng, -30, height * 0.35),
    vx: randRange(rng, 68, 128),
    vy: randRange(rng, 32, 62),
    size: randRange(rng, 10, 16),
    alpha: 0.84,
    rotation: randRange(rng, 0.2, 0.7),
    rotationSpeed: randRange(rng, -1.2, 1.2),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.4, 2.8),
    swayAmp: randRange(rng, 10, 22),
    swayFreq: randRange(rng, 0.9, 1.7),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 4.5, 7.5),
    gravity: 6,
    drag: 0.12,
    color: pickItem(rng, colors),
    secondaryColor: '#a7f3d0',
  });
}

export const springFestivalShow = createFestivalShow({
  id: 'spring-festival',
  defaultTrajectory: 'float-sway',
  accentHex: '#ef4444',
  propPool: [
    {
      artworkId: 'fu-red-packet',
      legacyKind: 'red-packet',
      trajectory: 'float-sway',
      minDurationMs: 5200,
      maxDurationMs: 6500,
      sizePx: 50,
    },
    {
      artworkId: 'palace-lantern',
      legacyKind: 'lantern',
      trajectory: 'float-sway',
      minDurationMs: 5400,
      maxDurationMs: 6600,
      sizePx: 52,
    },
  ],
  palettes: {
    light: ['#dc2626', '#d97706', '#ea580c', '#f59e0b'],
    dark: ['#f87171', '#fde047', '#fb923c', '#fbbf24'],
  },
  atlasSeeds: (p) => [
    { kind: 'firework-spark', color: p[0], secondaryColor: p[1] },
    { kind: 'firework-spark', color: p[1], secondaryColor: p[3] },
    { kind: 'willow-ember', color: p[1], secondaryColor: p[2] },
    { kind: 'willow-ember', color: p[3], secondaryColor: p[0] },
    { kind: 'ingot-glint', color: p[1], secondaryColor: p[3] },
    { kind: 'four-star', color: p[1], secondaryColor: p[0] },
  ],
  initStage(stage, ctx) {
    launchSpringShell(stage, ctx);
    launchSpringShell(stage, ctx);
    stage.emitTimers.shell = 1.1;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'shell',
      dt,
      () => randRange(ctx.rng, 1.2, 2.0),
      () => {
        if (stage.shells.length < 3) launchSpringShell(stage, ctx);
      },
    );
  },
  burst: {
    count: 24,
    ripple: {
      colorIndex: 1,
      secondaryIndex: 0,
      style: 'auspicious',
      maxRadius: 118,
      maxAge: 1.05,
      lineWidth: 2.2,
    },
    kindAt: (i) => (i % 3 === 0 ? 'ingot-glint' : 'willow-ember'),
    speedRange: [90, 250],
    vyBias: -70,
    sizeRange: (k) => (k === 'ingot-glint' ? [7, 10] : [4, 7]),
    alpha: 0.95,
    maxAgeRange: [1.0, 1.65],
    gravity: (k) => (k === 'ingot-glint' ? 240 : 185),
    drag: 1.8,
    rotSpeed: [-3.2, 3.2],
    colorAt: (i, pal, _s, rng) => (i % 3 === 0 ? pal[1] : pickItem(rng, pal)),
    secondaryAt: (_i, pal) => pal[3],
    flicker: true,
  },
});

export const lanternFestivalShow = createFestivalShow({
  id: 'lantern-festival',
  defaultTrajectory: 'rise-up',
  accentHex: '#f97316',
  propPool: [
    {
      artworkId: 'kongming-lantern',
      legacyKind: 'lantern',
      trajectory: 'rise-up',
      minDurationMs: 5600,
      maxDurationMs: 6700,
      sizePx: 54,
    },
  ],
  palettes: {
    light: ['#ea580c', '#d97706', '#e11d48', '#f59e0b'],
    dark: ['#fdba74', '#fde047', '#fb7185', '#fb923c'],
  },
  atlasSeeds: (p, scheme) => [
    {
      kind: 'kongming-mini',
      color: scheme === 'light' ? '#ea580c' : '#fb923c',
      secondaryColor: '#fef08a',
    },
    { kind: 'candle-bokeh', color: p[1], secondaryColor: p[0] },
    { kind: 'four-star', color: p[1], secondaryColor: p[3] },
  ],
  initStage(stage, ctx) {
    for (let i = 0; i < 14; i++) spawnKongming(stage, ctx, true);
    stage.emitTimers.lantern = 0.45;
    stage.emitTimers.ember = 0.18;
  },
  stepStage(stage, ctx, dt, pal) {
    tickEmitTimer(
      stage,
      'lantern',
      dt,
      () => randRange(ctx.rng, 0.48, 0.82),
      () => spawnKongming(stage, ctx, false),
    );
    tickEmitTimer(
      stage,
      'ember',
      dt,
      () => 0.24,
      () => {
        pushTheaterParticle(stage, {
          kind: 'candle-bokeh',
          x: randRange(ctx.rng, 24, ctx.width - 24),
          y: ctx.height + 10,
          vx: randRange(ctx.rng, -8, 8),
          vy: -randRange(ctx.rng, 28, 52),
          size: randRange(ctx.rng, 3.2, 6.2),
          alpha: 0.72,
          swayAmp: 12,
          swayFreq: 1.2,
          phase: randRange(ctx.rng, 0, Math.PI * 2),
          maxAge: randRange(ctx.rng, 3.5, 6.0),
          drag: 0.12,
          color: pal[1],
          secondaryColor: pal[0],
          flicker: true,
        });
      },
    );
  },
  burst: {
    count: 20,
    ripple: {
      colorIndex: 1,
      secondaryIndex: 0,
      style: 'moonlight',
      radius: 12,
      maxRadius: 112,
      maxAge: 1.15,
    },
    kindAt: (i) => (i % 2 === 0 ? 'four-star' : 'candle-bokeh'),
    speedRange: [50, 155],
    vyBias: -65,
    sizeRange: () => [4, 8],
    alpha: 0.92,
    maxAgeRange: [1.1, 1.7],
    gravity: () => -28,
    drag: 1.5,
    rotSpeed: [-2, 2],
    swayAmp: 10,
    swayFreq: 1.5,
    secondaryAt: (_i, pal) => pal[1],
    flicker: true,
  },
});

export const midAutumnShow = createFestivalShow({
  id: 'mid-autumn',
  defaultTrajectory: 'float-sway',
  accentHex: '#f59e0b',
  propPool: [
    {
      artworkId: 'mooncake-box',
      legacyKind: 'mooncake',
      trajectory: 'float-sway',
      minDurationMs: 5400,
      maxDurationMs: 6600,
      sizePx: 50,
    },
  ],
  palettes: {
    light: ['#d97706', '#ca8a04', '#b45309', '#f59e0b'],
    dark: ['#fde68a', '#fbbf24', '#fef3c7', '#fcd34d'],
  },
  atlasSeeds: (p, scheme) => [
    { kind: 'full-moon-disc', color: '#fef3c7', secondaryColor: '#f59e0b' },
    {
      kind: 'mist-puff',
      color: scheme === 'light' ? '#d97706' : '#fef3c7',
      secondaryColor: '#fbbf24',
    },
    { kind: 'osmanthus-bloom', color: p[0], secondaryColor: '#fef3c7' },
    { kind: 'osmanthus-bloom', color: p[1], secondaryColor: '#fef3c7' },
    { kind: 'four-star', color: p[2], secondaryColor: p[1] },
  ],
  initStage(stage, ctx) {
    for (let i = 0; i < 24; i++) spawnOsmanthus(stage, ctx, true);
    stage.emitTimers.osmanthus = 0.22;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'osmanthus',
      dt,
      () => 0.25,
      () => spawnOsmanthus(stage, ctx, false),
    );
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    const moonX = width - Math.min(138, width * 0.14);
    const moonY = Math.min(118, height * 0.18);
    const moonSize = clampNumber(Math.min(width, height) * 0.11, 48, 76);

    blitter?.blitTheaterSprite(
      ctx,
      'full-moon-disc',
      moonX,
      moonY,
      moonSize,
      alpha * (scheme === 'light' ? 0.72 : 0.9),
      '#fef3c7',
      '#f59e0b',
    );

    ctx.save();
    ctx.translate(moonX + moonSize * 0.08, moonY + moonSize * 0.08);
    ctx.scale(moonSize / 64, moonSize / 64);
    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.26 : 0.32);
    ctx.fillStyle = scheme === 'light' ? '#92400e' : '#b45309';
    ctx.beginPath();
    ctx.ellipse(0, 6, 9, 7, -0.2, 0, Math.PI * 2);
    ctx.ellipse(-6, -1, 5.2, 4.6, 0, 0, Math.PI * 2);
    ctx.ellipse(-8.5, -9, 2.1, 6.2, -0.3, 0, Math.PI * 2);
    ctx.ellipse(-4.5, -9.5, 2.0, 5.8, 0.12, 0, Math.PI * 2);
    ctx.arc(8.5, 6, 2.6, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();

    if (blitter) {
      const drift = Math.sin(stage.elapsedSec * 0.55) * 26;
      const cloudColor = scheme === 'light' ? '#d97706' : '#fef3c7';
      blitter.blitTheaterSprite(
        ctx,
        'mist-puff',
        moonX - moonSize * 0.7 + drift,
        moonY + moonSize * 0.45,
        moonSize * 0.9,
        alpha * 0.36,
        cloudColor,
        '#fbbf24',
      );
      blitter.blitTheaterSprite(
        ctx,
        'mist-puff',
        moonX + moonSize * 0.55 - drift * 0.8,
        moonY + moonSize * 0.62,
        moonSize * 0.78,
        alpha * 0.3,
        cloudColor,
        '#fbbf24',
      );
    }
  },
  burst: {
    count: 22,
    ripple: {
      colorIndex: 0,
      secondaryIndex: 1,
      style: 'moonlight',
      maxRadius: 132,
      maxAge: 1.25,
      rings: 3,
    },
    kindAt: () => 'osmanthus-bloom',
    speedRange: [75, 195],
    vyBias: -35,
    sizeRange: () => [5.5, 9.2],
    maxAgeRange: [1.1, 1.8],
    gravity: () => 60,
    drag: 1.6,
    rotSpeed: [-3.4, 3.4],
    flipSpeed: [2.2, 4.4],
    swayAmp: 12,
    swayFreq: 2.2,
    secondaryAt: () => '#fef3c7',
  },
});

export const qixiShow = createFestivalShow({
  id: 'qixi',
  defaultTrajectory: 'glide-arc',
  accentHex: '#818cf8',
  propPool: [
    {
      artworkId: 'origami-magpie',
      legacyKind: 'heart',
      trajectory: 'glide-arc',
      minDurationMs: 5200,
      maxDurationMs: 6300,
      sizePx: 50,
    },
    {
      artworkId: 'star-wish-bottle',
      legacyKind: 'lantern',
      trajectory: 'float-sway',
      minDurationMs: 5500,
      maxDurationMs: 6600,
      sizePx: 48,
    },
  ],
  palettes: {
    light: ['#6366f1', '#7c3aed', '#db2777', '#0284c7'],
    dark: ['#a5b4fc', '#c4b5fd', '#f9a8d4', '#7dd3fc'],
  },
  atlasSeeds: (p) => [
    { kind: 'four-star', color: p[0], secondaryColor: '#e0e7ff' },
    { kind: 'four-star', color: p[2], secondaryColor: '#e0e7ff' },
    { kind: 'four-star', color: p[3], secondaryColor: '#e0e7ff' },
    { kind: 'magpie-feather', color: '#e0e7ff', secondaryColor: p[0] },
    { kind: 'candle-bokeh', color: p[1], secondaryColor: p[3] },
  ],
  initStage(stage, ctx, pal) {
    for (let i = 0; i < 28; i++) spawnStarbridge(stage, ctx, true, pal);
    stage.emitTimers.star = 0.18;
  },
  stepStage(stage, ctx, dt, pal) {
    tickEmitTimer(
      stage,
      'star',
      dt,
      () => 0.2,
      () => spawnStarbridge(stage, ctx, false, pal),
    );
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    const altairX = width * 0.22;
    const altairY = height * 0.26;
    const vegaX = width * 0.78;
    const vegaY = height * 0.22;
    const ctrlX = width * 0.5;
    const ctrlY = height * 0.03;

    ctx.save();
    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.22 : 0.28);
    ctx.strokeStyle = scheme === 'light' ? '#6366f1' : '#a5b4fc';
    ctx.lineWidth = 22;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.moveTo(width * 0.04, height * 0.36);
    ctx.quadraticCurveTo(ctrlX, ctrlY, width * 0.96, height * 0.31);
    ctx.stroke();

    ctx.globalAlpha = alpha * 0.48;
    ctx.strokeStyle = scheme === 'light' ? '#db2777' : '#f9a8d4';
    ctx.lineWidth = 1.3;
    ctx.setLineDash([5, 7]);
    ctx.beginPath();
    ctx.moveTo(altairX, altairY);
    ctx.quadraticCurveTo(ctrlX, ctrlY + 18, vegaX, vegaY);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.restore();

    if (blitter) {
      const pulse = 0.78 + 0.22 * Math.sin(stage.elapsedSec * 4.2);
      blitter.blitTheaterSprite(
        ctx,
        'four-star',
        altairX,
        altairY,
        12 * pulse,
        alpha * 0.95,
        scheme === 'light' ? '#0284c7' : '#7dd3fc',
        '#e0e7ff',
      );
      blitter.blitTheaterSprite(
        ctx,
        'four-star',
        vegaX,
        vegaY,
        12 * (1.56 - pulse * 0.56),
        alpha * 0.95,
        scheme === 'light' ? '#db2777' : '#f9a8d4',
        '#e0e7ff',
      );
    }
  },
  burst: {
    count: 18,
    beam: {
      kind: 'constellation',
      colorIndex: 0,
      secondaryIndex: 2,
      maxAge: 1.35,
      constellation: true,
    },
    kindAt: (i) => (i % 3 === 0 ? 'magpie-feather' : 'four-star'),
    speedRange: [65, 180],
    sizeRange: () => [4.5, 8.2],
    alpha: 0.92,
    maxAgeRange: [0.95, 1.55],
    gravity: () => 22,
    drag: 1.9,
    rotSpeed: [-2.2, 2.2],
    secondaryAt: () => '#e0e7ff',
    flicker: true,
  },
});

export const dragonBoatShow = createFestivalShow({
  id: 'dragon-boat',
  defaultTrajectory: 'float-sway',
  accentHex: '#10b981',
  propPool: [
    {
      artworkId: 'emerald-zongzi',
      legacyKind: 'zongzi',
      trajectory: 'float-sway',
      minDurationMs: 5200,
      maxDurationMs: 6500,
      sizePx: 50,
    },
    {
      artworkId: 'fragrant-sachet',
      legacyKind: 'zongzi',
      trajectory: 'float-sway',
      minDurationMs: 5500,
      maxDurationMs: 6700,
      sizePx: 48,
    },
  ],
  palettes: {
    light: ['#059669', '#15803d', '#0d9488', '#d97706'],
    dark: ['#34d399', '#86efac', '#5eead4', '#fde68a'],
  },
  atlasSeeds: (p) => [
    { kind: 'bamboo-sweep', color: p[0], secondaryColor: '#a7f3d0' },
    { kind: 'bamboo-sweep', color: p[2], secondaryColor: '#a7f3d0' },
    { kind: 'four-star', color: p[3], secondaryColor: p[0] },
  ],
  initStage(stage, ctx) {
    for (let i = 0; i < 20; i++) spawnBamboo(stage, ctx, true);
    stage.emitTimers.bamboo = 0.25;
    stage.emitTimers.ripple = 0.4;
  },
  stepStage(stage, ctx, dt, pal) {
    tickEmitTimer(
      stage,
      'bamboo',
      dt,
      () => 0.28,
      () => spawnBamboo(stage, ctx, false),
    );
    tickEmitTimer(
      stage,
      'ripple',
      dt,
      () => randRange(ctx.rng, 1.1, 1.7),
      () => {
        if (stage.ripples.length < 4) {
          pushTheaterRipple(
            stage,
            randRange(ctx.rng, ctx.width * 0.14, ctx.width * 0.86),
            ctx.height - randRange(ctx.rng, 18, 54),
            pal[2],
            pal[0],
            'jade-water',
            { maxRadius: randRange(ctx.rng, 72, 118), maxAge: 1.9, lineWidth: 1.6 },
          );
        }
      },
    );
  },
  burst: {
    count: 18,
    ripple: {
      colorIndex: 2,
      secondaryIndex: 0,
      style: 'jade-water',
      maxRadius: 128,
      maxAge: 1.25,
      lineWidth: 2.2,
      rings: 3,
    },
    kindAt: () => 'bamboo-sweep',
    speedRange: [75, 195],
    vyBias: -40,
    sizeRange: () => [8, 13],
    alpha: 0.92,
    maxAgeRange: [1.0, 1.65],
    gravity: () => 95,
    drag: 1.8,
    rotSpeed: [-2.5, 2.5],
    flipSpeed: [2, 4],
    swayAmp: 8,
    swayFreq: 1.8,
    secondaryAt: () => '#a7f3d0',
  },
});
