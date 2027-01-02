import { clampPreGainDb, createBypassPeqBand, createFlatPeqBands, PEQ_LIMITS } from '../constants';
import { recommendedPreGainDb } from '../peq-math';
import type {
  ActionNotice,
  CommandError,
  EqPreset,
  FilterType,
  PeqBand,
  StoragePeqProfileDto,
  StoredPeqBandDto,
} from '../types';
import type { LogsStore } from './logs.svelte';

export const QUICK_PEQ_MAX_ITEMS = 12;
export const QUICK_PEQ_NAME_MAX_LEN = 40;

export type QuickPeqSourceKind = 'custom' | 'curated' | 'community';

export interface QuickPeqProfile {
  id: string;
  name: string;
  sourceKind: QuickPeqSourceKind;
  /** 关联原始预设 ID（如 MM3A 专属预设 id 或社区 preset.id），用于去重和状态回显。 */
  sourceId: string | null;
  preGainDb: number;
  bands: PeqBand[];
  createdAt: string;
  updatedAt: string;
}

export interface CreateQuickPeqInput {
  name: string;
  bands: readonly (PeqBand & { enabled?: boolean })[];
  preGainDb: number;
  sourceKind?: QuickPeqSourceKind;
  sourceId?: string | null;
  /** 重名时自动追加序号去重（用于从预设库/社区一键固定）。 */
  autoDisambiguateName?: boolean;
  /** 可选目标段数上限（8 或 18）；缺省时按当前硬件能力上限规范化。 */
  maxBands?: number;
}

export interface QuickPeqStoreOptions {
  getHardwareBandLimit?: () => number;
  canWritePeqHardware?: () => boolean;
  isOtaLocked?: () => boolean;
  getSampleRateHz?: () => number;
  getPersistMode?: () => 'temporary' | 'persistent';
  applyPeqBands?: (bands: PeqBand[], preGainDb: number, persist: boolean) => Promise<boolean>;
  onNotice?: (notice: ActionNotice) => void;
  onError?: (err: CommandError) => void;
  logs?: LogsStore;
}

export interface QuickPeqApplyDeps {
  canWritePeqHardware: boolean;
  isOtaLocked?: boolean;
  hardwareBandLimit?: number;
  sampleRateHz: number;
  persistMode: 'temporary' | 'persistent';
  applyPeqBands: (bands: PeqBand[], preGainDb: number, persist: boolean) => Promise<boolean>;
  setActiveQuickPeqId: (id: string) => void;
  notify: (notice: ActionNotice) => void;
  openInWorkbench: (profile: QuickPeqProfile) => void;
  onBandLimitExceeded?: (profile: QuickPeqProfile, hardwareBandLimit: number) => void;
}

export type QuickPeqErrorReason = 'empty_name' | 'duplicate_name' | 'limit_reached' | 'not_found';

export type QuickPeqMutationResult =
  | {
      ok: true;
      profile: QuickPeqProfile;
      alreadyPinned?: boolean;
    }
  | {
      ok: false;
      reason: QuickPeqErrorReason;
    };

const VALID_FILTER_TYPES: ReadonlySet<FilterType> = new Set<FilterType>([
  'Off',
  'LowShelf',
  'Peaking',
  'HighShelf',
  'LowPass',
  'HighPass',
]);

function isValidFilterType(value: unknown): value is FilterType {
  return typeof value === 'string' && VALID_FILTER_TYPES.has(value as FilterType);
}

function clampFreqHz(freq: number, fallback: number): number {
  if (!Number.isFinite(freq)) return fallback;
  return Math.round(Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freq)));
}

function clampQ(q: number): number {
  if (!Number.isFinite(q)) return 1.0;
  return Math.round(Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, q)) * 1000) / 1000;
}

function clampGainDb(gain: number): number {
  if (!Number.isFinite(gain)) return 0.0;
  return Math.round(Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, gain)) * 10) / 10;
}

/**
 * 将任意调音台或外部预设规范化为严格符合 MM3A 硬件段数约束（8 或 18 段，`0..limit-1` 递增、合法范围）的数组。
 * 超出上限时优先保留启用且非 Off 的前 `limit` 段，不足槽位确定性补齐为旁路 `Off`。
 */
