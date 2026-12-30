import {
  AUDIO_DEFAULTS,
  clampPreGainDb,
  createFlatPeqBands,
  DEFAULT_PEQ_FREQS_HZ,
  EXTENDED_PEQ_DEFAULT_FREQS_HZ,
  MM3A_BASELINE_FR_POINTS,
  PEQ_LIMITS,
  STANDARD_TARGET_CURVES,
} from '../constants';
import { parseFrequencyResponseText, recommendedPreGainDb } from '../peq-math';
import { normalizeCommandError, type StudioTransport } from '../transport';
import type {
  FrPointDto,
  PeqBand,
  StashedEqPreset,
  TargetCurveItem,
  WorkspacePeqBand,
} from '../types';
import type { LogsStore } from './logs.svelte';

const STASHES_STORAGE_KEY = 'mm3a-studio:eq-workbench-stashes';
const CUSTOM_TARGETS_STORAGE_KEY = 'mm3a-studio:eq-workbench-custom-targets';
const MAX_HISTORY_ENTRIES = 50;
const MAX_STASH_ENTRIES = 6;
const DEFAULT_NORMALIZE_DB = 60;
const DEFAULT_NORMALIZE_HZ = 500;
const MIN_NORMALIZE_DB = 20;
const MAX_NORMALIZE_DB = 120;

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

interface HistorySnapshot {
  bands: WorkspacePeqBand[];
  preGainDb: number;
  selectedBandIndex: number;
}

export interface EqWorkbenchStoreOptions {
  getTransport?: () => StudioTransport | null;
  getSampleRateHz?: () => number;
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
  return Math.round(clamped * 100) / 100;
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

function bandsEqual(a: readonly WorkspacePeqBand[], b: readonly WorkspacePeqBand[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const ba = a[i];
    const bb = b[i];
    if (
      ba.filter_type !== bb.filter_type ||
      ba.enabled !== bb.enabled ||
      Math.abs(ba.freq_hz - bb.freq_hz) > 0.5 ||
      Math.abs(ba.q - bb.q) > 0.005 ||
      Math.abs(ba.gain_db - bb.gain_db) > 0.01
    ) {
      return false;
    }
  }
  return true;
}

function loadStashesFromStorage(): StashedEqPreset[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem(STASHES_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const valid: StashedEqPreset[] = [];
    for (const item of parsed) {
      if (
        typeof item === 'object' &&
        item !== null &&
        typeof (item as Record<string, unknown>).id === 'string' &&
        typeof (item as Record<string, unknown>).name === 'string' &&
        typeof (item as Record<string, unknown>).preGainDb === 'number' &&
        Array.isArray((item as Record<string, unknown>).bands)
      ) {
        const rec = item as StashedEqPreset;
        valid.push({
          id: rec.id,
          name: rec.name,
          createdAt: typeof rec.createdAt === 'string' ? rec.createdAt : new Date().toISOString(),
          preGainDb: clampPreGainDb(rec.preGainDb),
          bands: toWorkspaceBands(rec.bands),
        });
      }
    }
    return valid.slice(0, MAX_STASH_ENTRIES);
  } catch {
    return [];
  }
}

function saveStashesToStorage(stashes: readonly StashedEqPreset[]): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(STASHES_STORAGE_KEY, JSON.stringify(stashes));
  } catch {
    // 受限或满配额环境保留内存态，不阻断编辑。
  }
}

function loadCustomTargetsFromStorage(): TargetCurveItem[] {
  if (typeof localStorage === 'undefined') return [];
  try {
    const raw = localStorage.getItem(CUSTOM_TARGETS_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const valid: TargetCurveItem[] = [];
    for (const item of parsed) {
      if (
        typeof item === 'object' &&
        item !== null &&
        typeof (item as Record<string, unknown>).id === 'string' &&
        typeof (item as Record<string, unknown>).name === 'string' &&
        Array.isArray((item as Record<string, unknown>).points)
      ) {
        const rec = item as TargetCurveItem;
        const points = rec.points.filter(
          (p): p is FrPointDto =>
            typeof p === 'object' &&
            p !== null &&
            typeof p.freqHz === 'number' &&
            typeof p.splDb === 'number' &&
            Number.isFinite(p.freqHz) &&
            Number.isFinite(p.splDb),
        );
        if (points.length >= 2) {
          valid.push({
            id: rec.id,
            name: rec.name,
            group: 'mine',
            points,
            tags: Array.isArray(rec.tags) ? rec.tags : ['Custom'],
          });
        }
      }
    }
    return valid;
  } catch {
    return [];
  }
}

function saveCustomTargetsToStorage(targets: readonly TargetCurveItem[]): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(CUSTOM_TARGETS_STORAGE_KEY, JSON.stringify(targets));
  } catch {
    // 忽略存储写入限制。
  }
}

