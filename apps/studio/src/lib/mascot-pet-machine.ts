import type { MascotFacing, MascotPose } from '../components/mascot/mascot-art-palettes';
import { MASCOT_LIMITS } from './constants';
import { LATE_NIGHT_END_HOUR, LATE_NIGHT_START_HOUR } from './easter-eggs';
import type { MascotAnchorEventDto, MascotDockEdge, MascotHitRectDto, NavSection } from './types';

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

export const MASCOT_DEPARTURE_REASONS = [
  'user_summon',
  'music_groove',
  'popover_visit',
  'weather_wonder',
  'curious_patrol',
] as const;

export type MascotDepartureReason = (typeof MASCOT_DEPARTURE_REASONS)[number];

export const MASCOT_RETURN_REASONS = [
  'user_recall',
  'focus_tuning',
  'sleepy_rest',
  'pure_monitor',
  'drag_home',
] as const;

export type MascotReturnReason = (typeof MASCOT_RETURN_REASONS)[number];

export type MascotTransitionPhase =
  'idle' | 'departing' | 'flying_out' | 'landed' | 'returning' | 'docked_home';

export interface MascotTransitionPhaseEventDto {
  phase: 'flying_out' | 'landed' | 'returning' | 'docked_home';
  reason?: string | null;
  reducedMotion?: boolean;
}

export interface MascotNearHomeSlotEventDto {
  near: boolean;
  distancePx?: number;
}

export type MascotFunInteractionKind = 'hot_cocoa' | 'ear_listen';

export interface MascotReasonContext {
  connected: boolean;
  muted: boolean;
  vuLevel: number;
  audioReactive: boolean;
  activeSection?: NavSection;
  otaPhase?: string;
  popoverVisible?: boolean;
  pureMonitorMode?: boolean;
  ambientActive?: boolean;
  idleElapsedMs?: number;
  now?: Date;
}

export const PET_MACHINE_CONSTANTS = {
  ROAM_MIN_DELAY_MS: 18_000,
  ROAM_MAX_DELAY_MS: 35_000,
  ROAM_MIN_DISTANCE_PX: 120,
  ROAM_MAX_DISTANCE_PX: 280,
  ROAM_SPEED_PX_PER_SEC: 46,
  SLEEP_IDLE_THRESHOLD_MS: 15 * 60 * 1_000,
  CURIOUS_PATROL_IDLE_MS: 3 * 60 * 1_000,
  HOP_OUT_DURATION_MS: 1_200,
  POPOVER_GOODBYE_MS: 900,
  PAT_REACTION_MS: 2_400,
  DOUBLE_TAP_HOP_MS: 2_600,
  FUN_INTERACTION_MS: 3_200,
  MAX_DRAG_TILT_DEG: 10,
} as const;

/**
 * 与 Rust `mascot.rs` 单源对齐的贴边穿透裁剪边界（260×280 逻辑舞台坐标系）：
 * 贴靠 `popover` 时将角色 `HitRect` 严格收束在悬浮窗外沿切线处，杜绝透明留白拦截副板按钮点击。
 */
export const MASCOT_DOCK_HIT_BOUNDS = {
  STAGE_WIDTH: 260,
  STAGE_HEIGHT: 280,
  LEFT_SEAM_LOCAL_X: 184,
  RIGHT_SEAM_LOCAL_X: 76,
  TOP_SEAM_LOCAL_Y: 248,
  SIDE_OUTER_MARGIN_PX: 54,
} as const;

export function trimDockedCharacterHitRect(
  rect: MascotHitRectDto,
  state: MascotPetStateId,
  dockEdge: MascotDockEdge | null,
): MascotHitRectDto {
  if (dockEdge === null || state === 'dragging') {
    return rect;
  }
  const isParkedOnPopover =
    state === 'docked_popover' || state === 'reacting_event' || state === 'ota_escort';
  if (!isParkedOnPopover) {
    return rect;
  }

  let left = rect.x;
  const top = rect.y;
  let right = rect.x + rect.width;
  let bottom = rect.y + rect.height;

  if (dockEdge === 'left_peek') {
    left = Math.max(left, MASCOT_DOCK_HIT_BOUNDS.SIDE_OUTER_MARGIN_PX);
    right = Math.min(right, MASCOT_DOCK_HIT_BOUNDS.LEFT_SEAM_LOCAL_X);
  } else if (dockEdge === 'right_peek') {
    left = Math.max(left, MASCOT_DOCK_HIT_BOUNDS.RIGHT_SEAM_LOCAL_X);
    right = Math.min(
      right,
      MASCOT_DOCK_HIT_BOUNDS.STAGE_WIDTH - MASCOT_DOCK_HIT_BOUNDS.SIDE_OUTER_MARGIN_PX,
    );
  } else if (dockEdge === 'top_peek') {
    bottom = Math.min(bottom, MASCOT_DOCK_HIT_BOUNDS.TOP_SEAM_LOCAL_Y);
  }

  return {
    x: left,
    y: top,
    width: Math.max(0, right - left),
    height: Math.max(0, bottom - top),
  };
}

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
  departureReason: MascotDepartureReason | null;
  returnReason: MascotReturnReason | null;
  transitionPhase: MascotTransitionPhase;
  sparkleHopActive: boolean;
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
  | { type: 'hop_out'; greetingText?: string; reason?: MascotDepartureReason }
  | { type: 'return_home'; reason?: MascotReturnReason; goodbyeText?: string }
  | {
      type: 'transition_phase';
      phase: 'flying_out' | 'landed' | 'returning' | 'docked_home';
      reason?: string | null;
    }
  | { type: 'pat_head'; bubbleText?: string }
  | { type: 'double_tap_hop'; bubbleText?: string }
  | { type: 'fun_interaction'; kind: MascotFunInteractionKind; bubbleText?: string }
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

