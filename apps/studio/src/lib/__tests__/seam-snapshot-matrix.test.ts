import { describe, expect, it } from 'vitest';
import contractFixture from '../__fixtures__/studio-contract.fixture.json';
import { FOT_CONSTANTS } from '../constants';
import { DeviceStore } from '../stores/device.svelte';
import { EqWorkbenchStore } from '../stores/eq-workbench.svelte';
import { LogsStore } from '../stores/logs.svelte';
import { buildOtaLinkKey, OtaStore } from '../stores/ota.svelte';
import {
  createInitialOtaWizardState,
  deriveOtaWizard,
  type OtaWizardInputs,
  transitionOtaWizard,
} from '../stores/ota-wizard-machine';
import type { StudioTransport } from '../transport';
import type {
  DeviceCapabilities,
  FirmwareTrack,
  InputSource,
  OtaPreflightDto,
  OtaStatusDto,
  PeqBand,
  StudioSnapshotDto,
} from '../types';

type TransportKind = 'usb' | 'ble' | 'dual';
type BackendKind = 'direct' | 'daemon_uds';

const ALL_TRACKS: readonly FirmwareTrack[] = ['Stock125', 'V2Lite', 'V2Full', 'V2Debug'];
const ALL_TRANSPORTS: readonly TransportKind[] = ['usb', 'ble', 'dual'];
const ALL_BACKENDS: readonly BackendKind[] = ['direct', 'daemon_uds'];

const BASE_SAMPLE = structuredClone(contractFixture.sampleSnapshot) as StudioSnapshotDto;

/**
 * 与 `crates/mm3a-protocol/src/capabilities.rs::DeviceCapabilities::for_track` 保持逐字段一致，
 * 用于驱动 4 轨道 × 3 传输 × 2 后端（24 格）真实 Store 跨层接缝校验。
 */
function capabilitiesForTrack(track: FirmwareTrack): DeviceCapabilities {
  if (track === 'Stock125') {
    return {
      track,
      max_peq_bands: 8,
      master_vol_max: 16,
      firmware_build_rev: null,
      supports_uac_master_vol: false,
      supports_volatile_pre_gain: false,
      supports_explicit_flash_save: false,
      supports_hid_input_switch: false,
      supports_hid_lr_reverse: false,
      supports_hid_auto_sleep: false,
      supports_hid_master_vol: false,
      supports_hid_led_rgb: false,
      supports_hid_snapshot: false,
      supports_hid_boot_config: false,
      supports_ble_gaia_f5: true,
      supports_ble_gaia_f14: true,
      supports_ble_gaia_f16: true,
      supports_ble_gaia_f23: false,
      supports_ble_gaia_f24: true,
      supports_ble_gaia_f30: true,
      supports_ble_gaia_f31: false,
      supports_v2_ota_reboot_guard: false,
      has_stock_pre_gain_flash_wear_bug: true,
      has_stock_off_timer_readback_bug: true,
    };
  }
  if (track === 'V2Lite') {
    return {
      track,
      max_peq_bands: 8,
      master_vol_max: 16,
      firmware_build_rev: null,
      supports_uac_master_vol: true,
      supports_volatile_pre_gain: true,
      supports_explicit_flash_save: true,
      supports_hid_input_switch: true,
      supports_hid_lr_reverse: true,
      supports_hid_auto_sleep: false,
      supports_hid_master_vol: false,
      supports_hid_led_rgb: false,
      supports_hid_snapshot: false,
      supports_hid_boot_config: false,
      supports_ble_gaia_f5: true,
      supports_ble_gaia_f14: true,
      supports_ble_gaia_f16: true,
      supports_ble_gaia_f23: true,
      supports_ble_gaia_f24: true,
      supports_ble_gaia_f30: true,
      supports_ble_gaia_f31: false,
      supports_v2_ota_reboot_guard: true,
      has_stock_pre_gain_flash_wear_bug: false,
      has_stock_off_timer_readback_bug: true,
    };
  }
  return {
    track,
    max_peq_bands: 18,
    master_vol_max: 16,
    firmware_build_rev: null,
    supports_uac_master_vol: true,
    supports_volatile_pre_gain: true,
    supports_explicit_flash_save: true,
    supports_hid_input_switch: true,
    supports_hid_lr_reverse: true,
    supports_hid_auto_sleep: true,
    supports_hid_master_vol: true,
    supports_hid_led_rgb: true,
    supports_hid_snapshot: true,
    supports_hid_boot_config: true,
    supports_ble_gaia_f5: true,
    supports_ble_gaia_f14: true,
    supports_ble_gaia_f16: true,
    supports_ble_gaia_f23: true,
    supports_ble_gaia_f24: true,
    supports_ble_gaia_f30: true,
    supports_ble_gaia_f31: true,
    supports_v2_ota_reboot_guard: true,
    has_stock_pre_gain_flash_wear_bug: false,
    has_stock_off_timer_readback_bug: false,
  };
}

