import type { Messages } from '../../types';

export const errors = {
  byCode: {
    INVALID_ARGS: 'Parameter is outside the protocol boundary',
    DEVICE_NOT_FOUND: 'No connected MOONDROP MM3A device found',
    IDENTITY_REJECTED: 'Fail-Closed device identity verification failed; access rejected',
    FLASH_PROTECTION_BLOCKED: 'ADR-002 SPI NOR Flash wear guard blocked high-frequency write',
    UNSUPPORTED_CAPABILITY: 'Feature is not supported by the active firmware track',
    PROTOCOL_ERROR: 'Device protocol validation error',
    FOT_VALIDATION_FAILED: '.fot firmware container safety verification failed',
    OTA_PREFLIGHT_FAILED: 'BLE FF15 OTA preflight safety check failed',
    TRANSPORT_IO: 'Device transport I/O error or timeout',
    DAEMON_UNAVAILABLE: 'Local mm3a-daemon service is unavailable',
    INTERNAL_ERROR: 'Internal application state or IPC error',
  },
  features: {
    input_source_switch: 'Input source switching',
    lr_reverse: 'L/R channel swap',
    auto_sleep: 'Dynamic auto sleep',
    led_rgb_dimming: '24-bit WS2812B dimming & custom RGB',
    lr_balance: 'Fine L/R balance',
    mono_downmix: 'Mono monitor downmix',
    boot_default_input: 'Power-on default input persistence',
    bt_advanced_ctrl: 'v2.1 Bluetooth pairing & PDL controls',
    bt_multipoint_labs: 'Bluetooth Multipoint Labs toggle',
    acm_i2c_debug: 'Guarded Dual ACM8625S I2C debug',
    debug_ram_snapshot: 'Read-only RAM / NVRAM diagnostic snapshot',
  },
  byReason: {
    flash_wear_guard:
      'High-frequency HID 0x23 (PRE_GAIN) writes on stock 1.2.5 wear out the non-replaceable internal SPI NOR Flash (ADR-002). Upgrade to v2-lite / v2-full.',
    unsupported_capability: (featureLabel: string, currentTrack: string, requiredTrack: string) =>
      `Active firmware track (${currentTrack}) does not support "${featureLabel}". Upgrade to ${requiredTrack}.`,
    peq_band_index_out_of_range: (index: string, bandCount: string) =>
      `PEQ band index out of range: expected 0..${bandCount}, got ${index}.`,
    peq_freq_out_of_range: (freqHz: string, minHz: string, maxHz: string) =>
      `PEQ center frequency out of range: must be within ${minHz}–${maxHz} Hz, got ${freqHz} Hz.`,
    peq_q_out_of_range: (q: string, minQ: string, maxQ: string) =>
      `PEQ Q factor out of range: must be within ${minQ}–${maxQ}, got ${q}.`,
    peq_gain_out_of_range: (gainDb: string, minDb: string, maxDb: string) =>
      `PEQ band gain out of range: must be within ${minDb} to ${maxDb} dB, got ${gainDb} dB.`,
    pre_gain_out_of_range: (preGainDb: string, minDb: string, maxDb: string) =>
      `PRE_GAIN must stay strictly within [${minDb}, ${maxDb}] dB (positive gain forbidden by Erratum E-07), got ${preGainDb} dB.`,
    master_volume_out_of_range: (volume: string, max: string) =>
      `Master volume step out of range: must be within 0–${max}, got ${volume}.`,
    auto_sleep_timeout_out_of_range: (timeoutSec: string, minSec: string, maxSec: string) =>
      `Auto-sleep timeout must be 0 (stock default) or ${minSec}–${maxSec} seconds, got ${timeoutSec}s.`,
    peq_band_count_invalid: (actualCount: string, expectedCount: string) =>
      `Atomic PEQ batch write requires exactly ${expectedCount} bands, got ${actualCount}.`,
    peq_band_index_duplicate: (duplicateIndex: string) =>
      `Duplicate PEQ band index detected: Band #${duplicateIndex}. Indices 0..7 must be unique.`,
    peq_bands_invalid: (detail: string) => `PEQ band set validation failed: ${detail}`,
    forbidden_command: (cmd: string) =>
      `Security guardrail permanently blocked forbidden command ${cmd} (wired OTA or unconfirmed dangerous bypass).`,
    lr_balance_out_of_range: (balanceDb: string, minDb: string, maxDb: string) =>
      `Fine L/R balance must stay within [${minDb}, +${maxDb}] dB, got ${balanceDb} dB.`,
    hid_not_connected: 'USB HID 0x4B device is not connected. Check the cable and try again.',
    ble_not_connected:
      'BLE GATT peripheral is not connected. Ensure Bluetooth is active and in range.',
    no_transport:
      'No active transport (USB HID or BLE) is attached yet. Waiting for device connection.',
    mislabeled_qualcomm_e10: (sizeFormatted: string) =>
      `Blocked mislabeled Qualcomm APPUHDR5 binary (${sizeFormatted} B, Erratum E-10: not a Bluetrum MM3A image).`,
    invalid_size: (actualFormatted: string, expectedFormatted: string) =>
      `Invalid .fot container size: got ${actualFormatted} B, expected exact ${expectedFormatted} B.`,
    invalid_magic: 'Invalid .fot header magic (missing Bluetrum FOT\\0 signature).',
    invalid_product_id: (actualPid: string, expectedPid: string) =>
      `ROM Product ID mismatch: got ${actualPid}, expected MM3A ${expectedPid}.`,
    crc_mismatch: 'Firmware container or frame CRC check failed. Re-download and verify integrity.',
    manifest_rejected: (version: string) =>
      `Firmware entry (version ${version}) matched the security baseline blocklist and was rejected.`,
    identity_rejected:
      'Device VID/PID or BLE service signature failed Fail-Closed verification; access denied.',
    stale_generation: (expected: string, current: string) =>
      `Device session generation expired (expected ${expected}, current ${current}). Reconnect to continue.`,
    hid_command_collision: (expectedCmd: string, actualCmd: string) =>
      `USB HID 0x4B response collision (expected ${expectedCmd}, got ${actualCmd}). Close browser WebHID or other controllers and retry.`,
    readback_mismatch: (field: string, expected: string, actual: string) =>
      `Post-write readback mismatch on field ${field}: expected ${expected}, got ${actual}.`,
    ble_timeout: (operation: string, timeoutMs: string) =>
      `Timed out waiting for BLE ${operation} response (${timeoutMs} ms).`,
    ota_preflight_failed:
      'BLE FF15 OTA preflight failed. Verify Bluetooth mode, unplugged USB-C cable and stable AC power.',
    multipoint_ldac_mutex:
      'Enabling Bluetooth Multipoint Labs requires acknowledging Labs risk and automatically disabling Sony LDAC to prevent A2DP buffer overflow.',
    dangerous_confirm_required:
      'High-risk command HID 0x05 clears Bluetooth pairings and immediately powers off the speaker (Erratum E-11); explicit double confirmation is required.',
    autoeq_insufficient_points:
      'AutoEQ requires at least 2 valid (freq Hz, SPL dB) measurement points. Check your CSV / REW data.',
    apo_empty_document: 'No valid Equalizer APO / REW Filter or Preamp lines found in text.',
    community_credentials_required: 'Account and password or verification code are required.',
    community_auth_required: 'Sign in to MOONDROP Hub before publishing a preset.',
  },
  fallbackWithDetail: (baseMessage: string, technicalDetail: string) =>
    `${baseMessage} (${technicalDetail})`,
} satisfies Messages['errors'];