export function isMascotDepartureReason(raw: unknown): raw is MascotDepartureReason {
  return typeof raw === 'string' && (MASCOT_DEPARTURE_REASONS as readonly string[]).includes(raw);
}

export function isMascotReturnReason(raw: unknown): raw is MascotReturnReason {
  return typeof raw === 'string' && (MASCOT_RETURN_REASONS as readonly string[]).includes(raw);
}

export function isOtaPhaseActive(phase: string): boolean {
  return ACTIVE_OTA_PHASES.has(phase);
}

function isLateNightHour(now: Date): boolean {
  const hour = now.getHours();
  return hour >= LATE_NIGHT_START_HOUR && hour < LATE_NIGHT_END_HOUR;
}

/**
 * 依据当前设备、音乐律动、浮窗状态与氛围语境，自动推理最贴切的二次元离位理由；
 * 若调用方显式指定理由则优先尊重显式意图。
 */
export function resolveDepartureReason(
  ctx: MascotReasonContext,
  explicit?: MascotDepartureReason | null,
): MascotDepartureReason {
  if (explicit && isMascotDepartureReason(explicit)) {
    return explicit;
  }
  if (ctx.popoverVisible) {
    return 'popover_visit';
  }
  if (
    ctx.connected &&
    !ctx.muted &&
    ctx.audioReactive &&
    ctx.vuLevel >= MASCOT_LIMITS.VU_ACTIVE_THRESHOLD
  ) {
    return 'music_groove';
  }
  if (ctx.ambientActive) {
    return 'weather_wonder';
  }
  if ((ctx.idleElapsedMs ?? 0) >= PET_MACHINE_CONSTANTS.CURIOUS_PATROL_IDLE_MS) {
    return 'curious_patrol';
  }
  return 'user_summon';
}

/**
 * 依据纯净监听、调音/升级护航、深夜或离线状态，自动推理最贴切的二次元归位理由；
 * 若调用方显式指定理由（如拖拽回家 `drag_home`）则优先尊重显式意图。
 */
export function resolveReturnReason(
  ctx: MascotReasonContext,
  explicit?: MascotReturnReason | null,
): MascotReturnReason {
  if (explicit && isMascotReturnReason(explicit)) {
    return explicit;
  }
  if (ctx.pureMonitorMode) {
    return 'pure_monitor';
  }
  if (
    (ctx.otaPhase && isOtaPhaseActive(ctx.otaPhase)) ||
    ctx.activeSection === 'eq_community' ||
    ctx.activeSection === 'firmware'
  ) {
    return 'focus_tuning';
  }
  const now = ctx.now ?? new Date();
  if (isLateNightHour(now) || !ctx.connected) {
    return 'sleepy_rest';
  }
  return 'user_recall';
}

export function computeDragTiltDeg(vxPxPerSec: number, reducedMotion: boolean): number {
  if (reducedMotion || !Number.isFinite(vxPxPerSec)) {
    return 0;
  }
  const scaled = -vxPxPerSec * 0.018;
  return (
    Math.round(
      Math.max(
        -PET_MACHINE_CONSTANTS.MAX_DRAG_TILT_DEG,
        Math.min(PET_MACHINE_CONSTANTS.MAX_DRAG_TILT_DEG, scaled),
      ) * 10,
    ) / 10
  );
}