function makeSnapshot(options: {
  revision: number;
  track: FirmwareTrack;
  transport: TransportKind;
  backend: BackendKind;
  connected?: boolean;
  inputSource?: InputSource;
  peqBands?: PeqBand[];
  preGainDb?: number;
  ota?: Partial<OtaStatusDto>;
  vu?: StudioSnapshotDto['vu'];
}): StudioSnapshotDto {
  const { track, transport, backend, revision } = options;
  const connected = options.connected ?? true;
  const transportMode = !connected
    ? 'disconnected'
    : transport === 'usb'
      ? backend === 'daemon_uds'
        ? 'daemon_usb_hid'
        : 'usb_hid'
      : transport === 'ble'
        ? backend === 'daemon_uds'
          ? 'daemon_ble_gaia'
          : 'ble_gaia'
        : backend === 'daemon_uds'
          ? 'daemon_dual'
          : 'dual';
  const inputSource: InputSource =
    options.inputSource ?? (transport === 'ble' ? 'Bluetooth' : 'Usb');
  const isBleOnly = transport === 'ble';
  const isStock = track === 'Stock125';

  return {
    ...structuredClone(BASE_SAMPLE),
    revision,
    connected,
    transportMode,
    canControlOffTimer: connected && !isBleOnly,
    firmwareVersion:
      track === 'Stock125'
        ? '1.2.5'
        : track === 'V2Lite'
          ? '1.2.5-v2-lite'
          : track === 'V2Debug'
            ? '1.2.5-v2-debug'
            : '1.2.5-v2-full',
    firmwareTrack: track,
    capabilities: capabilitiesForTrack(track),
    inputSource,
    peqBands: options.peqBands
      ? structuredClone(options.peqBands)
      : structuredClone(BASE_SAMPLE.peqBands),
    preGainDb: options.preGainDb ?? 0,
    stream: {
      transport: isBleOnly ? 'BT' : 'USB',
      bitDepth: isBleOnly ? 16 : 24,
      sampleRateHz: isBleOnly ? 48000 : 96000,
      codecLabel: isBleOnly ? 'LDAC' : 'UAC 1.0 PCM',
      linkLabel: backend === 'daemon_uds' ? 'mm3a-daemon' : isBleOnly ? 'BLE GAIA' : '35D8:012E',
    },
    vu: options.vu !== undefined ? options.vu : isStock ? null : structuredClone(BASE_SAMPLE.vu),
    ota: {
      phase: 'idle',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
      ...options.ota,
    },
  };
}

function makeValidFotBuffer(): ArrayBuffer {
  const buf = new ArrayBuffer(FOT_CONSTANTS.EXPECTED_SIZE);
  const bytes = new Uint8Array(buf);
  FOT_CONSTANTS.MAGIC_BYTES.forEach((b, idx) => {
    bytes[idx] = b;
  });
  new DataView(buf).setUint32(
    FOT_CONSTANTS.ROM_PRODUCT_ID_OFFSET,
    FOT_CONSTANTS.ROM_PRODUCT_ID,
    true,
  );
  return buf;
}

