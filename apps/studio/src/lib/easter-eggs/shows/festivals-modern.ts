import { pickItem, randRange } from '../../ambient/types';
import {
  createFestivalShow,
  launchFireworkShell,
  pushTheaterParticle,
  tickEmitTimer,
} from '../festival-factory';
import type { TheaterStageState, TheaterStepContext } from '../types';

const DIGITAL_RAIN_TOKENS = ['96kHz', '24b', '01', 'VDSF'] as const;

function spawnXmasSnow(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  pushTheaterParticle(stage, {
    kind: rng() < 0.45 ? 'snow-crystal-bright' : 'candle-bokeh',
    x: randRange(rng, -12, width + 12),
    y: initial ? randRange(rng, 0, height) : -14,
    vx: randRange(rng, -12, 16),
    vy: randRange(rng, 32, 68),
    size: randRange(rng, 4.2, 9.2),
    alpha: 0.78,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -0.7, 0.7),
    swayAmp: randRange(rng, 14, 28),
    swayFreq: randRange(rng, 0.7, 1.4),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 6.0, 9.5),
    drag: 0.05,
    color: scheme === 'light' ? '#5c98cd' : '#e8f5ff',
    secondaryColor: scheme === 'light' ? '#93c5fd' : '#7dd3fc',
  });
}

function spawnBat(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const fromLeft = rng() < 0.65;
  pushTheaterParticle(stage, {
    kind: 'bat-silhouette',
    x: initial ? randRange(rng, 20, width - 20) : fromLeft ? -28 : width + 28,
    y: randRange(rng, height * 0.08, height * 0.34),
    vx: (fromLeft ? 1 : -1) * randRange(rng, 95, 165),
    vy: randRange(rng, -12, 16),
    size: randRange(rng, 10, 16),
    alpha: 0.82,
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 9.0, 13.0),
    swayAmp: randRange(rng, 14, 26),
    swayFreq: randRange(rng, 2.2, 3.6),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 5.5, 8.5),
    drag: 0.02,
    color: scheme === 'light' ? '#4c1d95' : '#c084fc',
    secondaryColor: '#fb923c',
  });
}

function spawnChampagne(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
  pal: readonly string[],
): void {
  const { width, height, rng } = ctx;
  const isBubble = rng() < 0.72;
  pushTheaterParticle(stage, {
    kind: isBubble ? 'champagne-bubble' : 'confetti-ribbon',
    x: randRange(rng, 24, width - 24),
    y: initial ? randRange(rng, 20, height) : isBubble ? height + 14 : -14,
    vx: randRange(rng, -12, 12),
    vy: isBubble ? -randRange(rng, 58, 118) : randRange(rng, 38, 72),
    size: isBubble ? randRange(rng, 3.6, 8.2) : randRange(rng, 6.0, 10.0),
    alpha: 0.84,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: isBubble ? 0 : randRange(rng, -2.5, 2.5),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: isBubble ? 0 : randRange(rng, 2.5, 5.0),
    swayAmp: randRange(rng, 8, 18),
    swayFreq: randRange(rng, 1.2, 2.4),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 4.5, 8.0),
    gravity: isBubble ? -12 : 16,
    drag: 0.15,
    color: pickItem(rng, pal),
    secondaryColor: '#fef9c3',
    flicker: isBubble,
  });
}

function launchNationalSalvo(stage: TheaterStageState, ctx: TheaterStepContext): void {
  const color = ctx.scheme === 'light' ? '#dc2626' : '#f87171';
  const secondaryColor = ctx.scheme === 'light' ? '#d97706' : '#fde047';
  const leftX = randRange(ctx.rng, ctx.width * 0.18, ctx.width * 0.42);
  const targetY = randRange(ctx.rng, ctx.height * 0.16, ctx.height * 0.34);
  for (const x of [leftX, ctx.width - leftX]) {
    launchFireworkShell(stage, ctx, {
      x,
      targetY,
      vxRange: [-18, 18],
      vyRange: [470, 580],
      color,
      secondaryColor,
      style: 'dual-crackling',
    });
  }
}

