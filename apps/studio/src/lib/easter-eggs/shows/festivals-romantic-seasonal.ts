import { pickItem, randRange } from '../../ambient/types';
import {
  createFestivalShow,
  pushTheaterParticle,
  pushTheaterRipple,
  tickEmitTimer,
} from '../festival-factory';
import type { TheaterStageState, TheaterStepContext } from '../types';

function spawnRoseOrBokeh(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const isBokeh = rng() < 0.3;
  const colors =
    scheme === 'light' ? ['#be123c', '#e11d48', '#db2777'] : ['#fb7185', '#f43f5e', '#fda4af'];
  pushTheaterParticle(stage, {
    kind: isBokeh ? 'candle-bokeh' : 'rose-petal',
    x: initial ? randRange(rng, 0, width) : randRange(rng, -24, width * 0.9),
    y: initial ? randRange(rng, 0, height) : isBokeh ? height + 14 : -18,
    vx: isBokeh ? randRange(rng, -8, 8) : randRange(rng, 18, 44),
    vy: isBokeh ? -randRange(rng, 16, 34) : randRange(rng, 22, 48),
    size: isBokeh ? randRange(rng, 5.5, 11.0) : randRange(rng, 7.2, 12.2),
    alpha: isBokeh ? 0.56 : 0.86,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: isBokeh ? 0 : randRange(rng, -1.4, 1.4),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: isBokeh ? 0 : randRange(rng, 1.6, 3.2),
    swayAmp: randRange(rng, 14, 30),
    swayFreq: randRange(rng, 0.75, 1.45),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 5.5, 9.0),
    drag: 0.08,
    color: isBokeh ? '#fde68a' : pickItem(rng, colors),
    secondaryColor: isBokeh ? '#f59e0b' : '#fecdd3',
    flicker: isBokeh,
  });
}

function spawnPrismShard(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
  pal: readonly string[],
): void {
  const { width, height, rng } = ctx;
  pushTheaterParticle(stage, {
    kind: 'heart-prism-shard',
    x: randRange(rng, 24, width - 24),
    y: initial ? randRange(rng, 20, height) : height + 16,
    vx: randRange(rng, -12, 12),
    vy: -randRange(rng, 38, 72),
    size: randRange(rng, 6.0, 10.5),
    alpha: 0.84,
    rotation: randRange(rng, -0.35, 0.35),
    rotationSpeed: randRange(rng, -0.7, 0.7),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.5, 3.0),
    swayAmp: randRange(rng, 12, 24),
    swayFreq: randRange(rng, 0.9, 1.7),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 5.5, 8.5),
    gravity: -6,
    drag: 0.1,
    color: pickItem(rng, pal),
    secondaryColor: '#67e8f9',
    flicker: true,
  });
}

function spawnSunlitMote(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const isNote = rng() < 0.34;
  pushTheaterParticle(stage, {
    kind: isNote ? 'vinyl-note' : 'candle-bokeh',
    x: initial ? randRange(rng, 0, width) : randRange(rng, width * 0.05, width * 0.78),
    y: initial ? randRange(rng, 0, height) : isNote ? height + 12 : randRange(rng, 0, height * 0.4),
    vx: randRange(rng, 6, 18),
    vy: isNote ? -randRange(rng, 22, 42) : randRange(rng, 4, 14),
    size: isNote ? randRange(rng, 8.5, 12.0) : randRange(rng, 2.8, 6.4),
    alpha: isNote ? 0.82 : 0.64,
    rotation: randRange(rng, -0.2, 0.2),
    rotationSpeed: randRange(rng, -0.25, 0.25),
    swayAmp: randRange(rng, 10, 22),
    swayFreq: randRange(rng, 0.65, 1.3),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 5.5, 9.5),
    drag: 0.06,
    color: isNote
      ? scheme === 'light'
        ? '#d97706'
        : '#fde68a'
      : scheme === 'light'
        ? '#f59e0b'
        : '#fef3c7',
    secondaryColor: '#f59e0b',
    flicker: !isNote,
  });
}

