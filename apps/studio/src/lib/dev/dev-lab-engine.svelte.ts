import type { MascotPose } from '../../components/mascot/mascot-art-palettes';
import type { BurstVariant } from '../ambient-effects-engine';
import { BOOT_HINT_STORAGE_KEY } from '../boot-hint';
import { capabilitiesForTrack, createFlatPeqBands, FOT_CONSTANTS, PEQ_LIMITS } from '../constants';
import {
  ALL_FESTIVAL_IDS,
  LUNAR_FESTIVAL_TABLE,
  resolveFestivalId,
  resolveTemporalGreetingId,
} from '../easter-eggs';
import {
  MASCOT_DEPARTURE_REASONS,
  MASCOT_RETURN_REASONS,
  type MascotDepartureReason,
  type MascotReturnReason,
} from '../mascot-pet-machine';
import { MockStudioTransport } from '../mock-transport';
import type { AiStore } from '../stores/ai.svelte';
import type { AmbientStore } from '../stores/ambient.svelte';
import type { DeviceStore } from '../stores/device.svelte';
import type { LogsStore } from '../stores/logs.svelte';
import type { MascotStore } from '../stores/mascot.svelte';
import type { OtaStore } from '../stores/ota.svelte';
import type { ThemeStore } from '../stores/theme.svelte';
import type { ToastStore } from '../stores/toast.svelte';
import type {
  AiPeqSuggestionDto,
  AiRemoteProviderKind,
  AmbientEffectIntensity,
  AmbientVisualEffect,
  CommandError,
  FestivalId,
  FirmwareTrack,
  MaintenanceReportDto,
  MascotExpression,
  NotificationCategory,
  NotificationDispatchResultDto,
  OtaPreflightDto,
  OtaStatusDto,
  OtaTargetProfile,
  PeqBand,
  PlatformCapabilities,
  SecretKeywordId,
  StudioSnapshotDto,
  StudioThemeId,
  ThemeBaseScheme,
  ToastTone,
} from '../types';
import { isSensitiveKey, REDACTED_PLACEHOLDER, type RedactOptions } from './redact';
import { COMMUNITY_SCENARIO_ERROR, HID_COLLISION_SCENARIO_ERROR } from './scenarios';
import { TracingStudioTransport } from './tracing-transport';

// ============================================================================
// 类型定义与常量表
// ============================================================================

export type DevTransportModeOverride = 'usb' | 'ble' | 'dual' | 'disconnected';

export type DevPlatformPresetId =
  'macos' | 'windows' | 'linux' | 'ios-mobile' | 'android-mobile' | 'tablet';

export type DevOtaDryRunPhase =
  | 'idle'
  | 'preflight_failed'
  | 'handshaking'
  | 'streaming_50'
  | 'streaming_99'
  | 'final_ack_90_8b_ff'
  | 'post_commit_hold'
  | 'rollback_failed'
  | 'completed';

export type DevVuWaveformMode = 'manual' | 'sine' | 'pulse' | 'pink' | 'off';

export type DevTimeOfDayPresetId = 'late-night' | 'early-morning' | 'afternoon';

export type DevClockPresetId = FestivalId | DevTimeOfDayPresetId;

export type DevSecretReplayId = 'konami' | SecretKeywordId;

export type DevHardwareFaultId = 'flash_protection' | 'hid_collision' | 'wake_reconnect' | 'clear';

export type DevAiSimulationOutcome =
  'success' | 'rate_limit_429' | 'timeout' | 'unauthorized_401' | 'offline_fallback';

export type DevCommunityBoundaryState =
  'ok' | 'api_error' | 'empty' | 'rate_limited' | 'auth_expired';

export type DevStorageActionMode = 'refresh' | 'run_gc' | 'aggressive_gc' | 'reset_prompts';

export type DevLabActionName =
  | 'festival_drop'
  | 'fireworks'
  | 'mascot_departure'
  | 'mascot_return'
  | 'mascot_expression'
  | 'mascot_window_toggle'
  | 'secret_keyword'
  | 'vdsf_overdrive'
  | 'system_notification'
  | 'toast_stress'
  | 'hardware_fault'
  | 'ota_dry_run'
  | 'ai_simulate'
  | 'community_boundary'
  | 'storage_maintenance';

export interface DevClockPresetMeta {
  id: DevClockPresetId;
  labelZh: string;
  labelEn: string;
  kind: 'festival' | 'time-of-day';
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
}

export interface DevPlatformPresetMeta {
  id: DevPlatformPresetId;
  label: string;
  subtitle: string;
  capabilities: PlatformCapabilities;
}

export interface DevLabScenarioInput {
  track?: FirmwareTrack;
  transportMode?: DevTransportModeOverride;
  online?: boolean;
  platformOverride?: DevPlatformPresetId | Partial<PlatformCapabilities> | null;
  festivalId?: FestivalId | null;
  ambientEffect?: AmbientVisualEffect;
  ambientIntensity?: AmbientEffectIntensity;
  virtualVuLevel?: number | null;
  otaDryRunPhase?: DevOtaDryRunPhase;
  reducedMotionOverride?: boolean | null;
  themeOverride?: StudioThemeId | null;
  systemSchemeOverride?: ThemeBaseScheme | null;
  peqBandCount?: 8 | 18;
  clockPresetId?: DevClockPresetId | null;
}

export interface DevLabStateSummary {
  track: FirmwareTrack;
  transportMode: DevTransportModeOverride;
  online: boolean;
  peqBandCount: number;
  platformOs: string;
  platformIsMobile: boolean;
  platformPreset: DevPlatformPresetId | null;
  festivalId: FestivalId | null;
  ambientEffect: AmbientVisualEffect;
  ambientIntensity: AmbientEffectIntensity;
  virtualVuLevel: number | null;
  vuWaveformMode: DevVuWaveformMode;
  otaDryRunPhase: DevOtaDryRunPhase;
  otaDryRunBlocksSent: number;
  reducedMotionOverride: boolean | null;
  themeOverride: StudioThemeId | null;
  systemSchemeOverride: ThemeBaseScheme | null;
  effectiveNowIso: string;
  clockOverridden: boolean;
  mascotExpressionOverride: MascotExpression | null;
  mascotPoseOverride: MascotPose | null;
  safeAreaGridEnabled: boolean;
}

export interface DevLabDiffEntry {
  field: string;
  before: unknown;
  after: unknown;
}

export interface DevLabScenarioApplyResult {
  ok: boolean;
  appliedAt: string;
  before: DevLabStateSummary;
  after: DevLabStateSummary;
  diff: DevLabDiffEntry[];
  changedFields: string[];
}

export interface DevLabActionResult {
  ok: boolean;
  action: DevLabActionName;
  timestamp: string;
  summary: string;
  data?: Record<string, unknown>;
  error?: string;
}

export interface DevLabEventRecord {
  seq: number;
  timestamp: string;
  kind: 'scenario' | 'action' | 'clock' | 'invariant' | 'reset';
  name: string;
  summary: string;
  payload?: unknown;
}

export type InvariantStatus = 'PASS' | 'FAIL';

export interface RuntimeInvariantCheck {
  id:
    | 'console_and_rejection_errors'
    | 'horizontal_overflow'
    | 'local_storage_audit'
    | 'secret_leak_audit'
    | 'layout_geometry_summary';
  status: InvariantStatus;
  message: string;
  details: Record<string, unknown>;
}

