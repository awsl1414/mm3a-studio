import { clampPreGainDb, MM3A_BAND_COUNT_PRESETS, PEQ_LIMITS } from '../constants';
import { enUS } from '../i18n/locales/en-US';
import { zhCN } from '../i18n/locales/zh-CN';
import { recommendedPreGainDb } from '../peq-math';
import type { WorkbenchBandPatch } from '../stores/eq-workbench.svelte';
import { isQuickPeqMatchingHardware, type QuickPeqProfile } from '../stores/quick-peq.svelte';
import type {
  ActionNotice,
  CommunityPresetRemoteDto,
  EqPreset,
  PeqBand,
  StudioLocale,
  WorkspacePeqBand,
} from '../types';
import { parseStrictPeqFrequency } from '../validation';

export const GAIN_ZERO_DETENT_DB = 0.2;
export const LOG_SLIDER_RESOLUTION = 1_000;

export const MOBILE_PEQ_BAND_TEMPLATES = [3, 5, 8, 10, 12, 16, 18] as const;
export type MobilePeqBandTemplateCount = (typeof MOBILE_PEQ_BAND_TEMPLATES)[number];

export type MobilePeqTopMode = 'workbench' | 'community';
export type MobilePeqToolTab = 'presets' | 'ai' | 'stashes' | 'targets';

export const MOBILE_PEQ_TOP_MODE_ITEMS: ReadonlyArray<{ id: MobilePeqTopMode }> = [
  { id: 'workbench' },
  { id: 'community' },
];

export const MOBILE_PEQ_TOOL_TAB_ITEMS: ReadonlyArray<{ id: MobilePeqToolTab }> = [
  { id: 'presets' },
  { id: 'ai' },
  { id: 'stashes' },
  { id: 'targets' },
];

export function scrollBandPillIntoView(pill: HTMLElement | null | undefined): void {
  if (!pill || typeof pill.scrollIntoView !== 'function') return;
  const isMinimalMotion =
    typeof document !== 'undefined' && document.documentElement.dataset.motionStyle === 'minimal';
  try {
    pill.scrollIntoView({
      inline: 'center',
      block: 'nearest',
      behavior: isMinimalMotion ? 'auto' : 'smooth',
    });
  } catch {
    // 忽略部分虚拟 DOM 环境的 scrollIntoView 参数差异
  }
}

export function resolveCuratedPresetDisplayName(
  presetId: string,
  items: Record<string, { name: string; summary: string }>,
): string {
  return items[presetId]?.name ?? presetId;
}

export interface MobilePeqActionCallbacks {
  readonly getCanAddMoreBands: () => boolean;
  readonly getCanEdit: () => boolean;
  readonly getWritePersist: () => boolean;
  readonly getTemplateLabel: (count: MobilePeqBandTemplateCount) => string;
  readonly getDefaultStashName: (nextIndex: number) => string;
  readonly onSelectBand?: (index: number) => void;
  readonly onUpdateBand?: (
    index: number,
    patch: WorkbenchBandPatch,
    recordHistory?: boolean,
  ) => void;
  readonly onToggleBandEnabled?: (index: number) => void;
  readonly onResetBand?: (index: number) => void;
  readonly onRemoveBand?: (index: number) => void;
  readonly onAddBand?: () => void;
  readonly onApplyBandCountTemplate?: (
    count: MobilePeqBandTemplateCount,
    nextBands: WorkspacePeqBand[],
  ) => void;
  readonly onPreGainChange?: (db: number, recordHistory?: boolean) => void;
  readonly onToggleAb?: () => void;
  readonly onWriteToDevice?: (persist: boolean) => Promise<boolean> | boolean | undefined;
  readonly closeTemplateSheet: () => void;
  readonly closeToolsSheet: () => void;
  readonly switchToWorkbenchMode: () => void;
  readonly setWriting: (writing: boolean) => void;
  readonly getWriting: () => boolean;
}

