import type { MascotPose } from '../components/mascot/mascot-art-palettes';
import { INPUT_SOURCE_MAP, resolveMasterVolumeMax } from './constants';
import type { Messages } from './i18n';
import {
  isOtaPhaseActive,
  type MascotDepartureReason,
  type MascotReturnReason,
} from './mascot-pet-machine';
import type { InputSource, PeqBand, StudioSnapshotDto } from './types';

/** 相对比例达到或超过 85%（如 14/16 或 85/100）时触发近场护耳捂耳提醒。 */
export const HIGH_VOLUME_CARE_RATIO = 0.85;
/** 旧版 16 档对应的护耳门槛常量（`14 / 16 = 87.5%`）。 */
export const HIGH_VOLUME_CARE_STEP = 14;

/** 按真实硬件主音量上限以比例判定是否处于高音量护耳区间（杜绝 14/100 误报）。 */
export function isHighVolumeCare(volumeStep: number, maxVolumeSteps = 16): boolean {
  const safeMax = Math.max(1, maxVolumeSteps);
  return volumeStep / safeMax >= HIGH_VOLUME_CARE_RATIO;
}

export type MascotReactionKind =
  | 'volume_normal'
  | 'volume_high_care'
  | 'muted'
  | 'unmuted'
  | 'input_switched'
  | 'eq_changed'
  | 'mode_toggled'
  | 'stock_protected'
  | 'ota_escort';

export type MascotParticleBurstKind = 'notes' | 'sparkles' | 'none';

export interface MascotHardwareReaction {
  kind: MascotReactionKind;
  pose: MascotPose;
  durationMs: number;
  particleKind: MascotParticleBurstKind;
  ledColorHex: string;
  volumeStep?: number;
  maxVolumeSteps?: number;
  inputSource?: InputSource;
}

function peqSignature(bands: readonly PeqBand[]): string {
  return bands
    .map(
      (b) => `${b.index}:${b.freq_hz}:${b.q.toFixed(2)}:${b.gain_db.toFixed(2)}:${b.filter_type}`,
    )
    .join('|');
}

/**
 * 对比前后两份权威 `StudioSnapshotDto`，实时派生桌宠对悬浮窗/主控台操作的联动动作与粒子提示。
 */