function spawnBubbleOrPlane(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
  pal: readonly string[],
): void {
  const { width, height, rng } = ctx;
  const isPlane = rng() < 0.26;
  pushTheaterParticle(stage, {
    kind: isPlane ? 'tiny-plane' : 'rainbow-bubble',
    x: initial ? randRange(rng, 20, width - 20) : isPlane ? -24 : randRange(rng, 24, width - 24),
    y: initial
      ? randRange(rng, 20, height - 20)
      : isPlane
        ? randRange(rng, height * 0.14, height * 0.56)
        : height + 18,
    vx: isPlane ? randRange(rng, 85, 140) : randRange(rng, -12, 12),
    vy: isPlane ? -randRange(rng, 10, 26) : -randRange(rng, 40, 82),
    size: isPlane ? randRange(rng, 10, 14) : randRange(rng, 7.5, 14.5),
    alpha: 0.86,
    rotation: isPlane ? -0.18 : 0,
    swayAmp: isPlane ? 16 : randRange(rng, 16, 30),
    swayFreq: isPlane ? 1.5 : randRange(rng, 1.1, 2.0),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 5.5, 8.8),
    gravity: isPlane ? 0 : -6,
    drag: 0.08,
    color: pickItem(rng, pal),
    secondaryColor: '#f9a8d4',
  });
}

export const valentinesShow = createFestivalShow({
  id: 'valentines',
  defaultTrajectory: 'float-sway',
  accentHex: '#e11d48',
  propPool: [
    {
      artworkId: 'wax-love-letter',
      legacyKind: 'heart',
      trajectory: 'float-sway',
      minDurationMs: 5400,
      maxDurationMs: 6600,
      sizePx: 50,
    },
  ],
  palettes: {
    light: ['#be123c', '#e11d48', '#db2777', '#d97706'],
    dark: ['#fb7185', '#f43f5e', '#fda4af', '#fde68a'],
  },
  atlasSeeds: (p) => [
    { kind: 'rose-petal', color: p[0], secondaryColor: '#fecdd3' },
    { kind: 'rose-petal', color: p[1], secondaryColor: '#fecdd3' },
    { kind: 'candle-bokeh', color: '#fde68a', secondaryColor: '#f59e0b' },
    { kind: 'four-star', color: p[2], secondaryColor: '#fecdd3' },
  ],
  initStage(stage, ctx) {
    for (let i = 0; i < 24; i++) spawnRoseOrBokeh(stage, ctx, true);
    stage.emitTimers.rose = 0.22;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'rose',
      dt,
      () => 0.24,
      () => spawnRoseOrBokeh(stage, ctx, false),
    );
  },
  burst: {
    count: 22,
    ripple: {
      colorIndex: 1,
      secondaryIndex: 3,
      style: 'moonlight',
      maxRadius: 110,
      maxAge: 1.1,
      lineWidth: 1.8,
    },
    kindAt: (i) => (i % 4 === 0 ? 'candle-bokeh' : 'rose-petal'),
    speedRange: [75, 200],
    vyBias: -45,
    sizeRange: () => [6.5, 11.2],
    maxAgeRange: [1.1, 1.75],
    gravity: () => 75,
    drag: 1.7,
    rotSpeed: [-3.2, 3.2],
    flipSpeed: [2.2, 4.4],
    swayAmp: 10,
    swayFreq: 1.8,
    colorAt: (i, pal, _s, rng) => (i % 4 === 0 ? '#fde68a' : pickItem(rng, pal)),
    secondaryAt: () => '#fecdd3',
  },
});

