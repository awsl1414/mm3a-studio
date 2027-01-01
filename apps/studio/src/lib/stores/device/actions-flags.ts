import { normalizeCommandError } from '../../transport';
import type { NavSection } from '../../types';
import type { DeviceActionHost } from './actions';

export function btEnterPairingAction(host: DeviceActionHost): Promise<boolean> {
  return host.runCommand(
    'BT_CTRL',
    (t) => t.btEnterPairing(),
    () => {
      host.logs.push(host.activeTransportLogLevel, 'BT_CTRL', 'Bluetooth pairing mode triggered');
      host.notify({ kind: 'bt_pairing_entered' });
    },
  );
}

export function btClearPdlAction(host: DeviceActionHost): Promise<boolean> {
  return host.runCommand(
    'BT_CTRL',
    (t) => t.btClearPdl(),
    () => {
      host.logs.push(host.activeTransportLogLevel, 'BT_CTRL', 'Bluetooth PDL cleared');
      host.notify({ kind: 'bt_pdl_cleared' });
    },
  );
}

export function clearBtPairAndPowerOffAction(
  host: DeviceActionHost,
  confirmed: boolean,
): Promise<boolean> {
  return host.runCommand(
    'HID_0x05',
    (t) => t.clearBtPairAndPowerOff(confirmed),
    () => {
      host.logs.push(
        'WARN',
        'HID_0x05',
        'Executed confirmed HID 0x05: BT pairing cleared & powered off (E-11)',
      );
      host.notify({ kind: 'bt_pair_cleared_and_powered_off' });
    },
  );
}

export function toggleLrReverseAction(
  host: DeviceActionHost,
  enqueue: (
    key: string,
    current: boolean,
    logSource: string,
    run: (next: boolean) => Promise<boolean>,
  ) => Promise<boolean>,
): Promise<void> {
  return enqueue('lr_reverse', host.snapshot.lrReverse, 'LR_REVERSE', (next) => {
    const mode = host.getSwitchPersistenceMode('lr_reverse');
    return host.runCommand(
      'LR_REVERSE',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'lr_reverse', reversed: next },
          persistence: mode,
        }),
      () => {
        host.logs.push('I2C', 'ACM8625S', `LR_SWAP=${next ? '1' : '0'} (${mode})`);
        if (!host.controlWriteQueue.hasPending('lr_reverse')) {
          host.notify({ kind: 'lr_reverse_changed', reversed: next });
        }
      },
    );
  }).then(() => undefined);
}

export function toggleMonoDownmixAction(
  host: DeviceActionHost,
  enqueue: (
    key: string,
    current: boolean,
    logSource: string,
    run: (next: boolean) => Promise<boolean>,
  ) => Promise<boolean>,
): Promise<void> {
  return enqueue('mono_downmix', host.snapshot.monoDownmix, 'DSP_MIXER', (next) =>
    host.runCommand(
      'DSP_MIXER',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'mono_downmix', enabled: next },
          persistence: 'temporary',
        }),
      () => {
        host.logs.push('I2C', 'DSP_MIXER', `MONO_DOWNMIX=${next ? 'ON' : 'OFF'} (temporary)`);
        if (!host.controlWriteQueue.hasPending('mono_downmix')) {
          host.notify({ kind: 'mono_downmix_changed', enabled: next });
        }
      },
    ),
  ).then(() => undefined);
}

export function toggleBtGameModeAction(
  host: DeviceActionHost,
  enqueue: (
    key: string,
    current: boolean,
    logSource: string,
    run: (next: boolean) => Promise<boolean>,
  ) => Promise<boolean>,
): Promise<void> {
  return enqueue('bt_game_mode', host.snapshot.btGameMode, 'BT_LATENCY', (next) => {
    const mode = host.getSwitchPersistenceMode('bt_game_mode');
    return host.runCommand(
      'BT_LATENCY',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'bt_game_mode', enabled: next },
          persistence: mode,
        }),
      () => {
        host.logs.push(
          host.activeTransportLogLevel,
          'BT_LATENCY',
          `BT_GAME_60MS=${next ? 'ON' : 'OFF'} (${mode})`,
        );
        if (!host.controlWriteQueue.hasPending('bt_game_mode')) {
          host.notify({ kind: 'bt_game_mode_changed', enabled: next });
        }
      },
    );
  }).then(() => undefined);
}

export function togglePromptToneMutedAction(
  host: DeviceActionHost,
  enqueue: (
    key: string,
    current: boolean,
    logSource: string,
    run: (next: boolean) => Promise<boolean>,
  ) => Promise<boolean>,
): Promise<void> {
  return enqueue('prompt_tone_muted', host.snapshot.promptToneMuted, 'PROMPT_TONE', (next) => {
    const mode = host.getSwitchPersistenceMode('prompt_tone_muted');
    return host.runCommand(
      'PROMPT_TONE',
      (t) =>
        t.setSwitchWithPersistence({
          action: { switchId: 'prompt_tone_muted', muted: next },
          persistence: mode,
        }),
      () => {
        host.logs.push(
          host.activeTransportLogLevel,
          'PROMPT_TONE',
          `PROMPT_TONE_MUTED=${next} (${mode})`,
        );
      },
    );
  }).then(() => undefined);
}

export function toggleLdacAction(
  host: DeviceActionHost,
  enqueue: (
    key: string,
    current: boolean,
    logSource: string,
    run: (next: boolean) => Promise<boolean>,
  ) => Promise<boolean>,
): Promise<void> {
  return enqueue('ldac', host.snapshot.ldacEnabled, 'BT_CODEC', (next) =>
    host.runCommand(
      'BT_CODEC',
      (t) => t.setLdacEnabled(next),
      () => {
        host.logs.push(
          host.activeTransportLogLevel,
          'BT_CODEC',
          `SONY_LDAC=${next ? 'ON' : 'OFF'}`,
        );
      },
    ),
  ).then(() => undefined);
}

export async function runWindowAction(
  fn: (() => Promise<void>) | undefined,
  onError: (err: ReturnType<typeof normalizeCommandError>) => void,
): Promise<void> {
  if (!fn) return;
  try {
    await fn();
  } catch (err) {
    onError(normalizeCommandError(err));
  }
}

export function focusMainTabAction(
  tab: NavSection | undefined,
  transport: { focusMainWindowTab: (tab?: NavSection) => Promise<void> } | null,
  onError: (err: ReturnType<typeof normalizeCommandError>) => void,
): Promise<void> {
  return runWindowAction(transport ? () => transport.focusMainWindowTab(tab) : undefined, onError);
}
