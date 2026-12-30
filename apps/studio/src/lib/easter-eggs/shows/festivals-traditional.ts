import { clampNumber, pickItem, randRange } from '../../ambient/types';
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

/* -------------------------------------------------------------------------- */
/* 1. 春节（spring-festival）：底部升空金红菊花/金柳多段烟花 + 福字红包/宫灯      */
/* -------------------------------------------------------------------------- */

function launchSpringShell(stage: TheaterStageState, ctx: TheaterStepContext): void {
  const { width, height, scheme, rng } = ctx;
  const x = randRange(rng, width * 0.16, width * 0.84);
  const targetY = randRange(rng, height * 0.16, height * 0.38);
  const colors =
    scheme === 'light'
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
  const [color, secondaryColor] = pickItem(rng, colors);
  stage.shells.push({
    x,
    y: height + 12,
    vx: randRange(rng, -24, 24),
    vy: -randRange(rng, 440, 560),
    targetY,
    color,
    secondaryColor,
    style: 'chrysanthemum-willow',
    trailAccumSec: 0,
  });
}

export const springFestivalShow: EasterEggShowPlugin = {
  id: 'spring-festival',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'float-sway',
  accentHex: '#ef4444',
  propPool: [
    {
      artworkId: 'fu-red-packet',
      legacyKind: 'red-packet',
      trajectory: 'float-sway',
      minDurationMs: 6800,
      maxDurationMs: 8800,
      sizePx: 50,
    },
    {
      artworkId: 'palace-lantern',
      legacyKind: 'lantern',
      trajectory: 'float-sway',
      minDurationMs: 7000,
      maxDurationMs: 9000,
      sizePx: 52,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#dc2626', '#d97706', '#ea580c', '#f59e0b']
      : ['#f87171', '#fde047', '#fb923c', '#fbbf24'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'firework-spark', color: p[0], secondaryColor: p[1] },
      { kind: 'firework-spark', color: p[1], secondaryColor: p[3] },
      { kind: 'willow-ember', color: p[1], secondaryColor: p[2] },
      { kind: 'willow-ember', color: p[3], secondaryColor: p[0] },
      { kind: 'ingot-glint', color: p[1], secondaryColor: p[3] },
      { kind: 'four-star', color: p[1], secondaryColor: p[0] },
    ];
  },
  initStage(stage, ctx) {
    launchSpringShell(stage, ctx);
    launchSpringShell(stage, ctx);
    stage.emitTimers.shell = 1.1;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.shell = (stage.emitTimers.shell ?? 0) - dt;
      if (stage.emitTimers.shell <= 0 && stage.shells.length < 3) {
        launchSpringShell(stage, ctx);
        stage.emitTimers.shell = randRange(ctx.rng, 1.2, 2.0);
      }
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 10,
      maxRadius: 118,
      age: 0,
      maxAge: 1.05,
      color: pal[1],
      secondaryColor: pal[0],
      lineWidth: 2.2,
      rings: 2,
      style: 'auspicious',
    });
    for (let i = 0; i < 24; i++) {
      const ang = (Math.PI * 2 * i) / 24 + randRange(rng, -0.1, 0.1);
      const speed = randRange(rng, 90, 250);
      const isIngot = i % 3 === 0;
      pushParticle(stage, {
        kind: isIngot ? 'ingot-glint' : 'willow-ember',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - randRange(rng, 45, 95),
        size: isIngot ? randRange(rng, 7, 10) : randRange(rng, 4, 7),
        alpha: 0.95,
        baseAlpha: 0.95,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -3.2, 3.2),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 1.0, 1.65),
        gravity: isIngot ? 240 : 185,
        drag: 1.8,
        color: isIngot ? pal[1] : pickItem(rng, pal),
        secondaryColor: pal[3],
        flicker: true,
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 2. 元宵节（lantern-festival）：底部升空暖光孔明灯（热浮力摆动 + 烛芯摇曳）     */
/* -------------------------------------------------------------------------- */

function spawnKongmingBackdropLantern(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const primary = scheme === 'light' ? '#ea580c' : '#fb923c';
  const core = scheme === 'light' ? '#fde047' : '#fef08a';
  pushParticle(stage, {
    kind: 'kongming-mini',
    x: randRange(rng, width * 0.08, width * 0.92),
    y: initial ? randRange(rng, height * 0.42, height + 24) : height + randRange(rng, 12, 46),
    vx: randRange(rng, -10, 12),
    vy: -randRange(rng, 42, 74),
    size: randRange(rng, 10, 17),
    alpha: 0.88,
    baseAlpha: 0.88,
    rotation: randRange(rng, -0.08, 0.08),
    rotationSpeed: randRange(rng, -0.06, 0.06),
    flipPhase: 0,
    flipSpeed: 0,
    swayAmp: randRange(rng, 16, 32),
    swayFreq: randRange(rng, 0.8, 1.4),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 7.5, 11.0),
    gravity: -4,
    drag: 0.1,
    color: primary,
    secondaryColor: core,
    flicker: true,
  });
}

