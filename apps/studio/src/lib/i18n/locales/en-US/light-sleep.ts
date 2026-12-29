import type { Messages } from '../../types';

export const lightSleep = {
  led: {
    title: 'Front Panel LED · 24-bit WS2812B',
    subtitle: '0–255 stepless PWM dimming, instant blackout and custom RGB hue',
    previewTooltip: 'Live LED color preview',
    blackoutTitle: 'Night Blackout',
    blackoutDesc:
      'Turns off the front indicator LED completely while keeping audio active (all tracks)',
    blackoutAriaLabel: 'Night blackout toggle',
    dimmingLabel: 'Stepless Brightness Duty',
    brightnessAriaLabel: 'LED brightness',
    followInputTitle: 'Follow Input Source LED Color',
    followInputAriaLabel: 'Follow input source LED color',
    selectColorAriaLabel: (hex: string) => `Select LED color ${hex}`,
    rgbLabel: 'RGB',
  },
  sleepAndLabs: {
    title: 'Dynamic Sleep, Prompt Tones & Boot Labs',
    subtitle: 'Configurable idle standby, silent startup tones and Sony LDAC / multipoint controls',
    autoSleepTitle: 'Auto Sleep on Silence',
    autoSleepDesc: 'Customize idle timeout instead of the fixed stock ~19-minute standby',
    autoSleepAriaLabel: 'Auto sleep toggle',
    sleepDurationLabel: 'Idle Sleep Timeout',
    sleepDurationValue: (minutes: number, seconds: number) => `${minutes} min (${seconds}s)`,
    sleepDisabledValue: 'Disabled (Always Awake)',
    sleepDurationAriaLabel: 'Idle sleep timeout',
    promptToneTitle: 'Mute Startup & Input Voice Prompts',
    promptToneDesc: 'Silences spoken announcements for quiet late-night power-on',
    promptToneAriaLabel: 'Mute prompt tones',
    bootDefaultTitle: 'Power-On Default Input (NVRAM Page 0)',
    followLastShutdown: 'Follow Last Used',
    ldacTitle: 'Sony LDAC High Bitrate',
    ldacDesc: '0x012D:0x00AA · 990 kbps',
    ldacAriaLabel: 'Sony LDAC toggle',
    multipointTitle: 'Bluetooth Multipoint (Labs)',
    multipointDesc: 'Experimental dual-A2DP link (mutually exclusive with Sony LDAC)',
    multipointAriaLabel: 'Bluetooth multipoint Labs toggle',
    multipointModalTitle: 'Enable Bluetooth Multipoint Labs — LDAC Memory Mutex',
    multipointModalBody:
      'Concurrent dual A2DP links conflict with Sony LDAC 990 kbps buffer memory on BT8961B. Enabling Multipoint Labs automatically disables LDAC and falls back to AAC/SBC to prevent buffer overflow.',
    multipointAckRiskLabel:
      'I acknowledge Multipoint Labs is experimental and may increase source-switch buffering',
    multipointDisableLdacLabel:
      'Automatically disable Sony LDAC to keep dual-link A2DP memory safe',
    multipointConfirmEnable: 'Enable Multipoint & Disable LDAC',
    multipointCancel: 'Cancel',
    multipointActiveBadge: 'Labs Active · LDAC Auto-Disabled',
  },
} satisfies Messages['lightSleep'];
