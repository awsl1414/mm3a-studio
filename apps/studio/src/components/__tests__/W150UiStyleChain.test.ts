import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  capabilitiesForTrack,
  createDisconnectedSnapshot,
  FOT_CONSTANTS,
} from '../../lib/constants';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { deviceStore, i18nStore, otaStore } from '../../lib/stores';
import type { StudioSnapshotDto } from '../../lib/types';
import ConsoleView from '../ConsoleView.svelte';
import FirmwareView from '../FirmwareView.svelte';
import MobileShell from '../mobile/MobileShell.svelte';
import SectionCard from '../ui/SectionCard.svelte';
import StatusBanner from '../ui/StatusBanner.svelte';

const STUDIO_SRC = resolve(import.meta.dirname, '../..');

function makeOnlineV2FullSnapshot(overrides: Partial<StudioSnapshotDto> = {}): StudioSnapshotDto {
  return {
    ...createDisconnectedSnapshot(),
    connected: true,
    firmwareTrack: 'V2Full',
    firmwareVersion: '1.2.5-v2-full',
    capabilities: capabilitiesForTrack('V2Full'),
    transportMode: 'ble_gaia',
    inputSource: 'Usb',
    masterVolume: 75,
    masterVolumeMax: 100,
    platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    ...overrides,
  };
}

