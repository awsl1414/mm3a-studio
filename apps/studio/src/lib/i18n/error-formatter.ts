import { FOT_CONSTANTS, LR_BALANCE_LIMITS, PEQ_LIMITS, SLEEP_UI_LIMITS } from '../constants';
import type { CommandError, FirmwareTrack } from '../types';
import type { Messages, StudioLocale } from './types';

function formatNum(value: unknown, locale: StudioLocale, fallback: string): string {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return new Intl.NumberFormat(locale).format(value);
  }
  if (typeof value === 'string' && value.length > 0) {
    return value;
  }
  return fallback;
}

function asString(value: unknown, fallback: string): string {
  return typeof value === 'string' && value.length > 0 ? value : fallback;
}

function resolveFeatureLabel(featureKey: unknown, m: Messages): string {
  if (typeof featureKey === 'string' && featureKey in m.errors.features) {
    return m.errors.features[featureKey as keyof Messages['errors']['features']];
  }
  return asString(featureKey, 'feature');
}

function resolveTrackLabel(trackKey: unknown, m: Messages): string {
  if (typeof trackKey === 'string' && trackKey in m.common.firmwareTracks) {
    return m.common.firmwareTracks[trackKey as FirmwareTrack].shortLabel;
  }
  return asString(trackKey, 'v2');
}

function extractActualCountFromMessage(message: string): number | undefined {
  const match =
    message.match(/(?:got|actual|provided|解析出|实际(?:传入)?|当前提供了?)\s*[:：=]?\s*(\d+)/i) ??
    message.match(/(\d+)\s*(?:bands|filters|个频段|段)/i);
  if (!match) return undefined;
  const parsed = Number(match[1]);
  return Number.isFinite(parsed) ? parsed : undefined;
}

/**
 * 将后端结构化 `CommandError`（`code + details.reason`）映射为当前语言的本地化文案；
 * 未覆盖的分支回退至 `errors.byCode[code]` 并保留原始技术信息，绝不吞错。
 */
