import type { Messages } from '../../types';

export const lightSleep = {
  led: {
    title: 'Front Indicator',
    subtitle: 'Dimming, blackout and RGB color',
    previewTooltip: 'Live indicator color preview',
    blackoutTitle: 'Night Blackout',
    blackoutDesc: 'Turn off panel indicator only',
    blackoutAriaLabel: 'Night blackout toggle',
    dimmingLabel: 'Brightness',
    brightnessAriaLabel: 'Indicator brightness',
    modeLabel: 'Light Mode',
    modeAriaLabel: 'Indicator light mode',
    modeStock: 'Input Source',
    modeCustomRgb: 'Custom Color',
    modeMusicRhythm: 'Music Rhythm',
    musicRhythmHint: 'Pulses with live volume; stays off at brightness 0',
    selectColorAriaLabel: (hex: string) => `Select indicator color ${hex}`,
    rgbLabel: 'RGB',
  },
  sleepAndLabs: {
    title: 'Power & Sleep',
    subtitle: 'Idle standby and sleep timer',
    soundAndBootTitle: 'Sound & Startup',
    wirelessTitle: 'Bluetooth & Wireless',
    autoSleepTitle: 'Auto Sleep on Silence',
    autoSleepDesc:
      'Applies to all 5 inputs (BT / USB / AUX / Optical / Coax). When ON, enters low-power standby after prolonged silence (wakes automatically on audio). Turning it OFF (Always Awake) also disables Bluetooth 3-minute disconnect auto-off and prevents wake-up clipping on whisper-quiet audio.',
    autoSleepAriaLabel: 'Auto sleep toggle',
    sleepDurationLabel: 'Idle Timeout',
    sleepDurationValue: (minutes: number, _seconds: number) => `${minutes} min`,
    sleepStockDefaultValue: (minutes: number) => `Default (~${minutes} min)`,
    sleepDisabledValue: 'Always Awake',
    sleepDurationAriaLabel: 'Idle sleep timeout',
    offTimerTitle: 'Sleep Timer',
    offTimerDesc:
      'Global countdown across all inputs that fully powers off the speaker when time is up (hold the knob to turn back on). Cleared automatically on reboot with zero storage wear.',
    offTimerPureBleDisabledHint:
      'Sleep timer requires a USB-C connection and is unavailable over Bluetooth only.',
    offTimerUsbOnlyBadge: 'USB Only',
    offTimerAriaLabel: 'Sleep timer toggle',
    offTimerMinutesLabel: (minutes: number) => `${minutes}m`,
    promptToneTitle: 'Mute Prompt Tones',
    promptToneDesc:
      'Silence power, input, Bluetooth pairing/connection, and max-volume chimes (reversible)',
    promptToneAriaLabel: 'Mute prompt tones',
    bootDefaultTitle: 'Power-On Default Input',
    followLastShutdown: 'Last',
    usbKeepBleTitle: 'Keep Bluetooth Ready on USB',
    usbKeepBleDesc:
      'Keeps Bluetooth ready for phone control during USB playback; adds a second matching audio entry',
    usbKeepBleInfoTip:
      'Keeps the Bluetooth control link awake during wired USB playback for mobile adjustments. Trade-off: your OS output list shows two identically named MM3A entries (USB and Bluetooth), and pairing it with Multipoint keeps two wireless devices on standby.',
    usbKeepBleDualDeviceNotice:
      'Watch for duplicate outputs: With this enabled, your OS audio output list shows two "MOONDROP MM3A" devices (USB and Bluetooth). While in USB mode, make sure to select the USB output—the Bluetooth entry will stay silent.',
    usbKeepBleAriaLabel: 'Keep Bluetooth ready on USB toggle',
    btGameTitle: 'Low-Latency Mode (60–80ms)',
    btGameDesc: 'Shortens buffer for gaming/video (vs ~280ms normal); more stutter-prone',
    btGameInfoTip:
      'Shrinks Bluetooth buffering from ~280ms to ~60–80ms (~60ms SBC / ~80ms AAC) for tighter audio-video sync. Trade-off: less margin against interference, so music near USB 3.0 hubs or 2.4 GHz receivers may stutter more easily—keep it off for casual music listening. Requires v2-full.',
    btGameAriaLabel: 'Low-latency mode (60–80ms) toggle',
    ldacTitle: 'Sony LDAC',
    ldacDesc:
      'Up to 990 kbps on Android; more sensitive to interference (conflicts with Multipoint)',
    ldacInfoTip:
      'Streams up to 990 kbps on compatible Android devices; Mac / iPhone continue using AAC. Higher bitrate leaves less margin in congested 2.4 GHz spaces—turn off LDAC or move the speaker away from USB 3.0 hubs and wireless dongles if stutter appears. Automatically disabled while Multipoint is active.',
    ldacMultipointDisabledHint: 'Unavailable with Multipoint; disable Multipoint to re-enable LDAC',
    ldacAriaLabel: 'Sony LDAC toggle',
    btLdacLowLatencyNotice:
      'Both enabled: Mac / iPhone use AAC and get ~80ms low latency normally. On Android using LDAC 990kbps, high-bitrate buffering can limit latency reduction or cause occasional stutter—turn off LDAC temporarily if needed.',
    multipointTitle: 'Bluetooth Multipoint',
    multipointLabsBadge: 'Labs',
    multipointDesc:
      'Dual-device standby switching (disables LDAC; turn off for single-device stability)',
    multipointInfoTip:
      'Keeps two Bluetooth devices connected for quick switching. Trade-off: secondary-device standby uses extra wireless airtime and automatically disables Sony LDAC. If you listen from only one device or hear occasional hiccups, disabling Multipoint maximizes stability.',
    multipointAriaLabel: 'Bluetooth multipoint toggle',
    multipointModalTitle: 'Enable Bluetooth Multipoint',
    multipointModalBody:
      'Enabling Multipoint disables Sony LDAC (falling back to AAC / SBC), briefly reconnects current Bluetooth audio, and opens a pairing window for a second device.',
    multipointModalGameModeWarningTitle: 'Low-Latency Mode is currently on',
    multipointModalGameModeWarningBody:
      'Running Low-Latency Mode and Multipoint together magnifies wireless stutter risk. v2-full firmware automatically adds a +40ms safety buffer floor (~100ms / 120ms), yet turning off Low-Latency for music or Multipoint on a single device is still recommended.',
    multipointAckRiskLabel: 'I understand Multipoint is experimental and may add slight delay',
    multipointDisableLdacLabel: 'Allow disabling Sony LDAC automatically for stability',
    multipointConfirmEnable: 'Enable Multipoint',
    multipointEnabling: 'Enabling…',
    multipointCancel: 'Cancel',
    multipointActiveBadge:
      'Active · LDAC Off (dual standby active; turn off for single-device use)',
    advisories: {
      gameAndMultipointTitle: 'Caution: Low-Latency and Multipoint are both on',
      gameAndMultipointBodyV2Full:
        'Dual-device listening uses extra wireless airtime while Low-Latency shrinks the audio buffer, magnifying stutter risk. v2-full firmware automatically adds a +40ms safety buffer floor (~100ms / 120ms), yet disabling Low-Latency for music or Multipoint when using one device is still recommended.',
      gameAndMultipointBodyGeneric:
        'Dual-device listening uses extra wireless airtime while Low-Latency shrinks the audio buffer, magnifying stutter risk. Disable Low-Latency for music or Multipoint when using a single device.',
      gameAndLdacTitle: 'Caution: Low-Latency and LDAC are both on',
      gameAndLdacBody:
        'High-bitrate LDAC 990kbps paired with an ultra-short low-latency buffer is highly sensitive to 2.4 GHz congestion. Mac / iPhone use AAC (~80ms) normally; if Android stutters or feels delayed, turn off one of these options for smooth playback.',
      multipointAndUsbKeepaliveTitle:
        'Reminder: Multipoint and USB Bluetooth Keepalive are both on',
      multipointAndUsbKeepaliveBody:
        'Two Bluetooth devices remain on standby during USB DAC playback, which may cause unintended phone or tablet playback takeover and extra standby wireless activity. Turn off either option if not needed.',
      gameActiveTitle: 'Low-Latency short buffer is on (~80ms vs ~280ms normal)',
      gameActiveBody:
        'Ideal for gaming and video lip-sync. If music stutters near USB 3.0 hubs or 2.4 GHz wireless receivers, turn it off to restore full anti-stutter buffering.',
      multipointActiveTitle: 'Multipoint dual-device standby is on',
      multipointActiveBody:
        'To pair a second device, search for "MOONDROP MM3A" in its Bluetooth settings. If one device is already connected and the new device cannot see the speaker, click "Pair Mode" below to open discovery without disconnecting the first device. Turn Multipoint off if you only use one device and experience dropouts.',
      btStandbyInUsbTitle: 'Bluetooth is on standby during USB playback',
      btStandbyInUsbBody:
        'Because "Keep Bluetooth Ready on USB" is off, live Bluetooth controls and pairing actions are paused. Turn it on or switch back to Bluetooth input to manage them.',
    },
    btMaintenanceLabel: 'Pairing & Reset',
    btEnterPairingButton: 'Pair Mode',
    btEnterPairingTooltipMultipoint:
      'Multipoint is on: keeps the first connected device online while opening discovery for a second device. If both slots are full, current Bluetooth audio disconnects to pair a new device.',
    btEnterPairingTooltipSingle:
      'Disconnects the current Bluetooth audio link and opens pairing so a new device can connect.',
    btEnterPairingToastMultipoint:
      'Pairing window opened: keeps the first device online when a slot is free, or disconnects current audio if both slots are full.',
    btEnterPairingToastSingle:
      'Disconnected current Bluetooth audio and opened pairing. Search for "MOONDROP MM3A" on your new device.',
    btClearPdlButton: 'Clear List',
    btClearPdlModalTitle: 'Clear Bluetooth Pairing List',
    btClearPdlModalBody:
      'This immediately disconnects Bluetooth and erases all saved paired devices from the speaker.',
    btClearPdlModalHint:
      'You will need to re-pair phones or computers afterward. Wired USB audio is unaffected.',
    btClearPdlConfirmAction: 'Clear Pairing List',
    btClearPdlClearing: 'Clearing…',
    btResetPowerOffButton: 'Reset & Power Off',
    btResetModalTitle: 'Clear Bluetooth Pairings & Power Off',
    btResetModalBody:
      'This clears all paired Bluetooth devices and powers off the speaker immediately. You will need to power it on and pair again.',
    btResetConfirmCheckbox:
      'I understand this clears Bluetooth pairings and powers off the speaker',
    btResetConfirmExecute: 'Clear & Power Off',
    btResetExecuting: 'Powering Off…',
  },
} satisfies Messages['lightSleep'];