export interface MobilePeqStoreBridge {
  readonly selectBand: (index: number) => void;
  readonly updateBand: (index: number, patch: WorkbenchBandPatch, recordHistory?: boolean) => void;
  readonly toggleBandEnabled: (index: number) => void;
  readonly resetBand: (index: number) => void;
  readonly removeBand: (index: number) => void;
  readonly addBand: () => void;
  readonly loadExternalPreset: (
    bands: readonly PeqBand[],
    preGainDb: number,
    sourceLabel?: string | null,
    meta?: {
      title?: string;
      author?: string | null;
      summary?: string | null;
      presetId?: string | null;
    },
  ) => void;
  readonly setPreGain: (db: number, recordHistory?: boolean) => void;
  readonly getStashCount: () => number;
  readonly toggleAbCompare: () => void;
  readonly toggleDeviceVsDraftCompare: () => void;
  readonly writeToDevice: (persist: boolean) => Promise<unknown>;
  readonly loadCuratedPreset: (presetId: string) => void;
  readonly saveCurrentToStash: (name: string) => void;
  readonly syncFromDevice: (bands: PeqBand[], preGainDb: number, force: boolean) => void;
  readonly getCanSwitchEqPreset: () => boolean;
  readonly setEqPreset: (presetId: EqPreset) => Promise<unknown>;
  readonly getDevicePeqSnapshot: () => { bands: PeqBand[]; preGainDb: number };
  readonly applyRemoteCommunityPreset: (preset: CommunityPresetRemoteDto) => Promise<boolean>;
}

/** 统一移动端调音台受控回调与默认 Store 回退动作，消除组件内重复路由逻辑。 */
export function createMobilePeqActions(
  stores: MobilePeqStoreBridge,
  callbacks: MobilePeqActionCallbacks,
) {
  return {
    selectBand: (index: number) =>
      callbacks.onSelectBand ? callbacks.onSelectBand(index) : stores.selectBand(index),
    updateBand: (index: number, patch: WorkbenchBandPatch, recordHistory = true) =>
      callbacks.onUpdateBand
        ? callbacks.onUpdateBand(index, patch, recordHistory)
        : stores.updateBand(index, patch, recordHistory),
    toggleBandEnabled: (index: number) =>
      callbacks.onToggleBandEnabled
        ? callbacks.onToggleBandEnabled(index)
        : stores.toggleBandEnabled(index),
    resetBand: (index: number) =>
      callbacks.onResetBand ? callbacks.onResetBand(index) : stores.resetBand(index),
    removeBand: (index: number) =>
      callbacks.onRemoveBand ? callbacks.onRemoveBand(index) : stores.removeBand(index),
    addBand: () => {
      if (!callbacks.getCanAddMoreBands()) return;
      if (callbacks.onAddBand) callbacks.onAddBand();
      else stores.addBand();
    },
    applyBandTemplate: (count: MobilePeqBandTemplateCount) => {
      const nextBands = buildBandTemplate(count);
      if (callbacks.onApplyBandCountTemplate) {
        callbacks.onApplyBandCountTemplate(count, nextBands);
      } else {
        stores.loadExternalPreset(nextBands, 0, callbacks.getTemplateLabel(count));
      }
      callbacks.closeTemplateSheet();
    },
    updatePreGain: (nextDb: number, recordHistory: boolean) => {
      const safe = Math.round(clampPreGainDb(nextDb) * 10) / 10;
      if (callbacks.onPreGainChange) callbacks.onPreGainChange(safe, recordHistory);
      else stores.setPreGain(safe, recordHistory);
    },
    toggleAb: () => {
      if (callbacks.onToggleAb) return callbacks.onToggleAb();
      if (stores.getStashCount() > 0) stores.toggleAbCompare();
      else stores.toggleDeviceVsDraftCompare();
    },
    writeToDevice: async () => {
      if (callbacks.getWriting() || !callbacks.getCanEdit()) return;
      callbacks.setWriting(true);
      try {
        if (callbacks.onWriteToDevice) await callbacks.onWriteToDevice(callbacks.getWritePersist());
        else await stores.writeToDevice(callbacks.getWritePersist());
      } finally {
        callbacks.setWriting(false);
      }
    },
    loadCuratedPreset: (presetId: string) => {
      stores.loadCuratedPreset(presetId);
      callbacks.closeToolsSheet();
    },
    selectHardwarePreset: async (presetId: EqPreset) => {
      const ok = await selectHardwareEqPresetAndSync(presetId, {
        canSwitchEqPreset: stores.getCanSwitchEqPreset(),
        setEqPreset: stores.setEqPreset,
        getDevicePeqSnapshot: stores.getDevicePeqSnapshot,
        syncWorkbenchFromDevice: stores.syncFromDevice,
      });
      if (ok) callbacks.closeToolsSheet();
    },
    saveStash: (rawName: string) => {
      const name = rawName.trim() || callbacks.getDefaultStashName(stores.getStashCount() + 1);
      stores.saveCurrentToStash(name);
    },
    previewCommunityPreset: (preset: CommunityPresetRemoteDto) => {
      stores.loadExternalPreset(preset.bands, preset.preGainDb, preset.title, {
        title: preset.title,
        author: preset.author,
        summary: preset.summary,
        presetId: preset.id,
      });
      callbacks.switchToWorkbenchMode();
    },
    writeCommunityPreset: async (preset: CommunityPresetRemoteDto) =>
      writeCommunityPresetAndSync(preset, {
        applyRemotePreset: stores.applyRemoteCommunityPreset,
        getDevicePeqSnapshot: stores.getDevicePeqSnapshot,
        syncWorkbenchFromDevice: stores.syncFromDevice,
      }),
    loadAiPreview: (payload: { bands: PeqBand[]; preGainDb: number; summary: string }) => {
      stores.loadExternalPreset(payload.bands, payload.preGainDb, payload.summary);
      callbacks.closeToolsSheet();
    },
  };
}

