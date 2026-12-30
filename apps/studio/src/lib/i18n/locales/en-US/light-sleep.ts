import type { Messages } from '../../types';

export const lightSleep = {
  led: {
    title: 'Front Panel Indicator',
    subtitle: '0–255 stepless dimming, night blackout and custom RGB color',
    previewTooltip: 'Live indicator color preview',
    blackoutTitle: 'Night Blackout',
    blackoutDesc:
      'Turns off the front indicator light while keeping audio active (requires v2-full)',
    blackoutAriaLabel: 'Night blackout toggle',
    dimmingLabel: 'Indicator Brightness',
    brightnessAriaLabel: 'Indicator brightness',
    modeLabel: 'Light Mode',
    modeAriaLabel: 'Indicator light mode',
    modeStock: 'Input Source',
    modeCustomRgb: 'Custom Color',
    modeMusicRhythm: 'Music Rhythm',
    musicRhythmHint: 'Pulses with live playback dynamics while staying dark at brightness 0',
    selectColorAriaLabel: (hex: string) => `Select indicator color ${hex}`,
    rgbLabel: 'RGB',
  },
  sleepAndLabs: {
    title: 'Auto Sleep, Prompt Tones & Wireless Options',
    subtitle: 'Configurable idle standby, silent startup tones and Sony LDAC / multipoint settings',
    autoSleepTitle: 'Auto Sleep on Silence',
    autoSleepDesc: 'Customize idle timeout instead of the fixed stock ~19-minute standby',
    autoSleepAriaLabel: 'Auto sleep toggle',
    sleepDurationLabel: 'Idle Sleep Timeout',
    sleepDurationValue: (minutes: number, seconds: number) => `${minutes} min (${seconds}s)`,
    sleepDisabledValue: 'Disabled (Always Awake)',
    sleepDurationAriaLabel: 'Idle sleep timeout',
    offTimerTitle: 'Sleep Countdown Power-Off',
    offTimerDesc: 'Powers off the speaker after the selected duration for bedtime listening',
    offTimerPureBleDisabledHint:
      'Countdown power-off requires a USB-C connection and is unavailable over Bluetooth only',
    offTimerUsbOnlyBadge: 'USB-C Only',
    offTimerAriaLabel: 'Sleep countdown power-off toggle',
    offTimerMinutesLabel: (minutes: number) => `${minutes} min`,
    promptToneTitle: 'Mute Startup & Input Voice Prompts',
    promptToneDesc: 'Silences spoken announcements for quiet late-night power-on',
    promptToneAriaLabel: 'Mute prompt tones',
    bootDefaultTitle: 'Power-On Default Input',
    followLastShutdown: 'Follow Last Used',
    ldacTitle: 'Sony LDAC High Bitrate',
    ldacDesc: 'Up to 990 kbps high-resolution Bluetooth audio',
    ldacMultipointDisabledHint:
      'Mutually exclusive with Bluetooth Multipoint; disable Multipoint first to enable LDAC',
    ldacAriaLabel: 'Sony LDAC toggle',
    multipointTitle: 'Bluetooth Multipoint (Labs)',
    multipointDesc: 'Experimental dual-device connection (mutually exclusive with Sony LDAC)',
    multipointAriaLabel: 'Bluetooth multipoint toggle',
    multipointModalTitle: 'Enable Bluetooth Multipoint — LDAC Notice',
    multipointModalBody:
      'Concurrent dual-device Bluetooth connections conflict with Sony LDAC 990 kbps bandwidth and buffering. Enabling Multipoint automatically turns off LDAC and switches to AAC / SBC to keep dual-device playback stable.',
    multipointAckRiskLabel:
      'I understand Bluetooth Multipoint is experimental and may add slight switching delay',
    multipointDisableLdacLabel:
      'Allow disabling Sony LDAC automatically to maintain dual-device stability',
    multipointConfirmEnable: 'Enable Multipoint & Disable LDAC',
    multipointCancel: 'Cancel',
    multipointActiveBadge: 'Multipoint Active · LDAC Disabled',
  },
} satisfies Messages['lightSleep'];
