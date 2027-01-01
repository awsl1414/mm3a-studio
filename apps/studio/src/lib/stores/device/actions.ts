import { clampPreGainDb, INPUT_SOURCE_MAP, LED_DEFAULTS, rgbToHex } from '../../constants';
import { recommendedPreGainDb } from '../../peq-math';
import type { SwitchControlId, SwitchPersistenceMode } from '../../switch-policy';
import type { StudioTransport } from '../../transport';
import type {
  ActionNotice,
  ApoImportResult,
  AutoEqSolveRequest,
  AutoEqSolveResult,
  CommandError,
  CommunityPreset,
  EqPreset,
  FirmwareTrack,
  InputSource,
  LedConfig,
  PeqBand,
  SleepConfig,
  StudioSnapshotDto,
} from '../../types';
import type { LatestRequestGate } from '../../utils/latest-request-gate';
import type { LogsStore } from '../logs.svelte';
import type { LatestWriteQueue } from './write-queue';

export interface DeviceActionHost {
  readonly snapshot: StudioSnapshotDto;
  readonly logs: LogsStore;
  readonly activeTransportLogLevel: 'USB' | 'BLE';
  readonly controlWriteQueue: LatestWriteQueue;
  getSwitchPersistenceMode(id: SwitchControlId): SwitchPersistenceMode;
  notify(notice: ActionNotice): void;
  runCommand(
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
    options?: { skipDisconnectRefresh?: boolean },
  ): Promise<boolean>;
  runTransportQuery<T>(
    logSource: string,
    action: (transport: StudioTransport) => Promise<T>,
    isCurrent?: () => boolean,
  ): Promise<T | null>;
}

export function setEqPresetAction(host: DeviceActionHost, preset: EqPreset): Promise<void> {
  return host.controlWriteQueue
    .enqueue('eq_preset', () =>
      host.runCommand(
        'DSP_EQ',
        (t) => t.setEqPreset(preset),
        () => {
          host.logs.push('I2C', 'DSP_EQ', `EQ_PRESET=${preset}`);
          if (!host.controlWriteQueue.hasPending('eq_preset')) {
            host.notify({ kind: 'eq_preset_applied', preset });
          }
        },
      ),
    )
    .then(() => undefined);
}

export function updatePeqBandAction(host: DeviceActionHost, band: PeqBand): Promise<boolean> {
  return host.runCommand(
    'PEQ_BIQUAD',
    (t) => t.setPeqBand(band),
    () => {
      host.logs.push(
        'I2C',
        'PEQ_BIQUAD',
        `Band#${band.index + 1} ${band.freq_hz}Hz ${band.filter_type} gain=${band.gain_db.toFixed(1)}dB Q=${band.q.toFixed(2)}`,
      );
    },
  );
}

export function setPreGainDbAction(host: DeviceActionHost, preGainDb: number): Promise<boolean> {
  const clamped = clampPreGainDb(preGainDb);
  return host.runCommand(
    'PRE_GAIN',
    (t) => t.setPreGainDb(clamped),
    (snap) => {
      host.logs.push(
        host.activeTransportLogLevel,
        'PRE_GAIN',
        `PRE_GAIN=${snap.preGainDb.toFixed(2)} dB`,
      );
    },
  );
}

export function applyPeqBandsAction(
  host: DeviceActionHost,
  bands: PeqBand[],
  preGainDb: number,
  persist = true,
): Promise<boolean> {
  const clamped = clampPreGainDb(preGainDb);
  return host.runCommand(
    'PEQ_ATOMIC',
    (t) => t.applyPeqBands(bands, clamped, persist),
    (snap) => {
      host.logs.push(
        'I2C',
        'PEQ_ATOMIC',
        `Atomic ${bands.length}-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB (persist=${persist})`,
      );
    },
  );
}

export function applyCommunityPresetAction(
  host: DeviceActionHost,
  preset: CommunityPreset,
): Promise<void> {
  const nextBands: PeqBand[] = host.snapshot.peqBands.map((band, idx) => ({
    ...band,
    gain_db: preset.gains[idx] ?? band.gain_db,
    filter_type: 'Peaking',
  }));
  const headroom = recommendedPreGainDb(nextBands, host.snapshot.stream.sampleRateHz);
  const persist = host.getSwitchPersistenceMode('peq_profile') === 'persistent';
  return host
    .runCommand(
      'MOONDROP_HUB',
      (t) => t.applyPeqBands(nextBands, headroom, persist),
      () => {
        host.logs.push(
          'INFO',
          'MOONDROP_HUB',
          `Applied preset "${preset.id}" (headroom=${headroom.toFixed(1)} dB, persist=${persist})`,
        );
        host.notify({ kind: 'community_preset_applied', presetId: preset.id });
      },
    )
    .then(() => undefined);
}