function createSeamHarness() {
  const logs = new LogsStore();
  let deviceStoreRef: DeviceStore | null = null;
  let eqWorkbenchStoreRef: EqWorkbenchStore | null = null;
  const otaStore = new OtaStore({
    getSourceTrack: () =>
      deviceStoreRef?.snapshot.connected ? deviceStoreRef.snapshot.firmwareTrack : null,
    getLinkKey: () =>
      deviceStoreRef ? buildOtaLinkKey(deviceStoreRef.snapshot, deviceStoreRef.isPreviewMode) : '',
  });
  const deviceStore = new DeviceStore({
    logs,
    onOtaStatusSynced: (ota) => otaStore.syncOtaStatus(ota),
    onSnapshotSynced: (snap) => {
      otaStore.syncDeviceLinkState(buildOtaLinkKey(snap, deviceStore.isPreviewMode));
      eqWorkbenchStoreRef?.syncFromDevice(snap.peqBands, snap.preGainDb, false);
    },
  });
  deviceStoreRef = deviceStore;
  const eqWorkbenchStore = new EqWorkbenchStore({
    getSampleRateHz: () => deviceStore.snapshot.stream.sampleRateHz,
    getHardwareBandLimit: () => deviceStore.snapshot.capabilities.max_peq_bands,
    logs,
  });
  eqWorkbenchStoreRef = eqWorkbenchStore;

  return {
    deviceStore,
    otaStore,
    eqWorkbenchStore,
    pushSnapshot(snapshot: StudioSnapshotDto, options?: { forceRehydrate?: boolean }): boolean {
      const applied = deviceStore.applySnapshot(snapshot, options);
      if (!deviceStore.hydrated) {
        deviceStore.hydrated = true;
      }
      return applied;
    },
  };
}

function wizardInputsFromOta(otaStore: OtaStore, deviceStore: DeviceStore): OtaWizardInputs {
  return {
    isMobileFormFactor: false,
    selectedTarget: otaStore.selectedTarget,
    fotCheck: otaStore.fotCheck,
    inspectedPatch: otaStore.inspectedPatch,
    preparedSource: otaStore.preparedSource,
    xresSilentPack: otaStore.xresSilentPack,
    activeFotPath: otaStore.activeFotPath,
    preflight: otaStore.preflight,
    isRunningPreflight: otaStore.isRunningPreflight,
    lastPreflightError: otaStore.lastError,
    checklist: otaStore.checklist,
    otaProgress: otaStore.otaProgress,
    isFlashing: otaStore.isFlashing,
    otaLinkKey: buildOtaLinkKey(deviceStore.snapshot, deviceStore.isPreviewMode),
  };
}

function makeReadyPreflight(fotPath: string): OtaPreflightDto {
  return {
    ready: true,
    fotPath,
    fotVerified: true,
    gaiaCoreVerified: true,
    bleConnected: true,
    usbDisconnected: true,
    batteryOrAcStable: true,
    blockingReason: null,
    checks: [],
    warnings: [],
  };
}