export interface LayoutBoxSummary {
  width: number;
  height: number;
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export interface RuntimeInvariantsReport {
  ok: boolean;
  status: InvariantStatus;
  checkedAt: string;
  passCount: number;
  failCount: number;
  checks: RuntimeInvariantCheck[];
  geometry: {
    viewportWidth: number;
    viewportHeight: number;
    scrollWidth: number;
    headerRect: LayoutBoxSummary | null;
    mainRect: LayoutBoxSummary | null;
  };
}

export interface RuntimeInvariantsOptions {
  /** 可选自定义存储键提供器（便于单测与无浏览器环境审计）。 */
  storageKeysProvider?: () => readonly string[];
  /** 可选自定义未捕获错误数覆盖（便于单测验证 FAIL 路径）。 */
  errorCountOverride?: number;
  /** 可选额外待审计快照/日志对象（检测是否误含明文密钥模式）。 */
  extraPayloads?: readonly unknown[];
  /** 可选显式文档根元素（默认为 `document`）。 */
  doc?: Document | null;
  /** 可选显式视口尺寸（用于单测模拟水平溢出场景）。 */
  viewportOverride?: { innerWidth: number; innerHeight: number; scrollWidth?: number };
}

export interface DevLabStoreBindings {
  deviceStore?: DeviceStore;
  otaStore?: OtaStore;
  themeStore?: ThemeStore;
  ambientStore?: AmbientStore;
  mascotStore?: MascotStore;
  aiStore?: AiStore;
  toastStore?: ToastStore;
  logsStore?: LogsStore;
}

// ============================================================================
// 强脱敏引擎（键名 + 明文密钥前缀双重递归清洗）
// ============================================================================

const DEFAULT_REDACT_DEPTH = 8;
const DEFAULT_REDACT_STRING_LEN = 512;
const DEFAULT_REDACT_ARRAY_LEN = 60;
const DEFAULT_REDACT_OBJECT_KEYS = 100;

const EXTRA_SENSITIVE_KEY_PATTERN =
  /(?:api[_-]?key|secret|password|passwd|token|authorization|bearer|private[_-]?key|credential|cookie)/i;

interface SecretPatternSpec {
  id: string;
  regex: RegExp;
}

const SECRET_STRING_PATTERNS: readonly SecretPatternSpec[] = [
  { id: 'bearer-header', regex: /\bBearer\s+(?!\[REDACTED\])[A-Za-z0-9._~+/=-]{6,}/gi },
  { id: 'openai-proj-key', regex: /\bsk-proj-[A-Za-z0-9_-]{6,}/g },
  { id: 'anthropic-key', regex: /\bsk-ant-[A-Za-z0-9_-]{6,}/g },
  { id: 'openai-legacy-key', regex: /\bsk-[A-Za-z0-9_-]{10,}/g },
  { id: 'google-api-key', regex: /\bAIzaSy[A-Za-z0-9_-]{8,}/g },
  { id: 'github-pat', regex: /\bgh[po]_[A-Za-z0-9]{12,}/g },
];

export interface SecretLeakHit {
  source: string;
  patternId: string;
}

/** 扫描文本中是否存在明文 API Key / Bearer Token 前缀泄漏，仅返回命中的规则 ID（绝不回显明文）。 */
export function detectPlaintextSecrets(text: string, source: string): SecretLeakHit[] {
  if (!text) return [];
  const hits: SecretLeakHit[] = [];
  for (const spec of SECRET_STRING_PATTERNS) {
    spec.regex.lastIndex = 0;
    if (spec.regex.test(text)) {
      hits.push({ source, patternId: spec.id });
    }
  }
  return hits;
}

function scrubSecretPrefixes(raw: string): string {
  let out = raw;
  for (const spec of SECRET_STRING_PATTERNS) {
    spec.regex.lastIndex = 0;
    out = out.replace(spec.regex, REDACTED_PLACEHOLDER);
  }
  return out;
}

function isLabSensitiveKey(key: string, parentObj?: Record<string, unknown>): boolean {
  if (isSensitiveKey(key, parentObj)) {
    return true;
  }
  return EXTRA_SENSITIVE_KEY_PATTERN.test(key.trim());
}

function truncateSafeString(text: string, maxLen: number): string {
  const scrubbed = scrubSecretPrefixes(text);
  if (scrubbed.length <= maxLen) return scrubbed;
  return `${scrubbed.slice(0, maxLen)}...[truncated ${scrubbed.length} chars]`;
}

function redactPayloadInner(
  value: unknown,
  opts: Required<RedactOptions>,
  depth: number,
  seen: WeakSet<object>,
): unknown {
  if (value === null || value === undefined) return value;
  if (typeof value === 'boolean') return value;
  if (typeof value === 'number') return Number.isFinite(value) ? value : String(value);
  if (typeof value === 'bigint') return value.toString();
  if (typeof value === 'string') return truncateSafeString(value, opts.maxStringLength);
  if (typeof value === 'function') return '[Function]';
  if (typeof value === 'symbol') return value.toString();

  if (value instanceof Date) {
    return Number.isNaN(value.getTime()) ? 'Invalid Date' : value.toISOString();
  }
  if (value instanceof ArrayBuffer) {
    return `[ArrayBuffer ${value.byteLength} bytes]`;
  }
  if (ArrayBuffer.isView(value)) {
    return `[Binary ${value.byteLength} bytes]`;
  }
  if (depth >= opts.maxDepth) return '[MaxDepth]';
  if (typeof value !== 'object') return String(value);
  if (seen.has(value)) return '[Circular]';

  seen.add(value);
  try {
    if (value instanceof Error) {
      return {
        name: value.name,
        message: truncateSafeString(value.message, opts.maxStringLength),
        ...(value.stack ? { stack: truncateSafeString(value.stack, opts.maxStringLength) } : {}),
      };
    }

    if (Array.isArray(value)) {
      const limit = Math.min(value.length, opts.maxArrayLength);
      const out: unknown[] = [];
      for (let i = 0; i < limit; i += 1) {
        out.push(redactPayloadInner(value[i], opts, depth + 1, seen));
      }
      if (value.length > opts.maxArrayLength) {
        out.push(`[+${value.length - opts.maxArrayLength} more items]`);
      }
      return out;
    }

    if (value instanceof Map) {
      const entries = [...value.entries()];
      const limit = Math.min(entries.length, opts.maxArrayLength);
      const out: Array<[unknown, unknown]> = [];
      for (let i = 0; i < limit; i += 1) {
        const [k, v] = entries[i];
        const keyStr = typeof k === 'string' ? k : String(k);
        out.push([
          truncateSafeString(keyStr, opts.maxStringLength),
          isLabSensitiveKey(keyStr)
            ? REDACTED_PLACEHOLDER
            : redactPayloadInner(v, opts, depth + 1, seen),
        ]);
      }
      return out;
    }

    if (value instanceof Set) {
      const items = [...value.values()];
      const limit = Math.min(items.length, opts.maxArrayLength);
      const out: unknown[] = [];
      for (let i = 0; i < limit; i += 1) {
        out.push(redactPayloadInner(items[i], opts, depth + 1, seen));
      }
      if (items.length > opts.maxArrayLength) {
        out.push(`[+${items.length - opts.maxArrayLength} more items]`);
      }
      return out;
    }

    const record = value as Record<string, unknown>;
    const keys = Object.keys(record);
    const limit = Math.min(keys.length, opts.maxObjectKeys);
    const out: Record<string, unknown> = {};
    for (let i = 0; i < limit; i += 1) {
      const key = keys[i];
      if (isLabSensitiveKey(key, record)) {
        out[key] = REDACTED_PLACEHOLDER;
      } else {
        out[key] = redactPayloadInner(record[key], opts, depth + 1, seen);
      }
    }
    if (keys.length > opts.maxObjectKeys) {
      out.__truncatedKeys = keys.length - opts.maxObjectKeys;
    }
    return out;
  } finally {
    seen.delete(value);
  }
}

/**
 * 强脱敏辅助器：递归屏蔽敏感凭据字段名（`apiKey`/`token`/`password`/`authorization` 等）
 * 并替换任意字符串内嵌的 `Bearer `、`sk-*`、`AIzaSy*`、`ghp_*` 为 `[REDACTED]`。
 */
export function redactDebugPayload<T = unknown>(value: T, options?: RedactOptions): unknown {
  const resolved: Required<RedactOptions> = {
    maxDepth: Math.max(1, options?.maxDepth ?? DEFAULT_REDACT_DEPTH),
    maxStringLength: Math.max(16, options?.maxStringLength ?? DEFAULT_REDACT_STRING_LEN),
    maxArrayLength: Math.max(1, options?.maxArrayLength ?? DEFAULT_REDACT_ARRAY_LEN),
    maxObjectKeys: Math.max(1, options?.maxObjectKeys ?? DEFAULT_REDACT_OBJECT_KEYS),
  };
  return redactPayloadInner(value, resolved, 0, new WeakSet<object>());
}

// ============================================================================
// 预设表：15 个节日 + 3 个时段时钟预设 & 6 个跨平台预设
// ============================================================================

const REFERENCE_LUNAR_YEAR = 2026;
const REF_LUNAR = LUNAR_FESTIVAL_TABLE[REFERENCE_LUNAR_YEAR];

function addDaysToGregorian(
  year: number,
  month: number,
  day: number,
  deltaDays: number,
): [number, number, number] {
  const d = new Date(Date.UTC(year, month - 1, day + deltaDays));
  return [d.getUTCFullYear(), d.getUTCMonth() + 1, d.getUTCDate()];
}

const [LANTERN_YEAR, LANTERN_MONTH, LANTERN_DAY] = addDaysToGregorian(
  REFERENCE_LUNAR_YEAR,
  REF_LUNAR.springFestivalStart[0],
  REF_LUNAR.springFestivalStart[1],
  14,
);

export const DEV_FESTIVAL_CLOCK_PRESETS: readonly DevClockPresetMeta[] = [
  {
    id: 'new-year',
    labelZh: '元旦',
    labelEn: 'New Year',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 1,
    day: 1,
    hour: 10,
    minute: 0,
  },
  {
    id: 'spring-festival',
    labelZh: '春节',
    labelEn: 'Spring Festival',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: REF_LUNAR.springFestivalStart[0],
    day: REF_LUNAR.springFestivalStart[1],
    hour: 20,
    minute: 0,
  },
  {
    id: 'lantern-festival',
    labelZh: '元宵',
    labelEn: 'Lantern Festival',
    kind: 'festival',
    year: LANTERN_YEAR,
    month: LANTERN_MONTH,
    day: LANTERN_DAY,
    hour: 20,
    minute: 0,
  },
  {
    id: 'valentines',
    labelZh: '情人节',
    labelEn: 'Valentine',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 2,
    day: 14,
    hour: 19,
    minute: 30,
  },
  {
    id: 'april-fools',
    labelZh: '愚人节',
    labelEn: 'April Fools',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 4,
    day: 1,
    hour: 12,
    minute: 0,
  },
  {
    id: 'labor-day',
    labelZh: '劳动节',
    labelEn: 'Labor Day',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 5,
    day: 1,
    hour: 11,
    minute: 0,
  },
  {
    id: '520-day',
    labelZh: '520',
    labelEn: '520 Day',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 5,
    day: 20,
    hour: 13,
    minute: 14,
  },
  {
    id: 'childrens-day',
    labelZh: '儿童节',
    labelEn: "Children's Day",
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 6,
    day: 1,
    hour: 10,
    minute: 0,
  },
  {
    id: 'dragon-boat',
    labelZh: '端午',
    labelEn: 'Dragon Boat',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: REF_LUNAR.dragonBoatDay[0],
    day: REF_LUNAR.dragonBoatDay[1],
    hour: 10,
    minute: 0,
  },
  {
    id: 'qixi',
    labelZh: '七夕',
    labelEn: 'Qixi',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: REF_LUNAR.qixiDay[0],
    day: REF_LUNAR.qixiDay[1],
    hour: 20,
    minute: 0,
  },
  {
    id: 'mid-autumn',
    labelZh: '中秋',
    labelEn: 'Mid-Autumn',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: REF_LUNAR.midAutumnDay[0],
    day: REF_LUNAR.midAutumnDay[1],
    hour: 20,
    minute: 30,
  },
  {
    id: 'national-day',
    labelZh: '国庆',
    labelEn: 'National Day',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 10,
    day: 1,
    hour: 10,
    minute: 0,
  },
  {
    id: '1024-day',
    labelZh: '1024',
    labelEn: '1024 Day',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 10,
    day: 24,
    hour: 10,
    minute: 24,
  },
  {
    id: 'halloween',
    labelZh: '万圣节',
    labelEn: 'Halloween',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 10,
    day: 31,
    hour: 21,
    minute: 0,
  },
  {
    id: 'christmas',
    labelZh: '圣诞节',
    labelEn: 'Christmas',
    kind: 'festival',
    year: REFERENCE_LUNAR_YEAR,
    month: 12,
    day: 25,
    hour: 20,
    minute: 0,
  },
];

export const DEV_TIME_OF_DAY_PRESETS: readonly DevClockPresetMeta[] = [
  {
    id: 'late-night',
    labelZh: '深夜 01:30',
    labelEn: 'Late Night 01:30',
    kind: 'time-of-day',
    year: REFERENCE_LUNAR_YEAR,
    month: 7,
    day: 15,
    hour: 1,
    minute: 30,
  },
  {
    id: 'early-morning',
    labelZh: '清晨 07:30',
    labelEn: 'Morning 07:30',
    kind: 'time-of-day',
    year: REFERENCE_LUNAR_YEAR,
    month: 7,
    day: 15,
    hour: 7,
    minute: 30,
  },
  {
    id: 'afternoon',
    labelZh: '午后 14:00',
    labelEn: 'Afternoon 14:00',
    kind: 'time-of-day',
    year: REFERENCE_LUNAR_YEAR,
    month: 7,
    day: 15,
    hour: 14,
    minute: 0,
  },
];

export const DEV_ALL_CLOCK_PRESETS: readonly DevClockPresetMeta[] = [
  ...DEV_FESTIVAL_CLOCK_PRESETS,
  ...DEV_TIME_OF_DAY_PRESETS,
];

const CLOCK_PRESET_MAP = new Map<DevClockPresetId, DevClockPresetMeta>(
  DEV_ALL_CLOCK_PRESETS.map((p) => [p.id, p]),
);

export const DEV_PLATFORM_PRESETS: readonly DevPlatformPresetMeta[] = [
  {
    id: 'macos',
    label: 'macOS',
    subtitle: '桌面 · USB + BLE · 托盘/快捷键',
    capabilities: {
      os: 'macos',
      formFactor: 'desktop',
      isMobile: false,
      supportsUsbHid: true,
      supportsBle: true,
      supportsTray: true,
      supportsDesktopMascot: true,
      supportsGlobalShortcuts: true,
      supportsDaemonCli: true,
      supportsNativeGlass: true,
      supportsAmbientParticles: true,
      supportsDebugWorkbench: true,
      supportsOfflineFirmwareBuild: true,
    },
  },
  {
    id: 'windows',
    label: 'Windows',
    subtitle: '桌面 · USB + BLE · 托盘/快捷键',
    capabilities: {
      os: 'windows',
      formFactor: 'desktop',
      isMobile: false,
      supportsUsbHid: true,
      supportsBle: true,
      supportsTray: true,
      supportsDesktopMascot: true,
      supportsGlobalShortcuts: true,
      supportsDaemonCli: true,
      supportsNativeGlass: false,
      supportsAmbientParticles: true,
      supportsDebugWorkbench: true,
      supportsOfflineFirmwareBuild: true,
    },
  },
  {
    id: 'linux',
    label: 'Linux',
    subtitle: '桌面 · udev hidraw + BLE',
    capabilities: {
      os: 'linux',
      formFactor: 'desktop',
      isMobile: false,
      supportsUsbHid: true,
      supportsBle: true,
      supportsTray: true,
      supportsDesktopMascot: true,
      supportsGlobalShortcuts: true,
      supportsDaemonCli: true,
      supportsNativeGlass: false,
      supportsAmbientParticles: true,
      supportsDebugWorkbench: true,
      supportsOfflineFirmwareBuild: true,
    },
  },
  {
    id: 'ios-mobile',
    label: 'iOS Mobile',
    subtitle: '移动端 · 纯 BLE',
    capabilities: {
      os: 'ios',
      formFactor: 'mobile',
      isMobile: true,
      supportsUsbHid: false,
      supportsBle: true,
      supportsTray: false,
      supportsDesktopMascot: false,
      supportsGlobalShortcuts: false,
      supportsDaemonCli: false,
      supportsNativeGlass: false,
      supportsAmbientParticles: false,
      supportsDebugWorkbench: false,
      supportsOfflineFirmwareBuild: false,
    },
  },
  {
    id: 'android-mobile',
    label: 'Android Mobile',
    subtitle: '移动端 · BLE + USB OTG',
    capabilities: {
      os: 'android',
      formFactor: 'mobile',
      isMobile: true,
      supportsUsbHid: true,
      supportsBle: true,
      supportsTray: false,
      supportsDesktopMascot: false,
      supportsGlobalShortcuts: false,
      supportsDaemonCli: false,
      supportsNativeGlass: false,
      supportsAmbientParticles: false,
      supportsDebugWorkbench: false,
      supportsOfflineFirmwareBuild: false,
    },
  },
  {
    id: 'tablet',
    label: 'Tablet (iPad)',
    subtitle: '平板双栏 · 纯 BLE',
    capabilities: {
      os: 'ipad',
      formFactor: 'mobile',
      isMobile: true,
      supportsUsbHid: false,
      supportsBle: true,
      supportsTray: false,
      supportsDesktopMascot: false,
      supportsGlobalShortcuts: false,
      supportsDaemonCli: false,
      supportsNativeGlass: false,
      supportsAmbientParticles: false,
      supportsDebugWorkbench: false,
      supportsOfflineFirmwareBuild: false,
    },
  },
];

const PLATFORM_PRESET_MAP = new Map<DevPlatformPresetId, DevPlatformPresetMeta>(
  DEV_PLATFORM_PRESETS.map((p) => [p.id, p]),
);

export const DEV_MASCOT_EXPRESSIONS: readonly MascotExpression[] = [
  'calm',
  'monitoring',
  'tuning',
  'guarding_flash',
  'ota_escort',
  'night_owl',
  'secret_overdrive',
  'listening',
  'muted',
  'happy_tap',
];

export const DEV_MASCOT_POSES: readonly MascotPose[] = [
  'idle',
  'walk',
  'listen_groove',
  'dock_top',
  'dock_side',
  'drag_dangle',
  'happy_tap',
  'mute_shush',
  'guard_focus',
  'sit_sleep',
  'wave_bye',
];

export const DEV_AMBIENT_EFFECTS: readonly AmbientVisualEffect[] = [
  'off',
  'snowfall',
  'sakura-petals',
  'starlight-aurora',
  'soundwave-fireflies',
  'festive-seasonal',
];

export const DEV_NOTIFICATION_CATEGORIES: readonly NotificationCategory[] = [
  'deviceEvents',
  'otaEvents',
  'automationAndPower',
  'careGreetings',
  'trayHints',
  'test',
];

export const DEV_AI_PROTOCOLS: readonly AiRemoteProviderKind[] = [
  'openai_responses',
  'openai_chat_completions',
  'anthropic_messages',
  'google_gemini',
];

// ============================================================================
// 辅助构造器
// ============================================================================

const SYMMETRIC_18_FREQS = [
  25, 35, 50, 71, 100, 140, 200, 280, 400, 560, 800, 1_120, 1_600, 2_240, 3_150, 4_500, 8_000,
  14_000,
] as const;

function buildSymmetric18Bands(): PeqBand[] {
  return SYMMETRIC_18_FREQS.map((freq, index) => ({
    index,
    freq_hz: freq,
    q: index === 0 || index === SYMMETRIC_18_FREQS.length - 1 ? 0.71 : 1.41,
    gain_db: 0,
    filter_type:
      index === 0 ? 'LowShelf' : index === SYMMETRIC_18_FREQS.length - 1 ? 'HighShelf' : 'Peaking',
  }));
}

function buildDryRunOtaStatus(phase: DevOtaDryRunPhase, customBlocksSent?: number): OtaStatusDto {
  const total = FOT_CONSTANTS.BLOCKS;
  const minHold = FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS;
  const clampedCustom =
    customBlocksSent !== undefined && Number.isFinite(customBlocksSent)
      ? Math.max(0, Math.min(total, Math.round(customBlocksSent)))
      : undefined;

  switch (phase) {
    case 'idle':
      return {
        phase: 'idle',
        blocksSent: clampedCustom ?? 0,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: null,
      };
    case 'preflight_failed':
      return {
        phase: 'preflight',
        blocksSent: 0,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: '[DRY-RUN] 预检阻断：检测到 USB-C 仍处于连接态且未确认交流供电',
      };
    case 'handshaking':
      return {
        phase: 'handshaking',
        blocksSent: clampedCustom ?? 0,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: null,
      };
    case 'streaming_50':
      return {
        phase: 'streaming',
        blocksSent: clampedCustom ?? Math.floor(total / 2),
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: null,
      };
    case 'streaming_99':
      return {
        phase: 'streaming',
        blocksSent: clampedCustom ?? total - 17,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: null,
      };
    case 'final_ack_90_8b_ff':
      return {
        phase: 'streaming',
        blocksSent: clampedCustom ?? total,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: null,
      };
    case 'post_commit_hold':
      return {
        phase: 'post_commit_hold',
        blocksSent: total,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: minHold,
        lastError: null,
      };
    case 'rollback_failed':
      return {
        phase: 'failed',
        blocksSent: clampedCustom ?? 612,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: '[DRY-RUN] BLE 链路中断，已回滚演练会话（真实固件未受任何影响）',
      };
    case 'completed':
      return {
        phase: 'completed',
        blocksSent: total,
        totalBlocks: total,
        minPostCommitHoldMs: minHold,
        holdRemainingMs: 0,
        lastError: null,
      };
  }
}

function buildDryRunPreflight(passed: boolean): OtaPreflightDto {
  return {
    ready: passed,
    fotPath: '[DRY-RUN]/mm3a-v2-full-simulated.fot',
    bleConnected: true,
    usbDisconnected: passed,
    gaiaCoreVerified: true,
    batteryOrAcStable: passed,
    fotVerified: true,
    checks: [
      { id: 'gaia_core', passed: true, detail: 'GAIA F0 CORE verified (dry-run)' },
      { id: 'ble_link', passed: true, detail: 'BLE FF15 link ready (dry-run)' },
      {
        id: 'usb_unplugged',
        passed,
        detail: passed ? 'USB-C disconnected' : 'USB-C still attached (simulated block)',
      },
      {
        id: 'ac_power',
        passed,
        detail: passed ? 'AC power confirmed' : 'AC power unconfirmed (simulated block)',
      },
      { id: 'fot_integrity', passed: true, detail: '857,088 B CRC-16 + SHA-256 ok (dry-run)' },
    ],
    blockingReason: passed ? null : 'USB-C 仍连接且未确认交流供电（演练模拟）',
  };
}

function createSyntheticMaintenanceReport(aggressive: boolean): MaintenanceReportDto {
  return {
    ranAtMs: Date.now(),
    previousAppVersion: '0.1.0-dev',
    currentAppVersion: '0.1.0-dev',
    schemaVersion: 2,
    dbIntegrityOk: true,
    corruptDbRecovered: false,
    upgradeHooksRan: [],
    orphanedBlobsRemoved: aggressive ? 2 : 0,
    staleCacheFilesRemoved: aggressive ? 5 : 1,
    staleBackupsPruned: aggressive ? 1 : 0,
    bytesFreed: aggressive ? 184_320 : 24_576,
    walCheckpointed: true,
    storageStats: {
      peqProfiles: 6,
      customTargetCurves: 3,
      roomMeasurements: 2,
      communityFavoritesCache: 12,
      aiConversations: 4,
      aiMessages: 28,
      appKvState: 11,
      assetBlobs: 2,
      dbBytes: 98_304,
      blobsBytes: 142_800,
      cacheBytes: aggressive ? 12_288 : 65_536,
    },
  };
}

function readBrowserLocalStorageKeys(): string[] {
  if (typeof window === 'undefined') return [];
  try {
    // arch-guard-ignore: no-business-localstorage (只读审计浏览器存储键清单，确保除 boot-hint 外零业务键泄漏)
    const storage = window.localStorage;
    if (!storage) return [];
    const seen = new Set<string>();
    for (let i = 0; i < storage.length; i += 1) {
      const k = storage.key(i);
      if (typeof k === 'string') {
        seen.add(k);
      }
    }
    for (const k of Object.keys(storage)) {
      seen.add(k);
    }
    return [...seen].sort();
  } catch {
    return [];
  }
}

function scanObjectForSecrets(
  value: unknown,
  source: string,
  depth = 0,
  seen = new WeakSet<object>(),
): SecretLeakHit[] {
  if (value === null || value === undefined || depth > 6) return [];
  if (typeof value === 'string') {
    return detectPlaintextSecrets(value, source);
  }
  if (typeof value !== 'object') return [];
  if (seen.has(value)) return [];
  seen.add(value);

  const hits: SecretLeakHit[] = [];
  if (Array.isArray(value)) {
    const limit = Math.min(value.length, 40);
    for (let i = 0; i < limit; i += 1) {
      hits.push(...scanObjectForSecrets(value[i], `${source}[${i}]`, depth + 1, seen));
    }
    return hits;
  }

  const record = value as Record<string, unknown>;
  const keys = Object.keys(record);
  const limit = Math.min(keys.length, 80);
  for (let i = 0; i < limit; i += 1) {
    const k = keys[i];
    hits.push(...scanObjectForSecrets(record[k], `${source}.${k}`, depth + 1, seen));
  }
  return hits;
}

function toLayoutBoxSummary(el: Element | null): LayoutBoxSummary | null {
  if (!el || typeof el.getBoundingClientRect !== 'function') return null;
  const rect = el.getBoundingClientRect();
  return {
    width: Math.round(rect.width * 100) / 100,
    height: Math.round(rect.height * 100) / 100,
    top: Math.round(rect.top * 100) / 100,
    bottom: Math.round(rect.bottom * 100) / 100,
    left: Math.round(rect.left * 100) / 100,
    right: Math.round(rect.right * 100) / 100,
  };
}

function unwrapMockAndTracing(deviceStore?: DeviceStore): {
  mock: MockStudioTransport | null;
  tracing: TracingStudioTransport | null;
} {
  const transport = deviceStore?.getTransport() ?? null;
  if (!transport) return { mock: null, tracing: null };
  if (transport instanceof TracingStudioTransport) {
    const inner = transport.getInnerTransport();
    return {
      tracing: transport,
      mock: inner instanceof MockStudioTransport ? inner : null,
    };
  }
  return {
    tracing: null,
    mock: transport instanceof MockStudioTransport ? transport : null,
  };
}

function transportModeLabel(mode: DevTransportModeOverride): string {
  switch (mode) {
    case 'usb':
      return 'usb_hid';
    case 'ble':
      return 'ble_gaia';
    case 'dual':
      return 'usb_hid+ble_gaia';
    case 'disconnected':
      return 'disconnected';
  }
}

// ============================================================================
// 核心 Svelte 5 Runes 非生产调试引擎（人工抽屉与 Agent 调试桥共用单一核心）
// ============================================================================

const MAX_EVENT_HISTORY = 100;

export class DevLabEngine {
  // 虚拟时钟覆写
  clockOverrideMs = $state<number | null>(null);
  clockPresetId = $state<DevClockPresetId | null>(null);

