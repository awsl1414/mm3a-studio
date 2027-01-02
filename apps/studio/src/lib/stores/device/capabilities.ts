import { PEQ_LIMITS } from '../../constants';
import {
  type ExtendedPlatformCapabilities,
  parsePreviewPlatformQuery,
  resolveExtendedPlatformCapabilities,
} from '../../platform-registry';
import { isTauriRuntime } from '../../transport';
import type { DeviceCapabilities, PlatformCapabilities, StudioSnapshotDto } from '../../types';
import { isOtaPhaseActive } from '../ota-helpers';

export type StockVolumeNoticeKind = 'usb' | 'bluetooth' | 'other';

export interface DerivedDeviceFlags {
  isOtaLocked: boolean;
  flashWearOnPreGain: boolean;
  showStockFlashGuard: boolean;
  stockVolumeNoticeKind: StockVolumeNoticeKind;
  canReadMasterVolume: boolean;
  canSwitchInput: boolean;
  canControlMasterVolume: boolean;
  isV2LiteUacVolumeOnly: boolean;
  showLegacyV2VolumeHint: boolean;
  canControlAutoSleep: boolean;
  canControlOffTimer: boolean;
  isPureBleConnection: boolean;
  activeTransportLogLevel: 'USB' | 'BLE';
  canControlLedRgb: boolean;
  canControlLedBlackout: boolean;
  canControlBtGameMode: boolean;
  canControlBootConfig: boolean;
  canControlBalanceAndMono: boolean;
  canReverseLr: boolean;
  canUseBtAdvanced: boolean;
  canEditPeq: boolean;
  canWritePeqHardware: boolean;
  canSwitchEqPreset: boolean;
  canTogglePromptTone: boolean;
  canToggleLdac: boolean;
  canTriggerDangerPowerOff: boolean;
  isDebugTrack: boolean;
  canUseUsbDebug: boolean;
}

export function isAndroidTransportPending(
  platformOs: string,
  connected: boolean,
  isPreviewMode: boolean,
): boolean {
  return platformOs === 'android' && !connected && !isPreviewMode;
}

export function resolveStockVolumeNoticeKind(
  snapshot: Pick<StudioSnapshotDto, 'inputSource' | 'transportMode' | 'stream'>,
): StockVolumeNoticeKind {
  if (snapshot.inputSource === 'Bluetooth') return 'bluetooth';
  if (snapshot.inputSource === 'Usb') return 'usb';
  if (
    snapshot.inputSource === 'Aux' ||
    snapshot.inputSource === 'Optical' ||
    snapshot.inputSource === 'Coax'
  ) {
    return 'other';
  }
  const transport = snapshot.stream.transport.toLowerCase();
  if (transport === 'usb' || snapshot.transportMode === 'usb_hid') return 'usb';
  if (
    transport === 'ble' ||
    snapshot.transportMode === 'ble_gaia' ||
    snapshot.transportMode === 'ble_gatt' ||
    snapshot.transportMode === 'preview_ble_gatt'
  ) {
    return 'bluetooth';
  }
  return 'other';
}

