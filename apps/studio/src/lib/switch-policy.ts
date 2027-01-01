/**
 * 开关「临时生效 vs 持久保存」前端策略元数据（唯一真相源对齐 `mm3a_protocol::switch_persistence_policy_for_track`）。
 *
 * Firmware-Capability-First：
 * - `dual_mode`：用户可按需选择「临时生效（断电恢复）」或「持久保存（开机保持）」；
 * - `temporary_only`：强制仅临时生效（单声道监听、倒计时关机、调试代理，以及原厂 `1.2.5` 的 `lr_reverse`），绝不提供持久开关；
 * - `persistent_only`：当前固件轨道仅支持持久保存（如 `v2-lite` 的 `lr_reverse`、`v2-lite`/原厂的 `prompt_tone_muted`）。
 */

import type { FirmwareTrack } from './types';

export type SwitchPersistenceMode = 'temporary' | 'persistent';

export type SwitchPersistencePolicy = 'dual_mode' | 'temporary_only' | 'persistent_only';

export type SwitchControlId =
  | 'lr_reverse'
  | 'auto_sleep'
  | 'led_state'
  | 'lr_balance'
  | 'prompt_tone_muted'
  | 'peq_profile'
  | 'bt_game_mode'
  | 'mono_downmix'
  | 'off_timer'
  | 'debug_proxy'
  | 'boot_default_input'
  | 'multipoint_labs'
  | 'master_volume';

export interface SwitchPolicyEntry {
  readonly id: SwitchControlId;
  readonly policy: SwitchPersistencePolicy;
  readonly defaultMode: SwitchPersistenceMode;
}

/** `v2-full` / `v2-debug` 完整能力视图下的开关策略表（按轨道派生请调用 `policyEntryForTrack`）。 */
export const SWITCH_POLICY_LIST: readonly SwitchPolicyEntry[] = [
  { id: 'lr_reverse', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'auto_sleep', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'led_state', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'lr_balance', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'prompt_tone_muted', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'peq_profile', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'bt_game_mode', policy: 'dual_mode', defaultMode: 'temporary' },
  { id: 'mono_downmix', policy: 'temporary_only', defaultMode: 'temporary' },
  { id: 'off_timer', policy: 'temporary_only', defaultMode: 'temporary' },
  { id: 'debug_proxy', policy: 'temporary_only', defaultMode: 'temporary' },
  { id: 'boot_default_input', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'multipoint_labs', policy: 'dual_mode', defaultMode: 'persistent' },
  { id: 'master_volume', policy: 'dual_mode', defaultMode: 'temporary' },
] as const;

export const SWITCH_PERSISTENCE_POLICIES: Readonly<Record<SwitchControlId, SwitchPolicyEntry>> =
  Object.fromEntries(SWITCH_POLICY_LIST.map((entry) => [entry.id, entry])) as Readonly<
    Record<SwitchControlId, SwitchPolicyEntry>
  >;

export interface SwitchPolicyOptions {
  /** 纯 BLE 无 USB HID 链路下，`v2-full+` 的 `lr_reverse` 走固件 `GAIA F30`（硬编码 persist=1），仅支持持久保存。 */
  readonly pureBle?: boolean;
}

/** 按当前真实固件轨道派生开关持久化策略（与 `mm3a_protocol::switch_persistence_policy_for_track` 1:1 对齐）。 */
export function policyEntryForTrack(
  id: SwitchControlId,
  track: FirmwareTrack = 'V2Full',
  options?: SwitchPolicyOptions,
): SwitchPolicyEntry {
  if (id === 'lr_reverse') {
    // 原厂 1.2.5 的 BLE GAIA F30 仅写 RAM 0x4E551（断电不保存），优先于 pureBle 判断。
    if (track === 'Stock125') {
      return { id, policy: 'temporary_only', defaultMode: 'temporary' };
    }
    if (track === 'V2Lite' || options?.pureBle) {
      return { id, policy: 'persistent_only', defaultMode: 'persistent' };
    }
    return SWITCH_PERSISTENCE_POLICIES[id];
  }
  if (id === 'prompt_tone_muted' && (track === 'Stock125' || track === 'V2Lite')) {
    return { id, policy: 'persistent_only', defaultMode: 'persistent' };
  }
  return SWITCH_PERSISTENCE_POLICIES[id];
}

export interface DisplaySwitchPolicyEntry extends SwitchPolicyEntry {
  /** 覆盖默认徽章语义（原厂 1.2.5 左右声道互换为纯内存临时生效，断电恢复）。 */
  readonly displayBadge?: 'session_only';
}

/**
 * 面向 UI 徽章与提示的展示策略派生（直接委派 SSOT `policyEntryForTrack`）。
 * 仅在原厂 1.2.5 左右声道互换下附带 `session_only` 徽章文案标识。
 */
export function displayPersistencePolicyForTrack(
  id: SwitchControlId,
  track: FirmwareTrack = 'V2Full',
  options?: SwitchPolicyOptions,
): DisplaySwitchPolicyEntry {
  const entry = policyEntryForTrack(id, track, options);
  if (id === 'lr_reverse' && track === 'Stock125') {
    return {
      ...entry,
      displayBadge: 'session_only',
    };
  }
  return entry;
}

/** 导出指定固件轨道下全部 13 项开关的完整策略表（与 Rust `switch_policy_table_for_track` 逐项 1:1 对齐）。 */
export function switchPolicyTableForTrack(
  track: FirmwareTrack,
  options?: SwitchPolicyOptions,
): SwitchPolicyEntry[] {
  return SWITCH_POLICY_LIST.map((entry) => policyEntryForTrack(entry.id, track, options));
}

export function createDefaultSwitchPersistenceModes(): Record<
  SwitchControlId,
  SwitchPersistenceMode
> {
  return Object.fromEntries(
    SWITCH_POLICY_LIST.map((entry) => [entry.id, entry.defaultMode]),
  ) as Record<SwitchControlId, SwitchPersistenceMode>;
}

export function isDualModeSwitch(id: SwitchControlId, track: FirmwareTrack = 'V2Full'): boolean {
  return policyEntryForTrack(id, track).policy === 'dual_mode';
}

export function isTemporaryOnlySwitch(
  id: SwitchControlId,
  track: FirmwareTrack = 'V2Full',
): boolean {
  return policyEntryForTrack(id, track).policy === 'temporary_only';
}

export function canUsePersistenceMode(
  id: SwitchControlId,
  mode: SwitchPersistenceMode,
  track: FirmwareTrack = 'V2Full',
  options?: SwitchPolicyOptions,
): boolean {
  const { policy } = policyEntryForTrack(id, track, options);
  if (policy === 'dual_mode') return true;
  if (policy === 'temporary_only') return mode === 'temporary';
  return mode === 'persistent';
}

export function resolveSwitchPersistenceMode(
  id: SwitchControlId,
  requested?: SwitchPersistenceMode,
  track: FirmwareTrack = 'V2Full',
  options?: SwitchPolicyOptions,
): SwitchPersistenceMode {
  const entry = policyEntryForTrack(id, track, options);
  if (!requested) return entry.defaultMode;
  if (canUsePersistenceMode(id, requested, track, options)) return requested;
  return entry.defaultMode;
}
