import type { StudioTransport } from '../../transport';
import type {
  CommandError,
  OtaStatusDto,
  PeqBand,
  PlatformCapabilities,
  StereoVuTelemetry,
  StudioSnapshotDto,
  VisualPreferencesDto,
} from '../../types';
import type { CommunityStore } from '../community.svelte';
import type { DebugStore } from '../debug.svelte';
import type { LinuxUsbStore } from '../linux-usb.svelte';
import type { LogsStore } from '../logs.svelte';
import type { ToastStore } from '../toast.svelte';

export const KV_KEY_VOLUME_CONTROL_MODE = 'console.volume_control_mode';
export const KV_KEY_VOLUME_UNMUTE_ON_UP = 'console.volume_unmute_on_up';
export const KV_KEY_SWITCH_PERSISTENCE_MODES = 'console.switch_persistence_modes';
export const VOLUME_DELTA_NOTICE_TTL_MS = 2_800;
export const DISCONNECT_REFRESH_DEBOUNCE_MS = 150;
export const INPUT_SWITCH_INTENT_DEBOUNCE_MS = 200;
export const INPUT_SWITCH_QUEUE_REDEBOUNCE_MS = 120;
export const PURE_BLE_SWITCH_TAIL_WINDOW_MS = 2_000;
export const PURE_BLE_RETRY_BACKOFF_MS = 350;

const HARDWARE_LINK_ERROR_CODES = new Set<CommandError['code']>([
  'TRANSPORT_IO',
  'DEVICE_NOT_FOUND',
  'DAEMON_UNAVAILABLE',
  'IDENTITY_REJECTED',
  'PROTOCOL_ERROR',
]);

const NON_HARDWARE_LINK_REASONS = new Set<string>([
  'hid_debug_requires_usb',
  'acm_i2c_debug_guard',
  'acm8625s_debug_guard_blocked',
  'acm8625s_i2c_nack',
  'ble_guard_non_bt_rejected',
  'lr_reverse_temporary_requires_usb',
  'flash_wear_guard',
  'unsupported_capability',
  'dangerous_confirm_required',
  'dangerous_action_unconfirmed',
  'multipoint_ldac_mutex',
  'multipoint_ldac_conflict',
  'switch_handoff_pending',
]);

/** 判断命令错误是否来自后端主动切源交接宽限期（可恢复收敛态，非真实断连）。 */
export function isSwitchHandoffPendingError(err: CommandError | null): boolean {
  return (
    (typeof err?.details?.reason === 'string' ? err.details.reason : '') ===
    'switch_handoff_pending'
  );
}

/** 切源单飞循环中允许保留 queued 并继续收敛的可恢复错误原因。 */
export function isRecoverableInputSwitchReason(reason: string): boolean {
  return reason === 'ble_timeout' || reason === 'switch_handoff_pending';
}

export type VolumeControlMode = 'absolute' | 'relative';

export interface VolumeDeltaNotice {
  delta: number;
  resultVolume: number;
  ts: number;
}

export type DeviceContextResetReason = 'disconnected' | 'track_changed';

export interface DeviceStoreOptions {
  transport?: StudioTransport;
  logs: LogsStore;
  toast?: ToastStore;
  community?: CommunityStore;
  debug?: DebugStore;
  linuxUsb?: LinuxUsbStore;
  isExternalOtaLocked?: () => boolean;
  onPreferencesSynced?: (prefs: VisualPreferencesDto) => void;
  onOtaStatusSynced?: (ota: OtaStatusDto) => void;
  onSnapshotSynced?: (snapshot: StudioSnapshotDto) => void;
  onDeviceContextReset?: (reason: DeviceContextResetReason, snapshot: StudioSnapshotDto) => void;
}

export function isHardwareLinkError(err: CommandError | null): boolean {
  if (!err || !HARDWARE_LINK_ERROR_CODES.has(err.code)) return false;
  const reason = typeof err.details?.reason === 'string' ? err.details.reason : '';
  const scope = typeof err.details?.scope === 'string' ? err.details.scope : '';
  return !(
    scope === 'community' ||
    scope === 'ai' ||
    scope === 'debug' ||
    scope === 'validation' ||
    reason.startsWith('community_') ||
    reason.startsWith('ai_') ||
    NON_HARDWARE_LINK_REASONS.has(reason)
  );
}

export function shouldTriggerDisconnectRefresh(
  err: CommandError,
  isOnline: boolean,
  isPureBleConnection: boolean,
): boolean {
  if (!isOnline) return false;
  const reason = typeof err.details?.reason === 'string' ? err.details.reason : '';
  const scope = typeof err.details?.scope === 'string' ? err.details.scope : '';
  if (
    scope === 'community' ||
    reason.startsWith('community_') ||
    reason === 'ble_guard_non_bt_rejected' ||
    reason === 'acm8625s_i2c_nack' ||
    reason === 'ble_timeout' ||
    reason === 'switch_handoff_pending'
  ) {
    return false;
  }
  if (reason === 'hid_not_connected' && isPureBleConnection) return false;
  return (
    err.code === 'TRANSPORT_IO' ||
    err.code === 'DEVICE_NOT_FOUND' ||
    err.code === 'DAEMON_UNAVAILABLE'
  );
}

export function shallowRecordEqual<T extends object>(a: T, b: T): boolean {
  if (a === b) return true;
  const keysA = Object.keys(a) as Array<keyof T>;
  if (keysA.length !== Object.keys(b).length) return false;
  for (const key of keysA) {
    if (a[key] !== b[key]) return false;
  }
  return true;
}

export function vuEqual(a: StereoVuTelemetry | null, b: StereoVuTelemetry | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return shallowRecordEqual(a, b);
}

