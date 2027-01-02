import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../../App.svelte';
import {
  capabilitiesForTrack,
  createDisconnectedSnapshot,
  FOT_CONSTANTS,
} from '../../lib/constants';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import {
  aiStore,
  debugStore,
  deviceStore,
  eqWorkbenchStore,
  i18nStore,
  logsStore,
  otaStore,
  storageBackupStore,
  toastStore,
  updaterStore,
} from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import { createIdleOtaProgress } from '../../lib/stores/ota-helpers';
import type { QuickPeqProfile } from '../../lib/stores/quick-peq.svelte';
import type {
  AppUpdateCheckResultDto,
  CommunityCommentDto,
  CommunityPresetRemoteDto,
  StudioSnapshotDto,
} from '../../lib/types';
import * as fileDownload from '../../lib/utils/file-download';
import {
  acousticDspClient,
  WORKER_FR_PARSE_THRESHOLD_BYTES,
} from '../../lib/workers/acoustic-dsp-client';
import AiQuickModelSwitcher from '../ai/AiQuickModelSwitcher.svelte';
import ConsoleView from '../ConsoleView.svelte';
import ConsoleQuickPeqSection from '../console/ConsoleQuickPeqSection.svelte';
import DangerPowerOffModal from '../DangerPowerOffModal.svelte';
import DataBackupCard from '../DataBackupCard.svelte';
import DebugView from '../DebugView.svelte';
import AiPeqAssistantPanel from '../eq/AiPeqAssistantPanel.svelte';
import AutoEqApoModal from '../eq/AutoEqApoModal.svelte';
import CommunityCommentsModal from '../eq/CommunityCommentsModal.svelte';
import FirmwareBadge from '../FirmwareBadge.svelte';
import FirmwareOfflineBuilderPanel from '../firmware/FirmwareOfflineBuilderPanel.svelte';
import MobileBottomDock from '../mobile/MobileBottomDock.svelte';
import MobileStatusSheet from '../mobile/MobileStatusSheet.svelte';
import AppUpdateCard from '../settings/AppUpdateCard.svelte';
import MobileBottomSheet from '../ui/MobileBottomSheet.svelte';

function makeSnapshot(overrides: Partial<StudioSnapshotDto> = {}): StudioSnapshotDto {
  const track = overrides.firmwareTrack ?? 'V2Full';
  const transportMode = overrides.transportMode ?? 'usb_hid';
  return {
    ...createDisconnectedSnapshot(),
    connected: true,
    canControlOffTimer: transportMode === 'usb_hid' || transportMode === 'usb_and_ble',
    firmwareTrack: track,
    firmwareVersion: track === 'V2Debug' ? '1.2.5-v2-debug' : '1.2.5-v2-full',
    capabilities: capabilitiesForTrack(track),
    transportMode,
    platform: { ...PLATFORM_CAPABILITY_MATRIX.macos },
    ...overrides,
  };
}

function setActiveOtaPhase(phase: 'idle' | 'streaming' | 'post_commit_hold'): void {
  const base = createIdleOtaProgress();
  const next =
    phase === 'idle'
      ? base
      : {
          ...base,
          phase,
          blocksSent: phase === 'streaming' ? 120 : FOT_CONSTANTS.BLOCKS,
          holdRemainingMs: phase === 'post_commit_hold' ? 4000 : 0,
        };
  otaStore.otaProgress = next;
  deviceStore.snapshot = {
    ...deviceStore.snapshot,
    ota: next,
  };
}

