import haruPortraitHappy from '../../assets/mascot/haru/portrait-happy.webp';
import haruPortraitIdle from '../../assets/mascot/haru/portrait-idle.webp';
import lunaPortraitHappy from '../../assets/mascot/luna/portrait-happy.webp';
import lunaPortraitIdle from '../../assets/mascot/luna/portrait-idle.webp';
import miaPetDockSide from '../../assets/mascot/mia/pet-dock-side.webp';
import miaPetDockTop from '../../assets/mascot/mia/pet-dock-top.webp';
import miaPetDrag from '../../assets/mascot/mia/pet-drag.webp';
import miaPetGuardFocus from '../../assets/mascot/mia/pet-guard-focus.webp';
import miaPetHappyTap from '../../assets/mascot/mia/pet-happy-tap.webp';
import miaPetIdle from '../../assets/mascot/mia/pet-idle.webp';
import miaPetListen from '../../assets/mascot/mia/pet-listen.webp';
import miaPetMuteShush from '../../assets/mascot/mia/pet-mute-shush.webp';
import miaPetSitSleep from '../../assets/mascot/mia/pet-sit-sleep.webp';
import miaPortraitHappy from '../../assets/mascot/mia/portrait-happy.webp';
import miaPortraitIdle from '../../assets/mascot/mia/portrait-idle.webp';
import type { MascotExpression, MascotPersonaId } from '../../lib/types';
import type { MascotPose } from './mascot-art-palettes';

export interface PersonaPortraitSprites {
  readonly idle: string;
  readonly happy: string;
}

export interface PersonaPetSpritePack {
  readonly sprites: Record<MascotPose, string>;
  /** 首次跃出入场必需的关键 2 帧（挥手起跳 + 站立待机），在显窗握手前优先异步解码。 */
  readonly entrance: readonly [string, string];
  /** 其余 7 张姿态精灵：在入场落稳后的空闲切片中按需逐张解码，避免首次召唤阻塞主线程。 */
  readonly deferred: readonly string[];
}

/** 三位原创旗舰角色的侧栏与定制弹窗半身精绘 WebP 精灵表（320×320 透明 RGBA，随主窗立即可用）。 */
export const PERSONA_PORTRAIT_SPRITES: Record<MascotPersonaId, PersonaPortraitSprites> = {
  mia: {
    idle: miaPortraitIdle,
    happy: miaPortraitHappy,
  },
  haru: {
    idle: haruPortraitIdle,
    happy: haruPortraitHappy,
  },
  luna: {
    idle: lunaPortraitIdle,
    happy: lunaPortraitHappy,
  },
};

export interface PersonaPetRawAssets {
  readonly idle: string;
  readonly listen: string;
  readonly dockTop: string;
  readonly dockSide: string;
  readonly drag: string;
  readonly happyTap: string;
  readonly muteShush: string;
  readonly guardFocus: string;
  readonly sitSleep: string;
}

/** 统一装配角色 11 姿态精灵包，避免各角色清单重复声明映射与首帧/延迟分组。 */
export function buildPersonaSpritePack(assets: PersonaPetRawAssets): PersonaPetSpritePack {
  return {
    sprites: {
      idle: assets.idle,
      walk: assets.idle,
      listen_groove: assets.listen,
      dock_top: assets.dockTop,
      dock_side: assets.dockSide,
      drag_dangle: assets.drag,
      happy_tap: assets.happyTap,
      mute_shush: assets.muteShush,
      guard_focus: assets.guardFocus,
      sit_sleep: assets.sitSleep,
      wave_bye: assets.happyTap,
    },
    entrance: [assets.happyTap, assets.idle],
    deferred: [
      assets.listen,
      assets.dockTop,
      assets.dockSide,
      assets.drag,
      assets.muteShush,
      assets.guardFocus,
      assets.sitSleep,
    ],
  };
}

export const MIA_PET_SPRITE_PACK: PersonaPetSpritePack = buildPersonaSpritePack({
  idle: miaPetIdle,
  listen: miaPetListen,
  dockTop: miaPetDockTop,
  dockSide: miaPetDockSide,
  drag: miaPetDrag,
  happyTap: miaPetHappyTap,
  muteShush: miaPetMuteShush,
  guardFocus: miaPetGuardFocus,
  sitSleep: miaPetSitSleep,
});

export const MIA_PET_SPRITES: Record<MascotPose, string> = MIA_PET_SPRITE_PACK.sprites;
export const MIA_ENTRANCE_SPRITES: readonly [string, string] = MIA_PET_SPRITE_PACK.entrance;
export const MIA_DEFERRED_PET_SPRITES: readonly string[] = MIA_PET_SPRITE_PACK.deferred;

type PersonaPetLoader = () => Promise<PersonaPetSpritePack>;

/** 正交按角色懒加载注册表：新增角色仅增 1 个 `*-pet-sprites.ts` + 1 行动态导入。 */
const PERSONA_PET_LOADERS: Record<MascotPersonaId, PersonaPetLoader> = {
  mia: () => Promise.resolve(MIA_PET_SPRITE_PACK),
  haru: () => import('./haru-pet-sprites').then((mod) => mod.HARU_PET_SPRITE_PACK),
  luna: () => import('./luna-pet-sprites').then((mod) => mod.LUNA_PET_SPRITE_PACK),
};

const resolvedPetPackCache = new Map<MascotPersonaId, PersonaPetSpritePack>([
  ['mia', MIA_PET_SPRITE_PACK],
]);
const pendingPetPackLoads = new Map<MascotPersonaId, Promise<PersonaPetSpritePack>>();

/** 同步读取已缓存的角色桌宠精灵包；默认角色 `mia` 始终命中，非默认角色首次加载前返回 `null`。 */
export function getCachedPersonaPetSprites(persona: MascotPersonaId): PersonaPetSpritePack | null {
  return resolvedPetPackCache.get(persona) ?? null;
}

/** 异步按需加载指定角色的 11 姿态桌宠精灵包，并发调用自动合并并写入同步缓存。 */
export function loadPersonaPetSprites(persona: MascotPersonaId): Promise<PersonaPetSpritePack> {
  const cached = resolvedPetPackCache.get(persona);
  if (cached) return Promise.resolve(cached);

  const inFlight = pendingPetPackLoads.get(persona);
  if (inFlight) return inFlight;

  const loadPromise = PERSONA_PET_LOADERS[persona]()
    .then((pack) => {
      resolvedPetPackCache.set(persona, pack);
      pendingPetPackLoads.delete(persona);
      return pack;
    })
    .catch((err) => {
      pendingPetPackLoads.delete(persona);
      throw err;
    });

  pendingPetPackLoads.set(persona, loadPromise);
  return loadPromise;
}

/** 依据角色、姿态、情绪与点击反馈解析侧栏立绘帧。 */
export function resolvePersonaPortraitSprite(
  persona: MascotPersonaId,
  pose: MascotPose,
  expression: MascotExpression,
  tapped: boolean,
): string {
  const pair = PERSONA_PORTRAIT_SPRITES[persona];
  if (tapped || pose === 'happy_tap' || pose === 'wave_bye' || expression === 'happy_tap') {
    return pair.happy;
  }
  return pair.idle;
}