export function otaStatusEqual(a: OtaStatusDto, b: OtaStatusDto): boolean {
  return (
    a === b ||
    (a.phase === b.phase &&
      a.blocksSent === b.blocksSent &&
      a.totalBlocks === b.totalBlocks &&
      a.minPostCommitHoldMs === b.minPostCommitHoldMs &&
      a.holdRemainingMs === b.holdRemainingMs &&
      a.lastError === b.lastError)
  );
}

export function platformEqual(a: PlatformCapabilities, b: PlatformCapabilities): boolean {
  return shallowRecordEqual(a, b);
}

function peqBandsEqual(a: readonly PeqBand[], b: readonly PeqBand[]): boolean {
  if (a === b) return true;
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    const ba = a[i];
    const bb = b[i];
    if (
      ba.index !== bb.index ||
      ba.freq_hz !== bb.freq_hz ||
      ba.q !== bb.q ||
      ba.gain_db !== bb.gain_db ||
      ba.filter_type !== bb.filter_type
    ) {
      return false;
    }
  }
  return true;
}

export function visualPreferencesEqual(a: VisualPreferencesDto, b: VisualPreferencesDto): boolean {
  if (a === b) return true;
  if (
    a.theme !== b.theme ||
    a.appearanceMode !== b.appearanceMode ||
    a.locale !== b.locale ||
    (a.activeThemeId ?? null) !== (b.activeThemeId ?? null) ||
    a.overdriveUnlocked !== b.overdriveUnlocked ||
    a.pureMonitorMode !== b.pureMonitorMode ||
    a.minimizeToTray !== b.minimizeToTray ||
    a.launchAtLogin !== b.launchAtLogin ||
    a.autoReconnectOnWake !== b.autoReconnectOnWake ||
    a.popoverPinned !== b.popoverPinned ||
    a.popoverAutoHideOnBlur !== b.popoverAutoHideOnBlur ||
    a.ambientEffect !== b.ambientEffect ||
    a.ambientEffectIntensity !== b.ambientEffectIntensity ||
    a.festiveEasterEggsEnabled !== b.festiveEasterEggsEnabled ||
    a.glassMode !== b.glassMode ||
    a.glassIntensity !== b.glassIntensity
  ) {
    return false;
  }
  const na = a.notifications;
  const nb = b.notifications;
  if (
    Boolean(na) !== Boolean(nb) ||
    (na &&
      nb &&
      (na.enabled !== nb.enabled ||
        na.trayMinimizeHintShown !== nb.trayMinimizeHintShown ||
        (na.lastGreetingNoticeKey ?? null) !== (nb.lastGreetingNoticeKey ?? null) ||
        !shallowRecordEqual(na.categories, nb.categories)))
  ) {
    return false;
  }
  const ua = a.appUpdate;
  const ub = b.appUpdate;
  if (
    Boolean(ua) !== Boolean(ub) ||
    (ua &&
      ub &&
      (ua.autoCheckOnStartup !== ub.autoCheckOnStartup ||
        ua.includePrereleases !== ub.includePrereleases ||
        (ua.skippedVersion ?? null) !== (ub.skippedVersion ?? null)))
  ) {
    return false;
  }
  const ca = a.customThemes ?? [];
  const cb = b.customThemes ?? [];
  if (ca.length !== cb.length) return false;
  for (let i = 0; i < ca.length; i += 1) {
    const ta = ca[i];
    const tb = cb[i];
    if (
      ta.id !== tb.id ||
      ta.name !== tb.name ||
      !shallowRecordEqual(ta.variants.light, tb.variants.light) ||
      !shallowRecordEqual(ta.variants.dark, tb.variants.dark)
    ) {
      return false;
    }
  }
  return true;
}

export function deviceFieldsEqual(a: StudioSnapshotDto, b: StudioSnapshotDto): boolean {
  return (
    a === b ||
    (a.connected === b.connected &&
      a.connectionPhase === b.connectionPhase &&
      (a.discoveryHint ?? null) === (b.discoveryHint ?? null) &&
      a.transportMode === b.transportMode &&
      a.canControlOffTimer === b.canControlOffTimer &&
      a.deviceName === b.deviceName &&
      a.firmwareVersion === b.firmwareVersion &&
      a.firmwareTrack === b.firmwareTrack &&
      a.inputSource === b.inputSource &&
      a.masterVolume === b.masterVolume &&
      a.masterVolumeMax === b.masterVolumeMax &&
      a.volumeDb === b.volumeDb &&
      a.muted === b.muted &&
      a.lrReverse === b.lrReverse &&
      a.lrBalanceDb === b.lrBalanceDb &&
      a.monoDownmix === b.monoDownmix &&
      a.btGameMode === b.btGameMode &&
      a.eqPreset === b.eqPreset &&
      a.preGainDb === b.preGainDb &&
      a.ldacEnabled === b.ldacEnabled &&
      a.multipointEnabled === b.multipointEnabled &&
      a.promptToneMuted === b.promptToneMuted &&
      shallowRecordEqual(a.capabilities, b.capabilities) &&
      shallowRecordEqual(a.firmwareUpdate, b.firmwareUpdate) &&
      platformEqual(a.platform, b.platform) &&
      peqBandsEqual(a.peqBands, b.peqBands) &&
      shallowRecordEqual(a.led, b.led) &&
      shallowRecordEqual(a.sleep, b.sleep) &&
      shallowRecordEqual(a.bootConfig, b.bootConfig) &&
      shallowRecordEqual(a.stream, b.stream) &&
      shallowRecordEqual(a.diagnostics, b.diagnostics))
  );
}
