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

/* -------------------------------------------------------------------------- */
/* 11. 情人节（valentines）：天鹅绒绯红玫瑰花瓣 + 暖金烛光散景 + 火漆留声情书    */
/* -------------------------------------------------------------------------- */

function spawnRosePetal(stage: TheaterStageState, ctx: TheaterStepContext, initial: boolean): void {
  const { width, height, scheme, rng } = ctx;
  const isBokeh = rng() < 0.3;
  const colors =
    scheme === 'light' ? ['#be123c', '#e11d48', '#db2777'] : ['#fb7185', '#f43f5e', '#fda4af'];
  pushParticle(stage, {
    kind: isBokeh ? 'candle-bokeh' : 'rose-petal',
    x: initial ? randRange(rng, 0, width) : randRange(rng, -24, width * 0.9),
    y: initial ? randRange(rng, 0, height) : isBokeh ? height + 14 : -18,
    vx: isBokeh ? randRange(rng, -8, 8) : randRange(rng, 18, 44),
    vy: isBokeh ? -randRange(rng, 16, 34) : randRange(rng, 22, 48),
    size: isBokeh ? randRange(rng, 5.5, 11.0) : randRange(rng, 7.2, 12.2),
    alpha: isBokeh ? 0.56 : 0.86,
    baseAlpha: isBokeh ? 0.56 : 0.86,
    rotation: randRange(rng, 0, Math.PI * 2),
    rotationSpeed: isBokeh ? 0 : randRange(rng, -1.4, 1.4),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: isBokeh ? 0 : randRange(rng, 1.6, 3.2),
    swayAmp: randRange(rng, 14, 30),
    swayFreq: randRange(rng, 0.75, 1.45),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 5.5, 9.0),
    gravity: 0,
    drag: 0.08,
    color: isBokeh ? '#fde68a' : pickItem(rng, colors),
    secondaryColor: isBokeh ? '#f59e0b' : '#fecdd3',
    flicker: isBokeh,
  });
}

export const valentinesShow: EasterEggShowPlugin = {
  id: 'valentines',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'float-sway',
  accentHex: '#e11d48',
  propPool: [
    {
      artworkId: 'wax-love-letter',
      legacyKind: 'heart',
      trajectory: 'float-sway',
      minDurationMs: 7000,
      maxDurationMs: 9000,
      sizePx: 50,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#be123c', '#e11d48', '#db2777', '#d97706']
      : ['#fb7185', '#f43f5e', '#fda4af', '#fde68a'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'rose-petal', color: p[0], secondaryColor: '#fecdd3' },
      { kind: 'rose-petal', color: p[1], secondaryColor: '#fecdd3' },
      { kind: 'candle-bokeh', color: '#fde68a', secondaryColor: '#f59e0b' },
      { kind: 'four-star', color: p[2], secondaryColor: '#fecdd3' },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 24; i++) {
      spawnRosePetal(stage, ctx, true);
    }
    stage.emitTimers.rose = 0.22;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.rose = (stage.emitTimers.rose ?? 0) - dt;
      if (stage.emitTimers.rose <= 0) {
        spawnRosePetal(stage, ctx, false);
        stage.emitTimers.rose = 0.24;
      }
    }
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 10,
      maxRadius: 110,
      age: 0,
      maxAge: 1.1,
      color: pal[1],
      secondaryColor: pal[3],
      lineWidth: 1.8,
      rings: 2,
      style: 'moonlight',
    });
    for (let i = 0; i < 22; i++) {
      const ang = (Math.PI * 2 * i) / 22;
      const speed = randRange(rng, 75, 200);
      pushParticle(stage, {
        kind: i % 4 === 0 ? 'candle-bokeh' : 'rose-petal',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 45,
        size: randRange(rng, 6.5, 11.2),
        alpha: 0.94,
        baseAlpha: 0.94,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -3.2, 3.2),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 2.2, 4.4),
        swayAmp: 10,
        swayFreq: 1.8,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 1.1, 1.75),
        gravity: 75,
        drag: 1.7,
        color: i % 4 === 0 ? '#fde68a' : pickItem(rng, pal),
        secondaryColor: '#fecdd3',
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 12. 520 告白日（520-day）：粉青声波心跳脉冲线 + 同心声波环 + 虹彩玻璃心棱镜   */
/* -------------------------------------------------------------------------- */

