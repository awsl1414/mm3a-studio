import dockSide from '../../assets/mascot/haru/pet-dock-side.webp';
import dockTop from '../../assets/mascot/haru/pet-dock-top.webp';
import drag from '../../assets/mascot/haru/pet-drag.webp';
import guardFocus from '../../assets/mascot/haru/pet-guard-focus.webp';
import happyTap from '../../assets/mascot/haru/pet-happy-tap.webp';
import idle from '../../assets/mascot/haru/pet-idle.webp';
import listen from '../../assets/mascot/haru/pet-listen.webp';
import muteShush from '../../assets/mascot/haru/pet-mute-shush.webp';
import sitSleep from '../../assets/mascot/haru/pet-sit-sleep.webp';
import { buildPersonaSpritePack } from './persona-sprites';

export const HARU_PET_SPRITE_PACK = buildPersonaSpritePack({
  idle,
  listen,
  dockTop,
  dockSide,
  drag,
  happyTap,
  muteShush,
  guardFocus,
  sitSleep,
});
