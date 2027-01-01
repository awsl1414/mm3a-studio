import { clampPreGainDb, DEFAULT_PEQ_FREQS_HZ, PEQ_LIMITS } from '../constants';
import type {
  PeqBand,
  StashedEqPreset,
  StorageCustomTargetCurveDto,
  StoragePeqProfileDto,
  TargetCurveItem,
  WorkspacePeqBand,
} from '../types';

export interface WorkbenchCurveVisibility {
  original: boolean;
  equalized: boolean;
  peqOnly: boolean;
  target: boolean;
  stash: boolean;
  selectedBand: boolean;
}

export type WorkbenchBandPatch = Partial<
  Pick<WorkspacePeqBand, 'freq_hz' | 'q' | 'gain_db' | 'filter_type' | 'enabled'>
>;

export interface HardwarePeqPayload {
  bands: PeqBand[];
  preGainDb: number;
  truncatedCount: number;
}

export interface CommunityPeqPayload {
  ok: boolean;
  bands: PeqBand[];
  preGainDb: number;
  exceededActiveCount: number;
}

export type ChannelStripBankId = 'bank1' | 'bank2';

/** 多段推子台分组归属：段索引 `0..8` 归入 Bank 1–9，`9..17` 归入 Bank 10–18。 */
export const CHANNEL_STRIP_BANK_SIZE = 9;

export function resolveChannelStripBank(selectedIndex: number): ChannelStripBankId {
  return selectedIndex >= CHANNEL_STRIP_BANK_SIZE ? 'bank2' : 'bank1';
}

export interface PreviewSourceMeta {
  title: string;
  author?: string | null;
  summary?: string | null;
  presetId?: string | null;
}

let bandIdCounter = 0;

export function nextBandId(): string {
  bandIdCounter += 1;
  return `wb-band-${bandIdCounter}`;
}

export function clampFreqHz(freq: number): number {
  if (!Number.isFinite(freq)) return DEFAULT_PEQ_FREQS_HZ[0];
  return Math.round(Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freq)));
}

export function clampQ(q: number): number {
  if (!Number.isFinite(q)) return 1.0;
  const clamped = Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, q));
  return Math.round(clamped * 1000) / 1000;
}

export function clampGainDb(gain: number): number {
  if (!Number.isFinite(gain)) return 0.0;
  const clamped = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, gain));
  return Math.round(clamped * 10) / 10;
}

export function cloneWorkspaceBands(bands: readonly WorkspacePeqBand[]): WorkspacePeqBand[] {
  return bands.map((band, index) => ({
    ...band,
    index,
  }));
}

export function toWorkspaceBands(
  bands: readonly (PeqBand & { id?: string; enabled?: boolean })[],
): WorkspacePeqBand[] {
  const limited = bands.slice(0, PEQ_LIMITS.WORKBENCH_MAX_BANDS);
  return limited.map((band, index) => ({
    id: typeof band.id === 'string' && band.id.length > 0 ? band.id : nextBandId(),
    index,
    freq_hz: clampFreqHz(band.freq_hz),
    q: clampQ(band.q),
    gain_db: clampGainDb(band.gain_db),
    filter_type: band.filter_type,
    enabled: band.enabled ?? band.filter_type !== 'Off',
  }));
}

export function toWorkspaceBandsPreservingIds(
  bands: readonly (PeqBand & { id?: string; enabled?: boolean })[],
  existing: readonly WorkspacePeqBand[],
): WorkspacePeqBand[] {
  const limited = bands.slice(0, PEQ_LIMITS.WORKBENCH_MAX_BANDS);
  return limited.map((band, index) => ({
    id:
      typeof band.id === 'string' && band.id.length > 0
        ? band.id
        : (existing[index]?.id ?? nextBandId()),
    index,
    freq_hz: clampFreqHz(band.freq_hz),
    q: clampQ(band.q),
    gain_db: clampGainDb(band.gain_db),
    filter_type: band.filter_type,
    enabled: band.enabled ?? band.filter_type !== 'Off',
  }));
}

