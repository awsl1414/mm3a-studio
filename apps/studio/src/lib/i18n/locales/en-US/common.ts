import type { Messages } from '../../types';

export const common = {
  appName: 'MM3A Studio',
  brandTagline: 'MOONDROP Acoustics Lab · Monitor Hub',
  brandBadgeTooltip: 'MOONDROP Acoustics Lab · Tap repeatedly for acoustic notes',
  brandBadgeAriaLabel: 'MM3A Studio Badge',
  mainWindowTitle: 'MM3A Studio — MOONDROP Active Monitor Hub',
  popoverWindowTitle: 'MM3A Quick Control',
  mascotWindowTitle: 'Starlight Mia — Desktop Companion',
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
      subtitle: 'Indicator · Sleep · Labs',
    },
    firmware: {
      label: 'Firmware & OTA',
      mobileLabel: 'OTA',
      subtitle: 'Wireless OTA · v2 / Rollback',
    },
    debug: {
      label: 'Hardware Diagnostics',
      mobileLabel: 'Debug',
      subtitle: 'Device Diagnostics & Logs',
    },
    automation: {
      label: 'Hotkeys & Scenes',
      mobileLabel: 'Auto',
      subtitle: 'Hotkeys · Scenes · CLI',
    },
    settings: {
      label: 'Settings',
      mobileLabel: 'Settings',
      subtitle: 'Themes · Language · Tray · Access',
    },
  },
  connection: {
    error: 'Link Error',
    connected: 'Connected',
    disconnected: 'Disconnected',
    waitingForDevice: 'Waiting for device',
    devPreview: 'UI Preview',
    nativeOs: (os: string) => {
      switch (os.toLowerCase()) {
        case 'macos':
        case 'darwin':
          return 'macOS Desktop';
        case 'windows':
          return 'Windows Desktop';
        case 'linux':
          return 'Linux Desktop';
        case 'android':
          return 'Android';
        case 'ios':
          return 'iOS';
        default:
          return 'Desktop';
      }
    },
    transports: {
      usb: 'USB',
      ble: 'Bluetooth',
      usbAndBle: 'USB + Bluetooth',
      preview: 'Preview',
      offline: 'Offline',
    },
  },
  locale: {
    switchButtonShort: 'EN / ZH',
    traySwitchShort: 'ZH',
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
  glassSurface: {
    title: 'Surface Glass Material',
    subtitle:
      'Adds translucent optical depth to chrome, floating overlays, and the quick panel while honoring your theme and system accessibility settings',
    modeLabel: 'Material Mode',
    intensityLabel: 'Optical Intensity',
    previewLabel: 'Live Optical Preview',
    previewSampleTitle: 'Acoustic Glass · Floating Layer',
    previewSampleMeta: 'Respects Reduced Transparency and Reduced Motion preferences automatically',
    modes: {
      off: {
        label: 'Off',
        desc: 'Opaque solid surfaces with no blur or translucency',
      },
      frosted: {
        label: 'Classic Frosted',
        desc: 'Restrained translucent frosted glass layers',
      },
      liquid: {
        label: 'Liquid Glass',
        desc: 'Multi-layer specular edges and luminous floating depth',
      },
    },
    intensities: {
      subtle: { label: 'Subtle' },
      balanced: { label: 'Balanced' },
      vivid: { label: 'Vivid' },
    },
    engines: {
      macosNative: 'macOS Native Liquid Glass',
      macosFallback: 'macOS Native Translucency',
      webOptical: 'Cross-Platform Optical Engine',
      off: 'Glass Effects Disabled',
    },
  },
  firmwareTracks: {
    Stock125: {
      label: 'Stock 1.2.5 · Standard Mode',
      shortLabel: 'Stock 1.2.5',
      summary: 'Protects internal storage with safe tuning and essential controls',
    },
    V2Lite: {
      label: 'Custom v2-lite · Essentials',
      shortLabel: 'v2-lite',
      summary: 'Enables OS volume sync, quick input switching and L/R channel swap',
    },
    V2Full: {
      label: 'Custom v2-full · Full Features',
      shortLabel: 'v2-full',
      summary: 'Unlocks custom indicator lighting, dynamic sleep, snapshots and wireless control',
    },
    V2Debug: {
      label: 'Custom v2-debug · Diagnostics',
      shortLabel: 'v2-debug',
      summary: 'Adds hardware diagnostics and read-only telemetry on top of v2-full',
    },
  },
  firmwareBadge: {
    compactPreviewTooltip:
      'UI preview mode: click to cycle firmware modes (Stock 1.2.5 / v2-lite / v2-full / v2-debug)',
    previewGroupAriaLabel: 'Preview firmware mode switcher',
    offlineLabel: 'Device Offline',
    offlineShort: 'Offline',
    offlineSummary: 'MOONDROP MM3A · Connect via USB-C or Bluetooth',
    hardwareSummary: (deviceName: string, version: string, transportLabel: string) =>
      `${deviceName} · Firmware ${version} · ${transportLabel}`,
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
      trayLabel: 'Flat',
      subtitle: 'MOONDROP VDSF nearfield reference',
    },
    Music: {
      label: 'Music',
      trayLabel: 'Music',
      subtitle: 'Warm mid-bass with smooth treble extension',
    },
    Cinema: {
      label: 'Cinema',
      trayLabel: 'Cinema',
      subtitle: 'Extended sub-bass and airy highs',
    },
    Game: {
      label: 'Game Focus',
      trayLabel: 'Game',
      subtitle: 'Tames desk resonance and sharpens imaging',
    },
    HiddenFlat4: {
      label: 'Hidden Flat 4',
      trayLabel: 'Flat 4',
      subtitle: 'Stock flat placeholder slot',
    },
    HiddenFlat5: {
      label: 'Hidden Flat 5',
      trayLabel: 'Flat 5',
      subtitle: 'Stock flat placeholder slot',
    },
    CustomPeq: {
      label: 'Custom PEQ',
      trayLabel: 'PEQ',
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
    closeDialogAriaLabel: 'Close dialog',
    dismissNoticeAriaLabel: 'Dismiss status notice',
    dismissToastAriaLabel: 'Dismiss notification',
    dismissGreetingAriaLabel: 'Dismiss seasonal greeting',
    dismissQuoteAriaLabel: 'Dismiss acoustic note',
    closeTrayAriaLabel: 'Close tray quick panel',
    retryConnect: 'Retry Connection',
  },
  states: {
    on: 'ON',
    off: 'OFF',
    locked: 'LOCKED',
    mute: 'MUTE',
  },
  volumeSteps: {
    groupAriaLabel: 'Master volume step and mute controls',
    stepDown2AriaLabel: 'Decrease volume by 2 steps',
    stepDown1AriaLabel: 'Decrease volume by 1 step',
    stepUp1AriaLabel: 'Increase volume by 1 step',
    stepUp2AriaLabel: 'Increase volume by 2 steps',
    muteToggleAriaLabel: 'Toggle mute',
  },
  persistence: {
    temporaryLabel: 'Temporary',
    persistentLabel: 'Saved',
    temporaryOnlyBadge: 'Temporary only',
    persistentOnlyBadge: 'Saved on device',
    dualModeGroupAriaLabel: 'Choose persistence mode: temporary or saved',
    temporaryTooltip: 'Applies for this session only and resets after power off',
    persistentTooltip: 'Saved on the speaker and preserved after restart',
    temporaryOnlyTooltip: 'Session-only control that resets automatically on power off',
    persistentOnlyTooltip: 'Device startup preference that is always saved on the speaker',
  },
  tray: {
    inputSwitchTitle: 'Input Source',
    flashGuardShort:
      'On stock 1.2.5 firmware, adjust volume using the speaker knob or upgrade to v2 for software control.',
    v2LiteUacHint:
      'On v2-lite, use OS system volume or the speaker knob. Upgrade to v2-full for the in-app slider.',
    offlineHint: 'Speaker offline. Power on your MM3A and connect via USB-C or Bluetooth.',
    linuxUsbDeniedHint:
      'MM3A was detected over USB, but device access permission is required before connecting.',
    authorizeUsbButton: 'Authorize USB',
    pinTooltip: 'Pinned on top (click to unpin)',
    unpinTooltip: 'Pin quick popover on top',
    dragHintAriaLabel: 'Drag quick popover header to move window',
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
    snapshotRefreshed: 'Device status refreshed',
    inputSwitched: (label: string) => `Switched input to ${label}`,
    volumeStepped: (deltaText: string, volume: number) =>
      `Volume adjusted (${deltaText}) to step ${volume}`,
    muted: 'Output muted',
    unmuted: 'Output restored',
    lrReversed: 'L/R channel swap enabled',
    lrRestored: 'Standard L/R stereo restored',
    monoEnabled: 'Mono monitor downmix enabled',
    monoDisabled: 'Stereo monitoring restored',
    btGameEnabled: '60ms Bluetooth game mode enabled',
    btGameDisabled: '60ms Bluetooth game mode disabled',
    offTimerEnabled: (minutes: number) =>
      `Power-off countdown set for ${minutes} min (session only)`,
    offTimerDisabled: 'Power-off countdown canceled',
    eqPresetApplied: 'EQ preset applied',
    communityPresetApplied: (title: string) => `Applied community tuning: ${title}`,
    communityPresetFailed: 'Failed to apply community preset; see error banner above',
    communitySignedIn: (region: string) => `Signed in to MOONDROP Hub (${region})`,
    communitySignedOut: 'Signed out of MOONDROP Hub',
    communityRegistered: (username: string) =>
      `MOONDROP Hub account ${username} created. You can sign in now`,
    communityWebOpened: 'Opened MOONDROP Hub Web in your browser',
    communityPresetPublished: (title: string) => `Published tuning preset: ${title}`,
    autoeqApplied: (curve: string) => `Applied AutoEQ 8-band calibration (${curve})`,
    roomSweepCompleted: (points: number) => `Room microphone sweep completed (${points} points)`,
    apoImported: (count: number) => `Parsed ${count} Equalizer APO / REW filters`,
    apoExported: 'Exported standard Equalizer APO text',
    btPairingEntered: 'Bluetooth pairing mode enabled',
    btPdlCleared: 'Bluetooth pairing history cleared',
    btPairClearedAndPoweredOff: 'Bluetooth pairing list cleared and speaker powered off',
    multipointLabsEnabled: 'Bluetooth Multipoint enabled (LDAC disabled automatically)',
    multipointLabsDisabled: 'Bluetooth Multipoint disabled',
    i2cRegisterRead: (bus: string, reg: string) => `Read amplifier bus ${bus} register ${reg}`,
    i2cRegisterWritten: (bus: string, reg: string) => `Wrote amplifier bus ${bus} register ${reg}`,
    debugRamSnapshotCaptured: 'Captured read-only diagnostic snapshot',
    bootDefaultInputChanged: (label: string) => `Power-on default input set to ${label}`,
    followLastSource: 'Follow last active source',
    automationSaved: 'Automation and shortcut settings saved',
    hotkeyTriggered: (label: string) => `Executed shortcut action: ${label}`,
    sceneRuleTriggered: (appName: string) => `Auto-switched scene for ${appName}`,
    firmwarePreviewSwitched: (label: string) => `Preview mode switched to ${label}`,
    themeChanged: (label: string) => `Switched theme to ${label}`,
    glassModeChanged: (label: string) => `Switched surface glass mode to ${label}`,
    glassIntensityChanged: (label: string) => `Adjusted glass optical intensity to ${label}`,
    localeChanged: (localeName: string) => `Switched language to ${localeName}`,
    pureMonitorEnabled: 'Pure Monitor mode enabled',
    pureMonitorDisabled: 'Acoustic Assistant restored',
    avatarUpdated: 'Updated local custom assistant artwork',
    avatarReset: 'Restored default Starlight Assistant icon',
    customThemeSaved: (name: string) => `Saved and applied theme: ${name}`,
    customThemeDeleted: (name: string) => `Deleted custom theme: ${name}`,
    customThemeImported: (name: string) => `Imported custom theme: ${name}`,
    customThemeExported: (name: string) => `Copied theme JSON: ${name}`,
    linuxUsbAuthorized: 'Linux USB access authorized; connecting speaker',
    linuxUsbAuthCancelled: 'System authorization cancelled',
    manualCommandCopied: 'Copied terminal install command',
    otaExitBlocked: (seconds: number) =>
      `Firmware update in progress. Wait about ${seconds} s for completion before closing`,
    otaExitBlockedGeneric:
      'Firmware update in progress. Wait for the update and completion hold to finish before closing',
  },
} satisfies Messages['common'];
