import { i18nStore, type StudioWindowKind } from '../i18n';
import { AiStore, aiStore } from './ai.svelte';
import { AutomationStore } from './automation.svelte';
import { DeviceStore } from './device.svelte';
import { EqWorkbenchStore } from './eq-workbench.svelte';
import { GlassStore } from './glass.svelte';
import { LogsStore } from './logs.svelte';
import { MascotStore } from './mascot.svelte';
import { OtaStore } from './ota.svelte';
import { ThemeStore } from './theme.svelte';
import { ToastStore } from './toast.svelte';

export {
  AiStore,
  AutomationStore,
  aiStore,
  DeviceStore,
  EqWorkbenchStore,
  GlassStore,
  i18nStore,
  LogsStore,
  MascotStore,
  OtaStore,
  ThemeStore,
  ToastStore,
};

export const logsStore = new LogsStore();
export const toastStore = new ToastStore();
export const otaStore = new OtaStore();
export const automationStore = new AutomationStore({
  onError: (err) => {
    deviceStore.reportError(err);
    logsStore.push('WARN', 'AUTOMATION', `${err.code}: ${err.message}`);
  },
  onNotice: (notice) => deviceStore.notify(notice),
});

export const themeStore = new ThemeStore({
  logs: logsStore,
  i18n: i18nStore,
  onNotice: (notice) => deviceStore.notify(notice),
  onSecretQuote: (index) => toastStore.pushSecretQuote(index),
  onThemeApplied: () => glassStore.notifyThemeChanged(),
});

export const glassStore = new GlassStore({
  logs: logsStore,
  onNotice: (notice) => deviceStore.notify(notice),
  getThemeContext: () => {
    const palette = themeStore.getActivePalette();
    return {
      colorScheme: palette.baseScheme,
      tintHex: palette.tokens.bg,
    };
  },
});

export const mascotStore = new MascotStore({
  themeStore,
});

i18nStore.setLocaleChangeHandler((next) => {
  themeStore.setLocale(next);
});

let skipInitialPreviewSync = false;
let mountGeneration = 0;
let devHarnessCleanup: (() => void) | null = null;
let lastSyncedEqPreset: string | null = null;

export const deviceStore = new DeviceStore({
  logs: logsStore,
  toast: toastStore,
  onPreferencesSynced: (prefs) => {
    if (skipInitialPreviewSync && deviceStore.isPreviewMode) {
      return;
    }
    themeStore.applyPreferences(prefs);
  },
  onOtaStatusSynced: (ota) => {
    otaStore.syncOtaStatus(ota);
  },
  onSnapshotSynced: (snap) => {
    const presetChangedToBuiltin =
      lastSyncedEqPreset !== null &&
      lastSyncedEqPreset !== snap.eqPreset &&
      snap.eqPreset !== 'CustomPeq';
    lastSyncedEqPreset = snap.eqPreset;
    eqWorkbenchStore.syncFromDevice(snap.peqBands, snap.preGainDb, presetChangedToBuiltin);
  },
});

export const eqWorkbenchStore = new EqWorkbenchStore({
  getTransport: () => deviceStore.getTransport(),
  getSampleRateHz: () => deviceStore.snapshot.stream.sampleRateHz,
  applyToDevice: (bands, preGainDb, persist) =>
    deviceStore.applyPeqBands(bands, preGainDb, persist),
  logs: logsStore,
});

/**
 * 在 `App.svelte` / `TrayApp.svelte` 的 `onMount` 中统一启动（杜绝在 `$effect` 中因主题/语言变化反复重连）。
 *
 * 偏好优先级策略：
 * - 原生 Tauri 宿主：磁盘 `preferences.json` 为绝对真相源，首帧先从 `localStorage` 防闪烁绘制，随后以宿主快照覆盖同步；
 * - 浏览器 Dev 预览模式（无磁盘宿主）：若 `localStorage` 已有用户偏好，启动后回灌至 `MockStudioTransport` 保持刷新不丢失。
 */
export async function mountStudioStores(windowKind: StudioWindowKind = 'main'): Promise<void> {
  const gen = ++mountGeneration;
  if (devHarnessCleanup) {
    devHarnessCleanup();
    devHarnessCleanup = null;
  }

  const hasStoredPrefs = themeStore.hasStoredVisualPreferences();
  themeStore.hydrateFromStorage(windowKind);
  mascotStore.hydrateFromStorage();
  mascotStore.attachStorageListener();
  glassStore.hydrateFromStorage();
  glassStore.attachStorageListener();

  skipInitialPreviewSync = hasStoredPrefs;
  const transport = await deviceStore.init();
  skipInitialPreviewSync = false;

  if (gen !== mountGeneration) {
    return;
  }

  if (transport) {
    const isNativePreviewOverride = transport.isPreview && hasStoredPrefs;
    await themeStore.attachTransport(transport);
    // 独立透明桌宠窗口（mascot）绝不参与原生窗口液态玻璃同步，避免破坏透明穿透。
    if (windowKind !== 'mascot') {
      await glassStore.attachTransport(transport);
    }
    await automationStore.attachTransport(transport);
    await mascotStore.attachTransport(transport);
    await aiStore.attachTransport(transport);
    if (gen !== mountGeneration) {
      return;
    }
    if (isNativePreviewOverride) {
      await themeStore.persistPreferencesToHost();
    } else {
      themeStore.applyPreferences(deviceStore.snapshot.preferences);
    }

    // 仅由主窗口在启动挂载后触发一次深夜伴听/节日问候系统通知检查（自然日去重，非阻塞）。
    if (windowKind === 'main') {
      void themeStore.maybeDispatchTemporalGreeting(transport, i18nStore.m);
    }

    if (import.meta.env.DEV) {
      if (transport.isPreview) {
        const { DEV_MOCK_DEBUG_LOGS } = await import('../defaults');
        if (gen !== mountGeneration) {
          return;
        }
        logsStore.seed(DEV_MOCK_DEBUG_LOGS);
      }

      const { installStudioDevHarness } = await import('../dev');
      if (gen !== mountGeneration) {
        return;
      }
      const handle = installStudioDevHarness({
        windowKind,
        transport,
        deviceStore,
        otaStore,
        themeStore,
        logsStore,
        automationStore,
        i18nStore,
        glassStore,
        mascotStore,
        eqWorkbenchStore,
      });
      devHarnessCleanup = () => handle.destroy();
      await handle.api.ready();
    }
  }
}

export function unmountStudioStores(): void {
  mountGeneration += 1;
  lastSyncedEqPreset = null;
  if (devHarnessCleanup) {
    devHarnessCleanup();
    devHarnessCleanup = null;
  }
  deviceStore.destroy();
  themeStore.destroy();
  mascotStore.destroy();
  glassStore.destroy();
  automationStore.destroy();
  otaStore.destroy();
  toastStore.destroy();
  aiStore.destroy();
}