function spawnMaple(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#dc2626', '#d97706', '#ea580c'] : ['#f87171', '#fde047', '#fb923c'];
  pushTheaterParticle(stage, {
    kind: 'maple-leaf',
    x: initial ? randRange(rng, 0, width) : randRange(rng, -20, width * 0.9),
    y: initial ? randRange(rng, 0, height) : -18,
    vx: randRange(rng, 18, 42),
    vy: randRange(rng, 24, 48),
    size: randRange(rng, 7.5, 12.5),
    alpha: 0.84,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -1.2, 1.2),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.2, 2.6),
    swayAmp: randRange(rng, 14, 28),
    swayFreq: randRange(rng, 0.7, 1.4),
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 6.0, 9.5),
    gravity: 2,
    drag: 0.08,
    color: pickItem(rng, colors),
    secondaryColor: '#fde047',
  });
}

function spawnDigitalToken(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#0284c7', '#059669', '#0891b2'] : ['#34d399', '#22d3ee', '#67e8f9'];
  pushTheaterParticle(stage, {
    kind: 'matrix-token',
    x: randRange(rng, 22, width - 22),
    y: initial ? randRange(rng, 0, height) : -16,
    vx: 0,
    vy: randRange(rng, 44, 92),
    size: randRange(rng, 10.5, 13.5),
    alpha: 0.68,
    phase: randRange(rng, 0, Math.PI * 2),
    maxAge: randRange(rng, 4.5, 7.5),
    color: pickItem(rng, colors),
    secondaryColor: '#0ea5e9',
    glyph: pickItem(rng, DIGITAL_RAIN_TOKENS),
    flicker: true,
  });
}

export const christmasShow = createFestivalShow({
  id: 'christmas',
  defaultTrajectory: 'fall-drift',
  accentHex: '#e11d48',
  propPool: [
    {
      artworkId: 'ribbon-gift-box',
      legacyKind: 'gift',
      trajectory: 'fall-drift',
      minDurationMs: 5200,
      maxDurationMs: 6500,
      sizePx: 50,
    },
    {
      artworkId: 'candy-cane',
      legacyKind: 'candy',
      trajectory: 'fall-drift',
      minDurationMs: 5400,
      maxDurationMs: 6600,
      sizePx: 48,
    },
  ],
  palettes: {
    light: ['#e11d48', '#d97706', '#059669', '#0284c7', '#f59e0b'],
    dark: ['#fb7185', '#fde047', '#34d399', '#7dd3fc', '#f59e0b'],
  },
  atlasSeeds: (p, scheme) => {
    const snow = scheme === 'light' ? '#5c98cd' : '#e8f5ff';
    return [
      { kind: 'snow-crystal-bright', color: snow, secondaryColor: '#7dd3fc' },
      { kind: 'candle-bokeh', color: snow, secondaryColor: '#7dd3fc' },
      { kind: 'fairy-bulb', color: p[0], secondaryColor: '#fef08a' },
      { kind: 'fairy-bulb', color: p[1], secondaryColor: '#fef08a' },
      { kind: 'fairy-bulb', color: p[2], secondaryColor: '#fef08a' },
      { kind: 'fairy-bulb', color: p[3], secondaryColor: '#fef08a' },
      { kind: 'four-star', color: p[1], secondaryColor: '#fef9c3' },
      { kind: 'confetti-ribbon', color: p[0], secondaryColor: p[1] },
      { kind: 'confetti-ribbon', color: p[1], secondaryColor: p[2] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 24; i++) spawnXmasSnow(stage, ctx, true);
    stage.emitTimers.snow = 0.2;
    stage.emitTimers.comet = 0.1;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'snow',
      dt,
      () => 0.22,
      () => spawnXmasSnow(stage, ctx, false),
    );
    tickEmitTimer(
      stage,
      'comet',
      dt,
      () => 0.14,
      () => {
        if (stage.elapsedSec >= 5.5) return;
        const t = (stage.elapsedSec % 5.5) / 5.5;
        pushTheaterParticle(stage, {
          kind: 'four-star',
          x: ctx.width * (0.08 + t * 0.84),
          y: ctx.height * (0.14 + Math.sin(t * Math.PI) * 0.08),
          vx: randRange(ctx.rng, -24, 8),
          vy: randRange(ctx.rng, 8, 28),
          size: randRange(ctx.rng, 3.2, 6.2),
          alpha: 0.88,
          rotation: randRange(ctx.rng, 0, Math.PI),
          rotationSpeed: randRange(ctx.rng, -2, 2),
          maxAge: 0.9,
          gravity: 12,
          drag: 1.4,
          color: ctx.scheme === 'light' ? '#d97706' : '#fde047',
          secondaryColor: '#fef9c3',
          flicker: true,
        });
      },
    );
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme, pal) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    const bulbs = Math.max(8, Math.min(18, Math.floor(width / 82)));
    ctx.save();
    ctx.globalAlpha = alpha * 0.42;
    ctx.strokeStyle = scheme === 'light' ? '#64748b' : '#cbd5e1';
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    for (let i = 0; i <= 32; i++) {
      const t = i / 32;
      const y = 12 + Math.sin(((t * 3) % 1) * Math.PI) * 18;
      if (i === 0) ctx.moveTo(t * width, y);
      else ctx.lineTo(t * width, y);
    }
    ctx.stroke();
    ctx.restore();

    if (!blitter) return;
    for (let i = 1; i < bulbs; i++) {
      const t = i / bulbs;
      const twinkle = 0.58 + 0.42 * Math.sin(stage.elapsedSec * 3.6 + i * 1.1);
      blitter.blitTheaterSprite(
        ctx,
        'fairy-bulb',
        t * width,
        18 + Math.sin(((t * 3) % 1) * Math.PI) * 18,
        7.5 + twinkle * 2.0,
        alpha * twinkle * 0.9,
        pal[i % 4],
        '#fef08a',
      );
    }
    if (stage.elapsedSec < 5.5) {
      const t = stage.elapsedSec / 5.5;
      blitter.blitTheaterSprite(
        ctx,
        'four-star',
        width * (0.08 + t * 0.84),
        height * (0.14 + Math.sin(t * Math.PI) * 0.08),
        12,
        alpha * Math.sin(t * Math.PI),
        scheme === 'light' ? '#d97706' : '#fde047',
        '#fef9c3',
        { rotation: stage.elapsedSec * 1.8 },
      );
    }
  },
  burst: {
    count: 24,
    kindAt: (i) => (i % 3 === 0 ? 'snow-crystal-bright' : 'confetti-ribbon'),
    speedRange: [95, 250],
    vyBias: -70,
    sizeRange: (k) => (k === 'snow-crystal-bright' ? [5.5, 8.5] : [5.5, 9.0]),
    maxAgeRange: [1.0, 1.6],
    gravity: (k) => (k === 'snow-crystal-bright' ? 90 : 260),
    drag: 2.1,
    rotSpeed: [-4.5, 4.5],
    flipSpeed: [4, 8],
    colorAt: (i, pal, scheme, rng) =>
      i % 3 === 0 ? (scheme === 'light' ? '#5c98cd' : '#e8f5ff') : pickItem(rng, pal),
    secondaryAt: (_i, pal) => pal[1],
  },
});

