import { clampPreGainDb, PEQ_LIMITS } from '../constants';
import type { Mm3aCuratedPreset } from '../mm3a-peq-presets';
import { recommendedPreGainDb } from '../peq-math';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  ActionNotice,
  CommandError,
  CommunityPresetRemoteDto,
  EqPreset,
  PeqBand,
} from '../types';
import type { LogsStore } from './logs.svelte';
import {
  applyQuickPeqProfileToDevice,
  type CreateQuickPeqInput,
  countActiveQuickPeqBands,
  exceedsQuickPeqBandLimit,
  fromStorageProfileDto,
  generateQuickPeqProfileId,
  isQuickPeqMatchingHardware,
  isQuickPeqProfileActive,
  normalizeQuickPeqBands,
  normalizeQuickPeqName,
  QUICK_PEQ_MAX_ITEMS,
  QUICK_PEQ_NAME_MAX_LEN,
  type QuickPeqApplyDeps,
  type QuickPeqErrorReason,
  type QuickPeqMutationResult,
  type QuickPeqProfile,
  type QuickPeqSourceKind,
  type QuickPeqStoreOptions,
  toStorageProfileDto,
} from './quick-peq-helpers';

export {
  applyQuickPeqProfileToDevice,
  type CreateQuickPeqInput,
  countActiveQuickPeqBands,
  exceedsQuickPeqBandLimit,
  isQuickPeqMatchingHardware,
  isQuickPeqProfileActive,
  normalizeQuickPeqBands,
  QUICK_PEQ_MAX_ITEMS,
  QUICK_PEQ_NAME_MAX_LEN,
  type QuickPeqApplyDeps,
  type QuickPeqErrorReason,
  type QuickPeqMutationResult,
  type QuickPeqProfile,
  type QuickPeqSourceKind,
  type QuickPeqStoreOptions,
};

/**
 * 主控台与托盘浮窗共用的可编辑自定义快捷 PEQ 配置 Store（Svelte 5 Runes）：
 * - 硬件仅保留 4 固定槽 + 1 个自定义 PEQ 槽，本 Store 在不伪造额外硬件槽位的前提下，
 *   允许用户管理最多 12 套常用 PEQ 快捷方案并通过真实自定义 PEQ 路径一键应用；
 * - 持久化与跨窗口同步全面收口至宿主分级存储引擎（`peq_profiles` + `studio://storage-changed`）。
 */
export class QuickPeqStore {
  profiles = $state<QuickPeqProfile[]>([]);
  activeProfileId = $state<string | null>(null);
  applyingProfileId = $state<string | null>(null);
  lastError = $state<CommandError | null>(null);

  count = $derived(this.profiles.length);
  canAddMore = $derived(this.profiles.length < QUICK_PEQ_MAX_ITEMS);

  private transport: StudioTransport | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private syncGeneration = 0;
  private reloadSeq = 0;
  private pendingWrites = 0;
  private deferredReload = false;
  private writeQueue: Promise<void> = Promise.resolve();
  private lastPersistedProfiles: QuickPeqProfile[] = [];
  private readonly getHardwareBandLimit?: () => number;
  private readonly canWritePeqHardware?: () => boolean;
  private readonly isOtaLocked?: () => boolean;
  private readonly getSampleRateHz?: () => number;
  private readonly getPersistMode?: () => 'temporary' | 'persistent';
  private readonly applyPeqBands?: (
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
  ) => Promise<boolean>;
  private readonly onNotice?: (notice: ActionNotice) => void;
  private readonly onError?: (err: CommandError) => void;
  private readonly logs?: LogsStore;

  constructor(options: QuickPeqStoreOptions = {}) {
    this.getHardwareBandLimit = options.getHardwareBandLimit;
    this.canWritePeqHardware = options.canWritePeqHardware;
    this.isOtaLocked = options.isOtaLocked;
    this.getSampleRateHz = options.getSampleRateHz;
    this.getPersistMode = options.getPersistMode;
    this.applyPeqBands = options.applyPeqBands;
    this.onNotice = options.onNotice;
    this.onError = options.onError;
    this.logs = options.logs;
  }