  // 设备 / 信号 / 平台 / 视觉覆写状态
  track = $state<FirmwareTrack>('V2Full');
  transportMode = $state<DevTransportModeOverride>('usb');
  online = $state<boolean>(true);
  peqBandCount = $state<8 | 18>(8);
  platformPreset = $state<DevPlatformPresetId | null>(null);
  platformOverride = $state<PlatformCapabilities | null>(null);
  festivalOverride = $state<FestivalId | null>(null);
  ambientEffect = $state<AmbientVisualEffect>('off');
  ambientIntensity = $state<AmbientEffectIntensity>('balanced');
  virtualVuLevel = $state<number | null>(null);
  vuWaveformMode = $state<DevVuWaveformMode>('off');
  otaDryRunPhase = $state<DevOtaDryRunPhase>('idle');
  otaDryRunBlocksSent = $state<number>(0);
  reducedMotionOverride = $state<boolean | null>(null);
  themeOverride = $state<StudioThemeId | null>(null);
  systemSchemeOverride = $state<ThemeBaseScheme | null>(null);

  // 桌宠 / 视觉辅助 / 维护 / 体检状态
  mascotExpressionOverride = $state<MascotExpression | null>(null);
  mascotPoseOverride = $state<MascotPose | null>(null);
  popoverDebugVisible = $state<boolean>(false);
  safeAreaGridEnabled = $state<boolean>(false);
  maintenanceReport = $state.raw<MaintenanceReportDto | null>(null);
  lastInvariantsReport = $state.raw<RuntimeInvariantsReport | null>(null);
  recentEvents = $state.raw<DevLabEventRecord[]>([]);