/** 3/5/8/10/12/16/18 段对数分布中心频点表（25 Hz – 16 kHz）。 */
export const MOBILE_PEQ_TEMPLATE_FREQS_HZ: Readonly<
  Record<MobilePeqBandTemplateCount, readonly number[]>
> = {
  3: [100, 1_000, 8_000],
  5: [62, 250, 1_000, 4_000, 12_000],
  8: [62, 125, 250, 500, 1_000, 2_500, 6_000, 12_000],
  10: [32, 64, 125, 250, 500, 1_000, 2_000, 4_000, 8_000, 16_000],
  12: [32, 55, 95, 160, 280, 480, 820, 1_400, 2_500, 4_500, 8_000, 14_000],
  16: [32, 62, 90, 125, 180, 250, 360, 500, 750, 1_000, 1_600, 2_500, 4_000, 6_000, 10_000, 16_000],
  18: [
    25, 32, 45, 62, 90, 125, 180, 250, 360, 500, 750, 1_000, 1_600, 2_500, 4_000, 6_000, 10_000,
    16_000,
  ],
} as const;

export function buildBandTemplate(count: MobilePeqBandTemplateCount): WorkspacePeqBand[] {
  const freqs = MOBILE_PEQ_TEMPLATE_FREQS_HZ[count];
  return freqs.map((freq_hz, index) => ({
    id: `mobile-tpl-${count}-${index}`,
    index,
    freq_hz,
    q: 1.0,
    gain_db: 0.0,
    filter_type: 'Peaking',
    enabled: true,
  }));
}

/** 增益滑块零点磁吸与物理区间钳位（[-18.0, +12.0] dB，±0.2 dB 内吸附至 0.0 dB）。 */
export function snapGainWithZeroDetent(
  rawDb: number,
  detentDb: number = GAIN_ZERO_DETENT_DB,
): number {
  if (!Number.isFinite(rawDb)) return 0;
  const clamped = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, rawDb));
  if (Math.abs(clamped) <= detentDb) {
    return 0;
  }
  return Math.round(clamped * 10) / 10;
}

/** 真对数 Log10 频率正向映射：20..20,000 Hz -> [0, 1]。 */
export function freqToLogSliderRatio(
  freqHz: number,
  minHz: number = PEQ_LIMITS.FREQ_MIN,
  maxHz: number = PEQ_LIMITS.FREQ_MAX,
): number {
  if (!Number.isFinite(freqHz) || minHz <= 0 || maxHz <= minHz) return 0;
  const clamped = Math.max(minHz, Math.min(maxHz, freqHz));
  const logMin = Math.log10(minHz);
  const logMax = Math.log10(maxHz);
  return Math.max(0, Math.min(1, (Math.log10(clamped) - logMin) / (logMax - logMin)));
}

