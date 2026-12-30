import type { Messages } from '../../types';

export const firmware = {
  currentVersionLabel: 'Active Device Firmware',
  versionLine: (version: string) => `MOONDROP MM3A · Firmware ${version}`,
  bleOnlyWarningBanner:
    'Wireless Bluetooth Upgrade Only · Unplug USB-C Before Upgrading · Keep Bluetooth Connected >= 5s After Completion',
  flow: {
    step1Short: '1. Select or Build Image',
    step2Short: '2. Verify & Precheck',
    step3Short: '3. 5 Safety Checks & Upgrade',
  },
  profiles: {
    'v2-full': {
      title: 'Custom Firmware v2-full (Recommended)',
      badge: 'Full Features',
      summary:
        'Unlocks OS volume sync, hardware master volume, dynamic auto-sleep, indicator dimming and full wireless controls.',
    },
    'v2-lite': {
      title: 'Custom Firmware v2-lite',
      badge: 'Essentials',
      summary:
        'Lightweight enhancement: enables OS volume sync, quick input switching, L/R channel swap and upgrade safeguards.',
    },
    'v2-debug': {
      title: 'Custom Firmware v2-debug',
      badge: 'Diagnostics',
      summary:
        'Extends v2-full with guarded amplifier bus diagnostics and read-only status snapshots for hardware troubleshooting.',
    },
    'stock-1.2.5': {
      title: 'Official Stock 1.2.5 (Rollback)',
      badge: 'Stock Baseline',
      summary:
        'Loads a verified local official MM3A-1.2.5.fot file to restore factory firmware over wireless Bluetooth.',
    },
  },
  builder: {
    title: 'Offline Firmware Builder & Stock 1.2.5 Rollback',
    subtitle:
      'Builds a verified target .fot file offline from a local official stock 1.2.5 baseline image',
    baselinePathLabel: 'Local Official MM3A-1.2.5.fot Path',
    baselinePathPlaceholder: 'e.g. /path/to/MM3A-1.2.5.fot',
    browseButton: 'Browse...',
    pickBaselineTitle: 'Select Official Baseline MM3A-1.2.5.fot',
    pickImageTitle: 'Select Local .fot Firmware Image',
    silentPackTitle: 'Include Silent Prompt Tone Pack',
    silentPackDesc:
      'Replaces power-on and source-switch voice prompts with silence without altering firmware layout or size',
    buildButton: (profile: string) => `Build Offline ${profile} Firmware`,
    buildingButton: 'Building & Verifying...',
    inspectPathButton: 'Verify Firmware File',
    rollbackStockButton: 'Switch to Stock 1.2.5 Rollback',
    verifiedMeta: (profile: string, size: string, _pid: string, _bootTag: string) =>
      `Target ${profile} · ${size} bytes · Integrity Verified`,
  },
  preflight: {
    runButton: 'Run Upgrade Precheck',
    runningButton: 'Checking...',
    passedBadge: 'Precheck Passed',
    blockedBadge: 'Action Required',
    checks: {
      ble_link: {
        passed: 'Wireless Bluetooth upgrade link ready',
        failed: 'Bluetooth upgrade link not connected',
      },
      usb_unplugged: {
        passed: 'USB-C data cable physically disconnected',
        failed: 'USB-C cable still connected; unplug USB-C before upgrading',
      },
      gaia_core: {
        passed: 'Speaker identity verified over Bluetooth (MOONDROP MM3A)',
        failed: 'Speaker identity not yet verified over Bluetooth',
      },
      ac_power: {
        passed: 'AC power check ready (confirm manually in checklist below)',
        failed: 'Connect over Bluetooth and confirm stable AC mains supply',
      },
      fot_gate: {
        passed: 'Local .fot firmware integrity verification passed',
        failed: 'Firmware file missing or failed integrity verification',
      },
    },
    blockingReasons: {
      fot_not_verified: 'firmware image is missing or failed integrity verification',
      daemon_unavailable: 'local device background service is unreachable',
      ble_not_connected: 'Bluetooth upgrade link is not connected',
      usb_still_connected: 'USB-C data cable is still connected; unplug USB-C first',
      gaia_core_unverified: 'Bluetooth speaker identity is not yet verified',
      not_in_bluetooth_mode: 'speaker is not in Bluetooth input mode',
      unknown: 'one or more upgrade prerequisites are not satisfied',
    },
  },
  progress: {
    title: 'Wireless Firmware Transfer & Reboot Hold',
    blocksLabel: (sent: number, total: number, percent: number) =>
      `Progress: ${sent} / ${total} blocks (${percent}%)`,
    handshakingBanner: 'Starting wireless upgrade session and verifying device version...',
    streamingBanner: (sent: number, total: number, percent: number) =>
      `Transferring firmware wirelessly: ${sent} / ${total} blocks (${percent}%). Keep AC power and Bluetooth steady...`,
    holdTitle: (sec: number) =>
      `Transfer Complete — Keep Bluetooth Connected for Reboot: ${sec}s Remaining`,
    holdWarning:
      'Do not disconnect Bluetooth, close the app or unplug AC power. Wait for the countdown to finish while the speaker verifies and reboots.',
    completedBanner:
      'Firmware upgrade and reboot hold finished. Waiting for the speaker to reconnect.',
    previewSimulatedBanner:
      'UI preview simulation only: demonstrated the upgrade flow without writing to hardware.',
    failedBanner: (detail: string) => `Firmware upgrade interrupted or failed: ${detail}`,
  },
  step1: {
    title: 'Step 1: Load and Verify Local .fot Firmware File',
    chooseFileButton: 'Choose Local .fot File',
    passedBadge: 'Verification Passed',
    rejectedBadge: 'Verification Failed',
    emptyPrompt: (expectedSizeFormatted: string, blocksFormatted: string) =>
      `No firmware selected yet. Choose a local MOONDROP MM3A .fot image (${expectedSizeFormatted} bytes, ${blocksFormatted} blocks); model compatibility and file integrity are verified automatically.`,
  },
  step2: {
    title: 'Step 2: Confirm All 5 Wireless Upgrade Prerequisites',
    checkedProgress: (checked: number, total: number) => `Confirmed ${checked} / ${total}`,
    remainingStepsHint: (remaining: number) => `${remaining} more confirmation(s) needed`,
    safetySteps: [
      'Speaker is in Bluetooth mode (solid blue indicator) and other apps or browser tabs connected to the speaker are closed',
      'USB-C data cable is physically unplugged from the rear panel (firmware upgrades run over wireless Bluetooth only)',
      'Speaker is connected to stable AC mains power and will not lose power during the upgrade (no internal battery; power loss may prevent the speaker from booting)',
      'A local .fot firmware file is loaded and has passed model and integrity verification',
      'Understood that after transfer finishes, Bluetooth must remain connected for at least >= 5 seconds without closing the app or cutting power while the speaker verifies and reboots',
    ] as const,
    singleBankNotice:
      'Firmware upgrades overwrite device storage in place without wired recovery. Each upgrade starts a fresh session; do not switch host devices or cut power mid-transfer.',
    startFlashButton: (target: string) => `Start Wireless Bluetooth Upgrade (${target})`,
  },
  precheckErrors: {
    mislabeled_qualcomm_e10: (actualSizeFormatted: string) =>
      `Rejected incompatible firmware file (${actualSizeFormatted} bytes): this file is not intended for MOONDROP MM3A`,
    invalid_size: (expectedSizeFormatted: string, actualSizeFormatted: string) =>
      `Invalid file size: expected ${expectedSizeFormatted} bytes, got ${actualSizeFormatted} bytes`,
    invalid_magic: 'Invalid firmware format: missing valid MM3A firmware header',
    invalid_product_id: (actualProductId: string) =>
      `Firmware model identifier mismatch (file ID: ${actualProductId}); file rejected`,
  },
  statusNotices: {
    fotValid: (fileName: string, sizeFormatted: string) =>
      `Firmware verified (${fileName} · ${sizeFormatted} bytes). Confirm all 5 prerequisites below.`,
    fileReadFailed: 'Failed to read local .fot file. Check file permissions and try again.',
    patchBuilt: (fileName: string, profile: string, silentSuffix: string) =>
      `Built and verified offline: ${fileName} (${profile}${silentSuffix}). Run precheck and confirm all 5 prerequisites below.`,
    silentPackSuffix: ' + Silent Prompts',
    rollbackSelected:
      'Switched to Official Stock 1.2.5 Rollback. Load the official 1.2.5 firmware file and confirm all 5 prerequisites.',
    preflightReady: 'All wireless upgrade prechecks passed. Ready to begin transfer.',
    preflightBlocked: (reason: string) => `Upgrade precheck failed: ${reason}`,
    otaHandshaking: (target: string) => `Starting Bluetooth upgrade session (${target})...`,
    otaStreaming: (target: string) =>
      `Transferring firmware wirelessly (${target}); do not unplug power or quit the app`,
    postCommitHoldActive: (sec: number) =>
      `Transfer complete; keep Bluetooth connected while the speaker reboots (${sec}s remaining)`,
    otaCompleted: (target: string) =>
      `Firmware upgrade finished (${target}); waiting for speaker to come back online`,
    otaFailed: (detail: string) => `Firmware upgrade failed: ${detail}`,
    previewSimulated: (target: string) =>
      `Preview simulation finished (${target}); connect a real speaker to run a wireless Bluetooth upgrade`,
    previewSwitched: (target: string) =>
      `Preview simulation: completed upgrade walkthrough and switched preview mode to ${target}`,
    readyForBleFlash:
      'All wireless upgrade prechecks passed. Connect a real MOONDROP MM3A over Bluetooth to start transfer and keep Bluetooth connected for >= 5 seconds after completion.',
  },
} satisfies Messages['firmware'];