  private cloneProfiles(items: readonly QuickPeqProfile[]): QuickPeqProfile[] {
    return items.map((item) => ({
      ...item,
      bands: item.bands.map((band) => ({ ...band })),
    }));
  }

  private recordError(action: string, err: unknown): CommandError {
    const normalized = normalizeCommandError(err);
    this.lastError = normalized;
    this.logs?.push('WARN', 'QUICK_PEQ', `${action} failed: ${normalized.message}`);
    this.onError?.(normalized);
    return normalized;
  }

  async flushWrites(): Promise<void> {
    await this.writeQueue;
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
          if (this.pendingWrites > 0) {
            this.deferredReload = true;
            return;
          }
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
    const gen = this.syncGeneration;
    const seq = ++this.reloadSeq;
    try {
      const rows = await transport.storageListPeqProfiles('quick_peq');
      if (gen !== this.syncGeneration || seq !== this.reloadSeq) return;
      const loaded: QuickPeqProfile[] = [];
      for (const row of rows) {
        const mapped = fromStorageProfileDto(row);
        if (mapped) {
          loaded.push(mapped);
          if (loaded.length >= QUICK_PEQ_MAX_ITEMS) break;
        }
      }
      this.profiles = loaded;
      this.lastPersistedProfiles = this.cloneProfiles(loaded);
      this.lastError = null;
      if (this.activeProfileId && !loaded.some((p) => p.id === this.activeProfileId)) {
        this.activeProfileId = null;
      }
    } catch (err) {
      if (gen === this.syncGeneration && seq === this.reloadSeq) {
        this.recordError('reloadFromStorage', err);
      }
    }
  }

  /**
   * 统一供主控台与托盘浮窗一键应用快捷调音（并发防重入 + 段数能力守卫 + 自动叠加防削波余量）。
   * 若当前设备处于 OTA 锁定则直接阻断；若设备离线/不可写或超出当前固件段数上限，则交由回退路径处理，绝不静默伪造写入。
   */
  async applyProfile(
    profile: QuickPeqProfile,
    onUnavailable?: (profile: QuickPeqProfile) => void,
  ): Promise<boolean> {
    if (this.applyingProfileId || this.isOtaLocked?.()) return false;
    this.applyingProfileId = profile.id;
    try {
      const rawLimit = this.getHardwareBandLimit?.();
      const hardwareBandLimit =
        typeof rawLimit === 'number' && Number.isFinite(rawLimit) && rawLimit > 0
          ? rawLimit
          : undefined;
      return await applyQuickPeqProfileToDevice(profile, {
        canWritePeqHardware: Boolean(this.canWritePeqHardware?.() && this.applyPeqBands),
        isOtaLocked: Boolean(this.isOtaLocked?.()),
        hardwareBandLimit,
        sampleRateHz: this.getSampleRateHz?.() ?? 48_000,
        persistMode: this.getPersistMode?.() ?? 'persistent',
        applyPeqBands: (bands, preGainDb, persist) =>
          this.applyPeqBands
            ? this.applyPeqBands(bands, preGainDb, persist)
            : Promise.resolve(false),
        setActiveQuickPeqId: (id) => this.setActiveProfileId(id),
        notify: (notice) => this.onNotice?.(notice),
        openInWorkbench: (target) => onUnavailable?.(target),
        onBandLimitExceeded: (target, limit) => {
          const activeBands = countActiveQuickPeqBands(target);
          this.recordError(
            'applyProfile',
            new Error(
              `Quick PEQ "${target.name}" has ${activeBands} active bands, exceeding current ${limit}-band hardware limit`,
            ),
          );
          onUnavailable?.(target);
        },
      });
    } finally {
      this.applyingProfileId = null;
    }
  }