export function deriveDeviceFlags(snapshot: StudioSnapshotDto): DerivedDeviceFlags {
  const isOtaLocked = isOtaPhaseActive(snapshot.ota.phase) || snapshot.ota.holdRemainingMs > 0;
  const isOnline = snapshot.connected;
  const canMutate = isOnline && !isOtaLocked;
  const caps: DeviceCapabilities = snapshot.capabilities;
  const hasWearBug = caps.has_stock_pre_gain_flash_wear_bug;
  const canControlOffTimer =
    canMutate &&
    snapshot.canControlOffTimer &&
    snapshot.transportMode !== 'ble_gaia' &&
    snapshot.transportMode !== 'ble_gatt' &&
    snapshot.transportMode !== 'preview_ble_gatt';
  const isPureBleConnection =
    isOnline &&
    (!snapshot.canControlOffTimer ||
      snapshot.transportMode === 'ble_gaia' ||
      snapshot.transportMode === 'ble_gatt' ||
      snapshot.transportMode === 'preview_ble_gatt');
  const canControlLedRgb = canMutate && (caps.supports_hid_led_rgb || caps.supports_ble_gaia_f31);
  const isDebugTrack = isOnline && snapshot.firmwareTrack === 'V2Debug';

  return {
    isOtaLocked,
    flashWearOnPreGain: hasWearBug,
    showStockFlashGuard: isOnline && hasWearBug,
    stockVolumeNoticeKind: resolveStockVolumeNoticeKind(snapshot),
    canReadMasterVolume:
      isOnline &&
      (caps.supports_hid_snapshot || caps.supports_hid_master_vol || caps.supports_ble_gaia_f31),
    canSwitchInput: canMutate && (caps.supports_hid_input_switch || caps.supports_ble_gaia_f23),
    canControlMasterVolume:
      canMutate && !hasWearBug && (caps.supports_hid_master_vol || caps.supports_ble_gaia_f31),
    isV2LiteUacVolumeOnly:
      isOnline &&
      !hasWearBug &&
      caps.supports_uac_master_vol &&
      !caps.supports_hid_master_vol &&
      !caps.supports_ble_gaia_f31,
    showLegacyV2VolumeHint:
      isOnline &&
      caps.supports_hid_master_vol &&
      snapshot.masterVolumeMax < PEQ_LIMITS.MASTER_VOL_MAX_FINE,
    canControlAutoSleep: canMutate && (caps.supports_hid_auto_sleep || caps.supports_ble_gaia_f31),
    canControlOffTimer,
    isPureBleConnection,
    activeTransportLogLevel: isPureBleConnection ? 'BLE' : 'USB',
    canControlLedRgb,
    canControlLedBlackout: canControlLedRgb,
    canControlBtGameMode: canControlLedRgb,
    canControlBootConfig:
      canMutate && (caps.supports_hid_boot_config || caps.supports_ble_gaia_f31),
    canControlBalanceAndMono:
      canMutate && (caps.supports_hid_master_vol || caps.supports_ble_gaia_f31),
    canReverseLr: canMutate && (caps.supports_hid_lr_reverse || caps.supports_ble_gaia_f30),
    canUseBtAdvanced: canMutate && (caps.supports_hid_snapshot || caps.supports_ble_gaia_f31),
    canEditPeq: isOnline,
    canWritePeqHardware:
      canMutate &&
      caps.max_peq_bands > 0 &&
      snapshot.transportMode !== 'disconnected' &&
      snapshot.transportMode !== 'powered_off',
    canSwitchEqPreset: canMutate,
    canTogglePromptTone: canMutate,
    canToggleLdac: canMutate && !snapshot.multipointEnabled,
    canTriggerDangerPowerOff: canMutate,
    isDebugTrack,
    canUseUsbDebug: isDebugTrack && !isPureBleConnection && !isOtaLocked,
  };
}

export function readInitialPreviewPlatformOverride(): ExtendedPlatformCapabilities | null {
  return import.meta.env.DEV || __MM3A_DEV_BUNDLE__ || !isTauriRuntime()
    ? parsePreviewPlatformQuery()
    : null;
}

export function resolveDeviceExtendedPlatform(
  rawPlatform: PlatformCapabilities,
): ExtendedPlatformCapabilities {
  return __MM3A_MOBILE_BUILD__
    ? resolveExtendedPlatformCapabilities({
        ...rawPlatform,
        formFactor: 'mobile',
        isMobile: true,
        supportsTray: false,
        supportsDesktopMascot: false,
        supportsGlobalShortcuts: false,
        supportsDaemonCli: false,
        supportsNativeGlass: false,
        supportsAmbientParticles: false,
        supportsDebugWorkbench: false,
        supportsOfflineFirmwareBuild: false,
      })
    : resolveExtendedPlatformCapabilities(rawPlatform);
}

export function decorateSnapshotWithPlatformOverride(
  incoming: StudioSnapshotDto,
  override: ExtendedPlatformCapabilities | null,
): StudioSnapshotDto {
  if (!override || (!(import.meta.env.DEV || __MM3A_DEV_BUNDLE__) && isTauriRuntime())) {
    return incoming;
  }
  return {
    ...incoming,
    platform: { ...override },
    ...(override.supportsUsbHid
      ? {}
      : {
          canControlOffTimer: false,
          transportMode: incoming.connected ? 'preview_ble_gatt' : incoming.transportMode,
        }),
  };
}
