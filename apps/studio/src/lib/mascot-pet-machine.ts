import type { MascotFacing, MascotPose } from '../components/mascot/mascot-art-palettes';
import { MASCOT_LIMITS } from './constants';
import { LATE_NIGHT_END_HOUR, LATE_NIGHT_START_HOUR } from './easter-eggs';
import type { MascotAnchorEventDto, MascotDockEdge } from './types';

export type MascotPetStateId =
  | 'entering_desktop'
  | 'idle_stand'
  | 'roam_walk'
  | 'sit_rest'
  | 'music_groove'
  | 'dragging'
  | 'falling_settle'
  | 'docked_popover'
  | 'reacting_event'
  | 'sleep_doze'
  | 'ota_escort'
  | 'returning_home';

export const PET_MACHINE_CONSTANTS = {
  ROAM_MIN_DELAY_MS: 18_000,
  ROAM_MAX_DELAY_MS: 35_000,
  ROAM_MIN_DISTANCE_PX: 120,
  ROAM_MAX_DISTANCE_PX: 280,
  ROAM_SPEED_PX_PER_SEC: 46,
  SLEEP_IDLE_THRESHOLD_MS: 15 * 60 * 1_000,
  HOP_OUT_DURATION_MS: 1_200,
  POPOVER_GOODBYE_MS: 900,
  PAT_REACTION_MS: 2_400,
  MAX_DRAG_TILT_DEG: 12,
} as const;

const ACTIVE_OTA_PHASES = new Set<string>(['handshaking', 'streaming', 'post_commit_hold']);

export interface MascotPetMachineState {
  state: MascotPetStateId;
  pose: MascotPose;
  facing: MascotFacing;
  dockEdge: MascotDockEdge | null;
  dragTiltDeg: number;
  roamRemainingPx: number;
  roamDirection: -1 | 1;
  nextRoamDelayMs: number;
  idleElapsedMs: number;
  reactionRemainingMs: number;
  reactionPose: MascotPose | null;
  reactionBubble: string | null;
  isNightSleep: boolean;
  lastAnchorSeq: number;
  lastPopoverVisible: boolean;
}

export interface MascotPetContext {
  connected: boolean;
  muted: boolean;
  vuLevel: number;
  audioReactive: boolean;
  otaPhase: string;
  roamingEnabled: boolean;
  dockPopoverEnabled: boolean;
  reducedMotion: boolean;
  now: Date;
  random?: () => number;
}

export type MascotPetEvent =
  | { type: 'hop_out'; greetingText?: string }
  | { type: 'return_home' }
  | { type: 'pat_head'; bubbleText?: string }
  | { type: 'hardware_reaction'; pose: MascotPose; durationMs: number; bubbleText?: string }
  | { type: 'drag_start' }
  | { type: 'drag_move'; vxPxPerSec: number }
  | {
      type: 'drag_end';
      dockedToPopover: boolean;
      dockEdge: MascotDockEdge | null;
      nearBottomEdge: boolean;
    }
  | {
      type: 'anchor_update';
      anchor: MascotAnchorEventDto;
      goodbyeText?: string;
      dockedText?: string;
    }
  | { type: 'tick'; dtMs: number };

export interface MascotPetStepResult {
  next: MascotPetMachineState;
  roamDeltaX: number;
  emitBubble: string | null;
}

export function isOtaPhaseActive(phase: string): boolean {
  return ACTIVE_OTA_PHASES.has(phase);
}

export function computeDragTiltDeg(vxPxPerSec: number, reducedMotion: boolean): number {
  if (reducedMotion || !Number.isFinite(vxPxPerSec)) {
    return 0;
  }
  const scaled = -vxPxPerSec * 0.022;
  return (
    Math.round(
      Math.max(
        -PET_MACHINE_CONSTANTS.MAX_DRAG_TILT_DEG,
        Math.min(PET_MACHINE_CONSTANTS.MAX_DRAG_TILT_DEG, scaled),
      ) * 10,
    ) / 10
  );
}