export function diffSnapshotToReaction(
  prev: StudioSnapshotDto | null,
  next: StudioSnapshotDto,
): MascotHardwareReaction | null {
  const ledColorHex = INPUT_SOURCE_MAP[next.inputSource].ledColorHex;

  if (!prev) {
    if (isOtaPhaseActive(next.ota.phase)) {
      return {
        kind: 'ota_escort',
        pose: 'guard_focus',
        durationMs: 3_000,
        particleKind: 'none',
        ledColorHex,
      };
    }
    return null;
  }

  // 1. 无线蓝牙 OTA 进入活动期：立即切换静默护航态
  if (!isOtaPhaseActive(prev.ota.phase) && isOtaPhaseActive(next.ota.phase)) {
    return {
      kind: 'ota_escort',
      pose: 'guard_focus',
      durationMs: 3_000,
      particleKind: 'none',
      ledColorHex,
    };
  }

  if (!next.connected) {
    return null;
  }

  // 2. 新连接至原厂 1.2.5 标准存储保护轨道
  if (
    (!prev.connected || !prev.capabilities.has_stock_pre_gain_flash_wear_bug) &&
    next.capabilities.has_stock_pre_gain_flash_wear_bug
  ) {
    return {
      kind: 'stock_protected',
      pose: 'guard_focus',
      durationMs: 2_800,
      particleKind: 'none',
      ledColorHex,
    };
  }

  // 3. 静音 / 取消静音
  if (prev.muted !== next.muted) {
    return next.muted
      ? {
          kind: 'muted',
          pose: 'mute_shush',
          durationMs: 2_400,
          particleKind: 'none',
          ledColorHex,
        }
      : {
          kind: 'unmuted',
          pose: 'happy_tap',
          durationMs: 2_200,
          particleKind: 'notes',
          ledColorHex,
        };
  }

  // 4. 输入源切换（实时同步耳机 LED 色并挥手指向）
  if (prev.inputSource !== next.inputSource) {
    return {
      kind: 'input_switched',
      pose: 'wave_bye',
      durationMs: 2_400,
      particleKind: 'sparkles',
      ledColorHex,
      inputSource: next.inputSource,
    };
  }

  // 5. 主音量调节：大音量（≥85% 上限且上调）触发护耳提醒，正常区间打拍子律动
  if (prev.masterVolume !== next.masterVolume) {
    const maxVolumeSteps = resolveMasterVolumeMax(next.masterVolumeMax);
    if (
      isHighVolumeCare(next.masterVolume, maxVolumeSteps) &&
      next.masterVolume > prev.masterVolume
    ) {
      return {
        kind: 'volume_high_care',
        pose: 'guard_focus',
        durationMs: 2_800,
        particleKind: 'none',
        ledColorHex,
        volumeStep: next.masterVolume,
        maxVolumeSteps,
      };
    }
    return {
      kind: 'volume_normal',
      pose: 'listen_groove',
      durationMs: 2_000,
      particleKind: next.masterVolume > 0 ? 'notes' : 'none',
      ledColorHex,
      volumeStep: next.masterVolume,
      maxVolumeSteps,
    };
  }

  // 6. EQ 预设或 8 段 PEQ 参数变化
  if (
    prev.eqPreset !== next.eqPreset ||
    peqSignature(prev.peqBands) !== peqSignature(next.peqBands)
  ) {
    return {
      kind: 'eq_changed',
      pose: 'happy_tap',
      durationMs: 2_300,
      particleKind: 'sparkles',
      ledColorHex,
    };
  }

  // 7. 蓝牙低延迟 / L/R 声道互换 / 单声道混音切换
  if (
    prev.btGameMode !== next.btGameMode ||
    prev.lrReverse !== next.lrReverse ||
    prev.monoDownmix !== next.monoDownmix
  ) {
    return {
      kind: 'mode_toggled',
      pose: 'idle',
      durationMs: 1_900,
      particleKind: 'sparkles',
      ledColorHex,
    };
  }

  return null;
}

export function formatReactionMessage(
  reaction: MascotHardwareReaction,
  messages: Messages,
): string {
  const copy = messages.easterEggs.mascot.desktopPet.reactions;
  switch (reaction.kind) {
    case 'volume_normal': {
      const maxSteps = resolveMasterVolumeMax(reaction.maxVolumeSteps);
      return copy.volumeChanged(reaction.volumeStep ?? 0, maxSteps);
    }
    case 'volume_high_care': {
      const maxSteps = resolveMasterVolumeMax(reaction.maxVolumeSteps);
      const fallbackStep = Math.ceil(maxSteps * HIGH_VOLUME_CARE_RATIO);
      return copy.volumeHighCare(reaction.volumeStep ?? fallbackStep, maxSteps);
    }
    case 'muted':
      return copy.muted;
    case 'unmuted':
      return copy.unmuted;
    case 'input_switched': {
      const src = reaction.inputSource ?? 'Usb';
      const label = messages.common.inputs[src]?.label ?? INPUT_SOURCE_MAP[src].shortLabel;
      return copy.inputSwitched(label);
    }
    case 'eq_changed':
      return copy.eqChanged;
    case 'mode_toggled':
      return copy.modeToggled;
    case 'stock_protected':
      return copy.stockProtected;
    case 'ota_escort':
      return copy.otaEscort;
  }
}

export function formatDepartureSpeech(reason: MascotDepartureReason, messages: Messages): string {
  return messages.mascot.departure[reason].speech;
}

export function formatDepartureNote(reason: MascotDepartureReason, messages: Messages): string {
  return messages.mascot.departure[reason].note;
}

export function formatDepartureTag(reason: MascotDepartureReason, messages: Messages): string {
  return messages.mascot.departure[reason].tag;
}

export function formatReturnSpeech(reason: MascotReturnReason, messages: Messages): string {
  return messages.mascot.returnHome[reason].speech;
}

export function formatReturnLandedNote(reason: MascotReturnReason, messages: Messages): string {
  return messages.mascot.returnHome[reason].landedNote;
}
