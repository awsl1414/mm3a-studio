import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import App from '../../App.svelte';
import { createDisconnectedSnapshot, FOT_CONSTANTS } from '../../lib/constants';
import type { TracingStudioTransport } from '../../lib/dev/tracing-transport';
import { MockStudioTransport } from '../../lib/mock-transport';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import {
  aiStore,
  deviceStore,
  eqWorkbenchStore,
  i18nStore,
  otaStore,
  themeStore,
  toastStore,
  unmountStudioStores,
} from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import MascotPetApp from '../../MascotPetApp.svelte';
import TrayApp from '../../TrayApp.svelte';
import AiPeqAssistantPanel from '../eq/AiPeqAssistantPanel.svelte';

const HARDWARE_WRITE_METHODS = new Set([
  'setInputSource',
  'setMasterVolume',
  'stepMasterVolume',
  'setMute',
  'toggleMute',
  'setSwitchWithPersistence',
  'setLrReverse',
  'setAutoSleep',
  'setEqPreset',
  'setPeqBand',
  'applyPeqBands',
  'setPreGainDb',
  'setLedState',
  'setLrBalance',
  'setMonoDownmix',
  'setBtGameMode',
  'setPromptToneMuted',
  'setBootDefaultInput',
  'setUsbKeepalive',
  'setLdacEnabled',
  'btEnterPairing',
  'btClearPdl',
  'clearBtPairAndPowerOff',
  'setMultipointLabs',
  'setFirmwareTrackPreview',
  'writeAcmI2cRegister',
]);

class InMemoryBroadcastChannel {
  static channels = new Map<string, Set<InMemoryBroadcastChannel>>();
  readonly name: string;
  private listeners = new Set<(event: MessageEvent) => void>();
  onmessage: ((event: MessageEvent) => void) | null = null;

  constructor(name: string) {
    this.name = name;
    let peers = InMemoryBroadcastChannel.channels.get(name);
    if (!peers) {
      peers = new Set();
      InMemoryBroadcastChannel.channels.set(name, peers);
    }
    peers.add(this);
  }

  addEventListener(type: string, listener: (event: MessageEvent) => void): void {
    if (type === 'message') this.listeners.add(listener);
  }

  removeEventListener(type: string, listener: (event: MessageEvent) => void): void {
    if (type === 'message') this.listeners.delete(listener);
  }

  postMessage(data: unknown): void {
    const peers = InMemoryBroadcastChannel.channels.get(this.name);
    if (!peers) return;
    for (const peer of peers) {
      if (peer === this) continue;
      const evt = new MessageEvent('message', { data: structuredClone(data) });
      peer.onmessage?.(evt);
      for (const listener of peer.listeners) {
        listener(evt);
      }
    }
  }

  close(): void {
    InMemoryBroadcastChannel.channels.get(this.name)?.delete(this);
    this.listeners.clear();
  }
}

async function waitForCondition(
  predicate: () => boolean,
  timeoutMs = 3_000,
  stepMs = 15,
): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    flushSync();
    if (predicate()) return;
    await new Promise((r) => setTimeout(r, stepMs));
  }
  flushSync();
  if (!predicate()) {
    throw new Error('Timed out waiting for mounted UI state convergence');
  }
}

function getLiveTransports(): {
  tracing: TracingStudioTransport;
  mock: MockStudioTransport;
} {
  const tracing = deviceStore.getTransport() as TracingStudioTransport | null;
  if (!tracing || typeof tracing.getInnerTransport !== 'function') {
    throw new Error('Expected live TracingStudioTransport attached to deviceStore');
  }
  return {
    tracing,
    mock: tracing.getInnerTransport() as MockStudioTransport,
  };
}