export function normalizeQuickPeqBands(
  bands: readonly (PeqBand & { enabled?: boolean })[],
  maxBands: number = PEQ_LIMITS.BAND_COUNT,
): PeqBand[] {
  const defaults = createFlatPeqBands();
  const limit = Math.max(
    PEQ_LIMITS.BAND_COUNT,
    Math.min(
      PEQ_LIMITS.EXTENDED_BAND_COUNT,
      Number.isFinite(maxBands) ? Math.round(maxBands) : PEQ_LIMITS.BAND_COUNT,
    ),
  );

  const sourceList =
    bands.length <= limit
      ? bands
      : [
          ...bands.filter(
            (b) => b.enabled !== false && b.filter_type !== 'Off' && !isSafeBypassBand(b),
          ),
          ...bands.filter(
            (b) => b.enabled === false || b.filter_type === 'Off' || isSafeBypassBand(b),
          ),
        ].slice(0, limit);

  const normalized: PeqBand[] = [];
  for (let i = 0; i < limit; i++) {
    const src = sourceList[i];
    const fallback = defaults[i] ?? createBypassPeqBand(i);
    if (src) {
      const filterType =
        src.enabled === false
          ? 'Off'
          : isValidFilterType(src.filter_type)
            ? src.filter_type
            : 'Peaking';
      normalized.push({
        index: i,
        freq_hz: clampFreqHz(src.freq_hz, fallback.freq_hz),
        q: clampQ(src.q),
        gain_db: clampGainDb(src.gain_db),
        filter_type: filterType,
      });
    } else {
      normalized.push(createBypassPeqBand(i));
    }
  }
  return normalized;
}

export function normalizeQuickPeqName(raw: string): string {
  return raw.trim().replace(/\s+/g, ' ').slice(0, QUICK_PEQ_NAME_MAX_LEN);
}

