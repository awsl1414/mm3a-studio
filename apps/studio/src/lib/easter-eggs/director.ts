import { clampNumber, type RandomSource, randRange } from '../ambient/types';
import type { ThemeBaseScheme } from '../types';
import { type EasterEggShowRegistry, easterEggShowRegistry } from './show-registry';
import {
  createEmptyTheaterStage,
  type EasterEggShowPlugin,
  type FireworkShell,
  type ShowAct,
  type ShowId,
  type TheaterLaserBeam,
  type TheaterParticle,
  type TheaterRipple,
  type TheaterSpriteBlitter,
  type TheaterStageState,
  type TheaterStepContext,
} from './types';

function resolveAct(stage: TheaterStageState): ShowAct {
  if (!stage.showId || stage.durationSec <= 0) return 'idle';
  if (stage.elapsedSec >= stage.durationSec) return 'idle';
  if (stage.elapsedSec < stage.openingEndSec) return 'opening';
  if (stage.elapsedSec < stage.climaxEndSec) return 'climax';
  return 'finale';
}

function resolveIntensityAlpha(stage: TheaterStageState): number {
  if (!stage.showId || stage.durationSec <= 0 || stage.elapsedSec >= stage.durationSec) {
    return 0;
  }
  const openSpan = Math.max(0.25, stage.openingEndSec * 0.65);
  if (stage.elapsedSec < openSpan) {
    const t = stage.elapsedSec / openSpan;
    return t * t * (3 - 2 * t);
  }
  if (stage.elapsedSec > stage.climaxEndSec) {
    const finaleSpan = Math.max(0.25, stage.durationSec - stage.climaxEndSec);
    const remain = clampNumber((stage.durationSec - stage.elapsedSec) / finaleSpan, 0, 1);
    return remain * remain * (3 - 2 * remain);
  }
  return 1;
}

function detonateFireworkShell(
  stage: TheaterStageState,
  shell: FireworkShell,
  rng: RandomSource,
): void {
  const count = shell.style === 'dual-crackling' ? 28 : 26;
  for (let i = 0; i < count; i++) {
    if (stage.particles.length >= 220) break;
    const ang = (Math.PI * 2 * i) / count + randRange(rng, -0.09, 0.09);
    const speed =
      shell.style === 'chrysanthemum-willow' ? randRange(rng, 95, 220) : randRange(rng, 115, 250);
    const isWillowOuter = shell.style === 'chrysanthemum-willow' && i % 2 === 1;
    stage.particles.push({
      kind: isWillowOuter ? 'willow-ember' : 'firework-spark',
      x: shell.x,
      y: shell.y,
      vx: Math.cos(ang) * speed,
      vy: Math.sin(ang) * speed,
      size: isWillowOuter ? randRange(rng, 4.2, 7.0) : randRange(rng, 4.8, 8.2),
      alpha: 0.98,
      baseAlpha: 0.98,
      rotation: ang,
      rotationSpeed: randRange(rng, -2.5, 2.5),
      flipPhase: 0,
      flipSpeed: 0,
      swayAmp: 0,
      swayFreq: 0,
      phase: randRange(rng, 0, Math.PI * 2),
      age: 0,
      maxAge: isWillowOuter ? randRange(rng, 1.4, 2.1) : randRange(rng, 0.95, 1.45),
      gravity: isWillowOuter ? 168 : 115,
      drag: isWillowOuter ? 1.45 : 1.9,
      color: i % 3 === 0 ? shell.secondaryColor : shell.color,
      secondaryColor: shell.secondaryColor,
      flicker: true,
      cracklingSubBurst: shell.style === 'dual-crackling' && i % 5 === 0,
    });
  }
}

