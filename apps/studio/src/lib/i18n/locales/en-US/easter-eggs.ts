import type { Messages } from '../../types';

export const easterEggs = {
  secretQuotes: [
    'Acoustic Note #01: Wooden desks often create a first-order reflection peak around 140–200 Hz; a gentle 2–3 dB narrow cut cleans up nearfield bass.',
    'Acoustic Note #02: Human hearing is less sensitive to bass and upper treble at low levels; subtle ISO 226 loudness compensation keeps late-night listening full.',
    'Acoustic Note #03: Place both speakers and your listening spot in an equilateral triangle with tweeters aimed at ear height for a stable center image.',
    'Acoustic Note #04: After adding positive PEQ boost, apply matching negative pre-gain headroom to keep digital peaks free from clipping.',
    'Acoustic Note #05: Smooth vocal imaging relies on consistent phase alignment across the crossover region and symmetrical speaker placement.',
    'Acoustic Note #06: Try typing Up Up Down Down Left Right Left Right B A outside text inputs to reveal the hidden VDSF Overdrive theme.',
    'Acoustic Note #07: Room boundaries reinforce low frequencies; leaving 15–30 cm of breathing space behind the speakers often works better than heavy EQ cuts.',
    'Acoustic Note #08: Placing a thin felt or acoustic desk mat in front of your speakers softens early high-frequency reflections for smoother vocals and sharper imaging.',
    'Acoustic Note #09: Checking placement with mono fold-down quickly reveals asymmetry—if vocals suddenly sound hollow, verify speaker spacing and nearby reflective surfaces.',
    'Acoustic Note #10: Gently angling desktop monitors upward toward ear height improves upper-mid clarity and reduces coloration from desktop reflections.',
    'Acoustic Note #11: For nearfield tuning, shape overall tonal balance with wide Q filters first, then tame room resonance peaks with narrow Q cuts for natural results.',
    'Acoustic Note #12: Taking a few quiet minutes after an hour of focused listening resets ear fatigue and lets subtle spatial details stand out again.',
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
    expandTooltip: 'Show Acoustic Assistant',
    collapseTooltip: 'Pure Monitor Mode (hide assistant)',
    pureMonitorCollapsedHint: 'Pure mode active; click right to restore',
    offlineStandbyLine: 'Waiting for MM3A via USB-C or Bluetooth',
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
        tagline: 'Silver-blue twin-tails · calm researcher',
      },
      haru: {
        name: 'Sakura Haru',
        shortName: 'Haru',
        tagline: 'Sakura wavy bob · cheerful partner',
      },
      luna: {
        name: 'Night-Flight Luna',
        shortName: 'Luna',
        tagline: 'Cat-ear violet · midnight companion',
      },
    },
    expressions: {
      calm: {
        label: 'Calm Standby',
        chip: 'Ready',
        line: 'Acoustic path ready. Pick a curve today.',
      },
      listening: {
        label: 'Audio Rhythm',
        chip: 'Grooving',
        line: 'Signal flowing smoothly across your desk.',
      },
      muted: {
        label: 'Quiet Mute',
        chip: 'Speaker Muted',
        line: 'Speaker muted. Tap anytime to resume.',
      },
      tuning: {
        label: 'PEQ Focus',
        chip: 'Tuning',
        line: 'EQ workbench ready with clip protection.',
      },
      monitoring: {
        label: 'Active Monitor',
        chip: 'Monitor',
        line: 'Stereo imaging steady with crisp detail.',
      },
      guarding_flash: {
        label: 'Safe Guard',
        chip: 'Protected',
        line: 'Stock mode active with storage protection.',
      },
      ota_escort: {
        label: 'OTA Escort',
        chip: 'Escort',
        line: 'Keep AC power and Bluetooth steady.',
      },
      night_owl: {
        label: 'Night Lounge',
        chip: 'Night',
        line: 'Late night. Dim LED and keep levels soft.',
      },
      secret_overdrive: {
        label: 'Overdrive',
        chip: 'Overdrive',
        line: 'VDSF Overdrive theme active.',
      },
      happy_tap: {
        label: 'Happy Tap',
        chip: 'Cheerful',
        line: 'Thanks for the tap. Enjoy your music.',
      },
    },
    tapLines: [
      'A gentle nod back. Want to switch an EQ preset or check the mix?',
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
      firmwareIdleLine:
        'Follow the steps to prepare and verify; escort begins once flashing starts',
      unmuteSpeakerTooltip: 'Click to unmute speaker',
      speakerMutedReadonlyTooltip: 'Speaker is muted; use the speaker knob to unmute',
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
      menuTogglePopover: 'Quick Control',
      menuRoamingOn: 'Pin in Place',
      menuRoamingOff: 'Enable Roaming',
      menuOpenConsole: 'Open Main Console',
      menuRecallHome: 'Return to Studio',
      reactions: {
        volumeChanged: (step: number, maxStep = 100) =>
          `Volume set to ${step}/${maxStep}, right in the sweet spot ♪`,
        volumeHighCare: (step: number, maxStep = 100) =>
          `Volume ${step}/${maxStep} is quite loud for nearfield listening, please take care of your ears`,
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
      title: 'Companion Studio',
      subtitle: 'Customize character, avatar, size and behavior',
      previewHeading: 'Live Preview',
      previewTapHint: 'Tap character to test or switch state below',
      nameLabel: 'Nickname',
      namePlaceholder: 'Default character name',
      personaLabel: 'Characters',
      customAvatarLabel: 'Custom Local Avatar',
      customAvatarHint: 'PNG / WebP / JPEG / SVG (max 1.5 MB), stored locally',
      uploadButton: 'Upload',
      resetAvatarButton: 'Reset Art',
      sizeLabel: 'Sidebar Size',
      behaviorLabel: 'Interactions',
      audioReactiveTitle: 'Live Audio Rhythm',
      audioReactiveDesc: 'Glow reacts to live audio levels',
      interactiveBubbleTitle: 'Tap Quick Bubble',
      interactiveBubbleDesc: 'Tap for quick actions and notes',
      floatingCompanionTitle: 'Floating Desktop Pet',
      floatingCompanionDesc: 'Roams along the desktop edge',
      floatingOpacityLabel: 'Pet Opacity',
      customGreetingLabel: 'Custom Greeting',
      customGreetingPlaceholder: 'Leave blank for dynamic lines',
      pureMonitorTitle: 'Pure Monitor Mode',
      pureMonitorDesc: 'Hide assistant for minimal UI',
      resetDefaultsButton: 'Reset',
      doneButton: 'Done',
    },
  },
  festivals: {
    'new-year': {
      name: 'New Year',
      greeting: 'A new year begins. May every track bring clarity and warmth to your desk.',
      miaLine: 'Happy New Year. Looking forward to another year of quiet listening together.',
      dropName: 'New Year Stardust Cracker',
      dropSurprise:
        'Opened a New Year stardust cracker: wishing every album in your queue clarity and warmth all year.',
    },
    'spring-festival': {
      name: 'Lunar New Year',
      greeting:
        'Warm lanterns and fresh beginnings. Wishing you serene, resonant moments with family.',
      miaLine:
        'Lunar New Year greetings. A warm glow and a classic melody suit the evening nicely.',
      dropName: 'Spring Acoustic Lucky Pouch',
      dropSurprise:
        'Opened a Lunar New Year acoustic lucky pouch: Starlight Mia wishes your home warmth and a wide, silky soundstage.',
    },
    'lantern-festival': {
      name: 'Lantern Festival',
      greeting:
        'Warm lanterns and a full moon set a calm scene for acoustic strings and mellow vocals.',
      miaLine:
        'Happy Lantern Festival. Soft amber glow pairs gracefully with quiet instrumental music.',
      dropName: 'Warm Glow Lantern',
      dropSurprise:
        'Lit a warm glow lantern: the riddle tucked inside points straight to your favorite evening track.',
    },
    valentines: {
      name: "Valentine's Day",
      greeting: 'Soft acoustics and close vocals bring quiet warmth to the evening.',
      miaLine: "Happy Valentine's Day. A gentle vocal track feels especially fitting tonight.",
      dropName: 'Rose Phonograph Card',
      dropSurprise:
        'Opened a rose phonograph card: let intimate vocals and warm strings settle gently across your desk.',
    },
    'april-fools': {
      name: "April Fools' Day",
      greeting: 'No trick curves today—your nearfield reference stays flat and honest.',
      miaLine: 'No pranks in the tuning today, keeping every band clean and accurate.',
      dropName: 'Flat Reference Mystery Box',
      dropSurprise:
        'Opened a flat reference mystery box: inside is a 0.0 dB ruler-flat card with no secret bass prank attached.',
    },
    'labor-day': {
      name: 'Labor Day',
      greeting:
        'A welcome pause from busy days—brew a cup of coffee and let full albums play unhurried.',
      miaLine:
        'Happy Labor Day. Set the workload aside for a while and enjoy an unhurried listening session.',
      dropName: 'Holiday Vinyl Pass',
      dropSurprise:
        'Collected a holiday vinyl pass: Starlight Mia invites you to slow down and enjoy an afternoon album.',
    },
    '520-day': {
      name: '520 Day',
      greeting:
        'May every favorite vocal and chord bloom effortlessly across your nearfield stage.',
      miaLine: 'Happy 520. Queue up the track you love most for tonight.',
      dropName: 'Soundwave Love Letter',
      dropSurprise:
        'Opened a soundwave love letter: keeping the melodies you cherish centered in a clear stereo image.',
    },
    'childrens-day': {
      name: "Children's Day",
      greeting:
        'Keep a spark of curiosity—a bright day for animation soundtracks and playful melodies.',
      miaLine: "Happy Children's Day. Any age is the right age to revisit a nostalgic playlist.",
      dropName: 'Star Candy Paper Plane',
      dropSurprise:
        'Caught a star candy paper plane with a note from Sakura Haru wishing your desk endless curiosity.',
    },
    'dragon-boat': {
      name: 'Dragon Boat Festival',
      greeting:
        'Fresh bamboo leaves and an early summer breeze—an inviting afternoon for crisp acoustic tracks.',
      miaLine:
        'Wishing you peace on Dragon Boat Festival. Bright acoustic guitar or flute suits early summer well.',
      dropName: 'Emerald Mini Zongzi',
      dropSurprise:
        'Unwrapped an emerald mini zongzi containing a crisp early-summer listening note wishing you wellness.',
    },
    qixi: {
      name: 'Qixi Festival',
      greeting:
        'Beneath a quiet summer Milky Way, delicate strings and warm vocals drift softly through the evening.',
      miaLine:
        'Happy Qixi Festival. A cool starlight glow pairs effortlessly with a calm nocturne.',
      dropName: 'Starlight Magpie Charm',
      dropSurprise:
        'Found a starlight magpie charm: Night-Flight Luna tucked away a gentle starry chord for your summer evening.',
    },
    'mid-autumn': {
      name: 'Mid-Autumn Festival',
      greeting:
        'Under clear autumn moonlight, warm nearfield acoustics pair quietly with a cup of tea.',
      miaLine:
        'Happy Mid-Autumn Festival. Soft strings and acoustic vocals feel right under the moon.',
      dropName: 'Jade Rabbit Mooncake Box',
      dropSurprise:
        'Opened a jade rabbit mooncake box: soft moonlight acoustics are ready for a serene autumn night.',
    },
    'national-day': {
      name: 'National Day',
      greeting:
        'Crisp golden autumn holidays call for expansive symphonies and timeless live recordings.',
      miaLine:
        'Happy National Day holiday. A relaxed break is the best time to refine your favorite tuning curve.',
      dropName: 'Golden Autumn Firework',
      dropSurprise:
        'Lit a golden autumn firework: wishing every listening session over the holiday wide dynamics and ease.',
    },
    '1024-day': {
      name: '1024 Developer Day',
      greeting:
        'A quiet salute to everyone crafting code, acoustic measurements and audio software.',
      miaLine: 'Happy 1024 Day. Wishing you clean builds and crisp focus tracks.',
      dropName: 'Binary Soundwave Badge',
      dropSurprise:
        'Unlocked a binary soundwave badge: green builds, zero warnings and a clean focus playlist.',
    },
    halloween: {
      name: 'Halloween',
      greeting: 'Crisp autumn night and warm amber glow—time for an atmospheric soundtrack.',
      miaLine: 'Halloween atmosphere is glowing. A moody film score would fit right in tonight.',
      dropName: 'Pumpkin Candy',
      dropSurprise:
        'Collected a pumpkin candy: Night-Flight Luna tuned a subtle amber glow for a playful autumn soundtrack.',
    },
    christmas: {
      name: 'Christmas',
      greeting:
        'Winter snow drifts gently across the desk. Click falling gift boxes to unwrap a surprise.',
      miaLine:
        'Warm Christmas wishes. Set a cozy glow, unwrap a gift box and spin some winter jazz.',
      dropName: 'Winter Christmas Gift Box',
      dropSurprise:
        'Opened a winter Christmas gift box: Starlight Mia prepared warm lighting and cozy winter jazz for your desk.',
    },
  },
  giftDrop: {
    ariaLabel: 'Open seasonal gift',
    openedTitle: 'Opened a seasonal acoustic gift',
    showerStarted: 'Christmas gifts are falling. Click any gift box to open a surprise.',
    surprises: [
      'A handwritten winter listening card: an acoustic jazz trio pairs smoothly with warm desk lighting.',
      'An acoustic bookmark signed by Starlight Mia: wishing you silky treble and clean, natural bass.',
      'A symbolic set of mini isolation pads—imagine that 160 Hz desk reflection gently settling by 2 dB.',
      'A cup of warm cocoa from Starlight Mia, with a note to keep late-night nearfield levels gentle.',
      'A limited VDSF acoustic curve postcard printed with soft starlight gradients and winter notes.',
      'A pressed sakura keepsake from Sakura Haru, wishing your desk soundstage brightness and warmth.',
      'A midnight vinyl sticker from Night-Flight Luna, tagged for snowy nights and ambient electronica.',
      'An equilateral placement card wishing your center vocal image stays locked right above the screen.',
      'A winter equal-loudness tip: a subtle low-end and air lift at quiet levels restores natural fullness.',
      'A hidden stardust pin. Starlight Mia gives a quiet nod and wishes you a winter surrounded by great music.',
    ] as const,
  },
  secretKeywords: {
    snow: 'Secret keyword activated. Winter snowfall enabled.',
    xmas: 'Secret keyword activated. Christmas gifts are falling across the screen.',
    sakura: 'Secret keyword activated. Sakura petals enabled.',
  },
  ambientMiaLines: {
    snowfall: 'Soft winter snow is drifting outside. A warm vocal or jazz record fits the moment.',
    'sakura-petals':
      'Cherry blossom petals are floating across your desk—perfect for an airy, bright melody.',
    'starlight-aurora':
      'Beneath a quiet starlight aurora, detailed instrumental tracks feel calm and expansive.',
    'soundwave-fireflies':
      'Soft light motes are breathing with the soundstage—lovely to watch music come alive.',
  },
  theater: {
    invitePillLabel: (festivalName: string) => `${festivalName} Egg · Play`,
    inviteDismissAria: 'Dismiss seasonal easter egg invite',
    showBadgeLabel: (festivalName: string) => `${festivalName} Easter Egg`,
    showStopButton: 'Dismiss',
    showStopAria: 'Stop current easter egg show',
    badgeRippleSubline: 'Nearfield acoustic ripples are drifting across the stage',
    cardDismissAria: 'Dismiss surprise card',
    overdriveBadge: 'VDSF Holographic Overdrive',
    overdriveBody:
      'Full-width acoustic spectrum sweep and starlight scanline complete. Enjoy the overdrive view.',
    badgeCardTitle: 'Studio Acoustic Note',
    openedCounter: (count: number) => `${count} seasonal surprises collected`,
    keywords: {
      snow: 'Secret keyword · Winter Snowfall background enabled.',
      sakura: 'Secret keyword · Sakura Petals background enabled.',
      aurora: 'Secret keyword · Starlight Aurora background enabled.',
      xmas: 'Secret keyword · Christmas fairy-light and gift theater is now playing.',
      gift: 'Secret keyword · Seasonal interactive theater launched.',
      firework: 'Secret keyword · Lunar New Year chrysanthemum & willow fireworks launched.',
      lantern: 'Secret keyword · Glowing Kongming sky lanterns are rising from below.',
      moon: 'Secret keyword · Mid-Autumn golden moon and osmanthus theater launched.',
      '1024': 'Secret keyword · 1024 acoustic digital rain and Lissajous scope launched.',
      bubble: 'Secret keyword · Iridescent soap bubbles and origami planes launched.',
    },
    shows: {
      'new-year': 'Rising champagne-gold bubble streams · midnight ribbons · gilded popper',
      'spring-festival':
        'Aerial crimson-gold chrysanthemum & willow fireworks · Fu red packets & palace lanterns',
      'lantern-festival': 'Buoyant Kongming sky lanterns rising upward · warm candle glow & embers',
      valentines: 'Velvet crimson rose petals · warm candlelight bokeh · wax-sealed love letters',
      'april-fools':
        'Holographic 0.00 dB calibration prism · wobbly acoustic cube snapping to laser flat',
      'labor-day':
        'Golden-hour Tyndall sunbeams · sunlit dust motes · spinning vintage vinyl discs',
      '520-day': 'Pink-cyan acoustic heartbeat pulse line · concentric waves · glass heart prisms',
      'childrens-day':
        'Iridescent rising rainbow soap bubbles · looping origami airplanes with dotted trails',
      'dragon-boat': 'Diagonal emerald bamboo leaf sweeps · jade water ripples · zongzi & sachets',
      qixi: 'Shimmering Milky Way starbridge · Altair & Vega twin stars · silver origami magpies',
      'mid-autumn':
        'Volumetric golden full moon & Jade Rabbit silhouette · drifting ink clouds · osmanthus',
      'national-day': 'Dual-shell crimson-gold crackling firework salvos · autumn maple leaves',
      '1024-day':
        'Emerald-cyan acoustic digital rain · oscilloscope Lissajous loop · gold PCB chip',
      halloween: 'Purple-amber edge mist · flapping bat silhouettes · candle-eyed Jack-o-lanterns',
      christmas: 'Bokeh snowfall · twinkling top fairy-light garland · star comet · 3D gift boxes',
    },
  },
} satisfies Messages['easterEggs'];