export const lanternFestivalShow: EasterEggShowPlugin = {
  id: 'lantern-festival',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'rise-up',
  accentHex: '#f97316',
  propPool: [
    {
      artworkId: 'kongming-lantern',
      legacyKind: 'lantern',
      trajectory: 'rise-up',
      minDurationMs: 7400,
      maxDurationMs: 9200,
      sizePx: 54,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#ea580c', '#d97706', '#e11d48', '#f59e0b']
      : ['#fdba74', '#fde047', '#fb7185', '#fb923c'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      {
        kind: 'kongming-mini',
        color: scheme === 'light' ? '#ea580c' : '#fb923c',
        secondaryColor: '#fef08a',
      },
      { kind: 'candle-bokeh', color: p[1], secondaryColor: p[0] },
      { kind: 'four-star', color: p[1], secondaryColor: p[3] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 14; i++) {
      spawnKongmingBackdropLantern(stage, ctx, true);
    }
    stage.emitTimers.lantern = 0.45;
    stage.emitTimers.ember = 0.18;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.lantern = (stage.emitTimers.lantern ?? 0) - dt;
      if (stage.emitTimers.lantern <= 0) {
        spawnKongmingBackdropLantern(stage, ctx, false);
        stage.emitTimers.lantern = randRange(ctx.rng, 0.48, 0.82);
      }
      stage.emitTimers.ember = (stage.emitTimers.ember ?? 0) - dt;
      if (stage.emitTimers.ember <= 0) {
        const pal = this.burstPalette(ctx.scheme);
        pushParticle(stage, {
          kind: 'candle-bokeh',
          x: randRange(ctx.rng, 24, ctx.width - 24),
          y: ctx.height + 10,
          vx: randRange(ctx.rng, -8, 8),
          vy: -randRange(ctx.rng, 28, 52),
          size: randRange(ctx.rng, 3.2, 6.2),
          alpha: 0.72,
          baseAlpha: 0.72,
          rotation: 0,
          rotationSpeed: 0,
          flipPhase: 0,
          flipSpeed: 0,
          swayAmp: 12,
          swayFreq: 1.2,
          phase: randRange(ctx.rng, 0, Math.PI * 2),
          age: 0,
          maxAge: randRange(ctx.rng, 3.5, 6.0),
          gravity: 0,
          drag: 0.12,
          color: pal[1],
          secondaryColor: pal[0],
          flicker: true,
        });
        stage.emitTimers.ember = 0.24;
      }
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 12,
      maxRadius: 112,
      age: 0,
      maxAge: 1.15,
      color: pal[1],
      secondaryColor: pal[0],
      lineWidth: 2.0,
      rings: 2,
      style: 'moonlight',
    });
    for (let i = 0; i < 20; i++) {
      const ang = (Math.PI * 2 * i) / 20;
      const speed = randRange(rng, 50, 155);
      pushParticle(stage, {
        kind: i % 2 === 0 ? 'four-star' : 'candle-bokeh',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 65,
        size: randRange(rng, 4, 8),
        alpha: 0.92,
        baseAlpha: 0.92,
        rotation: randRange(rng, 0, Math.PI),
        rotationSpeed: randRange(rng, -2.0, 2.0),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 10,
        swayFreq: 1.5,
        phase: randRange(rng, 0, Math.PI * 2),
        age: 0,
        maxAge: randRange(rng, 1.1, 1.7),
        gravity: -28,
        drag: 1.5,
        color: pickItem(rng, pal),
        secondaryColor: pal[1],
        flicker: true,
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 3. 中秋节（mid-autumn）：右上角体积光满月 + 水墨流云 + 玉兔剪影 + 丹桂纷飞   */
/* -------------------------------------------------------------------------- */

function spawnOsmanthus(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#d97706', '#ca8a04', '#ea580c'] : ['#fde68a', '#fbbf24', '#fcd34d'];
  pushParticle(stage, {
    kind: 'osmanthus-bloom',
    x: initial ? randRange(rng, 0, width) : randRange(rng, width * 0.25, width + 32),
    y: initial ? randRange(rng, 0, height) : randRange(rng, -20, height * 0.45),
    vx: -randRange(rng, 32, 68),
    vy: randRange(rng, 22, 46),
    size: randRange(rng, 5.2, 8.8),
    alpha: 0.85,
    baseAlpha: 0.85,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -1.6, 1.6),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.4, 2.8),
    swayAmp: randRange(rng, 14, 28),
    swayFreq: randRange(rng, 0.9, 1.6),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 5.5, 9.0),
    gravity: 2,
    drag: 0.1,
    color: pickItem(rng, colors),
    secondaryColor: '#fef3c7',
  });
}

export const midAutumnShow: EasterEggShowPlugin = {
  id: 'mid-autumn',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'float-sway',
  accentHex: '#f59e0b',
  propPool: [
    {
      artworkId: 'mooncake-box',
      legacyKind: 'mooncake',
      trajectory: 'float-sway',
      minDurationMs: 7000,
      maxDurationMs: 9000,
      sizePx: 50,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#d97706', '#ca8a04', '#b45309', '#f59e0b']
      : ['#fde68a', '#fbbf24', '#fef3c7', '#fcd34d'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'full-moon-disc', color: '#fef3c7', secondaryColor: '#f59e0b' },
      {
        kind: 'mist-puff',
        color: scheme === 'light' ? '#d97706' : '#fef3c7',
        secondaryColor: '#fbbf24',
      },
      { kind: 'osmanthus-bloom', color: p[0], secondaryColor: '#fef3c7' },
      { kind: 'osmanthus-bloom', color: p[1], secondaryColor: '#fef3c7' },
      { kind: 'four-star', color: p[2], secondaryColor: p[1] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 24; i++) {
      spawnOsmanthus(stage, ctx, true);
    }
    stage.emitTimers.osmanthus = 0.22;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.osmanthus = (stage.emitTimers.osmanthus ?? 0) - dt;
      if (stage.emitTimers.osmanthus <= 0) {
        spawnOsmanthus(stage, ctx, false);
        stage.emitTimers.osmanthus = 0.25;
      }
    }
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    const moonX = width - Math.min(138, width * 0.14);
    const moonY = Math.min(118, height * 0.18);
    const moonSize = clampNumber(Math.min(width, height) * 0.11, 48, 76);

    // 1. 预烘焙体积光满月贴图（零逐帧渐变）
    if (blitter) {
      blitter.blitTheaterSprite(
        ctx,
        'full-moon-disc',
        moonX,
        moonY,
        moonSize,
        alpha * (scheme === 'light' ? 0.72 : 0.9),
        '#fef3c7',
        '#f59e0b',
      );
    }

    // 2. 满月内精致玉兔剪影（纯矢量轮廓，零渐变）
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

    // 3. 水墨流云缓慢漂移（纯柔和曲线 + 预烘焙云雾）
    const drift = Math.sin(stage.elapsedSec * 0.55) * 26;
    if (blitter) {
      blitter.blitTheaterSprite(
        ctx,
        'mist-puff',
        moonX - moonSize * 0.7 + drift,
        moonY + moonSize * 0.45,
        moonSize * 0.9,
        alpha * 0.36,
        scheme === 'light' ? '#d97706' : '#fef3c7',
        '#fbbf24',
      );
      blitter.blitTheaterSprite(
        ctx,
        'mist-puff',
        moonX + moonSize * 0.55 - drift * 0.8,
        moonY + moonSize * 0.62,
        moonSize * 0.78,
        alpha * 0.3,
        scheme === 'light' ? '#d97706' : '#fef3c7',
        '#fbbf24',
      );
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 10,
      maxRadius: 132,
      age: 0,
      maxAge: 1.25,
      color: pal[0],
      secondaryColor: pal[1],
      lineWidth: 2.0,
      rings: 3,
      style: 'moonlight',
    });
    for (let i = 0; i < 22; i++) {
      const ang = (Math.PI * 2 * i) / 22;
      const speed = randRange(rng, 75, 195);
      pushParticle(stage, {
        kind: 'osmanthus-bloom',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 35,
        size: randRange(rng, 5.5, 9.2),
        alpha: 0.94,
        baseAlpha: 0.94,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -3.4, 3.4),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 2.2, 4.4),
        swayAmp: 12,
        swayFreq: 2.2,
        phase: randRange(rng, 0, Math.PI * 2),
        age: 0,
        maxAge: randRange(rng, 1.1, 1.8),
        gravity: 60,
        drag: 1.6,
        color: pickItem(rng, pal),
        secondaryColor: '#fef3c7',
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 4. 七夕节（qixi）：顶部银河鹊桥流光 + 牛郎织女双星闪烁 + 银羽鹊影             */
/* -------------------------------------------------------------------------- */

function spawnStarbridgeSpark(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const pal =
    scheme === 'light'
      ? ['#6366f1', '#7c3aed', '#db2777', '#0284c7']
      : ['#a5b4fc', '#c4b5fd', '#f9a8d4', '#7dd3fc'];
  const t = initial ? rng() : randRange(rng, 0, 0.25);
  const x = t * width;
  const bridgeY = height * (0.34 - Math.sin(t * Math.PI) * 0.22);
  pushParticle(stage, {
    kind: rng() < 0.26 ? 'magpie-feather' : 'four-star',
    x,
    y: bridgeY + randRange(rng, -36, 36),
    vx: randRange(rng, 32, 68),
    vy: randRange(rng, -12, 12),
    size: randRange(rng, 3.0, 6.8),
    alpha: 0.85,
    baseAlpha: 0.85,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: randRange(rng, -0.8, 0.8),
    flipPhase: 0,
    flipSpeed: 0,
    swayAmp: 8,
    swayFreq: 1.4,
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 3.8, 6.5),
    gravity: 0,
    drag: 0.08,
    color: pickItem(rng, pal),
    secondaryColor: '#e0e7ff',
    flicker: true,
  });
}

export const qixiShow: EasterEggShowPlugin = {
  id: 'qixi',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'glide-arc',
  accentHex: '#818cf8',
  propPool: [
    {
      artworkId: 'origami-magpie',
      legacyKind: 'heart',
      trajectory: 'glide-arc',
      minDurationMs: 6800,
      maxDurationMs: 8400,
      sizePx: 50,
    },
    {
      artworkId: 'star-wish-bottle',
      legacyKind: 'lantern',
      trajectory: 'float-sway',
      minDurationMs: 7200,
      maxDurationMs: 9000,
      sizePx: 48,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#6366f1', '#7c3aed', '#db2777', '#0284c7']
      : ['#a5b4fc', '#c4b5fd', '#f9a8d4', '#7dd3fc'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'four-star', color: p[0], secondaryColor: '#e0e7ff' },
      { kind: 'four-star', color: p[2], secondaryColor: '#e0e7ff' },
      { kind: 'four-star', color: p[3], secondaryColor: '#e0e7ff' },
      { kind: 'magpie-feather', color: '#e0e7ff', secondaryColor: p[0] },
      { kind: 'candle-bokeh', color: p[1], secondaryColor: p[3] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 28; i++) {
      spawnStarbridgeSpark(stage, ctx, true);
    }
    stage.emitTimers.star = 0.18;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.star = (stage.emitTimers.star ?? 0) - dt;
      if (stage.emitTimers.star <= 0) {
        spawnStarbridgeSpark(stage, ctx, false);
        stage.emitTimers.star = 0.2;
      }
    }
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;

    // 银河鹊桥双弧星轨（纯路径描边 + 双星节点，零新建渐变）
    const arcColor = scheme === 'light' ? '#6366f1' : '#a5b4fc';
    const altairX = width * 0.22;
    const altairY = height * 0.26;
    const vegaX = width * 0.78;
    const vegaY = height * 0.22;
    const ctrlX = width * 0.5;
    const ctrlY = height * 0.03;

    ctx.save();
    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.22 : 0.28);
    ctx.strokeStyle = arcColor;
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

    // 牛郎星（青蓝）与织女星（星粉）脉冲闪耀
    const pulse = 0.78 + 0.22 * Math.sin(stage.elapsedSec * 4.2);
    if (blitter) {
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
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    const pts: Array<readonly [number, number]> = [[x, y]];
    for (let i = 0; i < 4; i++) {
      const ang = (Math.PI * 2 * i) / 4 + randRange(rng, -0.35, 0.35);
      const dist = randRange(rng, 48, 96);
      pts.push([x + Math.cos(ang) * dist, y + Math.sin(ang) * dist]);
    }
    stage.beams.push({
      kind: 'constellation',
      x,
      y,
      age: 0,
      maxAge: 1.35,
      color: pal[0],
      secondaryColor: pal[2],
      points: pts,
    });
    for (let i = 0; i < 18; i++) {
      const ang = (Math.PI * 2 * i) / 18;
      const speed = randRange(rng, 65, 180);
      pushParticle(stage, {
        kind: i % 3 === 0 ? 'magpie-feather' : 'four-star',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed,
        size: randRange(rng, 4.5, 8.2),
        alpha: 0.92,
        baseAlpha: 0.92,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -2.2, 2.2),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 0.95, 1.55),
        gravity: 22,
        drag: 1.9,
        color: pickItem(rng, pal),
        secondaryColor: '#e0e7ff',
        flicker: true,
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 5. 端午节（dragon-boat）：斜向翠绿竹叶风拂 + 底部青碧水墨涟漪 + 粽子香囊      */
/* -------------------------------------------------------------------------- */

function spawnBambooSweep(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const colors =
    scheme === 'light' ? ['#059669', '#15803d', '#0d9488'] : ['#34d399', '#6ee7b7', '#5eead4'];
  pushParticle(stage, {
    kind: 'bamboo-sweep',
    x: initial ? randRange(rng, -20, width) : randRange(rng, -40, width * 0.65),
    y: initial ? randRange(rng, -20, height) : randRange(rng, -30, height * 0.35),
    vx: randRange(rng, 68, 128),
    vy: randRange(rng, 32, 62),
    size: randRange(rng, 10, 16),
    alpha: 0.84,
    baseAlpha: 0.84,
    rotation: randRange(rng, 0.2, 0.7),
    rotationSpeed: randRange(rng, -1.2, 1.2),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.4, 2.8),
    swayAmp: randRange(rng, 10, 22),
    swayFreq: randRange(rng, 0.9, 1.7),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 4.5, 7.5),
    gravity: 6,
    drag: 0.12,
    color: pickItem(rng, colors),
    secondaryColor: '#a7f3d0',
  });
}

export const dragonBoatShow: EasterEggShowPlugin = {
  id: 'dragon-boat',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'float-sway',
  accentHex: '#10b981',
  propPool: [
    {
      artworkId: 'emerald-zongzi',
      legacyKind: 'zongzi',
      trajectory: 'float-sway',
      minDurationMs: 6800,
      maxDurationMs: 8800,
      sizePx: 50,
    },
    {
      artworkId: 'fragrant-sachet',
      legacyKind: 'zongzi',
      trajectory: 'float-sway',
      minDurationMs: 7200,
      maxDurationMs: 9200,
      sizePx: 48,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#059669', '#15803d', '#0d9488', '#d97706']
      : ['#34d399', '#86efac', '#5eead4', '#fde68a'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'bamboo-sweep', color: p[0], secondaryColor: '#a7f3d0' },
      { kind: 'bamboo-sweep', color: p[2], secondaryColor: '#a7f3d0' },
      { kind: 'four-star', color: p[3], secondaryColor: p[0] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 20; i++) {
      spawnBambooSweep(stage, ctx, true);
    }
    stage.emitTimers.bamboo = 0.25;
    stage.emitTimers.ripple = 0.4;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.bamboo = (stage.emitTimers.bamboo ?? 0) - dt;
      if (stage.emitTimers.bamboo <= 0) {
        spawnBambooSweep(stage, ctx, false);
        stage.emitTimers.bamboo = 0.28;
      }
      stage.emitTimers.ripple = (stage.emitTimers.ripple ?? 0) - dt;
      if (stage.emitTimers.ripple <= 0 && stage.ripples.length < 4) {
        const pal = this.burstPalette(ctx.scheme);
        stage.ripples.push({
          x: randRange(ctx.rng, ctx.width * 0.14, ctx.width * 0.86),
          y: ctx.height - randRange(ctx.rng, 18, 54),
          radius: 10,
          maxRadius: randRange(ctx.rng, 72, 118),
          age: 0,
          maxAge: 1.9,
          color: pal[2],
          secondaryColor: pal[0],
          lineWidth: 1.6,
          rings: 2,
          style: 'jade-water',
        });
        stage.emitTimers.ripple = randRange(ctx.rng, 1.1, 1.7);
      }
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 10,
      maxRadius: 128,
      age: 0,
      maxAge: 1.25,
      color: pal[2],
      secondaryColor: pal[0],
      lineWidth: 2.2,
      rings: 3,
      style: 'jade-water',
    });
    for (let i = 0; i < 18; i++) {
      const ang = (Math.PI * 2 * i) / 18;
      const speed = randRange(rng, 75, 195);
      pushParticle(stage, {
        kind: 'bamboo-sweep',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 40,
        size: randRange(rng, 8, 13),
        alpha: 0.92,
        baseAlpha: 0.92,
        rotation: ang,
        rotationSpeed: randRange(rng, -2.5, 2.5),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 2.0, 4.0),
        swayAmp: 8,
        swayFreq: 1.8,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 1.0, 1.65),
        gravity: 95,
        drag: 1.8,
        color: pickItem(rng, pal),
        secondaryColor: '#a7f3d0',
      });
    }
  },
};
