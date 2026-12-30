import type { Messages } from '../../types';

export const easterEggs = {
  secretQuotes: [
    'Acoustic Note #01: Wooden desks often create a first-order reflection peak around 140–200 Hz; a gentle 2–3 dB narrow cut cleans up nearfield bass.',
    'Acoustic Note #02: Human hearing is less sensitive to bass and upper treble at low levels; subtle ISO 226 loudness compensation keeps late-night listening full.',
    'Acoustic Note #03: Place both speakers and your listening spot in an equilateral triangle with tweeters aimed at ear height for a stable center image.',
    'Acoustic Note #04: After adding positive PEQ boost, apply matching negative pre-gain headroom to keep digital peaks free from clipping.',
    'Acoustic Note #05: Smooth vocal imaging relies on consistent phase alignment across the crossover region and symmetrical speaker placement.',
    'Acoustic Note #06: Try typing Up Up Down Down Left Right Left Right B A outside text inputs to reveal the hidden VDSF Overdrive theme.',
  ] as const,
  moods: {
    calm: {
      badge: 'VDSF // STANDBY',
      expression: '✦ ‿ ✦',
      line: 'Acoustic path online. Which tuning curve are we listening to today.',
    },
    monitoring: {
      badge: 'PHASE // MONITOR',
      expression: '◉ ▽ ◉',
      line: 'Stereo channels and signal path are steady, with clear detail in focus.',
    },
    tuning: {
      badge: 'PEQ // TUNING',
      expression: '✧ ᴗ ✧',
      line: '8-band parametric EQ is ready; headroom is protected automatically during updates.',
    },
    guarding_flash: {
      badge: 'PROTECT // STORAGE',
      expression: '•̀ ᴗ •́',
      line: 'Running stock 1.2.5 standard mode with internal storage protection enabled.',
    },
    ota_escort: {
      badge: 'OTA // ESCORT',
      expression: '◈ _ ◈',
      line: 'Keep AC power and Bluetooth steady during upgrade, and wait a few seconds after transfer for reboot.',
    },
    night_owl: {
      badge: 'NIGHT // LOUNGE',
      expression: '☾ ᴗ ☾',
      line: 'Late night session — dim the front indicator or switch to equal-loudness to rest your ears.',
    },
    secret_overdrive: {
      badge: 'OVERDRIVE // ACTIVE',
      expression: '★ ▽ ★',
      line: 'VDSF Overdrive visual theme is now active for your listening session.',
    },
  },
  greetings: {
    'april-fools': {
      badge: 'APR 1 SPECIAL',
      message: 'April Fools greeting: keeping your nearfield reference flat and accurate today.',
    },
    '520-day': {
      badge: '520 SPECIAL',
      message: 'May every vocal you love bloom effortlessly across your nearfield soundstage.',
    },
    '1024-day': {
      badge: '1024 DEV DAY',
      message: 'Salute to everyone dedicated to acoustic measurement and audio engineering.',
    },
    christmas: {
      badge: 'WINTER SPECIAL',
      message:
        'Season greetings — set the front indicator to warm amber and spin a winter jazz album.',
    },
    'late-night': {
      badge: 'LATE NIGHT',
      message: 'Still listening past midnight? Keep levels gentle and give your ears a rest.',
    },
  },
  assistantSlot: {
    uploadTooltip: 'Import custom local artwork/avatar (stored locally only)',
    resetAvatarTooltip: 'Restore default Starlight Assistant icon',
    expandTooltip: 'Expand Acoustic Assistant',
    collapseTooltip: 'Switch to Pure Monitor Mode (hide assistant)',
    customAvatarAlt: 'Custom Acoustic Assistant avatar',
    defaultIconAriaLabel: 'Default Starlight Acoustic Assistant icon',
    pureMonitorCollapsedHint: 'Pure Monitor mode is active. Click the eye icon to restore.',
    offlineStandbyLine:
      'Standing by for MOONDROP MM3A — connect via USB-C or Bluetooth to auto-detect.',
  },
  avatarErrors: {
    invalid_file_type: 'Please select a valid local image file (PNG / WebP / JPEG / SVG).',
    file_too_large: 'Please keep custom artwork/avatar files within 1.5 MB.',
    invalid_data_url: 'Only valid local PNG / WebP / JPEG / SVG data:image/ URLs are supported.',
    read_failed: 'Failed to read the local image file. Check permissions and try again.',
    storage_quota_exceeded: 'Local storage quota exceeded. Compress the image and try again.',
    storage_write_failed: 'Failed to persist local preference; avatar was not saved.',
  },
  mascot: {
    personas: {
      mia: {
        name: 'Starlight Mia',
        shortName: 'Mia',
        tagline: 'Silver-blue twin-tails · calm acoustic researcher',
      },
      haru: {
        name: 'Sakura Haru',
        shortName: 'Haru',
        tagline: 'Sakura wavy bob · cheerful nearfield partner',
      },
      luna: {
        name: 'Night-Flight Luna',
        shortName: 'Luna',
        tagline: 'Cat-ear violet · late-night rhythm companion',
      },
    },
    expressions: {
      calm: {
        label: 'Calm Standby',
        chip: 'Ready',
        line: 'Acoustic path online. Which tuning curve would you like today.',
      },
      listening: {
        label: 'Audio Rhythm',
        chip: 'Grooving',
        line: 'Signal levels are flowing smoothly across your nearfield stage.',
      },
      muted: {
        label: 'Quiet Mute',
        chip: 'Muted',
        line: 'Shh, speaker output is muted right now. Tap anytime to resume.',
      },
      tuning: {
        label: 'PEQ Focus',
        chip: 'Tuning',
        line: '8-band parametric EQ is ready, with automatic headroom protection.',
      },
      monitoring: {
        label: 'Active Monitor',
        chip: 'Monitor',
        line: 'Stereo imaging and monitor controls are steady with crisp detail.',
      },
      guarding_flash: {
        label: 'Safe Guard',
        chip: 'Protected',
        line: 'Running stock 1.2.5 standard mode with storage protection active.',
      },
      ota_escort: {
        label: 'OTA Escort',
        chip: 'Escort',
        line: 'Guiding your firmware session. Keep AC power and Bluetooth steady.',
      },
      night_owl: {
        label: 'Night Lounge',
        chip: 'Night',
        line: 'Late night listening. Dim the indicator and keep levels gentle.',
      },
      secret_overdrive: {
        label: 'Overdrive',
        chip: 'Overdrive',
        line: 'VDSF Overdrive visual theme is active for your listening session.',
      },
      happy_tap: {
        label: 'Happy Tap',
        chip: 'Cheerful',
        line: 'Thanks for the pat. Always happy to keep your desk sound balanced.',
      },
    },
    tapLines: [
      'A gentle nod back. Want to switch an EQ preset or check the mix.',
      'Headphones on and listening closely. This track sounds crisp up close.',
      'Nearfield imaging feels steady. Remember to give your ears a short break.',
      'You can customize my outfit, card size, or greeting anytime in Settings.',
    ] as const,
    sizes: {
      compact: {
        label: 'Compact',
        detail: '108 px',
      },
      balanced: {
        label: 'Balanced',
        detail: '132 px',
      },
      showcase: {
        label: 'Showcase',
        detail: '152 px',
      },
    },
    slot: {
      customizeTooltip: 'Customize Acoustic Mascot',
      audioMeterAriaLabel: 'Live audio rhythm indicator',
      tapMascotAriaLabel: 'Tap to interact with mascot',
      stepOutHoverHint: 'Step onto desktop ♪',
      stepOutButtonTooltip: 'Step onto desktop as an interactive companion',
      recallButtonTooltip: 'Recall desktop companion back to the sidebar',
      desktopActiveTitle: (name: string) => `${name} is accompanying you on desktop`,
      recallActionLabel: 'Recall to Hub',
      desktopStatusRoaming: 'Strolling along the desktop edge',
      desktopStatusResting: 'Resting calmly along the desktop edge',
      desktopStatusDockTop: 'Peeking from the top edge of Quick Control',
      desktopStatusDockSide: 'Peeking beside the Quick Control popover',
      desktopStatusListening: 'Grooving along to your live audio stream',
      desktopStatusOta: 'Quietly escorting your wireless firmware session',
    },
    desktopPet: {
      stageAriaLabel: 'Desktop acoustic companion stage',
      hopOutGreeting: 'Stepped onto your desktop to listen along with you ♪',
      popoverGoodbye: 'Heading back to the desk edge whenever you need me',
      popoverDockedTop: 'Nice view from the top of Quick Control, ready to tune',
      popoverDockedSide: 'Peeking beside Quick Control, ready for your next track',
      menuAriaLabel: 'Desktop companion quick menu',
      menuPatHead: 'Pat Head',
      menuMute: 'Mute',
      menuUnmute: 'Unmute',
      menuTogglePopover: 'Toggle Quick Control',
      menuRoamingOn: 'Pin in Place',
      menuRoamingOff: 'Enable Roaming',
      menuOpenConsole: 'Open Main Console',
      menuRecallHome: 'Return to Studio',
      reactions: {
        volumeChanged: (step: number) => `Volume set to step ${step}, right in the sweet spot ♪`,
        volumeHighCare: (step: number) =>
          `Step ${step} is quite loud for nearfield listening, please take care of your ears`,
        muted: 'Shh, output is muted right now. Tap anytime to resume',
        unmuted: 'Sound is back, continuing your listening session ♪',
        inputSwitched: (sourceLabel: string) => `Switched to ${sourceLabel} input, ready to listen`,
        eqChanged: 'New tuning curve applied, enjoy the refreshed soundstage',
        modeToggled: 'Monitoring mode updated with crisp stereo balance',
        stockProtected: 'Running stock standard mode, please adjust volume on the speaker knob',
        otaEscort: 'Escorting wireless upgrade, keep AC power and Bluetooth steady',
      },
    },
    bubble: {
      closeAriaLabel: 'Close interactive bubble',
      muteAction: 'Mute',
      unmuteAction: 'Unmute',
      muteUnavailableTooltip:
        'Software mute is unavailable in this firmware mode; use the speaker knob',
      goToEqAction: 'Open EQ',
      goToConsoleAction: 'Console',
      nextNoteAction: 'Next Note',
      openCustomizerAction: 'Customize',
    },
    floating: {
      ariaLabel: 'Floating acoustic companion. Tap to interact or drag to dock at an edge',
      dragHintTooltip: 'Click to interact · Drag to dock · Double-click to customize',
    },
    customizer: {
      title: 'Acoustic Mascot Studio',
      subtitle:
        'Pick an original chibi character, local artwork, sidebar size and desktop companion behavior',
      previewHeading: 'Live Interactive Preview',
      previewTapHint: 'Tap the character to test reactions, or preview states below',
      nameLabel: 'Custom Nickname (up to 16 chars)',
      namePlaceholder: 'Leave blank to use the selected character name',
      personaLabel: 'Original Built-in Characters',
      customAvatarLabel: 'Custom Local Artwork / Avatar',
      customAvatarHint:
        'Supports PNG, WebP, JPEG, SVG up to 1.5 MB (large bitmaps auto-scaled to 512 px), stored locally only',
      uploadButton: 'Upload Image',
      resetAvatarButton: 'Restore Original Art',
      sizeLabel: 'Sidebar Card Size',
      behaviorLabel: 'Feature Integration & Interactions',
      audioReactiveTitle: 'Live Audio Rhythm',
      audioReactiveDesc:
        'Sync headphone glow and mini spectrum bars with real-time VU levels and mute state',
      interactiveBubbleTitle: 'Tap Reaction & Quick Bubble',
      interactiveBubbleDesc:
        'Tap the mascot for a spring reaction and floating quick actions without shifting layout',
      floatingCompanionTitle: 'Floating Desktop Companion',
      floatingCompanionDesc:
        'Pin a draggable, edge-snapping mini companion in the corner without blocking controls',
      floatingOpacityLabel: 'Floating Companion Opacity',
      customGreetingLabel: 'Custom Greeting Line (up to 48 chars)',
      customGreetingPlaceholder: 'e.g. Ready for crisp nearfield listening today',
      pureMonitorTitle: 'Pure Monitor Mode',
      pureMonitorDesc: 'Collapse sidebar illustration and pause floating companion for minimal UI',
      resetDefaultsButton: 'Reset Defaults',
      doneButton: 'Done',
    },
  },
} satisfies Messages['easterEggs'];