function stepTheaterShells(stage: TheaterStageState, dt: number, rng: RandomSource): void {
  for (let i = stage.shells.length - 1; i >= 0; i--) {
    const shell = stage.shells[i];
    shell.vy += 260 * dt;
    shell.x += shell.vx * dt;
    shell.y += shell.vy * dt;
    shell.trailAccumSec += dt;

    if (shell.trailAccumSec >= 0.032 && stage.particles.length < 220) {
      shell.trailAccumSec = 0;
      stage.particles.push({
        kind: 'willow-ember',
        x: shell.x + randRange(rng, -2, 2),
        y: shell.y + 4,
        vx: randRange(rng, -16, 16),
        vy: randRange(rng, 20, 55),
        size: randRange(rng, 2.8, 4.6),
        alpha: 0.85,
        baseAlpha: 0.85,
        rotation: 0,
        rotationSpeed: 0,
        flipPhase: 0,
        flipSpeed: 0,
        swayAmp: 0,
        swayFreq: 0,
        phase: 0,
        age: 0,
        maxAge: 0.38,
        gravity: 90,
        drag: 2.2,
        color: shell.secondaryColor,
        secondaryColor: shell.color,
      });
    }

    if (shell.y <= shell.targetY || shell.vy >= -35) {
      detonateFireworkShell(stage, shell, rng);
      stage.shells.splice(i, 1);
    }
  }
}

function stepTheaterParticles(stage: TheaterStageState, dt: number, rng: RandomSource): void {
  const subBursts: TheaterParticle[] = [];

  for (let i = stage.particles.length - 1; i >= 0; i--) {
    const p = stage.particles[i];
    p.age += dt;
    if (p.age >= p.maxAge) {
      if (p.cracklingSubBurst && subBursts.length < 24) {
        for (let k = 0; k < 5; k++) {
          const ang = (Math.PI * 2 * k) / 5 + randRange(rng, -0.2, 0.2);
          const spd = randRange(rng, 45, 95);
          subBursts.push({
            kind: 'four-star',
            x: p.x,
            y: p.y,
            vx: Math.cos(ang) * spd,
            vy: Math.sin(ang) * spd,
            size: randRange(rng, 3.0, 5.2),
            alpha: 0.95,
            baseAlpha: 0.95,
            rotation: ang,
            rotationSpeed: randRange(rng, -3, 3),
            flipPhase: 0,
            flipSpeed: 0,
            swayAmp: 0,
            swayFreq: 0,
            phase: 0,
            age: 0,
            maxAge: 0.45,
            gravity: 110,
            drag: 2.4,
            color: p.secondaryColor,
            secondaryColor: '#fef9c3',
            flicker: true,
          });
        }
      }
      stage.particles.splice(i, 1);
      continue;
    }

    if (p.drag > 0) {
      const damping = Math.exp(-p.drag * dt);
      p.vx *= damping;
      p.vy *= damping;
    }
    p.vy += p.gravity * dt;
    p.phase += p.swayFreq * dt;
    p.rotation += p.rotationSpeed * dt;
    if (p.flipSpeed !== 0) {
      p.flipPhase += p.flipSpeed * dt;
    }

    const swayVx = p.swayAmp !== 0 ? Math.cos(p.phase) * p.swayAmp : 0;
    p.x += (p.vx + swayVx) * dt;
    p.y += p.vy * dt;

    const lifeRatio = clampNumber(p.age / p.maxAge, 0, 1);
    const fadeIn = lifeRatio < 0.1 ? lifeRatio / 0.1 : 1;
    const fadeOut = lifeRatio > 0.72 ? (1 - lifeRatio) / 0.28 : 1;
    const flickerMul = p.flicker ? 0.68 + 0.32 * Math.sin(p.age * 11 + p.phase) : 1;
    p.alpha = clampNumber(
      p.baseAlpha * fadeIn * fadeOut * flickerMul * stage.intensityAlpha,
      0,
      0.98,
    );
  }

  for (const sb of subBursts) {
    if (stage.particles.length < 220) {
      stage.particles.push(sb);
    }
  }
}

