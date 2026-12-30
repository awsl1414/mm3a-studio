import { pickItem, randRange } from '../../ambient/types';
import type { EasterEggShowPlugin, TheaterParticle, TheaterStageState } from '../types';

function pushParticle(stage: TheaterStageState, p: TheaterParticle): void {
  if (stage.particles.length < 220) {
    stage.particles.push(p);
  }
}

/* -------------------------------------------------------------------------- */
/* 非节日互动彩蛋 1：Konami VDSF 星月超频（2.2s）                               */
/* 全宽品红/青色全息频谱扫频 + 激光扫描线 + 星光冲击波                          */
/* -------------------------------------------------------------------------- */

export const overdriveShow: EasterEggShowPlugin = {
  id: 'overdrive',
  category: 'interactive',
  durationSec: 2.2,
  openingEndSec: 0.45,
  climaxEndSec: 1.65,
  defaultTrajectory: 'fall-drift',
  accentHex: '#e879f9',
  propPool: [],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#0284c7', '#7c3aed', '#db2777', '#d97706', '#06b6d4']
      : ['#38bdf8', '#c084fc', '#f472b6', '#fde047', '#22d3ee'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'neon-spark', color: p[0], secondaryColor: p[2] },
      { kind: 'neon-spark', color: p[2], secondaryColor: p[4] },
      { kind: 'four-star', color: p[3], secondaryColor: p[0] },
    ];
  },
  initStage(stage, ctx) {
    const pal = this.burstPalette(ctx.scheme);
    stage.beams.push({
      kind: 'overdrive-sweep',
      x: ctx.width * 0.5,
      y: ctx.height * 0.5,
      age: 0,
      maxAge: 1.85,
      color: pal[2],
      secondaryColor: pal[4],
    });
    stage.ripples.push({
      x: ctx.width * 0.5,
      y: ctx.height * 0.45,
      radius: 20,
      maxRadius: Math.max(ctx.width, ctx.height) * 0.52,
      age: 0,
      maxAge: 1.5,
      color: pal[4],
      secondaryColor: pal[2],
      lineWidth: 2.6,
      rings: 3,
      style: 'telemetry',
    });
    for (let i = 0; i < 34; i++) {
      const ang = (Math.PI * 2 * i) / 34;
      const speed = randRange(ctx.rng, 160, 420);
      pushParticle(stage, {
        kind: i % 3 === 0 ? 'four-star' : 'neon-spark',
        x: ctx.width * 0.5,
        y: ctx.height * 0.45,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed,
        size: randRange(ctx.rng, 4.5, 9.0),
        alpha: 0.96,
        baseAlpha: 0.96,
        rotation: ang,
        rotationSpeed: randRange(ctx.rng, -4, 4),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(ctx.rng, 1.1, 1.9),
        gravity: 40,
        drag: 1.6,
        color: pickItem(ctx.rng, pal),
        secondaryColor: pal[4],
        flicker: true,
      });
    }
  },
  stepStage() {
    // 粒子、波纹与激光扫描由导演器统一推进
  },
  renderBackdrop(ctx, stage, _blitter, width, height, scheme) {
    const alpha = stage.intensityAlpha;
    if (alpha <= 0.01) return;
    // 全宽全息频谱柱扫频（纯矩形填充，零逐帧渐变）
    const bars = 36;
    const barW = Math.max(6, (width - 48) / bars - 4);
    const sweepProgress = Math.min(1, stage.elapsedSec / 1.6);
    const magenta = scheme === 'light' ? '#db2777' : '#f472b6';
    const cyan = scheme === 'light' ? '#0284c7' : '#22d3ee';

    ctx.save();
    for (let i = 0; i < bars; i++) {
      const norm = i / (bars - 1);
      const dist = Math.abs(norm - sweepProgress);
      const peak = Math.exp(-(dist * dist) / 0.018);
      const harmonic = 0.25 + 0.75 * Math.abs(Math.sin(i * 0.55 + stage.elapsedSec * 9.5));
      const h = (16 + peak * 116) * harmonic * alpha;
      const x = 24 + i * (barW + 4);
      ctx.globalAlpha = alpha * (0.28 + peak * 0.44);
      ctx.fillStyle = i % 2 === 0 ? cyan : magenta;
      ctx.fillRect(x, height - h - 10, barW, h);
    }
    ctx.restore();
  },
  spawnPropClickBurst() {
    // Overdrive 为纯全屏声光冲击演出，无掉落道具
  },
};

/* -------------------------------------------------------------------------- */
/* 非节日互动彩蛋 2：品牌徽章五连点声波涟漪（3.5s）                              */
/* 同心精密声学波纹扩散 + 银青谐波星粒                                         */
/* -------------------------------------------------------------------------- */

export const badgeRippleShow: EasterEggShowPlugin = {
  id: 'badge-ripple',
  category: 'interactive',
  durationSec: 3.5,
  openingEndSec: 0.55,
  climaxEndSec: 2.6,
  defaultTrajectory: 'rise-up',
  accentHex: '#38bdf8',
  propPool: [],
  burstPalette: (scheme) =>
    scheme === 'light'
      ? ['#0284c7', '#0891b2', '#6366f1', '#d97706']
      : ['#38bdf8', '#67e8f9', '#a5b4fc', '#fde68a'],
  getAtlasSeedSprites(scheme) {
    const p = this.burstPalette(scheme);
    return [
      { kind: 'four-star', color: p[0], secondaryColor: p[1] },
      { kind: 'neon-spark', color: p[1], secondaryColor: p[2] },
    ];
  },
  initStage(stage, ctx) {
    const pal = this.burstPalette(ctx.scheme);
    const originX = Math.min(180, ctx.width * 0.16);
    const originY = Math.min(92, ctx.height * 0.12);
    stage.ripples.push({
      x: originX,
      y: originY,
      radius: 12,
      maxRadius: Math.min(ctx.width, ctx.height) * 0.42,
      age: 0,
      maxAge: 2.6,
      color: pal[0],
      secondaryColor: pal[1],
      lineWidth: 2.0,
      rings: 4,
      style: 'sonic',
    });
    for (let i = 0; i < 16; i++) {
      const ang = (Math.PI * 2 * i) / 16;
      const speed = randRange(ctx.rng, 65, 175);
      pushParticle(stage, {
        kind: i % 2 === 0 ? 'four-star' : 'neon-spark',
        x: originX,
        y: originY,
        vx: Math.cos(ang) * speed,
        vy: Math.sin(ang) * speed,
        size: randRange(ctx.rng, 3.8, 7.2),
        alpha: 0.9,
        baseAlpha: 0.9,
        rotation: randRange(ctx.rng, 0, Math.PI),
        rotationSpeed: randRange(ctx.rng, -2.0, 2.0),
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: randRange(ctx.rng, 1.4, 2.4),
        gravity: 12,
        drag: 1.5,
        color: pickItem(ctx.rng, pal),
        secondaryColor: pal[1],
        flicker: true,
      });
    }
  },
  stepStage() {
    // 由导演器统一推进波纹与粒子衰减
  },
  spawnPropClickBurst() {
    // 徽章连点演出无额外掉落道具
  },
};