export function generateQuickPeqProfileId(): string {
  return `qpeq-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
}

function isSourceKind(value: unknown): value is QuickPeqSourceKind {
  return value === 'custom' || value === 'curated' || value === 'community';
}

function toStoredBands(bands: readonly PeqBand[]): StoredPeqBandDto[] {
  return bands.map((band, index) => ({
    index,
    freqHz: band.freq_hz,
    q: band.q,
    gainDb: band.gain_db,
    filterType: band.filter_type,
    enabled: band.filter_type !== 'Off',
  }));
}

export function toStorageProfileDto(
  profile: QuickPeqProfile,
  sortOrder: number,
): StoragePeqProfileDto {
  const createdMs = Date.parse(profile.createdAt);
  const updatedMs = Date.parse(profile.updatedAt);
  const now = Date.now();
  return {
    id: profile.id,
    kind: 'quick_peq',
    name: profile.name,
    sourceKind: profile.sourceKind,
    sourceId: profile.sourceId,
    bandCount: profile.bands.length,
    preGainDb: clampPreGainDb(profile.preGainDb),
    bands: toStoredBands(profile.bands),
    tags: [],
    sortOrder,
    isPinnedConsole: true,
    createdAt: Number.isFinite(createdMs) ? createdMs : now,
    updatedAt: Number.isFinite(updatedMs) ? updatedMs : now,
  };
}

export function fromStorageProfileDto(dto: StoragePeqProfileDto): QuickPeqProfile | null {
  const name = normalizeQuickPeqName(dto.name);
  if (!dto.id.trim() || !name) return null;
  const rawBands: PeqBand[] = dto.bands.map((b, index) => ({
    index,
    freq_hz: b.freqHz,
    q: b.q,
    gain_db: b.gainDb,
    filter_type: b.enabled ? b.filterType : 'Off',
  }));
  const targetBands =
    rawBands.length > PEQ_LIMITS.BAND_COUNT
      ? PEQ_LIMITS.EXTENDED_BAND_COUNT
      : PEQ_LIMITS.BAND_COUNT;
  return {
    id: dto.id,
    name,
    sourceKind: isSourceKind(dto.sourceKind) ? dto.sourceKind : 'custom',
    sourceId: dto.sourceId?.trim() || null,
    preGainDb: Math.round(clampPreGainDb(dto.preGainDb) * 100) / 100,
    bands: normalizeQuickPeqBands(rawBands, targetBands),
    createdAt: new Date(dto.createdAt || Date.now()).toISOString(),
    updatedAt: new Date(dto.updatedAt || Date.now()).toISOString(),
  };
}

/** 判断是否为原厂 1.2.5 安全旁路占位段（1000 Hz / Q 0.75 / 0.0 dB 平直 Peaking）。 */
function isSafeBypassBand(b: PeqBand | undefined): boolean {
  return (
    !!b &&
    b.filter_type === 'Peaking' &&
    Math.abs(b.freq_hz - 1_000) <= 1 &&
    Math.abs(b.gain_db) <= 0.05 &&
    Math.abs(b.q - 0.75) <= 0.03
  );
}

/**
 * 统计快捷 PEQ 配置中实际生效的滤波段数（排除 `Off` 与原厂安全旁路占位段 1000 Hz / Q 0.75 / 0 dB）。
 */
export function countActiveQuickPeqBands(profile: Pick<QuickPeqProfile, 'bands'>): number {
  return profile.bands.filter((b) => b.filter_type !== 'Off' && !isSafeBypassBand(b)).length;
}

/**
 * 判断快捷调音有效段数是否超过当前连接固件的硬件段数上限（例如 18 段方案切到 8 段固件）。
 */
export function exceedsQuickPeqBandLimit(
  profile: Pick<QuickPeqProfile, 'bands'>,
  hardwareBandLimit: number,
): boolean {
  return (
    Number.isFinite(hardwareBandLimit) &&
    hardwareBandLimit > 0 &&
    countActiveQuickPeqBands(profile) > hardwareBandLimit
  );
}

/**
 * 判断快捷 PEQ 配置是否与当前硬件快照中的 8/18 段参数均衡及前置余量一致，
 * 用于在主控台高亮当前生效的快捷调音胶囊；缺省尾段按 `Off` 旁路等价比对。
 */
export function isQuickPeqMatchingHardware(
  profile: QuickPeqProfile,
  hardwareBands: readonly PeqBand[],
  hardwarePreGainDb: number,
): boolean {
  if (hardwareBands.length < PEQ_LIMITS.BAND_COUNT) return false;
  if (Math.abs(profile.preGainDb - hardwarePreGainDb) > 0.15) return false;
  if (countActiveQuickPeqBands(profile) > hardwareBands.length) return false;

  // 若 18 段方案中仅有 <=8 段有效并已按紧凑顺序写入 8 段固件，比对前与写入规范化保持一致。
  const profileBands =
    profile.bands.length > hardwareBands.length
      ? normalizeQuickPeqBands(profile.bands, hardwareBands.length)
      : profile.bands;

  const compareLen = Math.min(
    PEQ_LIMITS.EXTENDED_BAND_COUNT,
    Math.max(profileBands.length, hardwareBands.length, PEQ_LIMITS.BAND_COUNT),
  );
  const isSafeBypass = (b: PeqBand | undefined, idx: number) =>
    !!b &&
    idx < PEQ_LIMITS.BAND_COUNT &&
    b.filter_type === 'Peaking' &&
    Math.abs(b.freq_hz - 1_000) <= 1 &&
    Math.abs(b.gain_db) <= 0.15 &&
    Math.abs(b.q - 0.75) <= 0.03;
  for (let i = 0; i < compareLen; i++) {
    const a = profileBands[i];
    const b = hardwareBands[i];
    const aType = a?.filter_type ?? 'Off';
    const bType = b?.filter_type ?? 'Off';
    if (aType === 'Off' && bType === 'Off') continue;
    if ((aType === 'Off' && isSafeBypass(b, i)) || (bType === 'Off' && isSafeBypass(a, i)))
      continue;
    if (aType !== bType || !a || !b) return false;
    if (
      Math.abs(a.freq_hz - b.freq_hz) > 1 ||
      Math.abs(a.gain_db - b.gain_db) > 0.15 ||
      Math.abs(a.q - b.q) > 0.03
    )
      return false;
  }
  return true;
}

/** 快捷 PEQ 应用编排：OTA 锁定时直接拦截；硬件可写时校验段数上限、规范化并叠加防削波余量后下发，否则转交回退路径。 */
export async function applyQuickPeqProfileToDevice(
  profile: QuickPeqProfile,
  deps: QuickPeqApplyDeps,
): Promise<boolean> {
  if (deps.isOtaLocked) {
    return false;
  }
  if (!deps.canWritePeqHardware) {
    deps.openInWorkbench(profile);
    return false;
  }
  const hasLimit =
    typeof deps.hardwareBandLimit === 'number' &&
    Number.isFinite(deps.hardwareBandLimit) &&
    deps.hardwareBandLimit > 0;
  if (hasLimit && exceedsQuickPeqBandLimit(profile, deps.hardwareBandLimit as number)) {
    deps.onBandLimitExceeded?.(profile, deps.hardwareBandLimit as number);
    return false;
  }
  const payloadBands = hasLimit
    ? normalizeQuickPeqBands(profile.bands, deps.hardwareBandLimit as number)
    : profile.bands;
  const safePreGain = clampPreGainDb(
    Math.min(profile.preGainDb, recommendedPreGainDb(payloadBands, deps.sampleRateHz)),
  );
  const persist = deps.persistMode === 'persistent';
  const ok = await deps.applyPeqBands(payloadBands, safePreGain, persist);
  if (ok) {
    deps.setActiveQuickPeqId(profile.id);
    deps.notify({ kind: 'eq_preset_applied', preset: 'CustomPeq' });
  }
  return ok;
}

/** 判断某套快捷调音在当前硬件快照下是否处于生效高亮态（支持按 ID 与真实频段参数双路对账）。 */
export function isQuickPeqProfileActive(
  profile: QuickPeqProfile,
  state: {
    isOnline: boolean;
    eqPreset: EqPreset;
    activeProfileId: string | null;
    hardwareBands: readonly PeqBand[];
    hardwarePreGainDb: number;
  },
): boolean {
  if (!state.isOnline || state.eqPreset !== 'CustomPeq') {
    return false;
  }
  if (state.activeProfileId !== null) {
    return state.activeProfileId === profile.id;
  }
  return isQuickPeqMatchingHardware(profile, state.hardwareBands, state.hardwarePreGainDb);
}