  // 运行时未捕获错误计数（与 window.__MM3A_DEV__ 互补）
  uncaughtErrorCount = $state<number>(0);

  private bindings: DevLabStoreBindings = {};
  private eventSeq = 1;
  private vuTimer: ReturnType<typeof setInterval> | null = null;
  private vuPhase = 0;
  private errorListenersAttached = false;

  effectiveNow = $derived<Date>(
    this.clockOverrideMs !== null ? new Date(this.clockOverrideMs) : new Date(),
  );

  effectiveFestivalId = $derived<FestivalId | null>(
    this.festivalOverride ?? resolveFestivalId(this.effectiveNow),
  );

  activeOverrideCount = $derived.by(() => {
    let count = 0;
    if (this.clockOverrideMs !== null) count += 1;
    if (this.platformOverride !== null) count += 1;
    if (this.festivalOverride !== null) count += 1;
    if (this.virtualVuLevel !== null) count += 1;
    if (this.otaDryRunPhase !== 'idle') count += 1;
    if (this.reducedMotionOverride !== null) count += 1;
    if (this.themeOverride !== null) count += 1;
    if (this.systemSchemeOverride !== null) count += 1;
    if (this.mascotExpressionOverride !== null || this.mascotPoseOverride !== null) count += 1;
    if (this.safeAreaGridEnabled) count += 1;
    return count;
  });

  constructor(bindings?: DevLabStoreBindings) {
    if (bindings) {
      this.bindStores(bindings);
    }
  }

  bindStores(bindings: DevLabStoreBindings): void {
    this.bindings = { ...this.bindings, ...bindings };
    if (bindings.deviceStore) {
      const snap = bindings.deviceStore.snapshot;
      this.track = snap.firmwareTrack;
      this.online = snap.connected;
    }
  }

  attachGlobalErrorCounters(): void {
    if (this.errorListenersAttached || typeof window === 'undefined') return;
    this.errorListenersAttached = true;
    window.addEventListener('error', this.handleWindowError);
    window.addEventListener('unhandledrejection', this.handleUnhandledRejection);
  }

  detachGlobalErrorCounters(): void {
    if (!this.errorListenersAttached || typeof window === 'undefined') return;
    this.errorListenersAttached = false;
    window.removeEventListener('error', this.handleWindowError);
    window.removeEventListener('unhandledrejection', this.handleUnhandledRejection);
  }

  private readonly handleWindowError = (): void => {
    this.uncaughtErrorCount += 1;
  };

  private readonly handleUnhandledRejection = (): void => {
    this.uncaughtErrorCount += 1;
  };

  // ==========================================================================
  // 1. 虚拟时钟（Time-Travel Clock Override）
  // ==========================================================================

  getEffectiveNow(): Date {
    return this.clockOverrideMs !== null ? new Date(this.clockOverrideMs) : new Date();
  }

  setClockOverride(input: Date | string | number, presetId: DevClockPresetId | null = null): Date {
    const parsed = input instanceof Date ? new Date(input.getTime()) : new Date(input);
    if (Number.isNaN(parsed.getTime())) {
      throw new Error('Invalid clock override timestamp');
    }
    this.clockOverrideMs = parsed.getTime();
    this.clockPresetId = presetId;
    this.syncClockConsumers(parsed);
    this.recordEvent('clock', 'set_clock', `Virtual clock -> ${parsed.toISOString()}`, {
      presetId,
      iso: parsed.toISOString(),
      detectedFestival: resolveFestivalId(parsed),
    });
    return parsed;
  }

  setClockDateAndHour(dateStr: string, hour: number, minute = 0): Date {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(dateStr.trim());
    if (!match) {
      throw new Error(`Invalid date format: ${dateStr}`);
    }
    const year = Number.parseInt(match[1], 10);
    const month = Number.parseInt(match[2], 10);
    const day = Number.parseInt(match[3], 10);
    const clampedHour = Math.max(0, Math.min(23, Math.floor(hour)));
    const clampedMinute = Math.max(0, Math.min(59, Math.floor(minute)));
    const date = new Date(year, month - 1, day, clampedHour, clampedMinute, 0, 0);
    return this.setClockOverride(date, null);
  }

  applyClockPreset(presetId: DevClockPresetId): Date {
    const meta = CLOCK_PRESET_MAP.get(presetId);
    if (!meta) {
      throw new Error(`Unknown clock preset: ${presetId}`);
    }
    const date = new Date(meta.year, meta.month - 1, meta.day, meta.hour, meta.minute, 0, 0);
    if (meta.kind === 'festival') {
      this.festivalOverride = meta.id as FestivalId;
      this.bindings.ambientStore?.setPreviewFestivalOverride(meta.id as FestivalId);
    }
    return this.setClockOverride(date, presetId);
  }

  resetClock(): void {
    this.clockOverrideMs = null;
    this.clockPresetId = null;
    const now = new Date();
    this.syncClockConsumers(now);
    this.recordEvent('clock', 'reset_clock', 'Virtual clock restored to live system time');
  }

  private syncClockConsumers(effectiveDate: Date): void {
    this.bindings.ambientStore?.refreshClock(effectiveDate);
    if (this.bindings.themeStore) {
      this.bindings.themeStore.temporalGreetingId = resolveTemporalGreetingId(effectiveDate);
    }
  }

  // ==========================================================================
  // 2. 场景复合注入器（applyScenario）与结构化 Snapshot Diff
  // ==========================================================================

  captureStateSummary(): DevLabStateSummary {
    const snap = this.bindings.deviceStore?.snapshot;
    const platform = this.platformOverride ?? snap?.platform;
    return {
      track: this.track,
      transportMode: this.transportMode,
      online: this.online,
      peqBandCount: this.peqBandCount,
      platformOs: platform?.os ?? 'macos',
      platformIsMobile: platform?.isMobile ?? false,
      platformPreset: this.platformPreset,
      festivalId: this.effectiveFestivalId,
      ambientEffect: this.ambientEffect,
      ambientIntensity: this.ambientIntensity,
      virtualVuLevel: this.virtualVuLevel,
      vuWaveformMode: this.vuWaveformMode,
      otaDryRunPhase: this.otaDryRunPhase,
      otaDryRunBlocksSent: this.otaDryRunBlocksSent,
      reducedMotionOverride: this.reducedMotionOverride,
      themeOverride: this.themeOverride,
      systemSchemeOverride: this.systemSchemeOverride,
      effectiveNowIso: this.getEffectiveNow().toISOString(),
      clockOverridden: this.clockOverrideMs !== null,
      mascotExpressionOverride: this.mascotExpressionOverride,
      mascotPoseOverride: this.mascotPoseOverride,
      safeAreaGridEnabled: this.safeAreaGridEnabled,
    };
  }

