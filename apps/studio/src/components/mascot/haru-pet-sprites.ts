import petDockSide from '../../assets/mascot/haru/pet-dock-side.webp';
import petDockTop from '../../assets/mascot/haru/pet-dock-top.webp';
import petDrag from '../../assets/mascot/haru/pet-drag.webp';
import petGuardFocus from '../../assets/mascot/haru/pet-guard-focus.webp';
import petHappyTap from '../../assets/mascot/haru/pet-happy-tap.webp';
import petIdle from '../../assets/mascot/haru/pet-idle.webp';
import petListen from '../../assets/mascot/haru/pet-listen.webp';
import petMuteShush from '../../assets/mascot/haru/pet-mute-shush.webp';
import petSitSleep from '../../assets/mascot/haru/pet-sit-sleep.webp';
import type { MascotPose } from './mascot-art-palettes';
import type { PersonaPetSpritePack } from './persona-sprites';

const HARU_PET_SPRITES: Record<MascotPose, string> = {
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

/** 旗舰角色「樱羽·小晴」11 姿态透明 WebP 精灵包（按需动态加载，默认不进入首屏包体）。 */
export const HARU_PET_SPRITE_PACK: PersonaPetSpritePack = {
  sprites: HARU_PET_SPRITES,
  entrance: [petHappyTap, petIdle],
  deferred: [petListen, petDockTop, petDockSide, petDrag, petMuteShush, petGuardFocus, petSitSleep],
};