function spawnPrismShard(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const pal =
    scheme === 'light'
      ? ['#ec4899', '#0284c7', '#a855f7', '#06b6d4']
      : ['#f472b6', '#38bdf8', '#e879f9', '#67e8f9'];
  pushParticle(stage, {
    kind: 'heart-prism-shard',
    x: randRange(rng, 24, width - 24),
    y: initial ? randRange(rng, 20, height) : height + 16,
    vx: randRange(rng, -12, 12),
    vy: -randRange(rng, 38, 72),
    size: randRange(rng, 6.0, 10.5),
    alpha: 0.84,
    baseAlpha: 0.84,
    rotation: randRange(rng, -0.35, 0.35),
    rotationSpeed: randRange(rng, -0.7, 0.7),
    flipPhase: randRange(rng, 0, Math.PI * 2),
    flipSpeed: randRange(rng, 1.5, 3.0),
    swayAmp: randRange(rng, 12, 24),
    swayFreq: randRange(rng, 0.9, 1.7),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 5.5, 8.5),
    gravity: -6,
    drag: 0.1,
    color: pickItem(rng, pal),
    secondaryColor: '#67e8f9',
    flicker: true,
  });
}

export const day520Show: EasterEggShowPlugin = {
  id: '520-day',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'rise-up',
  accentHex: '#ec4899',
  propPool: [
    {
      artworkId: 'glass-heart-prism',
      legacyKind: 'heart',
      trajectory: 'rise-up',
      minDurationMs: 7000,
      maxDurationMs: 8800,
      sizePx: 50,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#ec4899', '#0284c7', '#a855f7', '#06b6d4']
      : ['#f472b6', '#38bdf8', '#e879f9', '#67e8f9'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'heart-prism-shard', color: p[0], secondaryColor: p[3] },
      { kind: 'heart-prism-shard', color: p[1], secondaryColor: p[0] },
      { kind: 'neon-spark', color: p[0], secondaryColor: p[1] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 18; i++) {
      spawnPrismShard(stage, ctx, true);
    }
    stage.emitTimers.shard = 0.25;
    stage.emitTimers.beat = 0.2;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.shard = (stage.emitTimers.shard ?? 0) - dt;
      if (stage.emitTimers.shard <= 0) {
        spawnPrismShard(stage, ctx, false);
        stage.emitTimers.shard = 0.28;
      }
      stage.emitTimers.beat = (stage.emitTimers.beat ?? 0) - dt;
      if (stage.emitTimers.beat <= 0 && stage.ripples.length < 4) {
        const pal = this.burstPalette(ctx.scheme);
        stage.ripples.push({
          x: ctx.width * 0.5,
          y: ctx.height * 0.24,
          radius: 14,
          maxRadius: Math.min(ctx.width, ctx.height) * 0.26,
          age: 0,
          maxAge: 1.65,
          color: pal[0],
          secondaryColor: pal[1],
          lineWidth: 2.0,
          rings: 2,
          style: 'heartbeat',
        });
        stage.emitTimers.beat = 1.6;
      }
    }
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    // 粉青声波心跳波形扫描线（零渐变分配）
    const baseY = height * 0.24;
    const sweepX = ((stage.elapsedSec * 0.42) % 1) * width;
    const samples = 72;

    ctx.save();
    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.36 : 0.52);
    ctx.strokeStyle = scheme === 'light' ? '#ec4899' : '#f472b6';
    ctx.lineWidth = 1.8;
    ctx.beginPath();
    for (let i = 0; i <= samples; i++) {
      const x = (width * i) / samples;
      const dist = Math.abs(x - sweepX);
      const env = Math.exp(-(dist * dist) / (2 * 52 * 52));
      const beatWave =
        Math.sin((x - sweepX) * 0.14) * 26 * env + Math.sin(x * 0.025 + stage.elapsedSec * 3) * 3;
      const y = baseY - beatWave;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();

    ctx.globalAlpha = alpha * (scheme === 'light' ? 0.24 : 0.36);
    ctx.strokeStyle = scheme === 'light' ? '#0284c7' : '#38bdf8';
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    for (let i = 0; i <= samples; i++) {
      const x = (width * i) / samples;
      const dist = Math.abs(x - sweepX);
      const env = Math.exp(-(dist * dist) / (2 * 64 * 64));
      const y = baseY + Math.cos((x - sweepX) * 0.11) * 18 * env;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
    ctx.restore();
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 10,
      maxRadius: 138,
      age: 0,
      maxAge: 1.2,
      color: pal[0],
      secondaryColor: pal[1],
      lineWidth: 2.2,
      rings: 3,
      style: 'heartbeat',
    });
    for (let i = 0; i < 18; i++) {
      const ang = (Math.PI * 2 * i) / 18;
      const speed = randRange(rng, 85, 210);
      pushParticle(stage, {
        kind: 'heart-prism-shard',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 35,
        size: randRange(rng, 5.5, 9.5),
        alpha: 0.94,
        baseAlpha: 0.94,
        rotation: ang,
        rotationSpeed: randRange(rng, -3, 3),
        flipPhase: randRange(rng, 0, Math.PI * 2),
        flipSpeed: randRange(rng, 3, 6),
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 0.95, 1.5),
        gravity: 60,
        drag: 1.9,
        color: pickItem(rng, pal),
        secondaryColor: pal[3],
        flicker: true,
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 13. 愚人节（april-fools）：全息 RGB 色散 0.00 dB 校准棱镜 + 轻抖归平声学魔方  */
/* -------------------------------------------------------------------------- */

export const aprilFoolsShow: EasterEggShowPlugin = {
  id: 'april-fools',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'zigzag-dart',
  accentHex: '#0ea5e9',
  propPool: [
    {
      artworkId: 'flat-calibration-cube',
      legacyKind: 'bubble',
      trajectory: 'zigzag-dart',
      minDurationMs: 6800,
      maxDurationMs: 8800,
      sizePx: 50,
      wobbleSnapOnClick: true,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#0ea5e9', '#ec4899', '#8b5cf6', '#10b981', '#f59e0b']
      : ['#38bdf8', '#f472b6', '#c084fc', '#34d399', '#fde047'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'neon-spark', color: p[0], secondaryColor: p[1] },
      { kind: 'neon-spark', color: p[1], secondaryColor: p[2] },
      { kind: 'confetti-ribbon', color: p[0], secondaryColor: p[3] },
      { kind: 'four-star', color: p[0], secondaryColor: p[4] },
    ];
  },
  initStage(stage, ctx) {
    const pal = this.burstPalette(ctx.scheme);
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
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.glint = (stage.emitTimers.glint ?? 0) - dt;
      if (stage.emitTimers.glint <= 0) {
        const pal = this.burstPalette(ctx.scheme);
        pushParticle(stage, {
          kind: 'neon-spark',
          x: randRange(ctx.rng, 32, ctx.width - 32),
          y: randRange(ctx.rng, ctx.height * 0.14, ctx.height * 0.34),
          vx: randRange(ctx.rng, -24, 24),
          vy: randRange(ctx.rng, -14, 14),
          size: randRange(ctx.rng, 3.2, 6.2),
          alpha: 0.78,
          baseAlpha: 0.78,
          rotation: randRange(ctx.rng, 0, Math.PI),
          rotationSpeed: randRange(ctx.rng, -2, 2),
          flipPhase: 0,
          flipSpeed: 0,
          swayAmp: 0,
          swayFreq: 0,
          phase: 0,
          age: 0,
          maxAge: 1.8,
          gravity: 0,
          drag: 0.6,
          color: pickItem(ctx.rng, pal),
          secondaryColor: pal[0],
          flicker: true,
        });
        stage.emitTimers.glint = 0.28;
      }
    }
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    // 全息 RGB 色散 0.00 dB 平直校准棱镜标尺（纯几何描边，零渐变/零 fillText）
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

      // 中央菱形校准棱镜
      const cx = width * 0.5 + dx;
      const r = 18;
      ctx.beginPath();
      ctx.moveTo(cx, cy + dy - r);
      ctx.lineTo(cx + r * 1.4, cy + dy);
      ctx.lineTo(cx, cy + dy + r);
      ctx.lineTo(cx - r * 1.4, cy + dy);
      ctx.closePath();
      ctx.stroke();
    }
    ctx.restore();
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    // 点击魔方后归平并击发全宽 0.00 dB 青色激光基准线
    stage.beams.push({
      kind: 'flat-0db',
      x,
      y,
      age: 0,
      maxAge: 1.25,
      color: pal[0],
      secondaryColor: pal[1],
    });
    for (let i = 0; i < 20; i++) {
      const ang = (Math.PI * 2 * i) / 20;
      const speed = randRange(rng, 100, 240);
      pushParticle(stage, {
        kind: i % 2 === 0 ? 'neon-spark' : 'confetti-ribbon',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed * 0.45,
        size: randRange(rng, 4.5, 8.2),
        alpha: 0.95,
        baseAlpha: 0.95,
        rotation: randRange(rng, 0, Math.PI * 2),
        rotationSpeed: randRange(rng, -4, 4),
        flipPhase: 0,
        flipSpeed: 4,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 0.85, 1.35),
        gravity: 50,
        drag: 2.1,
        color: pickItem(rng, pal),
        secondaryColor: pal[0],
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 14. 劳动节（labor-day）：午后暖金丁达尔光束 + 慵懒微尘 + 旋转黑胶唱片 + 音符  */
/* -------------------------------------------------------------------------- */

function spawnSunlitMote(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const isNote = rng() < 0.34;
  const color = isNote
    ? scheme === 'light'
      ? '#d97706'
      : '#fde68a'
    : scheme === 'light'
      ? '#f59e0b'
      : '#fef3c7';
  pushParticle(stage, {
    kind: isNote ? 'vinyl-note' : 'candle-bokeh',
    x: initial ? randRange(rng, 0, width) : randRange(rng, width * 0.05, width * 0.78),
    y: initial ? randRange(rng, 0, height) : isNote ? height + 12 : randRange(rng, 0, height * 0.4),
    vx: randRange(rng, 6, 18),
    vy: isNote ? -randRange(rng, 22, 42) : randRange(rng, 4, 14),
    size: isNote ? randRange(rng, 8.5, 12.0) : randRange(rng, 2.8, 6.4),
    alpha: isNote ? 0.82 : 0.64,
    baseAlpha: isNote ? 0.82 : 0.64,
    rotation: randRange(rng, -0.2, 0.2),
    rotationSpeed: randRange(rng, -0.25, 0.25),
    flipPhase: 0,
    flipSpeed: 0,
    swayAmp: randRange(rng, 10, 22),
    swayFreq: randRange(rng, 0.65, 1.3),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 5.5, 9.5),
    gravity: 0,
    drag: 0.06,
    color,
    secondaryColor: '#f59e0b',
    flicker: !isNote,
  });
}

export const laborDayShow: EasterEggShowPlugin = {
  id: 'labor-day',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'orbit-spin',
  accentHex: '#d97706',
  propPool: [
    {
      artworkId: 'vintage-vinyl-disc',
      legacyKind: 'firework-tag',
      trajectory: 'orbit-spin',
      minDurationMs: 7400,
      maxDurationMs: 9200,
      sizePx: 52,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#d97706', '#059669', '#b45309', '#0284c7']
      : ['#fde68a', '#34d399', '#fbbf24', '#7dd3fc'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'sunbeam-ray', color: '#fde68a', secondaryColor: '#f59e0b' },
      { kind: 'vinyl-note', color: p[0], secondaryColor: p[2] },
      { kind: 'candle-bokeh', color: '#fef3c7', secondaryColor: '#f59e0b' },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 22; i++) {
      spawnSunlitMote(stage, ctx, true);
    }
    stage.emitTimers.mote = 0.25;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.mote = (stage.emitTimers.mote ?? 0) - dt;
      if (stage.emitTimers.mote <= 0) {
        spawnSunlitMote(stage, ctx, false);
        stage.emitTimers.mote = 0.28;
      }
    }
  },
  renderBackdrop(ctx, stage, blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01 || !blitter) return;
    // 左上角斜向午后丁达尔暖光束（预烘焙贴图，零逐帧渐变）
    const pulse = 0.82 + 0.18 * Math.sin(stage.elapsedSec * 0.9);
    const beamAlpha = alpha * pulse * (scheme === 'light' ? 0.28 : 0.34);
    blitter.blitTheaterSprite(
      ctx,
      'sunbeam-ray',
      width * 0.16,
      height * 0.22,
      160,
      beamAlpha,
      '#fde68a',
      '#f59e0b',
      {
        rotation: 0.42,
      },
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
      {
        rotation: 0.46,
      },
    );
  },
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.beams.push({
      kind: 'melody-arc',
      x,
      y,
      age: 0,
      maxAge: 1.25,
      color: pal[0],
      secondaryColor: pal[2],
    });
    stage.ripples.push({
      x,
      y,
      radius: 12,
      maxRadius: 112,
      age: 0,
      maxAge: 1.1,
      color: pal[0],
      secondaryColor: pal[2],
      lineWidth: 1.8,
      rings: 2,
      style: 'moonlight',
    });
    for (let i = 0; i < 16; i++) {
      const ang = -Math.PI * 0.85 + (Math.PI * 0.7 * i) / 15;
      const speed = randRange(rng, 80, 195);
      pushParticle(stage, {
        kind: i % 2 === 0 ? 'vinyl-note' : 'candle-bokeh',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed,
        size: i % 2 === 0 ? randRange(rng, 9, 13) : randRange(rng, 4.5, 7.5),
        alpha: 0.94,
        baseAlpha: 0.94,
        rotation: randRange(rng, -0.25, 0.25),
        rotationSpeed: randRange(rng, -0.8, 0.8),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 10,
        swayFreq: 1.5,
        phase: 0,
        age: 0,
        maxAge: randRange(rng, 1.05, 1.65),
        gravity: 30,
        drag: 1.4,
        color: pickItem(rng, pal),
        secondaryColor: '#f59e0b',
      });
    }
  },
};

/* -------------------------------------------------------------------------- */
/* 15. 儿童节（childrens-day）：薄膜虹彩肥皂泡上升摇曳 + 环绕纸飞机虚线航迹      */
/* -------------------------------------------------------------------------- */

function spawnChildrensBubbleOrPlane(
  stage: TheaterStageState,
  ctx: TheaterStepContext,
  initial: boolean,
): void {
  const { width, height, scheme, rng } = ctx;
  const pal =
    scheme === 'light'
      ? ['#0284c7', '#ec4899', '#f59e0b', '#10b981', '#8b5cf6']
      : ['#7dd3fc', '#f9a8d4', '#fde047', '#6ee7b7', '#c4b5fd'];
  const isPlane = rng() < 0.26;
  pushParticle(stage, {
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
    baseAlpha: 0.86,
    rotation: isPlane ? -0.18 : 0,
    rotationSpeed: 0,
    flipPhase: 0,
    flipSpeed: 0,
    swayAmp: isPlane ? 16 : randRange(rng, 16, 30),
    swayFreq: isPlane ? 1.5 : randRange(rng, 1.1, 2.0),
    phase: randRange(rng, 0, Math.PI * 2),
    age: 0,
    maxAge: randRange(rng, 5.5, 8.8),
    gravity: isPlane ? 0 : -6,
    drag: 0.08,
    color: pickItem(rng, pal),
    secondaryColor: '#f9a8d4',
  });
}

export const childrensDayShow: EasterEggShowPlugin = {
  id: 'childrens-day',
  category: 'festival',
  durationSec: 12.5,
  openingEndSec: 1.8,
  climaxEndSec: 10.0,
  defaultTrajectory: 'rise-up',
  accentHex: '#38bdf8',
  propPool: [
    {
      artworkId: 'rainbow-soap-bubble',
      legacyKind: 'bubble',
      trajectory: 'rise-up',
      minDurationMs: 6800,
      maxDurationMs: 8800,
      sizePx: 50,
    },
    {
      artworkId: 'origami-airplane',
      legacyKind: 'candy',
      trajectory: 'glide-arc',
      minDurationMs: 6600,
      maxDurationMs: 8400,
      sizePx: 50,
    },
  ],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#0284c7', '#ec4899', '#f59e0b', '#10b981', '#8b5cf6']
      : ['#7dd3fc', '#f9a8d4', '#fde047', '#6ee7b7', '#c4b5fd'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'rainbow-bubble', color: p[0], secondaryColor: p[1] },
      { kind: 'rainbow-bubble', color: p[2], secondaryColor: p[4] },
      { kind: 'tiny-plane', color: p[0], secondaryColor: '#ffffff' },
      { kind: 'four-star', color: p[2], secondaryColor: p[1] },
      { kind: 'neon-spark', color: p[1], secondaryColor: p[0] },
    ];
  },
  initStage(stage, ctx) {
    for (let i = 0; i < 22; i++) {
      spawnChildrensBubbleOrPlane(stage, ctx, true);
    }
    stage.emitTimers.play = 0.22;
  },
  stepStage(stage, ctx, dt) {
    if (stage.act === 'opening' || stage.act === 'climax') {
      stage.emitTimers.play = (stage.emitTimers.play ?? 0) - dt;
      if (stage.emitTimers.play <= 0) {
        spawnChildrensBubbleOrPlane(stage, ctx, false);
        stage.emitTimers.play = 0.24;
      }
    }
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    // 纸飞机虚线环绕航迹（纯虚线描边，零渐变）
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
  spawnPropClickBurst(stage, x, y, scheme, rng) {
    const pal = this.burstPalette(scheme);
    stage.ripples.push({
      x,
      y,
      radius: 10,
      maxRadius: 96,
      age: 0,
      maxAge: 0.72,
      color: pal[0],
      secondaryColor: pal[1],
      lineWidth: 1.8,
      rings: 2,
      style: 'sonic',
    });
    for (let i = 0; i < 22; i++) {
      const ang = (Math.PI * 2 * i) / 22;
      const speed = randRange(rng, 85, 225);
      pushParticle(stage, {
        kind: i % 2 === 0 ? 'four-star' : 'neon-spark',
        x,
        y,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed - 40,
        size: randRange(rng, 4.0, 8.2),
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
        maxAge: randRange(rng, 0.8, 1.35),
        gravity: 130,
        drag: 2.0,
        color: pickItem(rng, pal),
        secondaryColor: '#ffffff',
      });
    }
  },
};
