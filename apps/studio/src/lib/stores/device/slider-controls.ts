import {
  LED_DEFAULTS,
  LR_BALANCE_LIMITS,
  resolveMasterVolumeMax,
  UI_THROTTLE_MS,
} from '../../constants';
import type { SwitchPersistenceMode } from '../../switch-policy';
import type { StudioTransport } from '../../transport';
import type { CommandError, LedConfig, StudioSnapshotDto } from '../../types';
import type { LogsStore } from '../logs.svelte';
import { logLedSnapshot } from './actions';
import { VOLUME_DELTA_NOTICE_TTL_MS, type VolumeDeltaNotice } from './equality';
import { ThrottledSliderLane } from './write-queue';

export interface DeviceSliderHost {
  logs: LogsStore;
  getSnapshot: () => StudioSnapshotDto;
  getCanControlVolume: () => boolean;
  getCanControlBalance: () => boolean;
  getCanControlLed: () => boolean;
  getFlashWearOnPreGain: () => boolean;
  getVolumeUnmuteOnUp: () => boolean;
  shouldPersistControl: (id: 'master_volume' | 'lr_balance' | 'led_state') => boolean;
  getPendingVolume: () => number | null;
  setPendingVolume: (v: number | null) => void;
  getPendingBalance: () => number | null;
  setPendingBalance: (v: number | null) => void;
  getPendingLed: () => number | null;
  setPendingLed: (v: number | null) => void;
  setVolumeDeltaNotice: (n: VolumeDeltaNotice | null) => void;
  notifyVolumeStepped: (delta: number, volume: number, maxVolume: number) => void;
  recordError: (err: CommandError) => void;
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

/** 集中管理主音量 / 左右平衡 / LED 亮度三条高频滑块节流队列与防 Flash 磨损护栏。 */
export class DeviceSliderController {
  readonly volumeLane: ThrottledSliderLane;
  readonly balanceLane: ThrottledSliderLane;
  readonly ledLane: ThrottledSliderLane;
  lastNonZeroLedBrightness: number = LED_DEFAULTS.DEFAULT_BRIGHTNESS;
  private deltaNoticeTimer: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly host: DeviceSliderHost) {
    this.volumeLane = new ThrottledSliderLane({
      throttleMs: UI_THROTTLE_MS.VOLUME,
      getPending: () => host.getPendingVolume(),
      setPending: (v) => host.setPendingVolume(v),
      send: (value, persist) =>
        host.runPureBleAwareControlCommand(
          'MASTER_VOL',
          (t) => t.setMasterVolume(value, persist),
          (snap) =>
            host.logs.push(
              'I2C',
              'ACM8625S',
              `MasterVol=${snap.masterVolume}/${snap.masterVolumeMax} (${snap.volumeDb.toFixed(1)} dB, ${persist ? 'persistent' : 'temporary'})`,
            ),
        ),
    });

    this.balanceLane = new ThrottledSliderLane({
      throttleMs: UI_THROTTLE_MS.BALANCE,
      getPending: () => host.getPendingBalance(),
      setPending: (v) => host.setPendingBalance(v),
      send: (value, persist) => {
        const persistence: SwitchPersistenceMode = persist ? 'persistent' : 'temporary';
        return host.runCommand(
          'FINE_TRIM',
          (t) =>
            t.setSwitchWithPersistence({
              action: { switchId: 'lr_balance', balanceDb: value },
              persistence,
            }),
          (snap) =>
            host.logs.push(
              'I2C',
              'FINE_TRIM',
              `LR_BALANCE=${snap.lrBalanceDb.toFixed(2)} dB (${persistence})`,
            ),
        );
      },
    });

    this.ledLane = new ThrottledSliderLane({
      throttleMs: UI_THROTTLE_MS.LED_BRIGHTNESS,
      getPending: () => host.getPendingLed(),
      setPending: (v) => host.setPendingLed(v),
      send: (value, persist) => {
        const persistence: SwitchPersistenceMode = persist ? 'persistent' : 'temporary';
        const nextLed: LedConfig = { ...host.getSnapshot().led, brightness: value, persist };
        return host.runCommand(
          'WS2812B',
          (t) =>
            t.setSwitchWithPersistence({
              action: { switchId: 'led_state', led: nextLed },
              persistence,
            }),
          (snap) => logLedSnapshot(host.logs, snap, persistence),
        );
      },
    });
  }

  clear(): void {
    this.volumeLane.clear();
    this.balanceLane.clear();
    this.ledLane.clear();
    this.host.setVolumeDeltaNotice(null);
    if (this.deltaNoticeTimer) {
      clearTimeout(this.deltaNoticeTimer);
      this.deltaNoticeTimer = null;
    }
  }

