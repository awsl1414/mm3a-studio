export const onboarding = {
  welcome: {
    modalTitle: 'Welcome to MM3A Studio',
    modalSubtitle: 'A 30-second overview of connecting, firmware editions, and workspace tips',
    stepsAriaLabel: 'Quick-start steps',
    stepLabels: ['Connect', 'Editions', 'Highlights'] as const,
    step1: {
      usbTitle: 'USB-C Direct Connection',
      usbDesc:
        'Plug in on desktop for automatic detection, high-res monitoring, and live level metering.',
      usbLinuxNote:
        'On Linux, if USB access permission is needed, authorize in one click from Console or Settings.',
      bleTitle: 'Bluetooth Wireless',
      bleDesc: 'Control EQ, sources, and device preferences wirelessly on mobile and desktop.',
      bleKeepaliveNote:
        'Bluetooth stays on standby in normal USB mode. If Keep Bluetooth Alive in USB Mode is enabled, your OS lists two identically named devices; select the USB output for computer playback.',
      iosBleOnlyNote:
        'Connect directly over Bluetooth on iPhone and iPad with no extra adapter required.',
      androidPendingNote:
        'Direct speaker transport on Android is still in progress. Offline, you can still use the PEQ workbench, curve previews, and community presets.',
      connectedStatus: (deviceName: string) => `${deviceName} detected and ready to control.`,
      connectingStatus: 'Searching for and connecting to your MM3A speaker.',
      offlineStatus:
        'No speaker connected yet. You can still explore the EQ workbench, community, and settings.',
    },
    step2: {
      intro:
        'Stock 1.2.5 works right out of the box without flashing. Optional v2 wireless upgrades unlock finer controls.',
      colFeature: 'Capability',
      colStock: 'Stock 1.2.5 (Ready Now)',
      colCustom: 'Optional v2 (Wireless Unlock)',
      rows: {
        tuning: {
          feature: 'Everyday Tuning',
          stock: 'Works immediately with presets and 8-band PEQ',
          custom: 'Unlocks symmetric 18-band precision PEQ',
        },
        volume: {
          feature: 'Volume & OS Keys',
          stock: 'System Bluetooth volume; knob for USB mode',
          custom: '0–100 fine slider synced with OS volume keys',
        },
        inputs: {
          feature: 'Input Switching',
          stock: 'Cycle inputs using the speaker knob',
          custom: 'Direct 5-input switching and boot default source',
        },
        ledPower: {
          feature: 'LED & Power',
          stock: 'Off timer and standard indicator light',
          custom: '24-bit RGB dimming, blackout, and custom auto-sleep',
        },
      },
      reassurance:
        'Upgrading is completely optional. Whenever the speaker powers on over Bluetooth, you can return to Stock 1.2.5 in Firmware.',
    },
    step3: {
      desktopCards: {
        tray: {
          title: 'Tray Quick Popover',
          desc: 'Open from the system tray for quick tweaks. Unpinned by default (auto-hides on blur); click the top-right pin to stay on top, and drag the top bar to move.',
        },
        companion: {
          title: 'Acoustic Companion & Pure Mode',
          desc: 'Sidebar and floating companions react to playback; switch on Pure Monitor Mode in Settings anytime for a distraction-free layout.',
        },
        automation: {
          title: 'Shortcuts & App Automation',
          desc: 'Bind global hotkeys or automatically switch EQ and low-latency modes based on the active foreground app.',
        },
        glossary: {
          title: 'Built-In Audio Glossary',
          desc: 'Open Glossary from the sidebar footer anytime to look up Q factor, Bypass, or Temporary vs. Persistent modes.',
        },
      },
      mobileCards: {
        dock: {
          title: 'Floating Dock Gestures',
          desc: 'Press and slide left or right on the bottom dock to switch tabs smoothly. System back closes sheets and modals step by step.',
        },
        peq: {
          title: 'Mobile PEQ & Safe Audition',
          desc: 'Fine-tune EQ curves, compare raw audio with Bypass, and audition community presets safely without overwriting saved settings.',
        },
        firmware: {
          title: 'Wireless Firmware Updates',
          desc: 'Fetch, verify, and apply optional upgrades or stock rollbacks directly over Bluetooth in Device -> Firmware.',
        },
      },
    },
    actions: {
      skipForNow: 'Skip for now (reopen in Settings)',
      prev: 'Back',
      next: 'Next',
      startUsing: 'Get Started',
      exploreOfflineEq: 'Explore EQ & Community',
      continuePreview: 'Continue Preview',
    },
  },
  guides: {
    dismissAriaLabel: 'Dismiss tip',
    consoleDisconnectedDesktop: {
      title: 'MM3A speaker not connected',
      body: 'Follow the steps below to connect. Detection completes automatically in about 3 seconds with no restart needed.',
      steps: [
        'Make sure the speaker is powered on AC and connected via USB-C',
        'Or switch to Bluetooth input and pair MOONDROP MM3A in system settings',
        'While offline, you can still explore the EQ workbench, community, and themes',
      ] as const,
      retryAction: 'Retry Detection',
      exploreEqAction: 'Explore EQ',
      openWelcomeAction: 'Quick Guide',
    },
    consoleStockOverview: {
      title: 'Running Stock 1.2.5 (Ready out of the box)',
      body: 'Bluetooth control, built-in presets, and 8-band PEQ are ready to use. Items marked v2 (5-input switching, fine volume, lighting, sleep) can be unlocked optionally via wireless update.',
      firmwareAction: 'View Firmware Options',
    },
    consoleEverydayTips: {
      title: 'Console Quick Tips',
      body: 'Use the Temporary / Persistent pill beside controls to choose session-only or power-cycle saving. Pin up to 6 favorite tunings in Quick Tunings for one-click switching.',
      glossaryAction: 'Open Glossary',
    },
    eqWorkbenchTips: {
      title: 'EQ & Community Quick Tips',
      desktopBody:
        'Drag nodes on the curve to adjust, and press B or click Bypass to compare raw audio. Community Preview runs temporarily so you can audition safely before writing or pinning to Console.',
      mobileBody:
        'Tap a band pill to fine-tune frequency and gain, and tap Bypass to compare raw audio. Community Preview runs temporarily before you choose to write.',
      glossaryAction: 'About Bypass & Preview',
    },
    lightSleepGrouping: {
      title: 'Device Preferences Overview',
      body: 'Settings are grouped into LED, Sound & Boot, Power & Sleep, and Wireless. Auto-Sleep saves power after silence, while Off Timer powers down on a countdown. Wireless combination notes appear automatically when enabled.',
    },
    firmwareCalmOverview: {
      title: 'Three-Step Wireless Update',
      body: '1. Auto-fetch and verify image -> 2. Run connection preflight -> 3. Confirm and transfer over Bluetooth. Same-track reinstalls are supported, and Stock 1.2.5 rollback remains available whenever Bluetooth is reachable.',
    },
    automationExample: {
      title: 'Automation Example',
      body: 'For example, switch automatically to Game EQ with low latency when launching a game, then return to Monitor when switching back to a music player. On v2 USB mode, OS volume keys sync automatically.',
    },
    mobileDockScrub: {
      textDefault: 'Press and slide across the dock to switch tabs',
      textAndroid: 'Press and slide across the dock to switch tabs · Back closes sheets first',
    },
    trayFirstUse: {
      body: 'Unpinned by default (auto-hides on blur); click the top-right pin to stay on top, and drag the top bar to move.',
    },
  },
  hub: {
    sidebarGuideLabel: 'Guide',
    sidebarGuideTooltip: 'Open quick-start guide and feature checklist',
    mobileShortcutLabel: 'Quick Guide',
    glossaryFooterOnboardingLink: 'Quick Guide',
    settingsCardTitle: 'Onboarding & Help',
    settingsCardSubtitle:
      'Reopen the quick-start guide, browse the feature checklist, or restore dismissed page tips',
    progressBadge: (done: number, total: number) => `${done} / ${total} explored`,
    reopenWelcomeButton: 'Reopen Welcome Guide',
    openChecklistButton: 'Feature Checklist',
    restoreGuidesButton: (count: number) => `Restore Dismissed Tips (${count})`,
    allGuidesVisibleButton: 'All Page Tips Visible',
    guidesRestoredNotice: 'Restored all contextual page tips',
    checklistModalTitle: 'Feature Checklist',
    checklistModalSubtitle:
      'Explore MM3A Studio at your own pace. Completing matching actions checks items off automatically.',
    checklistOpenWelcomeLink: 'Reopen 3-Step Welcome',
    checklistOpenGlossaryLink: 'Open Audio & Feature Glossary',
    checklistGoButton: 'Open',
    checklistDoneBadge: 'Done',
    checklistToggleAria: (title: string) => `Toggle completed: ${title}`,
    checklistItems: {
      connect_speaker: {
        title: 'Connect your MM3A speaker',
        desc: 'Connect over USB-C or Bluetooth to sync input source, volume, and firmware capabilities.',
      },
      try_eq_or_community: {
        title: 'Try PEQ editing or Community Preview',
        desc: 'Audition a curated or community tuning in the workbench and compare raw sound with Bypass.',
      },
      customize_device_prefs: {
        title: 'Adjust LED, sleep, or wireless preferences',
        desc: 'Configure night blackout, auto-sleep timeout, prompt tone mute, or wireless modes.',
      },
      learn_firmware_tracks: {
        title: 'Review Stock 1.2.5 vs. optional v2',
        desc: 'Check your active firmware edition and the three-step wireless update workflow.',
      },
      explore_desktop_extras: {
        title: 'Explore tray popover, shortcuts & companion',
        desc: 'Try the draggable tray quick popover, app-linked automation, and optional desktop companion.',
      },
      personalize_appearance: {
        title: 'Personalize appearance, theme & glass',
        desc: 'Switch Light/Dark/System polarity, create a custom theme, or tune Liquid Glass optics.',
      },
    },
  },
} as const;
