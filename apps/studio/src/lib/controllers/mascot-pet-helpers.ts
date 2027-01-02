import type { MascotPose } from '../../components/mascot/mascot-art-palettes';

export const MASCOT_STAGE_WIDTH = 260;
export const MASCOT_STAGE_HEIGHT = 280;

export const DRAG_THRESHOLD_PX = 5;
export const BUBBLE_AUTO_HIDE_MS = 3_600;
export const MACHINE_TICK_MS = 100;
export const LANDING_PORTAL_MS = 560;
export const ENTRANCE_SETTLE_MS = 360;
export const ENTRANCE_REDUCED_SETTLE_MS = 200;
export const RETURN_HOME_SETTLE_FALLBACK_MS = 480;

export type ParticleBurstKind = 'notes' | 'sparkles' | 'hearts' | 'twirl_notes';

export interface Particle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  maxLife: number;
  size: number;
  glyph: string;
  color: string;
}

export interface PointerDragSession {
  startClientX: number;
  startClientY: number;
  startScreenX: number;
  startScreenY: number;
  startWinX: number;
  startWinY: number;
  lastScreenX: number;
  lastMoveTs: number;
  dragging: boolean;
}

export function mapAiPoseToPetPose(suggestedPose: string | null | undefined): MascotPose | null {
  switch (suggestedPose) {
    case 'sparkle':
    case 'happy':
      return 'happy_tap';
    case 'listen':
    case 'groove':
      return 'listen_groove';
    case 'sleepy':
      return 'sit_sleep';
    case 'guard':
      return 'guard_focus';
    default:
      return null;
  }
}