export const day520Show = createFestivalShow({
  id: '520-day',
  defaultTrajectory: 'rise-up',
  accentHex: '#ec4899',
  propPool: [
    {
      artworkId: 'glass-heart-prism',
      legacyKind: 'heart',
      trajectory: 'rise-up',
      minDurationMs: 5400,
      maxDurationMs: 6500,
      sizePx: 50,
    },
  ],
  palettes: {
    light: ['#ec4899', '#0284c7', '#a855f7', '#06b6d4'],
    dark: ['#f472b6', '#38bdf8', '#e879f9', '#67e8f9'],
  },
  atlasSeeds: (p) => [
    { kind: 'heart-prism-shard', color: p[0], secondaryColor: p[3] },
    { kind: 'heart-prism-shard', color: p[1], secondaryColor: p[0] },
    { kind: 'neon-spark', color: p[0], secondaryColor: p[1] },
  ],
  initStage(stage, ctx, pal) {
    for (let i = 0; i < 18; i++) spawnPrismShard(stage, ctx, true, pal);
    stage.emitTimers.shard = 0.25;
    stage.emitTimers.beat = 0.2;
  },
  stepStage(stage, ctx, dt, pal) {
    tickEmitTimer(
      stage,
      'shard',
      dt,
      () => 0.28,
      () => spawnPrismShard(stage, ctx, false, pal),
    );
    tickEmitTimer(
      stage,
      'beat',
      dt,
      () => 1.6,
      () => {
        if (stage.ripples.length < 4) {
          pushTheaterRipple(
            stage,
            ctx.width * 0.5,
            ctx.height * 0.24,
            pal[0],
            pal[1],
            'heartbeat',
            {
              radius: 14,
              maxRadius: Math.min(ctx.width, ctx.height) * 0.26,
              maxAge: 1.65,
            },
          );
        }
      },
    );
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    const baseY = height * 0.24;
    const sweepX = ((stage.elapsedSec * 0.42) % 1) * width;
    const drawWave = (
      color: string,
      lineWidth: number,
      opacity: number,
      fn: (x: number, env: number) => number,
    ) => {
      ctx.globalAlpha = alpha * opacity;
      ctx.strokeStyle = color;
      ctx.lineWidth = lineWidth;
      ctx.beginPath();
      for (let i = 0; i <= 72; i++) {
        const x = (width * i) / 72;
        const dist = Math.abs(x - sweepX);
        const y = baseY + fn(x, Math.exp(-(dist * dist) / (2 * 56 * 56)));
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
    };
    ctx.save();
    drawWave(
      scheme === 'light' ? '#ec4899' : '#f472b6',
      1.8,
      scheme === 'light' ? 0.36 : 0.52,
      (x, env) =>
        -(
          Math.sin((x - sweepX) * 0.14) * 26 * env +
          Math.sin(x * 0.025 + stage.elapsedSec * 3) * 3
        ),
    );
    drawWave(
      scheme === 'light' ? '#0284c7' : '#38bdf8',
      1.2,
      scheme === 'light' ? 0.24 : 0.36,
      (x, env) => Math.cos((x - sweepX) * 0.11) * 18 * env,
    );
    ctx.restore();
  },
  burst: {
    count: 18,
    ripple: {
      colorIndex: 0,
      secondaryIndex: 1,
      style: 'heartbeat',
      maxRadius: 138,
      maxAge: 1.2,
      lineWidth: 2.2,
      rings: 3,
    },
    kindAt: () => 'heart-prism-shard',
    speedRange: [85, 210],
    vyBias: -35,
    sizeRange: () => [5.5, 9.5],
    maxAgeRange: [0.95, 1.5],
    gravity: () => 60,
    drag: 1.9,
    rotSpeed: [-3, 3],
    flipSpeed: [3, 6],
    secondaryAt: (_i, pal) => pal[3],
    flicker: true,
  },
});

export const aprilFoolsShow = createFestivalShow({
  id: 'april-fools',
  defaultTrajectory: 'zigzag-dart',
  accentHex: '#0ea5e9',
  propPool: [
    {
      artworkId: 'flat-calibration-cube',
      legacyKind: 'bubble',
      trajectory: 'zigzag-dart',
      minDurationMs: 5200,
      maxDurationMs: 6500,
      sizePx: 50,
      wobbleSnapOnClick: true,
    },
  ],
  palettes: {
    light: ['#0ea5e9', '#ec4899', '#8b5cf6', '#10b981', '#f59e0b'],
    dark: ['#38bdf8', '#f472b6', '#c084fc', '#34d399', '#fde047'],
  },
  atlasSeeds: (p) => [
    { kind: 'neon-spark', color: p[0], secondaryColor: p[1] },
    { kind: 'neon-spark', color: p[1], secondaryColor: p[2] },
    { kind: 'confetti-ribbon', color: p[0], secondaryColor: p[3] },
    { kind: 'four-star', color: p[0], secondaryColor: p[4] },
  ],
  initStage(stage, ctx, pal) {
    stage.beams.push({
      kind: 'flat-0db',
      x: ctx.width * 0.5,
      y: ctx.height * 0.22,
      age: 0,
      maxAge: 2.2,
      color: pal[0],
      secondaryColor: pal[1],
    });
    stage.emitTimers.glint = 0.26;
  },
  stepStage(stage, ctx, dt, pal) {
    tickEmitTimer(
      stage,
      'glint',
      dt,
      () => 0.28,
      () => {
        pushTheaterParticle(stage, {
          kind: 'neon-spark',
          x: randRange(ctx.rng, 32, ctx.width - 32),
          y: randRange(ctx.rng, ctx.height * 0.14, ctx.height * 0.34),
          vx: randRange(ctx.rng, -24, 24),
          vy: randRange(ctx.rng, -14, 14),
          size: randRange(ctx.rng, 3.2, 6.2),
          alpha: 0.78,
          rotation: randRange(ctx.rng, 0, Math.PI),
          rotationSpeed: randRange(ctx.rng, -2, 2),
          maxAge: 1.8,
          drag: 0.6,
          color: pickItem(ctx.rng, pal),
          secondaryColor: pal[0],
          flicker: true,
        });
      },
    );
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    const cy = height * 0.22;
    const shift = Math.sin(stage.elapsedSec * 5.2) * 3.5;
    const channels: ReadonlyArray<readonly [string, number, number]> = [
      [scheme === 'light' ? '#0284c7' : '#38bdf8', -shift, 0],
      [scheme === 'light' ? '#db2777' : '#f472b6', shift, 1.5],
      [scheme === 'light' ? '#10b981' : '#34d399', 0, -1.5],
    ];
    ctx.save();
    for (const [color, dx, dy] of channels) {
      ctx.globalAlpha = alpha * 0.34;
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      ctx.moveTo(width * 0.12 + dx, cy + dy);
      ctx.lineTo(width * 0.88 + dx, cy + dy);
      ctx.stroke();
      const cx = width * 0.5 + dx;
      ctx.beginPath();
      ctx.moveTo(cx, cy + dy - 18);
      ctx.lineTo(cx + 25.2, cy + dy);
      ctx.lineTo(cx, cy + dy + 18);
      ctx.lineTo(cx - 25.2, cy + dy);
      ctx.closePath();
      ctx.stroke();
    }
    ctx.restore();
  },
  burst: {
    count: 20,
    beam: { kind: 'flat-0db', colorIndex: 0, secondaryIndex: 1, maxAge: 1.25 },
    kindAt: (i) => (i % 2 === 0 ? 'neon-spark' : 'confetti-ribbon'),
    speedRange: [100, 240],
    vyScale: 0.45,
    sizeRange: () => [4.5, 8.2],
    alpha: 0.95,
    maxAgeRange: [0.85, 1.35],
    gravity: () => 50,
    drag: 2.1,
    rotSpeed: [-4, 4],
    flipSpeed: [4, 4],
    secondaryAt: (_i, pal) => pal[0],
  },
});

export const laborDayShow = createFestivalShow({
  id: 'labor-day',
  defaultTrajectory: 'orbit-spin',
  accentHex: '#d97706',
  propPool: [
    {
      artworkId: 'vintage-vinyl-disc',
      legacyKind: 'firework-tag',
      trajectory: 'orbit-spin',
      minDurationMs: 5600,
      maxDurationMs: 6700,
      sizePx: 52,
    },
  ],
  palettes: {
    light: ['#d97706', '#059669', '#b45309', '#0284c7'],
    dark: ['#fde68a', '#34d399', '#fbbf24', '#7dd3fc'],
  },
  atlasSeeds: (p) => [
    { kind: 'sunbeam-ray', color: '#fde68a', secondaryColor: '#f59e0b' },
    { kind: 'vinyl-note', color: p[0], secondaryColor: p[2] },
    { kind: 'candle-bokeh', color: '#fef3c7', secondaryColor: '#f59e0b' },
  ],
  initStage(stage, ctx) {
    for (let i = 0; i < 22; i++) spawnSunlitMote(stage, ctx, true);
    stage.emitTimers.mote = 0.25;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'mote',
      dt,
      () => 0.28,
      () => spawnSunlitMote(stage, ctx, false),
    );
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    if (stage.intensityAlpha <= 0.01 || !blitter) return;
    const beamAlpha =
      stage.intensityAlpha *
      (0.82 + 0.18 * Math.sin(stage.elapsedSec * 0.9)) *
      (scheme === 'light' ? 0.28 : 0.34);
    blitter.blitTheaterSprite(
      ctx,
      'sunbeam-ray',
      width * 0.16,
      height * 0.22,
      160,
      beamAlpha,
      '#fde68a',
      '#f59e0b',
      { rotation: 0.42 },
    );
    blitter.blitTheaterSprite(
      ctx,
      'sunbeam-ray',
      width * 0.34,
      height * 0.24,
      140,
      beamAlpha * 0.78,
      '#fde68a',
      '#f59e0b',
      { rotation: 0.46 },
    );
  },
  burst: {
    count: 16,
    angleMode: 'arc',
    beam: { kind: 'melody-arc', colorIndex: 0, secondaryIndex: 2, maxAge: 1.25 },
    ripple: {
      colorIndex: 0,
      secondaryIndex: 2,
      style: 'moonlight',
      radius: 12,
      maxRadius: 112,
      maxAge: 1.1,
      lineWidth: 1.8,
    },
    kindAt: (i) => (i % 2 === 0 ? 'vinyl-note' : 'candle-bokeh'),
    speedRange: [80, 195],
    sizeRange: (k) => (k === 'vinyl-note' ? [9, 13] : [4.5, 7.5]),
    maxAgeRange: [1.05, 1.65],
    gravity: () => 30,
    drag: 1.4,
    rotSpeed: [-0.8, 0.8],
    swayAmp: 10,
    swayFreq: 1.5,
    secondaryAt: () => '#f59e0b',
  },
});

