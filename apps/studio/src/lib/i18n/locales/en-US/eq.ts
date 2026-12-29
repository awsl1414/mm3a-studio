import type { Messages } from '../../types';

export const eq = {
  title: '8-Band Parametric EQ · Real-Time RBJ Biquad Response',
  subtitle:
    'Click curve nodes or band cards below to tune frequency, gain, Q and filter type; batch commits duck headroom to prevent pops',
  importApoButton: 'Import Room Cal / APO',
  applyAtomicButton: 'Apply 8 Bands + Headroom',
  resetFlatButton: 'Reset Flat',
  apoImportNotice:
    'Loaded REW / Equalizer APO reference curve and computed safe anti-clipping PRE_GAIN headroom',
  preGain: {
    title: 'PRE_GAIN Anti-Clipping Headroom (Erratum E-07 clamped to [-128.0, 0.0] dB)',
    autoRecommend: (dbText: string) => `Auto ${dbText} dB`,
    zeroDb: '0.0 dB',
    muteFloor: '-128.0 dB Mute Floor',
    sliderAriaLabel: 'PRE_GAIN anti-clipping headroom',
    warning:
      'Positive values (> 0.0 dB) are strictly forbidden. On stock 1.2.5, commit headroom infrequently to avoid SPI NOR Flash wear.',
  },
  bandEditor: {
    gainLabel: (bandNumber: number) => `Band #${bandNumber} Gain`,
    gainAriaLabel: 'Selected band gain',
    qLabel: (minQ: number, maxQ: number) => `Quality Factor (Q: ${minQ}–${maxQ})`,
    qAriaLabel: 'Selected band Q factor',
    freqLabel: (minHz: number, maxHz: number) => `Center Frequency (${minHz}–${maxHz} Hz)`,
    freqAriaLabel: 'Selected band center frequency',
    filterTypeLabel: 'Filter Type:',
  },
  filterTypes: {
    Peaking: 'Peaking (PK)',
    LowShelf: 'Low Shelf (LS)',
    HighShelf: 'High Shelf (HS)',
    LowPass: 'Low Pass (LP)',
    HighPass: 'High Pass (HP)',
    Off: 'Bypass (OFF)',
  },
  builtInPresetsLabel: 'Built-in Reference Presets:',
  curve: {
    svgAriaLabel: '8-band parametric EQ RBJ biquad frequency response preview',
    selectBandAriaLabel: (bandNumber: number, freqHz: number) =>
      `Select band ${bandNumber} at ${freqHz} Hz`,
  },
  autoeq: {
    title: 'Room Calibration AutoEQ · 8-Band Solver',
    subtitle:
      'Paste or import CSV / REW measured frequency response to fit 8 safe PEQ bands and <= 0 dB headroom',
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
    solveButton: 'Solve Safe 8-Band PEQ',
    solvingButton: 'Solving...',
    applySolutionButton: 'Apply Atomically',
    rmsComparison: (before: string, after: string, preGain: string, points: number) =>
      `Solved (${points} pts): RMS Error ${before} dB -> ${after} dB · Recommended PRE_GAIN ${preGain} dB`,
  },
  apo: {
    title: 'Equalizer APO / REW Bidirectional Import & Export',
    subtitle:
      'Enforces 8-band hardware cap and Erratum E-07 non-positive PRE_GAIN clamping with preview before commit',
    loadSampleButton: 'Load Sample APO',
    importButton: 'Parse & Preview Safely',
    exportButton: 'Export Active 8-Band APO',
    copyButton: 'Copy Text',
    copiedBadge: 'Copied',
    applyPreviewButton: 'Apply Preview Atomically',
    textareaPlaceholder: 'Paste Preamp / Filter 1..8 Equalizer APO or REW filter text...',
    textareaAriaLabel: 'Equalizer APO and REW text editor',
    previewSummary: (activeBands: number, safePreGain: string) =>
      `Parsed safely: ${activeBands} active filters · Clamped PRE_GAIN ${safePreGain} dB`,
    clampedPositiveNotice: (rawPreamp: string, safePreGain: string) =>
      `Positive Preamp (${rawPreamp} dB) detected and clamped to ${safePreGain} dB per Erratum E-07 anti-clipping policy`,
  },
  community: {
    title: 'MOONDROP Official Tuning Community · MOONDROP Hub',
    subtitle:
      'hub.moondroplab.tech · Multi-region sync, likes & one-click publish of active 8-band PEQ',
    syncedAccount: (account: string, regionLabel: string) =>
      `Signed in (${regionLabel}): ${account}`,
    signInButton: 'Sign In to MOONDROP Hub',
    signOutButton: 'Sign Out',
    regionLabel: 'Service Region',
    regions: {
      cn: 'China Mainland (CN)',
      en: 'Global Overseas (EN)',
      jp: 'Japan (JP)',
      kr: 'Korea (KR)',
    },
    authModePassword: 'Password',
    authModeCode: 'Verification Code',
    accountPlaceholder: 'Phone number or email address',
    passwordPlaceholder: 'Enter password (never logged in plaintext)',
    codePlaceholder: 'Enter SMS / email verification code',
    submitLoginButton: 'Authenticate & Sync',
    searchPlaceholder: 'Search preset title, tag or author...',
    searchButton: 'Search',
    refreshButton: 'Refresh',
    publishToggleButton: 'Publish Active 8-Band PEQ',
    publishTitlePlaceholder: 'Preset title (e.g. MM3A 60cm Desk Calibration)',
    publishSummaryPlaceholder: 'Listening notes and desk placement details...',
    publishTagPlaceholder: 'Tag (e.g. Nearfield / Vocal)',
    publishSubmitButton: 'Publish to Hub',
    publishSignInHint: 'Sign in to your MOONDROP Hub account before publishing presets',
    emptyPresets: 'No matching community presets found. Try another search keyword.',
    likeAriaLabel: (title: string) => `Toggle like on ${title}`,
    applyButton: 'Apply Atomically',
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
