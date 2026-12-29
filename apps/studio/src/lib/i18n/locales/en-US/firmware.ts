import type { Messages } from '../../types';

export const firmware = {
  currentVersionLabel: 'Active Device Firmware',
  versionLine: (version: string, btChip: string, rightAddr: string, leftAddr: string) =>
    `Version ${version} · ${btChip} · Dual ACM8625S (${rightAddr} R / ${leftAddr} L)`,
  bleOnlyWarningBanner:
    'BLE FF15 Wireless OTA Only · Wired USB Flashing Forbidden · Hold BLE >= 5s After 90 8B FF',
  profiles: {
    'v2-full': {
      title: 'Custom Firmware v2-full (Recommended)',
      badge: 'Full Unlock',
      summary:
        'Unlocks zero-wear UAC 1.0 FU2 volume, dynamic auto-sleep, 24-bit WS2812B dimming, atomic snapshot & BLE GAIA F31.',
    },
    'v2-lite': {
      title: 'Custom Firmware v2-lite',
      badge: 'Core Fixes',
      summary:
        'Minimal patch set: fixes UAC 1.0 FU2 volume and HID 0x23 Flash wear, unlocks HID 0x2D/0x30 and OTA blue-LED guard.',
    },
    'v2-debug': {
      title: 'Custom Firmware v2-debug',
      badge: 'Diagnostics',
      summary:
        'Extends v2-full with guarded Dual ACM8625S I2C access and read-only RAM/NVRAM snapshots (wired 0x3A stays permanently blocked).',
    },
    'stock-1.2.5': {
      title: 'Official Stock 1.2.5 (Safe Rollback)',
      badge: 'Stock Baseline',
      summary:
        'Loads a local SHA-256 verified official MM3A-1.2.5.fot image over BLE FF15 (blocks mislabeled Qualcomm 1.2.2).',
    },
  },
  builder: {
    title: 'Offline .fot Patch Builder & Stock 1.2.5 Rollback',
    subtitle:
      'Builds target .fot offline from a verified local 857,088 B stock baseline passing all 6 static safety gates',
    baselinePathLabel: 'Local Stock MM3A-1.2.5.fot Path',
    baselinePathPlaceholder: 'e.g. /path/to/MM3A-1.2.5.fot (mislabeled 1.2.2 is blocked)',
    silentPackTitle: 'Inject Silent Prompt Tone Pack (Zero-Shift XRES Redirect)',
    silentPackDesc:
      'Redirects power-on and input voice prompts to silence without shifting XCOD offsets or .fot size',
    buildButton: (profile: string) => `Build Offline ${profile} .fot`,
    buildingButton: 'Building & Verifying...',
    inspectPathButton: 'Verify Path .fot',
    rollbackStockButton: 'Switch to Stock 1.2.5 Rollback',
    verifiedMeta: (profile: string, size: string, pid: string, bootTag: string) =>
      `Profile=${profile} · ${size} B · BootTag=${bootTag} · PID=${pid} · CRC-16 OK`,
  },
  preflight: {
    runButton: 'Run BLE FF15 Preflight',
    runningButton: 'Checking...',
    passedBadge: 'Preflight Passed',
    blockedBadge: 'Preflight Blocked',
  },
  progress: {
    title: 'BLE FF15 Block Transfer & Post-Commit Hold Guard',
    blocksLabel: (sent: number, total: number, percent: number) =>
      `Blocks: ${sent} / ${total} (${percent}%)`,
    holdTitle: (sec: number) =>
      `Final ACK 90 8B FF Received — Mandatory Hold Guard: ${sec}s Remaining`,
    holdWarning:
      'DO NOT disconnect BLE, close the app or unplug AC power! The host is running a non-cancellable >= 5s hold guard while the speaker verifies and reboots (prevents blue-LED lockup).',
    completedBanner:
      'BLE FF15 flashing and >= 5s hold guard finished safely. Waiting for speaker reboot.',
  },
  step1: {
    title: 'Step 1: Load and Verify Local .fot Image',
    chooseFileButton: 'Choose Local .fot File',
    passedBadge: '4-Gate Precheck Passed',
    rejectedBadge: 'Blocked (Fail-Closed)',
    emptyPrompt: (
      expectedSizeFormatted: string,
      blocksFormatted: string,
      qualcommSizeFormatted: string,
    ) =>
      `No image selected yet. Enforces exact size ${expectedSizeFormatted} B (${blocksFormatted} x 512 B), FOT\\0 magic and ROM Product ID 0xC6A3A868, automatically blocking the ${qualcommSizeFormatted} B mislabeled Qualcomm 1.2.2 binary.`,
  },
  step2: {
    title: 'Step 2: Confirm All 5 BLE FF15 OTA Safety Prerequisites (Unchecked by Default)',
    checkedProgress: (checked: number, total: number) => `Confirmed ${checked} / ${total}`,
    safetySteps: [
      'Speaker is in stable Bluetooth mode (solid blue LED) and all other BLE or browser WebHID sessions are closed',
      'Physically unplugged the USB-C data cable from the rear panel (wired USB flashing is permanently disabled; wireless BLE FF15 only)',
      'Confirmed stable AC mains power (MOONDROP MM3A has no battery and single-bank XCOD overwrite will brick on power loss)',
      'Loaded a local .fot image passing all 4 gates (857,088 B / FOT\\0 / 0xC6A3A868 / mislabeled 1.2.2 rejected)',
      'Understood that after final commit ACK 90 8B FF, the host MUST keep the BLE link open for >= 5 seconds without disconnecting (prevents blue-LED lockup)',
    ] as const,
    singleBankNotice:
      'Single-bank XCOD has no wired recovery port; desktop always uses fresh session token 0xFFFFFFFF and forbids cross-host resume (E-13).',
    startFlashButton: (target: string) => `Start Safe BLE FF15 Flash (${target})`,
  },
  precheckErrors: {
    mislabeled_qualcomm_e10: (actualSizeFormatted: string) =>
      `Blocked mislabeled Qualcomm image (${actualSizeFormatted} B, Erratum E-10): this binary belongs to MOONDROP littlewhite and MUST NOT be flashed to MOONDROP MM3A`,
    invalid_size: (expectedSizeFormatted: string, actualSizeFormatted: string) =>
      `Invalid file size: expected exact ${expectedSizeFormatted} bytes (1,674 x 512 B), got ${actualSizeFormatted} bytes`,
    invalid_magic: 'Header magic validation failed: missing Bluetrum FOT\\0 signature',
    invalid_product_id: (actualProductId: string) =>
      `ROM Product ID mismatch: expected 0xC6A3A868, got ${actualProductId}`,
  },
  statusNotices: {
    fotValid: (fileName: string, sizeFormatted: string) =>
      `Container precheck passed (${fileName} · ${sizeFormatted} B · 0xC6A3A868). Confirm all 5 safety checks below.`,
    fileReadFailed: 'Failed to read local .fot file. Check file permissions and try again.',
    patchBuilt: (fileName: string, profile: string, silentSuffix: string) =>
      `Built and verified offline: ${fileName} (${profile}${silentSuffix}). Run preflight and confirm all 5 safety checks below.`,
    silentPackSuffix: ' + XRES Silent Pack',
    rollbackSelected:
      'Switched to Official Stock 1.2.5 Rollback path. Load the 857,088 B stock image and confirm all 5 checklist items.',
    preflightReady:
      'All BLE FF15 preflight checks passed (GAIA F0 CORE / BT mode / USB-C unplugged / AC mains / .fot gates).',
    preflightBlocked: (reason: string) => `BLE FF15 preflight blocked flashing: ${reason}`,
    postCommitHoldActive: (sec: number) =>
      `Final commit ACK 90 8B FF received; non-cancellable >= 5s BLE hold guard active (${sec}s remaining)`,
    otaCompleted: (target: string) =>
      `BLE FF15 flashing complete (${target}) and >= 5s hold guard finished safely`,
    previewSwitched: (target: string) =>
      `Preview simulation: validated BLE FF15 flow and switched preview track to ${target} (real hardware flashing runs through mm3a-core BLE).`,
    readyForBleFlash:
      'All BLE FF15 safety prechecks passed. Connect a real MOONDROP MM3A BLE peripheral to stream 1,674 blocks and hold >= 5s after 90 8B FF.',
  },
} satisfies Messages['firmware'];