/** 拖拽中的一阶指数阻尼平滑，消除高速拖动与松手时的生硬阶跃。 */
export function dampDragTiltDeg(
  currentDeg: number,
  targetDeg: number,
  dtMs: number,
  reducedMotion: boolean,
): number {
  if (reducedMotion || !Number.isFinite(currentDeg) || !Number.isFinite(targetDeg)) {
    return 0;
  }
  const clampedDt = Math.max(0, Math.min(250, dtMs));
  const alpha = 1 - Math.exp(-clampedDt / 55);
  const next = currentDeg + (targetDeg - currentDeg) * alpha;
  if (Math.abs(next - targetDeg) < 0.08) {
    return Math.round(targetDeg * 10) / 10;
  }
  return Math.round(next * 10) / 10;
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
    departureReason: null,
    returnReason: null,
    transitionPhase: 'idle',
    sparkleHopActive: false,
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
        sparkleHopActive: false,
        returnReason: event.reason ?? prev.returnReason ?? 'user_recall',
        transitionPhase: 'returning',
      },
      roamDeltaX: 0,
      emitBubble: event.goodbyeText ?? null,
    };
  }

  if (event.type === 'transition_phase') {
    if (event.phase === 'returning') {
      const parsedReason = isMascotReturnReason(event.reason)
        ? event.reason
        : (prev.returnReason ?? 'user_recall');
      return {
        next: {
          ...prev,
          state: 'returning_home',
          pose: 'wave_bye',
          dragTiltDeg: 0,
          roamRemainingPx: 0,
          dockEdge: null,
          isNightSleep: false,
          sparkleHopActive: false,
          returnReason: parsedReason,
          transitionPhase: 'returning',
        },
        roamDeltaX: 0,
        emitBubble: null,
      };
    }

    if (event.phase === 'flying_out') {
      const parsedReason = isMascotDepartureReason(event.reason)
        ? event.reason
        : prev.departureReason;
      return {
        next: {
          ...prev,
          state: 'entering_desktop',
          pose: 'wave_bye',
          dragTiltDeg: 0,
          roamRemainingPx: 0,
          isNightSleep: false,
          sparkleHopActive: false,
          departureReason: parsedReason,
          transitionPhase: 'flying_out',
        },
        roamDeltaX: 0,
        emitBubble: null,
      };
    }

    if (event.phase === 'landed') {
      return {
        next: {
          ...prev,
          transitionPhase: 'landed',
        },
        roamDeltaX: 0,
        emitBubble: null,
      };
    }

    return {
      next: {
        ...prev,
        state: 'idle_stand',
        pose: 'idle',
        dragTiltDeg: 0,
        roamRemainingPx: 0,
        dockEdge: null,
        isNightSleep: false,
        sparkleHopActive: false,
        transitionPhase: 'docked_home',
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
      sparkleHopActive: false,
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
        sparkleHopActive: false,
        departureReason: event.reason ?? prev.departureReason ?? 'user_summon',
        transitionPhase: 'landed',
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
        sparkleHopActive: false,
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
          sparkleHopActive: false,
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
        sparkleHopActive: false,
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
          sparkleHopActive: false,
        },
        roamDeltaX: 0,
        emitBubble: newlyDocked ? (event.dockedText ?? null) : null,
      };
    }

    if (
      popoverVisible &&
      !event.anchor.recommendedDock &&
      prev.state === 'docked_popover' &&
      (event.anchor.reason === 'drag_settled' || !ctx.dockPopoverEnabled)
    ) {
      return {
        next: {
          ...baseUpdated,
          state: 'idle_stand',
          pose: 'idle',
          dockEdge: null,
          roamRemainingPx: 0,
          isNightSleep: false,
          sparkleHopActive: false,
        },
        roamDeltaX: 0,
        emitBubble: null,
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
          sparkleHopActive: false,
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
        sparkleHopActive: false,
      },
      roamDeltaX: 0,
      emitBubble: event.bubbleText ?? null,
    };
  }

  if (event.type === 'double_tap_hop') {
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
        reactionRemainingMs: PET_MACHINE_CONSTANTS.DOUBLE_TAP_HOP_MS,
        reactionPose: 'happy_tap',
        reactionBubble: event.bubbleText ?? null,
        isNightSleep: false,
        sparkleHopActive: true,
      },
      roamDeltaX: 0,
      emitBubble: event.bubbleText ?? null,
    };
  }

  if (event.type === 'fun_interaction') {
    if (prev.state === 'dragging') {
      return { next: prev, roamDeltaX: 0, emitBubble: null };
    }
    const pose: MascotPose = event.kind === 'hot_cocoa' ? 'happy_tap' : 'listen_groove';
    return {
      next: {
        ...prev,
        state: 'reacting_event',
        pose,
        roamRemainingPx: 0,
        idleElapsedMs: 0,
        reactionRemainingMs: PET_MACHINE_CONSTANTS.FUN_INTERACTION_MS,
        reactionPose: pose,
        reactionBubble: event.bubbleText ?? null,
        isNightSleep: false,
        sparkleHopActive: false,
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
        sparkleHopActive: false,
      },
      roamDeltaX: 0,
      emitBubble: event.bubbleText ?? null,
    };
  }

  // event.type === 'tick'
  const dtMs = Math.max(0, Math.min(1_000, event.dtMs));
  if (prev.state === 'dragging') {
    return {
      next: {
        ...prev,
        dragTiltDeg: dampDragTiltDeg(prev.dragTiltDeg, 0, dtMs, ctx.reducedMotion),
      },
      roamDeltaX: 0,
      emitBubble: null,
    };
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
        sparkleHopActive: false,
        transitionPhase: working.transitionPhase === 'landed' ? 'idle' : working.transitionPhase,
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
