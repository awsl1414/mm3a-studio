import type { DeviceCapabilities, FirmwareTrack, FirmwareUpdateStatusDto } from './types';

const DEFAULT_MASTER_VOL_MAX = 16;

/** 与 `firmware/baselines/manifest.json::v2FirmwareRelease` 对齐的本机内置自定义固件修订元数据。 */
export const BUNDLED_V2_FIRMWARE_META = {
  BUILD_REV: 2,
  RELEASE_TAG: 'v2-r2',
  RELEASED_AT: '2027-01-02',
} as const;

export function createFirmwareUpdateStatus(
  connected: boolean,
  track: FirmwareTrack,
  installedBuildRev: number | null = null,
): FirmwareUpdateStatusDto {
  const bundledBuildRev = BUNDLED_V2_FIRMWARE_META.BUILD_REV;
  const bundledReleaseTag = BUNDLED_V2_FIRMWARE_META.RELEASE_TAG;
  const bundledReleasedAt = BUNDLED_V2_FIRMWARE_META.RELEASED_AT;

  if (!connected) {
    return {
      state: 'unknown_disconnected',
      updateAvailable: false,
      installedBuildRev: null,
      bundledBuildRev,
      bundledReleaseTag,
      bundledReleasedAt,
    };
  }
  if (track === 'Stock125') {
    return {
      state: 'stock_optional_upgrade',
      updateAvailable: false,
      installedBuildRev: null,
      bundledBuildRev,
      bundledReleaseTag,
      bundledReleasedAt,
    };
  }
  // 纯 BLE 非蓝牙背景态下跳过 F23 op 0x03 核验时 `installedBuildRev` 为 `null`，
  // 诚实标记为 `unverified_in_background` 且 `updateAvailable = false`，既不误报红点也不伪装已是最新。
  if (installedBuildRev === null) {
    return {
      state: 'unverified_in_background',
      updateAvailable: false,
      installedBuildRev: null,
      bundledBuildRev,
      bundledReleaseTag,
      bundledReleasedAt,
    };
  }
  const updateAvailable = installedBuildRev < bundledBuildRev;
  return {
    state: updateAvailable ? 'update_available' : 'up_to_date',
    updateAvailable,
    installedBuildRev,
    bundledBuildRev,
    bundledReleaseTag,
    bundledReleasedAt,
  };
}

export function capabilitiesForTrack(
  track: FirmwareTrack,
  masterVolMax: number = DEFAULT_MASTER_VOL_MAX,
): DeviceCapabilities {
  if (track === 'Stock125') {
    return {
      track,
      max_peq_bands: 8,
      master_vol_max: masterVolMax,
      firmware_build_rev: null,
      supports_uac_master_vol: false,
      supports_volatile_pre_gain: false,
      supports_explicit_flash_save: false,
      supports_hid_input_switch: false,
      supports_hid_lr_reverse: false,
      supports_hid_auto_sleep: false,
      supports_hid_master_vol: false,
      supports_hid_led_rgb: false,
      supports_hid_snapshot: false,
      supports_hid_boot_config: false,
      supports_ble_gaia_f5: true,
      supports_ble_gaia_f14: true,
      supports_ble_gaia_f16: true,
      supports_ble_gaia_f23: false,
      supports_ble_gaia_f24: true,
      supports_ble_gaia_f30: true,
      supports_ble_gaia_f31: false,
      supports_v2_ota_reboot_guard: false,
      has_stock_pre_gain_flash_wear_bug: true,
      has_stock_off_timer_readback_bug: true,
    };
  }
  if (track === 'V2Lite') {
    return {
      track,
      max_peq_bands: 8,
      master_vol_max: masterVolMax,
      firmware_build_rev: null,
      supports_uac_master_vol: true,
      supports_volatile_pre_gain: true,
      supports_explicit_flash_save: true,
      supports_hid_input_switch: true,
      supports_hid_lr_reverse: true,
      supports_hid_auto_sleep: false,
      supports_hid_master_vol: false,
      supports_hid_led_rgb: false,
      supports_hid_snapshot: false,
      supports_hid_boot_config: false,
      supports_ble_gaia_f5: true,
      supports_ble_gaia_f14: true,
      supports_ble_gaia_f16: true,
      supports_ble_gaia_f23: true,
      supports_ble_gaia_f24: true,
      supports_ble_gaia_f30: true,
      supports_ble_gaia_f31: false,
      supports_v2_ota_reboot_guard: true,
      has_stock_pre_gain_flash_wear_bug: false,
      has_stock_off_timer_readback_bug: true,
    };
  }
  return {
    track,
    max_peq_bands: 18,
    master_vol_max: masterVolMax,
    firmware_build_rev: null,
    supports_uac_master_vol: true,
    supports_volatile_pre_gain: true,
    supports_explicit_flash_save: true,
    supports_hid_input_switch: true,
    supports_hid_lr_reverse: true,
    supports_hid_auto_sleep: true,
    supports_hid_master_vol: true,
    supports_hid_led_rgb: true,
    supports_hid_snapshot: true,
    supports_hid_boot_config: true,
    supports_ble_gaia_f5: true,
    supports_ble_gaia_f14: true,
    supports_ble_gaia_f16: true,
    supports_ble_gaia_f23: true,
    supports_ble_gaia_f24: true,
    supports_ble_gaia_f30: true,
    supports_ble_gaia_f31: true,
    supports_v2_ota_reboot_guard: true,
    has_stock_pre_gain_flash_wear_bug: false,
    has_stock_off_timer_readback_bug: false,
  };
}