export function isEffectivelyOffBand(band: WorkspacePeqBand | undefined): boolean {
  return !band?.enabled || band.filter_type === 'Off';
}

export function trimTrailingExtendedOffBands<T extends PeqBand & { enabled?: boolean }>(
  bands: readonly T[],
): T[] {
  const limited = bands.slice(0, PEQ_LIMITS.WORKBENCH_MAX_BANDS);
  let end = limited.length;
  while (end > PEQ_LIMITS.BAND_COUNT) {
    const tail = limited[end - 1];
    if (!tail || tail.filter_type === 'Off' || tail.enabled === false) {
      end -= 1;
    } else {
      break;
    }
  }
  return limited.slice(0, end);
}

export function bandsEqual(
  a: readonly WorkspacePeqBand[],
  b: readonly WorkspacePeqBand[],
): boolean {
  const maxLen = Math.max(a.length, b.length);
  for (let i = 0; i < maxLen; i++) {
    const ba = a[i];
    const bb = b[i];
    const aOff = isEffectivelyOffBand(ba);
    const bOff = isEffectivelyOffBand(bb);
    if (aOff && bOff) {
      continue;
    }
    if (aOff !== bOff || !ba || !bb) {
      return false;
    }
    if (
      ba.filter_type !== bb.filter_type ||
      Math.abs(ba.freq_hz - bb.freq_hz) > 0.5 ||
      Math.abs(ba.q - bb.q) > 0.005 ||
      Math.abs(ba.gain_db - bb.gain_db) > 0.02
    ) {
      return false;
    }
  }
  return true;
}

export function stashToStorageDto(entry: StashedEqPreset, sortOrder: number): StoragePeqProfileDto {
  const ts = Date.parse(entry.createdAt);
  const now = Number.isFinite(ts) ? ts : Date.now();
  return {
    id: entry.id,
    kind: 'stash',
    name: entry.name.slice(0, 64),
    sourceKind: 'custom',
    sourceId: null,
    bandCount: entry.bands.length,
    preGainDb: clampPreGainDb(entry.preGainDb),
    bands: entry.bands.map((band, index) => ({
      index,
      freqHz: clampFreqHz(band.freq_hz),
      q: clampQ(band.q),
      gainDb: clampGainDb(band.gain_db),
      filterType: band.filter_type,
      enabled: band.enabled,
    })),
    tags: [],
    sortOrder,
    isPinnedConsole: false,
    createdAt: now,
    updatedAt: now,
  };
}

export function stashFromStorageDto(dto: StoragePeqProfileDto): StashedEqPreset {
  return {
    id: dto.id,
    name: dto.name,
    createdAt: new Date(dto.createdAt || Date.now()).toISOString(),
    preGainDb: clampPreGainDb(dto.preGainDb),
    bands: toWorkspaceBands(
      dto.bands.map((b, index) => ({
        index,
        freq_hz: b.freqHz,
        q: b.q,
        gain_db: b.gainDb,
        filter_type: b.filterType,
        enabled: b.enabled,
      })),
    ),
  };
}

export function targetCurveToStorageDto(item: TargetCurveItem): StorageCustomTargetCurveDto {
  const now = Date.now();
  return {
    id: item.id,
    name: item.name.slice(0, 64),
    points: item.points.map((p) => ({ freqHz: p.freqHz, splDb: p.splDb })),
    tags: [...(item.tags ?? ['Custom'])],
    sourceNote: '',
    createdAt: now,
    updatedAt: now,
  };
}

export function targetCurveFromStorageDto(
  dto: StorageCustomTargetCurveDto,
): TargetCurveItem | null {
  if (!dto.id.trim() || !dto.name.trim() || dto.points.length < 2) return null;
  return {
    id: dto.id,
    name: dto.name,
    group: 'mine',
    points: dto.points.map((p) => ({ freqHz: p.freqHz, splDb: p.splDb })),
    tags: dto.tags.length > 0 ? [...dto.tags] : ['Custom'],
  };
}