describe('P0 真实根壳层（App / TrayApp / MascotPetApp）跨功能业务交杂黑盒集成测试', () => {
  let host: HTMLDivElement;
  let mounted: Array<ReturnType<typeof mount>> = [];
  let origBroadcastChannel: typeof globalThis.BroadcastChannel;

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    mounted = [];
    origBroadcastChannel = globalThis.BroadcastChannel;
    InMemoryBroadcastChannel.channels.clear();
    globalThis.BroadcastChannel =
      InMemoryBroadcastChannel as unknown as typeof globalThis.BroadcastChannel;
    i18nStore.setLocale('zh-CN');
    glossaryStore.close();
    toastStore.clear();
    deviceStore.activeSection = 'console';
  });

  afterEach(async () => {
    for (const inst of mounted) {
      await unmount(inst);
    }
    mounted = [];
    unmountStudioStores();
    deviceStore.snapshot = createDisconnectedSnapshot();
    glossaryStore.close();
    toastStore.clear();
    host.remove();
    globalThis.BroadcastChannel = origBroadcastChannel;
    InMemoryBroadcastChannel.channels.clear();
    vi.restoreAllMocks();
  });

  it('挂载桌面 App.svelte：OTA 激活锁定期间阻断侧栏/FirmwareBadge/AI CTA/快捷键写硬件，且允许只读 Glossary 开关', async () => {
    mounted.push(mount(App, { target: host }));
    await waitForCondition(() => deviceStore.hydrated && deviceStore.getTransport() !== null);

    const { tracing, mock } = getLiveTransports();

    // 导航至固件页并进入 OTA streaming 激活态
    deviceStore.navigateSection('firmware');
    await waitForCondition(() => Boolean(host.querySelector('[data-view-section="firmware"]')));
    mock.setMockOtaPhase('streaming');
    await waitForCondition(() => deviceStore.isOtaLocked && otaStore.isOtaActive);

    tracing.clearTrace();

    // 1. 侧栏裸轨全部禁用并保持 lg-seg-bare，点击各页签不得切离固件页
    for (const slot of ['main-nav-listen', 'main-nav-system']) {
      const track = host.querySelector<HTMLElement>(`[data-liquid-segment-slot="${slot}"]`);
      expect(track).not.toBeNull();
      expect(track?.classList.contains('lg-seg-bare')).toBe(true);
      expect(track?.classList.contains('lg-seg-disabled')).toBe(true);
      const btns = Array.from(track?.querySelectorAll<HTMLButtonElement>('button') ?? []);
      expect(btns.length).toBeGreaterThan(0);
      for (const btn of btns) {
        expect(btn.disabled).toBe(true);
        btn.click();
      }
    }
    flushSync();
    expect(deviceStore.activeSection).toBe('firmware');

    // 2. 点击 FirmwareBadge 打开状态浮层：刷新按钮与预览轨切换器在 OTA 锁期间严格禁用
    const pill = host.querySelector<HTMLButtonElement>('[data-testid="topbar-firmware-pill"]');
    expect(pill).not.toBeNull();
    pill?.click();
    await waitForCondition(() =>
      Boolean(document.querySelector('[data-testid="connection-detail-popover"]')),
    );
    const retryBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="connection-popover-retry-btn"]',
    );
    expect(retryBtn?.disabled).toBe(true);
    retryBtn?.click();

    const previewTrackBtns = Array.from(
      host.querySelectorAll<HTMLButtonElement>(
        '[data-liquid-segment-slot="firmware-preview-tracks"] button',
      ),
    );
    expect(previewTrackBtns.length).toBeGreaterThan(0);
    for (const btn of previewTrackBtns) {
      expect(btn.disabled).toBe(true);
      btn.click();
    }
    flushSync();
    expect(deviceStore.snapshot.firmwareTrack).toBe('V2Full');

    // 3. 挂载 AiPeqAssistantPanel 并打开模型切换器点击管理设置 CTA：在 OTA 锁定态不得切离固件页
    aiStore.status = { ...aiStore.status, enablePeqAssistant: false };
    const aiHost = document.createElement('div');
    host.appendChild(aiHost);
    mounted.push(mount(AiPeqAssistantPanel, { target: aiHost, props: { defaultExpanded: true } }));
    flushSync();
    const switcherBtn = aiHost.querySelector<HTMLButtonElement>('button[aria-haspopup="menu"]');
    expect(switcherBtn).not.toBeNull();
    switcherBtn?.click();
    flushSync();
    const menuButtons = Array.from(aiHost.querySelectorAll<HTMLButtonElement>('[role="menuitem"]'));
    const aiSettingsCta = menuButtons.at(-1);
    expect(aiSettingsCta).toBeDefined();
    aiSettingsCta?.click();
    flushSync();
    expect(deviceStore.activeSection).toBe('firmware');

    // 4. 触发全局快捷键（音量/静音）不得穿透发射任何硬件写命令
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'ArrowUp', ctrlKey: true, altKey: true, bubbles: true }),
    );
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'm', ctrlKey: true, altKey: true, bubbles: true }),
    );
    flushSync();

    // 5. 只读术语百科已移至桌面左侧栏底部工具区：验证位于 <aside> 内、不在 <header> 内，
    //    且在 OTA 锁定态仍可打开并经关闭回收，不解除 OTA 锁
    expect(host.querySelector('header [data-testid="header-glossary-shortcut"]')).toBeNull();
    expect(host.querySelector('header [data-testid="sidebar-glossary-shortcut"]')).toBeNull();
    const glossaryBtn = host.querySelector<HTMLButtonElement>(
      'aside [data-testid="sidebar-glossary-shortcut"]',
    );
    expect(glossaryBtn).not.toBeNull();
    expect(glossaryBtn?.disabled).toBe(false);
    glossaryBtn?.click();
    flushSync();
    expect(glossaryStore.open).toBe(true);
    glossaryStore.close();
    flushSync();
    expect(glossaryStore.open).toBe(false);
    expect(deviceStore.activeSection).toBe('firmware');

    // 校验 TracingStudioTransport 全程零硬件写操作泄露
    const leakedWrites = tracing
      .getTrace()
      .filter((entry) => entry.kind === 'ipc' && HARDWARE_WRITE_METHODS.has(entry.method));
    expect(leakedWrites).toEqual([]);
  });

  it('挂载移动端 App.svelte（Android）：OTA 锁定态下按顺序收起 Glossary -> MobileStatusSheet，随后阻断切页并保持固件页', async () => {
    mounted.push(mount(App, { target: host }));
    await waitForCondition(() => deviceStore.hydrated && deviceStore.getTransport() !== null);

    const { mock } = getLiveTransports();
    // 切换为 Android 移动形态并等待 MobileShell 与 MobileStatusSheet 动态加载
    mock.state.platform = { ...PLATFORM_CAPABILITY_MATRIX.android };
    mock.state.revision += 1;
    mock.emitExternalSnapshot(mock.state);
    await waitForCondition(() => Boolean(host.querySelector('[data-testid="mobile-shell"]')));

    deviceStore.navigateSection('firmware');
    mock.setMockOtaPhase('streaming');
    await waitForCondition(
      () =>
        deviceStore.isOtaLocked &&
        host.querySelector('[data-testid="mobile-shell"]')?.getAttribute('data-dock-locked') ===
          '1',
    );

    // 打开 MobileStatusSheet，再叠加打开 GlossaryModal
    const statusPill = host.querySelector<HTMLButtonElement>(
      '[data-testid="mobile-header-status-pill"]',
    );
    expect(statusPill).not.toBeNull();
    statusPill?.click();
    await waitForCondition(() => Boolean(document.querySelector('[role="dialog"]')));

    glossaryStore.openModal();
    flushSync();
    expect(glossaryStore.open).toBe(true);

    // Android 返回键第 1 次：先收起顶层只读 GlossaryModal
    expect(window.__mm3aHandleAndroidBack?.()).toBe('consumed');
    flushSync();
    expect(glossaryStore.open).toBe(false);
    expect(deviceStore.activeSection).toBe('firmware');

    // Android 返回键第 2 次：再收起下层 MobileStatusSheet
    expect(window.__mm3aHandleAndroidBack?.()).toBe('consumed');
    flushSync();
    expect(deviceStore.activeSection).toBe('firmware');

    // Android 返回键第 3 次：命中 OTA 锁，被消费并拒绝切回 light_sleep / console / root
    expect(window.__mm3aHandleAndroidBack?.()).toBe('consumed');
    flushSync();
    expect(deviceStore.activeSection).toBe('firmware');
    expect(
      toastStore.items.some(
        (t) => t.content.kind === 'notice' && t.content.notice.kind === 'ota_navigation_locked',
      ),
    ).toBe(true);
    expect(host.textContent).toContain(i18nStore.m.common.notices.otaNavigationLocked);
  });

  it('挂载桌面 App.svelte：固件轨道能力降级与恢复交杂（V2Full -> Stock125 -> V2Lite -> V2Full）零陈旧频段与零异常', async () => {
    mounted.push(mount(App, { target: host }));
    await waitForCondition(() => deviceStore.hydrated && deviceStore.getTransport() !== null);

    const { mock } = getLiveTransports();

    // 1. V2Full：控制台展示 0..100 主音量滑块，EQ 页切至 18 段后展示双排分排切换器
    const v2Slider = host.querySelector<HTMLInputElement>('input[type="range"]');
    expect(v2Slider?.max).toBe('100');

    deviceStore.navigateSection('eq_community');
    await waitForCondition(() => Boolean(host.querySelector('[data-testid="eq-workbench"]')));
    eqWorkbenchStore.applyBandCountPreset(18);
    await waitForCondition(() =>
      Boolean(host.querySelector('[data-liquid-segment-slot="eq-channel-bank-switcher"]')),
    );
    expect(eqWorkbenchStore.bands.length).toBe(18);

    // 2. 降级至 Stock125（8 段 PEQ + 0..16 音量保护）：滑块与 18 段硬件能力必须即时收敛，无陈旧能力残留
    await mock.setFirmwareTrackPreview('Stock125');
    await waitForCondition(() => deviceStore.snapshot.firmwareTrack === 'Stock125');
    expect(deviceStore.snapshot.capabilities.max_peq_bands).toBe(8);
    expect(deviceStore.snapshot.masterVolumeMax).toBe(16);

    deviceStore.navigateSection('console');
    flushSync();
    expect(deviceStore.showStockFlashGuard).toBe(true);
    expect(host.querySelector('[data-testid="console-master-volume-slider"]')).toBeNull();

    // 3. 切换至 V2Lite（8 段零磨损 + USB UAC 音量）：正确呈现 UAC 提示而非崩溃
    await mock.setFirmwareTrackPreview('V2Lite');
    await waitForCondition(() => deviceStore.snapshot.firmwareTrack === 'V2Lite');
    expect(deviceStore.isV2LiteUacVolumeOnly).toBe(true);

    // 4. 切回 V2Full：18 段 PEQ 与 0..100 音量滑块干净恢复
    await mock.setFirmwareTrackPreview('V2Full');
    await waitForCondition(() => deviceStore.snapshot.firmwareTrack === 'V2Full');
    expect(deviceStore.snapshot.capabilities.max_peq_bands).toBe(18);
    const restoredSlider = host.querySelector<HTMLInputElement>('input[type="range"]');
    expect(restoredSlider?.max).toBe('100');
  });

  it('挂载 TrayApp.svelte：音量/静音/绝对相对模式实时交互、跨窗口 BroadcastChannel 同步且严格遵守 OTA 锁', async () => {
    mounted.push(mount(TrayApp, { target: host }));
    await waitForCondition(() => deviceStore.hydrated && deviceStore.getTransport() !== null);

    const { tracing, mock } = getLiveTransports();
    // 1. 正常在线态：静音按钮与绝对/相对模式切换真实驱动状态与 DOM
    const muteBtn = host.querySelector<HTMLButtonElement>('[data-testid="tray-mute-btn"]');
    expect(muteBtn).not.toBeNull();
    muteBtn?.click();
    await waitForCondition(() => deviceStore.snapshot.muted === true);
    expect(host.textContent).toContain(i18nStore.m.common.tray.mutedLabel);

    // 2. 3 窗 BroadcastChannel 真实跨窗同步（main <-> tray <-> mascot）无环回广播风暴
    const mainBusMock = new MockStudioTransport('V2Full', {
      enableBroadcastChannel: true,
      channelName: 'mm3a-3win-sync-test',
    });
    const trayBusMock = new MockStudioTransport('V2Full', {
      enableBroadcastChannel: true,
      channelName: 'mm3a-3win-sync-test',
    });
    const mascotBusMock = new MockStudioTransport('V2Full', {
      enableBroadcastChannel: true,
      channelName: 'mm3a-3win-sync-test',
    });
    const trayReceived: number[] = [];
    const mascotReceived: number[] = [];
    const mascotOtaPhases: string[] = [];
    const unsubTray = await trayBusMock.subscribeSnapshot((s) => {
      trayReceived.push(s.masterVolume);
      mock.state = structuredClone(s);
      mock.emitExternalSnapshot(mock.state);
    });
    const unsubMascot = await mascotBusMock.subscribeSnapshot((s) => {
      mascotReceived.push(s.masterVolume);
      mascotOtaPhases.push(s.ota.phase);
    });
    // 主窗调整音量至 64 并解除静音 -> 经 BroadcastChannel 同步驱动已挂载的 TrayApp 与 Mascot 总线
    mainBusMock.state.revision = mock.state.revision + 1;
    await mainBusMock.setMute(false);
    await mainBusMock.setMasterVolume(64);
    await waitForCondition(() => deviceStore.snapshot.masterVolume === 64);
    expect(trayReceived).toContain(64);
    expect(mascotReceived).toContain(64);
    expect(host.querySelector('[data-testid="tray-volume-readout"]')?.textContent).toContain(
      '64/100',
    );
    // 切换绝对/相对音量模式
    const modeToggle = host.querySelector<HTMLButtonElement>(
      '[data-testid="tray-volume-mode-toggle"]',
    );
    modeToggle?.click();
    flushSync();
    expect(host.querySelector('[data-testid="tray-relative-volume-bar"]')).not.toBeNull();
    modeToggle?.click();
    flushSync();

    // 3. 主窗进入 OTA 锁定态 -> 经 BroadcastChannel 同步至 TrayApp 与 Mascot：展示锁定横幅、禁用全部写控、零误弹“需 v2-lite”
    mainBusMock.setMockOtaPhase('streaming');
    await waitForCondition(() => deviceStore.isOtaLocked);
    expect(mascotOtaPhases).toContain('streaming');
    unsubTray();
    unsubMascot();
    mainBusMock.dispose();
    trayBusMock.dispose();
    mascotBusMock.dispose();
    tracing.clearTrace();

    expect(host.querySelector('[data-testid="tray-ota-locked-banner"]')).not.toBeNull();
    expect(host.textContent).not.toContain(i18nStore.m.common.requiresTrack.v2Lite);
    expect(host.querySelector<HTMLButtonElement>('[data-testid="tray-mute-btn"]')?.disabled).toBe(
      true,
    );
    expect(
      host.querySelector<HTMLButtonElement>('[data-testid="tray-volume-mode-toggle"]')?.disabled,
    ).toBe(true);

    // 点击输入矩阵、快捷开关、EQ 预设与发送全局快捷键
    for (const btn of Array.from(
      host.querySelectorAll<HTMLButtonElement>(
        '[data-liquid-segment-slot="tray-input-matrix"] button, [data-liquid-segment-slot="tray-eq-presets"] button, [data-liquid-segment-slot="tray-quick-toggles"] button',
      ),
    )) {
      expect(btn.disabled).toBe(true);
      btn.click();
    }
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'ArrowUp', ctrlKey: true, altKey: true, bubbles: true }),
    );
    flushSync();

    const leakedWrites = tracing
      .getTrace()
      .filter((entry) => entry.kind === 'ipc' && HARDWARE_WRITE_METHODS.has(entry.method));
    expect(leakedWrites).toEqual([]);
  });

  it('挂载 MascotPetApp.svelte：响应静音、0..16 与 0..100 音量读数阈值、主题切换与 OTA 菜单守护', async () => {
    mounted.push(mount(MascotPetApp, { target: host }));
    await waitForCondition(() => deviceStore.hydrated && deviceStore.getTransport() !== null);

    const { tracing, mock } = getLiveTransports();
    const stage = host.querySelector<HTMLElement>('[data-testid="desktop-mascot-stage"]');
    const charBtn = host.querySelector<HTMLButtonElement>('[data-mascot-hit="character"]');
    expect(stage).not.toBeNull();
    expect(charBtn).not.toBeNull();

    // 1. 音量阈值 0..100 -> 0..16 -> 静音：气泡与读数芯片正确更新
    mock.state.revision += 1;
    mock.state.masterVolume = 85;
    mock.state.masterVolumeMax = 100;
    mock.state.muted = false;
    mock.emitExternalSnapshot(mock.state);
    await waitForCondition(() =>
      Boolean(host.querySelector('[data-mascot-hit="bubble"]')?.textContent?.includes('85/100')),
    );

    mock.state.revision += 1;
    mock.state.masterVolume = 14;
    mock.state.masterVolumeMax = 16;
    mock.state.muted = false;
    mock.emitExternalSnapshot(mock.state);
    await waitForCondition(() =>
      Boolean(host.querySelector('[data-mascot-hit="bubble"]')?.textContent?.includes('14/16')),
    );

    mock.state.revision += 1;
    mock.state.muted = true;
    mock.emitExternalSnapshot(mock.state);
    await waitForCondition(() =>
      Boolean(
        host
          .querySelector('[data-mascot-hit="bubble"]')
          ?.textContent?.includes(i18nStore.m.easterEggs.mascot.expressions.muted.chip),
      ),
    );

    // 2. 主题切换无报错
    themeStore.setTheme('starlight-monitor');
    flushSync();
    expect(themeStore.theme).toBe('starlight-monitor');
    themeStore.setTheme('sakura-sky');
    flushSync();

    // 3. OTA 锁定态右键菜单：所有硬件/漫步/趣味互动项全部禁用，仅摸头与回巢保持可用，零写 IPC
    mock.setMockOtaPhase('streaming');
    await waitForCondition(
      () => deviceStore.isOtaLocked && otaStore.otaProgress.phase === 'streaming',
    );
    expect(otaStore.otaProgress.totalBlocks).toBe(FOT_CONSTANTS.BLOCKS);
    tracing.clearTrace();

    charBtn?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
    flushSync();
    const menu = host.querySelector<HTMLElement>('[data-mascot-hit="menu"]');
    expect(menu).not.toBeNull();
    const menuItems = Array.from(
      menu?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [],
    );
    expect(menuItems.length).toBeGreaterThanOrEqual(7);

    // 摸头（pat head）与回巢（recall home）安全保留，其余 6 项均禁用
    const enabledLabels = menuItems
      .filter((btn) => !btn.disabled)
      .map((btn) => btn.textContent?.trim() ?? '');
    const disabledItems = menuItems.filter((btn) => btn.disabled);
    expect(disabledItems.length).toBe(6);
    expect(
      enabledLabels.some((label) =>
        label.includes(i18nStore.m.easterEggs.mascot.desktopPet.menuPatHead),
      ),
    ).toBe(true);
    expect(
      enabledLabels.some((label) =>
        label.includes(i18nStore.m.easterEggs.mascot.desktopPet.menuRecallHome),
      ),
    ).toBe(true);

    for (const btn of disabledItems) {
      btn.click();
    }
    flushSync();
    const leakedWrites = tracing
      .getTrace()
      .filter((entry) => entry.kind === 'ipc' && HARDWARE_WRITE_METHODS.has(entry.method));
    expect(leakedWrites).toEqual([]);
  });
});
