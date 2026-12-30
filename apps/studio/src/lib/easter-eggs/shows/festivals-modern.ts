import { pickItem, randRange } from '../../ambient/types';
import type {
  EasterEggShowPlugin,
  TheaterParticle,
  TheaterStageState,
  TheaterStepContext,
} from '../types';

function pushParticle(stage: TheaterStageState, p: TheaterParticle): void {
  if (stage.particles.length < 220) {
    stage.particles.push(p);
  }
}

const DIGITAL_RAIN_TOKENS = ['96kHz', '24b', '01', 'VDSF'] as const;

/* -------------------------------------------------------------------------- */
/* 6. 圣诞节（christmas）：三层散景晶雪 + 顶部暖光灯串花环 + 圣诞星彗星 + 丝带礼盒 */
/* -------------------------------------------------------------------------- */

function spawnXmasSnow(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const color = scheme === 'light' ? '#5c98cd' : '#e8f5ff';
  pushParticle(stage, {
    kind: rng() < 0.45 ? 'snow-crystal-bright' : 'candle-bokeh',
    x: randRange(rng, -12, width + 12),
    y: initial ? randRange(rng, 0, height) : -14,
    vx: randRange(rng, -12, 16),
    vy: randRange(rng, 32, 68),
    size: randRange(rng, 4.2, 9.2),
    alpha: 0.78,
    baseAlpha: 0.78,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -0.7, 0.7),
    flipPhase: 0,
    flipSpeed: 0,
    swayAmp: randRange(rng, 14, 28),
    swayFreq: randRange(rng, 0.7, 1.4),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 6.0, 9.5),
    gravity: 0,
    drag: 0.05,
    color,
    secondaryColor: scheme === 'light' ? '#93c5fd' : '#7dd3fc',
  });
}