/** 真对数 Log10 频率逆向映射：[0, 1] -> 20..20,000 Hz（四舍五入至整 Hz）。 */
export function logSliderRatioToFreq(
  ratio: number,
  minHz: number = PEQ_LIMITS.FREQ_MIN,
  maxHz: number = PEQ_LIMITS.FREQ_MAX,
): number {
  if (!Number.isFinite(ratio) || minHz <= 0 || maxHz <= minHz) return minHz;
  const clampedRatio = Math.max(0, Math.min(1, ratio));
  const raw = minHz * (maxHz / minHz) ** clampedRatio;
  return Math.round(Math.max(minHz, Math.min(maxHz, raw)));
}

/** 真对数 Log10 Q 值正向映射：0.10..10.00 -> [0, 1]（Q = 1.0 精确位于中点 0.5）。 */
export function qToLogSliderRatio(
  q: number,
  minQ: number = PEQ_LIMITS.Q_MIN,
  maxQ: number = PEQ_LIMITS.Q_MAX,
): number {
  if (!Number.isFinite(q) || minQ <= 0 || maxQ <= minQ) return 0.5;
  const clamped = Math.max(minQ, Math.min(maxQ, q));
  const logMin = Math.log10(minQ);
  const logMax = Math.log10(maxQ);
  return Math.max(0, Math.min(1, (Math.log10(clamped) - logMin) / (logMax - logMin)));
}

/** 真对数 Log10 Q 值逆向映射：[0, 1] -> 0.10..10.00（保留两位小数）。 */
export function logSliderRatioToQ(
  ratio: number,
  minQ: number = PEQ_LIMITS.Q_MIN,
  maxQ: number = PEQ_LIMITS.Q_MAX,
): number {
  if (!Number.isFinite(ratio) || minQ <= 0 || maxQ <= minQ) return 1.0;
  const clampedRatio = Math.max(0, Math.min(1, ratio));
  const raw = minQ * (maxQ / minQ) ** clampedRatio;
  const clamped = Math.max(minQ, Math.min(maxQ, raw));
  return Math.round(clamped * 100) / 100;
}

export function stepGainLinear(currentDb: number, delta = 0.1): number {
  const safe = Number.isFinite(currentDb) ? currentDb : 0;
  const next = Math.max(PEQ_LIMITS.GAIN_MIN, Math.min(PEQ_LIMITS.GAIN_MAX, safe + delta));
  return Math.round(next * 10) / 10;
}

export function stepFrequencyLogRelative(currentHz: number, dir: -1 | 1, ratio = 0.02): number {
  const safe = Number.isFinite(currentHz) ? currentHz : PEQ_LIMITS.FREQ_MIN;
  const delta = Math.max(1, Math.round(safe * ratio));
  return Math.max(
    PEQ_LIMITS.FREQ_MIN,
    Math.min(PEQ_LIMITS.FREQ_MAX, Math.round(safe + dir * delta)),
  );
}

export function stepQLinear(currentQ: number, delta = 0.05): number {
  const safe = Number.isFinite(currentQ) ? currentQ : 1.0;
  const next = Math.max(PEQ_LIMITS.Q_MIN, Math.min(PEQ_LIMITS.Q_MAX, safe + delta));
  return Math.round(next * 100) / 100;
}

export function formatMobileFreq(freqHz: number): string {
  if (!Number.isFinite(freqHz)) return '1 kHz';
  if (freqHz >= 1_000) {
    const khz = (freqHz / 1_000).toFixed(freqHz >= 10_000 ? 1 : 2).replace(/\.?0+$/, '');
    return `${khz} kHz`;
  }
  return `${Math.round(freqHz)} Hz`;
}

export function formatGainDisplay(gainDb: number): string {
  const safe = Math.abs(gainDb) < 0.05 ? 0 : gainDb;
  const sign = safe > 0 ? '+' : '';
  return `${sign}${safe.toFixed(1)} dB`;
}

export function formatCompactPillGain(gainDb: number): string {
  const safe = Math.abs(gainDb) < 0.05 ? 0 : gainDb;
  const sign = safe > 0 ? '+' : '';
  return `${sign}${safe.toFixed(1)}`;
}

export type EditableBandField = 'gain' | 'freq' | 'q';

export function formatBandFieldDraft(band: WorkspacePeqBand, field: EditableBandField): string {
  if (field === 'gain') return band.gain_db.toFixed(1);
  if (field === 'freq') return String(Math.round(band.freq_hz));
  return band.q.toFixed(2);
}