/**
 * MM3A Studio 独立调音工作台 Store（Svelte 5 Runes）：
 * 支持任意 1..16 段可扩展 PEQ 编辑、50 步 Undo/Redo、暂存 EQ 与一键 A/B 切换、
 * 60 dB @ 500 Hz 绝对/相对归一化视图、官方/自导入目标频响库，以及安全下发 8 段硬件载荷。
 */
export class EqWorkbenchStore {
  bands = $state<WorkspacePeqBand[]>(toWorkspaceBands(createFlatPeqBands()));
  preGainDb = $state(0);
  selectedBandIndex = $state(0);
  previewSourceLabel = $state<string | null>(null);

  stashes = $state<StashedEqPreset[]>(loadStashesFromStorage());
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
  customTargets = $state<TargetCurveItem[]>(loadCustomTargetsFromStorage());
  officialCatalogLoading = $state(false);
  selectedTargetId = $state<string | null>(STANDARD_TARGET_CURVES[0]?.id ?? null);

  private baselineBands = $state.raw<WorkspacePeqBand[]>(toWorkspaceBands(createFlatPeqBands()));
  private baselinePreGainDb = $state(0);
  private undoStack = $state.raw<HistorySnapshot[]>([]);
  private redoStack = $state.raw<HistorySnapshot[]>([]);

  private hasSyncedOnce = false;
  private abDraftBackup: { preGainDb: number; bands: WorkspacePeqBand[] } | null = null;
  private catalogFetchPromise: Promise<void> | null = null;

  private readonly getTransport?: () => StudioTransport | null;
  private readonly getSampleRateHz?: () => number;
  private readonly applyToDevice?: (
    bands: PeqBand[],
    preGainDb: number,
    persist: boolean,
  ) => Promise<boolean>;
  private readonly logs?: LogsStore;