  /**
   * 跟随跨窗广播的硬件快照收敛 `activeProfileId`：
   * - 切回原厂固定预设时立即清空；
   * - 另一窗口或调音台写入了不同 PEQ 频段时清空陈旧 ID，避免新旧两项同时高亮。
   */
  syncFromHardwareSnapshot(
    eqPreset: EqPreset,
    hardwareBands: readonly PeqBand[],
    hardwarePreGainDb: number,
  ): void {
    if (eqPreset !== 'CustomPeq') {
      this.activeProfileId = null;
      return;
    }
    if (!this.activeProfileId || hardwareBands.length < PEQ_LIMITS.BAND_COUNT) {
      return;
    }
    const active = this.findById(this.activeProfileId);
    if (!active) {
      this.activeProfileId = null;
      return;
    }
    // 忽略应用时因自动防削波余量造成的 preGain 差异，仅校验频段参数本身是否已被外部覆盖。
    const bandsStillMatch = isQuickPeqMatchingHardware(
      { ...active, preGainDb: hardwarePreGainDb },
      hardwareBands,
      hardwarePreGainDb,
    );
    if (!bandsStillMatch) {
      this.activeProfileId = null;
    }
  }

  destroy(): void {
    this.syncGeneration += 1;
    this.reloadSeq += 1;
    this.pendingWrites = 0;
    this.deferredReload = false;
    this.applyingProfileId = null;
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.transport = null;
  }

  private enqueueWrite(
    action: string,
    op: (transport: StudioTransport) => Promise<unknown>,
    committedSnapshot: QuickPeqProfile[],
  ): void {
    const transport = this.transport;
    if (!transport) return;
    const gen = this.syncGeneration;
    this.pendingWrites += 1;
    this.writeQueue = this.writeQueue.then(async () => {
      if (gen !== this.syncGeneration || !this.transport) return;
      try {
        await op(transport);
        if (gen === this.syncGeneration) {
          this.lastPersistedProfiles = this.cloneProfiles(committedSnapshot);
          this.lastError = null;
        }
      } catch (err) {
        if (gen === this.syncGeneration) {
          this.recordError(action, err);
          this.profiles = this.cloneProfiles(this.lastPersistedProfiles);
          if (this.activeProfileId && !this.profiles.some((p) => p.id === this.activeProfileId)) {
            this.activeProfileId = null;
          }
        }
      } finally {
        if (gen === this.syncGeneration) {
          this.pendingWrites = Math.max(0, this.pendingWrites - 1);
          if (this.pendingWrites === 0 && this.deferredReload) {
            this.deferredReload = false;
            void this.reloadFromStorage();
          }
        }
      }
    });
  }

  private persistUpsert(profile: QuickPeqProfile, sortOrder: number): void {
    if (!this.transport?.storageUpsertPeqProfile) return;
    const dto = toStorageProfileDto(profile, sortOrder);
    this.enqueueWrite(
      'storageUpsertPeqProfile',
      (t) => t.storageUpsertPeqProfile?.(dto) ?? Promise.resolve(),
      this.cloneProfiles(this.profiles),
    );
  }

  private persistDelete(id: string): void {
    if (!this.transport?.storageDeletePeqProfile) return;
    this.enqueueWrite(
      'storageDeletePeqProfile',
      (t) => t.storageDeletePeqProfile?.(id) ?? Promise.resolve(),
      this.cloneProfiles(this.profiles),
    );
  }

  private persistOrder(): void {
    if (!this.transport?.storageReorderPeqProfiles) return;
    const ids = this.profiles.map((item) => item.id);
    this.enqueueWrite(
      'storageReorderPeqProfiles',
      (t) => t.storageReorderPeqProfiles?.(ids) ?? Promise.resolve(),
      this.cloneProfiles(this.profiles),
    );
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

    let cleanName = normalizeQuickPeqName(input.name);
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
      id: generateQuickPeqProfileId(),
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
    const cleanName = normalizeQuickPeqName(nextName);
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