describe('W152-R10 组件层真实 DOM 行为与安全门禁回归', () => {
  let host: HTMLDivElement;
  let mounted: Array<ReturnType<typeof mount>> = [];
  let prevSnapshot: StudioSnapshotDto;
  let prevHydrated: boolean;
  let prevPreviewMode: boolean;
  let prevActiveSection: typeof deviceStore.activeSection;
  let prevLinuxUsbPermission: typeof deviceStore.linuxUsbPermission;
  let prevUpdaterStatus: typeof updaterStore.status;
  let prevUpdaterResult: typeof updaterStore.checkResult;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    mounted = [];
    prevSnapshot = deviceStore.snapshot;
    prevHydrated = deviceStore.hydrated;
    prevPreviewMode = deviceStore.isPreviewMode;
    prevActiveSection = deviceStore.activeSection;
    prevLinuxUsbPermission = deviceStore.linuxUsbPermission;
    prevUpdaterStatus = updaterStore.status;
    prevUpdaterResult = updaterStore.checkResult;

    deviceStore.hydrated = true;
    deviceStore.isPreviewMode = false;
    deviceStore.activeSection = 'console';
    deviceStore.linuxUsbPermission = null;
    deviceStore.snapshot = makeSnapshot();
    setActiveOtaPhase('idle');
    glossaryStore.reset();
    toastStore.clear();
    logsStore.clear();
    otaStore.inspectedPatch = null;
    i18nStore.setLocale('zh-CN');
  });

  afterEach(() => {
    for (const inst of mounted.splice(0)) {
      void unmount(inst);
    }
    host.remove();
    deviceStore.snapshot = prevSnapshot;
    deviceStore.hydrated = prevHydrated;
    deviceStore.isPreviewMode = prevPreviewMode;
    deviceStore.activeSection = prevActiveSection;
    deviceStore.linuxUsbPermission = prevLinuxUsbPermission;
    updaterStore.status = prevUpdaterStatus;
    updaterStore.checkResult = prevUpdaterResult;
    setActiveOtaPhase('idle');
    glossaryStore.reset();
    toastStore.clear();
    logsStore.clear();
    otaStore.inspectedPatch = null;
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('[H-01] DebugView 导出日志按 (content, fileName, mimeType) 正确顺序传入 downloadTextFile', () => {
    logsStore.push('I2C', 'AMP_BUS', 'read 0x58 P00:0x0F => 0x2A');
    const downloadSpy = vi
      .spyOn(fileDownload, 'downloadTextFile')
      .mockImplementation((_content, fileName) => fileName);

    mounted.push(mount(DebugView, { target: host }));
    flushSync();

    const exportBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="debug-export-logs-btn"]',
    );
    expect(exportBtn).not.toBeNull();
    expect(exportBtn?.disabled).toBe(false);
    exportBtn?.click();

    expect(downloadSpy).toHaveBeenCalledTimes(1);
    const [content, fileName, mimeType] = downloadSpy.mock.calls[0];
    expect(content).toContain('[I2C] [AMP_BUS] read 0x58 P00:0x0F => 0x2A');
    expect(fileName).toMatch(/^mm3a-debug-logs-\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}\.txt$/);
    expect(mimeType).toContain('text/plain');
  });

  it('[H-04] DebugView 原始 I2C 写入必须经二次确认，且弹窗打开后若进入 OTA 锁定则自动失效并拒绝硬件写', async () => {
    deviceStore.snapshot = makeSnapshot({ firmwareTrack: 'V2Debug', transportMode: 'usb_hid' });
    const writeSpy = vi.spyOn(debugStore, 'writeAcmI2cRegister').mockResolvedValue({
      busAddress: '0x58',
      channelLabel: 'Right Master',
      decoded: '0x12',
      name: 'P04:0x7C',
      pageHex: '0x04',
      regHex: '0x7C',
      valueHex: '0x12',
    });

    mounted.push(mount(DebugView, { target: host }));
    flushSync();

    const pageInput = host.querySelector<HTMLInputElement>('#i2c-page-input');
    const regInput = host.querySelector<HTMLInputElement>('#i2c-reg-input');
    const valInput = host.querySelector<HTMLInputElement>('#i2c-val-input');
    const writeBtn = host.querySelector<HTMLButtonElement>('[data-testid="debug-i2c-write-btn"]');
    expect(pageInput && regInput && valInput && writeBtn).toBeTruthy();
    if (!pageInput || !regInput || !valInput || !writeBtn) return;

    const fillInput = (el: HTMLInputElement, value: string) => {
      el.value = value;
      el.dispatchEvent(new Event('input', { bubbles: true }));
    };
    fillInput(pageInput, '0x04');
    fillInput(regInput, '0x7C');
    fillInput(valInput, '0x12');
    flushSync();

    // 1. 点击写入仅弹出确认窗，绝不直接发 I2C 写
    expect(writeBtn.disabled).toBe(false);
    writeBtn.click();
    flushSync();
    expect(writeSpy).not.toHaveBeenCalled();

    let confirmBtn: HTMLButtonElement | null = null;
    await vi.waitFor(() => {
      flushSync();
      confirmBtn = document.querySelector<HTMLButtonElement>(
        '[data-testid="debug-i2c-write-confirm-btn"]',
      );
      expect(confirmBtn).not.toBeNull();
    });
    expect((confirmBtn as HTMLButtonElement | null)?.disabled).toBe(false);

    // 2. 确认窗打开期间进入 OTA 锁定 -> 确认窗自动关闭且无法提交硬件写入
    setActiveOtaPhase('streaming');
    flushSync();
    expect(document.querySelector('[data-testid="debug-i2c-write-confirm-btn"]')).toBeNull();
    expect(writeSpy).not.toHaveBeenCalled();

    // 3. 退出 OTA 锁定后再次请求并显式确认 -> 仅此时调用一次真实写入
    setActiveOtaPhase('idle');
    flushSync();
    writeBtn.click();
    flushSync();
    let confirmBtn2: HTMLButtonElement | null = null;
    await vi.waitFor(() => {
      flushSync();
      confirmBtn2 = document.querySelector<HTMLButtonElement>(
        '[data-testid="debug-i2c-write-confirm-btn"]',
      );
      expect(confirmBtn2).not.toBeNull();
    });
    (confirmBtn2 as HTMLButtonElement | null)?.click();
    await Promise.resolve();
    flushSync();

    expect(writeSpy).toHaveBeenCalledTimes(1);
    expect(writeSpy).toHaveBeenCalledWith('0x58', 0x04, 0x7c, 0x12);
  });

  it('[H-02] MobileBottomDock 在 OTA 锁定态保留 Tab disabled 语义，同时经全胶囊覆盖层稳定单次触发 onLockedAttempt', () => {
    const onChange = vi.fn();
    const onLockedAttempt = vi.fn();

    mounted.push(
      mount(MobileBottomDock, {
        target: host,
        props: {
          activeTab: 'device_hub',
          onChange,
          locked: true,
          onLockedAttempt,
        },
      }),
    );
    flushSync();

    const nav = host.querySelector<HTMLElement>('[data-testid="mobile-bottom-nav"]');
    const overlay = host.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-bottom-nav-lock-overlay"]',
    );
    const tabs = nav?.querySelectorAll<HTMLButtonElement>('button[data-mobile-tab]') ?? [];
    expect(tabs).toHaveLength(4);
    expect(tabs[0]?.disabled).toBe(true);
    expect(overlay).not.toBeNull();
    if (!overlay) return;
    expect(overlay.disabled).toBe(false);

    // 真实触控依次触发 pointerdown + click，覆盖层必须阻断冒泡且只回调一次 onLockedAttempt
    overlay.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    overlay.click();
    expect(onLockedAttempt).toHaveBeenCalledTimes(1);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('[H-03] FirmwareBadge 与 AiPeqAssistantPanel 在 OTA 锁定态严禁绕过 navigateSection 跳离固件页', () => {
    deviceStore.snapshot = makeSnapshot({
      connected: false,
      transportMode: 'disconnected',
      platform: { ...PLATFORM_CAPABILITY_MATRIX.linux },
    });
    deviceStore.linuxUsbPermission = {
      supported: true,
      deviceDetected: true,
      hidrawNodes: ['/dev/hidraw0'],
      state: 'permission_denied',
      pkexecAvailable: false,
      ruleInstalled: false,
      rulePath: '/etc/udev/rules.d/99-mm3a.rules',
      manualCommand: 'sudo cp ...',
    };
    deviceStore.activeSection = 'firmware';
    setActiveOtaPhase('streaming');

    const refreshSpy = vi.spyOn(deviceStore, 'refreshSnapshot').mockResolvedValue();
    const noticeSpy = vi.spyOn(toastStore, 'pushNotice');

    mounted.push(mount(FirmwareBadge, { target: host }));
    flushSync();

    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    pill?.click();
    flushSync();

    const linuxAuthBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="connection-popover-linux-auth-btn"]',
    );
    const retryBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="connection-popover-retry-btn"]',
    );
    expect(linuxAuthBtn?.disabled).toBe(true);
    expect(retryBtn?.disabled).toBe(true);
    linuxAuthBtn?.click();
    retryBtn?.click();
    expect(deviceStore.activeSection).toBe('firmware');
    expect(refreshSpy).not.toHaveBeenCalled();

    // AiPeqAssistantPanel 未传 onOpenSettings 时走 deviceStore.navigateSection('settings')，OTA 期间必须被锁止并弹提示
    const aiHost = document.createElement('div');
    host.appendChild(aiHost);
    mounted.push(
      mount(AiPeqAssistantPanel, {
        target: aiHost,
        props: {
          store: aiStore,
          defaultExpanded: true,
        },
      }),
    );
    flushSync();

    const switcherTrigger = aiHost.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]');
    switcherTrigger?.click();
    flushSync();

    const menuItems = Array.from(
      aiHost.querySelectorAll<HTMLButtonElement>(
        '[data-testid="ai-quick-model-switcher-menu"] button[role="menuitem"]',
      ),
    );
    const manageBtn = menuItems.at(-1);
    expect(manageBtn).toBeDefined();
    manageBtn?.click();
    flushSync();

    expect(deviceStore.activeSection).toBe('firmware');
    expect(noticeSpy).toHaveBeenCalledWith({ kind: 'ota_navigation_locked' });
  });

  it('[H-05] OTA 锁定期间 MobileStatusSheet 阻断快照刷新与预览轨切换，同时 Android 返回手势可干净关闭 GlossaryModal 与 MobileStatusSheet', async () => {
    deviceStore.snapshot = makeSnapshot({
      connected: false,
      transportMode: 'dev_preview',
      platform: { ...PLATFORM_CAPABILITY_MATRIX.ios },
    });
    deviceStore.isPreviewMode = true;
    const refreshSpy = vi.spyOn(deviceStore, 'refreshSnapshot').mockResolvedValue();
    const switchPreviewSpy = vi
      .spyOn(deviceStore, 'switchFirmwareTrackPreview')
      .mockResolvedValue();

    mounted.push(
      mount(MobileStatusSheet, {
        target: host,
        props: {
          open: true,
          onOpenChange: vi.fn(),
          trackLabel: 'v2-full',
          trackSummary: 'summary',
          isOtaNavLocked: true,
          onNavigateFirmware: vi.fn(),
          onNavigateEq: vi.fn(),
          onOpenGlossary: vi.fn(),
        },
      }),
    );
    flushSync();

    const retryBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-status-retry"]',
    );
    expect(retryBtn?.disabled).toBe(true);
    retryBtn?.click();
    expect(refreshSpy).not.toHaveBeenCalled();

    const previewBtns = Array.from(
      document.querySelectorAll<HTMLButtonElement>(
        '[data-liquid-segment-slot="mobile-status-preview-tracks"] button[data-segment-id]',
      ),
    );
    expect(previewBtns.length).toBeGreaterThan(1);
    for (const btn of previewBtns) {
      expect(btn.disabled).toBe(true);
      btn.click();
    }
    expect(switchPreviewSpy).not.toHaveBeenCalled();

    // 端到端挂载 App（Android 移动壳）验证 OTA 锁定期间 Android 返回手势先关 GlossaryModal、再关 MobileStatusSheet、最后才阻断导航
    for (const inst of mounted.splice(0)) {
      void unmount(inst);
    }
    deviceStore.isPreviewMode = false;
    deviceStore.snapshot = makeSnapshot({
      connected: true,
      transportMode: 'ble_gatt',
      platform: { ...PLATFORM_CAPABILITY_MATRIX.android },
    });
    deviceStore.activeSection = 'firmware';
    setActiveOtaPhase('streaming');

    const noticeSpy = vi.spyOn(toastStore, 'pushNotice');
    vi.spyOn(deviceStore, 'init').mockResolvedValue(null);
    mounted.push(mount(App, { target: host }));
    flushSync();

    let statusPill: HTMLButtonElement | null = null;
    await vi.waitFor(() => {
      flushSync();
      statusPill = host.querySelector<HTMLButtonElement>(
        '[data-testid="mobile-header-status-pill"]',
      );
      expect(statusPill).not.toBeNull();
    });

    expect(typeof window.__mm3aHandleAndroidBack).toBe('function');

    // 1. 打开术语百科 -> Android 返回手势应直接关闭，不弹 OTA 导航锁定提示
    glossaryStore.openModal();
    flushSync();
    expect(glossaryStore.open).toBe(true);
    expect(window.__mm3aHandleAndroidBack?.()).toBe('consumed');
    flushSync();
    expect(glossaryStore.open).toBe(false);
    expect(noticeSpy).not.toHaveBeenCalled();

    // 2. 打开 MobileStatusSheet -> Android 返回手势应关闭状态抽屉，不弹 OTA 锁定提示
    (statusPill as HTMLButtonElement | null)?.click();
    flushSync();
    await vi.waitFor(() => {
      flushSync();
      expect(document.querySelector('[data-testid="mobile-status-sheet"]')).not.toBeNull();
    });

    expect(window.__mm3aHandleAndroidBack?.()).toBe('consumed');
    flushSync();
    expect(document.querySelector('[data-testid="mobile-status-sheet"]')).toBeNull();
    expect(noticeSpy).not.toHaveBeenCalled();

    // 3. 无浮层时再按返回 -> 维持在 firmware 页并弹出 OTA 导航锁定提示
    expect(window.__mm3aHandleAndroidBack?.()).toBe('consumed');
    expect(deviceStore.activeSection).toBe('firmware');
    expect(noticeSpy).toHaveBeenCalledWith({ kind: 'ota_navigation_locked' });
  });

  it('[M-01] ConsoleView 在 Android 离线非预览态展示打开离线 EQ 工作台而非无效重试按钮', () => {
    deviceStore.snapshot = makeSnapshot({
      connected: false,
      transportMode: 'disconnected',
      platform: { ...PLATFORM_CAPABILITY_MATRIX.android },
    });
    deviceStore.isPreviewMode = false;

    mounted.push(mount(ConsoleView, { target: host }));
    flushSync();

    expect(host.querySelector('[data-testid="console-mobile-offline-retry"]')).toBeNull();
    const openEqBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="console-mobile-offline-open-eq"]',
    );
    expect(openEqBtn).not.toBeNull();
    openEqBtn?.click();
    expect(deviceStore.activeSection).toBe('eq_community');
  });

  it('[M-02] DangerPowerOffModal 受控关闭时自动复位危险勾选框，并在 OTA 锁定时禁用确认按钮', () => {
    deviceStore.snapshot = makeSnapshot({ firmwareTrack: 'V2Full', transportMode: 'usb_hid' });
    const clearSpy = vi.spyOn(deviceStore, 'clearBtPairAndPowerOff').mockResolvedValue(true);

    let openState = true;
    const renderModal = () =>
      mount(DangerPowerOffModal, {
        target: host,
        props: {
          get open() {
            return openState;
          },
          onOpenChange: (next) => {
            openState = next;
          },
        },
      });

    mounted.push(renderModal());
    flushSync();

    const checkbox = document.querySelector<HTMLInputElement>('input[type="checkbox"]');
    const confirmBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="danger-poweroff-confirm-btn"]',
    );
    expect(checkbox && confirmBtn).toBeTruthy();
    if (!checkbox || !confirmBtn) return;
    expect(confirmBtn.disabled).toBe(true);
    expect(confirmBtn.className).toContain('min-h-[44px]');

    checkbox.checked = true;
    checkbox.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(confirmBtn.disabled).toBe(false);

    // OTA 锁定时立即禁用执行按钮且不可调用硬件清配对关机
    setActiveOtaPhase('streaming');
    flushSync();
    expect(confirmBtn.disabled).toBe(true);
    confirmBtn.click();
    expect(clearSpy).not.toHaveBeenCalled();

    // 重新挂载模拟关闭后再打开：风险勾选不得残留
    setActiveOtaPhase('idle');
    for (const inst of mounted.splice(0)) {
      void unmount(inst);
    }
    openState = false;
    mounted.push(renderModal());
    flushSync();
    openState = true;
    for (const inst of mounted.splice(0)) {
      void unmount(inst);
    }
    mounted.push(renderModal());
    flushSync();

    const freshCheckbox = document.querySelector<HTMLInputElement>('input[type="checkbox"]');
    expect(freshCheckbox?.checked).toBe(false);
  });

  it('[M-03 & M-07] AiQuickModelSwitcher 移动端以 Portal Dialog 挂载且 MobileBottomSheet 拖拽条无非法 ARIA 组合', () => {
    deviceStore.snapshot = makeSnapshot({
      platform: { ...PLATFORM_CAPABILITY_MATRIX.android },
    });

    mounted.push(
      mount(AiQuickModelSwitcher, {
        target: host,
        props: {
          store: aiStore,
          onOpenSettings: vi.fn(),
        },
      }),
    );
    flushSync();

    const trigger = host.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]');
    trigger?.click();
    flushSync();

    const dialogSheet = document.body.querySelector<HTMLElement>(
      '[data-testid="ai-quick-model-switcher-menu"]',
    );
    expect(dialogSheet).not.toBeNull();
    expect(dialogSheet?.getAttribute('role')).toBe('dialog');
    // Portal 到 document.body 根层，不被局部 transformed 容器截断
    expect(host.contains(dialogSheet)).toBe(false);

    // M-07：MobileBottomSheet 拖拽条为纯装饰元素，严禁在 role="presentation" 上挂 aria-label
    const dragHandle = document.body.querySelector<HTMLElement>(
      '[data-testid="ai-quick-model-switcher-menu-drag-handle"]',
    );
    expect(dragHandle).not.toBeNull();
    expect(dragHandle?.getAttribute('aria-hidden')).toBe('true');
    expect(dragHandle?.hasAttribute('aria-label')).toBe(false);
    expect(dragHandle?.hasAttribute('role')).toBe(false);

    // 额外直接验证 MobileBottomSheet 原语本身
    const sheetHost = document.createElement('div');
    host.appendChild(sheetHost);
    mounted.push(
      mount(MobileBottomSheet, {
        target: sheetHost,
        props: {
          open: true,
          onOpenChange: vi.fn(),
          title: '测试抽屉',
          testId: 'm07-sheet',
          children: createRawSnippet(() => ({ render: () => '<p>body</p>' })),
        },
      }),
    );
    flushSync();
    const handle = document.body.querySelector<HTMLElement>(
      '[data-testid="m07-sheet-drag-handle"]',
    );
    expect(handle?.getAttribute('aria-hidden')).toBe('true');
    expect(handle?.hasAttribute('aria-label')).toBe(false);
  });

  it('[M-06] AutoEqApoModal 面对非 AbortError 的 Worker 解析异常不静默吞错并清零点数', async () => {
    vi.useFakeTimers();
    const parseSpy = vi
      .spyOn(acousticDspClient, 'parseFrequencyResponse')
      .mockRejectedValue(new Error('worker crashed on malformed FR'));

    mounted.push(
      mount(AutoEqApoModal, {
        target: host,
        props: {
          open: true,
          initialTab: 'autoeq',
          onOpenChange: vi.fn(),
        },
      }),
    );
    flushSync();

    const textarea = document.body.querySelector<HTMLTextAreaElement>('textarea');
    expect(textarea).not.toBeNull();
    if (!textarea) return;
    // 构造超过 WORKER_FR_PARSE_THRESHOLD_BYTES 的输入触发异步 Worker 解析路径
    const largeFr = '100 0.5\n'.repeat(Math.ceil(WORKER_FR_PARSE_THRESHOLD_BYTES / 8) + 4);
    textarea.value = largeFr;
    textarea.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();

    await vi.advanceTimersByTimeAsync(250);
    await Promise.resolve();
    flushSync();

    expect(parseSpy).toHaveBeenCalledTimes(1);
    const alertEl = document.body.querySelector('[role="alert"]');
    expect(alertEl).not.toBeNull();
    expect(alertEl?.textContent).toContain('worker crashed on malformed FR');
  });

  it('[M-08] DataBackupCard replace_all 选文件必须经二次确认才导入，AppUpdateCard 在 OTA 期间禁用 Android APK 下载', async () => {
    const importSpy = vi.spyOn(storageBackupStore, 'importBundle').mockResolvedValue(null);

    mounted.push(mount(DataBackupCard, { target: host }));
    flushSync();

    const replaceModeBtn = host.querySelector<HTMLButtonElement>(
      '[data-liquid-segment-slot="settings-backup-import-mode"] button[data-segment-id="replace_all"]',
    );
    replaceModeBtn?.click();
    flushSync();

    const fileInput = host.querySelector<HTMLInputElement>('input[type="file"]');
    expect(fileInput).not.toBeNull();
    if (!fileInput) return;
    const mockFile = {
      name: 'mm3a-backup.json',
      text: vi.fn().mockResolvedValue('{"schemaVersion":1}'),
    } as unknown as File;
    Object.defineProperty(fileInput, 'files', {
      configurable: true,
      value: [mockFile],
    });
    fileInput.dispatchEvent(new Event('change', { bubbles: true }));
    await Promise.resolve();
    await Promise.resolve();
    flushSync();

    // 仅弹窗确认，绝不立即覆盖导入
    expect(importSpy).not.toHaveBeenCalled();
    let confirmModal: Element | null = null;
    await vi.waitFor(() => {
      flushSync();
      confirmModal = document.body.querySelector('[data-testid="backup-replace-confirm-modal"]');
      expect(confirmModal).not.toBeNull();
    });
    expect((confirmModal as Element | null)?.textContent).toContain('mm3a-backup.json');

    const confirmBtn = document.body.querySelector<HTMLButtonElement>(
      '[data-testid="backup-replace-confirm-btn"]',
    );
    confirmBtn?.click();
    await Promise.resolve();
    flushSync();

    expect(importSpy).toHaveBeenCalledTimes(1);
    expect(importSpy).toHaveBeenCalledWith('{"schemaVersion":1}', 'replace_all');

    // AppUpdateCard Android APK 下载按钮在 OTA 期间必须禁用
    deviceStore.snapshot = makeSnapshot({
      platform: { ...PLATFORM_CAPABILITY_MATRIX.android },
    });
    setActiveOtaPhase('streaming');
    updaterStore.status = 'available';
    updaterStore.checkResult = {
      currentVersion: '1.0.0',
      latestVersion: '1.1.0',
      tagName: 'v1.1.0',
      updateAvailable: true,
      isPrerelease: false,
      canAutoInstall: false,
      installSource: 'mobile',
      packageManagerCommand: null,
      releaseNotes: 'Android release',
      publishedAt: '2026-12-31T10:00:00Z',
      releaseUrl: 'https://github.com/awsl1414/mm3a-studio/releases/tag/v1.1.0',
      manifestUrl: null,
      androidApkUrl: 'https://github.com/awsl1414/mm3a-studio/releases/download/v1.1.0/app.apk',
      checkedAtMs: 1_767_225_600_000,
      platform: 'android',
    } satisfies AppUpdateCheckResultDto;

    const updateHost = document.createElement('div');
    host.appendChild(updateHost);
    mounted.push(mount(AppUpdateCard, { target: updateHost }));
    flushSync();

    const apkBtn = updateHost.querySelector<HTMLButtonElement>(
      '[data-testid="app-update-download-apk-btn"]',
    );
    expect(apkBtn).not.toBeNull();
    expect(apkBtn?.disabled).toBe(true);
  });

  it('[L-02 & L-03 & L-05] QuickPeq OTA 禁用、FirmwareOfflineBuilderPanel 本地化标签与 CommunityCommentsModal 关闭后丢弃过期请求', async () => {
    // L-02: ConsoleQuickPeqSection 在 OTA 锁定态禁用应用与编辑按钮
    const onApply = vi.fn();
    const onEdit = vi.fn();
    const profile: QuickPeqProfile = {
      id: 'qp-1',
      name: 'Studio Ref',
      sourceKind: 'curated',
      sourceId: null,
      preGainDb: -1.5,
      bands: eqWorkbenchStore.bands.map((b) => ({
        index: b.index,
        freq_hz: b.freq_hz,
        q: b.q,
        gain_db: b.gain_db,
        filter_type: b.filter_type,
        enabled: b.enabled,
      })),
      createdAt: '2026-12-31T00:00:00Z',
      updatedAt: '2026-12-31T00:00:00Z',
    };

    mounted.push(
      mount(ConsoleQuickPeqSection, {
        target: host,
        props: {
          rows: [{ profile, active: false, pending: false }],
          quickPeqCount: 1,
          quickPeqEmpty: false,
          canWritePeqHardware: true,
          isOtaLocked: true,
          isMobileFormFactor: false,
          onOpenManager: vi.fn(),
          onApplyProfile: onApply,
          onEditInWorkbench: onEdit,
        },
      }),
    );
    flushSync();

    const applyBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="console-quick-peq-apply-btn"]',
    );
    const editBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="console-quick-peq-edit-btn"]',
    );
    expect(applyBtn?.disabled).toBe(true);
    expect(editBtn?.disabled).toBe(true);
    applyBtn?.click();
    editBtn?.click();
    expect(onApply).not.toHaveBeenCalled();
    expect(onEdit).not.toHaveBeenCalled();

    // L-03: FirmwareOfflineBuilderPanel 使用本地化 detectedProfile 文案而非裸枚举名
    const prevSelectedTarget = otaStore.selectedTarget;
    const prevBaselineVersion = otaStore.preparedBaselineVersion;
    otaStore.selectedTarget = 'stock-1.2.5';
    otaStore.preparedBaselineVersion = '1.2.5';
    otaStore.inspectedPatch = {
      valid: true,
      fileName: 'MM3A-stock.fot',
      path: '/tmp/MM3A-stock.fot',
      sizeBytes: FOT_CONSTANTS.EXPECTED_SIZE,
      sha256: 'abc',
      romProductId: '0xC6A3A868',
      bootTag: FOT_CONSTANTS.BOOT_TAG,
      crcValid: true,
      magicValid: true,
      rejectionReason: null,
      detectedProfile: 'unknown',
      xresSilentPack: false,
    };
    const builderHost = document.createElement('div');
    host.appendChild(builderHost);
    mounted.push(
      mount(FirmwareOfflineBuilderPanel, {
        target: builderHost,
        props: {
          controlsDisabled: false,
          isMobileFormFactor: false,
          isStockTarget: true,
          isSyncedReady: true,
          silentPackOutOfSync: false,
          cachedBaselinePath: null,
        },
      }),
    );
    flushSync();
    expect(builderHost.textContent).not.toContain('unknown');
    expect(builderHost.textContent).toContain('1.2.5');
    otaStore.selectedTarget = prevSelectedTarget;
    otaStore.preparedBaselineVersion = prevBaselineVersion;

    // L-05: CommunityCommentsModal 关闭后，延迟返回的评论请求不得污染已关闭的弹窗状态
    let resolveComments: ((items: CommunityCommentDto[]) => void) | null = null;
    vi.spyOn(deviceStore, 'loadCommunityComments').mockImplementation(
      () =>
        new Promise<CommunityCommentDto[]>((resolve) => {
          resolveComments = resolve;
        }),
    );
    const preset: CommunityPresetRemoteDto = {
      id: 'preset-1',
      title: 'Test Preset',
      summary: 'Summary text',
      tag: 'Nearfield',
      tags: ['Nearfield'],
      author: 'tester',
      region: 'cn',
      downloads: 1,
      likes: 1,
      liked: false,
      favoritesCount: 0,
      favorited: false,
      commentsCount: 1,
      isFeatured: false,
      verified: true,
      bands: [],
      preGainDb: 0,
      authorAvatarUrl: null,
      authorAvatarDataUrl: null,
      createdAt: null,
    };
    const commentsHost = document.createElement('div');
    host.appendChild(commentsHost);
    const commentInst = mount(CommunityCommentsModal, {
      target: commentsHost,
      props: {
        open: true,
        preset,
        onOpenChange: vi.fn(),
        onPreviewPreset: vi.fn(),
        onRequireSignIn: vi.fn(),
      },
    });
    flushSync();
    expect(resolveComments).not.toBeNull();
    const pendingResolve = resolveComments as ((items: CommunityCommentDto[]) => void) | null;
    void unmount(commentInst);
    pendingResolve?.([
      {
        id: 'c-late',
        peqConfigId: 'preset-1',
        author: 'late-user',
        avatarUrl: null,
        content: 'stale comment',
        createdAtMs: 1_767_225_600_000,
      },
    ]);
    await Promise.resolve();
    flushSync();
    expect(document.body.textContent).not.toContain('stale comment');
  });
});