  blockFlashWear(action: string, message: string): false {
    this.volumeLane.clear();
    const err: CommandError = {
      code: 'FLASH_PROTECTION_BLOCKED',
      message,
      recoverable: true,
      details: { reason: 'flash_wear_guard', action, requiredTrack: 'V2Lite', adr: 'ADR-002' },
    };
    this.host.recordError(err);
    this.host.logs.push('WARN', 'ADR-002', err.message);
    return false;
  }

  previewVolume(volume: number): void {
    if (this.host.getCanControlVolume()) {
      const maxVol = resolveMasterVolumeMax(this.host.getSnapshot().masterVolumeMax);
      this.volumeLane.preview(Math.round(Math.max(0, Math.min(maxVol, volume))));
    }
  }

  setVolume(volume: number, persist = false): Promise<boolean> {
    if (this.host.getFlashWearOnPreGain()) {
      return Promise.resolve(
        this.blockFlashWear(
          'set_master_volume',
          'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
        ),
      );
    }
    const maxVol = resolveMasterVolumeMax(this.host.getSnapshot().masterVolumeMax);
    return this.volumeLane.commit(Math.round(Math.max(0, Math.min(maxVol, volume))), persist);
  }

  async endVolumeDrag(commitValue?: number, options?: { cancelled?: boolean }): Promise<void> {
    const persist = !options?.cancelled && this.host.shouldPersistControl('master_volume');
    if (commitValue !== undefined) {
      await this.setVolume(commitValue, persist);
      return;
    }
    await this.volumeLane.endDrag(persist);
  }

  async stepVolume(delta: number): Promise<boolean> {
    if (this.host.getFlashWearOnPreGain()) {
      return this.blockFlashWear(
        'step_master_volume',
        'Stock 1.2.5 high-frequency HID 0x23 write blocked (ADR-002)',
      );
    }
    this.volumeLane.clear();
    const unmuteOnUp = this.host.getVolumeUnmuteOnUp();
    return this.host.runPureBleAwareControlCommand(
      'MASTER_VOL_STEP',
      (t) => t.stepMasterVolume(delta, unmuteOnUp),
      (snap) => {
        this.host.setVolumeDeltaNotice({ delta, resultVolume: snap.masterVolume, ts: Date.now() });
        if (this.deltaNoticeTimer) clearTimeout(this.deltaNoticeTimer);
        this.deltaNoticeTimer = setTimeout(() => {
          this.deltaNoticeTimer = null;
          this.host.setVolumeDeltaNotice(null);
        }, VOLUME_DELTA_NOTICE_TTL_MS);
        this.host.logs.push(
          'I2C',
          'ACM8625S',
          `MasterVol step(${delta > 0 ? `+${delta}` : delta}, unmuteOnUp=${unmuteOnUp ? '1' : '0'}) -> ${snap.masterVolume}/${snap.masterVolumeMax} (${snap.volumeDb.toFixed(1)} dB)`,
        );
        this.host.notifyVolumeStepped(delta, snap.masterVolume, snap.masterVolumeMax);
      },
    );
  }

  previewBalance(balanceDb: number): void {
    if (this.host.getCanControlBalance()) {
      this.balanceLane.preview(
        Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB,
      );
    }
  }

  setBalance(balanceDb: number, persist?: boolean): Promise<boolean> {
    const quantized =
      Math.round(balanceDb * LR_BALANCE_LIMITS.STEPS_PER_DB) / LR_BALANCE_LIMITS.STEPS_PER_DB;
    return this.balanceLane.commit(
      quantized,
      persist ?? this.host.shouldPersistControl('lr_balance'),
    );
  }

  async endBalanceDrag(commitValue?: number): Promise<void> {
    if (commitValue !== undefined) {
      await this.setBalance(commitValue);
      return;
    }
    await this.balanceLane.endDrag(this.host.shouldPersistControl('lr_balance'));
  }

  previewLed(brightness: number): void {
    if (this.host.getCanControlLed()) {
      this.ledLane.preview(
        Math.round(
          Math.max(LED_DEFAULTS.BRIGHTNESS_MIN, Math.min(LED_DEFAULTS.BRIGHTNESS_MAX, brightness)),
        ),
      );
    }
  }

  commitLed(brightness: number, persist?: boolean): Promise<boolean> {
    const clamped = Math.round(
      Math.max(LED_DEFAULTS.BRIGHTNESS_MIN, Math.min(LED_DEFAULTS.BRIGHTNESS_MAX, brightness)),
    );
    if (clamped > LED_DEFAULTS.BRIGHTNESS_MIN) this.lastNonZeroLedBrightness = clamped;
    return this.ledLane.commit(clamped, persist ?? this.host.shouldPersistControl('led_state'));
  }

  async endLedDrag(commitValue?: number): Promise<void> {
    if (commitValue !== undefined) {
      await this.commitLed(commitValue);
      return;
    }
    await this.ledLane.endDrag(this.host.shouldPersistControl('led_state'));
  }
}