export const childrensDayShow = createFestivalShow({
  id: 'childrens-day',
  defaultTrajectory: 'rise-up',
  accentHex: '#38bdf8',
  propPool: [
    {
      artworkId: 'rainbow-soap-bubble',
      legacyKind: 'bubble',
      trajectory: 'rise-up',
      minDurationMs: 5200,
      maxDurationMs: 6500,
      sizePx: 50,
    },
    {
      artworkId: 'origami-airplane',
      legacyKind: 'candy',
      trajectory: 'glide-arc',
      minDurationMs: 5100,
      maxDurationMs: 6300,
      sizePx: 50,
    },
  ],
  palettes: {
    light: ['#0284c7', '#ec4899', '#f59e0b', '#10b981', '#8b5cf6'],
    dark: ['#7dd3fc', '#f9a8d4', '#fde047', '#6ee7b7', '#c4b5fd'],
  },
  atlasSeeds: (p) => [
    { kind: 'rainbow-bubble', color: p[0], secondaryColor: p[1] },
    { kind: 'rainbow-bubble', color: p[2], secondaryColor: p[4] },
    { kind: 'tiny-plane', color: p[0], secondaryColor: '#ffffff' },
    { kind: 'four-star', color: p[2], secondaryColor: p[1] },
    { kind: 'neon-spark', color: p[1], secondaryColor: p[0] },
  ],
  initStage(stage, ctx, pal) {
    for (let i = 0; i < 22; i++) spawnBubbleOrPlane(stage, ctx, true, pal);
    stage.emitTimers.play = 0.22;
  },
  stepStage(stage, ctx, dt, pal) {
    tickEmitTimer(
      stage,
      'play',
      dt,
      () => 0.24,
      () => spawnBubbleOrPlane(stage, ctx, false, pal),
    );
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    ctx.save();
    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.3 : 0.42);
    ctx.strokeStyle = scheme === 'light' ? '#0284c7' : '#7dd3fc';
    ctx.lineWidth = 1.4;
    ctx.setLineDash([4, 6]);
    ctx.beginPath();
    ctx.moveTo(width * 0.08, height * 0.32);
    ctx.bezierCurveTo(
      width * 0.36,
      height * 0.06,
      width * 0.64,
      height * 0.38,
      width * 0.92,
      height * 0.16,
    );
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.restore();
  },
  burst: {
    count: 22,
    ripple: {
      colorIndex: 0,
      secondaryIndex: 1,
      style: 'sonic',
      maxRadius: 96,
      maxAge: 0.72,
      lineWidth: 1.8,
    },
    kindAt: (i) => (i % 2 === 0 ? 'four-star' : 'neon-spark'),
    speedRange: [85, 225],
    vyBias: -40,
    sizeRange: () => [4.0, 8.2],
    alpha: 0.96,
    maxAgeRange: [0.8, 1.35],
    gravity: () => 130,
    drag: 2.0,
    rotSpeed: [-3.5, 3.5],
    secondaryAt: () => '#ffffff',
  },
});