function prepareReadyOta(): void {
  otaStore.selectTarget('v2-full');
  otaStore.preparedSource = 'auto_download';
  otaStore.activeFotPath = '/mock/MM3A-v2-full.fot';
  otaStore.fotCheck = {
    valid: true,
    fileName: 'MM3A-v2-full.fot',
    sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
    errorCode: null,
  };
  otaStore.inspectedPatch = {
    valid: true,
    fileName: 'MM3A-v2-full.fot',
    path: '/mock/MM3A-v2-full.fot',
    sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
    sha256: 'deadbeef',
    romProductId: '0xC6A3A868',
    bootTag: FOT_CONSTANTS.BOOT_TAG,
    crcValid: true,
    magicValid: true,
    rejectionReason: null,
    detectedProfile: 'v2-full',
    xresSilentPack: false,
  };
  otaStore.preflight = {
    ready: true,
    bleConnected: true,
    usbDisconnected: true,
    gaiaCoreVerified: true,
    batteryOrAcStable: true,
    fotVerified: true,
    fotPath: '/mock/MM3A-v2-full.fot',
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

describe('W150 全链路 UI 样式回归守门员', () => {
  let host: HTMLDivElement;
  let mounted: Array<ReturnType<typeof mount>> = [];
  let prevSnapshot: StudioSnapshotDto;
  let prevHydrated: boolean;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    mounted = [];
    prevSnapshot = deviceStore.snapshot;
    prevHydrated = deviceStore.hydrated;
    deviceStore.hydrated = true;
    deviceStore.snapshot = makeOnlineV2FullSnapshot();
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
    for (const inst of mounted) {
      void unmount(inst);
    }
    mounted = [];
    host.remove();
    deviceStore.snapshot = prevSnapshot;
    deviceStore.hydrated = prevHydrated;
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
    i18nStore.setLocale('zh-CN');
  });

  it('LiquidGlassSegment 裸轨禁用态不得叠加轨道边框与底色（防刷机时侧栏与底栏鼓出胶囊白框）', () => {
    const src = readFileSync(
      resolve(STUDIO_SRC, 'components/ui/LiquidGlassSegment.svelte'),
      'utf8',
    );
    expect(src).toMatch(/\.lg-seg-disabled:not\(\.lg-seg-bare\)\s*\{/);
    expect(src).not.toMatch(/^\s*\.lg-seg-disabled\s*\{/m);
  });

  it('MobileShell 将底部清空间隙置于内容包裹层（防止 position:sticky 吸底条与滚动容器 padding-bottom 双重叠加）', () => {
    const src = readFileSync(resolve(STUDIO_SRC, 'components/mobile/MobileShell.svelte'), 'utf8');
    expect(src).toMatch(/\.mobile-shell-content\s*\{[\s\S]*?padding-bottom:/);
    expect(src).not.toMatch(/\.mobile-shell-main\s*\{[^}]*padding-bottom:/);
    expect(src).toMatch(/\[data-dock-locked='1'\]\s*\.mobile-shell-content/);

    mounted.push(
      mount(MobileShell, {
        target: host,
        props: {
          activeTab: 'device_hub',
          onTabChange: () => {},
          title: '固件升级',
          connected: true,
          trackLabel: 'v2-full',
          dockLocked: true,
          children: createRawSnippet(() => ({ render: () => '<div>content</div>' })),
        },
      }),
    );
    flushSync();
    expect(
      host.querySelector('[data-testid="mobile-shell"]')?.getAttribute('data-dock-locked'),
    ).toBe('1');
  });

  it('FirmwareView 刷机激活态下安全项编号统一降噪、移动端开始按钮全宽容器包裹', () => {
    deviceStore.snapshot = makeOnlineV2FullSnapshot({
      platform: { ...PLATFORM_CAPABILITY_MATRIX.android },
    });
    prepareReadyOta();
    otaStore.otaProgress = {
      phase: 'streaming',
      blocksSent: 837,
      totalBlocks: FOT_CONSTANTS.BLOCKS,
      minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
      holdRemainingMs: 0,
      lastError: null,
    };

    mounted.push(mount(FirmwareView, { target: host }));
    flushSync();

    const step0 = host.querySelector('[data-testid="firmware-safety-step-0"]');
    expect(step0).not.toBeNull();
    const numStrong = step0?.querySelector('strong');
    expect(numStrong?.className).toContain('text-studio-disabled');
    expect(numStrong?.className).not.toContain('text-accent-amber');

    const progressCard = host.querySelector('[data-testid="firmware-ota-progress-card"]');
    expect(progressCard).not.toBeNull();

    const startBtn = Array.from(
      host.querySelectorAll('[data-testid="firmware-step-3"] button'),
    ).find((btn) => (btn.textContent ?? '').includes('开始无线升级'));
    expect(startBtn?.parentElement?.className).toContain('w-full');
  });

  it('ConsoleView 在 v2-full 刷机锁期间不得误弹需 v2-lite / 需 v2-full 能力徽章', () => {
    deviceStore.snapshot = makeOnlineV2FullSnapshot({
      ota: {
        phase: 'streaming',
        blocksSent: 837,
        totalBlocks: FOT_CONSTANTS.BLOCKS,
        minPostCommitHoldMs: FOT_CONSTANTS.MIN_POST_COMMIT_HOLD_MS,
        holdRemainingMs: 0,
        lastError: null,
      },
    });
    mounted.push(mount(ConsoleView, { target: host }));
    flushSync();

    const text = host.textContent ?? '';
    expect(text).not.toContain('需 v2-lite');
    expect(text).not.toContain('需 v2-full');
  });

  it('SectionCard 与 StatusBanner 单行标题/无标题态采用垂直居中对齐', () => {
    mounted.push(
      mount(SectionCard, {
        target: host,
        props: {
          title: '外观与主题',
          testId: 'test-section-no-sub',
        },
      }),
    );
    mounted.push(
      mount(StatusBanner, {
        target: host,
        props: {
          variant: 'warning',
          compact: true,
          testId: 'test-banner-no-title',
          children: createRawSnippet(() => ({ render: () => '<span>单行提示</span>' })),
        },
      }),
    );
    flushSync();

    const cardHeader = host.querySelector('[data-testid="test-section-no-sub"] > div');
    expect(cardHeader?.className).toContain('items-center');
    const bannerInner = host.querySelector('[data-testid="test-banner-no-title"] > div > div');
    expect(bannerInner?.className).toContain('items-center');
  });
});
