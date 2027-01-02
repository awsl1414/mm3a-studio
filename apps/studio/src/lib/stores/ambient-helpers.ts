import type { BurstVariant } from '../ambient-effects-engine';
import type { ExtendedSecretKeywordId } from '../easter-eggs';
import {
  easterEggShowRegistry,
  type LegacyDropKind,
  type PropArtworkId,
  type PropTrajectory,
  type ShowAct,
  type ShowCategory,
  type ShowId,
} from '../easter-eggs/index';
import type { FestivalId, SecretKeywordId, StorageKvNamespace } from '../types';
import type { LogsStore } from './logs.svelte';
import type { ThemeStore } from './theme.svelte';

export type FallingDropKind = LegacyDropKind;

export interface FallingDropItem {
  id: string;
  festivalId: FestivalId;
  kind: FallingDropKind;
  artworkId: PropArtworkId;
  trajectory: PropTrajectory;
  sizePx: number;
  xPct: number;
  startYPct: number;
  driftSeed: number;
  durationMs: number;
  quoteIndex: number;
  wobbleSnap?: boolean;
}

export interface PendingAmbientBurst {
  seq: number;
  x?: number;
  y?: number;
  variant: BurstVariant;
  festival?: FestivalId | null;
}

export interface ActiveShowState {
  seq: number;
  showId: ShowId;
  festivalId: FestivalId | null;
  category: ShowCategory;
  act: ShowAct;
  durationMs: number;
  accentHex: string;
  triggerSource: 'manual' | 'keyword' | 'invite' | 'auto-daily' | 'interactive';
}

export interface PendingFestivalInvite {
  festivalId: FestivalId;
  dayKey: string;
  accentHex: string;
}

export interface PendingTheaterCommand {
  seq: number;
  kind: 'start' | 'stop' | 'prop-burst';
  showId?: ShowId;
  x?: number;
  y?: number;
}

export interface CommemorativeCardState {
  seq: number;
  source: 'prop' | 'badge' | 'keyword' | 'overdrive';
  showId: ShowId | null;
  festivalId: FestivalId | null;
  artworkId: PropArtworkId | null;
  quoteIndex: number | null;
  keyword: ExtendedSecretKeywordId | null;
  openedDropCount: number;
  accentHex: string;
}

export interface OpenedDropResult {
  dropId: string;
  festivalId: FestivalId;
  kind: FallingDropKind;
  artworkId: PropArtworkId;
  quoteIndex: number;
  openedDropCount: number;
  triggerMascotHappy: true;
}

export interface AmbientStoreOptions {
  themeStore?: ThemeStore;
  logs?: LogsStore;
  nowProvider?: () => Date;
  rng?: () => number;
  onDropOpened?: (result: OpenedDropResult) => void;
  onSecretKeyword?: (keyword: SecretKeywordId) => void;
  onExtendedSecretKeyword?: (keyword: ExtendedSecretKeywordId) => void;
}

export const KV_KEY_FESTIVAL_INVITE_SEEN_DAY = 'ambient.festival_invite_seen_day';
export const KV_NAMESPACE_FESTIVAL_INVITE: StorageKvNamespace = 'theme';
export const DEFAULT_FESTIVAL_DURATION_SEC = 7.5;
export const DEFAULT_DROP_SHOWER_COUNT = 5;
export const MAX_ACTIVE_FALLING_DROPS = 12;
export const DROP_EXPIRY_GRACE_MS = 450;
export const CARD_AUTO_DISMISS_MS = 5_200;
export const EDGE_SAFE_LEFT_MIN_PCT = 5;
export const EDGE_SAFE_LEFT_MAX_PCT = 16;
export const EDGE_SAFE_RIGHT_MIN_PCT = 84;
export const EDGE_SAFE_RIGHT_MAX_PCT = 95;

export function formatNaturalDayKey(now: Date, festivalId: FestivalId): string {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}:${festivalId}`;
}

/** 返回指定节日对应的兼容掉落物类型池（单一真相源委托给剧场插件注册表）。 */
export function dropKindsForFestival(festivalId: FestivalId): readonly FallingDropKind[] {
  const plugin = easterEggShowRegistry.getFestival(festivalId);
  if (!plugin || plugin.propPool.length === 0) {
    return ['gift'];
  }
  const seen = new Set<FallingDropKind>();
  const list: FallingDropKind[] = [];
  for (const spec of plugin.propPool) {
    if (!seen.has(spec.legacyKind)) {
      seen.add(spec.legacyKind);
      list.push(spec.legacyKind);
    }
  }
  return list;
}