export function parseDirectBandEdit(
  field: EditableBandField,
  raw: string,
): WorkbenchBandPatch | null {
  const trimmed = raw.trim();
  if (field === 'gain') {
    const parsed = Number(trimmed);
    if (!Number.isFinite(parsed)) return null;
    const clamped = Math.max(
      PEQ_LIMITS.GAIN_MIN,
      Math.min(PEQ_LIMITS.GAIN_MAX, Math.round(parsed * 10) / 10),
    );
    return { gain_db: clamped };
  }
  if (field === 'freq') {
    const parsed = parseStrictPeqFrequency(trimmed);
    if (!parsed.ok) return null;
    return { freq_hz: parsed.value };
  }
  const parsedQ = Number(trimmed);
  if (!Number.isFinite(parsedQ)) return null;
  const clampedQ = Math.max(
    PEQ_LIMITS.Q_MIN,
    Math.min(PEQ_LIMITS.Q_MAX, Math.round(parsedQ * 100) / 100),
  );
  return { q: clampedQ };
}

export function clampWorkbenchPreGainStep(currentDb: number, delta: number): number {
  return Math.max(
    PEQ_LIMITS.PRE_GAIN_MIN,
    Math.min(PEQ_LIMITS.PRE_GAIN_MAX, Math.round((currentDb + delta) * 10) / 10),
  );
}

export function clampNormalizeDbInput(raw: number): number | null {
  if (!Number.isFinite(raw)) return null;
  return Math.max(30, Math.min(110, Math.round(raw)));
}

export function clampNormalizeHzInput(raw: number): number | null {
  if (!Number.isFinite(raw)) return null;
  return Math.max(PEQ_LIMITS.FREQ_MIN, Math.min(PEQ_LIMITS.FREQ_MAX, Math.round(raw)));
}

export interface HoldRepeater {
  start: (action: () => void, isDisabled: boolean) => void;
  stop: () => void;
  handleClick: (action: () => void, isDisabled: boolean) => void;
}

export function createHoldRepeater(delayMs = 380, intervalMs = 85): HoldRepeater {
  let delayTimer: ReturnType<typeof setTimeout> | null = null;
  let intervalTimer: ReturnType<typeof setInterval> | null = null;
  let triggeredRepeat = false;

  const stop = (): void => {
    if (delayTimer !== null) {
      clearTimeout(delayTimer);
      delayTimer = null;
    }
    if (intervalTimer !== null) {
      clearInterval(intervalTimer);
      intervalTimer = null;
    }
  };

  const start = (action: () => void, isDisabled: boolean): void => {
    stop();
    triggeredRepeat = false;
    if (isDisabled) return;
    delayTimer = setTimeout(() => {
      triggeredRepeat = true;
      action();
      intervalTimer = setInterval(action, intervalMs);
    }, delayMs);
  };

  const handleClick = (action: () => void, isDisabled: boolean): void => {
    if (isDisabled) return;
    if (triggeredRepeat) {
      triggeredRepeat = false;
      return;
    }
    action();
  };

  return { start, stop, handleClick };
}

export interface CommunityPresetWriteDeps {
  applyRemotePreset: (preset: CommunityPresetRemoteDto) => Promise<boolean>;
  getDevicePeqSnapshot: () => { bands: PeqBand[]; preGainDb: number };
  syncWorkbenchFromDevice: (bands: PeqBand[], preGainDb: number, force: boolean) => void;
}

/** 桌面与移动端共用的社区预设下发编排：经 `communityStore` 写入设备后同步工作台基线。 */
export async function writeCommunityPresetAndSync(
  preset: CommunityPresetRemoteDto,
  deps: CommunityPresetWriteDeps,
): Promise<boolean> {
  const ok = await deps.applyRemotePreset(preset);
  if (ok) {
    const snap = deps.getDevicePeqSnapshot();
    deps.syncWorkbenchFromDevice(snap.bands, snap.preGainDb, true);
  }
  return ok;
}

export interface HardwareEqPresetDeps {
  canSwitchEqPreset: boolean;
  setEqPreset: (presetId: EqPreset) => Promise<unknown>;
  getDevicePeqSnapshot: () => { bands: PeqBand[]; preGainDb: number };
  syncWorkbenchFromDevice: (bands: PeqBand[], preGainDb: number, force: boolean) => void;
}

