import {
  AUDIO_DEFAULTS,
  clampPreGainDb,
  createBypassPeqBand,
  createFlatPeqBands,
  DEFAULT_PEQ_FREQS_HZ,
  EXTENDED_PEQ_DEFAULT_FREQS_HZ,
  getMm3aBandCountPreset,
  MM3A_BASELINE_FR_POINTS,
  type Mm3aBandCountPresetId,
  PEQ_LIMITS,
  STANDARD_TARGET_CURVES,
} from '../constants';
import { getMm3aPresetById } from '../mm3a-peq-presets';
import {
  analyzeHeadroom,
  type HeadroomAnalysis,
  parseFrequencyResponseText,
  recommendedPreGainDb,
  sortBandsByFrequency,
} from '../peq-math';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  CommandError,
  FrPointDto,
  PeqBand,
  StashedEqPreset,
  StorageCustomTargetCurveDto,
  StoragePeqProfileDto,
  TargetCurveItem,
  WorkspacePeqBand,
} from '../types';
import { LatestRequestGate } from '../utils/latest-request-gate';
import type { LogsStore } from './logs.svelte';

const MAX_HISTORY_ENTRIES = 50;
const MAX_STASH_ENTRIES = 6;
const DEFAULT_NORMALIZE_DB = 60;
const DEFAULT_NORMALIZE_HZ = 500;
const MIN_NORMALIZE_DB = 20;
const MAX_NORMALIZE_DB = 120;
const OFFICIAL_FR_CATALOG_TTL_MS = 5 * 60 * 1_000;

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

interface HistorySnapshot {
  bands: WorkspacePeqBand[];
  preGainDb: number;
  selectedBandIndex: number;
  activeCuratedPresetId: string | null;
  previewSourceLabel: string | null;
  previewSourceMeta: PreviewSourceMeta | null;
}

export interface PreviewSourceMeta {
  title: string;
  author?: string | null;
  summary?: string | null;
  presetId?: string | null;
}

export interface EqWorkbenchStoreOptions {
  getTransport?: () => StudioTransport | null;
  getSampleRateHz?: () => number;
  getHardwareBandLimit?: () => number;
  applyToDevice?: (bands: PeqBand[], preGainDb: number, persist: boolean) => Promise<boolean>;
  logs?: LogsStore;
}

let bandIdCounter = 0;

function nextBandId(): string {
  bandIdCounter += 1;
  return `wb-band-${bandIdCounter}`;
}

function clampFreqHz(freq: number): number {
  if (!Number.isFinite(freq)) return DEFAULT_PEQ_FREQS_HZ[0];
  return Math.round(Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, freq)));
}

function clampQ(q: number): number {
  if (!Number.isFinite(q)) return 1.0;
  const clamped = Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, q));
  return Math.round(clamped * 1000) / 1000;
}

function clampGainDb(gain: number): number {
  if (!Number.isFinite(gain)) return 0.0;
  const clamped = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, gain));
  return Math.round(clamped * 10) / 10;
}

function cloneWorkspaceBands(bands: readonly WorkspacePeqBand[]): WorkspacePeqBand[] {
  return bands.map((band, index) => ({
    ...band,
    index,
  }));
}

