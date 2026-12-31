import type { MascotExpression, MascotPersonaId, StudioThemeId } from '../../lib/types';

/** 完整 11 种精致联动姿态（覆盖主窗半身立绘与桌面桌宠全生态）。 */
export type MascotPose =
  | 'idle'
  | 'walk'
  | 'listen_groove'
  | 'dock_top'
  | 'dock_side'
  | 'drag_dangle'
  | 'happy_tap'
  | 'mute_shush'
  | 'guard_focus'
  | 'sit_sleep'
  | 'wave_bye';

export type MascotVariant = 'portrait' | 'pet';

export type MascotFacing = 'left' | 'right';

export interface AnimePersonaPalette {
  /** 开心微点缀爱心色。 */
  blush: string;
  /** 深夜休眠微月光色。 */
  broochGlow: string;
  /** 默认主题光环色（未绑定外部输入源 LED 时兜底）。 */
  defaultLedHex: string;
}

export const ANIME_PERSONA_PALETTES: Record<MascotPersonaId, AnimePersonaPalette> = {
  mia: {
    blush: '#ff9ebb',
    broochGlow: '#fde68a',
    defaultLedHex: '#38bdf8',
  },
  haru: {
    blush: '#ff85a8',
    broochGlow: '#fef08a',
    defaultLedHex: '#f472b6',
  },
  luna: {
    blush: '#f594c9',
    broochGlow: '#fde68a',
    defaultLedHex: '#e879f9',
  },
};

export interface ThemeAuraPalette {
  backdropFrom: string;
  backdropTo: string;
  ringPrimary: string;
  ringSecondary: string;
  sparkle: string;
  isOverdrive: boolean;
}

export const THEME_AURA_PALETTES: Record<StudioThemeId, ThemeAuraPalette> = {
  'starlight-monitor': {
    backdropFrom: 'rgba(56, 189, 248, 0.22)',
    backdropTo: 'rgba(99, 102, 241, 0.06)',
    ringPrimary: '#38bdf8',
    ringSecondary: '#818cf8',
    sparkle: '#bae6fd',
    isOverdrive: false,
  },
  'sakura-sky': {
    backdropFrom: 'rgba(244, 114, 182, 0.2)',
    backdropTo: 'rgba(56, 189, 248, 0.08)',
    ringPrimary: '#f472b6',
    ringSecondary: '#38bdf8',
    sparkle: '#fbcfe8',
    isOverdrive: false,
  },
  'vdsf-overdrive': {
    backdropFrom: 'rgba(232, 121, 249, 0.28)',
    backdropTo: 'rgba(34, 211, 238, 0.1)',
    ringPrimary: '#22d3ee',
    ringSecondary: '#e879f9',
    sparkle: '#f0abfc',
    isOverdrive: true,
  },
};

/** 将设备派生表情映射为默认 11 态联动姿态（显式传入 `pose` 时优先使用显式姿态）。 */
export function resolvePoseFromExpression(expression: MascotExpression): MascotPose {
  switch (expression) {
    case 'happy_tap':
      return 'happy_tap';
    case 'listening':
    case 'secret_overdrive':
      return 'listen_groove';
    case 'muted':
      return 'mute_shush';
    case 'guarding_flash':
    case 'ota_escort':
      return 'guard_focus';
    case 'night_owl':
      return 'sit_sleep';
    case 'tuning':
    case 'monitoring':
    case 'calm':
      return 'idle';
  }
}

export function clampGazeOffset(value: number, maxPx = 2.2): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(-maxPx, Math.min(maxPx, value));
}