export const halloweenShow = createFestivalShow({
  id: 'halloween',
  defaultTrajectory: 'zigzag-dart',
  accentHex: '#9333ea',
  propPool: [
    {
      artworkId: 'jack-o-lantern',
      legacyKind: 'pumpkin',
      trajectory: 'zigzag-dart',
      minDurationMs: 5200,
      maxDurationMs: 6400,
      sizePx: 50,
    },
    {
      artworkId: 'spectral-candy',
      legacyKind: 'candy',
      trajectory: 'float-sway',
      minDurationMs: 5400,
      maxDurationMs: 6500,
      sizePx: 46,
    },
  ],
  palettes: {
    light: ['#7c3aed', '#ea580c', '#9333ea', '#d97706'],
    dark: ['#c084fc', '#fb923c', '#a855f7', '#fbbf24'],
  },
  atlasSeeds: (p, scheme) => [
    {
      kind: 'bat-silhouette',
      color: scheme === 'light' ? '#4c1d95' : '#c084fc',
      secondaryColor: '#fb923c',
    },
    { kind: 'mist-puff', color: p[0], secondaryColor: p[1] },
    { kind: 'spirit-flame', color: p[0], secondaryColor: p[1] },
    { kind: 'spirit-flame', color: p[1], secondaryColor: p[3] },
  ],
  initStage(stage, ctx) {
    for (let i = 0; i < 8; i++) spawnBat(stage, ctx, true);
    stage.emitTimers.bat = 0.7;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'bat',
      dt,
      () => randRange(ctx.rng, 0.75, 1.3),
      () => spawnBat(stage, ctx, false),
    );
  },
  renderBackdrop(ctx, stage, blitter, width, height, _scheme, pal) {
    if (stage.intensityAlpha <= 0.01 || !blitter) return;
    const sway = Math.sin(stage.elapsedSec * 0.8) * 32;
    blitter.blitTheaterSprite(
      ctx,
      'mist-puff',
      80 + sway,
      height - 30,
      120,
      stage.intensityAlpha * 0.34,
      pal[0],
      pal[1],
    );
    blitter.blitTheaterSprite(
      ctx,
      'mist-puff',
      width - 90 - sway,
      height - 26,
      130,
      stage.intensityAlpha * 0.34,
      pal[0],
      pal[1],
    );
  },
  burst: {
    count: 22,
    ripple: { colorIndex: 0, secondaryIndex: 1, style: 'auspicious', maxRadius: 112, maxAge: 1.0 },
    kindAt: () => 'spirit-flame',
    speedRange: [85, 220],
    vyBias: -55,
    sizeRange: () => [6, 10.5],
    maxAgeRange: [0.95, 1.55],
    gravity: () => -45,
    drag: 1.7,
    rotSpeed: [-2.5, 2.5],
    swayAmp: 12,
    swayFreq: 2.4,
    colorAt: (i, pal) => (i % 2 === 0 ? pal[0] : pal[1]),
    secondaryAt: (_i, pal) => pal[3],
    flicker: true,
  },
});