function toWorkspaceBands(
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

function toWorkspaceBandsPreservingIds(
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

function isEffectivelyOffBand(band: WorkspacePeqBand | undefined): boolean {
  return !band?.enabled || band.filter_type === 'Off';
}

function trimTrailingExtendedOffBands<T extends PeqBand & { enabled?: boolean }>(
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

function bandsEqual(a: readonly WorkspacePeqBand[], b: readonly WorkspacePeqBand[]): boolean {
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

function stashToStorageDto(entry: StashedEqPreset, sortOrder: number): StoragePeqProfileDto {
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

function stashFromStorageDto(dto: StoragePeqProfileDto): StashedEqPreset {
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

function targetCurveToStorageDto(item: TargetCurveItem): StorageCustomTargetCurveDto {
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

function targetCurveFromStorageDto(dto: StorageCustomTargetCurveDto): TargetCurveItem | null {
  if (!dto.id.trim() || !dto.name.trim() || dto.points.length < 2) return null;
  return {
    id: dto.id,
    name: dto.name,
    group: 'mine',
    points: dto.points.map((p) => ({ freqHz: p.freqHz, splDb: p.splDb })),
    tags: dto.tags.length > 0 ? [...dto.tags] : ['Custom'],
  };
}

/**
 * MM3A Studio 独立调音工作台 Store（Svelte 5 Runes）：
 * 支持任意 1..=18 段可扩展 PEQ 编辑、MM3A 专属段数预设、50 步 Undo/Redo、暂存 EQ 与一键 A/B 切换、
 * 60 dB @ 500 Hz 绝对/相对归一化视图、官方/自导入目标频响库，以及按设备真实能力安全下发 8/18 段硬件载荷。
 */
export class EqWorkbenchStore {
  bands = $state<WorkspacePeqBand[]>(toWorkspaceBands(createFlatPeqBands()));
  preGainDb = $state(0);
  selectedBandIndex = $state(0);
  previewSourceLabel = $state<string | null>(null);
  isWritingHardware = $state(false);
  lastWriteTruncatedCount = $state(0);
  previewSourceMeta = $state<PreviewSourceMeta | null>(null);
  globalBypass = $state<boolean>(false);
  deviceCompareMode = $state<boolean>(false);
  activeCuratedPresetId = $state<string | null>(null);

  stashes = $state<StashedEqPreset[]>([]);
  compareStashId = $state<string | null>(null);
  abActiveStashId = $state<string | null>(null);

  normalizeMode = $state<'absolute' | 'relative'>('absolute');
  normalizeDb = $state(DEFAULT_NORMALIZE_DB);
  normalizeHz = $state(DEFAULT_NORMALIZE_HZ);
  curveVisibility = $state<WorkbenchCurveVisibility>({
    original: true,
    equalized: true,
    peqOnly: false,
    target: true,
    stash: true,
    selectedBand: true,
  });

  originalFrPoints = $state.raw<FrPointDto[]>(MM3A_BASELINE_FR_POINTS.map((p) => ({ ...p })));
  readonly standardTargets: readonly TargetCurveItem[] = STANDARD_TARGET_CURVES;
  officialTargets = $state<TargetCurveItem[]>([]);
  customTargets = $state<TargetCurveItem[]>([]);
  officialCatalogLoading = $state(false);
  selectedTargetId = $state<string | null>(STANDARD_TARGET_CURVES[0]?.id ?? null);
  lastStorageError = $state<CommandError | null>(null);

  private baselineBands = $state.raw<WorkspacePeqBand[]>(toWorkspaceBands(createFlatPeqBands()));
  private baselinePreGainDb = $state(0);
  private undoStack = $state.raw<HistorySnapshot[]>([]);
  private redoStack = $state.raw<HistorySnapshot[]>([]);

  private hasSyncedOnce = false;
  private abDraftBackup: { preGainDb: number; bands: WorkspacePeqBand[] } | null = null;
  private prePreviewDraft: HistorySnapshot | null = null;
  private catalogFetchPromise: Promise<void> | null = null;
  private officialCatalogLoadedAt: number | null = null;
  private attachedTransport: StudioTransport | null = null;
  private unlistenStorageChanged: (() => void) | null = null;
  private storageSyncGen = 0;
  private readonly stashesGate = new LatestRequestGate();
  private readonly customTargetsGate = new LatestRequestGate();
  private readonly curvePointsGate = new LatestRequestGate();
  private readonly catalogGate = new LatestRequestGate();

  private readonly getTransport?: () => StudioTransport | null;
  private readonly getSampleRateHz?: () => number;
  private readonly getHardwareBandLimit?: () => number;
  private readonly applyToDevice?: (
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
  ) => Promise<boolean>;
  private readonly logs?: LogsStore;

  hardwareBandLimit = $derived.by<number>(() => {
    const raw = this.getHardwareBandLimit?.() ?? PEQ_LIMITS.BAND_COUNT;
    return Math.max(
      PEQ_LIMITS.BAND_COUNT,
      Math.min(PEQ_LIMITS.WORKBENCH_MAX_BANDS, Math.round(raw)),
    );
  });
  activeBandsCount = $derived<number>(
    this.bands.filter((band) => band.enabled && band.filter_type !== 'Off').length,
  );
  exceedsHardwareLimit = $derived<boolean>(this.bands.length > this.hardwareBandLimit);
  exceedsCommunityLimit = $derived<boolean>(this.activeBandsCount > PEQ_LIMITS.BAND_COUNT);
  dirty = $derived.by<boolean>(() => {
    if (Math.abs(this.preGainDb - this.baselinePreGainDb) > 0.02) {
      return true;
    }
    return !bandsEqual(this.bands, this.baselineBands);
  });
  suggestedPreGainDb = $derived<number>(
    recommendedPreGainDb(this.bands, this.getSampleRateHz?.() ?? AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ),
  );
  headroomAnalysis = $derived<HeadroomAnalysis>(
    analyzeHeadroom(
      this.bands,
      this.preGainDb,
      this.getSampleRateHz?.() ?? AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
    ),
  );
  deviceBaselineBands = $derived<readonly WorkspacePeqBand[]>(this.baselineBands);
  effectivePreviewBands = $derived.by<WorkspacePeqBand[]>(() => {
    if (this.globalBypass) {
      return this.bands.map((band) => ({ ...band, enabled: false }));
    }
    if (this.deviceCompareMode) {
      return cloneWorkspaceBands(this.baselineBands);
    }
    return this.bands;
  });
  effectivePreviewPreGainDb = $derived.by<number>(() => {
    if (this.globalBypass) return 0;
    if (this.deviceCompareMode) return this.baselinePreGainDb;
    return this.preGainDb;
  });
  canUndo = $derived<boolean>(this.undoStack.length > 0);
  canRedo = $derived<boolean>(this.redoStack.length > 0);
  activeTargetPoints = $derived.by<FrPointDto[] | null>(() => {
    const id = this.selectedTargetId;
    if (!id) return null;
    const found =
      this.standardTargets.find((item) => item.id === id) ??
      this.officialTargets.find((item) => item.id === id) ??
      this.customTargets.find((item) => item.id === id);
    if (!found || found.points.length < 2) return null;
    return found.points;
  });

  constructor(options: EqWorkbenchStoreOptions = {}) {
    this.getTransport = options.getTransport;
    this.getSampleRateHz = options.getSampleRateHz;
    this.getHardwareBandLimit = options.getHardwareBandLimit;
    this.applyToDevice = options.applyToDevice;
    this.logs = options.logs;
  }

  private resolveTransport(): StudioTransport | null {
    return this.attachedTransport ?? this.getTransport?.() ?? null;
  }

  async attachTransport(transport: StudioTransport): Promise<void> {
    const gen = ++this.storageSyncGen;
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.attachedTransport = transport;
    if (transport.subscribeStorageChanged) {
      const unsub = await transport.subscribeStorageChanged((event) => {
        if (gen !== this.storageSyncGen) return;
        if (event.domain === 'all') {
          void this.reloadFromStorage('all');
        } else if (event.domain === 'peq_profiles') {
          void this.reloadFromStorage('stashes');
        } else if (event.domain === 'custom_targets') {
          void this.reloadFromStorage('targets');
        }
      });
      if (gen !== this.storageSyncGen) {
        unsub();
        return;
      }
      this.unlistenStorageChanged = unsub;
    }
    await this.reloadFromStorage('all');
  }

  async reloadFromStorage(scope: 'all' | 'stashes' | 'targets' = 'all'): Promise<void> {
    const transport = this.resolveTransport();
    if (!transport) return;
    const tasks: Promise<void>[] = [];
    if ((scope === 'all' || scope === 'stashes') && transport.storageListPeqProfiles) {
      const ticket = this.stashesGate.next();
      tasks.push(
        transport
          .storageListPeqProfiles('stash')
          .then((rows) => {
            if (!this.stashesGate.isLatest(ticket)) return;
            this.stashes = rows.map(stashFromStorageDto).slice(0, MAX_STASH_ENTRIES);
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            if (this.stashesGate.isLatest(ticket)) {
              this.lastStorageError = normalized;
            }
            this.logs?.push('WARN', 'EQ_STORAGE', `reload stashes failed: ${normalized.message}`);
          })
          .finally(() => {
            this.stashesGate.settle(ticket);
          }),
      );
    }
    if ((scope === 'all' || scope === 'targets') && transport.storageListCustomTargets) {
      const ticket = this.customTargetsGate.next();
      tasks.push(
        transport
          .storageListCustomTargets()
          .then((rows) => {
            if (!this.customTargetsGate.isLatest(ticket)) return;
            this.customTargets = rows
              .map(targetCurveFromStorageDto)
              .filter((item): item is TargetCurveItem => item !== null);
          })
          .catch((err) => {
            const normalized = normalizeCommandError(err);
            if (this.customTargetsGate.isLatest(ticket)) {
              this.lastStorageError = normalized;
            }
            this.logs?.push(
              'WARN',
              'EQ_STORAGE',
              `reload custom targets failed: ${normalized.message}`,
            );
          })
          .finally(() => {
            this.customTargetsGate.settle(ticket);
          }),
      );
    }
    if (tasks.length > 0) {
      await Promise.all(tasks);
    }
  }

  destroy(): void {
    this.storageSyncGen += 1;
    this.stashesGate.invalidate();
    this.customTargetsGate.invalidate();
    this.curvePointsGate.invalidate();
    this.catalogGate.invalidate();
    this.catalogFetchPromise = null;
    this.officialCatalogLoading = false;
    if (this.unlistenStorageChanged) {
      this.unlistenStorageChanged();
      this.unlistenStorageChanged = null;
    }
    this.attachedTransport = null;
  }

  private recordStorageWriteFailure(action: string, err: unknown): void {
    const normalized = normalizeCommandError(err);
    this.lastStorageError = normalized;
    this.logs?.push('WARN', 'EQ_STORAGE', `${action} failed: ${normalized.message}`);
  }

  private captureHistorySnapshot(): HistorySnapshot {
    return {
      bands: cloneWorkspaceBands(this.bands),
      preGainDb: this.preGainDb,
      selectedBandIndex: this.selectedBandIndex,
      activeCuratedPresetId: this.activeCuratedPresetId,
      previewSourceLabel: this.previewSourceLabel,
      previewSourceMeta: this.previewSourceMeta ? { ...this.previewSourceMeta } : null,
    };
  }

  private clearAbOverlayOnEdit(): void {
    if (this.abActiveStashId !== null) {
      this.abActiveStashId = null;
      this.abDraftBackup = null;
    }
    if (this.deviceCompareMode) {
      this.deviceCompareMode = false;
    }
  }

  pushHistory(): void {
    const entry = this.captureHistorySnapshot();
    const next = [...this.undoStack, entry];
    this.undoStack =
      next.length > MAX_HISTORY_ENTRIES ? next.slice(next.length - MAX_HISTORY_ENTRIES) : next;
    this.redoStack = [];
  }

  beginDragHistory(): void {
    this.clearAbOverlayOnEdit();
    this.pushHistory();
  }

  commitChange(): void {
    // 拖拽结束边界锚点；历史已在 beginDragHistory() 时单步入栈。
  }

  selectBand(index: number): void {
    if (this.bands.length === 0) {
      this.selectedBandIndex = 0;
      return;
    }
    this.selectedBandIndex = Math.max(0, Math.min(this.bands.length - 1, Math.floor(index)));
  }

  private pickNextBandFreq(): number {
    for (const candidate of EXTENDED_PEQ_DEFAULT_FREQS_HZ) {
      const occupied = this.bands.some((b) => Math.abs(b.freq_hz - candidate) / candidate < 0.08);
      if (!occupied) {
        return candidate;
      }
    }
    return 1_000;
  }

  addBand(): boolean {
    if (this.bands.length >= PEQ_LIMITS.WORKBENCH_MAX_BANDS) {
      return false;
    }
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.activeCuratedPresetId = null;
    const newBand: WorkspacePeqBand = {
      id: nextBandId(),
      index: this.bands.length,
      freq_hz: this.pickNextBandFreq(),
      q: 1.4,
      gain_db: 0.0,
      filter_type: 'Peaking',
      enabled: true,
    };
    this.bands = [...this.bands, newBand];
    this.selectedBandIndex = this.bands.length - 1;
    return true;
  }

  /**
   * 切换至 MM3A 专属段数架构预设（3/5/8/10/12/16/18 段，平直 0.0 dB 初始化，支持单步 Undo）。
   * 超出当前设备硬件段数上限时拒绝切换并返回 `false`。
   */
  applyBandCountPreset(count: Mm3aBandCountPresetId): boolean {
    const preset = getMm3aBandCountPreset(count);
    if (!preset || preset.count > this.hardwareBandLimit) {
      return false;
    }
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.bands = preset.anchors.map((anchor, index) => ({
      id: nextBandId(),
      index,
      freq_hz: clampFreqHz(anchor.freq_hz),
      q: clampQ(anchor.q),
      gain_db: 0.0,
      filter_type: anchor.filter_type,
      enabled: true,
    }));
    this.preGainDb = 0;
    this.selectedBandIndex = 0;
    this.activeCuratedPresetId = null;
    this.previewSourceLabel = null;
    this.previewSourceMeta = null;
    this.prePreviewDraft = null;
    this.globalBypass = false;
    return true;
  }

  /**
   * 在画布指定频点与增益处新建并选中一个激活频段（受当前硬件段数上限约束，满段时返回 `false`）。
   * 若工作台长度已达上限但存在未启用/`Off` 槽位（例如载入低段数预设后），优先激活首个空闲槽位而不超出上限。
   */
  addBandAt(freqHz: number, gainDb: number): boolean {
    const limit = this.hardwareBandLimit;
    if (this.activeBandsCount >= limit) {
      return false;
    }
    const clampedFreq = clampFreqHz(freqHz);
    const clampedGain = clampGainDb(gainDb);

    if (this.bands.length < limit) {
      this.clearAbOverlayOnEdit();
      this.pushHistory();
      this.activeCuratedPresetId = null;
      const newBand: WorkspacePeqBand = {
        id: nextBandId(),
        index: this.bands.length,
        freq_hz: clampedFreq,
        q: 1.4,
        gain_db: clampedGain,
        filter_type: 'Peaking',
        enabled: true,
      };
      this.bands = [...this.bands, newBand];
      this.selectedBandIndex = this.bands.length - 1;
      return true;
    }

    const inactiveIndex = this.bands.findIndex(
      (band) => !band.enabled || band.filter_type === 'Off',
    );
    if (inactiveIndex < 0) {
      return false;
    }
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.activeCuratedPresetId = null;
    this.bands = this.bands.map((band, idx) =>
      idx === inactiveIndex
        ? {
            ...band,
            freq_hz: clampedFreq,
            q: 1.4,
            gain_db: clampedGain,
            filter_type: 'Peaking',
            enabled: true,
          }
        : band,
    );
    this.selectedBandIndex = inactiveIndex;
    return true;
  }

  removeBand(index: number): boolean {
    if (this.bands.length <= 1 || index < 0 || index >= this.bands.length) {
      return false;
    }
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.activeCuratedPresetId = null;
    const next = this.bands
      .filter((_, idx) => idx !== index)
      .map((band, idx) => ({ ...band, index: idx }));
    this.bands = next;
    this.selectedBandIndex = Math.max(0, Math.min(next.length - 1, this.selectedBandIndex));
    return true;
  }

  resetBand(index: number): void {
    if (index < 0 || index >= this.bands.length) return;
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.activeCuratedPresetId = null;
    this.bands = this.bands.map((band, idx) =>
      idx === index
        ? {
            ...band,
            q: 1.0,
            gain_db: 0.0,
            filter_type: 'Peaking',
            enabled: true,
          }
        : band,
    );
  }

  sortBandsByFreq(): void {
    if (this.bands.length <= 1) return;
    const selectedId = this.bands[this.selectedBandIndex]?.id ?? null;
    const sorted = sortBandsByFrequency(this.bands);
    const unchanged = sorted.every((band, idx) => band.id === this.bands[idx]?.id);
    if (unchanged) return;
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.bands = sorted;
    if (selectedId) {
      const nextIdx = sorted.findIndex((band) => band.id === selectedId);
      if (nextIdx >= 0) {
        this.selectedBandIndex = nextIdx;
      }
    }
  }

  toggleGlobalBypass(): boolean {
    this.globalBypass = !this.globalBypass;
    return this.globalBypass;
  }

  toggleDeviceVsDraftCompare(): boolean {
    if (this.abActiveStashId !== null) {
      this.toggleAbCompare();
    }
    this.deviceCompareMode = !this.deviceCompareMode;
    if (this.deviceCompareMode && this.globalBypass) {
      this.globalBypass = false;
    }
    return this.deviceCompareMode;
  }

  loadCuratedPreset(presetId: string): boolean {
    const preset = getMm3aPresetById(presetId);
    if (!preset) return false;
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.bands = toWorkspaceBands(preset.bands);
    this.preGainDb = Math.round(clampPreGainDb(preset.preGainDb) * 100) / 100;
    this.selectedBandIndex = 0;
    this.activeCuratedPresetId = preset.id;
    this.previewSourceLabel = null;
    this.previewSourceMeta = null;
    this.prePreviewDraft = null;
    this.globalBypass = false;
    return true;
  }

  toggleBandEnabled(index: number): void {
    if (index < 0 || index >= this.bands.length) return;
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.activeCuratedPresetId = null;
    this.bands = this.bands.map((band, idx) =>
      idx === index ? { ...band, enabled: !band.enabled } : band,
    );
  }

  updateBand(index: number, patch: WorkbenchBandPatch, recordHistory = true): void {
    if (index < 0 || index >= this.bands.length) return;
    this.clearAbOverlayOnEdit();
    if (recordHistory) {
      this.pushHistory();
    }
    this.activeCuratedPresetId = null;
    this.bands = this.bands.map((band, idx) => {
      if (idx !== index) return band;
      return {
        ...band,
        freq_hz: patch.freq_hz !== undefined ? clampFreqHz(patch.freq_hz) : band.freq_hz,
        q: patch.q !== undefined ? clampQ(patch.q) : band.q,
        gain_db: patch.gain_db !== undefined ? clampGainDb(patch.gain_db) : band.gain_db,
        filter_type: patch.filter_type ?? band.filter_type,
        enabled: patch.enabled ?? band.enabled,
      };
    });
  }

  updateBandLive(index: number, patch: WorkbenchBandPatch): void {
    this.updateBand(index, patch, false);
  }

  setPreGain(db: number, recordHistory = true): void {
    this.clearAbOverlayOnEdit();
    const clamped = Math.round(clampPreGainDb(db) * 100) / 100;
    if (Math.abs(clamped - this.preGainDb) < 0.001) return;
    if (recordHistory) {
      this.pushHistory();
    }
    this.activeCuratedPresetId = null;
    this.preGainDb = clamped;
  }

  applyRecommendedPreGain(): void {
    this.setPreGain(this.suggestedPreGainDb, true);
  }

  applySuggestedPreGain(): void {
    const analysis = analyzeHeadroom(
      this.bands,
      this.preGainDb,
      this.getSampleRateHz?.() ?? AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ,
    );
    this.setPreGain(analysis.suggestedPreGainDb, true);
  }

  resetFlat(): void {
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    const matchedPreset = getMm3aBandCountPreset(this.bands.length);
    if (matchedPreset) {
      this.bands = matchedPreset.anchors.map((anchor, index) => ({
        id: nextBandId(),
        index,
        freq_hz: clampFreqHz(anchor.freq_hz),
        q: clampQ(anchor.q),
        gain_db: 0.0,
        filter_type: anchor.filter_type,
        enabled: true,
      }));
    } else {
      this.bands = toWorkspaceBands(createFlatPeqBands());
    }
    this.preGainDb = 0;
    this.selectedBandIndex = 0;
    this.previewSourceLabel = null;
    this.previewSourceMeta = null;
    this.prePreviewDraft = null;
    this.activeCuratedPresetId = null;
  }

  undo(): boolean {
    if (this.undoStack.length === 0) return false;
    this.clearAbOverlayOnEdit();
    const current = this.captureHistorySnapshot();
    const previous = this.undoStack[this.undoStack.length - 1];
    this.undoStack = this.undoStack.slice(0, -1);
    const nextRedo = [...this.redoStack, current];
    this.redoStack =
      nextRedo.length > MAX_HISTORY_ENTRIES
        ? nextRedo.slice(nextRedo.length - MAX_HISTORY_ENTRIES)
        : nextRedo;
    this.bands = cloneWorkspaceBands(previous.bands);
    this.preGainDb = previous.preGainDb;
    this.selectedBandIndex = Math.max(
      0,
      Math.min(this.bands.length - 1, previous.selectedBandIndex),
    );
    this.activeCuratedPresetId = previous.activeCuratedPresetId;
    this.previewSourceLabel = previous.previewSourceLabel;
    this.previewSourceMeta = previous.previewSourceMeta ? { ...previous.previewSourceMeta } : null;
    if (!previous.previewSourceLabel) {
      this.prePreviewDraft = null;
    }
    return true;
  }

  redo(): boolean {
    if (this.redoStack.length === 0) return false;
    this.clearAbOverlayOnEdit();
    const current = this.captureHistorySnapshot();
    const next = this.redoStack[this.redoStack.length - 1];
    this.redoStack = this.redoStack.slice(0, -1);
    const nextUndo = [...this.undoStack, current];
    this.undoStack =
      nextUndo.length > MAX_HISTORY_ENTRIES
        ? nextUndo.slice(nextUndo.length - MAX_HISTORY_ENTRIES)
        : nextUndo;
    this.bands = cloneWorkspaceBands(next.bands);
    this.preGainDb = next.preGainDb;
    this.selectedBandIndex = Math.max(0, Math.min(this.bands.length - 1, next.selectedBandIndex));
    this.activeCuratedPresetId = next.activeCuratedPresetId;
    this.previewSourceLabel = next.previewSourceLabel;
    this.previewSourceMeta = next.previewSourceMeta ? { ...next.previewSourceMeta } : null;
    if (!next.previewSourceLabel) {
      this.prePreviewDraft = null;
    }
    return true;
  }

  saveCurrentToStash(name?: string): StashedEqPreset {
    const label = name?.trim() || `Stash #${this.stashes.length + 1}`;
    const entry: StashedEqPreset = {
      id: `stash-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      name: label,
      createdAt: new Date().toISOString(),
      preGainDb: clampPreGainDb(this.preGainDb),
      bands: cloneWorkspaceBands(this.bands),
    };
    const removedOverflow = this.stashes.slice(MAX_STASH_ENTRIES - 1);
    const next = [entry, ...this.stashes].slice(0, MAX_STASH_ENTRIES);
    this.stashes = next;
    const transport = this.resolveTransport();
    if (transport?.storageUpsertPeqProfile) {
      void transport
        .storageUpsertPeqProfile(stashToStorageDto(entry, 0))
        .catch((err) => this.recordStorageWriteFailure('saveStash', err));
    }
    if (transport?.storageDeletePeqProfile) {
      for (const dropped of removedOverflow) {
        void transport
          .storageDeletePeqProfile(dropped.id)
          .catch((err) => this.recordStorageWriteFailure('pruneStash', err));
      }
    }
    return entry;
  }

  loadStash(id: string): boolean {
    const target = this.stashes.find((item) => item.id === id);
    if (!target) return false;
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.bands = cloneWorkspaceBands(target.bands);
    this.preGainDb = clampPreGainDb(target.preGainDb);
    this.selectedBandIndex = 0;
    this.prePreviewDraft = null;
    this.previewSourceLabel = null;
    this.previewSourceMeta = null;
    this.activeCuratedPresetId = null;
    return true;
  }

  toggleCompareStash(id: string): void {
    if (!this.stashes.some((item) => item.id === id)) {
      return;
    }
    this.compareStashId = this.compareStashId === id ? null : id;
  }

  toggleAbCompare(): boolean {
    if (this.abActiveStashId !== null) {
      if (this.abDraftBackup) {
        this.bands = cloneWorkspaceBands(this.abDraftBackup.bands);
        this.preGainDb = this.abDraftBackup.preGainDb;
        this.selectedBandIndex = Math.max(
          0,
          Math.min(this.bands.length - 1, this.selectedBandIndex),
        );
      }
      this.abActiveStashId = null;
      this.abDraftBackup = null;
      return true;
    }

    const target =
      (this.compareStashId ? this.stashes.find((item) => item.id === this.compareStashId) : null) ??
      this.stashes[0] ??
      null;
    if (!target) {
      return false;
    }
    this.abDraftBackup = {
      preGainDb: this.preGainDb,
      bands: cloneWorkspaceBands(this.bands),
    };
    this.bands = cloneWorkspaceBands(target.bands);
    this.preGainDb = clampPreGainDb(target.preGainDb);
    this.selectedBandIndex = Math.max(0, Math.min(this.bands.length - 1, this.selectedBandIndex));
    this.abActiveStashId = target.id;
    return true;
  }

  deleteStash(id: string): void {
    if (this.abActiveStashId === id) {
      this.toggleAbCompare();
    }
    if (this.compareStashId === id) {
      this.compareStashId = null;
    }
    const next = this.stashes.filter((item) => item.id !== id);
    this.stashes = next;
    const transport = this.resolveTransport();
    if (transport?.storageDeletePeqProfile) {
      void transport
        .storageDeletePeqProfile(id)
        .catch((err) => this.recordStorageWriteFailure('deleteStash', err));
    }
  }

  setNormalizeMode(mode: 'absolute' | 'relative'): void {
    this.normalizeMode = mode;
  }

  setNormalizeDb(db: number): void {
    if (!Number.isFinite(db)) return;
    this.normalizeDb = Math.max(MIN_NORMALIZE_DB, Math.min(MAX_NORMALIZE_DB, db));
  }

  setNormalizeHz(hz: number): void {
    if (!Number.isFinite(hz)) return;
    this.normalizeHz = clampFreqHz(hz);
  }

  resetNormalize(): void {
    this.normalizeMode = 'absolute';
    this.normalizeDb = DEFAULT_NORMALIZE_DB;
    this.normalizeHz = DEFAULT_NORMALIZE_HZ;
  }

  toggleCurveVisibility(key: keyof WorkbenchCurveVisibility): void {
    this.curveVisibility = {
      ...this.curveVisibility,
      [key]: !this.curveVisibility[key],
    };
  }

  async loadOfficialFrCatalog(options?: { force?: boolean }): Promise<void> {
    const force = options?.force === true;
    if (!force && this.catalogFetchPromise) {
      return this.catalogFetchPromise;
    }
    if (
      options?.force === false &&
      this.officialCatalogLoadedAt !== null &&
      Date.now() - this.officialCatalogLoadedAt < OFFICIAL_FR_CATALOG_TTL_MS
    ) {
      return;
    }
    const transport = this.getTransport?.() ?? null;
    if (!transport) return;

    const ticket = this.catalogGate.next();
    this.officialCatalogLoading = true;
    const task = (async () => {
      try {
        const catalog = await transport.fetchOfficialFrCatalog();
        if (!this.catalogGate.isLatest(ticket)) return;
        if (catalog.mm3aOriginalPoints.length >= 2) {
          this.originalFrPoints = catalog.mm3aOriginalPoints.map((p) => ({ ...p }));
        }
        const existingPointsById = new Map(
          this.officialTargets.map((item) => [item.id, item.points]),
        );
        this.officialTargets = catalog.referenceCurves.map((item) => {
          const id = `official-${item.uuid}`;
          return {
            id,
            name: item.name,
            group: 'official',
            file: item.file,
            tags: [...item.tags],
            points: existingPointsById.get(id) ?? [],
          };
        });
        this.officialCatalogLoadedAt = Date.now();
      } catch (err) {
        const normalized = normalizeCommandError(err);
        if (this.catalogGate.isLatest(ticket)) {
          this.lastStorageError = normalized;
        }
        this.logs?.push('WARN', 'FR_CATALOG', `${normalized.code}: ${normalized.message}`);
      } finally {
        if (this.catalogGate.isLatest(ticket)) {
          this.officialCatalogLoading = false;
          this.catalogFetchPromise = null;
        }
        this.catalogGate.settle(ticket);
      }
    })();

    this.catalogFetchPromise = task;
    return task;
  }

  async selectTargetCurve(id: string | null): Promise<void> {
    this.selectedTargetId = id;
    if (!id) {
      this.curvePointsGate.invalidate();
      return;
    }
    const official = this.officialTargets.find((item) => item.id === id);
    if (!official || official.points.length >= 2 || !official.file) {
      this.curvePointsGate.invalidate();
      return;
    }
    const transport = this.getTransport?.() ?? null;
    if (!transport) return;
    const ticket = this.curvePointsGate.next();
    try {
      const points = await transport.fetchReferenceCurvePoints(official.file);
      if (!this.curvePointsGate.isLatest(ticket)) return;
      if (points.length >= 2) {
        this.officialTargets = this.officialTargets.map((item) =>
          item.id === id ? { ...item, points } : item,
        );
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      if (this.curvePointsGate.isLatest(ticket)) {
        this.lastStorageError = normalized;
      }
      this.logs?.push('WARN', 'FR_CATALOG', `${normalized.code}: ${normalized.message}`);
    } finally {
      this.curvePointsGate.settle(ticket);
    }
  }

  importCustomTargetFile(name: string, text: string): TargetCurveItem | null {
    const points = parseFrequencyResponseText(text);
    if (points.length < 2) {
      return null;
    }
    const cleanName =
      name
        .trim()
        .replace(/\.(csv|txt|frd)$/i, '')
        .slice(0, 48) || `Custom Target ${this.customTargets.length + 1}`;
    const item: TargetCurveItem = {
      id: `custom-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      name: cleanName,
      group: 'mine',
      points,
      tags: ['Custom'],
    };
    const next = [item, ...this.customTargets];
    this.customTargets = next;
    const transport = this.resolveTransport();
    if (transport?.storageUpsertCustomTarget) {
      void transport
        .storageUpsertCustomTarget(targetCurveToStorageDto(item))
        .catch((err) => this.recordStorageWriteFailure('saveCustomTarget', err));
    }
    this.selectedTargetId = item.id;
    return item;
  }

  removeCustomTarget(id: string): void {
    const next = this.customTargets.filter((item) => item.id !== id);
    this.customTargets = next;
    const transport = this.resolveTransport();
    if (transport?.storageDeleteCustomTarget) {
      void transport
        .storageDeleteCustomTarget(id)
        .catch((err) => this.recordStorageWriteFailure('deleteCustomTarget', err));
    }
    if (this.selectedTargetId === id) {
      this.selectedTargetId = this.standardTargets[0]?.id ?? null;
    }
  }

  loadExternalPreset(
    bands: readonly PeqBand[],
    preGainDb: number,
    sourceLabel: string | null = null,
    meta?: Partial<PreviewSourceMeta>,
  ): void {
    if (bands.length === 0) return;
    this.clearAbOverlayOnEdit();
    // 首次进入外部预览前备份原始草稿，退出预览时完整还原；连续预览多个预设保留最初草稿。
    if (sourceLabel && this.prePreviewDraft === null) {
      this.prePreviewDraft = this.captureHistorySnapshot();
    } else if (!sourceLabel) {
      this.prePreviewDraft = null;
    }
    this.pushHistory();
    this.bands = toWorkspaceBands(bands);
    this.preGainDb = Math.round(clampPreGainDb(preGainDb) * 100) / 100;
    this.selectedBandIndex = 0;
    this.previewSourceLabel = sourceLabel;
    this.previewSourceMeta = sourceLabel
      ? {
          title: meta?.title ?? sourceLabel,
          author: meta?.author ?? null,
          summary: meta?.summary ?? null,
          presetId: meta?.presetId ?? null,
        }
      : null;
    this.activeCuratedPresetId = null;
  }

  clearPreviewSource(): void {
    if (this.prePreviewDraft) {
      const backup = this.prePreviewDraft;
      this.prePreviewDraft = null;
      this.clearAbOverlayOnEdit();
      this.bands = cloneWorkspaceBands(backup.bands);
      this.preGainDb = backup.preGainDb;
      this.selectedBandIndex = Math.max(
        0,
        Math.min(this.bands.length - 1, backup.selectedBandIndex),
      );
      this.activeCuratedPresetId = backup.activeCuratedPresetId;
    }
    this.previewSourceLabel = null;
    this.previewSourceMeta = null;
  }

  /** 设备断连时保留 `prePreviewDraft` 与预览来源以便安全退出还原；切轨/换设备时先还原草稿再清理。 */
  clearDeviceTransientState(reason?: 'disconnected' | 'track_changed' | 'device_changed'): void {
    this.clearAbOverlayOnEdit();
    if (reason === 'disconnected') {
      return;
    }
    this.clearPreviewSource();
  }

  syncFromDevice(bands: readonly PeqBand[], preGainDb: number, force = false): void {
    if (bands.length === 0) return;
    const normalizedBands = trimTrailingExtendedOffBands(bands);
    const safePreGain = Math.round(clampPreGainDb(preGainDb) * 100) / 100;
    const incomingBaseline = toWorkspaceBandsPreservingIds(normalizedBands, this.baselineBands);
    const baselineUnchanged =
      this.hasSyncedOnce &&
      bandsEqual(this.baselineBands, incomingBaseline) &&
      Math.abs(safePreGain - this.baselinePreGainDb) <= 0.02;

    if (baselineUnchanged && !force) {
      return;
    }

    const shouldOverwrite = force || !this.hasSyncedOnce || !this.dirty;
    this.baselineBands = cloneWorkspaceBands(incomingBaseline);
    this.baselinePreGainDb = safePreGain;
    this.hasSyncedOnce = true;

    if (shouldOverwrite) {
      this.clearAbOverlayOnEdit();
      const nextBands = toWorkspaceBandsPreservingIds(normalizedBands, this.bands);
      if (!bandsEqual(this.bands, nextBands) || this.bands.length !== nextBands.length) {
        this.bands = nextBands;
      }
      if (Math.abs(this.preGainDb - safePreGain) > 0.001) {
        this.preGainDb = safePreGain;
      }
      const clampedIndex = Math.max(0, Math.min(this.bands.length - 1, this.selectedBandIndex));
      if (this.selectedBandIndex !== clampedIndex) {
        this.selectedBandIndex = clampedIndex;
      }
      if (force) {
        this.prePreviewDraft = null;
        this.previewSourceLabel = null;
        this.previewSourceMeta = null;
      }
    }
  }

  /**
   * 构造严格符合当前硬件段数上限（8 或 18 段，索引 `0..limit-1` 唯一递增、`preGainDb <= 0` dB）的原子写入载荷。
   * 未用槽位确定性补齐为旁路 `Off` 占位（1000 Hz / Q 0.75 / 0 dB），避免切回低段数方案时残留高段位系数。
   * 当工作台超过硬件上限时优先保留已启用且非 `Off` 的前 `limit` 段，并在 `truncatedCount` 返回超出段数。
   */
  buildHardwarePayload(): HardwarePeqPayload {
    const limit = this.hardwareBandLimit;
    const safePreGain = Math.round(clampPreGainDb(this.preGainDb) * 100) / 100;

    if (this.bands.length <= limit) {
      const hwBands: PeqBand[] = [];
      for (let i = 0; i < limit; i++) {
        const src = this.bands[i];
        if (src) {
          hwBands.push({
            index: i,
            freq_hz: clampFreqHz(src.freq_hz),
            q: clampQ(src.q),
            gain_db: clampGainDb(src.gain_db),
            filter_type: src.enabled ? src.filter_type : 'Off',
          });
        } else {
          hwBands.push(createBypassPeqBand(i));
        }
      }
      return { bands: hwBands, preGainDb: safePreGain, truncatedCount: 0 };
    }

    const enabledActive = this.bands.filter((b) => b.enabled && b.filter_type !== 'Off');
    const disabledOrOff = this.bands.filter((b) => !b.enabled || b.filter_type === 'Off');
    const selected = [...enabledActive, ...disabledOrOff].slice(0, limit);
    const truncatedCount = Math.max(0, enabledActive.length - limit);

    const hwBands: PeqBand[] = selected.map((src, index) => ({
      index, freq_hz: clampFreqHz(src.freq_hz), q: clampQ(src.q), gain_db: clampGainDb(src.gain_db), filter_type: src.enabled ? src.filter_type : 'Off',
    }));
    return { bands: hwBands, preGainDb: safePreGain, truncatedCount };
  }

  /** 构造符合官方调音社区 8 段上限的发布载荷；有效启用段数超出 8 段时拒绝静默截断并返回 `ok: false`。 */
  buildCommunityPayload(): CommunityPeqPayload {
    const communityLimit = PEQ_LIMITS.BAND_COUNT;
    const safePreGain = Math.round(clampPreGainDb(this.preGainDb) * 100) / 100;
    const activeBands = this.bands.filter((b) => b.enabled && b.filter_type !== 'Off');
    if (activeBands.length > communityLimit) {
      return { ok: false, bands: [], preGainDb: safePreGain, exceededActiveCount: activeBands.length - communityLimit };
    }
    const bands: PeqBand[] = Array.from({ length: communityLimit }, (_, i) => {
      const src = activeBands[i];
      return src ? { index: i, freq_hz: clampFreqHz(src.freq_hz), q: clampQ(src.q), gain_db: clampGainDb(src.gain_db), filter_type: src.filter_type } : createBypassPeqBand(i);
    });
    return { ok: true, bands, preGainDb: safePreGain, exceededActiveCount: 0 };
  }

  async writeToDeviceWithReport(persist = true): Promise<{ ok: boolean; truncatedCount: number }> {
    if (!this.applyToDevice || this.isWritingHardware) return { ok: false, truncatedCount: 0 };
    const payload = this.buildHardwarePayload();
    const prevBaselineBands = this.baselineBands;
    const prevBaselinePreGain = this.baselinePreGainDb;
    this.isWritingHardware = true;
    try {
      const ok = await this.applyToDevice(payload.bands, payload.preGainDb, persist);
      if (!ok) { this.lastWriteTruncatedCount = 0; return { ok: false, truncatedCount: 0 }; }
      this.clearAbOverlayOnEdit();
      const syncedDuringWrite = this.baselineBands !== prevBaselineBands || Math.abs(this.baselinePreGainDb - prevBaselinePreGain) > 0.001;
      if (syncedDuringWrite) { if (Math.abs(this.preGainDb - this.baselinePreGainDb) > 0.02) this.preGainDb = this.baselinePreGainDb; }
      else { this.baselineBands = cloneWorkspaceBands(this.bands); this.baselinePreGainDb = payload.preGainDb; }
      this.hasSyncedOnce = true;
      this.prePreviewDraft = null; this.previewSourceLabel = null; this.previewSourceMeta = null;
      this.lastWriteTruncatedCount = payload.truncatedCount;
      if (payload.truncatedCount > 0) this.logs?.push('WARN', 'EQ_WRITE', `Hardware PEQ write truncated ${payload.truncatedCount} band(s) (limit=${this.hardwareBandLimit})`);
      return { ok: true, truncatedCount: payload.truncatedCount };
    } finally { this.isWritingHardware = false; }
  }

  async writeToDevice(persist = true): Promise<boolean> { return (await this.writeToDeviceWithReport(persist)).ok; }
}