function stepTheaterRipples(stage: TheaterStageState, dt: number): void {
  for (let i = stage.ripples.length - 1; i >= 0; i--) {
    const r = stage.ripples[i];
    r.age += dt;
    if (r.age >= r.maxAge) {
      stage.ripples.splice(i, 1);
      continue;
    }
    const progress = clampNumber(r.age / r.maxAge, 0, 1);
    const eased = 1 - (1 - progress) * (1 - progress);
    r.radius = 8 + (r.maxRadius - 8) * eased;
  }
}

function stepTheaterBeams(stage: TheaterStageState, dt: number): void {
  for (let i = stage.beams.length - 1; i >= 0; i--) {
    const b = stage.beams[i];
    b.age += dt;
    if (b.age >= b.maxAge) {
      stage.beams.splice(i, 1);
    }
  }
}

function renderTheaterRipples(
  ctx: CanvasRenderingContext2D,
  ripples: readonly TheaterRipple[],
  stageAlpha: number,
): void {
  for (const r of ripples) {
    const progress = clampNumber(r.age / r.maxAge, 0, 1);
    const alpha = (1 - progress) * (1 - progress * 0.25) * stageAlpha * 0.82;
    if (alpha <= 0.01) continue;

    ctx.save();
    for (let k = 0; k < r.rings; k++) {
      const ringRadius = r.radius - k * 16;
      if (ringRadius <= 2) continue;
      ctx.globalAlpha = alpha * (1 - k * 0.24);
      ctx.strokeStyle = k % 2 === 0 ? r.color : r.secondaryColor;
      ctx.lineWidth = Math.max(0.9, r.lineWidth - k * 0.35);
      if (r.style === 'jade-water' || r.style === 'telemetry') {
        ctx.setLineDash(k % 2 === 1 ? [6, 5] : []);
      } else {
        ctx.setLineDash([]);
      }
      ctx.beginPath();
      if (r.style === 'jade-water') {
        ctx.ellipse(r.x, r.y, ringRadius, ringRadius * 0.44, 0, 0, Math.PI * 2);
      } else {
        ctx.arc(r.x, r.y, ringRadius, 0, Math.PI * 2);
      }
      ctx.stroke();
    }
    ctx.setLineDash([]);
    ctx.restore();
  }
}

function renderTheaterBeams(
  ctx: CanvasRenderingContext2D,
  beams: readonly TheaterLaserBeam[],
  width: number,
  height: number,
  stageAlpha: number,
): void {
  for (const b of beams) {
    const progress = clampNumber(b.age / b.maxAge, 0, 1);
    const alpha = Math.sin(progress * Math.PI) * stageAlpha * 0.9;
    if (alpha <= 0.01) continue;

    ctx.save();
    if (b.kind === 'flat-0db' || b.kind === 'scanline') {
      const span = width * Math.min(1, progress * 3.2);
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = b.color;
      ctx.lineWidth = 2.0;
      ctx.beginPath();
      ctx.moveTo(b.x - span * 0.5, b.y);
      ctx.lineTo(b.x + span * 0.5, b.y);
      ctx.stroke();

      ctx.globalAlpha = alpha * 0.35;
      ctx.strokeStyle = b.secondaryColor;
      ctx.lineWidth = 6.0;
      ctx.stroke();
    } else if (b.kind === 'constellation' && b.points && b.points.length >= 2) {
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = b.color;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      const [ox, oy] = b.points[0];
      for (let i = 1; i < b.points.length; i++) {
        const [tx, ty] = b.points[i];
        ctx.moveTo(ox, oy);
        ctx.lineTo(tx, ty);
      }
      ctx.stroke();
    } else if (b.kind === 'melody-arc') {
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = b.color;
      ctx.lineWidth = 2.0;
      ctx.beginPath();
      ctx.arc(b.x, b.y, 26 + progress * 92, -Math.PI * 0.85, -Math.PI * 0.15);
      ctx.stroke();
    } else if (b.kind === 'overdrive-sweep') {
      const sweepY = height * (1 - progress);
      ctx.globalAlpha = alpha * 0.88;
      ctx.strokeStyle = b.secondaryColor;
      ctx.lineWidth = 2.2;
      ctx.beginPath();
      ctx.moveTo(0, sweepY);
      ctx.lineTo(width, sweepY);
      ctx.stroke();

      ctx.globalAlpha = alpha * 0.3;
      ctx.strokeStyle = b.color;
      ctx.lineWidth = 9.0;
      ctx.stroke();
    }
    ctx.restore();
  }
}