export async function selectHardwareEqPresetAndSync(
  presetId: EqPreset,
  deps: HardwareEqPresetDeps,
): Promise<boolean> {
  if (!deps.canSwitchEqPreset) return false;
  await deps.setEqPreset(presetId);
  const snap = deps.getDevicePeqSnapshot();
  deps.syncWorkbenchFromDevice(snap.bands, snap.preGainDb, true);
  return true;
}

export interface QuickPeqApplyDeps {
  canWritePeqHardware: boolean;
  sampleRateHz: number;
  persistMode: 'temporary' | 'persistent';
  applyPeqBands: (bands: PeqBand[], preGainDb: number, persist: boolean) => Promise<boolean>;
  setActiveQuickPeqId: (id: string) => void;
  notify: (notice: ActionNotice) => void;
  openInWorkbench: (profile: QuickPeqProfile) => void;
}

/** 控制台快捷 PEQ 应用编排：硬件可写时自动叠加防削波余量并下发，否则转入调音台预览。 */
export async function applyQuickPeqProfileToDevice(
  profile: QuickPeqProfile,
  deps: QuickPeqApplyDeps,
): Promise<boolean> {
  if (!deps.canWritePeqHardware) {
    deps.openInWorkbench(profile);
    return false;
  }
  const safePreGain = clampPreGainDb(
    Math.min(profile.preGainDb, recommendedPreGainDb(profile.bands, deps.sampleRateHz)),
  );
  const persist = deps.persistMode === 'persistent';
  const ok = await deps.applyPeqBands(profile.bands, safePreGain, persist);
  if (ok) {
    deps.setActiveQuickPeqId(profile.id);
    deps.notify({ kind: 'eq_preset_applied', preset: 'CustomPeq' });
  }
  return ok;
}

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
  if (state.activeProfileId === profile.id) {
    return true;
  }
  return isQuickPeqMatchingHardware(profile, state.hardwareBands, state.hardwarePreGainDb);
}

export function buildBandCountPresetOptions(
  currentBandCount: number,
  hardwareBandLimit: number,
  copy: {
    lockedTooltip: (count: number) => string;
    items: Record<string, string>;
  },
) {
  return MM3A_BAND_COUNT_PRESETS.map((preset) => {
    const locked = preset.count > hardwareBandLimit;
    return {
      preset,
      locked,
      active: currentBandCount === preset.count,
      tooltip: locked ? copy.lockedTooltip(preset.count) : copy.items[String(preset.count)],
    };
  });
}

export function isEditableKeyboardTarget(target: EventTarget | null): boolean {
  if (typeof HTMLElement === 'undefined' || !(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  if (target.isContentEditable) return true;
  return Boolean(target.closest('[contenteditable="true"], [role="textbox"]'));
}

export interface WorkbenchKeydownHandlers {
  globalBypass: boolean;
  deviceCompareMode: boolean;
  toggleGlobalBypass: () => void;
  toggleDeviceVsDraftCompare: () => void;
  undo: () => void;
  redo: () => void;
}

export function dispatchWorkbenchKeydown(
  event: KeyboardEvent,
  handlers: WorkbenchKeydownHandlers,
): boolean {
  if (event.key === 'Escape') {
    if (handlers.globalBypass) {
      event.preventDefault();
      handlers.toggleGlobalBypass();
      return true;
    }
    if (handlers.deviceCompareMode) {
      event.preventDefault();
      handlers.toggleDeviceVsDraftCompare();
      return true;
    }
    return false;
  }

  if ((event.metaKey || event.ctrlKey) && !event.altKey) {
    const key = event.key.toLowerCase();
    if (key === 'z') {
      event.preventDefault();
      if (event.shiftKey) {
        handlers.redo();
      } else {
        handlers.undo();
      }
      return true;
    }
    if (key === 'y' && event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      handlers.redo();
      return true;
    }
  }
  return false;
}

export function getMobileBandInspectorCopy(locale: StudioLocale) {
  return (locale === 'en-US' ? enUS : zhCN).eq.mobile.inspector;
}

export function getMobilePeqWorkbenchCopy(locale: StudioLocale) {
  return (locale === 'en-US' ? enUS : zhCN).eq.mobile.workbench;
}
