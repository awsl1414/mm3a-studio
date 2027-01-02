import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { capabilitiesForTrack } from '../../lib/constants';
import { PLATFORM_CAPABILITY_MATRIX } from '../../lib/platform-registry';
import { deviceStore, i18nStore, toastStore } from '../../lib/stores';
import { glossaryStore } from '../../lib/stores/glossary.svelte';
import type { StudioSnapshotDto, WorkspacePeqBand } from '../../lib/types';
import ConsoleView from '../ConsoleView.svelte';
import MobileBandInspector from '../eq/MobileBandInspector.svelte';
import MobilePeqWorkbench from '../eq/MobilePeqWorkbench.svelte';
import FirmwareView from '../FirmwareView.svelte';
import GlossaryModal from '../GlossaryModal.svelte';
import StudioSlider from '../ui/StudioSlider.svelte';
import ToastStack from '../ui/ToastStack.svelte';

function cloneSnapshot(src: StudioSnapshotDto): StudioSnapshotDto {
  return JSON.parse(JSON.stringify(src)) as StudioSnapshotDto;
}

function makeOnlineSnapshot(
  platform: (typeof PLATFORM_CAPABILITY_MATRIX)[keyof typeof PLATFORM_CAPABILITY_MATRIX],
): StudioSnapshotDto {
  const base = cloneSnapshot(deviceStore.snapshot);
  return {
    ...base,
    connected: true,
    firmwareTrack: 'V2Full',
    firmwareVersion: '1.2.5-v2-full',
    capabilities: capabilitiesForTrack('V2Full'),
    transportMode: platform.isMobile ? 'ble_gatt' : 'usb_hid',
    inputSource: 'Bluetooth',
    eqPreset: 'CustomPeq',
    masterVolume: 16,
    masterVolumeMax: 32,
    muted: false,
    platform: { ...platform },
  };
}

function makeBand(): WorkspacePeqBand {
  return {
    id: 'band-touch-1',
    index: 0,
    freq_hz: 250,
    q: 1.2,
    gain_db: 2.0,
    filter_type: 'Peaking',
    enabled: true,
  };
}