/**
 * 一次性彩蛋剧场导演（Layer B）：
 * 驱动确定性三幕有限生命周期（开幕 → 互动高潮 → 优雅谢幕），
 * 谢幕完毕自动清空全部剧场粒子与状态至 0% GPU，绝不修改用户 Layer A 常驻设置。
 */
export class EasterEggDirector {
  readonly registry: EasterEggShowRegistry;

  constructor(registry: EasterEggShowRegistry = easterEggShowRegistry) {
    this.registry = registry;
  }

  startShow(
    stage: TheaterStageState,
    showId: ShowId,
    ctx: TheaterStepContext,
  ): EasterEggShowPlugin | null {
    const plugin = this.registry.get(showId);
    if (!plugin) return null;

    this.resetStage(stage);
    stage.showId = plugin.id;
    stage.category = plugin.category;
    stage.elapsedSec = 0;
    stage.durationSec = plugin.durationSec;
    stage.openingEndSec = plugin.openingEndSec;
    stage.climaxEndSec = plugin.climaxEndSec;
    stage.act = 'opening';
    stage.intensityAlpha = 0.08;
    plugin.initStage(stage, ctx);
    return plugin;
  }

  stopShow(stage: TheaterStageState): void {
    this.resetStage(stage);
  }

  isActive(stage: TheaterStageState): boolean {
    return stage.showId !== null && stage.act !== 'idle';
  }

  getActivePlugin(stage: TheaterStageState): EasterEggShowPlugin | null {
    if (!stage.showId) return null;
    return this.registry.get(stage.showId);
  }

  step(stage: TheaterStageState, ctx: TheaterStepContext, dt: number): boolean {
    if (!stage.showId || dt <= 0) return false;
    const plugin = this.registry.get(stage.showId);
    if (!plugin) {
      this.resetStage(stage);
      return false;
    }

    stage.elapsedSec += dt;
    stage.act = resolveAct(stage);
    stage.intensityAlpha = resolveIntensityAlpha(stage);

    if (stage.act === 'idle') {
      this.resetStage(stage);
      return false;
    }

    plugin.stepStage(stage, ctx, dt);
    stepTheaterShells(stage, dt, ctx.rng);
    stepTheaterParticles(stage, dt, ctx.rng);
    stepTheaterRipples(stage, dt);
    stepTheaterBeams(stage, dt);
    return true;
  }

  triggerPropClickBurst(
    stage: TheaterStageState,
    showId: ShowId,
    x: number,
    y: number,
    ctx: TheaterStepContext,
  ): boolean {
    const plugin = this.registry.get(showId);
    if (!plugin) return false;

    // 若剧场已谢幕但用户恰好点击了一枚末班互动道具，开启 2.2s 短收尾承载专属爆破
    if (!stage.showId || stage.act === 'idle') {
      this.resetStage(stage);
      stage.showId = plugin.id;
      stage.category = plugin.category;
      stage.elapsedSec = 0.4;
      stage.durationSec = 2.4;
      stage.openingEndSec = 0.3;
      stage.climaxEndSec = 1.6;
      stage.act = 'climax';
      stage.intensityAlpha = 1;
    }
    plugin.spawnPropClickBurst(stage, x, y, ctx.scheme, ctx.rng, ctx.width, ctx.height);
    return true;
  }