export function dockEdgeToPoseAndFacing(edge: MascotDockEdge): {
  pose: MascotPose;
  facing: MascotFacing;
} {
  switch (edge) {
    case 'top_peek':
      return { pose: 'dock_top', facing: 'right' };
    case 'left_peek':
      return { pose: 'dock_side', facing: 'right' };
    case 'right_peek':
      return { pose: 'dock_side', facing: 'left' };
    case 'bottom_peek':
      return { pose: 'sit_sleep', facing: 'right' };
  }
}

export function createInitialPetMachineState(
  random: () => number = Math.random,
): MascotPetMachineState {
  const delaySpan =
    PET_MACHINE_CONSTANTS.ROAM_MAX_DELAY_MS - PET_MACHINE_CONSTANTS.ROAM_MIN_DELAY_MS;
  return {
    state: 'idle_stand',
    pose: 'idle',
    facing: 'right',
    dockEdge: null,
    dragTiltDeg: 0,
    roamRemainingPx: 0,
    roamDirection: 1,
    nextRoamDelayMs: Math.round(PET_MACHINE_CONSTANTS.ROAM_MIN_DELAY_MS + random() * delaySpan),
    idleElapsedMs: 0,
    reactionRemainingMs: 0,
    reactionPose: null,
    reactionBubble: null,
    isNightSleep: false,
    lastAnchorSeq: 0,
    lastPopoverVisible: false,
  };
}

/** 仅当存在活跃粒子或实时音频律动且未开启减弱动效时才允许启动 Canvas RAF（空闲 0% CPU）。 */
export function shouldRunParticleLoop(params: {
  state: MascotPetStateId;
  vuLevel: number;
  audioReactive: boolean;
  muted: boolean;
  activeParticleCount: number;
  reducedMotion: boolean;
}): boolean {
  if (params.reducedMotion) return false;
  if (params.activeParticleCount > 0) return true;
  if (params.state === 'ota_escort' || params.state === 'sleep_doze' || params.muted) {
    return false;
  }
  return (
    params.audioReactive &&
    params.state === 'music_groove' &&
    params.vuLevel >= MASCOT_LIMITS.VU_ACTIVE_THRESHOLD
  );
}

function isLateNightHour(now: Date): boolean {
  const hour = now.getHours();
  return hour >= LATE_NIGHT_START_HOUR && hour < LATE_NIGHT_END_HOUR;
}

function scheduleNextRoamDelay(random: () => number): number {
  const span = PET_MACHINE_CONSTANTS.ROAM_MAX_DELAY_MS - PET_MACHINE_CONSTANTS.ROAM_MIN_DELAY_MS;
  return Math.round(PET_MACHINE_CONSTANTS.ROAM_MIN_DELAY_MS + random() * span);
}

function scheduleRoamDistance(random: () => number): number {
  const span =
    PET_MACHINE_CONSTANTS.ROAM_MAX_DISTANCE_PX - PET_MACHINE_CONSTANTS.ROAM_MIN_DISTANCE_PX;
  return Math.round(PET_MACHINE_CONSTANTS.ROAM_MIN_DISTANCE_PX + random() * span);
}

function resolveBaselineState(
  prev: MascotPetMachineState,
  ctx: MascotPetContext,
): Pick<MascotPetMachineState, 'state' | 'pose' | 'facing' | 'isNightSleep'> {
  if (prev.dockEdge !== null && ctx.dockPopoverEnabled) {
    const mapped = dockEdgeToPoseAndFacing(prev.dockEdge);
    return {
      state: 'docked_popover',
      pose: mapped.pose,
      facing: mapped.facing,
      isNightSleep: false,
    };
  }

  if (ctx.connected && ctx.muted) {
    return {
      state: 'idle_stand',
      pose: 'mute_shush',
      facing: prev.facing,
      isNightSleep: false,
    };
  }

  if (
    ctx.connected &&
    !ctx.muted &&
    ctx.audioReactive &&
    ctx.vuLevel >= MASCOT_LIMITS.VU_ACTIVE_THRESHOLD
  ) {
    return {
      state: 'music_groove',
      pose: 'listen_groove',
      facing: prev.facing,
      isNightSleep: false,
    };
  }

  if (
    isLateNightHour(ctx.now) ||
    prev.idleElapsedMs >= PET_MACHINE_CONSTANTS.SLEEP_IDLE_THRESHOLD_MS
  ) {
    return {
      state: 'sleep_doze',
      pose: 'sit_sleep',
      facing: prev.facing,
      isNightSleep: true,
    };
  }

  if (prev.state === 'sit_rest') {
    return {
      state: 'sit_rest',
      pose: 'sit_sleep',
      facing: prev.facing,
      isNightSleep: false,
    };
  }

  return {
    state: 'idle_stand',
    pose: 'idle',
    facing: prev.facing,
    isNightSleep: false,
  };
}