  hardwareBandLimit = $derived<number>(PEQ_LIMITS.BAND_COUNT);
  activeBandsCount = $derived<number>(
    this.bands.filter((band) => band.enabled && band.filter_type !== 'Off').length,
  );
  exceedsHardwareLimit = $derived<boolean>(this.bands.length > this.hardwareBandLimit);
  dirty = $derived.by<boolean>(() => {
    if (Math.abs(this.preGainDb - this.baselinePreGainDb) > 0.01) {
      return true;
    }
    return !bandsEqual(this.bands, this.baselineBands);
  });
  suggestedPreGainDb = $derived<number>(
    recommendedPreGainDb(this.bands, this.getSampleRateHz?.() ?? AUDIO_DEFAULTS.SAMPLE_RATE_48K_HZ),
  );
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
    this.applyToDevice = options.applyToDevice;
    this.logs = options.logs;
  }

  private captureHistorySnapshot(): HistorySnapshot {
    return {
      bands: cloneWorkspaceBands(this.bands),
      preGainDb: this.preGainDb,
      selectedBandIndex: this.selectedBandIndex,
    };
  }

  private clearAbOverlayOnEdit(): void {
    if (this.abActiveStashId !== null) {
      this.abActiveStashId = null;
      this.abDraftBackup = null;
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

  removeBand(index: number): boolean {
    if (this.bands.length <= 1 || index < 0 || index >= this.bands.length) {
      return false;
    }
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    const next = this.bands
      .filter((_, idx) => idx !== index)
      .map((band, idx) => ({ ...band, index: idx }));
    this.bands = next;
    this.selectedBandIndex = Math.max(0, Math.min(next.length - 1, this.selectedBandIndex));
    return true;
  }

  toggleBandEnabled(index: number): void {
    if (index < 0 || index >= this.bands.length) return;
    this.clearAbOverlayOnEdit();
    this.pushHistory();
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
    this.preGainDb = clamped;
  }

  applyRecommendedPreGain(): void {
    this.setPreGain(this.suggestedPreGainDb, true);
  }

  resetFlat(): void {
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.bands = toWorkspaceBands(createFlatPeqBands());
    this.preGainDb = 0;
    this.selectedBandIndex = 0;
    this.previewSourceLabel = null;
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
    const next = [entry, ...this.stashes].slice(0, MAX_STASH_ENTRIES);
    this.stashes = next;
    saveStashesToStorage(next);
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
    this.previewSourceLabel = target.name;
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
    saveStashesToStorage(next);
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

  async loadOfficialFrCatalog(): Promise<void> {
    if (this.catalogFetchPromise) {
      return this.catalogFetchPromise;
    }
    const transport = this.getTransport?.() ?? null;
    if (!transport) return;

    this.officialCatalogLoading = true;
    const task = (async () => {
      try {
        const catalog = await transport.fetchOfficialFrCatalog();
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
      } catch (err) {
        const normalized = normalizeCommandError(err);
        this.logs?.push('WARN', 'FR_CATALOG', `${normalized.code}: ${normalized.message}`);
      } finally {
        this.officialCatalogLoading = false;
        this.catalogFetchPromise = null;
      }
    })();

    this.catalogFetchPromise = task;
    return task;
  }

  async selectTargetCurve(id: string | null): Promise<void> {
    this.selectedTargetId = id;
    if (!id) return;
    const official = this.officialTargets.find((item) => item.id === id);
    if (!official || official.points.length >= 2 || !official.file) {
      return;
    }
    const transport = this.getTransport?.() ?? null;
    if (!transport) return;
    try {
      const points = await transport.fetchReferenceCurvePoints(official.file);
      if (points.length >= 2) {
        this.officialTargets = this.officialTargets.map((item) =>
          item.id === id ? { ...item, points } : item,
        );
      }
    } catch (err) {
      const normalized = normalizeCommandError(err);
      this.logs?.push('WARN', 'FR_CATALOG', `${normalized.code}: ${normalized.message}`);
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
    saveCustomTargetsToStorage(next);
    this.selectedTargetId = item.id;
    return item;
  }

  removeCustomTarget(id: string): void {
    const next = this.customTargets.filter((item) => item.id !== id);
    this.customTargets = next;
    saveCustomTargetsToStorage(next);
    if (this.selectedTargetId === id) {
      this.selectedTargetId = this.standardTargets[0]?.id ?? null;
    }
  }

  loadExternalPreset(
    bands: readonly PeqBand[],
    preGainDb: number,
    sourceLabel: string | null = null,
  ): void {
    if (bands.length === 0) return;
    this.clearAbOverlayOnEdit();
    this.pushHistory();
    this.bands = toWorkspaceBands(bands);
    this.preGainDb = Math.round(clampPreGainDb(preGainDb) * 100) / 100;
    this.selectedBandIndex = 0;
    this.previewSourceLabel = sourceLabel;
  }

  clearPreviewSource(): void {
    this.previewSourceLabel = null;
  }

  syncFromDevice(bands: readonly PeqBand[], preGainDb: number, force = false): void {
    if (bands.length === 0) return;
    const incoming = toWorkspaceBands(bands);
    const safePreGain = Math.round(clampPreGainDb(preGainDb) * 100) / 100;
    const shouldOverwrite = force || !this.hasSyncedOnce || !this.dirty;

    this.baselineBands = cloneWorkspaceBands(incoming);
    this.baselinePreGainDb = safePreGain;
    this.hasSyncedOnce = true;

    if (shouldOverwrite) {
      this.clearAbOverlayOnEdit();
      this.bands = cloneWorkspaceBands(incoming);
      this.preGainDb = safePreGain;
      this.selectedBandIndex = Math.max(0, Math.min(this.bands.length - 1, this.selectedBandIndex));
      if (force) {
        this.previewSourceLabel = null;
      }
    }
  }

  /**
   * 构造严格符合 MM3A 硬件 8 段约束（索引 `0..7` 唯一递增、`preGainDb <= 0` dB）的原子写入载荷。
   * 当工作台超过 8 段时优先保留已启用且非 `Off` 的前 8 段，并在 `truncatedCount` 返回超出段数。
   */
  buildHardwarePayload(): HardwarePeqPayload {
    const limit = this.hardwareBandLimit;
    const safePreGain = Math.round(clampPreGainDb(this.preGainDb) * 100) / 100;

    if (this.bands.length <= limit) {
      const defaults = createFlatPeqBands();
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
          const fallback = defaults[i];
          hwBands.push({
            index: i,
            freq_hz: fallback.freq_hz,
            q: fallback.q,
            gain_db: 0,
            filter_type: 'Off',
          });
        }
      }
      return { bands: hwBands, preGainDb: safePreGain, truncatedCount: 0 };
    }

    const enabledActive = this.bands.filter((b) => b.enabled && b.filter_type !== 'Off');
    const disabledOrOff = this.bands.filter((b) => !b.enabled || b.filter_type === 'Off');
    const selected = [...enabledActive, ...disabledOrOff].slice(0, limit);
    const truncatedCount = Math.max(0, enabledActive.length - limit);

    const hwBands: PeqBand[] = selected.map((src, index) => ({
      index,
      freq_hz: clampFreqHz(src.freq_hz),
      q: clampQ(src.q),
      gain_db: clampGainDb(src.gain_db),
      filter_type: src.enabled ? src.filter_type : 'Off',
    }));

    return {
      bands: hwBands,
      preGainDb: safePreGain,
      truncatedCount,
    };
  }

  async writeToDevice(persist = true): Promise<boolean> {
    if (!this.applyToDevice) return false;
    const payload = this.buildHardwarePayload();
    const ok = await this.applyToDevice(payload.bands, payload.preGainDb, persist);
    if (ok) {
      this.clearAbOverlayOnEdit();
      this.baselineBands = cloneWorkspaceBands(this.bands);
      this.baselinePreGainDb = payload.preGainDb;
      this.previewSourceLabel = null;
    }
    return ok;
  }
}
