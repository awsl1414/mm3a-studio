import type { MascotExpression, MascotPersonaId, StudioThemeId } from '../../lib/types';

/** 完整 11 种精致联动姿态（覆盖主窗半身立绘与 3 头身桌面桌宠全生态）。 */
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
  /** 柔和细色线（0.55–0.9px，绝不使用粗黑硬描边）。 */
  line: string;
  lineSoft: string;
  /** 肌肤与光影层次。 */
  skinLight: string;
  skinBase: string;
  skinShadow: string;
  blush: string;
  lip: string;
  /** 多层通透发色渐变（银白→冰蓝 / 暖樱粉 / 星紫夜航）。 */
  hairTop: string;
  hairMid: string;
  hairTip: string;
  hairShadow: string;
  hairHighlight: string;
  hairRim: string;
  /** 宝石星眸多层虹膜。 */
  eyeUpper: string;
  eyeMid: string;
  eyeLower: string;
  eyePupil: string;
  eyeCrescent: string;
  eyeLash: string;
  /** 水手领声学研究所短外套与配饰。 */
  jacketMain: string;
  jacketShadow: string;
  collarBase: string;
  collarStripe: string;
  ribbon: string;
  ribbonShadow: string;
  skirtMain: string;
  skirtShadow: string;
  broochGold: string;
  broochGlow: string;
  sockMain: string;
  sockStripe: string;
  shoeMain: string;
  /** 银白流线型监听头戴耳机。 */
  hpShellLight: string;
  hpShellShade: string;
  hpCushion: string;
  hpMetal: string;
  /** 默认主题光环色（未绑定外部输入源 LED 时兜底）。 */
  defaultLedHex: string;
}

export const ANIME_PERSONA_PALETTES: Record<MascotPersonaId, AnimePersonaPalette> = {
  mia: {
    line: '#45548c',
    lineSoft: '#6d7db3',
    skinLight: '#fff8f4',
    skinBase: '#ffeae0',
    skinShadow: '#ebc4ba',
    blush: '#ff9ebb',
    lip: '#e7879a',
    hairTop: '#f6fbff',
    hairMid: '#cde6ff',
    hairTip: '#7ec4ff',
    hairShadow: '#7b9be0',
    hairHighlight: '#ffffff',
    hairRim: '#99f6ff',
    eyeUpper: '#1d3678',
    eyeMid: '#3898f8',
    eyeLower: '#9ee9ff',
    eyePupil: '#142050',
    eyeCrescent: '#e4fbff',
    eyeLash: '#263469',
    jacketMain: '#28365c',
    jacketShadow: '#1a2442',
    collarBase: '#f4f8ff',
    collarStripe: '#56c2ff',
    ribbon: '#38bdf8',
    ribbonShadow: '#1d7ed6',
    skirtMain: '#233157',
    skirtShadow: '#17213e',
    broochGold: '#f59e0b',
    broochGlow: '#fde68a',
    sockMain: '#f5f8ff',
    sockStripe: '#56c2ff',
    shoeMain: '#2a3554',
    hpShellLight: '#f8fbff',
    hpShellShade: '#cad7ed',
    hpCushion: '#303e62',
    hpMetal: '#9bb1d6',
    defaultLedHex: '#38bdf8',
  },
  haru: {
    line: '#8a4a63',
    lineSoft: '#b2708a',
    skinLight: '#fff8f4',
    skinBase: '#ffe8de',
    skinShadow: '#ebbdb4',
    blush: '#ff85a8',
    lip: '#e57792',
    hairTop: '#fff1f6',
    hairMid: '#ffc1d7',
    hairTip: '#f58ab3',
    hairShadow: '#d66e98',
    hairHighlight: '#fffafc',
    hairRim: '#ffe8a3',
    eyeUpper: '#6b1d45',
    eyeMid: '#e64d84',
    eyeLower: '#ffb3cf',
    eyePupil: '#46102c',
    eyeCrescent: '#fff0f7',
    eyeLash: '#5c213e',
    jacketMain: '#fff7fa',
    jacketShadow: '#f2dae4',
    collarBase: '#ffe3ee',
    collarStripe: '#f472b6',
    ribbon: '#fb7185',
    ribbonShadow: '#be185d',
    skirtMain: '#8c3d62',
    skirtShadow: '#682847',
    broochGold: '#f59e0b',
    broochGlow: '#fef08a',
    sockMain: '#fff8fb',
    sockStripe: '#f472b6',
    shoeMain: '#6e3450',
    hpShellLight: '#fff9fc',
    hpShellShade: '#ecd2df',
    hpCushion: '#6f3c56',
    hpMetal: '#d9a4bd',
    defaultLedHex: '#f472b6',
  },
  luna: {
    line: '#45347d',
    lineSoft: '#6d5aa8',
    skinLight: '#fcf6ff',
    skinBase: '#f7e5ee',
    skinShadow: '#d8b7d0',
    blush: '#f594c9',
    lip: '#d678a7',
    hairTop: '#ece6ff',
    hairMid: '#a78bfa',
    hairTip: '#5b42b8',
    hairShadow: '#4a3296',
    hairHighlight: '#f7f3ff',
    hairRim: '#67e8f9',
    eyeUpper: '#2f1666',
    eyeMid: '#9333ea',
    eyeLower: '#67e8f9',
    eyePupil: '#1c0c42',
    eyeCrescent: '#e0faff',
    eyeLash: '#2e1c5c',
    jacketMain: '#241b45',
    jacketShadow: '#16102d',
    collarBase: '#ebe6ff',
    collarStripe: '#22d3ee',
    ribbon: '#e879f9',
    ribbonShadow: '#a21caf',
    skirtMain: '#1f163b',
    skirtShadow: '#140e28',
    broochGold: '#f59e0b',
    broochGlow: '#fde68a',
    sockMain: '#22193d',
    sockStripe: '#22d3ee',
    shoeMain: '#1a1330',
    hpShellLight: '#ebe7fa',
    hpShellShade: '#b8aedb',
    hpCushion: '#35275e',
    hpMetal: '#8b7cc2',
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