  applyScenario(scenario: DevLabScenarioInput): DevLabScenarioApplyResult {
    const before = this.captureStateSummary();

    if (scenario.clockPresetId !== undefined) {
      if (scenario.clockPresetId === null) {
        this.resetClock();
      } else {
        this.applyClockPreset(scenario.clockPresetId);
      }
    }

    if (scenario.track !== undefined) {
      this.track = scenario.track;
    }

    if (scenario.online !== undefined) {
      this.online = scenario.online;
      if (!scenario.online && scenario.transportMode === undefined) {
        this.transportMode = 'disconnected';
      } else if (scenario.online && this.transportMode === 'disconnected') {
        this.transportMode = 'usb';
      }
    }

    if (scenario.transportMode !== undefined) {
      this.transportMode = scenario.transportMode;
      if (scenario.online === undefined) {
        this.online = scenario.transportMode !== 'disconnected';
      }
    }

    if (scenario.peqBandCount !== undefined) {
      this.peqBandCount = scenario.peqBandCount;
    }

    if (scenario.platformOverride !== undefined) {
      if (scenario.platformOverride === null) {
        this.platformPreset = null;
        this.platformOverride = null;
      } else if (typeof scenario.platformOverride === 'string') {
        const meta = PLATFORM_PRESET_MAP.get(scenario.platformOverride);
        if (meta) {
          this.platformPreset = meta.id;
          this.platformOverride = { ...meta.capabilities };
        }
      } else {
        const base =
          this.platformOverride ??
          this.bindings.deviceStore?.snapshot.platform ??
          DEV_PLATFORM_PRESETS[0].capabilities;
        this.platformPreset = null;
        this.platformOverride = { ...base, ...scenario.platformOverride };
      }
    }

    if (scenario.festivalId !== undefined) {
      this.festivalOverride = scenario.festivalId;
      this.bindings.ambientStore?.setPreviewFestivalOverride(scenario.festivalId);
    }

    if (scenario.ambientEffect !== undefined) {
      this.ambientEffect = scenario.ambientEffect;
      this.bindings.ambientStore?.setEffect(scenario.ambientEffect);
    }

    if (scenario.ambientIntensity !== undefined) {
      this.ambientIntensity = scenario.ambientIntensity;
      this.bindings.ambientStore?.setIntensity(scenario.ambientIntensity);
    }

    if (scenario.virtualVuLevel !== undefined) {
      if (scenario.virtualVuLevel === null) {
        this.stopVuGenerator();
        this.virtualVuLevel = null;
      } else {
        this.virtualVuLevel = Math.max(0, Math.min(1, Number(scenario.virtualVuLevel)));
      }
    }

    if (scenario.otaDryRunPhase !== undefined) {
      this.applyOtaDryRunState(scenario.otaDryRunPhase);
    }

    if (scenario.reducedMotionOverride !== undefined) {
      this.reducedMotionOverride = scenario.reducedMotionOverride;
      this.applyReducedMotionAttribute(scenario.reducedMotionOverride);
    }

    if (scenario.themeOverride !== undefined) {
      this.themeOverride = scenario.themeOverride;
      if (scenario.themeOverride !== null && this.bindings.themeStore) {
        if (scenario.themeOverride === 'vdsf-overdrive') {
          this.bindings.themeStore.overdriveUnlocked = true;
        }
        this.bindings.themeStore.setTheme(scenario.themeOverride);
      }
    }

    if (scenario.systemSchemeOverride !== undefined) {
      this.systemSchemeOverride = scenario.systemSchemeOverride;
      if (this.bindings.themeStore && scenario.systemSchemeOverride !== null) {
        this.bindings.themeStore.systemScheme = scenario.systemSchemeOverride;
        this.bindings.themeStore.applyDocumentTheme();
      }
    }

    this.applyDeviceSnapshotOverrides();

    const after = this.captureStateSummary();
    const diff = computeStateDiff(before, after);
    const result: DevLabScenarioApplyResult = {
      ok: true,
      appliedAt: this.getEffectiveNow().toISOString(),
      before: redactDebugPayload(before) as DevLabStateSummary,
      after: redactDebugPayload(after) as DevLabStateSummary,
      diff: redactDebugPayload(diff) as DevLabDiffEntry[],
      changedFields: diff.map((item) => item.field),
    };

    this.recordEvent(
      'scenario',
      'apply_scenario',
      `Scenario applied (${diff.length} field${diff.length === 1 ? '' : 's'} changed)`,
      { input: scenario, changedFields: result.changedFields },
    );
    return result;
  }

  private applyDeviceSnapshotOverrides(): void {
    const deviceStore = this.bindings.deviceStore;
    if (!deviceStore) return;

    const current = deviceStore.snapshot;
    const nextCapabilities = capabilitiesForTrack(this.track);
    const nextPlatform: PlatformCapabilities = this.platformOverride
      ? { ...this.platformOverride }
      : { ...current.platform };
    const nextBands: PeqBand[] =
      this.peqBandCount === 18
        ? current.peqBands.length === 18
          ? current.peqBands
          : buildSymmetric18Bands()
        : current.peqBands.length === PEQ_LIMITS.BAND_COUNT
          ? current.peqBands
          : createFlatPeqBands();

    const vuLevel = this.virtualVuLevel;
    const nextVu = !this.online
      ? null
      : vuLevel !== null
        ? {
            left_peak: Math.round(vuLevel * 1000) / 1000,
            right_peak: Math.round(Math.max(0, Math.min(1, vuLevel * 0.94)) * 1000) / 1000,
            average_peak: Math.round(vuLevel * 970) / 1000,
            sample_rate_hz: this.transportMode === 'ble' ? 48_000 : 96_000,
            clipping: vuLevel >= 0.96,
            bt_state: this.transportMode === 'usb' ? 0 : 3,
            bt_codec: this.transportMode === 'usb' ? 0 : 4,
            bt_latency_ms: this.transportMode === 'usb' ? null : 42,
            bt_game_mode: current.btGameMode,
            bt_link_count: this.transportMode === 'usb' ? 0 : 1,
          }
        : current.vu;

    const nextSnapshot: StudioSnapshotDto = {
      ...current,
      revision: current.revision + 1,
      connected: this.online,
      transportMode: this.online ? transportModeLabel(this.transportMode) : 'disconnected',
      firmwareTrack: this.track,
      firmwareVersion: this.online
        ? this.track === 'Stock125'
          ? '1.2.5'
          : `2.0.0-${this.track.toLowerCase()}`
        : '',
      capabilities: nextCapabilities,
      platform: nextPlatform,
      peqBands: nextBands,
      canControlOffTimer:
        this.online &&
        (this.track === 'V2Full' || this.track === 'V2Debug' || this.transportMode !== 'usb'),
      vu: nextVu,
      ota: buildDryRunOtaStatus(this.otaDryRunPhase, this.otaDryRunBlocksSent),
      preferences: this.bindings.themeStore
        ? this.bindings.themeStore.toPreferencesDto()
        : current.preferences,
      stream: !this.online
        ? {
            transport: 'OFFLINE',
            bitDepth: 24,
            sampleRateHz: 48_000,
            codecLabel: '',
            linkLabel: 'OFFLINE',
          }
        : this.transportMode === 'ble'
          ? {
              transport: 'BLE_A2DP',
              bitDepth: 24,
              sampleRateHz: 96_000,
              codecLabel: 'LDAC',
              linkLabel: 'BLE',
            }
          : {
              transport: this.transportMode === 'dual' ? 'USB+BLE' : 'UAC1',
              bitDepth: 24,
              sampleRateHz: 96_000,
              codecLabel: this.transportMode === 'dual' ? 'PCM + LDAC' : 'PCM',
              linkLabel: this.transportMode === 'dual' ? 'USB + BLE' : 'USB',
            },
    };

    deviceStore.applySnapshot(nextSnapshot);
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.os = nextPlatform.os;
    }
  }

  private applyReducedMotionAttribute(override: boolean | null): void {
    if (typeof document === 'undefined') return;
    if (override === null) {
      delete document.documentElement.dataset.devReducedMotion;
    } else {
      document.documentElement.dataset.devReducedMotion = override ? 'reduce' : 'no-preference';
    }
  }

  // ==========================================================================
  // 虚拟 VU 波形发生器
  // ==========================================================================

  setVirtualVuLevel(level: number | null): void {
    if (level === null) {
      this.stopVuGenerator();
      this.virtualVuLevel = null;
    } else {
      this.vuWaveformMode = 'manual';
      this.stopVuTimerOnly();
      this.virtualVuLevel = Math.max(0, Math.min(1, Number(level)));
    }
    this.applyDeviceSnapshotOverrides();
  }

  startVuGenerator(mode: Exclude<DevVuWaveformMode, 'manual' | 'off'>): void {
    this.stopVuTimerOnly();
    this.vuWaveformMode = mode;
    this.vuPhase = 0;

    const sampleNext = (): number => {
      this.vuPhase += 0.35;
      switch (mode) {
        case 'sine':
          return Math.round((0.5 + 0.42 * Math.sin(this.vuPhase)) * 100) / 100;
        case 'pulse':
          return Math.sin(this.vuPhase * 1.4) > 0.25 ? 0.88 : 0.14;
        case 'pink': {
          const base =
            0.45 + 0.25 * Math.sin(this.vuPhase * 0.7) + 0.15 * Math.cos(this.vuPhase * 2.1);
          return Math.round(Math.max(0.05, Math.min(0.98, base)) * 100) / 100;
        }
      }
    };

    this.virtualVuLevel = sampleNext();
    this.applyDeviceSnapshotOverrides();
    this.vuTimer = setInterval(() => {
      this.virtualVuLevel = sampleNext();
      this.applyDeviceSnapshotOverrides();
    }, 120);
  }

  stopVuGenerator(): void {
    this.stopVuTimerOnly();
    this.vuWaveformMode = 'off';
  }

  private stopVuTimerOnly(): void {
    if (this.vuTimer !== null) {
      clearInterval(this.vuTimer);
      this.vuTimer = null;
    }
  }

  // ==========================================================================
  // 3. 一次性事件触发器（triggerAction）
  // ==========================================================================

