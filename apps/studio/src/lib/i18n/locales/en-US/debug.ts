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
    lockedTopologyTitle: 'Read-Only Hardware Topology & Crossover Safeguard Active',
    lockedTopologyBody:
      'L/R swap reroutes the Page 0x04 input mixer in pairs and avoids inverting Ch1 tweeter or Ch2 woofer independently to protect the 2.5 kHz 4th-order crossover. Connect a v2-debug device and trigger readback on the right to inspect live registers.',
    crossoverWarningTitle:
      'Hardware Crossover Constraint: Do Not Invert Ch1 Tweeter or Ch2 Woofer Individually',
    crossoverWarningBody:
      'MM3A runs Dual ACM8625S (0x58 Right Master / 0x5C Left Slave) with an active 2.5 kHz 4th-order crossover. Inverting one driver independently causes crossover cancellation or tweeter damage; L/R swap is restricted to paired Page 0x04 (0x20..0x2F) input mixers.',
    requiresDebugTitle: 'v2-debug Firmware Required',
    requiresDebugBody:
      'Guarded Dual ACM8625S I2C read/write and read-only RAM/NVRAM snapshots are available on v2-debug firmware. Upgrade to v2-debug over wireless Bluetooth in Firmware & OTA, or switch to v2-debug in preview mode.',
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
    invalidHexError: (field: string) =>
      `Invalid ${field}: expected a 1–2 digit hex byte (e.g. 0x04 or FF); operation canceled.`,
    ramSnapshotTitle: 'Read-Only RAM / NVRAM Diagnostic Snapshot',
    captureRamButton: 'Capture RAM Snapshot',
    ramEmptyHint:
      'Click "Capture RAM Snapshot" to inspect live NVRAM Page 0, v2_cfg CRC-8, v2_flags and Bluetooth telemetry.',
    ramBtTelemetryLine: (codec: string, latency: string, links: number) =>
      `Codec ${codec} · Latency ${latency} ms · Links ${links}`,
    ramFields: {
      capturedAt: 'Captured At',
      nvramHex: 'NVRAM Page 0 (0xC0..0xCF)',
      crc8: 'v2_cfg_t CRC-8',
      flags: 'v2_flags Bitmap',
      btTelemetry: 'Bluetooth Link Telemetry',
      ringLogRaw: '5 B Ring Log Raw Hex',
      ringLogEvents: 'Decoded Ring Events (EP0 / I2C / Agent)',
      ringLogHead: (head: number) => `head=${head}`,
    },
    ringEventNames: {
      EMPTY: 'Empty Slot',
      EP0_SET_MUTE: 'UAC1 EP0 SET_MUTE',
      EP0_SET_VOL: 'UAC1 EP0 SET_VOL',
      EP0_GET_CUR: 'UAC1 EP0 GET_CUR',
      EP0_GET_RANGE: 'UAC1 EP0 GET_MIN/MAX/RES',
      EP0_OTHER: 'UAC1 EP0 Other',
      I2C_READ: 'ACM8625S I2C Read',
      I2C_WRITE: 'ACM8625S I2C Write',
      I2C_NACK: 'ACM8625S I2C NACK',
      I2C_BLOCK: 'ACM8625S Guard Block',
      DISARM: 'Debug Agent Disarm',
      ARM: 'Debug Agent Arm',
      RAM_PEEK: 'Whitelist RAM Peek',
      CUSTOM: 'Custom Marker',
    },
  },
  hidSummary: {
    title: 'USB HID 0x4B Diagnostic Summary',
    revisionBadge: (rev: number) => `rev #${rev}`,
    usbVidPid: 'USB VID:PID',
    hidReportIdLen: 'HID Report ID / Len',
    hidReportValue: (reportId: string, len: number) => `${reportId} · ${len} bytes`,
    rightMasterAmp: 'Right / Master Amp',
    leftSlaveAmp: 'Left / Slave Amp',
    nvramOffset: 'NVRAM v2_cfg_t Offset',
    nvramValue: (offset: string) => `Page 0 ${offset}`,
    fotContainerPid: '.fot Size / PID',
    flashGuardLabel: 'Storage Wear Guard',
    flashGuardLocked: 'Protected (Stock)',
    flashGuardZeroWear: 'Volatile (v2)',
    readbackButton: 'Trigger HID 0x4B Status Readback',
  },
  logs: {
    title: 'Live Transport & Diagnostic Logs',
    filterAll: 'All Levels',
    clearButton: 'Clear',
    emptyPrompt: 'No log entries yet. Operate any control to record live transport receipts.',
  },
} satisfies Messages['debug'];
