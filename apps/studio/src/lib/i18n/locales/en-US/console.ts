import type { Messages } from '../../types';

export const consoleMessages = {
  offlineGuide: {
    title: 'MOONDROP MM3A Offline · Waiting for Connection',
    body: 'Device controls are locked in read-only mode while disconnected. Power on your speaker, connect via USB-C or Bluetooth, and retry.',
    bodyBleOnly:
      'Device controls are locked in read-only mode while disconnected. Power on your speaker, connect via Bluetooth, and retry.',
    linuxDeniedTitle: 'MOONDROP MM3A Detected via USB · Device Access Permission Required',
    linuxDeniedBody:
      'Authorize USB access with one click via the system prompt to connect your speaker automatically without restarting.',
    linuxRuleMissingButton: 'Configure Linux USB Access',
    authorizeUsbButton: 'Authorize USB Access',
    authorizingButton: 'Waiting for Authorization...',
    copyCommandButton: 'Copy Terminal Command',
    retryButton: 'Retry Connection / Refresh Device',
  },
  inputMatrix: {
    title: 'Input Matrix · 5 Hardware Sources',
    subtitle:
      'Synced with front indicator colors: Blue BT / White USB / Green AUX / Red OPT / Yellow COAX',
    currentBadge: (shortLabel: string, ledName: string) => `Active: ${shortLabel} (${ledName})`,
  },
  gainAndImage: {
    title: 'Master Output Gain & Stereo Image',
    mutedAction: 'Muted · Click to Unmute',
    muteAction: 'Mute Output',
    flashGuardTitle: 'Stock 1.2.5 Storage Protection: High-Frequency Volume Control Unavailable',
    flashGuardBody:
      'To preserve internal storage lifespan on stock firmware, use the physical speaker knob or OS volume. Upgrade to v2 firmware to unlock hardware volume control and OS volume sync.',
    upgradeToV2Lite: 'Upgrade to v2-lite',
    v2LiteUacTitle: 'Use OS System Volume on v2-lite',
    v2LiteUacBody:
      'v2-lite supports adjusting volume directly from your OS or speaker knob. Upgrade to v2-full to unlock the in-app hardware volume slider and mute switch.',
    upgradeToV2Full: 'Upgrade to v2-full',
    masterVolumeLabel: (maxStep: number) => `Hardware Master Volume (0–${maxStep} steps)`,
    masterVolumeAriaLabel: 'Master volume',
    volumeModeAriaLabel: 'Select volume control mode: absolute or relative',
    volumeModeAbsoluteLabel: 'Absolute',
    volumeModeRelativeLabel: 'Relative',
    absolutePresetsAriaLabel: 'Quick absolute volume targets',
    absolutePresetAriaLabel: (percent: number, step: number) =>
      `Set volume to ${percent}% (step ${step})`,
    absolutePersistenceLabel: 'Startup default',
    absoluteModeHint:
      'Jumps directly to a target volume step, with an option to save it as the startup default.',
    relativeIndicatorAriaLabel: 'Live speaker volume level indicator',
    relativeStepFeedback: (deltaText: string, resultVolume: number, maxStep: number) =>
      `${deltaText} -> ${resultVolume}/${maxStep}`,
    relativeUnmuteOnUpTitle: 'Unmute when increasing volume',
    relativeUnmuteOnUpDesc:
      'When off, stepping up adjusts the level silently while keeping mute active',
    relativeUnmuteOnUpAriaLabel: 'Automatically unmute when stepping volume up',
    relativeModeHint:
      'Adjusts incrementally from the speaker live level without overriding knob or Bluetooth changes, session only.',
    lrBalanceLabel: 'Fine L/R Balance (0.05 dB steps)',
    lrBalanceCenter: 'Center 0.00 dB',
    lrBalanceReset: 'Reset',
    lrBalanceAriaLabel: 'Fine L/R balance',
    monoDownmixTitle: 'Mono Downmix Monitor',
    monoDownmixDesc: 'Quickly check phase cancellation and center phantom image',
    monoDownmixAriaLabel: 'Mono downmix',
  },
  quickToggles: {
    title: 'Quick Acoustics & Link Toggles',
    lrSwapTitle: 'L/R Channel Swap',
    lrSwapDescHid: 'Swap left and right channels when the main right speaker is placed on the left',
    lrSwapDescBle:
      'Switches channels over Bluetooth on stock firmware; upgrade to v2 for direct USB control',
    lrSwapAriaLabel: 'L/R channel swap',
    btGameTitle: '60ms Bluetooth Game Mode',
    btGameDesc: 'Reduces wireless audio buffer for tighter A/V sync',
    btGameAriaLabel: '60ms Bluetooth game mode',
    quickEqTitle: 'Quick EQ Presets',
    openPeqLink: 'Open 8-Band PEQ ->',
  },
  quickPeq: {
    sectionTitle: 'My Quick Tunings',
    addButton: 'Add',
    manageButton: 'Manage',
    emptyHint:
      'Pin workbench drafts, MM3A curated presets, or community favorites here for one-click switching',
    previewOnlyHint:
      'USB control channel unavailable; clicking a quick profile loads it into the workbench preview',
    editInWorkbenchTooltip: 'Fine-tune in workbench',
    applyTooltip: (name: string) => `Apply quick tuning: ${name}`,
    previewTooltip: (name: string) => `Load in workbench preview: ${name}`,
    modalTitle: 'Manage Console Quick Tunings',
    modalSubtitle:
      'Switch saved tunings in one click via the custom PEQ slot, with quick import from workbench, curated presets, and community favorites',
    tabWorkbench: 'From Workbench',
    tabCurated: 'MM3A Presets',
    tabFavorites: 'Favorites',
    namePlaceholder: 'Name this quick profile (e.g. Late Night Desk / Crisp Vocal)',
    saveCurrentButton: 'Save Quick Profile',
    workbenchSummary: (activeBands: number, preGainText: string) =>
      `Current workbench: ${activeBands} active filters · Pre-gain ${preGainText} dB`,
    addToQuick: 'Add',
    addedToQuick: 'Added',
    favoritesEmptyHint:
      'No community favorites yet. Favorite any tuning in the community gallery to pin it here',
    goToCommunityFavorites: 'Open Community Favorites',
    savedListTitle: (count: number, max: number) => `Saved Quick Profiles (${count}/${max})`,
    savedListEmpty: 'No quick profiles saved yet. Add one from the sources above',
    sourceBadges: {
      custom: 'Custom',
      curated: 'Curated',
      community: 'Community',
    },
    bandSummary: (activeBands: number, preGainText: string) =>
      `${activeBands} bands · ${preGainText} dB`,
    moveUpAria: 'Move up',
    moveDownAria: 'Move down',
    renameAria: 'Rename profile',
    renameConfirmAria: 'Confirm rename',
    renameCancelAria: 'Cancel rename',
    editWorkbenchAria: 'Edit in workbench',
    deleteAria: 'Delete profile',
    applyNowButton: 'Apply',
    closeButton: 'Done',
    errors: {
      emptyName: 'Enter a name for this quick profile',
      duplicateName: 'A quick profile with this name already exists',
      limitReached: (max: number) =>
        `Up to ${max} quick profiles can be saved. Remove an unused one first`,
    },
  },
  vuMeter: {
    title: 'LIVE STEREO LEVEL · VU METER',
    telemetryCodec: (codec: string) => `Codec ${codec}`,
    telemetryLatency: (ms: number) => `${ms} ms latency`,
    telemetryGameModeOn: '60ms Game Mode',
    telemetryLinks: (count: number) => `${count} linked`,
    unavailableV2Full: 'Live stereo level metering requires v2-full firmware (static placeholder)',
    unavailableOffline: 'Device offline; level metering resumes once connected',
  },
  btControls: {
    title: 'Bluetooth Link Management & Reset',
    subtitle: 'Pairing mode, pairing history cleanup and high-risk reset actions',
    enterPairingButton: 'Enter Pairing',
    clearPdlButton: 'Clear Pairing List',
    dangerPowerOffButton: 'Clear Bluetooth Pairings & Power Off',
    dangerBadge: 'High Risk',
    confirmModalTitle: 'Confirm Action: Clear Bluetooth Pairings & Power Off',
    confirmModalBody:
      'This action wipes all stored Bluetooth pairings on the speaker and immediately powers it off. The speaker will disconnect and require manual power-on and re-pairing.',
    confirmCheckboxLabel:
      'I understand this clears all Bluetooth pairings and immediately powers off the speaker',
    confirmExecuteButton: 'Confirm & Power Off',
    cancelButton: 'Cancel',
  },
} satisfies Messages['console'];
