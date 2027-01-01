import { LED_DEFAULTS } from '../../constants';
import type { SwitchControlId, SwitchPersistenceMode } from '../../switch-policy';
import { normalizeCommandError, type StudioTransport } from '../../transport';
import type { ActionNotice, LedConfig, SleepConfig, StudioSnapshotDto } from '../../types';
import type { LogsStore } from '../logs.svelte';
import { buildNextLedConfig, logLedSnapshot } from './actions';
import type { DeviceSliderController } from './slider-controls';
import type { LatestWriteQueue } from './write-queue';

export interface DeviceControlWritesHost {
  logs: LogsStore;
  controlWriteQueue: LatestWriteQueue;
  sliders: DeviceSliderController;
  getSnapshot: () => StudioSnapshotDto;
  getFlashWearOnPreGain: () => boolean;
  getCanControlLedBlackout: () => boolean;
  getDisplayedLedBrightness: () => number;
  getSwitchPersistenceMode: (id: SwitchControlId) => SwitchPersistenceMode;
  clearPendingLedBrightnessIfIdle: () => void;
  onSleepLogged: (snap: StudioSnapshotDto, mode: SwitchPersistenceMode) => void;
  notify: (notice: ActionNotice) => void;
  runCommand: (
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
  ) => Promise<boolean>;
  runPureBleAwareControlCommand: (
    logSource: string,
    action: (transport: StudioTransport) => Promise<StudioSnapshotDto>,
    onSuccess?: (snap: StudioSnapshotDto) => void,
  ) => Promise<boolean>;
}

/**
 * 串行化布尔开关与 LED/休眠复合配置写入，避免连续快速点击时后者被前者旧快照覆盖。
 */
export class DeviceControlWrites {
  private readonly pendingFlags = new Map<string, boolean>();
  private pendingLedState: LedConfig | null = null;
  private pendingSleepState: SleepConfig | null = null;

  constructor(private readonly host: DeviceControlWritesHost) {}

  clear(): void {
    this.pendingFlags.clear();
    this.pendingLedState = null;
    this.pendingSleepState = null;
  }

  enqueueBooleanFlag = (
    key: string,
    currentVal: boolean,
    logSource: string,
    run: (next: boolean) => Promise<boolean>,
  ): Promise<boolean> => {
    const next = !(this.pendingFlags.get(key) ?? currentVal);
    this.pendingFlags.set(key, next);
    return this.host.controlWriteQueue
      .enqueue(key, async () => {
        const ok = await run(next);
        if (!this.host.controlWriteQueue.hasPending(key)) this.pendingFlags.delete(key);
        return ok;
      })
      .catch((err) => {
        this.host.logs.push('WARN', logSource, normalizeCommandError(err).message);
        return false;
      });
  };

  toggleMute(): Promise<boolean> {
    if (this.host.getFlashWearOnPreGain()) {
      return Promise.resolve(
        this.host.sliders.blockFlashWear(
          'set_mute',
          'Stock 1.2.5 mute via HID 0x23 write blocked (ADR-002)',
        ),
      );
    }
    return this.enqueueBooleanFlag('mute', this.host.getSnapshot().muted, 'SOFT_MUTE', (next) =>
      this.host.runPureBleAwareControlCommand(
        'SOFT_MUTE',
        (t) => t.setMute(next),
        (snap) => {
          this.host.logs.push(
            'I2C',
            'ACM8625S',
            snap.muted ? 'SOFT_MUTE=1 (0x58/0x5C)' : 'SOFT_MUTE=0',
          );
          if (!this.host.controlWriteQueue.hasPending('mute')) {
            this.host.notify({ kind: 'mute_changed', muted: snap.muted });
          }
        },
      ),
    );
  }

  toggleLedBlackout(blackout?: boolean): Promise<boolean> {
    if (!this.host.getCanControlLedBlackout()) return Promise.resolve(false);
    const cur = this.host.getDisplayedLedBrightness();
    if (cur > LED_DEFAULTS.BRIGHTNESS_MIN) this.host.sliders.lastNonZeroLedBrightness = cur;
    const shouldBlackout = blackout ?? cur > LED_DEFAULTS.BRIGHTNESS_MIN;
    return this.updateLed({
      brightness: shouldBlackout
        ? LED_DEFAULTS.BRIGHTNESS_MIN
        : Math.max(LED_DEFAULTS.MIN_RESTORE_BRIGHTNESS, this.host.sliders.lastNonZeroLedBrightness),
    });
  }

  updateLed(partial: Partial<LedConfig>): Promise<boolean> {
    if (partial.brightness !== undefined) this.host.sliders.ledLane.cancelForExternalOverride();
    const mode = this.host.getSwitchPersistenceMode('led_state');
    const next = buildNextLedConfig(
      this.pendingLedState ?? this.host.getSnapshot().led,
      partial,
      mode,
    );
    this.pendingLedState = next;
    return this.host.controlWriteQueue.enqueue('led', async () => {
      const ok = await this.host.runCommand(
        'WS2812B',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'led_state', led: next },
            persistence: mode,
          }),
        (snap) => logLedSnapshot(this.host.logs, snap, mode),
      );
      if (!this.host.controlWriteQueue.hasPending('led')) this.pendingLedState = null;
      if (
        partial.brightness !== undefined &&
        !this.host.sliders.ledLane.isDragging &&
        !this.host.sliders.ledLane.isInFlight
      ) {
        this.host.clearPendingLedBrightnessIfIdle();
      }
      return ok;
    });
  }

  updateSleep(partial: Partial<SleepConfig>): Promise<boolean> {
    const sleepMode = this.host.getSwitchPersistenceMode('auto_sleep');
    const next: SleepConfig = {
      ...(this.pendingSleepState ?? this.host.getSnapshot().sleep),
      ...partial,
    };
    this.pendingSleepState = next;
    return this.host.controlWriteQueue.enqueue('sleep', async () => {
      const ok = await this.host.runCommand(
        'POWER_MGR',
        (t) =>
          t.setSwitchWithPersistence({
            action: { switchId: 'auto_sleep', sleep: next },
            persistence: sleepMode,
          }),
        (snap) => this.host.onSleepLogged(snap, sleepMode),
      );
      if (!this.host.controlWriteQueue.hasPending('sleep')) this.pendingSleepState = null;
      return ok;
    });
  }
}
