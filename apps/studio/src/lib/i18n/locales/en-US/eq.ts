import type { Messages } from '../../types';

export const eq = {
  title: 'Parametric EQ · Real-Time RBJ Biquad Response',
  subtitle:
    'Click curve nodes or band cards below to tune frequency, gain, Q and filter type; batch commits lower headroom briefly to prevent pops',
  applyAtomicButton: 'Apply EQ + Headroom',
  preGain: {
    title: 'Pre-Gain Headroom (Anti-Clipping, [-128.0, 0.0] dB)',
    warning:
      'Only 0.0 dB or negative attenuation is allowed to prevent digital clipping. On stock 1.2.5 firmware, confirm settings before committing.',
  },
  bandEditor: {
    gainLabel: (bandNumber: number) => `Band #${bandNumber} Gain`,
    qLabel: (minQ: number, maxQ: number) => `Quality Factor (Q: ${minQ}–${maxQ})`,
    freqLabel: (minHz: number, maxHz: number) => `Center Frequency (${minHz}–${maxHz} Hz)`,
  },
  filterTypes: {
    Peaking: 'Peaking (PK)',
    LowShelf: 'Low Shelf (LS)',
    HighShelf: 'High Shelf (HS)',
    LowPass: 'Low Pass (LP)',
    HighPass: 'High Pass (HP)',
    Off: 'Bypass (OFF)',
  },
  curve: {
    svgAriaLabel: 'Parametric EQ RBJ biquad frequency response preview',
    selectBandAriaLabel: (bandNumber: number, freqHz: number) =>
      `Select band ${bandNumber} at ${freqHz} Hz`,
  },
  workbench: {
    title: (bandCount: number) => `${bandCount}-Band Parametric EQ Workbench`,
    subtitle:
      'Sculpt total and per-band response in real time via curve nodes or faders, with stash A/B and headroom protection',
    toggleTargetPanel: 'Targets',
    normalizeLabel: 'Normalize View',
    normalizeModeAbsolute: 'Absolute',
    normalizeModeRelative: 'Relative',
    normalizeReset: 'Reset Alignment',
    preGainShort: 'Pre-Gain',
    autoHeadroom: (db: string) => `Auto ${db} dB`,
    undo: 'Undo',
    redo: 'Redo',
    addBand: 'Add Band',
    removeBand: 'Remove Band',
    bandCounter: (active: number, total: number, hwLimit: number) =>
      `${active} active / ${total} total (device limit ${hwLimit})`,
    overflowHint: (total: number, hwLimit: number) =>
      `${total} bands total; bands beyond the ${hwLimit}-band device limit stay local for preview and export`,
    stockNotice:
      'On stock 1.2.5 firmware, confirm your tuning in the workbench before committing to help protect built-in storage.',
    dirtyBadge: 'Unsaved Changes',
    previewingSource: (name: string) => `Previewing: ${name}`,
    clearPreviewSource: 'Exit Preview',
    aiBandLimitBadge: (limit: number) => `Up to ${limit} bands`,
    aiGenerateWithLimit: (limit: number) => `Generate up to ${limit} bands`,
    bandPresets: {
      label: 'Band Layout',
      ariaLabel: 'Select MM3A parametric EQ band layout preset',
      chipLabel: (count: number) => `${count}B`,
      lockedTooltip: (count: number) =>
        `${count}-band layout requires upgrading to full custom firmware`,
      items: {
        '3': '3-Band · Minimal low, mid, and high tonal balance',
        '5': '5-Band · Bass extension, desk bounce, and presence',
        '8': '8-Band · Standard layout compatible with MOONDROP Hub',
        '10': '10-Band · Classic ISO 1-octave ten-band grid',
        '12': '12-Band · Dense 45–300 Hz bass and desk-mode control',
        '16': '16-Band · 1/3-octave low-end room calibration grid',
        '18': '18-Band · Full-resolution tuning with 25 Hz subsonic slot',
      },
    },
    zones: {
      subBass: 'Sub-Bass',
      bass: 'Bass',
      lowMid: 'Low Mid',
      mid: 'Mid',
      upperMid: 'Upper Mid',
      treble: 'Treble',
      air: 'Air',
    },
  },
  targetLibrary: {
    title: 'Target Curves',
    searchPlaceholder: 'Search target curves...',
    uploadButton: 'Import Curve',
    groupStandard: 'Reference',
    groupOfficial: 'Official',
    groupMine: 'My Curves',
    curvesTitle: 'Curve Overlays',
    curveOriginal: 'Original',
    curveEqualized: 'Equalized',
    curvePeqOnly: 'PEQ Delta',
    curveTarget: 'Target',
    curveStash: 'Stash Compare',
    emptyTargets:
      'No matching target curves found. Try another keyword or import a local CSV / TXT file.',
    loadingOfficial: 'Loading official target curves...',
  },
  channel: {
    filterLabel: 'Filter',
    gainLabel: 'Gain',
    freqLabel: 'Freq',
    qLabel: 'Q',
    enabledAria: (index: number) => `Toggle band ${index} active state`,
    extendedSlotBadge: 'Extended',
    scrollLeftAria: 'Scroll band channels left',
    scrollRightAria: 'Scroll band channels right',
    bankSwitcherAria: 'Switch multi-band fader bank view',
    bankRange: (start: number, end: number) => `Bank ${start}–${end}`,
    dualRowLabel: 'Dual Row',
  },
  rail: {
    presetLabel: 'Preset',
    reset: 'Reset',
    stash: 'Stash',
    abCompare: 'A/B',
    abViewingStash: 'Viewing Stash',
    autoEq: 'AutoEQ',
    importExport: 'Import / Export',
    upload: 'Publish',
    write: 'Write',
    stashTitle: 'Stashed Curves',
    stashSaveCurrent: 'Save Current Curve',
    stashEmpty: 'No stashed curves yet. Save the current curve above for A/B comparison.',
    stashLoad: 'Load',
    stashCompare: 'Compare',
    stashDelete: 'Delete',
    stashDefaultName: (n: number) => `Stash #${n}`,
  },
  proToolbar: {
    bypass: 'Bypass',
    bypassActive: 'Bypassed',
    sortByFreq: 'Sort Hz',
    compareDevice: 'Compare Device',
    compareDraft: 'Back to Draft',
    resetBand: 'Reset Band',
    clippingWarning: (peak: string) => `Peak exceeds 0 dB (${peak}). Align pre-gain headroom.`,
    alignPreGain: 'Align Headroom',
    yRangeLabel: 'Scale',
    doubleClickHint: 'Double-click to add · Scroll for Q · ⌘Z Undo',
  },
  curatedPresets: {
    title: 'MM3A Curated Acoustic Presets',
    subtitle: 'Tuned for placement, listening level, and taste. Preview locally before writing.',
    bandCount: (n: number) => `${n} bands`,
    loadPreview: 'Load Preview',
    activeBadge: 'Active',
    categories: {
      all: 'All',
      nearfield: 'Nearfield',
      high_volume: 'High Volume',
      low_volume: 'Low Volume',
      media_vocal: 'Media & Vocal',
      gaming: 'Gaming',
      reference: 'Reference',
    },
    volumeTags: {
      any: 'All Levels',
      low_mid: 'Low–Mid Level',
      high_spl: 'High-SPL Ready',
    },
    volumeAdvice: {
      highSplNotice:
        'Listening level is high with strong low-end boost. Try High-Volume Dynamic Guard for cleaner playback.',
      lowVolNotice:
        'At quiet listening levels, try Low-Volume Nearfield Precision for richer bass and treble balance.',
      applySuggested: 'Preview',
    },
    items: {
      mm3a_desktop_minimal_2b: {
        name: 'Minimal Desktop 2-Band',
        summary:
          'Gently tames desk-bounce mid-bass bloom while preserving the natural open midrange and treble.',
      },
      mm3a_near_wall_3b: {
        name: 'Near-Wall Bass Control',
        summary:
          'Reduces boundary bass buildup when placed close to walls or corners for cleaner imaging.',
      },
      mm3a_driver_safe_balance_4b: {
        name: 'Balanced Driver Care',
        summary:
          'Smooths sub-bass and mid-bass transitions for relaxed daily listening and composed dynamics.',
      },
      mm3a_warm_studio_5b: {
        name: 'Warm Nearfield Studio',
        summary:
          'Adds subtle mid-bass warmth and softens upper-mid edge for fatigue-free long sessions.',
      },
      mm3a_controlled_sub_6b: {
        name: 'Controlled Sub-Bass',
        summary: 'Extends low-end weight with tight transient control while avoiding muddiness.',
      },
      mm3a_vocal_podcast_6b: {
        name: 'Clear Vocal & Podcast',
        summary:
          'Cleans up lower-mid chestiness and lifts vocal presence for crisp podcasts and singing.',
      },
      mm3a_cinema_dialogue_6b: {
        name: 'Cinema Dialogue & Depth',
        summary:
          'Balances cinematic low-end scale with articulate speech clarity for desktop movie watching.',
      },
      mm3a_late_night_loudness_6b: {
        name: 'Late-Night Loudness',
        summary:
          'Applies gentle equal-loudness contour lift so quiet night sessions stay full and detailed.',
      },
      mm3a_fps_imaging_7b: {
        name: 'Competitive FPS Imaging',
        summary:
          'Trims low-end rumble and highlights spatial cues to make footsteps and direction easier to read.',
      },
      mm3a_vdsf_reference_8b: {
        name: 'VDSF Nearfield Reference',
        summary:
          'Precision nearfield calibration aligned with the MOONDROP VDSF target for neutral accuracy.',
      },
      mm3a_high_spl_guard_6b: {
        name: 'High-Volume Dynamic Guard',
        summary:
          'Controls excess sub-bass excursion and keeps mids and highs clean at elevated listening levels.',
      },
      mm3a_high_spl_max_clean_7b: {
        name: 'High-SPL Ultra Clean',
        summary:
          'Deeply optimizes low-end roll-off and upper-mid smoothness for composed, crisp loud playback.',
      },
      mm3a_low_vol_precision_6b: {
        name: 'Low-Volume Nearfield Precision',
        summary:
          'Tailored for quiet desk listening with refined bass contour and delicate treble micro-detail.',
      },
    },
  },
  autoeq: {
    title: 'Room Calibration AutoEQ · Solver',
    subtitle:
      'Paste or import CSV / REW measured frequency response to fit multi-band PEQ and anti-clipping headroom',
    loadSampleButton: 'Load Sample FR',
    importFileButton: 'Import CSV / TXT',
    measurementLabel: 'Measured Frequency Response (per line: Freq Hz, SPL dB)',
    measurementPlaceholder: 'e.g. 125, 85.4 or REW tab-delimited export...',
    targetCurveLabel: 'Target Acoustic Curve',
    targetCurves: {
      hifi: 'Hi-Fi Listening',
      monitor: 'Monitor Flat',
      movie: 'Movie Cinema',
      vocal: 'Nearfield Vocal',
    },
    maxBoostLabel: (db: string) => `Max Single-Band Boost Cap: +${db} dB`,
    maxBoostAriaLabel: 'AutoEQ maximum boost cap',
    freqRangeLabel: 'Fit Frequency Range',
    bandCountLabel: 'Target Bands',
    bandCountAriaLabel: 'Select AutoEQ target band count',
    bandCountHint: (limit: number) => `Current device supports up to ${limit} bands`,
    rangeFull: 'Full Range (20–20k Hz)',
    rangeBassOnly: 'Bass Only (20–500 Hz)',
    rangeMidBass: 'Low & Mids (20–2k Hz)',
    solveButton: 'Solve PEQ',
    solvingButton: 'Solving...',
    applySolutionButton: 'Apply Solution',
    rmsComparison: (before: string, after: string, preGain: string, points: number) =>
      `Solved (${points} pts): RMS Error ${before} dB -> ${after} dB · Recommended Pre-Gain ${preGain} dB`,
    roomSweep: {
      title: 'Room Microphone Log-Sweep',
      subtitle:
        'Plays a 20 Hz–20 kHz exponential sine sweep, deconvolves the room response and feeds AutoEQ',
      startButton: 'Start Mic Sweep',
      cancelButton: 'Cancel Sweep',
      phasePreparing: 'Requesting microphone access and preparing sweep signal...',
      phaseSweeping: 'Playing log-sweep and recording room response, please keep quiet...',
      phaseAnalyzing: 'Deconvolving impulse response and applying 1/6-octave smoothing...',
      phaseCompleted: 'Room response captured and loaded into AutoEQ.',
      clippingWarning:
        'Microphone input clipping detected. Lower playback volume or mic gain and re-measure.',
      metricsLine: (points: number, latencyMs: string, snrDb: string, peakDbfs: string) =>
        `${points} points · Latency ${latencyMs} ms · Est. SNR ${snrDb} dB · Peak ${peakDbfs} dBFS`,
      errorWebAudioUnavailable:
        'Web Audio or microphone capture is unavailable here. Import a measurement file instead.',
      errorMicPermissionDenied:
        'Microphone access was denied. Grant permission in system settings and retry.',
      errorSweepAborted: 'Room sweep measurement was canceled.',
      errorSignalTooQuiet:
        'Recorded level is too quiet. Check speaker volume and microphone placement, then retry.',
      errorInvalidRecording: 'Recorded sweep buffer was incomplete. Please run the sweep again.',
    },
  },
  apo: {
    title: 'Equalizer APO / REW Bidirectional Import & Export',
    subtitle:
      'Follows device active band limits and anti-clipping attenuation bounds with preview before apply',
    loadSampleButton: 'Load Sample APO',
    importButton: 'Parse & Preview',
    exportButton: 'Export Active APO',
    copyButton: 'Copy Text',
    copiedBadge: 'Copied',
    applyPreviewButton: 'Apply Preview Curve',
    textareaPlaceholder: 'Paste Preamp / Filter Equalizer APO or REW filter text...',
    textareaAriaLabel: 'Equalizer APO and REW text editor',
    previewSummary: (activeBands: number, safePreGain: string) =>
      `Parsed: ${activeBands} active filters · Recommended Pre-Gain ${safePreGain} dB`,
    bandLimitHint: (limit: number) =>
      `Current device supports importing and exporting up to ${limit} filter bands`,
    clampedPositiveNotice: (rawPreamp: string, safePreGain: string) =>
      `Positive Preamp (${rawPreamp} dB) detected and limited to ${safePreGain} dB to prevent digital clipping`,
  },
  community: {
    title: 'MOONDROP Official Tuning Community · MOONDROP Hub',
    subtitle:
      'hub.moondroplab.tech · Multi-region sync, favorites & one-click publish of active PEQ',
    signInButton: 'Sign In to MOONDROP Hub',
    signOutButton: 'Sign Out',
    regions: {
      cn: 'China Mainland (CN)',
      en: 'Global Overseas (EN)',
      jp: 'Japan (JP)',
      kr: 'Korea (KR)',
    },
    authTabSignIn: 'Sign In',
    authTabRegister: 'Register',
    accountLabel: 'Email or Username',
    accountPlaceholder: 'Enter your email or username',
    passwordLabel: 'Password',
    passwordPlaceholder: 'Enter password (used for this sign-in only)',
    showPasswordAriaLabel: 'Show password',
    hidePasswordAriaLabel: 'Hide password',
    submitLoginButton: 'Sign In & Sync',
    quickRegisterButton: 'Register Now',
    quickSignInButton: 'Back to Sign In',
    quickOpenWebButton: 'Open Official Web',
    webPortalButton: 'Open MOONDROP Hub Web (SMS code sign-in / Reset password / Bind phone)',
    register: {
      usernameLabel: 'Username',
      usernamePlaceholder: '3–32 characters',
      usernameLengthError: (min: number, max: number) =>
        `Username must be ${min}–${max} characters`,
      emailLabel: 'Email Address',
      emailPlaceholder: 'Enter your email for verification',
      emailInvalidError: 'Enter a valid email address',
      sendCodeButton: 'Send Code',
      sendingCodeButton: 'Sending...',
      resendCodeCountdown: (seconds: number) => `Resend in ${seconds}s`,
      codeSentNotice: (email: string) =>
        `Verification code sent to ${email}. Check your inbox and enter the code below.`,
      codeLabel: 'Email Verification Code',
      codePlaceholder: 'Enter the code from your email',
      passwordLabel: 'Password',
      passwordPlaceholder: '6–12 characters',
      passwordLengthError: (min: number, max: number) =>
        `Password must be ${min}–${max} characters`,
      confirmPasswordLabel: 'Confirm Password',
      confirmPasswordPlaceholder: 'Re-enter your password',
      confirmPasswordMismatchError: 'Passwords do not match. Check both fields and try again',
      submitButton: 'Create MOONDROP Account',
      submittingButton: 'Creating Account...',
    },
    searchPlaceholder: 'Search preset title, tag or author...',
    refreshButton: 'Refresh',
    publishToggleButton: 'Publish Active PEQ',
    publishTitlePlaceholder: 'Preset title (e.g. MM3A 60cm Desk Calibration)',
    publishSummaryPlaceholder: 'Listening notes and desk placement details...',
    publishTagPlaceholder: 'Tag (e.g. Nearfield / Vocal)',
    publishSubmitButton: 'Publish to Hub',
    publishSignInHint: 'Sign in to your MOONDROP Hub account before publishing presets',
    publishBandLimitBlocked: (activeCount: number, communityLimit: number) =>
      `MOONDROP Hub supports up to ${communityLimit} active bands (${activeCount} currently active). Reduce or bypass extra bands in the workbench before publishing`,
    publishInactiveOmittedHint: (activeCount: number, communityLimit: number) =>
      `All ${activeCount} active filters will be packaged into the standard ${communityLimit}-band community format; bypassed slots are omitted`,
    emptyPresets: 'No matching community presets found. Try another search keyword.',
    likeAriaLabel: (title: string) => `Toggle like on ${title}`,
    accountGuestTitle: 'Not Signed In',
    accountGuestHint:
      'Sign in to sync favorites, like presets and publish your own parametric EQ tunings',
    accountProfileBioEmpty: 'No bio yet',
    accountStatPublished: (count: number) => `${count} Published`,
    accountStatFavorites: (count: number) => `${count} Favorites`,
    scopeAll: 'All',
    scopeFeatured: 'Featured',
    scopeFavorites: 'Favorites',
    scopeMine: 'My Presets',
    sortLabel: 'Sort',
    sortOptions: {
      recommended: 'Recommended',
      likes: 'Most Liked',
      favorites: 'Most Favorited',
      downloads: 'Most Downloaded',
      comments: 'Most Discussed',
    },
    allTags: 'All Tags',
    favoriteAction: 'Favorite',
    favoritedAction: 'Favorited',
    unfavoriteAction: 'Unfavorite',
    localFavoriteBadge: 'Saved Locally',
    pinToConsole: 'Pin to Console',
    pinnedToConsole: 'Pinned',
    favoritesManageTitle: 'Manage Favorites',
    favoritesManageCount: (count: number) => `${count} favorited tunings`,
    favoritesManageCloudHint: 'Signed in to MOONDROP Hub; favorites sync with your account',
    favoritesManageGuestHint: 'Saved locally on this device; sign in to sync your cloud favorites',
    favoritesManageRefresh: 'Refresh Favorites',
    favoritesManagePruneStale: (count: number) => `Clean ${count} Stale Local`,
    favoritesManageSignIn: 'Sign In',
    previewInWorkbench: 'Load Preview',
    writeToDevice: 'Write',
    writeUnavailableHint:
      'Load into workbench preview first, or check your USB cable connection before writing',
    deletePreset: 'Delete Preset',
    bandCountTag: (count: number) => `${count}-Band`,
    preGainTag: (db: string) => `Pre ${db} dB`,
    downloadsLabel: (count: number) => `${count} downloads`,
    commentsLabel: (count: number) => `${count} comments`,
    loadingList: 'Loading community presets...',
    loadFailed: 'Could not load community presets. Check your network connection and try again.',
    retryButton: 'Retry',
    emptyFavorites:
      'No favorite presets yet. Favorite any preset in the gallery to find it quickly here.',
    emptyMine:
      'You have not published any presets yet. Share your tuning directly from the workbench.',
    clearFilters: 'Clear Filters',
    modalTitleAuth: 'Sign In or Register',
    modalTitlePublish: 'Publish Preset to Hub',
    comments: {
      openAriaLabel: (title: string, count: number) =>
        `View or post comments for ${title} (${count} comments)`,
      openTitle: 'Comments',
      modalTitle: 'Listening Comments',
      countBadge: (count: number) => `${count} comments`,
      previewButton: 'Load Preview',
      previewLoaded: 'Loaded',
      refreshButton: 'Refresh',
      loading: 'Loading listener comments...',
      loadErrorTitle: 'Could not load comments',
      postErrorTitle: 'Could not post comment',
      retryButton: 'Retry',
      emptyTitle: 'No comments yet',
      emptyHint:
        'Preview this curve in the workbench and share your desk placement and listening notes',
      composerLabel: 'Write a listening comment',
      composerPlaceholder: 'Share your desk placement, listening level, or sound impressions...',
      charCount: (current: number, max: number) => `${current} / ${max}`,
      shortcutHint: '⌘/Ctrl + Enter to post',
      submitButton: 'Post Comment',
      submittingButton: 'Posting...',
      guestNotice:
        'Sign in to post your listening feedback. Browsing comments remains open without signing in.',
      guestSignInButton: 'Sign In to MOONDROP Hub',
      unknownTime: 'Just now',
    },
    presets: {
      'hub-vdsf-nearfield': {
        title: 'VDSF Desktop Nearfield · 60cm',
        tag: 'Official',
        summary:
          'Compensates 160 Hz wooden desk bounce and nearfield angle while keeping midrange transitions seamless.',
      },
      'hub-late-night-loudness': {
        title: 'Late-Night Equal-Loudness',
        tag: 'Featured',
        summary:
          'Follows ISO 226 contours to preserve full bass weight and clear dialogue at -30 dB late-night levels.',
      },
      'hub-anime-vocal': {
        title: 'Crisp Female Vocal (Harman + VDSF)',
        tag: 'Vocal',
        summary:
          'Gently trims 250 Hz chestiness, lifts 2.5 kHz presence and tames 6 kHz sibilance.',
      },
    },
  },
} satisfies Messages['eq'];