export const christmasShow: EasterEggShowPlugin = {
  id: 'christmas',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'fall-drift',
  accentHex: '#e11d48',
  propPool: [
    {
      artworkId: 'ribbon-gift-box',
      legacyKind: 'gift',
      trajectory: 'fall-drift',
      minDurationMs: 6800,
      maxDurationMs: 8800,
      sizePx: 50,
    },
    {
      artworkId: 'candy-cane',
      legacyKind: 'candy',
      trajectory: 'fall-drift',
      minDurationMs: 7000,
      maxDurationMs: 9000,
      sizePx: 48,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#e11d48', '#d97706', '#059669', '#0284c7', '#f59e0b']
      : ['#fb7185', '#fde047', '#34d399', '#7dd3fc', '#f59e0b'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      {
        kind: 'snow-crystal-bright',
        color: scheme === 'light' ? '#5c98cd' : '#e8f5ff',
        secondaryColor: '#7dd3fc',
      },
      {
        kind: 'candle-bokeh',
        color: scheme === 'light' ? '#5c98cd' : '#e8f5ff',
        secondaryColor: '#7dd3fc',
      },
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
    for (let i = 0; i < 24; i++) {
      spawnXmasSnow(stage, ctx, true);
    }
    stage.emitTimers.snow = 0.2;
    stage.emitTimers.comet = 0.1;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.snow = (stage.emitTimers.snow ?? 0) - dt;
      if (stage.emitTimers.snow <= 0) {
        spawnXmasSnow(stage, ctx, false);
        stage.emitTimers.snow = 0.22;
      }
      // 圣诞星彗星拖尾微星
      stage.emitTimers.comet = (stage.emitTimers.comet ?? 0) - dt;
      if (stage.emitTimers.comet <= 0 && stage.elapsedSec < 5.5) {
        const t = (stage.elapsedSec % 5.5) / 5.5;
        const cx = ctx.width * (0.08 + t * 0.84);
        const cy = ctx.height * (0.14 + Math.sin(t * Math.PI) * 0.08);
        pushParticle(stage, {
          kind: 'four-star',
          x: cx,
          y: cy,
          vx: randRange(ctx.rng, -24, 8),
          vy: randRange(ctx.rng, 8, 28),
          size: randRange(ctx.rng, 3.2, 6.2),
          alpha: 0.88,
          baseAlpha: 0.88,
          rotation: randRange(ctx.rng, 0, Math.PI),
          rotationSpeed: randRange(ctx.rng, -2, 2),
          flipPhase: 0,
          flipSpeed: 0,
          swayAmp: 0,
          swayFreq: 0,
          phase: 0,
          age: 0,
          maxAge: 0.9,
          gravity: 12,
          drag: 1.4,
          color: ctx.scheme === 'light' ? '#d97706' : '#fde047',
          secondaryColor: '#fef9c3',
          flicker: true,
        });
        stage.emitTimers.comet = 0.14;
      }
    }
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;

    // 顶部暖光灯串悬链线 + 预烘焙闪烁灯泡（零逐帧渐变）
    const bulbs = Math.max(8, Math.min(18, Math.floor(width / 82)));
    const pal = this.burstPalette(scheme);
    ctx.save();
    ctx.globalAlpha = alpha * 0.42;
    ctx.strokeStyle = scheme === 'light' ? '#64748b' : '#cbd5e1';
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    for (let i = 0; i <= 32; i++) {
      const t = i / 32;
      const x = t * width;
      const sag = Math.sin(((t * 3) % 1) * Math.PI) * 18;
      const y = 12 + sag;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
    ctx.restore();

    if (blitter) {
      for (let i = 1; i < bulbs; i++) {
        const t = i / bulbs;
        const x = t * width;
        const y = 14 + Math.sin(((t * 3) % 1) * Math.PI) * 18;
        const twinkle = 0.58 + 0.42 * Math.sin(stage.elapsedSec * 3.6 + i * 1.1);
        blitter.blitTheaterSprite(
          ctx,
          'fairy-bulb',
          x,
          y + 4,
          7.5 + twinkle * 2.0,
          alpha * twinkle * 0.9,
          pal[i % 4],
          '#fef08a',
        );
      }

      // 圣诞星彗星头部
      if (stage.elapsedSec < 5.5) {
        const t = stage.elapsedSec / 5.5;
        const cx = width * (0.08 + t * 0.84);
        const cy = height * (0.14 + Math.sin(t * Math.PI) * 0.08);
        blitter.blitTheaterSprite(
          ctx,
          'four-star',
          cx,
          cy,
          12,
          alpha * Math.sin(t * Math.PI),
          scheme === 'light' ? '#d97706' : '#fde047',
          '#fef9c3',
          { rotation: stage.elapsedSec * 1.8 },
        );
      }
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    for (let i = 0; i < 24; i++) {
      const ang = (Math.PI * 2 * i) / 24 + randRange(rng, -0.1, 0.1);
      const speed = randRange(rng, 95, 250);
      const isSnow = i % 3 === 0;
      pushParticle(stage, {
        kind: isSnow ? 'snow-crystal-bright' : 'confetti-ribbon',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 70,
        size: isSnow ? randRange(rng, 5.5, 8.5) : randRange(rng, 5.5, 9.0),
        alpha: 0.94,
        baseAlpha: 0.94,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -4.5, 4.5),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 4.0, 8.0),
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 1.0, 1.6),
        gravity: isSnow ? 90 : 260,
        drag: 2.1,
        color: isSnow ? (scheme === 'light' ? '#5c98cd' : '#e8f5ff') : pickItem(rng, pal),
        secondaryColor: pal[1],
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 7. 万圣夜（halloween）：幽紫琥珀边缘迷雾 + 顶部振翅蝙蝠群 + 烛眼南瓜糖       */
/* -------------------------------------------------------------------------- */

function spawnBat(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const fromLeft = rng() < 0.65;
  pushParticle(stage, {
    kind: 'bat-silhouette',
    x: initial ? randRange(rng, 20, width - 20) : fromLeft ? -28 : width + 28,
    y: randRange(rng, height * 0.08, height * 0.34),
    vx: (fromLeft ? 1 : -1) * randRange(rng, 95, 165),
    vy: randRange(rng, -12, 16),
    size: randRange(rng, 10, 16),
    alpha: 0.82,
    baseAlpha: 0.82,
    rotation: 0,
    rotationSpeed: 0,
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 9.0, 13.0),
    swayAmp: randRange(rng, 14, 26),
    swayFreq: randRange(rng, 2.2, 3.6),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 5.5, 8.5),
    gravity: 0,
    drag: 0.02,
    color: scheme === 'light' ? '#4c1d95' : '#c084fc',
    secondaryColor: '#fb923c',
  });
}

export const halloweenShow: EasterEggShowPlugin = {
  id: 'halloween',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'zigzag-dart',
  accentHex: '#9333ea',
  propPool: [
    {
      artworkId: 'jack-o-lantern',
      legacyKind: 'pumpkin',
      trajectory: 'zigzag-dart',
      minDurationMs: 6800,
      maxDurationMs: 8600,
      sizePx: 50,
    },
    {
      artworkId: 'spectral-candy',
      legacyKind: 'candy',
      trajectory: 'float-sway',
      minDurationMs: 7000,
      maxDurationMs: 8800,
      sizePx: 46,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#7c3aed', '#ea580c', '#9333ea', '#d97706']
      : ['#c084fc', '#fb923c', '#a855f7', '#fbbf24'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      {
        kind: 'bat-silhouette',
        color: scheme === 'light' ? '#4c1d95' : '#c084fc',
        secondaryColor: '#fb923c',
      },
      { kind: 'mist-puff', color: p[0], secondaryColor: p[1] },
      { kind: 'spirit-flame', color: p[0], secondaryColor: p[1] },
      { kind: 'spirit-flame', color: p[1], secondaryColor: p[3] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 8; i++) {
      spawnBat(stage, ctx, true);
    }
    stage.emitTimers.bat = 0.7;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.bat = (stage.emitTimers.bat ?? 0) - dt;
      if (stage.emitTimers.bat <= 0) {
        spawnBat(stage, ctx, false);
        stage.emitTimers.bat = randRange(ctx.rng, 0.75, 1.3);
      }
    }
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01 || !blitter) return;
    const pal = this.burstPalette(scheme);
    const sway = Math.sin(stage.elapsedSec * 0.8) * 32;
    blitter.blitTheaterSprite(
      ctx,
      'mist-puff',
      80 + sway,
      height - 30,
      120,
      alpha * 0.34,
      pal[0],
      pal[1],
    );
    blitter.blitTheaterSprite(
      ctx,
      'mist-puff',
      width - 90 - sway,
      height - 26,
      130,
      alpha * 0.34,
      pal[0],
      pal[1],
    );
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 10,
      maxRadius: 112,
      age: 0,
      maxAge: 1.0,
      color: pal[0],
      secondaryColor: pal[1],
      lineWidth: 2.0,
      rings: 2,
      style: 'auspicious',
    });
    for (let i = 0; i < 22; i++) {
      const ang = (Math.PI * 2 * i) / 22;
      const speed = randRange(rng, 85, 220);
      pushParticle(stage, {
        kind: 'spirit-flame',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 55,
        size: randRange(rng, 6, 10.5),
        alpha: 0.94,
        baseAlpha: 0.94,
        rotation: randRange(rng, -0.4, 0.4),
        rotationSpeed: randRange(rng, -2.5, 2.5),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 12,
        swayFreq: 2.4,
        phase: randRange(rng, 0, Math.PI * 2),
        age: 0,
        maxAge: randRange(rng, 0.95, 1.55),
        gravity: -45,
        drag: 1.7,
        color: i % 2 === 0 ? pal[0] : pal[1],
        secondaryColor: pal[3],
        flicker: true,
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 8. 元旦（new-year）：上升香槟金气泡流 + 午夜星光彩带 + 烫金香槟礼炮          */
/* -------------------------------------------------------------------------- */

function spawnChampagneBubble(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const pal =
    scheme === 'light'
      ? ['#d97706', '#ca8a04', '#0284c7', '#f59e0b']
      : ['#fde68a', '#fbbf24', '#7dd3fc', '#fef3c7'];
  const isBubble = rng() < 0.72;
  pushParticle(stage, {
    kind: isBubble ? 'champagne-bubble' : 'confetti-ribbon',
    x: randRange(rng, 24, width - 24),
    y: initial ? randRange(rng, 20, height) : isBubble ? height + 14 : -14,
    vx: randRange(rng, -12, 12),
    vy: isBubble ? -randRange(rng, 58, 118) : randRange(rng, 38, 72),
    size: isBubble ? randRange(rng, 3.6, 8.2) : randRange(rng, 6.0, 10.0),
    alpha: 0.84,
    baseAlpha: 0.84,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: isBubble ? 0 : randRange(rng, -2.5, 2.5),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: isBubble ? 0 : randRange(rng, 2.5, 5.0),
    swayAmp: randRange(rng, 8, 18),
    swayFreq: randRange(rng, 1.2, 2.4),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 4.5, 8.0),
    gravity: isBubble ? -12 : 16,
    drag: 0.15,
    color: pickItem(rng, pal),
    secondaryColor: '#fef9c3',
    flicker: isBubble,
  });
}

export const newYearShow: EasterEggShowPlugin = {
  id: 'new-year',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'rise-up',
  accentHex: '#f59e0b',
  propPool: [
    {
      artworkId: 'champagne-popper',
      legacyKind: 'firework-tag',
      trajectory: 'rise-up',
      minDurationMs: 7000,
      maxDurationMs: 8800,
      sizePx: 50,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#d97706', '#ca8a04', '#0284c7', '#f59e0b']
      : ['#fde68a', '#fbbf24', '#7dd3fc', '#fef3c7'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'champagne-bubble', color: p[0], secondaryColor: '#fef9c3' },
      { kind: 'champagne-bubble', color: p[1], secondaryColor: '#fef9c3' },
      { kind: 'confetti-ribbon', color: p[0], secondaryColor: p[3] },
      { kind: 'confetti-ribbon', color: p[2], secondaryColor: p[1] },
      { kind: 'four-star', color: p[1], secondaryColor: '#fef9c3' },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 28; i++) {
      spawnChampagneBubble(stage, ctx, true);
    }
    stage.emitTimers.bubble = 0.14;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.bubble = (stage.emitTimers.bubble ?? 0) - dt;
      if (stage.emitTimers.bubble <= 0) {
        spawnChampagneBubble(stage, ctx, false);
        stage.emitTimers.bubble = 0.16;
      }
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    // 向上喷射香槟星光喷泉
    for (let i = 0; i < 26; i++) {
      const spread = randRange(rng, -0.58, 0.58);
      const ang = -Math.PI / 2 + spread;
      const speed = randRange(rng, 180, 360);
      pushParticle(stage, {
        kind: i % 2 === 0 ? 'four-star' : 'champagne-bubble',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed,
        size: randRange(rng, 4.5, 8.8),
        alpha: 0.96,
        baseAlpha: 0.96,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -3.5, 3.5),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 1.0, 1.65),
        gravity: 270,
        drag: 1.4,
        color: pickItem(rng, pal),
        secondaryColor: '#fef9c3',
        flicker: true,
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 9. 国庆节（national-day）：双发绯红鎏金裂变礼花齐射 + 金秋枫叶飘舞            */
/* -------------------------------------------------------------------------- */

function launchNationalDualSalvo(stage: TheaterStageState, ctx: TheaterStepContext): void {
  const { width, height, scheme, rng } = ctx;
  const c1 = scheme === 'light' ? '#dc2626' : '#f87171';
  const c2 = scheme === 'light' ? '#d97706' : '#fde047';
  const leftX = randRange(rng, width * 0.18, width * 0.42);
  const rightX = width - leftX;
  const targetY = randRange(rng, height * 0.16, height * 0.34);

  for (const sx of [leftX, rightX]) {
    stage.shells.push({
      x: sx,
      y: height + 10,
      vx: randRange(rng, -18, 18),
      vy: -randRange(rng, 470, 580),
      targetY,
      color: c1,
      secondaryColor: c2,
      style: 'dual-crackling',
      trailAccumSec: 0,
    });
  }
}

function spawnMapleLeaf(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#dc2626', '#d97706', '#ea580c'] : ['#f87171', '#fde047', '#fb923c'];
  pushParticle(stage, {
    kind: 'maple-leaf',
    x: initial ? randRange(rng, 0, width) : randRange(rng, -20, width * 0.9),
    y: initial ? randRange(rng, 0, height) : -18,
    vx: randRange(rng, 18, 42),
    vy: randRange(rng, 24, 48),
    size: randRange(rng, 7.5, 12.5),
    alpha: 0.84,
    baseAlpha: 0.84,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -1.2, 1.2),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.2, 2.6),
    swayAmp: randRange(rng, 14, 28),
    swayFreq: randRange(rng, 0.7, 1.4),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 6.0, 9.5),
    gravity: 2,
    drag: 0.08,
    color: pickItem(rng, colors),
    secondaryColor: '#fde047',
  });
}

export const nationalDayShow: EasterEggShowPlugin = {
  id: 'national-day',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'float-sway',
  accentHex: '#dc2626',
  propPool: [
    {
      artworkId: 'golden-firework-emblem',
      legacyKind: 'firework-tag',
      trajectory: 'float-sway',
      minDurationMs: 6800,
      maxDurationMs: 8800,
      sizePx: 50,
    },
    {
      artworkId: 'autumn-maple-charm',
      legacyKind: 'lantern',
      trajectory: 'float-sway',
      minDurationMs: 7000,
      maxDurationMs: 9000,
      sizePx: 48,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#dc2626', '#b91c1c', '#d97706', '#f59e0b']
      : ['#f87171', '#ef4444', '#fde047', '#fbbf24'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'firework-spark', color: p[0], secondaryColor: p[2] },
      { kind: 'willow-ember', color: p[2], secondaryColor: p[3] },
      { kind: 'maple-leaf', color: p[0], secondaryColor: p[2] },
      { kind: 'maple-leaf', color: p[3], secondaryColor: p[2] },
      { kind: 'four-star', color: p[2], secondaryColor: p[0] },
    ];
  },
  initStage(stage, ctx) {
    launchNationalDualSalvo(stage, ctx);
    for (let i = 0; i < 16; i++) {
      spawnMapleLeaf(stage, ctx, true);
    }
    stage.emitTimers.salvo = 2.4;
    stage.emitTimers.maple = 0.35;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.salvo = (stage.emitTimers.salvo ?? 0) - dt;
      if (stage.emitTimers.salvo <= 0 && stage.shells.length < 2) {
        launchNationalDualSalvo(stage, ctx);
        stage.emitTimers.salvo = 2.6;
      }
      stage.emitTimers.maple = (stage.emitTimers.maple ?? 0) - dt;
      if (stage.emitTimers.maple <= 0) {
        spawnMapleLeaf(stage, ctx, false);
        stage.emitTimers.maple = 0.38;
      }
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    for (let i = 0; i < 22; i++) {
      const ang = (Math.PI * 2 * i) / 22;
      const speed = randRange(rng, 110, 260);
      pushParticle(stage, {
        kind: i % 4 === 0 ? 'maple-leaf' : 'firework-spark',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 40,
        size: randRange(rng, 5.5, 9.2),
        alpha: 0.96,
        baseAlpha: 0.96,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -3.5, 3.5),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 0.85, 1.35),
        gravity: 160,
        drag: 1.7,
        color: pickItem(rng, pal),
        secondaryColor: pal[2],
        flicker: true,
        cracklingSubBurst: i % 4 === 1,
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 10. 1024 程序员节（1024-day）：青翠声学数字雨 + 示波器李萨如激光环 + PCB 芯片 */
/* -------------------------------------------------------------------------- */

function spawnDigitalToken(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#0284c7', '#059669', '#0891b2'] : ['#34d399', '#22d3ee', '#67e8f9'];
  pushParticle(stage, {
    kind: 'matrix-token',
    x: randRange(rng, 22, width - 22),
    y: initial ? randRange(rng, 0, height) : -16,
    vx: 0,
    vy: randRange(rng, 44, 92),
    size: randRange(rng, 10.5, 13.5),
    alpha: 0.68,
    baseAlpha: 0.68,
    rotation: 0,
    rotationSpeed: 0,
    flipPhase: 0,
    flipSpeed: 0,
    swayAmp: 0,
    swayFreq: 0,
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 4.5, 7.5),
    gravity: 0,
    drag: 0,
    color: pickItem(rng, colors),
    secondaryColor: '#0ea5e9',
    glyph: pickItem(rng, DIGITAL_RAIN_TOKENS),
    flicker: true,
  });
}

export const day1024Show: EasterEggShowPlugin = {
  id: '1024-day',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'zigzag-dart',
  accentHex: '#06b6d4',
  propPool: [
    {
      artworkId: 'pcb-audio-chip',
      legacyKind: 'bubble',
      trajectory: 'zigzag-dart',
      minDurationMs: 6800,
      maxDurationMs: 8800,
      sizePx: 50,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#0284c7', '#0891b2', '#059669', '#0d9488']
      : ['#38bdf8', '#22d3ee', '#34d399', '#67e8f9'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    const seeds: Array<{
      kind: 'matrix-token' | 'neon-spark';
      color: string;
      secondaryColor: string;
      glyph?: string;
    }> = [];
    for (const glyph of DIGITAL_RAIN_TOKENS) {
      for (const color of p.slice(0, 3)) {
        seeds.push({ kind: 'matrix-token', color, secondaryColor: '#0ea5e9', glyph });
      }
    }
    seeds.push({ kind: 'neon-spark', color: p[1], secondaryColor: p[2] });
    return seeds;
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 24; i++) {
      spawnDigitalToken(stage, ctx, true);
    }
    stage.emitTimers.token = 0.18;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.token = (stage.emitTimers.token ?? 0) - dt;
      if (stage.emitTimers.token <= 0) {
        spawnDigitalToken(stage, ctx, false);
        stage.emitTimers.token = 0.2;
      }
    }
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    // 示波器李萨如谐波激光环（纯几何描边，零渐变分配）
    const cx = width - Math.min(148, width * 0.16);
    const cy = Math.min(128, height * 0.2);
    const rx = 56;
    const ry = 42;
    const phase = stage.elapsedSec * 1.4;

    ctx.save();
    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.42 : 0.62);
    ctx.strokeStyle = scheme === 'light' ? '#0891b2' : '#22d3ee';
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    for (let i = 0; i <= 96; i++) {
      const t = (i / 96) * Math.PI * 2;
      const px = cx + Math.sin(3 * t + phase) * rx;
      const py = cy + Math.sin(2 * t) * ry;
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
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.beams.push({
      kind: 'scanline',
      x,
      y,
      age: 0,
      maxAge: 0.9,
      color: pal[1],
      secondaryColor: pal[2],
    });
    stage.ripples.push({
      x,
      y,
      radius: 8,
      maxRadius: 118,
      age: 0,
      maxAge: 1.0,
      color: pal[1],
      secondaryColor: pal[2],
      lineWidth: 1.8,
      rings: 2,
      style: 'telemetry',
    });
    for (let i = 0; i < 16; i++) {
      const ang = (Math.PI * 2 * i) / 16;
      const speed = randRange(rng, 90, 220);
      pushParticle(stage, {
        kind: i % 2 === 0 ? 'matrix-token' : 'neon-spark',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed,
        size: i % 2 === 0 ? 11 : randRange(rng, 4, 7),
        alpha: 0.94,
        baseAlpha: 0.94,
        rotation: 0,
        rotationSpeed: 0,
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 0.85, 1.35),
        gravity: 35,
        drag: 2.2,
        color: pickItem(rng, pal),
        secondaryColor: pal[2],
        glyph: pickItem(rng, DIGITAL_RAIN_TOKENS),
      });
    }
  },
};