  render(
    ctx: CanvasRenderingContext2D,
    stage: TheaterStageState,
    blitter: TheaterSpriteBlitter | null,
    width: number,
    height: number,
    scheme: ThemeBaseScheme,
  ): void {
    if (!stage.showId || stage.act === 'idle' || stage.intensityAlpha <= 0.005) {
      return;
    }
    const plugin = this.registry.get(stage.showId);
    if (!plugin) return;

    if (plugin.renderBackdrop) {
      plugin.renderBackdrop(ctx, stage, blitter, width, height, scheme);
    }

    if (stage.ripples.length > 0) {
      renderTheaterRipples(ctx, stage.ripples, stage.intensityAlpha);
    }

    if (stage.beams.length > 0) {
      renderTheaterBeams(ctx, stage.beams, width, height, stage.intensityAlpha);
    }

    for (const shell of stage.shells) {
      if (blitter) {
        blitter.blitTheaterSprite(
          ctx,
          'firework-spark',
          shell.x,
          shell.y,
          5.5,
          stage.intensityAlpha,
          shell.secondaryColor,
          shell.color,
        );
      } else {
        ctx.save();
        ctx.globalAlpha = stage.intensityAlpha;
        ctx.fillStyle = shell.secondaryColor;
        ctx.beginPath();
        ctx.arc(shell.x, shell.y, 3.2, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }
    }

    const safeW = Math.max(1, width);
    const safeH = Math.max(1, height);
    for (const p of stage.particles) {
      if (p.alpha <= 0.005) continue;
      // 中央核心控件与数字阅读区降低粒子不透明度，仅左右/上下边缘安全带保留饱满质感，避免压字干扰操作。
      const edgeDistX = Math.abs(p.x / safeW - 0.5) * 2;
      const edgeDistY = Math.abs(p.y / safeH - 0.5) * 2;
      const edgeFactor = clampNumber(Math.max(edgeDistX, edgeDistY * 0.82), 0, 1);
      const centerFade =
        edgeFactor >= 0.68 ? 1 : 0.34 + 0.66 * (edgeFactor / 0.68) * (edgeFactor / 0.68);
      const effectiveAlpha = p.alpha * centerFade;
      if (effectiveAlpha <= 0.005) continue;

      const flipScale =
        p.flipSpeed !== 0 ? 0.28 + 0.72 * Math.abs(Math.cos(p.flipPhase)) : undefined;
      if (
        blitter?.blitTheaterSprite(
          ctx,
          p.kind,
          p.x,
          p.y,
          p.size,
          effectiveAlpha,
          p.color,
          p.secondaryColor,
          {
            rotation: p.rotation,
            scaleY: flipScale,
            glyph: p.glyph,
          },
        )
      ) {
        continue;
      }

      // 无离屏贴图能力时的轻量几何兜底（仍保证零新建渐变与零 fillText）
      ctx.save();
      ctx.translate(p.x, p.y);
      if (p.rotation !== 0) ctx.rotate(p.rotation);
      if (flipScale !== undefined) ctx.scale(1, flipScale);
      ctx.globalAlpha = effectiveAlpha;
      ctx.fillStyle = p.color;
      ctx.beginPath();
      ctx.arc(0, 0, Math.max(1.8, p.size * 0.48), 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }

  private resetStage(stage: TheaterStageState): void {
    const empty = createEmptyTheaterStage();
    stage.showId = empty.showId;
    stage.category = empty.category;
    stage.act = empty.act;
    stage.elapsedSec = 0;
    stage.durationSec = 0;
    stage.openingEndSec = 0;
    stage.climaxEndSec = 0;
    stage.intensityAlpha = 0;
    stage.particles.length = 0;
    stage.shells.length = 0;
    stage.ripples.length = 0;
    stage.beams.length = 0;
    stage.emitTimers = {};
  }
}

export const defaultEasterEggDirector = new EasterEggDirector(easterEggShowRegistry);
