import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  capabilitiesForTrack,
  createDisconnectedSnapshot,
  FOT_CONSTANTS,
} from '../../lib/constants';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { deviceStore, i18nStore, otaStore } from '../../lib/stores';
import type { StudioSnapshotDto } from '../../lib/types';
import FirmwareView from '../FirmwareView.svelte';

function makeSnapshot(overrides: Partial<StudioSnapshotDto> = {}): StudioSnapshotDto {
  return {
    ...createDisconnectedSnapshot(),
    connected: true,
    firmwareTrack: 'Stock125',
    firmwareVersion: '1.2.5',
    capabilities: capabilitiesForTrack('Stock125'),
    transportMode: 'ble_gaia',
    inputSource: 'Bluetooth',
    masterVolume: 10,
    masterVolumeMax: 16,
    platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    ...overrides,
  };
}

function prepareReadyTarget(profile: 'v2-full' | 'stock-1.2.5'): void {
  if (profile === 'stock-1.2.5') {
    otaStore.selectRollbackStock125();
  } else {
    otaStore.selectTarget(profile);
  }
  otaStore.preparedSource = 'auto_download';
  otaStore.activeFotPath = `/tmp/mm3a-${profile}.fot`;
  otaStore.fotCheck = {
    valid: true,
    fileName: `mm3a-${profile}.fot`,
    sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
    errorCode: null,
  };
  otaStore.inspectedPatch = {
    valid: true,
    fileName: `mm3a-${profile}.fot`,
    path: `/tmp/mm3a-${profile}.fot`,
    sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
    sha256: 'deadbeef',
    romProductId: '0x1234',
    bootTag: FOT_CONSTANTS.BOOT_TAG,
    crcValid: true,
    magicValid: true,
    rejectionReason: null,
    detectedProfile: profile,
    xresSilentPack: false,
  };
  otaStore.preflight = {
    ready: true,
    bleConnected: true,
    usbDisconnected: true,
    gaiaCoreVerified: true,
    batteryOrAcStable: true,
    fotVerified: true,
    fotPath: `/tmp/mm3a-${profile}.fot`,
    warnings: [],
    checks: [
      { id: 'ble_link', passed: true, detail: '' },
      { id: 'usb_unplugged', passed: true, detail: '' },
      { id: 'gaia_core', passed: true, detail: '' },
      { id: 'ac_power', passed: true, detail: '' },
      { id: 'fot_gate', passed: true, detail: '' },
    ],
    blockingReason: null,
  };
}

describe('固件刷写风险与免责提示（zh-CN / en-US）', () => {
  let host: HTMLDivElement;
  let instance: ReturnType<typeof mount> | null = null;
  let prevSnapshot: StudioSnapshotDto;
  let prevHydrated: boolean;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    prevSnapshot = deviceStore.snapshot;
    prevHydrated = deviceStore.hydrated;
    deviceStore.hydrated = true;
    deviceStore.snapshot = makeSnapshot();
    i18nStore.setLocale('zh-CN');
    otaStore.clearFot();
    otaStore.preflight = null;
    otaStore.otaProgress = {
      ...otaStore.otaProgress,
      phase: 'idle',
      blocksSent: 0,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      holdRemainingMs: 0,
      lastError: null,
    };
  });

  afterEach(() => {
    if (instance) {
      void unmount(instance);
      instance = null;
    }
    host.remove();
    deviceStore.snapshot = prevSnapshot;
    deviceStore.hydrated = prevHydrated;
    otaStore.clearFot();
    otaStore.preflight = null;
    i18nStore.setLocale('zh-CN');
  });

  it('Step 1 仅在选中自定义 v2 轨道时展示双语精简风险提示，切换原厂 1.2.5 时隐藏', () => {
    otaStore.selectTarget('v2-full');
    instance = mount(FirmwareView, { target: host });
    flushSync();

    const step1Notice = host.querySelector('[data-testid="firmware-step1-risk-notice"]');
    expect(step1Notice).not.toBeNull();
    expect(step1Notice?.getAttribute('role')).toBe('note');
    expect(step1Notice?.textContent).toContain('非官方');
    expect(step1Notice?.textContent).toContain('原厂 1.2.5');
    expect(step1Notice?.textContent).toContain('保修');
    expect(step1Notice?.textContent).not.toMatch(/[!！]/);

    i18nStore.setLocale('en-US');
    flushSync();
    expect(step1Notice?.textContent).toContain('unofficial');
    expect(step1Notice?.textContent).toContain('stock 1.2.5');
    expect(step1Notice?.textContent).toContain('warranty');
    expect(step1Notice?.textContent).not.toMatch(/[!！]/);

    otaStore.selectRollbackStock125();
    flushSync();
    expect(host.querySelector('[data-testid="firmware-step1-risk-notice"]')).toBeNull();
  });

  it('Step 3 在移动端与桌面端均展示风险免责提示卡，保留 5 项勾选框且覆盖双语全部语义', () => {
    // 使用移动端形态使 Step 1/2/3 同时展开，直接断言 Step 3 提示卡与按钮顺序
    deviceStore.snapshot = makeSnapshot({
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    });
    prepareReadyTarget('v2-full');

    instance = mount(FirmwareView, { target: host });
    flushSync();

    const step3 = host.querySelector('[data-testid="firmware-step-3"]');
    expect(step3).not.toBeNull();
    expect(step3?.querySelectorAll('input[type="checkbox"]')).toHaveLength(5);

    const card = step3?.querySelector('[data-testid="firmware-risk-disclaimer-card"]');
    expect(card).not.toBeNull();
    expect(card?.getAttribute('role')).toBe('note');
    const zhText = card?.textContent ?? '';
    expect(zhText).toContain('刷写风险与免责提示');
    expect(zhText).toContain('非官方');
    expect(zhText).toContain('原厂 1.2.5');
    expect(zhText).toContain('断电');
    expect(zhText).toContain('蓝牙断开');
    expect(zhText).toContain('保修');
    expect(zhText).toContain('USB-C');
    expect(zhText).not.toMatch(/[!！]/);
    // 兼容 E2E 回归断言：风险卡不得混入终态进度关键词
    expect(zhText).not.toContain('412');
    expect(zhText).not.toContain('升级中断');
    expect(zhText).not.toContain('100%');

    i18nStore.setLocale('en-US');
    flushSync();
    const enText = card?.textContent ?? '';
    expect(enText).toContain('Flashing Risk & Disclaimer');
    expect(enText).toContain('unofficial');
    expect(enText).toContain('stock 1.2.5');
    expect(enText).toContain('AC power loss');
    expect(enText).toContain('Bluetooth drops');
    expect(enText).toContain('warranty');
    expect(enText).toContain('at your own risk');
    expect(enText).toContain('USB-C');
    expect(enText).not.toMatch(/[!！]/);

    // 切换为原厂 1.2.5 回滚时切换为原厂回滚风险说明
    prepareReadyTarget('stock-1.2.5');
    flushSync();
    const stockEnText = card?.textContent ?? '';
    expect(stockEnText).toContain('Restoring official stock 1.2.5');
    expect(stockEnText).toContain('at your own risk');

    i18nStore.setLocale('zh-CN');
    flushSync();
    const stockZhText = card?.textContent ?? '';
    expect(stockZhText).toContain('回滚官方原厂 1.2.5');
    expect(stockZhText).toContain('自行承担责任');
  });
});
