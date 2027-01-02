import type { FirmwareTrack, InputSource } from './types';

export type BtAdvisorySeverity = 'warning' | 'info';

export type BtAdvisoryId =
  | 'bt_game_mode_and_multipoint'
  | 'bt_game_mode_and_ldac'
  | 'multipoint_and_usb_keepalive'
  | 'bt_game_mode_active'
  | 'multipoint_active';

export interface BtAdvisoryInput {
  connected: boolean;
  firmwareTrack: FirmwareTrack;
  inputSource: InputSource;
  isPureBle: boolean;
  btGameMode: boolean;
  multipointEnabled: boolean;
  usbKeepaliveEnabled: boolean;
  ldacEnabled: boolean;
}

export interface BtFeatureAdvisory {
  readonly id: BtAdvisoryId;
  readonly severity: BtAdvisorySeverity;
  readonly testId: string;
  /** 仅 `v2-full` / `v2-debug` 在低延迟与一拖二双开时自动提供 +40 ms 缓冲兜底（100/120 ms）。 */
  readonly hasAutoSafetyBufferFloor: boolean;
}

/**
 * 判断音箱当前是否处于「USB 有线播放且蓝牙待机休眠」状态（纯蓝牙链路除外）。
 * 此状态下不宜触发依赖活跃蓝牙协议栈的即时控制（如进入配对、清空列表或切换实时延迟模式）。
 */
export function isBtStandbyInUsbMode(
  input: Pick<BtAdvisoryInput, 'connected' | 'inputSource' | 'isPureBle' | 'usbKeepaliveEnabled'>,
): boolean {
  return (
    input.connected && !input.isPureBle && input.inputSource === 'Usb' && !input.usbKeepaliveEnabled
  );
}

/**
 * 固件是否会在「低延迟 + 一拖二」双开时自动将安全缓冲抬升 +40 ms（SBC 100 ms / AAC 120 ms）。
 */
export function hasBtComboSafetyBufferFloor(track: FirmwareTrack): boolean {
  return track === 'V2Full' || track === 'V2Debug';
}

/**
 * 纯函数 SSOT：根据当前蓝牙高级开关状态与固件轨道，派生有序的组合风险提示与单项激活提醒。
 *
 * 优先级约定：
 * 1. `warning` 高风险组合优先于 `info` 提醒；
 * 2. 当更具体的组合提示已激活时，自动收敛对应的单项提示，避免重复噪声；
 * 3. 设备离线或全部风险开关关闭时返回空数组，保持界面零冗余占位。
 */
export function deriveBluetoothFeatureAdvisories(input: BtAdvisoryInput): BtFeatureAdvisory[] {
  if (!input.connected) return [];

  const { btGameMode, multipointEnabled, usbKeepaliveEnabled, ldacEnabled, firmwareTrack } = input;
  const hasFloor = hasBtComboSafetyBufferFloor(firmwareTrack);
  const warnings: BtFeatureAdvisory[] = [];
  const infos: BtFeatureAdvisory[] = [];

  if (btGameMode && multipointEnabled) {
    warnings.push({
      id: 'bt_game_mode_and_multipoint',
      severity: 'warning',
      testId: 'bt-game-multipoint-warning',
      hasAutoSafetyBufferFloor: hasFloor,
    });
  }

  if (btGameMode && ldacEnabled) {
    warnings.push({
      id: 'bt_game_mode_and_ldac',
      severity: 'warning',
      testId: 'bt-ldac-low-latency-notice',
      hasAutoSafetyBufferFloor: false,
    });
  }

  if (multipointEnabled && usbKeepaliveEnabled) {
    infos.push({
      id: 'multipoint_and_usb_keepalive',
      severity: 'info',
      testId: 'bt-multipoint-usb-keepalive-notice',
      hasAutoSafetyBufferFloor: false,
    });
  }

  if (btGameMode && !multipointEnabled && !ldacEnabled) {
    infos.push({
      id: 'bt_game_mode_active',
      severity: 'info',
      testId: 'bt-game-mode-active-notice',
      hasAutoSafetyBufferFloor: false,
    });
  }

  if (multipointEnabled && !btGameMode && !usbKeepaliveEnabled) {
    infos.push({
      id: 'multipoint_active',
      severity: 'info',
      testId: 'bt-multipoint-active-notice',
      hasAutoSafetyBufferFloor: false,
    });
  }

  return [...warnings, ...infos];
}
