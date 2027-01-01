import { clampPreGainDb, createBypassPeqBand, createFlatPeqBands, PEQ_LIMITS } from '../constants';
import type { Mm3aCuratedPreset } from '../mm3a-peq-presets';
import { recommendedPreGainDb } from '../peq-math';
import type { StudioTransport } from '../transport';
import type {
  CommunityPresetRemoteDto,
  FilterType,
  PeqBand,
  StoragePeqProfileDto,
  StoredPeqBandDto,
} from '../types';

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
          ...bands.filter((b) => b.enabled !== false && b.filter_type !== 'Off'),
          ...bands.filter((b) => b.enabled === false || b.filter_type === 'Off'),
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

function normalizeName(raw: string): string {
  return raw.trim().replace(/\s+/g, ' ').slice(0, QUICK_PEQ_NAME_MAX_LEN);
}

function generateProfileId(): string {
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

function toStorageProfileDto(profile: QuickPeqProfile, sortOrder: number): StoragePeqProfileDto {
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

function fromStorageProfileDto(dto: StoragePeqProfileDto): QuickPeqProfile | null {
  const name = normalizeName(dto.name);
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
  const compareLen = Math.min(
    PEQ_LIMITS.EXTENDED_BAND_COUNT,
    Math.max(profile.bands.length, hardwareBands.length, PEQ_LIMITS.BAND_COUNT),
  );
  for (let i = 0; i < compareLen; i++) {
    const a = profile.bands[i];
    const b = hardwareBands[i];
    const aType = a?.filter_type ?? 'Off';
    const bType = b?.filter_type ?? 'Off';
    if (aType !== bType) return false;
    if (aType === 'Off') continue;
    if (!a || !b) return false;
    if (Math.abs(a.freq_hz - b.freq_hz) > 1) return false;
    if (Math.abs(a.gain_db - b.gain_db) > 0.15) return false;
    if (Math.abs(a.q - b.q) > 0.03) return false;
  }
  return true;
}

/**
 * 统计快捷 PEQ 配置中已启用的非 Off 滤波段数。
 */
export function countActiveQuickPeqBands(profile: Pick<QuickPeqProfile, 'bands'>): number {
  return profile.bands.filter((b) => b.filter_type !== 'Off').length;
}

/**
 * 主控台可编辑自定义快捷 PEQ 配置 Store（Svelte 5 Runes）：
 * - 硬件仅保留 4 固定槽 + 1 个自定义 PEQ 槽，本 Store 在不伪造额外硬件槽位的前提下，
 *   允许用户管理最多 12 套常用 8 段 PEQ 快捷方案并通过真实自定义 PEQ 路径一键应用；
 * - 持久化与跨窗口同步全面收口至宿主分级存储引擎（`peq_profiles` + `studio://storage-changed`）。
 */
export class QuickPeqStore {
  profiles = $state<QuickPeqProfile[]>([]);
  activeProfileId = $state<string | null>(null);

  count = $derived(this.profiles.length);
  canAddMore = $derived(this.profiles.length < QUICK_PEQ_MAX_ITEMS);

  private transport: StudioTransport | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private syncGeneration = 0;
  private readonly getHardwareBandLimit?: () => number;

  constructor(options: QuickPeqStoreOptions = {}) {
    this.getHardwareBandLimit = options.getHardwareBandLimit;
  }

  private resolveTargetBandCount(explicitMaxBands?: number): number {
    if (typeof explicitMaxBands === 'number' && Number.isFinite(explicitMaxBands)) {
      return explicitMaxBands;
    }
    const raw = this.getHardwareBandLimit?.();
    if (typeof raw === 'number' && Number.isFinite(raw)) {
      return raw;
    }
    return PEQ_LIMITS.BAND_COUNT;
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.syncGeneration;
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.transport = transport;
    if (transport.subscribeStorageChanged) {
      const unsub = await transport.subscribeStorageChanged((event) => {
        if (gen !== this.syncGeneration) return;
        if (event.domain === 'all' || event.domain === 'peq_profiles') {
          void this.reloadFromStorage();
        }
      });
      if (gen !== this.syncGeneration) {
        unsub();
        return;
      }
      this.unlistenStorageChanged = unsub;
    }
    await this.reloadFromStorage();
  }

  async reloadFromStorage(): Promise<void> {
    const transport = this.transport;
    if (!transport?.storageListPeqProfiles) return;
    try {
      const rows = await transport.storageListPeqProfiles('quick_peq');
      const loaded: QuickPeqProfile[] = [];
      for (const row of rows) {
        const mapped = fromStorageProfileDto(row);
        if (mapped) {
          loaded.push(mapped);
          if (loaded.length >= QUICK_PEQ_MAX_ITEMS) break;
        }
      }
      this.profiles = loaded;
      if (this.activeProfileId && !loaded.some((p) => p.id === this.activeProfileId)) {
        this.activeProfileId = null;
      }
    } catch {
      // 读取失败保留当前内存列表，避免打断主控台交互。
    }
  }

  destroy(): void {
    this.syncGeneration += 1;
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.transport = null;
  }

  private persistUpsert(profile: QuickPeqProfile, sortOrder: number): void {
    if (!this.transport?.storageUpsertPeqProfile) return;
    void this.transport
      .storageUpsertPeqProfile(toStorageProfileDto(profile, sortOrder))
      .catch(() => undefined);
  }

  private persistDelete(id: string): void {
    if (!this.transport?.storageDeletePeqProfile) return;
    void this.transport.storageDeletePeqProfile(id).catch(() => undefined);
  }

  private persistOrder(): void {
    if (!this.transport?.storageReorderPeqProfiles) return;
    void this.transport
      .storageReorderPeqProfiles(this.profiles.map((item) => item.id))
      .catch(() => undefined);
  }

  private hasDuplicateName(name: string, excludeId?: string): boolean {
    const needle = name.toLowerCase();
    return this.profiles.some(
      (item) => item.id !== excludeId && item.name.toLowerCase() === needle,
    );
  }

  private disambiguateName(baseName: string): string {
    if (!this.hasDuplicateName(baseName)) return baseName;
    for (let suffix = 2; suffix <= QUICK_PEQ_MAX_ITEMS + 2; suffix++) {
      const tag = ` (${suffix})`;
      const candidate = `${baseName.slice(0, QUICK_PEQ_NAME_MAX_LEN - tag.length)}${tag}`;
      if (!this.hasDuplicateName(candidate)) {
        return candidate;
      }
    }
    return baseName;
  }

  findById(id: string): QuickPeqProfile | undefined {
    return this.profiles.find((item) => item.id === id);
  }

  findBySource(sourceKind: QuickPeqSourceKind, sourceId: string): QuickPeqProfile | undefined {
    return this.profiles.find(
      (item) => item.sourceKind === sourceKind && item.sourceId === sourceId,
    );
  }

  isCommunityPresetPinned(presetId: string): boolean {
    return this.findBySource('community', presetId) !== undefined;
  }

  isCuratedPresetPinned(curatedId: string): boolean {
    return this.findBySource('curated', curatedId) !== undefined;
  }

  add(input: CreateQuickPeqInput): QuickPeqMutationResult {
    const sourceKind: QuickPeqSourceKind = input.sourceKind ?? 'custom';
    const sourceId = input.sourceId?.trim() || null;

    if (sourceId) {
      const existing = this.findBySource(sourceKind, sourceId);
      if (existing) {
        return { ok: true, profile: existing, alreadyPinned: true };
      }
    }

    if (this.profiles.length >= QUICK_PEQ_MAX_ITEMS) {
      return { ok: false, reason: 'limit_reached' };
    }

    let cleanName = normalizeName(input.name);
    if (!cleanName) {
      return { ok: false, reason: 'empty_name' };
    }

    if (this.hasDuplicateName(cleanName)) {
      if (input.autoDisambiguateName) {
        cleanName = this.disambiguateName(cleanName);
      } else {
        return { ok: false, reason: 'duplicate_name' };
      }
    }

    const targetBands = this.resolveTargetBandCount(input.maxBands);
    const nowIso = new Date().toISOString();
    const profile: QuickPeqProfile = {
      id: generateProfileId(),
      name: cleanName,
      sourceKind,
      sourceId,
      preGainDb: Math.round(clampPreGainDb(input.preGainDb) * 100) / 100,
      bands: normalizeQuickPeqBands(input.bands, targetBands),
      createdAt: nowIso,
      updatedAt: nowIso,
    };

    const sortOrder = this.profiles.length;
    this.profiles = [...this.profiles, profile];
    this.persistUpsert(profile, sortOrder);
    return { ok: true, profile, alreadyPinned: false };
  }

  pinFromCuratedPreset(preset: Mm3aCuratedPreset, displayName: string): QuickPeqMutationResult {
    return this.add({
      name: displayName,
      bands: preset.bands,
      preGainDb: preset.preGainDb,
      sourceKind: 'curated',
      sourceId: preset.id,
      autoDisambiguateName: true,
    });
  }

  pinFromCommunityPreset(
    preset: CommunityPresetRemoteDto,
    sampleRateHz?: number,
  ): QuickPeqMutationResult {
    const safePreGain = clampPreGainDb(
      Math.min(preset.preGainDb, recommendedPreGainDb(preset.bands, sampleRateHz)),
    );
    return this.add({
      name: preset.title,
      bands: preset.bands,
      preGainDb: safePreGain,
      sourceKind: 'community',
      sourceId: preset.id,
      autoDisambiguateName: true,
    });
  }

  unpinBySource(sourceKind: QuickPeqSourceKind, sourceId: string): boolean {
    const existing = this.findBySource(sourceKind, sourceId);
    if (!existing) return false;
    return this.remove(existing.id);
  }

  rename(id: string, nextName: string): QuickPeqMutationResult {
    const idx = this.profiles.findIndex((item) => item.id === id);
    if (idx < 0) {
      return { ok: false, reason: 'not_found' };
    }
    const target = this.profiles[idx];
    const cleanName = normalizeName(nextName);
    if (!cleanName) {
      return { ok: false, reason: 'empty_name' };
    }
    if (this.hasDuplicateName(cleanName, id)) {
      return { ok: false, reason: 'duplicate_name' };
    }

    const updated: QuickPeqProfile = {
      ...target,
      name: cleanName,
      updatedAt: new Date().toISOString(),
    };
    this.profiles = this.profiles.map((item) => (item.id === id ? updated : item));
    this.persistUpsert(updated, idx);
    return { ok: true, profile: updated };
  }

  updateTuning(
    id: string,
    bands: readonly (PeqBand & { enabled?: boolean })[],
    preGainDb: number,
    maxBands?: number,
  ): QuickPeqMutationResult {
    const idx = this.profiles.findIndex((item) => item.id === id);
    if (idx < 0) {
      return { ok: false, reason: 'not_found' };
    }
    const target = this.profiles[idx];
    const targetBands = this.resolveTargetBandCount(maxBands);
    const updated: QuickPeqProfile = {
      ...target,
      bands: normalizeQuickPeqBands(bands, targetBands),
      preGainDb: Math.round(clampPreGainDb(preGainDb) * 100) / 100,
      updatedAt: new Date().toISOString(),
    };
    this.profiles = this.profiles.map((item) => (item.id === id ? updated : item));
    this.persistUpsert(updated, idx);
    return { ok: true, profile: updated };
  }

  moveUp(id: string): boolean {
    const idx = this.profiles.findIndex((item) => item.id === id);
    if (idx <= 0) return false;
    const next = [...this.profiles];
    [next[idx - 1], next[idx]] = [next[idx], next[idx - 1]];
    this.profiles = next;
    this.persistOrder();
    return true;
  }

  moveDown(id: string): boolean {
    const idx = this.profiles.findIndex((item) => item.id === id);
    if (idx < 0 || idx >= this.profiles.length - 1) return false;
    const next = [...this.profiles];
    [next[idx], next[idx + 1]] = [next[idx + 1], next[idx]];
    this.profiles = next;
    this.persistOrder();
    return true;
  }

  remove(id: string): boolean {
    const before = this.profiles.length;
    const next = this.profiles.filter((item) => item.id !== id);
    if (next.length === before) return false;
    this.profiles = next;
    if (this.activeProfileId === id) {
      this.activeProfileId = null;
    }
    this.persistDelete(id);
    return true;
  }

  setActiveProfileId(id: string | null): void {
    this.activeProfileId = id;
  }

  clearAll(): void {
    const existingIds = this.profiles.map((item) => item.id);
    this.profiles = [];
    this.activeProfileId = null;
    for (const id of existingIds) {
      this.persistDelete(id);
    }
  }
}
