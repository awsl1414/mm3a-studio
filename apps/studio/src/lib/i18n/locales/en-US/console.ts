import type { Messages } from '../../types';

export const consoleMessages = {
  offlineGuide: {
    title: 'MOONDROP MM3A Offline · Waiting for Connection',
    body: 'Device controls are locked in read-only mode while disconnected. Power on your speaker, connect via USB-C or Bluetooth, and retry.',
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