  async triggerAction(
    action: DevLabActionName,
    payload: Record<string, unknown> = {},
  ): Promise<DevLabActionResult> {
    const timestamp = this.getEffectiveNow().toISOString();
    const safePayload = redactDebugPayload(payload) as Record<string, unknown>;

    try {
      let summary = '';
      let data: Record<string, unknown> = {};

      switch (action) {
        case 'festival_drop': {
          const festivalId =
            typeof payload.festivalId === 'string' &&
            (ALL_FESTIVAL_IDS as readonly string[]).includes(payload.festivalId)
              ? (payload.festivalId as FestivalId)
              : (this.effectiveFestivalId ?? 'christmas');
          const count =
            typeof payload.count === 'number' && Number.isFinite(payload.count)
              ? Math.max(1, Math.min(12, Math.round(payload.count)))
              : payload.burst
                ? 10
                : 5;
          const spawned = this.bindings.ambientStore
            ? this.bindings.ambientStore.triggerFestivalDropShower(festivalId, count)
            : [];
          summary = `Spawned ${spawned.length || count} festival drops (${festivalId})`;
          data = { festivalId, count: spawned.length || count };
          break;
        }

        case 'fireworks': {
          const festivalId =
            typeof payload.festivalId === 'string' &&
            (ALL_FESTIVAL_IDS as readonly string[]).includes(payload.festivalId)
              ? (payload.festivalId as FestivalId)
              : this.effectiveFestivalId;
          const variant: BurstVariant =
            payload.variant === 'gift' ||
            payload.variant === 'overdrive' ||
            payload.variant === 'festival'
              ? payload.variant
              : 'celebration';
          const burst = this.bindings.ambientStore?.triggerCelebrationBurst(
            typeof payload.x === 'number' ? payload.x : undefined,
            typeof payload.y === 'number' ? payload.y : undefined,
            variant,
            festivalId ?? null,
          );
          summary = `Triggered fireworks burst (${variant})`;
          data = { variant, festivalId: festivalId ?? null, seq: burst?.seq ?? 1 };
          break;
        }

        case 'mascot_departure': {
          const rawReason = payload.reason;
          const reason: MascotDepartureReason =
            typeof rawReason === 'string' &&
            (MASCOT_DEPARTURE_REASONS as readonly string[]).includes(rawReason)
              ? (rawReason as MascotDepartureReason)
              : 'user_summon';
          if (this.bindings.mascotStore) {
            await this.bindings.mascotStore.releaseToDesktop(reason);
          }
          summary = `Mascot departure choreography: ${reason}`;
          data = { reason, active: this.bindings.mascotStore?.desktopActive ?? true };
          break;
        }

        case 'mascot_return': {
          const rawReason = payload.reason;
          const reason: MascotReturnReason =
            typeof rawReason === 'string' &&
            (MASCOT_RETURN_REASONS as readonly string[]).includes(rawReason)
              ? (rawReason as MascotReturnReason)
              : 'user_recall';
          if (this.bindings.mascotStore) {
            await this.bindings.mascotStore.recallToSidebar(reason);
          }
          summary = `Mascot return choreography: ${reason}`;
          data = { reason, active: this.bindings.mascotStore?.desktopActive ?? false };
          break;
        }

        case 'mascot_expression': {
          const expr =
            typeof payload.expression === 'string' &&
            (DEV_MASCOT_EXPRESSIONS as readonly string[]).includes(payload.expression)
              ? (payload.expression as MascotExpression)
              : payload.expression === null
                ? null
                : this.mascotExpressionOverride;
          const pose =
            typeof payload.pose === 'string' &&
            (DEV_MASCOT_POSES as readonly string[]).includes(payload.pose)
              ? (payload.pose as MascotPose)
              : payload.pose === null
                ? null
                : this.mascotPoseOverride;
          this.mascotExpressionOverride = expr;
          this.mascotPoseOverride = pose;
          if (payload.tap === true) {
            this.bindings.mascotStore?.triggerTapReaction();
          }
          summary = `Mascot expression=${expr ?? 'auto'} pose=${pose ?? 'auto'}`;
          data = { expression: expr, pose, tapped: Boolean(payload.tap) };
          break;
        }

        case 'mascot_window_toggle': {
          const target = payload.target === 'popover' ? 'popover' : 'pet';
          if (target === 'popover') {
            this.popoverDebugVisible =
              typeof payload.visible === 'boolean' ? payload.visible : !this.popoverDebugVisible;
            summary = `Tray popover debug visibility -> ${this.popoverDebugVisible}`;
            data = { target, visible: this.popoverDebugVisible };
          } else {
            const wantOpen =
              typeof payload.visible === 'boolean'
                ? payload.visible
                : !(this.bindings.mascotStore?.desktopActive ?? false);
            if (wantOpen) {
              await this.bindings.mascotStore?.releaseToDesktop('user_summon');
            } else {
              await this.bindings.mascotStore?.recallToSidebar('user_recall');
            }
            summary = `Desktop mascot window -> ${wantOpen ? 'shown' : 'hidden'}`;
            data = { target, visible: wantOpen };
          }
          break;
        }

        case 'secret_keyword': {
          const keyword =
            typeof payload.keyword === 'string' ? (payload.keyword as DevSecretReplayId) : 'konami';
          if (keyword === 'konami') {
            if (this.bindings.themeStore) {
              this.bindings.themeStore.overdriveUnlocked = true;
              this.bindings.themeStore.setTheme('vdsf-overdrive');
            }
            this.themeOverride = 'vdsf-overdrive';
            this.bindings.ambientStore?.triggerCelebrationBurst(undefined, undefined, 'overdrive');
          } else if (
            keyword === 'snow' ||
            keyword === 'xmas' ||
            keyword === 'sakura' ||
            keyword === 'gift'
          ) {
            this.bindings.ambientStore?.handleSecretKeyword(keyword);
          }
          summary = `Secret keyword replayed: ${keyword}`;
          data = { keyword };
          break;
        }

        case 'vdsf_overdrive': {
          const mode = payload.mode === 'reset' ? 'reset' : 'unlock';
          if (mode === 'unlock') {
            if (this.bindings.themeStore) {
              this.bindings.themeStore.overdriveUnlocked = true;
              this.bindings.themeStore.setTheme('vdsf-overdrive');
            }
            this.themeOverride = 'vdsf-overdrive';
            this.bindings.ambientStore?.triggerCelebrationBurst(undefined, undefined, 'overdrive');
          } else {
            if (this.bindings.themeStore) {
              this.bindings.themeStore.overdriveUnlocked = false;
              this.bindings.themeStore.setTheme('sakura-sky');
            }
            this.themeOverride = null;
          }
          summary = `VDSF Overdrive -> ${mode}`;
          data = { mode, overdriveUnlocked: mode === 'unlock' };
          break;
        }

        case 'system_notification': {
          const category: NotificationCategory =
            typeof payload.category === 'string' &&
            (DEV_NOTIFICATION_CATEGORIES as readonly string[]).includes(payload.category)
              ? (payload.category as NotificationCategory)
              : 'test';
          const title =
            typeof payload.title === 'string' && payload.title.trim()
              ? payload.title.trim()
              : `[Dev Lab] ${category}`;
          const body =
            typeof payload.body === 'string' && payload.body.trim()
              ? payload.body.trim()
              : `Simulated native notification for category ${category}.`;
          const transport = this.bindings.deviceStore?.getTransport();
          let dispatchResult: NotificationDispatchResultDto;
          if (transport?.sendSystemNotification) {
            dispatchResult = await transport.sendSystemNotification({
              category,
              title,
              body,
              dedupeKey: null,
              cooldownMs: 0,
            });
          } else {
            dispatchResult = {
              sent: true,
              permission: 'granted',
              skipReason: null,
              errorMessage: null,
            };
          }
          summary = `Notification (${category}) -> ${dispatchResult.sent ? 'sent' : (dispatchResult.skipReason ?? 'skipped')}`;
          data = { category, result: dispatchResult };
          break;
        }

        case 'toast_stress': {
          const count =
            typeof payload.count === 'number' && Number.isFinite(payload.count)
              ? Math.max(1, Math.min(12, Math.round(payload.count)))
              : 4;
          const tones: readonly ToastTone[] = Array.isArray(payload.tones)
            ? (payload.tones.filter(
                (t) =>
                  t === 'info' ||
                  t === 'success' ||
                  t === 'warning' ||
                  t === 'error' ||
                  t === 'quote',
              ) as ToastTone[])
            : ['info', 'success', 'warning', 'error'];
          const effectiveTones = tones.length > 0 ? tones : (['info'] as const);
          const ids: string[] = [];
          for (let i = 0; i < count; i += 1) {
            const tone = effectiveTones[i % effectiveTones.length];
            const id = this.bindings.toastStore?.push({
              tone,
              content: { kind: 'raw', text: `[Dev Lab] Toast #${i + 1} (${tone})` },
            });
            if (id) ids.push(id);
          }
          summary = `Dispatched ${count} stress toasts`;
          data = { count, activeVisible: this.bindings.toastStore?.items.length ?? 0, ids };
          break;
        }

        case 'hardware_fault': {
          const fault: DevHardwareFaultId =
            payload.fault === 'flash_protection' ||
            payload.fault === 'hid_collision' ||
            payload.fault === 'wake_reconnect' ||
            payload.fault === 'clear'
              ? payload.fault
              : 'flash_protection';
          const { mock, tracing } = unwrapMockAndTracing(this.bindings.deviceStore);

          if (fault === 'clear') {
            tracing?.clearInjectedErrors();
            mock?.clearInjectedErrors();
            this.bindings.deviceStore?.clearError();
            summary = 'Cleared injected hardware faults';
            data = { fault };
            break;
          }

          if (fault === 'flash_protection') {
            const err: CommandError = {
              code: 'FLASH_PROTECTION_BLOCKED',
              message:
                'Stock 1.2.5 high-frequency PRE_GAIN write blocked by Flash guard (simulated)',
              recoverable: true,
              details: { reason: 'stock_pre_gain_flash_wear_guard', simulated: true },
            };
            this.bindings.deviceStore?.reportError(err);
            summary = 'Injected FLASH_PROTECTION_BLOCKED fault';
            data = { fault, error: err };
            break;
          }

          if (fault === 'hid_collision') {
            const err = structuredClone(HID_COLLISION_SCENARIO_ERROR);
            tracing?.injectError('setMasterVolume', err);
            mock?.injectNextError('setMasterVolume', err);
            this.bindings.deviceStore?.reportError(err);
            summary = 'Injected HID 0x4B command collision fault';
            data = { fault, error: err };
            break;
          }

          // wake_reconnect
          if (this.bindings.deviceStore) {
            const prev = this.bindings.deviceStore.powerLifecycle;
            this.bindings.deviceStore.powerLifecycle = {
              backend: prev?.backend ?? 'dev_lab_sim',
              monitoringActive: true,
              isSuspended: false,
              currentGeneration: (prev?.currentGeneration ?? 1) + 1,
              wakeSettleMs: 1_200,
              sleepCount: (prev?.sleepCount ?? 0) + 1,
              wakeCount: (prev?.wakeCount ?? 0) + 1,
              lastEvent: 'did_wake',
              lastEventSource: 'injected_test',
              lastEventAt: timestamp,
            };
          }
          this.bindings.toastStore?.push({
            tone: 'info',
            content: { kind: 'raw', text: '[Dev Lab] Simulated sleep/wake reconnect completed' },
            dedupeKey: 'dev-lab:wake-reconnect',
          });
          summary = 'Simulated sleep/wake reconnect cycle';
          data = {
            fault,
            generation: this.bindings.deviceStore?.powerLifecycle?.currentGeneration ?? 2,
          };
          break;
        }

        case 'ota_dry_run': {
          const phase: DevOtaDryRunPhase =
            typeof payload.phase === 'string' && isOtaDryRunPhase(payload.phase)
              ? payload.phase
              : 'streaming_50';
          const blocksSent =
            typeof payload.blocksSent === 'number' && Number.isFinite(payload.blocksSent)
              ? payload.blocksSent
              : undefined;
          const targetProfile =
            payload.targetProfile === 'v2-full' ||
            payload.targetProfile === 'v2-lite' ||
            payload.targetProfile === 'v2-debug' ||
            payload.targetProfile === 'stock-1.2.5'
              ? (payload.targetProfile as OtaTargetProfile)
              : undefined;

          const otaStatus = this.applyOtaDryRunState(phase, blocksSent, targetProfile);
          this.applyDeviceSnapshotOverrides();
          summary = `[DRY-RUN] OTA phase -> ${phase} (${otaStatus.blocksSent}/${otaStatus.totalBlocks})`;
          data = { dryRunOnly: true, phase, ota: otaStatus };
          break;
        }

        case 'ai_simulate': {
          const outcome: DevAiSimulationOutcome =
            payload.outcome === 'success' ||
            payload.outcome === 'rate_limit_429' ||
            payload.outcome === 'timeout' ||
            payload.outcome === 'unauthorized_401' ||
            payload.outcome === 'offline_fallback'
              ? payload.outcome
              : 'success';
          const providerKind: AiRemoteProviderKind =
            typeof payload.providerKind === 'string' &&
            (DEV_AI_PROTOCOLS as readonly string[]).includes(payload.providerKind)
              ? (payload.providerKind as AiRemoteProviderKind)
              : 'openai_responses';

          data = this.applyAiSimulation(outcome, providerKind);
          summary = `Simulated AI outcome=${outcome} (${providerKind})`;
          break;
        }

        case 'community_boundary': {
          const state: DevCommunityBoundaryState =
            payload.state === 'ok' ||
            payload.state === 'api_error' ||
            payload.state === 'empty' ||
            payload.state === 'rate_limited' ||
            payload.state === 'auth_expired'
              ? payload.state
              : 'api_error';
          data = this.applyCommunityBoundary(state);
          summary = `Simulated community boundary state -> ${state}`;
          break;
        }

        case 'storage_maintenance': {
          const mode: DevStorageActionMode =
            payload.mode === 'refresh' ||
            payload.mode === 'run_gc' ||
            payload.mode === 'aggressive_gc' ||
            payload.mode === 'reset_prompts'
              ? payload.mode
              : 'refresh';
          data = await this.runStorageMaintenanceAction(mode);
          summary = `Storage maintenance action -> ${mode}`;
          break;
        }
      }

      const result: DevLabActionResult = {
        ok: true,
        action,
        timestamp,
        summary,
        data: redactDebugPayload(data) as Record<string, unknown>,
      };
      this.recordEvent('action', action, summary, { payload: safePayload, data: result.data });
      return result;
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      const result: DevLabActionResult = {
        ok: false,
        action,
        timestamp,
        summary: `Action ${action} failed`,
        error: String(redactDebugPayload(message)),
      };
      this.recordEvent('action', action, result.summary, {
        payload: safePayload,
        error: result.error,
      });
      return result;
    }
  }

