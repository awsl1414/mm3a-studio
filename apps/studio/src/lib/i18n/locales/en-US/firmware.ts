import type { Messages } from '../../types';

export const firmware = {
  currentVersionLabel: 'Active Firmware',
  versionLine: (version: string) => `Version ${version}`,
  bleOnlyWarningBanner: 'Wireless Bluetooth Only · Unplug USB-C · Hold >= 5s After',
  flow: {
    step1Short: 'Prepare Image',
    step2Short: 'Precheck',
    step3Short: 'Confirm & Flash',
    nextToPreflight: 'Next: Precheck',
    nextToConfirm: 'Next: Confirm',
    preflightRequiredHint: 'Pass precheck to continue',
    editStep: 'Edit',
    sourceAutoTab: 'Auto Fetch',
    sourceImportTab: 'Import .fot',
    sourceBuildTab: 'Local Baseline Build',
    summaryNotReady: 'No firmware prepared',
    summaryPreflightPending: 'Precheck pending',
    rollbackBuildHint:
      'Stock 1.2.5 rollback selected; switch to Auto Fetch to download it, or verify a local official .fot below.',
    profileMismatchTitle: 'Selected target does not match verified image',
    profileMismatchBody: (selected: string, detected: string) =>
      `Selected target is ${selected}, but the verified firmware file is ${detected}. Align the target before flashing.`,
    alignTargetButton: (detected: string) => `Switch to ${detected}`,
  },
  profiles: {
    'v2-full': {
      title: 'v2-full',
      badge: 'Recommended',
      summary: 'Software volume, LED, sleep and full wireless controls',
    },
    'v2-lite': {
      title: 'v2-lite',
      badge: 'Essentials',
      summary: 'OS volume sync, quick input switch and L/R swap',
    },
    'v2-debug': {
      title: 'v2-debug',
      badge: 'Diagnostics',
      summary: 'Adds amplifier bus access and diagnostic snapshots',
    },
    'stock-1.2.5': {
      title: 'Stock 1.2.5',
      badge: 'Rollback',
      summary:
        'Auto-fetch official 1.2.5 firmware to restore factory state (local import also supported)',
    },
  },
  autoFetch: {
    descriptionPatch: (profile: string) =>
      `Automatically download the official 1.2.5 baseline from MOONDROP, verify integrity, and build ${profile} locally.`,
    descriptionStock:
      'Automatically download and verify the official 1.2.5 factory firmware from MOONDROP for safe restoration.',
    cachedHint: (version: string) =>
      `Cached official ${version} baseline found locally; ready to build offline.`,
    actionUpdateAndNext: (profile: string, tag: string) => `Prepare ${profile} (${tag}) & Precheck`,
    actionUpdateMobile: (profile: string, tag: string) => `Prepare Latest ${profile} (${tag})`,
    actionRegenerateAndNext: (profile: string) => `Regenerate ${profile} & Precheck`,
    actionRegenerateMobile: (profile: string) => `Regenerate ${profile}`,
    actionBuildFreshAndNext: (profile: string) => `Prepare ${profile} & Precheck`,
    actionBuildCachedAndNext: (profile: string) => `Build ${profile} from Cache & Precheck`,
    actionBuildFresh: (profile: string) => `Download & Build ${profile}`,
    actionBuildCached: (profile: string) => `Build ${profile} from Cache`,
    actionDownloadStockAndNext: 'Fetch Stock 1.2.5 & Precheck',
    actionDownloadStock: 'Auto-fetch Stock 1.2.5',
    actionDownloadLatestStock: (version: string) => `Download Official ${version}`,
    actionRedownload: 'Redownload',
    actionRebuild: 'Rebuild',
    actionReloadStock: 'Reload',
    actionCheckUpdates: 'Check Official Updates',
    silentPackStaleHint: 'Prompt tone option changed; regenerate below to apply.',
    stockVersionLabel: (version: string) => `Stock ${version}`,
    actionPreparing: 'Fetching and verifying firmware...',
    readyTitle: 'Firmware Ready',
    readyFromCache: 'From local cache',
    readyFromDownload: 'Downloaded & verified',
    sourceLabels: {
      auto_download: 'Official download',
      auto_cache: 'Cached baseline',
      local_import: 'Local import',
      local_build: 'Offline build',
    },
    readyMeta: (fileName: string, sizeFormatted: string) =>
      `${fileName} · ${sizeFormatted} B integrity verified`,
    errorTitle: 'Automatic Download Failed',
    switchToImportButton: 'Switch to Import .fot',
    newerOfficialTitle: (version: string) => `Newer official firmware ${version} available`,
    newerOfficialBody:
      'Custom v2 firmware is currently built on 1.2.5. Check for app updates for future support.',
    newerDeviceStockTitle: (version: string) =>
      `Speaker is running newer stock firmware (${version})`,
    newerDeviceStockBody:
      'Running automatically in safe stock compatibility mode. Check for app updates for full support.',
    fillCachedBaselineButton: 'Use Cached Baseline',
  },
  upgradeHint: {
    updateAvailableBadge: 'Update',
    legacyV2Title: (target: string) => `Newer ${target} build available`,
    legacyV2Body: (current: string, target: string) =>
      `Your speaker is running an earlier ${current} build (16-step volume). Rebuilding and flashing the latest ${target} unlocks 0–100 fine volume (0.5 dB/step) and the latest anti-pop fixes.`,
    sameTrackV2Title: 'Same-track reflash',
    sameTrackV2Body: (target: string) =>
      `Your speaker already runs ${target}. Re-generating and flashing the same track is supported when applying new patch fixes or changing advanced build options (such as the silent prompt pack); otherwise no reflash is needed.`,
    sameTrackStockTitle: 'Same-version notice',
    sameTrackStockBody:
      'Your speaker is already on stock 1.2.5. Reflashing is normally unnecessary unless verifying firmware integrity.',
  },
  bundledStatus: {
    bundledBadge: (tag: string) => `Bundled: ${tag}`,
    upToDateBadge: 'Up to Date',
    unverifiedBadge: 'Unverified',
    earlyBuildLabel: 'Early build',
    buildRevShort: (rev: number) => `r${rev}`,
    versionDiffPill: (installedRevLabel: string, bundledTag: string) =>
      `${installedRevLabel} -> ${bundledTag}`,
    comparisonLine: (
      currentTrack: string,
      installedRevLabel: string,
      latestTrack: string,
      bundledTag: string,
    ) =>
      `Speaker: ${currentTrack} (${installedRevLabel}) -> Bundled: ${latestTrack} (${bundledTag})`,
    upToDateLine: (currentTrack: string, bundledTag: string) =>
      `Speaker: ${currentTrack} (${bundledTag})`,
    updateAvailableTitle: (tag: string) => `New Firmware Available (${tag})`,
    unverifiedTitle: (tag: string) => `Bundled Firmware Ready (${tag})`,
    unverifiedHint:
      'Controlling via Bluetooth while on a wired input. Switch to Bluetooth mode or reconnect USB to verify version, or review changes and update directly.',
    whatsNewTitle: (tag: string) => `Bundled Firmware Highlights (${tag})`,
    switchAndPrepareButton: (track: string, tag: string) => `Switch to ${track} (${tag}) & Prepare`,
    sameTrackUpToDateInlineNote: (target: string) =>
      `Speaker already runs the latest ${target}. You can still rebuild anytime to change advanced options such as the silent prompt pack.`,
    sameTrackStockInlineNote:
      'Speaker already runs Stock 1.2.5; reflashing is normally unnecessary.',
    highlights: [
      'Fixed Bluetooth Multipoint second-device pairing (especially on Android) and made Pair Mode open discovery without dropping the first device',
      'Improved temporary L/R swap, high-sample-rate switching, and 18-band parametric EQ stability',
      'More accurate Bluetooth connection and battery reporting, with refined prompt mute and knob auto-unmute behavior',
      'Zero-flash-wear 0-100 fine volume control with amp anti-mute and soft-mute pop protection',
    ] as const,
  },
  builder: {
    title: 'Offline Build',
    subtitle: 'Build a verified target image offline from official 1.2.5 baseline',
    baselinePathLabel: 'Official MM3A-1.2.5.fot Path',
    baselinePathPlaceholder: '/path/to/MM3A-1.2.5.fot',
    browseButton: 'Browse...',
    pickBaselineTitle: 'Select Official Baseline MM3A-1.2.5.fot',
    pickImageTitle: 'Select Local .fot Firmware Image',
    advancedBuildOptionsTitle: 'Advanced Build Options',
    advancedBuildOptionsHint:
      'Use Device Preferences -> Mute Prompt Tones for reversible muting; only check if you want silence baked into the image even after NVRAM reset',
    silentPackTitle: 'Silent Prompt Pack (Baked-in)',
    silentPackDesc:
      'Permanently replace 7 built-in prompt chimes (power, mode change, Bluetooth pairing/connect/disconnect, max volume) with silence',
    buildButton: (profile: string) => `Build ${profile} Offline`,
    buildAndNextButton: (profile: string) => `Build ${profile} & Precheck`,
    rebuildButton: 'Rebuild',
    buildingButton: 'Building...',
    inspectPathButton: 'Verify File',
    rollbackStockButton: 'Stock 1.2.5 Rollback',
    verifiedMeta: (profile: string, size: string, _pid: string, _bootTag: string) =>
      `Verified · ${profile} · ${size} B`,
  },
  preflight: {
    runButton: 'Run Precheck',
    rerunButton: 'Re-run Precheck',
    runningButton: 'Checking...',
    passedBadge: 'Ready',
    blockedBadge: 'Action Needed',
    blueLedTipTitle: 'Stuck on a solid blue LED after flashing?',
    blueLedTipBody:
      'After the first upgrade from Stock 1.2.5, the speaker stays in solid-blue standby and disconnects Bluetooth (short press has no effect). Press and hold the speaker knob for 2-3 seconds to power on directly into the new firmware without re-flashing.',
    blockingHintLabel: (reason: string) => `Action needed: ${reason}`,
    checks: {
      ble_link: {
        passed: 'Bluetooth upgrade link ready',
        failed: 'Bluetooth upgrade link not connected',
        notInBluetoothMode: 'Bluetooth connected, but speaker is not in Bluetooth input mode',
      },
      usb_unplugged: {
        passed: 'USB-C cable disconnected',
        failed: 'USB-C still connected; unplug first',
      },
      gaia_core: {
        passed: 'Speaker identity verified over Bluetooth',
        failed: 'Speaker identity not yet verified',
      },
      ac_power: {
        passed: 'AC power ready (confirm manually below)',
        failed: 'Connect Bluetooth and verify AC power',
      },
      fot_gate: {
        passed: 'Target firmware integrity verified',
        failed: 'Firmware not prepared or unverified',
      },
    },
    blockingReasons: {
      fot_not_verified: 'firmware not prepared or unverified',
      daemon_unavailable: 'local background service unavailable',
      ble_not_connected: 'Bluetooth upgrade link not connected',
      usb_still_connected: 'unplug USB-C data cable first',
      gaia_core_unverified: 'Bluetooth speaker identity unverified',
      not_in_bluetooth_mode: 'speaker not in Bluetooth mode',
      unknown: 'upgrade prerequisites not met; check items above',
    },
  },
  progress: {
    title: 'Wireless Upgrade Progress',
    blocksLabel: (sent: number, total: number, percent: number) =>
      `${sent} / ${total} blocks (${percent}%)`,
    handshakingBanner: 'Starting Bluetooth session and verifying version...',
    streamingBanner: (sent: number, total: number, percent: number) =>
      `Transferring wirelessly: ${sent} / ${total} blocks (${percent}%). Keep power steady...`,
    holdTitle: (sec: number) => `Transfer Complete · Keep Connected for Reboot: ${sec}s`,
    holdWarning:
      'Do not disconnect Bluetooth, close the app or unplug power. Wait for automatic reboot.',
    completedTitle: 'Update Complete',
    completedBanner: 'Upgrade finished; waiting for speaker to reconnect.',
    completedFromStock125Title: 'Update Complete · Hold Knob 2-3s to Power On',
    completedFromStock125Banner:
      'After the first upgrade from Stock 1.2.5, the speaker disconnects Bluetooth and stays in solid-blue standby (short press has no effect). Press and hold the knob for 2-3 seconds to power on into the new firmware; no need to unplug power or re-flash.',
    completedFromV2Title: 'Update Complete · Rebooting in About 6s',
    completedFromV2Banner:
      'The speaker will reboot and reconnect automatically in about 6 seconds with no button press needed.',
    completedFromV2Fallback:
      'If the LED stays solid blue past 15 seconds without reconnecting, press and hold the knob for 2-3 seconds to power on.',
    waitingRebootIndicator: 'Waiting for speaker to reboot and reconnect...',
    reconnectingIndicator: 'Speaker is rebooting, waiting to reconnect...',
    completedReconnectedTitle: 'Update Complete · Speaker Rebooted and Reconnected',
    completedReconnectedBanner: (liveStatus: string) =>
      `Now online: ${liveStatus}. The new firmware has booted and is ready to use.`,
    footerWaitingHint:
      'Wait for the speaker to restart, then return to Console or prepare another image',
    footerReconnectedHint: 'Speaker is back online; return to Console or prepare another image',
    footerFailedHint: 'Upgrade stopped; confirm stable Bluetooth and return to Precheck to retry',
    returnToConsoleButton: 'Back to Console',
    restartWizardButton: 'Prepare Another Firmware',
    retryPreflightButton: 'Back to Precheck & Retry',
    previewSimulatedBanner: 'Preview simulation complete; no hardware written.',
    failedBanner: (detail: string) => `Upgrade stopped: ${detail}`,
  },
  step1: {
    title: 'Prepare Firmware Image',
    chooseFileButton: 'Choose .fot File',
    rechooseFileButton: 'Choose Another',
    passedBadge: 'Verified',
    rejectedBadge: 'Rejected',
    emptyPrompt: (expectedSizeFormatted: string, blocksFormatted: string) =>
      `Choose a MOONDROP MM3A .fot image (${expectedSizeFormatted} B · ${blocksFormatted} blocks); integrity is verified automatically`,
  },
  riskNotice: {
    step1Title: 'Flashing Risk Notice (Optional)',
    step1Summary:
      'Custom v2 is unofficial open-source community firmware unrelated to MOONDROP; Studio works out of the box on stock 1.2.5 without flashing. Firmware flashing carries inherent hardware risk—power loss, Bluetooth drops, closing the app mid-transfer, or hardware variance may cause boot failure and may affect official warranty. Flash at your own risk.',
    title: 'Flashing Risk & Disclaimer',
    bodyCustom:
      'Custom v2 firmware is an unofficial, open-source community modification unrelated to MOONDROP; Studio works out of the box with stock 1.2.5 without flashing. Firmware flashing carries inherent hardware risk: sudden AC power loss, Bluetooth drops, closing or backgrounding the app mid-transfer, or hardware variance may cause boot failure and may affect official manufacturer warranty. You flash at your own risk.',
    bodyStock:
      'Restoring official stock 1.2.5 still overwrites device storage and carries inherent hardware risk: sudden AC power loss, Bluetooth drops, closing or backgrounding the app mid-transfer, or hardware variance may cause boot failure. You flash at your own risk.',
    precautions:
      'Safe-flashing precautions: keep stable AC power, unplug USB-C before flashing, stay close over Bluetooth, and do not close the app or sleep the device until completion. Official stock 1.2.5 can be flashed back anytime while the speaker is bootable and reachable over Bluetooth.',
  },
  step2: {
    title: 'Safety Checklist & Wireless Flash',
    checkedProgress: (checked: number, total: number) => `${checked} / ${total} confirmed`,
    remainingStepsHint: (remaining: number) => `${remaining} more needed`,
    safetySteps: [
      'Speaker is in Bluetooth mode (solid blue LED) and other host apps are closed',
      'USB-C data cable is physically unplugged (wireless Bluetooth upgrade only)',
      'Speaker is connected to stable AC mains power throughout the upgrade',
      'Target firmware is prepared and passed integrity verification',
      'Keep power and Bluetooth connected for >= 5 seconds after transfer for reboot',
    ] as const,
    safetyStepFirmwareBySource: {
      auto_download:
        'Downloaded and prepared target firmware from official source with integrity verified',
      auto_cache: 'Prepared target firmware from cached official baseline with integrity verified',
      local_import: 'Imported local .fot firmware with integrity verified',
      local_build: 'Built target firmware offline with integrity verified',
    },
    safetyStepStockFirmwareBySource: {
      auto_download: (version: string) =>
        `Downloaded official ${version} firmware from official source with integrity verified`,
      auto_cache: (version: string) =>
        `Loaded cached official ${version} firmware with integrity verified`,
    },
    singleBankNotice:
      'Upgrades overwrite storage in place with no wired recovery; do not cut power or switch source.',
    postFlashRecoveryTitle: 'What if the speaker stays solid blue or powers off after flashing',
    postFlashRecoveryBody:
      'After a wireless upgrade from Stock 1.2.5, the speaker may occasionally stay on a solid blue LED or power off instead of restarting. If it does not reconnect within 10 seconds after reaching 100%, press and hold the speaker knob for 2–3 seconds (or unplug power for 5 seconds and reconnect) to boot straight into the new firmware without re-flashing. Updating to v2 adds reboot protection so future updates restart normally.',
    rollbackPeqCleanNote:
      'When targeting Stock 1.2.5 or v2-lite, custom PEQ is automatically switched back to Monitor Flat and incompatible bands are cleared before flashing to prevent pops on rollback.',
    startFlashButton: (target: string) => `Start Wireless Upgrade (${target})`,
  },
  precheckErrors: {
    mislabeled_qualcomm_e10: (actualSizeFormatted: string) =>
      `Incompatible file (${actualSizeFormatted} B): not a MOONDROP MM3A image`,
    invalid_size: (expectedSizeFormatted: string, actualSizeFormatted: string) =>
      `Size mismatch: expected ${expectedSizeFormatted} B, got ${actualSizeFormatted} B`,
    invalid_magic: 'Invalid format: missing MM3A firmware header',
    invalid_product_id: (actualProductId: string) =>
      `Model mismatch (${actualProductId}); file rejected`,
  },
  statusNotices: {
    fotValid: (fileName: string, sizeFormatted: string) =>
      `Verified ${fileName} (${sizeFormatted} B)`,
    fileReadFailed: 'Failed to read .fot file; check permissions and retry',
    patchBuilt: (fileName: string, profile: string, silentSuffix: string) =>
      `Built ${fileName} (${profile}${silentSuffix})`,
    officialPreparedFromDownload: (
      fileName: string,
      profile: string,
      baselineVersion: string,
      silentSuffix: string,
    ) =>
      `Downloaded official ${baselineVersion} and prepared ${fileName} (${profile}${silentSuffix})`,
    officialPreparedFromCache: (
      fileName: string,
      profile: string,
      baselineVersion: string,
      silentSuffix: string,
    ) => `Prepared ${fileName} from cached ${baselineVersion} (${profile}${silentSuffix})`,
    silentPackSuffix: ' + Silent',
    rollbackSelected:
      'Switched to Stock 1.2.5 rollback; auto-fetch official firmware or import a local file',
    preflightReady: 'All prechecks passed; ready to confirm',
    preflightBlocked: (reason: string) => `Precheck failed: ${reason}`,
    otaHandshaking: (target: string) => `Starting Bluetooth upgrade (${target})...`,
    otaStreaming: (target: string) => `Transferring firmware (${target}); keep power steady`,
    postCommitHoldActive: (sec: number) =>
      `Transfer complete; keep Bluetooth connected for reboot (${sec}s)`,
    otaCompleted: (target: string) => `Upgrade finished (${target}); waiting for reconnect`,
    otaCompletedFromStock125: (target: string) =>
      `Upgrade finished (${target}); press and hold the knob for 2-3 seconds to power on`,
    otaCompletedFromV2: (target: string) =>
      `Upgrade finished (${target}); speaker will auto-reboot and reconnect in about 6 seconds`,
    otaFailed: (detail: string) => `Upgrade failed: ${detail}`,
    previewSimulated: (target: string) => `Preview simulation complete (${target})`,
    previewSwitched: (target: string) => `Preview switched to ${target}`,
    readyForBleFlash:
      'Prechecks passed. Connect MM3A over Bluetooth to flash and hold >= 5 seconds after completion.',
  },
} satisfies Messages['firmware'];
