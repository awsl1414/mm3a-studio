import type { Messages } from '../../types';

export const consoleMessages = {
  inputMatrix: {
    title: 'Input Matrix · 5 Hardware Sources',
    subtitle:
      'Synced with front LED color codes: Blue BT / White USB / Green AUX / Red OPT / Yellow COAX',
    currentBadge: (shortLabel: string, ledName: string) => `Active: ${shortLabel} (${ledName})`,
  },
  gainAndImage: {
    title: 'Master Output Gain & Stereo Image',
    mutedAction: 'Muted · Click to Unmute',
    muteAction: 'Mute Output',
    flashGuardTitle: 'ADR-002 Flash Wear Guard: High-Frequency Volume Locked on Stock 1.2.5',
    flashGuardBody:
      'Stock firmware erases the non-replaceable internal SPI NOR Flash on every changing HID 0x23 (PRE_GAIN) write. Use the physical volume knob or flash custom v2-lite / v2-full via BLE FF15 to unlock zero-wear UAC 1.0 FU2 and 17-step hardware volume.',
    upgradeToV2Lite: 'Upgrade to v2-lite',
    masterVolumeLabel: (maxStep: number) =>
      `Hardware Master Volume (0–${maxStep} steps · Zero Flash Wear)`,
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
    lrSwapDescHid:
      'Flip channels when the master right speaker sits on the left (HID 0x30 + safe Page 0x04 mixer)',
    lrSwapDescBle:
      'Swaps via BLE GAIA F30 on stock firmware (upgrade to v2-lite for direct USB control)',
    lrSwapAriaLabel: 'L/R channel swap',
    btGameTitle: '60ms Bluetooth Game Mode',
    btGameDesc: 'Reduces wireless audio buffer for tight A/V sync',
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
  },
  btControls: {
    title: 'Bluetooth Link & High-Risk Controls',
    subtitle: 'v2.1 HID 0x3C link management & Erratum E-11 power-off safeguard',
    enterPairingButton: 'Enter Pairing',
    clearPdlButton: 'Clear PDL',
    dangerPowerOffButton: 'HID 0x05 Clear Pair & Power Off',
    dangerBadge: 'Danger E-11',
    confirmModalTitle: 'Confirm High-Risk Action: HID 0x05 Clear Pairing & Power Off',
    confirmModalBody:
      'Erratum E-11 Warning: Sending HID 0x05 wipes the entire Bluetooth pairing table and immediately powers off the MM3A speaker. The device will disconnect and require manual power-on and re-pairing.',
    confirmCheckboxLabel:
      'I understand this clears Bluetooth pairings and immediately powers off the speaker',
    confirmExecuteButton: 'Confirm & Power Off',
    cancelButton: 'Cancel',
  },
} satisfies Messages['console'];