export const newYearShow = createFestivalShow({
  id: 'new-year',
  defaultTrajectory: 'rise-up',
  accentHex: '#f59e0b',
  propPool: [
    {
      artworkId: 'champagne-popper',
      legacyKind: 'firework-tag',
      trajectory: 'rise-up',
      minDurationMs: 5400,
      maxDurationMs: 6500,
      sizePx: 50,
    },
  ],
  palettes: {
    light: ['#d97706', '#ca8a04', '#0284c7', '#f59e0b'],
    dark: ['#fde68a', '#fbbf24', '#7dd3fc', '#fef3c7'],
  },
  atlasSeeds: (p) => [
    { kind: 'champagne-bubble', color: p[0], secondaryColor: '#fef9c3' },
    { kind: 'champagne-bubble', color: p[1], secondaryColor: '#fef9c3' },
    { kind: 'confetti-ribbon', color: p[0], secondaryColor: p[3] },
    { kind: 'confetti-ribbon', color: p[2], secondaryColor: p[1] },
    { kind: 'four-star', color: p[1], secondaryColor: '#fef9c3' },
  ],
  initStage(stage, ctx, pal) {
    for (let i = 0; i < 28; i++) spawnChampagne(stage, ctx, true, pal);
    stage.emitTimers.bubble = 0.14;
  },
  stepStage(stage, ctx, dt, pal) {
    tickEmitTimer(
      stage,
      'bubble',
      dt,
      () => 0.16,
      () => spawnChampagne(stage, ctx, false, pal),
    );
  },
  burst: {
    count: 26,
    angleMode: 'fountain',
    kindAt: (i) => (i % 2 === 0 ? 'four-star' : 'champagne-bubble'),
    speedRange: [180, 360],
    sizeRange: () => [4.5, 8.8],
    alpha: 0.96,
    maxAgeRange: [1.0, 1.65],
    gravity: () => 270,
    drag: 1.4,
    rotSpeed: [-3.5, 3.5],
    secondaryAt: () => '#fef9c3',
    flicker: true,
  },
});

