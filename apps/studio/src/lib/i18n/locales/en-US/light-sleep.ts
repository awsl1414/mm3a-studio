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
      'Keeps Bluetooth control active during USB playback for mobile or wireless control',
    usbKeepBleDualDeviceNotice:
      'Watch for duplicate outputs: With this enabled, your OS audio output list shows two "MOONDROP MM3A" devices (USB and Bluetooth). While in USB mode, make sure to select the USB output—the Bluetooth entry will stay silent.',
    usbKeepBleAriaLabel: 'Keep Bluetooth ready on USB toggle',
    btGameTitle: 'Low-Latency Mode (60–80ms)',
    btGameDesc: 'Reduce wireless audio delay (~60ms SBC / ~80ms AAC)',
    btGameInfoTip:
      'Lowers Bluetooth audio latency (~60ms SBC / ~80ms AAC) for gaming and video. Requires v2-full.',
    btGameAriaLabel: 'Low-latency mode (60–80ms) toggle',
    ldacTitle: 'Sony LDAC',
    ldacDesc: 'Up to 990 kbps',
    ldacMultipointDisabledHint: 'Unavailable with Multipoint',
    ldacAriaLabel: 'Sony LDAC toggle',
    btLdacLowLatencyNotice:
      'Both enabled: Mac / iPhone use AAC and get ~80ms low latency normally. On Android using LDAC 990kbps, high-bitrate buffering can limit latency reduction or cause occasional stutter—turn off LDAC temporarily if needed.',
    multipointTitle: 'Bluetooth Multipoint',
    multipointLabsBadge: 'Labs',
    multipointDesc: 'Connect two devices at once',
    multipointAriaLabel: 'Bluetooth multipoint toggle',
    multipointModalTitle: 'Enable Bluetooth Multipoint',
    multipointModalBody:
      'Multipoint conflicts with Sony LDAC 990 kbps. Enabling it automatically disables LDAC and uses AAC / SBC for stable dual connections.',
    multipointAckRiskLabel: 'I understand Multipoint is experimental and may add slight delay',
    multipointDisableLdacLabel: 'Allow disabling Sony LDAC automatically for stability',
    multipointConfirmEnable: 'Enable Multipoint',
    multipointCancel: 'Cancel',
    multipointActiveBadge: 'Active · LDAC Off',
    btMaintenanceLabel: 'Pairing & Reset',
    btEnterPairingButton: 'Pair Mode',
    btClearPdlButton: 'Clear List',
    btClearPdlModalTitle: 'Clear Bluetooth Pairing List',
    btClearPdlModalBody:
      'This immediately disconnects Bluetooth and erases all saved paired devices from the speaker.',
    btClearPdlModalHint:
      'You will need to re-pair phones or computers afterward. Wired USB audio is unaffected.',
    btClearPdlConfirmAction: 'Clear Pairing List',
    btResetPowerOffButton: 'Reset & Power Off',
    btResetModalTitle: 'Clear Bluetooth Pairings & Power Off',
    btResetModalBody:
      'This clears all paired Bluetooth devices and powers off the speaker immediately. You will need to power it on and pair again.',
    btResetConfirmCheckbox:
      'I understand this clears Bluetooth pairings and powers off the speaker',
    btResetConfirmExecute: 'Clear & Power Off',
  },
} satisfies Messages['lightSleep'];