  private applyOtaDryRunState(
    phase: DevOtaDryRunPhase,
    blocksSent?: number,
    targetProfile?: OtaTargetProfile,
  ): OtaStatusDto {
    this.otaDryRunPhase = phase;
    const status = buildDryRunOtaStatus(phase, blocksSent);
    this.otaDryRunBlocksSent = status.blocksSent;

    const otaStore = this.bindings.otaStore;
    if (otaStore) {
      if (targetProfile) {
        otaStore.selectedTarget = targetProfile;
      }
      if (phase === 'preflight_failed') {
        otaStore.preflight = buildDryRunPreflight(false);
        otaStore.syncOtaStatus({ ...status, phase: 'idle' });
        otaStore.setStatusNotice({
          kind: 'preflight_blocked',
          reason: otaStore.preflight.blockingReason ?? 'Dry-run preflight blocked',
        });
      } else {
        otaStore.preflight = phase === 'idle' ? null : buildDryRunPreflight(true);
        otaStore.syncOtaStatus(status);
      }
    }
    this.bindings.logsStore?.push(
      'INFO',
      'DEV_LAB_OTA_DRY_RUN',
      `[DRY-RUN ONLY] phase=${phase} blocks=${status.blocksSent}/${status.totalBlocks}`,
    );
    return status;
  }

  private applyAiSimulation(
    outcome: DevAiSimulationOutcome,
    providerKind: AiRemoteProviderKind,
  ): Record<string, unknown> {
    const aiStore = this.bindings.aiStore;
    if (outcome === 'success' || outcome === 'offline_fallback') {
      const source = outcome === 'success' ? 'remote_llm' : 'local_rule_fallback';
      const suggestion: AiPeqSuggestionDto = {
        summary:
          outcome === 'success'
            ? `[Dev Lab · ${providerKind}] 近场桌面低频收紧与人声顺滑建议`
            : '[Dev Lab] 离线声学规则降级建议（远端不可达）',
        rationale:
          outcome === 'success'
            ? '衰减 160 Hz 桌面反射峰并小幅柔化 6.5 kHz 齿音，同步建议 -1.5 dB 前置余量。'
            : '远端超时后自动回退本地声学规则引擎，保持只读安全预览。',
        bands: [
          {
            index: 0,
            freqHz: 160,
            q: 2.8,
            gainDb: -2.5,
            filterType: 'Peaking',
            purpose: 'Desk dip',
          },
          {
            index: 1,
            freqHz: 6500,
            q: 2.0,
            gainDb: -1.5,
            filterType: 'Peaking',
            purpose: 'Sibilance',
          },
        ],
        recommendedPreGainDb: -1.5,
        source,
        fallbackReason: outcome === 'offline_fallback' ? 'simulated_remote_timeout' : null,
      };
      if (aiStore) {
        aiStore.lastError = null;
        aiStore.lastPeqSuggestion = suggestion;
        aiStore.lastConnectionTest = {
          ok: outcome === 'success',
          latencyMs: outcome === 'success' ? 248 : 0,
          modelEcho: outcome === 'success' ? `${providerKind}-sim` : 'mm3a-rule-v1',
          message: outcome === 'success' ? 'Simulated OK' : 'Fallback to offline rule',
        };
      }
      return { outcome, providerKind, source, bandCount: suggestion.bands.length };
    }

    const errorMap: Record<
      Exclude<DevAiSimulationOutcome, 'success' | 'offline_fallback'>,
      CommandError
    > = {
      rate_limit_429: {
        code: 'TRANSPORT_IO',
        message: `[Dev Lab · ${providerKind}] HTTP 429 Too Many Requests`,
        recoverable: true,
        details: { httpStatus: 429, providerKind, reason: 'ai_rate_limited', simulated: true },
      },
      timeout: {
        code: 'TRANSPORT_IO',
        message: `[Dev Lab · ${providerKind}] Request timed out after 15000 ms`,
        recoverable: true,
        details: { providerKind, reason: 'ai_request_timeout', simulated: true },
      },
      unauthorized_401: {
        code: 'INVALID_ARGS',
        message: `[Dev Lab · ${providerKind}] HTTP 401 Unauthorized (key rejected)`,
        recoverable: true,
        details: { httpStatus: 401, providerKind, reason: 'ai_unauthorized', simulated: true },
      },
    };
    const err = errorMap[outcome];
    if (aiStore) {
      aiStore.lastError = err;
      aiStore.lastConnectionTest = {
        ok: false,
        latencyMs: outcome === 'timeout' ? 15_000 : 180,
        modelEcho: null,
        message: err.message,
      };
    }
    return { outcome, providerKind, error: err };
  }

  private applyCommunityBoundary(state: DevCommunityBoundaryState): Record<string, unknown> {
    const deviceStore = this.bindings.deviceStore;
    if (!deviceStore) return { state };

    switch (state) {
      case 'ok':
        deviceStore.communityError = null;
        deviceStore.communityAuthError = null;
        return { state };
      case 'empty':
        deviceStore.communityError = null;
        deviceStore.communityPresets = [];
        return { state, presetsCount: 0 };
      case 'api_error':
        deviceStore.communityError = structuredClone(COMMUNITY_SCENARIO_ERROR);
        return { state, error: deviceStore.communityError };
      case 'rate_limited':
        deviceStore.communityError = {
          code: 'TRANSPORT_IO',
          message: 'COMMUNITY_RATE_LIMITED: HTTP 429 (simulated)',
          recoverable: true,
          details: { scope: 'community', httpStatus: 429, reason: 'community_rate_limited' },
        };
        return { state, error: deviceStore.communityError };
      case 'auth_expired':
        deviceStore.communitySession = {
          ...deviceStore.communitySession,
          signedIn: false,
          expiresAtEpochSec: 0,
        };
        deviceStore.communityAuthError = {
          code: 'IDENTITY_REJECTED',
          message: 'Community session expired (simulated)',
          recoverable: true,
          details: { scope: 'community', reason: 'session_expired' },
        };
        return { state, error: deviceStore.communityAuthError };
    }
  }

  private async runStorageMaintenanceAction(
    mode: DevStorageActionMode,
  ): Promise<Record<string, unknown>> {
    const transport = this.bindings.deviceStore?.getTransport();

    if (mode === 'reset_prompts') {
      if (this.bindings.themeStore) {
        this.bindings.themeStore.notifications = {
          ...this.bindings.themeStore.notifications,
          trayMinimizeHintShown: false,
          lastGreetingNoticeKey: null,
        };
      }
      return { mode, trayMinimizeHintShown: false, lastGreetingNoticeKey: null };
    }

    let report: MaintenanceReportDto;
    if (mode === 'refresh') {
      report = transport?.storageGetMaintenanceReport
        ? await transport.storageGetMaintenanceReport()
        : createSyntheticMaintenanceReport(false);
    } else {
      const aggressive = mode === 'aggressive_gc';
      report = transport?.storageRunMaintenanceNow
        ? await transport.storageRunMaintenanceNow(aggressive)
        : createSyntheticMaintenanceReport(aggressive);
    }
    this.maintenanceReport = report;
    return { mode, report };
  }

  // ==========================================================================
  // 4. 运行时不变量自动体检器（runRuntimeInvariants）
  // ==========================================================================

