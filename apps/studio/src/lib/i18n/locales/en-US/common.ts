import type { Messages } from '../../types';

export const common = {
  appName: 'MM3A Studio',
  brandTagline: 'MOONDROP Acoustics Lab · Monitor Hub',
  brandBadgeTooltip: 'MOONDROP Acoustics Lab · Tap repeatedly for a surprise',
  brandBadgeAriaLabel: 'MM3A Studio Badge',
  mainWindowTitle: 'MM3A Studio — MOONDROP Active Monitor Hub',
  popoverWindowTitle: 'MM3A Quick Control',
  mainNavAriaLabel: 'Main Navigation',
  mobileNavAriaLabel: 'Mobile Bottom Navigation',
  nav: {
    console: {
      label: 'Console',
      mobileLabel: 'Home',
      subtitle: 'Inputs · Gain · Live VU',
    },
    eq_community: {
      label: 'EQ & Community',
      mobileLabel: 'EQ',
      subtitle: '8-Band PEQ · MOONDROP Hub',
    },
    light_sleep: {
      label: 'LED & Sleep',
      mobileLabel: 'LED',
      subtitle: 'WS2812B · Sleep · Labs',
    },
    firmware: {
      label: 'Firmware & OTA',
      mobileLabel: 'OTA',
      subtitle: 'BLE FF15 · v2 / Rollback',
    },
    debug: {
      label: 'Diagnostics',
      mobileLabel: 'Debug',
      subtitle: 'ACM8625S · HID 0x4B Logs',
    },
    automation: {
      label: 'Hotkeys & Scenes',
      mobileLabel: 'Auto',
      subtitle: 'Hotkeys · Scenes · CLI · Tray',
    },
  },
  connection: {
    error: 'Link Error',
    connected: 'Connected',
    disconnected: 'Disconnected',
    waitingForDevice: 'Waiting for device',
    devPreview: 'Dev Preview',
    nativeOs: (os: string) => `${os} native`,
  },
  locale: {
    switchButtonShort: 'EN / ZH',
    switchTooltip: (nextLabel: string) => `Switch interface language to ${nextLabel}`,
    switchAriaLabel: 'Switch interface language',
    names: {
      'zh-CN': 'Chinese (zh-CN)',
      'en-US': 'English',
    },
  },
  pureMonitor: {
    expandShort: 'Assistant',
    enableShort: 'Pure Mode',
    expandTooltip: 'Show Acoustic Assistant',
    enableTooltip: 'Switch to Pure Monitor Mode',
  },
  theme: {
    switchTooltip: (label: string, subtitle: string) =>
      `Current theme: ${label} (${subtitle}) — click to switch`,
    compactSwitchTooltip: (label: string) => `Switch theme (current: ${label})`,
    items: {
      'starlight-monitor': {
        label: 'Starlight Monitor',
        shortLabel: 'Starlight',
        subtitle: 'Precision dark acoustic studio',
      },
      'sakura-sky': {
        label: 'Sakura Sky',
        shortLabel: 'Sakura',
        subtitle: 'Bright airy daylight studio',
      },
      'vdsf-overdrive': {
        label: 'VDSF Overdrive',
        shortLabel: 'Overdrive',
        subtitle: 'Secret theme unlocked via Konami code',
      },
    },
  },
  firmwareTracks: {
    Stock125: {
      label: 'Stock 1.2.5 · Flash Guard Active',
      shortLabel: 'Stock 1.2.5',
      summary:
        'High-frequency HID 0x23 writes locked; only low-frequency clipping headroom enabled',
    },
    V2Lite: {
      label: 'Custom v2-lite · Core Fixes',
      shortLabel: 'v2-lite',
      summary: 'Zero-wear UAC1 FU2 volume + HID 0x2D input + 0x30 L/R swap + OTA hold guard',
    },
    V2Full: {
      label: 'Custom v2-full · Full Unlock',
      shortLabel: 'v2-full',
      summary: 'Unlocks dynamic sleep, 24-bit WS2812B dimming, atomic snapshot & BLE GAIA F31',
    },
    V2Debug: {
      label: 'Custom v2-debug · Diagnostics',
      shortLabel: 'v2-debug',
      summary:
        'Adds read-only telemetry on top of v2-full (wired USB flashing 0x3A permanently blocked)',
    },
  },
  firmwareBadge: {
    compactPreviewTooltip:
      'Dev preview mode: click to cycle firmware tracks (Stock125 / V2Lite / V2Full / V2Debug)',
    previewGroupAriaLabel: 'Dev preview firmware track switcher',
    hardwareSummary: (btChip: string, rightAddr: string, leftAddr: string) =>
      `${btChip} · Dual ACM8625S (${rightAddr} R / ${leftAddr} L)`,
  },
  inputs: {
    Bluetooth: {
      label: 'Bluetooth',
      ledName: 'Blue LED',
      description: 'Sony LDAC / AAC / 60ms Low-Latency Game Mode',
    },
    Usb: {
      label: 'USB DAC',
      ledName: 'White LED',
      description: 'UAC 1.0 24-bit / 96 kHz lossless passthrough',
    },
    Aux: {
      label: 'AUX Line',
      ledName: 'Green LED',
      description: 'Direct TRS / RCA analog line input',
    },
    Optical: {
      label: 'Optical',
      ledName: 'Red LED',
      description: 'TOSLINK 24-bit digital optical input',
    },
    Coax: {
      label: 'Coaxial',
      ledName: 'Yellow LED',
      description: 'S/PDIF coaxial digital input',
    },
  },
  eqPresets: {
    Monitor: {
      label: 'Monitor Flat',
      subtitle: 'MOONDROP VDSF nearfield reference',
    },
    Music: {
      label: 'Music',
      subtitle: 'Warm mid-bass with smooth treble extension',
    },
    Cinema: {
      label: 'Cinema',
      subtitle: 'Extended sub-bass and airy highs',
    },
    Game: {
      label: 'Game Focus',
      subtitle: 'Tames desk resonance and sharpens imaging',
    },
    HiddenFlat4: {
      label: 'Hidden Flat 4',
      subtitle: 'Stock flat placeholder slot',
    },
    HiddenFlat5: {
      label: 'Hidden Flat 5',
      subtitle: 'Stock flat placeholder slot',
    },
    CustomPeq: {
      label: 'Custom PEQ',
      subtitle: '8-band parametric biquad equalizer',
    },
  },
  requiresTrack: {
    v2Lite: 'Requires v2-lite',
    v2Full: 'Requires v2-full',
    v2Debug: 'Requires v2-debug',
  },
  actions: {
    closeErrorAriaLabel: 'Dismiss error banner',
    dismissGreetingAriaLabel: 'Dismiss seasonal greeting',
    dismissQuoteAriaLabel: 'Dismiss secret note',
  },
  states: {
    on: 'ON',
    off: 'OFF',
    locked: 'LOCKED',
    mute: 'MUTE',
  },
  tray: {
    inputSwitchTitle: 'Input Source',
    flashGuardShort:
      'Stock 1.2.5 locks high-frequency volume (ADR-002 guard). Use the knob or upgrade to v2-lite.',
    mutedLabel: 'Muted',
    masterVolumeLabel: 'Master Vol',
    volumeSliderAriaLabel: 'Tray master volume slider',
    lrSwap: 'L/R Swap',
    autoSleep: 'Auto Sleep',
    minutesShort: (minutes: number) => `${minutes}m`,
    indicatorLed: 'LED',
    ledBlackout: 'OFF',
    btGame60ms: '60ms Game',
    eqPresetTitle: 'EQ Presets',
    openMainConsole: 'Open Main Console',
  },
  notices: {
    snapshotRefreshed: 'Device snapshot refreshed',
    inputSwitched: (label: string) => `Switched input to ${label}`,
    muted: 'Output muted',
    unmuted: 'Output restored',
    lrReversed: 'L/R channel swap enabled',
    lrRestored: 'Standard L/R stereo restored',
    monoEnabled: 'Mono monitor downmix enabled',
    monoDisabled: 'Stereo monitoring restored',
    btGameEnabled: '60ms Bluetooth game mode enabled',
    btGameDisabled: '60ms Bluetooth game mode disabled',
    eqPresetApplied: 'EQ preset applied',
    communityPresetApplied: (title: string) => `Applied community tuning: ${title}`,
    communityPresetFailed: 'Failed to apply community preset; see error banner above',
    communitySignedIn: (region: string) => `Signed in to MOONDROP Hub (${region})`,
    communitySignedOut: 'Signed out of MOONDROP Hub',
    communityPresetPublished: (title: string) => `Published tuning preset: ${title}`,
    autoeqApplied: (curve: string) => `Applied AutoEQ 8-band calibration (${curve})`,
    apoImported: (count: number) => `Parsed ${count} safe Equalizer APO / REW filters`,
    apoExported: 'Exported standard Equalizer APO text',
    btPairingEntered: 'Bluetooth pairing mode triggered',
    btPdlCleared: 'Bluetooth paired device list (PDL) cleared',
    btPairClearedAndPoweredOff:
      'Executed HID 0x05: Bluetooth pairing cleared and speaker powered off',
    multipointLabsEnabled: 'Bluetooth Multipoint Labs enabled (LDAC disabled automatically)',
    multipointLabsDisabled: 'Bluetooth Multipoint Labs disabled',
    i2cRegisterRead: (bus: string, reg: string) => `Read ACM8625S ${bus} register ${reg}`,
    i2cRegisterWritten: (bus: string, reg: string) => `Wrote ACM8625S ${bus} register ${reg}`,
    debugRamSnapshotCaptured: 'Captured read-only RAM & NVRAM diagnostic snapshot',
    bootDefaultInputChanged: (label: string) => `Power-on default input set to ${label}`,
    followLastSource: 'Follow last active source',
    firmwarePreviewSwitched: (label: string) => `Preview track switched: ${label}`,
    themeChanged: (label: string) => `Switched theme to ${label}`,
    localeChanged: (localeName: string) => `Switched language to ${localeName}`,
    pureMonitorEnabled: 'Pure Monitor mode enabled',
    pureMonitorDisabled: 'Acoustic Assistant restored',
    avatarUpdated: 'Updated local custom assistant artwork',
    avatarReset: 'Restored default Starlight Assistant icon',
  },
} satisfies Messages['common'];