export async function solveAutoEqAction(
  host: DeviceActionHost,
  gate: LatestRequestGate,
  req: AutoEqSolveRequest,
): Promise<AutoEqSolveResult | null> {
  const ticket = gate.next();
  try {
    const result = await host.runTransportQuery(
      'AUTOEQ',
      (t) => t.solveAutoEq(req),
      () => gate.isLatest(ticket),
    );
    if (!gate.isLatest(ticket)) return null;
    if (result) {
      host.logs.push(
        'INFO',
        'AUTOEQ',
        `Solved ${result.targetCurve}: RMS ${result.rmsErrorBeforeDb.toFixed(2)} -> ${result.rmsErrorAfterDb.toFixed(2)} dB, preGain=${result.recommendedPreGainDb.toFixed(1)} dB`,
      );
    }
    return result;
  } finally {
    gate.settle(ticket);
  }
}

export function applyAutoEqSolutionAction(
  host: DeviceActionHost,
  solution: AutoEqSolveResult,
): Promise<boolean> {
  const clamped = clampPreGainDb(solution.recommendedPreGainDb);
  const persist = host.getSwitchPersistenceMode('peq_profile') === 'persistent';
  return host.runCommand(
    'AUTOEQ',
    (t) => t.applyPeqBands(solution.bands, clamped, persist),
    (snap) => {
      host.logs.push(
        'I2C',
        'AUTOEQ',
        `Applied ${solution.targetCurve} ${solution.bands.length}-band PEQ + PRE_GAIN=${snap.preGainDb.toFixed(1)} dB (persist=${persist})`,
      );
      host.notify({ kind: 'autoeq_applied', targetCurve: solution.targetCurve });
    },
  );
}

export async function importApoTextAction(
  host: DeviceActionHost,
  gate: LatestRequestGate,
  text: string,
): Promise<ApoImportResult | null> {
  const ticket = gate.next();
  try {
    const result = await host.runTransportQuery(
      'APO_IMPORT',
      (t) => t.importApoText(text),
      () => gate.isLatest(ticket),
    );
    if (!gate.isLatest(ticket)) return null;
    if (result) {
      host.logs.push(
        'INFO',
        'APO_IMPORT',
        `Parsed ${result.activeBandCount} active filters (safe PRE_GAIN=${result.safePreGainDb.toFixed(1)} dB)`,
      );
      host.notify({ kind: 'apo_imported', bandCount: result.activeBandCount });
    }
    return result;
  } finally {
    gate.settle(ticket);
  }
}

export async function exportApoTextAction(
  host: DeviceActionHost,
  bands: PeqBand[],
  preGainDb: number,
): Promise<string | null> {
  const text = await host.runTransportQuery('APO_EXPORT', (t) =>
    t.exportApoText(bands, clampPreGainDb(preGainDb)),
  );
  if (text !== null) {
    host.logs.push('INFO', 'APO_EXPORT', `Exported ${bands.length}-band Equalizer APO / REW text`);
    host.notify({ kind: 'apo_exported' });
  }
  return text;
}

export function updateOffTimerAction(
  host: DeviceActionHost,
  enabled: boolean,
  minutes: number,
): Promise<boolean> {
  const safeMinutes = enabled ? Math.max(1, Math.min(255, Math.round(minutes))) : 0;
  return host.controlWriteQueue.enqueue('off_timer', () =>
    host.runCommand(
      'OFF_TIMER',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'off_timer', enabled, minutes: safeMinutes },
          persistence: 'temporary',
        }),
      (snap) => {
        host.logs.push(
          host.activeTransportLogLevel,
          'OFF_TIMER',
          `OFF_TIMER enabled=${snap.sleep.off_timer_enabled} minutes=${snap.sleep.off_timer_minutes} (temporary)`,
        );
        if (!host.controlWriteQueue.hasPending('off_timer')) {
          host.notify({
            kind: 'off_timer_changed',
            enabled: snap.sleep.off_timer_enabled,
            minutes: snap.sleep.off_timer_minutes,
          });
        }
      },
    ),
  );
}

export function setBootDefaultInputAction(
  host: DeviceActionHost,
  source: InputSource | null,
): Promise<boolean> {
  const mode = host.getSwitchPersistenceMode('boot_default_input');
  return host.runCommand(
    'BOOT_CFG',
    (t) =>
      t.setSwitchWithPersistence({
        action: { switchId: 'boot_default_input', bootDefaultSource: source },
        persistence: mode,
      }),
    () => {
      host.logs.push(
        host.activeTransportLogLevel,
        'NVRAM',
        `BOOT_DEFAULT_INPUT=${source ?? 'FOLLOW_LAST'} (${mode})`,
      );
      host.notify({ kind: 'boot_default_input_changed', source });
    },
  );
}

