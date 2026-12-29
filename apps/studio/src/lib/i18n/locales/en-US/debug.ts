import type { Messages } from '../../types';

export const debug = {
  ampBus: {
    title: 'Dual ACM8625S Amplifier Bus Diagnostics',
    mappingSubtitle: (rightAddr: string, leftAddr: string) =>
      `Hardware map: ${rightAddr} = Right / Master · ${leftAddr} = Left / Slave`,
    filterAll: 'All Buses',
    columns: {
      i2cAddress: 'I2C Addr',
      channelRole: 'Channel / Role',
      register: 'Reg',
      field: 'Field',
      value: 'Value',
      description: 'Decoded',
    },
    lockedTopologyTitle: 'Read-Only Hardware Topology & Crossover Safeguard Locked',
    lockedTopologyBody:
      'L/R swap safely reroutes the Page 0x04 input mixer and never inverts Ch1 tweeter or Ch2 woofer independently (protects the 2.5 kHz 4th-order crossover). Connect a v2-debug device and trigger readback on the right to inspect live registers.',
    crossoverWarningTitle:
      'Hardware Crossover Safety Red Line: Never Invert Ch1 Tweeter or Ch2 Woofer Individually!',
    crossoverWarningBody:
      'MM3A runs Dual ACM8625S (0x58 Right Master / 0x5C Left Slave) with an active 2.5 kHz 4th-order crossover. Inverting one driver independently causes severe crossover cancellation or tweeter damage; L/R swap must only touch paired Page 0x04 (0x20..0x2F) input mixers.',
    requiresDebugTitle: 'v2-debug Firmware Track Required',
    requiresDebugBody:
      'Guarded Dual ACM8625S I2C read/write and read-only RAM/NVRAM snapshots are only unlocked on v2-debug firmware. Flash v2-debug via BLE FF15 in Firmware & OTA (or switch to v2-debug in Dev Preview).',
    goToFirmwareButton: 'Open Firmware & OTA',
    i2cFormTitle: 'Guarded ACM8625S I2C Register Read / Write (0x58 Master / 0x5C Slave)',
    busLabel: 'Amplifier I2C Bus',
    busRightMaster: '0x58 (Right / Master)',
    busLeftSlave: '0x5C (Left / Slave)',
    pageLabel: 'Page (0x00–0xFF)',
    regLabel: 'Reg (0x00–0xFF)',
    valueLabel: 'Write Value (0x00–0xFF)',
    readButton: 'Read Register',
    writeButton: 'Write Register',
    ramSnapshotTitle: 'Read-Only RAM / NVRAM Diagnostic Snapshot',
    captureRamButton: 'Capture RAM Snapshot',
    ramEmptyHint:
      'Click "Capture RAM Snapshot" to inspect live NVRAM Page 0, v2_cfg CRC-8, v2_flags and Bluetooth telemetry.',
    ramFields: {
      capturedAt: 'Captured At',
      nvramHex: 'NVRAM Page 0 (0xC0..0xCF)',
      crc8: 'v2_cfg_t CRC-8',
      flags: 'v2_flags Bitmap',
      btTelemetry: 'Bluetooth Link Telemetry',
    },
  },
  hidSummary: {
    title: 'USB HID 0x4B Diagnostic Summary',
    usbVidPid: 'USB VID:PID',
    hidReportIdLen: 'HID Report ID / Len',
    rightMasterAmp: 'Right / Master Amp',
    leftSlaveAmp: 'Left / Slave Amp',
    nvramOffset: 'NVRAM v2_cfg_t Offset',
    fotContainerPid: '.fot Size / PID',
    flashGuardLabel: 'Flash Guard (ADR-002)',
    flashGuardLocked: 'Hard-Locked (Stock)',
    flashGuardZeroWear: 'Zero-Wear (v2)',
    readbackButton: 'Trigger HID 0x4B Status Readback',
  },
  logs: {
    title: 'Live Transport & Safeguard Logs',
    clearButton: 'Clear',
    emptyPrompt: 'No log entries yet. Operate any control to record live transport receipts.',
  },
} satisfies Messages['debug'];