export const nationalDayShow = createFestivalShow({
  id: 'national-day',
  defaultTrajectory: 'float-sway',
  accentHex: '#dc2626',
  propPool: [
    {
      artworkId: 'golden-firework-emblem',
      legacyKind: 'firework-tag',
      trajectory: 'float-sway',
      minDurationMs: 5200,
      maxDurationMs: 6500,
      sizePx: 50,
    },
    {
      artworkId: 'autumn-maple-charm',
      legacyKind: 'lantern',
      trajectory: 'float-sway',
      minDurationMs: 5400,
      maxDurationMs: 6600,
      sizePx: 48,
    },
  ],
  palettes: {
    light: ['#dc2626', '#b91c1c', '#d97706', '#f59e0b'],
    dark: ['#f87171', '#ef4444', '#fde047', '#fbbf24'],
  },
  atlasSeeds: (p) => [
    { kind: 'firework-spark', color: p[0], secondaryColor: p[2] },
    { kind: 'willow-ember', color: p[2], secondaryColor: p[3] },
    { kind: 'maple-leaf', color: p[0], secondaryColor: p[2] },
    { kind: 'maple-leaf', color: p[3], secondaryColor: p[2] },
    { kind: 'four-star', color: p[2], secondaryColor: p[0] },
  ],
  initStage(stage, ctx) {
    launchNationalSalvo(stage, ctx);
    for (let i = 0; i < 16; i++) spawnMaple(stage, ctx, true);
    stage.emitTimers.salvo = 2.4;
    stage.emitTimers.maple = 0.35;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'salvo',
      dt,
      () => 2.6,
      () => {
        if (stage.shells.length < 2) launchNationalSalvo(stage, ctx);
      },
    );
    tickEmitTimer(
      stage,
      'maple',
      dt,
      () => 0.38,
      () => spawnMaple(stage, ctx, false),
    );
  },
  burst: {
    count: 22,
    kindAt: (i) => (i % 4 === 0 ? 'maple-leaf' : 'firework-spark'),
    speedRange: [110, 260],
    vyBias: -40,
    sizeRange: () => [5.5, 9.2],
    alpha: 0.96,
    maxAgeRange: [0.85, 1.35],
    gravity: () => 160,
    drag: 1.7,
    rotSpeed: [-3.5, 3.5],
    secondaryAt: (_i, pal) => pal[2],
    flicker: true,
    cracklingAt: (i) => i % 4 === 1,
  },
});

export const day1024Show = createFestivalShow({
  id: '1024-day',
  defaultTrajectory: 'zigzag-dart',
  accentHex: '#06b6d4',
  propPool: [
    {
      artworkId: 'pcb-audio-chip',
      legacyKind: 'bubble',
      trajectory: 'zigzag-dart',
      minDurationMs: 5200,
      maxDurationMs: 6500,
      sizePx: 50,
    },
  ],
  palettes: {
    light: ['#0284c7', '#0891b2', '#059669', '#0d9488'],
    dark: ['#38bdf8', '#22d3ee', '#34d399', '#67e8f9'],
  },
  atlasSeeds: (p) => [
    ...DIGITAL_RAIN_TOKENS.flatMap((glyph) =>
      p.slice(0, 3).map((color) => ({
        kind: 'matrix-token' as const,
        color,
        secondaryColor: '#0ea5e9',
        glyph,
      })),
    ),
    { kind: 'neon-spark', color: p[1], secondaryColor: p[2] },
  ],
  initStage(stage, ctx) {
    for (let i = 0; i < 24; i++) spawnDigitalToken(stage, ctx, true);
    stage.emitTimers.token = 0.18;
  },
  stepStage(stage, ctx, dt) {
    tickEmitTimer(
      stage,
      'token',
      dt,
      () => 0.2,
      () => spawnDigitalToken(stage, ctx, false),
    );
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    const cx = width - Math.min(148, width * 0.16);
    const cy = Math.min(128, height * 0.2);
    const phase = stage.elapsedSec * 1.4;

    ctx.save();
    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.42 : 0.62);
    ctx.strokeStyle = scheme === 'light' ? '#0891b2' : '#22d3ee';
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    for (let i = 0; i <= 96; i++) {
      const t = (i / 96) * Math.PI * 2;
      const px = cx + Math.sin(3 * t + phase) * 56;
      const py = cy + Math.sin(2 * t) * 42;
      if (i === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    }
    ctx.stroke();
    ctx.globalAlpha = alpha * 0.24;
    ctx.strokeStyle = scheme === 'light' ? '#059669' : '#34d399';
    ctx.lineWidth = 4.2;
    ctx.stroke();
    ctx.restore();
  },
  burst: {
    count: 16,
    beam: { kind: 'scanline', colorIndex: 1, secondaryIndex: 2, maxAge: 0.9 },
    ripple: {
      colorIndex: 1,
      secondaryIndex: 2,
      style: 'telemetry',
      radius: 8,
      maxRadius: 118,
      maxAge: 1.0,
      lineWidth: 1.8,
    },
    kindAt: (i) => (i % 2 === 0 ? 'matrix-token' : 'neon-spark'),
    speedRange: [90, 220],
    sizeRange: (k) => (k === 'matrix-token' ? [11, 11] : [4, 7]),
    maxAgeRange: [0.85, 1.35],
    gravity: () => 35,
    drag: 2.2,
    secondaryAt: (_i, pal) => pal[2],
    glyphPool: DIGITAL_RAIN_TOKENS,
  },
});