  runRuntimeInvariants(options: RuntimeInvariantsOptions = {}): RuntimeInvariantsReport {
    const checkedAt = this.getEffectiveNow().toISOString();
    const doc =
      options.doc !== undefined ? options.doc : typeof document !== 'undefined' ? document : null;
    const checks: RuntimeInvariantCheck[] = [];

    // Check 1: 0 未捕获 console error / rejection 计数
    const harnessErrors =
      typeof window !== 'undefined' && window.__MM3A_DEV__
        ? window.__MM3A_DEV__.getErrors().filter((e) => e.kind !== 'console_warn').length
        : 0;
    const errorCount =
      options.errorCountOverride !== undefined
        ? Math.max(0, options.errorCountOverride)
        : this.uncaughtErrorCount + harnessErrors;
    checks.push({
      id: 'console_and_rejection_errors',
      status: errorCount === 0 ? 'PASS' : 'FAIL',
      message:
        errorCount === 0
          ? '0 uncaught errors or console.error entries detected'
          : `Detected ${errorCount} uncaught error / console.error entries`,
      details: {
        errorCount,
        localUncaughtCount: this.uncaughtErrorCount,
        harnessErrorCount: harnessErrors,
      },
    });

    // Check 2: 0 水平溢出（documentElement.scrollWidth <= window.innerWidth）
    const viewportWidth =
      options.viewportOverride?.innerWidth ??
      (typeof window !== 'undefined' ? window.innerWidth : 0);
    const viewportHeight =
      options.viewportOverride?.innerHeight ??
      (typeof window !== 'undefined' ? window.innerHeight : 0);
    const scrollWidth =
      options.viewportOverride?.scrollWidth ?? doc?.documentElement?.scrollWidth ?? 0;
    const overflowPx = viewportWidth > 0 ? Math.max(0, scrollWidth - viewportWidth) : 0;
    const noHorizontalOverflow = viewportWidth === 0 || scrollWidth <= viewportWidth;
    checks.push({
      id: 'horizontal_overflow',
      status: noHorizontalOverflow ? 'PASS' : 'FAIL',
      message: noHorizontalOverflow
        ? `No horizontal overflow (scrollWidth=${scrollWidth}px <= innerWidth=${viewportWidth}px)`
        : `Horizontal overflow detected (+${overflowPx}px: scrollWidth=${scrollWidth}px > innerWidth=${viewportWidth}px)`,
      details: { viewportWidth, scrollWidth, overflowPx },
    });

    // Check 3: window.localStorage 键审计（仅允许 mm3a-studio:boot-hint）
    const storageKeys = options.storageKeysProvider
      ? [...options.storageKeysProvider()]
      : readBrowserLocalStorageKeys();
    const unexpectedKeys = storageKeys.filter((k) => k !== BOOT_HINT_STORAGE_KEY);
    checks.push({
      id: 'local_storage_audit',
      status: unexpectedKeys.length === 0 ? 'PASS' : 'FAIL',
      message:
        unexpectedKeys.length === 0
          ? `Storage key hygiene OK (${storageKeys.length} key${storageKeys.length === 1 ? '' : 's'}, allowlist-only)`
          : `Found ${unexpectedKeys.length} disallowed localStorage business key(s): ${unexpectedKeys.join(', ')}`,
      details: {
        allowedKey: BOOT_HINT_STORAGE_KEY,
        foundKeys: storageKeys,
        unexpectedKeys,
      },
    });

    // Check 4: DOM 文本/属性与最近追踪快照零明文密钥模式泄漏审计
    const secretHits: SecretLeakHit[] = [];
    if (doc?.body) {
      const bodyText = doc.body.textContent ?? '';
      secretHits.push(...detectPlaintextSecrets(bodyText, 'dom:body.textContent'));
      const elements = doc.body.querySelectorAll('*');
      const inspectLimit = Math.min(elements.length, 600);
      for (let i = 0; i < inspectLimit; i += 1) {
        const el = elements[i];
        const attrs = el.attributes;
        for (let j = 0; j < attrs.length; j += 1) {
          const attr = attrs[j];
          if (attr.value && attr.value.length >= 8) {
            secretHits.push(
              ...detectPlaintextSecrets(
                attr.value,
                `dom:${el.tagName.toLowerCase()}[${attr.name}]`,
              ),
            );
          }
        }
        if ('value' in el && typeof (el as HTMLInputElement).value === 'string') {
          const val = (el as HTMLInputElement).value;
          if (val.length >= 8) {
            secretHits.push(
              ...detectPlaintextSecrets(val, `dom:${el.tagName.toLowerCase()}.value`),
            );
          }
        }
      }
    }

    secretHits.push(...scanObjectForSecrets(this.recentEvents, 'engine.recentEvents'));
    if (options.extraPayloads) {
      for (let i = 0; i < options.extraPayloads.length; i += 1) {
        secretHits.push(...scanObjectForSecrets(options.extraPayloads[i], `extraPayloads[${i}]`));
      }
    }

    const dedupedHits = secretHits.slice(0, 20);
    checks.push({
      id: 'secret_leak_audit',
      status: dedupedHits.length === 0 ? 'PASS' : 'FAIL',
      message:
        dedupedHits.length === 0
          ? 'Zero plaintext API key / Bearer token patterns detected in DOM & traces'
          : `Detected ${dedupedHits.length} potential plaintext secret pattern leak(s)`,
      details: {
        leakCount: dedupedHits.length,
        hits: dedupedHits,
      },
    });

    // Check 5: 顶栏与主容器几何摘要
    const headerRect = doc ? toLayoutBoxSummary(doc.querySelector('header')) : null;
    const mainRect = doc ? toLayoutBoxSummary(doc.querySelector('main')) : null;
    const headerOverflows =
      viewportWidth > 0 && headerRect !== null && headerRect.right > viewportWidth + 1;
    const mainOverflows =
      viewportWidth > 0 && mainRect !== null && mainRect.right > viewportWidth + 1;
    const geometryOk = !headerOverflows && !mainOverflows;
    checks.push({
      id: 'layout_geometry_summary',
      status: geometryOk ? 'PASS' : 'FAIL',
      message: geometryOk
        ? `Header/Main geometry healthy (viewport ${viewportWidth}x${viewportHeight})`
        : 'Header or Main container right edge exceeds viewport width',
      details: {
        viewportWidth,
        viewportHeight,
        headerRect,
        mainRect,
      },
    });

    const failCount = checks.filter((c) => c.status === 'FAIL').length;
    const passCount = checks.length - failCount;
    const report: RuntimeInvariantsReport = {
      ok: failCount === 0,
      status: failCount === 0 ? 'PASS' : 'FAIL',
      checkedAt,
      passCount,
      failCount,
      checks,
      geometry: {
        viewportWidth,
        viewportHeight,
        scrollWidth,
        headerRect,
        mainRect,
      },
    };

    this.lastInvariantsReport = report;
    this.recordEvent(
      'invariant',
      'run_runtime_invariants',
      `Runtime invariants: ${report.status} (${passCount}/${checks.length})`,
      { status: report.status, failCount },
    );
    return report;
  }

  // ==========================================================================
  // 一键还原与生命周期清理
  // ==========================================================================

  resetAll(): DevLabStateSummary {
    this.stopVuGenerator();
    this.clockOverrideMs = null;
    this.clockPresetId = null;
    this.track = 'V2Full';
    this.transportMode = 'usb';
    this.online = true;
    this.peqBandCount = 8;
    this.platformPreset = null;
    this.platformOverride = null;
    this.festivalOverride = null;
    this.ambientEffect = 'off';
    this.ambientIntensity = 'balanced';
    this.virtualVuLevel = null;
    this.otaDryRunPhase = 'idle';
    this.otaDryRunBlocksSent = 0;
    this.reducedMotionOverride = null;
    this.themeOverride = null;
    this.systemSchemeOverride = null;
    this.mascotExpressionOverride = null;
    this.mascotPoseOverride = null;
    this.popoverDebugVisible = false;
    this.safeAreaGridEnabled = false;
    this.uncaughtErrorCount = 0;

    this.applyReducedMotionAttribute(null);
    this.bindings.ambientStore?.setPreviewFestivalOverride(null);
    this.bindings.ambientStore?.setEffect('off');
    this.bindings.ambientStore?.refreshClock(new Date());
    this.bindings.deviceStore?.clearError();
    this.bindings.deviceStore?.clearCommunityAuthError();
    this.bindings.otaStore?.syncOtaStatus(buildDryRunOtaStatus('idle', 0));
    if (this.bindings.otaStore) {
      this.bindings.otaStore.preflight = null;
    }
    this.bindings.aiStore?.clearError();

    const { mock, tracing } = unwrapMockAndTracing(this.bindings.deviceStore);
    tracing?.clearInjectedErrors();
    mock?.clearInjectedErrors();

    this.applyDeviceSnapshotOverrides();
    const summary = this.captureStateSummary();
    this.recordEvent('reset', 'reset_all', 'Restored all Dev Lab overrides to defaults');
    return summary;
  }

  destroy(): void {
    this.stopVuGenerator();
    this.detachGlobalErrorCounters();
  }

  private recordEvent(
    kind: DevLabEventRecord['kind'],
    name: string,
    summary: string,
    payload?: unknown,
  ): void {
    const entry: DevLabEventRecord = {
      seq: this.eventSeq++,
      timestamp: this.getEffectiveNow().toISOString(),
      kind,
      name,
      summary: String(redactDebugPayload(summary)),
      ...(payload !== undefined ? { payload: redactDebugPayload(payload) } : {}),
    };
    const next = [entry, ...this.recentEvents];
    if (next.length > MAX_EVENT_HISTORY) {
      next.length = MAX_EVENT_HISTORY;
    }
    this.recentEvents = next;
  }
}

function isOtaDryRunPhase(value: string): value is DevOtaDryRunPhase {
  return (
    value === 'idle' ||
    value === 'preflight_failed' ||
    value === 'handshaking' ||
    value === 'streaming_50' ||
    value === 'streaming_99' ||
    value === 'final_ack_90_8b_ff' ||
    value === 'post_commit_hold' ||
    value === 'rollback_failed' ||
    value === 'completed'
  );
}

function computeStateDiff(
  before: DevLabStateSummary,
  after: DevLabStateSummary,
): DevLabDiffEntry[] {
  const diff: DevLabDiffEntry[] = [];
  const keys = Object.keys(after) as Array<keyof DevLabStateSummary>;
  for (const key of keys) {
    if (before[key] !== after[key]) {
      diff.push({
        field: key,
        before: before[key],
        after: after[key],
      });
    }
  }
  return diff;
}

/** 单例非生产调试引擎实例（仅在开发环境动态导入，生产构建 0 字节树摇隔离）。 */
export const devLabEngine = new DevLabEngine();