export function setUsbKeepaliveAction(
  host: DeviceActionHost,
  enabled: boolean,
  persist?: boolean,
): Promise<boolean> {
  const resolvedPersist =
    persist ?? host.getSwitchPersistenceMode('boot_default_input') === 'persistent';
  return host.controlWriteQueue.enqueue('usb_keepalive', () =>
    host.runCommand(
      'BOOT_CFG',
      async (t) => {
        if (!t.setUsbKeepalive) {
          throw {
            code: 'UNSUPPORTED_CAPABILITY',
            message: 'setUsbKeepalive is unavailable on this transport',
            recoverable: true,
            details: { reason: 'unsupported_capability', feature: 'boot_default_input' },
          } satisfies CommandError;
        }
        return t.setUsbKeepalive(enabled, resolvedPersist);
      },
      () => {
        host.logs.push(
          host.activeTransportLogLevel,
          'NVRAM',
          `USB_KEEPALIVE=${enabled ? 'ON' : 'OFF'} (${resolvedPersist ? 'persistent' : 'temporary'})`,
        );
        if (!host.controlWriteQueue.hasPending('usb_keepalive')) {
          host.notify({ kind: 'usb_keepalive_changed', enabled });
        }
      },
    ),
  );
}

export function setMultipointLabsAction(
  host: DeviceActionHost,
  enabled: boolean,
  acknowledgeLabsRisk: boolean,
  disableLdacAutomatically: boolean,
): Promise<boolean> {
  const mode = host.getSwitchPersistenceMode('multipoint_labs');
  return host.runCommand(
    'BT_MULTIPOINT',
    (t) =>
      t.setSwitchWithPersistence({
        action: {
          switchId: 'multipoint_labs',
          enabled,
          acknowledgeLabsRisk,
          disableLdacAutomatically,
        },
        persistence: mode,
      }),
    (snap) => {
      host.logs.push(
        host.activeTransportLogLevel,
        'BT_MULTIPOINT',
        `BT_MULTIPOINT_LABS=${snap.multipointEnabled ? 'ON' : 'OFF'} (LDAC=${snap.ldacEnabled ? 'ON' : 'OFF'}, ${mode})`,
      );
      host.notify({ kind: 'multipoint_labs_changed', enabled: snap.multipointEnabled });
    },
  );
}

export function buildNextLedConfig(
  baseLed: LedConfig,
  partial: Partial<LedConfig>,
  ledPersistMode: SwitchPersistenceMode,
): LedConfig {
  const mode =
    partial.mode ??
    (partial.custom_rgb_enabled !== undefined
      ? partial.custom_rgb_enabled
        ? 'custom_rgb'
        : 'stock'
      : baseLed.mode);
  return {
    ...baseLed,
    ...partial,
    mode,
    custom_rgb_enabled: mode === 'custom_rgb',
    persist: partial.persist ?? ledPersistMode === 'persistent',
  };
}

export function logLedSnapshot(
  logs: LogsStore,
  snap: StudioSnapshotDto,
  persistenceLabel: string,
): void {
  logs.push(
    'INFO',
    'WS2812B',
    `LED mode=${snap.led.mode} brightness=${snap.led.brightness}/${LED_DEFAULTS.BRIGHTNESS_MAX} (${rgbToHex(snap.led.r, snap.led.g, snap.led.b)}, ${persistenceLabel})`,
  );
}

export function logSleepSnapshot(
  host: DeviceActionHost,
  snap: StudioSnapshotDto,
  sleepMode: SwitchPersistenceMode,
): void {
  host.logs.push(
    host.activeTransportLogLevel,
    'POWER_MGR',
    `AUTO_SLEEP enabled=${snap.sleep.auto_sleep_enabled} timeout=${snap.sleep.timeout_sec}s (${sleepMode})`,
  );
}

export function switchFirmwareTrackPreviewAction(
  host: DeviceActionHost,
  transport: StudioTransport | null,
  track: FirmwareTrack,
): Promise<boolean> | undefined {
  if (!transport?.setFirmwareTrackPreview) return undefined;
  const switchFn = transport.setFirmwareTrackPreview.bind(transport);
  return host.runCommand(
    'FW_PREVIEW',
    () => switchFn(track),
    (snap) => {
      host.logs.push('INFO', 'FW_TRACK', `Preview track -> ${snap.firmwareTrack}`);
      host.notify({ kind: 'firmware_preview_switched', track: snap.firmwareTrack });
    },
  );
}

export function btInputMetaLabel(input: InputSource): string {
  return INPUT_SOURCE_MAP[input].shortLabel;
}

export function isSameSleepState(a: SleepConfig, b: SleepConfig): boolean {
  return a.auto_sleep_enabled === b.auto_sleep_enabled && a.timeout_sec === b.timeout_sec;
}