export function stepPetMachine(
  prev: MascotPetMachineState,
  event: MascotPetEvent,
  ctx: MascotPetContext,
): MascotPetStepResult {
  const rand = ctx.random ?? Math.random;

  if (event.type === 'return_home') {
    return {
      next: {
        ...prev,
        state: 'returning_home',
        pose: 'wave_bye',
        dragTiltDeg: 0,
        roamRemainingPx: 0,
        dockEdge: null,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  if (prev.state === 'returning_home' && event.type !== 'hop_out') {
    return { next: prev, roamDeltaX: 0, emitBubble: null };
  }

  // OTA 活动期拥有最高守护优先级（暂停漫步与嬉戏动作，绝不干扰刷机）
  if (isOtaPhaseActive(ctx.otaPhase)) {
    const next: MascotPetMachineState = {
      ...prev,
      state: 'ota_escort',
      pose: 'guard_focus',
      dragTiltDeg: 0,
      roamRemainingPx: 0,
      reactionRemainingMs: 0,
      reactionPose: null,
      isNightSleep: false,
    };
    return { next, roamDeltaX: 0, emitBubble: null };
  }

  if (event.type === 'hop_out') {
    return {
      next: {
        ...prev,
        state: 'entering_desktop',
        pose: 'wave_bye',
        dragTiltDeg: 0,
        roamRemainingPx: 0,
        idleElapsedMs: 0,
        reactionRemainingMs: PET_MACHINE_CONSTANTS.HOP_OUT_DURATION_MS,
        reactionPose: 'wave_bye',
        reactionBubble: event.greetingText ?? null,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: event.greetingText ?? null,
    };
  }

  if (event.type === 'drag_start') {
    return {
      next: {
        ...prev,
        state: 'dragging',
        pose: 'drag_dangle',
        dockEdge: null,
        roamRemainingPx: 0,
        idleElapsedMs: 0,
        reactionRemainingMs: 0,
        reactionPose: null,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  if (event.type === 'drag_move') {
    if (prev.state !== 'dragging') {
      return { next: prev, roamDeltaX: 0, emitBubble: null };
    }
    const facing: MascotFacing =
      Math.abs(event.vxPxPerSec) > 40 ? (event.vxPxPerSec > 0 ? 'right' : 'left') : prev.facing;
    return {
      next: {
        ...prev,
        facing,
        dragTiltDeg: computeDragTiltDeg(event.vxPxPerSec, ctx.reducedMotion),
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  if (event.type === 'drag_end') {
    if (event.dockedToPopover && event.dockEdge && ctx.dockPopoverEnabled) {
      const mapped = dockEdgeToPoseAndFacing(event.dockEdge);
      return {
        next: {
          ...prev,
          state: 'docked_popover',
          pose: mapped.pose,
          facing: mapped.facing,
          dockEdge: event.dockEdge,
          dragTiltDeg: 0,
          idleElapsedMs: 0,
          isNightSleep: false,
        },
        roamDeltaX: 0,
        emitBubble: null,
      };
    }
    const settledState: MascotPetStateId = event.nearBottomEdge ? 'sit_rest' : 'idle_stand';
    const settledPose: MascotPose = event.nearBottomEdge ? 'sit_sleep' : 'idle';
    return {
      next: {
        ...prev,
        state: settledState,
        pose: settledPose,
        dockEdge: null,
        dragTiltDeg: 0,
        idleElapsedMs: 0,
        nextRoamDelayMs: scheduleNextRoamDelay(rand),
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  if (event.type === 'anchor_update') {
    if (event.anchor.seq > 0 && event.anchor.seq <= prev.lastAnchorSeq) {
      return { next: prev, roamDeltaX: 0, emitBubble: null };
    }
    const popoverVisible = event.anchor.popover.visible;
    const baseUpdated: MascotPetMachineState = {
      ...prev,
      lastAnchorSeq: event.anchor.seq,
      lastPopoverVisible: popoverVisible,
    };

    if (prev.state === 'dragging') {
      return { next: baseUpdated, roamDeltaX: 0, emitBubble: null };
    }

    if (popoverVisible && ctx.dockPopoverEnabled && event.anchor.recommendedDock) {
      const mapped = dockEdgeToPoseAndFacing(event.anchor.recommendedDock.edge);
      const newlyDocked = !prev.lastPopoverVisible || prev.state !== 'docked_popover';
      return {
        next: {
          ...baseUpdated,
          state: 'docked_popover',
          pose: mapped.pose,
          facing: mapped.facing,
          dockEdge: event.anchor.recommendedDock.edge,
          roamRemainingPx: 0,
          idleElapsedMs: 0,
          isNightSleep: false,
        },
        roamDeltaX: 0,
        emitBubble: newlyDocked ? (event.dockedText ?? null) : null,
      };
    }

    if (!popoverVisible && (prev.lastPopoverVisible || prev.state === 'docked_popover')) {
      return {
        next: {
          ...baseUpdated,
          state: 'reacting_event',
          pose: 'wave_bye',
          dockEdge: null,
          roamRemainingPx: 0,
          idleElapsedMs: 0,
          reactionRemainingMs: PET_MACHINE_CONSTANTS.POPOVER_GOODBYE_MS,
          reactionPose: 'wave_bye',
          reactionBubble: event.goodbyeText ?? null,
          isNightSleep: false,
        },
        roamDeltaX: 0,
        emitBubble: event.goodbyeText ?? null,
      };
    }

    return { next: baseUpdated, roamDeltaX: 0, emitBubble: null };
  }

  if (event.type === 'pat_head') {
    if (prev.state === 'dragging') {
      return { next: prev, roamDeltaX: 0, emitBubble: null };
    }
    return {
      next: {
        ...prev,
        state: 'reacting_event',
        pose: 'happy_tap',
        roamRemainingPx: 0,
        idleElapsedMs: 0,
        reactionRemainingMs: PET_MACHINE_CONSTANTS.PAT_REACTION_MS,
        reactionPose: 'happy_tap',
        reactionBubble: event.bubbleText ?? null,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: event.bubbleText ?? null,
    };
  }

  if (event.type === 'hardware_reaction') {
    if (prev.state === 'dragging') {
      return { next: prev, roamDeltaX: 0, emitBubble: null };
    }
    return {
      next: {
        ...prev,
        state: 'reacting_event',
        pose: event.pose,
        roamRemainingPx: 0,
        idleElapsedMs: 0,
        reactionRemainingMs: Math.max(800, event.durationMs),
        reactionPose: event.pose,
        reactionBubble: event.bubbleText ?? null,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: event.bubbleText ?? null,
    };
  }

  // event.type === 'tick'
  const dtMs = Math.max(0, Math.min(1_000, event.dtMs));
  if (prev.state === 'dragging') {
    return { next: prev, roamDeltaX: 0, emitBubble: null };
  }

  // 刚从 OTA 退出时恢复基线态
  let working = prev;
  if (working.state === 'ota_escort') {
    const baseline = resolveBaselineState(working, ctx);
    working = {
      ...working,
      ...baseline,
      nextRoamDelayMs: scheduleNextRoamDelay(rand),
    };
  }

  // 1. 瞬态入场或互动反应倒计时
  if (working.reactionRemainingMs > 0) {
    const remaining = Math.max(0, working.reactionRemainingMs - dtMs);
    if (remaining > 0) {
      return {
        next: {
          ...working,
          reactionRemainingMs: remaining,
        },
        roamDeltaX: 0,
        emitBubble: null,
      };
    }
    const baseline = resolveBaselineState(working, ctx);
    return {
      next: {
        ...working,
        ...baseline,
        reactionRemainingMs: 0,
        reactionPose: null,
        reactionBubble: null,
        nextRoamDelayMs: scheduleNextRoamDelay(rand),
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  // 2. 停靠悬浮窗时维持停靠姿态，不触发自由漫步
  if (working.dockEdge !== null && ctx.dockPopoverEnabled) {
    const mapped = dockEdgeToPoseAndFacing(working.dockEdge);
    return {
      next: {
        ...working,
        state: 'docked_popover',
        pose: mapped.pose,
        facing: mapped.facing,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  // 3. 音频律动或静音优先于自由漫步
  const audioActive =
    ctx.connected &&
    !ctx.muted &&
    ctx.audioReactive &&
    ctx.vuLevel >= MASCOT_LIMITS.VU_ACTIVE_THRESHOLD;
  if (audioActive) {
    return {
      next: {
        ...working,
        state: 'music_groove',
        pose: 'listen_groove',
        roamRemainingPx: 0,
        idleElapsedMs: 0,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  if (ctx.connected && ctx.muted) {
    return {
      next: {
        ...working,
        state: 'idle_stand',
        pose: 'mute_shush',
        roamRemainingPx: 0,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  // 4. 正在漫步：推进水平位移并在结束时转入底边坐姿轻晃脚
  if (working.state === 'roam_walk') {
    if (!ctx.roamingEnabled || ctx.reducedMotion) {
      return {
        next: {
          ...working,
          state: 'idle_stand',
          pose: 'idle',
          roamRemainingPx: 0,
        },
        roamDeltaX: 0,
        emitBubble: null,
      };
    }
    const stepPx = (PET_MACHINE_CONSTANTS.ROAM_SPEED_PX_PER_SEC * dtMs) / 1_000;
    const moved = Math.min(working.roamRemainingPx, stepPx);
    const remaining = Math.max(0, working.roamRemainingPx - moved);
    const deltaX = moved * working.roamDirection;
    if (remaining <= 0.5) {
      return {
        next: {
          ...working,
          state: 'sit_rest',
          pose: 'sit_sleep',
          roamRemainingPx: 0,
          nextRoamDelayMs: scheduleNextRoamDelay(rand),
          isNightSleep: false,
        },
        roamDeltaX: deltaX,
        emitBubble: null,
      };
    }
    return {
      next: {
        ...working,
        roamRemainingPx: remaining,
      },
      roamDeltaX: deltaX,
      emitBubble: null,
    };
  }

  // 5. 深夜 00:00–05:00 或长时间空闲进入节能打盹态
  const nextIdle = working.idleElapsedMs + dtMs;
  if (isLateNightHour(ctx.now) || nextIdle >= PET_MACHINE_CONSTANTS.SLEEP_IDLE_THRESHOLD_MS) {
    return {
      next: {
        ...working,
        state: 'sleep_doze',
        pose: 'sit_sleep',
        idleElapsedMs: nextIdle,
        isNightSleep: true,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  // 6. 空闲 18–35 s 随机触发短距自由漫步
  if (ctx.roamingEnabled && !ctx.reducedMotion) {
    const nextRoamDelay = working.nextRoamDelayMs - dtMs;
    if (nextRoamDelay <= 0) {
      const dir: -1 | 1 = rand() < 0.5 ? -1 : 1;
      const dist = scheduleRoamDistance(rand);
      return {
        next: {
          ...working,
          state: 'roam_walk',
          pose: 'walk',
          facing: dir > 0 ? 'right' : 'left',
          roamDirection: dir,
          roamRemainingPx: dist,
          nextRoamDelayMs: scheduleNextRoamDelay(rand),
          idleElapsedMs: nextIdle,
          isNightSleep: false,
        },
        roamDeltaX: 0,
        emitBubble: null,
      };
    }
    return {
      next: {
        ...working,
        state: working.state === 'sit_rest' ? 'sit_rest' : 'idle_stand',
        pose: working.state === 'sit_rest' ? 'sit_sleep' : 'idle',
        nextRoamDelayMs: nextRoamDelay,
        idleElapsedMs: nextIdle,
        isNightSleep: false,
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
  }

  return {
    next: {
      ...working,
      state: working.state === 'sit_rest' ? 'sit_rest' : 'idle_stand',
      pose: working.state === 'sit_rest' ? 'sit_sleep' : 'idle',
      idleElapsedMs: nextIdle,
      isNightSleep: false,
    },
    roamDeltaX: 0,
    emitBubble: null,
  };
}
