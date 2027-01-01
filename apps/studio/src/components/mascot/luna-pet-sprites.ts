import dockSide from '../../assets/mascot/luna/pet-dock-side.webp';
import dockTop from '../../assets/mascot/luna/pet-dock-top.webp';
import drag from '../../assets/mascot/luna/pet-drag.webp';
import guardFocus from '../../assets/mascot/luna/pet-guard-focus.webp';
import happyTap from '../../assets/mascot/luna/pet-happy-tap.webp';
import idle from '../../assets/mascot/luna/pet-idle.webp';
import listen from '../../assets/mascot/luna/pet-listen.webp';
import muteShush from '../../assets/mascot/luna/pet-mute-shush.webp';
import sitSleep from '../../assets/mascot/luna/pet-sit-sleep.webp';
import { buildPersonaSpritePack } from './persona-sprites';

export const LUNA_PET_SPRITE_PACK = buildPersonaSpritePack({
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