export function formatCommandError(error: CommandError, m: Messages, locale: StudioLocale): string {
  const details = error.details ?? {};
  const reason = typeof details.reason === 'string' ? details.reason : undefined;
  const r = m.errors.byReason;

  switch (reason) {
    case 'flash_wear_guard':
      return r.flash_wear_guard;
    case 'unsupported_capability':
      return r.unsupported_capability(
        resolveFeatureLabel(details.feature, m),
        resolveTrackLabel(details.currentTrack, m),
        resolveTrackLabel(details.requiredTrack, m),
      );
    case 'peq_band_index_out_of_range':
      return r.peq_band_index_out_of_range(
        formatNum(details.index, locale, '?'),
        formatNum(details.bandCount, locale, String(PEQ_LIMITS.BAND_COUNT)),
      );
    case 'peq_freq_out_of_range':
      return r.peq_freq_out_of_range(
        formatNum(details.freqHz, locale, '?'),
        formatNum(details.minHz, locale, String(PEQ_LIMITS.FREQ_MIN)),
        formatNum(details.maxHz, locale, String(PEQ_LIMITS.FREQ_MAX)),
      );
    case 'peq_q_out_of_range':
      return r.peq_q_out_of_range(
        formatNum(details.q, locale, '?'),
        formatNum(details.minQ, locale, String(PEQ_LIMITS.Q_MIN)),
        formatNum(details.maxQ, locale, String(PEQ_LIMITS.Q_MAX)),
      );
    case 'peq_gain_out_of_range':
      return r.peq_gain_out_of_range(
        formatNum(details.gainDb, locale, '?'),
        formatNum(details.minDb, locale, String(PEQ_LIMITS.GAIN_MIN)),
        formatNum(details.maxDb, locale, String(PEQ_LIMITS.GAIN_MAX)),
      );
    case 'pre_gain_out_of_range':
      return r.pre_gain_out_of_range(
        formatNum(details.preGainDb, locale, '?'),
        formatNum(details.minDb, locale, String(PEQ_LIMITS.PRE_GAIN_MIN)),
        formatNum(details.maxDb, locale, String(PEQ_LIMITS.PRE_GAIN_MAX)),
      );
    case 'master_volume_out_of_range':
      return r.master_volume_out_of_range(
        formatNum(details.volume, locale, '?'),
        formatNum(details.max, locale, String(PEQ_LIMITS.MASTER_VOL_MAX)),
      );
    case 'auto_sleep_timeout_out_of_range':
      return r.auto_sleep_timeout_out_of_range(
        formatNum(details.timeoutSec, locale, '?'),
        formatNum(details.minSec, locale, String(SLEEP_UI_LIMITS.MIN_CUSTOM_SEC)),
        formatNum(details.maxSec, locale, String(SLEEP_UI_LIMITS.MAX_CUSTOM_SEC)),
      );
    case 'peq_band_count_invalid': {
      const actualRaw =
        details.actualCount ??
        details.actual_count ??
        details.count ??
        extractActualCountFromMessage(error.message);
      const expectedRaw =
        details.expectedCount ?? details.expected_count ?? details.maxBands ?? details.max_bands;
      return r.peq_band_count_invalid(
        formatNum(actualRaw, locale, '0'),
        formatNum(expectedRaw, locale, String(PEQ_LIMITS.BAND_COUNT)),
      );
    }
    case 'peq_band_index_duplicate':
      return r.peq_band_index_duplicate(formatNum(details.duplicateIndex, locale, '?'));
    case 'peq_bands_invalid':
      return r.peq_bands_invalid(asString(details.detail, error.message));
    case 'forbidden_command':
      return r.forbidden_command(asString(details.cmd, '0x??'));
    case 'lr_balance_out_of_range':
      return r.lr_balance_out_of_range(
        formatNum(details.balanceDb, locale, '?'),
        formatNum(details.minDb, locale, String(LR_BALANCE_LIMITS.MIN_DB)),
        formatNum(details.maxDb, locale, String(LR_BALANCE_LIMITS.MAX_DB)),
      );
    case 'hid_not_connected':
      return r.hid_not_connected;
    case 'ble_not_connected':
      return r.ble_not_connected;
    case 'no_transport':
      return r.no_transport;
    case 'mislabeled_qualcomm_e10':
      return r.mislabeled_qualcomm_e10(
        formatNum(
          details.sizeBytes,
          locale,
          new Intl.NumberFormat(locale).format(FOT_CONSTANTS.QUALCOMM_122_SIZE),
        ),
      );
    case 'invalid_size':
      return r.invalid_size(
        formatNum(details.actualBytes, locale, '?'),
        formatNum(
          details.expectedBytes,
          locale,
          new Intl.NumberFormat(locale).format(FOT_CONSTANTS.EXPECTED_SIZE),
        ),
      );
    case 'invalid_magic':
      return r.invalid_magic;
    case 'invalid_product_id':
      return r.invalid_product_id(
        asString(details.actualProductId, '?'),
        asString(
          details.expectedProductId,
          `0x${FOT_CONSTANTS.ROM_PRODUCT_ID.toString(16).toUpperCase().padStart(8, '0')}`,
        ),
      );
    case 'crc_mismatch':
      return r.crc_mismatch;
    case 'manifest_rejected':
      return r.manifest_rejected(asString(details.version, 'unknown'));
    case 'identity_rejected':
      return r.identity_rejected;
    case 'stale_generation':
      return r.stale_generation(
        formatNum(details.expected, locale, '?'),
        formatNum(details.current, locale, '?'),
      );
    case 'hid_command_collision':
      return r.hid_command_collision(
        asString(details.expectedCmd, '?'),
        asString(details.actualCmd, '?'),
      );
    case 'readback_mismatch':
      return r.readback_mismatch(
        asString(details.field, '?'),
        asString(details.expected, '?'),
        asString(details.actual, '?'),
      );
    case 'ble_timeout':
      return r.ble_timeout(
        asString(details.operation, 'BLE'),
        formatNum(details.timeoutMs, locale, '?'),
      );
    case 'ota_preflight_failed':
      return r.ota_preflight_failed;
    case 'ota_target_profile_mismatch':
      return r.ota_target_profile_mismatch(
        asString(details.targetProfile ?? details.selectedProfile, '?'),
        asString(details.detectedProfile, '?'),
      );
    case 'usb_still_connected':
      return r.usb_still_connected;
    case 'not_in_bluetooth_mode':
      return r.not_in_bluetooth_mode;
    case 'multipoint_ldac_mutex':
    case 'multipoint_ldac_conflict':
      return r.multipoint_ldac_mutex;
    case 'dangerous_confirm_required':
    case 'dangerous_action_unconfirmed':
      return r.dangerous_confirm_required;
    case 'acm_i2c_debug_guard':
    case 'acm8625s_debug_guard_blocked':
      return r.acm_i2c_debug_guard;
    case 'acm8625s_i2c_nack':
      return r.acm8625s_i2c_nack;
    case 'ble_guard_non_bt_rejected':
      return r.ble_guard_non_bt_rejected;
    case 'lr_reverse_temporary_requires_usb':
      return r.lr_reverse_temporary_requires_usb;
    case 'hid_debug_requires_usb':
      return r.hid_debug_requires_usb;
    case 'invalid_i2c_byte':
      return r.invalid_i2c_byte(asString(details.field, 'byte'), asString(details.value, '?'));
    case 'baseline_version_mismatch':
      return r.baseline_version_mismatch;
    case 'fot_io_error':
      return r.fot_io_error;
    case 'fot_validation_failed':
      return r.fot_validation_failed;
    case 'daemon_unavailable':
      return r.daemon_unavailable;
    case 'daemon_rpc_protocol_error':
      return r.daemon_rpc_protocol_error;
    case 'revision_conflict':
      return r.revision_conflict;
    case 'autoeq_insufficient_points':
      return r.autoeq_insufficient_points;
    case 'autoeq_invalid_max_boost':
      return r.autoeq_invalid_max_boost;
    case 'apo_empty_document':
      return r.apo_empty_document;
    case 'apo_parse_error':
      return r.apo_parse_error;
    case 'apo_unsupported_filter':
      return r.apo_unsupported_filter(asString(details.filterType, '?'));
    case 'community_credentials_required':
      return r.community_credentials_required;
    case 'community_auth_required':
      return r.community_auth_required;
    case 'community_invalid_credentials':
      return r.community_invalid_credentials;
    case 'community_username_exists':
      return r.community_username_exists;
    case 'community_email_exists':
      return r.community_email_exists;
    case 'community_account_disabled':
      return r.community_account_disabled;
    case 'community_code_expired':
      return r.community_code_expired;
    case 'community_code_invalid':
      return r.community_code_invalid;
    case 'community_account_not_found':
      return r.community_account_not_found;
    case 'community_phone_not_bound':
      return r.community_phone_not_bound;
    case 'community_phone_password_unsupported':
      return r.community_phone_password_unsupported;
    case 'community_open_web_failed':
      return r.community_open_web_failed;
    case 'community_code_login_unsupported':
      return r.community_code_login_unsupported;
    case 'community_invalid_args':
      return r.community_invalid_args;
    case 'community_network_error':
      return r.community_network_error;
    case 'community_rate_limited': {
      const retryAfter = details.retryAfterSecs;
      if (typeof retryAfter === 'number' && Number.isFinite(retryAfter) && retryAfter > 0) {
        return r.community_rate_limited_retry(formatNum(retryAfter, locale, '1'));
      }
      return r.community_rate_limited;
    }
    case 'community_server_error':
      return r.community_server_error(formatNum(details.status, locale, '500'));
    case 'community_not_found':
      return r.community_not_found;
    case 'community_forbidden':
      return r.community_forbidden;
    case 'community_http_status':
      return r.community_http_status(formatNum(details.status, locale, '?'));
    case 'community_decode_error':
      return r.community_decode_error;
    case 'community_api_error':
      return r.community_api_error(formatNum(details.apiCode, locale, '?'));
    case 'community_preset_not_found':
      return r.community_preset_not_found;
    case 'community_title_required':
      return r.community_title_required;
    case 'preview_disabled_in_production':
      return r.preview_disabled_in_production;
    case 'volume_step_delta_invalid':
      return r.volume_step_delta_invalid(
        formatNum(details.delta, locale, '?'),
        formatNum(details.maxDelta, locale, String(PEQ_LIMITS.MASTER_VOL_MAX)),
      );
    case 'switch_persistence_temporary_only':
      return r.switch_persistence_temporary_only;
    case 'switch_persistence_persistent_only':
      return r.switch_persistence_persistent_only;
    case 'hotkey_shortcut_empty':
      return r.hotkey_shortcut_empty;
    case 'hotkey_shortcut_conflict':
      return r.hotkey_shortcut_conflict(asString(details.shortcut, '?'));
    case 'scene_rule_process_hint_empty':
      return r.scene_rule_process_hint_empty;
    case 'transport_io':
      return r.transport_io;
    case 'protocol_error':
      return r.protocol_error;
    case 'internal_error':
      return r.internal_error;
    case 'linux_pkexec_unavailable':
      return r.linux_pkexec_unavailable;
    case 'linux_udev_install_failed':
      return r.linux_udev_install_failed;
    case 'invalid_custom_theme':
      return r.invalid_custom_theme;
    case 'ota_in_progress_blocked':
      return r.ota_in_progress_blocked;
    case 'app_update_network_failed':
      return r.app_update_network_failed;
    case 'app_update_rate_limited':
      return r.app_update_rate_limited;
    case 'app_update_decode_failed':
      return r.app_update_decode_failed;
    case 'app_update_url_rejected':
      return r.app_update_url_rejected;
    case 'app_update_signature_failed':
      return r.app_update_signature_failed;
    case 'app_update_unavailable':
      return r.app_update_unavailable;
    case 'app_update_in_progress':
      return r.app_update_in_progress;
    case 'app_update_not_ready':
      return r.app_update_not_ready;
    case 'app_update_open_url_failed':
      return r.app_update_open_url_failed;
    case 'mobile_auto_install_unsupported':
      return r.mobile_auto_install_unsupported;
    case 'managed_by_package_manager': {
      const sourceKey = typeof details.installSource === 'string' ? details.installSource : '';
      const managerNames = m.settings.appUpdate.packageManagers;
      const managerLabel =
        sourceKey === 'homebrew_cask' ||
        sourceKey === 'pacman' ||
        sourceKey === 'deb' ||
        sourceKey === 'rpm'
          ? managerNames[sourceKey].name
          : asString(details.installSource, 'package manager');
      const command =
        typeof details.packageManagerCommand === 'string' &&
        details.packageManagerCommand.trim().length > 0
          ? details.packageManagerCommand.trim()
          : undefined;
      return r.managed_by_package_manager(managerLabel, command);
    }
    default:
      break;
  }

  if (error.code === 'OTA_IN_PROGRESS_BLOCKED') {
    return r.ota_in_progress_blocked;
  }

  if (error.code === 'FLASH_PROTECTION_BLOCKED') {
    return r.flash_wear_guard;
  }
  if (error.code === 'UNSUPPORTED_CAPABILITY' && details.feature) {
    return r.unsupported_capability(
      resolveFeatureLabel(details.feature, m),
      resolveTrackLabel(details.currentTrack, m),
      resolveTrackLabel(details.requiredTrack, m),
    );
  }

  const base = m.errors.byCode[error.code] ?? m.errors.byCode.INTERNAL_ERROR;
  const raw = error.message.trim();
  if (raw.length > 0 && raw !== base) {
    return m.errors.fallbackWithDetail(base, raw);
  }
  return base;
}
