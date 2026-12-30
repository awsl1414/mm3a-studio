import petDockSide from '../../assets/mascot/mia/pet-dock-side.webp';
import petDockTop from '../../assets/mascot/mia/pet-dock-top.webp';
import petDrag from '../../assets/mascot/mia/pet-drag.webp';
import petGuardFocus from '../../assets/mascot/mia/pet-guard-focus.webp';
import petHappyTap from '../../assets/mascot/mia/pet-happy-tap.webp';
import petIdle from '../../assets/mascot/mia/pet-idle.webp';
import petListen from '../../assets/mascot/mia/pet-listen.webp';
import petMuteShush from '../../assets/mascot/mia/pet-mute-shush.webp';
import petSitSleep from '../../assets/mascot/mia/pet-sit-sleep.webp';
import portraitHappy from '../../assets/mascot/mia/portrait-happy.webp';
import portraitIdle from '../../assets/mascot/mia/portrait-idle.webp';
import type { MascotExpression } from '../../lib/types';
import type { MascotPose } from './mascot-art-palettes';

/** 原创旗舰角色「星月·米娅」侧栏半身精绘 WebP 精灵表（320×320 透明 RGBA）。 */
export const MIA_PORTRAIT_SPRITES = {
  idle: portraitIdle,
  happy: portraitHappy,
} as const;

/**
 * 原创旗舰角色「星月·米娅」11 种联动姿态全身/探头 WebP 精灵表（420×420 透明 RGBA）。
 * - `walk` 复用 `pet-idle` 并叠加 2.5D 轻快步频起伏、微倾与镜像翻转；
 * - `wave_bye` 复用 `pet-happy-tap` 呈现轻快道别态。
 */
export const MIA_PET_SPRITES: Record<MascotPose, string> = {
  idle: petIdle,
  walk: petIdle,
  listen_groove: petListen,
  dock_top: petDockTop,
  dock_side: petDockSide,
  drag_dangle: petDrag,
  happy_tap: petHappyTap,
  mute_shush: petMuteShush,
  guard_focus: petGuardFocus,
  sit_sleep: petSitSleep,
  wave_bye: petHappyTap,
};

/** 首次跃出入场必需的关键 2 帧（挥手起跳 + 站立待机），在显窗握手前优先异步解码。 */
export const MIA_ENTRANCE_SPRITES: readonly string[] = [petHappyTap, petIdle];

/** 其余 7 张姿态精灵：在入场动画落稳后的空闲切片中按需逐张解码，避免首次召唤阻塞主线程。 */
export const MIA_DEFERRED_PET_SPRITES: readonly string[] = [
  petListen,
  petDockTop,
  petDockSide,
  petDrag,
  petMuteShush,
  petGuardFocus,
  petSitSleep,
];

/** 依据当前姿态、情绪与点击反馈解析米娅侧栏立绘帧。 */
export function resolveMiaPortraitSprite(
  pose: MascotPose,
  expression: MascotExpression,
  tapped: boolean,
): string {
  if (tapped || pose === 'happy_tap' || pose === 'wave_bye' || expression === 'happy_tap') {
    return MIA_PORTRAIT_SPRITES.happy;
  }
  return MIA_PORTRAIT_SPRITES.idle;
}
