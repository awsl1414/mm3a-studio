import type { Messages } from '../../types';

export const errors = {
  byCode: {
    INVALID_ARGS: 'Input parameter is outside the valid range',
    DEVICE_NOT_FOUND: 'No connected MOONDROP MM3A speaker found',
    IDENTITY_REJECTED: 'Device identity check failed; connection declined',
    FLASH_PROTECTION_BLOCKED:
      'Internal storage protection is active on stock firmware; high-frequency adjustment is disabled',
    UNSUPPORTED_CAPABILITY: 'This feature is not supported by the current firmware version',
    PROTOCOL_ERROR: 'Unexpected device response; action canceled',
    FOT_VALIDATION_FAILED: 'Firmware file verification failed; confirm the file is valid for MM3A',
    OTA_PREFLIGHT_FAILED: 'Wireless Bluetooth upgrade precheck failed',
    OTA_IN_PROGRESS_BLOCKED: 'Action paused while speaker wireless firmware upgrade is in progress',
    TRANSPORT_IO: 'Device connection error or timeout',
    DAEMON_UNAVAILABLE: 'Local background device service is unavailable',
    INTERNAL_ERROR: 'Internal application error; refresh and try again',
  },
  features: {
    input_source_switch: 'Input source switching',
    master_volume: 'In-app hardware master volume',
    lr_reverse: 'L/R channel swap',
    lr_reverse_temporary: 'Temporary L/R channel swap',
    auto_sleep: 'Dynamic auto sleep',
    led_rgb_dimming: 'Front indicator dimming & custom RGB',
    led_blackout: 'Night indicator blackout',
    lr_balance: 'Fine L/R balance',
    mono_downmix: 'Mono monitor downmix',
    boot_default_input: 'Power-on default input setting',
    bt_game_mode: 'Bluetooth low-latency game mode (60–80ms)',
    bt_advanced_ctrl: 'Bluetooth pairing & history management',
    bt_multipoint_labs: 'Bluetooth Multipoint toggle',
    vu_telemetry: 'Live stereo level & Bluetooth status metering',
    prompt_tone: 'Prompt tone mute control',
    ldac: 'Sony LDAC high-bitrate toggle',
    acm_i2c_debug: 'Amplifier register diagnostics',
    debug_ram_snapshot: 'Read-only status diagnostic snapshot',
  },
  byReason: {
    flash_wear_guard:
      'Stock 1.2.5 protects internal storage; use the speaker knob or upgrade to v2 for software volume.',
    unsupported_capability: (featureLabel: string, currentTrack: string, requiredTrack: string) =>
      `Current firmware (${currentTrack}) does not support "${featureLabel}". Upgrade to ${requiredTrack}.`,
    peq_band_index_out_of_range: (index: string, bandCount: string) =>
      `PEQ band index out of range: expected 0..${bandCount}, got ${index}.`,
    peq_freq_out_of_range: (freqHz: string, minHz: string, maxHz: string) =>
      `PEQ center frequency out of range: must be within ${minHz}–${maxHz} Hz, got ${freqHz} Hz.`,
    peq_q_out_of_range: (q: string, minQ: string, maxQ: string) =>
      `PEQ Q factor out of range: must be within ${minQ}–${maxQ}, got ${q}.`,
    peq_gain_out_of_range: (gainDb: string, minDb: string, maxDb: string) =>
      `PEQ band gain out of range: must be within ${minDb} to ${maxDb} dB, got ${gainDb} dB.`,
    pre_gain_out_of_range: (preGainDb: string, minDb: string, maxDb: string) =>
      `Pre-gain headroom must be within [${minDb}, ${maxDb}] dB (positive boost is disabled to prevent clipping), got ${preGainDb} dB.`,
    master_volume_out_of_range: (volume: string, max: string) =>
      `Master volume step out of range: must be within 0–${max}, got ${volume}.`,
    auto_sleep_timeout_out_of_range: (timeoutSec: string, minSec: string, maxSec: string) =>
      `Auto-sleep timeout must be 0 (stock default) or ${minSec}–${maxSec} seconds, got ${timeoutSec}s.`,
    peq_band_count_invalid: (actualCount: string, expectedCount: string) =>
      `This device supports up to ${expectedCount} EQ bands, got ${actualCount}.`,
    peq_band_index_duplicate: (duplicateIndex: string) =>
      `Duplicate PEQ band index detected: Band #${duplicateIndex}. Band indices must be unique.`,
    peq_bands_invalid: (detail: string) => `PEQ band validation failed: ${detail}`,
    forbidden_command: (cmd: string) =>
      `Safety policy blocked restricted command ${cmd}; this action is not permitted.`,
    lr_balance_out_of_range: (balanceDb: string, minDb: string, maxDb: string) =>
      `Fine L/R balance must stay within [${minDb}, +${maxDb}] dB, got ${balanceDb} dB.`,
    hid_not_connected: 'USB link disconnected. Check the cable and retry.',
    ble_not_connected: 'Bluetooth disconnected. Confirm Bluetooth is enabled and in range.',
    no_transport: 'No USB or Bluetooth connection detected. Connect the speaker and retry.',
    mislabeled_qualcomm_e10: (sizeFormatted: string) =>
      `Rejected incompatible firmware file (${sizeFormatted} bytes): this file is not intended for MOONDROP MM3A.`,
    invalid_size: (actualFormatted: string, expectedFormatted: string) =>
      `Firmware file size mismatch: got ${actualFormatted} bytes, expected ${expectedFormatted} bytes.`,
    invalid_magic: 'Invalid firmware format: missing valid MM3A firmware header.',
    invalid_product_id: (actualPid: string, expectedPid: string) =>
      `Firmware model identifier mismatch: got ${actualPid}, expected ${expectedPid}.`,
    crc_mismatch: 'Firmware integrity check failed. Re-download the file and verify integrity.',
    manifest_rejected: (version: string) =>
      `Firmware version ${version} is marked incompatible and was rejected.`,
    identity_rejected: 'Connected device did not pass MOONDROP MM3A identity verification.',
    stale_generation: (expected: string, current: string) =>
      `Device session expired (expected ${expected}, current ${current}). Reconnect and try again.`,
    hid_command_collision: (expectedCmd: string, actualCmd: string) =>
      `USB control response conflict (expected ${expectedCmd}, got ${actualCmd}). Close other apps or browser tabs controlling the speaker and retry.`,
    readback_mismatch: (field: string, expected: string, actual: string) =>
      `Device state verification mismatch on ${field}: expected ${expected}, got ${actual}. Refresh and retry.`,
    ble_timeout: (operation: string, timeoutMs: string) =>
      `Timed out waiting for Bluetooth ${operation} response (${timeoutMs} ms). Move closer and try again.`,
    ota_preflight_failed:
      'Wireless upgrade precheck failed. Verify Bluetooth mode, unplugged USB-C and steady AC power.',
    ota_target_profile_mismatch: (selectedProfile: string, detectedProfile: string) =>
      `Target (${selectedProfile}) does not match loaded firmware (${detectedProfile}); canceled.`,
    usb_still_connected: 'USB-C cable still connected. Unplug USB-C before wireless upgrade.',
    not_in_bluetooth_mode:
      'Speaker is not in Bluetooth mode. Switch to Bluetooth (solid blue LED) first.',
    multipoint_ldac_mutex: 'Confirm the experimental notice and allow disabling Sony LDAC first.',
    dangerous_confirm_required:
      'Complete confirmation before clearing Bluetooth pairings and powering off.',
    acm_i2c_debug_guard:
      'Amplifier diagnostics guard blocked an out-of-range address or protected crossover register write.',
    acm8625s_i2c_nack:
      'Amplifier register write did not receive hardware acknowledgement and was not applied. Check the device connection and try again.',
    ble_guard_non_bt_rejected:
      'This Bluetooth wireless action is unavailable while the speaker is on a non-Bluetooth input. Switch to Bluetooth input or connect via USB-C and try again.',
    lr_reverse_temporary_requires_usb:
      'Over Bluetooth only, L/R channel swap supports persistent saving only. Connect via USB-C to use session-only mode.',
    hid_debug_requires_usb:
      'Diagnostic RAM snapshots and register debugging require a USB-C connection and are unavailable over Bluetooth only.',
    invalid_i2c_byte: (field: string, value: string) =>
      `Invalid register byte for ${field} (${value}); enter a hex value within 0x00–0xFF.`,
    baseline_version_mismatch:
      'Selected baseline file does not match the official MM3A 1.2.5 baseline. Choose the correct factory firmware.',
    fot_io_error:
      'Failed to read or write the local firmware file. Check the path, file permissions and disk space.',
    fot_validation_failed: 'Firmware file integrity or checksum verification failed.',
    daemon_unavailable:
      'Local background device service is not running or unreachable. Check the service status and retry.',
    daemon_rpc_protocol_error:
      'Received an unexpected response from the local background service. Restart the service or refresh.',
    revision_conflict: 'Device state changed concurrently. Refresh the latest status and retry.',
    autoeq_insufficient_points:
      'AutoEQ requires at least 2 valid (freq Hz, SPL dB) measurement points. Check your CSV / REW data.',
    autoeq_invalid_max_boost: 'AutoEQ max boost cap is out of range (must be within 0.0–12.0 dB).',
    apo_empty_document: 'No valid Equalizer APO / REW Filter or Preamp lines found in text.',
    apo_parse_error:
      'Failed to parse Equalizer APO / REW syntax. Check frequency, gain and Q values.',
    apo_unsupported_filter: (filterType: string) =>
      `Equalizer APO text contains an unsupported MM3A filter type: ${filterType}.`,
    community_credentials_required: 'Enter your email or username and password.',
    community_auth_required:
      'Your MOONDROP Hub session has expired or is not signed in. Please sign in again.',
    community_invalid_credentials:
      'Incorrect account or password. Check your credentials and try again.',
    community_username_exists:
      'This username is already taken. Choose another username and try again.',
    community_email_exists:
      'This email address is already registered. Sign in with it or use another email.',
    community_account_disabled:
      'This MOONDROP Hub account is disabled. Contact support for assistance.',
    community_code_expired:
      'The verification code has expired. Request a new email verification code and try again.',
    community_code_invalid:
      'The verification code is incorrect. Check the code in your email and try again.',
    community_account_not_found:
      'Account not found. Check your input, selected service region, or register a new account.',
    community_phone_not_bound:
      'This account does not have a phone number bound yet. Open MOONDROP Hub Web to bind one.',
    community_phone_password_unsupported:
      'MOONDROP Hub does not support signing in with a phone number and password. Use your bound email or username, or open MOONDROP Hub Web for SMS code sign-in.',
    community_open_web_failed:
      'Unable to launch the system browser automatically. Please visit MOONDROP Hub Web manually.',
    community_code_login_unsupported:
      'SMS code sign-in is not available in the desktop app. Use password sign-in or open MOONDROP Hub Web.',
    community_invalid_args:
      'Community request arguments are incomplete or exceed allowed field limits.',
    community_network_error:
      'Failed to reach MOONDROP Hub or request timed out. Check your network or selected region.',
    community_rate_limited: 'MOONDROP Hub rate limit reached. Please wait a moment and try again.',
    community_rate_limited_retry: (seconds: string) =>
      `MOONDROP Hub rate limit reached. Please try again in ${seconds} seconds.`,
    community_server_error: (status: string) =>
      `MOONDROP Hub service is temporarily unavailable (HTTP ${status}). Try again later or switch service region.`,
    community_not_found:
      'The requested MOONDROP Hub item or endpoint was not found. Refresh the list or check for an app update.',
    community_forbidden:
      'Access was denied by MOONDROP Hub. Check your account permissions or selected service region.',
    community_http_status: (status: string) =>
      `MOONDROP Hub returned an unexpected response status (HTTP ${status}). Check your request and try again.`,
    community_decode_error:
      'Unable to read the response format from MOONDROP Hub. Try again later or check for an app update.',
    community_api_error: (apiCode: string) =>
      `MOONDROP Hub rejected the request (error code ${apiCode}). Review your input or try again later.`,
    community_preset_not_found: 'The requested community preset no longer exists.',
    community_title_required: 'Enter a preset title before publishing.',
    preview_disabled_in_production: 'Preview firmware switching is unavailable in release builds.',
    volume_step_delta_invalid: (delta: string, maxDelta: string) =>
      `Volume step delta ${delta} is out of range (must be a non-zero integer within ±${maxDelta}).`,
    switch_persistence_temporary_only:
      'This control is session-only and cannot be saved persistently on the speaker.',
    switch_persistence_persistent_only:
      'This control currently only supports persistent saving on the speaker.',
    hotkey_shortcut_empty: 'Enabled shortcut bindings cannot have an empty key combination.',
    hotkey_shortcut_conflict: (shortcut: string) =>
      `Shortcut ${shortcut} conflicts with another enabled action. Choose a unique combination.`,
    scene_rule_process_hint_empty:
      'Enabled auto-scene rules must include a foreground process keyword.',
    transport_io: 'USB or Bluetooth communication failed; the device may have disconnected.',
    protocol_error: 'Device returned unexpected data; action canceled. Refresh and try again.',
    internal_error: 'Internal application error occurred. Inspect logs and refresh connection.',
    linux_pkexec_unavailable:
      'No graphical system authorization agent was found. Copy the fallback terminal command in Settings to complete setup.',
    linux_udev_install_failed:
      'Failed to install Linux USB access rules. Try copying the fallback terminal command in Settings.',
    invalid_custom_theme:
      'Custom theme contains an invalid name or color value. Check all #RRGGBB hex colors and try again.',
    ota_in_progress_blocked:
      'App installation and restart are paused while speaker wireless firmware upgrade is active. Wait for completion and retry.',
    app_update_network_failed:
      'Unable to reach GitHub Releases or the request timed out. Check your connection and retry.',
    app_update_rate_limited:
      'GitHub Releases API rate limit reached. Try again later or open the release page directly.',
    app_update_decode_failed:
      'Unable to read release metadata from GitHub. Try again later or open the release page.',
    app_update_url_rejected:
      'The update link did not match the official repository allowlist and was blocked.',
    app_update_signature_failed:
      'Update package signature verification failed; installation was canceled for safety.',
    app_update_unavailable:
      'No auto-installable update is currently available. Check for updates again or open the release page.',
    app_update_in_progress: 'An app update download or installation is already running.',
    app_update_not_ready: 'Install the update package before restarting the application.',
    app_update_open_url_failed:
      'Unable to open the system browser automatically. Visit the official release page manually.',
    mobile_auto_install_unsupported:
      'Use the package download link or official release page to update on mobile.',
    managed_by_package_manager: (manager: string, command?: string) =>
      command
        ? `Managed by ${manager}. In-app overwrite is disabled; run: ${command}`
        : `Managed by ${manager}. In-app overwrite is disabled; upgrade through your package manager.`,
  },
  fallbackWithDetail: (baseMessage: string, technicalDetail: string) =>
    `${baseMessage} (${technicalDetail})`,
} satisfies Messages['errors'];
