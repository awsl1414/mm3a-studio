import type { Messages } from '../../types';

export const settings = {
  themes: {
    title: 'Appearance & Theme Studio',
    subtitle:
      'Choose a built-in palette or create, customize and share JSON themes synced across the main console and quick popover',
    followSystemTitle: 'Follow System Theme (Recommended)',
    followSystemDesc:
      'Automatically switches between Starlight Monitor and Sakura Sky with your OS appearance; picking any theme card switches to manual mode',
    followSystemAriaLabel: 'Follow system theme',
    followSystemActiveBadge: (schemeLabel: string) => `System · ${schemeLabel}`,
    manualModeBadge: 'Manual',
    builtinHeading: 'Built-in Themes',
    customHeading: 'Custom Themes',
    activeBadge: 'Active',
    darkSchemeLabel: 'Dark Base',
    lightSchemeLabel: 'Light Base',
    newThemeButton: 'New Custom Theme',
    importJsonButton: 'Import JSON Theme',
    emptyCustomHint:
      'No custom themes yet. Click "New Custom Theme" or import a JSON theme package to get started.',
    editButton: 'Edit',
    exportButton: 'Export',
    deleteButton: 'Delete',
    importDialogTitle: 'Import Custom Theme (JSON)',
    importPlaceholder:
      'Paste exported custom theme JSON here. All color tokens are validated before saving.',
    importConfirmButton: 'Validate & Import',
    importCancelButton: 'Cancel',
    editor: {
      createTitle: 'Create Custom Theme',
      editTitle: 'Edit Custom Theme',
      livePreviewBadge: 'Live Preview',
      nameLabel: 'Theme Name (1–32 characters)',
      namePlaceholder: 'e.g. Midnight Monitor / Daylight Studio',
      baseSchemeLabel: 'Base Scheme',
      cloneFromLabel: 'Start from Palette',
      tokensLabel: 'Semantic Color Tokens (#RRGGBB only)',
      saveButton: 'Save & Apply',
      cancelButton: 'Cancel',
      tokenNames: {
        bg: 'Canvas Background',
        surface: 'Sidebar & Header Surface',
        panel: 'Card Surface',
        elevated: 'Elevated & Input Surface',
        border: 'Border Line',
        ink: 'Primary Text',
        muted: 'Secondary Text',
        accentCyan: 'Primary Accent (Cyan)',
        accentRose: 'Secondary Accent (Rose)',
        accentAmber: 'Highlight & Primary Action (Amber)',
      },
      validationErrors: {
        invalid_json: 'Invalid JSON format. Verify the pasted text is a valid theme file.',
        invalid_name: 'Theme name is required and must be at most 32 characters.',
        invalid_base_scheme: 'Base scheme must be either dark or light.',
        invalid_token: (field: string) =>
          `Color field "${field}" is invalid. Enter a standard #RRGGBB hex color.`,
      },
    },
  },
  language: {
    title: 'Interface Language',
    subtitle: 'Syncs immediately across the main console, quick popover and native tray menu',
    options: {
      'zh-CN': {
        label: 'Simplified Chinese',
        nativeName: 'Chinese (zh-CN)',
      },
      'en-US': {
        label: 'English',
        nativeName: 'English (US)',
      },
    },
  },
  linuxUsb: {
    title: 'Linux USB Device Access',
    subtitle:
      'Grant the active desktop session USB access to MM3A so the speaker connects automatically without replugging',
    states: {
      not_applicable: 'Not Applicable',
      authorized: 'Authorized',
      permission_denied: 'Action Required',
      rule_missing: 'Not Configured',
    },
    statusDesc: {
      authorized:
        'USB access permissions for MM3A are active. Connect the USB-C cable to link automatically.',
      permission_denied:
        'MOONDROP MM3A was detected over USB, but the current account lacks device access permission. Authorize below to connect immediately.',
      rule_missing:
        'Linux USB access rules for MM3A are not installed yet. Configure once for seamless plug-and-play USB connections.',
    },
    rulePathLabel: 'Permission Rule Path',
    rulePathUninstalled: 'Not installed',
    detectedNodesLabel: 'Detected USB Device Nodes',
    detectedNodesNone: 'No connected USB device detected right now',
    authorizeButton: 'Authorize USB Access',
    reauthorizeButton: 'Re-authorize / Update Rules',
    authorizingButton: 'Waiting for System Authorization...',
    recheckButton: 'Re-check',
    pkexecUnavailableHint:
      'No graphical system authorization agent was detected. Copy and run this command in a terminal:',
    manualCommandTitle: 'Fallback Terminal Command',
    copyCommandButton: 'Copy Command',
    copiedCommandButton: 'Copied',
  },
  windowAndTray: {
    title: 'Window, Tray & System Integration',
    subtitle:
      'Configure main window closing, launch at login and how the desktop quick popover pins or hides',
    minimizeTitle: 'Minimize to Tray on Close',
    minimizeDesc: 'Keep running in the system tray when closing the main console window',
    minimizeAriaLabel: 'Minimize to tray on close',
    launchAtLoginTitle: 'Launch at Login',
    launchAtLoginDesc: 'Start automatically on desktop sign-in and restore speaker connection',
    launchAtLoginAriaLabel: 'Launch at login',
    popoverPinnedTitle: 'Keep Quick Popover Always on Top',
    popoverPinnedDesc:
      'Pin the quick control popover above other windows for effortless volume and source tweaks',
    popoverPinnedAriaLabel: 'Keep quick popover always on top',
    popoverAutoHideTitle: 'Auto-Hide Quick Popover on Outside Click',
    popoverAutoHideDesc:
      'Off by default so dragging or switching apps never closes it unexpectedly. Applies only when unpinned.',
    popoverAutoHideAriaLabel: 'Auto-hide quick popover on outside click',
  },
  assistant: {
    title: 'Acoustic Mascot & Pure Monitor Mode',
    subtitle:
      'Customize the original chibi mascot character, card size, live audio rhythm, floating companion and pure monitor mode',
    pureMonitorTitle: 'Pure Monitor Mode',
    pureMonitorDesc:
      'Collapse the mascot illustration and pause the floating companion for a distraction-free tool layout',
    pureMonitorAriaLabel: 'Pure Monitor Mode',
    avatarTitle: 'Custom Mascot Avatar / Artwork',
    avatarDesc:
      'Supports local PNG, WebP, JPEG or SVG images up to 1.5 MB, stored only in local app storage',
    uploadAvatarButton: 'Upload Local Image',
    resetAvatarButton: 'Restore Default Art',
    openStudioButton: 'Open Mascot Studio',
    resetConfigButton: 'Reset Defaults',
    personaTitle: 'Original Built-in Characters',
    nameTitle: 'Custom Nickname',
    namePlaceholder: 'Leave blank for default character name (max 16 chars)',
    sizeTitle: 'Sidebar Card Size',
    sizeDesc: 'Fixed height per tier keeps zero layout shift across all views',
    audioReactiveTitle: 'Live Audio Rhythm',
    audioReactiveDesc: 'Sync headphone glow and mini equalizer bars with live VU and mute state',
    audioReactiveAriaLabel: 'Live audio rhythm',
    interactiveBubbleTitle: 'Tap Reaction & Quick Bubble',
    interactiveBubbleDesc:
      'Tap the character for a bounce reaction and quick actions for mute, EQ and acoustic notes',
    interactiveBubbleAriaLabel: 'Tap reaction and quick bubble',
    floatingCompanionTitle: 'Floating Desktop Companion',
    floatingCompanionDesc: 'Show a draggable, edge-snapping mini companion in the corner',
    floatingCompanionAriaLabel: 'Floating desktop companion',
    floatingOpacityTitle: 'Floating Companion Opacity',
    customGreetingTitle: 'Custom Greeting Line',
    customGreetingPlaceholder: 'Leave blank for context-aware lines (max 48 chars)',
  },
  communityRegion: {
    title: 'MOONDROP Community Default Region',
    subtitle: 'Default service region selected when signing in or browsing community tunings',
  },
  notifications: {
    title: 'System Notifications',
    subtitle:
      'Manage OS notification permissions, background event categories and daily greeting deduplication without cluttering the window',
    permissionLabel: 'Permission',
    permissionStates: {
      granted: 'Allowed',
      prompt: 'Not Requested',
      denied: 'Denied',
      unsupported: 'Unsupported',
    },
    permissionHints: {
      granted:
        'System notifications are enabled for MM3A Studio. Background events and daily greetings follow the category toggles below.',
      prompt:
        'Notification permission has not been granted yet. Select Authorize Notifications to receive background device, update and scene alerts.',
      denied:
        'System notifications are currently denied. Enable notifications for MM3A Studio in your OS notification settings, then try again.',
      unsupported:
        'Native system notifications are unavailable in this environment. Important feedback stays visible inside the app.',
    },
    authorizeButton: 'Authorize Notifications',
    authorizingButton: 'Requesting...',
    sendTestButton: 'Send Test Notification',
    sendingTestButton: 'Sending...',
    refreshPermissionButton: 'Refresh',
    testNotificationTitle: 'MM3A Studio Test Notification',
    testNotificationBody:
      'Native system notifications are working properly for background status and daily reminders',
    testFeedback: {
      sent: 'Test notification delivered to your system notification center.',
      permissionDenied:
        'Notification permission is not granted. Enable notifications in OS settings before testing.',
      unsupported: 'Native system notifications are not supported in this environment.',
      cooldownSuppressed: 'Notifications were sent too recently. Try again in a moment.',
      pluginError: (detail: string) => `Failed to deliver system notification: ${detail}`,
      disabled: 'System notifications are currently turned off.',
    },
    masterToggleTitle: 'Enable System Notifications',
    masterToggleDesc:
      'Pauses all OS-level alerts while keeping brief in-app feedback capsules and inline status banners',
    masterToggleAriaLabel: 'Enable system notifications',
    categoriesHeading: 'Notification Categories',
    categories: {
      deviceEvents: {
        title: 'Device Connection Changes',
        desc: 'Notify when MM3A connects or disconnects in the background with automatic cooldown',
        ariaLabel: 'Device connection notifications',
      },
      otaEvents: {
        title: 'Firmware Update Status',
        desc: 'Notify when wireless updates complete, stop early, hold in background or block exit',
        ariaLabel: 'Firmware update notifications',
      },
      automationAndPower: {
        title: 'Automation Scenes & Wake Recovery',
        desc: 'Notify when foreground scene rules switch profiles or connection restores after sleep',
        ariaLabel: 'Automation and wake notifications',
      },
      careGreetings: {
        title: 'Late-Night & Seasonal Greetings',
        desc: 'Delivered at most once per calendar day as a system notification instead of a persistent banner',
        ariaLabel: 'Late-night and seasonal greeting notifications',
      },
      trayHints: {
        title: 'Minimize to Tray Hint',
        desc: 'Show a one-time notice the first time closing the main window keeps the app in the tray',
        ariaLabel: 'Minimize to tray hint notification',
      },
    },
  },
  ambient: {
    title: 'Ambient Effects & Seasonal Surprises',
    subtitle:
      'Optional subtle visual atmosphere and seasonal surprises, off by default for focused listening',
    modeLabel: 'Full-Window Atmosphere',
    intensityLabel: 'Effect Density',
    modes: {
      off: { name: 'Off', desc: 'Clean zero-particle interface, enabled by default' },
      snowfall: {
        name: 'Winter Snowfall',
        desc: 'Three-layer crystalline snow drifting gently in the breeze',
      },
      'sakura-petals': {
        name: 'Sakura Petals',
        desc: 'Dimensional cherry blossom petals swirling in a soft breeze',
      },
      'starlight-aurora': {
        name: 'Starlight Aurora',
        desc: 'Soft aurora ribbons with delicate stardust meteors',
      },
      'soundwave-fireflies': {
        name: 'Soundwave Fireflies',
        desc: 'Luminous acoustic motes breathing gently with live audio levels',
      },
      'festive-seasonal': {
        name: 'Seasonal Festive',
        desc: 'Automatically adapts atmosphere for classic and seasonal holidays',
      },
    },
    intensities: {
      subtle: 'Subtle',
      balanced: 'Balanced',
      vivid: 'Vivid',
    },
    festiveToggleTitle: 'Seasonal & Interactive Surprises',
    festiveToggleDesc:
      'Present interactive seasonal drops and Starlight Mia holiday greetings across 15 classic and festive dates',
    previewSectionTitle: 'Interactive Preview',
    previewFestivalLabel: 'Preview Festival',
    previewFestivalDrop: 'Trigger Festival Drop',
    previewChristmasGifts: 'Try Christmas Gift Drop',
    previewFireworks: 'Launch Stardust Fireworks',
    previewHint: 'Preview seasonal drops and fireworks anytime without changing your system date',
    suppressedPureMonitor:
      'Pure Monitor mode is active. Ambient effects and seasonal surprises are paused.',
    suppressedReducedMotion:
      'Respecting your system reduced-motion preference. Particle effects and seasonal drops are paused.',
    activeFestivalBadge: (name: string) => `Today · ${name}`,
    defaultOffBadge: 'Off by Default',
  },
  backup: {
    title: 'Local Data & Backup',
    subtitle:
      'Export or restore your tuning profiles, custom target curves, room measurements and workspace preferences across devices',
    privacyNote:
      'All sensitive keys and account sign-in credentials are automatically excluded from backup files.',
    exportTitle: 'Export Backup File',
    exportDesc:
      'Save a sanitized backup file locally for quick recovery after reinstalling or moving to another device',
    exportButton: 'Export Backup',
    exportingButton: 'Exporting...',
    exportSuccess: (fileName: string) => `Backup saved as ${fileName}`,
    importTitle: 'Restore from Backup',
    importDesc: 'Choose a previously exported backup file or paste backup content directly',
    modeLabel: 'Restore Mode',
    modes: {
      merge_keep_newer: {
        label: 'Merge (Keep Newer)',
        desc: 'Keep newer local records and apply only missing or more recent entries from the backup',
      },
      replace_all: {
        label: 'Replace All',
        desc: 'Creates an automatic local safety copy first, then replaces current records with the backup',
      },
    },
    pickFileButton: 'Choose Backup File',
    pasteToggleButton: 'Paste Text',
    pastePlaceholder: 'Paste previously exported backup content here',
    importConfirmButton: 'Restore Data',
    importingButton: 'Restoring...',
    cancelButton: 'Cancel',
    emptyInputError: 'Choose a backup file or paste valid backup content first.',
    importSuccess: (summary: string) => `Local data restored (${summary}).`,
    summaryParts: {
      peq: (count: number) => `${count} tuning profiles`,
      targets: (count: number) => `${count} target curves`,
      measurements: (count: number) => `${count} room measurements`,
      favorites: (count: number) => `${count} favorite items`,
      settings: (count: number) => `${count} preference entries`,
      empty: 'no new or updated entries',
    },
    maintenance: {
      sectionTitle: 'Storage Health & Cache Cleanup',
      sectionDesc:
        'Check local data status and clear rebuildable cache without affecting your tuning profiles, preferences or account credentials',
      healthLabel: 'Data Status',
      healthOk: 'Healthy',
      healthRecovered: 'Auto-Recovered',
      healthWarning: 'Cleanup Suggested',
      statsRecordsLabel: 'Stored Records',
      statsSummary: (profiles: number, curves: number, favorites: number) =>
        `${profiles} profiles · ${curves} curves · ${favorites} favorites`,
      statsSpaceLabel: 'Space Used',
      statsSpaceDetail: (totalText: string, cacheText: string) =>
        `${totalText} total (${cacheText} cache)`,
      lastFreedLabel: 'Last Cleanup Freed',
      lastFreedNone: 'Already compact',
      cleanButton: 'Clear Cache & Optimize',
      cleaningButton: 'Optimizing...',
      cleanSuccessFreed: (freedText: string) => `Storage optimized. Freed ${freedText} of cache.`,
      cleanSuccessCompact: 'Storage optimized. Local storage is already compact.',
      loadingHint: 'Loading local storage summary...',
    },
  },
} satisfies Messages['settings'];