describe('移动端 44px 滑块触控、词典底部抽屉与控制台单静音对称回归', () => {
  let host: HTMLDivElement;
  let origSnapshot: StudioSnapshotDto;
  let origHydrated: boolean;
  let origVolumeMode: typeof deviceStore.volumeControlMode;
  let mounted: Array<ReturnType<typeof mount>> = [];

  beforeEach(() => {
    host = document.createElement('div');
    document.body.appendChild(host);
    origSnapshot = cloneSnapshot(deviceStore.snapshot);
    origHydrated = deviceStore.hydrated;
    origVolumeMode = deviceStore.volumeControlMode;
    deviceStore.hydrated = true;
    deviceStore.setVolumeControlMode('absolute');
    glossaryStore.reset();
    toastStore.clear();
    i18nStore.setLocale('zh-CN');
    mounted = [];
  });

  afterEach(() => {
    for (const inst of mounted.splice(0)) {
      void unmount(inst);
    }
    glossaryStore.reset();
    toastStore.clear();
    deviceStore.snapshot = origSnapshot;
    deviceStore.hydrated = origHydrated;
    deviceStore.setVolumeControlMode(origVolumeMode);
    host.remove();
    vi.restoreAllMocks();
  });

  it('StudioSlider 在 pointercancel、lostpointercapture 与 blur 下可靠归零 dragging 且不误重触发取消回调', () => {
    const onpointerdown = vi.fn();
    const onpointerup = vi.fn();
    const onpointercancel = vi.fn();
    const onlostpointercapture = vi.fn();
    const onblur = vi.fn();

    mounted.push(
      mount(StudioSlider, {
        target: host,
        props: {
          value: 16,
          min: 0,
          max: 32,
          ariaLabel: '主音量',
          onpointerdown,
          onpointerup,
          onpointercancel,
          onlostpointercapture,
          onblur,
        },
      }),
    );
    flushSync();

    const wrapper = host.querySelector<HTMLElement>('[data-ui-primitive="studio-slider"]');
    const input = host.querySelector<HTMLInputElement>('input[type="range"].studio-fader');
    expect(wrapper).not.toBeNull();
    expect(input).not.toBeNull();
    if (!wrapper || !input) return;

    // 1. pointerdown -> pointercancel 清除 dragging
    input.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, bubbles: true }));
    flushSync();
    expect(wrapper.dataset.dragging).toBe('true');

    input.dispatchEvent(new PointerEvent('pointercancel', { pointerId: 1, bubbles: true }));
    flushSync();
    expect(wrapper.dataset.dragging).toBe('false');
    expect(onpointercancel).toHaveBeenCalledTimes(1);

    // 2. pointerdown -> lostpointercapture（无 pointerup/pointercancel）必须同步清态并触发取消兜底
    onpointercancel.mockClear();
    input.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 2, bubbles: true }));
    flushSync();
    expect(wrapper.dataset.dragging).toBe('true');

    input.dispatchEvent(new PointerEvent('lostpointercapture', { pointerId: 2, bubbles: true }));
    flushSync();
    expect(wrapper.dataset.dragging).toBe('false');
    expect(onlostpointercapture).toHaveBeenCalledTimes(1);
    expect(onpointercancel).toHaveBeenCalledTimes(1);

    // 3. 正常 pointerdown -> pointerup -> lostpointercapture 不得重复触发 onpointercancel
    onpointercancel.mockClear();
    onlostpointercapture.mockClear();
    input.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 3, bubbles: true }));
    flushSync();
    input.dispatchEvent(new PointerEvent('pointerup', { pointerId: 3, bubbles: true }));
    flushSync();
    expect(wrapper.dataset.dragging).toBe('false');
    expect(onpointerup).toHaveBeenCalledTimes(1);

    input.dispatchEvent(new PointerEvent('lostpointercapture', { pointerId: 3, bubbles: true }));
    flushSync();
    expect(onlostpointercapture).toHaveBeenCalledTimes(1);
    expect(onpointercancel).not.toHaveBeenCalled();

    // 4. pointerdown -> blur 清除 dragging
    input.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 4, bubbles: true }));
    flushSync();
    expect(wrapper.dataset.dragging).toBe('true');

    input.dispatchEvent(new FocusEvent('blur'));
    flushSync();
    expect(wrapper.dataset.dragging).toBe('false');
    expect(onblur).toHaveBeenCalledTimes(1);
  });

  it('MobileBandInspector 滑块失活清理回调与 MobilePeqWorkbench 吸底操作条生效', () => {
    const onDragStart = vi.fn();
    const onDragEnd = vi.fn();

    mounted.push(
      mount(MobileBandInspector, {
        target: host,
        props: {
          band: makeBand(),
          bandIndex: 0,
          totalBands: 3,
          onUpdate: vi.fn(),
          onDragStart,
          onDragEnd,
          onToggleEnabled: vi.fn(),
          onReset: vi.fn(),
          onRemove: vi.fn(),
        },
      }),
    );
    flushSync();

    const gainRange = host.querySelector<HTMLInputElement>(
      '[data-testid="inspector-gain-slider"] input[type="range"]',
    );
    expect(gainRange).not.toBeNull();
    gainRange?.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, bubbles: true }));
    gainRange?.dispatchEvent(
      new PointerEvent('lostpointercapture', { pointerId: 1, bubbles: true }),
    );
    flushSync();
    expect(onDragStart).toHaveBeenCalledTimes(1);
    expect(onDragEnd).toHaveBeenCalledWith(true);

    const freqRange = host.querySelector<HTMLInputElement>(
      '[data-testid="inspector-freq-slider"] input[type="range"]',
    );
    freqRange?.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 2, bubbles: true }));
    freqRange?.dispatchEvent(new PointerEvent('pointerup', { pointerId: 2, bubbles: true }));
    flushSync();
    expect(onDragEnd).toHaveBeenCalledWith(false);

    // 数值直输按钮在移动端至少 40px 高度
    const gainValBtn = host.querySelector<HTMLButtonElement>(
      '[data-testid="inspector-gain-value"]',
    );
    expect(gainValBtn?.className).toContain('min-h-[40px]');

    // MobilePeqWorkbench 操作条采用 sticky 吸底定位而非埋在折页下
    const wbHost = document.createElement('div');
    host.appendChild(wbHost);
    mounted.push(mount(MobilePeqWorkbench, { target: wbHost }));
    flushSync();

    const actionBar = wbHost.querySelector<HTMLElement>('[data-testid="mobile-peq-action-bar"]');
    expect(actionBar).not.toBeNull();
    expect(actionBar?.className).toContain('sticky');
  });

  it('GlossaryModal 在移动端渲染为 MobileBottomSheet 抽屉（含顶部安全区上限与 44px 关闭按钮），桌面端保持 Dialog', () => {
    // 移动端：使用 MobileBottomSheet
    deviceStore.snapshot = makeOnlineSnapshot(PLATFORM_CAPABILITY_MATRIX.android);
    mounted.push(mount(GlossaryModal, { target: host }));
    glossaryStore.openModal('audio_basics');
    flushSync();

    const mobileModal = document.querySelector<HTMLElement>('[data-testid="glossary-modal"]');
    expect(mobileModal).not.toBeNull();
    expect(mobileModal?.getAttribute('data-ui-primitive')).toBe('mobile-bottom-sheet');
    expect(mobileModal?.className).toContain('var(--android-safe-top');
    expect(document.querySelector('[data-testid="glossary-modal-drag-region"]')).not.toBeNull();

    const closeBtn = document.querySelector<HTMLButtonElement>(
      '[data-testid="glossary-modal-close"]',
    );
    expect(closeBtn?.className).toContain('min-h-11');
    expect(closeBtn?.className).toContain('min-w-11');
    expect(document.querySelectorAll('[data-testid="glossary-term-card"]')).toHaveLength(14);

    // 关闭并切回桌面形态：恢复标准 app-modal Dialog
    glossaryStore.close();
    deviceStore.snapshot = makeOnlineSnapshot(PLATFORM_CAPABILITY_MATRIX.macos);
    flushSync();

    glossaryStore.openModal('app_features');
    flushSync();

    const desktopModal = document.querySelector<HTMLElement>('[data-testid="glossary-modal"]');
    expect(desktopModal).not.toBeNull();
    expect(desktopModal?.getAttribute('data-ui-primitive')).toBe('app-modal');
    expect(document.querySelector('[data-testid="glossary-modal-drag-region"]')).toBeNull();
    expect(document.querySelectorAll('[data-testid="glossary-term-card"]')).toHaveLength(13);
  });

  it('ConsoleView 移动端主输出单静音对称 4 列对齐且快捷音效不折行，桌面端保持原状', () => {
    deviceStore.snapshot = makeOnlineSnapshot(PLATFORM_CAPABILITY_MATRIX.android);
    mounted.push(mount(ConsoleView, { target: host }));
    flushSync();

    const stepGroupAria = i18nStore.m.common.volumeSteps.groupAriaLabel;
    const stepMuteAria = i18nStore.m.common.volumeSteps.muteToggleAriaLabel;

    // 绝对音量模式：步进组为 4 列（-5 / -1 / +1 / +5），不含重复静音按钮
    const stepGroupAbs = host.querySelector<HTMLElement>(`[aria-label="${stepGroupAria}"]`);
    expect(stepGroupAbs).not.toBeNull();
    expect(stepGroupAbs?.className).toContain('grid-cols-4');
    expect(stepGroupAbs?.querySelectorAll('button')).toHaveLength(4);
    expect(stepGroupAbs?.querySelector(`[aria-label="${stepMuteAria}"]`)).toBeNull();

    // 相对音量模式：同样不重复渲染静音按钮
    deviceStore.setVolumeControlMode('relative');
    flushSync();
    const stepGroupRel = host.querySelector<HTMLElement>(`[aria-label="${stepGroupAria}"]`);
    expect(stepGroupRel?.className).toContain('grid-cols-4');
    expect(stepGroupRel?.querySelector(`[aria-label="${stepMuteAria}"]`)).toBeNull();

    // 快捷音效在移动端使用单行横向滚动胶囊轨（layout="fit" + min-h-[40px]）
    const quickEqContainer = host.querySelector<HTMLElement>(
      '[data-testid="console-quick-eq-container"]',
    );
    expect(quickEqContainer?.className).toContain('overflow-x-auto');
    const quickEqTrack = host.querySelector<HTMLElement>(
      '[data-liquid-segment-slot="console-quick-eq"]',
    );
    expect(quickEqTrack?.className).toContain('w-max');
    const quickEqFirstBtn = quickEqTrack?.querySelector<HTMLButtonElement>('button');
    expect(quickEqFirstBtn?.className).toContain('min-h-[40px]');

    // 切回桌面端：快捷音效恢复 wrap 全宽且相对模式保留桌面步进布局
    deviceStore.snapshot = makeOnlineSnapshot(PLATFORM_CAPABILITY_MATRIX.macos);
    flushSync();
    const desktopStepGroup = host.querySelector<HTMLElement>(`[aria-label="${stepGroupAria}"]`);
    expect(desktopStepGroup?.className).toContain('grid-cols-7');
    expect(desktopStepGroup?.querySelector(`[aria-label="${stepMuteAria}"]`)).not.toBeNull();
    expect(quickEqContainer?.className).not.toContain('overflow-x-auto');
  });

  it('FirmwareView 移动端 3 列水平步骤条与 ToastStack 顶栏安全区/大触控关闭按钮', () => {
    deviceStore.snapshot = makeOnlineSnapshot(PLATFORM_CAPABILITY_MATRIX.android);
    mounted.push(mount(FirmwareView, { target: host }));
    flushSync();

    const stepper = host.querySelector<HTMLElement>('[data-testid="firmware-wizard-stepper"]');
    expect(stepper).not.toBeNull();
    expect(stepper?.className).toContain('grid-cols-3');
    expect(stepper?.className).not.toContain('grid-cols-1');

    const toastHost = document.createElement('div');
    host.appendChild(toastHost);
    mounted.push(mount(ToastStack, { target: toastHost }));
    toastStore.pushNotice({ kind: 'ota_navigation_locked' });
    flushSync();

    const stack = toastHost.querySelector<HTMLElement>('[data-testid="studio-toast-stack"]');
    expect(stack).not.toBeNull();
    expect(stack?.dataset.placement).toBe('mobile-top');
    expect(stack?.className).toContain('var(--android-safe-top');
    expect(stack?.className).toContain('+56px');
    expect(stack?.className).toContain('left-1/2');
    const capsule = stack?.querySelector<HTMLElement>('[data-toast-id]');
    expect(capsule?.className).toContain('w-fit');
    const dismissBtn = stack?.querySelector<HTMLButtonElement>('button');
    expect(dismissBtn?.className).toContain('min-h-8');
    expect(dismissBtn?.className).toContain('min-w-8');
  });
});
