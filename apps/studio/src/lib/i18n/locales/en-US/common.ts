import type { Messages } from '../../types';

export const common = {
  appName: 'MM3A Studio',
  brandTagline: 'MOONDROP Monitor Hub',
  brandBadgeTooltip: 'MOONDROP Acoustics Lab · Tap repeatedly for acoustic notes',
  brandBadgeAriaLabel: 'MM3A Studio Badge',
  mainWindowTitle: 'MM3A Studio — MOONDROP Active Monitor Hub',
  popoverWindowTitle: 'MM3A Quick Control',
  mascotWindowTitle: 'Desktop Companion — MM3A Studio',
  mainNavAriaLabel: 'Main Navigation',
  mobileNavAriaLabel: 'Mobile Bottom Navigation',
  navGroups: {
    listen: 'Listen & Tune',
    system: 'System & Tools',
  },
  mobileTabs: {
    console: 'Console',
    eq_community: 'EQ',
    device_hub: 'Device',
    settings: 'Settings',
  },
  mobile: {
    statusDotError: 'Device error',
    statusDotOnline: 'Device connected',
    statusDotOffline: 'Device offline',
    statusPillAriaLabel: (label: string) => `View connection and firmware details: ${label}`,
    bottomNavAriaLabel: 'Primary mobile navigation',
    deviceHubAriaLabel: 'Device preferences and firmware update',
    swipeDownCloseAriaLabel: 'Swipe down to close panel',
  },
  connectionSheet: {
    firmware: 'Firmware',
    input: 'Input',
    transport: 'Transport',
    retry: 'Retry',
    refresh: 'Refresh Status',
    goToFirmware: 'Open Firmware',
    authorizeUsb: 'Authorize USB',
    standby: 'Standby',
    linuxUsbDenied: 'USB Access Needed',
    debugRequiresDesktopUsb: 'Hardware diagnostics require a desktop USB-C connection',
    androidTransportPendingTitle: 'Android live device control is coming soon',
    androidTransportPendingBody:
      'Direct Bluetooth and USB hardware transport on Android is coming in an upcoming update. You can explore the EQ workbench, community presets, and glossary here today, or use Desktop or iOS for live control and firmware updates.',
    openEqWorkbench: 'Explore EQ & Hub',
  },
  nav: {
    console: {
      label: 'Console',
      mobileLabel: 'Console',
      subtitle: 'Inputs · Output · Quick EQ',
    },
    eq_community: {
      label: 'EQ & Hub',
      mobileLabel: 'EQ',
      subtitle: 'Parametric EQ · Community',
    },
    light_sleep: {
      label: 'Device',
      mobileLabel: 'Device',
      subtitle: 'LED · Sleep · Wireless',
    },
    firmware: {
      label: 'Firmware',
      mobileLabel: 'Firmware',
      subtitle: 'Wireless OTA · v2 / Rollback',
    },
    debug: {
      label: 'Diagnostics',
      mobileLabel: 'Debug',
      subtitle: 'Hardware Diagnostics & Logs',
    },
    automation: {
      label: 'Shortcuts',
      mobileLabel: 'Shortcuts',
      subtitle: 'Hotkeys · Scenes · CLI',
    },
    settings: {
      label: 'Settings',
      mobileLabel: 'Settings',
      subtitle: 'Appearance · Companion · AI · General',
    },
  },
  connection: {
    error: 'Link Error',
    connected: 'Connected',
    connecting: 'Connecting…',
    scanning: 'Scanning…',
    disconnected: 'Offline',
    standby: 'Standby',
    waitingForDevice: 'Offline',
    devPreview: 'Preview',
    nativeOs: (os: string) => {
      switch (os.toLowerCase()) {
        case 'macos':
        case 'darwin':
          return 'macOS';
        case 'windows':
          return 'Windows';
        case 'linux':
          return 'Linux';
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
    items: {
      'starlight-monitor': {
        label: 'Starlight Monitor',
        shortLabel: 'Starlight',
        subtitle: 'Daylight Lab · Obsidian Dark',
      },
      'sakura-sky': {
        label: 'Sakura Sky',
        shortLabel: 'Sakura',
        subtitle: 'Sakura Daylight · Twilight Night',
      },
      'vdsf-overdrive': {
        label: 'VDSF Overdrive',
        shortLabel: 'Overdrive',
        subtitle: 'Prism Day · Cyber Night',
      },
    },
  },
  glassSurface: {
    title: 'Glass Material',
    subtitle: 'Adaptive optical depth for your theme and accessibility',
    accessibilityTip:
      'Automatically honors system Reduced Transparency and Reduced Motion settings. Turning glass off keeps kinetic motion intact.',
    modeLabel: 'Material Mode',
    intensityLabel: 'Optical Intensity',
    modes: {
      off: {
        label: 'Off',
        desc: 'Solid surface, no blur',
      },
      frosted: {
        label: 'Frosted',
        desc: 'Soft translucent',
      },
      liquid: {
        label: 'Liquid Glass',
        desc: 'Specular refraction',
      },
    },
    intensities: {
      subtle: { label: 'Subtle' },
      balanced: { label: 'Balanced' },
      vivid: { label: 'Vivid' },
    },
    engines: {
      macosNative: 'macOS Liquid Glass',
      macosFallback: 'macOS Frosted',
      webOptical: 'Web Optical Engine',
      off: 'Matte Solid',
    },
  },
  motionKinetics: {
    title: 'Motion Kinetics',
    subtitle: 'Independent of glass; tactile motion stays active when blur is off',
    reducedMotionActive: 'Reduced Motion',
    styles: {
      elasticWrap: {
        label: 'Elastic Wrap',
        desc: 'Stretch-wrap spring glide',
      },
      smooth: {
        label: 'Smooth',
        desc: 'Steady glide, no overshoot',
      },
      minimal: {
        label: 'Minimal',
        desc: 'Instant snap, minimal motion',
      },
    },
  },
  firmwareTracks: {
    Stock125: {
      label: 'Stock 1.2.5',
      shortLabel: 'Stock 1.2.5',
      summary: 'Protects internal storage with safe tuning and basic controls',
    },
    V2Lite: {
      label: 'v2-lite',
      shortLabel: 'v2-lite',
      summary: 'Adds OS volume sync, quick input switching and channel swap',
    },
    V2Full: {
      label: 'v2-full',
      shortLabel: 'v2-full',
      summary: 'Unlocks software volume, LED, sleep and full wireless controls',
    },
    V2Debug: {
      label: 'v2-debug',
      shortLabel: 'v2-debug',
      summary: 'Adds amplifier diagnostics and read-only telemetry',
    },
  },
  firmwareBadge: {
    previewGroupAriaLabel: 'Preview firmware switcher',
    connectingLabel: 'Connecting…',
    scanningLabel: 'Scanning…',
    connectingSummary: 'Searching for and connecting to MM3A speaker',
    offlineLabel: 'Offline',
    offlineSummary: 'Connect via USB-C or Bluetooth',
    offlineSummaryBleOnly: 'Connect via Bluetooth',
    offlineSummaryAndroidPending:
      'Live Android Bluetooth and USB control is coming in an upcoming update',
    usbKeepaliveTip:
      'If the speaker is in USB mode with Bluetooth connected, check or replug the USB cable, or enable Keep Bluetooth in USB Mode in Device preferences',
    usbFallbackBleHint:
      'Connected over Bluetooth for now; replug the USB cable if you need wired control',
    bluetoothUnauthorizedHint:
      'Bluetooth access is restricted; allow MM3A Studio in system Bluetooth settings and retry',
    hardwareSummary: (deviceName: string, version: string, transportLabel: string) =>
      `${deviceName} · Firmware ${version} · ${transportLabel}`,
    openFirmwareTooltip: (summary: string) =>
      `${summary} · Click for connection & firmware details`,
    navUpdateDotAriaLabel: 'Newer same-track firmware update available',
    updateAvailableAction: (tag: string) => `Same-track firmware update (${tag}) · Open Firmware`,
  },
  inputs: {
    Bluetooth: {
      label: 'Bluetooth',
      ledName: 'Blue LED',
      description: 'Wireless',
    },
    Usb: {
      label: 'USB DAC',
      ledName: 'White LED',
      description: 'Lossless',
    },
    Aux: {
      label: 'AUX Line',
      ledName: 'Green LED',
      description: 'Analog',
    },
    Optical: {
      label: 'Optical',
      ledName: 'Red LED',
      description: 'Optical',
    },
    Coax: {
      label: 'Coaxial',
      ledName: 'Yellow LED',
      description: 'Coaxial',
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
      subtitle: 'Warm mid-bass and smooth treble',
    },
    Cinema: {
      label: 'Cinema',
      trayLabel: 'Cinema',
      subtitle: 'Extended sub-bass and airy highs',
    },
    Game: {
      label: 'Game Focus',
      trayLabel: 'Game',
      subtitle: 'Tames desk resonance and imaging',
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
      subtitle: 'Multi-band parametric EQ',
    },
  },
  requiresTrack: {
    v2Lite: 'Needs v2-lite',
    v2Full: 'Needs v2-full',
    v2Debug: 'Needs v2-debug',
  },
  actions: {
    closeErrorAriaLabel: 'Dismiss error banner',
    closeDialogAriaLabel: 'Close dialog',
    dismissToastAriaLabel: 'Dismiss notification',
    closeTrayAriaLabel: 'Close quick panel',
    retryConnect: 'Retry',
    upgradeNow: 'Upgrade',
    moreInfoTitle: 'Details',
    moreInfoAriaLabel: 'More details',
  },
  states: {
    on: 'ON',
    off: 'OFF',
    locked: 'LOCKED',
    mute: 'MUTE',
  },
  volumeSteps: {
    groupAriaLabel: 'Master volume step and mute controls',
    stepDownAriaLabel: (steps: number) =>
      `Decrease volume by ${steps} ${steps === 1 ? 'step' : 'steps'}`,
    stepUpAriaLabel: (steps: number) =>
      `Increase volume by ${steps} ${steps === 1 ? 'step' : 'steps'}`,
    muteToggleAriaLabel: 'Toggle mute',
  },
  persistence: {
    temporaryLabel: 'Temp',
    persistentLabel: 'Saved',
    temporaryOnlyBadge: 'Temp only',
    sessionOnlyBadge: 'Session only',
    persistentOnlyBadge: 'Saved',
    dualModeGroupAriaLabel: 'Choose persistence mode: temporary or saved',
    temporaryTooltip:
      'Temp (session only): resets on power off with no speaker storage wear; ideal for frequent fine-tuning and auditioning',
    persistentTooltip:
      'Saved (speaker memory): kept after restart; writes once only when released with a changed value, safe for routine settings',
    temporaryOnlyTooltip:
      'Temp (session only): resets on power off with no speaker storage wear; ideal for frequent fine-tuning and auditioning',
    sessionOnlyTooltip:
      'Temporary on stock firmware (resets on power off); upgrade to v2 to keep on boot',
    persistentOnlyTooltip: 'Saved = written to speaker memory automatically',
  },
  tray: {
    inputSwitchTitle: 'Input',
    flashGuardShort: 'Use speaker knob on stock firmware, or upgrade to v2',
    flashGuardShortUsb: 'Stock USB uses speaker knob; Bluetooth supports OS volume keys',
    flashGuardShortBt: 'Stock BT supports OS volume keys or knob; upgrade to v2 for slider',
    v2LiteUacHint: 'Use OS volume or knob on v2-lite; upgrade to v2-full for slider',
    connectingHint: 'Connecting to speaker, please wait',
    offlineHint: 'Connect via USB-C or Bluetooth',
    linuxUsbDeniedHint: 'MM3A detected over USB; access permission required',
    authorizeUsbButton: 'Authorize USB',
    pinTooltip: 'Pinned on top (click to unpin)',
    unpinTooltip: 'Pin on top',
    dragHintAriaLabel: 'Drag quick popover header to move window',
    mutedLabel: 'Muted',
    masterVolumeLabel: 'Volume',
    modeAbsoluteBadge: 'Abs',
    modeRelativeBadge: 'Rel',
    volumeModeToggleTooltip: 'Switch volume mode (Absolute / Relative)',
    volumeScaleReadoutTooltip:
      'Linear 0.5 dB steps on v2 0–100; macOS, Windows, and Linux sliders use a nonlinear perceptual curve, so bar positions differ while actual dB loudness stays in sync',
    volumeSliderAriaLabel: 'Tray master volume slider',
    lrSwap: 'L/R Swap',
    autoSleep: 'Auto Sleep',
    minutesShort: (minutes: number) => `${minutes}m`,
    indicatorLed: 'LED',
    ledBlackout: 'OFF',
    btGame60ms: 'Low-Latency',
    eqPresetTitle: 'Quick EQ',
    quickPeqEmptyAction: 'Pin quick tunings in Console',
    quickPeqOfflineHint: 'Offline or read-only; click to open in workbench',
    quickPeqOpenWorkbenchTooltip: (name: string) => `Open in workbench: ${name}`,
    openMainConsole: 'Open Console',
  },
  notices: {
    snapshotRefreshed: 'Device status refreshed',
    connectionRestored: 'Speaker connected',
    connectionNotFound: 'No speaker found; check the USB cable or Bluetooth status',
    inputSwitched: (label: string) => `Switched to ${label}`,
    usbKeepBleAutoEnabled:
      'Auto-enabled "Keep Bluetooth in USB Mode" to prevent disconnect when switching to USB over Bluetooth',
    volumeStepped: (deltaText: string, volume: number, maxVolume = 100) =>
      `Volume ${deltaText} (${volume}/${maxVolume})`,
    muted: 'Muted',
    unmuted: 'Unmuted',
    lrReversed: 'L/R channel swap on',
    lrRestored: 'Standard stereo restored',
    monoEnabled: 'Mono monitoring on',
    monoDisabled: 'Stereo monitoring restored',
    btGameEnabled: '60ms Bluetooth game mode on',
    btGameDisabled: '60ms Bluetooth game mode off',
    offTimerEnabled: (minutes: number) => `Power-off timer set for ${minutes} min`,
    offTimerDisabled: 'Power-off timer canceled',
    eqPresetApplied: 'Quick EQ applied',
    quickPeqPinned: (title: string) => `Pinned "${title}" to Console and Tray`,
    quickPeqUnpinned: (title: string) => `Unpinned "${title}"`,
    communityPresetApplied: (title: string) => `Applied preset: ${title}`,
    communityPresetFailed: 'Write failed; load into workbench preview and retry',
    communitySignedIn: (region: string) => `Signed in to Hub (${region})`,
    communitySignedOut: 'Signed out',
    communityRegistered: (username: string) => `Account ${username} created; sign in now`,
    communityWebOpened: 'Opened MOONDROP Hub Web in browser',
    communityPresetPublished: (title: string) => `Published preset: ${title}`,
    autoeqApplied: (curve: string) => `Applied room calibration (${curve})`,
    roomSweepCompleted: (points: number) => `Room sweep complete (${points} points)`,
    apoImported: (count: number) => `Imported ${count} EQ filters`,
    apoExported: 'Exported Equalizer APO text',
    btPairingEntered: 'Bluetooth pairing enabled',
    btPdlCleared: 'Bluetooth pairing history cleared',
    btPairClearedAndPoweredOff: 'Pairings cleared and speaker powered off',
    multipointLabsEnabled: 'Bluetooth Multipoint on (LDAC disabled)',
    multipointLabsDisabled: 'Bluetooth Multipoint off',
    i2cRegisterRead: (bus: string, reg: string) => `Read bus ${bus} reg ${reg}`,
    i2cRegisterWritten: (bus: string, reg: string) => `Wrote bus ${bus} reg ${reg}`,
    debugRamSnapshotCaptured: 'Diagnostic snapshot captured',
    debugAgentArmed: 'Debug agent armed',
    debugAgentDisarmed: 'Debug agent disarmed',
    bootDefaultInputChanged: (label: string) => `Default power-on input: ${label}`,
    usbKeepaliveEnabled: 'Bluetooth keepalive on USB enabled',
    usbKeepaliveDisabled: 'Bluetooth keepalive on USB disabled',
    followLastSource: 'Follow last source',
    automationSaved: 'Shortcuts & scenes saved',
    hotkeyTriggered: (label: string) => `Triggered: ${label}`,
    sceneRuleTriggered: (appName: string) => `Switched to ${appName} scene`,
    firmwarePreviewSwitched: (label: string) => `Preview mode: ${label}`,
    themeChanged: (label: string) => `Theme: ${label}`,
    glassModeChanged: (label: string) => `Glass material: ${label}`,
    glassIntensityChanged: (label: string) => `Glass intensity: ${label}`,
    localeChanged: (localeName: string) => `Language: ${localeName}`,
    pureMonitorEnabled: 'Pure Monitor mode on',
    pureMonitorDisabled: 'Acoustic Assistant restored',
    avatarUpdated: 'Custom avatar updated',
    avatarReset: 'Default avatar restored',
    customThemeSaved: (name: string) => `Saved theme: ${name}`,
    customThemeDeleted: (name: string) => `Deleted theme: ${name}`,
    customThemeImported: (name: string) => `Imported theme: ${name}`,
    customThemeExported: (name: string) => `Copied theme JSON: ${name}`,
    linuxUsbAuthorized: 'USB access authorized; connecting',
    linuxUsbAuthCancelled: 'Authorization canceled',
    manualCommandCopied: 'Copied terminal command',
    otaExitBlocked: (seconds: number) =>
      `Firmware update in progress; wait about ${seconds}s before closing`,
    otaExitBlockedGeneric: 'Firmware update in progress; wait for completion before closing',
    otaNavigationLocked: 'Navigation locked during firmware update',
  },
} satisfies Messages['common'];