describe('前端 24 格硬件状态矩阵与跨层接缝测试（直驱真实 Store，零 spyOn 绕路）', () => {
  const cells = ALL_TRACKS.flatMap((track) =>
    ALL_TRANSPORTS.flatMap((transport) =>
      ALL_BACKENDS.map((backend) => ({ track, transport, backend })),
    ),
  );

  it('矩阵维度精确为 24 格（4 轨道 × 3 传输 × 2 后端）', () => {
    expect(cells).toHaveLength(24);
  });

  for (const { track, transport, backend } of cells) {
    it(`[${track} | ${transport} | ${backend}] 能力标志、传输识别、PEQ 上限与 VU 不变量严格成立`, () => {
      const harness = createSeamHarness();
      const snap = makeSnapshot({ revision: 1, track, transport, backend });
      expect(harness.pushSnapshot(snap)).toBe(true);

      const { deviceStore, otaStore } = harness;
      expect(deviceStore.isOnline).toBe(true);
      expect(deviceStore.snapshot.firmwareTrack).toBe(track);

      // 1. 纯蓝牙连接识别与 off-timer 门禁
      if (transport === 'ble') {
        expect(deviceStore.snapshot.stream.transport).toBe('BT');
        expect(deviceStore.isPureBleConnection).toBe(true);
        expect(deviceStore.canControlOffTimer).toBe(false);
        expect(deviceStore.activeTransportLogLevel).toBe('BLE');
      } else {
        expect(deviceStore.snapshot.stream.transport).toBe('USB');
        expect(deviceStore.isPureBleConnection).toBe(false);
        expect(deviceStore.canControlOffTimer).toBe(true);
        expect(deviceStore.activeTransportLogLevel).toBe('USB');
      }

      // 2. 轨道能力矩阵与 Flash 磨损防护
      if (track === 'Stock125') {
        expect(deviceStore.flashWearOnPreGain).toBe(true);
        expect(deviceStore.showStockFlashGuard).toBe(true);
        expect(deviceStore.canControlMasterVolume).toBe(false);
        expect(deviceStore.canControlLedRgb).toBe(false);
        expect(deviceStore.capabilities.max_peq_bands).toBe(8);
        expect(deviceStore.vuTelemetry).toBeNull();
      } else if (track === 'V2Lite') {
        expect(deviceStore.flashWearOnPreGain).toBe(false);
        expect(deviceStore.canControlMasterVolume).toBe(false);
        expect(deviceStore.isV2LiteUacVolumeOnly).toBe(true);
        expect(deviceStore.canControlLedRgb).toBe(false);
        expect(deviceStore.capabilities.max_peq_bands).toBe(8);
      } else {
        expect(deviceStore.flashWearOnPreGain).toBe(false);
        expect(deviceStore.canControlMasterVolume).toBe(true);
        expect(deviceStore.canControlLedRgb).toBe(true);
        expect(deviceStore.capabilities.max_peq_bands).toBe(18);
      }

      // 3. 调试工作台仅在 V2Debug 非纯蓝牙下解锁
      expect(deviceStore.isDebugTrack).toBe(track === 'V2Debug');
      expect(deviceStore.canUseUsbDebug).toBe(track === 'V2Debug' && transport !== 'ble');

      // 4. OTA 链接指纹与传输分类一致性
      const linkKey = buildOtaLinkKey(deviceStore.snapshot, deviceStore.isPreviewMode);
      expect(linkKey).toContain(`|${transport}|`);
      expect(linkKey).toContain(`|${track}|`);
      expect(otaStore.otaProgress.phase).toBe('idle');
    });
  }

  it('历史逃逸场景 1：Stock125 纯蓝牙识别为 BT 且从 V2Full 切回 Stock125 时清空 VU', () => {
    const harness = createSeamHarness();
    expect(
      harness.pushSnapshot(
        makeSnapshot({ revision: 1, track: 'V2Full', transport: 'dual', backend: 'daemon_uds' }),
      ),
    ).toBe(true);
    expect(harness.deviceStore.vuTelemetry).not.toBeNull();

    expect(
      harness.pushSnapshot(
        makeSnapshot({
          revision: 2,
          track: 'Stock125',
          transport: 'ble',
          backend: 'daemon_uds',
          inputSource: 'Bluetooth',
          vu: null,
        }),
      ),
    ).toBe(true);
    expect(harness.deviceStore.snapshot.stream.transport).toBe('BT');
    expect(harness.deviceStore.snapshot.inputSource).toBe('Bluetooth');
    expect(harness.deviceStore.isPureBleConnection).toBe(true);
    expect(harness.deviceStore.canControlOffTimer).toBe(false);
    expect(harness.deviceStore.vuTelemetry).toBeNull();
  });

  it('历史逃逸场景 2：冷启非平直 PEQ 快照直灌 DeviceStore 后完整水合到 EqWorkbenchStore（绝不变平）', () => {
    const harness = createSeamHarness();
    const nonFlatBands = structuredClone(BASE_SAMPLE.peqBands);
    nonFlatBands[2] = { ...nonFlatBands[2], freq_hz: 250, q: 1.4, gain_db: 3.5 };
    nonFlatBands[5] = { ...nonFlatBands[5], freq_hz: 2500, q: 2.0, gain_db: -2.2 };

    expect(
      harness.pushSnapshot(
        makeSnapshot({
          revision: 10,
          track: 'V2Full',
          transport: 'usb',
          backend: 'daemon_uds',
          peqBands: nonFlatBands,
          preGainDb: -3.5,
        }),
      ),
    ).toBe(true);

    expect(harness.eqWorkbenchStore.bands[2].gain_db).toBeCloseTo(3.5, 2);
    expect(harness.eqWorkbenchStore.bands[5].gain_db).toBeCloseTo(-2.2, 2);
    expect(harness.eqWorkbenchStore.preGainDb).toBeCloseTo(-3.5, 2);
    expect(harness.eqWorkbenchStore.deviceBaselineBands[2].gain_db).toBeCloseTo(3.5, 2);
  });

  it('历史逃逸场景 3：BT 预检通过进入 Step 3 后切 USB 触发 TOCTOU 失效并回退 Step 2', async () => {
    const harness = createSeamHarness();
    const { deviceStore, otaStore } = harness;

    // 初始纯蓝牙连接
    expect(
      harness.pushSnapshot(
        makeSnapshot({ revision: 1, track: 'Stock125', transport: 'ble', backend: 'direct' }),
      ),
    ).toBe(true);

    otaStore.inspectFotBytes('MM3A-1.2.5-v2-full.fot', makeValidFotBuffer());
    const stubTransport = {
      runOtaPreflight: async (fotPath: string) => makeReadyPreflight(fotPath),
    } as unknown as StudioTransport;

    const preflight = await otaStore.runPreflight(stubTransport);
    expect(preflight?.ready).toBe(true);
    for (let i = 0; i < 5; i += 1) {
      otaStore.toggleStep(i);
    }
    expect(otaStore.canStartFlash).toBe(true);

    let wizardState = createInitialOtaWizardState();
    let stepResult = transitionOtaWizard(
      wizardState,
      { type: 'select_step', step: 3 },
      wizardInputsFromOta(otaStore, deviceStore),
    );
    wizardState = stepResult.state;
    expect(wizardState.activeStep).toBe(3);

    // 外部扰动：插入 USB 线并切换输入源
    expect(
      harness.pushSnapshot(
        makeSnapshot({
          revision: 2,
          track: 'Stock125',
          transport: 'usb',
          backend: 'direct',
          inputSource: 'Usb',
        }),
      ),
    ).toBe(true);

    expect(otaStore.preflight).toBeNull();
    expect(otaStore.checklist[0]).toBe(false);
    expect(otaStore.checklist[1]).toBe(false);
    expect(otaStore.canStartFlash).toBe(false);

    stepResult = transitionOtaWizard(
      wizardState,
      { type: 'reconcile_inputs' },
      wizardInputsFromOta(otaStore, deviceStore),
    );
    wizardState = stepResult.state;
    expect(wizardState.activeStep).toBe(2);
    expect(stepResult.derived.canEnterStep3).toBe(false);
    expect(stepResult.derived.steps[2].disabled).toBe(true);
  });

  it('历史逃逸场景 4：Round 1 达 1674/1674 终态后切入 Round 2 归零，且延迟回推旧终态绝不复活进度', () => {
    const harness = createSeamHarness();
    const { otaStore } = harness;

    expect(
      harness.pushSnapshot(
        makeSnapshot({
          revision: 1,
          track: 'V2Full',
          transport: 'ble',
          backend: 'daemon_uds',
          ota: {
            phase: 'completed',
            blocksSent: FOT_CONSTANTS.BLOCKS,
            totalBlocks: FOT_CONSTANTS.BLOCKS,
            holdRemainingMs: 0,
          },
        }),
      ),
    ).toBe(true);
    expect(otaStore.otaProgress.phase).toBe('completed');
    expect(otaStore.otaProgress.blocksSent).toBe(FOT_CONSTANTS.BLOCKS);
    expect(otaStore.progressPercent).toBe(100);

    // 不重启直接切回滚目标进入 Round 2
    otaStore.selectRollbackStock125();
    expect(otaStore.otaProgress.phase).toBe('idle');
    expect(otaStore.otaProgress.blocksSent).toBe(0);
    expect(otaStore.progressPercent).toBe(0);

    // 后端周期性延迟回推上一轮 1674/1674 completed 快照
    expect(
      harness.pushSnapshot(
        makeSnapshot({
          revision: 2,
          track: 'V2Full',
          transport: 'ble',
          backend: 'daemon_uds',
          ota: {
            phase: 'completed',
            blocksSent: FOT_CONSTANTS.BLOCKS,
            totalBlocks: FOT_CONSTANTS.BLOCKS,
            holdRemainingMs: 0,
          },
        }),
      ),
    ).toBe(true);
    expect(otaStore.otaProgress.phase).toBe('idle');
    expect(otaStore.otaProgress.blocksSent).toBe(0);
    expect(otaStore.progressPercent).toBe(0);
  });

  it('历史逃逸场景 5：OTA 三阶段（handshaking / streaming / post_commit_hold）全能力锁死且免疫扰动', () => {
    const harness = createSeamHarness();
    const { deviceStore, otaStore } = harness;
    const phases: Array<{
      phase: OtaStatusDto['phase'];
      blocksSent: number;
      holdRemainingMs: number;
    }> = [
      { phase: 'handshaking', blocksSent: 0, holdRemainingMs: 0 },
      { phase: 'streaming', blocksSent: 800, holdRemainingMs: 0 },
      { phase: 'post_commit_hold', blocksSent: FOT_CONSTANTS.BLOCKS, holdRemainingMs: 5000 },
    ];

    otaStore.inspectFotBytes('MM3A-1.2.5-v2-full.fot', makeValidFotBuffer());
    let revision = 1;
    for (const item of phases) {
      expect(
        harness.pushSnapshot(
          makeSnapshot({
            revision: revision++,
            track: 'V2Full',
            transport: 'ble',
            backend: 'daemon_uds',
            ota: item,
          }),
        ),
      ).toBe(true);

      expect(deviceStore.isOtaLocked).toBe(true);
      expect(deviceStore.canSwitchInput).toBe(false);
      expect(deviceStore.canControlMasterVolume).toBe(false);
      expect(deviceStore.canWritePeqHardware).toBe(false);
      expect(deviceStore.canTriggerDangerPowerOff).toBe(false);
      expect(deviceStore.canUseUsbDebug).toBe(false);

      // 刷机活跃期间切回 Step 1 必须被向导锁死在 Step 3
      const wizardState = { activeStep: 3 as const, lastAutoPreflightKey: '' };
      const attempt = transitionOtaWizard(
        wizardState,
        { type: 'select_step', step: 1 },
        wizardInputsFromOta(otaStore, deviceStore),
      );
      expect(attempt.state.activeStep).toBe(3);
      expect(attempt.derived.isOtaLocked).toBe(true);

      // 活跃期忽略外部链接键变化导致的预检清理
      const invalidated = otaStore.syncDeviceLinkState('0|disconnected|Usb|Stock125|0');
      expect(invalidated).toBe(false);
    }

    // 验证 deriveOtaWizard 与 store 锁态一致，并回收 post_commit_hold 定时器避免泄漏
    const finalDerived = deriveOtaWizard(wizardInputsFromOta(otaStore, deviceStore), 3);
    expect(finalDerived.canStartFlash).toBe(false);
    expect(finalDerived.steps[0].disabled).toBe(true);
    expect(finalDerived.steps[1].disabled).toBe(true);
    otaStore.destroy();
  });
});
